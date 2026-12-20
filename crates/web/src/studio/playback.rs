//! Pemutaran editor Studio: synth kalimba + sinkronisasi iringan audio (Asli / Tanpa vokal / Mati)
//! dan gulir otomatis mengikuti playhead. Logika pemilihan trek, gulir, dan deteksi not murni
//! diuji di host; runtime WebAudio/rAF khusus `wasm32`.

use kalitune_core::{
    player::SYNC_BACK_TOLERANCE_BEATS,
    song::{AudioKind, AudioTrack, Note},
};

use super::timeline::View;

/// Pilihan sumber iringan di editor Studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub enum TrackChoice {
    Original,
    Backing,
    Off,
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
impl TrackChoice {
    pub fn as_value(self) -> &'static str {
        match self {
            TrackChoice::Original => "original",
            TrackChoice::Backing => "backing",
            TrackChoice::Off => "off",
        }
    }

    pub fn from_value(s: &str) -> TrackChoice {
        match s {
            "original" => TrackChoice::Original,
            "backing" => TrackChoice::Backing,
            _ => TrackChoice::Off,
        }
    }

    pub fn kind(self) -> Option<AudioKind> {
        match self {
            TrackChoice::Original => Some(AudioKind::Original),
            TrackChoice::Backing => Some(AudioKind::Backing),
            TrackChoice::Off => None,
        }
    }
}

/// Pilihan bawaan Studio: "Tanpa vokal" (`Backing`) jika ada, selain itu "Asli" (`Original`), selain itu "Mati".
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn default_track_choice(tracks: &[AudioTrack]) -> TrackChoice {
    if tracks.iter().any(|t| t.kind == AudioKind::Backing) {
        TrackChoice::Backing
    } else if tracks.iter().any(|t| t.kind == AudioKind::Original) {
        TrackChoice::Original
    } else {
        TrackChoice::Off
    }
}

/// Tentukan `AudioKind` yang benar-benar tersedia untuk pilihan pengguna.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn resolve_track(choice: TrackChoice, tracks: &[AudioTrack]) -> Option<AudioKind> {
    let kind = choice.kind()?;
    tracks.iter().any(|t| t.kind == kind).then_some(kind)
}

/// Hitung `beat0` baru jika playhead melewati 80% lebar area ketukan atau keluar ke kiri.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn follow_playhead_beat0(playhead: f64, view: &View, css_w: f64) -> Option<f64> {
    let body_w = css_w - view.left;
    if !playhead.is_finite()
        || !css_w.is_finite()
        || body_w <= 0.0
        || !view.px_per_beat.is_finite()
        || view.px_per_beat <= 0.0
    {
        return None;
    }
    let px = view.x_of(playhead);
    if px > view.left + body_w * 0.8 || px < view.left {
        let next = (playhead - (body_w * 0.15) / view.px_per_beat).max(0.0);
        if (next - view.beat0).abs() > 1e-6 {
            return Some(next);
        }
    }
    None
}

/// Kumpulkan pitch not (urut ketukan) yang dilewati dalam selang `(prev_beat, cur_beat]`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn crossed_note_pitches(notes: &[Note], prev_beat: f64, cur_beat: f64) -> Vec<u8> {
    if !prev_beat.is_finite() || !cur_beat.is_finite() || cur_beat <= prev_beat {
        return Vec::new();
    }
    let start = notes.partition_point(|n| n.beat <= prev_beat);
    let mut out = Vec::new();
    for n in &notes[start..] {
        if n.beat > cur_beat {
            break;
        }
        out.push(n.pitch);
    }
    out
}

/// Hasil satu langkah kemajuan pemicu not terhadap `last_trigger_beat`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct TriggerStep {
    /// Posisi kursor pemicu baru setelah langkah ini.
    pub next_cursor: f64,
    /// Pitch not yang harus dipetik pada frame ini.
    pub pitches: Vec<u8>,
}

/// Tentukan not yang dipetik saat jam bergerak dari `last_trigger_beat` ke `target_beat`.
///
/// Meniru `kalitune_core::player::Player::sync_to`:
/// - Mundur kecil dalam `SYNC_BACK_TOLERANCE_BEATS` (0,1 ketukan): diabaikan (kursor tidak mundur, tidak bunyi ulang).
/// - Mundur lebih jauh atau lompatan maju > 1,0 ketukan: pindahkan kursor ke `target_beat` tanpa memetik
///   (mencegah ledakan bunyi setelah tab latar belakang / stall).
/// - Kemajuan normal `(last_trigger_beat, target_beat]`: petik semua not pada selang tersebut.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn advance_triggers(notes: &[Note], last_trigger_beat: f64, target_beat: f64) -> TriggerStep {
    if !last_trigger_beat.is_finite() || !target_beat.is_finite() {
        return TriggerStep {
            next_cursor: last_trigger_beat,
            pitches: Vec::new(),
        };
    }
    if target_beat < last_trigger_beat {
        if last_trigger_beat - target_beat <= SYNC_BACK_TOLERANCE_BEATS {
            return TriggerStep {
                next_cursor: last_trigger_beat,
                pitches: Vec::new(),
            };
        }
        return TriggerStep {
            next_cursor: target_beat,
            pitches: Vec::new(),
        };
    }
    if target_beat - last_trigger_beat > 1.0 {
        return TriggerStep {
            next_cursor: target_beat,
            pitches: Vec::new(),
        };
    }
    let pitches = crossed_note_pitches(notes, last_trigger_beat, target_beat);
    TriggerStep {
        next_cursor: target_beat,
        pitches,
    }
}

/// Posisi mulai pemutaran: kembali ke `0.0` jika playhead sudah di/melewati akhir lagu.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn start_beat_for_play(playhead: f64, song_end: f64) -> f64 {
    let ph = if playhead.is_finite() {
        playhead.max(0.0)
    } else {
        0.0
    };
    if song_end.is_finite() && song_end > 0.0 && ph >= song_end - 1e-6 {
        0.0
    } else {
        ph
    }
}

#[cfg(target_arch = "wasm32")]
mod rt {
    use kalitune_core::{
        player::{SYNC_BACK_TOLERANCE_BEATS, audio_beat, beats_for},
        song::{AudioKind, Song},
    };
    use wasm_bindgen::{JsCast, closure::Closure};

    use super::advance_triggers;
    use crate::{
        audio::{Backing, Synth},
        avsync::{self, AudioPlan, DriftStat},
        i18n::{Fmt, Lang},
    };

    /// Pemberitahuan iringan di editor Studio.
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum StudioAudioNotice {
        LoadFailed,
        Blocked,
    }

    /// Lama menunggu audio siap (detik) sebelum jatuh kembali ke jam internal.
    const BUFFER_GRACE_SEC: f64 = 5.0;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum ClockSrc {
        Audio,
        Own,
        Freeze,
    }

    pub struct StepOut {
        pub playhead: f64,
        pub ended: bool,
        pub audio_msg: Option<StudioAudioNotice>,
        pub debug_text: Option<String>,
    }

    /// Runtime pemutaran editor Studio (satu per sesi editor).
    pub struct PlaybackRt {
        synth: Option<Synth>,
        backing: Option<Backing>,
        backing_key: Option<(AudioKind, String)>,
        playing: bool,
        last_time_ms: Option<f64>,
        last_trigger_beat: f64,
        backing_pending: bool,
        clocked_frames: u32,
        was_clock: bool,
        stall_sec: f64,
        slow: bool,
        debug: bool,
        drift: DriftStat,
        frames: u32,
        plucks: u32,
        debug_obj: Option<js_sys::Object>,
        raf_id: Option<i32>,
        raf_cb: Option<Closure<dyn FnMut(f64)>>,
    }

    impl PlaybackRt {
        pub fn new(debug: bool) -> PlaybackRt {
            let debug_obj = debug.then(|| {
                let o = js_sys::Object::new();
                if let Some(w) = web_sys::window() {
                    let _ = js_sys::Reflect::set(&w, &"__kt".into(), &o);
                }
                o
            });
            PlaybackRt {
                synth: None,
                backing: None,
                backing_key: None,
                playing: false,
                last_time_ms: None,
                last_trigger_beat: -1.0,
                backing_pending: true,
                clocked_frames: 0,
                was_clock: false,
                stall_sec: 0.0,
                slow: false,
                debug,
                drift: DriftStat::default(),
                frames: 0,
                plucks: 0,
                debug_obj,
                raf_id: None,
                raf_cb: None,
            }
        }

        pub fn is_playing(&self) -> bool {
            self.playing
        }

        pub fn is_debug(&self) -> bool {
            self.debug
        }

        pub fn backing_kind(&self) -> Option<AudioKind> {
            self.backing_key.as_ref().map(|(k, _)| *k)
        }

        /// Muat atau ganti elemen `<audio>` iringan; `None` melepas iringan.
        pub fn sync_backing(&mut self, target: Option<(AudioKind, String, String)>) {
            let next_key = target.as_ref().map(|(k, v, _)| (*k, v.clone()));
            if next_key == self.backing_key {
                return;
            }
            self.backing = None;
            self.backing_key = next_key;
            self.backing_pending = true;
            self.clocked_frames = 0;
            self.was_clock = false;
            self.stall_sec = 0.0;
            self.slow = false;
            if let Some((_, _, url)) = target {
                self.backing = Backing::load(&url);
            }
        }

        pub fn drop_backing(&mut self) {
            self.backing = None;
            self.backing_key = None;
            self.backing_pending = true;
            self.clocked_frames = 0;
            self.was_clock = false;
            self.stall_sec = 0.0;
            self.slow = false;
        }

        /// Dipanggil sinkron dari gestur pengguna (klik Putar / Spasi).
        pub fn ensure_audio(&mut self) {
            if let Some(b) = &self.backing {
                b.gesture();
            }
            match &self.synth {
                Some(s) => s.resume(),
                None => self.synth = Synth::new(),
            }
        }

        pub fn start(&mut self, playhead: f64) {
            self.ensure_audio();
            self.playing = true;
            self.last_time_ms = None;
            self.last_trigger_beat = playhead.max(0.0) - 1e-6;
            self.backing_pending = true;
            self.clocked_frames = 0;
            self.was_clock = false;
            self.stall_sec = 0.0;
            self.slow = false;
            self.drift = DriftStat::default();
            self.frames = 0;
            self.plucks = 0;
        }

        pub fn stop(&mut self) {
            self.playing = false;
            self.last_time_ms = None;
            self.was_clock = false;
            self.clocked_frames = 0;
            self.stall_sec = 0.0;
            self.backing_pending = true;
            if let Some(b) = &self.backing {
                b.pause();
            }
            self.cancel_raf();
        }

        pub fn on_seek(&mut self, playhead: f64) {
            self.last_trigger_beat = playhead.max(0.0) - 1e-6;
            self.backing_pending = true;
            self.clocked_frames = 0;
            self.was_clock = false;
            self.stall_sec = 0.0;
        }

        pub fn on_tempo_or_offset_change(&mut self) {
            if self.playing {
                self.backing_pending = true;
                self.clocked_frames = 0;
                self.was_clock = false;
                self.stall_sec = 0.0;
            }
        }

        pub fn cancel_raf(&mut self) {
            if let (Some(win), Some(id)) = (web_sys::window(), self.raf_id.take()) {
                let _ = win.cancel_animation_frame(id);
            }
        }

        pub fn schedule_raf(&mut self, cb: Closure<dyn FnMut(f64)>) {
            self.cancel_raf();
            self.raf_cb = Some(cb);
            self.request_next_raf();
        }

        pub fn request_next_raf(&mut self) {
            if !self.playing {
                return;
            }
            if let (Some(win), Some(cb)) = (web_sys::window(), self.raf_cb.as_ref())
                && let Ok(id) = win.request_animation_frame(cb.as_ref().unchecked_ref())
            {
                self.raf_id = Some(id);
            }
        }

        pub fn cleanup(&mut self) {
            self.stop();
            self.raf_cb = None;
            self.drop_backing();
            self.synth = None;
        }

        pub fn audio_msg(&self) -> Option<StudioAudioNotice> {
            let b = self.backing.as_ref()?;
            if b.failed() || self.slow {
                Some(StudioAudioNotice::LoadFailed)
            } else if b.blocked() {
                Some(StudioAudioNotice::Blocked)
            } else {
                None
            }
        }

        fn audio_pre(&mut self, song: &Song, playhead: f64, dt: f64) -> ClockSrc {
            let Some(b) = &self.backing else {
                return ClockSrc::Own;
            };
            if b.failed() {
                b.pause();
                self.slow = false;
                return ClockSrc::Own;
            }
            b.set_rate(1.0);
            let plan = avsync::plan_audio(playhead, song.offset_sec, 0.0, song.bpm, b.duration());
            let AudioPlan::Play(t) = plan else {
                b.pause();
                self.backing_pending = true;
                self.was_clock = false;
                return ClockSrc::Own;
            };
            if self.backing_pending || b.paused() {
                if b.blocked() {
                    self.was_clock = false;
                    return ClockSrc::Own;
                }
                b.seek_sec(t);
                b.play();
                self.backing_pending = false;
                self.was_clock = true;
                self.stall_sec = 0.0;
            }
            if b.ready() {
                self.stall_sec = 0.0;
                self.slow = false;
                self.was_clock = true;
                ClockSrc::Audio
            } else if self.was_clock && self.stall_sec < BUFFER_GRACE_SEC {
                self.stall_sec += dt;
                ClockSrc::Freeze
            } else {
                self.stall_sec += dt;
                self.slow = true;
                self.was_clock = false;
                ClockSrc::Own
            }
        }

        fn debug_report(&mut self, song: &Song, beat: f64, clocked: bool) {
            let Some(b) = &self.backing else { return };
            let t = b.time_sec();
            let drift = avsync::drift_ms(beat, t, song.offset_sec, 0.0, song.bpm);
            // Lewati transien awal setelah mulai / seek (sama dengan Latihan).
            if clocked && self.clocked_frames >= 15 {
                self.drift.add(drift);
            }
            if let Some(o) = &self.debug_obj {
                for (k, v) in [
                    ("drift", drift),
                    ("max", self.drift.max_abs_ms),
                    ("n", f64::from(self.drift.samples)),
                    ("plucks", f64::from(self.plucks)),
                    ("t", t),
                    ("beat", beat),
                    ("speed", 1.0),
                    ("clocked", if clocked { 1.0 } else { 0.0 }),
                    ("waiting", 0.0),
                    ("paused", if b.paused() { 1.0 } else { 0.0 }),
                ] {
                    let _ = js_sys::Reflect::set(o, &k.into(), &v.into());
                }
            }
        }

        fn debug_drift_now(&self, song: &Song, beat: f64) -> f64 {
            self.backing.as_ref().map_or(0.0, |b| {
                avsync::drift_ms(beat, b.time_sec(), song.offset_sec, 0.0, song.bpm)
            })
        }

        /// Akhir lagu dalam ketukan: `max(akhir not, durasi iringan bila diketahui)`.
        pub fn song_end_beat(&self, song: &Song) -> f64 {
            let notes_end = song.len_beats();
            let audio_end = self
                .backing
                .as_ref()
                .and_then(Backing::duration)
                .map(|d| audio_beat(d, song.offset_sec, 0.0, song.bpm))
                .unwrap_or(0.0);
            notes_end.max(audio_end)
        }

        /// Maju satu frame pemutaran: jalankan jam, petik not yang dilewati, dan hitung drift debug.
        pub fn step(&mut self, now_ms: f64, song: &Song, playhead: f64, lang: Lang) -> StepOut {
            let dt = self
                .last_time_ms
                .map_or(0.0, |l| ((now_ms - l) / 1000.0).clamp(0.0, 0.1));
            self.last_time_ms = Some(now_ms);

            let src = self.audio_pre(song, playhead, dt);
            let clocked = src == ClockSrc::Audio;
            self.clocked_frames = if clocked { self.clocked_frames + 1 } else { 0 };

            let next_beat = match src {
                ClockSrc::Audio => self.backing.as_ref().map_or(playhead, |b| {
                    let target = audio_beat(b.time_sec(), song.offset_sec, 0.0, song.bpm).max(0.0);
                    // Abaikan jitter mundur kecil agar playhead tidak bergetar mundur.
                    if target < playhead && playhead - target <= SYNC_BACK_TOLERANCE_BEATS {
                        playhead
                    } else {
                        target
                    }
                }),
                ClockSrc::Freeze => playhead,
                ClockSrc::Own => playhead + beats_for(dt, song.bpm, 1.0),
            };

            let trig = advance_triggers(&song.notes, self.last_trigger_beat, next_beat);
            self.last_trigger_beat = trig.next_cursor;
            if !trig.pitches.is_empty() {
                self.plucks = self.plucks.saturating_add(trig.pitches.len() as u32);
                if let Some(synth) = &self.synth {
                    for p in trig.pitches {
                        synth.pluck(p);
                    }
                }
            }

            if self.debug {
                self.debug_report(song, next_beat, clocked);
            }

            let debug_text = if self.debug {
                self.frames = self.frames.wrapping_add(1);
                self.frames.is_multiple_of(6).then(|| {
                    lang.fmt(Fmt::DebugDrift {
                        drift: self.debug_drift_now(song, next_beat),
                        max: self.drift.max_abs_ms,
                        n: self.drift.samples,
                    })
                })
            } else {
                None
            };

            let song_end = self.song_end_beat(song);
            // Jika tidak ada not dan iringan tidak aktif (durasi tak ada), berhenti seketika;
            // jika ada, berhenti saat playhead mencapai max(akhir not, akhir audio jika diketahui).
            let has_backing = self.backing.is_some();
            let ended = if song_end <= 0.0 {
                !has_backing
            } else {
                next_beat >= song_end
            };

            StepOut {
                playhead: next_beat,
                ended,
                audio_msg: self.audio_msg(),
                debug_text,
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use rt::{PlaybackRt, StudioAudioNotice};

#[cfg(test)]
mod tests {
    use kalitune_core::song::NoteFlags;

    use super::*;
    use crate::studio::timeline::{LEFT_GUTTER_PX, RULER_HEIGHT_PX};

    fn track(kind: AudioKind) -> AudioTrack {
        AudioTrack {
            kind,
            file: "x.wav".into(),
            semitones: 0,
        }
    }

    fn note(beat: f64, pitch: u8) -> Note {
        Note {
            beat,
            dur: 0.5,
            pitch,
            flags: NoteFlags::default(),
        }
    }

    #[test]
    fn default_choice_prefers_backing_then_original() {
        assert_eq!(default_track_choice(&[]), TrackChoice::Off);
        assert_eq!(
            default_track_choice(&[track(AudioKind::Original)]),
            TrackChoice::Original
        );
        assert_eq!(
            default_track_choice(&[track(AudioKind::Original), track(AudioKind::Backing)]),
            TrackChoice::Backing
        );
    }

    #[test]
    fn resolve_track_checks_availability() {
        let orig_only = [track(AudioKind::Original)];
        assert_eq!(
            resolve_track(TrackChoice::Original, &orig_only),
            Some(AudioKind::Original)
        );
        assert_eq!(resolve_track(TrackChoice::Backing, &orig_only), None);
        assert_eq!(resolve_track(TrackChoice::Off, &orig_only), None);
    }

    #[test]
    fn follow_playhead_scrolls_past_80_percent() {
        let v = View {
            beat0: 0.0,
            px_per_beat: 80.0,
            lane_h: 24.0,
            top: RULER_HEIGHT_PX,
            left: LEFT_GUTTER_PX,
            lanes: 17,
        };
        // body_w = 800 -> 80% = 640 px = 8.0 beats
        let css_w = LEFT_GUTTER_PX + 800.0;
        assert_eq!(follow_playhead_beat0(4.0, &v, css_w), None);
        assert_eq!(follow_playhead_beat0(8.0, &v, css_w), None);
        let next = follow_playhead_beat0(8.1, &v, css_w).expect("harus bergulir");
        // 8.1 - 15% of 10 beats (1.5) = 6.6
        assert!((next - 6.6).abs() < 1e-6);
    }

    #[test]
    fn crossed_notes_range() {
        let notes = [
            note(0.0, 60),
            note(0.5, 62),
            note(0.5, 64),
            note(1.0, 67),
            note(2.0, 72),
        ];
        // Mulai di 0.0 dengan prev = -1e-6 harus memetik beat 0.0
        assert_eq!(crossed_note_pitches(&notes, -1e-6, 0.05), vec![60]);
        assert_eq!(crossed_note_pitches(&notes, 0.05, 0.5), vec![62, 64]);
        assert_eq!(crossed_note_pitches(&notes, 0.5, 1.5), vec![67]);
        assert_eq!(crossed_note_pitches(&notes, 1.5, 1.5), Vec::<u8>::new());
    }

    #[test]
    fn jump_does_not_burst() {
        let notes = [
            note(0.0, 60),
            note(1.0, 62),
            note(2.0, 64),
            note(3.0, 65),
            note(4.0, 67),
        ];
        // Lompat > 1 ketukan (mis. kembali dari tab latar) tidak boleh memetik not yang terlewati.
        let s = advance_triggers(&notes, 0.0, 3.5);
        assert!(s.pitches.is_empty());
        assert_eq!(s.next_cursor, 3.5);

        // Kemajuan wajar sesudahnya hanya memetik not setelah 3.5.
        let s2 = advance_triggers(&notes, s.next_cursor, 4.1);
        assert_eq!(s2.pitches, vec![67]);
        assert_eq!(s2.next_cursor, 4.1);

        // Lompatan mundur besar juga tidak memetik dan memindahkan kursor.
        let s3 = advance_triggers(&notes, 4.1, 1.5);
        assert!(s3.pitches.is_empty());
        assert_eq!(s3.next_cursor, 1.5);
    }

    #[test]
    fn small_back_jitter_ignored() {
        let notes = [note(0.0, 60), note(1.0, 62), note(1.5, 64)];
        let s1 = advance_triggers(&notes, 0.5, 1.0);
        assert_eq!(s1.pitches, vec![62]);
        assert_eq!(s1.next_cursor, 1.0);

        // Jitter mundur kecil (0.02 <= SYNC_BACK_TOLERANCE_BEATS): abaikan, kursor tetap di 1.0.
        let s2 = advance_triggers(&notes, s1.next_cursor, 0.98);
        assert!(s2.pitches.is_empty());
        assert_eq!(s2.next_cursor, 1.0);

        // Maju sedikit setelah jitter tidak membunyikan ulang not di beat 1.0.
        let s3 = advance_triggers(&notes, s2.next_cursor, 1.05);
        assert!(s3.pitches.is_empty());
        assert_eq!(s3.next_cursor, 1.05);
    }

    #[test]
    fn normal_advance_plucks_once() {
        let notes = [note(0.0, 60), note(0.5, 62), note(0.5, 64), note(1.0, 67)];
        let s1 = advance_triggers(&notes, -1e-6, 0.25);
        assert_eq!(s1.pitches, vec![60]);
        let s2 = advance_triggers(&notes, s1.next_cursor, 0.6);
        assert_eq!(s2.pitches, vec![62, 64]);
        let s3 = advance_triggers(&notes, s2.next_cursor, 1.0);
        assert_eq!(s3.pitches, vec![67]);
        let s4 = advance_triggers(&notes, s3.next_cursor, 1.25);
        assert!(s4.pitches.is_empty());
    }

    #[test]
    fn start_beat_rewinds_at_or_past_end() {
        assert_eq!(start_beat_for_play(4.0, 16.0), 4.0);
        assert_eq!(start_beat_for_play(16.0, 16.0), 0.0);
        assert_eq!(start_beat_for_play(20.0, 16.0), 0.0);
        assert_eq!(start_beat_for_play(0.0, 0.0), 0.0);
    }
}
