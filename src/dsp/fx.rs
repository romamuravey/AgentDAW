use std::f32::consts::PI;

use super::db_to_lin;
use super::filter::{FilterMode, SvfStereo};

/// Replace NaN/Inf with 0.0 to guarantee numerical stability.
#[inline]
pub fn sanitize_frame(frame: [f32; 2]) -> [f32; 2] {
    let l = if frame[0].is_finite() { frame[0] } else { 0.0 };
    let r = if frame[1].is_finite() { frame[1] } else { 0.0 };
    [l, r]
}

/// Soft saturation with smooth tanh waveshaping and gain compensation.
#[inline]
pub fn soft_saturate_stereo(frame: [f32; 2], drive: f32) -> [f32; 2] {
    let d = drive.clamp(0.0, 1.0);
    if d <= 1e-4 {
        return frame;
    }
    let pre_gain = 1.0 + d * 7.5;
    let norm = 1.0 / (1.0 + d * 0.45);
    let shape = |x: f32| -> f32 {
        let g = x * pre_gain;
        let shaped = (g + 0.08 * d * g * g).tanh();
        shaped * norm
    };
    [shape(frame[0]), shape(frame[1])]
}

/// Guitar amp overdrive / high-gain distortion + 24 dB/oct speaker cabinet simulator.
#[derive(Debug, Clone)]
pub struct OverdriveCab {
    overdrive: f32,
    distortion: f32,
    active: bool,
    pre_hp: SvfStereo,
    pre_mid: SvfStereo,
    cab_lp1: SvfStereo,
    cab_lp2: SvfStereo,
    cab_hp: SvfStereo,
}

impl OverdriveCab {
    pub fn new(sr: f32, overdrive: f32, distortion: f32, cabinet_hz: Option<f32>) -> Self {
        let od = overdrive.clamp(0.0, 1.0);
        let dist = distortion.clamp(0.0, 1.0);
        let active = od > 1e-4 || dist > 1e-4 || cabinet_hz.is_some();

        let mut pre_hp = SvfStereo::new(sr);
        pre_hp.set_params(110.0, 0.0);

        let mut pre_mid = SvfStereo::new(sr);
        pre_mid.set_params(950.0, 0.35);

        let cab_fc = cabinet_hz.unwrap_or(3800.0).clamp(400.0, 16000.0);
        let mut cab_lp1 = SvfStereo::new(sr);
        cab_lp1.set_params(cab_fc, 0.28);
        let mut cab_lp2 = SvfStereo::new(sr);
        cab_lp2.set_params(cab_fc * 1.12, 0.15);

        let mut cab_hp = SvfStereo::new(sr);
        cab_hp.set_params(85.0, 0.05);

        Self {
            overdrive: od,
            distortion: dist,
            active,
            pre_hp,
            pre_mid,
            cab_lp1,
            cab_lp2,
            cab_hp,
        }
    }

    #[inline]
    pub fn process(&mut self, mut frame: [f32; 2]) -> [f32; 2] {
        if !self.active {
            return frame;
        }
        // Tight pre-amp HP + subtle Tube Screamer mid push before clipping
        let tight = self.pre_hp.process(frame, FilterMode::HighPass);
        let mid_bump = self.pre_mid.process(tight, FilterMode::BandPass);
        let mid_amt = 0.45 * self.overdrive + 0.35 * self.distortion;
        frame = [
            tight[0] + mid_bump[0] * mid_amt,
            tight[1] + mid_bump[1] * mid_amt,
        ];

        // Stage 1: Asymmetric tube overdrive
        if self.overdrive > 1e-4 {
            let g = 1.0 + self.overdrive * 11.0;
            let shape = |x: f32| -> f32 {
                let v = x * g;
                if v >= 0.0 {
                    (v * 1.15).tanh()
                } else {
                    (v * 0.85).tanh()
                }
            };
            frame = [shape(frame[0]), shape(frame[1])];
        }

        // Stage 2: High-gain solid-state / metal distortion
        if self.distortion > 1e-4 {
            let g = 1.0 + self.distortion * 24.0;
            let shape = |x: f32| -> f32 {
                let v = x * g;
                let s = (v + 0.12 * v * v).tanh();
                // Gentle hard-knee bite
                (s * 1.35).clamp(-0.98, 0.98) * 0.78
            };
            frame = [shape(frame[0]), shape(frame[1])];
        }

        // Speaker cabinet 24 dB/oct lowpass + sub-rumble highpass
        let c1 = self.cab_lp1.process(frame, FilterMode::LowPass);
        let c2 = self.cab_lp2.process(c1, FilterMode::LowPass);
        let out = self.cab_hp.process(c2, FilterMode::HighPass);
        // Gentle output makeup
        let norm = if self.distortion > 0.3 { 0.85 } else { 0.95 };
        [out[0] * norm, out[1] * norm]
    }
}

/// Stereo Direct Form II Transposed biquad used for 3-band EQ.
#[derive(Debug, Clone)]
struct StereoBiquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1_l: f32,
    z2_l: f32,
    z1_r: f32,
    z2_r: f32,
    bypass: bool,
}

impl StereoBiquad {
    fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
            bypass: true,
        }
    }

    fn low_shelf(sr: f32, freq_hz: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.05 {
            return Self::identity();
        }
        let a = 10.0_f32.powf(gain_db.clamp(-18.0, 18.0) / 40.0);
        let w0 = 2.0 * PI * freq_hz.clamp(40.0, sr * 0.4) / sr;
        let cos_w = w0.cos();
        let sin_w = w0.sin();
        let alpha = sin_w * 0.5 * 2.0_f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w - two_sqrt_a_alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
            bypass: false,
        }
    }

    fn high_shelf(sr: f32, freq_hz: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.05 {
            return Self::identity();
        }
        let a = 10.0_f32.powf(gain_db.clamp(-18.0, 18.0) / 40.0);
        let w0 = 2.0 * PI * freq_hz.clamp(200.0, sr * 0.44) / sr;
        let cos_w = w0.cos();
        let sin_w = w0.sin();
        let alpha = sin_w * 0.5 * 2.0_f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w - two_sqrt_a_alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
            bypass: false,
        }
    }

    fn peaking(sr: f32, freq_hz: f32, q: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.05 {
            return Self::identity();
        }
        let a = 10.0_f32.powf(gain_db.clamp(-18.0, 18.0) / 40.0);
        let w0 = 2.0 * PI * freq_hz.clamp(120.0, sr * 0.42) / sr;
        let cos_w = w0.cos();
        let alpha = w0.sin() / (2.0 * q.clamp(0.3, 6.0));

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w;
        let a2 = 1.0 - alpha / a;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
            bypass: false,
        }
    }

    #[inline]
    fn process(&mut self, frame: [f32; 2]) -> [f32; 2] {
        if self.bypass {
            return frame;
        }
        let xl = frame[0];
        let yl = self.b0 * xl + self.z1_l;
        self.z1_l = self.b1 * xl - self.a1 * yl + self.z2_l;
        self.z2_l = self.b2 * xl - self.a2 * yl;

        let xr = frame[1];
        let yr = self.b0 * xr + self.z1_r;
        self.z1_r = self.b1 * xr - self.a1 * yr + self.z2_r;
        self.z2_r = self.b2 * xr - self.a2 * yr;

        [yl, yr]
    }
}

/// Stereo 3-band EQ (Low Shelf @ 200 Hz, Peaking Mid @ mid_hz, High Shelf @ 4500 Hz).
#[derive(Debug, Clone)]
pub struct Eq3Band {
    low: StereoBiquad,
    mid: StereoBiquad,
    high: StereoBiquad,
    active: bool,
}

impl Eq3Band {
    pub fn new(sr: f32, low_db: f32, mid_db: f32, high_db: f32, mid_hz: f32) -> Self {
        let active = low_db.abs() >= 0.05 || mid_db.abs() >= 0.05 || high_db.abs() >= 0.05;
        Self {
            low: StereoBiquad::low_shelf(sr, 200.0, low_db),
            mid: StereoBiquad::peaking(sr, mid_hz.clamp(250.0, 5000.0), 1.0, mid_db),
            high: StereoBiquad::high_shelf(sr, 4500.0, high_db),
            active,
        }
    }

    #[inline]
    pub fn process(&mut self, frame: [f32; 2]) -> [f32; 2] {
        if !self.active {
            return frame;
        }
        let a = self.low.process(frame);
        let b = self.mid.process(a);
        self.high.process(b)
    }
}

/// Real sidechain ducking envelope follower driven by kick triggers.
#[derive(Debug, Clone)]
pub struct SidechainBus {
    env: f32,
    target: f32,
    attack_coeff: f32,
    release_coeff: f32,
    hold_samples: usize,
    hold_counter: usize,
}

impl SidechainBus {
    pub fn new(sr: f32, bpm: f32) -> Self {
        let beat_sec = 60.0 / bpm.clamp(40.0, 260.0);
        let release_sec = (beat_sec * 0.36).clamp(0.09, 0.24);
        let attack_sec = 0.003;
        Self {
            env: 0.0,
            target: 0.0,
            attack_coeff: (-4.5 / (attack_sec * sr)).exp(),
            release_coeff: (-3.2 / (release_sec * sr)).exp(),
            hold_samples: (0.015 * sr) as usize,
            hold_counter: 0,
        }
    }

    #[inline]
    pub fn trigger(&mut self, strength: f32) {
        let s = strength.clamp(0.0, 1.0);
        if s > 0.05 {
            self.hold_counter = self.hold_samples;
            self.target = self.target.max(s);
        }
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        if self.hold_counter > 0 {
            self.hold_counter -= 1;
            self.env = self.target - (self.target - self.env) * self.attack_coeff;
        } else {
            self.target = 0.0;
            self.env *= self.release_coeff;
            if self.env < 1e-4 {
                self.env = 0.0;
            }
        }
        self.env
    }

    #[inline]
    pub fn duck_gain(sc_env: f32, amount: f32) -> f32 {
        let a = amount.clamp(0.0, 1.0);
        (1.0 - a * 0.88 * sc_env).clamp(0.08, 1.0)
    }
}

/// BPM-synced stereo ping-pong delay with feedback damping filters.
#[derive(Debug, Clone)]
pub struct StereoPingPongDelay {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    write_pos: usize,
    delay_l: usize,
    delay_r: usize,
    feedback: f32,
    hp: SvfStereo,
    lp: SvfStereo,
}

impl StereoPingPongDelay {
    pub fn new(sr: f32, bpm: f32, division_sixteenths: f32, feedback: f32) -> Self {
        let sixteenth_sec = 60.0 / bpm.clamp(40.0, 260.0) / 4.0;
        let delay_sec = (sixteenth_sec * division_sixteenths.clamp(1.0, 16.0)).clamp(0.04, 1.5);
        let delay_l = ((delay_sec * sr).round() as usize).max(64);
        let delay_r = delay_l;
        let cap = delay_l + 64;

        let mut hp = SvfStereo::new(sr);
        hp.set_params(220.0, 0.0);
        let mut lp = SvfStereo::new(sr);
        lp.set_params(4200.0, 0.1);

        Self {
            buf_l: vec![0.0; cap],
            buf_r: vec![0.0; cap],
            write_pos: 0,
            delay_l,
            delay_r,
            feedback: feedback.clamp(0.0, 0.85),
            hp,
            lp,
        }
    }

    #[inline]
    pub fn process(&mut self, input: [f32; 2]) -> [f32; 2] {
        let len = self.buf_l.len();
        let read_l = (self.write_pos + len - self.delay_l) % len;
        let read_r = (self.write_pos + len - self.delay_r) % len;

        let out_l = self.buf_l[read_l];
        let out_r = self.buf_r[read_r];

        let filtered = self.lp.process(
            self.hp.process([out_l, out_r], FilterMode::HighPass),
            FilterMode::LowPass,
        );

        let mono_in = 0.5 * (input[0] + input[1]);
        self.buf_l[self.write_pos] = mono_in + filtered[1] * self.feedback;
        self.buf_r[self.write_pos] = input[1] * 0.25 + filtered[0] * self.feedback;

        self.write_pos = (self.write_pos + 1) % len;
        [out_l, out_r]
    }
}

/// Freeverb-style Schroeder comb + allpass algorithmic stereo reverb.
#[derive(Debug, Clone)]
struct Comb {
    buf: Vec<f32>,
    idx: usize,
    filter_store: f32,
    damp1: f32,
    damp2: f32,
    feedback: f32,
}

impl Comb {
    fn new(size: usize, feedback: f32, damp: f32) -> Self {
        Self {
            buf: vec![0.0; size.max(1)],
            idx: 0,
            filter_store: 0.0,
            damp1: damp,
            damp2: 1.0 - damp,
            feedback,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let output = self.buf[self.idx];
        self.filter_store = output * self.damp2 + self.filter_store * self.damp1;
        if self.filter_store.abs() < 1e-18 {
            self.filter_store = 0.0;
        }
        self.buf[self.idx] = input + self.filter_store * self.feedback;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

#[derive(Debug, Clone)]
struct Allpass {
    buf: Vec<f32>,
    idx: usize,
    feedback: f32,
}

impl Allpass {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size.max(1)],
            idx: 0,
            feedback: 0.5,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let bufout = self.buf[self.idx];
        let output = -input + bufout;
        self.buf[self.idx] = input + bufout * self.feedback;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

const COMB_TUNINGS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASS_TUNINGS: [usize; 4] = [556, 441, 341, 225];
const STEREO_SPREAD: usize = 23;

#[derive(Debug, Clone)]
pub struct StereoReverb {
    combs_l: Vec<Comb>,
    combs_r: Vec<Comb>,
    allpasses_l: Vec<Allpass>,
    allpasses_r: Vec<Allpass>,
    input_hp: SvfStereo,
    width: f32,
}

impl StereoReverb {
    pub fn new(sr: f32, room_size: f32, damp: f32) -> Self {
        let scale = sr / 44100.0;
        let feedback = (0.70 + room_size.clamp(0.0, 1.0) * 0.25).min(0.95);
        let d = (damp.clamp(0.0, 1.0) * 0.65).clamp(0.05, 0.75);

        let combs_l = COMB_TUNINGS
            .iter()
            .map(|&t| Comb::new(((t as f32) * scale).round() as usize, feedback, d))
            .collect();
        let combs_r = COMB_TUNINGS
            .iter()
            .map(|&t| {
                Comb::new(
                    (((t + STEREO_SPREAD) as f32) * scale).round() as usize,
                    feedback,
                    d,
                )
            })
            .collect();

        let allpasses_l = ALLPASS_TUNINGS
            .iter()
            .map(|&t| Allpass::new(((t as f32) * scale).round() as usize))
            .collect();
        let allpasses_r = ALLPASS_TUNINGS
            .iter()
            .map(|&t| Allpass::new((((t + STEREO_SPREAD) as f32) * scale).round() as usize))
            .collect();

        let mut input_hp = SvfStereo::new(sr);
        input_hp.set_params(160.0, 0.0);

        Self {
            combs_l,
            combs_r,
            allpasses_l,
            allpasses_r,
            input_hp,
            width: 0.9,
        }
    }

    #[inline]
    pub fn process(&mut self, input: [f32; 2]) -> [f32; 2] {
        let cleaned = self.input_hp.process(input, FilterMode::HighPass);
        let mono_in = (cleaned[0] + cleaned[1]) * 0.015;

        let mut out_l = 0.0;
        let mut out_r = 0.0;
        for c in &mut self.combs_l {
            out_l += c.process(mono_in);
        }
        for c in &mut self.combs_r {
            out_r += c.process(mono_in);
        }
        for ap in &mut self.allpasses_l {
            out_l = ap.process(out_l);
        }
        for ap in &mut self.allpasses_r {
            out_r = ap.process(out_r);
        }

        let wet1 = 0.5 * (1.0 + self.width);
        let wet2 = 0.5 * (1.0 - self.width);
        [out_l * wet1 + out_r * wet2, out_r * wet1 + out_l * wet2]
    }
}

/// Stereo master-bus VCA Glue Compressor.
#[derive(Debug, Clone)]
pub struct GlueCompressor {
    threshold_db: f32,
    ratio: f32,
    knee_db: f32,
    makeup_lin: f32,
    attack_coeff: f32,
    release_coeff: f32,
    env: f32,
    enabled: bool,
}

impl GlueCompressor {
    pub fn new(sr: f32, enabled: bool) -> Self {
        Self {
            threshold_db: -11.0,
            ratio: 2.8,
            knee_db: 4.0,
            makeup_lin: db_to_lin(2.2),
            attack_coeff: (-1.0 / (0.010 * sr)).exp(),
            release_coeff: (-1.0 / (0.110 * sr)).exp(),
            env: 0.0,
            enabled,
        }
    }

    #[inline]
    pub fn process(&mut self, frame: [f32; 2]) -> [f32; 2] {
        if !self.enabled {
            return frame;
        }
        let detector = frame[0].abs().max(frame[1].abs());
        if detector > self.env {
            self.env = self.attack_coeff * self.env + (1.0 - self.attack_coeff) * detector;
        } else {
            self.env = self.release_coeff * self.env + (1.0 - self.release_coeff) * detector;
        }

        let in_db = if self.env > 1e-6 {
            20.0 * self.env.log10()
        } else {
            -120.0
        };

        let over = in_db - self.threshold_db;
        let half_knee = self.knee_db * 0.5;
        let gain_reduction_db = if over <= -half_knee {
            0.0
        } else if over >= half_knee {
            over * (1.0 - 1.0 / self.ratio)
        } else {
            let x = over + half_knee;
            (1.0 - 1.0 / self.ratio) * x * x / (2.0 * self.knee_db)
        };

        let gain = db_to_lin(-gain_reduction_db) * self.makeup_lin;
        [frame[0] * gain, frame[1] * gain]
    }
}

/// 4x cubic Catmull-Rom inter-sample true-peak estimator for 4 consecutive samples.
#[inline]
pub fn catmull_rom_true_peak(p0: f32, p1: f32, p2: f32, p3: f32) -> f32 {
    let mut peak = p1.abs().max(p2.abs());
    let a = -0.5 * p0 + 1.5 * p1 - 1.5 * p2 + 0.5 * p3;
    let b = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
    let c = -0.5 * p0 + 0.5 * p2;
    let d = p1;
    for &t in &[0.25_f32, 0.5_f32, 0.75_f32] {
        let v = (((a * t + b) * t + c) * t + d).abs();
        if v > peak {
            peak = v;
        }
    }
    peak
}

/// True-peak lookahead brickwall limiter at -1.0 dBTP ceiling (guaranteed 0 clipping, 0 NaN).
#[derive(Debug, Clone)]
pub struct LookaheadLimiter {
    delay: Vec<[f32; 2]>,
    peaks: Vec<f32>,
    pos: usize,
    lookahead: usize,
    ceiling: f32,
    gain: f32,
    attack_coeff: f32,
    release_coeff: f32,
    hist: [[f32; 2]; 4],
}

impl LookaheadLimiter {
    pub fn new(sr: f32, ceiling_db: f32) -> Self {
        let lookahead = ((0.005 * sr).round() as usize).max(16);
        let ceiling = db_to_lin(ceiling_db.min(-0.1));
        Self {
            delay: vec![[0.0, 0.0]; lookahead],
            peaks: vec![0.0; lookahead],
            pos: 0,
            lookahead,
            ceiling,
            gain: 1.0,
            attack_coeff: (-4.0 / (lookahead as f32)).exp(),
            release_coeff: (-1.0 / (0.065 * sr)).exp(),
            hist: [[0.0, 0.0]; 4],
        }
    }

    pub fn latency_samples(&self) -> usize {
        self.lookahead
    }

    #[inline]
    pub fn process(&mut self, raw_input: [f32; 2]) -> [f32; 2] {
        let input = sanitize_frame(raw_input);
        self.hist[0] = self.hist[1];
        self.hist[1] = self.hist[2];
        self.hist[2] = self.hist[3];
        self.hist[3] = input;

        // 4x inter-sample true-peak detection
        let tp_l = catmull_rom_true_peak(
            self.hist[0][0],
            self.hist[1][0],
            self.hist[2][0],
            self.hist[3][0],
        );
        let tp_r = catmull_rom_true_peak(
            self.hist[0][1],
            self.hist[1][1],
            self.hist[2][1],
            self.hist[3][1],
        );
        let tp = tp_l.max(tp_r).max(input[0].abs()).max(input[1].abs());

        let delayed = self.delay[self.pos];
        self.delay[self.pos] = input;
        self.peaks[self.pos] = tp;
        self.pos = (self.pos + 1) % self.lookahead;

        let mut window_peak = 0.0_f32;
        for &p in &self.peaks {
            if p > window_peak {
                window_peak = p;
            }
        }

        let target_gain = if window_peak > self.ceiling {
            self.ceiling / window_peak
        } else {
            1.0
        };

        if target_gain < self.gain {
            self.gain = self.attack_coeff * self.gain + (1.0 - self.attack_coeff) * target_gain;
        } else {
            self.gain = self.release_coeff * self.gain + (1.0 - self.release_coeff) * target_gain;
        }

        let mut out_l = delayed[0] * self.gain;
        let mut out_r = delayed[1] * self.gain;
        let out_peak = out_l.abs().max(out_r.abs());
        if out_peak > self.ceiling {
            let s = self.ceiling / out_peak;
            out_l *= s;
            out_r *= s;
        }
        sanitize_frame([out_l, out_r])
    }
}
