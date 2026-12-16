//! Phase 4 embedded frontend serving and explicit WEB_DIR override tests.

use std::path::Path;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use portwatch_server::app::{AppState, router};
use portwatch_server::config::Config;
use portwatch_server::db::open_and_migrate;
use tempfile::TempDir;
use tower::ServiceExt;

async fn env(web_dir: Option<std::path::PathBuf>) -> (TempDir, Router) {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("web4-test.sqlite");
    let pool = open_and_migrate(&db_path).await.expect("migrate");
    let config = Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        database_url: "sqlite://unused".to_string(),
        watch_dir: None,
        poll_seconds: 1,
        max_upload_mb: 8,
        web_dir,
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

fn built_web_index() -> Option<Vec<u8>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()?
        .join("web/build/index.html");
    std::fs::read(path).ok()
}

#[tokio::test]
async fn embedded_assets_serve_spa_routes_traversal_protection_and_api_json_404() {
    let (_guard, app) = env(None).await;
    let expected_index = built_web_index();

    let (status, headers, body) = request(&app, Method::GET, "/").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/html; charset=utf-8"
    );
    if let Some(index) = &expected_index {
        assert_eq!(&body, index, "embedded index.html must match web/build");
    } else {
        assert!(String::from_utf8_lossy(&body).contains("PortWatch server"));
    }

    for route in [
        "/search?q=test",
        "/export",
        "/backup",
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
        assert_eq!(&body, expected_index.as_ref().unwrap_or(&body), "{route}");
    }

    // Embedded asset fetch from the real built frontend, when present.
    if expected_index.is_some() {
        let build_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("web/build");
        let mut found = None;
        fn find_file(dir: &Path, root: &Path) -> Option<String> {
            for entry in std::fs::read_dir(dir).ok()?.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if let Some(found) = find_file(&path, root) {
                        return Some(found);
                    }
                } else if let Ok(relative) = path.strip_prefix(root) {
                    let text = relative.to_string_lossy().replace('\\', "/");
                    if text.ends_with(".js") {
                        return Some(text);
                    }
                }
            }
            None
        }
        if let Some(relative) = find_file(&build_root, &build_root) {
            found = Some(relative);
        }
        if let Some(relative) = found {
            let (status, headers, body) = request(&app, Method::GET, &format!("/{relative}")).await;
            assert_eq!(status, StatusCode::OK, "{relative}");
            assert_eq!(
                headers.get(header::CONTENT_TYPE).unwrap(),
                "text/javascript; charset=utf-8"
            );
            assert!(!body.is_empty());
        }
    }

    let (status, headers, body) = request(&app, Method::HEAD, "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty());
    assert!(headers.get(header::CONTENT_LENGTH).is_some());

    for path in [
        "/../Cargo.toml",
        "/%2e%2e/Cargo.toml",
        "/_app/..%2f..%2fCargo.toml",
        "/missing.js",
        "//..//Cargo.toml",
    ] {
        let (status, _, body) = request(&app, Method::GET, path).await;
        assert_ne!(status, StatusCode::OK, "{path}");
        assert!(
            !String::from_utf8_lossy(&body).contains("[package]"),
            "{path}"
        );
    }

    for path in ["/api/nope", "/api/export/nope", "/api/unknown"] {
        let (status, headers, body) = request(&app, Method::GET, path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(
            headers.get(header::CONTENT_TYPE).unwrap(),
            "application/json",
            "{path}"
        );
        let json: serde_json::Value = serde_json::from_slice(&body).expect("json 404");
        assert_eq!(json["error"]["code"], "not_found", "{path}");
    }

    let (status, _, _) = request(&app, Method::POST, "/").await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn explicit_web_dir_overrides_embedded_assets() {
    let dir = tempfile::tempdir().expect("tempdir");
    let web = dir.path().join("custom-web");
    tokio::fs::create_dir_all(web.join("assets"))
        .await
        .expect("mkdir");
    tokio::fs::write(web.join("index.html"), "<html>DISK OVERRIDE</html>")
        .await
        .expect("index");
    tokio::fs::write(web.join("assets/app.js"), "console.log('disk');")
        .await
        .expect("js");
    let (_guard, app) = env(Some(web)).await;

    let (status, _, body) = request(&app, Method::GET, "/").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"<html>DISK OVERRIDE</html>");
    let (status, headers, body) = request(&app, Method::GET, "/assets/app.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/javascript; charset=utf-8"
    );
    assert_eq!(body, b"console.log('disk');");
    let (status, _, body) = request(&app, Method::GET, "/search").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"<html>DISK OVERRIDE</html>");
}
