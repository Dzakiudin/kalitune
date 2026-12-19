//! Klien HTTP ke server kalitune (origin yang sama, path relatif `/api/...`).

use gloo_net::http::Request;
use kalitune_core::song::{Song, SongSummary};
use serde::{Deserialize, de::DeserializeOwned};

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)] // dipakai tahap berikutnya
pub struct Info {
    pub urls: Vec<String>,
    pub qr_svg: String,
}

async fn get_json<T: DeserializeOwned>(url: &str) -> Result<T, String> {
    let resp = Request::get(url).send().await.map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(format!("server menjawab {}", resp.status()));
    }
    resp.json::<T>().await.map_err(|e| e.to_string())
}

pub async fn list_songs() -> Result<Vec<SongSummary>, String> {
    get_json("/api/songs").await
}

pub async fn get_song(id: &str) -> Result<Song, String> {
    get_json(&format!("/api/songs/{id}")).await
}

#[allow(dead_code)] // dipakai tahap berikutnya
pub async fn info() -> Result<Info, String> {
    get_json("/api/info").await
}
