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
use sqlx::Row;
use tempfile::TempDir;
use tower::ServiceExt;

struct TestEnv {
    _dir: TempDir,
    state: AppState,
    app: Router,
}

async fn setup_with_limit(max_upload_mb: u64) -> TestEnv {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("portwatch-test.sqlite");
    let pool = open_and_migrate(&db_path).await.expect("migrate");
    let config = Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        database_url: "sqlite://unused".to_string(),
        watch_dir: None,
        poll_seconds: 1,
        max_upload_mb,
        web_dir: Some(dir.path().join("missing-web-dir")),
        backup_dir: dir.path().join("backups"),
        allow_non_loopback: false,
    };
    let state = AppState::new(pool, config);
    let app = router(state.clone());
    TestEnv {
        _dir: dir,
        state,
        app,
    }
}

async fn setup() -> TestEnv {
    setup_with_limit(4).await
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

async fn upload_bytes(env: &TestEnv, filename: &str, bytes: &[u8]) -> (StatusCode, Value) {
    let uri = format!("/api/imports?filename={filename}");
    let (status, response) = call_raw(
        &env.app,
        Method::POST,
        &uri,
        bytes.to_vec(),
        Some("application/octet-stream"),
    )
    .await;
    let value: Value = serde_json::from_slice(&response).expect("json upload response");
    (status, value)
}

fn complete_body(
    game: (&str, &str),
    port: (&str, &str),
    build: &str,
    fidelity: u8,
    overrides: Value,
) -> Value {
    let mut body = json!({
        "game": {"slug": game.0, "title": game.1},
        "port": {"slug": port.0, "name": port.1},
        "build": {"version": build, "commit": "testcommit", "date": "2026-01-02"},
        "run": {
            "gpu": "TEST GPU 1",
            "cpu": "TEST CPU 1",
            "driver": "TEST DRIVER 1",
            "mesa": "TEST MESA 1",
            "kernel": "TEST KERNEL 1",
            "runtime": "TEST RUNTIME 1",
            "resolution": "1920x1080",
            "preset": "TEST PRESET 1",
            "upscaler": "TEST UPSCALER 1",
            "frame_generation": "TEST FG OFF",
            "ray_tracing": "TEST RT OFF",
            "scene": "TEST SCENE 1",
            "target_fps": 60,
            "tester_notes": "TEST NOTES ONLY - synthetic test metadata"
        },
        "ratings": {
            "crashes": 0,
            "hangs": 0,
            "artifact_events": 0,
            "fidelity": fidelity
        },
        "reason": "TEST completion reason",
        "source": "upload"
    });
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

fn synthetic_frame_log(rows: usize) -> Vec<u8> {
    let mut text = String::from("fps,frametime\n");
    for index in 0..rows {
        let jitter = (index % 5) as f64 * 0.02;
        let frametime = 16.6667 + jitter;
        let fps = 1000.0 / frametime;
        text.push_str(&format!("{fps:.4},{frametime:.4}\n"));
    }
    text.into_bytes()
}

async fn create_completed_run(env: &TestEnv, filename: &str, bytes: &[u8], body: Value) -> Value {
    let (status, uploaded) = upload_bytes(env, filename, bytes).await;
    assert_eq!(status, StatusCode::CREATED, "{uploaded}");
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

async fn count(env: &TestEnv, table: &str) -> i64 {
    sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
        .fetch_one(&env.state.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn upload_ok_duplicate_malformed_and_oversized() {
    let env = setup().await;

    let (status, uploaded) =
        upload_bytes(&env, "buildwatch_benchmark.json", BUILDWATCH_SAMPLE).await;
    assert_eq!(status, StatusCode::CREATED, "{uploaded}");
    assert_eq!(uploaded["duplicate"], false);
    assert_eq!(uploaded["status"], "awaiting_details");
    assert_eq!(uploaded["origin"], "upload");
    assert_eq!(uploaded["parser"], "buildwatch");
    assert_eq!(uploaded["parser_version"], "buildwatch-json-v1");
    assert_eq!(
        uploaded["metrics"]["average_fps"]["value"]
            .as_f64()
            .unwrap(),
        32.9
    );
    assert_eq!(
        uploaded["metrics"]["average_fps"]["method"],
        "buildwatch_reported"
    );
    let import_id = uploaded["id"].as_i64().unwrap();
    assert_eq!(count(&env, "imports").await, 1);
    assert_eq!(count(&env, "log_blobs").await, 1);
    assert_eq!(count(&env, "runs").await, 0);

    // Duplicate content: returns the existing staged import and writes nothing.
    let (status, duplicate) = upload_bytes(&env, "renamed-copy.json", BUILDWATCH_SAMPLE).await;
    assert_eq!(status, StatusCode::OK, "{duplicate}");
    assert_eq!(duplicate["duplicate"], true);
    assert_eq!(duplicate["import_id"], import_id);
    assert_eq!(duplicate["import"]["id"], import_id);
    assert_eq!(duplicate["import"]["status"], "awaiting_details");
    assert_eq!(count(&env, "imports").await, 1);
    assert_eq!(count(&env, "log_blobs").await, 1);

    // Malformed per-frame CSV: 422 with per-line issues and only a rejected import row.
    let malformed = b"fps,frametime\n60,not-a-number\n";
    let (status, rejected) = upload_bytes(&env, "malformed.csv", malformed).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{rejected}");
    assert_eq!(rejected["error"]["code"], "parse_failed");
    let issues = rejected["error"]["issues"].as_array().unwrap();
    assert!(!issues.is_empty());
    assert_eq!(issues[0]["code"], "invalid_number");
    assert_eq!(issues[0]["line"], 2);
    assert_eq!(count(&env, "imports").await, 2);
    assert_eq!(count(&env, "log_blobs").await, 1);
    assert_eq!(count(&env, "runs").await, 0);
    let rejected_status: Option<String> =
        sqlx::query_scalar("SELECT status FROM imports WHERE id = 2")
            .fetch_optional(&env.state.pool)
            .await
            .unwrap();
    assert_eq!(rejected_status.as_deref(), Some("rejected"));

    // Malformed JSON carries line/column in its issue list.
    let (status, bad_json) = upload_bytes(&env, "bad.json", b"{ not valid json").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let issues = bad_json["error"]["issues"].as_array().unwrap();
    assert_eq!(issues[0]["code"], "invalid_json");
    assert!(issues[0]["line"].as_u64().unwrap() >= 1);
    assert_eq!(count(&env, "log_blobs").await, 1);

    // Path components in the filename query are stripped.
    let minimal = synthetic_frame_log(20);
    let (status, clean_name) = upload_bytes(&env, "..%2F..%2Fsecret%2Flog.csv", &minimal).await;
    assert_eq!(status, StatusCode::CREATED, "{clean_name}");
    assert_eq!(clean_name["filename"], "log.csv");
    assert!(!clean_name.to_string().contains("secret"));
}

#[tokio::test]
async fn oversized_upload_is_rejected_without_writes() {
    let env = setup_with_limit(1).await;
    let oversized = vec![b'x'; 1024 * 1024 + 1];
    let (status, body) = upload_bytes(&env, "too-big.csv", &oversized).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{body}");
    assert_eq!(body["error"]["code"], "upload_too_large");
    assert_eq!(count(&env, "imports").await, 0);
    assert_eq!(count(&env, "log_blobs").await, 0);
}

#[tokio::test]
async fn completion_rejects_incomplete_fields_and_ignores_client_metrics() {
    let env = setup().await;
    let (status, uploaded) =
        upload_bytes(&env, "buildwatch_benchmark.json", BUILDWATCH_SAMPLE).await;
    assert_eq!(status, StatusCode::CREATED);
    let import_id = uploaded["id"].as_i64().unwrap();

    let (status, missing) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/imports/{import_id}/complete"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{missing}");
    assert_eq!(missing["error"]["code"], "validation_failed");
    let fields: Vec<&str> = missing["error"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|issue| issue["field"].as_str())
        .collect();
    for expected in ["/game", "/port", "/build", "/reason"] {
        assert!(fields.contains(&expected), "missing {expected}: {fields:?}");
    }
    assert_eq!(count(&env, "games").await, 0);
    assert_eq!(count(&env, "ports").await, 0);
    assert_eq!(count(&env, "builds").await, 0);
    assert_eq!(count(&env, "runs").await, 0);

    let (status, partial) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/imports/{import_id}/complete"),
        Some(json!({
            "game": {"slug": "test-game"},
            "port": {"slug": "test-port"},
            "build": {"id": 1},
            "ratings": {"crashes": 1},
            "reason": "TEST"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{partial}");
    let fields: Vec<&str> = partial["error"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|issue| issue["field"].as_str())
        .collect();
    assert!(fields.contains(&"/game/title"), "{fields:?}");
    assert!(fields.contains(&"/port/name"), "{fields:?}");
    assert!(fields.contains(&"/ratings/hangs"), "{fields:?}");
    assert!(fields.contains(&"/ratings/artifact_events"), "{fields:?}");

    // Top-level run fields, extra client-supplied metrics/scores and overrides.
    let mut body = complete_body(
        ("test-game", "TEST GAME"),
        ("test-port", "TEST PORT"),
        "test-build-1",
        3,
        json!({}),
    );
    let run_obj = body["run"].as_object().cloned().unwrap();
    let map = body.as_object_mut().unwrap();
    map.remove("run");
    for (key, value) in run_obj {
        map.insert(key, value);
    }
    map.insert(
        "metrics".to_string(),
        json!({"average_fps": {"value": 9999.0, "method": "log_measured"}}),
    );
    map.insert("score".to_string(), json!({"composite_score": 100.0}));
    body["source"] = json!("upload");

    let (status, completed) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/imports/{import_id}/complete"),
        Some(body),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{completed}");
    let run = &completed["run"];
    let run_id = run["id"].as_i64().unwrap();
    assert_eq!(run["latest_revision"]["gpu"], "TEST GPU 1");
    assert_eq!(run["latest_revision"]["resolution"]["width"], 1920);
    assert_eq!(run["latest_revision"]["resolution"]["height"], 1080);
    assert_eq!(run["latest_revision"]["ratings"]["fidelity"], 3);
    assert_eq!(run["latest_revision"]["reason"], "TEST completion reason");
    assert_eq!(run["latest_revision"]["source"], "upload");
    // Stored metrics come from the parser/engine, not the request body.
    assert_eq!(
        run["metrics"]["average_fps"]["value"].as_f64().unwrap(),
        32.9
    );
    assert_eq!(
        run["metrics"]["average_fps"]["method"],
        "buildwatch_reported"
    );
    assert_eq!(run["metrics"]["frame_count"], Value::Null);
    assert_eq!(run["metrics"]["reported_total_frames"]["value"], 18744);
    // BuildWatch is aggregate-only, so even complete blocking fields are Medium.
    assert_eq!(run["score"]["confidence"]["level"], "medium");
    assert_eq!(run["verified"], false);
    assert_eq!(completed["build"]["verified"], false);
    assert_eq!(completed["build"]["representative_run_id"], run_id);
    assert_eq!(completed["import"]["status"], "imported");
    assert_eq!(completed["import"]["run_id"], run_id);
    assert_eq!(count(&env, "games").await, 1);
    assert_eq!(count(&env, "ports").await, 1);
    assert_eq!(count(&env, "builds").await, 1);
    assert_eq!(count(&env, "runs").await, 1);
    assert_eq!(count(&env, "run_revisions").await, 1);
    assert_eq!(count(&env, "run_analyses").await, 1);

    let (status, imported_again) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/imports/{import_id}/complete"),
        Some(complete_body(
            ("test-game", "TEST GAME"),
            ("test-port", "TEST PORT"),
            "test-build-1",
            3,
            json!({}),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{imported_again}");
    assert_eq!(imported_again["error"]["code"], "already_completed");
}

#[tokio::test]
async fn completion_prefills_parser_metadata_and_body_overrides_it() {
    let env = setup().await;
    let (status, uploaded) = upload_bytes(&env, "prefill.json", BUILDWATCH_SAMPLE).await;
    assert_eq!(status, StatusCode::CREATED);
    let import_id = uploaded["id"].as_i64().unwrap();
    let prefill = &uploaded["prefill"];
    assert_eq!(prefill["target_fps"], 30.0);
    assert_eq!(prefill["resolution"]["width"], 1920);
    assert_eq!(prefill["resolution"]["height"], 1080);
    assert_eq!(prefill["scene"], "downtown");
    assert_eq!(prefill["upscaler"], "FSR 4 Quality");
    assert_eq!(prefill["ray_tracing"], "On");
    assert_eq!(prefill["frame_generation"], "Disabled");

    let body = json!({
        "game": {"slug": "test-prefill-game", "title": "TEST PREFILL GAME"},
        "port": {"slug": "test-prefill-port", "name": "TEST PREFILL PORT"},
        "build": {"version": "test-prefill-build"},
        "run": {"cpu": "TEST OVERRIDE CPU", "gpu": null},
        "ratings": {"crashes": 0, "hangs": 0, "artifact_events": 0, "fidelity": 3},
        "reason": "TEST prefill completion"
    });
    let (status, completed) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/imports/{import_id}/complete"),
        Some(body),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{completed}");
    let revision = &completed["run"]["latest_revision"];
    // Parser metadata was prefilled where not overridden.
    assert_eq!(revision["target_fps"], 30.0);
    assert_eq!(revision["resolution"]["width"], 1920);
    assert_eq!(revision["scene"], "downtown");
    assert_eq!(revision["upscaler"], "FSR 4 Quality");
    assert_eq!(revision["ray_tracing"], "On");
    assert_eq!(revision["frame_generation"], "Disabled");
    assert_eq!(revision["driver"], Value::Null);
    // Body override wins, and explicit null clears a prefilled field.
    assert_eq!(revision["cpu"], "TEST OVERRIDE CPU");
    assert_eq!(revision["gpu"], Value::Null);
    assert_eq!(revision["source"], "upload");
}

#[tokio::test]
async fn run_revision_requires_reason_and_recomputes_analysis() {
    let env = setup().await;
    let completed = create_completed_run(
        &env,
        "buildwatch_benchmark.json",
        BUILDWATCH_SAMPLE,
        complete_body(
            ("test-game", "TEST GAME"),
            ("test-port", "TEST PORT"),
            "test-build-1",
            3,
            json!({
                "ratings": Value::Null,
                "run": {"target_fps": 30}
            }),
        ),
    )
    .await;
    let run_id = completed["run"]["id"].as_i64().unwrap();
    assert_eq!(completed["run"]["score"]["confidence"]["level"], "low");
    assert_eq!(completed["run"]["revisions"].as_array().unwrap().len(), 1);

    let (status, no_reason) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/runs/{run_id}/revisions"),
        Some(json!({"run": {"gpu": "TEST GPU REVISED"}})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{no_reason}");
    assert_eq!(no_reason["error"]["code"], "validation_failed");
    let fields: Vec<&str> = no_reason["error"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|issue| issue["field"].as_str())
        .collect();
    assert!(fields.contains(&"/reason"), "{fields:?}");
    assert_eq!(count(&env, "run_revisions").await, 1);
    assert_eq!(count(&env, "run_analyses").await, 1);

    // Partial stability after a revision is rejected and rolled back.
    let (status, partial) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/runs/{run_id}/revisions"),
        Some(json!({
            "reason": "TEST partial ratings",
            "ratings": {"crashes": 0}
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{partial}");
    let fields: Vec<&str> = partial["error"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|issue| issue["field"].as_str())
        .collect();
    assert!(fields.contains(&"/ratings/hangs"), "{fields:?}");
    assert!(fields.contains(&"/ratings/artifact_events"), "{fields:?}");
    assert_eq!(count(&env, "run_revisions").await, 1);

    let (status, revised) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/runs/{run_id}/revisions"),
        Some(json!({
            "reason": "TEST add ratings and correct GPU",
            "source": "web",
            "run": {"gpu": "TEST GPU REVISED"},
            "ratings": {"crashes": 0, "hangs": 0, "artifact_events": 0, "fidelity": 3}
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{revised}");
    assert_eq!(revised["latest_revision"]["revision_no"], 2);
    assert_eq!(revised["latest_revision"]["gpu"], "TEST GPU REVISED");
    // Untouched fields were copied from revision 1.
    assert_eq!(revised["latest_revision"]["cpu"], "TEST CPU 1");
    assert_eq!(
        revised["latest_revision"]["reason"],
        "TEST add ratings and correct GPU"
    );
    assert_eq!(revised["latest_revision"]["source"], "web");
    assert_eq!(revised["score"]["confidence"]["level"], "medium");
    assert_eq!(revised["revisions"].as_array().unwrap().len(), 2);
    assert_eq!(
        revised["revisions"][0]["analysis"]["score"]["confidence"]["level"],
        "low"
    );
    assert_eq!(
        revised["revisions"][1]["analysis"]["score"]["confidence"]["level"],
        "medium"
    );
    assert_eq!(count(&env, "run_revisions").await, 2);
    assert_eq!(count(&env, "run_analyses").await, 2);

    let (status, activity) = call_json(&env.app, Method::GET, "/api/activity?limit=50", None).await;
    assert_eq!(status, StatusCode::OK);
    let kinds: Vec<&str> = activity["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["kind"].as_str())
        .collect();
    assert!(kinds.contains(&"run_revision"), "{kinds:?}");
}

#[tokio::test]
async fn compare_comparable_representative_build_and_cross_method() {
    let env = setup().await;

    let first = create_completed_run(
        &env,
        "mangohud_sample.csv",
        MANGOHUD_SAMPLE,
        complete_body(
            ("test-game", "TEST GAME"),
            ("test-port", "TEST PORT"),
            "test-build-compare",
            4,
            json!({}),
        ),
    )
    .await;
    let run1 = first["run"]["id"].as_i64().unwrap();
    let build_id = first["build"]["id"].as_i64().unwrap();
    assert_eq!(first["run"]["verified"], true);
    assert_eq!(first["run"]["score"]["confidence"]["level"], "high");
    assert_eq!(first["build"]["verified"], true);

    let second = create_completed_run(
        &env,
        "victory_2026-12-11_15-07-05.csv",
        VICTORY_FRAME_LOG,
        complete_body(
            ("test-game", "TEST GAME"),
            ("test-port", "TEST PORT"),
            "ignored",
            2,
            json!({
                "build": {"id": build_id, "version": null, "commit": null, "date": null},
                "run": {"tester_notes": "TEST second run"}
            }),
        ),
    )
    .await;
    let run2 = second["run"]["id"].as_i64().unwrap();
    assert_eq!(second["run"]["verified"], true);
    assert_eq!(second["build"]["run_count"], 2);
    // Existing build was linked without creating a snapshot because no version was supplied.
    assert_eq!(second["build"]["revision_count"], 1);

    let (status, comparable) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/compare?ids=run:{run1},run:{run2}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{comparable}");
    assert_eq!(comparable["comparable"], true);
    assert_eq!(comparable["method_differs"], false);
    assert_eq!(
        comparable["blocking_differences"].as_array().unwrap().len(),
        0
    );
    assert_eq!(comparable["warnings"].as_array().unwrap().len(), 0);
    assert_eq!(comparable["metrics"]["average_fps"]["outcome"], "delta");
    assert!(
        comparable["metrics"]["average_fps"]["delta"]
            .as_f64()
            .unwrap()
            < 0.0
    );
    assert_eq!(
        comparable["metrics"]["average_fps"]["left_method"],
        "log_measured"
    );
    assert_eq!(
        comparable["metrics"]["average_fps"]["right_method"],
        "log_measured"
    );
    assert_eq!(comparable["winner_run_id"], run1);
    assert_eq!(comparable["winner"]["run_id"], run1);

    // Build slots resolve to the representative run: both are High confidence, run1 scores higher.
    let (status, build_compare) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/compare?ids=build:{build_id},run:{run2}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{build_compare}");
    assert_eq!(build_compare["slots"][0]["requested"]["type"], "build");
    assert_eq!(
        build_compare["slots"][0]["resolved_from_build_id"],
        build_id
    );
    assert_eq!(build_compare["slots"][0]["resolved_run_id"], run1);
    assert_eq!(build_compare["slots"][0]["run_id"], run1);

    // Non-comparable: different scene (blocking), even though metrics exist.
    let third_body = complete_body(
        ("test-game", "TEST GAME"),
        ("test-port", "TEST PORT"),
        "ignored",
        3,
        json!({
            "build": {"id": build_id},
            "run": {"scene": "TEST SCENE DIFFERENT", "target_fps": 60}
        }),
    );
    let third = create_completed_run(
        &env,
        "test-frames-120.csv",
        &synthetic_frame_log(120),
        third_body,
    )
    .await;
    let run3 = third["run"]["id"].as_i64().unwrap();
    let (status, not_comparable) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/compare?ids=run:{run1},run:{run3}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{not_comparable}");
    assert_eq!(not_comparable["comparable"], false);
    assert_eq!(not_comparable["winner"], Value::Null);
    assert_eq!(not_comparable["winner_run_id"], Value::Null);
    let blocking_fields: Vec<&str> = not_comparable["blocking_differences"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|difference| difference["field"].as_str())
        .collect();
    assert!(blocking_fields.contains(&"scene"), "{blocking_fields:?}");

    // Cross-method comparison with the same blocking fields, different warning-only CPU.
    let fourth = create_completed_run(
        &env,
        "buildwatch_cross.json",
        BUILDWATCH_SAMPLE,
        complete_body(
            ("test-game", "TEST GAME"),
            ("test-port", "TEST PORT"),
            "ignored",
            4,
            json!({
                "build": {"id": build_id},
                "run": {"cpu": "TEST CPU DIFFERENT"}
            }),
        ),
    )
    .await;
    let run4 = fourth["run"]["id"].as_i64().unwrap();
    let (status, cross) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/compare?ids=run:{run1},run:{run4}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cross}");
    assert_eq!(cross["comparable"], true);
    assert_eq!(cross["method_differs"], true);
    let avg = &cross["metrics"]["average_fps"];
    assert_eq!(avg["method_differs"], true);
    assert_eq!(avg["outcome"], "method_differs");
    assert_eq!(avg["delta"], Value::Null);
    assert_eq!(avg["left_method"], "log_measured");
    assert_eq!(avg["right_method"], "buildwatch_reported");
    let warning_fields: Vec<&str> = cross["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|difference| difference["field"].as_str())
        .collect();
    assert!(warning_fields.contains(&"cpu"), "{warning_fields:?}");
    let (status, build_after) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/builds/{build_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // High-confidence per-frame run1 remains representative over Medium BuildWatch.
    assert_eq!(build_after["representative_run_id"], run1);
    assert_eq!(build_after["run_count"], 4);
}

#[tokio::test]
async fn catalogue_routes_snapshots_notes_read_routes_and_error_shapes() {
    let env = setup().await;

    let (status, root) = call_raw(&env.app, Method::GET, "/", Vec::new(), None).await;
    assert_eq!(status, StatusCode::OK);
    let root_text = String::from_utf8(root).unwrap();
    assert!(root_text.contains("PortWatch"));
    assert!(!root_text.contains(env._dir.path().to_string_lossy().as_ref()));

    let (status, method) = call_json(&env.app, Method::GET, "/api/method", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(method["score_version"], "score-v1");
    assert!(method["scoring"]["composite"].is_string());
    assert_eq!(
        method["comparability"]["blocking"]["fields"]
            .as_array()
            .unwrap()
            .len(),
        9
    );

    let (status, overview) = call_json(&env.app, Method::GET, "/api/overview", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overview["counts"]["games"], 0);
    assert_eq!(overview["verified_builds"], 0);

    let (status, game) = call_json(
        &env.app,
        Method::POST,
        "/api/games",
        Some(json!({"slug": "test-route-game", "title": "TEST ROUTE GAME"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{game}");
    assert_eq!(game["slug"], "test-route-game");
    let (status, conflict) = call_json(
        &env.app,
        Method::POST,
        "/api/games",
        Some(json!({"slug": "test-route-game", "title": "TEST ROUTE GAME"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["error"]["code"], "duplicate_slug");
    let (status, missing_title) = call_json(
        &env.app,
        Method::POST,
        "/api/games",
        Some(json!({"slug": "x"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(missing_title["error"]["issues"][0]["field"], "/title");

    let (status, port) = call_json(
        &env.app,
        Method::POST,
        "/api/ports",
        Some(json!({
            "game_slug": "test-route-game",
            "slug": "test-route-port",
            "name": "TEST ROUTE PORT",
            "repo_url": "https://example.invalid/test"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{port}");
    assert_eq!(port["game_id"], game["id"]);
    let (status, duplicate_port) = call_json(
        &env.app,
        Method::POST,
        "/api/ports",
        Some(json!({
            "game_slug": "test-route-game",
            "slug": "test-route-port",
            "name": "TEST ROUTE PORT"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{duplicate_port}");
    assert_eq!(duplicate_port["error"]["code"], "duplicate_slug");

    let (status, games) = call_json(&env.app, Method::GET, "/api/games", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(games["games"].as_array().unwrap().len(), 1);

    // Create a build/run through a completion, then exercise snapshots and notes.
    let completed = create_completed_run(
        &env,
        "buildwatch_routes.json",
        BUILDWATCH_SAMPLE,
        json!({
            "game": {"id": game["id"]},
            "port": {"id": port["id"]},
            "build": {"version": "test-route-build"},
            "reason": "TEST route completion"
        }),
    )
    .await;
    let build_id = completed["build"]["id"].as_i64().unwrap();
    let run_id = completed["run"]["id"].as_i64().unwrap();

    let (status, no_reason) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/builds/{build_id}/snapshots"),
        Some(json!({"version": "test-route-build-2"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{no_reason}");
    assert_eq!(no_reason["error"]["issues"][0]["field"], "/reason");

    let (status, snapshot) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/builds/{build_id}/snapshots"),
        Some(json!({
            "reason": "TEST snapshot correction",
            "version": "test-route-build-2",
            "commit": "cafebabe",
            "date": "2026-02-03"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{snapshot}");
    assert_eq!(snapshot["revision_no"], 2);
    assert_eq!(snapshot["version"], "test-route-build-2");

    let (status, no_title) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/builds/{build_id}/notes"),
        Some(json!({"body_markdown": "TEST note body"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{no_title}");
    assert_eq!(no_title["error"]["issues"][0]["field"], "/title");

    let (status, note) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/builds/{build_id}/notes"),
        Some(json!({"title": "TEST NOTE", "body_markdown": "TEST note body"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{note}");
    assert_eq!(note["build_id"], build_id);

    let (status, build) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/builds/{build_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{build}");
    assert_eq!(build["revisions"].as_array().unwrap().len(), 2);
    assert_eq!(build["notes"].as_array().unwrap().len(), 1);
    assert_eq!(build["notes"][0]["title"], "TEST NOTE");
    assert_eq!(build["runs"][0]["id"], run_id);
    assert_eq!(build["runs"][0]["representative"], true);

    let (status, builds) = call_json(&env.app, Method::GET, "/api/builds", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(builds["builds"].as_array().unwrap().len(), 1);
    assert_eq!(builds["builds"][0]["verified"], false);
    assert_eq!(
        builds["builds"][0]["latest_revision"]["version"],
        "test-route-build-2"
    );

    let (status, run) =
        call_json(&env.app, Method::GET, &format!("/api/runs/{run_id}"), None).await;
    assert_eq!(status, StatusCode::OK, "{run}");
    assert_eq!(run["representative"], true);
    assert_eq!(run["log"]["parser"], "buildwatch");
    assert!(run.get("source_path").is_none());

    let (status, imports) = call_json(&env.app, Method::GET, "/api/imports", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(imports["staged"].as_array().unwrap().len(), 0);
    assert_eq!(imports["log"].as_array().unwrap().len(), 1);
    assert_eq!(imports["log"][0]["status"], "imported");

    let (status, import) = call_json(&env.app, Method::GET, "/api/imports/1", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(import["status"], "imported");
    assert!(import.get("source_path").is_none());

    let (status, activity) = call_json(&env.app, Method::GET, "/api/activity?limit=2", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(activity["items"].as_array().unwrap().len(), 2);
    assert!(activity["next_before"].as_i64().is_some());
    let cursor = activity["next_before"].as_i64().unwrap();
    let (status, page2) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/activity?limit=2&before={cursor}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!page2["items"].as_array().unwrap().is_empty());
    for item in page2["items"].as_array().unwrap() {
        assert!(item["id"].as_i64().unwrap() < cursor);
    }

    // Uniform error shape for unknown routes, wrong methods and Phase 4 routes.
    for (method, uri) in [
        (Method::GET, "/api/does-not-exist"),
        (Method::DELETE, "/api/games"),
        (Method::GET, "/api/backup"),
        (Method::POST, "/api/export/backup"),
    ] {
        let (status, body) = call_json(&env.app, method, uri, None).await;
        assert!(status == StatusCode::NOT_FOUND || status == StatusCode::METHOD_NOT_ALLOWED);
        assert!(body["error"]["code"].is_string(), "{body}");
        assert!(body["error"]["message"].is_string(), "{body}");
    }

    let (status, invalid_id) = call_json(&env.app, Method::GET, "/api/builds/notanid", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(invalid_id["error"]["code"], "validation_failed");

    // Ensure no absolute temp directory path leaks in any read response.
    let temp_path = env._dir.path().to_string_lossy().to_string();
    for uri in [
        "/api/overview",
        "/api/games",
        "/api/builds",
        &format!("/api/builds/{build_id}"),
        &format!("/api/runs/{run_id}"),
        "/api/imports",
        "/api/activity",
    ] {
        let (_, value) = call_json(&env.app, Method::GET, uri, None).await;
        assert!(
            !value.to_string().contains(&temp_path),
            "absolute path leaked in {uri}"
        );
    }

    // Row storage sanity: no notes/activity updates or deletes.
    let note_row = sqlx::query("SELECT title FROM notes WHERE id = ?")
        .bind(note["id"].as_i64().unwrap())
        .fetch_one(&env.state.pool)
        .await
        .unwrap();
    assert_eq!(note_row.get::<String, _>("title"), "TEST NOTE");
}
