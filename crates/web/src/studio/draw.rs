//! Gambar kanvas 2D untuk lini waktu editor Studio (khusus wasm32).
//! Menggunakan geometri dari `studio::timeline` dan palet warna tema Tahap 1.

use std::collections::BTreeSet;
use std::f64::consts::TAU;

use kalitune_core::{edit::lanes, layout::digit_dots, player::audio_beat, song::Song};
use web_sys::CanvasRenderingContext2d as Ctx;

use super::timeline::{View, Waveform, note_rect, visible_note_indices, visible_peak_range};
use crate::i18n::{Lang, Str};

const FONT: &str = "Nunito, system-ui, sans-serif";

// Palet warna mengikuti tema Tahap 1 (`style.css` dan `stage.rs`).
const COL_BG: &str = "#0b1150";
const COL_BAR: &str = "#080d3a";
const COL_BORDER: &str = "#3446c4";
const COL_MUTED: &str = "#a7b1ea";
const COL_RULER_TEXT: &str = "#c7cdf5";
const COL_ACCENT: &str = "#ffd23f";
const COL_NOTE_FILL: &str = "#f4f8ff";
const COL_NOTE_SEL_FILL: &str = "#fff3c4";
const COL_NOTE_INK: &str = "#1a2a9a";
const COL_FLAG_DOT: &str = "#ff9f1c";
const COL_PLAYHEAD: &str = "#ff4d5a";
const COL_OCT0: &str = "#eef1ff";
const COL_OCT1: &str = "#8fd3ff";
const COL_OCT2: &str = "#ffd23f";

/// Warna teks label bilah berdasarkan jumlah titik oktaf.
fn octave_color(dots: u8) -> &'static str {
    match dots {
        0 => COL_OCT0,
        1 => COL_OCT1,
        _ => COL_OCT2,
    }
}

/// Path persegi bulat (tanpa `roundRect` agar kompatibel di semua browser).
fn rr(ctx: &Ctx, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    ctx.begin_path();
    ctx.move_to(x + r, y);
    let _ = ctx.arc_to(x + w, y, x + w, y + h, r);
    let _ = ctx.arc_to(x + w, y + h, x, y + h, r);
    let _ = ctx.arc_to(x, y + h, x, y, r);
    let _ = ctx.arc_to(x, y, x + w, y, r);
    ctx.close_path();
}

/// Gambar angka not 1–7 beserta titik oktaf di atasnya.
fn draw_digit_dots(ctx: &Ctx, digit: u8, dots: u8, x: f64, y: f64, size: f64, col: &str) {
    ctx.set_fill_style_str(col);
    ctx.set_font(&format!("800 {size:.1}px {FONT}"));
    ctx.set_text_align("center");
    ctx.set_text_baseline("middle");
    let _ = ctx.fill_text(&digit.to_string(), x, y);
    let r = (size * 0.11).clamp(1.3, 2.0);
    for k in 0..dots {
        ctx.begin_path();
        let _ = ctx.arc(x, y - size * 0.56 - f64::from(k) * r * 2.5, r, 0.0, TAU);
        ctx.fill();
    }
}

/// Gambar gelombang audio hanya untuk ember yang berada dalam area terlihat.
fn draw_waveform(ctx: &Ctx, view: &View, song: &Song, wf: Waveform<'_>, lanes_h: f64, w: f64) {
    let range = visible_peak_range(
        wf.buckets.len(),
        wf.sec_per_bucket,
        song.offset_sec,
        song.bpm,
        view,
        w,
    );
    if range.is_empty() || lanes_h <= 0.0 {
        return;
    }

    let mid_y = view.top + lanes_h * 0.5;
    let amp_h = lanes_h * 0.44;

    // Garis tengah gelombang halus
    ctx.set_fill_style_str("rgba(143,211,255,0.14)");
    ctx.fill_rect(view.left, mid_y - 0.5, (w - view.left).max(0.0), 1.0);

    let beats_per_bucket = wf.sec_per_bucket * song.bpm / 60.0;
    let px_per_bucket = beats_per_bucket * view.px_per_beat;
    let step = if px_per_bucket > 0.0 && px_per_bucket < 1.0 {
        (1.0 / px_per_bucket).floor().max(1.0) as usize
    } else {
        1
    };

    ctx.set_fill_style_str("rgba(143,211,255,0.22)");
    let mut i = range.start;
    while i < range.end {
        let j = (i + step).min(range.end);
        let mut lo = 1.0f32;
        let mut hi = -1.0f32;
        for &(b_lo, b_hi) in &wf.buckets[i..j] {
            if b_lo < lo {
                lo = b_lo;
            }
            if b_hi > hi {
                hi = b_hi;
            }
        }
        let t0 = i as f64 * wf.sec_per_bucket;
        let t1 = j as f64 * wf.sec_per_bucket;
        let b0 = audio_beat(t0, song.offset_sec, 0.0, song.bpm);
        let b1 = audio_beat(t1, song.offset_sec, 0.0, song.bpm);
        let x0 = view.x_of(b0);
        let x1 = view.x_of(b1);
        let bw = (x1 - x0).max(1.0);
        let y_top = mid_y - f64::from(hi.clamp(-1.0, 1.0)) * amp_h;
        let y_bot = mid_y - f64::from(lo.clamp(-1.0, 1.0)) * amp_h;
        let bar_h = (y_bot - y_top).max(1.0);
        ctx.fill_rect(x0, y_top, bw, bar_h);
        i = j;
    }
}

/// Gambar garis grid tipis, garis ketukan, dan garis birama (tiap 4 ketukan).
fn draw_grid(ctx: &Ctx, view: &View, grid: f64, w: f64, h: f64) {
    let (b_start, b_end) = view.visible_beats(w);
    let body_h = (h - view.top).max(0.0);

    // Arsir area sebelum ketukan 0 jika terlihat
    if b_start < 0.0 {
        let x0 = view.x_of(0.0).min(w);
        if x0 > view.left {
            ctx.set_fill_style_str("rgba(0,0,0,0.22)");
            ctx.fill_rect(view.left, view.top, x0 - view.left, body_h);
        }
    }

    // Garis grid tipis (lewati jika terlalu rapat)
    if grid.is_finite() && grid > 0.0 && grid < 1.0 && grid * view.px_per_beat >= 6.0 {
        let s0 = (b_start.max(0.0) / grid).floor() as i64;
        let s1 = (b_end.max(0.0) / grid).ceil() as i64;
        ctx.set_fill_style_str("rgba(255,255,255,0.08)");
        for step in s0..=s1 {
            let b = step as f64 * grid;
            if (b - b.round()).abs() < 1e-6 {
                continue;
            }
            let x = view.x_of(b).round();
            if x >= view.left && x <= w {
                ctx.fill_rect(x, view.top, 1.0, body_h);
            }
        }
    }

    // Garis ketukan (tebal tiap 4 ketukan / birama)
    if b_end >= 0.0 {
        let beat_lo = b_start.max(0.0).floor() as i64;
        let beat_hi = b_end.max(0.0).ceil() as i64;
        for beat in beat_lo..=beat_hi {
            let x = view.x_of(beat as f64).round();
            if x < view.left || x > w {
                continue;
            }
            if beat % 4 == 0 {
                ctx.set_fill_style_str("rgba(199,205,245,0.45)");
                ctx.fill_rect(x - 0.5, view.top, 1.5, body_h);
            } else if view.px_per_beat >= 10.0 {
                ctx.set_fill_style_str("rgba(255,255,255,0.18)");
                ctx.fill_rect(x, view.top, 1.0, body_h);
            }
        }
    }
}

/// Gambar seluruh kanvas lini waktu editor Studio.
///
/// # Kontrak High-DPI & Koordinat
/// Pemanggil (editor) bertanggung jawab atas ukuran fisik kanvas:
/// - Saat mount dan resize, atur `canvas.width = round(css_w * dpr)` dan
///   `canvas.height = round(css_h * dpr)`.
/// - Panggil `ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0)` sebelum setiap pemanggilan `draw`.
/// - Berikan `w` dan `h` dalam piksel CSS, serta pastikan `view.lanes == lanes(song.keys).len()`.
///
/// # Parameter lain
/// - `sel`: himpunan indeks not terpilih (langsung menerima `&doc.sel` dari `kalitune_core::edit::Doc`).
/// - `peaks`: puncak gelombang audio opsional beserta `sec_per_bucket` untuk memetakan ember ke waktu;
///   posisi x dihitung dari `audio_beat(t, song.offset_sec, 0.0, song.bpm)`.
/// - `grid`: ukuran grid dalam ketukan (mis. `0.25` untuk 1/4 ketukan).
/// - `playhead`: posisi garis putar saat ini dalam ketukan.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    ctx: &Ctx,
    view: &View,
    song: &Song,
    sel: &BTreeSet<usize>,
    peaks: Option<Waveform<'_>>,
    grid: f64,
    playhead: f64,
    w: f64,
    h: f64,
    lang: Lang,
) {
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return;
    }

    let lane_pitches = lanes(song.keys);
    let lane_count = lane_pitches.len();
    let body_w = (w - view.left).max(0.0);
    let body_h = (h - view.top).max(0.0);
    let lanes_total_h = (lane_count as f64 * view.lane_h).min(body_h);

    // 1. Latar keseluruhan
    ctx.set_fill_style_str(COL_BG);
    ctx.fill_rect(0.0, 0.0, w, h);

    // 2. Area utama lini waktu (diklip ke [left, w] x [top, h])
    ctx.save();
    ctx.begin_path();
    ctx.rect(view.left, view.top, body_w, body_h);
    ctx.clip();

    // 2a. Baris bilah selang-seling
    for (lane, &pitch) in lane_pitches.iter().enumerate() {
        let y = view.lane_y(lane);
        if y + view.lane_h < view.top || y > h {
            continue;
        }
        ctx.set_fill_style_str(if lane % 2 == 1 {
            "rgba(255,255,255,0.08)"
        } else {
            "rgba(255,255,255,0.03)"
        });
        ctx.fill_rect(view.left, y, body_w, view.lane_h);

        // Garis batas bawah tiap baris; sedikit lebih terang di nada C (digit 1)
        let is_c = digit_dots(pitch).is_some_and(|(d, _)| d == 1);
        ctx.set_fill_style_str(if is_c {
            "rgba(143,211,255,0.28)"
        } else {
            "rgba(52,70,196,0.35)"
        });
        ctx.fill_rect(view.left, y + view.lane_h - 1.0, body_w, 1.0);
    }

    // 2b. Gelombang audio di belakang grid dan not
    if let Some(wf) = peaks {
        draw_waveform(ctx, view, song, wf, lanes_total_h, w);
    }

    // 2c. Garis grid tipis & ketukan/birama
    draw_grid(ctx, view, grid, w, h);

    // 2d. Garis vertikal putus-putus penanda bagian di badan lini waktu
    let (b_start, b_end) = view.visible_beats(w);
    if !song.sections.is_empty() {
        ctx.save();
        ctx.set_stroke_style_str("rgba(255,210,63,0.25)");
        ctx.set_line_width(1.0);
        let dash = js_sys::Array::of2(&4.0.into(), &4.0.into());
        let _ = ctx.set_line_dash(&dash);
        for sec in &song.sections {
            if sec.beat < b_start || sec.beat > b_end {
                continue;
            }
            let sx = view.x_of(sec.beat).round() + 0.5;
            ctx.begin_path();
            ctx.move_to(sx, view.top);
            ctx.line_to(sx, h);
            ctx.stroke();
        }
        ctx.restore();
    }

    // 2e. Not yang terlihat saja
    for idx in visible_note_indices(&song.notes, view, w) {
        let note = &song.notes[idx];
        let Some(lane) = lane_pitches.iter().position(|&p| p == note.pitch) else {
            continue;
        };
        let (nx, ny, nw, nh) = note_rect(note, lane, view);
        if ny + nh < view.top || ny > h {
            continue;
        }
        let selected = sel.contains(&idx);
        let radius = 5.0_f64.min(nh * 0.5).min(nw * 0.5);

        ctx.set_fill_style_str(if selected {
            COL_NOTE_SEL_FILL
        } else {
            COL_NOTE_FILL
        });
        rr(ctx, nx, ny, nw, nh, radius);
        ctx.fill();

        if selected {
            ctx.set_stroke_style_str(COL_ACCENT);
            ctx.set_line_width(2.5);
            rr(ctx, nx, ny, nw, nh, radius);
            ctx.stroke();
        } else {
            ctx.set_stroke_style_str(COL_BORDER);
            ctx.set_line_width(1.0);
            rr(ctx, nx, ny, nw, nh, radius);
            ctx.stroke();
        }

        // Label angka + titik oktaf di dalam not
        if nw >= 14.0
            && let Some((digit, dots)) = digit_dots(note.pitch)
        {
            let vis_lo = nx.max(view.left);
            let vis_hi = (nx + nw).min(w);
            let cx = if vis_hi > vis_lo + 10.0 {
                (vis_lo + vis_hi) * 0.5
            } else {
                nx + nw * 0.5
            };
            let font_size = (nh * 0.62).clamp(10.0, 14.0);
            let cy = ny + nh * 0.5 + if dots > 0 { 2.0 } else { 0.5 };
            draw_digit_dots(ctx, digit, dots, cx, cy, font_size, COL_NOTE_INK);
        }

        // Penanda snapped / octave_moved: titik oranye kecil di pojok kanan atas not
        if note.flags.snapped || note.flags.octave_moved {
            let dot_r = 3.0_f64.min(nh * 0.25).max(1.8);
            let dx = (nx + nw - dot_r - 2.5).max(nx + dot_r + 1.0);
            let dy = ny + dot_r + 2.0;
            ctx.set_fill_style_str(COL_FLAG_DOT);
            ctx.begin_path();
            let _ = ctx.arc(dx, dy, dot_r, 0.0, TAU);
            ctx.fill();
        }
    }

    ctx.restore();

    // 3. Kolom kiri (label bilah, warna oktaf berbeda)
    ctx.set_fill_style_str(COL_BAR);
    ctx.fill_rect(0.0, view.top, view.left, body_h);

    ctx.save();
    ctx.begin_path();
    ctx.rect(0.0, view.top, view.left, body_h);
    ctx.clip();
    for (lane, &pitch) in lane_pitches.iter().enumerate() {
        let y = view.lane_y(lane);
        if y + view.lane_h < view.top || y > h {
            continue;
        }
        if lane % 2 == 1 {
            ctx.set_fill_style_str("rgba(255,255,255,0.03)");
            ctx.fill_rect(0.0, y, view.left, view.lane_h);
        }
        ctx.set_fill_style_str("rgba(52,70,196,0.35)");
        ctx.fill_rect(0.0, y + view.lane_h - 1.0, view.left, 1.0);

        if let Some((digit, dots)) = digit_dots(pitch) {
            let font_size = (view.lane_h * 0.56).clamp(11.0, 15.0);
            let cy = y + view.lane_h * 0.5 + if dots > 0 { 2.5 } else { 0.5 };
            draw_digit_dots(
                ctx,
                digit,
                dots,
                view.left * 0.5,
                cy,
                font_size,
                octave_color(dots),
            );
        }
    }
    ctx.restore();

    // Garis pemisah kolom kiri
    ctx.set_fill_style_str(COL_BORDER);
    ctx.fill_rect(view.left - 1.0, view.top, 1.0, body_h);

    // 4. Penggaris atas (nomor birama + penanda bagian)
    ctx.set_fill_style_str(COL_BAR);
    ctx.fill_rect(0.0, 0.0, w, view.top);
    ctx.set_fill_style_str(COL_BORDER);
    ctx.fill_rect(0.0, view.top - 1.0, w, 1.0);
    ctx.fill_rect(view.left - 1.0, 0.0, 1.0, view.top);

    // Label sudut kiri atas
    ctx.set_fill_style_str(COL_MUTED);
    ctx.set_font(&format!("700 11px {FONT}"));
    ctx.set_text_align("center");
    ctx.set_text_baseline("middle");
    let _ = ctx.fill_text(lang.t(Str::ColKeys), view.left * 0.5, view.top * 0.5);

    ctx.save();
    ctx.begin_path();
    ctx.rect(view.left, 0.0, body_w, view.top);
    ctx.clip();

    // Nomor birama setiap 4 ketukan (loncat jika terlalu rapat)
    if b_end >= 0.0 {
        let px_per_bar = view.px_per_beat * 4.0;
        let bar_step: i64 = if px_per_bar < 16.0 {
            4
        } else if px_per_bar < 30.0 {
            2
        } else {
            1
        };
        let first_bar = (b_start.max(0.0) / 4.0).floor() as i64;
        let last_bar = (b_end.max(0.0) / 4.0).ceil() as i64;
        ctx.set_font(&format!("700 11px {FONT}"));
        ctx.set_text_align("left");
        ctx.set_text_baseline("middle");
        for bar_idx in first_bar..=last_bar {
            if bar_idx < 0 || bar_idx % bar_step != 0 {
                continue;
            }
            let x = view.x_of((bar_idx * 4) as f64).round();
            if x < view.left - 24.0 || x > w {
                continue;
            }
            ctx.set_fill_style_str("rgba(199,205,245,0.5)");
            ctx.fill_rect(x, view.top - 7.0, 1.0, 7.0);
            ctx.set_fill_style_str(COL_RULER_TEXT);
            let _ = ctx.fill_text(&(bar_idx + 1).to_string(), x + 4.0, view.top * 0.5);
        }
    }

    // Penanda bagian di penggaris (segitiga + nama)
    if !song.sections.is_empty() {
        ctx.set_font(&format!("800 11px {FONT}"));
        ctx.set_text_align("left");
        ctx.set_text_baseline("middle");
        let left_margin_beats = if view.px_per_beat > 0.0 {
            160.0 / view.px_per_beat
        } else {
            0.0
        };
        for sec in &song.sections {
            if sec.beat < b_start - left_margin_beats || sec.beat > b_end {
                continue;
            }
            let sx = view.x_of(sec.beat);
            let text_w = ctx
                .measure_text(&sec.name)
                .map(|m| m.width())
                .unwrap_or(sec.name.len() as f64 * 6.5);
            // Latar pil tipis agar nama bagian terbaca jelas di atas nomor birama
            ctx.set_fill_style_str("rgba(8,13,58,0.9)");
            rr(ctx, sx + 4.0, 3.0, text_w + 8.0, view.top - 6.0, 4.0);
            ctx.fill();

            // Segitiga penanda bagian
            ctx.set_fill_style_str(COL_ACCENT);
            ctx.begin_path();
            ctx.move_to(sx, view.top - 1.0);
            ctx.line_to(sx - 5.0, view.top - 9.0);
            ctx.line_to(sx + 5.0, view.top - 9.0);
            ctx.close_path();
            ctx.fill();

            let _ = ctx.fill_text(&sec.name, sx + 8.0, view.top * 0.5);
        }
    }

    ctx.restore();

    // 5. Playhead merah
    if playhead.is_finite() {
        let px = view.x_of(playhead);
        if px >= view.left && px <= w {
            ctx.set_fill_style_str(COL_PLAYHEAD);
            ctx.fill_rect(px - 1.0, 0.0, 2.0, h);
            ctx.begin_path();
            ctx.move_to(px - 5.5, 0.0);
            ctx.line_to(px + 5.5, 0.0);
            ctx.line_to(px, 8.0);
            ctx.close_path();
            ctx.fill();
        }
    }
}
