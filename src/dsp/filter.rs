use std::f32::consts::PI;

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMode {
    LowPass,
    HighPass,
    BandPass,
    Notch,
}

/// Topology-Preserving Transform (Cytomic / Andrew Simper) State Variable Filter.
/// Unconditionally stable under fast modulation and high resonance.
#[derive(Debug, Clone)]
pub struct SvfMono {
    ic1eq: f32,
    ic2eq: f32,
    g: f32,
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    sr: f32,
    last_cutoff: f32,
    last_res: f32,
}

impl SvfMono {
    pub fn new(sr: f32) -> Self {
        let mut s = Self {
            ic1eq: 0.0,
            ic2eq: 0.0,
            g: 0.0,
            k: 1.0,
            a1: 0.0,
            a2: 0.0,
            a3: 0.0,
            sr,
            last_cutoff: -1.0,
            last_res: -1.0,
        };
        s.set_params(1000.0, 0.0);
        s
    }

    #[inline]
    pub fn set_params(&mut self, cutoff_hz: f32, resonance: f32) {
        let fc = cutoff_hz.clamp(20.0, self.sr * 0.45);
        let res = resonance.clamp(0.0, 0.96);
        if (fc - self.last_cutoff).abs() < 0.01 && (res - self.last_res).abs() < 1e-4 {
            return;
        }
        self.last_cutoff = fc;
        self.last_res = res;
        self.g = (PI * fc / self.sr).tan();
        // k = 1/Q; Q ranges from 0.707 (res=0) up to ~16 (res=0.96)
        self.k = 2.0 * (1.0 - res * 0.94);
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
        self.a2 = self.g * self.a1;
        self.a3 = self.g * self.a2;
    }

    #[inline]
    pub fn process(&mut self, v0: f32, mode: FilterMode) -> f32 {
        let v3 = v0 - self.ic2eq;
        let v1 = self.a1 * self.ic1eq + self.a2 * v3;
        let v2 = self.ic2eq + self.a2 * self.ic1eq + self.a3 * v3;
        self.ic1eq = 2.0 * v1 - self.ic1eq;
        self.ic2eq = 2.0 * v2 - self.ic2eq;

        match mode {
            FilterMode::LowPass => v2,
            FilterMode::BandPass => v1,
            FilterMode::HighPass => v0 - self.k * v1 - v2,
            FilterMode::Notch => v0 - self.k * v1,
        }
    }

    #[inline]
    pub fn process_all(&mut self, v0: f32) -> (f32, f32, f32) {
        let v3 = v0 - self.ic2eq;
        let v1 = self.a1 * self.ic1eq + self.a2 * v3;
        let v2 = self.ic2eq + self.a2 * self.ic1eq + self.a3 * v3;
        self.ic1eq = 2.0 * v1 - self.ic1eq;
        self.ic2eq = 2.0 * v2 - self.ic2eq;
        let hp = v0 - self.k * v1 - v2;
        (v2, v1, hp)
    }

    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.ic1eq = 0.0;
        self.ic2eq = 0.0;
    }
}

/// Stereo State Variable Filter with shared coefficient calculation.
#[derive(Debug, Clone)]
pub struct SvfStereo {
    left: SvfMono,
    right: SvfMono,
}

impl SvfStereo {
    pub fn new(sr: f32) -> Self {
        Self {
            left: SvfMono::new(sr),
            right: SvfMono::new(sr),
        }
    }

    #[inline]
    pub fn set_params(&mut self, cutoff_hz: f32, resonance: f32) {
        self.left.set_params(cutoff_hz, resonance);
        self.right.g = self.left.g;
        self.right.k = self.left.k;
        self.right.a1 = self.left.a1;
        self.right.a2 = self.left.a2;
        self.right.a3 = self.left.a3;
        self.right.last_cutoff = self.left.last_cutoff;
        self.right.last_res = self.left.last_res;
    }

    #[inline]
    pub fn process(&mut self, frame: [f32; 2], mode: FilterMode) -> [f32; 2] {
        [
            self.left.process(frame[0], mode),
            self.right.process(frame[1], mode),
        ]
    }
}
