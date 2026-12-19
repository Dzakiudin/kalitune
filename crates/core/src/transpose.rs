//! Transposisi not ke bilah kalimba dan kuantisasi ke grid ketukan.

use crate::layout::layout;
use crate::song::Note;

/// Grid yang tersedia (ketukan): 1, 1/2, 1/4, 1/8, 1/16.
pub const GRIDS: [f64; 5] = [1.0, 0.5, 0.25, 0.125, 0.0625];

#[derive(Debug, Clone, PartialEq)]
pub struct TransposeResult {
    pub notes: Vec<Note>,
    pub snapped: usize,
    pub octave_moved: usize,
}

/// Muat `pitch` ke bilah: geser oktaf sampai di jangkauan, lalu ke bilah terdekat
/// (seri → lebih rendah). Hasil `(pitch_bilah, snapped, octave_moved)`;
/// `None` jika `keys` tidak dikenal.
pub fn fit_pitch(pitch: i32, keys: u8) -> Option<(u8, bool, bool)> {
    let tines = layout(keys)?;
    let lo = i32::from(tines.iter().map(|t| t.pitch).min()?);
    let hi = i32::from(tines.iter().map(|t| t.pitch).max()?);
    let mut p = pitch;
    let mut moved = false;
    if p < lo {
        p += 12 * ((lo - p + 11) / 12);
        moved = true;
    } else if p > hi {
        p -= 12 * ((p - hi + 11) / 12);
        moved = true;
    }
    // Oktaf sebesar 12 bisa melompati jangkauan sempit; jepit sebagai pengaman.
    let p = p.clamp(lo, hi);
    let best = tines
        .iter()
        .map(|t| t.pitch)
        .min_by_key(|&t| ((i32::from(t) - p).abs(), t))?;
    Some((best, i32::from(best) != p, moved))
}

/// Geser semua not `semitones`, lalu muat ke bilah. Tidak ada not yang dibuang.
pub fn transpose(notes: &[Note], semitones: i32, keys: u8) -> TransposeResult {
    if semitones == 0 {
        return TransposeResult {
            notes: notes.to_vec(),
            snapped: 0,
            octave_moved: 0,
        };
    }
    let mut out = Vec::with_capacity(notes.len());
    let (mut snapped, mut octave_moved) = (0, 0);
    for n in notes {
        let mut n = *n;
        let target = i32::from(n.pitch) + semitones;
        match fit_pitch(target, keys) {
            Some((p, s, o)) => {
                n.pitch = p;
                n.flags.snapped |= s;
                n.flags.octave_moved |= o;
                snapped += usize::from(s);
                octave_moved += usize::from(o);
            }
            None => n.pitch = u8::try_from(target.clamp(0, 127)).unwrap_or(n.pitch),
        }
        n.flags.edited = true;
        out.push(n);
    }
    TransposeResult {
        notes: out,
        snapped,
        octave_moved,
    }
}

/// Bulatkan `beat` dan `dur` ke grid terdekat (dur minimal satu grid), lalu urutkan.
pub fn quantize(notes: &[Note], grid: f64) -> Vec<Note> {
    if !(grid.is_finite() && grid > 0.0) {
        return notes.to_vec();
    }
    let mut out: Vec<Note> = notes
        .iter()
        .map(|n| {
            let mut n = *n;
            n.beat = (n.beat / grid).round() * grid;
            n.dur = ((n.dur / grid).round() * grid).max(grid);
            n
        })
        .collect();
    out.sort_by(|a, b| a.beat.total_cmp(&b.beat).then(a.pitch.cmp(&b.pitch)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::tine_index;
    use crate::song::{NoteFlags, Song};
    use crate::tab::to_tab;

    fn note(beat: f64, dur: f64, pitch: u8) -> Note {
        Note {
            beat,
            dur,
            pitch,
            flags: NoteFlags::default(),
        }
    }

    #[test]
    fn old_song_json_still_loads() {
        let json = r#"{"format":1,"id":"x","title":"X","artist":"","bpm":100.0,
            "offset_sec":0.0,"keys":17,"notes":[],
            "audio":[{"kind":"backing","file":"a.mp3"}]}"#;
        let s = Song::from_json(json).unwrap();
        assert_eq!(s.rev, 0);
        assert!(s.sections.is_empty());
        assert_eq!(s.audio[0].semitones, 0);
    }

    #[test]
    fn transpose_up_two_on_17() {
        let r = transpose(&[note(0.0, 1.0, 60), note(1.0, 1.0, 64)], 2, 17);
        let p: Vec<u8> = r.notes.iter().map(|n| n.pitch).collect();
        assert_eq!(p, vec![62, 65]);
        assert_eq!((r.snapped, r.octave_moved), (1, 0));
        assert!(r.notes.iter().all(|n| n.flags.edited));
        assert!(r.notes[1].flags.snapped && !r.notes[0].flags.snapped);
    }

    #[test]
    fn transpose_out_of_range_moves_octave() {
        let r = transpose(&[note(0.0, 1.0, 88)], 5, 17);
        assert_eq!(r.notes[0].pitch, 81);
        assert_eq!((r.snapped, r.octave_moved), (0, 1));
        assert!(r.notes[0].flags.octave_moved);

        let r = transpose(&[note(0.0, 1.0, 60)], -5, 10);
        assert!(r.notes[0].pitch >= 60 && tine_index(10, r.notes[0].pitch).is_some());
        assert_eq!(r.octave_moved, 1);
    }

    #[test]
    fn transpose_zero_is_identity() {
        let mut n = note(0.0, 1.0, 60);
        n.flags.snapped = true;
        let r = transpose(&[n], 0, 17);
        assert_eq!(r.notes, vec![n]);
        assert_eq!((r.snapped, r.octave_moved), (0, 0));
    }

    #[test]
    fn transpose_never_drops_notes() {
        let mut seed = 12345u64;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for keys in [17u8, 10] {
            let notes: Vec<Note> = (0..200)
                .map(|i| note(f64::from(i), 1.0, 40 + (next() % 70) as u8))
                .collect();
            let semis = (next() % 25) as i32 - 12;
            let r = transpose(&notes, semis, keys);
            assert_eq!(r.notes.len(), notes.len());
            assert!(r.notes.iter().all(|n| tine_index(keys, n.pitch).is_some()));
            for s in (-12..=12).filter(|s| *s != 0) {
                let r = transpose(&notes, s, keys);
                assert!(r.notes.iter().all(|n| tine_index(keys, n.pitch).is_some()));
            }
        }
    }

    #[test]
    fn fit_pitch_tie_goes_lower() {
        // 63 berjarak 1 dari 62 dan 1 dari 64 → 62.
        assert_eq!(fit_pitch(63, 17), Some((62, true, false)));
        assert_eq!(fit_pitch(60, 17), Some((60, false, false)));
        assert_eq!(fit_pitch(60, 12), None);
    }

    #[test]
    fn quantize_eighth() {
        let q = quantize(&[note(1.06, 0.44, 60)], 0.125);
        assert_eq!((q[0].beat, q[0].dur), (1.0, 0.5));
        let q = quantize(&[note(0.0, 0.01, 60)], 0.125);
        assert_eq!(q[0].dur, 0.125);
        let q = quantize(&[note(2.0, 1.0, 62), note(0.9, 1.0, 60)], 0.5);
        assert!(q[0].beat <= q[1].beat);
    }

    #[test]
    fn to_tab_caps_rests() {
        let (s, skipped) = to_tab(&[note(0.0, 1.0, 60), note(10_000.0, 1.0, 62)]);
        assert!(s.len() < 2_000, "len = {}", s.len());
        assert_eq!(skipped, 0);
        let back = crate::tab::parse_tab(&s, 17);
        assert_eq!(back.notes.len(), 2);
        assert!((back.notes[1].beat - 10_000.0).abs() < 1e-6);
    }
}
