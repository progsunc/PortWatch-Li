//! HTTP handlers for the Phase 2 server.

use std::collections::{BTreeSet, HashSet};

use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};
use sqlx::Row;

use crate::app::AppState;
use crate::comparability::{ComparabilityField, compare_runs};
use crate::comparison::{ComparisonOutcome, compare_tagged_f64};
use crate::error::{ApiError, field_issue};
use crate::imports::{
    UploadOutcome, complete_import, create_build_snapshot, create_game_record, create_note_record,
    create_port_record, create_run_revision, get_import_json, list_imports_json, upload_log,
};
use crate::method::method_document;
use crate::metrics::RunMetrics;
use crate::model::{MetricMethod, Tagged};
use crate::repo::{LoadedRun, build_to_json, load_build, load_run};
use crate::requests::{
    CompleteImportBody, CreateGameBody, CreatePortBody, NoteBody, RevisionBody, SnapshotBody,
    parse_complete_body, parse_json_body, parse_positive_id, parse_revision_body,
    validate_complete, validate_create_game, validate_create_port, validate_revision,
};
use crate::run_series::{
    DEFAULT_POINTS, MAX_POINTS, MIN_POINTS, aggregate_series_payload, build_series_payload,
};
use crate::series::decode_series;
use crate::util::{parse_query, query_first};

const JSON_BODY_LIMIT: usize = 4 * 1024 * 1024;

async fn read_body_limited(request: Request, limit: usize) -> Result<Bytes, ApiError> {
    if let Some(length) = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        && length > limit as u64
    {
        return Err(ApiError::payload_too_large(format!(
            "request body exceeds the configured limit of {limit} bytes"
        )));
    }
    match axum::body::to_bytes(request.into_body(), limit).await {
        Ok(bytes) => Ok(bytes),
        Err(error) => {
            let message = error.to_string().to_ascii_lowercase();
            if message.contains("limit") || message.contains("large") || message.contains("exceed")
            {
                Err(ApiError::payload_too_large(format!(
                    "request body exceeds the configured limit of {limit} bytes"
                )))
            } else {
                Err(ApiError::bad_request(
                    "invalid_body",
                    "request body could not be read",
                ))
            }
        }
    }
}

async fn read_json<T: for<'de> serde::Deserialize<'de>>(
    request: Request,
    limit: usize,
) -> Result<T, ApiError> {
    let bytes = read_body_limited(request, limit).await?;
    parse_json_body(&bytes)
}

fn query_from(request: &Request) -> Result<Vec<(String, String)>, ApiError> {
    parse_query(request.uri().query()).map_err(|message| {
        ApiError::validation(vec![field_issue("/query", "invalid_query", message)])
    })
}

pub async fn fallback_not_found() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "not_found", "route not found")
}

pub async fn fallback_method_not_allowed() -> ApiError {
    ApiError::method_not_allowed()
}

// ---------------------------------------------------------------------------
// Imports
// ---------------------------------------------------------------------------

pub async fn post_import(
    State(state): State<AppState>,
    request: Request,
) -> Result<Response, ApiError> {
    let query = query_from(&request)?;
    let raw_filename = query_first(&query, "filename").unwrap_or_default();
    let limit = state.config.max_upload_bytes();
    let bytes = read_body_limited(request, limit).await?;
    match upload_log(&state.pool, &bytes, &raw_filename).await? {
        UploadOutcome::Staged(value) => Ok((StatusCode::CREATED, Json(value)).into_response()),
        UploadOutcome::Duplicate(value) => Ok(Json(value).into_response()),
    }
}

pub async fn get_imports(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    Ok(Json(list_imports_json(&state.pool).await?))
}

pub async fn get_import(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let id = parse_positive_id(&id, "/id")?;
    match get_import_json(&state.pool, id).await? {
        Some(value) => Ok(Json(value)),
        None => Err(ApiError::not_found("import", id)),
    }
}

pub async fn post_complete_import(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Result<Response, ApiError> {
    let id = parse_positive_id(&id, "/id")?;
    let bytes = read_body_limited(request, JSON_BODY_LIMIT).await?;
    let body: CompleteImportBody = parse_complete_body(&bytes)?;
    let validated = validate_complete(body)?;
    let value = complete_import(&state.pool, id, validated).await?;
    Ok((StatusCode::CREATED, Json(value)).into_response())
}

// ---------------------------------------------------------------------------
// Catalogue writes
// ---------------------------------------------------------------------------

pub async fn post_game(
    State(state): State<AppState>,
    request: Request,
) -> Result<Response, ApiError> {
    let body: CreateGameBody = read_json(request, JSON_BODY_LIMIT).await?;
    let (slug, title) = validate_create_game(body)?;
    let value = create_game_record(&state.pool, &slug, &title).await?;
    Ok((StatusCode::CREATED, Json(value)).into_response())
}

pub async fn post_port(
    State(state): State<AppState>,
    request: Request,
) -> Result<Response, ApiError> {
    let body: CreatePortBody = read_json(request, JSON_BODY_LIMIT).await?;
    let (game_id, game_slug, slug, name, repo_url) = validate_create_port(body)?;
    let value = create_port_record(
        &state.pool,
        game_id,
        game_slug.as_deref(),
        &slug,
        &name,
        repo_url.as_deref(),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(value)).into_response())
}

pub async fn post_build_snapshot(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Result<Response, ApiError> {
    let id = parse_positive_id(&id, "/id")?;
    let body: SnapshotBody = read_json(request, JSON_BODY_LIMIT).await?;
    let value = create_build_snapshot(&state.pool, id, body).await?;
    Ok((StatusCode::CREATED, Json(value)).into_response())
}

pub async fn post_build_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Result<Response, ApiError> {
    let id = parse_positive_id(&id, "/id")?;
    let body: NoteBody = read_json(request, JSON_BODY_LIMIT).await?;
    let value = create_note_record(&state.pool, id, body).await?;
    Ok((StatusCode::CREATED, Json(value)).into_response())
}

pub async fn post_run_revision(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Result<Response, ApiError> {
    let id = parse_positive_id(&id, "/id")?;
    let bytes = read_body_limited(request, JSON_BODY_LIMIT).await?;
    let body: RevisionBody = parse_revision_body(&bytes)?;
    let validated = validate_revision(body)?;
    let value = create_run_revision(&state.pool, id, validated).await?;
    Ok((StatusCode::CREATED, Json(value)).into_response())
}

// ---------------------------------------------------------------------------
// Reads
// ---------------------------------------------------------------------------

pub async fn get_overview(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let pool = &state.pool;
    let games: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM games")
        .fetch_one(pool)
        .await
        .map_err(|error| ApiError::internal("overview games", error))?;
    let ports: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ports")
        .fetch_one(pool)
        .await
        .map_err(|error| ApiError::internal("overview ports", error))?;
    let builds: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM builds")
        .fetch_one(pool)
        .await
        .map_err(|error| ApiError::internal("overview builds", error))?;
    let runs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM runs")
        .fetch_one(pool)
        .await
        .map_err(|error| ApiError::internal("overview runs", error))?;
    let notes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notes")
        .fetch_one(pool)
        .await
        .map_err(|error| ApiError::internal("overview notes", error))?;
    let staged_imports: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM imports WHERE status = 'staged'")
            .fetch_one(pool)
            .await
            .map_err(|error| ApiError::internal("overview staged", error))?;
    let rejected_imports: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM imports WHERE status = 'rejected'")
            .fetch_one(pool)
            .await
            .map_err(|error| ApiError::internal("overview rejected", error))?;
    let total_imports: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM imports")
        .fetch_one(pool)
        .await
        .map_err(|error| ApiError::internal("overview imports", error))?;

    let build_ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM builds ORDER BY id ASC")
        .fetch_all(pool)
        .await
        .map_err(|error| ApiError::internal("overview build ids", error))?;
    let mut verified_builds = 0u32;
    let mut unverified_builds = 0u32;
    for build_id in &build_ids {
        match load_build(pool, *build_id).await? {
            Some(build) if build.verified() => verified_builds += 1,
            Some(_) => unverified_builds += 1,
            None => {}
        }
    }
    let run_ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM runs ORDER BY id DESC LIMIT 5")
        .fetch_all(pool)
        .await
        .map_err(|error| ApiError::internal("overview recent runs", error))?;
    let mut recent_runs = Vec::new();
    for run_id in run_ids {
        if let Some(run) = load_run(pool, run_id).await? {
            let representative = load_build(pool, run.build_id)
                .await?
                .map(|build| build.representative_run_id() == Some(run.id))
                .unwrap_or(false);
            recent_runs.push(run.summary_json(representative));
        }
    }
    let activity = load_activity(pool, None, 10).await?;

    Ok(Json(json!({
        "counts": {
            "games": games,
            "ports": ports,
            "builds": builds,
            "runs": runs,
            "notes": notes,
            "imports": total_imports,
            "staged_imports": staged_imports,
            "rejected_imports": rejected_imports,
        },
        "verified_builds": verified_builds,
        "unverified_builds": unverified_builds,
        "recent_runs": recent_runs,
        "recent_activity": activity["items"],
    })))
}

pub async fn get_games(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let rows = sqlx::query(
        "SELECT g.id, g.slug, g.title, g.created_at_ms, \
                (SELECT COUNT(*) FROM ports p WHERE p.game_id = g.id) AS port_count \
         FROM games g ORDER BY g.title COLLATE NOCASE ASC, g.id ASC",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|error| ApiError::internal("list games", error))?;
    let games: Vec<Value> = rows
        .iter()
        .map(|row| {
            json!({
                "id": row.get::<i64, _>("id"),
                "slug": row.get::<String, _>("slug"),
                "title": row.get::<String, _>("title"),
                "created_at_ms": row.get::<i64, _>("created_at_ms"),
                "port_count": row.get::<i64, _>("port_count"),
            })
        })
        .collect();
    Ok(Json(json!({"games": games})))
}

pub async fn get_builds(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM builds ORDER BY id ASC")
        .fetch_all(&state.pool)
        .await
        .map_err(|error| ApiError::internal("list builds", error))?;
    let mut builds = Vec::new();
    for id in ids {
        if let Some(build) = load_build(&state.pool, id).await? {
            builds.push(build_to_json(&state.pool, &build, false).await?);
        }
    }
    Ok(Json(json!({"builds": builds})))
}

pub async fn get_build(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let id = parse_positive_id(&id, "/id")?;
    let build = load_build(&state.pool, id)
        .await?
        .ok_or_else(|| ApiError::not_found("build", id))?;
    Ok(Json(build_to_json(&state.pool, &build, true).await?))
}

pub async fn get_run(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let id = parse_positive_id(&id, "/id")?;
    let run = load_run(&state.pool, id)
        .await?
        .ok_or_else(|| ApiError::not_found("run", id))?;
    let representative = load_build(&state.pool, run.build_id)
        .await?
        .map(|build| build.representative_run_id() == Some(id))
        .unwrap_or(false);
    Ok(Json(run.to_json(representative)))
}

// ---------------------------------------------------------------------------
// Activity
// ---------------------------------------------------------------------------

async fn load_activity(
    pool: &sqlx::SqlitePool,
    before: Option<i64>,
    limit: i64,
) -> Result<Value, ApiError> {
    let rows = sqlx::query(
        "SELECT id, occurred_at_ms, kind, entity_type, entity_id, summary, source, reason, detail_json \
         FROM activity WHERE (? IS NULL OR id < ?) ORDER BY occurred_at_ms DESC, id DESC LIMIT ?",
    )
    .bind(before)
    .bind(before)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(|error| ApiError::internal("list activity", error))?;
    let items: Vec<Value> = rows
        .iter()
        .map(|row| {
            let detail_json: Option<String> = row.get("detail_json");
            let detail = detail_json
                .as_deref()
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .unwrap_or(Value::Null);
            json!({
                "id": row.get::<i64, _>("id"),
                "occurred_at_ms": row.get::<i64, _>("occurred_at_ms"),
                "kind": row.get::<String, _>("kind"),
                "entity_type": row.get::<String, _>("entity_type"),
                "entity_id": row.get::<Option<i64>, _>("entity_id"),
                "summary": row.get::<String, _>("summary"),
                "source": row.get::<String, _>("source"),
                "reason": row.get::<Option<String>, _>("reason"),
                "detail": detail,
            })
        })
        .collect();
    let next_before = if items.len() as i64 == limit {
        items
            .last()
            .and_then(|item| item.get("id"))
            .and_then(Value::as_i64)
    } else {
        None
    };
    Ok(json!({"items": items, "next_before": next_before}))
}

pub async fn get_activity(
    State(state): State<AppState>,
    request: Request,
) -> Result<Json<Value>, ApiError> {
    let query = query_from(&request)?;
    let before = match query_first(&query, "before") {
        None => None,
        Some(text) if text.trim().is_empty() => None,
        Some(text) => Some(parse_positive_id(text.trim(), "/before")?),
    };
    let limit = match query_first(&query, "limit") {
        None => 50i64,
        Some(text) if text.trim().is_empty() => 50,
        Some(text) => {
            let parsed: i64 = text.trim().parse().map_err(|_| {
                ApiError::validation(vec![field_issue(
                    "/limit",
                    "invalid_value",
                    "limit must be a positive integer",
                )])
            })?;
            if parsed <= 0 || parsed > 200 {
                return Err(ApiError::validation(vec![field_issue(
                    "/limit",
                    "invalid_value",
                    "limit must be between 1 and 200",
                )]));
            }
            parsed
        }
    };
    Ok(Json(load_activity(&state.pool, before, limit).await?))
}

pub async fn get_method() -> Json<Value> {
    Json(method_document())
}

// ---------------------------------------------------------------------------
// Compare
// ---------------------------------------------------------------------------

fn parse_compare_slots(text: &str) -> Result<Vec<(String, i64)>, ApiError> {
    let mut slots = Vec::new();
    for raw in text.split(',') {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((kind, id_text)) = trimmed.split_once(':') else {
            return Err(ApiError::validation(vec![field_issue(
                "/ids",
                "invalid_value",
                "each id must look like run:12 or build:5",
            )]));
        };
        let kind = kind.trim();
        if kind != "run" && kind != "build" {
            return Err(ApiError::validation(vec![field_issue(
                "/ids",
                "invalid_value",
                "slot type must be 'run' or 'build'",
            )]));
        }
        let id: i64 = id_text.trim().parse().map_err(|_| {
            ApiError::validation(vec![field_issue(
                "/ids",
                "invalid_value",
                "slot id must be a positive integer",
            )])
        })?;
        if id <= 0 {
            return Err(ApiError::validation(vec![field_issue(
                "/ids",
                "invalid_value",
                "slot id must be a positive integer",
            )]));
        }
        slots.push((kind.to_string(), id));
    }
    if !(2..=4).contains(&slots.len()) {
        return Err(ApiError::validation(vec![field_issue(
            "/ids",
            "invalid_value",
            "between two and four slots are required, for example ids=run:12,build:5",
        )]));
    }
    Ok(slots)
}

fn opt_tagged(value: &Option<Tagged<f64>>) -> Option<Tagged<f64>> {
    value.clone()
}

fn opt_tagged_u64(value: &Option<Tagged<u64>>) -> Option<Tagged<f64>> {
    value
        .as_ref()
        .map(|tagged| Tagged::new(tagged.value as f64, tagged.method))
}

pub(crate) struct MetricEntry {
    pub(crate) key: &'static str,
    pub(crate) label: &'static str,
    pub(crate) unit: &'static str,
    pub(crate) value: Option<Tagged<f64>>,
}

pub(crate) fn metric_entries(metrics: &RunMetrics) -> Vec<MetricEntry> {
    vec![
        MetricEntry {
            key: "average_fps",
            label: "Average FPS",
            unit: "fps",
            value: opt_tagged(&metrics.average_fps),
        },
        MetricEntry {
            key: "fps_column_mean",
            label: "FPS column mean",
            unit: "fps",
            value: opt_tagged(&metrics.fps_column_mean),
        },
        MetricEntry {
            key: "one_percent_low_fps",
            label: "1% low",
            unit: "fps",
            value: opt_tagged(&metrics.one_percent_low_fps),
        },
        MetricEntry {
            key: "point_one_percent_low_fps",
            label: "0.1% low",
            unit: "fps",
            value: opt_tagged(&metrics.point_one_percent_low_fps),
        },
        MetricEntry {
            key: "frametime_p50_ms",
            label: "Frametime p50",
            unit: "ms",
            value: opt_tagged(&metrics.frametime_p50_ms),
        },
        MetricEntry {
            key: "frametime_p95_ms",
            label: "Frametime p95",
            unit: "ms",
            value: opt_tagged(&metrics.frametime_p95_ms),
        },
        MetricEntry {
            key: "frametime_p99_ms",
            label: "Frametime p99",
            unit: "ms",
            value: opt_tagged(&metrics.frametime_p99_ms),
        },
        MetricEntry {
            key: "stutter_count",
            label: "Stutter count",
            unit: "frames",
            value: opt_tagged_u64(&metrics.stutter_count),
        },
        MetricEntry {
            key: "frametime_variance_ms2",
            label: "Frametime variance",
            unit: "ms^2",
            value: opt_tagged(&metrics.frametime_variance_ms2),
        },
        MetricEntry {
            key: "frame_count",
            label: "Per-frame rows",
            unit: "frames",
            value: opt_tagged_u64(&metrics.frame_count),
        },
        MetricEntry {
            key: "reported_total_frames",
            label: "Reported total frames",
            unit: "frames",
            value: opt_tagged_u64(&metrics.reported_total_frames),
        },
        MetricEntry {
            key: "duration_s",
            label: "Run duration",
            unit: "s",
            value: opt_tagged(&metrics.duration_s),
        },
        MetricEntry {
            key: "frames_over_1s",
            label: "Frames over 1 s",
            unit: "frames",
            value: opt_tagged_u64(&metrics.frames_over_1s),
        },
        MetricEntry {
            key: "longest_stall_ms",
            label: "Longest stall",
            unit: "ms",
            value: opt_tagged(&metrics.longest_stall_ms),
        },
        MetricEntry {
            key: "avg_cpu_load_pct",
            label: "Average CPU load",
            unit: "%",
            value: opt_tagged(&metrics.avg_cpu_load_pct),
        },
        MetricEntry {
            key: "avg_gpu_load_pct",
            label: "Average GPU load",
            unit: "%",
            value: opt_tagged(&metrics.avg_gpu_load_pct),
        },
        MetricEntry {
            key: "vram_peak_gib",
            label: "VRAM peak",
            unit: "GiB",
            value: opt_tagged(&metrics.vram_peak_gib),
        },
        MetricEntry {
            key: "ram_peak_gib",
            label: "RAM peak",
            unit: "GiB",
            value: opt_tagged(&metrics.ram_peak_gib),
        },
        MetricEntry {
            key: "cpu_temp_peak_c",
            label: "CPU temperature peak",
            unit: "degC",
            value: opt_tagged(&metrics.cpu_temp_peak_c),
        },
        MetricEntry {
            key: "gpu_temp_peak_c",
            label: "GPU temperature peak",
            unit: "degC",
            value: opt_tagged(&metrics.gpu_temp_peak_c),
        },
        MetricEntry {
            key: "gpu_core_clock_avg_mhz",
            label: "GPU core clock (mean)",
            unit: "MHz",
            value: opt_tagged(&metrics.gpu_core_clock_avg_mhz),
        },
        MetricEntry {
            key: "gpu_core_clock_peak_mhz",
            label: "GPU core clock (peak)",
            unit: "MHz",
            value: opt_tagged(&metrics.gpu_core_clock_peak_mhz),
        },
        MetricEntry {
            key: "gpu_mem_clock_avg_mhz",
            label: "GPU memory clock (mean)",
            unit: "MHz",
            value: opt_tagged(&metrics.gpu_mem_clock_avg_mhz),
        },
        MetricEntry {
            key: "gpu_mem_clock_peak_mhz",
            label: "GPU memory clock (peak)",
            unit: "MHz",
            value: opt_tagged(&metrics.gpu_mem_clock_peak_mhz),
        },
        MetricEntry {
            key: "cpu_clock_avg_mhz",
            label: "CPU clock (mean)",
            unit: "MHz",
            value: opt_tagged(&metrics.cpu_clock_avg_mhz),
        },
        MetricEntry {
            key: "cpu_clock_peak_mhz",
            label: "CPU clock (peak)",
            unit: "MHz",
            value: opt_tagged(&metrics.cpu_clock_peak_mhz),
        },
    ]
}

fn comparison_map(left: &RunMetrics, right: &RunMetrics) -> Result<(Value, bool), ApiError> {
    let left_entries = metric_entries(left);
    let right_entries = metric_entries(right);
    let mut map = Map::new();
    let mut any_method_differs = false;
    for (left_entry, right_entry) in left_entries.iter().zip(right_entries.iter()) {
        let comparison = compare_tagged_f64(left_entry.value.as_ref(), right_entry.value.as_ref());
        if comparison.method_differs {
            any_method_differs = true;
        }
        let value = serde_json::to_value(&comparison)
            .map_err(|error| ApiError::internal("serialize comparison", error))?;
        map.insert(left_entry.key.to_string(), value);
    }
    Ok((Value::Object(map), any_method_differs))
}

fn metric_rows(slots: &[LoadedRun]) -> Result<Value, ApiError> {
    let per_slot: Vec<Vec<MetricEntry>> = slots
        .iter()
        .map(|run| metric_entries(&run.latest().analysis.document.metrics))
        .collect();
    let slot_count = slots.len();
    let mut rows = Vec::with_capacity(per_slot[0].len());
    for metric_index in 0..per_slot[0].len() {
        let spec = &per_slot[0][metric_index];
        let mut methods = HashSet::new();
        let mut values = Vec::with_capacity(slot_count);
        for (slot, entries) in per_slot.iter().enumerate() {
            let entry = &entries[metric_index];
            if let Some(tagged) = &entry.value {
                methods.insert(tagged.method);
            }
            values.push(json!({
                "slot": slot,
                "value": entry.value.as_ref().map(|tagged| tagged.value),
                "method": entry.value.as_ref().map(|tagged| tagged.method),
            }));
        }
        let row_method_differs = methods.len() > 1;
        let mut deltas = Vec::new();
        for to in 1..slot_count {
            let left = per_slot[0][metric_index].value.as_ref();
            let right = per_slot[to][metric_index].value.as_ref();
            let mut comparison = compare_tagged_f64(left, right);
            if row_method_differs && left.is_some() && right.is_some() {
                comparison.method_differs = true;
                comparison.outcome = ComparisonOutcome::MethodDiffers;
                comparison.delta = None;
                comparison.delta_percent = None;
            }
            let mut value = serde_json::to_value(&comparison)
                .map_err(|error| ApiError::internal("serialize metric comparison", error))?;
            value["from_slot"] = json!(0);
            value["to_slot"] = json!(to);
            deltas.push(value);
        }
        rows.push(json!({
            "id": spec.key,
            "label": spec.label,
            "unit": spec.unit,
            "method_differs": row_method_differs,
            "values": values,
            "deltas": deltas,
        }));
    }
    Ok(Value::Array(rows))
}

fn slot_methods(run: &LoadedRun) -> HashSet<MetricMethod> {
    metric_entries(&run.latest().analysis.document.metrics)
        .into_iter()
        .filter_map(|entry| entry.value.map(|tagged| tagged.method))
        .collect()
}

fn present_leaf_set(run: &LoadedRun) -> BTreeSet<&'static str> {
    run.latest()
        .analysis
        .document
        .score
        .leaves
        .iter()
        .filter(|leaf| leaf.present)
        .map(|leaf| leaf.id.key())
        .collect()
}

fn score_delta_outcome(
    from: Option<f64>,
    to: Option<f64>,
    same_method: bool,
) -> (&'static str, Option<f64>) {
    if !same_method {
        return ("method_differs", None);
    }
    match (from, to) {
        (Some(from), Some(to)) => ("delta", Some(to - from)),
        _ => ("missing", None),
    }
}

fn score_comparison(slots: &[LoadedRun], same_method: bool) -> Value {
    let reports: Vec<&crate::scoring::ScoreReport> = slots
        .iter()
        .map(|run| &run.latest().analysis.document.score)
        .collect();
    let slot_count = slots.len();

    let composite_slots: Vec<Value> = reports
        .iter()
        .enumerate()
        .map(|(slot, report)| {
            json!({
                "slot": slot,
                "run_id": slots[slot].id,
                "score": report.composite_score,
            })
        })
        .collect();
    let mut composite_deltas = Vec::new();
    for to in 1..slot_count {
        let (outcome, delta) = score_delta_outcome(
            reports[0].composite_score,
            reports[to].composite_score,
            same_method,
        );
        composite_deltas.push(json!({
            "from_slot": 0,
            "to_slot": to,
            "from_run_id": slots[0].id,
            "to_run_id": slots[to].id,
            "delta": delta,
            "outcome": outcome,
        }));
    }
    let left_score = reports[0].composite_score;
    let right_score = reports[1].composite_score;
    let composite_delta = composite_deltas
        .first()
        .and_then(|value| value.get("delta"))
        .cloned()
        .unwrap_or(Value::Null);

    let component_count = reports[0].components.len();
    let mut components = Vec::with_capacity(component_count);
    for component_index in 0..component_count {
        let first = &reports[0].components[component_index];
        let component_slots: Vec<Value> = reports
            .iter()
            .enumerate()
            .map(|(slot, report)| {
                let component = &report.components[component_index];
                json!({
                    "slot": slot,
                    "run_id": slots[slot].id,
                    "score": component.score,
                    "present_weight": component.present_weight,
                })
            })
            .collect();
        let mut deltas = Vec::new();
        for to in 1..slot_count {
            let (outcome, delta) = score_delta_outcome(
                reports[0].components[component_index].score,
                reports[to].components[component_index].score,
                same_method,
            );
            deltas.push(json!({
                "from_slot": 0,
                "to_slot": to,
                "from_run_id": slots[0].id,
                "to_run_id": slots[to].id,
                "delta": delta,
                "outcome": outcome,
            }));
        }
        components.push(json!({
            "id": first.id.key(),
            "label": first.label,
            "nominal_weight": first.nominal_weight,
            "slots": component_slots,
            "deltas": deltas,
        }));
    }

    let leaf_count = reports[0].leaves.len();
    let mut leaves = Vec::with_capacity(leaf_count);
    for leaf_index in 0..leaf_count {
        let first = &reports[0].leaves[leaf_index];
        let leaf_id = first.id;
        let leaf_slots: Vec<Value> = reports
            .iter()
            .enumerate()
            .map(|(slot, report)| {
                let leaf = &report.leaves[leaf_index];
                json!({
                    "slot": slot,
                    "run_id": slots[slot].id,
                    "present": leaf.present,
                    "score": leaf.score,
                    "contribution": leaf.contribution,
                    "evidence": leaf.evidence,
                    "evidence_label": leaf.evidence_label,
                    "reason": leaf.reason,
                })
            })
            .collect();
        let mut deltas = Vec::new();
        for to in 1..slot_count {
            let from_leaf = &reports[0].leaves[leaf_index];
            let to_leaf = &reports[to].leaves[leaf_index];
            let (outcome, delta) = score_delta_outcome(from_leaf.score, to_leaf.score, same_method);
            let contribution_delta = match (from_leaf.contribution, to_leaf.contribution) {
                (Some(from), Some(to)) if same_method => Some(to - from),
                _ => None,
            };
            deltas.push(json!({
                "from_slot": 0,
                "to_slot": to,
                "from_run_id": slots[0].id,
                "to_run_id": slots[to].id,
                "delta": delta,
                "contribution_delta": contribution_delta,
                "outcome": outcome,
            }));
        }
        leaves.push(json!({
            "id": leaf_id.key(),
            "component": first.component.key(),
            "label": first.label,
            "nominal_weight": first.nominal_weight,
            "slots": leaf_slots,
            "deltas": deltas,
        }));
    }

    json!({
        "same_method": same_method,
        "composite_score": {
            "left": left_score,
            "right": right_score,
            "delta": composite_delta,
            "slots": composite_slots,
            "deltas": composite_deltas,
        },
        "components": components,
        "leaves": leaves,
    })
}

async fn resolve_compare_slot(
    state: &AppState,
    kind: &str,
    id: i64,
) -> Result<(LoadedRun, Option<i64>), ApiError> {
    if kind == "run" {
        let run = load_run(&state.pool, id)
            .await?
            .ok_or_else(|| ApiError::not_found("run", id))?;
        let build_id = Some(run.build_id);
        Ok((run, build_id))
    } else {
        let build = load_build(&state.pool, id)
            .await?
            .ok_or_else(|| ApiError::not_found("build", id))?;
        let representative = build.representative_run().cloned().ok_or_else(|| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "no_representative_run",
                format!("build {id} has no runs to compare"),
            )
        })?;
        Ok((representative, Some(id)))
    }
}

fn field_key(field: ComparabilityField) -> String {
    serde_json::to_value(field)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_else(|| "unknown".to_string())
}

pub async fn get_compare(
    State(state): State<AppState>,
    request: Request,
) -> Result<Json<Value>, ApiError> {
    let query = query_from(&request)?;
    let ids_text = query_first(&query, "ids").ok_or_else(|| {
        ApiError::validation(vec![field_issue(
            "/ids",
            "required",
            "ids query parameter is required, for example ids=run:12,build:5",
        )])
    })?;
    let slots = parse_compare_slots(&ids_text)?;
    let mut runs = Vec::with_capacity(slots.len());
    let mut build_slots = Vec::with_capacity(slots.len());
    for (kind, id) in &slots {
        let (run, build_slot) = resolve_compare_slot(&state, kind, *id).await?;
        runs.push(run);
        build_slots.push(build_slot);
    }

    let fields: Vec<_> = runs.iter().map(|run| run.comparability_fields()).collect();
    let mut blocking_differences = Vec::new();
    let mut warnings = Vec::new();
    let mut seen_blocking: HashSet<ComparabilityField> = HashSet::new();
    let mut seen_warnings: HashSet<ComparabilityField> = HashSet::new();
    for index in 1..runs.len() {
        let report = compare_runs(&fields[0], &fields[index]);
        for difference in report.blocking_differences {
            if seen_blocking.insert(difference.field) {
                blocking_differences.push(difference);
            }
        }
        for difference in report.warnings {
            if seen_warnings.insert(difference.field) {
                warnings.push(difference);
            }
        }
    }
    let comparable = blocking_differences.is_empty();

    let (legacy_metrics, legacy_method_differs) = comparison_map(
        &runs[0].latest().analysis.document.metrics,
        &runs[1].latest().analysis.document.metrics,
    )?;
    let metric_rows_value = metric_rows(&runs)?;

    let slot_method_sets: Vec<HashSet<MetricMethod>> = runs.iter().map(slot_methods).collect();
    let method_union: HashSet<MetricMethod> = slot_method_sets
        .iter()
        .flat_map(|set| set.iter().copied())
        .collect();
    let all_same_method = method_union.len() == 1
        && slot_method_sets
            .iter()
            .all(|set| set.len() == 1 && set.is_subset(&method_union));
    let method_differs = !all_same_method || legacy_method_differs;

    let leaf_sets: Vec<BTreeSet<&'static str>> = runs.iter().map(present_leaf_set).collect();
    let same_leaf_sets = leaf_sets.iter().all(|leaf_set| leaf_set == &leaf_sets[0]);

    let scores = score_comparison(&runs, all_same_method);

    let mut winner = Value::Null;
    let mut winner_run_id = Value::Null;
    let mut winner_reason: Option<String> = None;
    if !comparable {
        let names: Vec<String> = blocking_differences
            .iter()
            .map(|difference| field_key(difference.field))
            .collect();
        winner_reason = Some(format!("not comparable: {}", names.join(", ")));
    } else if !all_same_method {
        winner_reason = Some("different measurement methods".to_string());
    } else if !same_leaf_sets {
        winner_reason = Some("different evidence sets".to_string());
    } else {
        let composites: Vec<Option<f64>> = runs
            .iter()
            .map(|run| run.latest().analysis.document.score.composite_score)
            .collect();
        if composites.iter().any(Option::is_none) {
            winner_reason = Some("composite score missing".to_string());
        } else {
            let values: Vec<f64> = composites.into_iter().flatten().collect();
            let maximum = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let tolerance = f64::EPSILON * maximum.abs().max(1.0) * 16.0;
            let winners: Vec<usize> = values
                .iter()
                .enumerate()
                .filter(|(_, value)| (**value - maximum).abs() <= tolerance)
                .map(|(index, _)| index)
                .collect();
            if winners.len() != 1 {
                winner_reason = Some("tied composite score".to_string());
            } else {
                let index = winners[0];
                winner = json!({
                    "slot": index,
                    "slot_id": format!("{}:{}", slots[index].0, slots[index].1),
                    "run_id": runs[index].id,
                    "composite_score": maximum,
                });
                winner_run_id = json!(runs[index].id);
            }
        }
    }

    let slot_json =
        |slot: usize, requested: &(String, i64), build_slot: Option<i64>, run: &LoadedRun| {
            let latest = run.latest();
            json!({
                "slot": slot,
                "requested": {"type": requested.0, "id": requested.1},
                "resolved_from_build_id": build_slot,
                "resolved_run_id": run.id,
                "run_id": run.id,
                "build_id": run.build_id,
                "game": {"id": run.game_id, "slug": run.game_slug, "title": run.game_title},
                "confidence": latest.analysis.document.score.confidence,
                "composite_score": latest.analysis.document.score.composite_score,
                "verified": run.verified(),
                "revision": latest.revision.to_json(),
                "metrics": latest.analysis.document.metrics,
                "score": latest.analysis.document.score,
            })
        };

    let blocking_fields: Vec<Value> = blocking_differences
        .iter()
        .map(|difference| {
            json!({
                "field": difference.field,
                "label": difference.label,
                "tier": difference.tier,
                "left": difference.left,
                "right": difference.right,
                "reason": difference.reason,
            })
        })
        .collect();
    let warning_fields: Vec<Value> = warnings
        .iter()
        .map(|difference| {
            json!({
                "field": difference.field,
                "label": difference.label,
                "tier": difference.tier,
                "left": difference.left,
                "right": difference.right,
                "reason": difference.reason,
            })
        })
        .collect();

    let slots_json: Vec<Value> = slots
        .iter()
        .enumerate()
        .map(|(index, requested)| slot_json(index, requested, build_slots[index], &runs[index]))
        .collect();

    Ok(Json(json!({
        "slots": slots_json,
        "comparable": comparable,
        "blocking_differences": blocking_fields,
        "warnings": warning_fields,
        "mismatched_blocking": blocking_differences.iter().map(|d| d.field).collect::<Vec<_>>(),
        "mismatched_warnings": warnings.iter().map(|d| d.field).collect::<Vec<_>>(),
        "method_differs": method_differs,
        "metrics": legacy_metrics,
        "metric_rows": metric_rows_value,
        "scores": scores,
        "winner": winner,
        "winner_run_id": winner_run_id,
        "winner_reason": winner_reason,
    })))
}

pub async fn get_run_series(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Result<Json<Value>, ApiError> {
    let id = parse_positive_id(&id, "/id")?;
    let query = query_from(&request)?;
    let points = match query_first(&query, "points") {
        None => DEFAULT_POINTS,
        Some(text) if text.trim().is_empty() => DEFAULT_POINTS,
        Some(text) => {
            let parsed: i64 = text.trim().parse().map_err(|_| {
                ApiError::validation(vec![field_issue(
                    "/points",
                    "invalid_value",
                    format!("points must be an integer between {MIN_POINTS} and {MAX_POINTS}"),
                )])
            })?;
            if parsed < MIN_POINTS as i64 || parsed > MAX_POINTS as i64 {
                return Err(ApiError::validation(vec![field_issue(
                    "/points",
                    "invalid_value",
                    format!("points must be an integer between {MIN_POINTS} and {MAX_POINTS}"),
                )]));
            }
            parsed as usize
        }
    };
    let row = sqlx::query(
        "SELECT d.parser, d.series_blob FROM run_log_data d JOIN runs r ON r.id = d.run_id \
         WHERE r.id = ?",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|error| ApiError::internal("load run series", error))?;
    let Some(row) = row else {
        let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM runs WHERE id = ?")
            .bind(id)
            .fetch_optional(&state.pool)
            .await
            .map_err(|error| ApiError::internal("lookup run series", error))?;
        if exists.is_none() {
            return Err(ApiError::not_found("run", id));
        }
        return Ok(Json(aggregate_series_payload(id, "unknown")));
    };
    let parser: String = row.get("parser");
    let blob: Option<Vec<u8>> = row.get("series_blob");
    let Some(blob) = blob else {
        return Ok(Json(aggregate_series_payload(id, &parser)));
    };
    let frames =
        decode_series(&blob).map_err(|error| ApiError::internal("decode run series", error))?;
    Ok(Json(build_series_payload(id, &parser, &frames, points)))
}

// ---------------------------------------------------------------------------
// Rankings, search, exports and backups (Phase 4)
// ---------------------------------------------------------------------------

pub async fn get_rankings(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    Ok(Json(crate::ranking::ranking_json(&state.pool).await?))
}

pub async fn get_search(
    State(state): State<AppState>,
    request: Request,
) -> Result<Json<Value>, ApiError> {
    let query = query_from(&request)?;
    let q = query_first(&query, "q").unwrap_or_default();
    Ok(Json(crate::search::search_json(&state.pool, &q).await?))
}

fn csv_response(bytes: Vec<u8>, filename: &str) -> Response {
    let length = bytes.len();
    let mut response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{filename}\""),
        )
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    if let Ok(value) = HeaderValue::from_str(&length.to_string()) {
        response.headers_mut().insert(header::CONTENT_LENGTH, value);
    }
    response
}

fn json_download_response(value: &Value, filename: &str) -> Result<Response, ApiError> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| ApiError::internal("serialize export", error))?;
    let length = bytes.len();
    let mut response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{filename}\""),
        )
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    if let Ok(value) = HeaderValue::from_str(&length.to_string()) {
        response.headers_mut().insert(header::CONTENT_LENGTH, value);
    }
    Ok(response)
}

pub async fn get_export_builds_csv(State(state): State<AppState>) -> Result<Response, ApiError> {
    let bytes = crate::export::builds_csv(&state.pool).await?;
    Ok(csv_response(bytes, "portwatch-builds.csv"))
}

pub async fn get_export_runs_csv(State(state): State<AppState>) -> Result<Response, ApiError> {
    let bytes = crate::export::runs_csv(&state.pool).await?;
    Ok(csv_response(bytes, "portwatch-runs.csv"))
}

pub async fn get_export_runs_json(State(state): State<AppState>) -> Result<Response, ApiError> {
    let value = crate::export::runs_json(&state.pool).await?;
    json_download_response(&value, "portwatch-runs.json")
}

pub async fn get_export_run_json(
    State(state): State<AppState>,
    Path(file): Path<String>,
) -> Result<Response, ApiError> {
    let Some(id_text) = file.strip_suffix(".json") else {
        return Err(ApiError::not_found("run", file));
    };
    let id = parse_positive_id(id_text, "/id")?;
    let value = crate::export::run_json(&state.pool, id).await?;
    json_download_response(&value, &format!("portwatch-run-{id}.json"))
}

pub async fn get_run_series_csv(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let id = parse_positive_id(&id, "/id")?;
    let bytes = crate::export::series_csv(&state.pool, id).await?;
    Ok(csv_response(
        bytes,
        &format!("portwatch-run-{id}-series.csv"),
    ))
}

pub async fn get_run_log(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let id = parse_positive_id(&id, "/id")?;
    let raw = crate::export::raw_log(&state.pool, id).await?;
    let length = raw.bytes.len();
    let mut response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", raw.filename),
        )
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from(raw.bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    if let Ok(value) = HeaderValue::from_str(&length.to_string()) {
        response.headers_mut().insert(header::CONTENT_LENGTH, value);
    }
    Ok(response)
}

pub async fn post_backup(State(state): State<AppState>) -> Result<Response, ApiError> {
    let value = crate::backup::create_backup(&state).await?;
    Ok((StatusCode::CREATED, Json(value)).into_response())
}

pub async fn get_backups(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    Ok(Json(crate::backup::list_backups(&state).await?))
}

pub async fn get_backup_download(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Result<Response, ApiError> {
    crate::backup::download_backup(&state, &name).await
}
