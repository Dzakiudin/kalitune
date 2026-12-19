//! Geometri kalibrasi: posisi jalur relatif ke tengah stage.

use serde::{Deserialize, Serialize};

use crate::layout::layout;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Calibration {
    pub keys: u8,
    pub cx: f64,
    pub w: f64,
    pub hy: f64,
    pub tw: f64,
    pub ppb: f64,
    pub flip: bool,
    pub ppm: f64,
    pub mm_tot: f64,
    pub mm_tine: f64,
    #[serde(default)]
    pub tine_dx: Vec<f64>,
}

/// Jumlah bilah valid; jika tidak ada tata letaknya, pakai 17.
fn valid_keys(keys: u8) -> u8 {
    if layout(keys).is_some() { keys } else { 17 }
}

impl Calibration {
    pub fn default_for(stage_w: f64, stage_h: f64, keys: u8) -> Self {
        let keys = valid_keys(keys);
        let n = keys as usize;
        Self {
            keys,
            cx: 0.0,
            w: (stage_w * 0.94).min(n as f64 * 46.0),
            hy: (stage_h * 0.3).round(),
            tw: 70.0,
            ppb: 110.0,
            flip: false,
            ppm: 3.78,
            mm_tot: 130.0,
            mm_tine: 6.0,
            tine_dx: vec![0.0; n],
        }
    }

    pub fn pitch_px(&self) -> f64 {
        self.w / f64::from(valid_keys(self.keys))
    }

    pub fn lane_x(&self, i: usize, stage_w: f64) -> f64 {
        let n = valid_keys(self.keys) as usize;
        let j = if self.flip {
            n.saturating_sub(1).saturating_sub(i)
        } else {
            i
        };
        let dx = self.tine_dx.get(i).copied().unwrap_or(0.0);
        stage_w / 2.0 + self.cx - self.w / 2.0 + self.pitch_px() * (j as f64 + 0.5) + dx
    }

    pub fn lane_w(&self) -> f64 {
        self.pitch_px() * self.tw / 100.0
    }

    pub fn hit_y(&self, stage_h: f64) -> f64 {
        stage_h - self.hy
    }

    /// Jalur yang pusatnya paling dekat dengan `x`, selama dalam `pitch_px/2`.
    pub fn lane_at(&self, x: f64, stage_w: f64) -> Option<usize> {
        let half = self.pitch_px() / 2.0;
        (0..valid_keys(self.keys) as usize)
            .map(|i| (i, (self.lane_x(i, stage_w) - x).abs()))
            .filter(|&(_, d)| d <= half)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Hitung `w` dan `tw` dari ukuran fisik (mm). False jika masukan tak valid.
    pub fn apply_mm(&mut self) -> bool {
        let keys = valid_keys(self.keys);
        if keys < 2 || !(self.mm_tot > self.mm_tine && self.mm_tine > 0.0) {
            return false;
        }
        let p = (self.mm_tot - self.mm_tine) / f64::from(keys - 1);
        self.w = p * f64::from(keys) * self.ppm;
        self.tw = (self.mm_tine / p * 100.0).round().clamp(30.0, 100.0);
        true
    }

    /// Jepit nilai ke batas wajar. Tidak menyentuh `cx`.
    pub fn clamp(&mut self, stage_w: f64, stage_h: f64) {
        self.keys = valid_keys(self.keys);
        let hy_max = (stage_h - 40.0).max(20.0);
        self.hy = self.hy.clamp(20.0, hy_max);
        let w_max = (stage_w * 3.0).max(60.0);
        self.w = if self.w.is_finite() {
            self.w.clamp(60.0, w_max)
        } else {
            60.0_f64.max(stage_w * 0.94)
        };
        self.ppb = if self.ppb.is_finite() {
            self.ppb.clamp(40.0, 240.0)
        } else {
            110.0
        };
        self.tw = if self.tw.is_finite() {
            self.tw.clamp(30.0, 100.0)
        } else {
            70.0
        };
        self.ppm = if self.ppm.is_finite() {
            self.ppm.clamp(2.0, 14.0)
        } else {
            3.78
        };
        self.tine_dx.resize(self.keys as usize, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f64 = 1e-9;

    fn base() -> Calibration {
        let mut c = Calibration::default_for(400.0, 800.0, 17);
        c.w = 170.0;
        c.cx = 0.0;
        c
    }

    #[test]
    fn clamp_bounds_ppb_tw_ppm() {
        let mut c = base();
        c.ppb = 0.0;
        c.tw = 500.0;
        c.ppm = -1.0;
        c.clamp(400.0, 800.0);
        assert_eq!((c.ppb, c.tw, c.ppm), (40.0, 100.0, 2.0));
        c.ppb = 1e9;
        c.tw = 1.0;
        c.ppm = 99.0;
        c.clamp(400.0, 800.0);
        assert_eq!((c.ppb, c.tw, c.ppm), (240.0, 30.0, 14.0));
        c.ppb = f64::NAN;
        c.tw = f64::INFINITY;
        c.ppm = f64::NAN;
        c.w = f64::NAN;
        c.clamp(400.0, 800.0);
        assert_eq!((c.ppb, c.tw, c.ppm), (110.0, 70.0, 3.78));
        assert!(c.w.is_finite());
    }

    #[test]
    fn lane_positions() {
        let c = base();
        assert!((c.lane_x(0, 400.0) - 120.0).abs() < EPS);
        assert!((c.lane_x(16, 400.0) - 280.0).abs() < EPS);
        assert!((c.lane_x(8, 400.0) - 200.0).abs() < EPS);
    }

    #[test]
    fn flip() {
        let mut c = base();
        c.flip = true;
        assert!((c.lane_x(0, 400.0) - 280.0).abs() < EPS);
    }

    #[test]
    fn per_tine_offset() {
        let mut c = base();
        c.tine_dx[0] = 3.0;
        assert!((c.lane_x(0, 400.0) - 123.0).abs() < EPS);
    }

    #[test]
    fn lane_at() {
        let c = base();
        assert_eq!(c.lane_at(121.0, 400.0), Some(0));
        assert_eq!(c.lane_at(50.0, 400.0), None);
    }

    #[test]
    fn apply_mm() {
        let mut c = base();
        c.ppm = 4.0;
        c.mm_tot = 130.0;
        c.mm_tine = 6.0;
        assert!(c.apply_mm());
        assert!((c.w - 527.0).abs() < 0.01);
        assert_eq!(c.tw, 77.0);

        let mut d = base();
        d.mm_tine = 0.0;
        let before = d.clone();
        assert!(!d.apply_mm());
        assert_eq!(d, before);
    }

    #[test]
    fn rotate_keeps_center() {
        let mut c = Calibration::default_for(800.0, 400.0, 17);
        c.cx = 12.0;
        let (cx, w) = (c.cx, c.w);
        c.clamp(400.0, 800.0);
        assert_eq!(c.cx, cx);
        assert_eq!(c.w, w);
        assert!(c.hy >= 20.0 && c.hy <= 800.0 - 40.0);
    }

    #[test]
    fn serde_old_without_tine_dx() {
        let json = r#"{"keys":17,"cx":0,"w":170,"hy":120,"tw":70,"ppb":110,"flip":false,"ppm":3.78,"mm_tot":130,"mm_tine":6}"#;
        let mut c: Calibration = serde_json::from_str(json).unwrap();
        assert!(c.tine_dx.is_empty());
        c.clamp(400.0, 800.0);
        assert_eq!(c.tine_dx.len(), 17);
    }
}
