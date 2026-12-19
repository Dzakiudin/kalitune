//! Synth kalimba (WebAudio): sinus ×1, ×2,76 (0,12), ×5,4 (0,05); attack 5 ms, decay eksponensial 1,8 s.

use kalitune_core::layout::freq;
use web_sys::{AudioContext, AudioContextState, OscillatorType};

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
