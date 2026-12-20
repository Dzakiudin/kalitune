//! Galat API dan pemetaannya ke teks antarmuka (murni, bisa diuji di host).

use crate::i18n::{Fmt, Lang, Str, server_code_message};

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub enum ApiError {
    /// Gagal terhubung / respons tak terbaca.
    Network(String),
    /// Server menjawab status bukan 2xx; `code` dan `message` dari `{"code": ..., "error": ...}` bila ada.
    Status {
        status: u16,
        code: Option<String>,
        message: String,
    },
}

impl ApiError {
    pub fn is_status(&self, code_num: u16) -> bool {
        matches!(self, ApiError::Status { status, .. } if *status == code_num)
    }

    pub fn is_code(&self, target: &str) -> bool {
        matches!(self, ApiError::Status { code: Some(c), .. } if c == target)
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Network(m) => write!(f, "network: {m}"),
            ApiError::Status {
                status,
                code: Some(code),
                message,
            } => write!(f, "status {status} ({code}): {message}"),
            ApiError::Status {
                status,
                code: None,
                message,
            } => write!(f, "status {status}: {message}"),
        }
    }
}

/// Ambil `(code, error)` dari badan JSON `{"error": "...", "code": "..."}`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn parse_error_body(body: &str) -> (Option<String>, String) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else {
        return (None, String::new());
    };
    let code = v
        .get("code")
        .and_then(|c| c.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let message = v
        .get("error")
        .and_then(|e| e.as_str())
        .map(str::to_owned)
        .unwrap_or_default();
    (code, message)
}

/// Teks galat terlokalisasi untuk halaman HP.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn user_message(lang: Lang, e: &ApiError) -> String {
    match e {
        ApiError::Network(_) => lang.t(Str::ErrPhoneConnect).to_string(),
        ApiError::Status {
            status,
            code,
            message,
        } => {
            if let Some(c) = code.as_deref()
                && let Some(loc) = server_code_message(lang, c, message)
            {
                return loc;
            }
            if *status == 404 {
                return lang.t(Str::ErrSongNotFound).to_string();
            }
            if message.is_empty() {
                lang.t(Str::ErrLaptopGeneric).to_string()
            } else {
                lang.fmt(Fmt::LaptopErrorWithMsg(message))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pesan() {
        assert_eq!(
            user_message(Lang::Id, &ApiError::Network("x".into())),
            Lang::Id.t(Str::ErrPhoneConnect)
        );
        assert_eq!(
            user_message(Lang::En, &ApiError::Network("x".into())),
            Lang::En.t(Str::ErrPhoneConnect)
        );
        assert_eq!(
            user_message(
                Lang::Id,
                &ApiError::Status {
                    status: 404,
                    code: Some("not_found".into()),
                    message: "not found".into(),
                }
            ),
            "Lagu tidak ditemukan."
        );
        assert_eq!(
            user_message(
                Lang::En,
                &ApiError::Status {
                    status: 404,
                    code: None,
                    message: "not found".into(),
                }
            ),
            "Song not found."
        );
        assert_eq!(
            user_message(
                Lang::Id,
                &ApiError::Status {
                    status: 500,
                    code: Some("future_unknown".into()),
                    message: "something broke".into(),
                }
            ),
            "Laptop mengirim galat: something broke"
        );
        assert_eq!(
            user_message(
                Lang::En,
                &ApiError::Status {
                    status: 500,
                    code: None,
                    message: String::new(),
                }
            ),
            "The laptop returned an error."
        );
    }

    #[test]
    fn badan_galat() {
        assert_eq!(
            parse_error_body(r#"{"error":"invalid song ID","code":"bad_id"}"#),
            (Some("bad_id".into()), "invalid song ID".into())
        );
        assert_eq!(
            parse_error_body(r#"{"error":"legacy"}"#),
            (None, "legacy".into())
        );
        assert_eq!(parse_error_body("not json"), (None, String::new()));
        assert_eq!(parse_error_body(r#"{"x":1}"#), (None, String::new()));
    }
}
