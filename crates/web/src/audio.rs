//! Synth kalimba (WebAudio): sinus ×1, ×2,76 (0,12), ×5,4 (0,05); attack 5 ms, decay eksponensial 1,8 s.

use std::{cell::Cell, rc::Rc};

use kalitune_core::layout::freq;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{AudioContext, AudioContextState, HtmlAudioElement, OscillatorType};

pub struct Synth {
    ctx: AudioContext,
}

impl Synth {
    /// Buat AudioContext; panggil dari gestur pengguna. `None` jika tak didukung.
    pub fn new() -> Option<Synth> {
        let ctx = AudioContext::new().ok()?;
        let s = Synth { ctx };
        s.resume();
        Some(s)
    }

    /// Lanjutkan konteks jika ditangguhkan browser.
    pub fn resume(&self) {
        if self.ctx.state() == AudioContextState::Suspended {
            let _ = self.ctx.resume();
        }
    }

    pub fn pluck(&self, pitch: u8) {
        self.resume();
        let _ = self.try_pluck(pitch);
    }

    fn try_pluck(&self, pitch: u8) -> Result<(), wasm_bindgen::JsValue> {
        let a = &self.ctx;
        let f = freq(pitch);
        let t = a.current_time();
        let g = a.create_gain()?;
        let p = g.gain();
        p.set_value_at_time(0.0001, t)?;
        p.exponential_ramp_to_value_at_time(0.32, t + 0.005)?;
        p.exponential_ramp_to_value_at_time(0.0001, t + 1.8)?;
        g.connect_with_audio_node(&a.destination())?;
        for (mult, gain) in [(1.0, 1.0), (2.76, 0.12), (5.4, 0.05)] {
            let o = a.create_oscillator()?;
            o.set_type(OscillatorType::Sine);
            o.frequency().set_value((f * mult) as f32);
            let og = a.create_gain()?;
            og.gain().set_value(gain);
            o.connect_with_audio_node(&og)?;
            og.connect_with_audio_node(&g)?;
            o.start_with_when(t)?;
            o.stop_with_when(t + 1.9)?;
        }
        Ok(())
    }
}

impl Drop for Synth {
    /// Lepas AudioContext; browser membatasi jumlah konteks yang hidup.
    fn drop(&mut self) {
        let _ = self.ctx.close();
    }
}

/// Iringan audio (satu `HtmlAudioElement` per halaman). Pemilik harus menjatuhkannya saat halaman
/// ditinggalkan: `Drop` menjeda dan melepas sumber.
pub struct Backing {
    el: HtmlAudioElement,
    failed: Rc<Cell<bool>>,
    /// `play()` ditolak browser (autoplay): berhenti mencoba sampai gestur pengguna berikutnya.
    blocked: Rc<Cell<bool>>,
    /// Elemen sudah "dibuka" lewat `play()` dari gestur pengguna.
    unlocked: Cell<bool>,
    _on_error: Closure<dyn FnMut(web_sys::Event)>,
    /// Penangan penolakan `play()`. Sengaja dibocorkan (`Box::leak`): promise bisa menolak setelah `Backing`
    /// dibuang; closure hanya menyentuh `Rc` miliknya sendiri.
    on_reject: &'static Closure<dyn FnMut(JsValue)>,
}

impl Backing {
    /// Mulai memuat `url`; galat pemuatan (404, format) tercatat di `failed()`.
    pub fn load(url: &str) -> Option<Backing> {
        let el = HtmlAudioElement::new_with_src(url).ok()?;
        el.set_preload("auto");
        // Tempo diubah tanpa mengubah nada.
        for k in [
            "preservesPitch",
            "webkitPreservesPitch",
            "mozPreservesPitch",
        ] {
            let _ = js_sys::Reflect::set(&el, &JsValue::from_str(k), &JsValue::TRUE);
        }
        let failed = Rc::new(Cell::new(false));
        let f2 = failed.clone();
        let on_error = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| f2.set(true));
        let _ = el.add_event_listener_with_callback("error", on_error.as_ref().unchecked_ref());
        let blocked = Rc::new(Cell::new(false));
        let b2 = blocked.clone();
        let reject = Closure::<dyn FnMut(JsValue)>::new(move |err: JsValue| {
            let name = js_sys::Reflect::get(&err, &JsValue::from_str("name"))
                .ok()
                .and_then(|v| v.as_string());
            if name.as_deref() == Some("NotAllowedError") {
                b2.set(true);
            }
        });
        let on_reject: &'static Closure<dyn FnMut(JsValue)> = Box::leak(Box::new(reject));
        Some(Backing {
            el,
            failed,
            blocked,
            unlocked: Cell::new(false),
            _on_error: on_error,
            on_reject,
        })
    }

    pub fn failed(&self) -> bool {
        self.failed.get()
    }

    pub fn blocked(&self) -> bool {
        self.blocked.get()
    }

    /// Dipanggil sinkron dari gestur pengguna: izinkan percobaan `play()` lagi dan, sekali,
    /// buka elemen (iOS) dengan `play()` lalu `pause()` supaya mulai menyangga data.
    pub fn gesture(&self) {
        self.blocked.set(false);
        if !self.unlocked.replace(true) && self.el.paused() {
            self.play();
            let _ = self.el.pause();
        }
    }

    /// Metadata audio sudah terbaca (`HAVE_METADATA` atau lebih) sehingga `seek_sec` pasti berlaku.
    pub fn has_metadata(&self) -> bool {
        !self.failed.get() && self.el.ready_state() >= 1
    }

    /// Cukup data untuk menjadi jam (atau sedang seek, saat `currentTime` sudah di tujuan).
    pub fn ready(&self) -> bool {
        !self.failed.get() && (self.el.ready_state() >= 3 || self.el.seeking())
    }

    /// URL sumber aktif pada elemen audio (untuk diagnostik `?debug=1`).
    pub fn src(&self) -> String {
        self.el.src()
    }

    pub fn play(&self) {
        if let Ok(p) = self.el.play() {
            let _ = p.catch(self.on_reject);
        }
    }

    pub fn pause(&self) {
        if !self.el.paused() {
            let _ = self.el.pause();
        }
    }

    pub fn paused(&self) -> bool {
        self.el.paused()
    }

    pub fn set_rate(&self, speed: f64) {
        if (self.el.playback_rate() - speed).abs() > 1e-6 {
            self.el.set_playback_rate(speed);
        }
    }

    pub fn set_volume(&self, percent: u32) {
        self.el.set_volume(f64::from(percent.min(100)) / 100.0);
    }

    pub fn seek_sec(&self, t: f64) {
        self.el.set_current_time(t.max(0.0));
    }

    pub fn time_sec(&self) -> f64 {
        self.el.current_time()
    }

    /// Durasi bila sudah diketahui.
    pub fn duration(&self) -> Option<f64> {
        Some(self.el.duration()).filter(|d| d.is_finite() && *d > 0.0)
    }
}

impl Drop for Backing {
    fn drop(&mut self) {
        let _ = self.el.pause();
        let _ = self
            .el
            .remove_event_listener_with_callback("error", self._on_error.as_ref().unchecked_ref());
        let _ = self.el.remove_attribute("src");
        self.el.load();
    }
}
