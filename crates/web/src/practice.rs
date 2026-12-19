//! Halaman latihan: memiliki state, loop rAF, dan pointer. Gambar ada di `stage`.

use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use kalitune_core::{
    calib::Calibration,
    layout::{layout, tine_index},
    player::{Mode, Player, beats_for},
    song::Song,
};
use leptos::{html, prelude::*};
use leptos_router::components::A;
use leptos_router::hooks::use_params_map;
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{
    CanvasRenderingContext2d, Element, EventTarget, HtmlCanvasElement, KeyboardEvent, PointerEvent,
    ResizeObserver,
};

use crate::{
    api,
    app::error_view,
    audio::Synth,
    controls::{
        self, KeyAction, ModePref, Prefs, SPEED_MAX, SPEED_MIN, SPEED_STEP, loop_range,
        progress_fraction, ramp_for, round_half, seek_beat, speed_to_pct,
    },
    stage,
    storage::{self, KEY_PREFS, cal_key},
};

/// Sinyal yang dibaca/ditulis loop rAF.
#[derive(Clone, Copy)]
struct Ui {
    playing: RwSignal<bool>,
    speed_pct: RwSignal<u32>,
    progress: RwSignal<f64>,
    calibrating: RwSignal<bool>,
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

/// State yang hidup selama halaman latihan terbuka.
struct Rt {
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
    observer: Option<(ResizeObserver, Closure<dyn FnMut()>)>,
}

impl Drop for Rt {
    fn drop(&mut self) {
        if let Some((o, _)) = &self.observer {
            o.disconnect();
        }
    }
}

type Shared = Rc<RefCell<Option<Rt>>>;
type FrameCb = Closure<dyn FnMut(f64)>;

impl Rt {
    fn lead(&self) -> f64 {
        self.cal.hit_y(self.h) / self.cal.ppb + 0.5
    }

    fn ensure_audio(&mut self) {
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
    fn resize(&mut self) {
        let Some(parent) = self.canvas.parent_element() else {
            return;
        };
        let r = parent.get_bounding_client_rect();
        if r.width() < 1.0 || r.height() < 1.0 {
            return;
        }
        let dpr = web_sys::window()
            .map_or(1.0, |w| w.device_pixel_ratio())
            .max(1.0);
        self.w = r.width();
        self.h = r.height();
        self.canvas.set_width((self.w * dpr).round() as u32);
        self.canvas.set_height((self.h * dpr).round() as u32);
        let _ = self.ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
        let before = self.cal.clone();
        self.cal.clamp(self.w, self.h);
        if self.cal != before {
            storage::save(&cal_key(self.cal.keys), &self.cal);
        }
    }

    /// Satu frame; true bila lagu selesai.
    fn frame(&mut self, now: f64, playing: bool) -> bool {
        let dt = self
            .last
            .map_or(0.0, |l| ((now - l) / 1000.0).clamp(0.0, 0.1));
        self.last = Some(now);
        let mut ended = false;
        if playing {
            let d = beats_for(dt, self.song.bpm, self.player.speed);
            for k in self.player.advance(&self.song, d) {
                if let Some(lane) = tine_index(self.song.keys, self.song.notes[k].pitch) {
                    self.pluck_lane(lane);
                }
            }
            if self.player.ended(&self.song) {
                let lead = self.lead();
                self.player.restart(lead);
                ended = true;
            }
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
            self.calibrating,
        );
        if !self.calibrating {
            stage::draw_missing(&self.ctx, self.missing, self.song.keys);
        }
        ended
    }
}

fn setup(canvas: HtmlCanvasElement, song: Song, shared: &Shared, prefs: Prefs) {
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

    let saved = storage::load::<Calibration>(&cal_key(song.keys)).filter(|c| c.keys == song.keys);
    let had_saved = saved.is_some();
    let mut cal = saved.unwrap_or_else(|| Calibration::default_for(w, h, song.keys));
    cal.clamp(w, h);
    if !had_saved && w >= 1.0 && h >= 1.0 {
        storage::save(&cal_key(cal.keys), &cal);
    }

    let missing = song
        .notes
        .iter()
        .filter(|n| tine_index(song.keys, n.pitch).is_none())
        .count();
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
        observer: None,
    };
    *shared.borrow_mut() = Some(rt);

    let sh = shared.clone();
    let cb = Closure::<dyn FnMut()>::new(move || {
        if let Some(rt) = sh.borrow_mut().as_mut() {
            rt.resize();
        }
    });
    if let Some(rt) = shared.borrow_mut().as_mut() {
        rt.resize();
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
            rt.calibrating = ui.calibrating.get_untracked();
            ended = rt.frame(now, ui.playing.get_untracked());
            let pct = speed_to_pct(rt.player.speed);
            if ui.speed_pct.get_untracked() != pct {
                ui.speed_pct.set(pct);
            }
            let f = progress_fraction(rt.player.beat, rt.len);
            if (ui.progress.get_untracked() - f).abs() > 0.0005 {
                ui.progress.set(f);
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
    let params = use_params_map();
    let attempt = RwSignal::new(0u32);
    let song = LocalResource::new(move || {
        attempt.get();
        let id = params.read().get("id").unwrap_or_default();
        async move { api::get_song(&id).await }
    });

    view! {
        <Suspense fallback=|| view! {
            <header class="bar slim"><h1>"KaliTune"</h1></header>
            <main class="wrap state"><p>"Memuat lagu…"</p></main>
        }>
            {move || {
                song.get().map(|res| match res {
                    Ok(s) => view! { <PracticeView song=s/> }.into_any(),
                    Err(e) => view! {
                        <header class="bar slim"><h1>"KaliTune"</h1></header>
                        <main class="wrap state">
                            {error_view(&e, attempt)}
                            <A href="/" attr:class="btn">"Kembali"</A>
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
fn PracticeView(song: Song) -> impl IntoView {
    let prefs = storage::load::<Prefs>(KEY_PREFS)
        .unwrap_or_default()
        .sanitized();
    let ui = Ui {
        playing: RwSignal::new(false),
        speed_pct: RwSignal::new(prefs.speed_pct),
        progress: RwSignal::new(0.0),
        calibrating: RwSignal::new(false),
    };
    let playing = ui.playing;
    let speed_pct = ui.speed_pct;
    let wait_mode = RwSignal::new(prefs.mode == ModePref::Wait);
    let sound = RwSignal::new(prefs.sound);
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
    let title = song.title.clone();
    let len = song.len_beats();

    {
        let shared = shared.clone();
        let alive = alive.clone();
        canvas_ref.on_load(move |canvas| {
            setup(canvas, song, &shared, prefs);
            start_loop(shared, alive, ui);
        });
    }
    on_cleanup({
        let alive = alive.clone();
        move || alive.store(false, Ordering::Relaxed)
    });

    // Pendengar window/document; dilepas saat pemilik komponen dibuang.
    let listeners = StoredValue::new_local(Vec::<Listener>::new());
    if let Some(win) = web_sys::window() {
        let shared = shared.clone();
        let keys = Listener::add(win.into(), "keydown", move |ev| {
            let Ok(ev) = ev.dyn_into::<KeyboardEvent>() else {
                return;
            };
            if ev.ctrl_key() || ev.alt_key() || ev.meta_key() || ev.repeat() {
                return;
            }
            if let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok())
                && (controls::ignores_key_target(&t.tag_name())
                    || t.get_attribute("role").as_deref() == Some("button"))
            {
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

    let on_calibrate = move |_| {
        ui.calibrating.update(|c| *c = !*c);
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
            });
        }
    };

    let on_down = {
        let shared = shared.clone();
        move |ev: PointerEvent| {
            let mut guard = shared.borrow_mut();
            let Some(rt) = guard.as_mut() else { return };
            rt.ensure_audio();
            if rt.player.release() {
                playing.set(true);
                return;
            }
            let x = f64::from(ev.client_x()) - rt.canvas.get_bounding_client_rect().left();
            if let Some(lane) = rt.cal.lane_at(x, rt.w) {
                rt.pluck_lane(lane);
            }
        }
    };

    let on_up = {
        let shared = shared.clone();
        move |_: PointerEvent| {
            with_rt(&shared, |rt| rt.ensure_audio());
        }
    };

    let band_style = move || match loop_range(loop_a.get(), loop_b.get()) {
        Some((a, b)) => format!(
            "left:{:.3}%;width:{:.3}%;display:block",
            progress_fraction(a, len) * 100.0,
            (progress_fraction(b, len) - progress_fraction(a, len)) * 100.0
        ),
        None => "display:none".to_string(),
    };
    let marker_text = move || {
        let f = |v: Option<f64>| v.map_or("–".to_string(), |b| format!("{b}"));
        let (a, b) = (loop_a.get(), loop_b.get());
        match loop_range(a, b) {
            Some((a, b)) => format!("A {a} · B {b}"),
            None => format!("A {} · B {}", f(a), f(b)),
        }
    };

    view! {
        <div class="practice">
            <div class="controls" class:hidden=move || bar_hidden.get()>
                <header class="bar slim">
                    <A href="/" attr:class="btn small">"Kembali"</A>
                    <h1>{title}</h1>
                    <button class="btn small" on:click=on_play>
                        {move || if playing.get() { "Jeda" } else { "Main" }}
                    </button>
                    <button class="btn small" on:click=on_restart>"Ulang"</button>
                    <button class="btn small" on:click=on_mode>
                        {move || if wait_mode.get() { "Mode: tunggu" } else { "Mode: jalan" }}
                    </button>
                    <label class="tempo">
                        "Tempo"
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
                        {move || if sound.get() { "Suara: nyala" } else { "Suara: mati" }}
                    </button>
                    <button class="btn small" on:click=on_calibrate>"Kalibrasi"</button>
                    <button class="btn small" on:click=move |_| { loop_open.update(|o| *o = !*o); blur_active(); }>
                        "Loop"
                    </button>
                    <button class="btn small" on:click=on_fullscreen>
                        {move || if fullscreen.get() { "Keluar layar penuh" } else { "Layar penuh" }}
                    </button>
                    <button class="btn small" on:click=move |_| { bar_hidden.set(true); blur_active(); }>
                        "Sembunyikan"
                    </button>
                </header>
                <div class="looprow" class:hidden=move || !loop_open.get()>
                    <button class="btn small" on:click=on_set_a>"Set A"</button>
                    <button class="btn small" on:click=on_set_b>"Set B"</button>
                    <button class="btn small" on:click=on_clear_loop>"Hapus loop"</button>
                    <span class="markers">{marker_text}</span>
                    <label class="tempo">
                        "Tempo naik tiap putaran"
                        <select prop:value=move || ramp_sel.get().to_string() on:change=on_ramp>
                            <option value="0">"Mati"</option>
                            <option value="5">"+5%"</option>
                            <option value="10">"+10%"</option>
                        </select>
                    </label>
                </div>
            </div>
            <div class="progress" on:pointerdown=on_seek>
                <div class="track">
                    <div class="band" style=band_style></div>
                    <div class="fill" style=move || format!("width:{:.3}%", ui.progress.get() * 100.0)></div>
                </div>
            </div>
            <div class="stage">
                <canvas node_ref=canvas_ref on:pointerdown=on_down on:pointerup=on_up></canvas>
                <button
                    class="btn small show-bar"
                    class:hidden=move || !bar_hidden.get()
                    on:click=move |_| { bar_hidden.set(false); blur_active(); }
                >
                    "Tampilkan"
                </button>
            </div>
        </div>
    }
}
