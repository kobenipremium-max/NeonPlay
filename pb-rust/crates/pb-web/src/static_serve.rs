use crate::gateway::Gateway;
use crate::glb_meshopt;
use axum::{
    body::Body,
    extract::{Path as AxumPath, Request, State},
    http::{header, HeaderValue, StatusCode, Uri},
    response::{IntoResponse, Redirect, Response},
};
use bytes::Bytes;
use dashmap::DashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tokio::fs;

static GLB_DECODE_CACHE: OnceLock<DashMap<PathBuf, Bytes>> = OnceLock::new();

fn glb_cache() -> &'static DashMap<PathBuf, Bytes> {
    GLB_DECODE_CACHE.get_or_init(DashMap::new)
}

fn sanitize_rel_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim_start_matches('/');
    if trimmed.contains('\0') || trimmed.contains('\\') {
        return None;
    }
    let mut rel = PathBuf::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return None;
        }
        rel.push(seg);
    }
    Some(rel)
}

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("json" | "webmanifest" | "map") => "application/json; charset=utf-8",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("ogg") => "audio/ogg",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("txt" | "ini" | "xml") => "text/plain; charset=utf-8",
        Some("glb") => "model/gltf-binary",
        Some("gltf") => "model/gltf+json",
        Some("bin" | "pak" | "i3pack") => "application/octet-stream",
        _ => "application/octet-stream",
    }
}

/// Detects content-hashed filenames like `app.1a2b3c4d.js`, `pb-client-bg-9f8e7d6c5b4a.wasm`,
/// or versioned query parameters (`?v=...`).
pub fn is_hashed_asset(rel: &Path, query: Option<&str>) -> bool {
    if let Some(q) = query {
        if q.split('&').any(|kv| kv.starts_with("v=") || kv.starts_with("h=")) {
            return true;
        }
    }
    let Some(stem) = rel.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    for part in stem.split(['.', '-', '_']) {
        if part.len() >= 8 && part.bytes().all(|b| b.is_ascii_hexdigit()) {
            return true;
        }
    }
    false
}

async fn serve_file_with_cache(full_path: &Path, cache_control: &'static str) -> Option<Response> {
    let is_glb = full_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("glb"));

    if is_glb {
        let key = full_path.to_path_buf();
        if let Some(cached) = glb_cache().get(&key) {
            return Some(build_binary_response(
                cached.value().clone(),
                "model/gltf-binary",
                cache_control,
            ));
        }
    }

    let meta = fs::metadata(full_path).await.ok()?;
    if !meta.is_file() {
        return None;
    }
    let data = fs::read(full_path).await.ok()?;
    let mime = content_type_for(full_path);

    let payload = if is_glb {
        let raw = data;
        let out = tokio::task::spawn_blocking(move || match glb_meshopt::decode_glb_if_meshopt(&raw) {
            Ok(Some(dec)) => Bytes::from(dec),
            _ => Bytes::from(raw),
        })
        .await
        .unwrap_or_default();
        if !out.is_empty() {
            glb_cache().insert(full_path.to_path_buf(), out.clone());
        }
        out
    } else {
        Bytes::from(data)
    };

    Some(build_binary_response(payload, mime, cache_control))
}

fn build_binary_response(
    payload: Bytes,
    mime: &'static str,
    cache_control: &'static str,
) -> Response {
    let mut resp = Response::new(Body::from(payload));
    *resp.status_mut() = StatusCode::OK;
    let headers = resp.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache_control));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp
}

/// Serves `/assets/{*path}` from `cfg.assets_dir` with strict HTTP 404 on missing files
/// (never falls back to SPA `index.html`).
pub async fn handle_assets(
    State(gw): State<Arc<Gateway>>,
    AxumPath(path): AxumPath<String>,
    uri: Uri,
) -> Response {
    let Some(rel) = sanitize_rel_path(&path) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    if rel.as_os_str().is_empty() {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    let full_path = Path::new(&gw.cfg.assets_dir).join(&rel);
    let cache = if is_hashed_asset(&rel, uri.query()) {
        "public, max-age=31536000, immutable"
    } else {
        "public, max-age=3600"
    };
    match serve_file_with_cache(&full_path, cache).await {
        Some(resp) => resp,
        None => (StatusCode::NOT_FOUND, "asset not found").into_response(),
    }
}

pub async fn handle_assets_root() -> Response {
    (StatusCode::NOT_FOUND, "asset not found").into_response()
}

/// Redirects `/gm` -> `/gm/` so relative `./app.js` and `./styles.css` resolve under `/gm/`.
pub async fn handle_gm_redirect() -> Response {
    Redirect::permanent("/gm/").into_response()
}

pub async fn handle_gm_index(State(gw): State<Arc<Gateway>>) -> Response {
    let index_path = Path::new(&gw.cfg.gm_dist_dir).join("index.html");
    match serve_file_with_cache(&index_path, "no-cache").await {
        Some(resp) => resp,
        None => (StatusCode::NOT_FOUND, "GM panel not found").into_response(),
    }
}

pub async fn handle_gm_static(
    State(gw): State<Arc<Gateway>>,
    AxumPath(path): AxumPath<String>,
    uri: Uri,
) -> Response {
    let Some(rel) = sanitize_rel_path(&path) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let base = Path::new(&gw.cfg.gm_dist_dir);
    let target = if rel.as_os_str().is_empty() {
        base.join("index.html")
    } else {
        base.join(&rel)
    };
    let is_html_or_entry = target
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "index.html" || n == "app.js" || n == "server-monitor.js");
    let cache = if !is_html_or_entry && is_hashed_asset(&rel, uri.query()) {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    match serve_file_with_cache(&target, cache).await {
        Some(resp) => resp,
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

/// Fallback static handler serving `cfg.web_dist_dir` (`index.html`, `.wasm`, `.js`, `sw.js`,
/// `rtc-bridge.js`, `manifest.json`). Missing files with extensions return strict 404.
pub async fn handle_web_fallback(State(gw): State<Arc<Gateway>>, req: Request) -> Response {
    let path_str = req.uri().path();
    let query = req.uri().query();

    if path_str.starts_with("/api/")
        || path_str == "/api"
        || path_str.starts_with("/assets/")
        || path_str == "/assets"
    {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }

    let Some(rel) = sanitize_rel_path(path_str) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };

    let base = Path::new(&gw.cfg.web_dist_dir);
    if !rel.as_os_str().is_empty() {
        let exact = base.join(&rel);
        let fname = exact
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let no_cache = matches!(
            fname,
            "index.html"
                | "sw.js"
                | "manifest.json"
                | "rtc-bridge.js"
                | "pb-client.js"
                | "pb-client_bg.wasm"
        );
        let cache = if no_cache {
            "no-cache"
        } else if is_hashed_asset(&rel, query) {
            "public, max-age=31536000, immutable"
        } else {
            "public, max-age=3600"
        };
        if let Some(resp) = serve_file_with_cache(&exact, cache).await {
            return resp;
        }
        // Never serve index.html when a specific file extension (e.g. .wasm, .js) is missing.
        if rel.extension().is_some() {
            return (StatusCode::NOT_FOUND, "not found").into_response();
        }
    }

    let index_path = base.join("index.html");
    match serve_file_with_cache(&index_path, "no-cache").await {
        Some(resp) => resp,
        None => (
            StatusCode::NOT_FOUND,
            "rust gateway: use ws /tcp?target=auth|game<N>, /match, GET /api/nodes or POST /api/register|login|kick\n",
        )
            .into_response(),
    }
}
