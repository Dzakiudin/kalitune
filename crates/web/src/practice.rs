//! Halaman latihan: memiliki state, loop rAF, dan pointer. Gambar ada di `stage`.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use kalitune_core::{
    calib::Calibration,
    layout::{layout, tine_index},
    player::{Mode, Player, audio_beat, beats_for},
    song::{AudioKind, Section, Song},
};
use leptos::{html, prelude::*, task::spawn_local};
use leptos_router::components::A;
use leptos_router::hooks::{use_navigate, use_params_map};
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{
    CanvasRenderingContext2d, Element, EventTarget, HtmlCanvasElement, KeyboardEvent, PointerEvent,
    ResizeObserver,
};

use crate::{
    api,
    app::error_view,
    audio::{Backing, Synth},
    avsync::{self, AudioPlan, DriftStat},
    calib_ops::{self, Grab},
    calib_panel::CalibPanel,
    controls::{
        self, KeyAction, LATENCY_MAX, LATENCY_MIN, LATENCY_STEP, ModePref, Prefs, SPEED_MAX,
        SPEED_MIN, SPEED_STEP, TrackPref, clamp_latency_ms, loop_range, progress_fraction,
        ramp_for, round_half, section_at, section_loop_range, seek_beat, speed_to_pct,
    },
    errors::ApiError,
    i18n::{Fmt, Lang, LangCtx, LangPicker, Str, use_lang},
    live::{self, ListNotice, LiveCtx, ReloadKind},
    stage::{self, CalView},
    storage::{self, KEY_PREFS, cal_key},
    wake,
};

/// Jenis pemberitahuan iringan di halaman latihan.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AudioNotice {
    LoadFailed,
    Blocked,
}

/// Sinyal yang dibaca/ditulis loop rAF.
#[derive(Clone, Copy)]
struct Ui {
    playing: RwSignal<bool>,
    speed_pct: RwSignal<u32>,
    progress: RwSignal<f64>,
    calibrating: RwSignal<bool>,
    /// Mode "Atur per bilah" di panel kalibrasi.
    per_tine: RwSignal<bool>,
    /// Jalur terpilih di mode per bilah.
    selected: RwSignal<Option<usize>>,
    /// Dinaikkan tiap kalibrasi berubah dari sisi panggung (seret, panah) agar panel menyegarkan diri.
    cal_tick: RwSignal<u32>,
    /// Pemberitahuan iringan (tidak memblokir).
    audio_msg: RwSignal<Option<AudioNotice>>,
    /// Teks bacaan `?debug=1`.
    debug_text: RwSignal<String>,
    /// Indeks bagian lagu yang sedang aktif (`section_at`).
    active_section: RwSignal<Option<usize>>,
    /// Bahasa antarmuka aktif (dibaca di rAF agar kanvas ikut berganti di frame berikutnya).
    lang: LangCtx,
}

/// Seretan kalibrasi yang sedang berjalan: apa yang dipegang, titik awal, dan kalibrasi awal.
struct Drag {
    grab: Grab,
    x: f64,
    y: f64,
    start: Calibration,
}

/// Pendengar event yang dilepas otomatis saat dibuang (halaman ditinggalkan).
struct Listener {
    target: EventTarget,
    name: &'static str,
    cb: Closure<dyn FnMut(web_sys::Event)>,
}

impl Listener {
    fn add(
        target: EventTarget,
        name: &'static str,
        f: impl FnMut(web_sys::Event) + 'static,
    ) -> Listener {
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(f);
        let _ = target.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref());
        Listener { target, name, cb }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self
            .target
            .remove_event_listener_with_callback(self.name, self.cb.as_ref().unchecked_ref());
    }
}

/// Penjaga keluar halaman: membuang `Rt` (audio iringan ikut lepas) dan mematikan video penjaga layar.
struct Leave(Shared);

impl Drop for Leave {
    fn drop(&mut self) {
        if let Ok(mut rt) = self.0.try_borrow_mut() {
            *rt = None;
        }
        wake::keep_awake(false);
    }
}

/// Lama menunggu audio siap (detik bermain) sebelum iringan dianggap gagal dan jam internal dipakai.
const BUFFER_GRACE_SEC: f64 = 5.0;

/// Siapa yang menggerakkan ketukan pada frame ini.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ClockSrc {
    /// `currentTime` audio.
    Audio,
    /// Jam internal (`beats_for`).
    Own,
    /// Ketukan ditahan sampai audio selesai menyangga.
    Freeze,
}

/// State yang hidup selama halaman latihan terbuka.
pub(crate) struct Rt {
    song: Song,
    player: Player,
    cal: Calibration,
    flash: Vec<f64>,
    synth: Option<Synth>,
    ctx: CanvasRenderingContext2d,
    canvas: HtmlCanvasElement,
    w: f64,
    h: f64,
    last: Option<f64>,
    missing: usize,
    len: f64,
    sound: bool,
    calibrating: bool,
    per_tine: bool,
    selected: Option<usize>,
    drag: Option<Drag>,
    /// Panggung belum terukur saat setup (0 px): bawaan dan `lead` dihitung saat ukuran pertama.
    deferred_init: bool,
    observer: Option<(ResizeObserver, Closure<dyn FnMut()>)>,
    /// Iringan audio (None bila lagu tanpa audio atau pilihan `TrackPref::Off`).
    backing: Option<Backing>,
    track_pref: TrackPref,
    /// Offset latensi iringan (ms, −300..+300).
    latency_ms: i32,
    /// Audio harus di-seek ke posisi ketukan sekarang (seek, ulang, loop, lepas tunggu).
    backing_pending: bool,
    /// Frame berturut-turut dengan audio sebagai jam.
    clocked_frames: u32,
    /// Audio sedang/baru menjadi jam (untuk menahan ketukan saat menyangga).
    was_clock: bool,
    /// Detik berturut-turut audio belum siap saat dimainkan.
    stall_sec: f64,
    /// Audio belum siap lebih lama dari `BUFFER_GRACE_SEC`.
    slow: bool,
    debug: bool,
    drift: DriftStat,
    frames: u32,
    debug_obj: Option<js_sys::Object>,
}

impl Drop for Rt {
    fn drop(&mut self) {
        if let Some((o, _)) = &self.observer {
            o.disconnect();
        }
    }
}

pub(crate) type Shared = Rc<RefCell<Option<Rt>>>;
type FrameCb = Closure<dyn FnMut(f64)>;

impl Rt {
    fn lead(&self) -> f64 {
        self.cal.hit_y(self.h) / self.cal.ppb + 0.5
    }

    fn latency_sec(&self) -> f64 {
        f64::from(self.latency_ms) / 1000.0
    }

    /// Ganti pilihan trek iringan tanpa mengganggu posisi ketukan atau synth.
    fn set_track_pref(&mut self, pref: TrackPref, volume: u32) {
        let old = live::picked_track(&self.song.audio, self.track_pref).map(|(_, t)| t);
        let new = live::picked_track(&self.song.audio, pref).map(|(_, t)| t);
        self.track_pref = pref;
        if live::backing_unchanged(old, new) {
            return;
        }
        let backing = load_backing(&self.song, pref);
        if let Some(b) = &backing {
            b.set_volume(volume);
            b.set_rate(self.player.speed);
            b.gesture();
        }
        // Lepas iringan lama (jeda + hapus src lewat Drop) lalu pasang yang baru.
        self.backing = backing;
        self.backing_pending = true;
        self.clocked_frames = 0;
        self.was_clock = false;
        self.stall_sec = 0.0;
        self.slow = false;
        self.drift = DriftStat::default();
    }

    /// Atur audio untuk frame ini dan putuskan siapa yang menjadi jam. Posisi ketukan tidak
    /// dimajukan di sini. `dt` dipakai untuk batas waktu penyanggaan.
    fn audio_pre(&mut self, playing: bool, dt: f64) -> ClockSrc {
        let Some(b) = &self.backing else {
            return ClockSrc::Own;
        };
        if b.failed() {
            b.pause();
            self.slow = false;
            return ClockSrc::Own;
        }
        b.set_rate(self.player.speed);
        if !playing || self.player.waiting {
            b.pause();
            self.was_clock = false;
            self.stall_sec = 0.0;
            // Dijeda saat menunggu: lepas penantian harus men-seek audio ke ketukan kelompok itu.
            if self.player.waiting {
                self.backing_pending = true;
            }
            return ClockSrc::Own;
        }
        let plan = avsync::plan_audio(
            self.player.beat,
            self.song.offset_sec,
            self.latency_sec(),
            self.song.bpm,
            b.duration(),
        );
        let AudioPlan::Play(t) = plan else {
            b.pause();
            self.backing_pending = true;
            self.was_clock = false;
            return ClockSrc::Own;
        };
        if self.backing_pending || b.paused() {
            if b.blocked() {
                // Browser menolak play(): jangan coba tiap frame; tunggu gestur berikutnya.
                self.was_clock = false;
                return ClockSrc::Own;
            }
            // Mulai tanpa menunggu ready(): sebagian browser (iOS) baru menyangga setelah play().
            // Tunggu metadata (`ready_state >= 1`) sebelum menandai seek selesai agar trek baru
            // yang diganti di tengah lagu tidak kehilangan posisi seek.
            if b.has_metadata() {
                b.seek_sec(t);
                b.play();
                self.backing_pending = false;
            } else if b.paused() {
                b.play();
            }
            if !self.slow {
                self.was_clock = true;
            }
        }
        if b.ready() && !self.backing_pending {
            self.stall_sec = 0.0;
            self.slow = false;
            self.was_clock = true;
            ClockSrc::Audio
        } else if self.was_clock && self.stall_sec < BUFFER_GRACE_SEC {
            // Audio sedang menyangga: tahan ketukan (jangan maju lalu mundur lagi).
            self.stall_sec += dt;
            ClockSrc::Freeze
        } else {
            self.stall_sec += dt;
            self.slow = true;
            self.was_clock = false;
            ClockSrc::Own
        }
    }

    /// Pesan iringan untuk pengguna (None bila tak ada masalah).
    fn audio_msg(&self) -> Option<AudioNotice> {
        let b = self.backing.as_ref()?;
        if b.failed() || self.slow {
            Some(AudioNotice::LoadFailed)
        } else if b.blocked() {
            Some(AudioNotice::Blocked)
        } else {
            None
        }
    }

    fn debug_report(&mut self, clocked: bool) {
        let lat_sec = self.latency_sec();
        let (t, drift, paused, src) = match &self.backing {
            Some(b) => {
                let t = b.time_sec();
                let drift = avsync::drift_ms(
                    self.player.beat,
                    t,
                    self.song.offset_sec,
                    lat_sec,
                    self.song.bpm,
                );
                // Lewati transien awal setelah audio mulai/seek.
                if clocked && self.clocked_frames >= 15 {
                    self.drift.add(drift);
                }
                (t, drift, b.paused(), b.src())
            }
            None => (0.0, 0.0, true, String::new()),
        };
        if let Some(o) = &self.debug_obj {
            for (k, v) in [
                ("drift", drift),
                ("max", self.drift.max_abs_ms),
                ("n", f64::from(self.drift.samples)),
                ("t", t),
                ("beat", self.player.beat),
                ("speed", self.player.speed),
                ("latency_ms", f64::from(self.latency_ms)),
                ("clocked", if clocked { 1.0 } else { 0.0 }),
                ("waiting", if self.player.waiting { 1.0 } else { 0.0 }),
                ("paused", if paused { 1.0 } else { 0.0 }),
            ] {
                let _ = js_sys::Reflect::set(o, &k.into(), &v.into());
            }
            let _ = js_sys::Reflect::set(o, &"src".into(), &src.into());
        }
    }

    fn debug_drift_now(&self) -> f64 {
        self.backing.as_ref().map_or(0.0, |b| {
            avsync::drift_ms(
                self.player.beat,
                b.time_sec(),
                self.song.offset_sec,
                self.latency_sec(),
                self.song.bpm,
            )
        })
    }

    fn ensure_audio(&mut self) {
        // Dipanggil dari gestur pengguna: buka juga elemen iringan.
        if let Some(b) = &self.backing {
            b.gesture();
        }
        match &self.synth {
            Some(s) => s.resume(),
            None => self.synth = Synth::new(),
        }
    }

    fn pluck_lane(&mut self, lane: usize) {
        let Some(pitch) = layout(self.cal.keys)
            .and_then(|l| l.get(lane))
            .map(|t| t.pitch)
        else {
            return;
        };
        if let (true, Some(s)) = (self.sound, &self.synth) {
            s.pluck(pitch);
        }
        if let Some(f) = self.flash.get_mut(lane) {
            *f = 1.0;
        }
    }

    /// Ukur ulang canvas dari ukuran wadahnya; kalibrasi dijepit, tidak pernah di-reset.
    /// Mengembalikan `true` jika kalibrasi berubah (agar panel kalibrasi menyegarkan diri).
    fn resize(&mut self) -> bool {
        let Some(parent) = self.canvas.parent_element() else {
            return false;
        };
        let r = parent.get_bounding_client_rect();
        if r.width() < 1.0 || r.height() < 1.0 {
            return false;
        }
        let dpr = web_sys::window()
            .map_or(1.0, |w| w.device_pixel_ratio())
            .max(1.0);
        self.w = r.width();
        self.h = r.height();
        self.canvas.set_width((self.w * dpr).round() as u32);
        self.canvas.set_height((self.h * dpr).round() as u32);
        let _ = self.ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
        if self.deferred_init {
            self.deferred_init = false;
            self.cal = Calibration::default_for(self.w, self.h, self.cal.keys);
            self.cal.clamp(self.w, self.h);
            calib_ops::clamp_cx(&mut self.cal, self.w);
            storage::save(&cal_key(self.cal.keys), &self.cal);
            let lead = self.lead();
            self.player.restart(lead);
            self.backing_pending = true;
            return true;
        }
        let before = self.cal.clone();
        self.cal.clamp(self.w, self.h);
        calib_ops::clamp_cx(&mut self.cal, self.w);
        if self.cal != before {
            storage::save(&cal_key(self.cal.keys), &self.cal);
            return true;
        }
        false
    }

    /// Salin keadaan UI kalibrasi (dibaca di rAF dan di awal tiap pointer).
    fn sync_ui(&mut self, ui: Ui) {
        self.calibrating = ui.calibrating.get_untracked();
        self.per_tine = ui.per_tine.get_untracked();
    }

    fn measured(&self) -> bool {
        self.w >= 1.0 && self.h >= 1.0
    }

    /// Ubah kalibrasi lewat `f(cal, lebar, tinggi)`, jepit, simpan, dan kembalikan salinannya.
    pub(crate) fn edit_cal(&mut self, f: impl FnOnce(&mut Calibration, f64, f64)) -> Calibration {
        f(&mut self.cal, self.w, self.h);
        if self.measured() {
            self.cal.clamp(self.w, self.h);
            calib_ops::clamp_cx(&mut self.cal, self.w);
            storage::save(&cal_key(self.cal.keys), &self.cal);
        }
        self.cal.clone()
    }

    pub(crate) fn cal_snapshot(&self) -> Calibration {
        self.cal.clone()
    }

    /// Ganti jumlah bilah: pakai kalibrasi tersimpan untuk jumlah itu atau bawaan.
    /// Jalur lagu dihitung ulang terhadap tata letak baru.
    pub(crate) fn switch_keys(&mut self, keys: u8) -> Calibration {
        let mut cal = storage::load::<Calibration>(&cal_key(keys))
            .filter(|c| c.keys == keys)
            .unwrap_or_else(|| Calibration::default_for(self.w, self.h, keys));
        if self.measured() {
            cal.clamp(self.w, self.h);
            storage::save(&cal_key(keys), &cal);
        }
        self.cal = cal;
        self.flash = vec![0.0; self.cal.keys as usize];
        self.selected = None;
        self.drag = None;
        self.missing = missing_notes(&self.song, self.cal.keys);
        self.cal.clone()
    }

    /// Jari menyentuh panggung saat kalibrasi. True bila yang berubah adalah jalur terpilih.
    fn calib_down(&mut self, x: f64, y: f64) -> Option<usize> {
        if self.per_tine {
            if let Some(lane) = self.cal.lane_at(x, self.w) {
                self.selected = Some(lane);
                return Some(lane);
            }
            return None;
        }
        let grab = calib_ops::grab_at(&self.cal, x, y, self.w, self.h);
        self.drag = Some(Drag {
            grab,
            x,
            y,
            start: self.cal.clone(),
        });
        None
    }

    fn calib_move(&mut self, x: f64, y: f64) {
        let Some(d) = &self.drag else { return };
        let (grab, dx, dy) = (d.grab, x - d.x, y - d.y);
        let start = d.start.clone();
        calib_ops::apply_drag(&mut self.cal, &start, grab, dx, dy, self.h);
        if self.measured() {
            calib_ops::clamp_cx(&mut self.cal, self.w);
        }
    }

    fn calib_up(&mut self) {
        if self.drag.take().is_some() && self.measured() {
            self.cal.clamp(self.w, self.h);
            calib_ops::clamp_cx(&mut self.cal, self.w);
            storage::save(&cal_key(self.cal.keys), &self.cal);
        }
    }

    /// Satu frame; true bila lagu selesai.
    fn frame(&mut self, now: f64, playing: bool, lang: Lang) -> bool {
        let dt = self
            .last
            .map_or(0.0, |l| ((now - l) / 1000.0).clamp(0.0, 0.1));
        self.last = Some(now);
        let src = self.audio_pre(playing, dt);
        let clocked = src == ClockSrc::Audio;
        self.clocked_frames = if clocked { self.clocked_frames + 1 } else { 0 };
        let mut ended = false;
        if playing {
            let prev = self.player.beat;
            let audio_t = self
                .backing
                .as_ref()
                .filter(|_| clocked)
                .map(Backing::time_sec);
            let fired = match audio_t {
                Some(t) => {
                    let target =
                        audio_beat(t, self.song.offset_sec, self.latency_sec(), self.song.bpm);
                    self.player.sync_to(&self.song, target)
                }
                None if src == ClockSrc::Freeze => Vec::new(),
                None => {
                    let d = beats_for(dt, self.song.bpm, self.player.speed);
                    self.player.advance(&self.song, d)
                }
            };
            if self.player.beat < prev - 1e-9 {
                // loop melingkar (atau seek mundur): audio ikut pindah sekarang juga
                self.backing_pending = true;
                self.clocked_frames = 0;
                if let Some(b) = &self.backing
                    && clocked
                    && let AudioPlan::Play(t) = avsync::plan_audio(
                        self.player.beat,
                        self.song.offset_sec,
                        self.latency_sec(),
                        self.song.bpm,
                        b.duration(),
                    )
                {
                    b.seek_sec(t);
                    self.backing_pending = false;
                }
            }
            for k in fired {
                if let Some(lane) = tine_index(self.cal.keys, self.song.notes[k].pitch) {
                    self.pluck_lane(lane);
                }
            }
            if self.player.ended(&self.song) {
                let lead = self.lead();
                self.player.restart(lead);
                self.backing_pending = true;
                ended = true;
            }
        }
        if self.debug {
            self.debug_report(clocked);
        }
        for f in &mut self.flash {
            *f = (*f - dt * 3.0).max(0.0);
        }
        stage::draw(
            &self.ctx,
            self.w,
            self.h,
            &self.song,
            &self.player,
            &self.cal,
            &self.flash,
            CalView {
                active: self.calibrating,
                per_tine: self.per_tine,
                selected: self.selected,
            },
            lang,
        );
        if !self.calibrating {
            stage::draw_missing(&self.ctx, self.missing, self.cal.keys, lang);
        }
        ended
    }

    /// Ganti lagu di dalam runtime yang sedang berjalan tanpa mereset kalibrasi
    /// (kecuali jumlah bilah lagu berubah 17 <-> 10, yang memuat kalibrasi jumlah bilah baru).
    fn reload_song(
        &mut self,
        mut song: Song,
        volume: u32,
        loop_a: Option<f64>,
        loop_b: Option<f64>,
    ) -> ReloadResult {
        song.sort_notes();
        song.sections.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        let keys_changed = song.keys != self.song.keys;
        if keys_changed {
            let saved =
                storage::load::<Calibration>(&cal_key(song.keys)).filter(|c| c.keys == song.keys);
            let had_saved = saved.is_some();
            let mut cal =
                saved.unwrap_or_else(|| Calibration::default_for(self.w, self.h, song.keys));
            if self.measured() {
                cal.clamp(self.w, self.h);
                if !had_saved {
                    storage::save(&cal_key(cal.keys), &cal);
                }
            }
            self.deferred_init = !self.measured() && !had_saved;
            self.cal = cal;
            self.flash = vec![0.0; self.cal.keys as usize];
            self.selected = None;
            self.drag = None;
        }

        let new_len = song.len_beats();
        let clamped_beat = live::clamp_beat_for_reload(self.player.beat, new_len);
        let (next_a, next_b) = live::retain_loop_for_len(loop_a, loop_b, new_len);

        let keep_backing = live::backing_unchanged(
            live::picked_track(&self.song.audio, self.track_pref).map(|(_, t)| t),
            live::picked_track(&song.audio, self.track_pref).map(|(_, t)| t),
        );

        let title = song.title.clone();
        let keys = song.keys;
        let has_original = song.audio.iter().any(|t| t.kind == AudioKind::Original);
        let has_backing = song.audio.iter().any(|t| t.kind == AudioKind::Backing);
        let sections = song.sections.clone();
        self.song = song;
        self.len = new_len;
        self.missing = missing_notes(&self.song, self.cal.keys);
        self.player.loop_ab = loop_range(next_a, next_b);
        self.player.seek(&self.song, clamped_beat);
        if keep_backing {
            // Iringan tidak berubah: pertahankan elemen Backing yang ada, cukup seek ulang
            // pada frame berikutnya bila tempo/offset berubah.
            self.backing_pending = true;
            self.clocked_frames = 0;
        } else {
            let backing = load_backing(&self.song, self.track_pref);
            if let Some(b) = &backing {
                b.set_volume(volume);
                b.set_rate(self.player.speed);
            }
            // Lepas iringan lama (jeda + hapus src lewat Drop) lalu pasang yang baru.
            self.backing = backing;
            self.backing_pending = true;
            self.clocked_frames = 0;
            self.was_clock = false;
            self.stall_sec = 0.0;
            self.slow = false;
            self.drift = DriftStat::default();
        }
        let active_section = section_at(&self.song.sections, self.player.beat);

        ReloadResult {
            title,
            keys,
            len: new_len,
            has_original,
            has_backing,
            sections,
            active_section,
            keys_changed,
            loop_a: next_a,
            loop_b: next_b,
        }
    }
}

/// Jeda (ms) sebelum mencoba sekali lagi saat muat ulang lagu gagal (non-404).
const RELOAD_RETRY_DELAY_MS: i32 = 1000;

struct ReloadResult {
    title: String,
    keys: u8,
    len: f64,
    has_original: bool,
    has_backing: bool,
    sections: Vec<Section>,
    active_section: Option<usize>,
    keys_changed: bool,
    loop_a: Option<f64>,
    loop_b: Option<f64>,
}

fn load_backing(song: &Song, pref: TrackPref) -> Option<Backing> {
    let (kind, track) = live::picked_track(&song.audio, pref)?;
    let key = live::audio_cache_key(track);
    Backing::load(&format!(
        "/api/songs/{}/audio/{kind}?v={}",
        api::encode_id(&song.id),
        api::encode_id(&key),
    ))
}

type NavFn = Rc<dyn Fn(&str, leptos_router::NavigateOptions)>;

#[derive(Clone)]
struct ReloadEnv {
    shared: Shared,
    alive: Arc<AtomicBool>,
    song_id: String,
    current_rev: Rc<Cell<u64>>,
    reload_gen: Rc<Cell<u64>>,
    retry_timer: Rc<RefCell<live::Timer>>,
    live: LiveCtx,
    navigate: NavFn,
    ui: Ui,
    title: RwSignal<String>,
    song_keys: RwSignal<u8>,
    song_len: RwSignal<f64>,
    has_original: RwSignal<bool>,
    has_backing: RwSignal<bool>,
    sections: RwSignal<Vec<Section>>,
    volume: RwSignal<u32>,
    loop_a: RwSignal<Option<f64>>,
    loop_b: RwSignal<Option<f64>>,
}

fn spawn_reload(env: ReloadEnv, my_gen: u64, kind: ReloadKind, can_retry: bool) {
    spawn_local(async move {
        match api::get_song(&env.song_id).await {
            Ok(new_song) => {
                if !env.alive.load(Ordering::Relaxed) || env.reload_gen.get() != my_gen {
                    return;
                }
                let cur_rev =
                    with_rt(&env.shared, |rt| rt.song.rev).unwrap_or_else(|| env.current_rev.get());
                let apply = match kind {
                    ReloadKind::Changed(_) => new_song.rev > cur_rev,
                    ReloadKind::Reconnect => new_song.rev != cur_rev,
                    ReloadKind::Open => true,
                };
                if !apply {
                    return;
                }
                let new_rev = new_song.rev;
                let vol = env.volume.get_untracked();
                let la = env.loop_a.get_untracked();
                let lb = env.loop_b.get_untracked();
                if let Some(res) = with_rt(&env.shared, |rt| rt.reload_song(new_song, vol, la, lb))
                {
                    env.current_rev.set(new_rev);
                    env.title.set(res.title);
                    env.song_keys.set(res.keys);
                    env.song_len.set(res.len);
                    env.has_original.set(res.has_original);
                    env.has_backing.set(res.has_backing);
                    env.sections.set(res.sections);
                    env.ui.active_section.set(res.active_section);
                    if res.loop_a != la {
                        env.loop_a.set(res.loop_a);
                    }
                    if res.loop_b != lb {
                        env.loop_b.set(res.loop_b);
                    }
                    if res.keys_changed {
                        env.ui.selected.set(None);
                        env.ui.cal_tick.update(|t| *t = t.wrapping_add(1));
                    }
                }
            }
            Err(ApiError::Status { status: 404, .. }) => {
                if !env.alive.load(Ordering::Relaxed) || env.reload_gen.get() != my_gen {
                    return;
                }
                env.live.list_notice.set(Some(ListNotice::DeletedOnLaptop));
                env.live.bump_list();
                (env.navigate)("/", Default::default());
            }
            Err(e) => {
                if !env.alive.load(Ordering::Relaxed) || env.reload_gen.get() != my_gen {
                    return;
                }
                leptos::logging::error!("gagal memuat ulang lagu {}: {e}", env.song_id);
                if can_retry {
                    let env_retry = env.clone();
                    if let Ok(mut timer) = env.retry_timer.try_borrow_mut() {
                        timer.schedule(RELOAD_RETRY_DELAY_MS, move || {
                            if !env_retry.alive.load(Ordering::Relaxed)
                                || env_retry.reload_gen.get() != my_gen
                            {
                                return;
                            }
                            spawn_reload(env_retry, my_gen, kind, false);
                        });
                    }
                }
            }
        }
    });
}

fn missing_notes(song: &Song, keys: u8) -> usize {
    song.notes
        .iter()
        .filter(|n| tine_index(keys, n.pitch).is_none())
        .count()
}

fn setup(
    canvas: HtmlCanvasElement,
    song: Song,
    shared: &Shared,
    prefs: Prefs,
    backing: Option<Backing>,
    debug: bool,
    cal_tick: RwSignal<u32>,
) {
    let Some(ctx) = canvas
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|o| o.dyn_into::<CanvasRenderingContext2d>().ok())
    else {
        return;
    };
    let Some(parent) = canvas.parent_element() else {
        return;
    };
    let r = parent.get_bounding_client_rect();
    let (w, h) = (r.width(), r.height());

    // Panggung bisa terukur 0 px (belum ditata): jangan jepit atau simpan, tunda sampai ada ukuran.
    let measured = w >= 1.0 && h >= 1.0;
    let saved = storage::load::<Calibration>(&cal_key(song.keys)).filter(|c| c.keys == song.keys);
    let had_saved = saved.is_some();
    let mut cal = saved.unwrap_or_else(|| Calibration::default_for(w, h, song.keys));
    if measured {
        cal.clamp(w, h);
        if !had_saved {
            storage::save(&cal_key(cal.keys), &cal);
        }
    }
    let deferred_init = !measured && !had_saved;

    let missing = missing_notes(&song, cal.keys);
    let lead = cal.hit_y(h) / cal.ppb + 0.5;
    let song_len = song.len_beats();
    let mut player = Player::new(lead);
    player.mode = prefs.mode.to_mode();
    player.speed = f64::from(prefs.speed_pct) / 100.0;
    let rt = Rt {
        player,
        flash: vec![0.0; cal.keys as usize],
        song,
        cal,
        synth: None,
        ctx,
        canvas,
        w,
        h,
        last: None,
        missing,
        len: song_len,
        sound: prefs.sound,
        calibrating: false,
        per_tine: false,
        selected: None,
        drag: None,
        deferred_init,
        observer: None,
        backing,
        track_pref: prefs.track,
        latency_ms: prefs.latency_ms,
        backing_pending: true,
        clocked_frames: 0,
        was_clock: false,
        stall_sec: 0.0,
        slow: false,
        debug,
        drift: DriftStat::default(),
        frames: 0,
        debug_obj: debug.then(|| {
            let o = js_sys::Object::new();
            if let Some(w) = web_sys::window() {
                let _ = js_sys::Reflect::set(&w, &"__kt".into(), &o);
            }
            o
        }),
    };
    if let Some(b) = &rt.backing {
        b.set_volume(prefs.volume);
    }
    *shared.borrow_mut() = Some(rt);

    let sh = shared.clone();
    let cb = Closure::<dyn FnMut()>::new(move || {
        let changed = sh.borrow_mut().as_mut().is_some_and(Rt::resize);
        if changed {
            cal_tick.update(|t| *t = t.wrapping_add(1));
        }
    });
    let init_changed = shared.borrow_mut().as_mut().is_some_and(Rt::resize);
    if init_changed {
        cal_tick.update(|t| *t = t.wrapping_add(1));
    }
    if let Ok(o) = ResizeObserver::new(cb.as_ref().unchecked_ref()) {
        o.observe(&parent);
        if let Some(rt) = shared.borrow_mut().as_mut() {
            rt.observer = Some((o, cb));
        }
    }
}

fn start_loop(shared: Shared, alive: Arc<AtomicBool>, ui: Ui) {
    let holder: Rc<RefCell<Option<FrameCb>>> = Rc::new(RefCell::new(None));
    let next = holder.clone();
    *next.borrow_mut() = Some(Closure::new(move |now: f64| {
        if !alive.load(Ordering::Relaxed) {
            // lepas rt (putuskan observer) dan closure ini sendiri
            *shared.borrow_mut() = None;
            holder.borrow_mut().take();
            return;
        }
        let mut ended = false;
        if let Some(rt) = shared.borrow_mut().as_mut() {
            rt.sync_ui(ui);
            let cur_lang = ui.lang.get_untracked();
            ended = rt.frame(now, ui.playing.get_untracked(), cur_lang);
            let pct = speed_to_pct(rt.player.speed);
            if ui.speed_pct.get_untracked() != pct {
                ui.speed_pct.set(pct);
            }
            let msg = rt.audio_msg();
            if ui.audio_msg.get_untracked() != msg {
                ui.audio_msg.set(msg);
            }
            if rt.debug {
                rt.frames = rt.frames.wrapping_add(1);
                if rt.frames % 6 == 0 {
                    ui.debug_text.set(cur_lang.fmt(Fmt::DebugDrift {
                        drift: rt.debug_drift_now(),
                        max: rt.drift.max_abs_ms,
                        n: rt.drift.samples,
                    }));
                }
            }
            let f = progress_fraction(rt.player.beat, rt.len);
            if (ui.progress.get_untracked() - f).abs() > 0.0005 {
                ui.progress.set(f);
            }
            let sec = section_at(&rt.song.sections, rt.player.beat);
            if ui.active_section.get_untracked() != sec {
                ui.active_section.set(sec);
            }
        }
        if ended {
            ui.playing.set(false);
        }
        if let (Some(win), Some(cb)) = (web_sys::window(), holder.borrow().as_ref()) {
            let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }));
    if let (Some(win), Some(cb)) = (web_sys::window(), next.borrow().as_ref()) {
        let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
    }
}

#[component]
pub fn PracticePage() -> impl IntoView {
    let lang = use_lang();
    let live = expect_context::<LiveCtx>();
    let params = use_params_map();
    let attempt = RwSignal::new(0u32);
    let song = LocalResource::new(move || {
        attempt.get();
        let fetch_seq = live.current_seq();
        let id = params.read().get("id").unwrap_or_default();
        async move { (fetch_seq, api::get_song(&id).await) }
    });

    // Jika pemuatan awal gagal (belum ada PracticeView), event Open/Reconnect ikut mencoba lagi.
    let last_err_seq = Cell::new(live.song_reload.get_untracked().map_or(0, |r| r.seq));
    Effect::new(move |_| {
        let Some(req) = live.song_reload.get() else {
            return;
        };
        if req.seq <= last_err_seq.get() {
            return;
        }
        last_err_seq.set(req.seq);
        if matches!(song.get_untracked(), Some((_, Err(_)))) {
            let cur_id = params.read_untracked().get("id").unwrap_or_default();
            if req.id.as_deref().is_none_or(|id| id == cur_id) {
                attempt.update(|n| *n = n.wrapping_add(1));
            }
        }
    });

    view! {
        <Suspense fallback=move || view! {
            <header class="bar slim"><h1>"KaliTune"</h1></header>
            <main class="wrap state"><p>{move || lang.get().t(Str::LoadingSong)}</p></main>
        }>
            {move || {
                song.get().map(|(fetch_seq, res)| match res {
                    Ok(s) => view! { <PracticeView song=s fetched_at_seq=fetch_seq/> }.into_any(),
                    Err(e) => view! {
                        <header class="bar slim"><h1>"KaliTune"</h1></header>
                        <main class="wrap state">
                            {error_view(e, attempt)}
                            <A href="/" attr:class="btn">{move || lang.get().t(Str::Back)}</A>
                        </main>
                    }.into_any(),
                })
            }}
        </Suspense>
    }
}

fn with_rt<R>(shared: &Shared, f: impl FnOnce(&mut Rt) -> R) -> Option<R> {
    shared.borrow_mut().as_mut().map(f)
}

/// Lepas fokus tombol supaya Spasi/Enter/pedal tetap sampai ke pendengar keyboard.
fn blur_active() {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.active_element())
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = el.blur();
    }
}

fn is_fullscreen() -> bool {
    web_sys::window()
        .and_then(|w| w.document())
        .is_some_and(|d| d.fullscreen_element().is_some())
}

#[component]
fn PracticeView(mut song: Song, fetched_at_seq: u64) -> impl IntoView {
    let lang = use_lang();
    song.sections.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    let prefs = storage::load::<Prefs>(KEY_PREFS)
        .unwrap_or_default()
        .sanitized();
    let ui = Ui {
        playing: RwSignal::new(false),
        speed_pct: RwSignal::new(prefs.speed_pct),
        progress: RwSignal::new(0.0),
        calibrating: RwSignal::new(false),
        per_tine: RwSignal::new(false),
        selected: RwSignal::new(None),
        cal_tick: RwSignal::new(0),
        audio_msg: RwSignal::new(None),
        debug_text: RwSignal::new(String::new()),
        active_section: RwSignal::new(None),
        lang,
    };
    let playing = ui.playing;
    let speed_pct = ui.speed_pct;
    let wait_mode = RwSignal::new(prefs.mode == ModePref::Wait);
    let sound = RwSignal::new(prefs.sound);
    let track_pref = RwSignal::new(prefs.track);
    let volume = RwSignal::new(prefs.volume);
    let latency_ms = RwSignal::new(prefs.latency_ms);
    let bar_hidden = RwSignal::new(false);
    let loop_open = RwSignal::new(false);
    let loop_a = RwSignal::new(None::<f64>);
    let loop_b = RwSignal::new(None::<f64>);
    let ramp_sel = RwSignal::new(0u32);
    let fullscreen = RwSignal::new(is_fullscreen());
    let user_tempo = RwSignal::new(prefs.speed_pct);
    let canvas_ref = NodeRef::<html::Canvas>::new();
    let shared: Shared = Rc::new(RefCell::new(None));
    let alive = Arc::new(AtomicBool::new(true));
    let song_id = song.id.clone();
    let initial_rev = song.rev;
    let title = RwSignal::new(song.title.clone());
    let song_keys = RwSignal::new(song.keys);
    let song_len = RwSignal::new(song.len_beats());
    let sections = RwSignal::new(song.sections.clone());
    let has_original = RwSignal::new(song.audio.iter().any(|t| t.kind == AudioKind::Original));
    let has_backing = RwSignal::new(song.audio.iter().any(|t| t.kind == AudioKind::Backing));
    let has_audio = move || has_original.get() || has_backing.get();
    let debug = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .is_some_and(|q| avsync::has_debug_flag(&q));
    let backing = load_backing(&song, prefs.track);

    {
        let shared = shared.clone();
        let alive = alive.clone();
        canvas_ref.on_load(move |canvas| {
            setup(canvas, song, &shared, prefs, backing, debug, ui.cal_tick);
            start_loop(shared, alive, ui);
        });
    }
    // Muat ulang lagu di tempat saat Studio menyimpan perubahan, menekan "Coba di HP" pada lagu
    // yang sama, atau EventSource tersambung ulang setelah galat.
    let retry_timer = Rc::new(RefCell::new(live::Timer::new()));
    let retry_timer_guard = StoredValue::new_local(retry_timer.clone());
    {
        let live = expect_context::<LiveCtx>();
        let navigate: NavFn = Rc::new(use_navigate());
        // Mulai dari 0 agar event Changed yang tiba saat pemuatan awal tidak terlewat;
        // rev gating mengabaikan Changed lama, sedangkan Open/Reconnect sebelum fetch diabaikan.
        let last_seq = Cell::new(0u64);
        let reload_env = ReloadEnv {
            shared: shared.clone(),
            alive: alive.clone(),
            song_id,
            current_rev: Rc::new(Cell::new(initial_rev)),
            reload_gen: Rc::new(Cell::new(0u64)),
            retry_timer: retry_timer.clone(),
            live,
            navigate,
            ui,
            title,
            song_keys,
            song_len,
            has_original,
            has_backing,
            sections,
            volume,
            loop_a,
            loop_b,
        };
        Effect::new(move |_| {
            let Some(req) = live.song_reload.get() else {
                return;
            };
            if req.seq <= last_seq.get() {
                return;
            }
            last_seq.set(req.seq);
            if let Some(target_id) = &req.id
                && target_id != &reload_env.song_id
            {
                return;
            }
            let incoming_rev = match req.kind {
                ReloadKind::Changed(rev) => Some(rev),
                ReloadKind::Open | ReloadKind::Reconnect => {
                    if req.seq <= fetched_at_seq {
                        return;
                    }
                    None
                }
            };
            let cur_rev = with_rt(&reload_env.shared, |rt| rt.song.rev)
                .unwrap_or_else(|| reload_env.current_rev.get());
            if !live::should_reload_rev(cur_rev, incoming_rev) {
                return;
            }
            if let Ok(mut t) = reload_env.retry_timer.try_borrow_mut() {
                t.cancel();
            }
            let my_gen = reload_env.reload_gen.get().wrapping_add(1);
            reload_env.reload_gen.set(my_gen);
            spawn_reload(reload_env.clone(), my_gen, req.kind, true);
        });
    }
    // Halaman ditinggalkan: lepas iringan (lewat Rt) dan hentikan video penjaga layar.
    let leave = StoredValue::new_local(Leave(shared.clone()));
    let _ = leave;
    // Video senyap diputar mulai Main pertama (gestur pengguna), dihentikan saat halaman ditinggalkan.
    Effect::new(move |_| {
        if playing.get() {
            wake::keep_awake(true);
        }
    });
    on_cleanup({
        let alive = alive.clone();
        move || {
            alive.store(false, Ordering::Relaxed);
            retry_timer_guard.with_value(|t| {
                if let Ok(mut guard) = t.try_borrow_mut() {
                    guard.cancel();
                }
            });
        }
    });

    // Pendengar window/document; dilepas saat pemilik komponen dibuang.
    let listeners = StoredValue::new_local(Vec::<Listener>::new());
    if let Some(win) = web_sys::window() {
        let shared = shared.clone();
        let keys = Listener::add(win.into(), "keydown", move |ev| {
            let Ok(ev) = ev.dyn_into::<KeyboardEvent>() else {
                return;
            };
            if ev.ctrl_key() || ev.alt_key() || ev.meta_key() {
                return;
            }
            if let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok())
                && (controls::ignores_key_target(&t.tag_name())
                    || t.get_attribute("role").as_deref() == Some("button"))
            {
                return;
            }
            // Saat kalibrasi pedal tidak dipakai; panah menggeser jalur terpilih (boleh berulang).
            if ui.calibrating.get_untracked() {
                let dir = match ev.key().as_str() {
                    "ArrowLeft" => -1,
                    "ArrowRight" => 1,
                    _ => return,
                };
                if ui.per_tine.get_untracked() {
                    ev.prevent_default();
                    with_rt(&shared, |rt| {
                        if let Some(i) = rt.selected {
                            rt.edit_cal(|c, _, _| calib_ops::nudge_tine(c, i, dir));
                        }
                    });
                    ui.cal_tick.update(|t| *t = t.wrapping_add(1));
                }
                return;
            }
            if ev.repeat() {
                return;
            }
            let Some(action) = controls::key_action(&ev.key()) else {
                return;
            };
            ev.prevent_default();
            with_rt(&shared, |rt| {
                rt.ensure_audio();
                if action == KeyAction::Restart {
                    let lead = rt.lead();
                    rt.player.restart(lead);
                    rt.backing_pending = true;
                } else if rt.player.release() {
                    playing.set(true);
                } else if action == KeyAction::ReleaseOrToggle {
                    playing.update(|p| *p = !*p);
                }
            });
        });
        listeners.update_value(|l| l.push(keys));
    }
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        // Tab disembunyikan (layar HP mati, ganti aplikasi): jeda; pengguna menekan Main untuk lanjut.
        let shared = shared.clone();
        let vis = Listener::add(doc.clone().into(), "visibilitychange", move |_| {
            if web_sys::window()
                .and_then(|w| w.document())
                .is_some_and(|d| d.hidden())
            {
                // Jeda audio iringan langsung di sini: rAF berhenti di tab tersembunyi,
                // sedangkan elemen audio tetap berbunyi di latar belakang.
                with_rt(&shared, |rt| {
                    if let Some(b) = &rt.backing {
                        b.pause();
                    }
                    rt.backing_pending = true;
                });
                playing.set(false);
            }
        });
        listeners.update_value(|l| l.push(vis));
        let fs = Listener::add(doc.into(), "fullscreenchange", move |_| {
            fullscreen.set(is_fullscreen())
        });
        listeners.update_value(|l| l.push(fs));
    }

    let save_prefs = move || {
        storage::save(
            KEY_PREFS,
            &Prefs {
                mode: if wait_mode.get_untracked() {
                    ModePref::Wait
                } else {
                    ModePref::Run
                },
                speed_pct: user_tempo.get_untracked(),
                sound: sound.get_untracked(),
                track: track_pref.get_untracked(),
                volume: volume.get_untracked(),
                latency_ms: latency_ms.get_untracked(),
            },
        );
    };

    // Terapkan loop A-B dan tempo naik ke pemutar.
    let apply_loop = {
        let shared = shared.clone();
        move || {
            with_rt(&shared, |rt| {
                rt.player.loop_ab = loop_range(loop_a.get_untracked(), loop_b.get_untracked());
                rt.player.ramp = ramp_for(ramp_sel.get_untracked(), rt.player.speed);
            });
        }
    };

    let on_play = {
        let shared = shared.clone();
        move |_| {
            // Saat kalibrasi tombol ini diblokir: kalibrasi memang menjeda lagu dan not tidak boleh
            // jalan di belakang panel; tutup kalibrasi (Selesai) dulu.
            if ui.calibrating.get_untracked() {
                return;
            }
            with_rt(&shared, |rt| rt.ensure_audio());
            playing.update(|p| *p = !*p);
            blur_active();
        }
    };

    let on_restart = {
        let shared = shared.clone();
        move |_| {
            with_rt(&shared, |rt| {
                rt.ensure_audio();
                let lead = rt.lead();
                rt.player.restart(lead);
                rt.backing_pending = true;
            });
            blur_active();
        }
    };

    let on_mode = {
        let shared = shared.clone();
        move |_| {
            wait_mode.update(|w| *w = !*w);
            let w = wait_mode.get_untracked();
            with_rt(&shared, |rt| {
                rt.player.mode = if w { Mode::Wait } else { Mode::Run };
                if !w {
                    rt.player.waiting = false;
                }
            });
            save_prefs();
            blur_active();
        }
    };

    let on_speed = {
        let apply_loop = apply_loop.clone();
        let shared = shared.clone();
        move |ev| {
            let Ok(raw) = event_target_value(&ev).parse::<u32>() else {
                return;
            };
            let pct = Prefs {
                speed_pct: raw,
                ..Prefs::default()
            }
            .sanitized()
            .speed_pct;
            speed_pct.set(pct);
            user_tempo.set(pct);
            with_rt(&shared, |rt| rt.player.speed = f64::from(pct) / 100.0);
            apply_loop();
            save_prefs();
        }
    };

    let on_sound = {
        let shared = shared.clone();
        move |_| {
            sound.update(|s| *s = !*s);
            let on = sound.get_untracked();
            with_rt(&shared, |rt| {
                rt.sound = on;
                if on {
                    rt.ensure_audio();
                }
            });
            save_prefs();
            blur_active();
        }
    };

    let on_track_change = {
        let shared = shared.clone();
        move |ev| {
            let pref = TrackPref::from_value(&event_target_value(&ev));
            track_pref.set(pref);
            let vol = volume.get_untracked();
            with_rt(&shared, |rt| {
                rt.set_track_pref(pref, vol);
                rt.ensure_audio();
            });
            save_prefs();
            blur_active();
        }
    };

    let on_latency = {
        let shared = shared.clone();
        move |ev| {
            let Ok(raw) = event_target_value(&ev).parse::<i32>() else {
                return;
            };
            let clamped = clamp_latency_ms(raw);
            latency_ms.set(clamped);
            with_rt(&shared, |rt| {
                rt.latency_ms = clamped;
            });
            save_prefs();
        }
    };

    let on_section_select = {
        let shared = shared.clone();
        move |ev| {
            if ui.calibrating.get_untracked() {
                return;
            }
            let Ok(idx) = event_target_value(&ev).parse::<usize>() else {
                return;
            };
            let active = with_rt(&shared, |rt| {
                let beat = rt.song.sections.get(idx)?.beat;
                rt.ensure_audio();
                rt.player.seek(&rt.song, beat);
                rt.backing_pending = true;
                Some(section_at(&rt.song.sections, rt.player.beat))
            })
            .flatten();
            if let Some(sec) = active {
                ui.active_section.set(sec);
            }
            blur_active();
        }
    };

    let on_section_loop = {
        let shared = shared.clone();
        let apply_loop = apply_loop.clone();
        move |_| {
            let range = with_rt(&shared, |rt| {
                let idx = section_at(&rt.song.sections, rt.player.beat)?;
                section_loop_range(&rt.song.sections, idx, rt.len)
            })
            .flatten();
            if let Some((a, b)) = range {
                loop_a.set(Some(a));
                loop_b.set(Some(b));
                apply_loop();
            }
            blur_active();
        }
    };

    let on_volume = {
        let shared = shared.clone();
        move |ev| {
            let v = event_target_value(&ev)
                .parse::<u32>()
                .unwrap_or(80)
                .min(100);
            volume.set(v);
            with_rt(&shared, |rt| {
                if let Some(b) = &rt.backing {
                    b.set_volume(v);
                }
            });
        }
    };

    let on_calibrate = move |_| {
        let on = !ui.calibrating.get_untracked();
        if on {
            playing.set(false);
        } else {
            ui.per_tine.set(false);
        }
        ui.calibrating.set(on);
        blur_active();
    };

    let on_fullscreen = move |_| {
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            if is_fullscreen() {
                doc.exit_fullscreen();
            } else if let Some(el) = doc.document_element() {
                let _ = el.request_fullscreen();
            }
        }
        blur_active();
    };

    let set_marker = |which_a: bool| {
        let shared = shared.clone();
        let apply_loop = apply_loop.clone();
        move |_| {
            let Some(b) = with_rt(&shared, |rt| round_half(rt.player.beat)) else {
                return;
            };
            if which_a {
                loop_a.set(Some(b));
            } else {
                loop_b.set(Some(b));
            }
            apply_loop();
            blur_active();
        }
    };
    let on_set_a = set_marker(true);
    let on_set_b = set_marker(false);

    let on_clear_loop = {
        let apply_loop = apply_loop.clone();
        move |_| {
            loop_a.set(None);
            loop_b.set(None);
            apply_loop();
            blur_active();
        }
    };

    let on_ramp = {
        let apply_loop = apply_loop.clone();
        move |ev| {
            ramp_sel.set(event_target_value(&ev).parse().unwrap_or(0));
            apply_loop();
            blur_active();
        }
    };

    let on_seek = {
        let shared = shared.clone();
        move |ev: PointerEvent| {
            if ui.calibrating.get_untracked() {
                return;
            }
            let Some(el) = ev
                .current_target()
                .and_then(|t| t.dyn_into::<Element>().ok())
            else {
                return;
            };
            let r = el.get_bounding_client_rect();
            if r.width() < 1.0 {
                return;
            }
            let f = (f64::from(ev.client_x()) - r.left()) / r.width();
            with_rt(&shared, |rt| {
                rt.ensure_audio();
                let b = seek_beat(f, rt.len);
                rt.player.seek(&rt.song, b);
                rt.backing_pending = true;
            });
        }
    };

    let pointer_xy = |ev: &PointerEvent, rt: &Rt| {
        let r = rt.canvas.get_bounding_client_rect();
        (
            f64::from(ev.client_x()) - r.left(),
            f64::from(ev.client_y()) - r.top(),
        )
    };

    let on_down = {
        let shared = shared.clone();
        move |ev: PointerEvent| {
            if ev.button() != 0 {
                return;
            }
            let picked;
            {
                let mut guard = shared.borrow_mut();
                let Some(rt) = guard.as_mut() else { return };
                rt.sync_ui(ui);
                let (x, y) = pointer_xy(&ev, rt);
                if rt.calibrating {
                    // saat kalibrasi: geser/ubah lebar atau pilih jalur, tanpa petik
                    picked = rt.calib_down(x, y);
                    if rt.drag.is_some()
                        && let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok())
                    {
                        let _ = t.set_pointer_capture(ev.pointer_id());
                    }
                } else {
                    rt.ensure_audio();
                    if rt.player.release() {
                        playing.set(true);
                        return;
                    }
                    if let Some(lane) = rt.cal.lane_at(x, rt.w) {
                        rt.pluck_lane(lane);
                    }
                    return;
                }
            }
            if picked.is_some() {
                ui.selected.set(picked);
            }
        }
    };

    let on_move = {
        let shared = shared.clone();
        move |ev: PointerEvent| {
            with_rt(&shared, |rt| {
                if rt.drag.is_some() {
                    let (x, y) = pointer_xy(&ev, rt);
                    rt.calib_move(x, y);
                }
            });
        }
    };

    let on_up = {
        let shared = shared.clone();
        move |_: PointerEvent| {
            let dragged = with_rt(&shared, |rt| {
                let d = rt.drag.is_some();
                rt.calib_up();
                rt.ensure_audio();
                d
            });
            if dragged == Some(true) {
                ui.cal_tick.update(|t| *t = t.wrapping_add(1));
            }
        }
    };

    let band_style = move || {
        let len = song_len.get();
        match loop_range(loop_a.get(), loop_b.get()) {
            Some((a, b)) => format!(
                "left:{:.3}%;width:{:.3}%;display:block",
                progress_fraction(a, len) * 100.0,
                (progress_fraction(b, len) - progress_fraction(a, len)) * 100.0
            ),
            None => "display:none".to_string(),
        }
    };
    let marker_text = move || {
        let f = |v: Option<f64>| v.map_or("–".to_string(), |b| format!("{b}"));
        let (a, b) = (loop_a.get(), loop_b.get());
        match loop_range(a, b) {
            Some((a, b)) => format!("A {a} · B {b}"),
            None => format!("A {} · B {}", f(a), f(b)),
        }
    };

    let effective_track = move || {
        let pref = track_pref.get();
        match pref {
            TrackPref::Off => TrackPref::Off,
            TrackPref::Original => {
                if has_original.get() {
                    TrackPref::Original
                } else if has_backing.get() {
                    TrackPref::Backing
                } else {
                    TrackPref::Off
                }
            }
            TrackPref::Backing => {
                if has_backing.get() {
                    TrackPref::Backing
                } else if has_original.get() {
                    TrackPref::Original
                } else {
                    TrackPref::Off
                }
            }
        }
    };
    let active_section_name = move || {
        let idx = ui.active_section.get()?;
        sections.with(|secs| secs.get(idx).map(|s| s.name.clone()))
    };
    let latency_text = move || {
        let ms = latency_ms.get();
        if ms > 0 {
            format!("+{ms} ms")
        } else {
            format!("{ms} ms")
        }
    };

    view! {
        <div class="practice">
            <div class="controls" class:hidden=move || bar_hidden.get()>
                <header class="bar slim">
                    <A href="/" attr:class="btn small">{move || lang.get().t(Str::Back)}</A>
                    <h1>{move || title.get()}</h1>
                    <span
                        class="tag sec-now"
                        class:hidden=move || active_section_name().is_none()
                    >
                        {move || active_section_name().unwrap_or_default()}
                    </span>
                    <button class="btn small" prop:disabled=move || ui.calibrating.get() on:click=on_play>
                        {move || lang.get().t(if playing.get() { Str::Pause } else { Str::Play })}
                    </button>
                    <button class="btn small" on:click=on_restart>{move || lang.get().t(Str::Restart)}</button>
                    <button class="btn small" on:click=on_mode>
                        {move || lang.get().t(if wait_mode.get() { Str::ModeWait } else { Str::ModeRun })}
                    </button>
                    <label class="tempo">
                        {move || lang.get().t(Str::Tempo)}
                        <input
                            type="range"
                            min=SPEED_MIN.to_string()
                            max=SPEED_MAX.to_string()
                            step=SPEED_STEP.to_string()
                            prop:value=move || speed_pct.get().to_string()
                            on:input=on_speed
                            on:change=move |_| blur_active()
                        />
                        <output>{move || format!("{}%", speed_pct.get())}</output>
                    </label>
                    <button class="btn small" on:click=on_sound>
                        {move || lang.get().t(if sound.get() { Str::SoundOn } else { Str::SoundOff })}
                    </button>
                    <label class="tempo" class:hidden=move || !has_audio()>
                        {move || lang.get().t(Str::Backing)}
                        <select
                            aria-label=move || lang.get().t(Str::Backing)
                            prop:value=move || effective_track().as_value()
                            on:change=on_track_change
                        >
                            <option value="original" prop:disabled=move || !has_original.get()>
                                {move || lang.get().t(Str::Original)}
                            </option>
                            <option value="backing" prop:disabled=move || !has_backing.get()>
                                {move || lang.get().t(Str::Instrumental)}
                            </option>
                            <option value="off">{move || lang.get().t(Str::Off)}</option>
                        </select>
                    </label>
                    <label class="tempo" class:hidden=move || !has_audio()>
                        {move || lang.get().t(Str::BackingVolume)}
                        <input
                            type="range"
                            min="0"
                            max="100"
                            step="5"
                            prop:value=move || volume.get().to_string()
                            on:input=on_volume
                            on:change=move |_| { save_prefs(); blur_active(); }
                        />
                    </label>
                    <label class="tempo" class:hidden=move || sections.with(Vec::is_empty)>
                        {move || lang.get().t(Str::Section)}
                        <select
                            aria-label=move || lang.get().t(Str::Section)
                            prop:disabled=move || ui.calibrating.get()
                            prop:value=move || {
                                sections.track();
                                ui.active_section
                                    .get()
                                    .map_or_else(String::new, |i| i.to_string())
                            }
                            on:change=on_section_select
                        >
                            <option value="" disabled=true selected=move || ui.active_section.get().is_none()>"—"</option>
                            {move || {
                                sections
                                    .get()
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, s)| view! {
                                        <option value=i.to_string()>{s.name}</option>
                                    })
                                    .collect_view()
                            }}
                        </select>
                    </label>
                    <button
                        class="btn small"
                        class:hidden=move || sections.with(Vec::is_empty)
                        prop:disabled=move || ui.active_section.get().is_none() || ui.calibrating.get()
                        on:click=on_section_loop
                    >
                        {move || lang.get().t(Str::SetAbFromSection)}
                    </button>
                    <button class="btn small" on:click=on_calibrate>{move || lang.get().t(Str::Calibrate)}</button>
                    <button class="btn small" on:click=move |_| { loop_open.update(|o| *o = !*o); blur_active(); }>
                        {move || lang.get().t(Str::Loop)}
                    </button>
                    <button class="btn small" on:click=on_fullscreen>
                        {move || lang.get().t(if fullscreen.get() { Str::ExitFullScreen } else { Str::FullScreen })}
                    </button>
                    <button class="btn small" on:click=move |_| { bar_hidden.set(true); blur_active(); }>
                        {move || lang.get().t(Str::Hide)}
                    </button>
                </header>
                <div class="looprow" class:hidden=move || !loop_open.get()>
                    <button class="btn small" on:click=on_set_a>{move || lang.get().t(Str::SetA)}</button>
                    <button class="btn small" on:click=on_set_b>{move || lang.get().t(Str::SetB)}</button>
                    <button class="btn small" on:click=on_clear_loop>{move || lang.get().t(Str::ClearLoop)}</button>
                    <span class="markers">{marker_text}</span>
                    <label class="tempo">
                        {move || lang.get().t(Str::SpeedUpEachLoop)}
                        <select prop:value=move || ramp_sel.get().to_string() on:change=on_ramp>
                            <option value="0">{move || lang.get().t(Str::Off)}</option>
                            <option value="5">"+5%"</option>
                            <option value="10">"+10%"</option>
                        </select>
                    </label>
                    <label class="tempo latency">
                        {move || lang.get().t(Str::BackingLatency)}
                        <input
                            type="range"
                            aria-label=move || lang.get().t(Str::BackingLatency)
                            min=LATENCY_MIN.to_string()
                            max=LATENCY_MAX.to_string()
                            step=LATENCY_STEP.to_string()
                            prop:value=move || latency_ms.get().to_string()
                            on:input=on_latency
                            on:change=move |_| { save_prefs(); blur_active(); }
                        />
                        <output>{latency_text}</output>
                    </label>
                    <span class="hint">{move || lang.get().t(Str::LatencyHint)}</span>
                    <LangPicker compact=true/>
                </div>
            </div>
            <div class="progress" class:off=move || ui.calibrating.get() on:pointerdown=on_seek>
                <div class="track">
                    <div class="band" style=band_style></div>
                    <div class="fill" style=move || format!("width:{:.3}%", ui.progress.get() * 100.0)></div>
                </div>
            </div>
            <div class="stage">
                <canvas
                    node_ref=canvas_ref
                    on:pointerdown=on_down
                    on:pointermove=on_move
                    on:pointerup=on_up.clone()
                    on:pointercancel=on_up
                ></canvas>
                <CalibPanel
                    shared=shared.clone()
                    open=ui.calibrating
                    per_tine=ui.per_tine
                    selected=ui.selected
                    cal_tick=ui.cal_tick
                    song_keys=song_keys
                />
                <div class="notice" class:hidden=move || ui.audio_msg.get().is_none()>
                    {move || match ui.audio_msg.get() {
                        Some(AudioNotice::LoadFailed) => lang.get().t(Str::AudioLoadFailed),
                        Some(AudioNotice::Blocked) => lang.get().t(Str::AudioBlockedTap),
                        None => "",
                    }}
                </div>
                <div class="debugbox" class:hidden=!debug>{move || ui.debug_text.get()}</div>
                <button
                    class="btn small show-bar"
                    class:hidden=move || !bar_hidden.get()
                    on:click=move |_| { bar_hidden.set(false); blur_active(); }
                >
                    {move || lang.get().t(Str::Show)}
                </button>
            </div>
        </div>
    }
}
