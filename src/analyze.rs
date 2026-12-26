use serde::Serialize;

use crate::dsp::filter::{FilterMode, SvfMono};
use crate::dsp::fx::catmull_rom_true_peak;
use crate::dsp::lin_to_db;

#[derive(Debug, Clone, Serialize)]
pub struct BandRatio {
    pub low: f64,
    pub mid: f64,
    pub high: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MixAnalysis {
    pub duration_sec: f64,
    pub sample_rate: u32,
    pub samples: usize,
    pub peak_db: f64,
    pub true_peak_db: f64,
    pub rms_db: f64,
    pub approx_lufs: f64,
    pub clipping: bool,
    pub has_nan: bool,
    pub loop_seam_click_db: f64,
    pub low_mid_high_ratio: BandRatio,
    pub stereo_width: f64,
}

/// Second-order Direct Form II Transposed biquad for ITU-R BS.1770 K-weighting.
#[derive(Debug, Clone)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    fn new(b0: f64, b1: f64, b2: f64, a1: f64, a2: f64) -> Self {
        Self {
            b0,
            b1,
            b2,
            a1,
            a2,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

fn k_weight_filters(sr: u32) -> (Biquad, Biquad) {
    let fs = sr as f64;
    let db = 3.999843853973347_f64;
    let f0 = 1681.974450955533_f64;
    let q = 0.7071752369554196_f64;
    let k = (std::f64::consts::PI * f0 / fs).tan();
    let vh = 10.0_f64.powf(db / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad::new(
        (vh + vb * k / q + k * k) / a0,
        2.0 * (k * k - vh) / a0,
        (vh - vb * k / q + k * k) / a0,
        2.0 * (k * k - 1.0) / a0,
        (1.0 - k / q + k * k) / a0,
    );

    let f_hp = 38.13547087602444_f64;
    let q_hp = 0.5003270373238773_f64;
    let kh = (std::f64::consts::PI * f_hp / fs).tan();
    let ah0 = 1.0 + kh / q_hp + kh * kh;
    let hp = Biquad::new(
        1.0 / ah0,
        -2.0 / ah0,
        1.0 / ah0,
        2.0 * (kh * kh - 1.0) / ah0,
        (1.0 - kh / q_hp + kh * kh) / ah0,
    );

    (shelf, hp)
}

#[inline]
fn round2(v: f32) -> f64 {
    ((v as f64) * 100.0).round() / 100.0
}

#[inline]
fn round3(v: f32) -> f64 {
    ((v as f64) * 1000.0).round() / 1000.0
}

/// Analyze stereo f32 frames and return detailed studio mix telemetry.
pub fn analyze_frames(frames: &[[f32; 2]], sample_rate: u32) -> MixAnalysis {
    let n = frames.len();
    if n == 0 {
        return MixAnalysis {
            duration_sec: 0.0,
            sample_rate,
            samples: 0,
            peak_db: -120.0,
            true_peak_db: -120.0,
            rms_db: -120.0,
            approx_lufs: -120.0,
            clipping: false,
            has_nan: false,
            loop_seam_click_db: -120.0,
            low_mid_high_ratio: BandRatio {
                low: 0.0,
                mid: 0.0,
                high: 0.0,
            },
            stereo_width: 0.0,
        };
    }

    let srf = sample_rate as f32;
    let mut peak: f32 = 0.0;
    let mut true_peak: f32 = 0.0;
    let mut has_nan = false;
    let mut sum_sq: f64 = 0.0;
    let mut mid_sq: f64 = 0.0;
    let mut side_sq: f64 = 0.0;
    let mut k_sq: f64 = 0.0;

    let (mut shelf_l, mut hp_l) = k_weight_filters(sample_rate);
    let (mut shelf_r, mut hp_r) = k_weight_filters(sample_rate);

    let mut xover_low = SvfMono::new(srf);
    xover_low.set_params(250.0, 0.0);
    let mut xover_high = SvfMono::new(srf);
    xover_high.set_params(4000.0, 0.0);

    let mut e_low: f64 = 0.0;
    let mut e_mid: f64 = 0.0;
    let mut e_high: f64 = 0.0;

    for i in 0..n {
        let [l_raw, r_raw] = frames[i];
        if !l_raw.is_finite() || !r_raw.is_finite() {
            has_nan = true;
        }
        let l = if l_raw.is_finite() { l_raw } else { 0.0 };
        let r = if r_raw.is_finite() { r_raw } else { 0.0 };

        let al = l.abs();
        let ar = r.abs();
        if al > peak {
            peak = al;
        }
        if ar > peak {
            peak = ar;
        }

        if i >= 3 {
            let tpl = catmull_rom_true_peak(
                frames[i - 3][0],
                frames[i - 2][0],
                frames[i - 1][0],
                l,
            );
            let tpr = catmull_rom_true_peak(
                frames[i - 3][1],
                frames[i - 2][1],
                frames[i - 1][1],
                r,
            );
            true_peak = true_peak.max(tpl).max(tpr);
        } else {
            true_peak = true_peak.max(al).max(ar);
        }

        let ld = l as f64;
        let rd = r as f64;
        sum_sq += 0.5 * (ld * ld + rd * rd);

        let m = 0.5 * (ld + rd);
        let s = 0.5 * (ld - rd);
        mid_sq += m * m;
        side_sq += s * s;

        let kl = hp_l.process(shelf_l.process(ld));
        let kr = hp_r.process(shelf_r.process(rd));
        k_sq += kl * kl + kr * kr;

        let mono = 0.5 * (l + r);
        let (low, _bp1, mid_hi) = xover_low.process_all(mono);
        let mid = xover_high.process(mid_hi, FilterMode::LowPass);
        let high = mid_hi - mid;

        e_low += (low as f64) * (low as f64);
        e_mid += (mid as f64) * (mid as f64);
        e_high += (high as f64) * (high as f64);
    }

    let nf = n as f64;
    let rms = (sum_sq / nf).sqrt() as f32;
    let peak_db = lin_to_db(peak);
    let true_peak_db = lin_to_db(true_peak);
    let rms_db = lin_to_db(rms);

    let mean_k = k_sq / nf;
    let approx_lufs = if mean_k > 1e-12 {
        (-0.691 + 10.0 * mean_k.log10()) as f32
    } else {
        -120.0
    };

    let clipping = peak >= 0.995 || true_peak >= 1.001;

    let loop_seam_click_db = if n >= 4 {
        let seam_err = |ch: usize| -> f32 {
            let x_prev2 = frames[n - 2][ch];
            let x_prev1 = frames[n - 1][ch];
            let x_0 = frames[0][ch];
            let x_1 = frames[1][ch];
            let expected_slope = 0.5 * ((x_prev1 - x_prev2) + (x_1 - x_0));
            ((x_0 - x_prev1) - expected_slope).abs()
        };
        let click = seam_err(0).max(seam_err(1));
        lin_to_db(click)
    } else {
        -120.0
    };

    let e_tot = e_low + e_mid + e_high + 1e-18;
    let low_ratio = (e_low / e_tot) as f32;
    let mid_ratio = (e_mid / e_tot) as f32;
    let high_ratio = (e_high / e_tot) as f32;

    let mid_rms = (mid_sq / nf).sqrt();
    let side_rms = (side_sq / nf).sqrt();
    let stereo_width = if mid_rms + side_rms > 1e-12 {
        (side_rms / (mid_rms + side_rms)) as f32
    } else {
        0.0
    };

    let duration_sec = ((nf / sample_rate as f64) * 10000.0).round() / 10000.0;

    MixAnalysis {
        duration_sec,
        sample_rate,
        samples: n,
        peak_db: round2(peak_db),
        true_peak_db: round2(true_peak_db),
        rms_db: round2(rms_db),
        approx_lufs: round2(approx_lufs),
        clipping,
        has_nan,
        loop_seam_click_db: round2(loop_seam_click_db),
        low_mid_high_ratio: BandRatio {
            low: round3(low_ratio),
            mid: round3(mid_ratio),
            high: round3(high_ratio),
        },
        stereo_width: round3(stereo_width),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn seam_click_detects_discontinuity_vs_smooth_loop() {
        let sr = 44100u32;
        let n = 4410;
        let smooth: Vec<[f32; 2]> = (0..n)
            .map(|i| {
                let s = (TAU * 100.0 * (i as f32) / (sr as f32)).sin() * 0.5;
                [s, s]
            })
            .collect();
        let a_smooth = analyze_frames(&smooth, sr);
        assert!(!a_smooth.has_nan);
        assert!(
            a_smooth.loop_seam_click_db < -60.0,
            "Expected smooth seam < -60 dB, got {}",
            a_smooth.loop_seam_click_db
        );

        let mut clicky = smooth;
        clicky[0] = [0.6, 0.6];
        let a_clicky = analyze_frames(&clicky, sr);
        assert!(
            a_clicky.loop_seam_click_db > -15.0,
            "Expected clicky seam > -15 dB, got {}",
            a_clicky.loop_seam_click_db
        );
    }
}
