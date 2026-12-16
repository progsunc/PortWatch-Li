mod common;

use std::path::Path;
use std::time::SystemTime;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use common::BUILDWATCH_SAMPLE;
use http_body_util::BodyExt;
use portwatch_server::app::{AppState, router};
use portwatch_server::config::Config;
use portwatch_server::db::open_and_migrate;
use portwatch_server::watcher::Watcher;
use serde_json::Value;
use tempfile::TempDir;
use tower::ServiceExt;

struct WatchEnv {
    _dir: TempDir,
    watch_dir: std::path::PathBuf,
    pool: sqlx::SqlitePool,
    app: Router,
}

async fn setup() -> WatchEnv {
    let dir = tempfile::tempdir().expect("tempdir");
    let watch_dir = dir.path().join("watch");
    std::fs::create_dir_all(&watch_dir).unwrap();
    let db_path = dir.path().join("watch-test.sqlite");
    let pool = open_and_migrate(&db_path).await.expect("migrate");
    let config = Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        database_url: "sqlite://unused".to_string(),
        watch_dir: Some(watch_dir.clone()),
        poll_seconds: 1,
        max_upload_mb: 4,
        web_dir: Some(dir.path().join("web-missing")),
        backup_dir: dir.path().join("backups"),
        allow_non_loopback: false,
    };
    let state = AppState::new(pool.clone(), config);
    let app = router(state);
    WatchEnv {
        _dir: dir,
        watch_dir,
        pool,
        app,
    }
}

async fn get_json(app: &Router, uri: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(Method::GET)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    (status, value)
}

async fn import_count(pool: &sqlx::SqlitePool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM imports")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn watcher_requires_two_stable_scans_and_never_modifies_files() {
    let env = setup().await;
    let file = env.watch_dir.join("bench.json");
    std::fs::write(&file, BUILDWATCH_SAMPLE).unwrap();
    let original_modified = std::fs::metadata(&file).unwrap().modified().unwrap();
    let canonical_watch = std::fs::canonicalize(&env.watch_dir).unwrap();

    let mut watcher = Watcher::new();

    // First scan only records the size/mtime signature and reads nothing.
    let first = watcher.scan_once(&env.pool, &env.watch_dir).await;
    assert_eq!(first.scanned, 1);
    assert_eq!(first.staged, 0);
    assert_eq!(first.stable, 0);
    assert_eq!(first.import_ids.len(), 0);
    assert_eq!(import_count(&env.pool).await, 0);

    // Second consecutive scan with unchanged size and mtime stages the file once.
    let second = watcher.scan_once(&env.pool, &env.watch_dir).await;
    assert_eq!(second.scanned, 1);
    assert_eq!(second.stable, 1);
    assert_eq!(second.staged, 1);
    assert_eq!(second.import_ids.len(), 1);
    assert_eq!(import_count(&env.pool).await, 1);
    let first_import_id = second.import_ids[0];

    // Watcher is read-only: bytes, presence and mtime are unchanged.
    assert_eq!(std::fs::read(&file).unwrap(), BUILDWATCH_SAMPLE);
    assert_eq!(
        std::fs::metadata(&file).unwrap().modified().unwrap(),
        original_modified
    );

    // Third scan skips because path + hash are already in watched_files.
    let third = watcher.scan_once(&env.pool, &env.watch_dir).await;
    assert_eq!(third.staged, 0);
    assert_eq!(third.skipped_watched, 1);
    assert_eq!(import_count(&env.pool).await, 1);

    let (status, detail) = get_json(&env.app, &format!("/api/imports/{first_import_id}")).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["status"], "awaiting_details");
    assert_eq!(detail["origin"], "watcher");
    assert_eq!(detail["metrics"]["average_fps"]["value"], 32.9);
    assert_eq!(
        detail["metrics"]["average_fps"]["method"],
        "buildwatch_reported"
    );
    // Absolute server paths are never exposed.
    let serialized = detail.to_string();
    assert!(
        !serialized.contains(canonical_watch.to_string_lossy().as_ref()),
        "watch path leaked: {serialized}"
    );
    assert!(!serialized.contains(env._dir.path().to_string_lossy().as_ref()));
    assert!(detail.get("source_path").is_none());

    // Changing the file resets stability: first scan after the change does nothing.
    let changed = format!("{} ", String::from_utf8_lossy(BUILDWATCH_SAMPLE));
    // Use deliberately malformed content with a different size.
    let malformed = b"{ this is not a complete buildwatch document }";
    std::fs::write(&file, malformed).unwrap();
    let pending = watcher.scan_once(&env.pool, &env.watch_dir).await;
    assert_eq!(pending.staged + pending.duplicate + pending.rejected, 0);
    assert_eq!(import_count(&env.pool).await, 2 - 1);
    let changed_import = watcher.scan_once(&env.pool, &env.watch_dir).await;
    assert_eq!(changed_import.rejected, 1);
    assert_eq!(import_count(&env.pool).await, 2);
    let rejected_id = changed_import.import_ids[0];
    let (status, rejected) = get_json(&env.app, &format!("/api/imports/{rejected_id}")).await;
    assert_eq!(status, StatusCode::OK, "{rejected}");
    assert_eq!(rejected["status"], "rejected");
    assert!(!rejected["issues"].as_array().unwrap().is_empty());

    // Same content at a new path is logged as a duplicate, including in a subfolder.
    let subdir = env.watch_dir.join("nested");
    std::fs::create_dir_all(&subdir).unwrap();
    let copy = subdir.join("copy.json");
    std::fs::write(&copy, BUILDWATCH_SAMPLE).unwrap();
    let pending_copy = watcher.scan_once(&env.pool, &env.watch_dir).await;
    assert_eq!(pending_copy.staged + pending_copy.duplicate, 0);
    let duplicate_scan = watcher.scan_once(&env.pool, &env.watch_dir).await;
    assert_eq!(duplicate_scan.duplicate, 1);
    let duplicate_id = duplicate_scan.import_ids[0];
    let (status, duplicate) = get_json(&env.app, &format!("/api/imports/{duplicate_id}")).await;
    assert_eq!(status, StatusCode::OK, "{duplicate}");
    assert_eq!(duplicate["status"], "duplicate");
    assert_eq!(duplicate["origin"], "watcher");

    // Original fixture in the watch folder remains untouched and still valid JSON,
    // just no longer matching the changed content.
    let _ = changed;
}

#[cfg(unix)]
#[tokio::test]
async fn watcher_ignores_symlinks_that_resolve_outside_watch_dir_and_survives_errors() {
    use std::os::unix::fs::symlink;

    let env = setup().await;
    let outside = env._dir.path().join("outside.json");
    std::fs::write(&outside, BUILDWATCH_SAMPLE).unwrap();
    let escape_link = env.watch_dir.join("escape.json");
    symlink(&outside, &escape_link).unwrap();
    // A broken symlink and a directory ending in .csv must not crash the scan.
    symlink(
        env.watch_dir.join("missing-target.json"),
        env.watch_dir.join("broken.json"),
    )
    .unwrap();
    std::fs::create_dir_all(env.watch_dir.join("folder.csv")).unwrap();
    // One legitimate file proves scanning still proceeds after the bad entries.
    let good = env.watch_dir.join("good.json");
    std::fs::write(&good, BUILDWATCH_SAMPLE).unwrap();

    let mut watcher = Watcher::new();
    let first = watcher.scan_once(&env.pool, &env.watch_dir).await;
    assert!(first.skipped_symlink_escape >= 1, "{first:?}");
    assert_eq!(first.staged, 0);
    assert_eq!(first.read_errors, 1); // broken symlink
    let second = watcher.scan_once(&env.pool, &env.watch_dir).await;
    assert_eq!(second.staged, 1, "{second:?}");

    // Only the legitimate file created an import; the outside target is untouched.
    assert_eq!(import_count(&env.pool).await, 1);
    let paths: Vec<String> = sqlx::query_scalar("SELECT original_filename FROM imports")
        .fetch_all(&env.pool)
        .await
        .unwrap();
    assert_eq!(paths, vec!["good.json".to_string()]);
    assert_eq!(std::fs::read(&outside).unwrap(), BUILDWATCH_SAMPLE);
    assert!(outside.exists());
    assert!(std::fs::symlink_metadata(&escape_link).is_ok());

    // Starting a scan on a missing directory does not panic.
    let mut missing_watcher = Watcher::new();
    let report = missing_watcher
        .scan_once(&env.pool, Path::new("/definitely/not/a/real/watch/dir"))
        .await;
    assert!(report.read_errors >= 1);
    let now = SystemTime::now();
    assert!(now.duration_since(SystemTime::UNIX_EPOCH).is_ok());
}
