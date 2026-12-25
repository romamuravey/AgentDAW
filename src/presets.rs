use serde::Serialize;

use crate::dsp::env::{Adsr, ExpDecay};
use crate::dsp::filter::{FilterMode, SvfMono, SvfStereo};
use crate::dsp::fx::{soft_saturate_stereo, LookaheadLimiter, StereoReverb};
use crate::dsp::osc::{Fm2Op, NoiseGen, PolyBlepOsc, Supersaw, Wave};
use crate::dsp::{midi_to_hz, Rng};

#[derive(Debug, Clone, Serialize)]
pub struct PresetInfo {
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub default_cutoff_hz: f64,
    pub default_resonance: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SfxPresetInfo {
    pub name: &'static str,
    pub description: &'static str,
    pub default_duration_sec: f64,
}

pub const INSTRUMENT_PRESETS: &[PresetInfo] = &[
    // Drums (8)
    PresetInfo { name: "punchy_kick", category: "drum", description: "Tight sub-heavy kick with pitch-swept body, transient click, and saturation", default_cutoff_hz: 12000.0, default_resonance: 0.05 },
    PresetInfo { name: "soft_kick", category: "drum", description: "Warm rounded low kick ideal for ambient or build-up sections", default_cutoff_hz: 2400.0, default_resonance: 0.05 },
    PresetInfo { name: "industrial_snare", category: "drum", description: "Gritty metallic snare with resonant body and saturated noise snap", default_cutoff_hz: 8500.0, default_resonance: 0.2 },
    PresetInfo { name: "crisp_hat", category: "drum", description: "Sharp closed hi-hat built from 6-osc metallic cluster and HP noise", default_cutoff_hz: 14000.0, default_resonance: 0.1 },
    PresetInfo { name: "open_hat", category: "drum", description: "Shimmering open hi-hat with airy metallic sustain", default_cutoff_hz: 14000.0, default_resonance: 0.1 },
    PresetInfo { name: "clap", category: "drum", description: "Layered multi-burst studio handclap through resonant bandpass", default_cutoff_hz: 9000.0, default_resonance: 0.15 },
    PresetInfo { name: "metallic_perc", category: "drum", description: "Inharmonic 2-op FM industrial anvil/pipe percussion hit", default_cutoff_hz: 11000.0, default_resonance: 0.25 },
    PresetInfo { name: "tom", category: "drum", description: "Punchy pitch-swept analog floor/rack tom", default_cutoff_hz: 4500.0, default_resonance: 0.15 },
    // Basses (4)
    PresetInfo { name: "sub_808", category: "bass", description: "Deep mono-centered 808 sub bass with pitch drop and warm harmonics", default_cutoff_hz: 650.0, default_resonance: 0.05 },
    PresetInfo { name: "acid_bass", category: "bass", description: "Squelchy TB-303 style resonant saw/pulse bass with snappy filter env", default_cutoff_hz: 900.0, default_resonance: 0.68 },
    PresetInfo { name: "reese_bass", category: "bass", description: "Wide detuned dual-saw Reese bass with sub foundation and dark filter", default_cutoff_hz: 1100.0, default_resonance: 0.25 },
    PresetInfo { name: "diesel_fm_bass", category: "bass", description: "Aggressive 2-op FM industrial/dieselpunk bass with sub layer and grit", default_cutoff_hz: 1400.0, default_resonance: 0.30 },
    // Synths (7)
    PresetInfo { name: "supersaw_lead", category: "synth", description: "Anthemic 7-voice stereo Supersaw lead with punchy filter envelope", default_cutoff_hz: 3600.0, default_resonance: 0.22 },
    PresetInfo { name: "cyber_arp", category: "synth", description: "Crisp PWM pulse + saw arpeggiator pluck with fast resonant filter decay", default_cutoff_hz: 2400.0, default_resonance: 0.35 },
    PresetInfo { name: "warm_pad", category: "synth", description: "Lush stereo Supersaw + PWM analog pad with slow swell and warm LP", default_cutoff_hz: 1650.0, default_resonance: 0.15 },
    PresetInfo { name: "diesel_brass", category: "synth", description: "Massive gritty detuned saw/FM brass stab with swelling filter bloom", default_cutoff_hz: 2200.0, default_resonance: 0.24 },
    PresetInfo { name: "plucked_bell", category: "synth", description: "Crystalline 2-op FM bell pluck with harmonic shimmer", default_cutoff_hz: 7500.0, default_resonance: 0.10 },
    PresetInfo { name: "dark_strings", category: "synth", description: "Moody cinematic stereo string ensemble with expressive slow attack", default_cutoff_hz: 2100.0, default_resonance: 0.18 },
    PresetInfo { name: "chiptune_pulse", category: "synth", description: "Retro 25%-duty PolyBLEP pulse lead with subtle pitch vibrato", default_cutoff_hz: 8000.0, default_resonance: 0.10 },
];

pub const SFX_PRESETS: &[SfxPresetInfo] = &[
    SfxPresetInfo { name: "explosion", description: "Heavy layered sub-boom, roaring filtered blast, and crackling debris", default_duration_sec: 1.8 },
    SfxPresetInfo { name: "laser", description: "Sci-fi downward FM/saw chirp with resonant bite", default_duration_sec: 0.45 },
    SfxPresetInfo { name: "tesla_zap", description: "High-voltage electrical arc buzz with chaotic FM sparks and stereo jitter", default_duration_sec: 0.95 },
    SfxPresetInfo { name: "mortar_launch", description: "Hollow pneumatic tube thoomp followed by receding projectile whistle", default_duration_sec: 1.35 },
    SfxPresetInfo { name: "metal_impact", description: "Clangorous steel/anvil strike with multi-ratio FM ringing overtones", default_duration_sec: 1.1 },
    SfxPresetInfo { name: "ui_click", description: "Clean ultra-short tactile UI button click", default_duration_sec: 0.08 },
    SfxPresetInfo { name: "coin_pickup", description: "Bright dual-tone arcade coin chime with FM sparkle", default_duration_sec: 0.55 },
    SfxPresetInfo { name: "level_up", description: "Triumphant ascending major-9th synth fanfare", default_duration_sec: 1.3 },
    SfxPresetInfo { name: "alarm_siren", description: "Industrial dieselpunk dual-horn klaxon siren sweep", default_duration_sec: 2.0 },
];

pub fn is_instrument_preset(name: &str) -> bool {
    INSTRUMENT_PRESETS.iter().any(|p| p.name == name)
}

#[allow(dead_code)]
pub fn is_sfx_preset(name: &str) -> bool {
    SFX_PRESETS.iter().any(|p| p.name == name)
}

pub fn is_kick_preset(name: &str) -> bool {
    matches!(name, "punchy_kick" | "soft_kick")
}

pub fn preset_defaults(name: &str) -> (f32, f32) {
    INSTRUMENT_PRESETS
        .iter()
        .find(|p| p.name == name)
        .map(|p| (p.default_cutoff_hz as f32, p.default_resonance as f32))
        .unwrap_or((4000.0, 0.15))
}

pub fn presets_json() -> serde_json::Value {
    serde_json::json!({
        "instruments": INSTRUMENT_PRESETS,
        "sfx": SFX_PRESETS,
    })
}

/// Active polyphonic synthesizer voice for an instrument preset.
#[derive(Debug, Clone)]
pub struct Voice {
    kind: VoiceKind,
    freq: f32,
    velocity: f32,
    sr: f32,
    age_samples: usize,
    release_at_sample: usize,
    released: bool,
    amp_env: Adsr,
    flt_env: Adsr,
    pitch_env: ExpDecay,
    osc1: PolyBlepOsc,
    osc2: PolyBlepOsc,
    osc3: PolyBlepOsc,
    supersaw: Option<Supersaw>,
    fm: Fm2Op,
    noise: NoiseGen,
    filter: SvfStereo,
    aux_filter: SvfMono,
    hat_phases: [f32; 6],
    lfo_phase: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VoiceKind {
    PunchyKick,
    SoftKick,
    IndustrialSnare,
    CrispHat,
    OpenHat,
    Clap,
    MetallicPerc,
    Tom,
    Sub808,
    AcidBass,
    ReeseBass,
    DieselFmBass,
    SupersawLead,
    CyberArp,
    WarmPad,
    DieselBrass,
    PluckedBell,
    DarkStrings,
    ChiptunePulse,
}

impl VoiceKind {
    fn from_name(name: &str) -> Self {
        match name {
            "punchy_kick" => Self::PunchyKick,
            "soft_kick" => Self::SoftKick,
            "industrial_snare" => Self::IndustrialSnare,
            "crisp_hat" => Self::CrispHat,
            "open_hat" => Self::OpenHat,
            "clap" => Self::Clap,
            "metallic_perc" => Self::MetallicPerc,
            "tom" => Self::Tom,
            "sub_808" => Self::Sub808,
            "acid_bass" => Self::AcidBass,
            "reese_bass" => Self::ReeseBass,
            "diesel_fm_bass" => Self::DieselFmBass,
            "supersaw_lead" => Self::SupersawLead,
            "cyber_arp" => Self::CyberArp,
            "warm_pad" => Self::WarmPad,
            "diesel_brass" => Self::DieselBrass,
            "plucked_bell" => Self::PluckedBell,
            "dark_strings" => Self::DarkStrings,
            "chiptune_pulse" => Self::ChiptunePulse,
            _ => Self::SupersawLead,
        }
    }
}

impl Voice {
    pub fn spawn(
        preset: &str,
        midi: i32,
        velocity: f32,
        dur_samples: usize,
        sr: f32,
        rng: &mut Rng,
    ) -> Self {
        let kind = VoiceKind::from_name(preset);
        let freq = midi_to_hz(midi as f32);

        let (amp_env, flt_env, pitch_time, needs_supersaw, is_one_shot) = match kind {
            VoiceKind::PunchyKick => (
                Adsr::new(0.001, 0.24, 0.0, 0.05, sr),
                Adsr::new(0.001, 0.04, 0.0, 0.02, sr),
                0.042,
                false,
                true,
            ),
            VoiceKind::SoftKick => (
                Adsr::new(0.003, 0.26, 0.0, 0.06, sr),
                Adsr::new(0.002, 0.05, 0.0, 0.03, sr),
                0.055,
                false,
                true,
            ),
            VoiceKind::IndustrialSnare => (
                Adsr::new(0.001, 0.21, 0.0, 0.06, sr),
                Adsr::new(0.001, 0.14, 0.0, 0.04, sr),
                0.028,
                false,
                true,
            ),
            VoiceKind::CrispHat => (
                Adsr::new(0.001, 0.055, 0.0, 0.02, sr),
                Adsr::new(0.001, 0.04, 0.0, 0.01, sr),
                0.01,
                false,
                true,
            ),
            VoiceKind::OpenHat => (
                Adsr::new(0.002, 0.30, 0.0, 0.10, sr),
                Adsr::new(0.001, 0.22, 0.0, 0.05, sr),
                0.01,
                false,
                true,
            ),
            VoiceKind::Clap => (
                Adsr::new(0.001, 0.22, 0.0, 0.08, sr),
                Adsr::new(0.001, 0.15, 0.0, 0.05, sr),
                0.01,
                false,
                true,
            ),
            VoiceKind::MetallicPerc => (
                Adsr::new(0.001, 0.34, 0.0, 0.12, sr),
                Adsr::new(0.001, 0.18, 0.0, 0.06, sr),
                0.015,
                false,
                true,
            ),
            VoiceKind::Tom => (
                Adsr::new(0.002, 0.28, 0.0, 0.08, sr),
                Adsr::new(0.001, 0.10, 0.0, 0.05, sr),
                0.075,
                false,
                true,
            ),
            VoiceKind::Sub808 => (
                Adsr::new(0.003, 0.45, 0.55, 0.16, sr),
                Adsr::new(0.002, 0.12, 0.1, 0.08, sr),
                0.048,
                false,
                false,
            ),
            VoiceKind::AcidBass => (
                Adsr::new(0.003, 0.22, 0.45, 0.07, sr),
                Adsr::new(0.002, 0.15, 0.08, 0.05, sr),
                0.01,
                false,
                false,
            ),
            VoiceKind::ReeseBass => (
                Adsr::new(0.010, 0.25, 0.85, 0.14, sr),
                Adsr::new(0.012, 0.35, 0.35, 0.12, sr),
                0.01,
                false,
                false,
            ),
            VoiceKind::DieselFmBass => (
                Adsr::new(0.003, 0.18, 0.72, 0.09, sr),
                Adsr::new(0.002, 0.16, 0.20, 0.08, sr),
                0.02,
                false,
                false,
            ),
            VoiceKind::SupersawLead => (
                Adsr::new(0.006, 0.22, 0.72, 0.16, sr),
                Adsr::new(0.005, 0.26, 0.32, 0.14, sr),
                0.01,
                true,
                false,
            ),
            VoiceKind::CyberArp => (
                Adsr::new(0.002, 0.14, 0.18, 0.09, sr),
                Adsr::new(0.001, 0.11, 0.05, 0.06, sr),
                0.01,
                false,
                false,
            ),
            VoiceKind::WarmPad => (
                Adsr::new(0.32, 0.55, 0.78, 0.65, sr),
                Adsr::new(0.45, 0.70, 0.45, 0.50, sr),
                0.01,
                true,
                false,
            ),
            VoiceKind::DieselBrass => (
                Adsr::new(0.042, 0.25, 0.76, 0.18, sr),
                Adsr::new(0.065, 0.32, 0.38, 0.15, sr),
                0.03,
                true,
                false,
            ),
            VoiceKind::PluckedBell => (
                Adsr::new(0.002, 0.55, 0.05, 0.35, sr),
                Adsr::new(0.001, 0.24, 0.0, 0.12, sr),
                0.01,
                false,
                false,
            ),
            VoiceKind::DarkStrings => (
                Adsr::new(0.24, 0.40, 0.80, 0.48, sr),
                Adsr::new(0.30, 0.50, 0.45, 0.40, sr),
                0.01,
                true,
                false,
            ),
            VoiceKind::ChiptunePulse => (
                Adsr::new(0.002, 0.16, 0.62, 0.06, sr),
                Adsr::new(0.002, 0.12, 0.40, 0.05, sr),
                0.01,
                false,
                false,
            ),
        };

        let mut amp = amp_env;
        let mut flt = flt_env;
        amp.trigger();
        flt.trigger();

        let seed = rng.next_u64();
        let supersaw = if needs_supersaw {
            Some(Supersaw::new(sr, rng))
        } else {
            None
        };

        let release_at_sample = if is_one_shot {
            (0.45 * sr) as usize
        } else {
            dur_samples.max((0.025 * sr) as usize)
        };

        // Keep kick/sub phase-locked at 0 for punchy consistent transients
        let init_phase = if matches!(
            kind,
            VoiceKind::PunchyKick | VoiceKind::SoftKick | VoiceKind::Sub808 | VoiceKind::Tom
        ) {
            0.0
        } else {
            rng.next_f32()
        };

        let mut hat_phases = [0.0; 6];
        for p in &mut hat_phases {
            *p = rng.next_f32();
        }

        Self {
            kind,
            freq,
            velocity: velocity.clamp(0.05, 1.0),
            sr,
            age_samples: 0,
            release_at_sample,
            released: false,
            amp_env: amp,
            flt_env: flt,
            pitch_env: ExpDecay::new(pitch_time, sr),
            osc1: PolyBlepOsc::new(sr, init_phase),
            osc2: PolyBlepOsc::new(sr, rng.next_f32()),
            osc3: PolyBlepOsc::new(sr, rng.next_f32()),
            supersaw,
            fm: Fm2Op::new(sr, init_phase),
            noise: NoiseGen::new(seed),
            filter: SvfStereo::new(sr),
            aux_filter: SvfMono::new(sr),
            hat_phases,
            lfo_phase: rng.next_f32(),
        }
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        self.amp_env.is_active()
    }

    #[inline]
    pub fn next(&mut self, base_cutoff: f32, resonance: f32) -> [f32; 2] {
        if !self.released && self.age_samples >= self.release_at_sample {
            self.released = true;
            self.amp_env.release();
            self.flt_env.release();
        }
        self.age_samples += 1;

        let amp = self.amp_env.next();
        let fenv = self.flt_env.next();
        let penv = self.pitch_env.next();
        let t_sec = self.age_samples as f32 / self.sr;
        let update_ctrl = self.age_samples <= 1 || (self.age_samples & 3) == 0;

        let frame = match self.kind {
            VoiceKind::PunchyKick => {
                let f = 46.0 + 165.0 * penv * penv;
                let body = self.osc1.next(f, Wave::Sine, 0.5) * 0.95
                    + self.osc2.next(f * 2.0, Wave::Triangle, 0.5) * 0.12 * penv;
                // Tight transient click in first 12 ms
                let click_env = (-t_sec * 360.0).exp();
                self.aux_filter.set_params(2800.0, 0.25);
                let click = self
                    .aux_filter
                    .process(self.noise.white(), FilterMode::BandPass)
                    * click_env
                    * 0.55;
                let raw = ((body + click) * 1.45).tanh() * amp;
                [raw, raw]
            }
            VoiceKind::SoftKick => {
                let f = 48.0 + 82.0 * penv * penv;
                let body = self.osc1.next(f, Wave::Sine, 0.5) * 0.92;
                let click = self.osc2.next(240.0, Wave::Triangle, 0.5) * (-t_sec * 220.0).exp() * 0.22;
                self.filter.set_params(base_cutoff.min(1800.0), resonance);
                let s = ((body + click) * 1.15).tanh() * amp;
                self.filter.process([s, s], FilterMode::LowPass)
            }
            VoiceKind::IndustrialSnare => {
                // Resonant dual-mode metallic body + snappy gritty noise
                let f_body = 175.0 + 150.0 * penv;
                let body = (self.osc1.next(f_body, Wave::Sine, 0.5)
                    + self.osc2.next(f_body * 1.62, Wave::Triangle, 0.5) * 0.55)
                    * (-t_sec * 26.0).exp();
                let clang = self.fm.next(320.0, 2.37, 2.2 * fenv, 0.2) * (-t_sec * 32.0).exp() * 0.35;
                let n = self.noise.white();
                self.aux_filter.set_params(2200.0 + 2500.0 * fenv, 0.35);
                let rattle = self.aux_filter.process(n, FilterMode::HighPass) * 0.85;
                let l = ((body * 0.75 + clang + rattle) * 1.6).tanh() * amp;
                let r = ((body * 0.75 - clang * 0.8 + rattle * 0.95) * 1.6).tanh() * amp;
                self.filter.set_params(base_cutoff, resonance);
                self.filter.process([l, r], FilterMode::LowPass)
            }
            VoiceKind::CrispHat | VoiceKind::OpenHat => {
                // Classic 6 inharmonic metallic square oscillators + white noise
                const HAT_FREQS: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];
                let mut metal = 0.0;
                for i in 0..6 {
                    let dt = HAT_FREQS[i] / self.sr;
                    metal += if self.hat_phases[i] < 0.5 { 1.0 } else { -1.0 };
                    self.hat_phases[i] += dt;
                    if self.hat_phases[i] >= 1.0 {
                        self.hat_phases[i] -= 1.0;
                    }
                }
                metal *= 0.14;
                let n_l = self.noise.white() * 0.65;
                let n_r = self.noise.white() * 0.65;
                self.filter.set_params(7200.0, 0.22);
                let hp = self
                    .filter
                    .process([metal + n_l, -metal * 0.85 + n_r], FilterMode::HighPass);
                let gain = if self.kind == VoiceKind::OpenHat { 0.72 } else { 0.62 };
                [hp[0] * amp * gain, hp[1] * amp * gain]
            }
            VoiceKind::Clap => {
                // 4 micro-spaced bursts (0, 11, 22, 34 ms) + decaying tail
                let burst = |dt_ms: f32| -> f32 {
                    let d = t_sec - dt_ms * 0.001;
                    if d < 0.0 {
                        0.0
                    } else {
                        (-d * 180.0).exp()
                    }
                };
                let b_env = burst(0.0) * 0.75
                    + burst(11.0) * 0.85
                    + burst(22.0) * 0.95
                    + burst(34.0) * 1.0;
                let tail = if t_sec > 0.032 {
                    (-(t_sec - 0.032) * 14.0).exp() * 0.55
                } else {
                    0.0
                };
                let n_l = self.noise.white() * (b_env + tail);
                let n_r = self.noise.white() * (b_env + tail);
                self.filter.set_params(1350.0, 0.42);
                let bp = self.filter.process([n_l, n_r], FilterMode::BandPass);
                [bp[0] * 1.5 * amp, bp[1] * 1.5 * amp]
            }
            VoiceKind::MetallicPerc => {
                let f = self.freq.clamp(120.0, 900.0);
                let s1 = self.fm.next(f, 2.76, 4.5 * fenv + 0.6, 0.35);
                let s2 = self.osc1.next(f * 1.414, Wave::Triangle, 0.5) * 0.4;
                let hit = self.noise.white() * (-t_sec * 240.0).exp() * 0.4;
                self.filter.set_params(base_cutoff.min(4800.0), resonance.max(0.25));
                let out = self
                    .filter
                    .process([s1 + s2 + hit, s1 * 0.9 - s2 + hit], FilterMode::BandPass);
                [out[0] * amp * 1.3, out[1] * amp * 1.3]
            }
            VoiceKind::Tom => {
                let base_f = self.freq.clamp(65.0, 220.0);
                let f = base_f + base_f * 1.35 * penv * penv;
                let body = self.osc1.next(f, Wave::Sine, 0.5) * 0.85
                    + self.osc2.next(f * 1.5, Wave::Triangle, 0.5) * 0.22 * penv;
                let slap = self.noise.pink() * (-t_sec * 180.0).exp() * 0.25;
                let s = ((body + slap) * 1.25).tanh() * amp;
                [s, s]
            }
            VoiceKind::Sub808 => {
                let f = self.freq * (1.0 + 0.85 * penv * penv);
                let sub = self.osc1.next(f, Wave::Sine, 0.5);
                let warm = self.osc2.next(f * 2.0, Wave::Triangle, 0.5) * 0.14;
                let s = ((sub + warm) * 1.35).tanh();
                self.filter.set_params(base_cutoff, resonance);
                let out = self.filter.process([s, s], FilterMode::LowPass);
                [out[0] * amp * 0.95, out[1] * amp * 0.95]
            }
            VoiceKind::AcidBass => {
                let saw = self.osc1.next(self.freq, Wave::Saw, 0.5);
                let sq = self.osc2.next(self.freq, Wave::Pulse, 0.42);
                let mix = (saw * 0.65 + sq * 0.45) * 1.2;
                let cutoff = (base_cutoff * (0.45 + 4.8 * fenv * fenv)).clamp(80.0, 14000.0);
                if update_ctrl {
                    self.filter.set_params(cutoff, resonance.max(0.55));
                }
                let f_out = self.filter.process([mix, mix], FilterMode::LowPass);
                let sat = soft_saturate_stereo(f_out, 0.32);
                [sat[0] * amp * 0.85, sat[1] * amp * 0.85]
            }
            VoiceKind::ReeseBass => {
                let s1 = self.osc1.next(self.freq * 0.992, Wave::Saw, 0.5);
                let s2 = self.osc2.next(self.freq * 1.008, Wave::Saw, 0.5);
                let sub = self.osc3.next(self.freq * 0.5, Wave::Sine, 0.5) * 0.55;
                let l = (s1 * 0.65 + s2 * 0.35) * 0.65 + sub;
                let r = (s1 * 0.35 + s2 * 0.65) * 0.65 + sub;
                let cutoff = (base_cutoff * (0.65 + 1.4 * fenv)).clamp(100.0, 9000.0);
                if update_ctrl {
                    self.filter.set_params(cutoff, resonance);
                }
                let f_out = self.filter.process([l, r], FilterMode::LowPass);
                let sat = soft_saturate_stereo(f_out, 0.22);
                [sat[0] * amp * 0.85, sat[1] * amp * 0.85]
            }
            VoiceKind::DieselFmBass => {
                // Growly industrial 2-op FM + rock-solid mono sub
                let mod_idx = 0.9 + 3.4 * fenv;
                let fm_sig = self.fm.next(self.freq, 2.0, mod_idx, 0.42);
                let grit_saw = self.osc1.next(self.freq * 1.003, Wave::Saw, 0.5) * 0.38;
                let sub = self.osc2.next(self.freq, Wave::Sine, 0.5) * 0.62;
                let l = fm_sig * 0.62 + grit_saw + sub;
                let r = fm_sig * 0.62 - grit_saw * 0.4 + sub;
                let cutoff = (base_cutoff * (0.55 + 2.4 * fenv)).clamp(120.0, 11000.0);
                if update_ctrl {
                    self.filter.set_params(cutoff, resonance);
                }
                let f_out = self.filter.process([l, r], FilterMode::LowPass);
                let sat = soft_saturate_stereo(f_out, 0.35);
                [sat[0] * amp * 0.88, sat[1] * amp * 0.88]
            }
            VoiceKind::SupersawLead => {
                self.lfo_phase = (self.lfo_phase + 5.2 / self.sr).rem_euclid(1.0);
                let vib = 1.0 + 0.0025 * (self.lfo_phase * std::f32::consts::TAU).sin() * (t_sec * 3.0).min(1.0);
                let ss = self
                    .supersaw
                    .as_mut()
                    .unwrap()
                    .next(self.freq * vib, 0.55, 0.85);
                let sub = self.osc1.next(self.freq * 0.5, Wave::Pulse, 0.5) * 0.18;
                let cutoff = (base_cutoff * (0.55 + 2.2 * fenv)).clamp(180.0, 16000.0);
                if update_ctrl {
                    self.filter.set_params(cutoff, resonance);
                }
                let out = self
                    .filter
                    .process([ss[0] + sub, ss[1] + sub], FilterMode::LowPass);
                [out[0] * amp * 0.95, out[1] * amp * 0.95]
            }
            VoiceKind::CyberArp => {
                self.lfo_phase = (self.lfo_phase + 1.8 / self.sr).rem_euclid(1.0);
                let pw = 0.28 + 0.16 * (self.lfo_phase * std::f32::consts::TAU).sin();
                let p = self.osc1.next(self.freq, Wave::Pulse, pw);
                let s = self.osc2.next(self.freq * 1.004, Wave::Saw, 0.5);
                let l = p * 0.6 + s * 0.45;
                let r = p * 0.45 + s * 0.6;
                let cutoff = (base_cutoff * (0.35 + 3.6 * fenv * fenv)).clamp(150.0, 15000.0);
                if update_ctrl {
                    self.filter.set_params(cutoff, resonance);
                }
                let out = self.filter.process([l, r], FilterMode::LowPass);
                [out[0] * amp * 0.85, out[1] * amp * 0.85]
            }
            VoiceKind::WarmPad => {
                self.lfo_phase = (self.lfo_phase + 0.45 / self.sr).rem_euclid(1.0);
                let pw = 0.5 + 0.25 * (self.lfo_phase * std::f32::consts::TAU).sin();
                let ss = self.supersaw.as_mut().unwrap().next(self.freq, 0.68, 0.95);
                let warm_p = self.osc1.next(self.freq * 0.5, Wave::Pulse, pw) * 0.22;
                let cutoff = (base_cutoff * (0.55 + 1.15 * fenv)).clamp(150.0, 9000.0);
                if update_ctrl {
                    self.filter.set_params(cutoff, resonance);
                }
                let out = self
                    .filter
                    .process([ss[0] + warm_p, ss[1] + warm_p], FilterMode::LowPass);
                [out[0] * amp * 0.58, out[1] * amp * 0.58]
            }
            VoiceKind::DieselBrass => {
                // Slight pitch scoop on attack for real horn bite
                let pitch = self.freq * (1.0 - 0.018 * penv);
                let ss = self.supersaw.as_mut().unwrap().next(pitch, 0.48, 0.72);
                let fm_grit = self.fm.next(pitch, 1.0, 1.35 * fenv + 0.25, 0.3) * 0.35;
                let sub_saw = self.osc1.next(pitch * 0.5, Wave::Saw, 0.5) * 0.28;
                let cutoff = (base_cutoff * (0.32 + 2.6 * fenv)).clamp(160.0, 13000.0);
                if update_ctrl {
                    self.filter.set_params(cutoff, resonance);
                }
                let out = self.filter.process(
                    [ss[0] + fm_grit + sub_saw, ss[1] + fm_grit + sub_saw],
                    FilterMode::LowPass,
                );
                let sat = soft_saturate_stereo(out, 0.28);
                [sat[0] * amp * 0.82, sat[1] * amp * 0.82]
            }
            VoiceKind::PluckedBell => {
                let bell = self.fm.next(self.freq, 3.5, 2.8 * fenv + 0.15, 0.08);
                let shimmer = self.osc1.next(self.freq * 2.004, Wave::Sine, 0.5) * 0.24 * fenv;
                if update_ctrl {
                    self.filter.set_params(base_cutoff, resonance);
                }
                let out = self
                    .filter
                    .process([bell + shimmer, bell - shimmer * 0.85], FilterMode::LowPass);
                [out[0] * amp * 0.85, out[1] * amp * 0.85]
            }
            VoiceKind::DarkStrings => {
                self.lfo_phase = (self.lfo_phase + 0.8 / self.sr).rem_euclid(1.0);
                let drift = 1.0 + 0.003 * (self.lfo_phase * std::f32::consts::TAU).sin();
                let ss = self
                    .supersaw
                    .as_mut()
                    .unwrap()
                    .next(self.freq * drift, 0.72, 0.92);
                let tri = self.osc1.next(self.freq * 0.5, Wave::Triangle, 0.5) * 0.26;
                let cutoff = (base_cutoff * (0.60 + 1.1 * fenv)).clamp(180.0, 8500.0);
                if update_ctrl {
                    self.filter.set_params(cutoff, resonance);
                }
                let out = self
                    .filter
                    .process([ss[0] + tri, ss[1] + tri], FilterMode::LowPass);
                [out[0] * amp * 0.60, out[1] * amp * 0.60]
            }
            VoiceKind::ChiptunePulse => {
                self.lfo_phase = (self.lfo_phase + 6.0 / self.sr).rem_euclid(1.0);
                let vib = 1.0 + 0.005 * (self.lfo_phase * std::f32::consts::TAU).sin();
                let p = self.osc1.next(self.freq * vib, Wave::Pulse, 0.25);
                self.filter.set_params(base_cutoff, resonance);
                let out = self.filter.process([p, p], FilterMode::LowPass);
                [out[0] * amp * 0.72, out[1] * amp * 0.72]
            }
        };

        [frame[0] * self.velocity, frame[1] * self.velocity]
    }
}

/// Render a procedural studio SFX preset to stereo f32 frames (guaranteed -1.0 dBFS ceiling, 0 clipping).
pub fn render_sfx_frames(
    preset: &str,
    seed: u64,
    duration_override: Option<f32>,
    sr: u32,
) -> Result<Vec<[f32; 2]>, String> {
    let info = SFX_PRESETS
        .iter()
        .find(|p| p.name == preset)
        .ok_or_else(|| {
            format!(
                "Unknown SFX preset '{}'. Run `agentdaw presets` to list available SFX.",
                preset
            )
        })?;

    let dur = duration_override
        .unwrap_or(info.default_duration_sec as f32)
        .clamp(0.03, 15.0);
    let srf = sr as f32;
    let total_samples = (dur * srf).round() as usize;

    let mut rng = Rng::new(seed ^ 0xA5A5_5A5A_1234_5678);
    let mut noise_l = NoiseGen::new(rng.next_u64());
    let mut noise_r = NoiseGen::new(rng.next_u64());
    let mut osc1 = PolyBlepOsc::new(srf, 0.0);
    let mut osc2 = PolyBlepOsc::new(srf, rng.next_f32());
    let mut osc3 = PolyBlepOsc::new(srf, rng.next_f32());
    let mut fm1 = Fm2Op::new(srf, 0.0);
    let mut fm2 = Fm2Op::new(srf, rng.next_f32());
    let mut svf = SvfStereo::new(srf);
    let mut svf2 = SvfStereo::new(srf);
    let mut reverb = StereoReverb::new(srf, 0.55, 0.45);
    let mut limiter = LookaheadLimiter::new(srf, -1.0);
    let latency = limiter.latency_samples();

    // Small pitch jitter from seed for organic variation
    let pitch_jitter = 0.94 + rng.next_f32() * 0.12;
    let mut raw_frames = Vec::with_capacity(total_samples + latency);

    for i in 0..(total_samples + latency) {
        let frame = if i >= total_samples {
            [0.0, 0.0]
        } else {
            let t = i as f32 / srf;
            let norm_t = t / dur;
            // Smooth fade-out in final 5% to guarantee click-free end
            let end_fade = if norm_t > 0.92 {
                ((1.0 - norm_t) / 0.08).clamp(0.0, 1.0)
            } else {
                1.0
            };

            let dry = match preset {
                "explosion" => {
                    // Sub boom + roaring pink noise + crackle
                    let sub_f = (24.0 + 95.0 * (-t * 14.0).exp()) * pitch_jitter;
                    let sub = osc1.next(sub_f, Wave::Sine, 0.5) * (-t * 2.4).exp() * 1.15;
                    let blast_env = (t * 250.0).min(1.0) * (-t * 2.1).exp();
                    let nl = noise_l.pink() * 0.8 + noise_l.white() * 0.35;
                    let nr = noise_r.pink() * 0.8 + noise_r.white() * 0.35;
                    let fc = 180.0 + 4800.0 * (-t * 4.2).exp();
                    svf.set_params(fc, 0.25);
                    let roar = svf.process([nl * blast_env, nr * blast_env], FilterMode::LowPass);
                    // Crackling debris
                    let crack_prob = 0.004 * (-t * 2.5).exp();
                    let cr_l = if rng.next_f32() < crack_prob { rng.next_bipolar() * 1.6 } else { 0.0 };
                    let cr_r = if rng.next_f32() < crack_prob { rng.next_bipolar() * 1.6 } else { 0.0 };
                    svf2.set_params(2600.0, 0.4);
                    let crack = svf2.process([cr_l, cr_r], FilterMode::BandPass);
                    let s = soft_saturate_stereo(
                        [sub + roar[0] * 1.2 + crack[0], sub + roar[1] * 1.2 + crack[1]],
                        0.55,
                    );
                    let rev = reverb.process(s);
                    [s[0] + rev[0] * 0.28, s[1] + rev[1] * 0.28]
                }
                "laser" => {
                    let f = (120.0 + 2350.0 * (-t * 15.0).exp()) * pitch_jitter;
                    let env = (t * 400.0).min(1.0) * (-t * 6.5).exp();
                    let sig = fm1.next(f, 1.5, 2.2 * (-t * 10.0).exp(), 0.2) * 0.7
                        + osc1.next(f, Wave::Saw, 0.5) * 0.4;
                    svf.set_params((f * 2.2).clamp(200.0, 12000.0), 0.52);
                    let out = svf.process([sig * env, sig * env * 0.96], FilterMode::LowPass);
                    let rev = reverb.process(out);
                    [out[0] * 0.9 + rev[0] * 0.2, out[1] * 0.9 + rev[1] * 0.2]
                }
                "tesla_zap" => {
                    // High-voltage 60Hz/120Hz arc + chaotic FM crackle + stereo spark bursts
                    let env = (t * 300.0).min(1.0) * (1.0 - norm_t * 0.85).max(0.0);
                    let hum = osc1.next(60.0 * pitch_jitter, Wave::Saw, 0.5) * 0.35
                        + osc2.next(120.0 * pitch_jitter, Wave::Pulse, 0.18) * 0.40;
                    // Rapid chaotic stepping frequency for electrical arc
                    let arc_mod = 1.0 + 2.8 * (t * 47.0).sin().abs() + 1.5 * (t * 113.0).cos().abs();
                    let zap_l = fm1.next(320.0 * arc_mod * pitch_jitter, 2.73, 5.5, 0.45);
                    let zap_r = fm2.next(335.0 * arc_mod * pitch_jitter, 3.17, 5.2, 0.45);
                    let spark_gate = if (t * 28.0).sin() > -0.35 { 1.0 } else { 0.25 };
                    let sp_l = noise_l.white() * spark_gate * 0.55;
                    let sp_r = noise_r.white() * spark_gate * 0.55;
                    svf.set_params(3400.0 + 2600.0 * (t * 31.0).sin().abs(), 0.45);
                    let sparks = svf.process([sp_l + zap_l * 0.7, sp_r + zap_r * 0.7], FilterMode::HighPass);
                    let sat = soft_saturate_stereo(
                        [(hum * 0.45 + sparks[0] * 0.58) * env, (hum * 0.45 + sparks[1] * 0.58) * env],
                        0.45,
                    );
                    let rev = reverb.process(sat);
                    [sat[0] * 0.72 + rev[0] * 0.22, sat[1] * 0.72 + rev[1] * 0.22]
                }
                "mortar_launch" => {
                    // Hollow tube THOOMP (0..0.35s) + receding whistle (0.05..dur)
                    let thump_f = (58.0 + 130.0 * (-t * 22.0).exp()) * pitch_jitter;
                    let thump = osc1.next(thump_f, Wave::Sine, 0.5) * (-t * 9.5).exp() * 1.1;
                    let pop_env = (t * 350.0).min(1.0) * (-t * 12.0).exp();
                    svf.set_params(420.0, 0.65);
                    let tube = svf.process(
                        [noise_l.pink() * pop_env * 1.4, noise_r.pink() * pop_env * 1.4],
                        FilterMode::BandPass,
                    );
                    let wh_env = ((t - 0.04).max(0.0) * 14.0).min(1.0) * (-t * 2.0).exp();
                    let wh_f = (820.0 - 440.0 * norm_t) * pitch_jitter;
                    let whistle = osc2.next(wh_f, Wave::Sine, 0.5) * 0.16 * wh_env;
                    let air = noise_l.white() * 0.12 * wh_env;
                    svf2.set_params(1400.0, 0.35);
                    let air_f = svf2.process([air, -air * 0.8], FilterMode::BandPass);
                    let s = soft_saturate_stereo(
                        [thump + tube[0] + whistle + air_f[0], thump + tube[1] + whistle + air_f[1]],
                        0.4,
                    );
                    let rev = reverb.process(s);
                    [s[0] + rev[0] * 0.30, s[1] + rev[1] * 0.30]
                }
                "metal_impact" => {
                    let f = 260.0 * pitch_jitter;
                    let env = (t * 600.0).min(1.0) * (-t * 3.8).exp();
                    let c1 = fm1.next(f, 1.414, 4.2 * (-t * 6.0).exp() + 0.5, 0.3);
                    let c2 = fm2.next(f * 1.87, 2.756, 3.6 * (-t * 8.0).exp() + 0.4, 0.25);
                    let strike = noise_l.white() * (-t * 140.0).exp() * 0.9;
                    let s = soft_saturate_stereo(
                        [(c1 * 0.6 + c2 * 0.5 + strike) * env, (c1 * 0.55 - c2 * 0.5 + strike) * env],
                        0.38,
                    );
                    let rev = reverb.process(s);
                    [s[0] + rev[0] * 0.25, s[1] + rev[1] * 0.25]
                }
                "ui_click" => {
                    let env = (t * 1500.0).min(1.0) * (-t * 95.0).exp();
                    let f = (1650.0 - 850.0 * (t * 40.0).min(1.0)) * pitch_jitter;
                    let tick = osc1.next(f, Wave::Sine, 0.5) * 0.75
                        + noise_l.white() * (-t * 400.0).exp() * 0.35;
                    [tick * env, tick * env]
                }
                "coin_pickup" => {
                    // Classic B5 -> E6 sparkling chime
                    let (f, local_t) = if t < 0.085 {
                        (987.77 * pitch_jitter, t)
                    } else {
                        (1318.51 * pitch_jitter, t - 0.085)
                    };
                    let env = (local_t * 400.0).min(1.0) * (-local_t * 6.5).exp();
                    let chime = fm1.next(f, 2.0, 1.6 * (-local_t * 10.0).exp(), 0.05) * 0.7
                        + osc1.next(f * 2.0, Wave::Sine, 0.5) * 0.25;
                    let s = [chime * env * 0.85, chime * env * 0.85];
                    let rev = reverb.process(s);
                    [s[0] + rev[0] * 0.24, s[1] + rev[1] * 0.24]
                }
                "level_up" => {
                    // Ascending C5 - E5 - G5 - B5 - D6 - C6 fanfare
                    const NOTES: [f32; 6] = [523.25, 659.25, 783.99, 987.77, 1174.66, 1046.50];
                    let step_len = 0.135;
                    let idx = ((t / step_len) as usize).min(NOTES.len() - 1);
                    let local_t = t - (idx as f32) * step_len;
                    let f = NOTES[idx] * pitch_jitter;
                    let decay = if idx == NOTES.len() - 1 { 2.6 } else { 7.5 };
                    let env = (local_t * 250.0).min(1.0) * (-local_t * decay).exp();
                    let s1 = osc1.next(f, Wave::Saw, 0.5) * 0.4;
                    let s2 = osc2.next(f * 1.005, Wave::Pulse, 0.35) * 0.4;
                    let bell = fm1.next(f * 2.0, 2.0, 1.4 * (-local_t * 9.0).exp(), 0.0) * 0.32;
                    svf.set_params(3800.0, 0.2);
                    let out = svf.process([(s1 + s2 + bell) * env, (s1 * 0.8 + s2 * 1.1 + bell) * env], FilterMode::LowPass);
                    let rev = reverb.process(out);
                    [out[0] + rev[0] * 0.35, out[1] + rev[1] * 0.35]
                }
                "alarm_siren" => {
                    // Industrial dual-horn dieselpunk klaxon
                    let cycle = (t * 1.25).fract();
                    let sweep = if cycle < 0.55 {
                        cycle / 0.55
                    } else {
                        1.0 - (cycle - 0.55) / 0.45
                    };
                    let f = (320.0 + 420.0 * sweep) * pitch_jitter;
                    let h1 = osc1.next(f, Wave::Saw, 0.5);
                    let h2 = osc2.next(f * 1.012, Wave::Pulse, 0.35);
                    let h3 = osc3.next(f * 1.498, Wave::Saw, 0.5) * 0.38; // harsh industrial fifth
                    svf.set_params(1800.0 + 1400.0 * sweep, 0.42);
                    let env = (t * 40.0).min(1.0);
                    let out = svf.process([(h1 + h2 + h3) * 0.38 * env, (h1 * 0.9 + h2 * 1.05 + h3) * 0.38 * env], FilterMode::BandPass);
                    let sat = soft_saturate_stereo(out, 0.45);
                    let rev = reverb.process(sat);
                    [sat[0] + rev[0] * 0.32, sat[1] + rev[1] * 0.32]
                }
                _ => [0.0, 0.0],
            };

            [dry[0] * end_fade, dry[1] * end_fade]
        };

        raw_frames.push(limiter.process(frame));
    }

    Ok(raw_frames[latency..latency + total_samples].to_vec())
}
