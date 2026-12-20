//! Aset web yang di-embed (hasil build `crates/web/dist`) dengan fallback SPA.

use std::path::Path;

use axum::body::Body;
use axum::http::{Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "$CARGO_MANIFEST_DIR/../web/dist/"]
struct Dist;

const PLACEHOLDER: &str = "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>KaliTune</title><body><p>Web UI not built yet, run scripts/build.ps1</p></body></html>";

fn file_response(path: &str) -> Option<Response> {
    let file = Dist::get(path)?;
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    Some(
        (
            [(header::CONTENT_TYPE, mime.to_string())],
            file.data.into_owned(),
        )
            .into_response(),
    )
}

fn has_extension(path: &str) -> bool {
    let last = path.rsplit('/').next().unwrap_or("");
    Path::new(last).extension().is_some()
}

/// File embed untuk `path`; path berekstensi yang tidak ada -> 404; lainnya jatuh ke `index.html`.
pub fn serve(path: &str) -> Response {
    let path = path.trim_start_matches('/');
    if !path.is_empty()
        && let Some(r) = file_response(path)
    {
        return r;
    }
    if has_extension(path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    file_response("index.html").unwrap_or_else(|| {
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            PLACEHOLDER,
        )
            .into_response()
    })
}

/// Handler fallback untuk router.
pub async fn fallback(method: Method, uri: Uri) -> Response {
    let path = uri.path();
    if path == "/api" || path.starts_with("/api/") {
        return (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "error": "not found", "code": "not_found" })),
        )
            .into_response();
    }
    if method != Method::GET && method != Method::HEAD {
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            [(header::ALLOW, "GET, HEAD")],
        )
            .into_response();
    }
    let mut res = serve(path);
    if method == Method::HEAD {
        *res.body_mut() = Body::empty();
    }
    res
}
