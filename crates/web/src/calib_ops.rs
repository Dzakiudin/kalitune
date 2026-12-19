//! Operasi murni kalibrasi (bisa diuji di host): seret, ubah lebar, nudge, per bilah, reset.

use kalitune_core::calib::Calibration;

/// Jarak sentuh (px) dari pusat bulatan kuning.
pub const HANDLE_RADIUS: f64 = 34.0;
/// Bulatan kuning berada sekian piksel di atas garis petik.
pub const HANDLE_RISE: f64 = 60.0;
pub const MIN_W: f64 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// Apa yang dipegang saat jari menyentuh panggung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grab {
    Move,
    Resize(Side),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nudge {
    /// Lebar total, 2 px per langkah.
    Width,
    /// Geser kiri/kanan, 1 px per langkah.
    Shift,
    /// Garis petik naik/turun, 1 px per langkah.
    Line,
}

fn hy_max(stage_h: f64) -> f64 {
    (stage_h - 40.0).max(20.0)
}

/// x tepi kiri dan kanan jajaran bilah di panggung.
pub fn edge_xs(cal: &Calibration, stage_w: f64) -> (f64, f64) {
    let left = stage_w / 2.0 + cal.cx - cal.w / 2.0;
    (left, left + cal.w)
}

/// Bulatan kiri/kanan bila (x, y) dalam `HANDLE_RADIUS` darinya, selain itu geser.
pub fn grab_at(cal: &Calibration, x: f64, y: f64, stage_w: f64, stage_h: f64) -> Grab {
    let (left, right) = edge_xs(cal, stage_w);
    let hy = cal.hit_y(stage_h) - HANDLE_RISE;
    let near = |hx: f64| (x - hx).hypot(y - hy) < HANDLE_RADIUS;
    if near(left) {
        Grab::Resize(Side::Left)
    } else if near(right) {
        Grab::Resize(Side::Right)
    } else {
        Grab::Move
    }
}

/// Pindahkan: `cx` ikut dx, `hy` berlawanan dengan dy (seret ke atas = garis naik).
pub fn drag_move(cal: &mut Calibration, start: &Calibration, dx: f64, dy: f64, stage_h: f64) {
    cal.cx = start.cx + dx;
    cal.hy = (start.hy - dy).clamp(20.0, hy_max(stage_h));
}

/// Ubah lebar dengan tepi seberang tetap; w >= 60.
pub fn drag_resize(cal: &mut Calibration, start: &Calibration, side: Side, dx: f64) {
    let s = match side {
        Side::Left => -1.0,
        Side::Right => 1.0,
    };
    let w = (start.w + s * dx).max(MIN_W);
    cal.w = w;
    cal.cx = start.cx + (w - start.w) / 2.0 * s;
}

/// Jaga pusat jajaran tetap dalam layar: |cx| <= stage_w/2 (jalur tak hilang di luar layar).
pub fn clamp_cx(cal: &mut Calibration, stage_w: f64) {
    let m = (stage_w / 2.0).max(0.0);
    cal.cx = cal.cx.clamp(-m, m);
}

pub fn apply_drag(
    cal: &mut Calibration,
    start: &Calibration,
    grab: Grab,
    dx: f64,
    dy: f64,
    stage_h: f64,
) {
    match grab {
        Grab::Move => drag_move(cal, start, dx, dy, stage_h),
        Grab::Resize(side) => drag_resize(cal, start, side, dx),
    }
}

/// `dir` = -1 atau +1 (Line: +1 = naik).
pub fn nudge(cal: &mut Calibration, kind: Nudge, dir: i32, stage_h: f64) {
    let d = f64::from(dir.signum());
    match kind {
        Nudge::Width => cal.w = (cal.w + d * 2.0).max(MIN_W),
        Nudge::Shift => cal.cx += d,
        Nudge::Line => cal.hy = (cal.hy + d).clamp(20.0, hy_max(stage_h)),
    }
}

/// Geser satu jalur 1 px (dir -1/+1); indeks di luar jangkauan diabaikan.
pub fn nudge_tine(cal: &mut Calibration, i: usize, dir: i32) {
    let n = cal.keys as usize;
    if cal.tine_dx.len() < n {
        cal.tine_dx.resize(n, 0.0);
    }
    if let Some(dx) = cal.tine_dx.get_mut(i) {
        *dx += f64::from(dir.signum());
    }
}

pub fn zero_tines(cal: &mut Calibration) {
    cal.tine_dx.clear();
    cal.tine_dx.resize(cal.keys as usize, 0.0);
}

/// Kalibrasi bawaan untuk ukuran panggung ini dengan jumlah bilah dipertahankan.
pub fn reset_keep_keys(cal: &Calibration, stage_w: f64, stage_h: f64) -> Calibration {
    Calibration::default_for(stage_w, stage_h, cal.keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SW: f64 = 812.0;
    const SH: f64 = 300.0;

    fn base() -> Calibration {
        let mut c = Calibration::default_for(SW, SH, 17);
        c.cx = 10.0;
        c.hy = 100.0;
        c
    }

    #[test]
    fn right_handle_keeps_left_edge_and_leftmost_lane() {
        let start = base();
        let mut c = start.clone();
        let (l0, _) = edge_xs(&start, SW);
        drag_resize(&mut c, &start, Side::Right, 34.0);
        assert!((c.w - (start.w + 34.0)).abs() < 1e-9);
        let (l1, r1) = edge_xs(&c, SW);
        assert!((l1 - l0).abs() < 1e-9, "tepi kiri harus diam");
        assert!((r1 - (l0 + c.w)).abs() < 1e-9);
        // pusat jalur paling kiri hanya bergeser setengah selisih jarak antar bilah
        let moved = (c.lane_x(0, SW) - start.lane_x(0, SW)).abs();
        assert!((moved - 34.0 / 17.0 / 2.0).abs() < 1e-9, "{moved}");
    }

    #[test]
    fn left_handle_keeps_right_edge() {
        let start = base();
        let mut c = start.clone();
        let (_, r0) = edge_xs(&start, SW);
        drag_resize(&mut c, &start, Side::Left, -40.0);
        assert!((c.w - (start.w + 40.0)).abs() < 1e-9);
        let (_, r1) = edge_xs(&c, SW);
        assert!((r1 - r0).abs() < 1e-9, "tepi kanan harus diam");
    }

    #[test]
    fn resize_never_below_min_and_is_relative_to_start() {
        let start = base();
        let mut c = start.clone();
        drag_resize(&mut c, &start, Side::Right, -10_000.0);
        assert_eq!(c.w, MIN_W);
        let (l, _) = edge_xs(&c, SW);
        assert!((l - edge_xs(&start, SW).0).abs() < 1e-9);
        // seret berikutnya dihitung dari awal, bukan akumulasi
        drag_resize(&mut c, &start, Side::Right, 10.0);
        assert!((c.w - (start.w + 10.0)).abs() < 1e-9);
    }

    #[test]
    fn move_drag_changes_cx_and_hy_with_clamp() {
        let start = base();
        let mut c = start.clone();
        drag_move(&mut c, &start, 15.0, -20.0, SH);
        assert_eq!(c.cx, 25.0);
        assert_eq!(c.hy, 120.0); // seret ke atas -> garis naik
        drag_move(&mut c, &start, 0.0, 10_000.0, SH);
        assert_eq!(c.hy, 20.0);
        drag_move(&mut c, &start, 0.0, -10_000.0, SH);
        assert_eq!(c.hy, SH - 40.0);
        assert_eq!(c.w, start.w);
    }

    #[test]
    fn nudge_steps_and_clamps() {
        let mut c = base();
        let w0 = c.w;
        nudge(&mut c, Nudge::Width, 1, SH);
        assert_eq!(c.w, w0 + 2.0);
        nudge(&mut c, Nudge::Width, -1, SH);
        assert_eq!(c.w, w0);
        nudge(&mut c, Nudge::Shift, -1, SH);
        assert_eq!(c.cx, 9.0);
        nudge(&mut c, Nudge::Line, 1, SH);
        assert_eq!(c.hy, 101.0);
        c.hy = 20.0;
        nudge(&mut c, Nudge::Line, -1, SH);
        assert_eq!(c.hy, 20.0);
        c.hy = SH - 40.0;
        nudge(&mut c, Nudge::Line, 1, SH);
        assert_eq!(c.hy, SH - 40.0);
        c.w = 61.0;
        nudge(&mut c, Nudge::Width, -1, SH);
        assert_eq!(c.w, MIN_W);
    }

    #[test]
    fn nudge_tine_moves_only_that_lane() {
        let mut c = base();
        let before: Vec<f64> = (0..17).map(|i| c.lane_x(i, SW)).collect();
        nudge_tine(&mut c, 3, 1);
        for (i, b) in before.iter().enumerate() {
            let d = c.lane_x(i, SW) - b;
            if i == 3 {
                assert!((d - 1.0).abs() < 1e-9);
            } else {
                assert!(d.abs() < 1e-9, "lane {i} ikut bergeser");
            }
        }
        nudge_tine(&mut c, 3, -1);
        nudge_tine(&mut c, 3, -1);
        assert_eq!(c.tine_dx[3], -1.0);
    }

    #[test]
    fn nudge_tine_out_of_range_and_short_vec() {
        let mut c = base();
        nudge_tine(&mut c, 99, 1);
        assert!(c.tine_dx.iter().all(|&d| d == 0.0));
        c.tine_dx.clear(); // JSON lama tanpa tine_dx
        nudge_tine(&mut c, 2, 1);
        assert_eq!(c.tine_dx.len(), 17);
        assert_eq!(c.tine_dx[2], 1.0);
    }

    #[test]
    fn zero_tines_clears_offsets_only() {
        let mut c = base();
        nudge_tine(&mut c, 0, 1);
        nudge_tine(&mut c, 16, -1);
        let (w, cx) = (c.w, c.cx);
        zero_tines(&mut c);
        assert!(c.tine_dx.iter().all(|&d| d == 0.0));
        assert_eq!(c.tine_dx.len(), 17);
        assert_eq!((c.w, c.cx), (w, cx));
    }

    #[test]
    fn cx_clamped_to_half_stage() {
        let mut c = base();
        c.cx = 10_000.0;
        clamp_cx(&mut c, SW);
        assert_eq!(c.cx, SW / 2.0);
        c.cx = -10_000.0;
        clamp_cx(&mut c, SW);
        assert_eq!(c.cx, -SW / 2.0);
        c.cx = 12.0;
        clamp_cx(&mut c, SW);
        assert_eq!(c.cx, 12.0);
    }

    #[test]
    fn reset_keeps_keys() {
        let mut c = Calibration::default_for(SW, SH, 10);
        c.cx = 99.0;
        c.flip = true;
        nudge_tine(&mut c, 1, 1);
        let r = reset_keep_keys(&c, SW, SH);
        assert_eq!(r, Calibration::default_for(SW, SH, 10));
        assert_eq!(r.keys, 10);
        assert_eq!(r.tine_dx.len(), 10);
    }

    #[test]
    fn grab_hits_handles_else_move() {
        let c = base();
        let (l, r) = edge_xs(&c, SW);
        let hit_y = c.hit_y(SH);
        let y = hit_y - HANDLE_RISE;
        assert_eq!(
            grab_at(&c, l + 5.0, y + 5.0, SW, SH),
            Grab::Resize(Side::Left)
        );
        assert_eq!(
            grab_at(&c, r - 20.0, y - 20.0, SW, SH),
            Grab::Resize(Side::Right)
        );
        assert_eq!(grab_at(&c, r + 40.0, y, SW, SH), Grab::Move);
        assert_eq!(grab_at(&c, (l + r) / 2.0, y, SW, SH), Grab::Move);
        assert_eq!(grab_at(&c, l, hit_y + 100.0, SW, SH), Grab::Move);
    }
}
