//! Static frontend serving and SPA fallback.
//!
//! By default the release build embeds the contents of `web/build` via
//! `build.rs` (`EMBEDDED_ASSETS`). Setting `WEB_DIR` explicitly serves the
//! frontend from disk instead. Unknown `/api/*` paths always return JSON 404.

use std::path::{Component, Path};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::api;
use crate::app::AppState;
use crate::error::ApiError;

const ROOT_FALLBACK_HTML: &str = "<!doctype html><html><head><meta charset=\"utf-8\"><title>PortWatch</title></head>\
<body><h1>PortWatch server</h1><p>The web frontend build is not present yet. \
The API is available under <code>/api/</code>.</p></body></html>";

struct EmbeddedAsset {
    path: &'static str,
    content_type: &'static str,
    bytes: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

pub async fn serve(State(state): State<AppState>, request: Request) -> Response {
    let raw_path = request.uri().path().to_string();
    if is_api_path(&raw_path) {
        return api::fallback_not_found().await.into_response();
    }
    let method = request.method().clone();
    if method != Method::GET && method != Method::HEAD {
        return ApiError::method_not_allowed().into_response();
    }
    let head_only = method == Method::HEAD;

    let decoded = match percent_decode(&raw_path) {
        Some(value) => value,
        None => return simple_not_found(),
    };

    match &state.config.web_dir {
        Some(web_dir) => serve_disk(web_dir, &decoded, head_only).await,
        None => serve_embedded(&decoded, head_only),
    }
}

async fn serve_disk(web_dir: &Path, decoded: &str, head_only: bool) -> Response {
    let web_root = match tokio::fs::canonicalize(web_dir).await {
        Ok(path) => path,
        Err(_) => {
            if decoded == "/" || decoded.is_empty() {
                return html_response(
                    StatusCode::OK,
                    ROOT_FALLBACK_HTML.as_bytes().to_vec(),
                    head_only,
                );
            }
            return simple_not_found();
        }
    };

    let segments = match safe_segments(decoded) {
        Some(segments) => segments,
        None => return simple_not_found(),
    };

    if !segments.is_empty() {
        let mut candidate = web_root.clone();
        for segment in &segments {
            candidate.push(segment);
        }
        match tokio::fs::canonicalize(&candidate).await {
            Ok(target) if target.starts_with(&web_root) => {
                if let Ok(metadata) = tokio::fs::metadata(&target).await
                    && metadata.is_file()
                    && let Ok(bytes) = tokio::fs::read(&target).await
                {
                    let content_type = content_type_for(&target);
                    return file_response(StatusCode::OK, content_type, bytes, head_only);
                }
            }
            Ok(_) => {
                // Resolved inside the web root but is not a regular file; fall through
                // to SPA fallback for extension-less routes, otherwise 404.
            }
            Err(_) => {
                // Missing file: serve the SPA only for extension-less routes.
                if segments
                    .last()
                    .map(|segment| segment.contains('.'))
                    .unwrap_or(false)
                {
                    return simple_not_found();
                }
            }
        }
    }

    serve_index(&web_root, head_only).await
}

async fn serve_index(web_root: &Path, head_only: bool) -> Response {
    let index = web_root.join("index.html");
    match tokio::fs::read(&index).await {
        Ok(bytes) => html_response(StatusCode::OK, bytes, head_only),
        Err(_) => html_response(
            StatusCode::OK,
            ROOT_FALLBACK_HTML.as_bytes().to_vec(),
            head_only,
        ),
    }
}

fn embedded_asset(path: &str) -> Option<&'static EmbeddedAsset> {
    EMBEDDED_ASSETS.iter().find(|asset| asset.path == path)
}

fn serve_embedded(decoded: &str, head_only: bool) -> Response {
    let segments = match safe_segments(decoded) {
        Some(segments) => segments,
        None => return simple_not_found(),
    };

    if !segments.is_empty() {
        let joined = segments.join("/");
        if let Some(asset) = embedded_asset(&joined) {
            return file_response(
                StatusCode::OK,
                asset.content_type,
                asset.bytes.to_vec(),
                head_only,
            );
        }
        // Missing asset-like paths are 404; extension-less routes fall back
        // to the embedded SPA index.
        if segments
            .last()
            .map(|segment| segment.contains('.'))
            .unwrap_or(false)
        {
            return simple_not_found();
        }
    }

    match embedded_asset("index.html") {
        Some(index) => file_response(
            StatusCode::OK,
            index.content_type,
            index.bytes.to_vec(),
            head_only,
        ),
        None => {
            if segments.is_empty() {
                html_response(
                    StatusCode::OK,
                    ROOT_FALLBACK_HTML.as_bytes().to_vec(),
                    head_only,
                )
            } else {
                simple_not_found()
            }
        }
    }
}

fn is_api_path(path: &str) -> bool {
    path == "/api" || path.starts_with("/api/")
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return None;
            }
            let high = hex_value(bytes[index + 1])?;
            let low = hex_value(bytes[index + 2])?;
            out.push((high << 4) | low);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Returns safe relative path segments for a decoded URL path, or `None` for
/// traversal attempts and malformed paths.
fn safe_segments(decoded: &str) -> Option<Vec<String>> {
    if decoded.contains('\\') || decoded.contains('\0') {
        return None;
    }
    let trimmed = decoded.trim_start_matches('/');
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    // Tolerate a single trailing slash on client routes such as `/games/`.
    let trimmed = trimmed.strip_suffix('/').unwrap_or(trimmed);
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    let mut segments = Vec::new();
    for segment in trimmed.split('/') {
        if segment.is_empty() {
            return None;
        }
        let mut components = Path::new(segment).components();
        match (components.next(), components.next()) {
            (Some(Component::Normal(name)), None) => {
                let name = name.to_str()?;
                if name == "." || name == ".." {
                    return None;
                }
                segments.push(name.to_string());
            }
            _ => return None,
        }
    }
    Some(segments)
}

fn content_type_for(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase());
    match extension.as_deref() {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") | Some("map") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("txt") => "text/plain; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("webmanifest") => "application/manifest+json",
        _ => "application/octet-stream",
    }
}

fn file_response(
    status: StatusCode,
    content_type: &'static str,
    bytes: Vec<u8>,
    head_only: bool,
) -> Response {
    let length = bytes.len();
    let mut response = if head_only {
        Response::builder()
            .status(status)
            .body(Body::empty())
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
    } else {
        Response::builder()
            .status(status)
            .body(Body::from(bytes))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
    };
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_str(&length.to_string()).unwrap_or(HeaderValue::from_static("0")),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
}

fn html_response(status: StatusCode, bytes: Vec<u8>, head_only: bool) -> Response {
    file_response(status, "text/html; charset=utf-8", bytes, head_only)
}

fn simple_not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "not found\n",
    )
        .into_response()
}
