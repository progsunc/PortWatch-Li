mod common;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use common::{BUILDWATCH_SAMPLE, MANGOHUD_SAMPLE};
use http_body_util::BodyExt;
use portwatch_server::app::{AppState, router};
use portwatch_server::config::Config;
use portwatch_server::db::open_and_migrate;
use portwatch_server::imports::sha256_hex;
use serde_json::{Value, json};
use sqlx::Row;
use tempfile::TempDir;
use tower::ServiceExt;

struct TestEnv {
    dir: TempDir,
    app: Router,
}

async fn setup() -> TestEnv {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("phase4-test.sqlite");
    let pool = open_and_migrate(&db_path).await.expect("migrate");
    let config = Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        database_url: "sqlite://unused".to_string(),
        watch_dir: None,
        poll_seconds: 1,
        max_upload_mb: 8,
        web_dir: None,
        backup_dir: dir.path().join("backups"),
        allow_non_loopback: false,
    };
    let state = AppState::new(pool, config);
    let app = router(state);
    TestEnv { dir, app }
}

async fn call_raw_with_headers(
    app: &Router,
    method: Method,
    uri: &str,
    body: Vec<u8>,
    content_type: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(content_type) = content_type {
        builder = builder.header(header::CONTENT_TYPE, content_type);
    }
    let request = builder.body(Body::from(body)).expect("request");
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("collect")
        .to_bytes()
        .to_vec();
    (status, headers, bytes)
}

async fn get(env: &TestEnv, uri: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
    call_raw_with_headers(&env.app, Method::GET, uri, Vec::new(), None).await
}

async fn call_json(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let content_type = body.as_ref().map(|_| "application/json");
    let bytes = body
        .map(|value| serde_json::to_vec(&value).expect("serialize"))
        .unwrap_or_default();
    let (status, _, raw) =
        call_raw_with_headers(app, method.clone(), uri, bytes, content_type).await;
    let value: Value = serde_json::from_slice(&raw).unwrap_or_else(|error| {
        panic!(
            "expected json for {method} {uri} ({status}): {error}; body={}",
            String::from_utf8_lossy(&raw)
        )
    });
    (status, value)
}

async fn upload(env: &TestEnv, filename: &str, bytes: &[u8]) -> Value {
    let uri = format!("/api/imports?filename={filename}");
    let (status, _, raw) = call_raw_with_headers(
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
    let mut text = String::from("fps,frametime,elapsed\n");
    let mut elapsed_ns = 0.0_f64;
    for index in 0..rows {
        let jitter = (index % 5) as f64 * 0.03;
        let frametime = 1000.0 / (base_fps + jitter);
        let fps = 1000.0 / frametime;
        text.push_str(&format!("{fps:.4},{frametime:.4},{:.0}\n", elapsed_ns));
        elapsed_ns += frametime * 1_000_000.0;
    }
    text.into_bytes()
}

fn complete_ratings(fidelity: u8) -> Value {
    json!({"crashes": 0, "hangs": 0, "artifact_events": 0, "fidelity": fidelity})
}

#[tokio::test]
async fn ranking_groups_by_method_and_leaf_set_and_keeps_reported_separate() {
    let env = setup().await;
    // Two measured builds on the same port with the same present leaf set.
    let measured_fast = complete(
        &env,
        "measured-fast.csv",
        &synthetic_log(120, 55.0),
        body_with(
            "TEST BUILD FAST",
            Some(60.0),
            complete_ratings(5),
            json!({}),
        ),
    )
    .await;
    let measured_slow = complete(
        &env,
        "measured-slow.csv",
        &synthetic_log(120, 30.0),
        body_with(
            "TEST BUILD SLOW",
            Some(60.0),
            complete_ratings(4),
            json!({}),
        ),
    )
    .await;
    // One BuildWatch-reported build on the same port.
    let reported = complete(
        &env,
        "buildwatch.json",
        BUILDWATCH_SAMPLE,
        body_with(
            "TEST BUILD REPORTED",
            Some(60.0),
            complete_ratings(4),
            json!({}),
        ),
    )
    .await;

    let fast_build = measured_fast["build"]["id"].as_i64().unwrap();
    let slow_build = measured_slow["build"]["id"].as_i64().unwrap();
    let reported_build = reported["build"]["id"].as_i64().unwrap();

    let (status, ranking) = call_json(&env.app, Method::GET, "/api/rankings", None).await;
    assert_eq!(status, StatusCode::OK, "{ranking}");
    let ports = ranking["ports"].as_array().unwrap();
    assert_eq!(ports.len(), 1, "{ranking}");
    let port = &ports[0];
    assert_eq!(port["port"]["slug"], "test-port");
    let measured_groups = port["measured_groups"].as_array().unwrap();
    assert_eq!(measured_groups.len(), 1, "{ranking}");
    let measured_builds = measured_groups[0]["builds"].as_array().unwrap();
    assert_eq!(measured_builds.len(), 2, "{ranking}");
    assert_eq!(measured_builds[0]["build_id"], fast_build);
    assert_eq!(measured_builds[0]["rank"], 1);
    assert_eq!(measured_builds[1]["build_id"], slow_build);
    assert_eq!(measured_builds[1]["rank"], 2);
    assert_eq!(measured_builds[0]["method"], "log_measured");
    assert!(
        measured_builds[0]["composite_score"].as_f64().unwrap()
            > measured_builds[1]["composite_score"].as_f64().unwrap()
    );

    let reported_groups = port["reported_only_groups"].as_array().unwrap();
    assert_eq!(reported_groups.len(), 1, "{ranking}");
    let reported_builds = reported_groups[0]["builds"].as_array().unwrap();
    assert_eq!(reported_builds.len(), 1, "{ranking}");
    assert_eq!(reported_builds[0]["build_id"], reported_build);
    assert_eq!(reported_builds[0]["rank"], 1);
    assert_eq!(reported_builds[0]["method"], "buildwatch_reported");
    // The reported build must never appear in a measured group.
    assert!(
        measured_builds
            .iter()
            .all(|entry| entry["build_id"] != reported_build)
    );

    // A measured build with different present leaves forms its own group.
    let unrated = complete(
        &env,
        "measured-unrated.csv",
        &synthetic_log(120, 40.0),
        body_with(
            "TEST BUILD UNRATED",
            Some(60.0),
            Value::Null,
            json!({"ratings": null}),
        ),
    )
    .await;
    let unrated_build = unrated["build"]["id"].as_i64().unwrap();
    let (_, ranking) = call_json(&env.app, Method::GET, "/api/rankings", None).await;
    let measured_groups = ranking["ports"][0]["measured_groups"].as_array().unwrap();
    assert_eq!(measured_groups.len(), 2, "{ranking}");
    let rated_group = measured_groups
        .iter()
        .find(|group| group["builds"].as_array().unwrap().len() == 2)
        .unwrap();
    assert_eq!(
        rated_group["present_leaves"].as_array().unwrap().len(),
        7,
        "{rated_group}"
    );
    let unrated_group = measured_groups
        .iter()
        .find(|group| group["builds"][0]["build_id"] == unrated_build)
        .unwrap();
    assert!(
        unrated_group["builds"][0]["present_leaves"]
            .as_array()
            .unwrap()
            .len()
            < 7
    );
}

#[tokio::test]
async fn notes_render_safe_html_and_body_html_only_contains_sanitized_markup() {
    let env = setup().await;
    let completed = complete(
        &env,
        "note-log.csv",
        &synthetic_log(120, 50.0),
        body_with(
            "TEST BUILD NOTE",
            Some(60.0),
            complete_ratings(4),
            json!({}),
        ),
    )
    .await;
    let build_id = completed["build"]["id"].as_i64().unwrap();
    let hostile = "# Hostile\n\n<script>alert('x')</script>\n\n\
        <img src=x onerror=alert(1)>\n\n\
        [safe](https://example.test/a) [rel](/builds/1) [mail](mailto:a@b.test)\n\n\
        [js](javascript:alert(1)) [data](data:text/html,<script>alert(2)</script>)\n\n\
        <div><span>nested <b>html</b></span></div>\n\n\
        ![alt text](https://example.test/pic.png)\n\n\
        `inline <code>` and **bold**";
    let (status, note) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/builds/{build_id}/notes"),
        Some(json!({
            "title": "TEST hostile note",
            "body": hostile,
            "source": "web"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{note}");
    assert_eq!(note["body_markdown"], hostile);
    let html = note["body_html"].as_str().unwrap();
    assert!(html.contains("<h1>Hostile</h1>"), "{html}");
    assert!(!html.contains("<script"), "{html}");
    assert!(!html.contains("<img"), "{html}");
    assert!(!html.contains("onerror=alert(1)>"), "{html}");
    assert!(html.contains("&lt;script&gt;"), "{html}");
    assert!(
        html.contains("&lt;img src=x onerror=alert(1)&gt;"),
        "{html}"
    );
    assert!(!html.to_ascii_lowercase().contains("javascript:"), "{html}");
    assert!(
        !html.to_ascii_lowercase().contains("href=\"data:"),
        "{html}"
    );
    assert!(html.contains("href=\"https://example.test/a\""), "{html}");
    assert!(html.contains("href=\"/builds/1\""), "{html}");
    assert!(html.contains("href=\"mailto:a@b.test\""), "{html}");
    assert!(html.contains("&lt;div&gt;&lt;span&gt;nested"), "{html}");
    assert!(html.contains("alt text"), "{html}");
    assert!(!html.contains("<div>"), "{html}");
    assert!(!html.contains("<span>"), "{html}");

    // Build detail JSON returns both body_markdown and body_html for every note.
    let (status, build) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/builds/{build_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{build}");
    let notes = build["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["body_markdown"], hostile);
    assert_eq!(notes[0]["body_html"], html);

    // Notes remain append-only: schema triggers reject update/delete.
    let pool = open_and_migrate(&env.dir.path().join("phase4-test.sqlite"))
        .await
        .expect("reopen");
    let update = sqlx::query("UPDATE notes SET title = 'changed'")
        .execute(&pool)
        .await;
    assert!(update.is_err());
    let delete = sqlx::query("DELETE FROM notes").execute(&pool).await;
    assert!(delete.is_err());
}

#[tokio::test]
async fn search_validates_query_escapes_wildcards_and_returns_typed_results() {
    let env = setup().await;
    let completed = complete(
        &env,
        "search-log.csv",
        &synthetic_log(120, 50.0),
        body_with(
            "TEST BUILD SEARCH",
            Some(60.0),
            complete_ratings(4),
            json!({"run": {
                "scene": "TEST SCENE Meteor Shower",
                "tester_notes": "TEST tester note with 100% detail"
            }}),
        ),
    )
    .await;
    let build_id = completed["build"]["id"].as_i64().unwrap();
    let run_id = completed["run"]["id"].as_i64().unwrap();
    let (status, _) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/builds/{build_id}/notes"),
        Some(json!({
            "title": "TEST note %_ needle",
            "body": "TEST body searchable phrase",
            "source": "web"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    for (short, encoded) in [("", ""), ("a", "a"), ("%", "%25"), (" ", "%20")] {
        let (status, body) = call_json(
            &env.app,
            Method::GET,
            &format!("/api/search?q={encoded}"),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{short:?}: {body}");
        assert_eq!(body["error"]["issues"][0]["field"], "/q");
    }

    for (query, expected_type) in [
        ("needle", "note"),
        ("searchable phrase", "note"),
        ("TEST GAME", "game"),
        ("TEST PORT", "port"),
        ("SEARCH", "build"),
        ("tester note", "tester_note"),
        ("Meteor", "run_scene"),
    ] {
        let encoded = query.replace(' ', "%20");
        let (status, body) = call_json(
            &env.app,
            Method::GET,
            &format!("/api/search?q={encoded}"),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{query}: {body}");
        let results = body["results"].as_array().unwrap();
        assert!(
            results.iter().any(|item| item["type"] == expected_type
                && item["href"].as_str().unwrap().starts_with('/')
                && !item["snippet"].as_str().unwrap().is_empty()),
            "{query}: {body}"
        );
        assert!(results.len() <= 50);
    }

    let (_, note_body) = call_json(&env.app, Method::GET, "/api/search?q=needle", None).await;
    let note_hit = note_body["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["type"] == "note")
        .unwrap();
    assert_eq!(
        note_hit["href"],
        format!("/builds/{build_id}#note-{}", note_hit["id"])
    );

    let (_, scene_body) = call_json(&env.app, Method::GET, "/api/search?q=Meteor", None).await;
    assert_eq!(
        scene_body["results"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["type"] == "run_scene")
            .unwrap()["href"],
        format!("/runs/{run_id}")
    );

    // SQL wildcards are treated literally: "__" must not match every row.
    let (status, wildcard) = call_json(&env.app, Method::GET, "/api/search?q=__", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        wildcard["results"].as_array().unwrap().len(),
        0,
        "{wildcard}"
    );
    // A literal "100%" query matches tester notes containing "100%".
    let (_, percent) = call_json(&env.app, Method::GET, "/api/search?q=100%25", None).await;
    assert!(
        percent["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["type"] == "tester_note"),
        "{percent}"
    );
    // Query with only escaped wildcard characters must match the literal note.
    let (_, literal) = call_json(&env.app, Method::GET, "/api/search?q=%25_", None).await;
    assert!(
        literal["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["type"] == "note"),
        "{literal}"
    );
}

#[tokio::test]
async fn exports_series_raw_log_and_csv_injection_protection() {
    let env = setup().await;
    let hostile_note = json!({
        "title": "=HYPERLINK(\"http://evil.test\")",
        "body": "+1 -1 @SUM(A1)",
        "source": "web"
    });
    let completed = complete(
        &env,
        "export-log.csv",
        &synthetic_log(1000, 50.0),
        body_with(
            "=cmd|' /C calc'!A0",
            Some(60.0),
            complete_ratings(4),
            json!({"run": {
                "scene": "+scene,with comma \"quote\"",
                "tester_notes": "@tester\nnote\r=formula"
            }}),
        ),
    )
    .await;
    let build_id = completed["build"]["id"].as_i64().unwrap();
    let run_id = completed["run"]["id"].as_i64().unwrap();
    let (status, _) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/builds/{build_id}/notes"),
        Some(hostile_note),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // BuildWatch aggregate run has no per-frame series.
    let aggregate = complete(
        &env,
        "aggregate.json",
        BUILDWATCH_SAMPLE,
        body_with("TEST BUILD AGG", Some(60.0), complete_ratings(4), json!({})),
    )
    .await;
    let aggregate_run = aggregate["run"]["id"].as_i64().unwrap();

    // builds.csv: header, row, no absolute paths, formula-prefixed cells neutralised.
    let (status, headers, raw) = get(&env, "/api/export/builds.csv").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/csv; charset=utf-8"
    );
    assert!(
        headers
            .get(header::CONTENT_DISPOSITION)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("attachment")
    );
    let text = String::from_utf8(raw).expect("utf8 csv");
    let mut reader = csv::Reader::from_reader(text.as_bytes());
    let headers_row = reader.headers().unwrap().clone();
    assert!(!headers_row.is_empty());
    let rows: Vec<csv::StringRecord> = reader.records().map(|r| r.unwrap()).collect();
    assert_eq!(rows.len(), 2);
    let version_index = headers_row.iter().position(|h| h == "version").unwrap();
    let build_row = rows
        .iter()
        .find(|row| row.get(0) == Some(build_id.to_string().as_str()))
        .unwrap();
    assert_eq!(build_row.get(version_index).unwrap(), "'=cmd|' /C calc'!A0");
    assert!(!text.contains("/home/"));
    assert!(!text.contains("phase4-test.sqlite"));

    // runs.csv: numeric cells are not quoted; text cells are sanitised/quoted.
    let (status, _, raw) = get(&env, "/api/export/runs.csv").await;
    assert_eq!(status, StatusCode::OK);
    let text = String::from_utf8(raw).expect("utf8 csv");
    let mut reader = csv::Reader::from_reader(text.as_bytes());
    let headers_row = reader.headers().unwrap().clone();
    let rows: Vec<csv::StringRecord> = reader.records().map(|r| r.unwrap()).collect();
    assert_eq!(rows.len(), 2);
    let run_row = rows
        .iter()
        .find(|row| row.get(0) == Some(run_id.to_string().as_str()))
        .unwrap();
    let scene_index = headers_row.iter().position(|h| h == "scene").unwrap();
    assert_eq!(
        run_row.get(scene_index).unwrap(),
        "'+scene,with comma \"quote\""
    );
    let tester_index = headers_row
        .iter()
        .position(|h| h == "tester_notes")
        .unwrap();
    assert!(run_row.get(tester_index).unwrap().starts_with("'@tester"));
    // Every metric has a value column and a method column.
    for key in [
        "average_fps",
        "one_percent_low_fps",
        "frametime_p99_ms",
        "stutter_count",
        "frame_count",
    ] {
        assert!(headers_row.iter().any(|h| h == key), "missing {key}");
        let method_index = headers_row
            .iter()
            .position(|h| h == format!("{key}_method"))
            .unwrap();
        let value_index = headers_row.iter().position(|h| h == key).unwrap();
        assert!(!run_row.get(value_index).unwrap().is_empty(), "{key}");
        assert_eq!(run_row.get(method_index).unwrap(), "log_measured");
    }
    // Raw CSV line for the measured run keeps numeric id/score unquoted.
    let raw_line = text
        .lines()
        .find(|line| line.starts_with(&format!("{run_id},")))
        .unwrap();
    assert!(
        raw_line.contains(&format!("{run_id},{build_id},")),
        "{raw_line}"
    );
    assert!(!raw_line.contains("\"/"), "{raw_line}");
    let composite_index = headers_row
        .iter()
        .position(|h| h == "composite_score")
        .unwrap();
    let composite_raw = run_row.get(composite_index).unwrap();
    assert!(composite_raw.parse::<f64>().is_ok(), "{composite_raw}");
    let verified_index = headers_row.iter().position(|h| h == "verified").unwrap();
    assert_eq!(run_row.get(verified_index).unwrap(), "true");
    let confidence_index = headers_row.iter().position(|h| h == "confidence").unwrap();
    assert!(!run_row.get(confidence_index).unwrap().is_empty());

    // runs.json and run/{id}.json.
    let (status, _, raw) = get(&env, "/api/export/runs.json").await;
    assert_eq!(status, StatusCode::OK);
    let runs_json: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(runs_json["runs"].as_array().unwrap().len(), 2);
    let (status, _, raw) = get(&env, &format!("/api/export/run/{run_id}.json")).await;
    assert_eq!(status, StatusCode::OK);
    let run_json: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(run_json["id"], run_id);
    assert_eq!(run_json["build_id"], build_id);
    assert!(run_json["score"]["composite_score"].is_number());
    assert!(!String::from_utf8_lossy(&raw).contains("/home/"));

    // Full-resolution series CSV for a per-frame run.
    let (status, headers, raw) = get(&env, &format!("/api/runs/{run_id}/series.csv")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/csv; charset=utf-8"
    );
    let text = String::from_utf8(raw).unwrap();
    let mut lines = text.lines();
    assert_eq!(lines.next().unwrap(), "time_s,frametime_ms,fps,elapsed");
    let data_lines: Vec<&str> = lines.collect();
    assert_eq!(data_lines.len(), 1000);
    let first: Vec<&str> = data_lines[0].split(',').collect();
    assert_eq!(first.len(), 4);
    assert!(first[0].parse::<f64>().is_ok());
    assert!(first[1].parse::<f64>().is_ok());
    assert!(first[2].parse::<f64>().is_ok());

    // Aggregate run returns an explanatory JSON 404.
    let (status, body) = call_json(
        &env.app,
        Method::GET,
        &format!("/api/runs/{aggregate_run}/series.csv"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "aggregate_only");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("aggregate")
    );

    // Raw log download: exact bytes, sanitized filename, SHA-256 matches stored hash.
    let mangohud = synthetic_log(20, 50.0);
    let raw_upload = upload(&env, "../../weird%20name.csv", &mangohud).await;
    let import_id = raw_upload["id"].as_i64().unwrap();
    let (status, completed_raw) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/imports/{import_id}/complete"),
        Some(body_with(
            "TEST BUILD RAW",
            Some(60.0),
            complete_ratings(4),
            json!({}),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{completed_raw}");
    let raw_run_id = completed_raw["run"]["id"].as_i64().unwrap();
    let stored_hash = completed_raw["run"]["log"]["sha256"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, headers, downloaded) = get(&env, &format!("/api/runs/{raw_run_id}/log")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(downloaded, mangohud);
    assert_eq!(sha256_hex(&downloaded), stored_hash);
    let disposition = headers
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(disposition.contains("attachment;"), "{disposition}");
    assert!(disposition.contains("weird_name.csv"), "{disposition}");
    assert!(!disposition.contains(".."), "{disposition}");
    assert!(!disposition.contains('/'), "{disposition}");

    // Unknown run log is JSON 404.
    let (status, _, raw) = get(&env, "/api/runs/999999/log").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let missing: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(missing["error"]["code"], "not_found");

    // Fixture sanity: the repo MangoHud fixture also downloads byte-for-byte.
    let fixture = complete(
        &env,
        "mangohud_sample.csv",
        MANGOHUD_SAMPLE,
        body_with(
            "TEST BUILD FIXTURE",
            Some(60.0),
            complete_ratings(4),
            json!({}),
        ),
    )
    .await;
    let fixture_run = fixture["run"]["id"].as_i64().unwrap();
    let (status, _, downloaded) = get(&env, &format!("/api/runs/{fixture_run}/log")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(downloaded, MANGOHUD_SAMPLE);
}

#[tokio::test]
async fn backup_creates_integrity_checked_snapshot_lists_and_downloads_safely() {
    let env = setup().await;
    let completed = complete(
        &env,
        "backup-log.csv",
        &synthetic_log(120, 48.0),
        body_with(
            "TEST BUILD BACKUP",
            Some(60.0),
            complete_ratings(4),
            json!({}),
        ),
    )
    .await;
    let build_id = completed["build"]["id"].as_i64().unwrap();
    let (status, note) = call_json(
        &env.app,
        Method::POST,
        &format!("/api/builds/{build_id}/notes"),
        Some(json!({"title": "TEST backup note", "body": "backup body", "source": "web"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{note}");

    // Backup directory does not exist yet; POST creates it.
    let backup_dir = env.dir.path().join("backups");
    assert!(!backup_dir.exists());
    let (status, created) = call_json(&env.app, Method::POST, "/api/backup", None).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let name = created["name"].as_str().unwrap().to_string();
    assert!(
        name.starts_with("portwatch-") && name.ends_with(".db"),
        "{name}"
    );
    assert_eq!(name.len(), 28, "{name}");
    assert_eq!(created["integrity"], "ok");
    assert!(created["size"].as_u64().unwrap() > 0);
    assert!(
        !created
            .to_string()
            .contains(env.dir.path().to_str().unwrap())
    );
    assert!(created.get("path").is_none());

    // List includes the backup with name/size/created.
    let (status, listed) = call_json(&env.app, Method::GET, "/api/backups", None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let backups = listed["backups"].as_array().unwrap();
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0]["name"], name);
    assert_eq!(backups[0]["size"], created["size"]);
    assert!(backups[0]["created"].is_string());
    assert!(backups[0]["created_at_ms"].is_number());
    assert!(
        !listed
            .to_string()
            .contains(env.dir.path().to_str().unwrap())
    );

    // Download yields the exact snapshot bytes and safe headers.
    let (status, headers, downloaded) = get(&env, &format!("/api/backups/{name}")).await;
    assert_eq!(status, StatusCode::OK);
    let on_disk = std::fs::read(backup_dir.join(&name)).unwrap();
    assert_eq!(downloaded, on_disk);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "application/vnd.sqlite3"
    );
    let disposition = headers
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(
        disposition.contains(&format!("filename=\"{name}\"")),
        "{disposition}"
    );

    // Strict name pattern blocks traversal and invalid names.
    for bad in [
        "/api/backups/..%2Fphase4-test.sqlite",
        "/api/backups/evil.db",
        "/api/backups/portwatch-2026-12-16.db",
        "/api/backups/portwatch-20261316-999999.db",
    ] {
        let (status, _, body) = get(&env, bad).await;
        assert_ne!(status, StatusCode::OK, "{bad}");
        let json: Value =
            serde_json::from_slice(&body).unwrap_or_else(|_| panic!("json error for {bad}"));
        assert!(json["error"]["code"].is_string(), "{bad}: {json}");
    }

    // Open the downloaded snapshot read-only and verify row counts and blob hashes.
    let restore_path = env.dir.path().join("restored-snapshot.sqlite");
    std::fs::write(&restore_path, &downloaded).unwrap();
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&restore_path)
        .read_only(true)
        .create_if_missing(false);
    let restored = sqlx::SqlitePool::connect_with(options).await.unwrap();
    let games: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM games")
        .fetch_one(&restored)
        .await
        .unwrap();
    let builds: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM builds")
        .fetch_one(&restored)
        .await
        .unwrap();
    let runs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM runs")
        .fetch_one(&restored)
        .await
        .unwrap();
    let notes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notes")
        .fetch_one(&restored)
        .await
        .unwrap();
    assert_eq!(games, 1);
    assert_eq!(builds, 1);
    assert_eq!(runs, 1);
    assert_eq!(notes, 1);

    let live = open_and_migrate(&env.dir.path().join("phase4-test.sqlite"))
        .await
        .unwrap();
    let live_blobs: Vec<(i64, String, i64)> =
        sqlx::query("SELECT id, sha256, byte_size FROM log_blobs ORDER BY id")
            .fetch_all(&live)
            .await
            .unwrap()
            .iter()
            .map(|row| (row.get("id"), row.get("sha256"), row.get("byte_size")))
            .collect();
    let restored_blobs: Vec<(i64, String, i64)> =
        sqlx::query("SELECT id, sha256, byte_size FROM log_blobs ORDER BY id")
            .fetch_all(&restored)
            .await
            .unwrap()
            .iter()
            .map(|row| (row.get("id"), row.get("sha256"), row.get("byte_size")))
            .collect();
    assert_eq!(live_blobs, restored_blobs);
    let blob: Vec<u8> = sqlx::query_scalar("SELECT bytes FROM log_blobs WHERE id = 1")
        .fetch_one(&restored)
        .await
        .unwrap();
    assert_eq!(sha256_hex(&blob), restored_blobs[0].1);
    restored.close().await;
}
