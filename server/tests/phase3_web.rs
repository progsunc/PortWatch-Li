//! Phase 3 static serving / SPA fallback tests.

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use portwatch_server::app::{AppState, router};
use portwatch_server::config::Config;
use portwatch_server::db::open_and_migrate;
use tempfile::TempDir;
use tower::ServiceExt;

async fn env(web_dir: std::path::PathBuf) -> (TempDir, Router) {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("web-test.sqlite");
    let pool = open_and_migrate(&db_path).await.expect("migrate");
    let config = Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        database_url: "sqlite://unused".to_string(),
        watch_dir: None,
        poll_seconds: 1,
        max_upload_mb: 8,
        web_dir: Some(web_dir),
        backup_dir: dir.path().join("backups"),
        allow_non_loopback: false,
    };
    let state = AppState::new(pool, config);
    (dir, router(state))
}

async fn request(
    app: &Router,
    method: Method,
    uri: &str,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .expect("request");
    let response = app.clone().oneshot(req).await.expect("response");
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

#[tokio::test]
async fn serves_assets_spa_routes_and_head_without_path_leaks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let web = dir.path().join("web");
    tokio::fs::create_dir_all(web.join("assets"))
        .await
        .expect("mkdir");
    tokio::fs::write(
        web.join("index.html"),
        "<!doctype html><div id=\"app\"></div>",
    )
    .await
    .expect("write index");
    tokio::fs::write(web.join("assets/app.js"), "console.log('ok');")
        .await
        .expect("write js");
    tokio::fs::write(web.join("assets/app.css"), "body{color:#fff}")
        .await
        .expect("write css");
    let (_guard, app) = env(web.clone()).await;

    let (status, headers, body) = request(&app, Method::GET, "/").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/html; charset=utf-8"
    );
    assert_eq!(body, b"<!doctype html><div id=\"app\"></div>");

    for route in [
        "/games",
        "/games/",
        "/ports/1",
        "/builds/2",
        "/runs/3",
        "/compare?ids=run:1,run:2",
        "/imports",
        "/method",
    ] {
        let (status, headers, body) = request(&app, Method::GET, route).await;
        assert_eq!(status, StatusCode::OK, "{route}");
        assert_eq!(
            headers.get(header::CONTENT_TYPE).unwrap(),
            "text/html; charset=utf-8",
            "{route}"
        );
        assert_eq!(body, b"<!doctype html><div id=\"app\"></div>", "{route}");
    }

    let (status, headers, body) = request(&app, Method::GET, "/assets/app.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/javascript; charset=utf-8"
    );
    assert_eq!(body, b"console.log('ok');");

    let (status, headers, _) = request(&app, Method::GET, "/assets/app.css").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/css; charset=utf-8"
    );

    let (status, headers, body) = request(&app, Method::HEAD, "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty());
    assert_eq!(
        headers.get(header::CONTENT_LENGTH).unwrap(),
        &"35".parse::<header::HeaderValue>().unwrap()
    );
}

#[tokio::test]
async fn rejects_traversal_missing_assets_and_methods_and_keeps_api_json() {
    let dir = tempfile::tempdir().expect("tempdir");
    let web = dir.path().join("web");
    tokio::fs::create_dir_all(&web).await.expect("mkdir");
    tokio::fs::write(web.join("index.html"), "<html>index</html>")
        .await
        .expect("write index");
    tokio::fs::write(dir.path().join("secret.txt"), "TOP SECRET")
        .await
        .expect("write secret");
    let (_guard, app) = env(web).await;

    for path in [
        "/../secret.txt",
        "/%2e%2e/secret.txt",
        "/assets/..%2f..%2fsecret.txt",
        "/missing.js",
        "//..//secret.txt",
    ] {
        let (status, _, body) = request(&app, Method::GET, path).await;
        assert_ne!(status, StatusCode::OK, "{path}");
        assert!(
            !String::from_utf8_lossy(&body).contains("TOP SECRET"),
            "{path}"
        );
    }

    let (status, headers, body) = request(&app, Method::GET, "/api/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "application/json"
    );
    let json: serde_json::Value = serde_json::from_slice(&body).expect("json 404");
    assert_eq!(json["error"]["code"], "not_found");

    let (status, _, _) = request(&app, Method::POST, "/").await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn root_falls_back_to_server_message_when_web_build_is_absent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (_guard, app) = env(dir.path().join("missing-web")).await;
    let (status, headers, body) = request(&app, Method::GET, "/").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/html; charset=utf-8"
    );
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("PortWatch server"), "{text}");
    let (status, _, _) = request(&app, Method::GET, "/runs/1").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
