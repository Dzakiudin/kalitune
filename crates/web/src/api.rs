//! Klien HTTP ke server kalitune (origin yang sama, path relatif `/api/...`).

use gloo_net::http::Request;
use kalitune_core::song::{Song, SongSummary};
use serde::{Deserialize, de::DeserializeOwned};

use crate::errors::{ApiError, parse_error_body};

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)] // dipakai tahap berikutnya
pub struct Info {
    pub urls: Vec<String>,
    pub qr_svg: String,
}

async fn get_json<T: DeserializeOwned>(url: &str) -> Result<T, ApiError> {
    let result = async {
        let resp = Request::get(url)
            .send()
            .await
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if !resp.ok() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(ApiError::Status(status, parse_error_body(&body)));
        }
        resp.json::<T>()
            .await
            .map_err(|e| ApiError::Network(e.to_string()))
    }
    .await;
    if let Err(e) = &result {
        leptos::logging::error!("GET {url}: {e}");
    }
    result
}

pub async fn list_songs() -> Result<Vec<SongSummary>, ApiError> {
    get_json("/api/songs").await
}

pub async fn get_song(id: &str) -> Result<Song, ApiError> {
    let id = String::from(js_sys::encode_uri_component(id));
    get_json(&format!("/api/songs/{id}")).await
}

#[allow(dead_code)] // dipakai tahap berikutnya
pub async fn info() -> Result<Info, ApiError> {
    get_json("/api/info").await
}
