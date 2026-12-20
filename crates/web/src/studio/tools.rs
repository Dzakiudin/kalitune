//! Alat lagu di panel kanan editor Studio (tempo, ketuk tempo, offset, transposisi,
//! kuantisasi, ekspor/impor tab, penanda bagian, dan pengelolaan iringan).
//! Logika murni seperti `tap_bpm` bebas dari `web-sys` sehingga diuji langsung di host.

use kalitune_core::song::Note;

use crate::i18n::{Fmt, Lang};

/// Batas jeda antar ketukan (ms): lebih dari 2 detik memulai ulang hitungan.
const TAP_MAX_GAP_MS: f64 = 2000.0;

/// Jumlah maksimal selang ketukan terakhir yang dirata-rata (8 ketukan = 7 selang).
const TAP_MAX_INTERVALS: usize = 7;

/// Hitung tempo (BPM) dari daftar stempel waktu ketukan dalam milidetik.
///
/// Mengambil rata-rata selang ketukan terakhir (maksimal 8 ketukan terakhir / 7 selang),
/// mengabaikan ketukan sebelum jeda lebih dari 2 detik, membulatkan ke 0,1 BPM,
/// dan menjepit hasil ke rentang `20.0..=300.0`. Mengembalikan `None` jika ketukan
/// yang valid kurang dari 2.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn tap_bpm(times_ms: &[f64]) -> Option<f64> {
    if times_ms.len() < 2 {
        return None;
    }
    let last = *times_ms.last()?;
    if !last.is_finite() {
        return None;
    }

    let mut sum = 0.0f64;
    let mut count = 0usize;
    let mut i = times_ms.len() - 1;
    while i > 0 && count < TAP_MAX_INTERVALS {
        let cur = times_ms[i];
        let prev = times_ms[i - 1];
        let dt = cur - prev;
        if !prev.is_finite() || !dt.is_finite() || dt <= 0.0 || dt > TAP_MAX_GAP_MS {
            break;
        }
        sum += dt;
        count += 1;
        i -= 1;
    }

    if count == 0 {
        return None;
    }

    let avg_ms = sum / count as f64;
    let bpm = (60_000.0 / avg_ms).clamp(20.0, 300.0);
    Some((bpm * 10.0).round() / 10.0)
}

/// Geser posisi `beat` semua not hasil impor sebesar `offset_beat` (>= 0).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn shift_notes(notes: &mut [Note], offset_beat: f64) {
    let shift = if offset_beat.is_finite() {
        offset_beat.max(0.0)
    } else {
        0.0
    };
    for n in notes {
        n.beat = (n.beat + shift).max(0.0);
    }
}

/// Nama baku untuk penanda bagian baru.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn next_section_name(lang: Lang, existing_count: usize) -> String {
    lang.fmt(Fmt::SectionDefaultName(existing_count + 1))
}

/// Label pecahan untuk nilai grid dari `kalitune_core::transpose::GRIDS`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn grid_label(grid: f64) -> &'static str {
    if (grid - 1.0).abs() < 1e-6 {
        "1"
    } else if (grid - 0.5).abs() < 1e-6 {
        "1/2"
    } else if (grid - 0.25).abs() < 1e-6 {
        "1/4"
    } else if (grid - 0.125).abs() < 1e-6 {
        "1/8"
    } else {
        "1/16"
    }
}

/// Format angka semitone dengan tanda `+` untuk bilangan positif.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn format_semitones(s: i32) -> String {
    if s > 0 {
        format!("+{s}")
    } else {
        s.to_string()
    }
}

/// Format offset detik dengan presisi rapi (2 desimal, atau 3 bila ada milidetik ganjil).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn format_offset(sec: f64) -> String {
    if !sec.is_finite() {
        return "0.00".to_string();
    }
    let clean = (sec * 1000.0).round() / 1000.0;
    let clean = if clean.abs() < 1e-9 { 0.0 } else { clean };
    if ((clean * 100.0).round() - clean * 100.0).abs() < 1e-4 {
        format!("{clean:.2}")
    } else {
        format!("{clean:.3}")
    }
}

#[cfg(target_arch = "wasm32")]
mod ui {
    use std::{cell::RefCell, rc::Rc};

    use kalitune_core::{
        AudioKind,
        song::Section,
        tab::{parse_tab, to_tab},
        transpose::GRIDS,
    };
    use leptos::{html, prelude::*, task::spawn_local};
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{
        Blob, BlobPropertyBag, Clipboard, Event, HtmlAnchorElement, HtmlInputElement,
        KeyboardEvent, Url,
    };

    /// Jeda (ms) setelah ketukan terakhir "Ketuk tempo" sebelum BPM diterapkan sebagai satu langkah undo.
    const TAP_COMMIT_DELAY_MS: i32 = 2000;

    type TapTimerSlot = Rc<RefCell<Option<(i32, Closure<dyn FnMut()>)>>>;

    /// Penjaga RAII timer `setTimeout` untuk komitmen "Ketuk tempo" agar selalu dibersihkan saat unmount.
    struct TapTimerGuard(TapTimerSlot);

    impl TapTimerGuard {
        fn clear(&self) {
            if let Some((handle, _cb)) = self.0.borrow_mut().take()
                && let Some(win) = web_sys::window()
            {
                win.clear_timeout_with_handle(handle);
            }
        }
    }

    impl Drop for TapTimerGuard {
        fn drop(&mut self) {
            self.clear();
        }
    }

    use super::{
        format_offset, format_semitones, grid_label, next_section_name, shift_notes, tap_bpm,
    };
    use crate::{
        api,
        i18n::{Fmt, Lang, Str, use_lang},
        studio::{
            audio_kind_label,
            editor::{
                EditorBanner, EditorUi, SharedRt, blur_active, on_audio_replaced, schedule_draw,
                seek_playhead, sync_ui,
            },
            format_bpm, safe_file_size, validate_audio_file,
        },
    };

    #[derive(Clone, PartialEq, Eq)]
    enum TapStatus {
        TapAgain,
        Measured(String),
        Applied(String),
    }

    impl TapStatus {
        fn text(&self, lang: Lang) -> String {
            match self {
                TapStatus::TapAgain => lang.t(Str::TapAgain).to_string(),
                TapStatus::Measured(bpm) => lang.fmt(Fmt::TapMeasured(bpm)),
                TapStatus::Applied(bpm) => lang.fmt(Fmt::TapApplied(bpm)),
            }
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    struct TransposeStatus {
        snapped: usize,
        octave_moved: usize,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum QuantStatus {
        Snapped,
        AlreadyOnGrid,
    }

    #[derive(Clone, PartialEq, Eq)]
    enum ExportStatus {
        Copied,
        CopyManual,
        Downloading(String),
        DownloadFailed,
    }

    impl ExportStatus {
        fn text(&self, lang: Lang) -> String {
            match self {
                ExportStatus::Copied => lang.t(Str::TabCopied).to_string(),
                ExportStatus::CopyManual => lang.t(Str::CopyManual).to_string(),
                ExportStatus::Downloading(name) => lang.fmt(Fmt::DownloadingFile(name)),
                ExportStatus::DownloadFailed => lang.t(Str::DownloadFailed).to_string(),
            }
        }
    }

    #[derive(Clone, Copy, PartialEq)]
    enum ImportStatus {
        PasteFirst,
        NoMatch(usize),
        NoValidNotes,
        Inserted {
            count: usize,
            playhead: f64,
            skipped: usize,
        },
        Replaced {
            count: usize,
            skipped: usize,
        },
    }

    impl ImportStatus {
        fn text(&self, lang: Lang) -> String {
            match *self {
                ImportStatus::PasteFirst => lang.t(Str::PasteTabFirst).to_string(),
                ImportStatus::NoMatch(missing) => lang.fmt(Fmt::ImportNoMatch(missing)),
                ImportStatus::NoValidNotes => lang.t(Str::TabNoValidNotes).to_string(),
                ImportStatus::Inserted {
                    count,
                    playhead,
                    skipped,
                } => lang.fmt(Fmt::ImportInserted {
                    count,
                    playhead,
                    skipped,
                }),
                ImportStatus::Replaced { count, skipped } => {
                    lang.fmt(Fmt::ImportReplaced { count, skipped })
                }
            }
        }
    }

    /// Unduh teks tab sebagai file `.txt` lalu lepas object URL.
    fn download_txt(filename: &str, text: &str) -> Result<(), ()> {
        let win = web_sys::window().ok_or(())?;
        let doc = win.document().ok_or(())?;
        let parts = js_sys::Array::of1(&JsValue::from_str(text));
        let bag = BlobPropertyBag::new();
        bag.set_type("text/plain;charset=utf-8");
        let blob = Blob::new_with_str_sequence_and_options(&parts, &bag).map_err(|_| ())?;
        let url = Url::create_object_url_with_blob(&blob).map_err(|_| ())?;
        let el = doc.create_element("a").map_err(|_| ())?;
        let a: HtmlAnchorElement = el.dyn_into().map_err(|_| ())?;
        a.set_href(&url);
        a.set_download(filename);
        if let Some(body) = doc.body() {
            let _ = body.append_child(&a);
            a.click();
            let _ = body.remove_child(&a);
        } else {
            a.click();
        }
        let url_for_revoke = url.clone();
        let revoke_cb = Closure::once_into_js(move || {
            let _ = Url::revoke_object_url(&url_for_revoke);
        });
        if win
            .set_timeout_with_callback_and_timeout_and_arguments_0(revoke_cb.unchecked_ref(), 0)
            .is_err()
        {
            let _ = Url::revoke_object_url(&url);
        }
        Ok(())
    }

    fn select_export_textarea(ta_ref: &NodeRef<html::Textarea>) {
        if let Some(ta) = ta_ref.get() {
            let _ = ta.focus();
            ta.select();
        }
    }

    /// Salin teks ke papan klip; jika tidak tersedia (mis. HTTP LAN), pilih teks textarea
    /// dan tampilkan pesan salin manual.
    fn copy_text_or_fallback(
        text: String,
        ta_ref: NodeRef<html::Textarea>,
        status: RwSignal<Option<ExportStatus>>,
    ) {
        let clipboard: Option<Clipboard> = web_sys::window().and_then(|win| {
            let nav = win.navigator();
            let val = js_sys::Reflect::get(&nav, &JsValue::from_str("clipboard")).ok()?;
            if val.is_undefined() || val.is_null() {
                return None;
            }
            let has_write = js_sys::Reflect::get(&val, &JsValue::from_str("writeText"))
                .ok()
                .is_some_and(|f| f.is_function());
            if !has_write {
                return None;
            }
            val.dyn_into::<Clipboard>().ok()
        });

        let Some(clip) = clipboard else {
            select_export_textarea(&ta_ref);
            status.set(Some(ExportStatus::CopyManual));
            return;
        };

        let promise = clip.write_text(&text);
        spawn_local(async move {
            match JsFuture::from(promise).await {
                Ok(_) => status.set(Some(ExportStatus::Copied)),
                Err(_) => {
                    select_export_textarea(&ta_ref);
                    status.set(Some(ExportStatus::CopyManual));
                }
            }
        });
    }

    /// Satu baris penanda bagian yang mempertahankan fokus input saat mengetik
    /// dan hanya mencatat perubahan ke `Doc` saat `change` / `blur` / `Enter`.
    #[component]
    fn SectionRow(
        idx: usize,
        beat: f64,
        initial_name: String,
        shared_sv: StoredValue<SharedRt, LocalStorage>,
        ui: EditorUi,
    ) -> impl IntoView {
        let lang = use_lang();
        let local_name = RwSignal::new(initial_name);
        let editing = RwSignal::new(false);

        Effect::new(move |_| {
            let canonical = ui
                .sections
                .with(|list| list.get(idx).map(|s| s.name.clone()).unwrap_or_default());
            if !editing.get_untracked() && local_name.get_untracked() != canonical {
                local_name.set(canonical);
            }
        });

        let commit = move || {
            let val = local_name.get_untracked();
            let sh = shared_sv.with_value(Rc::clone);
            let changed = {
                let mut rt = sh.borrow_mut();
                let before = rt.doc.song.sections.get(idx).map(|s| s.name.clone());
                if before.as_deref() == Some(val.as_str()) {
                    false
                } else {
                    rt.doc.set_meta(|s| {
                        if let Some(target) = s.sections.get_mut(idx) {
                            target.name = val;
                        }
                    });
                    rt.edit_gen = rt.edit_gen.wrapping_add(1);
                    sync_ui(&rt, ui);
                    true
                }
            };
            if changed {
                schedule_draw(&sh);
            }
        };

        view! {
            <li class="st-sec-item">
                <button
                    type="button"
                    class="st-sec-beat st-num"
                    title=move || lang.get().t(Str::JumpToSectionTitle)
                    on:click=move |_| {
                        blur_active();
                        let sh = shared_sv.with_value(Rc::clone);
                        seek_playhead(&sh, ui, beat);
                    }
                >{format!("{beat:.2}")}</button>
                <input
                    type="text"
                    class="st-sec-name"
                    aria-label=move || lang.get().fmt(Fmt::SectionNameAria(idx + 1))
                    prop:value=move || local_name.get()
                    on:focus=move |_| editing.set(true)
                    on:input=move |ev: Event| local_name.set(event_target_value(&ev))
                    on:change=move |_| commit()
                    on:blur=move |_| {
                        editing.set(false);
                        commit();
                    }
                    on:keydown=move |ev: KeyboardEvent| {
                        if ev.key() == "Enter" {
                            ev.prevent_default();
                            commit();
                            blur_active();
                        }
                    }
                />
                <button
                    type="button"
                    class="btn small st-btn-danger st-sec-del"
                    aria-label=move || lang.get().t(Str::DeleteSectionAria)
                    on:click=move |_| {
                        blur_active();
                        let sh = shared_sv.with_value(Rc::clone);
                        {
                            let mut rt = sh.borrow_mut();
                            rt.doc.set_meta(|s| {
                                if idx < s.sections.len() {
                                    s.sections.remove(idx);
                                }
                            });
                            rt.edit_gen = rt.edit_gen.wrapping_add(1);
                            sync_ui(&rt, ui);
                        }
                        schedule_draw(&sh);
                    }
                >{move || lang.get().t(Str::Delete)}</button>
            </li>
        }
    }

    /// Panel alat kanan di editor Studio (bisa dilipat dari bilah atas).
    #[component]
    pub(in crate::studio) fn ToolsPanel(
        shared: SharedRt,
        ui: EditorUi,
        open: RwSignal<bool>,
        banner: RwSignal<Option<EditorBanner>>,
        confirm_delete_audio: RwSignal<Option<AudioKind>>,
        audio_busy: RwSignal<bool>,
        saving: RwSignal<bool>,
    ) -> impl IntoView {
        let lang = use_lang();
        // State lokal input tempo & ketuk tempo
        let bpm_input = RwSignal::new(format_bpm(ui.bpm.get_untracked()));
        let bpm_editing = RwSignal::new(false);
        let tap_times: StoredValue<Rc<RefCell<Vec<f64>>>, LocalStorage> =
            StoredValue::new_local(Rc::new(RefCell::new(Vec::new())));
        let tap_timer: StoredValue<TapTimerGuard, LocalStorage> =
            StoredValue::new_local(TapTimerGuard(Rc::new(RefCell::new(None))));
        let tap_status = RwSignal::new(Option::<TapStatus>::None);

        Effect::new(move |_| {
            let b = ui.bpm.get();
            if !bpm_editing.get_untracked() {
                bpm_input.set(format_bpm(b));
            }
        });

        // State lokal input offset
        let offset_input = RwSignal::new(format_offset(ui.offset_sec.get_untracked()));
        let offset_editing = RwSignal::new(false);
        Effect::new(move |_| {
            let off = ui.offset_sec.get();
            if !offset_editing.get_untracked() {
                offset_input.set(format_offset(off));
            }
        });

        // State lokal pesan langkah transposisi terakhir (dibersihkan saat undo/redo)
        let transpose_msg = RwSignal::new(Option::<TransposeStatus>::None);
        Effect::new(move |_| {
            let tick = ui.undo_tick.get();
            if tick > 0 {
                transpose_msg.set(None);
            }
        });

        // State lokal kuantisasi (default 1/8 = 0.125)
        let quant_grid = RwSignal::new("0.125".to_string());
        let quant_msg = RwSignal::new(Option::<QuantStatus>::None);

        // State lokal ekspor/impor tab
        let export_open = RwSignal::new(false);
        let export_text = RwSignal::new(String::new());
        let export_skipped = RwSignal::new(0usize);
        let export_status = RwSignal::new(Option::<ExportStatus>::None);
        let export_ta_ref = NodeRef::<html::Textarea>::new();

        let import_src = RwSignal::new(String::new());
        let import_msg = RwSignal::new(Option::<ImportStatus>::None);

        // Perbarui pratinjau ekspor tab otomatis bila panel ekspor sedang terbuka dan dokumen berubah.
        {
            let sh = Rc::clone(&shared);
            Effect::new(move |_| {
                ui.doc_tick.get();
                if export_open.get() {
                    let (text, skipped) = {
                        let rt = sh.borrow();
                        to_tab(&rt.doc.song.notes)
                    };
                    export_text.set(text);
                    export_skipped.set(skipped);
                }
            });
        }

        // Helper terapkan BPM baru lewat set_meta
        let apply_bpm = {
            let sh = Rc::clone(&shared);
            move |next_bpm: f64| {
                let clean = ((next_bpm.clamp(20.0, 300.0)) * 10.0).round() / 10.0;
                {
                    let mut rt = sh.borrow_mut();
                    rt.doc.set_meta(|s| s.bpm = clean);
                    rt.edit_gen = rt.edit_gen.wrapping_add(1);
                    rt.playback.on_tempo_or_offset_change();
                    sync_ui(&rt, ui);
                }
                schedule_draw(&sh);
            }
        };

        let on_bpm_input = move |ev: Event| {
            tap_timer.with_value(TapTimerGuard::clear);
            bpm_input.set(event_target_value(&ev));
        };

        let commit_bpm = {
            let apply = apply_bpm.clone();
            move || {
                tap_timer.with_value(TapTimerGuard::clear);
                let raw = bpm_input.get_untracked();
                if let Ok(v) = raw.trim().parse::<f64>()
                    && v.is_finite()
                {
                    apply(v);
                }
                bpm_input.set(format_bpm(ui.bpm.get_untracked()));
            }
        };

        let on_tap_tempo = {
            let apply = apply_bpm.clone();
            move |_| {
                blur_active();
                let Some(win) = web_sys::window() else {
                    return;
                };
                let Some(now) = win.performance().map(|p| p.now()) else {
                    return;
                };
                tap_timer.with_value(TapTimerGuard::clear);
                let computed = tap_times.with_value(|rc| {
                    let mut v = rc.borrow_mut();
                    v.push(now);
                    if v.len() > 16 {
                        let excess = v.len() - 16;
                        v.drain(0..excess);
                    }
                    tap_bpm(&v)
                });
                match computed {
                    Some(bpm) => {
                        let label = format_bpm(bpm);
                        bpm_input.set(label.clone());
                        tap_status.set(Some(TapStatus::Measured(label)));
                        // Terapkan sekali setelah jeda 2 detik agar seluruh rangkaian ketukan jadi 1 langkah undo.
                        let apply_later = apply.clone();
                        let slot = tap_timer.with_value(|g| Rc::clone(&g.0));
                        let slot_clear = Rc::clone(&slot);
                        let cb = Closure::<dyn FnMut()>::new(move || {
                            slot_clear.borrow_mut().take();
                            apply_later(bpm);
                            let applied = format_bpm(bpm);
                            bpm_input.set(format_bpm(ui.bpm.get_untracked()));
                            tap_status.set(Some(TapStatus::Applied(applied)));
                        });
                        if let Ok(handle) = win
                            .set_timeout_with_callback_and_timeout_and_arguments_0(
                                cb.as_ref().unchecked_ref(),
                                TAP_COMMIT_DELAY_MS,
                            )
                        {
                            *slot.borrow_mut() = Some((handle, cb));
                        }
                    }
                    None => {
                        tap_status.set(Some(TapStatus::TapAgain));
                    }
                }
            }
        };

        // Helper terapkan offset audio
        let apply_offset = {
            let sh = Rc::clone(&shared);
            move |next_sec: f64| {
                if !next_sec.is_finite() {
                    return;
                }
                let clean = (next_sec * 1000.0).round() / 1000.0;
                let clean = if clean.abs() < 1e-9 { 0.0 } else { clean };
                {
                    let mut rt = sh.borrow_mut();
                    rt.doc.set_meta(|s| s.offset_sec = clean);
                    rt.edit_gen = rt.edit_gen.wrapping_add(1);
                    rt.playback.on_tempo_or_offset_change();
                    sync_ui(&rt, ui);
                }
                schedule_draw(&sh);
            }
        };

        let on_offset_input = move |ev: Event| {
            offset_input.set(event_target_value(&ev));
        };

        let commit_offset = {
            let apply = apply_offset.clone();
            move || {
                let raw = offset_input.get_untracked();
                if let Ok(v) = raw.trim().parse::<f64>()
                    && v.is_finite()
                {
                    apply(v);
                }
                offset_input.set(format_offset(ui.offset_sec.get_untracked()));
            }
        };

        let nudge_offset = {
            let apply = apply_offset.clone();
            move |delta: f64| {
                blur_active();
                let next = ui.offset_sec.get_untracked() + delta;
                apply(next);
                offset_input.set(format_offset(ui.offset_sec.get_untracked()));
            }
        };

        // Total semitone hanya ditampilkan jika lagu memiliki trek audio (diambil langsung dari state `Doc` yang undo-safe).
        let track_semitones = move || -> Option<i32> {
            let tracks = ui.audio_tracks.get();
            if tracks.is_empty() {
                None
            } else {
                let chosen = ui.track_choice.get().kind();
                let track = chosen
                    .and_then(|k| tracks.iter().find(|t| t.kind == k))
                    .or_else(|| tracks.first());
                track.map(|t| i32::from(t.semitones))
            }
        };

        let do_transpose = {
            let sh = Rc::clone(&shared);
            move |delta: i32| {
                blur_active();
                if saving.get_untracked() {
                    return;
                }
                if let Some(cur) = track_semitones()
                    && ((delta < 0 && cur <= -12) || (delta > 0 && cur >= 12))
                {
                    return;
                }
                let (snapped, octave_moved) = {
                    let mut rt = sh.borrow_mut();
                    let res = rt.doc.apply_transpose(delta);
                    rt.edit_gen = rt.edit_gen.wrapping_add(1);
                    sync_ui(&rt, ui);
                    (res.snapped, res.octave_moved)
                };
                transpose_msg.set(Some(TransposeStatus {
                    snapped,
                    octave_moved,
                }));
                schedule_draw(&sh);
            }
        };

        // Kuantisasi
        let on_quantize = {
            let sh = Rc::clone(&shared);
            move |_| {
                blur_active();
                let grid = quant_grid
                    .get_untracked()
                    .parse::<f64>()
                    .ok()
                    .filter(|g| g.is_finite() && *g > 0.0)
                    .unwrap_or(0.125);
                let changed = {
                    let mut rt = sh.borrow_mut();
                    let before = rt.doc.song.notes.clone();
                    rt.doc.apply_quantize(grid);
                    let changed = rt.doc.song.notes != before;
                    if changed {
                        rt.edit_gen = rt.edit_gen.wrapping_add(1);
                        sync_ui(&rt, ui);
                    }
                    changed
                };
                if changed {
                    quant_msg.set(Some(QuantStatus::Snapped));
                    schedule_draw(&sh);
                } else {
                    quant_msg.set(Some(QuantStatus::AlreadyOnGrid));
                }
            }
        };

        // Ekspor tab
        let on_export_tab = {
            let sh = Rc::clone(&shared);
            move |_| {
                blur_active();
                let (text, skipped) = {
                    let rt = sh.borrow();
                    to_tab(&rt.doc.song.notes)
                };
                export_text.set(text);
                export_skipped.set(skipped);
                export_status.set(None);
                export_open.set(true);
            }
        };

        let on_copy_tab = move |_| {
            blur_active();
            let text = export_text.get_untracked();
            copy_text_or_fallback(text, export_ta_ref, export_status);
        };

        let on_download_tab = {
            let shared_sv = StoredValue::new_local(Rc::clone(&shared));
            move |_| {
                blur_active();
                let filename =
                    shared_sv.with_value(|sh| format!("{}.txt", sh.borrow().doc.song.id));
                let text = export_text.get_untracked();
                match download_txt(&filename, &text) {
                    Ok(()) => export_status.set(Some(ExportStatus::Downloading(filename))),
                    Err(()) => export_status.set(Some(ExportStatus::DownloadFailed)),
                }
            }
        };

        // Impor tab: ganti semua atau tambahkan di playhead
        let run_import = {
            let sh = Rc::clone(&shared);
            move |append_at_playhead: bool| {
                blur_active();
                let src = import_src.get_untracked();
                if src.trim().is_empty() {
                    import_msg.set(Some(ImportStatus::PasteFirst));
                    return;
                }
                let (keys, playhead) = {
                    let rt = sh.borrow();
                    (rt.doc.song.keys, rt.playhead)
                };
                let mut parsed = parse_tab(&src, keys);
                if parsed.notes.is_empty() {
                    if parsed.missing > 0 {
                        import_msg.set(Some(ImportStatus::NoMatch(parsed.missing)));
                    } else {
                        import_msg.set(Some(ImportStatus::NoValidNotes));
                    }
                    return;
                }
                let count = parsed.notes.len();
                let skipped = parsed.missing;
                {
                    let mut rt = sh.borrow_mut();
                    if append_at_playhead {
                        shift_notes(&mut parsed.notes, playhead);
                        let mut merged = rt.doc.song.notes.clone();
                        merged.extend(parsed.notes);
                        rt.doc.replace_notes(merged);
                    } else {
                        rt.doc.replace_notes(parsed.notes);
                    }
                    rt.edit_gen = rt.edit_gen.wrapping_add(1);
                    sync_ui(&rt, ui);
                }
                schedule_draw(&sh);
                let status = if append_at_playhead {
                    ImportStatus::Inserted {
                        count,
                        playhead,
                        skipped,
                    }
                } else {
                    ImportStatus::Replaced { count, skipped }
                };
                import_msg.set(Some(status));
            }
        };

        // Bagian: tambah di playhead
        let on_add_section = {
            let sh = Rc::clone(&shared);
            move |_| {
                blur_active();
                {
                    let mut rt = sh.borrow_mut();
                    let beat = (rt.playhead.max(0.0) * 100.0).round() / 100.0;
                    let name = next_section_name(lang.get_untracked(), rt.doc.song.sections.len());
                    rt.doc.set_meta(|s| {
                        s.sections.push(Section { beat, name });
                        s.sections.sort_by(|a, b| a.beat.total_cmp(&b.beat));
                    });
                    rt.edit_gen = rt.edit_gen.wrapping_add(1);
                    sync_ui(&rt, ui);
                }
                schedule_draw(&sh);
            }
        };

        // Iringan: unggah / ganti file audio
        let on_upload_track = {
            let sh = Rc::clone(&shared);
            move |kind: AudioKind, ev: Event| {
                let Some(input) = ev
                    .target()
                    .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
                else {
                    return;
                };
                let file = input.files().and_then(|fs| fs.get(0));
                input.set_value("");
                let Some(file) = file else {
                    return;
                };
                if audio_busy.get_untracked() || saving.get_untracked() {
                    return;
                }
                if let Err(err) =
                    validate_audio_file(&file.name(), &file.type_(), safe_file_size(file.size()))
                {
                    banner.set(Some(EditorBanner::AudioValidation(err)));
                    return;
                }
                let (song_id, rev) = {
                    let rt = sh.borrow();
                    (rt.doc.song.id.clone(), rt.doc.song.rev)
                };
                let sh_async = Rc::clone(&sh);
                audio_busy.set(true);
                banner.set(None);
                spawn_local(async move {
                    match api::upload_audio(&song_id, kind, file, Some(rev)).await {
                        Ok(saved) => {
                            let needs_shift = on_audio_replaced(&sh_async, ui, kind, saved);
                            if needs_shift {
                                banner.set(Some(EditorBanner::NewBackingNeedsShift));
                            } else {
                                banner.set(Some(EditorBanner::BackingUpdated(kind)));
                            }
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
            }
        };

        let shared_sv = StoredValue::new_local(Rc::clone(&shared));

        let at_min_transpose = move || track_semitones().is_some_and(|s| s <= -12);
        let at_max_transpose = move || track_semitones().is_some_and(|s| s >= 12);

        let on_bpm_change = {
            let f = commit_bpm.clone();
            move |_: Event| f()
        };
        let on_bpm_blur = {
            let f = commit_bpm.clone();
            move |_| {
                bpm_editing.set(false);
                f();
            }
        };
        let on_bpm_keydown = move |ev: KeyboardEvent| {
            if ev.key() == "Enter" {
                ev.prevent_default();
                commit_bpm();
                blur_active();
            }
        };

        let on_offset_change = {
            let f = commit_offset.clone();
            move |_: Event| f()
        };
        let on_offset_blur = {
            let f = commit_offset.clone();
            move |_| {
                offset_editing.set(false);
                f();
            }
        };
        let on_offset_keydown = move |ev: KeyboardEvent| {
            if ev.key() == "Enter" {
                ev.prevent_default();
                commit_offset();
                blur_active();
            }
        };

        view! {
            <aside class="st-ed-tools" class:hidden=move || !open.get() aria-label=move || lang.get().t(Str::SongToolsAria)>
                // 1. Tempo & Ketuk tempo
                <section class="st-tool-sec">
                    <h3>{move || lang.get().t(Str::Tempo)}</h3>
                    <div class="st-tool-row">
                        <label class="st-tool-inline">
                            <span>{move || lang.get().t(Str::ColBpm)}</span>
                            <input
                                type="number"
                                class="st-tool-num"
                                aria-label=move || lang.get().t(Str::TempoBpmAria)
                                min="20"
                                max="300"
                                step="0.1"
                                prop:value=move || bpm_input.get()
                                on:focus=move |_| bpm_editing.set(true)
                                on:input=on_bpm_input
                                on:change=on_bpm_change
                                on:blur=on_bpm_blur
                                on:keydown=on_bpm_keydown
                            />
                        </label>
                        <button
                            type="button"
                            class="btn small"
                            on:click=on_tap_tempo
                        >{move || lang.get().t(Str::TapTempo)}</button>
                    </div>
                    {move || tap_status.get().map(|st| view! {
                        <p class="st-tool-note">{move || st.text(lang.get())}</p>
                    })}
                </section>

                // 2. Offset audio
                <section class="st-tool-sec">
                    <h3>{move || lang.get().t(Str::AudioOffset)}</h3>
                    <div class="st-tool-row">
                        <input
                            type="number"
                            class="st-tool-num"
                            aria-label=move || lang.get().t(Str::AudioOffsetAria)
                            step="0.01"
                            prop:value=move || offset_input.get()
                            on:focus=move |_| offset_editing.set(true)
                            on:input=on_offset_input
                            on:change=on_offset_change
                            on:blur=on_offset_blur
                            on:keydown=on_offset_keydown
                        />
                        <span class="st-tool-unit">{move || lang.get().t(Str::UnitSec)}</span>
                    </div>
                    <div class="st-tool-row">
                        <button
                            type="button"
                            class="btn small"
                            on:click={
                                let f = nudge_offset.clone();
                                move |_| f(-0.01)
                            }
                        >"−10 ms"</button>
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| nudge_offset(0.01)
                        >"+10 ms"</button>
                    </div>
                </section>

                // 3. Transposisi
                <section class="st-tool-sec">
                    <h3>{move || lang.get().t(Str::Transpose)}</h3>
                    <div class="st-tool-row">
                        <button
                            type="button"
                            class="btn small"
                            aria-label=move || lang.get().t(Str::TransposeDownAria)
                            prop:disabled=move || saving.get() || at_min_transpose()
                            on:click={
                                let f = do_transpose.clone();
                                move |_| f(-1)
                            }
                        >"−1"</button>
                        {move || track_semitones().map(|s| view! {
                            <span class="st-num st-tool-semi" aria-live="polite">
                                {format!("{} st", format_semitones(s))}
                            </span>
                        })}
                        <button
                            type="button"
                            class="btn small"
                            aria-label=move || lang.get().t(Str::TransposeUpAria)
                            prop:disabled=move || saving.get() || at_max_transpose()
                            on:click=move |_| do_transpose(1)
                        >"+1"</button>
                    </div>
                    {move || transpose_msg.get().map(|st| view! {
                        <p class="st-tool-result" role="status">
                            {move || lang.get().fmt(Fmt::TransposeResult {
                                snapped: st.snapped,
                                octave_moved: st.octave_moved,
                            })}
                        </p>
                    })}
                    <p class="st-tool-note">{move || lang.get().t(Str::TransposeFfmpegNote)}</p>
                </section>

                // 4. Kuantisasi
                <section class="st-tool-sec">
                    <h3>{move || lang.get().t(Str::Quantize)}</h3>
                    <div class="st-tool-row">
                        <select
                            class="st-tool-sel"
                            aria-label=move || lang.get().t(Str::QuantizeGridAria)
                            prop:value=move || quant_grid.get()
                            on:change=move |ev: Event| {
                                quant_grid.set(event_target_value(&ev));
                                blur_active();
                            }
                        >
                            {GRIDS.iter().map(|&g| {
                                let val = g.to_string();
                                let lbl = grid_label(g);
                                view! { <option value=val>{lbl}</option> }
                            }).collect_view()}
                        </select>
                        <button
                            type="button"
                            class="btn small"
                            on:click=on_quantize
                        >{move || lang.get().t(Str::SnapToGrid)}</button>
                    </div>
                    {move || quant_msg.get().map(|st| {
                        let key = match st {
                            QuantStatus::Snapped => Str::QuantizedOk,
                            QuantStatus::AlreadyOnGrid => Str::QuantizedAlready,
                        };
                        view! {
                            <p class="st-tool-result" role="status">{move || lang.get().t(key)}</p>
                        }
                    })}
                </section>

                // 5. Tab angka (Ekspor & Impor)
                <section class="st-tool-sec">
                    <h3>{move || lang.get().t(Str::NumberTab)}</h3>
                    <div class="st-tool-row">
                        <button
                            type="button"
                            class="btn small"
                            on:click=on_export_tab
                        >{move || lang.get().t(Str::ExportTab)}</button>
                    </div>
                    {move || export_open.get().then(|| view! {
                        <div class="st-tool-block">
                            <textarea
                                class="st-tool-tab"
                                rows="4"
                                readonly=true
                                aria-label=move || lang.get().t(Str::ExportedTabAria)
                                node_ref=export_ta_ref
                                prop:value=move || export_text.get()
                            />
                            {move || {
                                let sk = export_skipped.get();
                                (sk > 0).then(|| view! {
                                    <p class="st-tool-warn">
                                        {move || lang.get().fmt(Fmt::ExportSkipped(sk))}
                                    </p>
                                })
                            }}
                            <div class="st-tool-row">
                                <button
                                    type="button"
                                    class="btn small"
                                    on:click=on_copy_tab
                                >{move || lang.get().t(Str::Copy)}</button>
                                <button
                                    type="button"
                                    class="btn small"
                                    on:click=on_download_tab
                                >{move || lang.get().t(Str::DownloadTxt)}</button>
                            </div>
                            {move || export_status.get().map(|st| view! {
                                <p class="st-tool-result" role="status">{move || st.text(lang.get())}</p>
                            })}
                        </div>
                    })}

                    <div class="st-tool-block">
                        <label class="st-tool-sublabel">{move || lang.get().t(Str::ImportTab)}</label>
                        <textarea
                            class="st-tool-tab"
                            rows="3"
                            aria-label=move || lang.get().t(Str::ImportTabAria)
                            placeholder=move || lang.get().t(Str::TabPlaceholder)
                            prop:value=move || import_src.get()
                            on:input=move |ev: Event| import_src.set(event_target_value(&ev))
                        />
                        <div class="st-tool-row">
                            <button
                                type="button"
                                class="btn small"
                                on:click={
                                    let f = run_import.clone();
                                    move |_| f(false)
                                }
                            >{move || lang.get().t(Str::ReplaceAllNotes)}</button>
                            <button
                                type="button"
                                class="btn small"
                                on:click=move |_| run_import(true)
                            >{move || lang.get().t(Str::InsertAtPlayhead)}</button>
                        </div>
                        {move || import_msg.get().map(|st| view! {
                            <p class="st-tool-result" role="status">{move || st.text(lang.get())}</p>
                        })}
                    </div>
                </section>

                // 6. Penanda bagian
                <section class="st-tool-sec">
                    <div class="st-tool-head">
                        <h3>{move || lang.get().t(Str::Sections)}</h3>
                        <button
                            type="button"
                            class="btn small"
                            on:click=on_add_section
                        >{move || lang.get().t(Str::AddAtPlayhead)}</button>
                    </div>
                    <Show when=move || ui.sections.with(Vec::is_empty)>
                        <p class="st-tool-note">{move || lang.get().t(Str::NoSectionsYet)}</p>
                    </Show>
                    <Show when=move || !ui.sections.with(Vec::is_empty)>
                        <ul class="st-sec-list">
                            <For
                                each=move || ui.sections.get().into_iter().enumerate()
                                key=|(idx, sec)| (*idx, sec.beat.to_bits())
                                children=move |(idx, sec)| {
                                    view! {
                                        <SectionRow
                                            idx=idx
                                            beat=sec.beat
                                            initial_name=sec.name
                                            shared_sv=shared_sv
                                            ui=ui
                                        />
                                    }
                                }
                            />
                        </ul>
                    </Show>
                </section>

                // 7. Iringan (daftar track Asli / Tanpa vokal)
                <section class="st-tool-sec">
                    <h3>{move || lang.get().t(Str::Backing)}</h3>
                    <div class="st-track-list">
                        {[AudioKind::Original, AudioKind::Backing].into_iter().map(|kind| {
                            let upload_fn = on_upload_track.clone();
                            view! {
                                <div class="st-track-item">
                                    <div class="st-track-info">
                                        <strong>{move || audio_kind_label(lang.get(), kind)}</strong>
                                        {move || {
                                            let tracks = ui.audio_tracks.get();
                                            match tracks.into_iter().find(|t| t.kind == kind) {
                                                Some(t) => {
                                                    let detail = if t.semitones != 0 {
                                                        format!(
                                                            "{} ({} st)",
                                                            t.file,
                                                            format_semitones(i32::from(t.semitones))
                                                        )
                                                    } else {
                                                        t.file
                                                    };
                                                    view! { <span class="st-muted st-track-file">{detail}</span> }.into_any()
                                                }
                                                None => view! { <span class="st-muted">{move || lang.get().t(Str::TrackNone)}</span> }.into_any(),
                                            }
                                        }}
                                    </div>
                                    <div class="st-track-acts">
                                        <label
                                            class="btn small st-track-upload"
                                            class:disabled=move || audio_busy.get() || saving.get()
                                        >
                                            {move || {
                                                let has = ui.audio_tracks.get().iter().any(|t| t.kind == kind);
                                                lang.get().t(if has { Str::ReplaceFile } else { Str::AttachFile })
                                            }}
                                            <input
                                                type="file"
                                                class="st-file-input"
                                                accept=".mp3,.m4a,.ogg,.wav,audio/mpeg,audio/mp4,audio/ogg,audio/wav"
                                                prop:disabled=move || audio_busy.get() || saving.get()
                                                on:change=move |ev| upload_fn(kind, ev)
                                            />
                                        </label>
                                        {move || {
                                            let has = ui.audio_tracks.get().iter().any(|t| t.kind == kind);
                                            has.then(|| view! {
                                                <button
                                                    type="button"
                                                    class="btn small st-btn-danger"
                                                    prop:disabled=move || audio_busy.get() || saving.get()
                                                    on:click=move |_| {
                                                        blur_active();
                                                        confirm_delete_audio.set(Some(kind));
                                                    }
                                                >{move || lang.get().t(Str::Delete)}</button>
                                            })
                                        }}
                                    </div>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                </section>
            </aside>
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) use ui::ToolsPanel;

#[cfg(test)]
mod tests {
    use kalitune_core::song::NoteFlags;

    use super::*;

    #[test]
    fn tap_bpm_steady_120() {
        assert_eq!(tap_bpm(&[0.0, 500.0, 1000.0, 1500.0, 2000.0]), Some(120.0));
        // Rata-rata hanya mengambil selang 8 ketukan terakhir (7 selang)
        let mut taps = vec![0.0, 1000.0, 2000.0]; // 60 BPM di awal
        let base = 2000.0;
        for k in 1..=8 {
            taps.push(base + k as f64 * 500.0);
        }
        assert_eq!(tap_bpm(&taps), Some(120.0));
    }

    #[test]
    fn tap_bpm_ignores_pause() {
        // Awal 60 BPM (1000 ms), lalu jeda 3 detik, lalu 120 BPM (500 ms)
        let taps = [0.0, 1000.0, 2000.0, 5000.0, 5500.0, 6000.0];
        assert_eq!(tap_bpm(&taps), Some(120.0));

        // Jeda 3 detik tepat sebelum ketukan terakhir -> mulai ulang, butuh minimal 2 ketukan baru
        assert_eq!(tap_bpm(&[0.0, 500.0, 3500.0]), None);
    }

    #[test]
    fn tap_bpm_needs_two() {
        assert_eq!(tap_bpm(&[]), None);
        assert_eq!(tap_bpm(&[1000.0]), None);
        assert_eq!(tap_bpm(&[1000.0, 1500.0]), Some(120.0));
    }

    #[test]
    fn tap_bpm_clamps_and_rounds() {
        // Sangat cepat -> jepit ke 300.0
        assert_eq!(tap_bpm(&[0.0, 100.0, 200.0]), Some(300.0));
        // 60_000 / 450 = 133.333... -> dibulatkan 133.3
        assert_eq!(tap_bpm(&[0.0, 450.0, 900.0]), Some(133.3));
    }

    #[test]
    fn shift_notes_moves_all_beats() {
        let mut notes = vec![
            Note {
                beat: 0.0,
                dur: 1.0,
                pitch: 60,
                flags: NoteFlags::default(),
            },
            Note {
                beat: 1.5,
                dur: 0.5,
                pitch: 64,
                flags: NoteFlags::default(),
            },
        ];
        shift_notes(&mut notes, 4.0);
        assert_eq!(notes[0].beat, 4.0);
        assert_eq!(notes[1].beat, 5.5);
    }
}
