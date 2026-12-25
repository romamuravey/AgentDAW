use super::db_to_lin;
use super::filter::{FilterMode, SvfStereo};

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
        // Subtle 2nd-harmonic warmth + tanh clipping
        let shaped = (g + 0.08 * d * g * g).tanh();
        shaped * norm
    };
    [shape(frame[0]), shape(frame[1])]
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
        // Release time scales musically with tempo (~0.36 of a beat, clamped 90..240ms)
        let beat_sec = 60.0 / bpm.clamp(40.0, 260.0);
        let release_sec = (beat_sec * 0.36).clamp(0.09, 0.24);
        let attack_sec = 0.003; // Smooth 3 ms attack prevents any click on kick transient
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
        // Slightly offset or matched ping-pong bounce (R = L)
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

        // Ping-pong cross-feed: mono-summed input enters L first, bounces L -> R -> L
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
        // Flush denormals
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

/// True lookahead brickwall limiter at -1.0 dBFS ceiling (guaranteed 0 clipping).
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
}

impl LookaheadLimiter {
    pub fn new(sr: f32, ceiling_db: f32) -> Self {
        let lookahead = ((0.005 * sr).round() as usize).max(16); // 5 ms lookahead (~220 samples)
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
        }
    }

    pub fn latency_samples(&self) -> usize {
        self.lookahead
    }

    #[inline]
    pub fn process(&mut self, input: [f32; 2]) -> [f32; 2] {
        let delayed = self.delay[self.pos];
        self.delay[self.pos] = input;
        self.peaks[self.pos] = input[0].abs().max(input[1].abs());
        self.pos = (self.pos + 1) % self.lookahead;

        // Find peak across the entire lookahead window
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

        // Apply smoothed gain + strict brickwall ceiling clamp on delayed signal
        let mut out_l = delayed[0] * self.gain;
        let mut out_r = delayed[1] * self.gain;
        let out_peak = out_l.abs().max(out_r.abs());
        if out_peak > self.ceiling {
            let s = self.ceiling / out_peak;
            out_l *= s;
            out_r *= s;
        }
        [out_l, out_r]
    }
}
