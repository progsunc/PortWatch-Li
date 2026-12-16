//! Atomic upload/watcher ingestion, staged import completion and run revisions.

use axum::http::StatusCode;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool, Transaction};

use crate::error::{ApiError, field_issue};
use crate::metrics::compute_metrics;
use crate::parsers::{LogMetadata, ParseFailure, ParsedData, ParsedLog, ParserId, parse_log};
use crate::repo::{build_to_json, insert_activity, load_build, load_run, notes_for_build};
use crate::requests::{
    CleanGameRef, CleanPortRef, ResolutionInput, RunInput, RunMeta, ValidatedComplete,
    ValidatedRevision,
};
use crate::scoring::{RunRatings, ScoreInputs, score_run};
use crate::series::encode_series;
use crate::util::{now_ms, safe_filename};

#[derive(Debug, Clone)]
struct ImportRecord {
    id: i64,
    origin: String,
    original_filename: String,
    sha256: Option<String>,
    byte_size: Option<i64>,
    modified_at_ms: Option<i64>,
    blob_id: Option<i64>,
    status: String,
    detected_format: Option<String>,
    parser: Option<String>,
    parser_version: Option<String>,
    error_json: Option<String>,
    run_id: Option<i64>,
    created_at_ms: i64,
    completed_at_ms: Option<i64>,
}

impl ImportRecord {
    fn from_row(row: &sqlx::sqlite::SqliteRow) -> Self {
        Self {
            id: row.get("id"),
            origin: row.get("origin"),
            original_filename: row.get("original_filename"),
            sha256: row.get("sha256"),
            byte_size: row.get("byte_size"),
            modified_at_ms: row.get("modified_at_ms"),
            blob_id: row.get("blob_id"),
            status: row.get("status"),
            detected_format: row.get("detected_format"),
            parser: row.get("parser"),
            parser_version: row.get("parser_version"),
            error_json: row.get("error_json"),
            run_id: row.get("run_id"),
            created_at_ms: row.get("created_at_ms"),
            completed_at_ms: row.get("completed_at_ms"),
        }
    }
}

const IMPORT_COLUMNS: &str = "id, origin, original_filename, sha256, byte_size, modified_at_ms, \
    blob_id, status, detected_format, parser, parser_version, error_json, run_id, \
    created_at_ms, completed_at_ms";

fn api_import_status(stored: &str) -> &str {
    if stored == "staged" {
        "awaiting_details"
    } else {
        stored
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn parse_failure_error_json(failure: &ParseFailure) -> String {
    json!({
        "parser": failure.parser,
        "issues": failure.issues,
    })
    .to_string()
}

fn issues_from_error_json(error_json: &str) -> Value {
    serde_json::from_str::<Value>(error_json)
        .ok()
        .and_then(|value| value.get("issues").cloned())
        .unwrap_or_else(|| json!([]))
}

fn base_import_json(record: &ImportRecord) -> Value {
    let issues = record
        .error_json
        .as_deref()
        .map(issues_from_error_json)
        .unwrap_or_else(|| json!([]));
    json!({
        "id": record.id,
        "origin": record.origin,
        "filename": record.original_filename,
        "sha256": record.sha256,
        "byte_size": record.byte_size,
        "modified_at_ms": record.modified_at_ms,
        "status": api_import_status(&record.status),
        "detected_format": record.detected_format,
        "parser": record.parser,
        "parser_version": record.parser_version,
        "issues": issues,
        "run_id": record.run_id,
        "created_at_ms": record.created_at_ms,
        "completed_at_ms": record.completed_at_ms,
    })
}

fn metadata_text(metadata: &LogMetadata, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = metadata.fields.get(*key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn metadata_u32(metadata: &LogMetadata, key: &str) -> Option<u32> {
    metadata.fields.get(key)?.trim().parse::<u32>().ok()
}

pub fn prefill_run_meta(parsed: &ParsedLog) -> RunMeta {
    let metadata = &parsed.metadata;
    let resolution_width = metadata_u32(metadata, "resolution_width");
    let resolution_height = metadata_u32(metadata, "resolution_height");
    RunMeta {
        gpu: metadata_text(metadata, &["gpu"]),
        cpu: metadata_text(metadata, &["cpu"]),
        driver: metadata_text(metadata, &["driver"]),
        mesa: metadata_text(metadata, &["mesa"]),
        kernel: metadata_text(metadata, &["kernel"]),
        runtime: metadata_text(metadata, &["runtime", "os"]),
        resolution_width,
        resolution_height,
        graphics_preset: metadata_text(metadata, &["graphics_preset", "preset"]),
        upscaler: metadata_text(metadata, &["upscaler", "upscaling"]),
        frame_generation: metadata_text(metadata, &["frame_generation", "frameGen"]),
        ray_tracing: metadata_text(metadata, &["ray_tracing", "rayTracing"]),
        scene: metadata_text(metadata, &["scene", "route"]),
        target_fps: metadata
            .fields
            .get("target_fps")
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite() && *value > 0.0),
        tester_notes: String::new(),
    }
}

fn run_meta_json(meta: &RunMeta) -> Value {
    json!({
        "gpu": meta.gpu,
        "cpu": meta.cpu,
        "driver": meta.driver,
        "mesa": meta.mesa,
        "kernel": meta.kernel,
        "runtime": meta.runtime,
        "resolution": match (meta.resolution_width, meta.resolution_height) {
            (Some(width), Some(height)) => json!({"width": width, "height": height}),
            _ => Value::Null,
        },
        "graphics_preset": meta.graphics_preset,
        "upscaler": meta.upscaler,
        "frame_generation": meta.frame_generation,
        "ray_tracing": meta.ray_tracing,
        "scene": meta.scene,
        "target_fps": meta.target_fps,
        "tester_notes": meta.tester_notes,
    })
}

async fn import_detail(pool: &SqlitePool, record: &ImportRecord) -> Result<Value, ApiError> {
    let mut value = base_import_json(record);
    if record.status == "staged"
        && let Some(blob_id) = record.blob_id
    {
        let bytes: Option<Vec<u8>> = sqlx::query_scalar("SELECT bytes FROM log_blobs WHERE id = ?")
            .bind(blob_id)
            .fetch_optional(pool)
            .await
            .map_err(|error| ApiError::internal("load staged blob", error))?;
        if let Some(bytes) = bytes
            && let Ok(parsed) = parse_log(&bytes, Some(&record.original_filename))
        {
            let metrics = compute_metrics(&parsed);
            let prefill = prefill_run_meta(&parsed);
            value["prefill"] = run_meta_json(&prefill);
            value["metadata"] = json!(parsed.metadata);
            value["metrics"] = json!(metrics);
        }
    }
    if let Some(run_id) = record.run_id
        && record.status == "imported"
    {
        value["run"] = json!({"id": run_id});
    }
    Ok(value)
}

async fn fetch_import(pool: &SqlitePool, id: i64) -> Result<Option<ImportRecord>, ApiError> {
    let sql = format!("SELECT {IMPORT_COLUMNS} FROM imports WHERE id = ?");
    let row = sqlx::query(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|error| ApiError::internal("load import", error))?;
    Ok(row.as_ref().map(ImportRecord::from_row))
}

pub async fn get_import_json(pool: &SqlitePool, id: i64) -> Result<Option<Value>, ApiError> {
    let Some(record) = fetch_import(pool, id).await? else {
        return Ok(None);
    };
    Ok(Some(import_detail(pool, &record).await?))
}

pub async fn list_imports_json(pool: &SqlitePool) -> Result<Value, ApiError> {
    let sql = format!("SELECT {IMPORT_COLUMNS} FROM imports ORDER BY created_at_ms DESC, id DESC");
    let rows = sqlx::query(&sql)
        .fetch_all(pool)
        .await
        .map_err(|error| ApiError::internal("list imports", error))?;
    let records: Vec<ImportRecord> = rows.iter().map(ImportRecord::from_row).collect();
    let mut log = Vec::with_capacity(records.len());
    let mut staged = Vec::new();
    for record in &records {
        let detail = import_detail(pool, record).await?;
        if record.status == "staged" {
            staged.push(detail.clone());
        }
        log.push(detail);
    }
    Ok(json!({
        "staged": staged,
        "log": log,
    }))
}

async fn duplicate_upload_json(pool: &SqlitePool, sha256: &str) -> Result<Option<Value>, ApiError> {
    let blob_id: Option<i64> = sqlx::query_scalar("SELECT id FROM log_blobs WHERE sha256 = ?")
        .bind(sha256)
        .fetch_optional(pool)
        .await
        .map_err(|error| ApiError::internal("lookup blob", error))?;
    let Some(blob_id) = blob_id else {
        return Ok(None);
    };

    let run_id: Option<i64> = sqlx::query_scalar("SELECT id FROM runs WHERE log_blob_id = ?")
        .bind(blob_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| ApiError::internal("lookup run by blob", error))?;
    if let Some(run_id) = run_id {
        let run = load_run(pool, run_id)
            .await?
            .ok_or_else(|| ApiError::internal("duplicate lookup", "run missing"))?;
        let import_id: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM imports WHERE blob_id = ? AND status = 'imported' ORDER BY id DESC LIMIT 1",
        )
        .bind(blob_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| ApiError::internal("lookup import by blob", error))?;
        return Ok(Some(json!({
            "duplicate": true,
            "run_id": run_id,
            "import_id": import_id,
            "run": run.to_json(false),
        })));
    }

    let sql = format!(
        "SELECT {IMPORT_COLUMNS} FROM imports WHERE blob_id = ? AND status = 'staged' \
         ORDER BY id DESC LIMIT 1"
    );
    let staged_row = sqlx::query(&sql)
        .bind(blob_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| ApiError::internal("lookup staged import", error))?;
    if let Some(row) = staged_row {
        let record = ImportRecord::from_row(&row);
        let detail = import_detail(pool, &record).await?;
        return Ok(Some(json!({
            "duplicate": true,
            "import_id": record.id,
            "import": detail,
        })));
    }

    Ok(Some(json!({"duplicate": true})))
}

pub enum UploadOutcome {
    Staged(Value),
    Duplicate(Value),
}

pub async fn upload_log(
    pool: &SqlitePool,
    bytes: &[u8],
    raw_filename: &str,
) -> Result<UploadOutcome, ApiError> {
    let filename = safe_filename(raw_filename).ok_or_else(|| {
        ApiError::validation(vec![field_issue(
            "/filename",
            "required",
            "a non-empty ?filename= query parameter is required",
        )])
    })?;
    let sha256 = sha256_hex(bytes);

    if let Some(duplicate) = duplicate_upload_json(pool, &sha256).await? {
        return Ok(UploadOutcome::Duplicate(duplicate));
    }

    let parsed = match parse_log(bytes, Some(&filename)) {
        Ok(parsed) => parsed,
        Err(failure) => {
            let now = now_ms();
            let error_json = parse_failure_error_json(&failure);
            let parser_text = failure.parser.map(ParserId::as_str);
            sqlx::query(
                "INSERT INTO imports (origin, original_filename, sha256, byte_size, status, \
                    detected_format, parser, error_json, created_at_ms) \
                 VALUES ('upload', ?, ?, ?, 'rejected', ?, ?, ?, ?)",
            )
            .bind(&filename)
            .bind(&sha256)
            .bind(i64::try_from(bytes.len()).unwrap_or(i64::MAX))
            .bind(parser_text)
            .bind(parser_text)
            .bind(&error_json)
            .bind(now)
            .execute(pool)
            .await
            .map_err(|error| ApiError::internal("record rejected import", error))?;
            return Err(ApiError::parse_failed(failure.issues));
        }
    };

    let metrics = compute_metrics(&parsed);
    let now = now_ms();
    let mut tx = pool
        .begin()
        .await
        .map_err(|error| ApiError::internal("begin upload transaction", error))?;
    let blob_result = sqlx::query(
        "INSERT INTO log_blobs (sha256, byte_size, bytes, original_filename, received_at_ms) \
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&sha256)
    .bind(i64::try_from(bytes.len()).unwrap_or(i64::MAX))
    .bind(bytes)
    .bind(&filename)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|error| ApiError::internal("store raw log", error))?;
    let blob_id = blob_result.last_insert_rowid();
    let parser_text = parsed.parser.as_str();
    let import_result = sqlx::query(
        "INSERT INTO imports (origin, original_filename, sha256, byte_size, blob_id, status, \
            detected_format, parser, parser_version, created_at_ms) \
         VALUES ('upload', ?, ?, ?, ?, 'staged', ?, ?, ?, ?)",
    )
    .bind(&filename)
    .bind(&sha256)
    .bind(i64::try_from(bytes.len()).unwrap_or(i64::MAX))
    .bind(blob_id)
    .bind(parser_text)
    .bind(parser_text)
    .bind(&parsed.parser_version)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|error| ApiError::internal("stage upload", error))?;
    let import_id = import_result.last_insert_rowid();
    tx.commit()
        .await
        .map_err(|error| ApiError::internal("commit upload", error))?;

    let record = fetch_import(pool, import_id)
        .await?
        .ok_or_else(|| ApiError::internal("stage upload", "inserted import missing"))?;
    let mut value = import_detail(pool, &record).await?;
    value["duplicate"] = json!(false);
    value["metrics"] = json!(metrics);
    Ok(UploadOutcome::Staged(value))
}

pub enum WatcherOutcome {
    Staged { import_id: i64 },
    Duplicate { import_id: i64 },
    Rejected { import_id: i64 },
}

async fn upsert_watched(
    tx: &mut Transaction<'_, sqlx::Sqlite>,
    path: &str,
    size_bytes: i64,
    modified_at_ms: i64,
    sha256: &str,
    import_id: i64,
) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO watched_files (path, size_bytes, modified_at_ms, sha256, import_id, observed_at_ms) \
         VALUES (?, ?, ?, ?, ?, ?) \
         ON CONFLICT(path) DO UPDATE SET \
            size_bytes = excluded.size_bytes, \
            modified_at_ms = excluded.modified_at_ms, \
            sha256 = excluded.sha256, \
            import_id = excluded.import_id, \
            observed_at_ms = excluded.observed_at_ms",
    )
    .bind(path)
    .bind(size_bytes)
    .bind(modified_at_ms)
    .bind(sha256)
    .bind(import_id)
    .bind(now_ms())
    .execute(&mut **tx)
    .await
    .map_err(|error| ApiError::internal("update watched file", error))?;
    Ok(())
}

pub async fn ingest_watched_file(
    pool: &SqlitePool,
    canonical_path: &str,
    filename: &str,
    size_bytes: i64,
    modified_at_ms: i64,
    bytes: &[u8],
) -> Result<WatcherOutcome, ApiError> {
    let filename = safe_filename(filename).unwrap_or_else(|| "watched.log".to_string());
    let sha256 = sha256_hex(bytes);
    let now = now_ms();
    let mut tx = pool
        .begin()
        .await
        .map_err(|error| ApiError::internal("begin watcher transaction", error))?;

    let existing_blob: Option<i64> =
        sqlx::query_scalar("SELECT id FROM log_blobs WHERE sha256 = ?")
            .bind(&sha256)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| ApiError::internal("lookup watched blob", error))?;
    if let Some(blob_id) = existing_blob {
        let run_id: Option<i64> = sqlx::query_scalar("SELECT id FROM runs WHERE log_blob_id = ?")
            .bind(blob_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| ApiError::internal("lookup watched run", error))?;
        let result = sqlx::query(
            "INSERT INTO imports (origin, original_filename, source_path, sha256, byte_size, \
                modified_at_ms, blob_id, status, run_id, created_at_ms) \
             VALUES ('watcher', ?, ?, ?, ?, ?, ?, 'duplicate', ?, ?)",
        )
        .bind(&filename)
        .bind(canonical_path)
        .bind(&sha256)
        .bind(size_bytes)
        .bind(modified_at_ms)
        .bind(blob_id)
        .bind(run_id)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|error| ApiError::internal("record watcher duplicate", error))?;
        let import_id = result.last_insert_rowid();
        upsert_watched(
            &mut tx,
            canonical_path,
            size_bytes,
            modified_at_ms,
            &sha256,
            import_id,
        )
        .await?;
        tx.commit()
            .await
            .map_err(|error| ApiError::internal("commit watcher duplicate", error))?;
        return Ok(WatcherOutcome::Duplicate { import_id });
    }

    match parse_log(bytes, Some(&filename)) {
        Err(failure) => {
            let error_json = parse_failure_error_json(&failure);
            let parser_text = failure.parser.map(ParserId::as_str);
            let result = sqlx::query(
                "INSERT INTO imports (origin, original_filename, source_path, sha256, byte_size, \
                    modified_at_ms, status, detected_format, parser, error_json, created_at_ms) \
                 VALUES ('watcher', ?, ?, ?, ?, ?, 'rejected', ?, ?, ?, ?)",
            )
            .bind(&filename)
            .bind(canonical_path)
            .bind(&sha256)
            .bind(size_bytes)
            .bind(modified_at_ms)
            .bind(parser_text)
            .bind(parser_text)
            .bind(&error_json)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|error| ApiError::internal("record rejected watched file", error))?;
            let import_id = result.last_insert_rowid();
            upsert_watched(
                &mut tx,
                canonical_path,
                size_bytes,
                modified_at_ms,
                &sha256,
                import_id,
            )
            .await?;
            tx.commit()
                .await
                .map_err(|error| ApiError::internal("commit rejected watched file", error))?;
            Ok(WatcherOutcome::Rejected { import_id })
        }
        Ok(parsed) => {
            let blob_result = sqlx::query(
                "INSERT INTO log_blobs (sha256, byte_size, bytes, original_filename, received_at_ms) \
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(&sha256)
            .bind(size_bytes)
            .bind(bytes)
            .bind(&filename)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|error| ApiError::internal("store watched blob", error))?;
            let blob_id = blob_result.last_insert_rowid();
            let parser_text = parsed.parser.as_str();
            let result = sqlx::query(
                "INSERT INTO imports (origin, original_filename, source_path, sha256, byte_size, \
                    modified_at_ms, blob_id, status, detected_format, parser, parser_version, created_at_ms) \
                 VALUES ('watcher', ?, ?, ?, ?, ?, ?, 'staged', ?, ?, ?, ?)",
            )
            .bind(&filename)
            .bind(canonical_path)
            .bind(&sha256)
            .bind(size_bytes)
            .bind(modified_at_ms)
            .bind(blob_id)
            .bind(parser_text)
            .bind(parser_text)
            .bind(&parsed.parser_version)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|error| ApiError::internal("stage watched file", error))?;
            let import_id = result.last_insert_rowid();
            upsert_watched(
                &mut tx,
                canonical_path,
                size_bytes,
                modified_at_ms,
                &sha256,
                import_id,
            )
            .await?;
            tx.commit()
                .await
                .map_err(|error| ApiError::internal("commit watched file", error))?;
            Ok(WatcherOutcome::Staged { import_id })
        }
    }
}

fn apply_text_patch(patch: &Option<Option<String>>, prefill: Option<String>) -> Option<String> {
    match patch {
        None => prefill,
        Some(inner) => clean_optional_text_ref(inner.as_ref()),
    }
}

fn clean_optional_text_ref(value: Option<&String>) -> Option<String> {
    value
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

fn apply_resolution_patch(
    patch: &Option<Option<ResolutionInput>>,
    prefill: (Option<u32>, Option<u32>),
) -> (Option<u32>, Option<u32>) {
    match patch {
        None => prefill,
        Some(None) => (None, None),
        Some(Some(ResolutionInput::Dimensions { width, height })) => (Some(*width), Some(*height)),
        Some(Some(ResolutionInput::Text(text))) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                (None, None)
            } else if let Some((width, height)) =
                crate::parsers::buildwatch::parse_resolution(trimmed)
            {
                (Some(width), Some(height))
            } else {
                (None, None)
            }
        }
    }
}

fn merge_run_meta(parsed: &ParsedLog, run: &RunInput) -> RunMeta {
    let prefill = prefill_run_meta(parsed);
    let (resolution_width, resolution_height) = apply_resolution_patch(
        &run.resolution,
        (prefill.resolution_width, prefill.resolution_height),
    );
    let target_fps = match run.target_fps {
        None => prefill.target_fps,
        Some(None) => None,
        Some(Some(value)) => {
            if value.is_finite() && value > 0.0 {
                Some(value)
            } else {
                None
            }
        }
    };
    RunMeta {
        gpu: apply_text_patch(&run.gpu, prefill.gpu),
        cpu: apply_text_patch(&run.cpu, prefill.cpu),
        driver: apply_text_patch(&run.driver, prefill.driver),
        mesa: apply_text_patch(&run.mesa, prefill.mesa),
        kernel: apply_text_patch(&run.kernel, prefill.kernel),
        runtime: apply_text_patch(&run.runtime, prefill.runtime),
        resolution_width,
        resolution_height,
        graphics_preset: apply_text_patch(&run.graphics_preset, prefill.graphics_preset),
        upscaler: apply_text_patch(&run.upscaler, prefill.upscaler),
        frame_generation: apply_text_patch(&run.frame_generation, prefill.frame_generation),
        ray_tracing: apply_text_patch(&run.ray_tracing, prefill.ray_tracing),
        scene: apply_text_patch(&run.scene, prefill.scene),
        target_fps,
        tester_notes: run
            .tester_notes
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_string(),
    }
}

fn opt_i64(value: Option<u32>) -> Option<i64> {
    value.map(i64::from)
}

async fn resolve_game(
    tx: &mut Transaction<'_, sqlx::Sqlite>,
    reference: &CleanGameRef,
    source: &str,
) -> Result<(i64, String, String), ApiError> {
    if let Some(id) = reference.id {
        let row = sqlx::query("SELECT id, slug, title FROM games WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(|error| ApiError::internal("load game", error))?;
        let Some(row) = row else {
            return Err(ApiError::validation(vec![field_issue(
                "/game/id",
                "not_found",
                format!("game {id} does not exist"),
            )]));
        };
        return Ok((row.get("id"), row.get("slug"), row.get("title")));
    }
    let slug = reference.slug.clone().ok_or_else(|| {
        ApiError::validation(vec![field_issue("/game/slug", "required", "slug required")])
    })?;
    let title = reference.title.clone().ok_or_else(|| {
        ApiError::validation(vec![field_issue(
            "/game/title",
            "required",
            "title required",
        )])
    })?;
    let existing = sqlx::query("SELECT id, slug, title FROM games WHERE slug = ?")
        .bind(&slug)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|error| ApiError::internal("lookup game", error))?;
    if let Some(row) = existing {
        return Ok((row.get("id"), row.get("slug"), row.get("title")));
    }
    let now = now_ms();
    let result = sqlx::query("INSERT INTO games (slug, title, created_at_ms) VALUES (?, ?, ?)")
        .bind(&slug)
        .bind(&title)
        .bind(now)
        .execute(&mut **tx)
        .await
        .map_err(|error| ApiError::internal("create game", error))?;
    let id = result.last_insert_rowid();
    insert_activity(
        tx,
        "game_created",
        "game",
        Some(id),
        &format!("Game '{title}' created"),
        source,
        None,
        None,
    )
    .await?;
    Ok((id, slug, title))
}

async fn resolve_port(
    tx: &mut Transaction<'_, sqlx::Sqlite>,
    game_id: i64,
    reference: &CleanPortRef,
    source: &str,
) -> Result<(i64, String, String), ApiError> {
    if let Some(id) = reference.id {
        let row = sqlx::query("SELECT id, game_id, slug, name FROM ports WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(|error| ApiError::internal("load port", error))?;
        let Some(row) = row else {
            return Err(ApiError::validation(vec![field_issue(
                "/port/id",
                "not_found",
                format!("port {id} does not exist"),
            )]));
        };
        let port_game_id: i64 = row.get("game_id");
        if port_game_id != game_id {
            return Err(ApiError::validation(vec![field_issue(
                "/port/id",
                "mismatch",
                "port does not belong to the selected game",
            )]));
        }
        return Ok((row.get("id"), row.get("slug"), row.get("name")));
    }
    let slug = reference.slug.clone().ok_or_else(|| {
        ApiError::validation(vec![field_issue("/port/slug", "required", "slug required")])
    })?;
    let name = reference.name.clone().ok_or_else(|| {
        ApiError::validation(vec![field_issue("/port/name", "required", "name required")])
    })?;
    let existing = sqlx::query("SELECT id, slug, name FROM ports WHERE game_id = ? AND slug = ?")
        .bind(game_id)
        .bind(&slug)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|error| ApiError::internal("lookup port", error))?;
    if let Some(row) = existing {
        return Ok((row.get("id"), row.get("slug"), row.get("name")));
    }
    let now = now_ms();
    let result = sqlx::query(
        "INSERT INTO ports (game_id, slug, name, repo_url, created_at_ms) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(game_id)
    .bind(&slug)
    .bind(&name)
    .bind(&reference.repo_url)
    .bind(now)
    .execute(&mut **tx)
    .await
    .map_err(|error| ApiError::internal("create port", error))?;
    let id = result.last_insert_rowid();
    insert_activity(
        tx,
        "port_created",
        "port",
        Some(id),
        &format!("Port '{name}' created"),
        source,
        None,
        None,
    )
    .await?;
    Ok((id, slug, name))
}

async fn next_build_revision(
    tx: &mut Transaction<'_, sqlx::Sqlite>,
    build_id: i64,
    version: &str,
    commit: Option<&str>,
    date: Option<&str>,
    reason: &str,
    source: &str,
) -> Result<i64, ApiError> {
    let next_no: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(revision_no), 0) + 1 FROM build_revisions WHERE build_id = ?",
    )
    .bind(build_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(|error| ApiError::internal("next build revision", error))?;
    let result = sqlx::query(
        "INSERT INTO build_revisions (build_id, revision_no, version, commit_ref, built_on, reason, source, created_at_ms) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(build_id)
    .bind(next_no)
    .bind(version)
    .bind(commit)
    .bind(date)
    .bind(reason)
    .bind(source)
    .bind(now_ms())
    .execute(&mut **tx)
    .await
    .map_err(|error| ApiError::internal("insert build revision", error))?;
    Ok(result.last_insert_rowid())
}

async fn resolve_build(
    tx: &mut Transaction<'_, sqlx::Sqlite>,
    port_id: i64,
    build: &crate::requests::CleanBuildInput,
    reason: &str,
    source: &str,
) -> Result<i64, ApiError> {
    if let Some(id) = build.id {
        let port_of_build: Option<i64> =
            sqlx::query_scalar("SELECT port_id FROM builds WHERE id = ?")
                .bind(id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(|error| ApiError::internal("load build", error))?;
        let Some(port_of_build) = port_of_build else {
            return Err(ApiError::validation(vec![field_issue(
                "/build/id",
                "not_found",
                format!("build {id} does not exist"),
            )]));
        };
        if port_of_build != port_id {
            return Err(ApiError::validation(vec![field_issue(
                "/build/id",
                "mismatch",
                "build does not belong to the selected port",
            )]));
        }
        if let Some(version) = &build.version {
            let latest: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
                "SELECT version, commit_ref, built_on FROM build_revisions \
                 WHERE build_id = ? ORDER BY revision_no DESC LIMIT 1",
            )
            .bind(id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(|error| ApiError::internal("load latest build revision", error))?;
            let unchanged = latest
                .as_ref()
                .is_some_and(|(latest_version, commit, date)| {
                    latest_version == version
                        && commit.as_deref() == build.commit.as_deref()
                        && date.as_deref() == build.date.as_deref()
                });
            if !unchanged {
                next_build_revision(
                    tx,
                    id,
                    version,
                    build.commit.as_deref(),
                    build.date.as_deref(),
                    reason,
                    source,
                )
                .await?;
                insert_activity(
                    tx,
                    "build_snapshot",
                    "build",
                    Some(id),
                    &format!("Build snapshot '{version}' added"),
                    source,
                    Some(reason),
                    None,
                )
                .await?;
            }
        }
        return Ok(id);
    }

    let now = now_ms();
    let result = sqlx::query("INSERT INTO builds (port_id, created_at_ms) VALUES (?, ?)")
        .bind(port_id)
        .bind(now)
        .execute(&mut **tx)
        .await
        .map_err(|error| ApiError::internal("create build", error))?;
    let build_id = result.last_insert_rowid();
    let version = build.version.as_deref().ok_or_else(|| {
        ApiError::validation(vec![field_issue(
            "/build/version",
            "required",
            "version required",
        )])
    })?;
    next_build_revision(
        tx,
        build_id,
        version,
        build.commit.as_deref(),
        build.date.as_deref(),
        reason,
        source,
    )
    .await?;
    insert_activity(
        tx,
        "build_created",
        "build",
        Some(build_id),
        &format!("Build '{version}' created"),
        source,
        Some(reason),
        None,
    )
    .await?;
    Ok(build_id)
}

fn default_source(origin: &str, explicit: Option<String>) -> String {
    explicit.unwrap_or_else(|| {
        if origin == "watcher" {
            "watcher".to_string()
        } else {
            "upload".to_string()
        }
    })
}

pub async fn complete_import(
    pool: &SqlitePool,
    import_id: i64,
    body: ValidatedComplete,
) -> Result<Value, ApiError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|error| ApiError::internal("begin completion transaction", error))?;
    let sql = format!("SELECT {IMPORT_COLUMNS} FROM imports WHERE id = ?");
    let row = sqlx::query(&sql)
        .bind(import_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| ApiError::internal("load import", error))?
        .ok_or_else(|| ApiError::not_found("import", import_id))?;
    let record = ImportRecord::from_row(&row);
    if record.status != "staged" {
        let (code, message) = if record.status == "imported" {
            ("already_completed", "import has already been completed")
        } else {
            ("import_not_staged", "only staged imports can be completed")
        };
        return Err(ApiError::conflict(
            code,
            match record.run_id {
                Some(run_id) if record.status == "imported" => {
                    format!("{message} (run {run_id})")
                }
                _ => message.to_string(),
            },
        ));
    }
    let blob_id = record
        .blob_id
        .ok_or_else(|| ApiError::internal("complete import", "staged import has no blob"))?;
    let bytes: Vec<u8> = sqlx::query_scalar("SELECT bytes FROM log_blobs WHERE id = ?")
        .bind(blob_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| ApiError::internal("load staged raw log", error))?;
    let parsed = match parse_log(&bytes, Some(&record.original_filename)) {
        Ok(parsed) => parsed,
        Err(failure) => {
            let mut error = ApiError::new(
                StatusCode::CONFLICT,
                "staged_import_unparseable",
                "the staged raw log could no longer be parsed",
            );
            error.issues = failure.issues;
            return Err(error);
        }
    };

    let source = default_source(&record.origin, body.source.clone());
    let metrics = compute_metrics(&parsed);
    let effective = merge_run_meta(&parsed, &body.run);

    let (_game_id, _game_slug, _game_title) = resolve_game(&mut tx, &body.game, &source).await?;
    let (_port_id, _port_slug, _port_name) =
        resolve_port(&mut tx, _game_id, &body.port, &source).await?;
    let build_id = resolve_build(&mut tx, _port_id, &body.build, &body.reason, &source).await?;

    let now = now_ms();
    let run_result =
        sqlx::query("INSERT INTO runs (build_id, log_blob_id, created_at_ms) VALUES (?, ?, ?)")
            .bind(build_id)
            .bind(blob_id)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|error| {
                let text = error.to_string();
                if text.contains("UNIQUE constraint failed: runs.log_blob_id") {
                    ApiError::conflict(
                        "duplicate_run",
                        "this raw log is already attached to an existing run",
                    )
                } else {
                    ApiError::internal("create run", error)
                }
            })?;
    let run_id = run_result.last_insert_rowid();

    let frame_count = parsed
        .per_frame_rows()
        .and_then(|value| i64::try_from(value).ok());
    let parser_text = parsed.parser.as_str();
    let (series_encoding, series_blob): (Option<&str>, Option<Vec<u8>>) = match &parsed.data {
        ParsedData::Frames(frames) => {
            let encoded = encode_series(frames)
                .map_err(|error| ApiError::internal("encode frame series", error))?;
            (Some(crate::series::SERIES_ENCODING), Some(encoded))
        }
        ParsedData::Aggregate(_) => (None, None),
    };
    let metadata_json = serde_json::to_string(&parsed.metadata)
        .map_err(|error| ApiError::internal("serialize parsed metadata", error))?;
    let log_data_result = sqlx::query(
        "INSERT INTO run_log_data (run_id, log_blob_id, parser, parser_version, frame_count, \
            parsed_metadata_json, series_encoding, series_blob, parsed_at_ms) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(run_id)
    .bind(blob_id)
    .bind(parser_text)
    .bind(&parsed.parser_version)
    .bind(frame_count)
    .bind(&metadata_json)
    .bind(series_encoding)
    .bind(series_blob.as_deref())
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|error| ApiError::internal("store parsed log data", error))?;
    let log_data_id = log_data_result.last_insert_rowid();

    let rating_crashes = opt_i64(body.ratings.crashes);
    let rating_hangs = opt_i64(body.ratings.hangs);
    let rating_artifacts = opt_i64(body.ratings.artifact_events);
    let rating_fidelity = body.ratings.fidelity.map(i64::from);
    let revision_result = sqlx::query(
        "INSERT INTO run_revisions (run_id, revision_no, gpu, cpu, driver, mesa, kernel, runtime, \
            resolution_width, resolution_height, graphics_preset, upscaler, frame_generation, \
            ray_tracing, scene, tester_notes, target_fps, crashes, hangs, artifact_events, \
            fidelity_rating, reason, source, created_at_ms) \
         VALUES (?, 1, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(run_id)
    .bind(&effective.gpu)
    .bind(&effective.cpu)
    .bind(&effective.driver)
    .bind(&effective.mesa)
    .bind(&effective.kernel)
    .bind(&effective.runtime)
    .bind(effective.resolution_width.map(i64::from))
    .bind(effective.resolution_height.map(i64::from))
    .bind(&effective.graphics_preset)
    .bind(&effective.upscaler)
    .bind(&effective.frame_generation)
    .bind(&effective.ray_tracing)
    .bind(&effective.scene)
    .bind(&effective.tester_notes)
    .bind(effective.target_fps)
    .bind(rating_crashes)
    .bind(rating_hangs)
    .bind(rating_artifacts)
    .bind(rating_fidelity)
    .bind(&body.reason)
    .bind(&source)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|error| ApiError::internal("store run revision", error))?;
    let revision_id = revision_result.last_insert_rowid();

    let score = score_run(
        &metrics,
        &ScoreInputs {
            target_fps: effective.target_fps,
            ratings: RunRatings {
                crashes: body.ratings.crashes,
                hangs: body.ratings.hangs,
                artifact_events: body.ratings.artifact_events,
                fidelity_rating: body.ratings.fidelity,
            },
        },
    );
    let document = crate::analysis::StoredAnalysis { metrics, score };
    let analysis_json = serde_json::to_string(&document)
        .map_err(|error| ApiError::internal("serialize analysis", error))?;
    sqlx::query(
        "INSERT INTO run_analyses (run_id, run_revision_id, log_data_id, metrics_version, \
            score_version, metrics_json, composite_score, confidence, present_weight, \
            measured_only_weight, computed_at_ms) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(run_id)
    .bind(revision_id)
    .bind(log_data_id)
    .bind(crate::metrics::METRICS_VERSION)
    .bind(crate::scoring::SCORE_VERSION)
    .bind(&analysis_json)
    .bind(document.score.composite_score)
    .bind(crate::util::confidence_key(document.score.confidence.level))
    .bind(document.score.present_weight)
    .bind(document.score.measured_only_weight)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|error| ApiError::internal("store run analysis", error))?;

    let updated = sqlx::query(
        "UPDATE imports SET status = 'imported', run_id = ?, completed_at_ms = ? WHERE id = ?",
    )
    .bind(run_id)
    .bind(now)
    .bind(import_id)
    .execute(&mut *tx)
    .await
    .map_err(|error| ApiError::internal("complete import", error))?;
    if updated.rows_affected() != 1 {
        return Err(ApiError::internal(
            "complete import",
            "staged import update affected no rows",
        ));
    }
    insert_activity(
        &mut tx,
        "run_imported",
        "run",
        Some(run_id),
        &format!("Run {run_id} imported from {}", record.original_filename),
        &source,
        Some(&body.reason),
        Some(json!({"import_id": import_id, "build_id": build_id})),
    )
    .await?;

    tx.commit()
        .await
        .map_err(|error| ApiError::internal("commit import completion", error))?;

    let run = load_run(pool, run_id)
        .await?
        .ok_or_else(|| ApiError::internal("load completed run", "run missing"))?;
    let build = load_build(pool, build_id)
        .await?
        .ok_or_else(|| ApiError::internal("load completed build", "build missing"))?;
    let representative = build.representative_run_id() == Some(run_id);
    let import = get_import_json(pool, import_id)
        .await?
        .ok_or_else(|| ApiError::internal("load completed import", "import missing"))?;
    let build_json = build_to_json(pool, &build, false).await?;
    Ok(json!({
        "import": import,
        "build": build_json,
        "run": run.to_json(representative),
    }))
}

fn patch_text_copy(patch: &Option<Option<String>>, previous: &Option<String>) -> Option<String> {
    match patch {
        None => previous.clone(),
        Some(inner) => clean_optional_text_ref(inner.as_ref()),
    }
}

fn patch_resolution_copy(
    patch: &Option<Option<ResolutionInput>>,
    width: Option<i64>,
    height: Option<i64>,
) -> (Option<u32>, Option<u32>) {
    match patch {
        None => (
            width.and_then(|value| u32::try_from(value).ok()),
            height.and_then(|value| u32::try_from(value).ok()),
        ),
        Some(None) => (None, None),
        Some(Some(ResolutionInput::Dimensions { width, height })) => (Some(*width), Some(*height)),
        Some(Some(ResolutionInput::Text(text))) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                (None, None)
            } else if let Some((width, height)) =
                crate::parsers::buildwatch::parse_resolution(trimmed)
            {
                (Some(width), Some(height))
            } else {
                (None, None)
            }
        }
    }
}

pub async fn create_run_revision(
    pool: &SqlitePool,
    run_id: i64,
    body: ValidatedRevision,
) -> Result<Value, ApiError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|error| ApiError::internal("begin revision transaction", error))?;
    let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM runs WHERE id = ?")
        .bind(run_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| ApiError::internal("load run for revision", error))?;
    if exists.is_none() {
        return Err(ApiError::not_found("run", run_id));
    }
    let revision_row = sqlx::query(
        "SELECT id, run_id, revision_no, gpu, cpu, driver, mesa, kernel, runtime, \
                resolution_width, resolution_height, graphics_preset, upscaler, \
                frame_generation, ray_tracing, scene, tester_notes, target_fps, \
                crashes, hangs, artifact_events, fidelity_rating, reason, source, created_at_ms \
         FROM run_revisions WHERE run_id = ? ORDER BY revision_no DESC LIMIT 1",
    )
    .bind(run_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| ApiError::internal("load latest run revision", error))?;
    let previous = crate::repo::RevisionData::from_row(&revision_row);

    let analysis_row = sqlx::query(
        "SELECT metrics_json FROM run_analyses WHERE run_id = ? AND run_revision_id = ? \
         ORDER BY id DESC LIMIT 1",
    )
    .bind(run_id)
    .bind(previous.id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| ApiError::internal("load previous analysis", error))?
    .ok_or_else(|| ApiError::internal("create revision", "previous analysis missing"))?;
    let metrics_json: String = analysis_row.get("metrics_json");
    let previous_document: crate::analysis::StoredAnalysis = serde_json::from_str(&metrics_json)
        .map_err(|error| ApiError::internal("parse previous analysis", error))?;
    let log_data_id: i64 = sqlx::query_scalar("SELECT id FROM run_log_data WHERE run_id = ?")
        .bind(run_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| ApiError::internal("load run log data", error))?;

    let run_patch = &body.run;
    let gpu = patch_text_copy(&run_patch.gpu, &previous.gpu);
    let cpu = patch_text_copy(&run_patch.cpu, &previous.cpu);
    let driver = patch_text_copy(&run_patch.driver, &previous.driver);
    let mesa = patch_text_copy(&run_patch.mesa, &previous.mesa);
    let kernel = patch_text_copy(&run_patch.kernel, &previous.kernel);
    let runtime = patch_text_copy(&run_patch.runtime, &previous.runtime);
    let (resolution_width, resolution_height) = patch_resolution_copy(
        &run_patch.resolution,
        previous.resolution_width,
        previous.resolution_height,
    );
    let graphics_preset = patch_text_copy(&run_patch.graphics_preset, &previous.graphics_preset);
    let upscaler = patch_text_copy(&run_patch.upscaler, &previous.upscaler);
    let frame_generation = patch_text_copy(&run_patch.frame_generation, &previous.frame_generation);
    let ray_tracing = patch_text_copy(&run_patch.ray_tracing, &previous.ray_tracing);
    let scene = patch_text_copy(&run_patch.scene, &previous.scene);
    let target_fps = match run_patch.target_fps {
        None => previous.target_fps,
        Some(None) => None,
        Some(Some(value)) => Some(value),
    };
    let tester_notes = run_patch
        .tester_notes
        .as_deref()
        .map(str::trim)
        .map(str::to_string)
        .unwrap_or_else(|| previous.tester_notes.clone());

    let mut crashes = previous.crashes;
    let mut hangs = previous.hangs;
    let mut artifact_events = previous.artifact_events;
    let mut fidelity = previous.fidelity_rating;
    if let Some(patch) = &body.ratings {
        if let Some(value) = patch.crashes {
            crashes = value.map(i64::from);
        }
        if let Some(value) = patch.hangs {
            hangs = value.map(i64::from);
        }
        if let Some(value) = patch.artifact_events {
            artifact_events = value.map(i64::from);
        }
        if let Some(value) = patch.fidelity {
            fidelity = value.map(i64::from);
        }
    }

    let mut issues = Vec::new();
    let stability_values = (
        crashes.is_some(),
        hangs.is_some(),
        artifact_events.is_some(),
    );
    if stability_values != (false, false, false) && stability_values != (true, true, true) {
        for (present, path) in [
            (crashes.is_some(), "/ratings/crashes"),
            (hangs.is_some(), "/ratings/hangs"),
            (artifact_events.is_some(), "/ratings/artifact_events"),
        ] {
            if !present {
                issues.push(field_issue(
                    path,
                    "required",
                    "crashes, hangs and artifact_events must all be recorded together",
                ));
            }
        }
    }
    if let Some(value) = fidelity
        && !(1..=5).contains(&value)
    {
        issues.push(field_issue(
            "/ratings/fidelity",
            "invalid_value",
            "fidelity must be an integer from 1 to 5",
        ));
    }
    if !issues.is_empty() {
        return Err(ApiError::validation(issues));
    }

    let source = body.source.unwrap_or_else(|| "web".to_string());
    let now = now_ms();
    let revision_no = previous.revision_no + 1;
    let result = sqlx::query(
        "INSERT INTO run_revisions (run_id, revision_no, gpu, cpu, driver, mesa, kernel, runtime, \
            resolution_width, resolution_height, graphics_preset, upscaler, frame_generation, \
            ray_tracing, scene, tester_notes, target_fps, crashes, hangs, artifact_events, \
            fidelity_rating, reason, source, created_at_ms) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(run_id)
    .bind(revision_no)
    .bind(&gpu)
    .bind(&cpu)
    .bind(&driver)
    .bind(&mesa)
    .bind(&kernel)
    .bind(&runtime)
    .bind(resolution_width.map(i64::from))
    .bind(resolution_height.map(i64::from))
    .bind(&graphics_preset)
    .bind(&upscaler)
    .bind(&frame_generation)
    .bind(&ray_tracing)
    .bind(&scene)
    .bind(&tester_notes)
    .bind(target_fps)
    .bind(crashes)
    .bind(hangs)
    .bind(artifact_events)
    .bind(fidelity)
    .bind(&body.reason)
    .bind(&source)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|error| ApiError::internal("insert run revision", error))?;
    let revision_id = result.last_insert_rowid();

    let crashes_u32 = crashes.and_then(|value| u32::try_from(value).ok());
    let hangs_u32 = hangs.and_then(|value| u32::try_from(value).ok());
    let artifacts_u32 = artifact_events.and_then(|value| u32::try_from(value).ok());
    let fidelity_u8 = fidelity.and_then(|value| u8::try_from(value).ok());
    let score = score_run(
        &previous_document.metrics,
        &ScoreInputs {
            target_fps,
            ratings: RunRatings {
                crashes: crashes_u32,
                hangs: hangs_u32,
                artifact_events: artifacts_u32,
                fidelity_rating: fidelity_u8,
            },
        },
    );
    let document = crate::analysis::StoredAnalysis {
        metrics: previous_document.metrics,
        score,
    };
    let encoded = serde_json::to_string(&document)
        .map_err(|error| ApiError::internal("serialize revision analysis", error))?;
    sqlx::query(
        "INSERT INTO run_analyses (run_id, run_revision_id, log_data_id, metrics_version, \
            score_version, metrics_json, composite_score, confidence, present_weight, \
            measured_only_weight, computed_at_ms) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(run_id)
    .bind(revision_id)
    .bind(log_data_id)
    .bind(crate::metrics::METRICS_VERSION)
    .bind(crate::scoring::SCORE_VERSION)
    .bind(&encoded)
    .bind(document.score.composite_score)
    .bind(crate::util::confidence_key(document.score.confidence.level))
    .bind(document.score.present_weight)
    .bind(document.score.measured_only_weight)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|error| ApiError::internal("insert revision analysis", error))?;

    insert_activity(
        &mut tx,
        "run_revision",
        "run",
        Some(run_id),
        &format!("Run {run_id} revision {revision_no} created"),
        &source,
        Some(&body.reason),
        None,
    )
    .await?;
    tx.commit()
        .await
        .map_err(|error| ApiError::internal("commit run revision", error))?;

    let run = load_run(pool, run_id)
        .await?
        .ok_or_else(|| ApiError::internal("load revised run", "run missing"))?;
    Ok(run.to_json(false))
}

pub async fn create_game_record(
    pool: &SqlitePool,
    slug: &str,
    title: &str,
) -> Result<Value, ApiError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|error| ApiError::internal("begin game transaction", error))?;
    let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM games WHERE slug = ?")
        .bind(slug)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| ApiError::internal("lookup game slug", error))?;
    if exists.is_some() {
        return Err(ApiError::conflict(
            "duplicate_slug",
            format!("a game with slug '{slug}' already exists"),
        ));
    }
    let now = now_ms();
    let result = sqlx::query("INSERT INTO games (slug, title, created_at_ms) VALUES (?, ?, ?)")
        .bind(slug)
        .bind(title)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|error| ApiError::internal("create game", error))?;
    let id = result.last_insert_rowid();
    insert_activity(
        &mut tx,
        "game_created",
        "game",
        Some(id),
        &format!("Game '{title}' created"),
        "web",
        None,
        None,
    )
    .await?;
    tx.commit()
        .await
        .map_err(|error| ApiError::internal("commit game", error))?;
    Ok(json!({"id": id, "slug": slug, "title": title, "created_at_ms": now}))
}

pub async fn create_port_record(
    pool: &SqlitePool,
    game_id: Option<i64>,
    game_slug: Option<&str>,
    slug: &str,
    name: &str,
    repo_url: Option<&str>,
) -> Result<Value, ApiError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|error| ApiError::internal("begin port transaction", error))?;
    let game: Option<(i64, String, String)> = if let Some(id) = game_id {
        let row = sqlx::query("SELECT id, slug, title FROM games WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| ApiError::internal("load game for port", error))?;
        row.map(|row| (row.get("id"), row.get("slug"), row.get("title")))
    } else if let Some(slug) = game_slug {
        let row = sqlx::query("SELECT id, slug, title FROM games WHERE slug = ?")
            .bind(slug)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| ApiError::internal("load game by slug for port", error))?;
        row.map(|row| (row.get("id"), row.get("slug"), row.get("title")))
    } else {
        None
    };
    let Some((game_id, game_slug, _game_title)) = game else {
        return Err(ApiError::validation(vec![field_issue(
            "/game_id",
            "not_found",
            "selected game does not exist",
        )]));
    };
    let exists: Option<i64> =
        sqlx::query_scalar("SELECT id FROM ports WHERE game_id = ? AND slug = ?")
            .bind(game_id)
            .bind(slug)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| ApiError::internal("lookup port slug", error))?;
    if exists.is_some() {
        return Err(ApiError::conflict(
            "duplicate_slug",
            format!("a port with slug '{slug}' already exists for this game"),
        ));
    }
    let now = now_ms();
    let result = sqlx::query(
        "INSERT INTO ports (game_id, slug, name, repo_url, created_at_ms) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(game_id)
    .bind(slug)
    .bind(name)
    .bind(repo_url)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|error| ApiError::internal("create port", error))?;
    let id = result.last_insert_rowid();
    insert_activity(
        &mut tx,
        "port_created",
        "port",
        Some(id),
        &format!("Port '{name}' created"),
        "web",
        None,
        None,
    )
    .await?;
    tx.commit()
        .await
        .map_err(|error| ApiError::internal("commit port", error))?;
    Ok(json!({
        "id": id,
        "game_id": game_id,
        "game_slug": game_slug,
        "slug": slug,
        "name": name,
        "repo_url": repo_url,
        "created_at_ms": now,
    }))
}

pub async fn create_build_snapshot(
    pool: &SqlitePool,
    build_id: i64,
    body: crate::requests::SnapshotBody,
) -> Result<Value, ApiError> {
    let (reason, version, commit, date, source) = crate::requests::validate_snapshot(body)?;
    let mut tx = pool
        .begin()
        .await
        .map_err(|error| ApiError::internal("begin snapshot transaction", error))?;
    let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM builds WHERE id = ?")
        .bind(build_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| ApiError::internal("load build for snapshot", error))?;
    if exists.is_none() {
        return Err(ApiError::not_found("build", build_id));
    }
    let revision_id = next_build_revision(
        &mut tx,
        build_id,
        &version,
        commit.as_deref(),
        date.as_deref(),
        &reason,
        &source,
    )
    .await?;
    let revision_no: i64 =
        sqlx::query_scalar("SELECT revision_no FROM build_revisions WHERE id = ?")
            .bind(revision_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|error| ApiError::internal("load inserted snapshot", error))?;
    let now = now_ms();
    insert_activity(
        &mut tx,
        "build_snapshot",
        "build",
        Some(build_id),
        &format!("Build snapshot '{version}' added"),
        &source,
        Some(&reason),
        None,
    )
    .await?;
    tx.commit()
        .await
        .map_err(|error| ApiError::internal("commit snapshot", error))?;
    Ok(json!({
        "id": revision_id,
        "build_id": build_id,
        "revision_no": revision_no,
        "version": version,
        "commit": commit,
        "date": date,
        "reason": reason,
        "source": source,
        "created_at_ms": now,
    }))
}

pub async fn create_note_record(
    pool: &SqlitePool,
    build_id: i64,
    body: crate::requests::NoteBody,
) -> Result<Value, ApiError> {
    let (title, body_markdown, source) = crate::requests::validate_note(body)?;
    let mut tx = pool
        .begin()
        .await
        .map_err(|error| ApiError::internal("begin note transaction", error))?;
    let port_id: Option<i64> = sqlx::query_scalar("SELECT port_id FROM builds WHERE id = ?")
        .bind(build_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| ApiError::internal("load build for note", error))?;
    let Some(port_id) = port_id else {
        return Err(ApiError::not_found("build", build_id));
    };
    let now = now_ms();
    let result = sqlx::query(
        "INSERT INTO notes (port_id, build_id, title, body_markdown, created_at_ms, source) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(port_id)
    .bind(build_id)
    .bind(&title)
    .bind(&body_markdown)
    .bind(now)
    .bind(&source)
    .execute(&mut *tx)
    .await
    .map_err(|error| ApiError::internal("create note", error))?;
    let id = result.last_insert_rowid();
    insert_activity(
        &mut tx,
        "note_created",
        "note",
        Some(id),
        &format!("Note '{title}' added to build {build_id}"),
        &source,
        None,
        None,
    )
    .await?;
    tx.commit()
        .await
        .map_err(|error| ApiError::internal("commit note", error))?;
    Ok(json!({
        "id": id,
        "port_id": port_id,
        "build_id": build_id,
        "title": title,
        "body_markdown": body_markdown,
        "body_html": crate::markdown::render_markdown(&body_markdown),
        "created_at_ms": now,
        "source": source,
    }))
}

pub async fn notes_json(pool: &SqlitePool, build_id: i64) -> Result<Value, ApiError> {
    Ok(json!(notes_for_build(pool, build_id).await?))
}
