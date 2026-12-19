//! Geometri murni panggung (bisa diuji di host): tinggi pil, rentang not yang terlihat, dll.

use std::ops::Range;

use kalitune_core::song::Note;

const EPS: f64 = 1e-9;

/// Tinggi pil not: `ppb*0.22` dijepit 12..26.
pub fn pill_height(ppb: f64) -> f64 {
    (ppb * 0.22).clamp(12.0, 26.0)
}

/// Panjang ekor not (piksel); hanya untuk dur > 0,35 ketukan.
pub fn tail_px(dur: f64, ppb: f64) -> f64 {
    ((dur - 0.35) * ppb).max(0.0)
}

/// Panjang bilah putih: makin tinggi nadanya makin pendek. `rank` = pitch - 60.
pub fn key_len(base: f64, rank: f64) -> f64 {
    base * (1.0 - rank / 40.0)
}

/// Panjang dasar bilah di bawah garis petik; `below` = ruang di bawah garis.
pub fn key_base(below: f64, pitch_px: f64) -> f64 {
    (below - 4.0).min((pitch_px * 4.0).max(60.0))
}

/// Indeks not (terurut menurut beat) yang mungkin terlihat. Not terlihat bila
/// y = hy - (beat - posisi) * ppb ada di [-nh, hy + 1,2*nh].
pub fn visible_range(notes: &[Note], beat: f64, ppb: f64, hy: f64, nh: f64) -> Range<usize> {
    if ppb <= 0.0 || !beat.is_finite() {
        return 0..0;
    }
    let lo = beat - nh * 1.2 / ppb;
    let hi = beat + (hy + nh) / ppb;
    let start = notes.partition_point(|n| n.beat < lo);
    let end = notes.partition_point(|n| n.beat <= hi);
    start..end.max(start)
}

/// Not ke-`k` bagian dari akor (ada not lain di beat yang sama).
pub fn is_chord(notes: &[Note], k: usize) -> bool {
    let b = notes[k].beat;
    let prev = k > 0 && (notes[k - 1].beat - b).abs() <= EPS;
    let next = k + 1 < notes.len() && (notes[k + 1].beat - b).abs() <= EPS;
    prev || next
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(beat: f64) -> Note {
        Note {
            beat,
            dur: 1.0,
            pitch: 60,
            flags: Default::default(),
        }
    }

    #[test]
    fn pill_clamped() {
        assert_eq!(pill_height(10.0), 12.0);
        assert_eq!(pill_height(110.0), 110.0 * 0.22);
        assert_eq!(pill_height(1000.0), 26.0);
    }

    #[test]
    fn tail_only_for_long_notes() {
        assert_eq!(tail_px(0.35, 100.0), 0.0);
        assert_eq!(tail_px(0.2, 100.0), 0.0);
        assert!((tail_px(2.0, 100.0) - 165.0).abs() < 1e-9);
    }

    #[test]
    fn key_shorter_when_higher() {
        assert!(key_len(80.0, 12.0) < key_len(80.0, 0.0));
        assert_eq!(key_len(80.0, 0.0), 80.0);
    }

    #[test]
    fn key_base_bounds() {
        assert_eq!(key_base(300.0, 10.0), 60.0);
        assert_eq!(key_base(300.0, 40.0), 160.0);
        assert_eq!(key_base(50.0, 40.0), 46.0);
    }

    #[test]
    fn visible_window() {
        let notes: Vec<Note> = (0..100).map(|i| note(f64::from(i))).collect();
        // posisi beat 50, ppb 100, hy 300, nh 22: terlihat dari ~49.7 sampai ~53.22
        let r = visible_range(&notes, 50.0, 100.0, 300.0, 22.0);
        assert_eq!(r, 50..54);
        assert_eq!(visible_range(&notes, -1.0, 100.0, 300.0, 22.0), 0..3);
        assert_eq!(visible_range(&notes, 500.0, 100.0, 300.0, 22.0), 100..100);
        assert_eq!(visible_range(&notes, 0.0, 0.0, 300.0, 22.0), 0..0);
        assert_eq!(visible_range(&[], 0.0, 100.0, 300.0, 22.0), 0..0);
    }

    #[test]
    fn chord_detection() {
        let notes = vec![note(0.0), note(1.0), note(1.0), note(2.0)];
        assert!(!is_chord(&notes, 0));
        assert!(is_chord(&notes, 1));
        assert!(is_chord(&notes, 2));
        assert!(!is_chord(&notes, 3));
    }
}
