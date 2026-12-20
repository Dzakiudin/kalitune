//! Pergeseran nada audio memakai `ffmpeg` (filter `rubberband`) ke file cache WAV.

use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use kalitune_core::AudioKind;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
const FFMPEG_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const POLL_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PitchError {
    NoFfmpeg,
    Timeout,
    BadSemitones,
    CacheWrite(String),
    Failed(String),
}

impl PitchError {
    pub fn detail(&self) -> &'static str {
        match self {
            PitchError::NoFfmpeg => "no_ffmpeg",
            PitchError::Timeout => "timeout",
            PitchError::BadSemitones => "bad_semitones",
            PitchError::CacheWrite(_) => "cache_write",
            PitchError::Failed(_) => "failed",
        }
    }

    pub fn raw_output(&self) -> Option<&str> {
        match self {
            PitchError::CacheWrite(msg) | PitchError::Failed(msg) if !msg.is_empty() => {
                Some(msg.as_str())
            }
            _ => None,
        }
    }
}

impl fmt::Display for PitchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PitchError::NoFfmpeg => write!(f, "ffmpeg not found"),
            PitchError::Timeout => write!(f, "ffmpeg timed out"),
            PitchError::BadSemitones => write!(f, "semitones must be -12..12"),
            PitchError::CacheWrite(e) => write!(f, "failed to save cache: {e}"),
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

/// Geser nada `src` ke `dst` memakai binary `ffmpeg` tertentu (batas waktu 10 menit).
pub fn render_with(ffmpeg: &Path, src: &Path, dst: &Path, semitones: i8) -> Result<(), PitchError> {
    render_with_timeout(ffmpeg, src, dst, semitones, FFMPEG_TIMEOUT)
}

fn render_with_timeout(
    ffmpeg: &Path,
    src: &Path,
    dst: &Path,
    semitones: i8,
    timeout: Duration,
) -> Result<(), PitchError> {
    if !(-12..=12).contains(&semitones) {
        return Err(PitchError::BadSemitones);
    }
    let ratio = 2.0_f64.powf(f64::from(semitones) / 12.0);
    let filter = format!("rubberband=pitch={ratio:.8}");
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let base_name = dst
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("shift.wav");
    let tmp = dst.with_file_name(format!("{base_name}.{}.{seq}.tmp", std::process::id()));

    let mut child = match ffmpeg_cmd(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(src)
        .args(["-af", &filter, "-f", "wav"])
        .arg(&tmp)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let _ = fs::remove_file(&tmp);
            return Err(PitchError::NoFfmpeg);
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            return Err(PitchError::Failed(e.to_string()));
        }
    };

    let stderr_handle = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                let now = Instant::now();
                if now >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Some(h) = stderr_handle {
                        let _ = h.join();
                    }
                    let _ = fs::remove_file(&tmp);
                    return Err(PitchError::Timeout);
                }
                std::thread::sleep(POLL_INTERVAL.min(deadline - now));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = stderr_handle {
                    let _ = h.join();
                }
                let _ = fs::remove_file(&tmp);
                return Err(PitchError::Failed(e.to_string()));
            }
        }
    };

    let stderr_bytes = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    if !status.success() {
        let _ = fs::remove_file(&tmp);
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        return Err(PitchError::Failed(short_stderr(&stderr, status.code())));
    }

    if let Err(e) = fs::rename(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(PitchError::CacheWrite(e.to_string()));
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
            Some(c) => format!("ffmpeg failed (code {c})"),
            None => "ffmpeg exited abnormally".into(),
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

    #[test]
    fn render_times_out_and_kills_process() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("in.wav");
        let dst = dir.path().join("out.wav");
        fs::write(&src, b"dummy").unwrap();

        #[cfg(windows)]
        let fake_ffmpeg = {
            let p = dir.path().join("slow-ffmpeg.cmd");
            fs::write(&p, "@echo off\r\n:loop\r\ngoto loop\r\n").unwrap();
            p
        };
        #[cfg(not(windows))]
        let fake_ffmpeg = {
            use std::os::unix::fs::PermissionsExt;
            let p = dir.path().join("slow-ffmpeg.sh");
            fs::write(&p, "#!/bin/sh\nsleep 10\n").unwrap();
            let mut perms = fs::metadata(&p).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&p, perms).unwrap();
            p
        };

        let err = render_with_timeout(&fake_ffmpeg, &src, &dst, 1, Duration::from_millis(150))
            .unwrap_err();
        assert_eq!(err, PitchError::Timeout);
        assert!(!dst.exists());
    }
}
