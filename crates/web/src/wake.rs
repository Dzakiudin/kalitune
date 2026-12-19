//! Jaga layar tetap menyala: video senyap kecil yang diputar berulang. Alamat LAN memakai
//! HTTP sehingga Wake Lock API tidak tersedia. `keep_awake(true)` harus dipanggil dari gestur pengguna.

use std::cell::RefCell;

use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::HtmlVideoElement;

/// Video senyap 1 detik (ffmpeg, 32x32 hitam, tanpa audio) sebagai data URI: tak bergantung pada
/// dukungan Range server.
const SILENCE_WEBM: &str = include_str!("../assets/silence.webm.b64");
const SILENCE_MP4: &str = include_str!("../assets/silence.mp4.b64");

thread_local! {
    static VIDEO: RefCell<Option<HtmlVideoElement>> = const { RefCell::new(None) };
    static SWALLOW: Closure<dyn FnMut(JsValue)> = Closure::new(|_: JsValue| {});
}

fn make_video() -> Option<HtmlVideoElement> {
    let doc = web_sys::window()?.document()?;
    let v: HtmlVideoElement = doc.create_element("video").ok()?.dyn_into().ok()?;
    v.set_muted(true);
    v.set_loop(true);
    let _ = v.set_attribute("playsinline", "");
    let _ = v.set_attribute("muted", "");
    let _ = v.set_attribute("aria-hidden", "true");
    let _ = v.set_attribute("tabindex", "-1");
    // 1 px hampir transparan di pojok: tetap "terlihat" bagi browser tetapi tak mengganggu.
    let _ = v.set_attribute(
        "style",
        "position:fixed;right:0;bottom:0;width:1px;height:1px;opacity:.02;pointer-events:none;z-index:-1",
    );
    for (src, mime) in [
        (
            format!("data:video/webm;base64,{SILENCE_WEBM}"),
            "video/webm",
        ),
        (format!("data:video/mp4;base64,{SILENCE_MP4}"), "video/mp4"),
    ] {
        let s = doc.create_element("source").ok()?;
        let _ = s.set_attribute("src", &src);
        let _ = s.set_attribute("type", mime);
        let _ = v.append_child(&s);
    }
    doc.body()?.append_child(&v).ok()?;
    Some(v)
}

/// Nyalakan (putar video senyap) atau matikan (hentikan dan lepas elemennya).
pub fn keep_awake(on: bool) {
    VIDEO.with(|cell| {
        let mut slot = cell.borrow_mut();
        if on {
            if slot.is_none() {
                *slot = make_video();
            }
            if let Some(v) = slot.as_ref()
                && v.paused()
                && let Ok(p) = v.play()
            {
                SWALLOW.with(|s| {
                    let _ = p.catch(s);
                });
            }
        } else if let Some(v) = slot.take() {
            let _ = v.pause();
            v.remove();
        }
    });
}
