use std::path::Path;

use portwatch_server::db::{MIGRATOR, open_and_migrate};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use tempfile::TempDir;

const EXPECTED_TABLES: [&str; 13] = [
    "activity",
    "build_revisions",
    "builds",
    "games",
    "imports",
    "log_blobs",
    "notes",
    "ports",
    "run_analyses",
    "run_log_data",
    "run_revisions",
    "runs",
    "watched_files",
];

async fn setup() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("portwatch.sqlite");
    let pool = open_and_migrate(&path).await.expect("open and migrate");
    (dir, pool)
}

async fn expect_error(pool: &SqlitePool, sql: &str, message_fragment: &str) {
    let result = sqlx::query(sql).execute(pool).await;
    match result {
        Ok(_) => panic!("expected SQL to fail with '{message_fragment}': {sql}"),
        Err(error) => {
            let text = error.to_string();
            assert!(
                text.contains(message_fragment),
                "expected error containing '{message_fragment}', got: {text}"
            );
        }
    }
}

async fn seed_catalogue(pool: &SqlitePool) {
    sqlx::query(
        "INSERT INTO games (id, slug, title, created_at_ms) VALUES (1, 'gta-vi', 'GTA VI', 1000)",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO ports (id, game_id, slug, name, repo_url, created_at_ms) VALUES (1, 1, 'victory-xmem', 'VIctory-xmem', 'https://example.invalid/repo', 1000)")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO builds (id, port_id, created_at_ms) VALUES (1, 1, 1000)")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO build_revisions (id, build_id, revision_no, version, commit_ref, built_on, reason, source, created_at_ms) VALUES (1, 1, 1, '267a2c3', '267a2c3', '2026-12-13', 'initial import', 'web', 1000)")
        .execute(pool)
        .await
        .unwrap();
}

async fn seed_blob_and_run(pool: &SqlitePool) {
    let bytes: &[u8] = b"fps,frametime\n60,16.6667\n";
    let sha = "a".repeat(64);
    sqlx::query("INSERT INTO log_blobs (id, sha256, byte_size, bytes, original_filename, received_at_ms) VALUES (1, ?, ?, ?, 'sample.csv', 1000)")
        .bind(&sha)
        .bind(bytes.len() as i64)
        .bind(bytes)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO runs (id, build_id, log_blob_id, created_at_ms) VALUES (1, 1, 1, 1000)",
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn seed_run_revision(pool: &SqlitePool, revision_no: i64) {
    sqlx::query("INSERT INTO run_revisions (run_id, revision_no, gpu, reason, source, created_at_ms) VALUES (1, ?, 'AMD Radeon RX 6700 XT', 'initial', 'upload', 1000)")
        .bind(revision_no)
        .execute(pool)
        .await
        .unwrap();
}

async fn seed_log_data(pool: &SqlitePool) {
    sqlx::query("INSERT INTO run_log_data (id, run_id, log_blob_id, parser, parser_version, frame_count, parsed_metadata_json, series_encoding, series_blob, parsed_at_ms) VALUES (1, 1, 1, 'mangohud_frames', 'mangohud-frames-v1', 1, '{}', 'pw-series-v1', ?, 1000)")
        .bind(vec![1u8, 2, 3, 4])
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn initial_migration_creates_all_tables_and_enables_wal_and_foreign_keys() {
    let (_dir, pool) = setup().await;

    let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(journal_mode.to_ascii_lowercase(), "wal");

    let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(foreign_keys, 1);

    let mut tables: Vec<String> =
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name != '_sqlx_migrations' ORDER BY name")
            .fetch_all(&pool)
            .await
            .unwrap();
    tables.sort();
    let expected: Vec<String> = EXPECTED_TABLES
        .iter()
        .map(|name| name.to_string())
        .collect();
    assert_eq!(tables, expected);

    // The migration is recorded exactly once under the frozen name.
    let recorded: Vec<String> =
        sqlx::query_scalar("SELECT description FROM _sqlx_migrations ORDER BY version")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0], "initial");

    // Re-running the migrator is a no-op.
    MIGRATOR.run(&pool).await.expect("migrator is idempotent");

    // A second connection to the same file sees the same migrated schema.
    let options = SqliteConnectOptions::new()
        .filename(_dir.path().join("portwatch.sqlite"))
        .foreign_keys(true);
    let second = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'run_analyses'",
    )
    .fetch_one(&second)
    .await
    .unwrap();
    assert_eq!(count, 1);
    second.close().await;
}

#[tokio::test]
async fn build_revisions_are_sequential_and_append_only() {
    let (_dir, pool) = setup().await;
    seed_catalogue(&pool).await;

    expect_error(
        &pool,
        "INSERT INTO build_revisions (build_id, revision_no, version, reason, source, created_at_ms) VALUES (1, 3, 'v3', 'skip', 'web', 1000)",
        "must be sequential",
    )
    .await;

    sqlx::query("INSERT INTO build_revisions (build_id, revision_no, version, reason, source, created_at_ms) VALUES (1, 2, 'next', 'update', 'web', 1001)")
        .execute(&pool)
        .await
        .unwrap();

    expect_error(
        &pool,
        "UPDATE build_revisions SET version = 'changed' WHERE id = 1",
        "append-only",
    )
    .await;
    expect_error(
        &pool,
        "DELETE FROM build_revisions WHERE id = 1",
        "append-only",
    )
    .await;

    // Bad enum/date/reason checks.
    expect_error(
        &pool,
        "INSERT INTO build_revisions (build_id, revision_no, version, reason, source, created_at_ms) VALUES (1, 3, 'v3', 'x', 'guessed', 1000)",
        "CHECK constraint failed",
    )
    .await;
    expect_error(
        &pool,
        "INSERT INTO build_revisions (build_id, revision_no, version, built_on, reason, source, created_at_ms) VALUES (1, 3, 'v3', '13/12/2026', 'x', 'web', 1000)",
        "CHECK constraint failed",
    )
    .await;

    // A second build's revision sequence starts independently at 1.
    sqlx::query("INSERT INTO builds (id, port_id, created_at_ms) VALUES (2, 1, 1000)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO build_revisions (build_id, revision_no, version, reason, source, created_at_ms) VALUES (2, 1, 'first', 'initial', 'web', 1000)")
        .execute(&pool)
        .await
        .unwrap();
    expect_error(
        &pool,
        "INSERT INTO build_revisions (build_id, revision_no, version, reason, source, created_at_ms) VALUES (2, 3, 'third', 'skip', 'web', 1000)",
        "must be sequential",
    )
    .await;
}

#[tokio::test]
async fn log_blobs_are_content_addressed_and_runs_unique_per_blob() {
    let (_dir, pool) = setup().await;
    seed_catalogue(&pool).await;

    expect_error(
        &pool,
        "INSERT INTO log_blobs (sha256, byte_size, bytes, original_filename, received_at_ms) VALUES ('not-a-hash', 1, x'00', 'a.csv', 1000)",
        "CHECK constraint failed",
    )
    .await;
    expect_error(
        &pool,
        "INSERT INTO log_blobs (sha256, byte_size, bytes, original_filename, received_at_ms) VALUES ('aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa', 5, x'0000', 'a.csv', 1000)",
        "CHECK constraint failed",
    )
    .await;

    seed_blob_and_run(&pool).await;
    expect_error(
        &pool,
        "INSERT INTO runs (build_id, log_blob_id, created_at_ms) VALUES (1, 1, 1000)",
        "UNIQUE constraint failed",
    )
    .await;
    // A run cannot point at a missing build or blob.
    sqlx::query("INSERT INTO log_blobs (id, sha256, byte_size, bytes, original_filename, received_at_ms) VALUES (2, ?, 1, x'00', 'second.csv', 1000)")
        .bind("b".repeat(64))
        .execute(&pool)
        .await
        .unwrap();
    expect_error(
        &pool,
        "INSERT INTO runs (build_id, log_blob_id, created_at_ms) VALUES (99, 2, 1000)",
        "FOREIGN KEY constraint failed",
    )
    .await;
    expect_error(
        &pool,
        "INSERT INTO runs (build_id, log_blob_id, created_at_ms) VALUES (1, 999, 1000)",
        "FOREIGN KEY constraint failed",
    )
    .await;
}

#[tokio::test]
async fn run_revisions_are_sequential_and_validate_ratings_and_resolution() {
    let (_dir, pool) = setup().await;
    seed_catalogue(&pool).await;
    seed_blob_and_run(&pool).await;

    expect_error(
        &pool,
        "INSERT INTO run_revisions (run_id, revision_no, reason, source, created_at_ms) VALUES (1, 2, 'skip', 'web', 1000)",
        "must be sequential",
    )
    .await;
    seed_run_revision(&pool, 1).await;

    expect_error(
        &pool,
        "UPDATE run_revisions SET gpu = 'other' WHERE revision_no = 1",
        "append-only",
    )
    .await;
    expect_error(
        &pool,
        "DELETE FROM run_revisions WHERE revision_no = 1",
        "append-only",
    )
    .await;

    // Stability is wholly rated or wholly unrated.
    expect_error(
        &pool,
        "INSERT INTO run_revisions (run_id, revision_no, crashes, reason, source, created_at_ms) VALUES (1, 2, 1, 'partial', 'web', 1000)",
        "CHECK constraint failed",
    )
    .await;
    // Resolution needs both dimensions.
    expect_error(
        &pool,
        "INSERT INTO run_revisions (run_id, revision_no, resolution_width, reason, source, created_at_ms) VALUES (1, 2, 1920, 'partial', 'web', 1000)",
        "CHECK constraint failed",
    )
    .await;
    // Fidelity must be 1-5.
    expect_error(
        &pool,
        "INSERT INTO run_revisions (run_id, revision_no, fidelity_rating, reason, source, created_at_ms) VALUES (1, 2, 6, 'bad', 'web', 1000)",
        "CHECK constraint failed",
    )
    .await;

    sqlx::query("INSERT INTO run_revisions (run_id, revision_no, gpu, resolution_width, resolution_height, target_fps, crashes, hangs, artifact_events, fidelity_rating, reason, source, created_at_ms) VALUES (1, 2, 'AMD Radeon RX 6700 XT', 1920, 1080, 60, 0, 0, 0, 4, 'added ratings', 'web', 1001)")
        .execute(&pool)
        .await
        .unwrap();
    seed_run_revision(&pool, 3).await;
}

#[tokio::test]
async fn run_log_data_enforces_run_consistency_parser_shapes_and_append_only() {
    let (_dir, pool) = setup().await;
    seed_catalogue(&pool).await;
    seed_blob_and_run(&pool).await;

    // A second blob/run used to prove run/blob mismatch is rejected.
    sqlx::query("INSERT INTO log_blobs (id, sha256, byte_size, bytes, original_filename, received_at_ms) VALUES (2, ?, 1, x'00', 'other.csv', 1000)")
        .bind("b".repeat(64))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO runs (id, build_id, log_blob_id, created_at_ms) VALUES (2, 1, 2, 1000)",
    )
    .execute(&pool)
    .await
    .unwrap();

    expect_error(
        &pool,
        "INSERT INTO run_log_data (run_id, log_blob_id, parser, parser_version, parsed_metadata_json, parsed_at_ms) VALUES (1, 2, 'buildwatch', 'v1', '{}', 1000)",
        "must reference the run's own log blob",
    )
    .await;

    // mangohud_frames requires frame_count, encoding and series blob.
    expect_error(
        &pool,
        "INSERT INTO run_log_data (run_id, log_blob_id, parser, parser_version, frame_count, parsed_metadata_json, parsed_at_ms) VALUES (1, 1, 'mangohud_frames', 'v1', 10, '{}', 1000)",
        "CHECK constraint failed",
    )
    .await;

    seed_log_data(&pool).await;

    expect_error(
        &pool,
        "UPDATE run_log_data SET parser_version = 'changed' WHERE id = 1",
        "append-only",
    )
    .await;
    expect_error(
        &pool,
        "DELETE FROM run_log_data WHERE id = 1",
        "append-only",
    )
    .await;

    // BuildWatch must not carry a per-frame series or frame_count.
    expect_error(
        &pool,
        "INSERT INTO run_log_data (run_id, log_blob_id, parser, parser_version, frame_count, parsed_metadata_json, series_encoding, series_blob, parsed_at_ms) VALUES (2, 2, 'buildwatch', 'v1', 10, '{}', 'pw-series-v1', x'00', 1000)",
        "CHECK constraint failed",
    )
    .await;
    sqlx::query("INSERT INTO run_log_data (id, run_id, log_blob_id, parser, parser_version, parsed_metadata_json, parsed_at_ms) VALUES (2, 2, 2, 'buildwatch', 'buildwatch-json-v1', '{}', 1000)")
        .execute(&pool)
        .await
        .unwrap();
    // One log_data row per run/blob.
    expect_error(
        &pool,
        "INSERT INTO run_log_data (run_id, log_blob_id, parser, parser_version, parsed_metadata_json, parsed_at_ms) VALUES (2, 2, 'buildwatch', 'v1', '{}', 1000)",
        "UNIQUE constraint failed",
    )
    .await;
}

#[tokio::test]
async fn run_analyses_require_matching_run_and_are_append_only() {
    let (_dir, pool) = setup().await;
    seed_catalogue(&pool).await;
    seed_blob_and_run(&pool).await;
    seed_run_revision(&pool, 1).await;
    seed_log_data(&pool).await;

    // Second run/revision/log data to test the cross-run trigger.
    sqlx::query("INSERT INTO log_blobs (id, sha256, byte_size, bytes, original_filename, received_at_ms) VALUES (2, ?, 1, x'00', 'other.csv', 1000)")
        .bind("b".repeat(64))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO runs (id, build_id, log_blob_id, created_at_ms) VALUES (2, 1, 2, 1000)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO run_revisions (run_id, revision_no, reason, source, created_at_ms) VALUES (2, 1, 'initial', 'upload', 1000)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO run_log_data (id, run_id, log_blob_id, parser, parser_version, parsed_metadata_json, parsed_at_ms) VALUES (2, 2, 2, 'buildwatch', 'v1', '{}', 1000)")
        .execute(&pool)
        .await
        .unwrap();

    expect_error(
        &pool,
        "INSERT INTO run_analyses (run_id, run_revision_id, log_data_id, metrics_version, score_version, metrics_json, composite_score, confidence, present_weight, measured_only_weight, computed_at_ms) VALUES (1, 2, 1, 'metrics-v1', 'score-v1', '{}', 50, 'high', 100, 100, 1000)",
        "must belong to the same run",
    )
    .await;
    expect_error(
        &pool,
        "INSERT INTO run_analyses (run_id, run_revision_id, log_data_id, metrics_version, score_version, metrics_json, composite_score, confidence, present_weight, measured_only_weight, computed_at_ms) VALUES (1, 1, 2, 'metrics-v1', 'score-v1', '{}', 50, 'high', 100, 100, 1000)",
        "must belong to the same run",
    )
    .await;

    sqlx::query("INSERT INTO run_analyses (run_id, run_revision_id, log_data_id, metrics_version, score_version, metrics_json, composite_score, confidence, present_weight, measured_only_weight, computed_at_ms) VALUES (1, 1, 1, 'metrics-v1', 'score-v1', '{}', 50, 'high', 100, 100, 1000)")
        .execute(&pool)
        .await
        .unwrap();

    // One analysis per revision; scores/weights stay in range; confidence is an enum.
    expect_error(
        &pool,
        "INSERT INTO run_analyses (run_id, run_revision_id, log_data_id, metrics_version, score_version, metrics_json, composite_score, confidence, present_weight, measured_only_weight, computed_at_ms) VALUES (1, 1, 1, 'metrics-v1', 'score-v1', '{}', 50, 'high', 100, 100, 1000)",
        "UNIQUE constraint failed",
    )
    .await;
    sqlx::query("INSERT INTO run_revisions (run_id, revision_no, reason, source, created_at_ms) VALUES (1, 2, 'rerun', 'web', 1001)")
        .execute(&pool)
        .await
        .unwrap();
    let revision_id: i64 =
        sqlx::query_scalar("SELECT id FROM run_revisions WHERE run_id = 1 AND revision_no = 2")
            .fetch_one(&pool)
            .await
            .unwrap();
    let bad_score = format!(
        "INSERT INTO run_analyses (run_id, run_revision_id, log_data_id, metrics_version, score_version, metrics_json, composite_score, confidence, present_weight, measured_only_weight, computed_at_ms) VALUES (1, {revision_id}, 1, 'metrics-v1', 'score-v1', '{{}}', 101, 'high', 100, 100, 1001)"
    );
    expect_error(&pool, &bad_score, "CHECK constraint failed").await;
    let bad_confidence = format!(
        "INSERT INTO run_analyses (run_id, run_revision_id, log_data_id, metrics_version, score_version, metrics_json, composite_score, confidence, present_weight, measured_only_weight, computed_at_ms) VALUES (1, {revision_id}, 1, 'metrics-v1', 'score-v1', '{{}}', 50, 'certain', 100, 100, 1001)"
    );
    expect_error(&pool, &bad_confidence, "CHECK constraint failed").await;

    expect_error(
        &pool,
        "UPDATE run_analyses SET composite_score = 60 WHERE run_revision_id = 1",
        "append-only",
    )
    .await;
    expect_error(
        &pool,
        "DELETE FROM run_analyses WHERE run_revision_id = 1",
        "append-only",
    )
    .await;
}

#[tokio::test]
async fn notes_activity_and_imports_respect_append_only_and_staging_rules() {
    let (_dir, pool) = setup().await;
    seed_catalogue(&pool).await;
    seed_blob_and_run(&pool).await;

    // Notes: build must belong to the note's port.
    sqlx::query("INSERT INTO games (id, slug, title, created_at_ms) VALUES (2, 'other-game', 'Other Game', 1000)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ports (id, game_id, slug, name, created_at_ms) VALUES (2, 2, 'other-port', 'Other Port', 1000)")
        .execute(&pool)
        .await
        .unwrap();
    expect_error(
        &pool,
        "INSERT INTO notes (port_id, build_id, title, body_markdown, created_at_ms, source) VALUES (2, 1, 'wrong owner', '', 1000, 'web')",
        "note build must belong to the note port",
    )
    .await;
    sqlx::query("INSERT INTO notes (port_id, build_id, title, body_markdown, created_at_ms, source) VALUES (1, 1, 'works', 'body', 1000, 'web')")
        .execute(&pool)
        .await
        .unwrap();
    expect_error(
        &pool,
        "UPDATE notes SET title = 'changed' WHERE id = 1",
        "append-only",
    )
    .await;
    expect_error(&pool, "DELETE FROM notes WHERE id = 1", "append-only").await;

    // Activity is append-only.
    sqlx::query("INSERT INTO activity (occurred_at_ms, kind, entity_type, entity_id, summary, source) VALUES (1000, 'run_imported', 'run', 1, 'imported run', 'web')")
        .execute(&pool)
        .await
        .unwrap();
    expect_error(
        &pool,
        "UPDATE activity SET summary = 'changed' WHERE id = 1",
        "append-only",
    )
    .await;
    expect_error(&pool, "DELETE FROM activity WHERE id = 1", "append-only").await;

    // Rejected imports need an error; imported imports need a run.
    expect_error(
        &pool,
        "INSERT INTO imports (origin, original_filename, status, created_at_ms) VALUES ('upload', 'bad.csv', 'rejected', 1000)",
        "CHECK constraint failed",
    )
    .await;
    expect_error(
        &pool,
        "INSERT INTO imports (origin, original_filename, status, created_at_ms) VALUES ('upload', 'ok.csv', 'imported', 1000)",
        "CHECK constraint failed",
    )
    .await;

    // Staged import may be updated to imported; its blob already exists.
    sqlx::query("INSERT INTO imports (id, origin, original_filename, source_path, sha256, byte_size, blob_id, status, detected_format, parser, parser_version, created_at_ms) VALUES (1, 'watcher', 'sample.csv', '/watched/sample.csv', ?, 27, 1, 'staged', 'mangohud_frames', 'mangohud_frames', 'mangohud-frames-v1', 1000)")
        .bind("a".repeat(64))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE imports SET status = 'imported', run_id = 1, completed_at_ms = 1001 WHERE id = 1",
    )
    .execute(&pool)
    .await
    .unwrap();
    expect_error(
        &pool,
        "UPDATE imports SET status = 'duplicate' WHERE id = 1",
        "only staged imports may be updated",
    )
    .await;
    expect_error(&pool, "DELETE FROM imports WHERE id = 1", "append-only").await;

    // A staged import can also be completed as a duplicate or rejected-with-error.
    sqlx::query("INSERT INTO imports (id, origin, original_filename, status, created_at_ms) VALUES (2, 'watcher', 'dup.csv', 'staged', 1000)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE imports SET status = 'duplicate', completed_at_ms = 1001 WHERE id = 2")
        .execute(&pool)
        .await
        .unwrap();
    expect_error(
        &pool,
        "UPDATE imports SET status = 'imported', run_id = 1 WHERE id = 2",
        "only staged imports may be updated",
    )
    .await;

    sqlx::query("INSERT INTO imports (id, origin, original_filename, status, error_json, created_at_ms) VALUES (3, 'upload', 'bad.csv', 'rejected', '[]', 1000)")
        .execute(&pool)
        .await
        .unwrap();
    expect_error(
        &pool,
        "UPDATE imports SET status = 'staged' WHERE id = 3",
        "only staged imports may be updated",
    )
    .await;

    // Watched file state can be upserted (last observed state); import FK is enforced.
    sqlx::query("INSERT INTO watched_files (path, size_bytes, modified_at_ms, sha256, import_id, observed_at_ms) VALUES ('/watched/sample.csv', 27, 1000, ?, 1, 1000)")
        .bind("a".repeat(64))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE watched_files SET observed_at_ms = 2000, import_id = 2 WHERE path = '/watched/sample.csv'")
        .execute(&pool)
        .await
        .unwrap();
    expect_error(
        &pool,
        "INSERT INTO watched_files (path, size_bytes, modified_at_ms, import_id, observed_at_ms) VALUES ('/watched/bad.csv', 1, 1000, 999, 1000)",
        "FOREIGN KEY constraint failed",
    )
    .await;
}

#[tokio::test]
async fn foreign_keys_restrict_deleting_parent_rows() {
    let (_dir, pool) = setup().await;
    seed_catalogue(&pool).await;
    seed_blob_and_run(&pool).await;
    seed_run_revision(&pool, 1).await;
    seed_log_data(&pool).await;

    expect_error(
        &pool,
        "DELETE FROM games WHERE id = 1",
        "FOREIGN KEY constraint failed",
    )
    .await;
    expect_error(
        &pool,
        "DELETE FROM ports WHERE id = 1",
        "FOREIGN KEY constraint failed",
    )
    .await;
    expect_error(
        &pool,
        "DELETE FROM builds WHERE id = 1",
        "FOREIGN KEY constraint failed",
    )
    .await;
    expect_error(
        &pool,
        "DELETE FROM log_blobs WHERE id = 1",
        "FOREIGN KEY constraint failed",
    )
    .await;
    expect_error(
        &pool,
        "DELETE FROM runs WHERE id = 1",
        "FOREIGN KEY constraint failed",
    )
    .await;
}

#[tokio::test]
async fn backup_copy_can_be_opened_from_a_consistent_snapshot() {
    // Phase 1 verifies the snapshot method is usable with the schema; the
    // /api/backup route itself arrives in a later phase.
    let (_dir, pool) = setup().await;
    seed_catalogue(&pool).await;

    let backup_dir = tempfile::tempdir().unwrap();
    let backup_path = backup_dir.path().join("portwatch-backup.sqlite");
    let sql = format!(
        "VACUUM INTO '{}'",
        backup_path.to_string_lossy().replace('\'', "''")
    );
    sqlx::query(&sql)
        .execute(&pool)
        .await
        .expect("VACUUM INTO snapshot");

    let backup_pool = open_and_migrate(Path::new(&backup_path))
        .await
        .expect("backup opens and migrates cleanly");
    let title: String = sqlx::query_scalar("SELECT title FROM games WHERE id = 1")
        .fetch_one(&backup_pool)
        .await
        .unwrap();
    assert_eq!(title, "GTA VI");
    let tables: Vec<String> = sqlx::query(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'run_analyses'",
    )
    .fetch_all(&backup_pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| row.get::<String, _>("name"))
    .collect();
    assert_eq!(tables, vec!["run_analyses".to_string()]);
    backup_pool.close().await;
}
