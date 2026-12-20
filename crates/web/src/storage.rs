//! localStorage sebagai JSON. Galat (storage tak tersedia, penuh, JSON rusak) diabaikan.

use serde::{Serialize, de::DeserializeOwned};

/// Kunci kalibrasi per jumlah bilah, mis. `kalitune.cal.17`.
pub fn cal_key(keys: u8) -> String {
    format!("kalitune.cal.{keys}")
}
pub const KEY_PREFS: &str = "kalitune.prefs";

fn store() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

pub fn load<T: DeserializeOwned>(key: &str) -> Option<T> {
    let raw = store()?.get_item(key).ok().flatten()?;
    serde_json::from_str(&raw).ok()
}

pub fn save<T: Serialize>(key: &str, value: &T) {
    if let (Some(s), Ok(json)) = (store(), serde_json::to_string(value)) {
        let _ = s.set_item(key, &json);
    }
}

pub fn load_str(key: &str) -> Option<String> {
    store()?.get_item(key).ok().flatten()
}

pub fn save_str(key: &str, value: &str) {
    if let Some(s) = store() {
        let _ = s.set_item(key, value);
    }
}
