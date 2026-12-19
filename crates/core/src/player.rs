//! Transport pemutar: posisi ketukan, mode tunggu, loop A-B dan tempo bertahap.
//! Logika murni, tanpa I/O. `song.notes` diasumsikan terurut menurut `beat`.

use crate::song::Song;

const EPS: f64 = 1e-9;

/// Mundur sampai sebesar ini (ketukan) saat `sync_to` dianggap jitter dan diabaikan.
pub const SYNC_BACK_TOLERANCE_BEATS: f64 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Run,
    Wait,
}

/// Kenaikan `speed` tiap putaran loop, sampai `max`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ramp {
    pub step: f64,
    pub max: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    pub beat: f64,
    pub mode: Mode,
    pub speed: f64,
    pub waiting: bool,
    pub loop_ab: Option<(f64, f64)>,
    pub ramp: Option<Ramp>,
    /// Indeks not pertama yang belum dibunyikan (selalu awal sebuah kelompok).
    next: usize,
    /// Kelompok berikutnya sudah dilepas lewat `release()`.
    granted: bool,
}

/// Ketukan yang berlalu dalam `dt_sec` detik; dt dibatasi 0,1 detik per frame.
pub fn beats_for(dt_sec: f64, bpm: f64, speed: f64) -> f64 {
    dt_sec.min(0.1) * bpm / 60.0 * speed
}

/// Posisi ketukan dari waktu audio.
pub fn audio_beat(t_sec: f64, offset_sec: f64, latency_sec: f64, bpm: f64) -> f64 {
    (t_sec - offset_sec - latency_sec) * bpm / 60.0
}

/// Indeks setelah kelompok (beat sama dalam 1e-9) yang dimulai di `i`.
fn group_end(song: &Song, i: usize) -> usize {
    let b = song.notes[i].beat;
    let mut j = i + 1;
    while j < song.notes.len() && (song.notes[j].beat - b).abs() <= EPS {
        j += 1;
    }
    j
}

impl Player {
    /// Loop hanya aktif jika `b > a`; selain itu diabaikan.
    fn active_loop(&self) -> Option<(f64, f64)> {
        self.loop_ab.filter(|&(a, b)| b > a + EPS)
    }

    pub fn new(lead_beats: f64) -> Self {
        Player {
            beat: -lead_beats,
            mode: Mode::Run,
            speed: 1.0,
            waiting: false,
            loop_ab: None,
            ramp: None,
            next: 0,
            granted: false,
        }
    }

    pub fn restart(&mut self, lead_beats: f64) {
        self.beat = -lead_beats;
        self.next = 0;
        self.waiting = false;
        self.granted = false;
    }

    /// Lompat ke `beat` tanpa membunyikan not yang dilewati.
    pub fn seek(&mut self, song: &Song, beat: f64) {
        self.beat = beat;
        self.next = song
            .notes
            .iter()
            .position(|n| n.beat >= beat - EPS)
            .unwrap_or(song.notes.len());
        self.waiting = false;
        self.granted = false;
    }

    /// Majukan `d_beats` (negatif dianggap 0); kembalikan indeks not yang berbunyi.
    pub fn advance(&mut self, song: &Song, d_beats: f64) -> Vec<usize> {
        let target = self.beat + d_beats.max(0.0);
        let wrap = match self.active_loop() {
            Some((_, b)) if target >= b => Some(b),
            _ => None,
        };
        let limit = wrap.unwrap_or(target);
        let mut fired = Vec::new();

        while self.next < song.notes.len() {
            let gb = song.notes[self.next].beat;
            let reachable = match wrap {
                // Kelompok tepat di b tidak dibunyikan.
                Some(b) => gb < b - EPS,
                None => gb <= limit + EPS,
            };
            if !reachable {
                break;
            }
            if self.mode == Mode::Wait {
                if self.granted {
                    self.granted = false;
                } else {
                    self.beat = gb;
                    self.waiting = true;
                    return fired;
                }
            }
            let end = group_end(song, self.next);
            fired.extend(self.next..end);
            self.next = end;
        }

        match (wrap, self.active_loop()) {
            (Some(_), Some((a, _))) => {
                self.seek(song, a);
                if let Some(r) = self.ramp {
                    self.speed = (self.speed + r.step).min(r.max);
                }
            }
            _ => self.beat = target,
        }
        fired
    }

    /// Lepas penantian; true jika memang sedang menunggu.
    pub fn release(&mut self) -> bool {
        if self.waiting {
            self.waiting = false;
            self.granted = true;
            true
        } else {
            false
        }
    }

    /// Ikuti posisi audio.
    ///
    /// - Sedang `waiting`: tidak melakukan apa-apa. Pemanggil tidak boleh
    ///   mengandalkan `sync_to` saat menunggu, dan saat `release()` harus
    ///   men-seek audio ke beat kelompok yang ditunggu.
    /// - Mundur sampai `SYNC_BACK_TOLERANCE_BEATS`: diabaikan (tanpa bunyi ulang).
    /// - Mundur lebih jauh atau maju > 1 ketukan: `seek` tanpa suara.
    /// - Selain itu `advance(target - beat)`.
    pub fn sync_to(&mut self, song: &Song, target: f64) -> Vec<usize> {
        if self.waiting {
            return Vec::new();
        }
        if target < self.beat && self.beat - target <= SYNC_BACK_TOLERANCE_BEATS {
            return Vec::new();
        }
        if target < self.beat || target - self.beat > 1.0 {
            self.seek(song, target);
            return Vec::new();
        }
        self.advance(song, target - self.beat)
    }

    pub fn ended(&self, song: &Song) -> bool {
        self.active_loop().is_none() && self.beat >= song.len_beats() + 1.0
    }

    /// Beat kelompok berikutnya yang belum dibunyikan.
    pub fn next_beat(&self, song: &Song) -> Option<f64> {
        song.notes.get(self.next).map(|n| n.beat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::Note;

    fn song() -> Song {
        let mut s = Song::new("t", "T", 120.0, 17);
        for (beat, pitch) in [(0.0, 60), (1.0, 62), (1.0, 64), (3.0, 65)] {
            s.notes.push(Note {
                beat,
                dur: 1.0,
                pitch,
                flags: Default::default(),
            });
        }
        s.sort_notes();
        s
    }

    #[test]
    fn run_mode_hits() {
        let s = song();
        let mut p = Player::new(0.0);
        assert_eq!(p.advance(&s, 1.5), vec![0, 1, 2]);
        assert_eq!(p.advance(&s, 2.0), vec![3]);
    }

    #[test]
    fn wait_mode_stops() {
        let s = song();
        let mut p = Player::new(0.0);
        p.mode = Mode::Wait;
        assert_eq!(p.advance(&s, 5.0), Vec::<usize>::new());
        assert_eq!(p.beat, 0.0);
        assert!(p.waiting);
        assert!(p.release());
        assert_eq!(p.advance(&s, 0.01), vec![0]);
        assert_eq!(p.advance(&s, 5.0), Vec::<usize>::new());
        assert_eq!(p.beat, 1.0);
        assert!(p.waiting);
    }

    #[test]
    fn release_when_not_waiting() {
        let mut p = Player::new(0.0);
        assert!(!p.release());
    }

    #[test]
    fn loop_and_ramp() {
        let s = song();
        let mut p = Player::new(0.0);
        p.loop_ab = Some((0.0, 2.0));
        p.ramp = Some(Ramp {
            step: 0.1,
            max: 1.2,
        });
        p.speed = 1.0;
        p.advance(&s, 2.5);
        assert!(p.beat < 2.0);
        assert_eq!(p.beat, 0.0);
        assert_eq!(p.speed, 1.1);
        for _ in 0..3 {
            p.advance(&s, 2.5);
        }
        assert_eq!(p.speed, 1.2);
    }

    #[test]
    fn seek_skips_past_notes() {
        let s = song();
        let mut p = Player::new(0.0);
        p.seek(&s, 1.5);
        assert_eq!(p.advance(&s, 0.1), Vec::<usize>::new());
        assert_eq!(p.next_beat(&s), Some(3.0));
    }

    #[test]
    fn big_dt_capped() {
        assert_eq!(beats_for(5.0, 120.0, 1.0), 0.2);
    }

    #[test]
    fn sync_jump_no_burst() {
        let s = song();
        let mut p = Player::new(0.0);
        assert_eq!(p.sync_to(&s, 3.5), Vec::<usize>::new());
        assert_eq!(p.beat, 3.5);
    }

    #[test]
    fn audio_beat_formula() {
        assert_eq!(audio_beat(2.0, 0.5, 0.0, 120.0), 3.0);
    }

    #[test]
    fn ended_and_negative_dt() {
        let s = song();
        let mut p = Player::new(2.0);
        assert!(!p.ended(&s));
        assert_eq!(p.advance(&s, -1.0), Vec::<usize>::new());
        assert_eq!(p.beat, -2.0);
        p.advance(&s, 100.0);
        assert!(p.ended(&s));
        p.loop_ab = Some((0.0, 2.0));
        assert!(!p.ended(&s));
    }

    #[test]
    fn sync_small_backward_jitter_no_refire() {
        let s = song();
        let mut p = Player::new(0.0);
        assert_eq!(p.advance(&s, 1.0), vec![0, 1, 2]);
        assert_eq!(p.sync_to(&s, 0.98), Vec::<usize>::new());
        assert_eq!(p.beat, 1.0);
        assert_eq!(p.advance(&s, 0.1), Vec::<usize>::new());
    }

    #[test]
    fn sync_ignored_while_waiting() {
        let s = song();
        let mut p = Player::new(0.0);
        p.mode = Mode::Wait;
        p.advance(&s, 5.0);
        assert!(p.waiting);
        let b = p.beat;
        assert_eq!(p.sync_to(&s, b - 0.5), Vec::<usize>::new());
        assert!(p.waiting);
        assert_eq!(p.beat, b);
        assert!(p.release());
    }

    #[test]
    fn degenerate_loop_ignored() {
        let s = song();
        let mut p = Player::new(0.0);
        p.loop_ab = Some((2.0, 2.0));
        p.ramp = Some(Ramp {
            step: 0.1,
            max: 1.2,
        });
        assert_eq!(p.advance(&s, 1.5), vec![0, 1, 2]);
        assert_eq!(p.beat, 1.5);
        assert_eq!(p.speed, 1.0);
    }

    #[test]
    fn loop_boundary_notes() {
        let s = song();
        let mut p = Player::new(0.0);
        p.loop_ab = Some((0.0, 1.0));
        // Not di b=1.0 tidak berbunyi sebelum wrap.
        assert_eq!(p.advance(&s, 1.5), vec![0]);
        assert_eq!(p.beat, 0.0);
        // Not di a=0.0 berbunyi pada advance berikutnya.
        assert_eq!(p.advance(&s, 0.1), vec![0]);
    }
}
