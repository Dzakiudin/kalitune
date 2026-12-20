//! Pergeseran nada audio memakai `ffmpeg` (filter `rubberband`) ke file cache WAV.

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use kalitune_core::AudioKind;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PitchError {
    NoFfmpeg,
    Failed(String),
}

impl fmt::Display for PitchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PitchError::NoFfmpeg => write!(f, "ffmpeg tidak ditemukan"),
            PitchError::Failed(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for PitchError {}

fn kind_name(kind: AudioKind) -> &'static str {
    match kind {
        AudioKind::Original => "original",
        AudioKind::Backing => "backing",
    }
}

/// Nama file cache bergeser untuk sebuah trek, mis. `backing.shift+3.wav` atau `original.shift-2.wav`.
pub fn shifted_name(kind: AudioKind, semitones: i8) -> String {
    format!("{}.shift{:+}.wav", kind_name(kind), semitones)
}

/// Apakah `file_name` adalah file cache hasil pergeseran nada untuk jenis audio `kind`.
pub(crate) fn is_shifted_cache(kind: AudioKind, file_name: &str) -> bool {
    let prefix = match kind {
        AudioKind::Original => "original.shift",
        AudioKind::Backing => "backing.shift",
    };
    file_name.starts_with(prefix) && file_name.ends_with(".wav")
}

/// Buat `Command` untuk binary `ffmpeg` yang disuntikkan.
pub fn ffmpeg_cmd(bin: &Path) -> Command {
    Command::new(bin)
}

/// Geser nada `src` ke `dst` memakai `ffmpeg` di PATH.
pub fn render(src: &Path, dst: &Path, semitones: i8) -> Result<(), PitchError> {
    render_with(Path::new("ffmpeg"), src, dst, semitones)
}

/// Geser nada `src` ke `dst` memakai binary `ffmpeg` tertentu.
pub fn render_with(ffmpeg: &Path, src: &Path, dst: &Path, semitones: i8) -> Result<(), PitchError> {
    if !(-12..=12).contains(&semitones) {
        return Err(PitchError::Failed("semitones harus -12..12".into()));
    }
    let ratio = 2.0_f64.powf(f64::from(semitones) / 12.0);
    let filter = format!("rubberband=pitch={ratio:.8}");
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let base_name = dst
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("shift.wav");
    let tmp = dst.with_file_name(format!("{base_name}.{}.{seq}.tmp", std::process::id()));

    let output = ffmpeg_cmd(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(src)
        .args(["-af", &filter, "-f", "wav"])
        .arg(&tmp)
        .output();

    let output = match output {
        Ok(o) => o,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let _ = fs::remove_file(&tmp);
            return Err(PitchError::NoFfmpeg);
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            return Err(PitchError::Failed(e.to_string()));
        }
    };

    if !output.status.success() {
        let _ = fs::remove_file(&tmp);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(PitchError::Failed(short_stderr(
            &stderr,
            output.status.code(),
        )));
    }

    if let Err(e) = fs::rename(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(PitchError::Failed(format!("gagal menyimpan cache: {e}")));
    }
    Ok(())
}

fn short_stderr(stderr: &str, code: Option<i32>) -> String {
    let line = stderr
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    if line.is_empty() {
        match code {
            Some(c) => format!("ffmpeg gagal (kode {c})"),
            None => "ffmpeg berhenti tidak normal".into(),
        }
    } else if line.chars().count() > 200 {
        let truncated: String = line.chars().take(200).collect();
        format!("{truncated}...")
    } else {
        line.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifted_names() {
        assert_eq!(shifted_name(AudioKind::Backing, 3), "backing.shift+3.wav");
        assert_eq!(shifted_name(AudioKind::Backing, -3), "backing.shift-3.wav");
        assert_eq!(
            shifted_name(AudioKind::Original, 12),
            "original.shift+12.wav"
        );
        assert_eq!(
            shifted_name(AudioKind::Original, -12),
            "original.shift-12.wav"
        );
    }

    #[test]
    fn cache_name_matching() {
        assert!(is_shifted_cache(AudioKind::Backing, "backing.shift+3.wav"));
        assert!(is_shifted_cache(AudioKind::Backing, "backing.shift-12.wav"));
        assert!(!is_shifted_cache(AudioKind::Backing, "backing.wav"));
        assert!(!is_shifted_cache(AudioKind::Backing, "backing.mp3"));
        assert!(!is_shifted_cache(
            AudioKind::Backing,
            "backing.1a2b3c4d.wav"
        ));
        assert!(!is_shifted_cache(
            AudioKind::Original,
            "original.deadbeef.mp3"
        ));
        assert!(!is_shifted_cache(
            AudioKind::Backing,
            "original.shift+3.wav"
        ));
        assert!(is_shifted_cache(
            AudioKind::Original,
            "original.shift-1.wav"
        ));
        assert!(!is_shifted_cache(
            AudioKind::Original,
            "original.shift-1.wav.tmp"
        ));
    }
}
