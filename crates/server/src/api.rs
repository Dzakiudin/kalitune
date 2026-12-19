//! Route REST `/api/*`.

use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use kalitune_core::{AudioKind, Song};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::json;
use tower::util::ServiceExt as _;
use tower_http::services::ServeFile;

use crate::library::{LibError, Library, valid_id};

const MAX_AUDIO_BYTES: usize = 50 * 1024 * 1024;

/// Router dengan port bawaan 8080 (untuk `/api/info`).
pub fn app(lib: Arc<Library>) -> Router {
    app_with_port(lib, 8080)
}

pub fn app_with_port(lib: Arc<Library>, port: u16) -> Router {
    Router::new()
        .route("/api/info", get(move || info(port)))
        .route("/api/songs", get(list_songs).post(create_song))
        .route("/api/songs/{id}", get(get_song).put(put_song).delete(delete_song))
        .route(
            "/api/songs/{id}/audio/{kind}",
            get(get_audio)
                .post(upload_audio)
                .layer(DefaultBodyLimit::max(MAX_AUDIO_BYTES)),
        )
        .fallback(crate::assets::fallback)
        .with_state(lib)
}

async fn info(port: u16) -> Json<serde_json::Value> {
    let urls = crate::net::lan_urls(port);
    let main = urls.first().cloned().unwrap_or_else(|| format!("http://127.0.0.1:{port}"));
    Json(json!({ "urls": urls, "qr_svg": crate::net::qr_svg(&main) }))
}

struct ApiError(StatusCode, String);

impl From<LibError> for ApiError {
    fn from(e: LibError) -> Self {
        let status = match e {
            LibError::BadId => StatusCode::BAD_REQUEST,
            LibError::NotFound => StatusCode::NOT_FOUND,
            LibError::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
            LibError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        ApiError(status, e.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

type ApiResult<T> = Result<T, ApiError>;

/// Jalankan kerja disk di thread blocking.
async fn run<T: Send + 'static>(
    lib: Arc<Library>,
    f: impl FnOnce(&Library) -> Result<T, LibError> + Send + 'static,
) -> ApiResult<T> {
    match tokio::task::spawn_blocking(move || f(&lib)).await {
        Ok(r) => r.map_err(ApiError::from),
        Err(e) => Err(LibError::Io(e.to_string()).into()),
    }
}

fn check_id(id: &str) -> ApiResult<()> {
    if valid_id(id) { Ok(()) } else { Err(LibError::BadId.into()) }
}

fn parse_kind(kind: &str) -> ApiResult<AudioKind> {
    match kind {
        "original" => Ok(AudioKind::Original),
        "backing" => Ok(AudioKind::Backing),
        _ => Err(ApiError(StatusCode::BAD_REQUEST, "jenis audio harus original atau backing".into())),
    }
}

fn parse_json<T: DeserializeOwned>(bytes: &[u8]) -> ApiResult<T> {
    serde_json::from_slice(bytes)
        .map_err(|e| ApiError(StatusCode::UNPROCESSABLE_ENTITY, format!("JSON tidak valid: {e}")))
}

async fn list_songs(State(lib): State<Arc<Library>>) -> ApiResult<Response> {
    let songs = run(lib, |l| Ok(l.list())).await?;
    Ok(Json(songs).into_response())
}

#[derive(Deserialize)]
struct NewSong {
    title: String,
    tab: String,
    bpm: f64,
    keys: u8,
}

async fn create_song(State(lib): State<Arc<Library>>, body: Bytes) -> ApiResult<Response> {
    let new: NewSong = parse_json(&body)?;
    let song = run(lib, move |l| l.create_from_tab(&new.title, &new.tab, new.bpm, new.keys)).await?;
    Ok((StatusCode::CREATED, Json(song)).into_response())
}

async fn get_song(State(lib): State<Arc<Library>>, Path(id): Path<String>) -> ApiResult<Response> {
    check_id(&id)?;
    let song = run(lib, move |l| l.get(&id)).await?;
    Ok(Json(song).into_response())
}

async fn put_song(State(lib): State<Arc<Library>>, Path(id): Path<String>, body: Bytes) -> ApiResult<Response> {
    check_id(&id)?;
    let song: Song = parse_json(&body)?;
    if song.id != id {
        return Err(ApiError(StatusCode::BAD_REQUEST, "id di body harus sama dengan id di URL".into()));
    }
    let saved = run(lib, move |l| {
        l.get(&song.id)?;
        l.put(&song)?;
        Ok(song)
    })
    .await?;
    Ok(Json(saved).into_response())
}

async fn delete_song(State(lib): State<Arc<Library>>, Path(id): Path<String>) -> ApiResult<StatusCode> {
    check_id(&id)?;
    run(lib, move |l| l.delete(&id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn ext_for(content_type: &str) -> Option<&'static str> {
    let mime = content_type.split(';').next()?.trim().to_ascii_lowercase();
    match mime.as_str() {
        "audio/mpeg" => Some("mp3"),
        "audio/mp4" => Some("m4a"),
        "audio/wav" | "audio/x-wav" => Some("wav"),
        "audio/ogg" => Some("ogg"),
        _ => None,
    }
}

async fn upload_audio(
    State(lib): State<Arc<Library>>,
    Path((id, kind)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Response> {
    check_id(&id)?;
    let kind = parse_kind(&kind)?;
    let ext = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(ext_for)
        .ok_or_else(|| {
            ApiError(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Content-Type harus audio/mpeg, audio/mp4, audio/wav, atau audio/ogg".into(),
            )
        })?;
    let song = run(lib, move |l| l.save_audio(&id, kind, ext, &body)).await?;
    Ok(Json(song).into_response())
}

async fn get_audio(
    State(lib): State<Arc<Library>>,
    Path((id, kind)): Path<(String, String)>,
    req: Request<Body>,
) -> ApiResult<Response> {
    check_id(&id)?;
    let kind = parse_kind(&kind)?;
    let path = run(lib, move |l| l.audio_path(&id, kind)).await?;
    match ServeFile::new(path).oneshot(req).await {
        Ok(res) => Ok(res.into_response()),
        Err(e) => match e {},
    }
}
