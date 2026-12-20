//! Galat API dan pemetaannya ke teks antarmuka (murni, bisa diuji di host).

use crate::i18n::{ErrorExtra, Fmt, Lang, Str, server_code_message};

/// Hasil penguraian badan galat JSON dari server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct ParsedError {
    pub code: Option<String>,
    pub detail: Option<String>,
    pub raw: Option<String>,
    pub format: Option<u32>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub enum ApiError {
    /// Gagal terhubung / respons tak terbaca.
    Network(String),
    /// Server menjawab status bukan 2xx; metadata dari JSON galat bila ada.
    Status {
        status: u16,
        code: Option<String>,
        detail: Option<String>,
        raw: Option<String>,
        format: Option<u32>,
        message: String,
    },
}

impl ApiError {
    pub fn from_status_body(status: u16, body: &str) -> Self {
        let p = parse_error_body(body);
        ApiError::Status {
            status,
            code: p.code,
            detail: p.detail,
            raw: p.raw,
            format: p.format,
            message: p.message,
        }
    }

    pub fn from_code(status: u16, code: &'static str) -> Self {
        ApiError::Status {
            status,
            code: Some(code.to_string()),
            detail: None,
            raw: None,
            format: None,
            message: String::new(),
        }
    }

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
                ..
            } => write!(f, "status {status} ({code}): {message}"),
            ApiError::Status {
                status,
                code: None,
                message,
                ..
            } => write!(f, "status {status}: {message}"),
        }
    }
}

/// Ambil `code`, `detail`, `raw`, `format`, dan `error` dari badan JSON galat server.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn parse_error_body(body: &str) -> ParsedError {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else {
        return ParsedError::default();
    };
    let opt_str = |key: &str| {
        v.get(key)
            .and_then(|val| val.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let format = v
        .get("format")
        .and_then(|val| val.as_u64())
        .and_then(|n| u32::try_from(n).ok());
    ParsedError {
        code: opt_str("code"),
        detail: opt_str("detail"),
        raw: opt_str("raw"),
        format,
        message: v
            .get("error")
            .and_then(|e| e.as_str())
            .map(str::to_owned)
            .unwrap_or_default(),
    }
}

/// Teks galat terlokalisasi untuk halaman HP.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn user_message(lang: Lang, e: &ApiError) -> String {
    match e {
        ApiError::Network(_) => lang.t(Str::ErrPhoneConnect).to_string(),
        ApiError::Status {
            status,
            code,
            detail,
            raw,
            format,
            message,
        } => {
            if let Some(c) = code.as_deref()
                && let Some(loc) = server_code_message(
                    lang,
                    c,
                    ErrorExtra {
                        detail: detail.as_deref(),
                        raw: raw.as_deref(),
                        format: *format,
                        message,
                    },
                )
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
            user_message(Lang::Id, &ApiError::from_code(404, "not_found")),
            "Lagu tidak ditemukan."
        );
        assert_eq!(
            user_message(
                Lang::En,
                &ApiError::Status {
                    status: 404,
                    code: None,
                    detail: None,
                    raw: None,
                    format: None,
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
                    detail: None,
                    raw: None,
                    format: None,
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
                    detail: None,
                    raw: None,
                    format: None,
                    message: String::new(),
                }
            ),
            "The laptop returned an error."
        );
    }

    #[test]
    fn badan_galat() {
        assert_eq!(
            parse_error_body(
                r#"{"error":"Audio pitch shift failed: ffmpeg not found","code":"pitch_shift_failed","detail":"no_ffmpeg"}"#
            ),
            ParsedError {
                code: Some("pitch_shift_failed".into()),
                detail: Some("no_ffmpeg".into()),
                raw: None,
                format: None,
                message: "Audio pitch shift failed: ffmpeg not found".into(),
            }
        );
        assert_eq!(
            parse_error_body(
                r#"{"error":"unsupported song.json format 2","code":"unsupported_format","format":2}"#
            ),
            ParsedError {
                code: Some("unsupported_format".into()),
                detail: None,
                raw: None,
                format: Some(2),
                message: "unsupported song.json format 2".into(),
            }
        );
        assert_eq!(parse_error_body("not json"), ParsedError::default());
        assert_eq!(parse_error_body(r#"{"x":1}"#), ParsedError::default());
    }
}
