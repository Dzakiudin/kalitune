//! Logika murni kontrol latihan (bisa diuji di host): seek dari progres, pembulatan
//! penanda loop, rentang A-B, pilihan tempo naik, tombol keyboard, dan setelan tersimpan.

use kalitune_core::player::{Mode, Ramp};
use serde::{Deserialize, Serialize};

pub const SPEED_MIN: u32 = 25;
pub const SPEED_MAX: u32 = 150;
pub const SPEED_STEP: u32 = 5;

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

/// Setelan tersimpan di `kalitune.prefs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub mode: ModePref,
    pub speed_pct: u32,
    pub sound: bool,
    /// Iringan audio menyala (hanya berpengaruh bila lagu punya audio).
    pub iringan: bool,
    /// Volume iringan 0..100.
    pub volume: u32,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            mode: ModePref::Run,
            speed_pct: 100,
            sound: true,
            iringan: true,
            volume: 80,
        }
    }
}

impl Prefs {
    /// Jepit tempo ke 25..150 dan kelipatan 5.
    pub fn sanitized(mut self) -> Self {
        let p = self.speed_pct.clamp(SPEED_MIN, SPEED_MAX);
        self.speed_pct = (p + SPEED_STEP / 2) / SPEED_STEP * SPEED_STEP;
        self.volume = self.volume.min(100);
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
            iringan: false,
            volume: 35,
        };
        let back: Prefs = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
        assert_eq!(p.mode.to_mode(), Mode::Wait);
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
        // setelan lama (tanpa iringan/volume) tetap terbaca
        let old: Prefs =
            serde_json::from_str(r#"{"mode":"wait","speed_pct":60,"sound":false}"#).unwrap();
        assert_eq!(
            (old.mode, old.speed_pct, old.sound),
            (ModePref::Wait, 60, false)
        );
        assert_eq!((old.iringan, old.volume), (true, 80));
        assert_eq!(Prefs { speed_pct: 62, ..d }.sanitized().speed_pct, 60);
    }
}
