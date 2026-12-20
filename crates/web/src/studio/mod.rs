//! KaliTune Studio (desktop): daftar lagu, buat lagu baru, ganti nama, hapus, dan tempel audio.
//! Logika murni (validasi, tebakan jenis audio, base64 QR, format teks) bebas dari `web-sys`
//! sehingga bisa diuji langsung di host lewat `cargo test`.

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub mod keys;

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub mod timeline;

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub mod playback;

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub mod tools;

#[cfg(target_arch = "wasm32")]
pub mod draw;

#[cfg(target_arch = "wasm32")]
pub mod editor;

use kalitune_core::{AudioKind, AudioTrack};

use crate::{
    errors::ApiError,
    i18n::{ErrorExtra, Fmt, Lang, Str, server_code_message},
};

/// Lebar layar minimum Studio (desktop/laptop).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub const STUDIO_MIN_WIDTH: f64 = 1024.0;

/// Batas ukuran file audio yang diunggah (50 MB, sama dengan server).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub const MAX_AUDIO_BYTES: u64 = 50 * 1024 * 1024;

/// Galat validasi form "Lagu baru".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub enum NewSongError {
    EmptyTitle,
    BpmNotNumber,
    BpmOutOfRange,
    InvalidKeys,
}

impl NewSongError {
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn str_key(self) -> Str {
        match self {
            NewSongError::EmptyTitle => Str::ErrTitleRequired,
            NewSongError::BpmNotNumber => Str::ErrBpmNotNumber,
            NewSongError::BpmOutOfRange => Str::ErrBpmRange,
            NewSongError::InvalidKeys => Str::ErrKeysInvalid,
        }
    }
}

/// Galat validasi file audio di sisi klien.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub enum AudioValidationError {
    TooLarge,
    Empty,
    UnsupportedFormat,
}

impl AudioValidationError {
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn str_key(self) -> Str {
        match self {
            AudioValidationError::TooLarge => Str::ErrAudioTooLarge,
            AudioValidationError::Empty => Str::ErrAudioEmpty,
            AudioValidationError::UnsupportedFormat => Str::ErrAudioFormat,
        }
    }
}

/// Apakah lebar jendela cukup untuk menampilkan antarmuka Studio.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn is_desktop_width(width: f64) -> bool {
    width.is_finite() && width >= STUDIO_MIN_WIDTH
}

/// Hasil validasi form "Lagu baru" sebelum dikirim ke server.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct PreparedNewSong {
    pub title: String,
    pub bpm: f64,
    pub keys: u8,
    pub tab: String,
    pub used_default_tab: bool,
}

/// Validasi input form "Lagu baru". Jika tab kosong, diisi `"1"` (satu not C4 di ketukan 0).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn prepare_new_song(
    title: &str,
    bpm_str: &str,
    keys: u8,
    tab: &str,
) -> Result<PreparedNewSong, NewSongError> {
    let title = title.trim();
    if title.is_empty() {
        return Err(NewSongError::EmptyTitle);
    }
    let bpm: f64 = bpm_str
        .trim()
        .parse()
        .map_err(|_| NewSongError::BpmNotNumber)?;
    if !bpm.is_finite() || !(20.0..=300.0).contains(&bpm) {
        return Err(NewSongError::BpmOutOfRange);
    }
    if keys != 10 && keys != 17 {
        return Err(NewSongError::InvalidKeys);
    }
    let trimmed_tab = tab.trim();
    let (tab, used_default_tab) = if trimmed_tab.is_empty() {
        ("1".to_string(), true)
    } else {
        (trimmed_tab.to_string(), false)
    };
    Ok(PreparedNewSong {
        title: title.to_string(),
        bpm,
        keys,
        tab,
        used_default_tab,
    })
}

/// Tentukan `Content-Type` yang diterima server dari ekstensi nama file atau MIME browser.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn audio_mime_for(filename: &str, reported_mime: &str) -> Option<&'static str> {
    if let Some((_, ext)) = filename.trim().rsplit_once('.') {
        match ext.to_ascii_lowercase().as_str() {
            "mp3" => return Some("audio/mpeg"),
            "m4a" => return Some("audio/mp4"),
            "wav" => return Some("audio/wav"),
            "ogg" => return Some("audio/ogg"),
            _ => {}
        }
    }
    let mime = reported_mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match mime.as_str() {
        "audio/mpeg" | "audio/mp3" => Some("audio/mpeg"),
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" => Some("audio/mp4"),
        "audio/wav" | "audio/x-wav" | "audio/wave" => Some("audio/wav"),
        "audio/ogg" => Some("audio/ogg"),
        _ => None,
    }
}

/// Konversi aman `Blob::size() -> f64` ke byte `u64` untuk validasi.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn safe_file_size(size: f64) -> u64 {
    if !size.is_finite() || size > MAX_AUDIO_BYTES as f64 {
        MAX_AUDIO_BYTES + 1
    } else if size <= 0.0 {
        0
    } else {
        size.ceil() as u64
    }
}

/// Validasi ukuran dan format file audio sebelum diunggah.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn validate_audio_file(
    filename: &str,
    reported_mime: &str,
    size_bytes: u64,
) -> Result<&'static str, AudioValidationError> {
    if size_bytes > MAX_AUDIO_BYTES {
        return Err(AudioValidationError::TooLarge);
    }
    if size_bytes == 0 {
        return Err(AudioValidationError::Empty);
    }
    audio_mime_for(filename, reported_mime).ok_or(AudioValidationError::UnsupportedFormat)
}

/// Tebak jenis iringan (`Asli` atau `Tanpa vokal`) dari nama file.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn guess_audio_kind(filename: &str) -> AudioKind {
    let stem = filename
        .trim()
        .rsplit_once('.')
        .map_or(filename.trim(), |(s, _)| s)
        .to_ascii_lowercase();
    let tokens: Vec<&str> = stem
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let single_hit = tokens.iter().any(|t| {
        matches!(
            *t,
            "backing"
                | "instrumental"
                | "inst"
                | "karaoke"
                | "novocal"
                | "novocals"
                | "accompaniment"
                | "playback"
                | "minusone"
        )
    });
    let pair_hit = tokens.windows(2).any(|w| {
        matches!(
            (w[0], w[1]),
            ("no", "vocal" | "vocals")
                | ("tanpa", "vokal")
                | ("minus", "one")
                | ("off", "vocal" | "vocals")
        )
    });
    if single_hit || pair_hit {
        AudioKind::Backing
    } else {
        AudioKind::Original
    }
}

/// Label antarmuka terlokalisasi untuk `AudioKind`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn audio_kind_label(lang: Lang, kind: AudioKind) -> &'static str {
    lang.audio_kind(kind)
}

/// Teks konfirmasi hapus lagu.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn delete_confirm_text(lang: Lang, title: &str) -> String {
    lang.fmt(Fmt::DeleteConfirm(title))
}

/// Format tempo BPM (tanpa desimal bila bilangan bulat).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn format_bpm(bpm: f64) -> String {
    if !bpm.is_finite() {
        return "—".to_string();
    }
    let rounded = bpm.round();
    if (bpm - rounded).abs() < 1e-6 {
        format!("{}", rounded as i64)
    } else {
        format!("{bpm:.1}")
    }
}

/// Format ukuran file untuk ditampilkan di dialog unggah.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if (bytes as f64) < MB {
        format!("{:.1} KB", bytes as f64 / KB)
    } else {
        format!("{:.1} MB", bytes as f64 / MB)
    }
}

/// Encode byte ke base64 standar (RFC 4648) tanpa bergantung pada `window.btoa`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Ubah string SVG menjadi URI `data:image/svg+xml;base64,...` untuk `<img src=...>`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn svg_data_uri(svg: &str) -> String {
    format!(
        "data:image/svg+xml;base64,{}",
        base64_encode(svg.as_bytes())
    )
}

/// Hasil penggabungan daftar trek audio server dengan `semitones` lokal yang tertunda.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct MergedAudio {
    pub tracks: Vec<AudioTrack>,
    pub new_track_needs_shift: bool,
}

/// Gabungkan daftar audio dari server (setelah unggah atau hapus) dengan `semitones` lokal.
///
/// - Untuk trek yang tidak baru diunggah dan nama filenya sama dengan lokal, pertahankan
///   `semitones` lokal agar transposisi yang belum disimpan tidak hilang.
/// - Untuk trek yang baru diunggah (`uploaded_kind`), mulai dari nilai server lalu bawa
///   selisih transposisi tertunda (`local - saved`) bila tak nol; setel `new_track_needs_shift`
///   agar editor menampilkan catatan bahwa nada trek baru belum digeser sampai disimpan.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn merge_server_audio(
    server_audio: &[AudioTrack],
    local_audio: &[AudioTrack],
    saved_semitones: &[(AudioKind, i8)],
    uploaded_kind: Option<AudioKind>,
) -> MergedAudio {
    let pending_delta: i32 = local_audio
        .iter()
        .find_map(|lt| {
            let saved = saved_semitones
                .iter()
                .find(|(k, _)| *k == lt.kind)
                .map_or(0, |(_, s)| *s);
            let diff = i32::from(lt.semitones) - i32::from(saved);
            (diff != 0).then_some(diff)
        })
        .unwrap_or(0);

    let mut new_track_needs_shift = false;
    let tracks = server_audio
        .iter()
        .map(|st| {
            if uploaded_kind == Some(st.kind) {
                if pending_delta != 0 {
                    new_track_needs_shift = true;
                    let carried = (i32::from(st.semitones) + pending_delta).clamp(-12, 12) as i8;
                    AudioTrack {
                        semitones: carried,
                        ..st.clone()
                    }
                } else {
                    st.clone()
                }
            } else if let Some(lt) = local_audio
                .iter()
                .find(|lt| lt.kind == st.kind && lt.file == st.file)
            {
                AudioTrack {
                    semitones: lt.semitones,
                    ..st.clone()
                }
            } else {
                st.clone()
            }
        })
        .collect();

    MergedAudio {
        tracks,
        new_track_needs_shift,
    }
}

/// Gabungkan daftar audio hasil simpan server dengan perubahan `semitones` lokal yang terjadi
/// selama permintaan `PUT` masih berlangsung. Untuk setiap trek:
/// `semitones = (saved.semitones + (local.semitones - sent.semitones)).clamp(-12, 12)`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn merge_saved_audio(
    saved_audio: &[AudioTrack],
    sent_audio: &[AudioTrack],
    local_audio: &[AudioTrack],
) -> Vec<AudioTrack> {
    saved_audio
        .iter()
        .map(|st| {
            let local_semi = local_audio
                .iter()
                .find(|lt| lt.kind == st.kind)
                .map(|lt| lt.semitones);
            let sent_semi = sent_audio
                .iter()
                .find(|t| t.kind == st.kind)
                .map(|t| t.semitones);
            let delta = match (local_semi, sent_semi) {
                (Some(l), Some(s)) => i32::from(l) - i32::from(s),
                _ => 0,
            };
            let semitones = (i32::from(st.semitones) + delta).clamp(-12, 12) as i8;
            AudioTrack {
                kind: st.kind,
                file: st.file.clone(),
                semitones,
            }
        })
        .collect()
}

/// Apakah galat API menandakan pergeseran nada audio gagal di server (HTTP 422 + code).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn is_pitch_shift_error(err: &ApiError) -> bool {
    matches!(
        err,
        ApiError::Status {
            status: 422,
            code: Some(c),
            ..
        } if c == "pitch_shift_failed"
    )
}

/// Pesan galat ramah pengguna di Studio; memetakan kode server ke bahasa aktif.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn studio_error_message(lang: Lang, e: &ApiError) -> String {
    match e {
        ApiError::Network(_) => lang.t(Str::ErrStudioConnect).to_string(),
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
                lang.fmt(Fmt::ServerErrorHttp(*status))
            } else {
                lang.fmt(Fmt::ServerErrorWithMsg(message))
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod ui {
    use kalitune_core::{AudioKind, Song};
    use leptos::{prelude::*, task::spawn_local};
    use leptos_router::{components::A, hooks::use_navigate};
    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{DragEvent, Event, EventTarget, File, HtmlInputElement, Node, SubmitEvent};

    use super::{
        AudioValidationError, NewSongError, delete_confirm_text, editor::StudioEditorBody,
        format_bpm, format_file_size, guess_audio_kind, is_desktop_width, prepare_new_song,
        safe_file_size, studio_error_message, svg_data_uri, validate_audio_file,
    };
    use crate::{
        api,
        errors::ApiError,
        fmt::bilah_label,
        i18n::{Fmt, Lang, LangPicker, Str, use_lang},
    };

    pub(super) struct WindowListener {
        target: EventTarget,
        name: &'static str,
        cb: Closure<dyn FnMut(Event)>,
    }

    impl WindowListener {
        pub(super) fn add(
            target: EventTarget,
            name: &'static str,
            f: impl FnMut(Event) + 'static,
        ) -> WindowListener {
            let cb = Closure::<dyn FnMut(Event)>::new(f);
            if let Err(e) =
                target.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref())
            {
                leptos::logging::error!("gagal pasang listener {name}: {e:?}");
            }
            WindowListener { target, name, cb }
        }
    }

    impl Drop for WindowListener {
        fn drop(&mut self) {
            let _ = self
                .target
                .remove_event_listener_with_callback(self.name, self.cb.as_ref().unchecked_ref());
        }
    }

    /// Cegah file yang dijatuhkan di luar area drop agar browser tidak membuka file dan meninggalkan Studio.
    pub(super) fn prevent_window_file_drop() -> Option<(WindowListener, WindowListener)> {
        let win = web_sys::window()?;
        let t1: EventTarget = win.clone().into();
        let t2: EventTarget = win.into();
        let over = WindowListener::add(t1, "dragover", |ev: Event| {
            ev.prevent_default();
        });
        let drop = WindowListener::add(t2, "drop", |ev: Event| {
            ev.prevent_default();
        });
        Some((over, drop))
    }

    fn current_window_width() -> Option<f64> {
        let win = web_sys::window()?;
        match win.inner_width() {
            Ok(v) => v.as_f64(),
            Err(e) => {
                leptos::logging::error!("gagal membaca lebar jendela: {e:?}");
                None
            }
        }
    }

    /// Pantau apakah lebar jendela saat ini >= 1024 px.
    fn use_is_desktop() -> RwSignal<bool> {
        let initial = current_window_width().is_none_or(is_desktop_width);
        let desktop = RwSignal::new(initial);
        if let Some(win) = web_sys::window() {
            let target: EventTarget = win.into();
            let listener = WindowListener::add(target, "resize", move |_| {
                if let Some(w) = current_window_width() {
                    desktop.set(is_desktop_width(w));
                }
            });
            let _keep = StoredValue::new_local(listener);
        }
        desktop
    }

    fn browser_origin() -> String {
        web_sys::window()
            .and_then(|w| w.location().origin().ok())
            .unwrap_or_default()
    }

    #[component]
    fn NarrowScreenNotice() -> impl IntoView {
        let lang = use_lang();
        view! {
            <header class="bar st-bar">
                <h1>"KaliTune Studio"</h1>
            </header>
            <main class="wrap state">
                <p>{move || lang.get().t(Str::StudioNarrowNotice)}</p>
                <A href="/" attr:class="btn">{move || lang.get().t(Str::OpenPracticePhone)}</A>
            </main>
        }
    }

    #[derive(Clone)]
    enum HomeBanner {
        SongDeleted(String),
        SongUpdated(String),
        SentToPhone(String),
        AudioAttached { kind: AudioKind, title: String },
        AudioValidation(AudioValidationError),
        NoAudioDropped,
        Api(ApiError),
    }

    impl HomeBanner {
        fn is_error(&self) -> bool {
            matches!(
                self,
                HomeBanner::AudioValidation(_) | HomeBanner::NoAudioDropped | HomeBanner::Api(_)
            )
        }

        fn text(&self, lang: Lang) -> String {
            match self {
                HomeBanner::SongDeleted(title) => lang.fmt(Fmt::SongDeleted(title)),
                HomeBanner::SongUpdated(title) => lang.fmt(Fmt::SongUpdated(title)),
                HomeBanner::SentToPhone(title) => lang.fmt(Fmt::SentToPhone(title)),
                HomeBanner::AudioAttached { kind, title } => {
                    lang.fmt(Fmt::AudioAttached { kind: *kind, title })
                }
                HomeBanner::AudioValidation(err) => lang.t(err.str_key()).to_string(),
                HomeBanner::NoAudioDropped => lang.t(Str::NoAudioDropped).to_string(),
                HomeBanner::Api(e) => studio_error_message(lang, e),
            }
        }
    }

    #[derive(Clone)]
    enum FormErr {
        NewSong(NewSongError),
        TitleRequired,
        Api(ApiError),
    }

    impl FormErr {
        fn text(&self, lang: Lang) -> String {
            match self {
                FormErr::NewSong(e) => lang.t(e.str_key()).to_string(),
                FormErr::TitleRequired => lang.t(Str::ErrTitleRequired).to_string(),
                FormErr::Api(e) => studio_error_message(lang, e),
            }
        }
    }

    #[derive(Clone)]
    struct DeleteTarget {
        id: String,
        title: String,
    }

    #[derive(Clone)]
    struct PendingUpload {
        song_id: String,
        song_title: String,
        file: File,
        suggested: AudioKind,
    }

    /// Halaman utama `/studio`: QR & alamat HP, daftar lagu, form lagu baru, dan tempel audio.
    #[component]
    pub fn StudioHome() -> impl IntoView {
        let is_desktop = use_is_desktop();

        view! {
            <Show
                when=move || is_desktop.get()
                fallback=|| view! { <NarrowScreenNotice/> }
            >
                <StudioHomeBody/>
            </Show>
        }
    }

    #[component]
    fn StudioHomeBody() -> impl IntoView {
        let lang = use_lang();
        let navigate = use_navigate();
        let _drop_guard = StoredValue::new_local(prevent_window_file_drop());
        let songs_tick = RwSignal::new(0u32);
        let songs = LocalResource::new(move || {
            songs_tick.get();
            api::list_songs()
        });
        let info = LocalResource::new(api::info);

        // Banner status global (berhasil / galat)
        let banner = RwSignal::new(Option::<HomeBanner>::None);

        // Form "Lagu baru"
        let new_title = RwSignal::new(String::new());
        let new_bpm = RwSignal::new("100".to_string());
        let new_keys = RwSignal::new(17u8);
        let new_tab = RwSignal::new(String::new());
        let creating = RwSignal::new(false);
        let create_err = RwSignal::new(Option::<FormErr>::None);

        // Dialog konfirmasi hapus
        let delete_target = RwSignal::new(Option::<DeleteTarget>::None);
        let deleting = RwSignal::new(false);
        let delete_err = RwSignal::new(Option::<ApiError>::None);

        // Dialog ganti nama
        let rename_song = RwSignal::new(Option::<Song>::None);
        let rename_title = RwSignal::new(String::new());
        let rename_artist = RwSignal::new(String::new());
        let rename_loading = RwSignal::new(false);
        let rename_saving = RwSignal::new(false);
        let rename_err = RwSignal::new(Option::<FormErr>::None);

        // Drag-and-drop & dialog tempel audio
        let drag_over = RwSignal::new(Option::<String>::None);
        let pending_upload = RwSignal::new_local(Option::<PendingUpload>::None);
        let uploading = RwSignal::new(false);
        let upload_err = RwSignal::new(Option::<ApiError>::None);

        let queue_audio_file = move |song_id: String, song_title: String, file: File| {
            let name = file.name();
            let mime = file.type_();
            let size = safe_file_size(file.size());
            match validate_audio_file(&name, &mime, size) {
                Ok(_) => {
                    let suggested = guess_audio_kind(&name);
                    upload_err.set(None);
                    banner.set(None);
                    pending_upload.set(Some(PendingUpload {
                        song_id,
                        song_title,
                        file,
                        suggested,
                    }));
                }
                Err(err) => {
                    banner.set(Some(HomeBanner::AudioValidation(err)));
                }
            }
        };

        let on_create_submit = move |ev: SubmitEvent| {
            ev.prevent_default();
            if creating.get_untracked() {
                return;
            }
            let prep = match prepare_new_song(
                &new_title.get_untracked(),
                &new_bpm.get_untracked(),
                new_keys.get_untracked(),
                &new_tab.get_untracked(),
            ) {
                Ok(p) => p,
                Err(err) => {
                    create_err.set(Some(FormErr::NewSong(err)));
                    return;
                }
            };
            create_err.set(None);
            creating.set(true);
            let nav = navigate.clone();
            spawn_local(async move {
                match api::create_song(&prep.title, &prep.tab, prep.bpm, prep.keys).await {
                    Ok(song) => {
                        creating.set(false);
                        let dest = if prep.used_default_tab {
                            format!("/studio/{}?kosong=1", song.id)
                        } else {
                            format!("/studio/{}", song.id)
                        };
                        nav(&dest, Default::default());
                    }
                    Err(e) => {
                        creating.set(false);
                        create_err.set(Some(FormErr::Api(e)));
                    }
                }
            });
        };

        let on_confirm_delete = move |_| {
            if deleting.get_untracked() {
                return;
            }
            let Some(target) = delete_target.get_untracked() else {
                return;
            };
            deleting.set(true);
            delete_err.set(None);
            spawn_local(async move {
                match api::delete_song(&target.id).await {
                    Ok(()) => {
                        deleting.set(false);
                        delete_target.set(None);
                        banner.set(Some(HomeBanner::SongDeleted(target.title)));
                        songs_tick.update(|n| *n += 1);
                    }
                    Err(e) => {
                        deleting.set(false);
                        delete_err.set(Some(e));
                    }
                }
            });
        };

        let on_start_rename = move |id: String| {
            if rename_loading.get_untracked() {
                return;
            }
            rename_loading.set(true);
            rename_err.set(None);
            banner.set(None);
            spawn_local(async move {
                match api::get_song(&id).await {
                    Ok(song) => {
                        rename_title.set(song.title.clone());
                        rename_artist.set(song.artist.clone());
                        rename_loading.set(false);
                        rename_song.set(Some(song));
                    }
                    Err(e) => {
                        rename_loading.set(false);
                        banner.set(Some(HomeBanner::Api(e)));
                    }
                }
            });
        };

        let on_rename_submit = move |ev: SubmitEvent| {
            ev.prevent_default();
            if rename_saving.get_untracked() {
                return;
            }
            let Some(mut song) = rename_song.get_untracked() else {
                return;
            };
            let trimmed_title = rename_title.get_untracked().trim().to_string();
            if trimmed_title.is_empty() {
                rename_err.set(Some(FormErr::TitleRequired));
                return;
            }
            song.title = trimmed_title;
            song.artist = rename_artist.get_untracked().trim().to_string();
            rename_saving.set(true);
            rename_err.set(None);
            spawn_local(async move {
                match api::put_song(&song).await {
                    Ok(saved) => {
                        rename_saving.set(false);
                        rename_song.set(None);
                        banner.set(Some(HomeBanner::SongUpdated(saved.title)));
                        songs_tick.update(|n| *n += 1);
                    }
                    Err(e) => {
                        rename_saving.set(false);
                        rename_err.set(Some(FormErr::Api(e)));
                    }
                }
            });
        };

        let start_upload = move |kind: AudioKind| {
            if uploading.get_untracked() {
                return;
            }
            let Some(pending) = pending_upload.get_untracked() else {
                return;
            };
            uploading.set(true);
            upload_err.set(None);
            spawn_local(async move {
                match api::upload_audio(&pending.song_id, kind, pending.file, None).await {
                    Ok(_) => {
                        uploading.set(false);
                        pending_upload.set(None);
                        banner.set(Some(HomeBanner::AudioAttached {
                            kind,
                            title: pending.song_title,
                        }));
                        songs_tick.update(|n| *n += 1);
                    }
                    Err(e) => {
                        uploading.set(false);
                        upload_err.set(Some(e));
                    }
                }
            });
        };

        view! {
            <header class="bar st-bar">
                <h1>"KaliTune Studio"</h1>
                <div class="st-bar-right">
                    <LangPicker/>
                    <A href="/" attr:class="btn small">{move || lang.get().t(Str::PhoneView)}</A>
                </div>
            </header>

            <main class="st-wrap">
                // Kartu alamat HP + QR
                <section class="st-card st-connect" aria-label=move || lang.get().t(Str::ConnectPhoneAria)>
                    <Suspense fallback=move || view! { <div class="st-muted">{move || lang.get().t(Str::LoadingPhoneAddress)}</div> }>
                        {move || {
                            info.get().map(|res| match res {
                                Ok(data) => {
                                    let qr_src = svg_data_uri(&data.qr_svg);
                                    let urls = if data.urls.is_empty() {
                                        let origin = browser_origin();
                                        if origin.is_empty() { Vec::new() } else { vec![origin] }
                                    } else {
                                        data.urls
                                    };
                                    view! {
                                        <div class="st-connect-inner">
                                            <img
                                                class="st-qr"
                                                src=qr_src
                                                alt=move || lang.get().t(Str::QrAlt)
                                            />
                                            <div class="st-connect-info">
                                                <div class="st-connect-title">{move || lang.get().t(Str::OpenOnPhoneTitle)}</div>
                                                <div class="st-urls">
                                                    {urls.into_iter().map(|u| view! {
                                                        <code class="st-url">{u}</code>
                                                    }).collect_view()}
                                                </div>
                                                <p class="st-hint">
                                                    {move || lang.get().t(Str::ConnectHint)}
                                                </p>
                                            </div>
                                        </div>
                                    }.into_any()
                                }
                                Err(e) => view! {
                                    <p class="st-error">{move || studio_error_message(lang.get(), &e)}</p>
                                }.into_any(),
                            })
                        }}
                    </Suspense>
                </section>

                // Banner status
                {move || banner.get().map(|b| {
                    let is_err = b.is_error();
                    view! {
                        <div
                            class=if is_err { "st-banner st-banner-err" } else { "st-banner st-banner-ok" }
                            role=if is_err { "alert" } else { "status" }
                        >
                            <span>{move || b.text(lang.get())}</span>
                            <button
                                type="button"
                                class="st-banner-close"
                                aria-label=move || lang.get().t(Str::DismissMessage)
                                on:click=move |_| banner.set(None)
                            >"×"</button>
                        </div>
                    }
                })}

                <div class="st-grid">
                    // Kolom kiri: Tabel lagu
                    <section class="st-card st-list-card">
                        <div class="st-card-head">
                            <h2>{move || lang.get().t(Str::SongListTitle)}</h2>
                            <span class="st-muted st-drop-tip">{move || lang.get().t(Str::DropTip)}</span>
                        </div>
                        <Suspense fallback=move || view! { <div class="state">{move || lang.get().t(Str::LoadingSongs)}</div> }>
                            {move || {
                                songs.get().map(|res| match res {
                                    Ok(list) if list.is_empty() => view! {
                                        <div class="state">
                                            <p>{move || lang.get().t(Str::StudioEmptySongs)}</p>
                                        </div>
                                    }.into_any(),
                                    Ok(list) => view! {
                                        <div class="st-table-wrap">
                                            <table class="st-table">
                                                <thead>
                                                    <tr>
                                                        <th>{move || lang.get().t(Str::ColTitle)}</th>
                                                        <th>{move || lang.get().t(Str::ColArtist)}</th>
                                                        <th>{move || lang.get().t(Str::ColBpm)}</th>
                                                        <th>{move || lang.get().t(Str::ColKeys)}</th>
                                                        <th>{move || lang.get().t(Str::ColBacking)}</th>
                                                        <th class="st-col-acts">{move || lang.get().t(Str::ColActions)}</th>
                                                    </tr>
                                                </thead>
                                                <tbody>
                                                    {list.into_iter().map(|s| {
                                                        let id_over = s.id.clone();
                                                        let id_over_cls = s.id.clone();
                                                        let id_leave = s.id.clone();
                                                        let id_drop = s.id.clone();
                                                        let title_drop = s.title.clone();
                                                        let id_pick = s.id.clone();
                                                        let title_pick = s.title.clone();
                                                        let id_play = s.id.clone();
                                                        let title_play = s.title.clone();
                                                        let id_rename = s.id.clone();
                                                        let id_del = s.id.clone();
                                                        let title_del = s.title.clone();
                                                        let edit_href = format!("/studio/{}", s.id);
                                                        let keys = s.keys;
                                                        let artist = if s.artist.trim().is_empty() {
                                                            "—".to_string()
                                                        } else {
                                                            s.artist.clone()
                                                        };

                                                        view! {
                                                            <tr
                                                                class="st-row"
                                                                class:drop-target=move || {
                                                                    drag_over.get().as_deref() == Some(id_over_cls.as_str())
                                                                }
                                                                on:dragover=move |ev: DragEvent| {
                                                                    ev.prevent_default();
                                                                    if drag_over.get_untracked().as_deref() != Some(id_over.as_str()) {
                                                                        drag_over.set(Some(id_over.clone()));
                                                                    }
                                                                }
                                                                on:dragleave=move |ev: DragEvent| {
                                                                    let still_inside = ev
                                                                        .current_target()
                                                                        .and_then(|t| t.dyn_into::<Node>().ok())
                                                                        .zip(
                                                                            ev.related_target()
                                                                                .and_then(|t| t.dyn_into::<Node>().ok()),
                                                                        )
                                                                        .is_some_and(|(cur, rel)| cur.contains(Some(&rel)));
                                                                    if !still_inside
                                                                        && drag_over.get_untracked().as_deref() == Some(id_leave.as_str())
                                                                    {
                                                                        drag_over.set(None);
                                                                    }
                                                                }
                                                                on:drop=move |ev: DragEvent| {
                                                                    ev.prevent_default();
                                                                    drag_over.set(None);
                                                                    let file = ev
                                                                        .data_transfer()
                                                                        .and_then(|dt| dt.files())
                                                                        .and_then(|fs| fs.get(0));
                                                                    match file {
                                                                        Some(f) => queue_audio_file(
                                                                            id_drop.clone(),
                                                                            title_drop.clone(),
                                                                            f,
                                                                        ),
                                                                        None => {
                                                                            leptos::logging::error!("drop tanpa file audio");
                                                                            banner.set(Some(HomeBanner::NoAudioDropped));
                                                                        }
                                                                    }
                                                                }
                                                            >
                                                                <td class="st-cell-title">{s.title}</td>
                                                                <td class="st-cell-artist">{artist}</td>
                                                                <td class="st-num">{format_bpm(s.bpm)}</td>
                                                                <td class="st-nowrap">{move || bilah_label(lang.get(), keys)}</td>
                                                                <td class="st-cell-audio">
                                                                    {if s.has_audio {
                                                                        view! {
                                                                            <span class="st-audio-badge" title=move || lang.get().t(Str::AudioBadgeTitle)>
                                                                                {move || lang.get().t(Str::AudioBadgeYes)}
                                                                            </span>
                                                                        }.into_any()
                                                                    } else {
                                                                        view! {
                                                                            <span class="st-muted">"—"</span>
                                                                        }.into_any()
                                                                    }}
                                                                    <label class="st-attach-label" title=move || lang.get().t(Str::AttachAudioTitle)>
                                                                        {move || lang.get().t(Str::AttachAudioLabel)}
                                                                        <input
                                                                            type="file"
                                                                            class="st-file-input"
                                                                            accept=".mp3,.m4a,.ogg,.wav,audio/mpeg,audio/mp4,audio/ogg,audio/wav"
                                                                            on:change=move |ev: Event| {
                                                                                let Some(input) = ev
                                                                                    .target()
                                                                                    .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
                                                                                else {
                                                                                    leptos::logging::error!("target input file tidak valid");
                                                                                    return;
                                                                                };
                                                                                let file = input.files().and_then(|fs| fs.get(0));
                                                                                input.set_value("");
                                                                                if let Some(f) = file {
                                                                                    queue_audio_file(
                                                                                        id_pick.clone(),
                                                                                        title_pick.clone(),
                                                                                        f,
                                                                                    );
                                                                                }
                                                                            }
                                                                        />
                                                                    </label>
                                                                </td>
                                                                <td class="st-acts">
                                                                    <A href=edit_href attr:class="btn small st-btn-primary">
                                                                        {move || lang.get().t(Str::Edit)}
                                                                    </A>
                                                                    <button
                                                                        type="button"
                                                                        class="btn small"
                                                                        on:click=move |_| {
                                                                            let id = id_play.clone();
                                                                            let title = title_play.clone();
                                                                            spawn_local(async move {
                                                                                match api::play_on_phone(&id).await {
                                                                                    Ok(()) => banner.set(Some(HomeBanner::SentToPhone(title))),
                                                                                    Err(e) => banner.set(Some(HomeBanner::Api(e))),
                                                                                }
                                                                            });
                                                                        }
                                                                    >{move || lang.get().t(Str::TryOnPhone)}</button>
                                                                    <button
                                                                        type="button"
                                                                        class="btn small"
                                                                        on:click=move |_| on_start_rename(id_rename.clone())
                                                                    >{move || lang.get().t(Str::Rename)}</button>
                                                                    <button
                                                                        type="button"
                                                                        class="btn small st-btn-danger"
                                                                        on:click=move |_| {
                                                                            delete_err.set(None);
                                                                            delete_target.set(Some(DeleteTarget {
                                                                                id: id_del.clone(),
                                                                                title: title_del.clone(),
                                                                            }));
                                                                        }
                                                                    >{move || lang.get().t(Str::Delete)}</button>
                                                                </td>
                                                            </tr>
                                                        }
                                                    }).collect_view()}
                                                </tbody>
                                            </table>
                                        </div>
                                    }.into_any(),
                                    Err(e) => view! {
                                        <div class="state">
                                            <p class="st-error">{move || studio_error_message(lang.get(), &e)}</p>
                                            <button
                                                type="button"
                                                class="btn small"
                                                on:click=move |_| songs_tick.update(|n| *n += 1)
                                            >{move || lang.get().t(Str::TryAgain)}</button>
                                        </div>
                                    }.into_any(),
                                })
                            }}
                        </Suspense>
                    </section>

                    // Kolom kanan: Form "Lagu baru"
                    <section class="st-card st-form-card">
                        <h2>{move || lang.get().t(Str::NewSong)}</h2>
                        <form class="st-form" on:submit=on_create_submit>
                            <label class="st-field">
                                <span>{move || lang.get().t(Str::ColTitle)}</span>
                                <input
                                    type="text"
                                    required=true
                                    placeholder=move || lang.get().t(Str::TitlePlaceholder)
                                    prop:value=move || new_title.get()
                                    on:input=move |ev| new_title.set(event_target_value(&ev))
                                />
                            </label>

                            <div class="st-form-row">
                                <label class="st-field">
                                    <span>{move || lang.get().t(Str::TempoBpm)}</span>
                                    <input
                                        type="number"
                                        min="20"
                                        max="300"
                                        step="any"
                                        prop:value=move || new_bpm.get()
                                        on:input=move |ev| new_bpm.set(event_target_value(&ev))
                                    />
                                </label>

                                <label class="st-field">
                                    <span>{move || lang.get().t(Str::ColKeys)}</span>
                                    <select
                                        prop:value=move || new_keys.get().to_string()
                                        on:change=move |ev| {
                                            if let Ok(k) = event_target_value(&ev).parse::<u8>() {
                                                new_keys.set(k);
                                            }
                                        }
                                    >
                                        <option value="17">{move || lang.get().fmt(Fmt::Keys(17))}</option>
                                        <option value="10">{move || lang.get().fmt(Fmt::Keys(10))}</option>
                                    </select>
                                </label>
                            </div>

                            <label class="st-field">
                                <span>{move || lang.get().t(Str::NumberTabOptional)}</span>
                                <textarea
                                    rows="5"
                                    placeholder=move || lang.get().t(Str::TabPlaceholder)
                                    prop:value=move || new_tab.get()
                                    on:input=move |ev| new_tab.set(event_target_value(&ev))
                                />
                            </label>

                            {move || new_tab.get().trim().is_empty().then(|| view! {
                                <p class="st-hint st-empty-tab-note">{move || lang.get().t(Str::EmptyTabNote)}</p>
                            })}

                            <button
                                type="submit"
                                class="btn st-btn-primary st-submit"
                                prop:disabled=move || creating.get()
                            >
                                {move || lang.get().t(if creating.get() { Str::Creating } else { Str::CreateSong })}
                            </button>

                            {move || create_err.get().map(|err| view! {
                                <p class="st-error" role="alert">{move || err.text(lang.get())}</p>
                            })}
                        </form>
                    </section>
                </div>
            </main>

            // Dialog konfirmasi hapus lagu
            {move || delete_target.get().map(|target| {
                let title = target.title.clone();
                view! {
                    <div class="st-modal-backdrop" role="dialog" aria-modal="true">
                        <div class="st-modal">
                            <h3>{move || lang.get().t(Str::ConfirmDeleteTitle)}</h3>
                            <p>{move || delete_confirm_text(lang.get(), &title)}</p>
                            {move || delete_err.get().map(|e| view! {
                                <p class="st-error" role="alert">{move || studio_error_message(lang.get(), &e)}</p>
                            })}
                            <div class="st-modal-acts">
                                <button
                                    type="button"
                                    class="btn small"
                                    prop:disabled=move || deleting.get()
                                    on:click=move |_| {
                                        delete_target.set(None);
                                        delete_err.set(None);
                                    }
                                >{move || lang.get().t(Str::Cancel)}</button>
                                <button
                                    type="button"
                                    class="btn small st-btn-danger"
                                    prop:disabled=move || deleting.get()
                                    on:click=on_confirm_delete
                                >
                                    {move || lang.get().t(if deleting.get() { Str::Deleting } else { Str::Delete })}
                                </button>
                            </div>
                        </div>
                    </div>
                }
            })}

            // Dialog ganti nama / artis
            {move || rename_song.get().map(|_| {
                view! {
                    <div class="st-modal-backdrop" role="dialog" aria-modal="true">
                        <div class="st-modal">
                            <h3>{move || lang.get().t(Str::RenameSongTitle)}</h3>
                            <form class="st-form" on:submit=on_rename_submit>
                                <label class="st-field">
                                    <span>{move || lang.get().t(Str::ColTitle)}</span>
                                    <input
                                        type="text"
                                        required=true
                                        prop:value=move || rename_title.get()
                                        on:input=move |ev| rename_title.set(event_target_value(&ev))
                                    />
                                </label>
                                <label class="st-field">
                                    <span>{move || lang.get().t(Str::ArtistOptional)}</span>
                                    <input
                                        type="text"
                                        prop:value=move || rename_artist.get()
                                        on:input=move |ev| rename_artist.set(event_target_value(&ev))
                                    />
                                </label>
                                {move || rename_err.get().map(|err| view! {
                                    <p class="st-error" role="alert">{move || err.text(lang.get())}</p>
                                })}
                                <div class="st-modal-acts">
                                    <button
                                        type="button"
                                        class="btn small"
                                        prop:disabled=move || rename_saving.get()
                                        on:click=move |_| {
                                            rename_song.set(None);
                                            rename_err.set(None);
                                        }
                                    >{move || lang.get().t(Str::Cancel)}</button>
                                    <button
                                        type="submit"
                                        class="btn small st-btn-primary"
                                        prop:disabled=move || rename_saving.get()
                                    >
                                        {move || lang.get().t(if rename_saving.get() { Str::Saving } else { Str::Save })}
                                    </button>
                                </div>
                            </form>
                        </div>
                    </div>
                }
            })}

            // Dialog tempel audio ("Pasang sebagai: Asli / Tanpa vokal")
            {move || pending_upload.get().map(|pending| {
                let file_name = pending.file.name();
                let size_text = format_file_size(safe_file_size(pending.file.size()));
                let song_title = pending.song_title.clone();
                let suggested = pending.suggested;
                view! {
                    <div class="st-modal-backdrop" role="dialog" aria-modal="true">
                        <div class="st-modal">
                            <h3>{move || lang.get().t(Str::AttachAsTitle)}</h3>
                            <p class="st-modal-meta">
                                <strong>{song_title}</strong>
                                <br/>
                                <span class="st-muted">{format!("{file_name} ({size_text})")}</span>
                            </p>
                            {move || uploading.get().then(|| view! {
                                <p class="st-uploading" role="status">{move || lang.get().t(Str::Uploading)}</p>
                            })}
                            {move || upload_err.get().map(|e| view! {
                                <p class="st-error" role="alert">{move || studio_error_message(lang.get(), &e)}</p>
                            })}
                            <div class="st-modal-acts">
                                <button
                                    type="button"
                                    class=if suggested == AudioKind::Original {
                                        "btn small st-btn-primary"
                                    } else {
                                        "btn small"
                                    }
                                    prop:disabled=move || uploading.get()
                                    on:click=move |_| start_upload(AudioKind::Original)
                                >{move || lang.get().t(Str::Original)}</button>
                                <button
                                    type="button"
                                    class=if suggested == AudioKind::Backing {
                                        "btn small st-btn-primary"
                                    } else {
                                        "btn small"
                                    }
                                    prop:disabled=move || uploading.get()
                                    on:click=move |_| start_upload(AudioKind::Backing)
                                >{move || lang.get().t(Str::Instrumental)}</button>
                                <button
                                    type="button"
                                    class="btn small"
                                    prop:disabled=move || uploading.get()
                                    on:click=move |_| {
                                        pending_upload.set(None);
                                        upload_err.set(None);
                                    }
                                >{move || lang.get().t(Str::Cancel)}</button>
                            </div>
                        </div>
                    </div>
                }
            })}
        }
    }

    /// Halaman editor `/studio/:id`.
    #[component]
    pub fn StudioEditor() -> impl IntoView {
        let is_desktop = use_is_desktop();

        view! {
            <Show
                when=move || is_desktop.get()
                fallback=|| view! { <NarrowScreenNotice/> }
            >
                <StudioEditorBody/>
            </Show>
        }
    }
}

#[cfg(target_arch = "wasm32")]
use ui::{WindowListener, prevent_window_file_drop};

#[cfg(target_arch = "wasm32")]
pub use ui::{StudioEditor, StudioHome};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_width_threshold() {
        assert!(!is_desktop_width(375.0));
        assert!(!is_desktop_width(1023.9));
        assert!(is_desktop_width(1024.0));
        assert!(is_desktop_width(1280.0));
        assert!(!is_desktop_width(f64::NAN));
    }

    #[test]
    fn prepare_new_song_validates_and_defaults_empty_tab() {
        let empty = prepare_new_song("  Twinkle  ", "100", 17, "   ").unwrap();
        assert_eq!(empty.title, "Twinkle");
        assert_eq!(empty.bpm, 100.0);
        assert_eq!(empty.keys, 17);
        assert_eq!(empty.tab, "1");
        assert!(empty.used_default_tab);

        let with_tab = prepare_new_song("Lagu", "92.5", 10, " 1 1 5 5 ").unwrap();
        assert_eq!(with_tab.tab, "1 1 5 5");
        assert!(!with_tab.used_default_tab);
        assert_eq!(with_tab.bpm, 92.5);
        assert_eq!(with_tab.keys, 10);

        assert!(prepare_new_song("   ", "100", 17, "1").is_err());
        assert!(prepare_new_song("A", "19", 17, "1").is_err());
        assert!(prepare_new_song("A", "301", 17, "1").is_err());
        assert!(prepare_new_song("A", "abc", 17, "1").is_err());
        assert!(prepare_new_song("A", "100", 12, "1").is_err());
    }

    #[test]
    fn audio_mime_and_validation() {
        assert_eq!(audio_mime_for("song.MP3", ""), Some("audio/mpeg"));
        assert_eq!(
            audio_mime_for("track.m4a", "audio/x-m4a"),
            Some("audio/mp4")
        );
        assert_eq!(audio_mime_for("clip.wav", ""), Some("audio/wav"));
        assert_eq!(audio_mime_for("clip.ogg", ""), Some("audio/ogg"));
        assert_eq!(audio_mime_for("noext", "audio/x-wav"), Some("audio/wav"));
        assert_eq!(
            audio_mime_for("noext", "audio/mpeg; charset=utf-8"),
            Some("audio/mpeg")
        );
        assert_eq!(audio_mime_for("notes.txt", "text/plain"), None);

        assert_eq!(validate_audio_file("a.wav", "", 1024), Ok("audio/wav"));
        assert_eq!(
            validate_audio_file("a.mp3", "", MAX_AUDIO_BYTES),
            Ok("audio/mpeg")
        );
        assert_eq!(
            validate_audio_file("a.mp3", "", MAX_AUDIO_BYTES + 1),
            Err(AudioValidationError::TooLarge)
        );
        assert_eq!(
            validate_audio_file("a.mp3", "", 0),
            Err(AudioValidationError::Empty)
        );
        assert_eq!(
            validate_audio_file("doc.pdf", "application/pdf", 100),
            Err(AudioValidationError::UnsupportedFormat)
        );
    }

    #[test]
    fn safe_size_handles_extremes() {
        assert_eq!(safe_file_size(-5.0), 0);
        assert_eq!(safe_file_size(0.0), 0);
        assert_eq!(safe_file_size(1234.0), 1234);
        assert_eq!(safe_file_size(MAX_AUDIO_BYTES as f64), MAX_AUDIO_BYTES);
        assert!(safe_file_size((MAX_AUDIO_BYTES + 1) as f64) > MAX_AUDIO_BYTES);
        assert!(safe_file_size(f64::INFINITY) > MAX_AUDIO_BYTES);
    }

    #[test]
    fn guess_kind_from_filename() {
        assert_eq!(
            guess_audio_kind("Kahitna - Cantik.mp3"),
            AudioKind::Original
        );
        assert_eq!(
            guess_audio_kind("Kahitna - Cantik (Instrumental).mp3"),
            AudioKind::Backing
        );
        assert_eq!(guess_audio_kind("song_backing.wav"), AudioKind::Backing);
        assert_eq!(guess_audio_kind("lagu tanpa vokal.m4a"), AudioKind::Backing);
        assert_eq!(guess_audio_kind("track-no-vocals.ogg"), AudioKind::Backing);
        assert_eq!(guess_audio_kind("my_karaoke_mix.mp3"), AudioKind::Backing);
        // "inst" inside another word should NOT trigger Backing
        assert_eq!(guess_audio_kind("Destination.mp3"), AudioKind::Original);
    }

    #[test]
    fn base64_and_svg_uri() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"<svg/>"), "PHN2Zy8+");
        assert_eq!(svg_data_uri("<svg/>"), "data:image/svg+xml;base64,PHN2Zy8+");
    }

    #[test]
    fn formatting_and_messages() {
        assert_eq!(format_bpm(100.0), "100");
        assert_eq!(format_bpm(96.5), "96.5");
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(2048), "2.0 KB");
        assert_eq!(format_file_size(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(
            delete_confirm_text(Lang::Id, "Twinkle"),
            "Hapus lagu \"Twinkle\"? Ini tidak bisa dibatalkan."
        );
        assert_eq!(
            delete_confirm_text(Lang::En, "Twinkle"),
            "Delete \"Twinkle\"? This cannot be undone."
        );
        assert_eq!(
            studio_error_message(Lang::Id, &ApiError::from_code(409, "conflict")),
            "Lagu sudah diubah di tempat lain. Muat ulang dulu."
        );
        assert_eq!(
            studio_error_message(Lang::En, &ApiError::from_code(409, "conflict")),
            "This song was changed elsewhere. Reload first."
        );
        assert_eq!(
            studio_error_message(
                Lang::Id,
                &ApiError::Status {
                    status: 404,
                    code: None,
                    detail: None,
                    raw: None,
                    format: None,
                    message: String::new(),
                }
            ),
            "Lagu tidak ditemukan."
        );
        assert_eq!(
            studio_error_message(
                Lang::En,
                &ApiError::Status {
                    status: 500,
                    code: Some("future_code".into()),
                    detail: None,
                    raw: None,
                    format: None,
                    message: "disk full".into(),
                }
            ),
            "Server error: disk full"
        );
    }

    fn mk_track(kind: AudioKind, file: &str, semitones: i8) -> AudioTrack {
        AudioTrack {
            kind,
            file: file.into(),
            semitones,
        }
    }

    #[test]
    fn merge_server_audio_keeps_pending_transpose_on_delete() {
        let local = [
            mk_track(AudioKind::Original, "original.wav", 2),
            mk_track(AudioKind::Backing, "backing.wav", 2),
        ];
        let saved_semi = [(AudioKind::Original, 0), (AudioKind::Backing, 0)];
        let server_after_delete = [mk_track(AudioKind::Original, "original.wav", 0)];

        let merged = merge_server_audio(&server_after_delete, &local, &saved_semi, None);
        assert!(!merged.new_track_needs_shift);
        assert_eq!(
            merged.tracks,
            vec![mk_track(AudioKind::Original, "original.wav", 2)]
        );
    }

    #[test]
    fn merge_server_audio_carries_pending_transpose_to_uploaded_track() {
        let local = [mk_track(AudioKind::Original, "original.wav", 2)];
        let saved_semi = [(AudioKind::Original, 0)];
        let server_after_upload = [
            mk_track(AudioKind::Original, "original.wav", 0),
            mk_track(AudioKind::Backing, "backing.mp3", 0),
        ];

        let merged = merge_server_audio(
            &server_after_upload,
            &local,
            &saved_semi,
            Some(AudioKind::Backing),
        );
        assert!(merged.new_track_needs_shift);
        assert_eq!(
            merged.tracks,
            vec![
                mk_track(AudioKind::Original, "original.wav", 2),
                mk_track(AudioKind::Backing, "backing.mp3", 2),
            ]
        );

        // Penggantian file pada trek yang sama juga membawa transposisi tertunda
        let server_after_replace = [mk_track(AudioKind::Original, "original.wav", 0)];
        let replaced = merge_server_audio(
            &server_after_replace,
            &local,
            &saved_semi,
            Some(AudioKind::Original),
        );
        assert!(replaced.new_track_needs_shift);
        assert_eq!(
            replaced.tracks,
            vec![mk_track(AudioKind::Original, "original.wav", 2)]
        );
    }

    #[test]
    fn merge_server_audio_clean_upload_no_shift_notice() {
        let local = [mk_track(AudioKind::Original, "original.wav", 2)];
        let saved_semi = [(AudioKind::Original, 2)];
        let server_after_upload = [
            mk_track(AudioKind::Original, "original.wav", 2),
            mk_track(AudioKind::Backing, "backing.wav", 0),
        ];

        let merged = merge_server_audio(
            &server_after_upload,
            &local,
            &saved_semi,
            Some(AudioKind::Backing),
        );
        assert!(!merged.new_track_needs_shift);
        assert_eq!(
            merged.tracks,
            vec![
                mk_track(AudioKind::Original, "original.wav", 2),
                mk_track(AudioKind::Backing, "backing.wav", 0),
            ]
        );
    }

    #[test]
    fn merge_saved_audio_preserves_in_flight_delta_and_clamps() {
        let saved = [
            mk_track(AudioKind::Backing, "backing.a1b2c3d4.wav", 2),
            mk_track(AudioKind::Original, "original.11223344.mp3", 11),
        ];
        let sent = [
            mk_track(AudioKind::Backing, "backing.a1b2c3d4.wav", 2),
            mk_track(AudioKind::Original, "original.11223344.mp3", 11),
        ];
        // Selama PUT berjalan, pengguna sempat melakukan +3 pada kedua trek.
        let local = [
            mk_track(AudioKind::Backing, "backing.a1b2c3d4.wav", 5),
            mk_track(AudioKind::Original, "original.11223344.mp3", 12),
        ];
        assert_eq!(
            merge_saved_audio(&saved, &sent, &local),
            vec![
                mk_track(AudioKind::Backing, "backing.a1b2c3d4.wav", 5),
                mk_track(AudioKind::Original, "original.11223344.mp3", 12),
            ]
        );

        // Delta negatif menjepit ke -12 dan tidak kehilangan selisih lokal.
        let saved_neg = [mk_track(AudioKind::Backing, "backing.wav", -10)];
        let sent_neg = [mk_track(AudioKind::Backing, "backing.wav", -5)];
        let local_neg = [mk_track(AudioKind::Backing, "backing.wav", -9)];
        assert_eq!(
            merge_saved_audio(&saved_neg, &sent_neg, &local_neg),
            vec![mk_track(AudioKind::Backing, "backing.wav", -12)]
        );
    }

    #[test]
    fn is_pitch_shift_error_matches_only_422_pitch_code() {
        assert!(is_pitch_shift_error(&ApiError::Status {
            status: 422,
            code: Some("pitch_shift_failed".into()),
            detail: Some("no_ffmpeg".into()),
            raw: None,
            format: None,
            message: "Audio pitch shift failed: ffmpeg not found".into(),
        }));
        assert!(!is_pitch_shift_error(&ApiError::from_code(
            422,
            "bad_semitones"
        )));
        assert!(!is_pitch_shift_error(&ApiError::from_code(
            500,
            "pitch_shift_failed"
        )));
        assert!(!is_pitch_shift_error(&ApiError::Network("offline".into())));
    }
}
