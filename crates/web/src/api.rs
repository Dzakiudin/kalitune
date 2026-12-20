//! Klien HTTP ke server kalitune (origin yang sama, path relatif `/api/...`).

use gloo_net::http::Request;
use kalitune_core::song::{AudioKind, Song, SongSummary};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    errors::{ApiError, parse_error_body},
    studio::{AudioValidationError, safe_file_size, validate_audio_file},
};

#[derive(Debug, Clone, Deserialize)]
pub struct Info {
    pub urls: Vec<String>,
    pub qr_svg: String,
}

pub(crate) fn encode_id(id: &str) -> String {
    String::from(js_sys::encode_uri_component(id))
}

fn kind_str(kind: AudioKind) -> &'static str {
    match kind {
        AudioKind::Original => "original",
        AudioKind::Backing => "backing",
    }
}

/// URL audio iringan untuk lagu dan jenis tertentu.
pub fn audio_url(id: &str, kind: AudioKind) -> String {
    format!("/api/songs/{}/audio/{}", encode_id(id), kind_str(kind))
}

async fn send_json<T: DeserializeOwned>(
    method: &str,
    url: &str,
    req: Result<Request, gloo_net::Error>,
) -> Result<T, ApiError> {
    let result = async {
        let req = req.map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = req
            .send()
            .await
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if !resp.ok() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            let (code, message) = parse_error_body(&body);
            return Err(ApiError::Status {
                status,
                code,
                message,
            });
        }
        resp.json::<T>()
            .await
            .map_err(|e| ApiError::Network(e.to_string()))
    }
    .await;
    if let Err(e) = &result {
        leptos::logging::error!("{method} {url}: {e}");
    }
    result
}

async fn send_empty(
    method: &str,
    url: &str,
    req: Result<Request, gloo_net::Error>,
) -> Result<(), ApiError> {
    let result = async {
        let req = req.map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = req
            .send()
            .await
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if !resp.ok() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            let (code, message) = parse_error_body(&body);
            return Err(ApiError::Status {
                status,
                code,
                message,
            });
        }
        Ok(())
    }
    .await;
    if let Err(e) = &result {
        leptos::logging::error!("{method} {url}: {e}");
    }
    result
}

async fn get_json<T: DeserializeOwned>(url: &str) -> Result<T, ApiError> {
    send_json("GET", url, Request::get(url).build()).await
}

pub async fn list_songs() -> Result<Vec<SongSummary>, ApiError> {
    get_json("/api/songs").await
}

pub async fn get_song(id: &str) -> Result<Song, ApiError> {
    let url = format!("/api/songs/{}", encode_id(id));
    get_json(&url).await
}

pub async fn info() -> Result<Info, ApiError> {
    get_json("/api/info").await
}

#[derive(Serialize)]
struct CreateSongBody<'a> {
    title: &'a str,
    tab: &'a str,
    bpm: f64,
    keys: u8,
}

pub async fn create_song(title: &str, tab: &str, bpm: f64, keys: u8) -> Result<Song, ApiError> {
    let url = "/api/songs";
    let body = CreateSongBody {
        title,
        tab,
        bpm,
        keys,
    };
    send_json("POST", url, Request::post(url).json(&body)).await
}

pub async fn put_song(song: &Song) -> Result<Song, ApiError> {
    let url = format!("/api/songs/{}", encode_id(&song.id));
    send_json("PUT", &url, Request::put(&url).json(song)).await
}

pub async fn delete_song(id: &str) -> Result<(), ApiError> {
    let url = format!("/api/songs/{}", encode_id(id));
    send_empty("DELETE", &url, Request::delete(&url).build()).await
}

fn audio_url_with_rev(id: &str, kind: AudioKind, rev: Option<u64>) -> String {
    let base = audio_url(id, kind);
    match rev {
        Some(r) => format!("{base}?rev={r}"),
        None => base,
    }
}

pub async fn upload_audio(
    id: &str,
    kind: AudioKind,
    file: web_sys::File,
    rev: Option<u64>,
) -> Result<Song, ApiError> {
    let mime = match validate_audio_file(&file.name(), &file.type_(), safe_file_size(file.size())) {
        Ok(m) => m,
        Err(err) => {
            let (status, code) = match err {
                AudioValidationError::TooLarge => (413, "too_large"),
                AudioValidationError::Empty => (415, "empty_audio"),
                AudioValidationError::UnsupportedFormat => (415, "content_type_audio"),
            };
            return Err(ApiError::Status {
                status,
                code: Some(code.to_string()),
                message: String::new(),
            });
        }
    };
    let url = audio_url_with_rev(id, kind, rev);
    send_json(
        "POST",
        &url,
        Request::post(&url).header("Content-Type", mime).body(file),
    )
    .await
}

pub async fn delete_audio(id: &str, kind: AudioKind, rev: Option<u64>) -> Result<Song, ApiError> {
    let url = audio_url_with_rev(id, kind, rev);
    send_json("DELETE", &url, Request::delete(&url).build()).await
}

#[derive(Serialize)]
struct PlayBody<'a> {
    id: &'a str,
}

pub async fn play_on_phone(id: &str) -> Result<(), ApiError> {
    let url = "/api/play";
    send_empty("POST", url, Request::post(url).json(&PlayBody { id })).await
}
