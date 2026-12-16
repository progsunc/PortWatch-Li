mod common;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use common::{BUILDWATCH_SAMPLE, MANGOHUD_SAMPLE, VICTORY_FRAME_LOG};
use http_body_util::BodyExt;
use portwatch_server::app::{AppState, router};
use portwatch_server::config::Config;
use portwatch_server::db::open_and_migrate;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

struct TestEnv {
    _dir: TempDir,
    app: Router,
}

async fn setup() -> TestEnv {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("phase3-test.sqlite");
    let pool = open_and_migrate(&db_path).await.expect("migrate");
    let config = Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        database_url: "sqlite://unused".to_string(),
        watch_dir: None,
        poll_seconds: 1,
        max_upload_mb: 8,
        web_dir: Some(dir.path().join("missing-web")),
        backup_dir: dir.path().join("backups"),
        allow_non_loopback: false,
    };
    let state = AppState::new(pool, config);
    let app = router(state);
    TestEnv { _dir: dir, app }
}

async fn call_raw(
    app: &Router,
    method: Method,
    uri: &str,
    body: Vec<u8>,
    content_type: Option<&str>,
) -> (StatusCode, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(content_type) = content_type {
        builder = builder.header(header::CONTENT_TYPE, content_type);
    }
    let request = builder.body(Body::from(body)).expect("request");
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes()
        .to_vec();
    (status, bytes)
}

async fn call_json(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let bytes = match body {
        Some(value) => serde_json::to_vec(&value).unwrap(),
        None => Vec::new(),
    };
    let (status, response_bytes) =
        call_raw(app, method, uri, bytes, Some("application/json")).await;
    let value = if response_bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&response_bytes).unwrap_or_else(|error| {
            panic!(
                "response was not JSON ({error}): {}",
                String::from_utf8_lossy(&response_bytes)
            )
        })
    };
    (status, value)
}

async fn upload(env: &TestEnv, filename: &str, bytes: &[u8]) -> Value {
    let uri = format!("/api/imports?filename={filename}");
    let (status, raw) = call_raw(
        &env.app,
        Method::POST,
        &uri,
        bytes.to_vec(),
        Some("application/octet-stream"),
    )
    .await;
    let value: Value = serde_json::from_slice(&raw).expect("upload json");
    assert_eq!(status, StatusCode::CREATED, "{value}");
    value
}

fn body_with(build: &str, target_fps: Option<f64>, ratings: Value, overrides: Value) -> Value {
    let mut body = json!({
        "game": {"slug": "test-game", "title": "TEST GAME"},
        "port": {"slug": "test-port", "name": "TEST PORT"},
        "build": {"version": build},
        "run": {
            "gpu": "TEST GPU",
            "cpu": "TEST CPU",
            "driver": "TEST DRIVER",
            "mesa": "TEST MESA",
            "kernel": "TEST KERNEL",
            "runtime": "TEST RUNTIME",
            "resolution": "1920x1080",
            "preset": "TEST PRESET",
            "upscaler": "TEST UPSCALER",
            "frame_generation": "TEST FG OFF",
            "ray_tracing": "TEST RT OFF",
            "scene": "TEST SCENE",
            "tester_notes": "TEST NOTES"
        },
        "ratings": ratings,
        "reason": "TEST completion reason"
    });
    if let Some(target) = target_fps {
        body["run"]["target_fps"] = json!(target);
    }
    merge_json(&mut body, overrides);
    body
}

fn merge_json(target: &mut Value, patch: Value) {
    match (target, patch) {
        (Value::Object(target_map), Value::Object(patch_map)) => {
            for (key, value) in patch_map {
                if let Some(existing) = target_map.get_mut(&key) {
                    if existing.is_object() && value.is_object() {
                        merge_json(existing, value);
                    } else {
                        *existing = value;
                    }
                } else {
                    target_map.insert(key, value);
                }
            }
        }
        (target, patch) => *target = patch,
    }
}

async fn complete(env: &TestEnv, filename: &str, bytes: &[u8], body: Value) -> Value {
    let uploaded = upload(env, filename, bytes).await;
    let import_id = uploaded["id"].as_i64().unwrap();
    let (status, completed) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/imports/{import_id}/complete"),
        Some(body),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{completed}");
    completed
}

fn synthetic_log(rows: usize, base_fps: f64) -> Vec<u8> {
    let mut text = String::from("fps,frametime\n");
    for index in 0..rows {
        let jitter = (index % 5) as f64 * 0.03;
        let frametime = 1000.0 / (base_fps + jitter);
        let fps = 1000.0 / frametime;
        text.push_str(&format!("{fps:.4},{frametime:.4}\n"));
    }
    text.into_bytes()
}

fn complete_ratings(fidelity: u8) -> Value {
    json!({"crashes": 0, "hangs": 0, "artifact_events": 0, "fidelity": fidelity})
}

fn compare_uri(ids: &[i64]) -> String {
    let parts: Vec<String> = ids.iter().map(|id| format!("run:{id}")).collect();
    format!("/api/compare?ids={}", parts.join(","))
}

#[tokio::test]
async fn winner_requires_comparable_same_method_and_identical_leaf_sets() {
    let env = setup().await;

    // Same method, comparable, identical leaf sets: winner is declared with deltas.
    let run1 = complete(
        &env,
        "fast.csv",
        &synthetic_log(120, 50.0),
        body_with("TEST BUILD A", Some(60.0), complete_ratings(4), json!({})),
    )
    .await["run"]["id"]
        .as_i64()
        .unwrap();
    let run2 = complete(
        &env,
        "slow.csv",
        &synthetic_log(120, 30.0),
        body_with("TEST BUILD B", Some(60.0), complete_ratings(4), json!({})),
    )
    .await["run"]["id"]
        .as_i64()
        .unwrap();

    let (status, same) = call_json(&env.app, Method::GET, &compare_uri(&[run1, run2]), None).await;
    assert_eq!(status, StatusCode::OK, "{same}");
    assert_eq!(same["comparable"], true);
    assert_eq!(same["method_differs"], false);
    assert_eq!(same["winner"]["run_id"], run1);
    assert_eq!(same["winner_run_id"], run1);
    assert_eq!(same["scores"]["same_method"], true);
    assert!(same["scores"]["composite_score"]["delta"].as_f64().unwrap() < 0.0);
    let component_deltas = same["scores"]["components"].as_array().unwrap();
    assert_eq!(component_deltas.len(), 4);
    assert!(
        component_deltas
            .iter()
            .any(|component| component["deltas"][0]["delta"].is_number()),
        "{component_deltas:?}"
    );
    let leaf_deltas = same["scores"]["leaves"].as_array().unwrap();
    assert_eq!(leaf_deltas.len(), 7);
    assert!(
        leaf_deltas
            .iter()
            .filter(|leaf| leaf["slots"][0]["present"] == true)
            .all(|leaf| leaf["deltas"][0]["delta"].is_number()),
        "{leaf_deltas:?}"
    );
    let avg_row = same["metric_rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == "average_fps")
        .unwrap();
    assert_eq!(avg_row["method_differs"], false);
    assert!(avg_row["deltas"][0]["delta"].is_number());

    // Three slots with identical method and leaf sets still resolve a winner.
    let run3 = complete(
        &env,
        "fastest.csv",
        &synthetic_log(120, 55.0),
        body_with("TEST BUILD C", Some(60.0), complete_ratings(4), json!({})),
    )
    .await["run"]["id"]
        .as_i64()
        .unwrap();
    let (status, three) = call_json(
        &env.app,
        Method::GET,
        &compare_uri(&[run1, run2, run3]),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{three}");
    assert_eq!(three["slots"].as_array().unwrap().len(), 3);
    assert_eq!(three["winner"]["run_id"], run3);
    assert_eq!(three["winner"]["slot"], 2);
    assert_eq!(
        three["scores"]["components"][0]["deltas"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // Same method, comparable, different leaf sets (run4 omitted ratings): no winner.
    let run4 = complete(
        &env,
        "unrated.csv",
        &synthetic_log(120, 35.0),
        body_with(
            "TEST BUILD D",
            Some(60.0),
            Value::Null,
            json!({"ratings": null}),
        ),
    )
    .await["run"]["id"]
        .as_i64()
        .unwrap();
    let (status, leaves_differ) =
        call_json(&env.app, Method::GET, &compare_uri(&[run1, run4]), None).await;
    assert_eq!(status, StatusCode::OK, "{leaves_differ}");
    assert_eq!(leaves_differ["comparable"], true);
    assert_eq!(leaves_differ["method_differs"], false);
    assert_eq!(leaves_differ["winner"], Value::Null);
    assert_eq!(leaves_differ["winner_run_id"], Value::Null);
    assert_eq!(leaves_differ["winner_reason"], "different evidence sets");
    // Missing leaves have no delta.
    let missing_leaf = leaves_differ["scores"]["leaves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|leaf| leaf["id"] == "stability")
        .unwrap();
    assert_eq!(missing_leaf["deltas"][0]["delta"], Value::Null);
    assert_eq!(missing_leaf["deltas"][0]["outcome"], "missing");

    // Cross-method comparison: no winner, no score deltas, metric deltas suppressed.
    let run5 = complete(
        &env,
        "buildwatch.json",
        BUILDWATCH_SAMPLE,
        body_with("TEST BUILD E", Some(60.0), complete_ratings(4), json!({})),
    )
    .await["run"]["id"]
        .as_i64()
        .unwrap();
    let (status, cross) = call_json(&env.app, Method::GET, &compare_uri(&[run1, run5]), None).await;
    assert_eq!(status, StatusCode::OK, "{cross}");
    assert_eq!(cross["comparable"], true);
    assert_eq!(cross["method_differs"], true);
    assert_eq!(cross["winner"], Value::Null);
    assert_eq!(cross["winner_run_id"], Value::Null);
    assert_eq!(cross["winner_reason"], "different measurement methods");
    assert_eq!(cross["scores"]["same_method"], false);
    assert_eq!(cross["scores"]["composite_score"]["delta"], Value::Null);
    for component in cross["scores"]["components"].as_array().unwrap() {
        assert_eq!(component["deltas"][0]["delta"], Value::Null);
        assert_eq!(component["deltas"][0]["outcome"], "method_differs");
    }
    for leaf in cross["scores"]["leaves"].as_array().unwrap() {
        assert_eq!(leaf["deltas"][0]["delta"], Value::Null);
    }
    let avg_row = cross["metric_rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == "average_fps")
        .unwrap();
    assert_eq!(avg_row["method_differs"], true);
    assert_eq!(avg_row["values"][0]["method"], "log_measured");
    assert_eq!(avg_row["values"][1]["method"], "buildwatch_reported");
    assert_eq!(avg_row["deltas"][0]["delta"], Value::Null);
    assert_eq!(avg_row["deltas"][0]["outcome"], "method_differs");

    // Not comparable: blocking field differs, winner null with listed fields.
    let run6 = complete(
        &env,
        "different-scene.csv",
        &synthetic_log(120, 45.0),
        body_with(
            "TEST BUILD F",
            Some(60.0),
            complete_ratings(4),
            json!({"run": {"scene": "TEST SCENE DIFFERENT"}}),
        ),
    )
    .await["run"]["id"]
        .as_i64()
        .unwrap();
    let (status, not_comparable) =
        call_json(&env.app, Method::GET, &compare_uri(&[run1, run6]), None).await;
    assert_eq!(status, StatusCode::OK, "{not_comparable}");
    assert_eq!(not_comparable["comparable"], false);
    assert_eq!(not_comparable["winner"], Value::Null);
    assert_eq!(not_comparable["winner_run_id"], Value::Null);
    let reason = not_comparable["winner_reason"].as_str().unwrap();
    assert!(reason.starts_with("not comparable:"), "{reason}");
    assert!(reason.contains("scene"), "{reason}");
}

#[tokio::test]
async fn series_route_downsampling_histogram_aggregate_and_bad_ids() {
    let env = setup().await;
    let victory = complete(
        &env,
        "victory_2026-12-11_15-07-05.csv",
        VICTORY_FRAME_LOG,
        body_with(
            "TEST SERIES BUILD",
            Some(60.0),
            complete_ratings(3),
            json!({}),
        ),
    )
    .await;
    let run_id = victory["run"]["id"].as_i64().unwrap();
    let full_frames_over_1s = victory["run"]["metrics"]["frames_over_1s"]["value"]
        .as_u64()
        .unwrap();

    let (status, series) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/runs/{run_id}/series"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{series}");
    assert_eq!(series["has_series"], true);
    assert_eq!(series["parser"], "mangohud_frames");
    assert_eq!(series["source_frame_count"], 24_822);
    assert_eq!(series["requested_points"], 1200);
    let time = series["time_s"].as_array().unwrap();
    let frametimes = series["frametime_ms"].as_array().unwrap();
    assert_eq!(time.len(), frametimes.len());
    assert!(time.len() <= 1200, "downsampled length {}", time.len());
    assert!(
        time.len() >= 1000,
        "expected dense output, got {}",
        time.len()
    );
    assert!(
        frametimes
            .iter()
            .filter_map(Value::as_f64)
            .any(|value| (value - 1_056.88).abs() < 1e-6),
        "1,056.88 ms stall was not preserved by min/max bucketing"
    );
    // The bucket min/max arrays also keep the full-series extremes.
    let bucket_max = series["frametime_bucket_max_ms"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_f64)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!((bucket_max - 1_056.88).abs() < 1e-6, "max {bucket_max}");
    let histogram = &series["fps_histogram"];
    assert_eq!(histogram["bin_width_fps"], 5.0);
    let bins = histogram["bins"].as_array().unwrap();
    assert!(!bins.is_empty());
    let histogram_total: u64 = bins.iter().map(|bin| bin["count"].as_u64().unwrap()).sum();
    assert_eq!(histogram_total, 24_822);
    assert_eq!(
        series["frames_over_1s"].as_u64().unwrap(),
        full_frames_over_1s
    );
    assert!(series["frames_over_1s"].as_u64().unwrap() >= 1);
    assert!(
        !series
            .to_string()
            .contains(env._dir.path().to_string_lossy().as_ref())
    );

    // points controls the maximum output sample count, and min/max keeps the stall.
    let (status, small) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/runs/{run_id}/series?points=200"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{small}");
    let small_values = small["frametime_ms"].as_array().unwrap();
    assert!(small_values.len() <= 200);
    assert!(
        small_values
            .iter()
            .filter_map(Value::as_f64)
            .any(|value| (value - 1_056.88).abs() < 1e-6)
    );

    // 17,235-frame MangoHud sample carries the 12,044.4 ms stall; even at the
    // 100-point minimum with min/max bucketing both extremes survive.
    let mangohud = complete(
        &env,
        "mangohud_sample.csv",
        MANGOHUD_SAMPLE,
        body_with(
            "TEST MANGOHUD SERIES",
            Some(60.0),
            complete_ratings(3),
            json!({}),
        ),
    )
    .await;
    let mangohud_run_id = mangohud["run"]["id"].as_i64().unwrap();
    let (status, mangohud_series) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/runs/{mangohud_run_id}/series?points=100"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{mangohud_series}");
    assert_eq!(mangohud_series["source_frame_count"], 17_235);
    assert!(
        mangohud_series["frametime_ms"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_f64)
            .any(|value| (value - 12_044.4).abs() < 1e-6),
        "12,044.4 ms stall was not preserved by min/max bucketing"
    );

    let (status, max_points) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/runs/{run_id}/series?points=5000"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(max_points["frametime_ms"].as_array().unwrap().len() <= 5000);
    assert!(max_points["frametime_ms"].as_array().unwrap().len() > 1200);

    // BuildWatch aggregate run: clear 200 with has_series=false and no arrays.
    let aggregate = complete(
        &env,
        "buildwatch.json",
        BUILDWATCH_SAMPLE,
        body_with("TEST AGGREGATE", Some(60.0), complete_ratings(3), json!({})),
    )
    .await;
    let aggregate_run_id = aggregate["run"]["id"].as_i64().unwrap();
    let (status, aggregate_series) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/runs/{aggregate_run_id}/series"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{aggregate_series}");
    assert_eq!(aggregate_series["has_series"], false);
    assert_eq!(aggregate_series["aggregate_only"], true);
    assert_eq!(aggregate_series["parser"], "buildwatch");
    assert_eq!(
        aggregate_series["message"],
        "aggregate only, no per-frame data"
    );
    for absent in [
        "time_s",
        "frametime_ms",
        "bucket_time_s",
        "frametime_bucket_min_ms",
        "frametime_bucket_max_ms",
        "fps_histogram",
        "frames_over_1s",
    ] {
        assert!(
            aggregate_series.get(absent).is_none(),
            "aggregate response must not contain {absent}: {aggregate_series}"
        );
    }

    // Bad ids and points validation.
    for (uri, expected_status, expected_code) in [
        (
            "/api/runs/notanid/series",
            StatusCode::BAD_REQUEST,
            "validation_failed",
        ),
        (
            "/api/runs/999999/series",
            StatusCode::NOT_FOUND,
            "not_found",
        ),
        (
            &format!("/api/runs/{run_id}/series?points=99"),
            StatusCode::BAD_REQUEST,
            "validation_failed",
        ),
        (
            &format!("/api/runs/{run_id}/series?points=5001"),
            StatusCode::BAD_REQUEST,
            "validation_failed",
        ),
        (
            &format!("/api/runs/{run_id}/series?points=abc"),
            StatusCode::BAD_REQUEST,
            "validation_failed",
        ),
    ] {
        let (status, error) = call_json(&env.app, Method::GET, uri, None).await;
        assert_eq!(status, expected_status, "{uri}: {error}");
        assert_eq!(error["error"]["code"], expected_code, "{uri}: {error}");
        if expected_code == "validation_failed" {
            assert!(
                error["error"]["issues"][0]["field"].is_string(),
                "{uri}: {error}"
            );
        }
    }
}
