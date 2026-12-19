//! Geometri murni lini waktu editor Studio (bebas `web-sys`, diuji di host).

use std::ops::Range;

use kalitune_core::song::Note;

/// Lebar baku kolom label bilah di sisi kiri kanvas (piksel).
pub const LEFT_GUTTER_PX: f64 = 56.0;

/// Tinggi baku penggaris atas (nomor birama dan penanda bagian, piksel).
pub const RULER_HEIGHT_PX: f64 = 24.0;

/// Lebar zona tarik tepi kanan not untuk mengubah panjang (piksel).
pub const RIGHT_EDGE_PX: f64 = 6.0;

/// Lebar tampilan minimum satu not agar tetap terlihat dan bisa diklik (piksel).
pub const MIN_NOTE_PX: f64 = 8.0;

/// Batas zoom horizontal (piksel per ketukan).
pub const MIN_PX_PER_BEAT: f64 = 8.0;
pub const MAX_PX_PER_BEAT: f64 = 640.0;

/// Parameter kamera dan tata letak kanvas lini waktu editor.
///
/// Urutan jalur (lane): **bawah-ke-atas** (konvensi piano-roll, selaras dengan
/// `kalitune_core::edit::lanes` yang mengembalikan pitch menaik):
/// - `lane = 0` adalah nada terendah (C4) di baris paling bawah (`y = top + (lanes - 1) * lane_h`).
/// - `lane = lanes - 1` adalah nada tertinggi di baris paling atas (`y = top`).
///
/// Kolom kiri `[0, left)` memuat label bilah; penggaris atas `[0, top)` memuat
/// nomor birama dan penanda bagian.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub beat0: f64,
    pub px_per_beat: f64,
    pub lane_h: f64,
    pub top: f64,
    pub left: f64,
    pub lanes: usize,
}

/// Bagian not yang terkena klik/kursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Body,
    RightEdge,
}

/// Data puncak gelombang audio per ember untuk digambar di belakang lini waktu.
///
/// Ember ke-`i` mewakili rentang waktu audio `[i * sec_per_bucket, (i + 1) * sec_per_bucket)` detik.
#[derive(Debug, Clone, Copy)]
pub struct Waveform<'a> {
    pub buckets: &'a [(f32, f32)],
    pub sec_per_bucket: f64,
}

impl View {
    /// Koordinat horizontal (piksel) untuk posisi ketukan `beat`.
    pub fn x_of(&self, beat: f64) -> f64 {
        self.left + (beat - self.beat0) * self.px_per_beat
    }

    /// Posisi ketukan pada koordinat horizontal `x` (piksel).
    pub fn beat_at(&self, x: f64) -> f64 {
        if self.px_per_beat <= 0.0 || !self.px_per_beat.is_finite() {
            return self.beat0;
        }
        self.beat0 + (x - self.left) / self.px_per_beat
    }

    /// Koordinat vertikal sisi atas jalur `lane` (piksel; `lane = 0` di bawah).
    pub fn lane_y(&self, lane: usize) -> f64 {
        if self.lanes == 0 {
            return self.top;
        }
        self.top + ((self.lanes as isize - 1 - lane as isize) as f64) * self.lane_h
    }

    /// Indeks jalur pada koordinat vertikal `y`, atau `None` jika di luar area jalur.
    pub fn lane_at(&self, y: f64) -> Option<usize> {
        if self.lanes == 0
            || !y.is_finite()
            || !self.lane_h.is_finite()
            || self.lane_h <= 0.0
            || y < self.top
        {
            return None;
        }
        let row = ((y - self.top) / self.lane_h).floor() as isize;
        if row < 0 || row >= self.lanes as isize {
            return None;
        }
        Some(self.lanes - 1 - row as usize)
    }

    /// Perbesar/perkecil skala horizontal sebesar `factor` sambil mempertahankan
    /// ketukan tepat di bawah kursor `x`.
    pub fn zoom_at(&mut self, x: f64, factor: f64) {
        if !x.is_finite()
            || !factor.is_finite()
            || factor <= 0.0
            || !self.px_per_beat.is_finite()
            || self.px_per_beat <= 0.0
        {
            return;
        }
        let anchor = self.beat_at(x);
        let next_ppb = (self.px_per_beat * factor).clamp(MIN_PX_PER_BEAT, MAX_PX_PER_BEAT);
        self.px_per_beat = next_ppb;
        self.beat0 = anchor - (x - self.left) / next_ppb;
    }

    /// Rentang ketukan `(awal, akhir)` yang terlihat di area `[left, width]`.
    pub fn visible_beats(&self, width: f64) -> (f64, f64) {
        if !width.is_finite()
            || width <= self.left
            || !self.px_per_beat.is_finite()
            || self.px_per_beat <= 0.0
        {
            return (self.beat0, self.beat0);
        }
        (self.beat0, self.beat_at(width))
    }

    /// Padding vertikal antara tepi jalur dan kotak not agar not antar jalur berdekatan tidak menempel.
    fn note_pad_y(&self) -> f64 {
        (self.lane_h * 0.12)
            .clamp(1.5, 4.0)
            .min(self.lane_h * 0.4)
            .max(0.0)
    }
}

/// Bulatkan ketukan ke kelipatan `grid` terdekat.
/// Jika `grid <= 0` atau bukan angka hingga, kembalikan `beat` apa adanya.
pub fn snap(beat: f64, grid: f64) -> f64 {
    if !beat.is_finite() || !grid.is_finite() || grid <= 0.0 {
        return beat;
    }
    ((beat / grid).round() * grid) + 0.0
}

/// Persegi panjang gambar/klik `(x, y, w, h)` untuk sebuah not pada jalur `lane`.
pub fn note_rect(note: &Note, lane: usize, view: &View) -> (f64, f64, f64, f64) {
    let x = view.x_of(note.beat);
    let dur = if note.dur.is_finite() {
        note.dur.max(0.0)
    } else {
        0.0
    };
    let w = (dur * view.px_per_beat).max(MIN_NOTE_PX);
    let pad = view.note_pad_y();
    let y = view.lane_y(lane) + pad;
    let h = (view.lane_h - 2.0 * pad).max(1.0);
    (x, y, w, h)
}

/// Uji klik `(x, y)` terhadap daftar not. Mengembalikan `(indeks_not, bagian)` untuk
/// not paling atas yang terkena; tepi kanan (`RIGHT_EDGE_PX` = 6 px terakhir) mengembalikan `Hit::RightEdge`.
pub fn hit_note(notes: &[Note], lanes: &[u8], view: &View, x: f64, y: f64) -> Option<(usize, Hit)> {
    if !x.is_finite()
        || !y.is_finite()
        || x < view.left
        || y < view.top
        || !view.px_per_beat.is_finite()
        || view.px_per_beat <= 0.0
        || !view.lane_h.is_finite()
        || view.lane_h <= 0.0
    {
        return None;
    }
    let lane = view.lane_at(y)?;
    let pitch = *lanes.get(lane)?;
    let pad = view.note_pad_y();
    let ny = view.lane_y(lane) + pad;
    let nh = (view.lane_h - 2.0 * pad).max(1.0);
    if y < ny || y > ny + nh {
        return None;
    }

    for (idx, n) in notes.iter().enumerate().rev() {
        if n.pitch != pitch {
            continue;
        }
        let (nx, _, nw, _) = note_rect(n, lane, view);
        if x >= nx && x <= nx + nw {
            let edge = RIGHT_EDGE_PX.min(nw * 0.5);
            let hit = if x >= nx + nw - edge {
                Hit::RightEdge
            } else {
                Hit::Body
            };
            return Some((idx, hit));
        }
    }
    None
}

/// Hitung `(min, max)` amplitudo per ember dari sampel PCM mono `samples`.
pub fn peaks(samples: &[f32], buckets: usize) -> Vec<(f32, f32)> {
    if samples.is_empty() || buckets == 0 {
        return Vec::new();
    }
    let len = samples.len() as u64;
    let b = buckets as u64;
    let mut out = Vec::with_capacity(buckets);
    for i in 0..buckets {
        let start = ((i as u64 * len) / b) as usize;
        let end = ((((i as u64 + 1) * len) / b) as usize)
            .max(start + 1)
            .min(samples.len());
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for &s in &samples[start..end] {
            if s.is_finite() {
                if s < lo {
                    lo = s;
                }
                if s > hi {
                    hi = s;
                }
            }
        }
        if lo.is_finite() && hi.is_finite() {
            out.push((lo, hi));
        } else {
            out.push((0.0, 0.0));
        }
    }
    out
}

/// Indeks not yang beririsan secara horizontal dengan area terlihat `[view.left, width]`.
/// Mengasumsikan `notes` terurut menurut `beat` (seperti di `Song`).
pub fn visible_note_indices(notes: &[Note], view: &View, width: f64) -> Vec<usize> {
    if notes.is_empty()
        || !width.is_finite()
        || width <= view.left
        || !view.px_per_beat.is_finite()
        || view.px_per_beat <= 0.0
    {
        return Vec::new();
    }
    let (b_start, b_end) = view.visible_beats(width);
    let min_dur = MIN_NOTE_PX / view.px_per_beat;
    let end = notes.partition_point(|n| n.beat <= b_end);
    let mut out = Vec::new();
    for (i, n) in notes[..end].iter().enumerate() {
        let dur = if n.dur.is_finite() {
            n.dur.max(0.0)
        } else {
            0.0
        };
        if n.beat + dur.max(min_dur) >= b_start {
            out.push(i);
        }
    }
    out
}

/// Rentang indeks ember gelombang audio yang terlihat di `[view.left, width]`.
/// Posisi x ember dihitung dari `audio_beat(t, offset_sec, 0.0, bpm)`.
pub fn visible_peak_range(
    len: usize,
    sec_per_bucket: f64,
    offset_sec: f64,
    bpm: f64,
    view: &View,
    width: f64,
) -> Range<usize> {
    if len == 0
        || !sec_per_bucket.is_finite()
        || sec_per_bucket <= 0.0
        || !offset_sec.is_finite()
        || !bpm.is_finite()
        || bpm <= 0.0
        || !width.is_finite()
        || width <= view.left
        || !view.px_per_beat.is_finite()
        || view.px_per_beat <= 0.0
    {
        return 0..0;
    }
    let (b_start, b_end) = view.visible_beats(width);
    let t_start = offset_sec + b_start * 60.0 / bpm;
    let t_end = offset_sec + b_end * 60.0 / bpm;
    if t_end < 0.0 {
        return 0..0;
    }
    let start = if t_start <= 0.0 {
        0
    } else {
        let idx = (t_start / sec_per_bucket).floor();
        if idx >= len as f64 { len } else { idx as usize }
    };
    let end_f = (t_end / sec_per_bucket).floor() + 1.0;
    let end = if end_f <= 0.0 {
        0
    } else if end_f >= len as f64 {
        len
    } else {
        end_f as usize
    };
    start..end.max(start)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use kalitune_core::{edit::lanes, song::NoteFlags};

    use super::*;

    fn sample_view() -> View {
        View {
            beat0: 2.0,
            px_per_beat: 80.0,
            lane_h: 24.0,
            top: RULER_HEIGHT_PX,
            left: LEFT_GUTTER_PX,
            lanes: 17,
        }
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
    fn x_beat_roundtrip() {
        let v = sample_view();
        for b in [0.0, 2.0, 3.75, 16.5, -1.25] {
            let x = v.x_of(b);
            assert!((v.beat_at(x) - b).abs() < 1e-9, "beat {b} -> x {x}");
        }
        assert!((v.x_of(v.beat0) - v.left).abs() < 1e-9);
    }

    #[test]
    fn zoom_keeps_cursor_beat() {
        let mut v = sample_view();
        let cursor_x = 316.0;
        let before = v.beat_at(cursor_x);
        v.zoom_at(cursor_x, 2.0);
        let after = v.beat_at(cursor_x);
        assert!(
            (after - before).abs() < 1e-9,
            "before={before}, after={after}"
        );
        assert!((v.px_per_beat - 160.0).abs() < 1e-9);

        v.zoom_at(cursor_x, 0.5);
        assert!((v.beat_at(cursor_x) - before).abs() < 1e-9);
        assert!((v.px_per_beat - 80.0).abs() < 1e-9);
    }

    #[test]
    fn snap_quarter() {
        assert!((snap(1.13, 0.25) - 1.25).abs() < 1e-9);
        assert!((snap(1.12, 0.25) - 1.0).abs() < 1e-9);
        assert!((snap(0.0, 0.25) - 0.0).abs() < 1e-9);
    }

    #[test]
    fn hit_right_edge() {
        let l = lanes(17);
        let v = View {
            beat0: 0.0,
            ..sample_view()
        };
        let notes = vec![note(1.0, 1.0, l[4])];
        let (nx, ny, nw, nh) = note_rect(&notes[0], 4, &v);
        let cy = ny + nh * 0.5;

        // Di dalam badan not (jauh dari tepi kanan 6 px)
        assert_eq!(
            hit_note(&notes, &l, &v, nx + 10.0, cy),
            Some((0, Hit::Body))
        );
        assert_eq!(
            hit_note(&notes, &l, &v, nx + nw - RIGHT_EDGE_PX - 0.5, cy),
            Some((0, Hit::Body))
        );
        // Di dalam 6 px terakhir → tepi kanan
        assert_eq!(
            hit_note(&notes, &l, &v, nx + nw - RIGHT_EDGE_PX + 0.5, cy),
            Some((0, Hit::RightEdge))
        );
        assert_eq!(
            hit_note(&notes, &l, &v, nx + nw - 1.0, cy),
            Some((0, Hit::RightEdge))
        );
        // Di luar tepi kanan
        assert_eq!(hit_note(&notes, &l, &v, nx + nw + 1.0, cy), None);
    }

    #[test]
    fn hit_none_between_lanes() {
        let l = lanes(17);
        let v = View {
            beat0: 0.0,
            ..sample_view()
        };
        let notes = vec![note(1.0, 1.0, l[4]), note(1.0, 1.0, l[5])];
        let x = v.x_of(1.5);

        // Tepat di batas antara lane 4 dan lane 5 (y = lane_y(4) == lane_y(5) + lane_h)
        let boundary = v.lane_y(4);
        assert_eq!(hit_note(&notes, &l, &v, x, boundary), None);
        assert_eq!(hit_note(&notes, &l, &v, x, boundary + 0.5), None);
        assert_eq!(hit_note(&notes, &l, &v, x, boundary - 0.5), None);

        // Di tengah masing-masing lane tetap kena
        assert_eq!(
            hit_note(&notes, &l, &v, x, v.lane_y(4) + v.lane_h * 0.5),
            Some((0, Hit::Body))
        );
        assert_eq!(
            hit_note(&notes, &l, &v, x, v.lane_y(5) + v.lane_h * 0.5),
            Some((1, Hit::Body))
        );
    }

    #[test]
    fn hit_ignores_gutter_and_ruler() {
        let l = lanes(17);
        let v = View {
            beat0: 0.5,
            ..sample_view()
        };
        // Not mulai di beat 0.0 (sebelah kiri gutter) sampai 2.0
        let notes = vec![note(0.0, 2.0, l[16])];
        let cy = v.lane_y(16) + v.lane_h * 0.5;
        assert_eq!(hit_note(&notes, &l, &v, v.left - 2.0, cy), None);
        assert_eq!(
            hit_note(&notes, &l, &v, v.left + 10.0, cy),
            Some((0, Hit::Body))
        );
        assert_eq!(hit_note(&notes, &l, &v, v.left + 10.0, v.top - 2.0), None);
    }

    #[test]
    fn peaks_bucket_count() {
        let samples = vec![0.25f32; 10_000];
        assert_eq!(peaks(&samples, 128).len(), 128);
        assert_eq!(peaks(&samples, 1).len(), 1);
        assert!(peaks(&samples, 0).is_empty());
        assert!(peaks(&[], 64).is_empty());
        // Sampel lebih sedikit daripada jumlah ember tetap mengembalikan jumlah ember tepat
        assert_eq!(peaks(&[0.5, -0.5], 8).len(), 8);
    }

    #[test]
    fn peaks_of_sine() {
        // 40 siklus penuh dalam 4000 sampel, 40 ember -> 1 siklus penuh per ember
        let n = 4000usize;
        let samples: Vec<f32> = (0..n)
            .map(|i| (TAU * 40.0 * (i as f32) / (n as f32)).sin())
            .collect();
        let p = peaks(&samples, 40);
        assert_eq!(p.len(), 40);
        for (lo, hi) in p {
            assert!((lo + 1.0).abs() < 0.02, "expected lo ≈ -1, got {lo}");
            assert!((hi - 1.0).abs() < 0.02, "expected hi ≈ 1, got {hi}");
        }
    }

    #[test]
    fn visible_range_skips_offscreen() {
        let v = View {
            beat0: 10.0,
            px_per_beat: 80.0,
            lane_h: 24.0,
            top: RULER_HEIGHT_PX,
            left: LEFT_GUTTER_PX,
            lanes: 17,
        };
        // Lebar 856 -> area kanvas 800 px -> ketukan terlihat [10.0, 20.0]
        let (b0, b1) = v.visible_beats(856.0);
        assert!((b0 - 10.0).abs() < 1e-9);
        assert!((b1 - 20.0).abs() < 1e-9);

        let mut notes: Vec<Note> = (0..40).map(|i| note(f64::from(i), 0.5, 60)).collect();
        // Tambah satu not panjang di beat 8.0 yang ekornya masuk ke beat 11.0
        notes.insert(8, note(8.0, 3.0, 64));

        let vis = visible_note_indices(&notes, &v, 856.0);
        assert!(!vis.contains(&0));
        assert!(!vis.contains(&7));
        assert!(
            vis.contains(&8),
            "not panjang yang ekornya masuk harus terlihat"
        );
        assert!(!vis.contains(&9), "not beat 8.0 dur 0.5 tidak terlihat");
        assert!(vis.contains(&11), "not beat 10.0 harus terlihat");
        assert!(vis.contains(&21), "not beat 20.0 harus terlihat");
        assert!(!vis.contains(&22), "not beat 21.0 harus dilewati");
        assert!(!vis.contains(&40));
    }

    #[test]
    fn lane_order_bottom_to_top_roundtrip() {
        let v = sample_view();
        // Lane 0 (nada terendah) di bawah; lane 16 (nada tertinggi) di atas
        assert!(v.lane_y(0) > v.lane_y(16));
        assert!((v.lane_y(16) - v.top).abs() < 1e-9);
        for lane in 0..v.lanes {
            let cy = v.lane_y(lane) + v.lane_h * 0.5;
            assert_eq!(v.lane_at(cy), Some(lane));
        }
        assert_eq!(v.lane_at(v.top - 1.0), None);
        assert_eq!(v.lane_at(v.lane_y(0) + v.lane_h + 1.0), None);
    }

    #[test]
    fn visible_peak_range_respects_offset() {
        let v = View {
            beat0: 4.0,
            px_per_beat: 80.0,
            lane_h: 24.0,
            top: RULER_HEIGHT_PX,
            left: LEFT_GUTTER_PX,
            lanes: 17,
        };
        // Lebar 456 -> 400 px -> ketukan [4.0, 9.0].
        // Pada 120 BPM (2 ketukan/detik) dan offset_sec = 1.0:
        // beat 4 -> t = 1.0 + 2.0 = 3.0 s; beat 9 -> t = 1.0 + 4.5 = 5.5 s.
        // Dengan 0.1 s per ember (total 100 ember = 10 s), terlihat ember 30..=55 (range 30..56).
        let r = visible_peak_range(100, 0.1, 1.0, 120.0, &v, 456.0);
        assert_eq!(r, 30..56);

        // Sebelum audio mulai -> kosong
        let v_early = View { beat0: -20.0, ..v };
        assert!(visible_peak_range(100, 0.1, 1.0, 120.0, &v_early, 456.0).is_empty());
    }
}
