//! Halaman `/studio/:id`: editor not interaktif dengan kanvas High-DPI, undo/redo,
//! pintasan keyboard, simpan dengan deteksi konflik 409, dan gelombang audio.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
};

use gloo_net::http::Request;
use kalitune_core::{
    AudioKind, Song,
    edit::{Doc, lanes},
    song::{AudioTrack, Section},
};
use leptos::{html, prelude::*, task::spawn_local};
use leptos_router::hooks::{use_navigate, use_params_map, use_query_map};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    AddEventListenerOptions, AudioBuffer, AudioContext, BeforeUnloadEvent,
    CanvasRenderingContext2d, Element, Event, EventTarget, HtmlCanvasElement, HtmlElement,
    KeyboardEvent, PointerEvent, ResizeObserver, WheelEvent,
};

use super::{
    AudioValidationError, WindowListener, draw, format_bpm, is_pitch_shift_error,
    keys::{EdKey, editor_key, ignores_editor_key_target},
    merge_saved_audio, merge_server_audio,
    playback::{
        PlaybackRt, StudioAudioNotice, TrackChoice, default_track_choice, follow_playhead_beat0,
        resolve_track, start_beat_for_play,
    },
    prevent_window_file_drop, studio_error_message,
    timeline::{
        Hit, LEFT_GUTTER_PX, MAX_PX_PER_BEAT, MIN_PX_PER_BEAT, RULER_HEIGHT_PX, View, Waveform,
        hit_note, peaks, snap,
    },
    tools::ToolsPanel,
};
use crate::{
    api, avsync,
    errors::ApiError,
    fmt::bilah_label,
    i18n::{Fmt, Lang, LangCtx, LangPicker, Str, use_lang},
};

/// Skala zoom bawaan (piksel per ketukan).
const DEFAULT_PX_PER_BEAT: f64 = 80.0;

/// Grid bawaan editor (1/4 ketukan).
const DEFAULT_GRID: f64 = 0.25;

/// Jumlah ember gelombang audio per detik (maks 200.000 ember per lagu).
const WAVEFORM_BUCKETS_PER_SEC: f64 = 200.0;
const MAX_WAVEFORM_BUCKETS: usize = 200_000;

/// Kunci penanda pada `history.state` untuk entri sentinel penjaga navigasi Back saat `dirty`.
const DIRTY_SENTINEL_KEY: &str = "__kalitune_dirty_guard";

/// Pilihan grid ketukan yang tersedia di bilah atas.
const GRID_OPTIONS: &[(&str, &str)] = &[
    ("1", "1"),
    ("0.5", "1/2"),
    ("0.25", "1/4"),
    ("0.125", "1/8"),
    ("0.0625", "1/16"),
];

/// Banner status terstruktur di atas kanvas editor (diformat reaktif sesuai bahasa aktif).
#[derive(Clone, PartialEq, Eq)]
pub(super) enum EditorBanner {
    Saved,
    SavedPitchCleared,
    ReloadedFromServer,
    SentToPhone(String),
    OctaveRejected { count: usize, up: bool },
    NewBackingNeedsShift,
    BackingUpdated(AudioKind),
    BackingDeleted(AudioKind),
    TitleRequired,
    AudioValidation(AudioValidationError),
    Api(ApiError),
    Conflict,
    PitchFailed(ApiError),
}

impl EditorBanner {
    fn is_error(&self) -> bool {
        matches!(
            self,
            EditorBanner::TitleRequired
                | EditorBanner::AudioValidation(_)
                | EditorBanner::Api(_)
                | EditorBanner::Conflict
                | EditorBanner::PitchFailed(_)
        )
    }

    fn text(&self, lang: Lang) -> String {
        match self {
            EditorBanner::Saved => lang.t(Str::SongSaved).to_string(),
            EditorBanner::SavedPitchCleared => lang.t(Str::SongSavedPitchCleared).to_string(),
            EditorBanner::ReloadedFromServer => lang.t(Str::ReloadedFromServer).to_string(),
            EditorBanner::SentToPhone(title) => lang.fmt(Fmt::SentToPhone(title)),
            EditorBanner::OctaveRejected { count, up } => lang.fmt(Fmt::OctaveRejected {
                count: *count,
                up: *up,
            }),
            EditorBanner::NewBackingNeedsShift => lang.t(Str::NewBackingNeedsShift).to_string(),
            EditorBanner::BackingUpdated(kind) => lang.fmt(Fmt::BackingUpdated(*kind)),
            EditorBanner::BackingDeleted(kind) => lang.fmt(Fmt::BackingDeleted(*kind)),
            EditorBanner::TitleRequired => lang.t(Str::ErrTitleRequired).to_string(),
            EditorBanner::AudioValidation(err) => lang.t(err.str_key()).to_string(),
            EditorBanner::Api(err) => studio_error_message(lang, err),
            EditorBanner::Conflict => lang.t(Str::ErrConflict).to_string(),
            EditorBanner::PitchFailed(err) => studio_error_message(lang, err),
        }
    }
}

/// Status seretan pointer yang sedang berlangsung di kanvas.
enum DragState {
    Move {
        pointer_id: i32,
        start_x: f64,
        start_y: f64,
        start_beat: f64,
        start_lane: usize,
        orig_note_beat: f64,
        d_beat: f64,
        d_lane: i32,
        moved: bool,
        clicked_already_selected: Option<usize>,
    },
    Resize {
        pointer_id: i32,
        start_x: f64,
        start_beat: f64,
        orig_note_end: f64,
        d_dur: f64,
    },
    Marquee {
        pointer_id: i32,
        start_x: f64,
        start_y: f64,
        cur_x: f64,
        cur_y: f64,
        initial_sel: BTreeSet<usize>,
    },
    Ruler {
        pointer_id: i32,
    },
}

impl DragState {
    fn pointer_id(&self) -> i32 {
        match self {
            DragState::Move { pointer_id, .. }
            | DragState::Resize { pointer_id, .. }
            | DragState::Marquee { pointer_id, .. }
            | DragState::Ruler { pointer_id } => *pointer_id,
        }
    }
}

/// Sinyal reaktif ringan yang disinkronkan dari `EditorRt` ke UI Leptos.
#[derive(Clone, Copy)]
pub(super) struct EditorUi {
    pub title: RwSignal<String>,
    pub artist: RwSignal<String>,
    pub dirty: RwSignal<bool>,
    pub can_undo: RwSignal<bool>,
    pub can_redo: RwSignal<bool>,
    pub note_count: RwSignal<usize>,
    pub sel_count: RwSignal<usize>,
    pub playhead: RwSignal<f64>,
    pub bpm: RwSignal<f64>,
    pub offset_sec: RwSignal<f64>,
    pub keys: RwSignal<u8>,
    pub scroll_beat: RwSignal<f64>,
    pub scroll_max: RwSignal<f64>,
    pub zoom_pct: RwSignal<u32>,
    pub playing: RwSignal<bool>,
    pub track_choice: RwSignal<TrackChoice>,
    pub audio_tracks: RwSignal<Vec<AudioTrack>>,
    pub sections: RwSignal<Vec<Section>>,
    pub audio_msg: RwSignal<Option<StudioAudioNotice>>,
    pub debug_text: RwSignal<String>,
    pub doc_tick: RwSignal<u64>,
    pub undo_tick: RwSignal<u64>,
}

type WaveformKey = (AudioKind, String);
type WaveformData = (Vec<(f32, f32)>, f64);

/// State runtime editor (tidak reaktif per-frame; kanvas digambar lewat rAF tergabung).
pub(super) struct EditorRt {
    pub doc: Doc,
    pub lane_pitches: Vec<u8>,
    pub view: View,
    pub grid: f64,
    pub playhead: f64,
    pub playback: PlaybackRt,
    pub track_choice: TrackChoice,
    saved_audio_semitones: Vec<(AudioKind, i8)>,
    waveform: Option<WaveformData>,
    waveform_key: Option<WaveformKey>,
    waveform_cache: Vec<(WaveformKey, WaveformData)>,
    waveform_gen: u64,
    pub edit_gen: u64,
    drag: Option<DragState>,
    cursor: &'static str,
    canvas: Option<HtmlCanvasElement>,
    ctx: Option<CanvasRenderingContext2d>,
    css_w: f64,
    css_h: f64,
    dpr: f64,
    raf_pending: bool,
    raf_id: Option<i32>,
    raf_cb: Option<Closure<dyn FnMut(f64)>>,
    observer: Option<(ResizeObserver, Closure<dyn FnMut()>)>,
    alive: Rc<Cell<bool>>,
    lang: LangCtx,
}

pub(super) type SharedRt = Rc<RefCell<EditorRt>>;

impl EditorRt {
    fn new(song: Song, debug: bool, lang: LangCtx) -> EditorRt {
        let lane_pitches = lanes(song.keys);
        let lane_count = lane_pitches.len();
        let track_choice = default_track_choice(&song.audio);
        let saved_audio_semitones = song.audio.iter().map(|t| (t.kind, t.semitones)).collect();
        let mut rt = EditorRt {
            doc: Doc::new(song),
            lane_pitches,
            view: View {
                beat0: 0.0,
                px_per_beat: DEFAULT_PX_PER_BEAT,
                lane_h: 28.0,
                top: RULER_HEIGHT_PX,
                left: LEFT_GUTTER_PX,
                lanes: lane_count,
            },
            grid: DEFAULT_GRID,
            playhead: 0.0,
            playback: PlaybackRt::new(debug),
            track_choice,
            saved_audio_semitones,
            waveform: None,
            waveform_key: None,
            waveform_cache: Vec::new(),
            waveform_gen: 0,
            edit_gen: 0,
            drag: None,
            cursor: "default",
            canvas: None,
            ctx: None,
            css_w: 0.0,
            css_h: 0.0,
            dpr: 1.0,
            raf_pending: false,
            raf_id: None,
            raf_cb: None,
            observer: None,
            alive: Rc::new(Cell::new(true)),
            lang,
        };
        rt.sync_backing_for_choice();
        rt
    }

    /// Kunci cache trek di server (`file:saved_semitones`), bukan revisi lagu.
    fn audio_cache_key_for(&self, kind: AudioKind) -> Option<String> {
        let track = self.doc.song.audio.iter().find(|t| t.kind == kind)?;
        let saved_semi = self
            .saved_audio_semitones
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(track.semitones, |(_, s)| *s);
        Some(format!("{}:{saved_semi}", track.file))
    }

    fn audio_url_for(&self, kind: AudioKind, key: &str) -> String {
        format!(
            "{}?v={}",
            api::audio_url(&self.doc.song.id, kind),
            api::encode_id(key)
        )
    }

    fn sync_backing_for_choice(&mut self) {
        let target = resolve_track(self.track_choice, &self.doc.song.audio).and_then(|k| {
            let key = self.audio_cache_key_for(k)?;
            let url = self.audio_url_for(k, &key);
            Some((k, key, url))
        });
        self.playback.sync_backing(target);
    }

    fn cleanup(&mut self) {
        self.alive.set(false);
        self.playback.cleanup();
        if let (Some(win), Some(id)) = (web_sys::window(), self.raf_id.take()) {
            let _ = win.cancel_animation_frame(id);
        }
        self.raf_pending = false;
        self.raf_cb = None;
        if let Some((obs, _)) = self.observer.take() {
            obs.disconnect();
        }
        self.waveform_cache.clear();
        self.drag = None;
        self.canvas = None;
        self.ctx = None;
    }

    fn update_lane_height(&mut self) {
        let count = self.lane_pitches.len();
        self.view.lanes = count;
        if count > 0 && self.css_h > self.view.top {
            self.view.lane_h = ((self.css_h - self.view.top) / count as f64).clamp(20.0, 44.0);
        }
    }

    fn resize_canvas(&mut self) {
        let Some(canvas) = self.canvas.as_ref() else {
            return;
        };
        let rect = canvas.get_bounding_client_rect();
        let css_w = rect.width().max(1.0);
        let css_h = rect.height().max(1.0);
        let dpr = web_sys::window()
            .map(|w| w.device_pixel_ratio())
            .filter(|&d| d.is_finite() && d > 0.0)
            .unwrap_or(1.0);

        let phys_w = (css_w * dpr).round().max(1.0) as u32;
        let phys_h = (css_h * dpr).round().max(1.0) as u32;
        if canvas.width() != phys_w {
            canvas.set_width(phys_w);
        }
        if canvas.height() != phys_h {
            canvas.set_height(phys_h);
        }
        self.css_w = css_w;
        self.css_h = css_h;
        self.dpr = dpr;
        self.update_lane_height();
    }

    fn set_cursor(&mut self, cursor: &'static str) {
        if self.cursor == cursor {
            return;
        }
        self.cursor = cursor;
        if let Some(canvas) = self.canvas.as_ref() {
            let _ = HtmlElement::style(canvas).set_property("cursor", cursor);
        }
    }

    fn hover_cursor(&self, x: f64, y: f64) -> &'static str {
        if x < self.view.left {
            return "default";
        }
        if y < self.view.top {
            return "pointer";
        }
        match hit_note(&self.doc.song.notes, &self.lane_pitches, &self.view, x, y) {
            Some((_, Hit::RightEdge)) => "ew-resize",
            Some((_, Hit::Body)) => "grab",
            None if self.view.lane_at(y).is_some() => "crosshair",
            None => "default",
        }
    }

    fn song_end_beat(&self) -> f64 {
        let last_note = self
            .doc
            .song
            .notes
            .iter()
            .map(|n| n.beat + n.dur.max(0.0))
            .fold(0.0f64, f64::max);
        let last_sec = self
            .doc
            .song
            .sections
            .iter()
            .map(|s| s.beat)
            .fold(0.0f64, f64::max);
        last_note
            .max(last_sec)
            .max(self.playhead)
            .max(self.view.beat0)
            + 16.0
    }

    fn render(&mut self) {
        let Some(ctx) = self.ctx.as_ref() else {
            return;
        };
        if self.css_w <= 0.0 || self.css_h <= 0.0 {
            return;
        }
        let _ = ctx.set_transform(self.dpr, 0.0, 0.0, self.dpr, 0.0, 0.0);

        let wf = self.waveform.as_ref().map(|(buckets, spb)| Waveform {
            buckets: buckets.as_slice(),
            sec_per_bucket: *spb,
        });

        let cur_lang = self.lang.get_untracked();
        match &self.drag {
            Some(DragState::Move { d_beat, d_lane, .. }) if *d_beat != 0.0 || *d_lane != 0 => {
                let mut preview = Doc::new(self.doc.song.clone());
                preview.sel = self.doc.sel.clone();
                preview.move_sel(*d_beat, *d_lane);
                draw::draw(
                    ctx,
                    &self.view,
                    &preview.song,
                    &preview.sel,
                    wf,
                    self.grid,
                    self.playhead,
                    self.css_w,
                    self.css_h,
                    cur_lang,
                );
            }
            Some(DragState::Resize { d_dur, .. }) if *d_dur != 0.0 => {
                let mut preview = Doc::new(self.doc.song.clone());
                preview.sel = self.doc.sel.clone();
                preview.resize_sel(*d_dur, self.grid);
                draw::draw(
                    ctx,
                    &self.view,
                    &preview.song,
                    &preview.sel,
                    wf,
                    self.grid,
                    self.playhead,
                    self.css_w,
                    self.css_h,
                    cur_lang,
                );
            }
            _ => {
                draw::draw(
                    ctx,
                    &self.view,
                    &self.doc.song,
                    &self.doc.sel,
                    wf,
                    self.grid,
                    self.playhead,
                    self.css_w,
                    self.css_h,
                    cur_lang,
                );
            }
        }

        if let Some(DragState::Marquee {
            start_x,
            start_y,
            cur_x,
            cur_y,
            ..
        }) = &self.drag
        {
            let x0 = start_x.min(*cur_x);
            let y0 = start_y.min(*cur_y);
            let rw = (cur_x - start_x).abs();
            let rh = (cur_y - start_y).abs();
            let body_w = (self.css_w - self.view.left).max(0.0);
            let body_h = (self.css_h - self.view.top).max(0.0);
            ctx.save();
            ctx.begin_path();
            ctx.rect(self.view.left, self.view.top, body_w, body_h);
            ctx.clip();
            ctx.set_fill_style_str("rgba(255,210,63,0.16)");
            ctx.fill_rect(x0, y0, rw, rh);
            ctx.set_stroke_style_str("#ffd23f");
            ctx.set_line_width(1.5);
            let dash = js_sys::Array::of2(&4.0.into(), &3.0.into());
            let _ = ctx.set_line_dash(&dash);
            ctx.stroke_rect(x0 + 0.5, y0 + 0.5, rw, rh);
            ctx.restore();
        }
    }
}

/// Penjaga RAII pembersihan `EditorRt` saat komponen editor di-unmount.
struct EditorCleanup(SharedRt);

impl Drop for EditorCleanup {
    fn drop(&mut self) {
        if let Ok(mut rt) = self.0.try_borrow_mut() {
            rt.cleanup();
        }
    }
}

/// Pendengar event non-passive (diperlukan untuk `wheel` dengan `prevent_default()`).
struct NonPassiveListener {
    target: EventTarget,
    name: &'static str,
    cb: Closure<dyn FnMut(Event)>,
}

impl NonPassiveListener {
    fn add(
        target: EventTarget,
        name: &'static str,
        f: impl FnMut(Event) + 'static,
    ) -> NonPassiveListener {
        let cb = Closure::<dyn FnMut(Event)>::new(f);
        let opts = AddEventListenerOptions::new();
        opts.set_passive(false);
        if let Err(e) = target.add_event_listener_with_callback_and_add_event_listener_options(
            name,
            cb.as_ref().unchecked_ref(),
            &opts,
        ) {
            leptos::logging::error!("gagal pasang listener {name}: {e:?}");
        }
        NonPassiveListener { target, name, cb }
    }
}

impl Drop for NonPassiveListener {
    fn drop(&mut self) {
        let _ = self
            .target
            .remove_event_listener_with_callback(self.name, self.cb.as_ref().unchecked_ref());
    }
}

pub(super) fn schedule_draw(shared: &SharedRt) {
    let mut rt = shared.borrow_mut();
    if rt.raf_pending || !rt.alive.get() {
        return;
    }
    rt.raf_pending = true;
    if rt.raf_cb.is_none() {
        let sh = Rc::clone(shared);
        rt.raf_cb = Some(Closure::new(move |_ts: f64| {
            let mut rt = sh.borrow_mut();
            rt.raf_pending = false;
            rt.raf_id = None;
            if !rt.alive.get() {
                return;
            }
            rt.render();
        }));
    }
    if let (Some(win), Some(cb)) = (web_sys::window(), rt.raf_cb.as_ref()) {
        match win.request_animation_frame(cb.as_ref().unchecked_ref()) {
            Ok(id) => rt.raf_id = Some(id),
            Err(_) => rt.raf_pending = false,
        }
    } else {
        rt.raf_pending = false;
    }
}

pub(super) fn sync_ui(rt: &EditorRt, ui: EditorUi) {
    if ui.title.get_untracked() != rt.doc.song.title {
        ui.title.set(rt.doc.song.title.clone());
    }
    if ui.artist.get_untracked() != rt.doc.song.artist {
        ui.artist.set(rt.doc.song.artist.clone());
    }
    let dirty = rt.doc.dirty();
    if ui.dirty.get_untracked() != dirty {
        ui.dirty.set(dirty);
    }
    let can_undo = rt.doc.can_undo();
    if ui.can_undo.get_untracked() != can_undo {
        ui.can_undo.set(can_undo);
    }
    let can_redo = rt.doc.can_redo();
    if ui.can_redo.get_untracked() != can_redo {
        ui.can_redo.set(can_redo);
    }
    let note_count = rt.doc.song.notes.len();
    if ui.note_count.get_untracked() != note_count {
        ui.note_count.set(note_count);
    }
    let sel_count = rt.doc.sel.len();
    if ui.sel_count.get_untracked() != sel_count {
        ui.sel_count.set(sel_count);
    }
    if (ui.playhead.get_untracked() - rt.playhead).abs() > 1e-6 {
        ui.playhead.set(rt.playhead);
    }
    if (ui.bpm.get_untracked() - rt.doc.song.bpm).abs() > 1e-6 {
        ui.bpm.set(rt.doc.song.bpm);
    }
    if (ui.offset_sec.get_untracked() - rt.doc.song.offset_sec).abs() > 1e-6 {
        ui.offset_sec.set(rt.doc.song.offset_sec);
    }
    if ui.keys.get_untracked() != rt.doc.song.keys {
        ui.keys.set(rt.doc.song.keys);
    }
    let beat0 = rt.view.beat0.max(0.0);
    if (ui.scroll_beat.get_untracked() - beat0).abs() > 0.05 {
        ui.scroll_beat.set(beat0);
    }
    let max_b = rt.song_end_beat();
    if (ui.scroll_max.get_untracked() - max_b).abs() > 0.5 {
        ui.scroll_max.set(max_b);
    }
    let pct = ((rt.view.px_per_beat / DEFAULT_PX_PER_BEAT) * 100.0).round() as u32;
    if ui.zoom_pct.get_untracked() != pct {
        ui.zoom_pct.set(pct);
    }
    let playing = rt.playback.is_playing();
    if ui.playing.get_untracked() != playing {
        ui.playing.set(playing);
    }
    if ui.track_choice.get_untracked() != rt.track_choice {
        ui.track_choice.set(rt.track_choice);
    }
    if ui.audio_tracks.get_untracked() != rt.doc.song.audio {
        ui.audio_tracks.set(rt.doc.song.audio.clone());
    }
    if ui.sections.get_untracked() != rt.doc.song.sections {
        ui.sections.set(rt.doc.song.sections.clone());
    }
    let msg = rt.playback.audio_msg();
    if ui.audio_msg.get_untracked() != msg {
        ui.audio_msg.set(msg);
    }
    if ui.doc_tick.get_untracked() != rt.edit_gen {
        ui.doc_tick.set(rt.edit_gen);
    }
}

fn lane_clamped(view: &View, y: f64) -> usize {
    if view.lanes == 0 || !view.lane_h.is_finite() || view.lane_h <= 0.0 {
        return 0;
    }
    let row = ((y - view.top) / view.lane_h).floor() as isize;
    let clamped_row = row.clamp(0, (view.lanes - 1) as isize) as usize;
    view.lanes - 1 - clamped_row
}

fn marquee_pitch_range(view: &View, lane_pitches: &[u8], y0: f64, y1: f64) -> Option<(u8, u8)> {
    if lane_pitches.is_empty() || !view.lane_h.is_finite() || view.lane_h <= 0.0 {
        return None;
    }
    let (ylo, yhi) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
    let mut min_p = u8::MAX;
    let mut max_p = 0u8;
    let mut any = false;
    for (lane, &pitch) in lane_pitches.iter().enumerate() {
        let top = view.lane_y(lane);
        let bot = top + view.lane_h;
        if bot >= ylo && top <= yhi {
            min_p = min_p.min(pitch);
            max_p = max_p.max(pitch);
            any = true;
        }
    }
    any.then_some((min_p, max_p))
}

fn canvas_coords(canvas: &HtmlCanvasElement, client_x: f64, client_y: f64) -> (f64, f64) {
    let rect = canvas.get_bounding_client_rect();
    (client_x - rect.left(), client_y - rect.top())
}

pub(super) fn blur_active() {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.active_element())
        .and_then(|e| e.dyn_into::<HtmlElement>().ok())
    {
        let _ = el.blur();
    }
}

pub(super) fn start_waveform_load(shared: &SharedRt) {
    let fetch_job = {
        let mut rt = shared.borrow_mut();
        let next_key = resolve_track(rt.track_choice, &rt.doc.song.audio)
            .and_then(|k| rt.audio_cache_key_for(k).map(|v| (k, v)));
        if next_key == rt.waveform_key {
            return;
        }
        rt.waveform_key = next_key.clone();
        rt.waveform_gen = rt.waveform_gen.wrapping_add(1);
        match next_key {
            None => {
                rt.waveform = None;
                None
            }
            Some(key) => {
                if let Some((_, cached)) = rt.waveform_cache.iter().find(|(k, _)| *k == key) {
                    rt.waveform = Some(cached.clone());
                    None
                } else {
                    rt.waveform = None;
                    let url = rt.audio_url_for(key.0, &key.1);
                    Some((key, url, rt.waveform_gen, Rc::clone(&rt.alive)))
                }
            }
        }
    };

    let Some((key, url, gen_id, alive)) = fetch_job else {
        schedule_draw(shared);
        return;
    };

    let sh = Rc::clone(shared);
    spawn_local(async move {
        let decoded = fetch_and_decode_peaks(&url).await;
        if !alive.get() {
            return;
        }
        match decoded {
            Ok((buckets, sec_per_bucket)) => {
                let mut changed = false;
                {
                    let mut rt = sh.borrow_mut();
                    rt.waveform_cache.retain(|(k, _)| k.0 != key.0);
                    rt.waveform_cache
                        .push((key, (buckets.clone(), sec_per_bucket)));
                    if rt.waveform_gen == gen_id {
                        rt.waveform = Some((buckets, sec_per_bucket));
                        changed = true;
                    }
                }
                if changed {
                    schedule_draw(&sh);
                }
            }
            Err(msg) => {
                leptos::logging::warn!("gelombang audio dilewati ({url}): {msg}");
            }
        }
    });
}

fn start_playback(shared: &SharedRt, ui: EditorUi) {
    let msg = {
        let mut rt = shared.borrow_mut();
        if !rt.alive.get() {
            return;
        }
        // Tidak ada not dan tidak ada iringan aktif: jangan mulai pemutaran.
        if rt.doc.song.notes.is_empty()
            && resolve_track(rt.track_choice, &rt.doc.song.audio).is_none()
        {
            return;
        }
        rt.sync_backing_for_choice();
        let end = rt.playback.song_end_beat(&rt.doc.song);
        let ph = start_beat_for_play(rt.playhead, end);
        if (ph - rt.playhead).abs() > 1e-6 {
            rt.playhead = ph;
            if let Some(next_b0) = follow_playhead_beat0(ph, &rt.view, rt.css_w) {
                rt.view.beat0 = next_b0;
            }
            sync_ui(&rt, ui);
        }
        rt.playback.start(ph);
        rt.playback.audio_msg()
    };
    ui.playing.set(true);
    ui.audio_msg.set(msg);

    let sh_raf = Rc::clone(shared);
    let cb = Closure::new(move |now_ms: f64| {
        let frame_out = {
            let mut rt_guard = sh_raf.borrow_mut();
            let rt = &mut *rt_guard;
            if !rt.alive.get() || !rt.playback.is_playing() {
                None
            } else {
                let cur_playhead = rt.playhead;
                let cur_lang = rt.lang.get_untracked();
                let step = rt
                    .playback
                    .step(now_ms, &rt.doc.song, cur_playhead, cur_lang);
                rt.playhead = step.playhead;

                let next_scroll =
                    follow_playhead_beat0(rt.playhead, &rt.view, rt.css_w).map(|next_b0| {
                        rt.view.beat0 = next_b0;
                        (next_b0, rt.song_end_beat())
                    });
                let stopped_ended = step.ended;
                if stopped_ended {
                    rt.playback.stop();
                }
                if let (Some(win), Some(id)) = (web_sys::window(), rt.raf_id.take()) {
                    let _ = win.cancel_animation_frame(id);
                }
                rt.raf_pending = false;
                rt.render();
                if !stopped_ended {
                    rt.playback.request_next_raf();
                }
                Some((
                    step.playhead,
                    next_scroll,
                    step.audio_msg,
                    step.debug_text,
                    stopped_ended,
                ))
            }
        };
        let Some((ph, next_scroll, audio_msg, next_debug, stopped_ended)) = frame_out else {
            return;
        };
        if (ui.playhead.get_untracked() - ph).abs() > 0.005 {
            ui.playhead.set(ph);
        }
        if let Some((b0, max_b)) = next_scroll {
            if (ui.scroll_beat.get_untracked() - b0).abs() > 0.05 {
                ui.scroll_beat.set(b0);
            }
            if (ui.scroll_max.get_untracked() - max_b).abs() > 0.5 {
                ui.scroll_max.set(max_b);
            }
        }
        if ui.audio_msg.get_untracked() != audio_msg {
            ui.audio_msg.set(audio_msg);
        }
        if let Some(dbg) = next_debug {
            ui.debug_text.set(dbg);
        }
        if stopped_ended {
            ui.playing.set(false);
        }
    });

    shared.borrow_mut().playback.schedule_raf(cb);
}

fn stop_playback(shared: &SharedRt, ui: EditorUi) {
    let msg = {
        let mut rt = shared.borrow_mut();
        rt.playback.stop();
        rt.playback.audio_msg()
    };
    ui.playing.set(false);
    ui.audio_msg.set(msg);
    schedule_draw(shared);
}

fn toggle_playback(shared: &SharedRt, ui: EditorUi) {
    let is_playing = shared.borrow().playback.is_playing();
    if is_playing {
        stop_playback(shared, ui);
    } else {
        start_playback(shared, ui);
    }
}

pub(super) fn seek_playhead(shared: &SharedRt, ui: EditorUi, beat: f64) {
    {
        let mut rt = shared.borrow_mut();
        let clamped = beat.max(0.0);
        rt.playhead = clamped;
        rt.playback.on_seek(clamped);
        if let Some(next_b0) = follow_playhead_beat0(clamped, &rt.view, rt.css_w) {
            rt.view.beat0 = next_b0;
        }
        sync_ui(&rt, ui);
    }
    schedule_draw(shared);
}

fn select_track(shared: &SharedRt, ui: EditorUi, choice: TrackChoice) {
    {
        let mut rt = shared.borrow_mut();
        rt.track_choice = choice;
        let was_playing = rt.playback.is_playing();
        rt.sync_backing_for_choice();
        if was_playing {
            let ph = rt.playhead;
            rt.playback.ensure_audio();
            rt.playback.on_seek(ph);
        }
        sync_ui(&rt, ui);
    }
    start_waveform_load(shared);
    schedule_draw(shared);
}

pub(super) fn on_audio_replaced(
    shared: &SharedRt,
    ui: EditorUi,
    kind: AudioKind,
    saved: Song,
) -> bool {
    let needs_shift = {
        let mut rt = shared.borrow_mut();
        let had_any_audio = !rt.doc.song.audio.is_empty();
        if rt.playback.is_playing() && rt.playback.backing_kind() == Some(kind) {
            rt.playback.stop();
        }
        let merged = merge_server_audio(
            &saved.audio,
            &rt.doc.song.audio,
            &rt.saved_audio_semitones,
            Some(kind),
        );
        rt.doc.set_server_files(saved.rev, &saved.audio);
        rt.doc.song.audio = merged.tracks;
        rt.saved_audio_semitones = saved.audio.iter().map(|t| (t.kind, t.semitones)).collect();
        rt.waveform_cache.retain(|(k, _)| k.0 != kind);
        if rt.waveform_key.as_ref().is_some_and(|(k, _)| *k == kind) {
            rt.waveform_key = None;
        }
        if !had_any_audio && rt.track_choice == TrackChoice::Off {
            rt.track_choice = default_track_choice(&rt.doc.song.audio);
        }
        rt.sync_backing_for_choice();
        sync_ui(&rt, ui);
        merged.new_track_needs_shift
    };
    start_waveform_load(shared);
    schedule_draw(shared);
    needs_shift
}

fn on_audio_deleted(shared: &SharedRt, ui: EditorUi, kind: AudioKind, saved: Song) {
    {
        let mut rt = shared.borrow_mut();
        if rt.playback.is_playing() && rt.playback.backing_kind() == Some(kind) {
            rt.playback.stop();
        }
        let merged = merge_server_audio(
            &saved.audio,
            &rt.doc.song.audio,
            &rt.saved_audio_semitones,
            None,
        );
        rt.doc.set_server_files(saved.rev, &saved.audio);
        rt.doc.song.audio = merged.tracks;
        rt.saved_audio_semitones = saved.audio.iter().map(|t| (t.kind, t.semitones)).collect();
        rt.waveform_cache.retain(|(k, _)| k.0 != kind);
        if rt.waveform_key.as_ref().is_some_and(|(k, _)| *k == kind) {
            rt.waveform_key = None;
        }
        if rt.track_choice.kind() == Some(kind) {
            rt.track_choice = default_track_choice(&rt.doc.song.audio);
        }
        rt.sync_backing_for_choice();
        sync_ui(&rt, ui);
    }
    start_waveform_load(shared);
    schedule_draw(shared);
}

/// Penjaga RAII untuk memastikan `AudioContext::close()` dipanggil di setiap jalur keluar.
struct CloseAudioCtx(AudioContext);

impl Drop for CloseAudioCtx {
    fn drop(&mut self) {
        let _ = self.0.close();
    }
}

fn current_relative_url() -> String {
    let Some(loc) = web_sys::window().map(|w| w.location()) else {
        return String::new();
    };
    let path = loc.pathname().unwrap_or_default();
    let search = loc.search().unwrap_or_default();
    let hash = loc.hash().unwrap_or_default();
    format!("{path}{search}{hash}")
}

fn push_dirty_sentinel() -> bool {
    let Some(win) = web_sys::window() else {
        return false;
    };
    let Ok(history) = win.history() else {
        return false;
    };
    let state = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&state, &DIRTY_SENTINEL_KEY.into(), &JsValue::TRUE);
    let url = current_relative_url();
    history.push_state_with_url(&state, "", Some(&url)).is_ok()
}

fn cancel_active_drag(shared: &SharedRt, canvas_ref: &NodeRef<html::Canvas>, ui: EditorUi) {
    let canvas = canvas_ref.get();
    {
        let mut rt = shared.borrow_mut();
        let Some(drag) = rt.drag.take() else {
            return;
        };
        if let Some(c) = canvas.as_ref() {
            let _ = c.release_pointer_capture(drag.pointer_id());
        }
        if let DragState::Marquee { initial_sel, .. } = drag {
            rt.doc.sel = initial_sel;
        }
        rt.set_cursor("default");
        sync_ui(&rt, ui);
    }
    schedule_draw(shared);
}

async fn fetch_and_decode_peaks(url: &str) -> Result<(Vec<(f32, f32)>, f64), String> {
    let resp = Request::get(url)
        .send()
        .await
        .map_err(|e| format!("gagal unduh audio: {e}"))?;
    if !resp.ok() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let bytes = resp
        .binary()
        .await
        .map_err(|e| format!("gagal baca biner: {e}"))?;
    if bytes.is_empty() {
        return Err("audio kosong".into());
    }

    let arr = js_sys::Uint8Array::from(bytes.as_slice());
    let ctx = CloseAudioCtx(AudioContext::new().map_err(|e| format!("AudioContext gagal: {e:?}"))?);
    let promise = ctx
        .0
        .decode_audio_data(&arr.buffer())
        .map_err(|e| format!("decode_audio_data gagal: {e:?}"))?;
    let val = JsFuture::from(promise).await;
    drop(ctx);

    let buf: AudioBuffer = val
        .map_err(|e| format!("dekode audio gagal: {e:?}"))?
        .dyn_into()
        .map_err(|_| "hasil dekode bukan AudioBuffer".to_string())?;
    let dur = buf.duration();
    if !dur.is_finite() || dur <= 0.0 {
        return Err("durasi audio tidak valid".into());
    }
    let samples = buf
        .get_channel_data(0)
        .map_err(|e| format!("gagal baca kanal 0: {e:?}"))?;
    let buckets = ((dur * WAVEFORM_BUCKETS_PER_SEC).ceil() as usize).clamp(1, MAX_WAVEFORM_BUCKETS);
    let sec_per_bucket = dur / buckets as f64;
    Ok((peaks(&samples, buckets), sec_per_bucket))
}

async fn save_song_now(
    shared: SharedRt,
    ui: EditorUi,
    saving: RwSignal<bool>,
    banner: RwSignal<Option<EditorBanner>>,
) -> bool {
    if saving.get_untracked() {
        return false;
    }
    let (song_snapshot, sent_gen, prev_semitones) = {
        let rt = shared.borrow();
        (
            rt.doc.song.clone(),
            rt.edit_gen,
            rt.saved_audio_semitones.clone(),
        )
    };
    if song_snapshot.title.trim().is_empty() {
        banner.set(Some(EditorBanner::TitleRequired));
        return false;
    }
    saving.set(true);
    banner.set(None);

    match api::put_song(&song_snapshot).await {
        Ok(saved) => {
            let new_semitones: Vec<(AudioKind, i8)> =
                saved.audio.iter().map(|t| (t.kind, t.semitones)).collect();
            let pitch_changed = new_semitones != prev_semitones;
            {
                let mut rt = shared.borrow_mut();
                rt.saved_audio_semitones = new_semitones;
                if pitch_changed {
                    if rt.playback.is_playing() {
                        rt.playback.stop();
                    }
                    rt.waveform_cache.clear();
                    rt.waveform_key = None;
                    if rt.edit_gen == sent_gen {
                        rt.doc = Doc::new(saved.clone());
                    } else {
                        let mut cur = rt.doc.song.clone();
                        cur.rev = saved.rev;
                        cur.audio =
                            merge_saved_audio(&saved.audio, &song_snapshot.audio, &cur.audio);
                        let mut next_doc = Doc::new(saved.clone());
                        next_doc.set_meta(|s| *s = cur);
                        rt.doc = next_doc;
                    }
                    rt.sync_backing_for_choice();
                } else {
                    let merged_audio =
                        merge_saved_audio(&saved.audio, &song_snapshot.audio, &rt.doc.song.audio);
                    rt.doc.set_server_files(saved.rev, &saved.audio);
                    rt.doc.song.audio = merged_audio;
                    if rt.edit_gen == sent_gen {
                        rt.doc.mark_saved();
                    }
                }
                sync_ui(&rt, ui);
            }
            saving.set(false);
            if pitch_changed {
                banner.set(Some(EditorBanner::SavedPitchCleared));
                start_waveform_load(&shared);
            } else {
                banner.set(Some(EditorBanner::Saved));
            }
            schedule_draw(&shared);
            true
        }
        Err(e) if e.is_status(409) || e.is_code("conflict") => {
            saving.set(false);
            banner.set(Some(EditorBanner::Conflict));
            false
        }
        Err(e) if is_pitch_shift_error(&e) => {
            saving.set(false);
            banner.set(Some(EditorBanner::PitchFailed(e)));
            false
        }
        Err(e) => {
            saving.set(false);
            banner.set(Some(EditorBanner::Api(e)));
            false
        }
    }
}

/// Badan halaman `/studio/:id` (desktop). Dipanggil dari `StudioEditor` di `studio/mod.rs`.
#[component]
pub fn StudioEditorBody() -> impl IntoView {
    let lang = use_lang();
    let params = use_params_map();
    let query = use_query_map();
    let navigate = use_navigate();

    // Cegah file drop nyasar di halaman editor agar browser tidak berpindah halaman.
    let _drop_guard = StoredValue::new_local(prevent_window_file_drop());

    let attempt = RwSignal::new(0u32);
    let song = LocalResource::new(move || {
        attempt.get();
        let id = params.get().get("id").unwrap_or_default();
        async move { api::get_song(&id).await }
    });
    let empty_tab_initial = move || query.get().get("kosong").as_deref() == Some("1");

    view! {
        <Suspense fallback=move || view! {
            <div class="st-editor">
                <header class="bar st-bar st-ed-bar">
                    <h1>"KaliTune Studio"</h1>
                </header>
                <main class="wrap state">{move || lang.get().t(Str::LoadingSong)}</main>
            </div>
        }>
            {move || {
                song.get().map(|res| match res {
                    Ok(s) => view! {
                        <EditorWorkspace song=s empty_tab_initial=empty_tab_initial()/>
                    }.into_any(),
                    Err(e) => {
                        let nav = navigate.clone();
                        view! {
                            <div class="st-editor">
                                <header class="bar st-bar st-ed-bar">
                                    <button
                                        type="button"
                                        class="btn small"
                                        on:click=move |_| nav("/studio", Default::default())
                                    >{move || lang.get().t(Str::BackArrow)}</button>
                                    <h1>"KaliTune Studio"</h1>
                                </header>
                                <main class="st-wrap">
                                    <section class="st-card state">
                                        <p class="st-error">{move || studio_error_message(lang.get(), &e)}</p>
                                        <button
                                            type="button"
                                            class="btn small"
                                            on:click=move |_| attempt.update(|n| *n += 1)
                                        >{move || lang.get().t(Str::TryAgain)}</button>
                                    </section>
                                </main>
                            </div>
                        }.into_any()
                    }
                })
            }}
        </Suspense>
    }
}

#[component]
fn EditorWorkspace(song: Song, empty_tab_initial: bool) -> impl IntoView {
    let lang = use_lang();
    let navigate = use_navigate();
    let song_id = song.id.clone();

    let debug = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .is_some_and(|q| avsync::has_debug_flag(&q));

    let initial_choice = default_track_choice(&song.audio);

    let ui = EditorUi {
        title: RwSignal::new(song.title.clone()),
        artist: RwSignal::new(song.artist.clone()),
        dirty: RwSignal::new(false),
        can_undo: RwSignal::new(false),
        can_redo: RwSignal::new(false),
        note_count: RwSignal::new(song.notes.len()),
        sel_count: RwSignal::new(0),
        playhead: RwSignal::new(0.0),
        bpm: RwSignal::new(song.bpm),
        offset_sec: RwSignal::new(song.offset_sec),
        keys: RwSignal::new(song.keys),
        scroll_beat: RwSignal::new(0.0),
        scroll_max: RwSignal::new(32.0),
        zoom_pct: RwSignal::new(100),
        playing: RwSignal::new(false),
        track_choice: RwSignal::new(initial_choice),
        audio_tracks: RwSignal::new(song.audio.clone()),
        sections: RwSignal::new(song.sections.clone()),
        audio_msg: RwSignal::new(None),
        debug_text: RwSignal::new(String::new()),
        doc_tick: RwSignal::new(0),
        undo_tick: RwSignal::new(0),
    };

    let grid_val = RwSignal::new("0.25".to_string());
    let tools_open = RwSignal::new(true);
    let saving = RwSignal::new(false);
    let reloading = RwSignal::new(false);
    let sending_phone = RwSignal::new(false);
    let audio_busy = RwSignal::new(false);
    let banner = RwSignal::new(Option::<EditorBanner>::None);
    let show_empty_notice = RwSignal::new(empty_tab_initial);
    let confirm_leave = RwSignal::new(false);
    let confirm_delete_audio = RwSignal::new(Option::<AudioKind>::None);
    let sentinel_pushed = RwSignal::new(false);
    let leaving_confirmed = RwSignal::new(false);
    let leave_via_back = RwSignal::new(false);

    let shared: SharedRt = Rc::new(RefCell::new(EditorRt::new(song, debug, lang)));
    {
        let rt = shared.borrow();
        sync_ui(&rt, ui);
    }
    let shared_sv = StoredValue::new_local(Rc::clone(&shared));
    let _cleanup = StoredValue::new_local(EditorCleanup(Rc::clone(&shared)));

    // Gambar ulang kanvas di frame berikutnya saat bahasa berganti.
    {
        let sh = Rc::clone(&shared);
        Effect::new(move |_| {
            lang.get();
            schedule_draw(&sh);
        });
    }

    // Muat gelombang audio di latar belakang (non-blocking)
    start_waveform_load(&shared);

    let canvas_ref = NodeRef::<html::Canvas>::new();
    let stage_ref = NodeRef::<html::Div>::new();
    let wheel_guard: StoredValue<Option<NonPassiveListener>, LocalStorage> =
        StoredValue::new_local(None);

    // Pasang kanvas, ResizeObserver, dan listener roda non-passive saat mount.
    {
        let sh = Rc::clone(&shared);
        Effect::new(move |_| {
            let Some(canvas) = canvas_ref.get() else {
                return;
            };
            let Some(stage) = stage_ref.get() else {
                return;
            };
            let ctx = canvas
                .get_context("2d")
                .ok()
                .flatten()
                .and_then(|c| c.dyn_into::<CanvasRenderingContext2d>().ok());
            {
                let mut rt = sh.borrow_mut();
                if rt.canvas.is_some() {
                    return;
                }
                rt.canvas = Some(canvas.clone());
                rt.ctx = ctx;
                rt.resize_canvas();
                sync_ui(&rt, ui);
            }
            schedule_draw(&sh);

            // ResizeObserver pada pembungkus kanvas
            let sh_obs = Rc::clone(&sh);
            let cb = Closure::<dyn FnMut()>::new(move || {
                {
                    let mut rt = sh_obs.borrow_mut();
                    rt.resize_canvas();
                }
                schedule_draw(&sh_obs);
            });
            if let Ok(obs) = ResizeObserver::new(cb.as_ref().unchecked_ref()) {
                let stage_el: &Element = stage.as_ref();
                obs.observe(stage_el);
                sh.borrow_mut().observer = Some((obs, cb));
            }

            // Roda: gulir horizontal; Ctrl+roda: zoom di kursor (non-passive agar prevent_default bekerja)
            let sh_wheel = Rc::clone(&sh);
            let canvas_for_wheel = canvas.clone();
            let target: EventTarget = canvas.into();
            let wl = NonPassiveListener::add(target, "wheel", move |ev: Event| {
                let Ok(wev) = ev.dyn_into::<WheelEvent>() else {
                    return;
                };
                wev.prevent_default();
                let (x, _) = canvas_coords(
                    &canvas_for_wheel,
                    f64::from(wev.client_x()),
                    f64::from(wev.client_y()),
                );
                {
                    let mut rt = sh_wheel.borrow_mut();
                    if wev.ctrl_key() || wev.meta_key() {
                        let factor = (-wev.delta_y() * 0.0025).exp().clamp(0.5, 2.0);
                        let anchor_x = x.max(rt.view.left);
                        rt.view.zoom_at(anchor_x, factor);
                        if rt.view.beat0 < 0.0 {
                            rt.view.beat0 = 0.0;
                        }
                    } else {
                        let dx = wev.delta_x();
                        let dy = wev.delta_y();
                        let delta_px = if dx.abs() > dy.abs() { dx } else { dy + dx };
                        if rt.view.px_per_beat > 0.0 {
                            rt.view.beat0 =
                                (rt.view.beat0 + delta_px / rt.view.px_per_beat).max(0.0);
                        }
                    }
                    sync_ui(&rt, ui);
                }
                schedule_draw(&sh_wheel);
            });
            wheel_guard.set_value(Some(wl));
        });
    }

    // Dorong satu entri sentinel ke history saat dokumen pertama kali menjadi dirty
    // agar tombol Back browser bisa dicegat sebelum meninggalkan editor.
    Effect::new(move |_| {
        if ui.dirty.get()
            && !sentinel_pushed.get_untracked()
            && !leaving_confirmed.get_untracked()
            && push_dirty_sentinel()
        {
            sentinel_pushed.set(true);
        }
    });

    // `beforeunload` aktif hanya saat ada perubahan belum disimpan.
    if let Some(win) = web_sys::window() {
        let target: EventTarget = win.clone().into();
        let before_unload = WindowListener::add(target, "beforeunload", move |ev: Event| {
            if ui.dirty.get_untracked() {
                ev.prevent_default();
                if let Ok(bue) = ev.dyn_into::<BeforeUnloadEvent>() {
                    bue.set_return_value(lang.get_untracked().t(Str::UnsavedChangesTitle));
                }
            }
        });
        let _keep_bu = StoredValue::new_local(before_unload);

        // Cegat tombol Back browser (`popstate`) saat ada perubahan belum disimpan.
        let pop_target: EventTarget = win.into();
        let pop_listener = WindowListener::add(pop_target, "popstate", move |_ev: Event| {
            if leaving_confirmed.get_untracked() {
                return;
            }
            if ui.dirty.get_untracked() {
                // Sentinel baru saja di-pop (URL tetap sama); dorong lagi agar tetap tertahan di editor.
                let pushed = push_dirty_sentinel();
                sentinel_pushed.set(pushed);
                leave_via_back.set(true);
                confirm_leave.set(true);
            } else if sentinel_pushed.get_untracked() {
                // Dokumen sudah bersih (mis. sesudah Simpan/Muat ulang); lewati sentinel agar Back langsung keluar.
                sentinel_pushed.set(false);
                if let Some(hist) = web_sys::window().and_then(|w| w.history().ok()) {
                    let _ = hist.back();
                }
            }
        });
        let _keep_pop = StoredValue::new_local(pop_listener);
    }

    // Listener keyboard global:
    // - Tidak aktif saat modal terbuka.
    // - Saat seretan/kotak seleksi aktif: Escape membatalkan seretan, tombol edit lain diabaikan.
    // - Ctrl+S selalu diproses (termasuk di dalam input judul/artis) agar dialog "Save page" browser dicegah.
    // - Pintasan lain diabaikan saat fokus berada di input/textarea/select.
    if let Some(win) = web_sys::window() {
        let sh_key = Rc::clone(&shared);
        let target: EventTarget = win.into();
        let key_listener = WindowListener::add(target, "keydown", move |ev: Event| {
            let Ok(kev) = ev.dyn_into::<KeyboardEvent>() else {
                return;
            };
            if confirm_leave.get_untracked() || confirm_delete_audio.get_untracked().is_some() {
                return;
            }
            if sh_key.borrow().drag.is_some() {
                if kev.key() == "Escape" {
                    kev.prevent_default();
                    cancel_active_drag(&sh_key, &canvas_ref, ui);
                }
                return;
            }
            if kev.alt_key() {
                return;
            }
            let Some(action) = editor_key(
                &kev.key(),
                kev.ctrl_key() || kev.meta_key(),
                kev.shift_key(),
            ) else {
                return;
            };
            if action == EdKey::Save {
                kev.prevent_default();
                if ui.dirty.get_untracked() && !saving.get_untracked() {
                    let sh = Rc::clone(&sh_key);
                    spawn_local(async move {
                        let _ = save_song_now(sh, ui, saving, banner).await;
                    });
                }
                return;
            }
            if let Some(el) = kev.target().and_then(|t| t.dyn_into::<Element>().ok())
                && ignores_editor_key_target(&el.tag_name())
            {
                return;
            }
            kev.prevent_default();

            match action {
                EdKey::Save => {}
                EdKey::PlayPause => {
                    toggle_playback(&sh_key, ui);
                }
                EdKey::Undo => {
                    let changed = {
                        let mut rt = sh_key.borrow_mut();
                        let ok = rt.doc.undo();
                        if ok {
                            rt.edit_gen = rt.edit_gen.wrapping_add(1);
                            rt.playback.on_tempo_or_offset_change();
                            sync_ui(&rt, ui);
                        }
                        ok
                    };
                    if changed {
                        ui.undo_tick.update(|n| *n = n.wrapping_add(1));
                        schedule_draw(&sh_key);
                    }
                }
                EdKey::Redo => {
                    let changed = {
                        let mut rt = sh_key.borrow_mut();
                        let ok = rt.doc.redo();
                        if ok {
                            rt.edit_gen = rt.edit_gen.wrapping_add(1);
                            rt.playback.on_tempo_or_offset_change();
                            sync_ui(&rt, ui);
                        }
                        ok
                    };
                    if changed {
                        ui.undo_tick.update(|n| *n = n.wrapping_add(1));
                        schedule_draw(&sh_key);
                    }
                }
                EdKey::Delete => {
                    {
                        let mut rt = sh_key.borrow_mut();
                        rt.doc.delete_sel();
                        rt.edit_gen = rt.edit_gen.wrapping_add(1);
                        sync_ui(&rt, ui);
                    }
                    schedule_draw(&sh_key);
                }
                EdKey::SelectAll => {
                    {
                        let mut rt = sh_key.borrow_mut();
                        rt.doc.select_all();
                        sync_ui(&rt, ui);
                    }
                    schedule_draw(&sh_key);
                }
                EdKey::OctaveUp | EdKey::OctaveDown => {
                    let dir = if action == EdKey::OctaveUp { 1 } else { -1 };
                    let rejected = {
                        let mut rt = sh_key.borrow_mut();
                        let rej = rt.doc.octave_sel(dir);
                        rt.edit_gen = rt.edit_gen.wrapping_add(1);
                        sync_ui(&rt, ui);
                        rej
                    };
                    if rejected > 0 {
                        banner.set(Some(EditorBanner::OctaveRejected {
                            count: rejected,
                            up: dir > 0,
                        }));
                    }
                    schedule_draw(&sh_key);
                }
                EdKey::Up => {
                    {
                        let mut rt = sh_key.borrow_mut();
                        rt.doc.move_sel(0.0, 1);
                        rt.edit_gen = rt.edit_gen.wrapping_add(1);
                        sync_ui(&rt, ui);
                    }
                    schedule_draw(&sh_key);
                }
                EdKey::Down => {
                    {
                        let mut rt = sh_key.borrow_mut();
                        rt.doc.move_sel(0.0, -1);
                        rt.edit_gen = rt.edit_gen.wrapping_add(1);
                        sync_ui(&rt, ui);
                    }
                    schedule_draw(&sh_key);
                }
                EdKey::Left => {
                    {
                        let mut rt = sh_key.borrow_mut();
                        let g = rt.grid;
                        rt.doc.move_sel(-g, 0);
                        rt.edit_gen = rt.edit_gen.wrapping_add(1);
                        sync_ui(&rt, ui);
                    }
                    schedule_draw(&sh_key);
                }
                EdKey::Right => {
                    {
                        let mut rt = sh_key.borrow_mut();
                        let g = rt.grid;
                        rt.doc.move_sel(g, 0);
                        rt.edit_gen = rt.edit_gen.wrapping_add(1);
                        sync_ui(&rt, ui);
                    }
                    schedule_draw(&sh_key);
                }
            }
        });
        let _keep_keys = StoredValue::new_local(key_listener);
    }

    // Event pointer kanvas: klik ruang kosong (tambah not), klik not (pilih), seret pindah/resize/kotak seleksi, klik penggaris.
    let on_pointer_down = {
        let sh = Rc::clone(&shared);
        move |ev: PointerEvent| {
            if ev.button() != 0 {
                return;
            }
            blur_active();
            let Some(canvas) = canvas_ref.get() else {
                return;
            };
            let (x, y) = canvas_coords(&canvas, f64::from(ev.client_x()), f64::from(ev.client_y()));
            let shift = ev.shift_key();
            let pid = ev.pointer_id();
            let mut need_capture = false;
            let mut need_draw = false;

            {
                let mut rt = sh.borrow_mut();
                if x < rt.view.left {
                    return;
                }
                if y < rt.view.top {
                    rt.playhead = rt.view.beat_at(x).max(0.0);
                    let ph = rt.playhead;
                    rt.playback.on_seek(ph);
                    rt.drag = Some(DragState::Ruler { pointer_id: pid });
                    rt.set_cursor("ew-resize");
                    need_capture = true;
                    need_draw = true;
                    sync_ui(&rt, ui);
                } else {
                    let hit = hit_note(&rt.doc.song.notes, &rt.lane_pitches, &rt.view, x, y);
                    match hit {
                        Some((idx, Hit::RightEdge)) => {
                            if !rt.doc.sel.contains(&idx) {
                                rt.doc.select(idx, shift);
                            }
                            if let Some(n) = rt.doc.song.notes.get(idx) {
                                let orig_end = n.beat + n.dur.max(0.0);
                                let start_beat = rt.view.beat_at(x);
                                rt.drag = Some(DragState::Resize {
                                    pointer_id: pid,
                                    start_x: x,
                                    start_beat,
                                    orig_note_end: orig_end,
                                    d_dur: 0.0,
                                });
                                rt.set_cursor("ew-resize");
                                need_capture = true;
                            }
                            need_draw = true;
                            sync_ui(&rt, ui);
                        }
                        Some((idx, Hit::Body)) => {
                            let orig_note_beat = rt.doc.song.notes.get(idx).map_or(0.0, |n| n.beat);
                            let note_pitch = rt.doc.song.notes.get(idx).map_or(0, |n| n.pitch);
                            let start_lane = rt
                                .lane_pitches
                                .iter()
                                .position(|&p| p == note_pitch)
                                .unwrap_or_else(|| lane_clamped(&rt.view, y));
                            let start_beat = rt.view.beat_at(x);

                            if shift {
                                rt.doc.select(idx, true);
                                if rt.doc.sel.contains(&idx) {
                                    rt.drag = Some(DragState::Move {
                                        pointer_id: pid,
                                        start_x: x,
                                        start_y: y,
                                        start_beat,
                                        start_lane,
                                        orig_note_beat,
                                        d_beat: 0.0,
                                        d_lane: 0,
                                        moved: false,
                                        clicked_already_selected: None,
                                    });
                                    rt.set_cursor("grabbing");
                                    need_capture = true;
                                }
                            } else {
                                let already = rt.doc.sel.contains(&idx);
                                if !already {
                                    rt.doc.select(idx, false);
                                }
                                let narrow = if already && rt.doc.sel.len() > 1 {
                                    Some(idx)
                                } else {
                                    None
                                };
                                rt.drag = Some(DragState::Move {
                                    pointer_id: pid,
                                    start_x: x,
                                    start_y: y,
                                    start_beat,
                                    start_lane,
                                    orig_note_beat,
                                    d_beat: 0.0,
                                    d_lane: 0,
                                    moved: false,
                                    clicked_already_selected: narrow,
                                });
                                rt.set_cursor("grabbing");
                                need_capture = true;
                            }
                            need_draw = true;
                            sync_ui(&rt, ui);
                        }
                        None => {
                            if shift {
                                let initial_sel = rt.doc.sel.clone();
                                rt.drag = Some(DragState::Marquee {
                                    pointer_id: pid,
                                    start_x: x,
                                    start_y: y,
                                    cur_x: x,
                                    cur_y: y,
                                    initial_sel,
                                });
                                rt.set_cursor("crosshair");
                                need_capture = true;
                                need_draw = true;
                            } else if let Some(lane) = rt.view.lane_at(y)
                                && let Some(&pitch) = rt.lane_pitches.get(lane)
                            {
                                let beat = snap(rt.view.beat_at(x), rt.grid).max(0.0);
                                let dur = rt.grid;
                                rt.doc.add_note(beat, pitch, dur);
                                rt.edit_gen = rt.edit_gen.wrapping_add(1);
                                need_draw = true;
                                sync_ui(&rt, ui);
                            } else if !rt.doc.sel.is_empty() {
                                rt.doc.clear_sel();
                                need_draw = true;
                                sync_ui(&rt, ui);
                            }
                        }
                    }
                }
            }

            if need_capture {
                let _ = canvas.set_pointer_capture(pid);
            }
            if need_draw {
                schedule_draw(&sh);
            }
        }
    };

    let on_pointer_move = {
        let sh = Rc::clone(&shared);
        move |ev: PointerEvent| {
            let Some(canvas) = canvas_ref.get() else {
                return;
            };
            let (x, y) = canvas_coords(&canvas, f64::from(ev.client_x()), f64::from(ev.client_y()));
            let mut need_draw = false;

            {
                let mut rt = sh.borrow_mut();
                if rt.drag.is_none() {
                    let cur = rt.hover_cursor(x, y);
                    rt.set_cursor(cur);
                    return;
                }

                let view = rt.view;
                let grid = rt.grid;
                match rt.drag.as_mut() {
                    Some(DragState::Ruler { .. }) => {
                        let next = view.beat_at(x).max(0.0);
                        if (next - rt.playhead).abs() > 1e-6 {
                            rt.playhead = next;
                            rt.playback.on_seek(next);
                            sync_ui(&rt, ui);
                            need_draw = true;
                        }
                    }
                    Some(DragState::Move {
                        start_x,
                        start_y,
                        start_beat,
                        start_lane,
                        orig_note_beat,
                        d_beat,
                        d_lane,
                        moved,
                        ..
                    }) => {
                        if !*moved && (x - *start_x).hypot(y - *start_y) >= 3.0 {
                            *moved = true;
                        }
                        if *moved {
                            let raw_d_beat = view.beat_at(x) - *start_beat;
                            let mut next_db =
                                snap(*orig_note_beat + raw_d_beat, grid) - *orig_note_beat;
                            if next_db.abs() < 1e-9 {
                                next_db = 0.0;
                            }
                            let cur_lane = lane_clamped(&view, y);
                            let next_dl = cur_lane as i32 - *start_lane as i32;
                            if (next_db - *d_beat).abs() > 1e-9 || next_dl != *d_lane {
                                *d_beat = next_db;
                                *d_lane = next_dl;
                                need_draw = true;
                            }
                        }
                    }
                    Some(DragState::Resize {
                        start_x,
                        start_beat,
                        orig_note_end,
                        d_dur,
                        ..
                    }) => {
                        if (x - *start_x).abs() >= 2.0 {
                            let raw_d_beat = view.beat_at(x) - *start_beat;
                            let mut next_dd =
                                snap(*orig_note_end + raw_d_beat, grid) - *orig_note_end;
                            if next_dd.abs() < 1e-9 {
                                next_dd = 0.0;
                            }
                            if (next_dd - *d_dur).abs() > 1e-9 {
                                *d_dur = next_dd;
                                need_draw = true;
                            }
                        }
                    }
                    Some(DragState::Marquee {
                        start_x,
                        start_y,
                        cur_x,
                        cur_y,
                        initial_sel,
                        ..
                    }) => {
                        *cur_x = x;
                        *cur_y = y;
                        let sx = *start_x;
                        let sy = *start_y;
                        let init = initial_sel.clone();
                        let b0 = view.beat_at(sx);
                        let b1 = view.beat_at(x);
                        let pitches = marquee_pitch_range(&view, &rt.lane_pitches, sy, y);
                        rt.doc.sel = init;
                        if let Some((p0, p1)) = pitches {
                            rt.doc.select_rect(b0, b1, p0, p1, true);
                        }
                        sync_ui(&rt, ui);
                        need_draw = true;
                    }
                    None => {}
                }
            }

            if need_draw {
                schedule_draw(&sh);
            }
        }
    };

    let finish_drag = {
        let sh = Rc::clone(&shared);
        move |ev: PointerEvent, commit: bool| {
            let canvas = canvas_ref.get();
            {
                let mut rt = sh.borrow_mut();
                let Some(drag) = rt.drag.take() else {
                    return;
                };
                if let Some(c) = canvas.as_ref() {
                    let _ = c.release_pointer_capture(drag.pointer_id());
                }
                match drag {
                    DragState::Move {
                        d_beat,
                        d_lane,
                        moved,
                        clicked_already_selected,
                        ..
                    } => {
                        if commit {
                            if d_beat != 0.0 || d_lane != 0 {
                                rt.doc.move_sel(d_beat, d_lane);
                                rt.edit_gen = rt.edit_gen.wrapping_add(1);
                            } else if let Some(idx) = clicked_already_selected
                                && !moved
                            {
                                rt.doc.select(idx, false);
                            }
                        }
                    }
                    DragState::Resize { d_dur, .. } => {
                        if commit && d_dur != 0.0 {
                            let g = rt.grid;
                            rt.doc.resize_sel(d_dur, g);
                            rt.edit_gen = rt.edit_gen.wrapping_add(1);
                        }
                    }
                    DragState::Marquee { initial_sel, .. } => {
                        if !commit {
                            rt.doc.sel = initial_sel;
                        }
                    }
                    DragState::Ruler { .. } => {}
                }
                if let Some(c) = canvas.as_ref() {
                    let (x, y) =
                        canvas_coords(c, f64::from(ev.client_x()), f64::from(ev.client_y()));
                    let cur = rt.hover_cursor(x, y);
                    rt.set_cursor(cur);
                } else {
                    rt.set_cursor("default");
                }
                sync_ui(&rt, ui);
            }
            schedule_draw(&sh);
        }
    };

    let on_pointer_up = {
        let f = finish_drag.clone();
        move |ev: PointerEvent| f(ev, true)
    };
    let on_pointer_cancel = {
        let f = finish_drag.clone();
        move |ev: PointerEvent| f(ev, false)
    };
    let on_lost_pointer_capture = move |ev: PointerEvent| finish_drag(ev, false);

    // Aksi bilah atas
    let on_back = {
        let nav = navigate.clone();
        move |_| {
            if ui.dirty.get_untracked() {
                leave_via_back.set(false);
                confirm_leave.set(true);
            } else {
                leaving_confirmed.set(true);
                sentinel_pushed.set(false);
                nav("/studio", Default::default());
            }
        }
    };

    let on_confirm_leave = {
        let nav = navigate.clone();
        move |_| {
            leaving_confirmed.set(true);
            let via_back = leave_via_back.get_untracked();
            let had_sentinel = sentinel_pushed.get_untracked();
            sentinel_pushed.set(false);
            leave_via_back.set(false);
            confirm_leave.set(false);
            ui.dirty.set(false);
            if via_back
                && had_sentinel
                && let Some(hist) = web_sys::window().and_then(|w| w.history().ok())
                && hist.length().unwrap_or(0) > 2
            {
                let _ = hist.go_with_delta(-2);
            } else {
                nav("/studio", Default::default());
            }
        }
    };

    let on_title_input = {
        let sh = Rc::clone(&shared);
        move |ev: Event| {
            let val = event_target_value(&ev);
            ui.title.set(val.clone());
            let mut rt = sh.borrow_mut();
            rt.doc.set_meta(|s| s.title = val);
            rt.edit_gen = rt.edit_gen.wrapping_add(1);
            sync_ui(&rt, ui);
        }
    };

    let on_artist_input = {
        let sh = Rc::clone(&shared);
        move |ev: Event| {
            let val = event_target_value(&ev);
            ui.artist.set(val.clone());
            let mut rt = sh.borrow_mut();
            rt.doc.set_meta(|s| s.artist = val);
            rt.edit_gen = rt.edit_gen.wrapping_add(1);
            sync_ui(&rt, ui);
        }
    };

    let on_grid_change = {
        let sh = Rc::clone(&shared);
        move |ev: Event| {
            let raw = event_target_value(&ev);
            if let Ok(g) = raw.parse::<f64>()
                && g.is_finite()
                && g > 0.0
            {
                grid_val.set(raw);
                sh.borrow_mut().grid = g;
                schedule_draw(&sh);
            }
            blur_active();
        }
    };

    let on_undo = {
        let sh = Rc::clone(&shared);
        move |_| {
            blur_active();
            let changed = {
                let mut rt = sh.borrow_mut();
                let ok = rt.doc.undo();
                if ok {
                    rt.edit_gen = rt.edit_gen.wrapping_add(1);
                    rt.playback.on_tempo_or_offset_change();
                    sync_ui(&rt, ui);
                }
                ok
            };
            if changed {
                ui.undo_tick.update(|n| *n = n.wrapping_add(1));
                schedule_draw(&sh);
            }
        }
    };

    let on_redo = {
        let sh = Rc::clone(&shared);
        move |_| {
            blur_active();
            let changed = {
                let mut rt = sh.borrow_mut();
                let ok = rt.doc.redo();
                if ok {
                    rt.edit_gen = rt.edit_gen.wrapping_add(1);
                    rt.playback.on_tempo_or_offset_change();
                    sync_ui(&rt, ui);
                }
                ok
            };
            if changed {
                ui.undo_tick.update(|n| *n = n.wrapping_add(1));
                schedule_draw(&sh);
            }
        }
    };

    let on_play_toggle = {
        let sh = Rc::clone(&shared);
        move |_| {
            blur_active();
            toggle_playback(&sh, ui);
        }
    };

    let on_track_change = {
        let sh = Rc::clone(&shared);
        move |ev: Event| {
            let choice = TrackChoice::from_value(&event_target_value(&ev));
            select_track(&sh, ui, choice);
            blur_active();
        }
    };

    let on_confirm_delete_audio = move |_| {
        let Some(kind) = confirm_delete_audio.get_untracked() else {
            return;
        };
        if audio_busy.get_untracked() || saving.get_untracked() {
            return;
        }
        let sh = shared_sv.with_value(Rc::clone);
        let (id, rev) = {
            let rt = sh.borrow();
            (rt.doc.song.id.clone(), rt.doc.song.rev)
        };
        audio_busy.set(true);
        confirm_delete_audio.set(None);
        banner.set(None);
        spawn_local(async move {
            match api::delete_audio(&id, kind, Some(rev)).await {
                Ok(saved) => {
                    on_audio_deleted(&sh, ui, kind, saved);
                    banner.set(Some(EditorBanner::BackingDeleted(kind)));
                }
                Err(e) if e.is_status(409) || e.is_code("conflict") => {
                    banner.set(Some(EditorBanner::Conflict));
                }
                Err(e) => {
                    banner.set(Some(EditorBanner::Api(e)));
                }
            }
            audio_busy.set(false);
        });
    };

    let on_save = {
        let sh = Rc::clone(&shared);
        move |_| {
            blur_active();
            let sh = Rc::clone(&sh);
            spawn_local(async move {
                let _ = save_song_now(sh, ui, saving, banner).await;
            });
        }
    };

    let on_save_without_pitch = move |_| {
        blur_active();
        if saving.get_untracked() {
            return;
        }
        let sh = shared_sv.with_value(Rc::clone);
        {
            let mut rt = sh.borrow_mut();
            let saved_semi = rt.saved_audio_semitones.clone();
            rt.doc.set_meta(|s| {
                for track in &mut s.audio {
                    let prev = saved_semi
                        .iter()
                        .find(|(k, _)| *k == track.kind)
                        .map_or(0, |(_, v)| *v);
                    track.semitones = prev;
                }
            });
            rt.edit_gen = rt.edit_gen.wrapping_add(1);
            sync_ui(&rt, ui);
        }
        schedule_draw(&sh);
        spawn_local(async move {
            let _ = save_song_now(sh, ui, saving, banner).await;
        });
    };

    let on_play_phone = {
        let sh = Rc::clone(&shared);
        move |_| {
            blur_active();
            if saving.get_untracked() || sending_phone.get_untracked() {
                return;
            }
            let sh = Rc::clone(&sh);
            sending_phone.set(true);
            spawn_local(async move {
                if sh.borrow().doc.dirty()
                    && !save_song_now(Rc::clone(&sh), ui, saving, banner).await
                {
                    sending_phone.set(false);
                    return;
                }
                let (id, title) = {
                    let rt = sh.borrow();
                    (rt.doc.song.id.clone(), rt.doc.song.title.clone())
                };
                match api::play_on_phone(&id).await {
                    Ok(()) => banner.set(Some(EditorBanner::SentToPhone(title))),
                    Err(e) => banner.set(Some(EditorBanner::Api(e))),
                }
                sending_phone.set(false);
            });
        }
    };

    let on_reload_discard = {
        let id = song_id.clone();
        move |_| {
            if reloading.get_untracked() {
                return;
            }
            reloading.set(true);
            let sh = shared_sv.with_value(Rc::clone);
            let id = id.clone();
            spawn_local(async move {
                match api::get_song(&id).await {
                    Ok(fresh) => {
                        {
                            let mut rt = sh.borrow_mut();
                            rt.playback.stop();
                            rt.playback.drop_backing();
                            rt.lane_pitches = lanes(fresh.keys);
                            rt.track_choice = default_track_choice(&fresh.audio);
                            rt.saved_audio_semitones =
                                fresh.audio.iter().map(|t| (t.kind, t.semitones)).collect();
                            rt.waveform_cache.clear();
                            rt.waveform_key = None;
                            rt.doc = Doc::new(fresh);
                            rt.edit_gen = rt.edit_gen.wrapping_add(1);
                            rt.drag = None;
                            rt.update_lane_height();
                            rt.sync_backing_for_choice();
                            sync_ui(&rt, ui);
                        }
                        banner.set(Some(EditorBanner::ReloadedFromServer));
                        start_waveform_load(&sh);
                        schedule_draw(&sh);
                    }
                    Err(e) => {
                        banner.set(Some(EditorBanner::Api(e)));
                    }
                }
                reloading.set(false);
            });
        }
    };

    let on_scroll_input = {
        let sh = Rc::clone(&shared);
        move |ev: Event| {
            if let Ok(b) = event_target_value(&ev).parse::<f64>()
                && b.is_finite()
            {
                {
                    let mut rt = sh.borrow_mut();
                    rt.view.beat0 = b.max(0.0);
                    ui.scroll_beat.set(rt.view.beat0);
                }
                schedule_draw(&sh);
            }
        }
    };

    let zoom_by = {
        let sh = Rc::clone(&shared);
        move |factor: f64| {
            blur_active();
            {
                let mut rt = sh.borrow_mut();
                let center_x = rt.view.left + ((rt.css_w - rt.view.left).max(0.0)) * 0.5;
                rt.view.zoom_at(center_x, factor);
                rt.view.px_per_beat = rt.view.px_per_beat.clamp(MIN_PX_PER_BEAT, MAX_PX_PER_BEAT);
                if rt.view.beat0 < 0.0 {
                    rt.view.beat0 = 0.0;
                }
                sync_ui(&rt, ui);
            }
            schedule_draw(&sh);
        }
    };

    let on_zoom_out = {
        let z = zoom_by.clone();
        move |_| z(1.0 / 1.25)
    };
    let on_zoom_in = move |_| zoom_by(1.25);

    let is_debug = shared.borrow().playback.is_debug();
    let shared_for_tools = Rc::clone(&shared);

    view! {
        <div class="st-editor">
            <header class="bar st-bar st-ed-bar">
                <div class="st-ed-left">
                    <button
                        type="button"
                        class="btn small"
                        on:click=on_back
                    >{move || lang.get().t(Str::BackArrow)}</button>
                    <input
                        type="text"
                        class="st-ed-title"
                        aria-label=move || lang.get().t(Str::SongTitleAria)
                        placeholder=move || lang.get().t(Str::SongTitleAria)
                        prop:value=move || ui.title.get()
                        on:input=on_title_input
                    />
                    <input
                        type="text"
                        class="st-ed-artist"
                        aria-label=move || lang.get().t(Str::ArtistAria)
                        placeholder=move || lang.get().t(Str::ArtistAria)
                        prop:value=move || ui.artist.get()
                        on:input=on_artist_input
                    />
                </div>

                <div class="st-ed-right">
                    <button
                        type="button"
                        class=move || if ui.playing.get() { "btn small st-btn-playing" } else { "btn small" }
                        title=move || lang.get().t(Str::PlayPauseTitle)
                        prop:disabled=move || {
                            !ui.playing.get()
                                && ui.note_count.get() == 0
                                && resolve_track(ui.track_choice.get(), &ui.audio_tracks.get()).is_none()
                        }
                        on:click=on_play_toggle
                    >
                        {move || lang.get().t(if ui.playing.get() { Str::Pause } else { Str::StudioPlay })}
                    </button>

                    <label class="st-ed-grid">
                        <span>{move || lang.get().t(Str::Backing)}</span>
                        <select
                            aria-label=move || lang.get().t(Str::SelectBackingAria)
                            prop:value=move || ui.track_choice.get().as_value()
                            on:change=on_track_change
                        >
                            <option
                                value="backing"
                                prop:disabled=move || !ui.audio_tracks.get().iter().any(|t| t.kind == AudioKind::Backing)
                            >{move || lang.get().t(Str::Instrumental)}</option>
                            <option
                                value="original"
                                prop:disabled=move || !ui.audio_tracks.get().iter().any(|t| t.kind == AudioKind::Original)
                            >{move || lang.get().t(Str::Original)}</option>
                            <option value="off">{move || lang.get().t(Str::Off)}</option>
                        </select>
                    </label>

                    <label class="st-ed-grid">
                        <span>{move || lang.get().t(Str::Grid)}</span>
                        <select
                            aria-label=move || lang.get().t(Str::BeatGridAria)
                            prop:value=move || grid_val.get()
                            on:change=on_grid_change
                        >
                            {GRID_OPTIONS.iter().map(|&(val, label)| view! {
                                <option value=val>{label}</option>
                            }).collect_view()}
                        </select>
                    </label>

                    <button
                        type="button"
                        class="btn small"
                        title=move || lang.get().t(Str::UndoTitle)
                        prop:disabled=move || !ui.can_undo.get()
                        on:click=on_undo
                    >{move || lang.get().t(Str::Undo)}</button>

                    <button
                        type="button"
                        class="btn small"
                        title=move || lang.get().t(Str::RedoTitle)
                        prop:disabled=move || !ui.can_redo.get()
                        on:click=on_redo
                    >{move || lang.get().t(Str::Redo)}</button>

                    <button
                        type="button"
                        class="btn small st-btn-primary"
                        title=move || lang.get().t(Str::SaveTitle)
                        prop:disabled=move || !ui.dirty.get() || saving.get()
                        on:click=on_save
                    >
                        {move || lang.get().t(if saving.get() { Str::Saving } else { Str::Save })}
                    </button>

                    <button
                        type="button"
                        class="btn small"
                        prop:disabled=move || saving.get() || sending_phone.get()
                        on:click=on_play_phone
                    >
                        {move || lang.get().t(if sending_phone.get() { Str::Sending } else { Str::TryOnPhone })}
                    </button>

                    <button
                        type="button"
                        class=move || if tools_open.get() { "btn small st-btn-active" } else { "btn small" }
                        aria-expanded=move || tools_open.get().to_string()
                        on:click=move |_| {
                            blur_active();
                            tools_open.update(|v| *v = !*v);
                        }
                    >{move || lang.get().t(Str::Tools)}</button>

                    <LangPicker editor=true/>
                </div>
            </header>

            {move || show_empty_notice.get().then(|| view! {
                <div class="st-ed-banners">
                    <div class="st-banner st-banner-ok" role="status">
                        <span>{move || lang.get().t(Str::EmptyTabNote)}</span>
                        <button
                            type="button"
                            class="st-banner-close"
                            aria-label=move || lang.get().t(Str::DismissMessage)
                            on:click=move |_| show_empty_notice.set(false)
                        >"×"</button>
                    </div>
                </div>
            })}

            {move || banner.get().map(|b| match b {
                EditorBanner::Conflict => view! {
                    <div class="st-ed-banners">
                        <div class="st-banner st-banner-err" role="alert">
                            <span>{move || lang.get().t(Str::ErrConflict)}</span>
                            <div class="st-banner-acts">
                                <button
                                    type="button"
                                    class="btn small st-btn-danger"
                                    prop:disabled=move || reloading.get()
                                    on:click=on_reload_discard.clone()
                                >
                                    {move || lang.get().t(if reloading.get() {
                                        Str::Reloading
                                    } else {
                                        Str::ReloadDiscard
                                    })}
                                </button>
                                <button
                                    type="button"
                                    class="st-banner-close"
                                    aria-label=move || lang.get().t(Str::DismissMessage)
                                    on:click=move |_| banner.set(None)
                                >"×"</button>
                            </div>
                        </div>
                    </div>
                }.into_any(),
                EditorBanner::PitchFailed(err) => view! {
                    <div class="st-ed-banners">
                        <div class="st-banner st-banner-err" role="alert">
                            <span>{move || studio_error_message(lang.get(), &err)}</span>
                            <div class="st-banner-acts">
                                <button
                                    type="button"
                                    class="btn small"
                                    prop:disabled=move || saving.get()
                                    on:click=on_save_without_pitch
                                >{move || lang.get().t(Str::SaveWithoutPitch)}</button>
                                <button
                                    type="button"
                                    class="st-banner-close"
                                    aria-label=move || lang.get().t(Str::DismissMessage)
                                    on:click=move |_| banner.set(None)
                                >"×"</button>
                            </div>
                        </div>
                    </div>
                }.into_any(),
                other => {
                    let is_err = other.is_error();
                    view! {
                        <div class="st-ed-banners">
                            <div
                                class=if is_err { "st-banner st-banner-err" } else { "st-banner st-banner-ok" }
                                role=if is_err { "alert" } else { "status" }
                            >
                                <span>{move || other.text(lang.get())}</span>
                                <button
                                    type="button"
                                    class="st-banner-close"
                                    aria-label=move || lang.get().t(Str::DismissMessage)
                                    on:click=move |_| banner.set(None)
                                >"×"</button>
                            </div>
                        </div>
                    }.into_any()
                }
            })}

            <div class="st-ed-body">
                <div class="st-ed-stage" node_ref=stage_ref>
                    <canvas
                        class="st-ed-canvas"
                        node_ref=canvas_ref
                        on:pointerdown=on_pointer_down
                        on:pointermove=on_pointer_move
                        on:pointerup=on_pointer_up
                        on:pointercancel=on_pointer_cancel
                        on:lostpointercapture=on_lost_pointer_capture
                    />
                    {move || ui.audio_msg.get().map(|m| {
                        let key = match m {
                            StudioAudioNotice::LoadFailed => Str::AudioLoadFailed,
                            StudioAudioNotice::Blocked => Str::AudioBlockedClick,
                        };
                        view! {
                            <div class="notice" role="status">{move || lang.get().t(key)}</div>
                        }
                    })}
                    {is_debug.then(|| view! {
                        <div class="debugbox">{move || ui.debug_text.get()}</div>
                    })}
                </div>

                <ToolsPanel
                    shared=shared_for_tools
                    ui=ui
                    open=tools_open
                    banner=banner
                    confirm_delete_audio=confirm_delete_audio
                    audio_busy=audio_busy
                    saving=saving
                />
            </div>

            <footer class="st-ed-foot">
                <div class="st-ed-meta">
                    <span class="st-num">{move || format!("{} BPM", format_bpm(ui.bpm.get()))}</span>
                    <span>"·"</span>
                    <span>{move || bilah_label(lang.get(), ui.keys.get())}</span>
                    <span>"·"</span>
                    <span class="st-num">{move || lang.get().fmt(Fmt::NoteCount(ui.note_count.get()))}</span>
                    <span>"·"</span>
                    <span class="st-num">{move || lang.get().fmt(Fmt::SelectedCount(ui.sel_count.get()))}</span>
                    <span>"·"</span>
                    <span class="st-num">{move || lang.get().fmt(Fmt::BeatPos(ui.playhead.get()))}</span>
                </div>

                <div class="st-ed-nav">
                    <input
                        type="range"
                        class="st-ed-scroll"
                        aria-label=move || lang.get().t(Str::ScrollTimelineAria)
                        min="0"
                        max=move || format!("{:.1}", ui.scroll_max.get())
                        step="0.25"
                        prop:value=move || format!("{:.2}", ui.scroll_beat.get())
                        on:input=on_scroll_input
                        on:change=move |_| blur_active()
                    />
                    <button
                        type="button"
                        class="btn small st-ed-zoom-btn"
                        aria-label=move || lang.get().t(Str::ZoomOutAria)
                        on:click=on_zoom_out
                    >"−"</button>
                    <span class="st-num st-ed-zoom-pct">{move || format!("{}%", ui.zoom_pct.get())}</span>
                    <button
                        type="button"
                        class="btn small st-ed-zoom-btn"
                        aria-label=move || lang.get().t(Str::ZoomInAria)
                        on:click=on_zoom_in
                    >"+"</button>
                </div>
            </footer>

            {move || confirm_leave.get().then(|| view! {
                <div class="st-modal-backdrop" role="dialog" aria-modal="true">
                    <div class="st-modal">
                        <h3>{move || lang.get().t(Str::UnsavedChangesTitle)}</h3>
                        <p>{move || lang.get().t(Str::DiscardChangesPrompt)}</p>
                        <div class="st-modal-acts">
                            <button
                                type="button"
                                class="btn small"
                                on:click=move |_| {
                                    confirm_leave.set(false);
                                    leave_via_back.set(false);
                                }
                            >{move || lang.get().t(Str::Cancel)}</button>
                            <button
                                type="button"
                                class="btn small st-btn-danger"
                                on:click=on_confirm_leave.clone()
                            >{move || lang.get().t(Str::DiscardAndBack)}</button>
                        </div>
                    </div>
                </div>
            })}

            {move || confirm_delete_audio.get().map(|kind| {
                view! {
                    <div class="st-modal-backdrop" role="dialog" aria-modal="true">
                        <div class="st-modal">
                            <h3>{move || lang.get().t(Str::DeleteBackingTitle)}</h3>
                            <p>{move || lang.get().fmt(Fmt::DeleteBackingPrompt(kind))}</p>
                            <div class="st-modal-acts">
                                <button
                                    type="button"
                                    class="btn small"
                                    prop:disabled=move || audio_busy.get()
                                    on:click=move |_| confirm_delete_audio.set(None)
                                >{move || lang.get().t(Str::Cancel)}</button>
                                <button
                                    type="button"
                                    class="btn small st-btn-danger"
                                    prop:disabled=move || audio_busy.get() || saving.get()
                                    on:click=on_confirm_delete_audio
                                >{move || lang.get().t(Str::Delete)}</button>
                            </div>
                        </div>
                    </div>
                }
            })}
        </div>
    }
}
