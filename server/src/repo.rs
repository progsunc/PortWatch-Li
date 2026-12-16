//! Database read models and response shaping shared by API routes.

use std::cmp::Ordering;

use serde_json::{Value, json};
use sqlx::{Row, SqlitePool};

use crate::analysis::StoredAnalysis;
use crate::comparability::ComparabilityFields;
use crate::error::ApiError;
use crate::markdown::render_markdown;
use crate::scoring::run_verifies_build;
use crate::util::{confidence_rank, now_ms};

#[derive(Debug, Clone)]
pub struct RevisionData {
    pub id: i64,
    pub run_id: i64,
    pub revision_no: i64,
    pub gpu: Option<String>,
    pub cpu: Option<String>,
    pub driver: Option<String>,
    pub mesa: Option<String>,
    pub kernel: Option<String>,
    pub runtime: Option<String>,
    pub resolution_width: Option<i64>,
    pub resolution_height: Option<i64>,
    pub graphics_preset: Option<String>,
    pub upscaler: Option<String>,
    pub frame_generation: Option<String>,
    pub ray_tracing: Option<String>,
    pub scene: Option<String>,
    pub tester_notes: String,
    pub target_fps: Option<f64>,
    pub crashes: Option<i64>,
    pub hangs: Option<i64>,
    pub artifact_events: Option<i64>,
    pub fidelity_rating: Option<i64>,
    pub reason: String,
    pub source: String,
    pub created_at_ms: i64,
}

impl RevisionData {
    pub fn from_row(row: &sqlx::sqlite::SqliteRow) -> Self {
        Self {
            id: row.get("id"),
            run_id: row.get("run_id"),
            revision_no: row.get("revision_no"),
            gpu: row.get("gpu"),
            cpu: row.get("cpu"),
            driver: row.get("driver"),
            mesa: row.get("mesa"),
            kernel: row.get("kernel"),
            runtime: row.get("runtime"),
            resolution_width: row.get("resolution_width"),
            resolution_height: row.get("resolution_height"),
            graphics_preset: row.get("graphics_preset"),
            upscaler: row.get("upscaler"),
            frame_generation: row.get("frame_generation"),
            ray_tracing: row.get("ray_tracing"),
            scene: row.get("scene"),
            tester_notes: row.get("tester_notes"),
            target_fps: row.get("target_fps"),
            crashes: row.get("crashes"),
            hangs: row.get("hangs"),
            artifact_events: row.get("artifact_events"),
            fidelity_rating: row.get("fidelity_rating"),
            reason: row.get("reason"),
            source: row.get("source"),
            created_at_ms: row.get("created_at_ms"),
        }
    }

    pub fn comparability_fields(&self, game_title: Option<&str>) -> ComparabilityFields {
        ComparabilityFields {
            game: game_title.map(str::to_string),
            gpu: self.gpu.clone(),
            resolution_width: self.resolution_width.and_then(|v| u32::try_from(v).ok()),
            resolution_height: self.resolution_height.and_then(|v| u32::try_from(v).ok()),
            graphics_preset: self.graphics_preset.clone(),
            upscaler: self.upscaler.clone(),
            frame_generation: self.frame_generation.clone(),
            ray_tracing: self.ray_tracing.clone(),
            scene: self.scene.clone(),
            target_fps: self.target_fps,
            cpu: self.cpu.clone(),
            driver: self.driver.clone(),
            mesa: self.mesa.clone(),
            kernel: self.kernel.clone(),
            runtime: self.runtime.clone(),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "run_id": self.run_id,
            "revision_no": self.revision_no,
            "gpu": self.gpu,
            "cpu": self.cpu,
            "driver": self.driver,
            "mesa": self.mesa,
            "kernel": self.kernel,
            "runtime": self.runtime,
            "resolution": match (self.resolution_width, self.resolution_height) {
                (Some(width), Some(height)) => json!({"width": width, "height": height}),
                _ => Value::Null,
            },
            "graphics_preset": self.graphics_preset,
            "upscaler": self.upscaler,
            "frame_generation": self.frame_generation,
            "ray_tracing": self.ray_tracing,
            "scene": self.scene,
            "tester_notes": self.tester_notes,
            "target_fps": self.target_fps,
            "ratings": {
                "crashes": self.crashes,
                "hangs": self.hangs,
                "artifact_events": self.artifact_events,
                "fidelity": self.fidelity_rating,
            },
            "reason": self.reason,
            "source": self.source,
            "created_at_ms": self.created_at_ms,
        })
    }
}

#[derive(Debug, Clone)]
pub struct AnalysisRecord {
    pub metrics_version: String,
    pub score_version: String,
    pub computed_at_ms: i64,
    pub document: StoredAnalysis,
}

impl AnalysisRecord {
    pub fn to_json(&self) -> Value {
        json!({
            "metrics_version": self.metrics_version,
            "score_version": self.score_version,
            "computed_at_ms": self.computed_at_ms,
            "metrics": self.document.metrics,
            "score": self.document.score,
        })
    }
}

#[derive(Debug, Clone)]
pub struct RevisionWithAnalysis {
    pub revision: RevisionData,
    pub analysis: AnalysisRecord,
}

#[derive(Debug, Clone)]
pub struct LogInfo {
    pub blob_id: i64,
    pub sha256: String,
    pub byte_size: i64,
    pub original_filename: String,
    pub received_at_ms: i64,
}

#[derive(Debug, Clone)]
pub struct LogDataInfo {
    pub id: i64,
    pub parser: String,
    pub parser_version: String,
    pub frame_count: Option<i64>,
    pub parsed_metadata: Value,
    pub parsed_at_ms: i64,
}

#[derive(Debug, Clone)]
pub struct LoadedRun {
    pub id: i64,
    pub build_id: i64,
    pub port_id: i64,
    pub port_slug: String,
    pub port_name: String,
    pub game_id: i64,
    pub game_slug: String,
    pub game_title: String,
    pub created_at_ms: i64,
    pub log: LogInfo,
    pub log_data: LogDataInfo,
    pub revisions: Vec<RevisionWithAnalysis>,
}

impl LoadedRun {
    pub fn latest(&self) -> &RevisionWithAnalysis {
        self.revisions
            .last()
            .expect("runs always have at least one revision")
    }

    pub fn comparability_fields(&self) -> ComparabilityFields {
        self.latest()
            .revision
            .comparability_fields(Some(&self.game_title))
    }

    pub fn verified(&self) -> bool {
        run_verifies_build(
            &self.latest().analysis.document.score.confidence,
            &self.comparability_fields(),
        )
    }

    pub fn summary_json(&self, representative: bool) -> Value {
        let latest = self.latest();
        json!({
            "id": self.id,
            "build_id": self.build_id,
            "created_at_ms": self.created_at_ms,
            "revision_no": latest.revision.revision_no,
            "confidence": latest.analysis.document.score.confidence.level,
            "composite_score": latest.analysis.document.score.composite_score,
            "verified": self.verified(),
            "representative": representative,
        })
    }

    pub fn to_json(&self, representative: bool) -> Value {
        let revisions: Vec<Value> = self
            .revisions
            .iter()
            .map(|entry| {
                json!({
                    "revision": entry.revision.to_json(),
                    "analysis": entry.analysis.to_json(),
                })
            })
            .collect();
        let latest = self.latest();
        json!({
            "id": self.id,
            "build_id": self.build_id,
            "port": {"id": self.port_id, "slug": self.port_slug, "name": self.port_name},
            "game": {"id": self.game_id, "slug": self.game_slug, "title": self.game_title},
            "created_at_ms": self.created_at_ms,
            "verified": self.verified(),
            "representative": representative,
            "log": {
                "id": self.log.blob_id,
                "sha256": self.log.sha256,
                "byte_size": self.log.byte_size,
                "filename": self.log.original_filename,
                "received_at_ms": self.log.received_at_ms,
                "parser": self.log_data.parser,
                "parser_version": self.log_data.parser_version,
                "frame_count": self.log_data.frame_count,
                "metadata": self.log_data.parsed_metadata,
                "parsed_at_ms": self.log_data.parsed_at_ms,
            },
            "latest_revision": latest.revision.to_json(),
            "metrics": latest.analysis.document.metrics,
            "score": latest.analysis.document.score,
            "revisions": revisions,
        })
    }
}

fn parse_analysis(row: &sqlx::sqlite::SqliteRow) -> Result<AnalysisRecord, ApiError> {
    let metrics_json: String = row.get("metrics_json");
    let document: StoredAnalysis = serde_json::from_str(&metrics_json)
        .map_err(|error| ApiError::internal("parse stored analysis", error))?;
    Ok(AnalysisRecord {
        metrics_version: row.get("metrics_version"),
        score_version: row.get("score_version"),
        computed_at_ms: row.get("computed_at_ms"),
        document,
    })
}

pub async fn load_run(pool: &SqlitePool, run_id: i64) -> Result<Option<LoadedRun>, ApiError> {
    let row = sqlx::query(
        "SELECT r.id, r.build_id, r.created_at_ms, \
                p.id AS port_id, p.slug AS port_slug, p.name AS port_name, \
                g.id AS game_id, g.slug AS game_slug, g.title AS game_title, \
                b.id AS blob_id, b.sha256 AS sha256, b.byte_size AS byte_size, \
                b.original_filename AS original_filename, b.received_at_ms AS received_at_ms, \
                d.id AS log_data_id, d.parser AS parser, d.parser_version AS parser_version, \
                d.frame_count AS frame_count, d.parsed_metadata_json AS parsed_metadata_json, \
                d.parsed_at_ms AS parsed_at_ms \
         FROM runs r \
         JOIN builds bu ON bu.id = r.build_id \
         JOIN ports p ON p.id = bu.port_id \
         JOIN games g ON g.id = p.game_id \
         JOIN log_blobs b ON b.id = r.log_blob_id \
         JOIN run_log_data d ON d.run_id = r.id \
         WHERE r.id = ?",
    )
    .bind(run_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| ApiError::internal("load run", error))?;

    let Some(row) = row else {
        return Ok(None);
    };

    let parsed_metadata_json: String = row.get("parsed_metadata_json");
    let parsed_metadata: Value = serde_json::from_str(&parsed_metadata_json).unwrap_or(Value::Null);

    let revision_rows = sqlx::query(
        "SELECT id, run_id, revision_no, gpu, cpu, driver, mesa, kernel, runtime, \
                resolution_width, resolution_height, graphics_preset, upscaler, \
                frame_generation, ray_tracing, scene, tester_notes, target_fps, \
                crashes, hangs, artifact_events, fidelity_rating, reason, source, created_at_ms \
         FROM run_revisions WHERE run_id = ? ORDER BY revision_no ASC",
    )
    .bind(run_id)
    .fetch_all(pool)
    .await
    .map_err(|error| ApiError::internal("load run revisions", error))?;

    let mut revisions = Vec::with_capacity(revision_rows.len());
    for revision_row in &revision_rows {
        let revision = RevisionData::from_row(revision_row);
        let analysis_row = sqlx::query(
            "SELECT metrics_version, score_version, metrics_json, computed_at_ms \
             FROM run_analyses WHERE run_id = ? AND run_revision_id = ? \
             ORDER BY id DESC LIMIT 1",
        )
        .bind(run_id)
        .bind(revision.id)
        .fetch_optional(pool)
        .await
        .map_err(|error| ApiError::internal("load run analysis", error))?
        .ok_or_else(|| ApiError::internal("load run analysis", "analysis row missing"))?;
        revisions.push(RevisionWithAnalysis {
            revision,
            analysis: parse_analysis(&analysis_row)?,
        });
    }

    if revisions.is_empty() {
        return Err(ApiError::internal("load run", "run has no revisions"));
    }

    Ok(Some(LoadedRun {
        id: row.get("id"),
        build_id: row.get("build_id"),
        port_id: row.get("port_id"),
        port_slug: row.get("port_slug"),
        port_name: row.get("port_name"),
        game_id: row.get("game_id"),
        game_slug: row.get("game_slug"),
        game_title: row.get("game_title"),
        created_at_ms: row.get("created_at_ms"),
        log: LogInfo {
            blob_id: row.get("blob_id"),
            sha256: row.get("sha256"),
            byte_size: row.get("byte_size"),
            original_filename: row.get("original_filename"),
            received_at_ms: row.get("received_at_ms"),
        },
        log_data: LogDataInfo {
            id: row.get("log_data_id"),
            parser: row.get("parser"),
            parser_version: row.get("parser_version"),
            frame_count: row.get("frame_count"),
            parsed_metadata,
            parsed_at_ms: row.get("parsed_at_ms"),
        },
        revisions,
    }))
}

pub fn compare_representative(left: &LoadedRun, right: &LoadedRun) -> Ordering {
    let left_latest = left.latest();
    let right_latest = right.latest();
    let left_tier = confidence_rank(left_latest.analysis.document.score.confidence.level);
    let right_tier = confidence_rank(right_latest.analysis.document.score.confidence.level);
    left_tier
        .cmp(&right_tier)
        .then_with(|| {
            let left_score = left_latest
                .analysis
                .document
                .score
                .composite_score
                .unwrap_or(f64::NEG_INFINITY);
            let right_score = right_latest
                .analysis
                .document
                .score
                .composite_score
                .unwrap_or(f64::NEG_INFINITY);
            left_score.total_cmp(&right_score)
        })
        .then_with(|| {
            left_latest
                .revision
                .created_at_ms
                .cmp(&right_latest.revision.created_at_ms)
        })
        .then_with(|| left.created_at_ms.cmp(&right.created_at_ms))
        .then_with(|| left.id.cmp(&right.id))
}

#[derive(Debug, Clone)]
pub struct BuildRevisionData {
    pub id: i64,
    pub build_id: i64,
    pub revision_no: i64,
    pub version: String,
    pub commit_ref: Option<String>,
    pub built_on: Option<String>,
    pub reason: String,
    pub source: String,
    pub created_at_ms: i64,
}

impl BuildRevisionData {
    fn from_row(row: &sqlx::sqlite::SqliteRow) -> Self {
        Self {
            id: row.get("id"),
            build_id: row.get("build_id"),
            revision_no: row.get("revision_no"),
            version: row.get("version"),
            commit_ref: row.get("commit_ref"),
            built_on: row.get("built_on"),
            reason: row.get("reason"),
            source: row.get("source"),
            created_at_ms: row.get("created_at_ms"),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "build_id": self.build_id,
            "revision_no": self.revision_no,
            "version": self.version,
            "commit": self.commit_ref,
            "date": self.built_on,
            "reason": self.reason,
            "source": self.source,
            "created_at_ms": self.created_at_ms,
        })
    }
}

#[derive(Debug, Clone)]
pub struct LoadedBuild {
    pub id: i64,
    pub port_id: i64,
    pub port_slug: String,
    pub port_name: String,
    pub game_id: i64,
    pub game_slug: String,
    pub game_title: String,
    pub created_at_ms: i64,
    pub revisions: Vec<BuildRevisionData>,
    pub runs: Vec<LoadedRun>,
}

impl LoadedBuild {
    pub fn verified(&self) -> bool {
        self.runs.iter().any(LoadedRun::verified)
    }

    pub fn representative_run(&self) -> Option<&LoadedRun> {
        self.runs
            .iter()
            .max_by(|left, right| compare_representative(left, right))
    }

    pub fn representative_run_id(&self) -> Option<i64> {
        self.representative_run().map(|run| run.id)
    }
}

pub async fn load_build(pool: &SqlitePool, build_id: i64) -> Result<Option<LoadedBuild>, ApiError> {
    let row = sqlx::query(
        "SELECT b.id, b.port_id, b.created_at_ms, p.slug AS port_slug, p.name AS port_name, \
                g.id AS game_id, g.slug AS game_slug, g.title AS game_title \
         FROM builds b JOIN ports p ON p.id = b.port_id JOIN games g ON g.id = p.game_id \
         WHERE b.id = ?",
    )
    .bind(build_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| ApiError::internal("load build", error))?;
    let Some(row) = row else {
        return Ok(None);
    };

    let revision_rows = sqlx::query(
        "SELECT id, build_id, revision_no, version, commit_ref, built_on, reason, source, created_at_ms \
         FROM build_revisions WHERE build_id = ? ORDER BY revision_no ASC",
    )
    .bind(build_id)
    .fetch_all(pool)
    .await
    .map_err(|error| ApiError::internal("load build revisions", error))?;
    let revisions: Vec<BuildRevisionData> = revision_rows
        .iter()
        .map(BuildRevisionData::from_row)
        .collect();

    let run_ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM runs WHERE build_id = ? ORDER BY id ASC")
            .bind(build_id)
            .fetch_all(pool)
            .await
            .map_err(|error| ApiError::internal("load build runs", error))?;
    let mut runs = Vec::with_capacity(run_ids.len());
    for run_id in run_ids {
        if let Some(run) = load_run(pool, run_id).await? {
            runs.push(run);
        }
    }

    Ok(Some(LoadedBuild {
        id: row.get("id"),
        port_id: row.get("port_id"),
        port_slug: row.get("port_slug"),
        port_name: row.get("port_name"),
        game_id: row.get("game_id"),
        game_slug: row.get("game_slug"),
        game_title: row.get("game_title"),
        created_at_ms: row.get("created_at_ms"),
        revisions,
        runs,
    }))
}

pub async fn build_to_json(
    pool: &SqlitePool,
    build: &LoadedBuild,
    detail: bool,
) -> Result<Value, ApiError> {
    let representative_id = build.representative_run_id();
    let latest_revision = build.revisions.last().map(BuildRevisionData::to_json);
    let mut value = json!({
        "id": build.id,
        "port": {"id": build.port_id, "slug": build.port_slug, "name": build.port_name},
        "game": {"id": build.game_id, "slug": build.game_slug, "title": build.game_title},
        "created_at_ms": build.created_at_ms,
        "verified": build.verified(),
        "run_count": build.runs.len(),
        "revision_count": build.revisions.len(),
        "latest_revision": latest_revision,
        "representative_run_id": representative_id,
    });
    if detail {
        let runs: Vec<Value> = build
            .runs
            .iter()
            .map(|run| run.summary_json(Some(run.id) == representative_id))
            .collect();
        let revisions: Vec<Value> = build
            .revisions
            .iter()
            .map(BuildRevisionData::to_json)
            .collect();
        let notes = json!(notes_for_build(pool, build.id).await?);
        value["runs"] = json!(runs);
        value["revisions"] = json!(revisions);
        value["notes"] = notes;
    }
    Ok(value)
}

pub async fn notes_for_build(pool: &SqlitePool, build_id: i64) -> Result<Vec<Value>, ApiError> {
    let rows = sqlx::query(
        "SELECT id, port_id, build_id, title, body_markdown, created_at_ms, source \
         FROM notes WHERE build_id = ? ORDER BY created_at_ms ASC, id ASC",
    )
    .bind(build_id)
    .fetch_all(pool)
    .await
    .map_err(|error| ApiError::internal("load notes", error))?;
    Ok(rows
        .iter()
        .map(|row| {
            let body_markdown: String = row.get("body_markdown");
            json!({
                "id": row.get::<i64, _>("id"),
                "port_id": row.get::<i64, _>("port_id"),
                "build_id": row.get::<Option<i64>, _>("build_id"),
                "title": row.get::<String, _>("title"),
                "body_markdown": body_markdown,
                "body_html": render_markdown(&body_markdown),
                "created_at_ms": row.get::<i64, _>("created_at_ms"),
                "source": row.get::<String, _>("source"),
            })
        })
        .collect())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_activity(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    kind: &str,
    entity_type: &str,
    entity_id: Option<i64>,
    summary: &str,
    source: &str,
    reason: Option<&str>,
    detail: Option<Value>,
) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO activity (occurred_at_ms, kind, entity_type, entity_id, summary, source, reason, detail_json) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(now_ms())
    .bind(kind)
    .bind(entity_type)
    .bind(entity_id)
    .bind(summary)
    .bind(source)
    .bind(reason)
    .bind(detail.map(|value| value.to_string()))
    .execute(&mut **tx)
    .await
    .map_err(|error| ApiError::internal("insert activity", error))?;
    Ok(())
}
