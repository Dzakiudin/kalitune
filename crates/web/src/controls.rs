//! Logika murni kontrol latihan (bisa diuji di host): seek dari progres, pembulatan
//! penanda loop, rentang A-B, pilihan tempo naik, tombol keyboard, dan setelan tersimpan.

use kalitune_core::{
    player::{Mode, Ramp},
    song::Section,
};
use serde::{Deserialize, Serialize};

pub const SPEED_MIN: u32 = 25;
pub const SPEED_MAX: u32 = 150;
pub const SPEED_STEP: u32 = 5;

pub const LATENCY_MIN: i32 = -300;
pub const LATENCY_MAX: i32 = 300;
pub const LATENCY_STEP: i32 = 10;

/// Jepit offset latensi iringan (ms) ke rentang −300..+300.
pub fn clamp_latency_ms(ms: i32) -> i32 {
    ms.clamp(LATENCY_MIN, LATENCY_MAX)
}

/// Indeks bagian terakhir yang ketukannya <= `beat` (`sections` terurut menurut `beat`).
/// Mengembalikan `None` sebelum bagian pertama atau bila tidak ada bagian.
pub fn section_at(sections: &[Section], beat: f64) -> Option<usize> {
    if sections.is_empty() || !beat.is_finite() {
        return None;
    }
    let mut active = None;
    for (i, s) in sections.iter().enumerate() {
        if s.beat <= beat {
            active = Some(i);
        } else {
            break;
        }
    }
    active
}

/// Rentang loop A-B untuk bagian pada indeks `idx`: awal bagian itu sampai awal bagian
/// berikutnya, atau akhir lagu (`song_len`) bila bagian terakhir.
pub fn section_loop_range(sections: &[Section], idx: usize, song_len: f64) -> Option<(f64, f64)> {
    let start = sections.get(idx)?.beat;
    let end = sections.get(idx + 1).map_or(song_len, |s| s.beat);
    if !start.is_finite() || !end.is_finite() {
        return None;
    }
    Some((start.max(0.0), end.max(0.0)))
}

/// Pecahan progres (0..1) -> beat tujuan seek: `pecahan * panjang - 1`, minimal 0.
pub fn seek_beat(fraction: f64, len_beats: f64) -> f64 {
    let f = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    (f * len_beats - 1.0).max(0.0)
}

/// Posisi progres 0..1 dari beat sekarang.
pub fn progress_fraction(beat: f64, len_beats: f64) -> f64 {
    if len_beats <= 0.0 || !beat.is_finite() {
        return 0.0;
    }
    (beat / len_beats).clamp(0.0, 1.0)
}

/// Beat penanda loop: dibulatkan ke 0,5 terdekat, minimal 0.
pub fn round_half(beat: f64) -> f64 {
    if !beat.is_finite() {
        return 0.0;
    }
    ((beat * 2.0).round() / 2.0).max(0.0)
}

/// Rentang loop dari penanda A dan B; keduanya harus ada. B < A ditukar.
/// A == B dikembalikan apa adanya (pemutar mengabaikan loop kosong).
pub fn loop_range(a: Option<f64>, b: Option<f64>) -> Option<(f64, f64)> {
    match (a, b) {
        (Some(a), Some(b)) if b < a => Some((b, a)),
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    }
}

/// Tempo naik: 0 = mati, selain itu langkah dalam persen. Batas naik 100%,
/// tetapi tempo yang sudah lebih tinggi dibiarkan (tidak diturunkan).
pub fn ramp_for(step_pct: u32, speed: f64) -> Option<Ramp> {
    match step_pct {
        5 | 10 => Some(Ramp {
            step: f64::from(step_pct) / 100.0,
            max: speed.max(1.0),
        }),
        _ => None,
    }
}

pub fn speed_to_pct(speed: f64) -> u32 {
    (speed * 100.0)
        .round()
        .clamp(f64::from(SPEED_MIN), f64::from(SPEED_MAX)) as u32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    /// Lepas penantian bila menunggu; selain itu tidak berbuat apa-apa.
    Release,
    /// Spasi: lepas bila menunggu, selain itu main/jeda.
    ReleaseOrToggle,
    Restart,
}

pub fn key_action(key: &str) -> Option<KeyAction> {
    match key {
        " " => Some(KeyAction::ReleaseOrToggle),
        "Enter" | "ArrowRight" | "ArrowDown" | "PageDown" => Some(KeyAction::Release),
        "r" | "R" => Some(KeyAction::Restart),
        _ => None,
    }
}

/// Event dari kontrol form diabaikan.
pub fn ignores_key_target(tag: &str) -> bool {
    matches!(
        tag.to_ascii_uppercase().as_str(),
        "INPUT" | "SELECT" | "TEXTAREA" | "BUTTON" | "A"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ModePref {
    #[default]
    Run,
    Wait,
}

impl ModePref {
    pub fn to_mode(self) -> Mode {
        match self {
            ModePref::Run => Mode::Run,
            ModePref::Wait => Mode::Wait,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TrackPref {
    Original,
    #[default]
    Backing,
    Off,
}

impl TrackPref {
    pub fn as_value(self) -> &'static str {
        match self {
            TrackPref::Original => "original",
            TrackPref::Backing => "backing",
            TrackPref::Off => "off",
        }
    }

    pub fn from_value(s: &str) -> TrackPref {
        match s {
            "original" => TrackPref::Original,
            "backing" => TrackPref::Backing,
            _ => TrackPref::Off,
        }
    }
}

/// Setelan tersimpan di `kalitune.prefs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "PrefsRaw")]
pub struct Prefs {
    pub mode: ModePref,
    pub speed_pct: u32,
    pub sound: bool,
    /// Pilihan iringan audio (Asli / Tanpa vokal / Mati).
    /// Untuk kompatibilitas setelan Tahap 1 tanpa `track`: `iringan: false` dipetakan ke
    /// `TrackPref::Off`, sedangkan selain itu bawaan `TrackPref::Backing`.
    #[serde(default)]
    pub track: TrackPref,
    /// Volume iringan 0..100.
    pub volume: u32,
    /// Offset latensi iringan dalam milidetik (−300..+300).
    #[serde(default)]
    pub latency_ms: i32,
}

#[derive(Deserialize)]
#[serde(default)]
struct PrefsRaw {
    mode: ModePref,
    speed_pct: u32,
    sound: bool,
    track: Option<TrackPref>,
    /// Field lama Tahap 1 (`bool`): bila `track` tidak ada dan `iringan == Some(false)` -> `Off`.
    iringan: Option<bool>,
    volume: u32,
    latency_ms: i32,
}

impl Default for PrefsRaw {
    fn default() -> Self {
        let d = Prefs::default();
        PrefsRaw {
            mode: d.mode,
            speed_pct: d.speed_pct,
            sound: d.sound,
            track: None,
            iringan: None,
            volume: d.volume,
            latency_ms: d.latency_ms,
        }
    }
}

impl From<PrefsRaw> for Prefs {
    fn from(raw: PrefsRaw) -> Self {
        let track = match (raw.track, raw.iringan) {
            (Some(t), _) => t,
            (None, Some(false)) => TrackPref::Off,
            (None, _) => TrackPref::Backing,
        };
        Prefs {
            mode: raw.mode,
            speed_pct: raw.speed_pct,
            sound: raw.sound,
            track,
            volume: raw.volume,
            latency_ms: raw.latency_ms,
        }
    }
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            mode: ModePref::Run,
            speed_pct: 100,
            sound: true,
            track: TrackPref::Backing,
            volume: 80,
            latency_ms: 0,
        }
    }
}

impl Prefs {
    /// Jepit tempo ke 25..150 kelipatan 5, volume ke 0..100, dan latensi ke −300..300 ms.
    pub fn sanitized(mut self) -> Self {
        let p = self.speed_pct.clamp(SPEED_MIN, SPEED_MAX);
        self.speed_pct = (p + SPEED_STEP / 2) / SPEED_STEP * SPEED_STEP;
        self.volume = self.volume.min(100);
        self.latency_ms = clamp_latency_ms(self.latency_ms);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seek_formula() {
        assert_eq!(seek_beat(0.5, 40.0), 19.0);
        assert_eq!(seek_beat(0.0, 40.0), 0.0);
        assert_eq!(seek_beat(2.0, 40.0), 39.0);
        assert_eq!(seek_beat(f64::NAN, 40.0), 0.0);
    }

    #[test]
    fn progress_clamped() {
        assert_eq!(progress_fraction(-3.0, 10.0), 0.0);
        assert_eq!(progress_fraction(5.0, 10.0), 0.5);
        assert_eq!(progress_fraction(50.0, 10.0), 1.0);
        assert_eq!(progress_fraction(1.0, 0.0), 0.0);
    }

    #[test]
    fn rounding_to_half() {
        assert_eq!(round_half(1.2), 1.0);
        assert_eq!(round_half(1.3), 1.5);
        assert_eq!(round_half(-2.0), 0.0);
        assert_eq!(round_half(3.74), 3.5);
    }

    #[test]
    fn loop_swap() {
        assert_eq!(loop_range(Some(4.0), Some(2.0)), Some((2.0, 4.0)));
        assert_eq!(loop_range(Some(2.0), Some(4.0)), Some((2.0, 4.0)));
        assert_eq!(loop_range(Some(2.0), Some(2.0)), Some((2.0, 2.0)));
        assert_eq!(loop_range(Some(2.0), None), None);
        assert_eq!(loop_range(None, Some(2.0)), None);
    }

    #[test]
    fn ramp_options() {
        assert_eq!(ramp_for(0, 0.5), None);
        assert_eq!(ramp_for(7, 0.5), None);
        assert_eq!(
            ramp_for(10, 0.5),
            Some(Ramp {
                step: 0.1,
                max: 1.0
            })
        );
        // tempo yang sudah di atas 100% tidak diturunkan
        assert_eq!(
            ramp_for(5, 1.4),
            Some(Ramp {
                step: 0.05,
                max: 1.4
            })
        );
    }

    #[test]
    fn keys() {
        assert_eq!(key_action(" "), Some(KeyAction::ReleaseOrToggle));
        assert_eq!(key_action("PageDown"), Some(KeyAction::Release));
        assert_eq!(key_action("R"), Some(KeyAction::Restart));
        assert_eq!(key_action("x"), None);
        assert!(ignores_key_target("input"));
        assert!(ignores_key_target("BUTTON"));
        assert!(ignores_key_target("a"));
        assert!(!ignores_key_target("CANVAS"));
    }

    #[test]
    fn prefs_defaults_and_roundtrip() {
        let d = Prefs::default();
        assert_eq!((d.mode, d.speed_pct, d.sound), (ModePref::Run, 100, true));
        let p: Prefs = serde_json::from_str("{}").unwrap();
        assert_eq!(p, d);
        assert!(serde_json::from_str::<Prefs>("{not json").is_err());
        assert!(serde_json::from_str::<Prefs>(r#"{"mode":"zzz"}"#).is_err());
        let p = Prefs {
            mode: ModePref::Wait,
            speed_pct: 60,
            sound: false,
            track: TrackPref::Original,
            volume: 35,
            latency_ms: -40,
        };
        let back: Prefs = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
        assert_eq!(p.mode.to_mode(), Mode::Wait);
        assert!(serde_json::from_str::<Prefs>(r#"{"track":"zzz"}"#).is_err());
        assert_eq!(
            Prefs {
                speed_pct: 999,
                ..d
            }
            .sanitized()
            .speed_pct,
            150
        );
        assert_eq!(Prefs { volume: 400, ..d }.sanitized().volume, 100);
        assert_eq!(Prefs { speed_pct: 3, ..d }.sanitized().speed_pct, 25);
        // setelan lama (tanpa track/volume/latency_ms) tetap terbaca
        let old: Prefs =
            serde_json::from_str(r#"{"mode":"wait","speed_pct":60,"sound":false}"#).unwrap();
        assert_eq!(
            (old.mode, old.speed_pct, old.sound),
            (ModePref::Wait, 60, false)
        );
        assert_eq!(
            (old.track, old.volume, old.latency_ms),
            (TrackPref::Backing, 80, 0)
        );
        assert_eq!(Prefs { speed_pct: 62, ..d }.sanitized().speed_pct, 60);
    }

    #[test]
    fn old_prefs_json_loads() {
        let tahap1_minimal: Prefs =
            serde_json::from_str(r#"{"mode":"wait","speed_pct":60,"sound":false}"#).unwrap();
        assert_eq!(tahap1_minimal.track, TrackPref::Backing);
        assert_eq!(tahap1_minimal.latency_ms, 0);

        let tahap1_with_iringan: Prefs = serde_json::from_str(
            r#"{"mode":"run","speed_pct":90,"sound":true,"iringan":true,"volume":70}"#,
        )
        .unwrap();
        assert_eq!(tahap1_with_iringan.track, TrackPref::Backing);
        assert_eq!(tahap1_with_iringan.latency_ms, 0);
        assert_eq!(tahap1_with_iringan.volume, 70);
        assert_eq!(tahap1_with_iringan.speed_pct, 90);
    }

    #[test]
    fn old_prefs_iringan_off_maps_to_off() {
        let old: Prefs = serde_json::from_str(
            r#"{"mode":"run","speed_pct":100,"sound":true,"iringan":false,"volume":80}"#,
        )
        .unwrap();
        assert_eq!(old.track, TrackPref::Off);
        assert_eq!(old.latency_ms, 0);
    }

    #[test]
    fn latency_clamped() {
        let d = Prefs::default();
        assert_eq!(
            Prefs {
                latency_ms: -999,
                ..d
            }
            .sanitized()
            .latency_ms,
            -300
        );
        assert_eq!(
            Prefs {
                latency_ms: 999,
                ..d
            }
            .sanitized()
            .latency_ms,
            300
        );
        assert_eq!(
            Prefs {
                latency_ms: 100,
                ..d
            }
            .sanitized()
            .latency_ms,
            100
        );
        assert_eq!(
            Prefs {
                latency_ms: -300,
                ..d
            }
            .sanitized()
            .latency_ms,
            -300
        );
        assert_eq!(
            Prefs {
                latency_ms: 300,
                ..d
            }
            .sanitized()
            .latency_ms,
            300
        );
    }

    #[test]
    fn section_at_boundaries() {
        use kalitune_core::song::Section;
        let secs = vec![
            Section {
                beat: 4.0,
                name: "Intro".into(),
            },
            Section {
                beat: 12.0,
                name: "Bait".into(),
            },
            Section {
                beat: 20.0,
                name: "Reff".into(),
            },
        ];
        assert_eq!(section_at(&[], 0.0), None);
        assert_eq!(section_at(&secs, -2.0), None);
        assert_eq!(section_at(&secs, 3.999), None);
        assert_eq!(section_at(&secs, 4.0), Some(0));
        assert_eq!(section_at(&secs, 11.999), Some(0));
        assert_eq!(section_at(&secs, 12.0), Some(1));
        assert_eq!(section_at(&secs, 19.5), Some(1));
        assert_eq!(section_at(&secs, 20.0), Some(2));
        assert_eq!(section_at(&secs, 99.0), Some(2));
        assert_eq!(section_at(&secs, f64::NAN), None);

        // Dua bagian pada ketukan yang sama: mengembalikan indeks terakhir.
        let dup = vec![
            Section {
                beat: 4.0,
                name: "A".into(),
            },
            Section {
                beat: 4.0,
                name: "B".into(),
            },
        ];
        assert_eq!(section_at(&dup, 4.0), Some(1));

        // Rentang loop A-B dari bagian
        assert_eq!(section_loop_range(&secs, 0, 32.0), Some((4.0, 12.0)));
        assert_eq!(section_loop_range(&secs, 1, 32.0), Some((12.0, 20.0)));
        assert_eq!(section_loop_range(&secs, 2, 32.0), Some((20.0, 32.0)));
        assert_eq!(section_loop_range(&secs, 3, 32.0), None);
    }
}
