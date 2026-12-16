//! Embed `web/build` into the server binary as a static table.
//!
//! This script only reads local files at compile time. It never runs pnpm,
//! touches the network, or shells out. When `web/build` is absent the generated
//! table is empty and the server serves its placeholder page.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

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

fn collect(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            println!("cargo:rerun-if-changed={}", path.display());
            collect(root, &path, out);
        } else if file_type.is_file() {
            println!("cargo:rerun-if-changed={}", path.display());
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            let rel = relative
                .components()
                .map(|component| component.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/");
            out.push((rel, path));
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let web_dir = manifest_dir
        .parent()
        .map(|parent| parent.join("web").join("build"))
        .unwrap_or_else(|| PathBuf::from("../web/build"));
    println!("cargo:rerun-if-changed={}", web_dir.display());

    let mut files = Vec::new();
    if web_dir.is_dir() {
        collect(&web_dir, &web_dir, &mut files);
    }
    files.sort_by(|left, right| left.0.cmp(&right.0));

    let mut generated = String::new();
    generated.push_str("static EMBEDDED_ASSETS: &[EmbeddedAsset] = &[\n");
    for (relative, absolute) in files {
        let content_type = content_type_for(&absolute);
        let absolute_text = absolute.to_string_lossy().to_string();
        generated.push_str(&format!(
            "    EmbeddedAsset {{ path: {:?}, content_type: {:?}, bytes: include_bytes!({:?}) }},\n",
            relative, content_type, absolute_text
        ));
    }
    generated.push_str("];\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let target = out_dir.join("embedded_assets.rs");
    if fs::read_to_string(&target).ok().as_deref() != Some(generated.as_str()) {
        fs::write(&target, generated).expect("write embedded_assets.rs");
    }
}
