//! Perpustakaan lagu di disk: satu folder per lagu berisi `song.json` dan audio.

use std::collections::hash_map::DefaultHasher;
use std::fmt;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use kalitune_core::presets::presets;
use kalitune_core::tab::parse_tab;
use kalitune_core::{AudioKind, AudioTrack, Song, SongError, SongSummary};

const SONG_FILE: &str = "song.json";
const AUDIO_EXTS: [&str; 4] = ["mp3", "m4a", "wav", "ogg"];
static AUDIO_UPLOAD_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibError {
    BadId,
    NotFound,
    Conflict,
    EmptyTitle,
    EmptyTab,
    BadSemitones,
    BadAudioExt,
    BadAudioFile,
    UnsupportedFormat(u32),
    InvalidBpm,
    InvalidKeys,
    InvalidOffset,
    InvalidNotes,
    InvalidSections,
    InvalidJson(String),
    Invalid(String),
    Io(String),
}

impl LibError {
    pub fn code(&self) -> &'static str {
        match self {
            LibError::BadId => "bad_id",
            LibError::NotFound => "not_found",
            LibError::Conflict => "conflict",
            LibError::EmptyTitle => "empty_title",
            LibError::EmptyTab => "empty_tab",
            LibError::BadSemitones => "bad_semitones",
            LibError::BadAudioExt => "bad_audio_ext",
            LibError::BadAudioFile => "bad_audio_file",
            LibError::UnsupportedFormat(_) => "unsupported_format",
            LibError::InvalidBpm => "invalid_bpm",
            LibError::InvalidKeys => "invalid_keys",
            LibError::InvalidOffset => "invalid_offset",
            LibError::InvalidNotes => "invalid_notes",
            LibError::InvalidSections => "invalid_sections",
            LibError::InvalidJson(_) => "invalid_json",
            LibError::Invalid(_) => "invalid",
            LibError::Io(_) => "io",
        }
    }
}

impl fmt::Display for LibError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LibError::BadId => write!(f, "invalid song ID"),
            LibError::NotFound => write!(f, "not found"),
            LibError::Conflict => {
                write!(f, "Song was modified elsewhere. Reload first.")
            }
            LibError::EmptyTitle => write!(f, "title cannot be empty"),
            LibError::EmptyTab => write!(f, "tab contains no playable notes"),
            LibError::BadSemitones => write!(f, "semitones must be -12..12"),
            LibError::BadAudioExt => write!(f, "unsupported audio extension"),
            LibError::BadAudioFile => write!(f, "invalid audio file name"),
            LibError::UnsupportedFormat(v) => write!(f, "unsupported song.json format {v}"),
            LibError::InvalidBpm => write!(f, "bpm must be 20-300"),
            LibError::InvalidKeys => write!(f, "keys must be 10 or 17"),
            LibError::InvalidOffset => write!(f, "offset_sec must be finite"),
            LibError::InvalidNotes => write!(f, "note beat and duration must be valid"),
            LibError::InvalidSections => write!(f, "section beat must be finite and >= 0"),
            LibError::InvalidJson(e) => write!(f, "invalid JSON: {e}"),
            LibError::Invalid(why) => write!(f, "{why}"),
            LibError::Io(e) => write!(f, "disk error: {e}"),
        }
    }
}

impl From<SongError> for LibError {
    fn from(e: SongError) -> Self {
        match e {
            SongError::Json(msg) => LibError::InvalidJson(msg),
            SongError::UnsupportedFormat(v) => LibError::UnsupportedFormat(v),
            SongError::BpmOutOfRange => LibError::InvalidBpm,
            SongError::UnsupportedKeys => LibError::InvalidKeys,
        }
    }
}

impl std::error::Error for LibError {}

impl From<io::Error> for LibError {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::NotFound {
            LibError::NotFound
        } else {
            LibError::Io(e.to_string())
        }
    }
}

/// `[a-z0-9-]{1,64}`.
pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Huruf kecil ASCII; rangkaian non-alfanumerik jadi satu `-`; maks 64; kosong -> `lagu`.
pub fn slug(title: &str) -> String {
    slug_max(title, 64)
}

fn slug_max(title: &str, max: usize) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(c.to_ascii_lowercase());
        } else {
            pending_dash = true;
        }
    }
    out.truncate(max);
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "lagu".into()
    } else if is_reserved_name(out) {
        format!("{out}-lagu")
    } else {
        out.into()
    }
}

/// Nama perangkat yang dicadangkan Windows (tidak boleh jadi nama folder).
fn is_reserved_name(s: &str) -> bool {
    matches!(s, "con" | "prn" | "aux" | "nul")
        || ["com", "lpt"].iter().any(|p| {
            s.strip_prefix(p)
                .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
        })
}

fn kind_name(kind: AudioKind) -> &'static str {
    match kind {
        AudioKind::Original => "original",
        AudioKind::Backing => "backing",
    }
}

/// Nama file audio yang sah: `<kind>.<ext>` (Tahap 1) atau `<kind>.<8-hex>.<ext>`.
fn valid_audio_file(kind: AudioKind, file: &str) -> bool {
    let Some(rest) = file
        .strip_prefix(kind_name(kind))
        .and_then(|r| r.strip_prefix('.'))
    else {
        return false;
    };
    if AUDIO_EXTS.contains(&rest) {
        return true;
    }
    let Some((id, ext)) = rest.split_once('.') else {
        return false;
    };
    id.len() == 8
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && AUDIO_EXTS.contains(&ext)
}

/// Buat nama file audio unik per unggahan (`<kind>.<8-hex>.<ext>`) berdasarkan isi byte + waktu/urutan.
fn audio_file_name(kind: AudioKind, ext: &str, bytes: &[u8], existing: &[String]) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    for attempt in 0u64.. {
        let seq = AUDIO_UPLOAD_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut h = DefaultHasher::new();
        bytes.hash(&mut h);
        bytes.len().hash(&mut h);
        nanos.hash(&mut h);
        seq.hash(&mut h);
        attempt.hash(&mut h);
        let tag = (h.finish() as u32) ^ ((h.finish() >> 32) as u32);
        let name = format!("{}.{tag:08x}.{ext}", kind_name(kind));
        if !existing.iter().any(|e| e == &name) {
            return name;
        }
    }
    unreachable!()
}

fn validate(song: &Song) -> Result<(), LibError> {
    if !valid_id(&song.id) {
        return Err(LibError::BadId);
    }
    if song.format != kalitune_core::FORMAT {
        return Err(LibError::UnsupportedFormat(song.format));
    }
    if !(song.bpm >= 20.0 && song.bpm <= 300.0) {
        return Err(LibError::InvalidBpm);
    }
    if song.keys != 10 && song.keys != 17 {
        return Err(LibError::InvalidKeys);
    }
    if !song.offset_sec.is_finite() {
        return Err(LibError::InvalidOffset);
    }
    for n in &song.notes {
        if !n.beat.is_finite() || n.beat < 0.0 || !n.dur.is_finite() || n.dur <= 0.0 {
            return Err(LibError::InvalidNotes);
        }
    }
    for s in &song.sections {
        if !s.beat.is_finite() || s.beat < 0.0 {
            return Err(LibError::InvalidSections);
        }
    }
    for t in &song.audio {
        if !valid_audio_file(t.kind, &t.file) {
            return Err(LibError::BadAudioFile);
        }
        if !(-12..=12).contains(&t.semitones) {
            return Err(LibError::BadSemitones);
        }
    }
    Ok(())
}

/// Tugas render pergeseran nada yang dijalankan di luar kunci perpustakaan.
#[derive(Debug, Clone)]
pub struct RenderJob {
    pub kind: AudioKind,
    pub src: PathBuf,
    pub dst: PathBuf,
    pub semitones: i8,
}

/// Hasil persiapan `PUT /api/songs/{id}` sebelum render ffmpeg dan penulisan final.
#[derive(Debug, Clone)]
pub struct PreparedPut {
    pub song: Song,
    pub expected_rev: u64,
    pub renders: Vec<RenderJob>,
}

fn delete_caches(dir: &Path, kind: AudioKind, keep: Option<&str>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if crate::pitch::is_shifted_cache(kind, name_str) && keep != Some(name_str) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub struct Library {
    root: PathBuf,
    ffmpeg: PathBuf,
    write_lock: Mutex<()>,
}

impl Library {
    /// Membuat folder jika perlu. Jika belum ada subfolder sama sekali, isi dengan presets.
    pub fn open(root: PathBuf) -> io::Result<Library> {
        fs::create_dir_all(&root)?;
        let lib = Library {
            root,
            ffmpeg: PathBuf::from("ffmpeg"),
            write_lock: Mutex::new(()),
        };
        let mut has_dirs = false;
        for entry in fs::read_dir(&lib.root)? {
            if entry?.file_type()?.is_dir() {
                has_dirs = true;
                break;
            }
        }
        if !has_dirs {
            for song in presets() {
                fs::create_dir_all(lib.root.join(&song.id))?;
                lib.put(&song).map_err(io::Error::other)?;
            }
        }
        Ok(lib)
    }

    /// Suntikkan path binary `ffmpeg` (bawaan: `"ffmpeg"` di PATH).
    pub fn with_ffmpeg(mut self, ffmpeg: impl Into<PathBuf>) -> Self {
        self.ffmpeg = ffmpeg.into();
        self
    }

    pub fn ffmpeg(&self) -> &Path {
        &self.ffmpeg
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn dir(&self, id: &str) -> Result<PathBuf, LibError> {
        if valid_id(id) {
            Ok(self.root.join(id))
        } else {
            Err(LibError::BadId)
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.write_lock.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Lagu yang rusak atau folder asing dilewati (dengan log).
    pub fn list(&self) -> Vec<SongSummary> {
        let entries = match fs::read_dir(&self.root) {
            Ok(e) => e,
            Err(e) => {
                eprintln!(
                    "library: failed to read folder '{}': {e}",
                    self.root.display()
                );
                return Vec::new();
            }
        };
        let mut out = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    eprintln!(
                        "library: failed to read entry in '{}': {e}",
                        self.root.display()
                    );
                    continue;
                }
            };
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            match self.get(&name) {
                Ok(song) => out.push(SongSummary::from(&song)),
                Err(e) => eprintln!("library: skipping folder '{name}': {e}"),
            }
        }
        out.sort_by_key(|s| s.title.to_lowercase());
        out
    }

    pub fn get(&self, id: &str) -> Result<Song, LibError> {
        let text = fs::read_to_string(self.dir(id)?.join(SONG_FILE))?;
        let song = Song::from_json(&text)?;
        if song.id != id {
            return Err(LibError::Invalid(
                "song.json id does not match folder".into(),
            ));
        }
        Ok(song)
    }

    pub fn put(&self, song: &Song) -> Result<(), LibError> {
        validate(song)?;
        let _guard = self.lock();
        self.write_song(song)
    }

    /// Validasi, cek revisi awal, gabungkan daftar audio otoritatif, dan kumpulkan kerja render.
    pub fn prepare_put(&self, mut incoming: Song) -> Result<PreparedPut, LibError> {
        for t in &incoming.audio {
            if !(-12..=12).contains(&t.semitones) {
                return Err(LibError::BadSemitones);
            }
        }
        let stored = self.get(&incoming.id)?;
        if incoming.rev != stored.rev {
            return Err(LibError::Conflict);
        }
        let dir = self.dir(&incoming.id)?;
        let mut renders = Vec::new();
        let mut merged_audio = Vec::with_capacity(stored.audio.len());
        for st in &stored.audio {
            let semitones = incoming
                .audio
                .iter()
                .find(|t| t.kind == st.kind)
                .map_or(st.semitones, |t| t.semitones);
            if semitones != st.semitones && semitones != 0 {
                renders.push(RenderJob {
                    kind: st.kind,
                    src: dir.join(&st.file),
                    dst: dir.join(crate::pitch::shifted_name(st.kind, semitones)),
                    semitones,
                });
            }
            merged_audio.push(AudioTrack {
                kind: st.kind,
                file: st.file.clone(),
                semitones,
            });
        }
        let expected_rev = incoming.rev;
        incoming.audio = merged_audio;
        validate(&incoming)?;
        Ok(PreparedPut {
            song: incoming,
            expected_rev,
            renders,
        })
    }

    /// Ambil kunci, cek ulang revisi, simpan dengan `rev + 1`, dan bersihkan cache lama.
    pub fn commit_put(
        &self,
        mut song: Song,
        expected_rev: u64,
        rendered: &[(AudioKind, PathBuf)],
    ) -> Result<Song, LibError> {
        validate(&song)?;
        let dir = self.dir(&song.id)?;
        let _guard = self.lock();
        let current = self.get(&song.id)?;
        if current.rev != expected_rev {
            for (kind, path) in rendered {
                let needed = current.audio.iter().any(|t| {
                    t.kind == *kind
                        && t.semitones != 0
                        && dir.join(crate::pitch::shifted_name(t.kind, t.semitones)) == *path
                });
                if !needed {
                    let _ = fs::remove_file(path);
                }
            }
            return Err(LibError::Conflict);
        }
        song.rev = current.rev.saturating_add(1);
        song.sort_notes();
        self.write_song(&song)?;
        for track in &song.audio {
            let keep = (track.semitones != 0)
                .then(|| crate::pitch::shifted_name(track.kind, track.semitones));
            delete_caches(&dir, track.kind, keep.as_deref());
        }
        Ok(song)
    }

    fn write_song(&self, song: &Song) -> Result<(), LibError> {
        let dir = self.dir(&song.id)?;
        fs::create_dir_all(&dir)?;
        let tmp = dir.join("song.json.tmp");
        fs::write(&tmp, song.to_json())?;
        fs::rename(&tmp, dir.join(SONG_FILE))?;
        Ok(())
    }

    pub fn create_from_tab(
        &self,
        title: &str,
        tab: &str,
        bpm: f64,
        keys: u8,
    ) -> Result<Song, LibError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(LibError::EmptyTitle);
        }
        let parsed = parse_tab(tab, keys);
        if parsed.notes.is_empty() {
            return Err(LibError::EmptyTab);
        }
        let mut song = Song::new("lagu", title, bpm, keys);
        song.notes = parsed.notes;
        let base = slug(title);
        let _guard = self.lock();
        for n in 1u32.. {
            let id = if n == 1 {
                base.clone()
            } else {
                let suffix = format!("-{n}");
                let head = slug_max(&base, 64 - suffix.len());
                format!("{head}{suffix}")
            };
            song.id = id;
            validate(&song)?;
            match fs::create_dir(self.dir(&song.id)?) {
                Ok(()) => {
                    if let Err(e) = self.write_song(&song) {
                        let _ = fs::remove_dir_all(self.root.join(&song.id));
                        return Err(e);
                    }
                    return Ok(song);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        unreachable!()
    }

    pub fn delete(&self, id: &str) -> Result<(), LibError> {
        let dir = self.dir(id)?;
        let _guard = self.lock();
        if !dir.join(SONG_FILE).is_file() {
            return Err(LibError::NotFound);
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    pub fn save_audio(
        &self,
        id: &str,
        kind: AudioKind,
        ext: &str,
        bytes: &[u8],
        expected_rev: Option<u64>,
    ) -> Result<Song, LibError> {
        if !AUDIO_EXTS.contains(&ext) {
            return Err(LibError::BadAudioExt);
        }
        let dir = self.dir(id)?;
        let _guard = self.lock();
        let mut song = self.get(id)?;
        if expected_rev.is_some_and(|r| song.rev != r) {
            return Err(LibError::Conflict);
        }
        let old_files: Vec<String> = song
            .audio
            .iter()
            .filter(|t| t.kind == kind)
            .map(|t| t.file.clone())
            .collect();
        let file = audio_file_name(kind, ext, bytes, &old_files);
        let tmp = dir.join(format!("{file}.tmp"));
        fs::write(&tmp, bytes)?;
        fs::rename(&tmp, dir.join(&file))?;
        song.audio.retain(|t| t.kind != kind);
        song.audio.push(AudioTrack {
            kind,
            file,
            semitones: 0,
        });
        song.rev = song.rev.saturating_add(1);
        self.write_song(&song)?;
        for old in old_files {
            let _ = fs::remove_file(dir.join(old));
        }
        delete_caches(&dir, kind, None);
        Ok(song)
    }

    pub fn delete_audio(
        &self,
        id: &str,
        kind: AudioKind,
        expected_rev: Option<u64>,
    ) -> Result<Song, LibError> {
        let dir = self.dir(id)?;
        let _guard = self.lock();
        let mut song = self.get(id)?;
        if expected_rev.is_some_and(|r| song.rev != r) {
            return Err(LibError::Conflict);
        }
        let old_files: Vec<String> = song
            .audio
            .iter()
            .filter(|t| t.kind == kind)
            .map(|t| t.file.clone())
            .collect();
        if old_files.is_empty() {
            return Err(LibError::NotFound);
        }
        song.audio.retain(|t| t.kind != kind);
        song.rev = song.rev.saturating_add(1);
        self.write_song(&song)?;
        for old in old_files {
            let _ = fs::remove_file(dir.join(old));
        }
        delete_caches(&dir, kind, None);
        Ok(song)
    }

    pub fn audio_path(&self, id: &str, kind: AudioKind) -> Result<PathBuf, LibError> {
        let song = self.get(id)?;
        let track = song
            .audio
            .iter()
            .find(|t| t.kind == kind)
            .ok_or(LibError::NotFound)?;
        if !valid_audio_file(kind, &track.file) {
            return Err(LibError::BadAudioFile);
        }
        let file = if track.semitones != 0 {
            crate::pitch::shifted_name(kind, track.semitones)
        } else {
            track.file.clone()
        };
        let path = self.dir(id)?.join(file);
        if path.is_file() {
            Ok(path)
        } else {
            Err(LibError::NotFound)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slug("Lagu Saya"), "lagu-saya");
        assert_eq!(
            slug("  --Ode!! to   Joy (Beethoven) "),
            "ode-to-joy-beethoven"
        );
        assert_eq!(slug("日本語"), "lagu");
        assert_eq!(slug("Con"), "con-lagu");
        assert_eq!(slug("AUX"), "aux-lagu");
        assert_eq!(slug("Com1"), "com1-lagu");
        assert_eq!(slug("lpt9"), "lpt9-lagu");
        assert_eq!(slug("com10"), "com10");
        assert_eq!(slug("com0"), "com0");
        assert_eq!(slug("console"), "console");
        assert_eq!(slug(&"a".repeat(100)).len(), 64);
        assert!(!slug(&format!("{} b", "a".repeat(63))).ends_with('-'));
    }

    #[test]
    fn ids() {
        assert!(valid_id("lagu-saya-2"));
        for bad in ["", "A", "a_b", "..", "a/b", "a\\b", &"a".repeat(65)] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn audio_file_validation() {
        assert!(valid_audio_file(AudioKind::Backing, "backing.wav"));
        assert!(valid_audio_file(AudioKind::Original, "original.mp3"));
        assert!(valid_audio_file(AudioKind::Backing, "backing.1a2b3c4d.wav"));
        assert!(valid_audio_file(
            AudioKind::Original,
            "original.00ff99aa.ogg"
        ));
        for bad in [
            "backing.shift+3.wav",
            "backing.1a2b3c4d.txt",
            "backing.1A2B3C4D.wav",
            "backing.1234567.wav",
            "backing.123456789.wav",
            "backing..wav",
            "backing.1a2b3c4d.extra.wav",
            "original.1a2b3c4d.wav",
            "../backing.wav",
        ] {
            assert!(!valid_audio_file(AudioKind::Backing, bad), "{bad}");
        }
    }
}
