//! Dokumen editor Studio dengan seleksi dan tumpukan undo/redo.

use std::collections::{BTreeSet, VecDeque};

use crate::layout::{layout, tine_index};
use crate::song::{Note, NoteFlags, Song};
use crate::transpose::{TransposeResult, quantize, transpose};

/// Jumlah langkah undo maksimal yang disimpan.
pub const UNDO_LIMIT: usize = 200;

/// Pitch bilah urut dari rendah ke tinggi (baris editor, bawah = rendah).
pub fn lanes(keys: u8) -> Vec<u8> {
    let Some(tines) = layout(keys) else {
        return Vec::new();
    };
    let mut pitches: Vec<u8> = tines.iter().map(|t| t.pitch).collect();
    pitches.sort_unstable();
    pitches
}

#[derive(Debug, Clone)]
struct Snap {
    song: Song,
    sel: BTreeSet<usize>,
    id: u64,
}

#[derive(Debug, Clone)]
pub struct Doc {
    pub song: Song,
    pub sel: BTreeSet<usize>,
    undo: VecDeque<Snap>,
    redo: Vec<Snap>,
    state_id: u64,
    saved_id: u64,
    next_id: u64,
}

impl Doc {
    pub fn new(mut song: Song) -> Doc {
        song.sort_notes();
        Doc {
            song,
            sel: BTreeSet::new(),
            undo: VecDeque::new(),
            redo: Vec::new(),
            state_id: 0,
            saved_id: 0,
            next_id: 1,
        }
    }

    pub fn dirty(&self) -> bool {
        self.state_id != self.saved_id
    }

    pub fn mark_saved(&mut self) {
        self.saved_id = self.state_id;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop_back() else {
            return false;
        };
        let cur = Snap {
            song: std::mem::replace(&mut self.song, prev.song),
            sel: std::mem::replace(&mut self.sel, prev.sel),
            id: std::mem::replace(&mut self.state_id, prev.id),
        };
        self.redo.push(cur);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        let cur = Snap {
            song: std::mem::replace(&mut self.song, next.song),
            sel: std::mem::replace(&mut self.sel, next.sel),
            id: std::mem::replace(&mut self.state_id, next.id),
        };
        if self.undo.len() == UNDO_LIMIT {
            self.undo.pop_front();
        }
        self.undo.push_back(cur);
        true
    }

    /// Tambah satu not baru dan pilih not baru itu saja; mengembalikan indeksnya setelah diurutkan.
    pub fn add_note(&mut self, beat: f64, pitch: u8, dur: f64) -> usize {
        self.push_undo();
        let beat = if beat.is_finite() { beat.max(0.0) } else { 0.0 };
        let dur = if dur.is_finite() { dur.max(0.0) } else { 0.0 };
        let idx = self.song.notes.len();
        self.song.notes.push(Note {
            beat,
            dur,
            pitch,
            flags: NoteFlags {
                edited: true,
                ..NoteFlags::default()
            },
        });
        self.sel.clear();
        self.sel.insert(idx);
        self.sort_preserving_sel();
        *self.sel.iter().next().expect("not baru selalu terpilih")
    }

    /// Pilih not di `idx`. Jika `additive` false, ganti seleksi; jika true, toggle `idx`.
    pub fn select(&mut self, idx: usize, additive: bool) {
        if !additive {
            self.sel.clear();
        }
        if idx >= self.song.notes.len() {
            return;
        }
        if additive {
            if !self.sel.remove(&idx) {
                self.sel.insert(idx);
            }
        } else {
            self.sel.insert(idx);
        }
    }

    /// Pilih semua not yang beririsan dengan kotak ketukan `[b0, b1]` dan pitch `[p0, p1]`.
    pub fn select_rect(&mut self, b0: f64, b1: f64, p0: u8, p1: u8, additive: bool) {
        if !additive {
            self.sel.clear();
        }
        if !(b0.is_finite() && b1.is_finite()) {
            return;
        }
        let (blo, bhi) = if b0 <= b1 { (b0, b1) } else { (b1, b0) };
        let (plo, phi) = if p0 <= p1 { (p0, p1) } else { (p1, p0) };
        for (i, n) in self.song.notes.iter().enumerate() {
            if n.pitch < plo || n.pitch > phi {
                continue;
            }
            let overlaps = if blo == bhi {
                n.beat <= blo && blo <= n.beat + n.dur
            } else if n.dur <= 0.0 {
                n.beat >= blo && n.beat <= bhi
            } else {
                n.beat < bhi && n.beat + n.dur > blo
            };
            if overlaps {
                self.sel.insert(i);
            }
        }
    }

    pub fn select_all(&mut self) {
        self.sel = (0..self.song.notes.len()).collect();
    }

    pub fn clear_sel(&mut self) {
        self.sel.clear();
    }

    pub fn delete_sel(&mut self) {
        if !self.sel.iter().any(|&i| i < self.song.notes.len()) {
            self.sel.clear();
            return;
        }
        self.push_undo();
        let sel = std::mem::take(&mut self.sel);
        let mut idx = 0usize;
        self.song.notes.retain(|_| {
            let keep = !sel.contains(&idx);
            idx += 1;
            keep
        });
    }

    /// Geser not terpilih sebesar `d_beat` ketukan dan `d_lane` baris bilah.
    pub fn move_sel(&mut self, d_beat: f64, d_lane: i32) {
        if self.sel.is_empty() || !d_beat.is_finite() || (d_beat == 0.0 && d_lane == 0) {
            return;
        }
        let lane_pitches = lanes(self.song.keys);
        let updates: Vec<(usize, f64, u8)> = self
            .sel
            .iter()
            .filter_map(|&idx| {
                let n = self.song.notes.get(idx)?;
                let new_beat = (n.beat + d_beat).max(0.0);
                let new_pitch = if d_lane != 0 && !lane_pitches.is_empty() {
                    let cur = lane_pitches
                        .iter()
                        .enumerate()
                        .min_by_key(|&(_, &p)| ((i32::from(p) - i32::from(n.pitch)).abs(), p))
                        .map(|(i, _)| i)
                        .unwrap_or(0);
                    let target = (cur as isize)
                        .saturating_add(d_lane as isize)
                        .clamp(0, (lane_pitches.len() - 1) as isize)
                        as usize;
                    lane_pitches[target]
                } else {
                    n.pitch
                };
                (new_beat != n.beat || new_pitch != n.pitch).then_some((idx, new_beat, new_pitch))
            })
            .collect();
        if updates.is_empty() {
            return;
        }
        self.push_undo();
        for (idx, new_beat, new_pitch) in updates {
            let n = &mut self.song.notes[idx];
            n.beat = new_beat;
            n.pitch = new_pitch;
            n.flags.edited = true;
        }
        self.sort_preserving_sel();
    }

    /// Ubah panjang not terpilih sebesar `d_dur`, dengan panjang minimal `grid`.
    pub fn resize_sel(&mut self, d_dur: f64, grid: f64) {
        if self.sel.is_empty() || !d_dur.is_finite() || d_dur == 0.0 {
            return;
        }
        let min_dur = if grid.is_finite() && grid > 0.0 {
            grid
        } else {
            0.0
        };
        let updates: Vec<(usize, f64)> = self
            .sel
            .iter()
            .filter_map(|&idx| {
                let n = self.song.notes.get(idx)?;
                let new_dur = (n.dur + d_dur).max(min_dur);
                (new_dur != n.dur).then_some((idx, new_dur))
            })
            .collect();
        if updates.is_empty() {
            return;
        }
        self.push_undo();
        for (idx, new_dur) in updates {
            let n = &mut self.song.notes[idx];
            n.dur = new_dur;
            n.flags.edited = true;
        }
    }

    /// Geser not terpilih sebesar `dir` oktaf; mengembalikan jumlah not yang ditolak karena keluar jangkauan.
    pub fn octave_sel(&mut self, dir: i32) -> usize {
        if self.sel.is_empty() || dir == 0 {
            return 0;
        }
        let delta = dir.saturating_mul(12);
        let mut updates = Vec::new();
        let mut rejected = 0usize;
        for &idx in &self.sel {
            let Some(n) = self.song.notes.get(idx) else {
                continue;
            };
            let target = i32::from(n.pitch).saturating_add(delta);
            match u8::try_from(target)
                .ok()
                .filter(|&p| tine_index(self.song.keys, p).is_some())
            {
                Some(p) => updates.push((idx, p)),
                None => rejected += 1,
            }
        }
        if !updates.is_empty() {
            self.push_undo();
            for (idx, p) in updates {
                let n = &mut self.song.notes[idx];
                n.pitch = p;
                n.flags.edited = true;
            }
            self.sort_preserving_sel();
        }
        rejected
    }

    /// Transposisi semua not (−12..=12) dan perbarui `semitones` di semua trek audio (dijepit −12..=12).
    pub fn apply_transpose(&mut self, semitones: i32) -> TransposeResult {
        let semitones = semitones.clamp(-12, 12);
        if semitones == 0 {
            return TransposeResult {
                notes: self.song.notes.clone(),
                snapped: 0,
                octave_moved: 0,
            };
        }
        self.push_undo();
        let mut res = transpose(&self.song.notes, semitones, self.song.keys);
        self.song.notes = res.notes;
        self.sort_preserving_sel();
        for track in &mut self.song.audio {
            let next = (i32::from(track.semitones) + semitones).clamp(-12, 12);
            track.semitones = next as i8;
        }
        res.notes = self.song.notes.clone();
        res
    }

    /// Kuantisasi semua not ke `grid`; menandai `flags.edited = true` pada not yang berubah.
    pub fn apply_quantize(&mut self, grid: f64) {
        if !(grid.is_finite() && grid > 0.0) || self.song.notes.is_empty() {
            return;
        }
        let mut next = Vec::with_capacity(self.song.notes.len());
        let mut changed = false;
        for n in &self.song.notes {
            let mut q = quantize(std::slice::from_ref(n), grid)[0];
            if q.beat != n.beat || q.dur != n.dur {
                q.flags.edited = true;
                changed = true;
            }
            next.push(q);
        }
        if !changed {
            return;
        }
        self.push_undo();
        self.song.notes = next;
        self.sort_preserving_sel();
    }

    /// Ganti seluruh daftar not (mis. impor tab), bersihkan seleksi, dan urutkan.
    pub fn replace_notes(&mut self, notes: Vec<Note>) {
        self.push_undo();
        self.song.notes = notes;
        self.sel.clear();
        self.song.sort_notes();
    }

    /// Ubah metadata lagu (judul, artis, bpm, offset, bagian) sambil mencatat ke undo.
    pub fn set_meta(&mut self, f: impl FnOnce(&mut Song)) {
        self.push_undo();
        f(&mut self.song);
    }

    fn push_undo(&mut self) {
        if self.undo.len() == UNDO_LIMIT {
            self.undo.pop_front();
        }
        self.undo.push_back(Snap {
            song: self.song.clone(),
            sel: self.sel.clone(),
            id: self.state_id,
        });
        self.redo.clear();
        self.state_id = self.next_id;
        self.next_id += 1;
    }

    fn sort_preserving_sel(&mut self) {
        let mut tagged: Vec<(Note, bool)> = self
            .song
            .notes
            .drain(..)
            .enumerate()
            .map(|(i, n)| (n, self.sel.contains(&i)))
            .collect();
        tagged.sort_by(|(a, _), (b, _)| a.beat.total_cmp(&b.beat).then(a.pitch.cmp(&b.pitch)));
        self.sel.clear();
        for (i, (note, selected)) in tagged.into_iter().enumerate() {
            self.song.notes.push(note);
            if selected {
                self.sel.insert(i);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::{AudioKind, AudioTrack, NoteFlags};

    fn empty_song() -> Song {
        Song::new("test", "Test", 100.0, 17)
    }

    fn note(beat: f64, dur: f64, pitch: u8) -> Note {
        Note {
            beat,
            dur,
            pitch,
            flags: NoteFlags::default(),
        }
    }

    #[test]
    fn lanes_17_ascending() {
        let l = lanes(17);
        assert_eq!(l.len(), 17);
        assert_eq!(l[0], 60);
        assert_eq!(l[16], 88);
        assert!(l.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn add_then_undo_redo() {
        let mut doc = Doc::new(empty_song());
        assert!(!doc.dirty());
        assert!(!doc.can_undo());
        assert!(!doc.can_redo());

        let idx = doc.add_note(1.0, 60, 0.5);
        assert_eq!(idx, 0);
        assert_eq!(doc.song.notes.len(), 1);
        assert_eq!(doc.sel, BTreeSet::from([0]));
        assert!(doc.dirty());
        assert!(doc.can_undo());

        assert!(doc.undo());
        assert_eq!(doc.song.notes.len(), 0);
        assert!(!doc.dirty());
        assert!(!doc.can_undo());
        assert!(doc.can_redo());

        assert!(doc.redo());
        assert_eq!(doc.song.notes.len(), 1);
        assert!(doc.dirty());
        assert!(!doc.can_redo());
    }

    #[test]
    fn move_by_lane_stays_on_tines() {
        let l = lanes(17);
        let mut doc = Doc::new(empty_song());
        doc.add_note(0.0, l[0], 1.0);
        doc.move_sel(0.0, 2);
        assert_eq!(doc.song.notes[0].pitch, l[2]);

        doc.move_sel(0.0, 100);
        assert_eq!(doc.song.notes[0].pitch, *l.last().unwrap());

        doc.move_sel(0.0, -100);
        assert_eq!(doc.song.notes[0].pitch, l[0]);
    }

    #[test]
    fn move_keeps_beat_non_negative() {
        let mut doc = Doc::new(empty_song());
        doc.add_note(1.0, 60, 1.0);
        doc.move_sel(-5.0, 0);
        assert_eq!(doc.song.notes[0].beat, 0.0);
    }

    #[test]
    fn resize_min_one_grid() {
        let mut doc = Doc::new(empty_song());
        doc.add_note(0.0, 60, 1.0);
        doc.resize_sel(-10.0, 0.25);
        assert_eq!(doc.song.notes[0].dur, 0.25);
    }

    #[test]
    fn selection_survives_sort() {
        let mut song = empty_song();
        song.notes = vec![
            note(0.0, 0.5, 60),
            note(1.0, 0.5, 64),
            note(2.0, 0.5, 67),
            note(3.0, 0.5, 72),
        ];
        let mut doc = Doc::new(song);
        doc.select(0, false);
        doc.select(1, true);
        // Pindahkan not di beat 0 dan 1 sebesar +5 ketukan melewati beat 2 dan 3.
        doc.move_sel(5.0, 0);

        let selected_pitches: Vec<u8> = doc.sel.iter().map(|&i| doc.song.notes[i].pitch).collect();
        let selected_beats: Vec<f64> = doc.sel.iter().map(|&i| doc.song.notes[i].beat).collect();
        assert_eq!(doc.sel, BTreeSet::from([2, 3]));
        assert_eq!(selected_pitches, vec![60, 64]);
        assert_eq!(selected_beats, vec![5.0, 6.0]);
    }

    #[test]
    fn undo_limit() {
        let mut doc = Doc::new(empty_song());
        for i in 0..250 {
            doc.add_note(f64::from(i), 60, 0.5);
        }
        let mut undone = 0;
        while doc.undo() {
            undone += 1;
        }
        assert_eq!(undone, UNDO_LIMIT);
        assert_eq!(doc.song.notes.len(), 50);
    }

    #[test]
    fn edit_marks_flag() {
        let mut song = empty_song();
        song.notes = vec![note(0.0, 1.0, 60), note(2.0, 1.0, 64)];
        let mut doc = Doc::new(song);
        assert!(!doc.song.notes[0].flags.edited);
        assert!(!doc.song.notes[1].flags.edited);

        doc.select(0, false);
        doc.move_sel(0.5, 0);
        assert!(doc.song.notes[0].flags.edited);
        assert!(!doc.song.notes[1].flags.edited);

        doc.select(1, false);
        doc.resize_sel(0.5, 0.25);
        assert!(doc.song.notes[1].flags.edited);
    }

    #[test]
    fn octave_out_of_range_rejected() {
        let mut song = empty_song();
        song.notes = vec![note(0.0, 1.0, 88)]; // E6 di 17 bilah
        let mut doc = Doc::new(song);
        doc.select(0, false);
        let rejected = doc.octave_sel(1);
        assert_eq!(rejected, 1);
        assert_eq!(doc.song.notes[0].pitch, 88);
        assert!(!doc.dirty());
    }

    #[test]
    fn transpose_updates_audio_semitones() {
        let mut song = empty_song();
        song.notes = vec![note(0.0, 1.0, 60)];
        song.audio.push(AudioTrack {
            kind: AudioKind::Backing,
            file: "backing.mp3".into(),
            semitones: 0,
        });
        let mut doc = Doc::new(song);

        doc.apply_transpose(3);
        assert_eq!(doc.song.audio[0].semitones, 3);

        doc.apply_transpose(12);
        assert_eq!(doc.song.audio[0].semitones, 12);

        assert!(doc.undo());
        assert_eq!(doc.song.audio[0].semitones, 3);
    }

    #[test]
    fn apply_transpose_clamps_argument() {
        let mut song = empty_song();
        song.notes = vec![note(0.0, 1.0, 60)];
        song.audio.push(AudioTrack {
            kind: AudioKind::Original,
            file: "orig.mp3".into(),
            semitones: 0,
        });
        let mut doc = Doc::new(song);
        doc.apply_transpose(24);
        assert_eq!(doc.song.notes[0].pitch, 72);
        assert_eq!(doc.song.audio[0].semitones, 12);
    }

    #[test]
    fn apply_quantize_marks_only_changed_notes() {
        let mut song = empty_song();
        song.notes = vec![note(0.0, 0.5, 60), note(1.06, 0.44, 64)];
        let mut doc = Doc::new(song);
        doc.apply_quantize(0.125);
        assert_eq!((doc.song.notes[0].beat, doc.song.notes[0].dur), (0.0, 0.5));
        assert!(!doc.song.notes[0].flags.edited);
        assert_eq!((doc.song.notes[1].beat, doc.song.notes[1].dur), (1.0, 0.5));
        assert!(doc.song.notes[1].flags.edited);
    }

    #[test]
    fn select_rect_delete_replace_meta_and_mark_saved() {
        let mut song = empty_song();
        song.notes = vec![note(0.0, 1.0, 60), note(1.0, 1.0, 64), note(2.0, 1.0, 72)];
        let mut doc = Doc::new(song);

        doc.select_rect(1.0, 2.0, 60, 67, false);
        assert_eq!(doc.sel, BTreeSet::from([1]));

        doc.delete_sel();
        assert_eq!(doc.song.notes.len(), 2);
        assert!(doc.sel.is_empty());
        assert!(doc.dirty());

        doc.mark_saved();
        assert!(!doc.dirty());

        doc.set_meta(|s| s.title = "Baru".into());
        assert_eq!(doc.song.title, "Baru");
        assert!(doc.dirty());

        assert!(doc.undo());
        assert_eq!(doc.song.title, "Test");
        assert!(!doc.dirty());

        doc.replace_notes(vec![note(3.0, 0.5, 67), note(0.5, 0.5, 60)]);
        assert_eq!(doc.song.notes[0].beat, 0.5);
        assert_eq!(doc.song.notes[1].beat, 3.0);
        assert!(doc.sel.is_empty());

        doc.select_all();
        assert_eq!(doc.sel, BTreeSet::from([0, 1]));
        doc.clear_sel();
        assert!(doc.sel.is_empty());
    }
}
