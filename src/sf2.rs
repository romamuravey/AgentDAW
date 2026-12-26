use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};

use crate::dsp::fx::sanitize_frame;

/// Cache of loaded SoundFont2 banks shared across tracks in a render pass.
#[derive(Default)]
pub struct Sf2Cache {
    loaded: HashMap<PathBuf, Arc<SoundFont>>,
}

impl Sf2Cache {
    pub fn new() -> Self {
        Self {
            loaded: HashMap::new(),
        }
    }

    pub fn load(&mut self, path: &Path) -> Result<Arc<SoundFont>, String> {
        if let Some(sf) = self.loaded.get(path) {
            return Ok(Arc::clone(sf));
        }
        let mut file = File::open(path).map_err(|e| {
            format!(
                "Failed to open SoundFont '{}': {}. Provide a valid .sf2 via track `sf2`, CLI `--sf2 <path>`, env `AGENTDAW_SF2_PATH`, or set `fallback_synth`.",
                path.display(),
                e
            )
        })?;
        let sf = SoundFont::new(&mut file).map_err(|e| {
            format!(
                "Failed to parse SoundFont '{}': {:?}",
                path.display(),
                e
            )
        })?;
        let arc = Arc::new(sf);
        self.loaded.insert(path.to_path_buf(), Arc::clone(&arc));
        Ok(arc)
    }
}

/// Resolve `.sf2` path priority: track.sf2 -> CLI/MCP --sf2 -> AGENTDAW_SF2_PATH env var.
pub fn resolve_sf2_path(track_sf2: Option<&str>, override_sf2: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = track_sf2 {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    if let Some(p) = override_sf2 {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    if let Ok(env_p) = std::env::var("AGENTDAW_SF2_PATH") {
        let trimmed = env_p.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    None
}

const SF2_BLOCK: usize = 64;

/// Per-track SoundFont2 synthesizer wrapper with block rendering and MIDI expression.
pub struct Sf2TrackSynth {
    synth: Synthesizer,
    channel: i32,
    buf_l: [f32; SF2_BLOCK],
    buf_r: [f32; SF2_BLOCK],
    pos: usize,
    last_bend_raw: i32,
}

impl Sf2TrackSynth {
    pub fn new(
        sf: &Arc<SoundFont>,
        sample_rate: u32,
        bank: i32,
        program: i32,
        channel_1_based: Option<u8>,
        drum_kit: bool,
    ) -> Result<Self, String> {
        let mut settings = SynthesizerSettings::new(sample_rate as i32);
        settings.enable_reverb_and_chorus = false; // AgentDAW handles master reverb/delay cleanly
        let mut synth = Synthesizer::new(sf, &settings)
            .map_err(|e| format!("Failed to initialize rustysynth: {:?}", e))?;

        let is_drums = drum_kit || channel_1_based == Some(10);
        let channel: i32 = if is_drums {
            9
        } else {
            channel_1_based
                .map(|c| (c.clamp(1, 16) - 1) as i32)
                .unwrap_or(0)
        };

        let effective_bank = if is_drums && bank == 0 {
            128
        } else {
            bank.clamp(0, 128)
        };
        let effective_prog = program.clamp(0, 127);

        // Bank select CC0 + Program Change
        synth.process_midi_message(channel, 0xB0, 0x00, effective_bank);
        synth.process_midi_message(channel, 0xC0, effective_prog, 0);
        // Full channel volume & neutral pan (AgentDAW controls pan/volume curves externally)
        synth.process_midi_message(channel, 0xB0, 0x07, 127);
        synth.process_midi_message(channel, 0xB0, 0x0A, 64);

        Ok(Self {
            synth,
            channel,
            buf_l: [0.0; SF2_BLOCK],
            buf_r: [0.0; SF2_BLOCK],
            pos: SF2_BLOCK, // triggers render on first call
            last_bend_raw: 8192,
        })
    }

    pub fn note_on(&mut self, midi: i32, velocity: f32) {
        let vel = ((velocity.clamp(0.01, 1.0) * 127.0).round() as i32).clamp(1, 127);
        self.synth.note_on(self.channel, midi.clamp(0, 127), vel);
    }

    pub fn note_off(&mut self, midi: i32) {
        self.synth.note_off(self.channel, midi.clamp(0, 127));
    }

    /// Set pitch bend in semitones (assuming standard GM ±2 semitone bend range).
    pub fn set_pitch_bend_semitones(&mut self, semitones: f32) {
        let norm = (semitones / 2.0).clamp(-1.0, 1.0);
        let raw = (8192.0 + norm * 8191.0).round() as i32;
        if (raw - self.last_bend_raw).abs() >= 4 {
            self.last_bend_raw = raw;
            let lsb = raw & 0x7F;
            let msb = (raw >> 7) & 0x7F;
            self.synth.process_midi_message(self.channel, 0xE0, lsb, msb);
        }
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        if self.pos >= SF2_BLOCK {
            self.synth.render(&mut self.buf_l, &mut self.buf_r);
            self.pos = 0;
        }
        let f = sanitize_frame([self.buf_l[self.pos], self.buf_r[self.pos]]);
        self.pos += 1;
        f
    }
}
