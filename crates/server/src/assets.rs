//! Aset web yang di-embed (hasil build `crates/web/dist`) dengan fallback SPA.

use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "$CARGO_MANIFEST_DIR/../web/dist/"]
struct Dist;

const PLACEHOLDER: &str = "<!doctype html><html lang=\"id\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>KaliTune</title><body><p>Tampilan web belum dibangun, jalankan scripts/build.ps1</p></body></html>";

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

/// File embed untuk `path`; path tak dikenal jatuh ke `index.html`, atau halaman pengganti.
pub fn serve(path: &str) -> Response {
    let path = path.trim_start_matches('/');
    if !path.is_empty()
        && let Some(r) = file_response(path)
    {
        return r;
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
pub async fn fallback(uri: Uri) -> Response {
    let path = uri.path();
    if path == "/api" || path.starts_with("/api/") {
        return (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "error": "tidak ditemukan" })),
        )
            .into_response();
    }
    serve(path)
}
