//! Panel kalibrasi mengambang: ubah `Calibration` yang dipakai panggung dan simpan tiap perubahan.

use kalitune_core::{calib::Calibration, layout::layout};
use leptos::prelude::*;
use wasm_bindgen::{JsCast, closure::Closure};

use crate::{
    calib_ops::{self, Nudge},
    practice::{Rt, Shared},
};

const REPEAT_DELAY_MS: f64 = 350.0;
const REPEAT_EVERY_MS: i32 = 40;

/// Penahan interval tombol tekan-tahan; dilepas saat tombol dilepas.
#[derive(Default)]
struct Repeater {
    id: Option<i32>,
    cb: Option<Closure<dyn FnMut()>>,
}

impl Repeater {
    fn stop(&mut self) {
        if let (Some(id), Some(w)) = (self.id.take(), web_sys::window()) {
            w.clear_interval_with_handle(id);
        }
        self.cb = None;
    }
}

/// Tombol nudge: sekali saat ditekan, berulang setelah 350 ms ditahan; Enter/Spasi sekali.
fn nudge_btn(
    label: &'static str,
    aria: &'static str,
    act: impl Fn() + Clone + 'static,
) -> impl IntoView {
    let rep = StoredValue::new_local(Repeater::default());
    let stop = move || rep.update_value(Repeater::stop);
    let down = {
        let act = act.clone();
        move |ev: web_sys::PointerEvent| {
            if ev.button() != 0 {
                return;
            }
            act();
            rep.update_value(|r| {
                r.stop();
                let Some(win) = web_sys::window() else { return };
                let t0 = js_sys::Date::now();
                let act = act.clone();
                let cb = Closure::<dyn FnMut()>::new(move || {
                    if js_sys::Date::now() - t0 > REPEAT_DELAY_MS {
                        act();
                    }
                });
                r.id = win
                    .set_interval_with_callback_and_timeout_and_arguments_0(
                        cb.as_ref().unchecked_ref(),
                        REPEAT_EVERY_MS,
                    )
                    .ok();
                r.cb = Some(cb);
            });
        }
    };
    on_cleanup(move || rep.update_value(Repeater::stop));
    view! {
        <button
            type="button"
            class="btn small nudge"
            aria-label=aria
            on:pointerdown=down
            on:pointerup=move |_| stop()
            on:pointerleave=move |_| stop()
            on:pointercancel=move |_| stop()
            on:keydown=move |ev| {
                if ev.key() == "Enter" || ev.key() == " " {
                    ev.prevent_default();
                    if !ev.repeat() {
                        act();
                    }
                }
            }
        >
            {label}
        </button>
    }
}

/// Akses ke state panggung dan cermin reaktif kalibrasi untuk panel.
#[derive(Clone, Copy)]
struct Editor {
    shared: StoredValue<Shared, LocalStorage>,
    snap: RwSignal<Calibration>,
}

impl Editor {
    fn with<R>(&self, f: impl FnOnce(&mut Rt) -> R) -> Option<R> {
        self.shared.with_value(|s| s.borrow_mut().as_mut().map(f))
    }

    /// Terapkan perubahan (dijepit dan disimpan oleh `Rt`), lalu perbarui cermin.
    fn edit<R>(&self, f: impl FnOnce(&mut Calibration, f64, f64) -> R) -> Option<R> {
        let mut out = None;
        let cal = self.with(|rt| rt.edit_cal(|c, w, h| out = Some(f(c, w, h))))?;
        self.snap.set(cal);
        out
    }

    fn sync(&self) {
        if let Some(c) = self.with(|rt| rt.cal_snapshot()) {
            self.snap.set(c);
        }
    }
}

fn parse(ev: &web_sys::Event) -> Option<f64> {
    event_target_value(ev)
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

#[component]
pub fn CalibPanel(
    shared: Shared,
    open: RwSignal<bool>,
    per_tine: RwSignal<bool>,
    selected: RwSignal<Option<usize>>,
    cal_tick: RwSignal<u32>,
    song_keys: RwSignal<u8>,
) -> impl IntoView {
    let ed = Editor {
        shared: StoredValue::new_local(shared),
        snap: RwSignal::new(Calibration::default_for(
            800.0,
            300.0,
            song_keys.get_untracked(),
        )),
    };
    let snap = ed.snap;
    let mini = RwSignal::new(false);
    let mm_open = RwSignal::new(false);
    let mm_msg = RwSignal::new(String::new());

    Effect::new(move |_| {
        cal_tick.track();
        if open.get() {
            ed.sync();
        } else {
            mm_msg.set(String::new());
        }
    });

    let nudge_main = move |kind: Nudge, dir: i32| {
        move || {
            ed.edit(|c, _, h| calib_ops::nudge(c, kind, dir, h));
        }
    };
    let nudge_sel = move |dir: i32| {
        move || {
            if let Some(i) = selected.get_untracked() {
                ed.edit(|c, _, _| calib_ops::nudge_tine(c, i, dir));
            }
        }
    };

    let on_keys = move |ev| {
        let Ok(k) = event_target_value(&ev).parse::<u8>() else {
            return;
        };
        if let Some(c) = ed.with(|rt| rt.switch_keys(k)) {
            selected.set(None);
            snap.set(c);
        }
    };
    let on_tw = move |ev| {
        if let Some(v) = parse(&ev) {
            ed.edit(|c, _, _| c.tw = v.clamp(30.0, 100.0));
        }
    };
    let on_ppb = move |ev| {
        if let Some(v) = parse(&ev) {
            ed.edit(|c, _, _| c.ppb = v.clamp(40.0, 240.0));
        }
    };
    let on_flip = move |_| {
        ed.edit(|c, _, _| c.flip = !c.flip);
    };
    let on_ppm = move |ev| {
        if let Some(v) = parse(&ev) {
            ed.edit(|c, _, _| c.ppm = v.clamp(2.0, 14.0));
        }
    };
    // Masukan mm: angka > 0, selain itu tampilan dikembalikan ke nilai tersimpan.
    let on_mm_tot = move |ev| {
        mm_msg.set(String::new());
        match parse(&ev).filter(|&v| v > 0.0) {
            Some(v) => {
                ed.edit(|c, _, _| c.mm_tot = v);
            }
            None => snap.set(snap.get_untracked()),
        }
    };
    let on_mm_tine = move |ev| {
        mm_msg.set(String::new());
        match parse(&ev).filter(|&v| v > 0.0) {
            Some(v) => {
                ed.edit(|c, _, _| c.mm_tine = v);
            }
            None => snap.set(snap.get_untracked()),
        }
    };
    let on_apply = move |_| {
        let ok = ed.edit(|c, _, _| c.apply_mm()).unwrap_or(false);
        mm_msg.set(if ok {
            String::new()
        } else {
            "Isi lebar total dan lebar 1 bilah dengan angka > 0; lebar total harus lebih besar dari lebar 1 bilah.".to_string()
        });
    };
    let on_reset = move |_| {
        ed.edit(|c, w, h| *c = calib_ops::reset_keep_keys(c, w, h));
        mm_msg.set(String::new());
    };
    let on_zero = move |_| {
        ed.edit(|c, _, _| calib_ops::zero_tines(c));
    };
    let on_done = move |_| {
        per_tine.set(false);
        open.set(false);
    };

    let sel_text = move || match selected.get() {
        Some(i) => {
            let k = snap.get().keys;
            let name = layout(k)
                .and_then(|l| l.get(i))
                .map_or(String::new(), |t| format!(" (nada {})", t.digit));
            let dx = snap.get().tine_dx.get(i).copied().unwrap_or(0.0);
            format!("Bilah {}{name}: {dx:+} px", i + 1)
        }
        None => "Ketuk sebuah jalur di layar".to_string(),
    };

    view! {
        <div
            class="calcard"
            class:hidden=move || !(open.get() && mm_open.get() && !mini.get())
            style=move || {
                let ppm = snap.get().ppm;
                format!("width:{}px;height:{}px", 85.6 * ppm, 53.98 * ppm)
            }
        >
            "Tempel kartu ATM/KTP di sini" <br/> "lalu samakan ukurannya"
        </div>
        <section class="calp" class:hidden=move || !open.get() class:min=move || mini.get()>
            <div class="top">
                <h2>"Kalibrasi"</h2>
                <button type="button" class="btn small" on:click=move |_| mini.update(|m| *m = !*m)>
                    {move || if mini.get() { "Buka" } else { "Kecilkan" }}
                </button>
            </div>
            <div class="body">
                <p>
                    "Letakkan HP di belakang kalimba. Geser di layar untuk memindah bilah. Tarik bulatan kuning kiri/kanan sampai tiap jalur pas di belakang bilah aslinya. Garis putih = ujung bilah tempat dipetik."
                </p>
                <div class="row">
                    <span>"Jumlah bilah"</span>
                    <select prop:value=move || snap.get().keys.to_string() on:change=on_keys>
                        <option value="17">"17 bilah"</option>
                        <option value="10">"10 bilah"</option>
                    </select>
                </div>
                <p class="note" class:hidden=move || snap.get().keys == song_keys.get()>
                    {move || format!("Lagu ini untuk {} bilah", song_keys.get())}
                </p>
                <div class="row">
                    <span>"Lebar total"</span>
                    {nudge_btn("−", "Kurangi lebar total", nudge_main(Nudge::Width, -1))}
                    {nudge_btn("+", "Tambah lebar total", nudge_main(Nudge::Width, 1))}
                </div>
                <div class="row">
                    <span>"Geser"</span>
                    {nudge_btn("←", "Geser ke kiri", nudge_main(Nudge::Shift, -1))}
                    {nudge_btn("→", "Geser ke kanan", nudge_main(Nudge::Shift, 1))}
                </div>
                <div class="row">
                    <span>"Garis petik"</span>
                    {nudge_btn("↑", "Garis petik naik", nudge_main(Nudge::Line, 1))}
                    {nudge_btn("↓", "Garis petik turun", nudge_main(Nudge::Line, -1))}
                </div>
                <div class="row">
                    <span>"Lebar bilah"</span>
                    <input
                        type="range" min="30" max="100"
                        prop:value=move || snap.get().tw.to_string()
                        on:input=on_tw
                    />
                </div>
                <div class="row">
                    <span>"Jarak not"</span>
                    <input
                        type="range" min="40" max="240"
                        prop:value=move || snap.get().ppb.to_string()
                        on:input=on_ppb
                    />
                </div>
                <div class="row">
                    <span>"Urutan"</span>
                    <button type="button" class="btn small" class:on=move || snap.get().flip on:click=on_flip>
                        "Balik kiri–kanan"
                    </button>
                </div>
                <div class="row">
                    <span>"Per bilah"</span>
                    <button
                        type="button" class="btn small"
                        class:on=move || per_tine.get()
                        on:click=move |_| per_tine.update(|p| *p = !*p)
                    >
                        "Atur per bilah"
                    </button>
                    <button type="button" class="btn small" on:click=on_zero>"Nol-kan per bilah"</button>
                </div>
                <div class="row" class:hidden=move || !per_tine.get()>
                    <span class="sel">{sel_text}</span>
                    {nudge_btn("←", "Geser bilah terpilih ke kiri", nudge_sel(-1))}
                    {nudge_btn("→", "Geser bilah terpilih ke kanan", nudge_sel(1))}
                </div>
                <details on:toggle=move |ev| {
                    mm_open.set(
                        ev.target()
                            .and_then(|t| t.dyn_into::<web_sys::HtmlDetailsElement>().ok())
                            .is_some_and(|d| d.open()),
                    );
                }>
                    <summary>"Ukuran asli (mm)"</summary>
                    <p>"1. Tempel kartu ATM/KTP di kotak kuning, geser slider sampai ukurannya sama persis."</p>
                    <div class="row">
                        <span>"Takar layar"</span>
                        <input
                            type="range" min="2" max="14" step="0.01"
                            prop:value=move || snap.get().ppm.to_string()
                            on:input=on_ppm
                        />
                    </div>
                    <p>"2. Ukur kalimbamu pakai penggaris."</p>
                    <div class="row">
                        <span>"Tepi kiri → kanan"</span>
                        <input
                            type="number" min="20" max="400" step="0.5"
                            prop:value=move || snap.get().mm_tot.to_string()
                            on:change=on_mm_tot
                        />
                        " mm"
                    </div>
                    <div class="row">
                        <span>"Lebar 1 bilah"</span>
                        <input
                            type="number" min="1" max="30" step="0.5"
                            prop:value=move || snap.get().mm_tine.to_string()
                            on:change=on_mm_tine
                        />
                        " mm"
                    </div>
                    <p class="hint">"Tepi kiri bilah paling kiri sampai tepi kanan bilah paling kanan."</p>
                    <div class="row">
                        <button type="button" class="btn small" on:click=on_apply>"Terapkan ukuran"</button>
                    </div>
                    <p class="note">{move || mm_msg.get()}</p>
                </details>
                <div class="acts">
                    <button type="button" class="btn small" on:click=on_reset>"Reset"</button>
                    <button type="button" class="btn small on" on:click=on_done>"Selesai"</button>
                </div>
            </div>
        </section>
    }
}
