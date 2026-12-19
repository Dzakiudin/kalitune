//! Gambar panggung ke canvas 2D: jalur, not jatuh, garis petik, bilah. Murni menggambar.

use std::f64::consts::TAU;

use kalitune_core::{
    calib::Calibration,
    layout::{Tine, layout, tine_index},
    player::Player,
    song::Song,
};
use web_sys::CanvasRenderingContext2d as Ctx;

use crate::geom::{is_chord, key_base, key_len, pill_height, tail_px, visible_range};

const FONT: &str = "Nunito, system-ui, sans-serif";

/// Path persegi bulat (tanpa roundRect agar jalan di semua browser).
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

/// Angka not dengan titik oktaf di atasnya.
fn label(ctx: &Ctx, t: &Tine, x: f64, y: f64, size: f64, col: &str) {
    ctx.set_fill_style_str(col);
    ctx.set_font(&format!("800 {size}px {FONT}"));
    ctx.set_text_align("center");
    ctx.set_text_baseline("middle");
    let _ = ctx.fill_text(&t.digit.to_string(), x, y);
    let r = (size * 0.1).max(1.6);
    for k in 0..t.dots {
        ctx.begin_path();
        let _ = ctx.arc(x, y - size * 0.62 - f64::from(k) * r * 2.6, r, 0.0, TAU);
        ctx.fill();
    }
}

/// Keadaan overlay kalibrasi yang digambar di atas panggung.
#[derive(Clone, Copy, Default)]
pub struct CalView {
    pub active: bool,
    /// Mode "Atur per bilah": tanpa bulatan lebar, jalur terpilih disorot.
    pub per_tine: bool,
    pub selected: Option<usize>,
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ctx: &Ctx,
    w: f64,
    h: f64,
    song: &Song,
    player: &Player,
    cal: &Calibration,
    flash: &[f64],
    cv: CalView,
) {
    let Some(lay) = layout(cal.keys) else { return };
    let n = lay.len();
    let hy = cal.hit_y(h);
    let tw = cal.lane_w();
    let ppb = cal.ppb;
    let fl = |i: usize| flash.get(i).copied().unwrap_or(0.0);

    // latar
    let bg = ctx.create_linear_gradient(0.0, 0.0, 0.0, h);
    let _ = bg.add_color_stop(0.0, "#1324b8");
    let _ = bg.add_color_stop(1.0, "#2d47f2");
    ctx.set_fill_style_canvas_gradient(&bg);
    ctx.fill_rect(0.0, 0.0, w, h);

    // jalur
    for i in 0..n {
        let x = cal.lane_x(i, w);
        let f = fl(i);
        if f > 0.0 {
            ctx.set_fill_style_str(&format!("rgba(255,255,255,{})", 0.06 + f * 0.35));
        } else {
            ctx.set_fill_style_str(if i % 2 == 1 {
                "rgba(255,255,255,.05)"
            } else {
                "rgba(255,255,255,.09)"
            });
        }
        ctx.fill_rect(x - tw / 2.0, 0.0, tw, hy);
        ctx.set_fill_style_str("rgba(255,255,255,.14)");
        ctx.fill_rect(x - 0.5, 0.0, 1.0, hy);
    }

    // not jatuh
    let nh = pill_height(ppb);
    let next_beat = if player.waiting {
        player.next_beat(song)
    } else {
        None
    };
    for k in visible_range(&song.notes, player.beat, ppb, hy, nh) {
        let note = &song.notes[k];
        let Some(i) = tine_index(cal.keys, note.pitch) else {
            continue;
        };
        let y = hy - (note.beat - player.beat) * ppb;
        let awaited = next_beat.is_some_and(|b| (b - note.beat).abs() < 1e-9);
        let tail = tail_px(note.dur, ppb);
        let x = cal.lane_x(i, w);
        let pw = (tw * 0.92).max(10.0);
        if tail > 2.0 {
            ctx.set_fill_style_str("rgba(190,220,255,.22)");
            rr(ctx, x - pw * 0.22, y - nh - tail, pw * 0.44, tail, pw * 0.2);
            ctx.fill();
        }
        ctx.set_shadow_color(if awaited { "#ffd23f" } else { "#9fd4ff" });
        ctx.set_shadow_blur(16.0);
        ctx.set_fill_style_str(if awaited {
            "#ffd23f"
        } else if is_chord(&song.notes, k) {
            "#fff3c4"
        } else {
            "#f4f8ff"
        });
        rr(ctx, x - pw / 2.0, y - nh, pw, nh, nh / 2.0);
        ctx.fill();
        ctx.set_shadow_blur(0.0);
        if pw >= 18.0 {
            label(
                ctx,
                &lay[i],
                x,
                y - nh / 2.0 + 1.0,
                (nh * 0.72).min(pw * 0.6),
                "#1a2a9a",
            );
        }
    }

    // garis petik
    let x0 = w / 2.0 + cal.cx - cal.w / 2.0;
    ctx.set_fill_style_str("rgba(255,255,255,.85)");
    ctx.fill_rect(x0, hy - 1.0, cal.w, 2.0);

    // bilah di layar
    let base = key_base(h - hy, cal.pitch_px());
    for (i, t) in lay.iter().enumerate() {
        let x = cal.lane_x(i, w);
        let len = key_len(base, f64::from(t.pitch) - 60.0);
        let f = fl(i);
        if f > 0.0 {
            ctx.set_fill_style_str(&format!(
                "rgb(255,{},{})",
                (255.0 - f * 45.0).round(),
                (255.0 - f * 190.0).round()
            ));
        } else {
            ctx.set_fill_style_str("#f3f5fb");
        }
        rr(ctx, x - tw / 2.0, hy + 3.0, tw, len, 6f64.min(tw / 3.0));
        ctx.fill();
        label(
            ctx,
            t,
            x,
            hy + 3.0 + (len * 0.5).min((tw * 0.9).max(18.0)),
            (tw * 0.62).clamp(11.0, 22.0),
            "#1d2366",
        );
    }

    if cv.active {
        ctx.set_stroke_style_str("#ffd23f");
        ctx.set_line_width(2.0);
        let dash = js_sys::Array::of2(&6.0.into(), &5.0.into());
        let _ = ctx.set_line_dash(&dash);
        for i in 0..n {
            let x = cal.lane_x(i, w);
            ctx.stroke_rect(x - tw / 2.0, hy - 120.0, tw, 120.0 + base);
        }
        let _ = ctx.set_line_dash(&js_sys::Array::new());
        if cv.per_tine {
            if let Some(i) = cv.selected.filter(|&i| i < n) {
                let x = cal.lane_x(i, w);
                ctx.set_fill_style_str("rgba(255,210,63,.28)");
                ctx.fill_rect(x - tw / 2.0, 0.0, tw, hy + 3.0 + base);
                ctx.set_stroke_style_str("#ffd23f");
                ctx.set_line_width(3.0);
                ctx.stroke_rect(x - tw / 2.0, 0.0, tw, hy + 3.0 + base);
            }
        } else {
            for hx in [x0, x0 + cal.w] {
                ctx.set_fill_style_str("#ffd23f");
                ctx.begin_path();
                let _ = ctx.arc(hx, hy - 60.0, 18.0, 0.0, TAU);
                ctx.fill();
                ctx.set_fill_style_str("#141a4a");
                ctx.set_font(&format!("800 16px {FONT}"));
                ctx.set_text_align("center");
                ctx.set_text_baseline("middle");
                let _ = ctx.fill_text("↔", hx, hy - 60.0);
            }
        }
    }

    if player.waiting {
        let t = "Petik not kuning, lalu ketuk layar / spasi";
        ctx.set_font(&format!("800 16px {FONT}"));
        let bw = ctx.measure_text(t).map(|m| m.width()).unwrap_or(300.0) + 28.0;
        ctx.set_fill_style_str("rgba(8,13,58,.78)");
        rr(ctx, w / 2.0 - bw / 2.0, 14.0, bw, 38.0, 19.0);
        ctx.fill();
        ctx.set_fill_style_str("#ffd23f");
        ctx.set_text_align("center");
        ctx.set_text_baseline("middle");
        let _ = ctx.fill_text(t, w / 2.0, 33.0);
    }
}

/// Peringatan merah kecil di kiri atas untuk not yang tak punya jalur.
pub fn draw_missing(ctx: &Ctx, missing: usize, keys: u8) {
    if missing == 0 {
        return;
    }
    ctx.set_fill_style_str("#ffb3b3");
    ctx.set_font(&format!("700 13px {FONT}"));
    ctx.set_text_align("left");
    ctx.set_text_baseline("top");
    let _ = ctx.fill_text(
        &format!("{missing} not tidak ada di kalimba {keys} bilah (dilewati)"),
        10.0,
        10.0,
    );
}
