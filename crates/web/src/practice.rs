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
    player::{Player, beats_for},
    song::Song,
};
use leptos::{html, prelude::*};
use leptos_router::components::A;
use leptos_router::hooks::use_params_map;
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, PointerEvent, ResizeObserver};

use crate::{
    api,
    app::error_view,
    audio::Synth,
    stage,
    storage::{self, cal_key},
};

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
        let Some(pitch) = layout(self.cal.keys).and_then(|l| l.get(lane)).map(|t| t.pitch) else {
            return;
        };
        if let Some(s) = &self.synth {
            s.pluck(pitch);
        }
        if let Some(f) = self.flash.get_mut(lane) {
            *f = 1.0;
        }
    }

    /// Ukur ulang canvas dari ukuran wadahnya; kalibrasi dijepit, tidak pernah di-reset.
    fn resize(&mut self) {
        let Some(parent) = self.canvas.parent_element() else { return };
        let r = parent.get_bounding_client_rect();
        if r.width() < 1.0 || r.height() < 1.0 {
            return;
        }
        let dpr = web_sys::window().map_or(1.0, |w| w.device_pixel_ratio()).max(1.0);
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
        let dt = self.last.map_or(0.0, |l| ((now - l) / 1000.0).clamp(0.0, 0.1));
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
        stage::draw(&self.ctx, self.w, self.h, &self.song, &self.player, &self.cal, &self.flash, self.calibrating);
        if !self.calibrating {
            stage::draw_missing(&self.ctx, self.missing, self.song.keys);
        }
        ended
    }
}

fn setup(canvas: HtmlCanvasElement, song: Song, shared: &Shared) {
    let Some(ctx) = canvas
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|o| o.dyn_into::<CanvasRenderingContext2d>().ok())
    else {
        return;
    };
    let Some(parent) = canvas.parent_element() else { return };
    let r = parent.get_bounding_client_rect();
    let (w, h) = (r.width(), r.height());

    let saved = storage::load::<Calibration>(&cal_key(song.keys)).filter(|c| c.keys == song.keys);
    let had_saved = saved.is_some();
    let mut cal = saved.unwrap_or_else(|| Calibration::default_for(w, h, song.keys));
    cal.clamp(w, h);
    if !had_saved && w >= 1.0 && h >= 1.0 {
        storage::save(&cal_key(cal.keys), &cal);
    }

    let missing = song.notes.iter().filter(|n| tine_index(song.keys, n.pitch).is_none()).count();
    let lead = cal.hit_y(h) / cal.ppb + 0.5;
    let rt = Rt {
        player: Player::new(lead),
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

fn start_loop(shared: Shared, alive: Arc<AtomicBool>, playing: RwSignal<bool>) {
    let holder: Rc<RefCell<Option<FrameCb>>> = Rc::new(RefCell::new(None));
    let next = holder.clone();
    *next.borrow_mut() = Some(Closure::new(move |now: f64| {
        if !alive.load(Ordering::Relaxed) {
            // lepas rt (putuskan observer) dan closure ini sendiri
            *shared.borrow_mut() = None;
            holder.borrow_mut().take();
            return;
        }
        let ended = shared
            .borrow_mut()
            .as_mut()
            .is_some_and(|rt| rt.frame(now, playing.get_untracked()));
        if ended {
            playing.set(false);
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

#[component]
fn PracticeView(song: Song) -> impl IntoView {
    let playing = RwSignal::new(false);
    let canvas_ref = NodeRef::<html::Canvas>::new();
    let shared: Shared = Rc::new(RefCell::new(None));
    let alive = Arc::new(AtomicBool::new(true));
    let title = song.title.clone();

    {
        let shared = shared.clone();
        let alive = alive.clone();
        canvas_ref.on_load(move |canvas| {
            setup(canvas, song, &shared);
            start_loop(shared, alive, playing);
        });
    }
    on_cleanup({
        let alive = alive.clone();
        move || alive.store(false, Ordering::Relaxed)
    });

    let on_play = {
        let shared = shared.clone();
        move |_| {
            if let Some(rt) = shared.borrow_mut().as_mut() {
                rt.ensure_audio();
            }
            playing.update(|p| *p = !*p);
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
            if let Some(rt) = shared.borrow_mut().as_mut() {
                rt.ensure_audio();
            }
        }
    };

    view! {
        <div class="practice">
            <header class="bar slim">
                <A href="/" attr:class="btn small">"Kembali"</A>
                <h1>{title}</h1>
                <button class="btn small" on:click=on_play>
                    {move || if playing.get() { "Jeda" } else { "Main" }}
                </button>
            </header>
            <div class="stage">
                <canvas node_ref=canvas_ref on:pointerdown=on_down on:pointerup=on_up></canvas>
            </div>
        </div>
    }
}
