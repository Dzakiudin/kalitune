//! Galat API dan pemetaannya ke teks antarmuka (murni, bisa diuji di host).

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub enum ApiError {
    /// Gagal terhubung / respons tak terbaca.
    Network(String),
    /// Server menjawab status bukan 2xx; pesan dari `{"error": ...}` bila ada.
    Status(u16, String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Network(m) => write!(f, "jaringan: {m}"),
            ApiError::Status(c, m) => write!(f, "status {c}: {m}"),
        }
    }
}

pub const ERR_CONNECT: &str =
    "Tidak bisa terhubung ke laptop. Pastikan kalitune jalan dan HP di Wi-Fi yang sama.";

/// Ambil pesan dari badan JSON `{"error": "..."}`; kosong jika tak terbaca.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn parse_error_body(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned))
        .unwrap_or_default()
}

/// Teks untuk pengguna.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn user_message(e: &ApiError) -> String {
    match e {
        ApiError::Network(_) => ERR_CONNECT.to_string(),
        ApiError::Status(404, _) => "Lagu tidak ditemukan.".to_string(),
        ApiError::Status(_, m) if m.is_empty() => "Laptop mengirim galat.".to_string(),
        ApiError::Status(_, m) => format!("Laptop mengirim galat: {m}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pesan() {
        assert_eq!(user_message(&ApiError::Network("x".into())), ERR_CONNECT);
        assert_eq!(
            user_message(&ApiError::Status(404, "tidak ada".into())),
            "Lagu tidak ditemukan."
        );
        assert_eq!(
            user_message(&ApiError::Status(500, "rusak".into())),
            "Laptop mengirim galat: rusak"
        );
        assert_eq!(
            user_message(&ApiError::Status(500, String::new())),
            "Laptop mengirim galat."
        );
    }

    #[test]
    fn badan_galat() {
        assert_eq!(
            parse_error_body(r#"{"error":"id tidak valid"}"#),
            "id tidak valid"
        );
        assert_eq!(parse_error_body("bukan json"), "");
        assert_eq!(parse_error_body(r#"{"x":1}"#), "");
    }
}
