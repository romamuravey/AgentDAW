use serde::Serialize;

use crate::dsp::env::{Adsr, ExpDecay};
use crate::dsp::filter::{FilterMode, SvfMono, SvfStereo};
use crate::dsp::fx::{sanitize_frame, soft_saturate_stereo, LookaheadLimiter, StereoReverb};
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
    PresetInfo { name: "soft_kick", category: "drum", description: "Warm rounded low kick ideal for lo-fi, jazz, ambient, or build-up sections", default_cutoff_hz: 2400.0, default_resonance: 0.05 },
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
    PresetInfo { name: "diesel_fm_bass", category: "bass", description: "Aggressive 2-op FM industrial/rock bass with sub layer and grit", default_cutoff_hz: 1400.0, default_resonance: 0.30 },
    // Synths (7)
    PresetInfo { name: "supersaw_lead", category: "synth", description: "Anthemic 7-voice stereo Supersaw lead with punchy filter envelope", default_cutoff_hz: 3600.0, default_resonance: 0.22 },
    PresetInfo { name: "cyber_arp", category: "synth", description: "Crisp PWM pulse + saw arpeggiator pluck with fast resonant filter decay", default_cutoff_hz: 2400.0, default_resonance: 0.35 },
    PresetInfo { name: "warm_pad", category: "synth", description: "Lush stereo Supersaw + PWM analog pad with slow swell and warm LP", default_cutoff_hz: 1650.0, default_resonance: 0.15 },
    PresetInfo { name: "diesel_brass", category: "synth", description: "Massive gritty detuned saw/FM brass stab with swelling filter bloom", default_cutoff_hz: 2200.0, default_resonance: 0.24 },
    PresetInfo { name: "plucked_bell", category: "synth", description: "Crystalline 2-op FM bell pluck with harmonic shimmer", default_cutoff_hz: 7500.0, default_resonance: 0.10 },
    PresetInfo { name: "dark_strings", category: "synth", description: "Moody cinematic stereo string ensemble with expressive slow attack", default_cutoff_hz: 2100.0, default_resonance: 0.18 },
    PresetInfo { name: "chiptune_pulse", category: "synth", description: "Retro 25%-duty PolyBLEP pulse lead with subtle pitch vibrato", default_cutoff_hz: 8000.0, default_resonance: 0.10 },
    // Universal Physical Modeling, Authentic 8-Bit & SoundFont2 (v1.0.0)
    PresetInfo { name: "karplus_strong", category: "physical", description: "Physical-modeled plucked string (acoustic guitar, harp, upright bass, electric guitar with overdrive). Params: damping, brightness, pluck_pos", default_cutoff_hz: 9500.0, default_resonance: 0.08 },
    PresetInfo { name: "modal_bell", category: "physical", description: "6-mode resonant modal synthesis (bells, marimba, xylophone, vibraphone, metal). Params: modal_style (bell|marimba|xylophone|vibraphone|metal), damping, brightness", default_cutoff_hz: 11000.0, default_resonance: 0.10 },
    PresetInfo { name: "chiptune", category: "retro", description: "Authentic 8-bit NES/GameBoy synth (pulse duty_cycle 0.125/0.25/0.5, 4-bit triangle, LFSR noise, fast 60Hz chord arpeggio). Params: chip_wave, duty_cycle, chip_arp_hz", default_cutoff_hz: 14000.0, default_resonance: 0.05 },
    PresetInfo { name: "soundfont", category: "sampler", description: "General MIDI / custom SoundFont2 (.sf2) player via pure-Rust rustysynth. Params: sf2 (or --sf2 / AGENTDAW_SF2_PATH), bank, program (0..127), channel, drum_kit, fallback_synth", default_cutoff_hz: 18000.0, default_resonance: 0.0 },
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

pub fn is_drum_preset(name: &str) -> bool {
    matches!(
        name,
        "punchy_kick"
            | "soft_kick"
            | "industrial_snare"
            | "crisp_hat"
            | "open_hat"
            | "clap"
            | "metallic_perc"
            | "tom"
    )
}

pub fn preset_defaults(name: &str) -> (f32, f32) {
    INSTRUMENT_PRESETS
        .iter()
        .find(|p| p.name == name)
        .map(|p| (p.default_cutoff_hz as f32, p.default_resonance as f32))
        .unwrap_or((4000.0, 0.15))
}

/// Default GM program number for MIDI export when rendering built-in synths.
pub fn preset_to_gm_program(name: &str) -> u8 {
    match name {
        "sub_808" | "acid_bass" | "reese_bass" | "diesel_fm_bass" => 38, // Synth Bass 1
        "supersaw_lead" => 81, // Lead 2 (sawtooth)
        "cyber_arp" => 80,     // Lead 1 (square)
        "warm_pad" => 89,      // Pad 2 (warm)
        "diesel_brass" => 62,  // Synth Brass 1
        "plucked_bell" => 10,  // Music Box
        "dark_strings" => 49,  // String Ensemble 2
        "chiptune_pulse" | "chiptune" => 80,
        "karplus_strong" => 24, // Acoustic Guitar (nylon)
        "modal_bell" => 12,     // Marimba / Vibraphone
        _ => 0,
    }
}

pub fn presets_json() -> serde_json::Value {
    serde_json::json!({
        "instruments": INSTRUMENT_PRESETS,
        "sfx": SFX_PRESETS,
    })
}

/// Extra instrument-specific & expressive parameters passed at voice spawn.
#[derive(Debug, Clone)]
pub struct VoiceConfig {
    pub damping: f32,
    pub brightness: f32,
    pub pluck_pos: f32,
    pub modal_style: ModalStyle,
    pub chip_wave: ChipWave,
    pub duty_cycle: f32,
    pub chip_arp_hz: f32,
    pub chip_arp_semitones: Vec<i32>,
    pub vibrato_rate_hz: f32,
    pub vibrato_depth_cents: f32,
    pub vibrato_delay_sec: f32,
    pub start_freq: Option<f32>,
    pub glide_ms: f32,
    pub note_bend_semitones: f32,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            damping: 0.25,
            brightness: 0.70,
            pluck_pos: 0.22,
            modal_style: ModalStyle::Bell,
            chip_wave: ChipWave::Pulse,
            duty_cycle: 0.25,
            chip_arp_hz: 60.0,
            chip_arp_semitones: Vec::new(),
            vibrato_rate_hz: 0.0,
            vibrato_depth_cents: 0.0,
            vibrato_delay_sec: 0.08,
            start_freq: None,
            glide_ms: 0.0,
            note_bend_semitones: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalStyle {
    Bell,
    Marimba,
    Xylophone,
    Vibraphone,
    Metal,
}

impl ModalStyle {
    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "marimba" => Self::Marimba,
            "xylophone" | "xylo" => Self::Xylophone,
            "vibraphone" | "vibes" => Self::Vibraphone,
            "metal" | "anvil" | "gong" => Self::Metal,
            _ => Self::Bell,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipWave {
    Pulse,
    Triangle,
    Noise,
}

impl ChipWave {
    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "triangle" | "tri" => Self::Triangle,
            "noise" | "lfsr" => Self::Noise,
            _ => Self::Pulse,
        }
    }
}

/// Physical-modeled Karplus-Strong plucked string resonator (stereo dual-tap).
#[derive(Debug, Clone)]
struct KarplusState {
    buf: Vec<f32>,
    write_pos: usize,
    lp_state: f32,
    allpass_x1: f32,
    allpass_y1: f32,
    damping_gain: f32,
    brightness: f32,
    energy: f32,
    sr: f32,
}

impl KarplusState {
    fn new(freq_hz: f32, sr: f32, damping: f32, brightness: f32, pluck_pos: f32, rng: &mut Rng) -> Self {
        let f = freq_hz.clamp(28.0, 4200.0);
        let period_f = sr / f;
        let max_len = ((sr / 24.0).ceil() as usize).max(64);
        let mut buf = vec![0.0_f32; max_len];
        let period = (period_f.round() as usize).clamp(4, max_len - 2);

        // Excitation: burst of shaped noise + comb filter simulating pluck position along string
        let comb_delay = ((period as f32) * pluck_pos.clamp(0.05, 0.95)).round() as usize;
        let comb_delay = comb_delay.clamp(1, period.saturating_sub(1).max(1));

        let mut raw = vec![0.0_f32; period];
        let mut prev = 0.0_f32;
        let bright = brightness.clamp(0.05, 0.98);
        for s in &mut raw {
            let n = rng.next_bipolar();
            // Shape excitation spectrum based on brightness
            prev = prev * (1.0 - bright * 0.75) + n * (bright * 0.75);
            *s = prev;
        }
        // Apply pluck-position comb (subtracts reflected wave at pluck point) & remove DC
        let mut dc = 0.0_f32;
        for i in 0..period {
            let v = raw[i] - 0.75 * raw[(i + period - comb_delay) % period];
            buf[i] = v;
            dc += v;
        }
        dc /= period as f32;
        let mut peak = 0.01_f32;
        for i in 0..period {
            buf[i] -= dc;
            peak = peak.max(buf[i].abs());
        }
        let norm = 0.92 / peak;
        for i in 0..period {
            buf[i] *= norm;
        }

        // Loop decay per period: damping=0 -> long harp sustain (~0.9985), damping=1 -> muted (~0.955)
        let d = damping.clamp(0.0, 1.0);
        // Scale decay gracefully with pitch so high notes don't vanish instantly
        let pitch_comp = (f / 220.0).powf(0.18).clamp(0.75, 1.35);
        let base_decay = (0.9982 - d * 0.040).clamp(0.94, 0.9992);
        let damping_gain = base_decay.powf(1.0 / pitch_comp).clamp(0.93, 0.9994);

        Self {
            buf,
            write_pos: period % max_len,
            lp_state: 0.0,
            allpass_x1: 0.0,
            allpass_y1: 0.0,
            damping_gain,
            brightness: bright,
            energy: 1.0,
            sr,
        }
    }

    #[inline]
    fn next(&mut self, freq_hz: f32, released: bool) -> [f32; 2] {
        let len = self.buf.len();
        let delay = (self.sr / freq_hz.clamp(28.0, 4200.0)).clamp(3.0, (len - 2) as f32);
        let d_int = delay.floor() as usize;
        let frac = delay - d_int as f32;

        let idx0 = (self.write_pos + len - d_int) % len;
        let idx1 = (idx0 + len - 1) % len;
        let sample = self.buf[idx0] * (1.0 - frac) + self.buf[idx1] * frac;

        // Stereo pick-up tap slightly offset along string for natural acoustic width
        let tap_r = (self.write_pos + len - ((d_int * 3 / 4).max(2))) % len;
        let right_raw = 0.65 * sample + 0.35 * self.buf[tap_r];

        // One-pole lowpass loop filter (controls string brightness & harmonic roll-off)
        let coeff = 0.18 + self.brightness * 0.72;
        self.lp_state = self.lp_state * (1.0 - coeff) + sample * coeff;

        // Subtle allpass dispersion for organic acoustic string warmth
        let ap_c = 0.12;
        let ap_y = ap_c * self.lp_state + self.allpass_x1 - ap_c * self.allpass_y1;
        self.allpass_x1 = self.lp_state;
        self.allpass_y1 = ap_y;

        let mut g = self.damping_gain;
        if released {
            // Finger damp on note release (gentle palm mute)
            g *= 0.985;
        }
        let next_val = ap_y * g;
        self.buf[self.write_pos] = if next_val.abs() < 1e-18 { 0.0 } else { next_val };
        self.write_pos = (self.write_pos + 1) % len;

        self.energy = self.energy * 0.999 + sample.abs() * 0.001;
        [sample, right_raw]
    }
}

/// 6-mode resonant modal synthesis state (bells, marimba, xylophone, vibraphone, metal).
#[derive(Debug, Clone)]
struct ModalState {
    phases: [f32; 6],
    ratios: [f32; 6],
    amps: [f32; 6],
    decays: [f32; 6],
    pans: [f32; 6],
    tremolo_rate: f32,
    tremolo_phase: f32,
}

impl ModalState {
    fn new(style: ModalStyle, damping: f32, brightness: f32, sr: f32) -> Self {
        let d = damping.clamp(0.0, 1.0);
        let b = brightness.clamp(0.05, 1.0);
        let (ratios, base_amps, base_t60s, trem): ([f32; 6], [f32; 6], [f32; 6], f32) = match style {
            ModalStyle::Bell => (
                [1.0, 2.0, 2.756, 4.07, 5.404, 6.76],
                [1.0, 0.52, 0.44, 0.28, 0.18, 0.12],
                [2.2, 1.6, 1.1, 0.72, 0.45, 0.28],
                0.0,
            ),
            ModalStyle::Marimba => (
                [1.0, 3.98, 9.2, 15.8, 22.5, 30.0],
                [1.0, 0.32, 0.11, 0.04, 0.02, 0.01],
                [0.48, 0.16, 0.06, 0.03, 0.02, 0.015],
                0.0,
            ),
            ModalStyle::Xylophone => (
                [1.0, 3.0, 6.02, 9.8, 14.2, 19.5],
                [1.0, 0.55, 0.26, 0.12, 0.06, 0.03],
                [0.32, 0.14, 0.07, 0.04, 0.025, 0.015],
                0.0,
            ),
            ModalStyle::Vibraphone => (
                [1.0, 4.0, 9.95, 17.6, 26.8, 37.0],
                [1.0, 0.28, 0.10, 0.04, 0.02, 0.01],
                [1.8, 0.75, 0.30, 0.14, 0.07, 0.04],
                5.4,
            ),
            ModalStyle::Metal => (
                [1.0, 1.414, 2.756, 4.19, 5.83, 7.62],
                [0.9, 0.68, 0.55, 0.42, 0.30, 0.22],
                [1.5, 1.25, 0.95, 0.65, 0.45, 0.30],
                0.0,
            ),
        };

        let damp_scale = (1.35 - d * 0.95).clamp(0.25, 1.5);
        let mut amps = [0.0; 6];
        let mut decays = [0.0; 6];
        for i in 0..6 {
            let bright_w = if i == 0 { 1.0 } else { b.powf(i as f32 * 0.42) };
            amps[i] = base_amps[i] * bright_w;
            let t = (base_t60s[i] * damp_scale).max(0.012);
            decays[i] = (-5.5 / (t * sr)).exp();
        }

        Self {
            phases: [0.0; 6],
            ratios,
            amps,
            decays,
            pans: [0.0, -0.35, 0.38, -0.55, 0.58, -0.25],
            tremolo_rate: trem,
            tremolo_phase: 0.0,
        }
    }

    #[inline]
    fn next(&mut self, freq_hz: f32, sr: f32) -> [f32; 2] {
        let mut l = 0.0_f32;
        let mut r = 0.0_f32;
        let nyq = sr * 0.46;

        for i in 0..6 {
            let f = freq_hz * self.ratios[i];
            if f < nyq && self.amps[i] > 1e-5 {
                let s = (self.phases[i] * std::f32::consts::TAU).sin() * self.amps[i];
                let p = self.pans[i];
                l += s * (0.5 * (1.0 - p)).sqrt();
                r += s * (0.5 * (1.0 + p)).sqrt();
                self.phases[i] += f / sr;
                if self.phases[i] >= 1.0 {
                    self.phases[i] -= 1.0;
                }
            }
            self.amps[i] *= self.decays[i];
        }

        if self.tremolo_rate > 0.0 {
            self.tremolo_phase = (self.tremolo_phase + self.tremolo_rate / sr).rem_euclid(1.0);
            let trem = 0.78 + 0.22 * (self.tremolo_phase * std::f32::consts::TAU).sin();
            l *= trem;
            r *= trem;
        }

        [l * 0.62, r * 0.62]
    }
}

/// Authentic 8-bit NES/GameBoy oscillator state (duty pulse, 4-bit stepped triangle, 15-bit LFSR noise, 60Hz chord arp).
#[derive(Debug, Clone)]
struct ChiptuneState {
    wave: ChipWave,
    duty: f32,
    phase: f32,
    lfsr: u16,
    noise_accum: f32,
    noise_val: f32,
    arp_semitones: Vec<i32>,
    arp_hz: f32,
    arp_phase: f32,
}

impl ChiptuneState {
    fn new(wave: ChipWave, duty: f32, arp_hz: f32, arp_semitones: Vec<i32>, seed: u64) -> Self {
        let lfsr = ((seed & 0x7FFE) as u16) | 1;
        Self {
            wave,
            duty: duty.clamp(0.10, 0.55),
            phase: 0.0,
            lfsr,
            noise_accum: 0.0,
            noise_val: 0.0,
            arp_semitones,
            arp_hz: arp_hz.clamp(10.0, 120.0),
            arp_phase: 0.0,
        }
    }

    #[inline]
    fn next(&mut self, base_freq: f32, sr: f32) -> f32 {
        let freq = if self.arp_semitones.len() > 1 {
            let idx = (self.arp_phase.floor() as usize) % self.arp_semitones.len();
            self.arp_phase += self.arp_hz / sr;
            let semi = self.arp_semitones[idx] as f32;
            base_freq * 2.0_f32.powf(semi / 12.0)
        } else {
            base_freq
        };

        let dt = (freq / sr).clamp(1e-6, 0.48);
        let out = match self.wave {
            ChipWave::Pulse => {
                // Crisp NES pulse wave (12.5%, 25%, or 50% duty)
                if self.phase < self.duty { 0.85 } else { -0.85 }
            }
            ChipWave::Triangle => {
                // Authentic 4-bit 16-step quantized NES triangle channel
                let tri = if self.phase < 0.5 {
                    self.phase * 4.0 - 1.0
                } else {
                    3.0 - self.phase * 4.0
                };
                ((tri * 7.5).round() / 7.5).clamp(-1.0, 1.0)
            }
            ChipWave::Noise => {
                // Clocked 15-bit LFSR retro noise (pitch controls clock divider!)
                let clock_hz = (freq * 18.0).clamp(400.0, sr * 0.95);
                self.noise_accum += clock_hz / sr;
                while self.noise_accum >= 1.0 {
                    self.noise_accum -= 1.0;
                    let bit = (self.lfsr ^ (self.lfsr >> 1)) & 1;
                    self.lfsr = (self.lfsr >> 1) | (bit << 14);
                    // 4-bit DAC character
                    self.noise_val = if (self.lfsr & 1) == 1 { 0.82 } else { -0.82 };
                }
                self.noise_val
            }
        };

        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        out
    }
}

/// Active polyphonic synthesizer voice for an instrument preset.
#[derive(Debug, Clone)]
pub struct Voice {
    kind: VoiceKind,
    target_freq: f32,
    current_freq: f32,
    glide_coeff: f32,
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
    // v1.0.0 physical modeling & chiptune & expression
    karplus: Option<KarplusState>,
    modal: Option<ModalState>,
    chiptune: Option<ChiptuneState>,
    vib_rate_hz: f32,
    vib_depth_cents: f32,
    vib_delay_sec: f32,
    vib_phase: f32,
    note_bend_semitones: f32,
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
    KarplusStrong,
    ModalBell,
    Chiptune,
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
            "karplus_strong" => Self::KarplusStrong,
            "modal_bell" => Self::ModalBell,
            "chiptune" => Self::Chiptune,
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
        cfg: &VoiceConfig,
    ) -> Self {
        let kind = VoiceKind::from_name(preset);
        let target_freq = midi_to_hz(midi as f32);
        let (current_freq, glide_coeff) = if let Some(sf) = cfg.start_freq {
            if cfg.glide_ms > 0.5 {
                let g_sec = (cfg.glide_ms * 0.001).clamp(0.001, 2.0);
                (sf, (-4.5 / (g_sec * sr)).exp())
            } else {
                (target_freq, 0.0)
            }
        } else {
            (target_freq, 0.0)
        };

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
            VoiceKind::KarplusStrong => (
                // String rings naturally via delay-loop damping; envelope handles smooth tail end
                Adsr::new(0.001, 1.8, 0.25, 0.38, sr),
                Adsr::new(0.001, 0.20, 0.1, 0.10, sr),
                0.01,
                false,
                false,
            ),
            VoiceKind::ModalBell => {
                let rel = match cfg.modal_style {
                    ModalStyle::Marimba | ModalStyle::Xylophone => 0.18,
                    _ => 0.95,
                };
                (
                    Adsr::new(0.001, 1.6, 0.12, rel, sr),
                    Adsr::new(0.001, 0.05, 0.0, 0.02, sr),
                    0.01,
                    false,
                    false,
                )
            }
            VoiceKind::Chiptune => {
                if cfg.chip_wave == ChipWave::Noise {
                    (
                        Adsr::new(0.001, 0.11, 0.0, 0.04, sr),
                        Adsr::new(0.001, 0.08, 0.0, 0.02, sr),
                        0.01,
                        false,
                        true,
                    )
                } else {
                    (
                        Adsr::new(0.001, 0.14, 0.72, 0.045, sr),
                        Adsr::new(0.001, 0.10, 0.50, 0.03, sr),
                        0.01,
                        false,
                        false,
                    )
                }
            }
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
        let karplus = if kind == VoiceKind::KarplusStrong {
            Some(KarplusState::new(
                current_freq,
                sr,
                cfg.damping,
                cfg.brightness,
                cfg.pluck_pos,
                rng,
            ))
        } else {
            None
        };
        let modal = if kind == VoiceKind::ModalBell {
            Some(ModalState::new(cfg.modal_style, cfg.damping, cfg.brightness, sr))
        } else {
            None
        };
        let chiptune = if kind == VoiceKind::Chiptune {
            Some(ChiptuneState::new(
                cfg.chip_wave,
                cfg.duty_cycle,
                cfg.chip_arp_hz,
                cfg.chip_arp_semitones.clone(),
                seed,
            ))
        } else {
            None
        };

        let release_at_sample = if is_one_shot {
            (0.45 * sr) as usize
        } else {
            dur_samples.max((0.025 * sr) as usize)
        };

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
            target_freq,
            current_freq,
            glide_coeff,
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
            karplus,
            modal,
            chiptune,
            vib_rate_hz: cfg.vibrato_rate_hz,
            vib_depth_cents: cfg.vibrato_depth_cents,
            vib_delay_sec: cfg.vibrato_delay_sec,
            vib_phase: 0.0,
            note_bend_semitones: cfg.note_bend_semitones,
        }
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        if let Some(ref ks) = self.karplus {
            if self.released && ks.energy < 2e-4 && self.age_samples > (0.15 * self.sr) as usize {
                return false;
            }
        }
        self.amp_env.is_active()
    }

    #[inline]
    pub fn next(&mut self, base_cutoff: f32, resonance: f32, track_bend_semitones: f32) -> [f32; 2] {
        if !self.released && self.age_samples >= self.release_at_sample {
            self.released = true;
            self.amp_env.release();
            self.flt_env.release();
        }
        self.age_samples += 1;

        // Smooth portamento / glide
        if self.glide_coeff > 0.0 {
            self.current_freq =
                self.target_freq + (self.current_freq - self.target_freq) * self.glide_coeff;
        } else {
            self.current_freq = self.target_freq;
        }

        let t_sec = self.age_samples as f32 / self.sr;

        // Expressive pitch modulation: vibrato + track pitch bend + per-note bend ramp
        let mut pitch_ratio = 1.0_f32;
        if self.vib_rate_hz > 0.01 && self.vib_depth_cents.abs() > 0.01 {
            self.vib_phase = (self.vib_phase + self.vib_rate_hz / self.sr).rem_euclid(1.0);
            let onset = if self.vib_delay_sec > 0.001 {
                ((t_sec - self.vib_delay_sec * 0.5) / self.vib_delay_sec).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let cents = (self.vib_phase * std::f32::consts::TAU).sin() * self.vib_depth_cents * onset;
            pitch_ratio *= 2.0_f32.powf(cents / 1200.0);
        }
        let mut total_bend = track_bend_semitones;
        if self.note_bend_semitones.abs() > 1e-4 {
            let note_frac = (self.age_samples as f32 / self.release_at_sample.max(1) as f32).clamp(0.0, 1.0);
            total_bend += self.note_bend_semitones * note_frac;
        }
        if total_bend.abs() > 1e-4 {
            pitch_ratio *= 2.0_f32.powf(total_bend / 12.0);
        }

        let freq = (self.current_freq * pitch_ratio).clamp(20.0, self.sr * 0.46);

        let amp = self.amp_env.next();
        let fenv = self.flt_env.next();
        let penv = self.pitch_env.next();
        let update_ctrl = self.age_samples <= 1 || (self.age_samples & 3) == 0;

        let frame = match self.kind {
            VoiceKind::PunchyKick => {
                let f = 46.0 + 165.0 * penv * penv;
                let body = self.osc1.next(f, Wave::Sine, 0.5) * 0.95
                    + self.osc2.next(f * 2.0, Wave::Triangle, 0.5) * 0.12 * penv;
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
                let click =
                    self.osc2.next(240.0, Wave::Triangle, 0.5) * (-t_sec * 220.0).exp() * 0.22;
                if update_ctrl {
                    self.filter.set_params(base_cutoff.min(1800.0), resonance);
                }
                let s = ((body + click) * 1.15).tanh() * amp;
                self.filter.process([s, s], FilterMode::LowPass)
            }
            VoiceKind::IndustrialSnare => {
                let f_body = 175.0 + 150.0 * penv;
                let body = (self.osc1.next(f_body, Wave::Sine, 0.5)
                    + self.osc2.next(f_body * 1.62, Wave::Triangle, 0.5) * 0.55)
                    * (-t_sec * 26.0).exp();
                let clang =
                    self.fm.next(320.0, 2.37, 2.2 * fenv, 0.2) * (-t_sec * 32.0).exp() * 0.35;
                let n = self.noise.white();
                self.aux_filter.set_params(2200.0 + 2500.0 * fenv, 0.35);
                let rattle = self.aux_filter.process(n, FilterMode::HighPass) * 0.85;
                let l = ((body * 0.75 + clang + rattle) * 1.6).tanh() * amp;
                let r = ((body * 0.75 - clang * 0.8 + rattle * 0.95) * 1.6).tanh() * amp;
                if update_ctrl {
                    self.filter.set_params(base_cutoff, resonance);
                }
                self.filter.process([l, r], FilterMode::LowPass)
            }
            VoiceKind::CrispHat | VoiceKind::OpenHat => {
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
                if update_ctrl {
                    self.filter.set_params(7200.0, 0.22);
                }
                let hp = self
                    .filter
                    .process([metal + n_l, -metal * 0.85 + n_r], FilterMode::HighPass);
                let gain = if self.kind == VoiceKind::OpenHat {
                    0.72
                } else {
                    0.62
                };
                [hp[0] * amp * gain, hp[1] * amp * gain]
            }
            VoiceKind::Clap => {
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
                if update_ctrl {
                    self.filter.set_params(1350.0, 0.42);
                }
                let bp = self.filter.process([n_l, n_r], FilterMode::BandPass);
                [bp[0] * 1.5 * amp, bp[1] * 1.5 * amp]
            }
            VoiceKind::MetallicPerc => {
                let f = freq.clamp(120.0, 900.0);
                let s1 = self.fm.next(f, 2.76, 4.5 * fenv + 0.6, 0.35);
                let s2 = self.osc1.next(f * 1.414, Wave::Triangle, 0.5) * 0.4;
                let hit = self.noise.white() * (-t_sec * 240.0).exp() * 0.4;
                if update_ctrl {
                    self.filter
                        .set_params(base_cutoff.min(4800.0), resonance.max(0.25));
                }
                let out = self
                    .filter
                    .process([s1 + s2 + hit, s1 * 0.9 - s2 + hit], FilterMode::BandPass);
                [out[0] * amp * 1.3, out[1] * amp * 1.3]
            }
            VoiceKind::Tom => {
                let base_f = freq.clamp(65.0, 220.0);
                let f = base_f + base_f * 1.35 * penv * penv;
                let body = self.osc1.next(f, Wave::Sine, 0.5) * 0.85
                    + self.osc2.next(f * 1.5, Wave::Triangle, 0.5) * 0.22 * penv;
                let slap = self.noise.pink() * (-t_sec * 180.0).exp() * 0.25;
                let s = ((body + slap) * 1.25).tanh() * amp;
                [s, s]
            }
            VoiceKind::Sub808 => {
                let f = freq * (1.0 + 0.85 * penv * penv);
                let sub = self.osc1.next(f, Wave::Sine, 0.5);
                let warm = self.osc2.next(f * 2.0, Wave::Triangle, 0.5) * 0.14;
                let s = ((sub + warm) * 1.35).tanh();
                if update_ctrl {
                    self.filter.set_params(base_cutoff, resonance);
                }
                let out = self.filter.process([s, s], FilterMode::LowPass);
                [out[0] * amp * 0.95, out[1] * amp * 0.95]
            }
            VoiceKind::AcidBass => {
                let saw = self.osc1.next(freq, Wave::Saw, 0.5);
                let sq = self.osc2.next(freq, Wave::Pulse, 0.42);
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
                let s1 = self.osc1.next(freq * 0.992, Wave::Saw, 0.5);
                let s2 = self.osc2.next(freq * 1.008, Wave::Saw, 0.5);
                let sub = self.osc3.next(freq * 0.5, Wave::Sine, 0.5) * 0.55;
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
                let mod_idx = 0.9 + 3.4 * fenv;
                let fm_sig = self.fm.next(freq, 2.0, mod_idx, 0.42);
                let grit_saw = self.osc1.next(freq * 1.003, Wave::Saw, 0.5) * 0.38;
                let sub = self.osc2.next(freq, Wave::Sine, 0.5) * 0.62;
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
                let vib = 1.0
                    + 0.0025
                        * (self.lfo_phase * std::f32::consts::TAU).sin()
                        * (t_sec * 3.0).min(1.0);
                let ss = self
                    .supersaw
                    .as_mut()
                    .unwrap()
                    .next(freq * vib, 0.55, 0.85);
                let sub = self.osc1.next(freq * 0.5, Wave::Pulse, 0.5) * 0.18;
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
                let p = self.osc1.next(freq, Wave::Pulse, pw);
                let s = self.osc2.next(freq * 1.004, Wave::Saw, 0.5);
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
                let ss = self.supersaw.as_mut().unwrap().next(freq, 0.68, 0.95);
                let warm_p = self.osc1.next(freq * 0.5, Wave::Pulse, pw) * 0.22;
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
                let pitch = freq * (1.0 - 0.018 * penv);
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
                let bell = self.fm.next(freq, 3.5, 2.8 * fenv + 0.15, 0.08);
                let shimmer = self.osc1.next(freq * 2.004, Wave::Sine, 0.5) * 0.24 * fenv;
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
                    .next(freq * drift, 0.72, 0.92);
                let tri = self.osc1.next(freq * 0.5, Wave::Triangle, 0.5) * 0.26;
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
                let p = self.osc1.next(freq * vib, Wave::Pulse, 0.25);
                if update_ctrl {
                    self.filter.set_params(base_cutoff, resonance);
                }
                let out = self.filter.process([p, p], FilterMode::LowPass);
                [out[0] * amp * 0.72, out[1] * amp * 0.72]
            }
            VoiceKind::KarplusStrong => {
                let ks = self.karplus.as_mut().unwrap().next(freq, self.released);
                if update_ctrl {
                    self.filter.set_params(base_cutoff, resonance);
                }
                let out = self.filter.process(ks, FilterMode::LowPass);
                // Smooth gate ramp on release without choking natural string sustain while held
                let env_gate = if self.released { amp } else { (t_sec * 400.0).min(1.0) };
                [out[0] * env_gate * 1.15, out[1] * env_gate * 1.15]
            }
            VoiceKind::ModalBell => {
                let res = self.modal.as_mut().unwrap().next(freq, self.sr);
                // Crisp wooden/metal mallet strike transient
                let mallet_env = (-t_sec * 260.0).exp();
                self.aux_filter.set_params((freq * 3.2).clamp(400.0, 6000.0), 0.35);
                let mallet = self
                    .aux_filter
                    .process(self.noise.pink(), FilterMode::BandPass)
                    * mallet_env
                    * 0.35;
                if update_ctrl {
                    self.filter.set_params(base_cutoff, resonance);
                }
                let out = self
                    .filter
                    .process([res[0] + mallet, res[1] + mallet], FilterMode::LowPass);
                let gate = if self.released { amp.max(0.25) * amp } else { 1.0 };
                [out[0] * gate * 1.1, out[1] * gate * 1.1]
            }
            VoiceKind::Chiptune => {
                let chip = self.chiptune.as_mut().unwrap().next(freq, self.sr);
                if update_ctrl {
                    self.filter.set_params(base_cutoff, resonance);
                }
                let out = self.filter.process([chip, chip], FilterMode::LowPass);
                [out[0] * amp * 0.72, out[1] * amp * 0.72]
            }
        };

        sanitize_frame([frame[0] * self.velocity, frame[1] * self.velocity])
    }
}

/// Render a procedural studio SFX preset to stereo f32 frames (guaranteed -1.0 dBTP ceiling, 0 clipping, 0 NaN).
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

    let pitch_jitter = 0.94 + rng.next_f32() * 0.12;
    let mut raw_frames = Vec::with_capacity(total_samples + latency);

    for i in 0..(total_samples + latency) {
        let frame = if i >= total_samples {
            [0.0, 0.0]
        } else {
            let t = i as f32 / srf;
            let norm_t = t / dur;
            let end_fade = if norm_t > 0.92 {
                ((1.0 - norm_t) / 0.08).clamp(0.0, 1.0)
            } else {
                1.0
            };

            let dry = match preset {
                "explosion" => {
                    let sub_f = (24.0 + 95.0 * (-t * 14.0).exp()) * pitch_jitter;
                    let sub = osc1.next(sub_f, Wave::Sine, 0.5) * (-t * 2.4).exp() * 1.15;
                    let blast_env = (t * 250.0).min(1.0) * (-t * 2.1).exp();
                    let nl = noise_l.pink() * 0.8 + noise_l.white() * 0.35;
                    let nr = noise_r.pink() * 0.8 + noise_r.white() * 0.35;
                    let fc = 180.0 + 4800.0 * (-t * 4.2).exp();
                    svf.set_params(fc, 0.25);
                    let roar = svf.process([nl * blast_env, nr * blast_env], FilterMode::LowPass);
                    let crack_prob = 0.004 * (-t * 2.5).exp();
                    let cr_l = if rng.next_f32() < crack_prob {
                        rng.next_bipolar() * 1.6
                    } else {
                        0.0
                    };
                    let cr_r = if rng.next_f32() < crack_prob {
                        rng.next_bipolar() * 1.6
                    } else {
                        0.0
                    };
                    svf2.set_params(2600.0, 0.4);
                    let crack = svf2.process([cr_l, cr_r], FilterMode::BandPass);
                    let s = soft_saturate_stereo(
                        [
                            sub + roar[0] * 1.2 + crack[0],
                            sub + roar[1] * 1.2 + crack[1],
                        ],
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
                    let env = (t * 300.0).min(1.0) * (1.0 - norm_t * 0.85).max(0.0);
                    let hum = osc1.next(60.0 * pitch_jitter, Wave::Saw, 0.5) * 0.35
                        + osc2.next(120.0 * pitch_jitter, Wave::Pulse, 0.18) * 0.40;
                    let arc_mod =
                        1.0 + 2.8 * (t * 47.0).sin().abs() + 1.5 * (t * 113.0).cos().abs();
                    let zap_l = fm1.next(320.0 * arc_mod * pitch_jitter, 2.73, 5.5, 0.45);
                    let zap_r = fm2.next(335.0 * arc_mod * pitch_jitter, 3.17, 5.2, 0.45);
                    let spark_gate = if (t * 28.0).sin() > -0.35 { 1.0 } else { 0.25 };
                    let sp_l = noise_l.white() * spark_gate * 0.55;
                    let sp_r = noise_r.white() * spark_gate * 0.55;
                    svf.set_params(3400.0 + 2600.0 * (t * 31.0).sin().abs(), 0.45);
                    let sparks = svf.process(
                        [sp_l + zap_l * 0.7, sp_r + zap_r * 0.7],
                        FilterMode::HighPass,
                    );
                    let sat = soft_saturate_stereo(
                        [
                            (hum * 0.45 + sparks[0] * 0.58) * env,
                            (hum * 0.45 + sparks[1] * 0.58) * env,
                        ],
                        0.45,
                    );
                    let rev = reverb.process(sat);
                    [sat[0] * 0.72 + rev[0] * 0.22, sat[1] * 0.72 + rev[1] * 0.22]
                }
                "mortar_launch" => {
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
                        [
                            thump + tube[0] + whistle + air_f[0],
                            thump + tube[1] + whistle + air_f[1],
                        ],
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
                        [
                            (c1 * 0.6 + c2 * 0.5 + strike) * env,
                            (c1 * 0.55 - c2 * 0.5 + strike) * env,
                        ],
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
                    let out = svf.process(
                        [
                            (s1 + s2 + bell) * env,
                            (s1 * 0.8 + s2 * 1.1 + bell) * env,
                        ],
                        FilterMode::LowPass,
                    );
                    let rev = reverb.process(out);
                    [out[0] + rev[0] * 0.35, out[1] + rev[1] * 0.35]
                }
                "alarm_siren" => {
                    let cycle = (t * 1.25).fract();
                    let sweep = if cycle < 0.55 {
                        cycle / 0.55
                    } else {
                        1.0 - (cycle - 0.55) / 0.45
                    };
                    let f = (320.0 + 420.0 * sweep) * pitch_jitter;
                    let h1 = osc1.next(f, Wave::Saw, 0.5);
                    let h2 = osc2.next(f * 1.012, Wave::Pulse, 0.35);
                    let h3 = osc3.next(f * 1.498, Wave::Saw, 0.5) * 0.38;
                    svf.set_params(1800.0 + 1400.0 * sweep, 0.42);
                    let env = (t * 40.0).min(1.0);
                    let out = svf.process(
                        [
                            (h1 + h2 + h3) * 0.38 * env,
                            (h1 * 0.9 + h2 * 1.05 + h3) * 0.38 * env,
                        ],
                        FilterMode::BandPass,
                    );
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
