//! Pendengar SSE `/api/events` untuk halaman HP (`/` dan `/latihan/:id`).
//! Bagian murni (`LiveEvent`, `parse_event`, dan pembantu rute/reload) dikompilasi di host
//! agar bisa diuji lewat `cargo test`; bagian `EventSource` khusus `wasm32`.

use serde::Deserialize;

/// Pesan yang ditampilkan di daftar lagu saat lagu yang sedang dilatih dihapus di laptop.
pub const MSG_DELETED_ON_LAPTOP: &str = "Lagu ini dihapus di laptop.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveEvent {
    Open(String),
    Changed(String, u64),
    Deleted(String),
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum WireEvent {
    Open { id: String },
    Changed { id: String, rev: u64 },
    Deleted { id: String },
}

/// Urai payload JSON satu pesan `data:` dari SSE `/api/events`.
pub fn parse_event(data: &str) -> Option<LiveEvent> {
    let ev: WireEvent = serde_json::from_str(data).ok()?;
    match ev {
        WireEvent::Open { id } if !id.is_empty() => Some(LiveEvent::Open(id)),
        WireEvent::Changed { id, rev } if !id.is_empty() => Some(LiveEvent::Changed(id, rev)),
        WireEvent::Deleted { id } if !id.is_empty() => Some(LiveEvent::Deleted(id)),
        _ => None,
    }
}

/// Benar untuk rute Studio (`/studio` atau `/studio/...`); pendengar SSE tidak dipasang di sana.
pub fn is_studio_path(pathname: &str) -> bool {
    pathname == "/studio" || pathname.starts_with("/studio/")
}

/// Ekstrak ID lagu bila rute saat ini adalah `/latihan/<id>`.
pub fn practice_song_id(pathname: &str) -> Option<&str> {
    let rest = pathname.strip_prefix("/latihan/")?;
    let id = rest.trim_end_matches('/');
    (!id.is_empty() && !id.contains('/')).then_some(id)
}

/// Apakah revisi masuk perlu memicu muat ulang. `None` (mis. `Open` atau reconnect) selalu cek.
pub fn should_reload_rev(current_rev: u64, incoming_rev: Option<u64>) -> bool {
    match incoming_rev {
        Some(rev) => rev > current_rev,
        None => true,
    }
}

/// Jepit posisi ketukan ke panjang lagu baru (lead-in negatif tetap dipertahankan).
pub fn clamp_beat_for_reload(beat: f64, new_len: f64) -> f64 {
    if !beat.is_finite() {
        return 0.0;
    }
    let max_beat = if new_len.is_finite() {
        new_len.max(0.0)
    } else {
        0.0
    };
    beat.min(max_beat)
}

/// Pertahankan penanda loop A-B bila masih dalam panjang lagu baru; selain itu hapus keduanya.
pub fn retain_loop_for_len(
    a: Option<f64>,
    b: Option<f64>,
    new_len: f64,
) -> (Option<f64>, Option<f64>) {
    let max_beat = if new_len.is_finite() {
        new_len.max(0.0)
    } else {
        0.0
    };
    let ok = |v: Option<f64>| v.is_none_or(|x| x.is_finite() && x >= 0.0 && x <= max_beat);
    if ok(a) && ok(b) { (a, b) } else { (None, None) }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use std::{cell::Cell, rc::Rc};

    use leptos::prelude::*;
    use leptos_router::hooks::{use_location, use_navigate};
    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{Event, EventSource, EventTarget, MessageEvent};

    use super::{LiveEvent, MSG_DELETED_ON_LAPTOP, is_studio_path, parse_event, practice_song_id};
    use crate::api;

    /// Alasan permintaan muat ulang lagu pada halaman latihan aktif.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ReloadKind {
        /// Event `changed` dengan nomor revisi dari server.
        Changed(u64),
        /// Event `open` untuk lagu yang sedang dibuka.
        Open,
        /// `EventSource` tersambung ulang setelah galat.
        Reconnect,
    }

    /// Permintaan muat ulang lagu untuk `PracticeView` / `PracticePage`.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SongReload {
        pub seq: u64,
        /// `Some(id)` untuk event lagu tertentu; `None` untuk sinkron ulang semua lagu aktif.
        pub id: Option<String>,
        pub kind: ReloadKind,
    }

    /// Konteks bersama antara `LiveListener`, daftar lagu (`/`), dan halaman latihan (`/latihan/:id`).
    #[derive(Clone, Copy)]
    pub struct LiveCtx {
        pub list_tick: RwSignal<u32>,
        pub list_notice: RwSignal<Option<String>>,
        pub song_reload: RwSignal<Option<SongReload>>,
        next_seq: StoredValue<u64>,
    }

    impl LiveCtx {
        pub fn new() -> Self {
            LiveCtx {
                list_tick: RwSignal::new(0),
                list_notice: RwSignal::new(None),
                song_reload: RwSignal::new(None),
                next_seq: StoredValue::new(0),
            }
        }

        pub fn bump_list(&self) {
            self.list_tick.update(|n| *n = n.wrapping_add(1));
        }

        pub fn trigger_reload(&self, id: Option<String>, kind: ReloadKind) {
            let mut seq = 0;
            self.next_seq.update_value(|n| {
                *n = n.wrapping_add(1);
                seq = *n;
            });
            self.song_reload.set(Some(SongReload { seq, id, kind }));
        }
    }

    /// Pendengar event RAII (pola yang sama dengan `Listener`/`WindowListener`).
    struct EventListener {
        target: EventTarget,
        name: &'static str,
        cb: Closure<dyn FnMut(Event)>,
    }

    impl EventListener {
        fn add(
            target: EventTarget,
            name: &'static str,
            f: impl FnMut(Event) + 'static,
        ) -> EventListener {
            let cb = Closure::<dyn FnMut(Event)>::new(f);
            if let Err(e) =
                target.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref())
            {
                leptos::logging::error!("gagal pasang listener SSE {name}: {e:?}");
            }
            EventListener { target, name, cb }
        }
    }

    impl Drop for EventListener {
        fn drop(&mut self) {
            let _ = self
                .target
                .remove_event_listener_with_callback(self.name, self.cb.as_ref().unchecked_ref());
        }
    }

    /// Koneksi `EventSource` RAII: melepas semua listener dan menutup koneksi saat dibuang.
    struct LiveConnection {
        source: EventSource,
        listeners: Vec<EventListener>,
    }

    impl Drop for LiveConnection {
        fn drop(&mut self) {
            self.listeners.clear();
            self.source.close();
        }
    }

    fn connect(
        live: LiveCtx,
        location: leptos_router::location::Location,
        navigate: impl Fn(&str, leptos_router::NavigateOptions) + Clone + 'static,
    ) -> Option<LiveConnection> {
        let source = match EventSource::new("/api/events") {
            Ok(es) => es,
            Err(e) => {
                leptos::logging::error!("gagal membuka EventSource /api/events: {e:?}");
                return None;
            }
        };
        let target: EventTarget = source.clone().into();
        let had_error = Rc::new(Cell::new(false));

        let on_error = {
            let had_error = had_error.clone();
            EventListener::add(target.clone(), "error", move |_| {
                had_error.set(true);
            })
        };

        let on_open = {
            let had_error = had_error.clone();
            let location = location.clone();
            EventListener::add(target.clone(), "open", move |_| {
                if had_error.replace(false) {
                    let path = location.pathname.get_untracked();
                    if is_studio_path(&path) {
                        return;
                    }
                    if practice_song_id(&path).is_some() {
                        live.trigger_reload(None, ReloadKind::Reconnect);
                    } else if path == "/" {
                        live.bump_list();
                    }
                }
            })
        };

        let on_message = {
            EventListener::add(target, "message", move |ev| {
                let Ok(msg) = ev.dyn_into::<MessageEvent>() else {
                    return;
                };
                let Some(text) = msg.data().as_string() else {
                    return;
                };
                let Some(event) = parse_event(&text) else {
                    return;
                };
                let path = location.pathname.get_untracked();
                if is_studio_path(&path) {
                    return;
                }
                let current_id = practice_song_id(&path).map(str::to_string);
                match event {
                    LiveEvent::Open(id) => {
                        if current_id.as_deref() == Some(id.as_str()) {
                            live.trigger_reload(Some(id), ReloadKind::Open);
                        } else {
                            let dest = format!("/latihan/{}", api::encode_id(&id));
                            navigate(&dest, Default::default());
                        }
                    }
                    LiveEvent::Changed(id, rev) => {
                        if current_id.as_deref() == Some(id.as_str()) {
                            live.trigger_reload(Some(id), ReloadKind::Changed(rev));
                        } else if path == "/" {
                            live.bump_list();
                        }
                    }
                    LiveEvent::Deleted(id) => {
                        if current_id.as_deref() == Some(id.as_str()) {
                            live.list_notice
                                .set(Some(MSG_DELETED_ON_LAPTOP.to_string()));
                            live.bump_list();
                            navigate("/", Default::default());
                        } else if path == "/" {
                            live.bump_list();
                        }
                    }
                }
            })
        };

        Some(LiveConnection {
            source,
            listeners: vec![on_error, on_open, on_message],
        })
    }

    /// Pendengar SSE yang dipasang sekali di `App` untuk rute non-Studio.
    #[component]
    pub fn LiveListener() -> impl IntoView {
        let live = expect_context::<LiveCtx>();
        let location = use_location();
        let navigate = use_navigate();
        let conn = StoredValue::new_local(connect(live, location, navigate));
        on_cleanup(move || {
            conn.update_value(|c| {
                c.take();
            });
        });
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm::{LiveCtx, LiveListener, ReloadKind};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_open() {
        assert_eq!(
            parse_event(r#"{"type":"open","id":"twinkle"}"#),
            Some(LiveEvent::Open("twinkle".into()))
        );
    }

    #[test]
    fn parse_changed_rev() {
        assert_eq!(
            parse_event(r#"{"type":"changed","id":"twinkle","rev":7}"#),
            Some(LiveEvent::Changed("twinkle".into(), 7))
        );
    }

    #[test]
    fn parse_deleted() {
        assert_eq!(
            parse_event(r#"{"type":"deleted","id":"twinkle"}"#),
            Some(LiveEvent::Deleted("twinkle".into()))
        );
    }

    #[test]
    fn parse_garbage_is_none() {
        assert_eq!(parse_event(""), None);
        assert_eq!(parse_event("not json"), None);
        assert_eq!(parse_event("{}"), None);
        assert_eq!(parse_event(r#"{"type":"unknown","id":"a"}"#), None);
        assert_eq!(parse_event(r#"{"type":"changed","id":"a"}"#), None);
        assert_eq!(
            parse_event(r#"{"type":"changed","id":"a","rev":"bad"}"#),
            None
        );
        assert_eq!(parse_event(r#"{"type":"open","id":""}"#), None);
        assert_eq!(parse_event(r#"{"type":"deleted","id":""}"#), None);
    }

    #[test]
    fn studio_and_practice_paths() {
        assert!(is_studio_path("/studio"));
        assert!(is_studio_path("/studio/"));
        assert!(is_studio_path("/studio/twinkle"));
        assert!(!is_studio_path("/"));
        assert!(!is_studio_path("/latihan/twinkle"));
        assert!(!is_studio_path("/studio-x"));

        assert_eq!(practice_song_id("/latihan/twinkle"), Some("twinkle"));
        assert_eq!(practice_song_id("/latihan/lagu-1/"), Some("lagu-1"));
        assert_eq!(practice_song_id("/latihan/"), None);
        assert_eq!(practice_song_id("/latihan/a/b"), None);
        assert_eq!(practice_song_id("/"), None);
        assert_eq!(practice_song_id("/studio/twinkle"), None);
    }

    #[test]
    fn rev_gating_and_reload_clamping() {
        assert!(!should_reload_rev(5, Some(5)));
        assert!(!should_reload_rev(5, Some(4)));
        assert!(should_reload_rev(5, Some(6)));
        assert!(should_reload_rev(5, None));

        assert_eq!(clamp_beat_for_reload(10.0, 6.0), 6.0);
        assert_eq!(clamp_beat_for_reload(3.0, 6.0), 3.0);
        assert_eq!(clamp_beat_for_reload(-2.5, 6.0), -2.5);
        assert_eq!(clamp_beat_for_reload(-2.5, 0.0), -2.5);
        assert_eq!(clamp_beat_for_reload(f64::NAN, 6.0), 0.0);

        assert_eq!(
            retain_loop_for_len(Some(2.0), Some(6.0), 8.0),
            (Some(2.0), Some(6.0))
        );
        assert_eq!(
            retain_loop_for_len(Some(2.0), Some(6.0), 6.0),
            (Some(2.0), Some(6.0))
        );
        assert_eq!(retain_loop_for_len(Some(2.0), Some(6.0), 4.0), (None, None));
        assert_eq!(retain_loop_for_len(Some(5.0), None, 4.0), (None, None));
        assert_eq!(retain_loop_for_len(None, None, 4.0), (None, None));
    }
}
