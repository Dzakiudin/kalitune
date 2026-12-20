//! Route REST `/api/*`.

use std::path::PathBuf;
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::rejection::{BytesRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use kalitune_core::{AudioKind, Song};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::json;
use tower::util::ServiceExt as _;
use tower_http::services::ServeFile;

use crate::events::{Event, Events};
use crate::library::{LibError, Library, valid_id};
use crate::pitch::{self, PitchError};

const MAX_AUDIO_BYTES: usize = 50 * 1024 * 1024;

#[derive(Clone)]
struct AppState {
    lib: Arc<Library>,
    events: Events,
}

/// Router dengan port bawaan 8080 (untuk `/api/info`).
pub fn app(lib: Arc<Library>) -> Router {
    app_with_port(lib, 8080)
}

pub fn app_with_port(lib: Arc<Library>, port: u16) -> Router {
    app_with_events(lib, port, Events::new())
}

pub fn app_with_events(lib: Arc<Library>, port: u16, events: Events) -> Router {
    let state = AppState { lib, events };
    Router::new()
        .route("/api/info", get(move || info(port)))
        .route("/api/events", get(events_stream))
        .route("/api/play", post(play_song))
        .route("/api/songs", get(list_songs).post(create_song))
        .route(
            "/api/songs/{id}",
            get(get_song).put(put_song).delete(delete_song),
        )
        .route(
            "/api/songs/{id}/audio/{kind}",
            get(get_audio)
                .post(upload_audio)
                .delete(delete_audio)
                .layer(DefaultBodyLimit::max(MAX_AUDIO_BYTES)),
        )
        .fallback(crate::assets::fallback)
        .layer(axum::middleware::from_fn(host_guard))
        .with_state(state)
}

/// Tolak `Host` yang bukan IP literal, `localhost`, atau nama komputer ini
/// (perlindungan DNS-rebinding). Tanpa header Host (HTTP/1.0) dibiarkan lewat.
async fn host_guard(req: Request, next: axum::middleware::Next) -> Response {
    let ok = match req.headers().get(header::HOST) {
        None => true,
        Some(v) => v
            .to_str()
            .is_ok_and(|h| host_allowed(h, machine_hostname().as_deref())),
    };
    if ok {
        next.run(req).await
    } else {
        ApiError::new(
            StatusCode::MISDIRECTED_REQUEST,
            "host_not_allowed",
            "Host not allowed",
        )
        .into_response()
    }
}

fn machine_hostname() -> Option<String> {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .map(|h| h.trim().to_ascii_lowercase())
        .filter(|h| !h.is_empty())
}

fn host_allowed(host: &str, machine: Option<&str>) -> bool {
    let host = host.trim().to_ascii_lowercase();
    let name = if let Some(rest) = host.strip_prefix('[') {
        match rest.split_once(']') {
            Some((ip, _)) => ip,
            None => return false,
        }
    } else {
        host.rsplit_once(':').map_or(host.as_str(), |(n, _)| n)
    };
    if name.parse::<std::net::IpAddr>().is_ok() || name == "localhost" {
        return true;
    }
    machine.is_some_and(|m| name == m || name.strip_suffix(".local") == Some(m))
}

/// POST/PUT JSON harus ber-`Content-Type: application/json` (memaksa preflight CORS).
fn require_json(headers: &HeaderMap) -> ApiResult<()> {
    let ok = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|m| m.trim().eq_ignore_ascii_case("application/json"));
    if ok {
        Ok(())
    } else {
        Err(ApiError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "content_type_json",
            "Content-Type must be application/json",
        ))
    }
}

async fn info(port: u16) -> Json<serde_json::Value> {
    let urls = crate::net::lan_urls(port);
    let main = urls
        .first()
        .cloned()
        .unwrap_or_else(|| format!("http://127.0.0.1:{port}"));
    Json(json!({ "urls": urls, "qr_svg": crate::net::qr_svg(&main) }))
}

/// Daftar lengkap semua nilai `"code"` yang dapat dikembalikan server.
/// Harus tetap selaras dengan `crates/web/src/i18n.rs::ServerCode`.
pub const ALL_ERROR_CODES: &[&str] = &[
    "bad_id",
    "not_found",
    "conflict",
    "host_not_allowed",
    "content_type_json",
    "content_type_audio",
    "too_large",
    "pitch_shift_failed",
    "bad_rev",
    "bad_semitones",
    "empty_title",
    "empty_tab",
    "bad_audio_ext",
    "bad_audio_file",
    "bad_audio_kind",
    "unsupported_format",
    "invalid_bpm",
    "invalid_keys",
    "invalid_offset",
    "invalid_notes",
    "invalid_sections",
    "invalid_json",
    "invalid",
    "io",
];

struct ApiError {
    status: StatusCode,
    code: &'static str,
    detail: Option<&'static str>,
    raw: Option<String>,
    format: Option<u32>,
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        ApiError {
            status,
            code,
            detail: None,
            raw: None,
            format: None,
            message: message.into(),
        }
    }

    fn with_detail(mut self, detail: &'static str, raw: Option<&str>) -> Self {
        self.detail = Some(detail);
        self.raw = raw.map(str::to_owned);
        self
    }

    fn with_format(mut self, format: u32) -> Self {
        self.format = Some(format);
        self
    }
}

impl From<LibError> for ApiError {
    fn from(e: LibError) -> Self {
        let status = match e {
            LibError::BadId => StatusCode::BAD_REQUEST,
            LibError::NotFound => StatusCode::NOT_FOUND,
            LibError::Conflict => StatusCode::CONFLICT,
            LibError::EmptyTitle
            | LibError::EmptyTab
            | LibError::BadSemitones
            | LibError::BadAudioExt
            | LibError::BadAudioFile
            | LibError::UnsupportedFormat(_)
            | LibError::InvalidBpm
            | LibError::InvalidKeys
            | LibError::InvalidOffset
            | LibError::InvalidNotes
            | LibError::InvalidSections
            | LibError::InvalidJson(_)
            | LibError::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
            LibError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let code = e.code();
        let fmt_ver = match e {
            LibError::UnsupportedFormat(v) => Some(v),
            _ => None,
        };
        let err = ApiError::new(status, code, e.to_string());
        match fmt_ver {
            Some(v) => err.with_format(v),
            None => err,
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut obj = serde_json::Map::new();
        obj.insert("error".into(), json!(self.message));
        obj.insert("code".into(), json!(self.code));
        if let Some(detail) = self.detail {
            obj.insert("detail".into(), json!(detail));
        }
        if let Some(raw) = self.raw {
            obj.insert("raw".into(), json!(raw));
        }
        if let Some(format) = self.format {
            obj.insert("format".into(), json!(format));
        }
        (self.status, Json(serde_json::Value::Object(obj))).into_response()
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
    if valid_id(id) {
        Ok(())
    } else {
        Err(LibError::BadId.into())
    }
}

fn parse_kind(kind: &str) -> ApiResult<AudioKind> {
    match kind {
        "original" => Ok(AudioKind::Original),
        "backing" => Ok(AudioKind::Backing),
        _ => Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "bad_audio_kind",
            "Audio kind must be original or backing",
        )),
    }
}

fn parse_json<T: DeserializeOwned>(bytes: &[u8]) -> ApiResult<T> {
    serde_json::from_slice(bytes).map_err(|e| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_json",
            format!("Invalid JSON: {e}"),
        )
    })
}

async fn events_stream(State(state): State<AppState>) -> impl IntoResponse {
    state.events.sse()
}

#[derive(Deserialize)]
struct PlayRequest {
    id: String,
}

async fn play_song(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<StatusCode> {
    require_json(&headers)?;
    let req: PlayRequest = parse_json(&body)?;
    check_id(&req.id)?;
    let id = req.id;
    let lookup_id = id.clone();
    run(state.lib, move |l| l.get(&lookup_id)).await?;
    state.events.send(Event::Open { id });
    Ok(StatusCode::NO_CONTENT)
}

async fn list_songs(State(state): State<AppState>) -> ApiResult<Response> {
    let songs = run(state.lib, |l| Ok(l.list())).await?;
    Ok(Json(songs).into_response())
}

#[derive(Deserialize)]
struct NewSong {
    title: String,
    tab: String,
    bpm: f64,
    keys: u8,
}

async fn create_song(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Response> {
    require_json(&headers)?;
    let new: NewSong = parse_json(&body)?;
    let song = run(state.lib, move |l| {
        l.create_from_tab(&new.title, &new.tab, new.bpm, new.keys)
    })
    .await?;
    state.events.send(Event::Changed {
        id: song.id.clone(),
        rev: song.rev,
    });
    Ok((StatusCode::CREATED, Json(song)).into_response())
}

async fn get_song(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Response> {
    check_id(&id)?;
    let song = run(state.lib, move |l| l.get(&id)).await?;
    Ok(Json(song).into_response())
}

async fn put_song(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Response> {
    require_json(&headers)?;
    check_id(&id)?;
    let song: Song = parse_json(&body)?;
    if song.id != id {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "bad_id",
            "Body id must match URL id",
        ));
    }
    let prepared = run(Arc::clone(&state.lib), move |l| l.prepare_put(song)).await?;

    let rendered = if prepared.renders.is_empty() {
        Vec::new()
    } else {
        let ffmpeg = state.lib.ffmpeg().to_path_buf();
        let renders = prepared.renders;
        tokio::task::spawn_blocking(move || -> Result<Vec<(AudioKind, PathBuf)>, PitchError> {
            let mut done = Vec::with_capacity(renders.len());
            for job in renders {
                if let Err(e) = pitch::render_with(&ffmpeg, &job.src, &job.dst, job.semitones) {
                    for (_, path) in &done {
                        let _ = std::fs::remove_file(path);
                    }
                    return Err(e);
                }
                done.push((job.kind, job.dst));
            }
            Ok(done)
        })
        .await
        .map_err(|e| ApiError::from(LibError::Io(e.to_string())))?
        .map_err(|e| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "pitch_shift_failed",
                format!("Audio pitch shift failed: {e}"),
            )
            .with_detail(e.detail(), e.raw_output())
        })?
    };

    let expected_rev = prepared.expected_rev;
    let candidate = prepared.song;
    let saved = run(state.lib, move |l| {
        l.commit_put(candidate, expected_rev, &rendered)
    })
    .await?;
    state.events.send(Event::Changed {
        id: saved.id.clone(),
        rev: saved.rev,
    });
    Ok(Json(saved).into_response())
}

async fn delete_song(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    check_id(&id)?;
    let delete_id = id.clone();
    run(state.lib, move |l| l.delete(&delete_id)).await?;
    state.events.send(Event::Deleted { id });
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

#[derive(Deserialize)]
struct RevQuery {
    rev: Option<u64>,
}

fn parse_rev(query: Result<Query<RevQuery>, QueryRejection>) -> ApiResult<Option<u64>> {
    query.map(|Query(q)| q.rev).map_err(|rej| {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            "bad_rev",
            format!("Invalid rev parameter: {rej}"),
        )
    })
}

async fn upload_audio(
    State(state): State<AppState>,
    Path((id, kind)): Path<(String, String)>,
    query: Result<Query<RevQuery>, QueryRejection>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> ApiResult<Response> {
    let expected_rev = parse_rev(query)?;
    let body = body.map_err(|rej| {
        if rej.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                "too_large",
                "File too large (max 50 MB)",
            )
        } else {
            ApiError::new(rej.status(), "invalid", rej.body_text())
        }
    })?;
    check_id(&id)?;
    let kind = parse_kind(&kind)?;
    let ext = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(ext_for)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "content_type_audio",
                "Content-Type must be audio/mpeg, audio/mp4, audio/wav, or audio/ogg",
            )
        })?;
    let song = run(state.lib, move |l| {
        l.save_audio(&id, kind, ext, &body, expected_rev)
    })
    .await?;
    state.events.send(Event::Changed {
        id: song.id.clone(),
        rev: song.rev,
    });
    Ok(Json(song).into_response())
}

async fn delete_audio(
    State(state): State<AppState>,
    Path((id, kind)): Path<(String, String)>,
    query: Result<Query<RevQuery>, QueryRejection>,
) -> ApiResult<Response> {
    let expected_rev = parse_rev(query)?;
    check_id(&id)?;
    let kind = parse_kind(&kind)?;
    let song = run(state.lib, move |l| l.delete_audio(&id, kind, expected_rev)).await?;
    state.events.send(Event::Changed {
        id: song.id.clone(),
        rev: song.rev,
    });
    Ok(Json(song).into_response())
}

async fn get_audio(
    State(state): State<AppState>,
    Path((id, kind)): Path<(String, String)>,
    req: Request<Body>,
) -> ApiResult<Response> {
    check_id(&id)?;
    let kind = parse_kind(&kind)?;
    let path = run(state.lib, move |l| l.audio_path(&id, kind)).await?;
    match ServeFile::new(path).oneshot(req).await {
        Ok(res) => Ok(res.into_response()),
        Err(e) => match e {},
    }
}

#[cfg(test)]
mod tests {
    use super::host_allowed;

    #[test]
    fn hosts() {
        assert!(host_allowed("127.0.0.1:8080", None));
        assert!(host_allowed("192.168.1.5", None));
        assert!(host_allowed("[::1]:8080", None));
        assert!(host_allowed("LocalHost:8080", None));
        assert!(host_allowed("my-pc:8080", Some("my-pc")));
        assert!(host_allowed("my-pc.local", Some("my-pc")));
        assert!(!host_allowed("evil.example", Some("my-pc")));
        assert!(!host_allowed("evil.example:8080", None));
        assert!(!host_allowed("127.0.0.1.evil.example", None));
    }
}
