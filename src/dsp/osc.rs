use super::{Rng, TWO_PI};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wave {
    Sine,
    Saw,
    Pulse,
    Triangle,
}

#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// Band-limited PolyBLEP oscillator (Sine, Saw, Pulse with PWM, Triangle).
#[derive(Debug, Clone)]
pub struct PolyBlepOsc {
    phase: f32,
    tri_integrator: f32,
    sr: f32,
}

impl PolyBlepOsc {
    pub fn new(sr: f32, initial_phase: f32) -> Self {
        Self {
            phase: initial_phase.rem_euclid(1.0),
            tri_integrator: 0.0,
            sr,
        }
    }

    #[inline]
    pub fn next(&mut self, freq_hz: f32, wave: Wave, pulse_width: f32) -> f32 {
        let dt = (freq_hz / self.sr).clamp(1e-6, 0.49);
        let t = self.phase;

        let out = match wave {
            Wave::Sine => (t * TWO_PI).sin(),
            Wave::Saw => {
                let naive = 2.0 * t - 1.0;
                naive - poly_blep(t, dt)
            }
            Wave::Pulse => {
                let pw = pulse_width.clamp(0.05, 0.95);
                let naive = if t < pw { 1.0 } else { -1.0 };
                let mut v = naive + poly_blep(t, dt);
                let t2 = (t + 1.0 - pw).rem_euclid(1.0);
                v -= poly_blep(t2, dt);
                v
            }
            Wave::Triangle => {
                // Leaky integration of band-limited 50% square wave
                let sq = if t < 0.5 { 1.0 } else { -1.0 }
                    + poly_blep(t, dt)
                    - poly_blep((t + 0.5).rem_euclid(1.0), dt);
                self.tri_integrator = dt * 4.0 * sq + (1.0 - dt * 1.5) * self.tri_integrator;
                self.tri_integrator.clamp(-1.0, 1.0)
            }
        };

        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        out
    }
}

/// 7-voice stereo Supersaw with classic JP-8000 detune curve and stereo spread.
#[derive(Debug, Clone)]
pub struct Supersaw {
    phases: [f32; 7],
    sr: f32,
}

const SUPERSAW_DETUNE: [f32; 7] = [-0.110, -0.062, -0.020, 0.0, 0.020, 0.062, 0.110];
const SUPERSAW_PAN: [f32; 7] = [-0.85, 0.70, -0.45, 0.0, 0.45, -0.70, 0.85];
const SUPERSAW_GAIN: [f32; 7] = [0.65, 0.78, 0.88, 1.0, 0.88, 0.78, 0.65];

impl Supersaw {
    pub fn new(sr: f32, rng: &mut Rng) -> Self {
        let mut phases = [0.0; 7];
        for p in &mut phases {
            *p = rng.next_f32();
        }
        Self { phases, sr }
    }

    #[inline]
    pub fn next(&mut self, freq_hz: f32, detune_amount: f32, stereo_spread: f32) -> [f32; 2] {
        let mut l = 0.0;
        let mut r = 0.0;
        let det = detune_amount.clamp(0.0, 1.0) * 0.28; // up to ~±3% max detune
        let spread = stereo_spread.clamp(0.0, 1.0);

        for i in 0..7 {
            let ratio = 1.0 + SUPERSAW_DETUNE[i] * det;
            let dt = (freq_hz * ratio / self.sr).clamp(1e-6, 0.49);
            let t = self.phases[i];
            let s = (2.0 * t - 1.0) - poly_blep(t, dt);

            self.phases[i] += dt;
            if self.phases[i] >= 1.0 {
                self.phases[i] -= 1.0;
            }

            let pan = SUPERSAW_PAN[i] * spread;
            let gl = (0.5 * (1.0 - pan)).sqrt();
            let gr = (0.5 * (1.0 + pan)).sqrt();
            let g = SUPERSAW_GAIN[i];
            l += s * g * gl;
            r += s * g * gr;
        }

        // Normalize 7 voices
        let norm = 0.28;
        [l * norm, r * norm]
    }
}

/// 2-operator FM synthesizer with modulator feedback and dynamic modulation index.
#[derive(Debug, Clone)]
pub struct Fm2Op {
    c_phase: f32,
    m_phase: f32,
    m_prev: f32,
    sr: f32,
}

impl Fm2Op {
    pub fn new(sr: f32, initial_phase: f32) -> Self {
        Self {
            c_phase: initial_phase.rem_euclid(1.0),
            m_phase: initial_phase.rem_euclid(1.0),
            m_prev: 0.0,
            sr,
        }
    }

    #[inline]
    pub fn next(&mut self, freq_hz: f32, mod_ratio: f32, mod_index: f32, mod_feedback: f32) -> f32 {
        let dt_c = (freq_hz / self.sr).clamp(1e-6, 0.49);
        let dt_m = (freq_hz * mod_ratio / self.sr).clamp(1e-6, 0.49);

        let m = (self.m_phase * TWO_PI + self.m_prev * mod_feedback).sin();
        self.m_prev = m;
        let c = (self.c_phase * TWO_PI + m * mod_index).sin();

        self.c_phase += dt_c;
        if self.c_phase >= 1.0 {
            self.c_phase -= 1.0;
        }
        self.m_phase += dt_m;
        if self.m_phase >= 1.0 {
            self.m_phase -= 1.0;
        }
        c
    }
}

/// White and Pink (Paul Kellet 7-pole) noise generator.
#[derive(Debug, Clone)]
pub struct NoiseGen {
    rng: Rng,
    b0: f32,
    b1: f32,
    b2: f32,
    b3: f32,
    b4: f32,
    b5: f32,
    b6: f32,
}

impl NoiseGen {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed),
            b0: 0.0,
            b1: 0.0,
            b2: 0.0,
            b3: 0.0,
            b4: 0.0,
            b5: 0.0,
            b6: 0.0,
        }
    }

    #[inline]
    pub fn white(&mut self) -> f32 {
        self.rng.next_bipolar()
    }

    #[inline]
    pub fn pink(&mut self) -> f32 {
        let w = self.rng.next_bipolar();
        self.b0 = 0.99886 * self.b0 + w * 0.0555179;
        self.b1 = 0.99332 * self.b1 + w * 0.0750759;
        self.b2 = 0.96900 * self.b2 + w * 0.1538520;
        self.b3 = 0.86650 * self.b3 + w * 0.3104856;
        self.b4 = 0.55000 * self.b4 + w * 0.5329522;
        self.b5 = -0.7616 * self.b5 - w * 0.0168980;
        let pink = self.b0 + self.b1 + self.b2 + self.b3 + self.b4 + self.b5 + self.b6 + w * 0.5362;
        self.b6 = w * 0.115926;
        (pink * 0.11).clamp(-1.0, 1.0)
    }
}
