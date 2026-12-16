//! CSV / JSON exports, full-resolution series CSV and raw log downloads.

use serde_json::{Value, json};
use sqlx::{Row, SqlitePool};

use crate::api::metric_entries;
use crate::error::ApiError;
use crate::repo::{load_build, load_run};
use crate::series::{ALL_COLUMNS, ColumnId, decode_series};
use crate::util::safe_filename;

/// Neutralise spreadsheet formula injection in text cells. Numbers never pass
/// through this helper, so negative numeric values stay numeric.
pub fn csv_text(value: &str) -> String {
    let first = value.chars().next();
    let dangerous_first = matches!(first, Some('=' | '+' | '-' | '@' | '\t' | '\r'));
    let dangerous_trimmed = matches!(
        value.trim_start().chars().next(),
        Some('=' | '+' | '-' | '@' | '\t' | '\r')
    );
    if dangerous_first || dangerous_trimmed {
        format!("'{value}")
    } else {
        value.to_string()
    }
}

fn csv_optional_text(value: Option<&str>) -> String {
    match value {
        Some(text) => csv_text(text),
        None => String::new(),
    }
}

fn num_f64(value: Option<f64>) -> String {
    match value {
        Some(value) if value.is_finite() => value.to_string(),
        _ => String::new(),
    }
}

fn num_i64(value: Option<i64>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

fn finish_csv(writer: csv::Writer<Vec<u8>>) -> Result<Vec<u8>, ApiError> {
    writer
        .into_inner()
        .map_err(|error| ApiError::internal("write csv", error))
}

fn new_csv() -> csv::Writer<Vec<u8>> {
    csv::WriterBuilder::new()
        .quote_style(csv::QuoteStyle::Necessary)
        .from_writer(Vec::new())
}

fn write_row(writer: &mut csv::Writer<Vec<u8>>, row: Vec<String>) -> Result<(), ApiError> {
    writer
        .write_record(row)
        .map_err(|error| ApiError::internal("write csv row", error))
}

pub async fn builds_csv(pool: &SqlitePool) -> Result<Vec<u8>, ApiError> {
    let build_ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM builds ORDER BY id ASC")
        .fetch_all(pool)
        .await
        .map_err(|error| ApiError::internal("export builds ids", error))?;
    let mut writer = new_csv();
    write_row(
        &mut writer,
        vec![
            "build_id",
            "game_id",
            "game_slug",
            "game_title",
            "port_id",
            "port_slug",
            "port_name",
            "version",
            "commit",
            "built_on",
            "latest_revision_reason",
            "latest_revision_source",
            "created_at_ms",
            "verified",
            "run_count",
            "revision_count",
            "representative_run_id",
            "composite_score",
            "confidence",
        ]
        .into_iter()
        .map(str::to_string)
        .collect(),
    )?;
    for id in build_ids {
        let Some(build) = load_build(pool, id).await? else {
            continue;
        };
        let representative = build.representative_run();
        let latest = build.revisions.last();
        let row = vec![
            build.id.to_string(),
            build.game_id.to_string(),
            csv_text(&build.game_slug),
            csv_text(&build.game_title),
            build.port_id.to_string(),
            csv_text(&build.port_slug),
            csv_text(&build.port_name),
            csv_optional_text(latest.map(|revision| revision.version.as_str())),
            csv_optional_text(latest.and_then(|revision| revision.commit_ref.as_deref())),
            csv_optional_text(latest.and_then(|revision| revision.built_on.as_deref())),
            csv_optional_text(latest.map(|revision| revision.reason.as_str())),
            csv_optional_text(latest.map(|revision| revision.source.as_str())),
            build.created_at_ms.to_string(),
            build.verified().to_string(),
            build.runs.len().to_string(),
            build.revisions.len().to_string(),
            num_i64(build.representative_run_id()),
            num_f64(
                representative.and_then(|run| run.latest().analysis.document.score.composite_score),
            ),
            csv_optional_text(representative.map(|run| {
                run.latest()
                    .analysis
                    .document
                    .score
                    .confidence
                    .level
                    .label()
            })),
        ];
        write_row(&mut writer, row)?;
    }
    finish_csv(writer)
}

pub async fn runs_csv(pool: &SqlitePool) -> Result<Vec<u8>, ApiError> {
    let run_ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM runs ORDER BY id ASC")
        .fetch_all(pool)
        .await
        .map_err(|error| ApiError::internal("export runs ids", error))?;
    let mut runs = Vec::new();
    for id in run_ids {
        if let Some(run) = load_run(pool, id).await? {
            runs.push(run);
        }
    }

    let metric_specs = metric_entries(&crate::metrics::RunMetrics::default());
    let mut header: Vec<String> = [
        "run_id",
        "build_id",
        "port_id",
        "port_slug",
        "port_name",
        "game_id",
        "game_slug",
        "game_title",
        "created_at_ms",
        "revision_no",
        "gpu",
        "cpu",
        "driver",
        "mesa",
        "kernel",
        "runtime",
        "resolution_width",
        "resolution_height",
        "graphics_preset",
        "upscaler",
        "frame_generation",
        "ray_tracing",
        "scene",
        "target_fps",
        "crashes",
        "hangs",
        "artifact_events",
        "fidelity_rating",
        "tester_notes",
        "reason",
        "source",
        "composite_score",
        "confidence",
        "verified",
        "score_version",
        "log_blob_id",
        "log_sha256",
        "log_filename",
        "log_bytes",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    for spec in &metric_specs {
        header.push(spec.key.to_string());
        header.push(format!("{}_method", spec.key));
    }

    let mut writer = new_csv();
    write_row(&mut writer, header)?;

    for run in &runs {
        let latest = run.latest();
        let revision = &latest.revision;
        let score = &latest.analysis.document.score;
        let metrics = &latest.analysis.document.metrics;
        let mut row: Vec<String> = vec![
            run.id.to_string(),
            run.build_id.to_string(),
            run.port_id.to_string(),
            csv_text(&run.port_slug),
            csv_text(&run.port_name),
            run.game_id.to_string(),
            csv_text(&run.game_slug),
            csv_text(&run.game_title),
            run.created_at_ms.to_string(),
            revision.revision_no.to_string(),
            csv_optional_text(revision.gpu.as_deref()),
            csv_optional_text(revision.cpu.as_deref()),
            csv_optional_text(revision.driver.as_deref()),
            csv_optional_text(revision.mesa.as_deref()),
            csv_optional_text(revision.kernel.as_deref()),
            csv_optional_text(revision.runtime.as_deref()),
            num_i64(revision.resolution_width),
            num_i64(revision.resolution_height),
            csv_optional_text(revision.graphics_preset.as_deref()),
            csv_optional_text(revision.upscaler.as_deref()),
            csv_optional_text(revision.frame_generation.as_deref()),
            csv_optional_text(revision.ray_tracing.as_deref()),
            csv_optional_text(revision.scene.as_deref()),
            num_f64(revision.target_fps),
            num_i64(revision.crashes),
            num_i64(revision.hangs),
            num_i64(revision.artifact_events),
            num_i64(revision.fidelity_rating),
            csv_text(&revision.tester_notes),
            csv_text(&revision.reason),
            csv_text(&revision.source),
            num_f64(score.composite_score),
            csv_text(score.confidence.level.label()),
            run.verified().to_string(),
            csv_text(&latest.analysis.score_version),
            run.log.blob_id.to_string(),
            csv_text(&run.log.sha256),
            csv_text(
                &safe_filename(&run.log.original_filename).unwrap_or_else(|| "log".to_string()),
            ),
            run.log.byte_size.to_string(),
        ];
        let entries = metric_entries(metrics);
        for entry in entries {
            match entry.value {
                Some(tagged) => {
                    row.push(tagged.value.to_string());
                    row.push(csv_text(tagged.method.key()));
                }
                None => {
                    row.push(String::new());
                    row.push(String::new());
                }
            }
        }
        write_row(&mut writer, row)?;
    }
    finish_csv(writer)
}

pub async fn runs_json(pool: &SqlitePool) -> Result<Value, ApiError> {
    let run_ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM runs ORDER BY id ASC")
        .fetch_all(pool)
        .await
        .map_err(|error| ApiError::internal("export runs json ids", error))?;
    let mut build_representatives = std::collections::HashMap::new();
    let build_ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM builds ORDER BY id ASC")
        .fetch_all(pool)
        .await
        .map_err(|error| ApiError::internal("export runs json builds", error))?;
    for build_id in build_ids {
        if let Some(build) = load_build(pool, build_id).await? {
            build_representatives.insert(build_id, build.representative_run_id());
        }
    }
    let mut runs = Vec::new();
    for id in run_ids {
        if let Some(run) = load_run(pool, id).await? {
            let representative =
                build_representatives.get(&run.build_id).copied().flatten() == Some(run.id);
            runs.push(run.to_json(representative));
        }
    }
    Ok(json!({ "runs": runs }))
}

pub async fn run_json(pool: &SqlitePool, run_id: i64) -> Result<Value, ApiError> {
    let run = load_run(pool, run_id)
        .await?
        .ok_or_else(|| ApiError::not_found("run", run_id))?;
    let representative = load_build(pool, run.build_id)
        .await?
        .map(|build| build.representative_run_id() == Some(run_id))
        .unwrap_or(false);
    Ok(run.to_json(representative))
}

fn format_f64(value: f64) -> String {
    value.to_string()
}

pub async fn series_csv(pool: &SqlitePool, run_id: i64) -> Result<Vec<u8>, ApiError> {
    let row = sqlx::query(
        "SELECT d.series_blob, d.series_encoding FROM runs r \
         JOIN run_log_data d ON d.run_id = r.id WHERE r.id = ?",
    )
    .bind(run_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| ApiError::internal("load run series for export", error))?;
    let Some(row) = row else {
        return Err(ApiError::not_found("run", run_id));
    };
    let blob: Option<Vec<u8>> = row.get("series_blob");
    let Some(blob) = blob else {
        return Err(ApiError::new(
            axum::http::StatusCode::NOT_FOUND,
            "aggregate_only",
            format!(
                "run {run_id} has aggregate-only data; no per-frame series is stored to export"
            ),
        ));
    };
    let frames = decode_series(&blob)
        .map_err(|error| ApiError::internal("decode run series for export", error))?;

    let frametimes = frames
        .required_values(ColumnId::FrametimeMs)
        .unwrap_or_default();
    let fps_values = frames.required_values(ColumnId::Fps).unwrap_or_default();
    let n = frames.row_count();
    let elapsed = frames.column(ColumnId::ElapsedNs).and_then(|values| {
        values
            .iter()
            .copied()
            .collect::<Option<Vec<f64>>>()
            .filter(|values| values.len() == n && !values.is_empty())
    });
    let mut times = Vec::with_capacity(n);
    match elapsed {
        Some(elapsed) => {
            let origin = elapsed[0];
            for value in elapsed {
                times.push((value - origin) / 1_000_000_000.0);
            }
        }
        None => {
            let mut elapsed_ms = 0.0;
            for frametime in &frametimes {
                times.push(elapsed_ms / 1000.0);
                elapsed_ms += *frametime;
            }
        }
    }

    let mut columns: Vec<ColumnId> = Vec::new();
    for column in ALL_COLUMNS {
        if column == ColumnId::Fps || column == ColumnId::FrametimeMs {
            continue;
        }
        if frames.column(column).is_some() {
            columns.push(column);
        }
    }

    let mut header = vec!["time_s".to_string(), "frametime_ms".to_string()];
    header.push("fps".to_string());
    for column in &columns {
        header.push(column.header_name().to_string());
    }

    let mut writer = new_csv();
    write_row(&mut writer, header)?;
    for index in 0..n {
        let mut row = Vec::with_capacity(3 + columns.len());
        row.push(format_f64(times[index]));
        row.push(format_f64(frametimes[index]));
        row.push(format_f64(fps_values[index]));
        for column in &columns {
            let value = frames
                .column(*column)
                .and_then(|values| values.get(index).copied().flatten());
            row.push(value.map(format_f64).unwrap_or_default());
        }
        write_row(&mut writer, row)?;
    }
    finish_csv(writer)
}

fn header_safe_filename(raw: &str) -> String {
    let base = safe_filename(raw).unwrap_or_else(|| "log".to_string());
    let mut out = String::with_capacity(base.len());
    for ch in base.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out == "." || out == ".." {
        "log".to_string()
    } else {
        out
    }
}

pub struct RawLog {
    pub bytes: Vec<u8>,
    pub filename: String,
    pub sha256: String,
}

pub async fn raw_log(pool: &SqlitePool, run_id: i64) -> Result<RawLog, ApiError> {
    let row = sqlx::query(
        "SELECT b.bytes, b.original_filename, b.sha256 FROM runs r \
         JOIN log_blobs b ON b.id = r.log_blob_id WHERE r.id = ?",
    )
    .bind(run_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| ApiError::internal("load raw log", error))?;
    let Some(row) = row else {
        return Err(ApiError::not_found("run", run_id));
    };
    Ok(RawLog {
        bytes: row.get("bytes"),
        filename: header_safe_filename(&row.get::<String, _>("original_filename")),
        sha256: row.get("sha256"),
    })
}
