/// Click-free exponential ADSR envelope generator.
#[derive(Debug, Clone)]
pub struct Adsr {
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
    sr: f32,
    stage: EnvStage,
    level: f32,
    attack_rate: f32,
    decay_coeff: f32,
    release_coeff: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EnvStage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

impl Adsr {
    pub fn new(attack: f32, decay: f32, sustain: f32, release: f32, sr: f32) -> Self {
        let a = attack.max(0.001);
        let d = decay.max(0.002);
        let r = release.max(0.002);
        let s = sustain.clamp(0.0, 1.0);

        // Exponential approach target ~ -60 dB (e^-6.9 ≈ 0.001)
        let attack_rate = 1.0 / (a * sr);
        let decay_coeff = (-5.5 / (d * sr)).exp();
        let release_coeff = (-6.0 / (r * sr)).exp();

        Self {
            attack: a,
            decay: d,
            sustain: s,
            release: r,
            sr,
            stage: EnvStage::Idle,
            level: 0.0,
            attack_rate,
            decay_coeff,
            release_coeff,
        }
    }

    pub fn trigger(&mut self) {
        self.stage = EnvStage::Attack;
        // Don't zero level abruptly if retriggered, prevents clicks
        let _ = (self.attack, self.decay, self.release, self.sr);
    }

    pub fn release(&mut self) {
        if self.stage != EnvStage::Idle {
            self.stage = EnvStage::Release;
        }
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        self.stage != EnvStage::Idle
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        match self.stage {
            EnvStage::Idle => 0.0,
            EnvStage::Attack => {
                // Slightly curved attack for punch without click
                self.level += self.attack_rate * (1.15 - 0.15 * self.level);
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = EnvStage::Decay;
                }
                self.level
            }
            EnvStage::Decay => {
                self.level = self.sustain + (self.level - self.sustain) * self.decay_coeff;
                if (self.level - self.sustain).abs() < 1e-4 {
                    self.level = self.sustain;
                    self.stage = EnvStage::Sustain;
                }
                self.level
            }
            EnvStage::Sustain => self.level,
            EnvStage::Release => {
                self.level *= self.release_coeff;
                if self.level < 1e-4 {
                    self.level = 0.0;
                    self.stage = EnvStage::Idle;
                }
                self.level
            }
        }
    }
}

/// Fast exponential decay envelope (great for pitch envelopes, kicks, percussion, FM index).
#[derive(Debug, Clone)]
pub struct ExpDecay {
    level: f32,
    coeff: f32,
}

impl ExpDecay {
    pub fn new(time_sec: f32, sr: f32) -> Self {
        let t = time_sec.max(0.0005);
        Self {
            level: 1.0,
            coeff: (-5.5 / (t * sr)).exp(),
        }
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        let out = self.level;
        self.level *= self.coeff;
        out
    }
}
