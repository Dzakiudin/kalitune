//! Logika murni sinkron audio iringan <-> ketukan (bisa diuji di host).

use kalitune_core::song::{AudioKind, AudioTrack};

use crate::controls::TrackPref;

/// Waktu tujuan yang lebih dekat dari ini ke akhir durasi dianggap sudah melewati audio.
const END_MARGIN_SEC: f64 = 0.05;

/// Waktu audio (detik) untuk `beat`; kebalikan `audio_beat`.
pub fn time_for_beat(beat: f64, offset_sec: f64, latency_sec: f64, bpm: f64) -> f64 {
    beat * 60.0 / bpm + offset_sec + latency_sec
}

/// Apa yang harus dilakukan audio untuk posisi ketukan tertentu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AudioPlan {
    /// Putar dari detik ini.
    Play(f64),
    /// Tahan (jeda di 0): ketukan sebelum awal audio atau sesudah akhir audio; jam internal berjalan.
    Hold,
}

/// Rencana audio untuk `beat`. `duration` (detik) dari elemen audio bila sudah diketahui.
pub fn plan_audio(
    beat: f64,
    offset_sec: f64,
    latency_sec: f64,
    bpm: f64,
    duration: Option<f64>,
) -> AudioPlan {
    let t = time_for_beat(beat, offset_sec, latency_sec, bpm);
    if !t.is_finite() || t < 0.0 {
        return AudioPlan::Hold;
    }
    match duration {
        Some(d) if d.is_finite() && t >= d - END_MARGIN_SEC => AudioPlan::Hold,
        _ => AudioPlan::Play(t),
    }
}

/// Selisih (ms) waktu ketukan pemutar dikurangi `currentTime` audio.
pub fn drift_ms(beat: f64, audio_time: f64, offset_sec: f64, latency_sec: f64, bpm: f64) -> f64 {
    (time_for_beat(beat, offset_sec, latency_sec, bpm) - audio_time) * 1000.0
}

/// Selisih terbesar (mutlak) yang pernah teramati.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DriftStat {
    pub max_abs_ms: f64,
    pub samples: u32,
}

impl DriftStat {
    pub fn add(&mut self, ms: f64) {
        if ms.is_finite() {
            self.max_abs_ms = self.max_abs_ms.max(ms.abs());
            self.samples += 1;
        }
    }
}

/// Pilih trek iringan sesuai preferensi pengguna:
/// - `TrackPref::Off` -> `None`.
/// - Pilihan tersedia -> pakai itu; tidak tersedia -> jatuh ke trek lain yang ada.
pub fn pick_track(tracks: &[AudioTrack], pref: TrackPref) -> Option<AudioKind> {
    let has = |kind: AudioKind| tracks.iter().any(|t| t.kind == kind);
    match pref {
        TrackPref::Off => None,
        TrackPref::Original => {
            if has(AudioKind::Original) {
                Some(AudioKind::Original)
            } else if has(AudioKind::Backing) {
                Some(AudioKind::Backing)
            } else {
                None
            }
        }
        TrackPref::Backing => {
            if has(AudioKind::Backing) {
                Some(AudioKind::Backing)
            } else if has(AudioKind::Original) {
                Some(AudioKind::Original)
            } else {
                None
            }
        }
    }
}

/// `?debug=1` ada di query string (dengan atau tanpa `?` di depan).
pub fn has_debug_flag(search: &str) -> bool {
    search
        .trim_start_matches('?')
        .split('&')
        .any(|kv| kv == "debug=1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalitune_core::player::audio_beat;

    #[test]
    fn inverse_of_audio_beat() {
        for (beat, off, lat, bpm) in [
            (0.0, 0.0, 0.0, 120.0),
            (7.5, 1.25, 0.1, 90.0),
            (-2.0, 0.5, -0.05, 60.0),
        ] {
            let t = time_for_beat(beat, off, lat, bpm);
            assert!((audio_beat(t, off, lat, bpm) - beat).abs() < 1e-9);
        }
        assert_eq!(time_for_beat(2.0, 0.5, 0.0, 120.0), 1.5);
    }

    #[test]
    fn plan_before_start_after_end() {
        assert_eq!(plan_audio(-1.0, 0.0, 0.0, 120.0, None), AudioPlan::Hold);
        assert_eq!(plan_audio(1.0, 1.0, 0.0, 120.0, None), AudioPlan::Play(1.5));
        // beat 1 dengan offset 1 s: waktu audio 1.5; lead-in sebelum offset tetap Play bila t >= 0
        assert_eq!(
            plan_audio(-2.0, 1.0, 0.0, 120.0, None),
            AudioPlan::Play(0.0)
        );
        assert_eq!(plan_audio(-3.0, 1.0, 0.0, 120.0, None), AudioPlan::Hold);
        assert_eq!(
            plan_audio(10.0, 0.0, 0.0, 120.0, Some(5.0)),
            AudioPlan::Hold
        );
        assert_eq!(
            plan_audio(2.0, 0.0, 0.0, 120.0, Some(5.0)),
            AudioPlan::Play(1.0)
        );
        assert_eq!(plan_audio(f64::NAN, 0.0, 0.0, 120.0, None), AudioPlan::Hold);
    }

    fn track(kind: AudioKind) -> AudioTrack {
        AudioTrack {
            kind,
            file: "x.mp3".into(),
            semitones: 0,
        }
    }

    #[test]
    fn debug_flag_parsing() {
        assert!(has_debug_flag("?debug=1"));
        assert!(has_debug_flag("?x=2&debug=1"));
        assert!(!has_debug_flag("?debug=10"));
        assert!(!has_debug_flag(""));
    }

    #[test]
    fn pick_track_prefers_choice() {
        let both = [track(AudioKind::Original), track(AudioKind::Backing)];
        assert_eq!(
            pick_track(&both, TrackPref::Original),
            Some(AudioKind::Original)
        );
        assert_eq!(
            pick_track(&both, TrackPref::Backing),
            Some(AudioKind::Backing)
        );
    }

    #[test]
    fn pick_track_falls_back() {
        let only_orig = [track(AudioKind::Original)];
        let only_back = [track(AudioKind::Backing)];
        assert_eq!(
            pick_track(&only_orig, TrackPref::Backing),
            Some(AudioKind::Original)
        );
        assert_eq!(
            pick_track(&only_back, TrackPref::Original),
            Some(AudioKind::Backing)
        );
        assert_eq!(pick_track(&[], TrackPref::Backing), None);
        assert_eq!(pick_track(&[], TrackPref::Original), None);
    }

    #[test]
    fn pick_track_off() {
        let both = [track(AudioKind::Original), track(AudioKind::Backing)];
        assert_eq!(pick_track(&both, TrackPref::Off), None);
        assert_eq!(pick_track(&[], TrackPref::Off), None);
    }

    #[test]
    fn drift_sign_and_stat() {
        // pemutar di beat 2 (1.0 s) sedangkan audio di 0.98 s -> pemutar mendahului 20 ms
        assert!((drift_ms(2.0, 0.98, 0.0, 0.0, 120.0) - 20.0).abs() < 1e-9);
        let mut s = DriftStat::default();
        s.add(-30.0);
        s.add(12.0);
        s.add(f64::NAN);
        assert_eq!((s.max_abs_ms, s.samples), (30.0, 2));
    }
}
