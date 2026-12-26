use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

use crate::presets::is_instrument_preset;

fn default_bpm() -> f32 {
    120.0
}
fn default_bars() -> usize {
    4
}
fn default_loop_seamless() -> bool {
    true
}
fn default_volume() -> CurveParam {
    CurveParam::Fixed(0.8)
}
fn default_pan() -> CurveParam {
    CurveParam::Fixed(0.0)
}
fn default_reverb_room() -> f32 {
    0.68
}
fn default_reverb_damp() -> f32 {
    0.45
}
fn default_reverb_wet() -> f32 {
    0.72
}
fn default_delay_feedback() -> f32 {
    0.38
}
fn default_delay_sixteenths() -> f32 {
    3.0
}
fn default_glue() -> bool {
    true
}
fn default_limiter_ceiling() -> f32 {
    -1.0
}
fn default_mid_hz() -> f32 {
    1000.0
}
fn default_vib_rate() -> f32 {
    5.5
}
fn default_vib_depth() -> f32 {
    20.0
}
fn default_vib_delay() -> f32 {
    0.08
}
fn default_tempo_curve() -> String {
    "step".to_string()
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Song {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default = "default_bpm")]
    pub bpm: f32,
    #[serde(default = "default_bars")]
    pub bars: usize,
    #[serde(default)]
    pub time_signature: Option<String>,
    #[serde(default)]
    pub tempo_changes: Vec<TempoChange>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub swing: f32,
    #[serde(default)]
    pub humanize: Option<HumanizeConfig>,
    #[serde(default = "default_loop_seamless")]
    pub loop_seamless: bool,
    #[serde(default)]
    pub master: MasterConfig,
    #[serde(default)]
    pub sections: Vec<SectionDef>,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub mixes: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TempoChange {
    #[serde(alias = "at_bar")]
    pub bar: f64,
    pub bpm: f32,
    #[serde(default = "default_tempo_curve")]
    pub curve: String, // "step" | "linear" | "ritardando" | "accelerando"
    #[serde(default)]
    pub duration_bars: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct HumanizeConfig {
    #[serde(default)]
    pub timing_ms: f32,
    #[serde(default)]
    pub velocity_jitter: f32,
    #[serde(default)]
    pub seed: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VibratoConfig {
    #[serde(default = "default_vib_rate")]
    pub rate_hz: f32,
    #[serde(default = "default_vib_depth")]
    pub depth_cents: f32,
    #[serde(default = "default_vib_delay")]
    pub delay_sec: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EqConfig {
    #[serde(default)]
    pub low_db: f32,
    #[serde(default)]
    pub mid_db: f32,
    #[serde(default)]
    pub high_db: f32,
    #[serde(default = "default_mid_hz")]
    pub mid_hz: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MasterConfig {
    #[serde(default = "default_reverb_room", alias = "room_size")]
    pub reverb_room: f32,
    #[serde(default = "default_reverb_damp", alias = "damping")]
    pub reverb_damp: f32,
    #[serde(default = "default_reverb_wet", alias = "wet")]
    pub reverb_wet: f32,
    #[serde(default = "default_delay_feedback")]
    pub delay_feedback: f32,
    #[serde(default = "default_delay_sixteenths")]
    pub delay_sixteenths: f32,
    #[serde(default)]
    pub eq: Option<EqConfig>,
    #[serde(default)]
    pub fade_in_sec: f32,
    #[serde(default)]
    pub fade_out_sec: f32,
    #[serde(default = "default_glue")]
    pub glue_comp: bool,
    #[serde(default = "default_limiter_ceiling")]
    pub limiter_ceiling_db: f32,
}

impl Default for MasterConfig {
    fn default() -> Self {
        Self {
            reverb_room: default_reverb_room(),
            reverb_damp: default_reverb_damp(),
            reverb_wet: default_reverb_wet(),
            delay_feedback: default_delay_feedback(),
            delay_sixteenths: default_delay_sixteenths(),
            eq: None,
            fade_in_sec: 0.0,
            fade_out_sec: 0.0,
            glue_comp: default_glue(),
            limiter_ceiling_db: default_limiter_ceiling(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SectionDef {
    pub name: String,
    pub bars: usize,
    #[serde(default)]
    pub tracks: Option<Vec<String>>,
}

/// Flexible parameter supporting a single value, multi-point automation array, or named curve.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum CurveParam {
    Fixed(f32),
    Points(Vec<f32>),
    Shaped {
        from: f32,
        to: f32,
        #[serde(default)]
        curve: String,
    },
}

impl CurveParam {
    fn shape_t(t: f32, curve: &str) -> f32 {
        let tc = t.clamp(0.0, 1.0);
        match curve.to_ascii_lowercase().as_str() {
            "exp" | "crescendo" | "fade_in" => tc * tc,
            "diminuendo" | "fade_out" => 1.0 - (1.0 - tc) * (1.0 - tc),
            "smooth" | "sine" => 0.5 - 0.5 * (tc * std::f32::consts::PI).cos(),
            _ => tc,
        }
    }

    /// Linearly evaluate parameter across normalized song progress t in [0.0, 1.0].
    pub fn eval_linear(&self, t: f32, min_v: f32, max_v: f32) -> f32 {
        let v = match self {
            CurveParam::Fixed(x) => *x,
            CurveParam::Points(pts) => {
                if pts.is_empty() {
                    return min_v;
                }
                if pts.len() == 1 {
                    return pts[0].clamp(min_v, max_v);
                }
                let scaled = t.clamp(0.0, 1.0) * (pts.len() - 1) as f32;
                let i = (scaled.floor() as usize).min(pts.len() - 2);
                let frac = scaled - i as f32;
                pts[i] + (pts[i + 1] - pts[i]) * frac
            }
            CurveParam::Shaped { from, to, curve } => {
                let s = Self::shape_t(t, curve);
                from + (to - from) * s
            }
        };
        v.clamp(min_v, max_v)
    }

    /// Evaluate frequency cutoff in Hz (exponential interpolation feels natural to the ear).
    pub fn eval_freq(&self, t: f32) -> f32 {
        let v = match self {
            CurveParam::Fixed(x) => *x,
            CurveParam::Points(pts) => {
                if pts.is_empty() {
                    return 4000.0;
                }
                if pts.len() == 1 {
                    return pts[0].clamp(40.0, 19500.0);
                }
                let scaled = t.clamp(0.0, 1.0) * (pts.len() - 1) as f32;
                let i = (scaled.floor() as usize).min(pts.len() - 2);
                let frac = scaled - i as f32;
                let a = pts[i].clamp(40.0, 19500.0);
                let b = pts[i + 1].clamp(40.0, 19500.0);
                a * (b / a).powf(frac)
            }
            CurveParam::Shaped { from, to, curve } => {
                let s = Self::shape_t(t, curve);
                let a = from.clamp(40.0, 19500.0);
                let b = to.clamp(40.0, 19500.0);
                a * (b / a).powf(s)
            }
        };
        v.clamp(40.0, 19500.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ArpMode {
    #[default]
    None,
    Up16,
    Down16,
    UpDown16,
    Pulse8,
    Pulse16,
    Chip,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct TrackPattern {
    #[serde(default)]
    pub steps: Option<String>,
    #[serde(default)]
    pub notes: Option<Vec<String>>,
    #[serde(default)]
    pub chords: Option<Vec<String>>,
    #[serde(default)]
    pub arp: Option<ArpMode>,
    #[serde(default)]
    pub mute: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Track {
    pub name: String,
    pub preset: String,
    #[serde(default = "default_volume")]
    pub volume: CurveParam,
    #[serde(default = "default_pan")]
    pub pan: CurveParam,
    #[serde(default)]
    pub sidechain: f32,
    #[serde(default)]
    pub reverb_send: f32,
    #[serde(default)]
    pub delay_send: f32,
    #[serde(default)]
    pub drive: f32,
    #[serde(default)]
    pub overdrive: f32,
    #[serde(default)]
    pub distortion: f32,
    #[serde(default)]
    pub cabinet_hz: Option<f32>,
    #[serde(default)]
    pub eq: Option<EqConfig>,
    #[serde(default)]
    pub cutoff_hz: Option<CurveParam>,
    #[serde(default)]
    pub resonance: Option<f32>,
    #[serde(default)]
    pub octave: i32,
    // SoundFont2 fields (preset == "soundfont")
    #[serde(default)]
    pub sf2: Option<String>,
    #[serde(default)]
    pub bank: i32,
    #[serde(default)]
    pub program: i32,
    #[serde(default)]
    pub channel: Option<u8>,
    #[serde(default)]
    pub drum_kit: bool,
    #[serde(default)]
    pub fallback_synth: Option<String>,
    // Physical modeling & Chiptune parameters
    #[serde(default)]
    pub damping: Option<f32>,
    #[serde(default)]
    pub brightness: Option<f32>,
    #[serde(default)]
    pub pluck_pos: Option<f32>,
    #[serde(default)]
    pub modal_style: Option<String>,
    #[serde(default)]
    pub chip_wave: Option<String>,
    #[serde(default)]
    pub duty_cycle: Option<f32>,
    #[serde(default)]
    pub chip_arp_hz: Option<f32>,
    // Expressive performance
    #[serde(default)]
    pub humanize: Option<HumanizeConfig>,
    #[serde(default)]
    pub vibrato: Option<VibratoConfig>,
    #[serde(default)]
    pub pitch_bend: Option<CurveParam>,
    #[serde(default)]
    pub legato: bool,
    #[serde(default)]
    pub glide_ms: f32,
    // Patterns
    #[serde(default)]
    pub steps: Option<String>,
    #[serde(default)]
    pub notes: Option<Vec<String>>,
    #[serde(default)]
    pub chords: Option<Vec<String>>,
    #[serde(default)]
    pub arp: ArpMode,
    #[serde(default)]
    pub sections: HashMap<String, TrackPattern>,
    #[serde(default)]
    pub mute: bool,
}

/// A scheduled musical event in 16th-note grid coordinates.
#[derive(Debug, Clone)]
pub struct GridEvent {
    pub start_step: usize,
    pub dur_steps: usize,
    pub midi: i32,
    pub velocity: f32,
    pub bend_semitones: f32,
    pub chip_arp_semitones: Vec<i32>,
}

/// Parse time signature like "4/4", "3/4", "5/4", "6/8", "7/8" -> (num, den, sixteenth_steps_per_bar).
pub fn parse_time_signature(ts: Option<&str>) -> Result<(u8, u8, usize), String> {
    let raw = ts.unwrap_or("4/4").trim();
    if raw.is_empty() {
        return Ok((4, 4, 16));
    }
    let (n_str, d_str) = raw
        .split_once('/')
        .ok_or_else(|| format!("Invalid time_signature '{}': expected 'N/D' like '3/4' or '7/8'", raw))?;
    let num: u8 = n_str
        .trim()
        .parse::<u8>()
        .map_err(|_| format!("Invalid time_signature numerator in '{}'", raw))?;
    let den: u8 = d_str
        .trim()
        .parse::<u8>()
        .map_err(|_| format!("Invalid time_signature denominator in '{}'", raw))?;
    if num == 0 || num > 32 {
        return Err(format!("time_signature numerator {} out of range 1..=32", num));
    }
    if !matches!(den, 2 | 4 | 8 | 16) {
        return Err(format!(
            "time_signature denominator {} must be one of 2, 4, 8, 16",
            den
        ));
    }
    let steps_per_bar = (num as usize * 16) / (den as usize);
    Ok((num, den, steps_per_bar))
}

/// Parse note name like "D2", "Bb3", "F#4", "C-1" into MIDI note number (C4 = 60).
pub fn parse_note_name(s: &str) -> Result<i32, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err("Empty note name".into());
    }
    let bytes = s.as_bytes();
    let base = match bytes[0].to_ascii_uppercase() {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return Err(format!("Invalid note letter in '{}'", s)),
    };
    let mut idx = 1;
    let mut accidental = 0i32;
    while idx < bytes.len() {
        match bytes[idx] {
            b'#' => {
                accidental += 1;
                idx += 1;
            }
            b'b' => {
                accidental -= 1;
                idx += 1;
            }
            _ => break,
        }
    }
    let octave: i32 = if idx < bytes.len() {
        s[idx..]
            .parse::<i32>()
            .map_err(|_| format!("Invalid octave in note '{}'", s))?
    } else {
        4
    };
    let midi = (octave + 1) * 12 + base + accidental;
    if !(0..=127).contains(&midi) {
        return Err(format!("MIDI note out of range (0..127) for '{}'", s));
    }
    Ok(midi)
}

/// Parse chord symbol like "Dm", "Bb", "C", "A7", "F#m7", "Cmaj7", "D5", "Dm9", "G9", "Dm@3".
pub fn parse_chord_symbol(sym: &str, default_octave: i32) -> Result<Vec<i32>, String> {
    let s = sym.trim();
    if s.is_empty() {
        return Err("Empty chord symbol".into());
    }
    let bytes = s.as_bytes();
    let root_pc = match bytes[0].to_ascii_uppercase() {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return Err(format!("Invalid chord root in '{}'", s)),
    };
    let mut idx = 1;
    let mut acc = 0i32;
    if idx < bytes.len() {
        match bytes[idx] {
            b'#' => {
                acc = 1;
                idx += 1;
            }
            b'b' => {
                acc = -1;
                idx += 1;
            }
            _ => {}
        }
    }
    let rest = &s[idx..];
    let (quality, octave) = if let Some((q, oct_str)) = rest.split_once('@') {
        let oct = oct_str
            .parse::<i32>()
            .map_err(|_| format!("Invalid chord octave in '{}'", s))?;
        (q, oct)
    } else {
        (rest, default_octave)
    };

    let root_midi = (octave + 1) * 12 + root_pc + acc;
    let intervals: &[i32] = match quality {
        "" | "maj" => &[0, 4, 7],
        "m" | "min" => &[0, 3, 7],
        "7" => &[0, 4, 7, 10],
        "m7" | "min7" => &[0, 3, 7, 10],
        "maj7" | "M7" => &[0, 4, 7, 11],
        "m7b5" | "halfdim" => &[0, 3, 6, 10],
        "dim" => &[0, 3, 6],
        "dim7" => &[0, 3, 6, 9],
        "aug" | "+" => &[0, 4, 8],
        "sus2" => &[0, 2, 7],
        "sus4" | "sus" => &[0, 5, 7],
        "5" => &[0, 7, 12],
        "6" => &[0, 4, 7, 9],
        "m6" => &[0, 3, 7, 9],
        "add9" => &[0, 4, 7, 14],
        "m9" | "min9" => &[0, 3, 7, 10, 14],
        "maj9" => &[0, 4, 7, 11, 14],
        "9" => &[0, 4, 7, 10, 14],
        "madd9" => &[0, 3, 7, 14],
        _ => return Err(format!("Unsupported chord quality '{}' in '{}'", quality, s)),
    };

    Ok(intervals
        .iter()
        .map(|&iv| (root_midi + iv).clamp(12, 115))
        .collect())
}

/// Compile a single TrackPattern (steps / notes / chords+arp) over `total_steps`, tiling smoothly if shorter.
pub fn compile_pattern(
    steps: Option<&str>,
    notes: Option<&[String]>,
    chords: Option<&[String]>,
    arp: ArpMode,
    octave_shift: i32,
    start_offset_step: usize,
    total_steps: usize,
    default_midi: i32,
) -> Result<Vec<GridEvent>, String> {
    let mut events = Vec::new();
    let semitone_shift = octave_shift * 12;

    if let Some(grid_str) = steps {
        let chars: Vec<char> = grid_str
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '|')
            .collect();
        if !chars.is_empty() {
            for s in 0..total_steps {
                let ch = chars[s % chars.len()];
                let vel = match ch {
                    'x' | 'X' => Some(1.0),
                    'o' | 'O' => Some(0.7),
                    '.' => Some(0.4),
                    '-' | '_' => None,
                    other => return Err(format!("Invalid character '{}' in steps grid", other)),
                };
                if let Some(v) = vel {
                    events.push(GridEvent {
                        start_step: start_offset_step + s,
                        dur_steps: 1,
                        midi: (default_midi + semitone_shift).clamp(12, 115),
                        velocity: v,
                        bend_semitones: 0.0,
                        chip_arp_semitones: Vec::new(),
                    });
                }
            }
        }
    }

    if let Some(note_list) = notes {
        if !note_list.is_empty() {
            let mut parsed: Vec<(Option<i32>, usize, f32, f32)> =
                Vec::with_capacity(note_list.len());
            let mut pattern_len = 0usize;
            for tok in note_list {
                let parts: Vec<&str> = tok.trim().split(':').collect();
                if parts.is_empty() {
                    continue;
                }
                let dur: usize = if parts.len() >= 2 {
                    parts[1]
                        .parse::<usize>()
                        .map_err(|_| format!("Invalid note duration in '{}'", tok))?
                        .max(1)
                } else {
                    1
                };
                let mut vel: f32 = 0.9;
                let mut bend: f32 = 0.0;
                for &extra in parts.iter().skip(2) {
                    let e_low = extra.to_ascii_lowercase();
                    if let Some(b_str) = e_low.strip_prefix("bend") {
                        bend = b_str
                            .parse::<f32>()
                            .map_err(|_| format!("Invalid pitch bend '{}' in '{}'", extra, tok))?
                            .clamp(-24.0, 24.0);
                    } else {
                        vel = extra
                            .parse::<f32>()
                            .map_err(|_| format!("Invalid velocity in '{}'", tok))?
                            .clamp(0.05, 1.0);
                    }
                }
                let pitch = if parts[0] == "-" || parts[0].eq_ignore_ascii_case("R") {
                    None
                } else {
                    Some((parse_note_name(parts[0])? + semitone_shift).clamp(12, 115))
                };
                parsed.push((pitch, dur, vel, bend));
                pattern_len += dur;
            }
            if pattern_len > 0 {
                let mut cursor = 0usize;
                while cursor < total_steps {
                    for &(pitch, dur, vel, bend) in &parsed {
                        if cursor >= total_steps {
                            break;
                        }
                        let clipped_dur = dur.min(total_steps - cursor);
                        if let Some(midi) = pitch {
                            events.push(GridEvent {
                                start_step: start_offset_step + cursor,
                                dur_steps: clipped_dur,
                                midi,
                                velocity: vel,
                                bend_semitones: bend,
                                chip_arp_semitones: Vec::new(),
                            });
                        }
                        cursor += dur;
                    }
                }
            }
        }
    }

    if let Some(chord_list) = chords {
        if !chord_list.is_empty() {
            let mut parsed: Vec<(Option<Vec<i32>>, usize, f32)> =
                Vec::with_capacity(chord_list.len());
            let mut pattern_len = 0usize;
            for tok in chord_list {
                let parts: Vec<&str> = tok.trim().split(':').collect();
                if parts.is_empty() {
                    continue;
                }
                let dur: usize = if parts.len() >= 2 {
                    parts[1]
                        .parse::<usize>()
                        .map_err(|_| format!("Invalid chord duration in '{}'", tok))?
                        .max(1)
                } else {
                    16
                };
                let vel: f32 = if parts.len() >= 3 {
                    parts[2]
                        .parse::<f32>()
                        .map_err(|_| format!("Invalid chord velocity in '{}'", tok))?
                        .clamp(0.05, 1.0)
                } else {
                    0.82
                };
                let notes_vec = if parts[0] == "-" || parts[0].eq_ignore_ascii_case("R") {
                    None
                } else {
                    let base_notes = parse_chord_symbol(parts[0], 3)?;
                    Some(
                        base_notes
                            .into_iter()
                            .map(|m| (m + semitone_shift).clamp(12, 115))
                            .collect(),
                    )
                };
                parsed.push((notes_vec, dur, vel));
                pattern_len += dur;
            }

            if pattern_len > 0 {
                let mut cursor = 0usize;
                while cursor < total_steps {
                    for (chord_notes, dur, vel) in &parsed {
                        if cursor >= total_steps {
                            break;
                        }
                        let clipped_dur = (*dur).min(total_steps - cursor);
                        if let Some(ref cnotes) = chord_notes {
                            if !cnotes.is_empty() {
                                match arp {
                                    ArpMode::None => {
                                        for &m in cnotes {
                                            events.push(GridEvent {
                                                start_step: start_offset_step + cursor,
                                                dur_steps: clipped_dur,
                                                midi: m,
                                                velocity: *vel,
                                                bend_semitones: 0.0,
                                                chip_arp_semitones: Vec::new(),
                                            });
                                        }
                                    }
                                    ArpMode::Up16 => {
                                        for k in 0..clipped_dur {
                                            let m = cnotes[k % cnotes.len()];
                                            events.push(GridEvent {
                                                start_step: start_offset_step + cursor + k,
                                                dur_steps: 1,
                                                midi: m,
                                                velocity: if k % 4 == 0 { *vel } else { *vel * 0.8 },
                                                bend_semitones: 0.0,
                                                chip_arp_semitones: Vec::new(),
                                            });
                                        }
                                    }
                                    ArpMode::Down16 => {
                                        for k in 0..clipped_dur {
                                            let idx = cnotes.len() - 1 - (k % cnotes.len());
                                            events.push(GridEvent {
                                                start_step: start_offset_step + cursor + k,
                                                dur_steps: 1,
                                                midi: cnotes[idx],
                                                velocity: if k % 4 == 0 { *vel } else { *vel * 0.8 },
                                                bend_semitones: 0.0,
                                                chip_arp_semitones: Vec::new(),
                                            });
                                        }
                                    }
                                    ArpMode::UpDown16 => {
                                        let mut seq = cnotes.clone();
                                        if cnotes.len() > 2 {
                                            for &m in cnotes[1..cnotes.len() - 1].iter().rev() {
                                                seq.push(m);
                                            }
                                        }
                                        for k in 0..clipped_dur {
                                            let m = seq[k % seq.len()];
                                            events.push(GridEvent {
                                                start_step: start_offset_step + cursor + k,
                                                dur_steps: 1,
                                                midi: m,
                                                velocity: if k % 4 == 0 { *vel } else { *vel * 0.82 },
                                                bend_semitones: 0.0,
                                                chip_arp_semitones: Vec::new(),
                                            });
                                        }
                                    }
                                    ArpMode::Pulse8 => {
                                        let mut k = 0;
                                        while k < clipped_dur {
                                            let d = (clipped_dur - k).min(2);
                                            let v = if k % 4 == 0 { *vel } else { *vel * 0.78 };
                                            for &m in cnotes {
                                                events.push(GridEvent {
                                                    start_step: start_offset_step + cursor + k,
                                                    dur_steps: d,
                                                    midi: m,
                                                    velocity: v,
                                                    bend_semitones: 0.0,
                                                    chip_arp_semitones: Vec::new(),
                                                });
                                            }
                                            k += 2;
                                        }
                                    }
                                    ArpMode::Pulse16 => {
                                        for k in 0..clipped_dur {
                                            let v = if k % 4 == 0 { *vel } else { *vel * 0.72 };
                                            for &m in cnotes {
                                                events.push(GridEvent {
                                                    start_step: start_offset_step + cursor + k,
                                                    dur_steps: 1,
                                                    midi: m,
                                                    velocity: v,
                                                    bend_semitones: 0.0,
                                                    chip_arp_semitones: Vec::new(),
                                                });
                                            }
                                        }
                                    }
                                    ArpMode::Chip => {
                                        // Single voice cycling rapidly at 60 Hz through chord semitone offsets!
                                        let root = cnotes[0];
                                        let offsets: Vec<i32> =
                                            cnotes.iter().map(|&m| m - root).collect();
                                        events.push(GridEvent {
                                            start_step: start_offset_step + cursor,
                                            dur_steps: clipped_dur,
                                            midi: root,
                                            velocity: *vel,
                                            bend_semitones: 0.0,
                                            chip_arp_semitones: offsets,
                                        });
                                    }
                                }
                            }
                        }
                        cursor += *dur;
                    }
                }
            }
        }
    }

    Ok(events)
}

/// Compile a full track across all bars (respecting `time_signature` and `song.sections`).
pub fn compile_track_events(song: &Song, track: &Track) -> Result<Vec<GridEvent>, String> {
    if track.mute {
        return Ok(Vec::new());
    }
    let (_, _, steps_per_bar) = parse_time_signature(song.time_signature.as_deref())?;
    let default_midi = if track.drum_kit || track.channel == Some(10) {
        36 // GM Acoustic Bass Drum default for step grid
    } else {
        48
    };

    if song.sections.is_empty() {
        let total_steps = song.bars * steps_per_bar;
        return compile_pattern(
            track.steps.as_deref(),
            track.notes.as_deref(),
            track.chords.as_deref(),
            track.arp,
            track.octave,
            0,
            total_steps,
            default_midi,
        );
    }

    let mut all_events = Vec::new();
    let mut step_cursor = 0usize;
    let max_steps = song.bars * steps_per_bar;

    for sec in &song.sections {
        if step_cursor >= max_steps {
            break;
        }
        let sec_steps = (sec.bars * steps_per_bar).min(max_steps - step_cursor);
        let active_in_sec = match &sec.tracks {
            Some(list) => list.iter().any(|n| n == &track.name),
            None => true,
        };

        if let Some(pat) = track.sections.get(&sec.name) {
            if !pat.mute && active_in_sec {
                let evs = compile_pattern(
                    pat.steps.as_deref(),
                    pat.notes.as_deref(),
                    pat.chords.as_deref(),
                    pat.arp.unwrap_or(track.arp),
                    track.octave,
                    step_cursor,
                    sec_steps,
                    default_midi,
                )?;
                all_events.extend(evs);
            }
        } else if active_in_sec {
            let evs = compile_pattern(
                track.steps.as_deref(),
                track.notes.as_deref(),
                track.chords.as_deref(),
                track.arp,
                track.octave,
                step_cursor,
                sec_steps,
                default_midi,
            )?;
            all_events.extend(evs);
        }
        step_cursor += sec_steps;
    }

    if step_cursor < max_steps {
        let evs = compile_pattern(
            track.steps.as_deref(),
            track.notes.as_deref(),
            track.chords.as_deref(),
            track.arp,
            track.octave,
            step_cursor,
            max_steps - step_cursor,
            default_midi,
        )?;
        all_events.extend(evs);
    }

    Ok(all_events)
}

/// Tempo map mapping arbitrary 16th-note step positions to exact elapsed time in seconds.
#[derive(Debug, Clone)]
pub struct TempoMap {
    base_bpm: f64,
    steps_per_bar: usize,
    changes: Vec<TempoChange>,
}

impl TempoMap {
    pub fn from_song(song: &Song) -> Result<Self, String> {
        let (_, _, steps_per_bar) = parse_time_signature(song.time_signature.as_deref())?;
        let mut changes = song.tempo_changes.clone();
        changes.sort_by(|a, b| a.bar.partial_cmp(&b.bar).unwrap_or(std::cmp::Ordering::Equal));
        Ok(Self {
            base_bpm: song.bpm.clamp(20.0, 300.0) as f64,
            steps_per_bar,
            changes,
        })
    }

    pub fn steps_per_bar(&self) -> usize {
        self.steps_per_bar
    }

    pub fn bpm_at_step(&self, step: f64) -> f64 {
        let mut current = self.base_bpm;
        let spb = self.steps_per_bar as f64;
        for tc in &self.changes {
            let start_step = tc.bar.max(0.0) * spb;
            let target = (tc.bpm as f64).clamp(20.0, 300.0);
            if step < start_step {
                break;
            }
            let is_ramp = !tc.curve.eq_ignore_ascii_case("step") && tc.duration_bars > 0.0;
            if is_ramp {
                let dur_steps = tc.duration_bars * spb;
                let end_step = start_step + dur_steps;
                if step >= end_step {
                    current = target;
                } else {
                    let frac = ((step - start_step) / dur_steps).clamp(0.0, 1.0);
                    return current + (target - current) * frac;
                }
            } else {
                current = target;
            }
        }
        current
    }

    /// Exact elapsed seconds at fractional 16th-note step `target_step`.
    pub fn step_to_sec(&self, target_step: f64) -> f64 {
        if target_step <= 0.0 {
            return 0.0;
        }
        if self.changes.is_empty() {
            // Exact closed form (bit-for-bit compatible with v0.1.0)
            return target_step * 60.0 / (4.0 * self.base_bpm);
        }
        // Numerical integration with 8 sub-steps per 16th note for silky ritardando/accelerando
        const SUB: usize = 8;
        let total_sub = (target_step * SUB as f64).floor() as usize;
        let d_step = 1.0 / SUB as f64;
        let mut sec = 0.0;
        for k in 0..total_sub {
            let mid = (k as f64 + 0.5) * d_step;
            let bpm = self.bpm_at_step(mid);
            sec += d_step * 60.0 / (4.0 * bpm);
        }
        let rem = target_step - (total_sub as f64 * d_step);
        if rem > 1e-9 {
            let bpm = self.bpm_at_step(target_step - rem * 0.5);
            sec += rem * 60.0 / (4.0 * bpm);
        }
        sec
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ValidationReport {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub summary: SongSummary,
}

#[derive(Debug, Clone, Serialize)]
pub struct SongSummary {
    pub title: String,
    pub bpm: f32,
    pub bars: usize,
    pub time_signature: String,
    pub duration_sec: f64,
    pub track_count: usize,
    pub mixes: Vec<String>,
}

pub fn validate_song(song: &Song) -> ValidationReport {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    if !(20.0..=300.0).contains(&song.bpm) {
        errors.push(format!("bpm={} out of valid range 20..300", song.bpm));
    }
    if song.bars == 0 || song.bars > 256 {
        errors.push(format!("bars={} out of valid range 1..256", song.bars));
    }
    if !(0.0..=0.35).contains(&song.swing) {
        warnings.push(format!("swing={} will be clamped to 0.0..0.3", song.swing));
    }
    if song.tracks.is_empty() {
        errors.push("Song has no tracks".to_string());
    }

    let ts_label = song
        .time_signature
        .clone()
        .unwrap_or_else(|| "4/4".to_string());
    let steps_per_bar = match parse_time_signature(song.time_signature.as_deref()) {
        Ok((_, _, spb)) => spb,
        Err(e) => {
            errors.push(e);
            16
        }
    };

    for (idx, tc) in song.tempo_changes.iter().enumerate() {
        if !(20.0..=300.0).contains(&tc.bpm) {
            errors.push(format!(
                "tempo_changes[{}].bpm={} out of valid range 20..300",
                idx, tc.bpm
            ));
        }
    }

    let mut track_names = std::collections::HashSet::new();
    for t in &song.tracks {
        if !track_names.insert(t.name.as_str()) {
            warnings.push(format!("Duplicate track name '{}'", t.name));
        }
        if !is_instrument_preset(&t.preset) {
            errors.push(format!(
                "Track '{}' uses unknown preset '{}'. Run `agentdaw presets` to list valid presets.",
                t.name, t.preset
            ));
        }
        if t.preset == "soundfont" {
            if let Some(ref fb) = t.fallback_synth {
                if !is_instrument_preset(fb) || fb == "soundfont" {
                    errors.push(format!(
                        "Track '{}' has invalid fallback_synth '{}'",
                        t.name, fb
                    ));
                }
            }
        }
        if t.steps.is_none()
            && t.notes.is_none()
            && t.chords.is_none()
            && t.sections.is_empty()
        {
            warnings.push(format!(
                "Track '{}' has no steps, notes, chords, or section patterns",
                t.name
            ));
        }
        if let Err(e) = compile_track_events(song, t) {
            errors.push(format!("Track '{}': {}", t.name, e));
        }
    }

    for (mix_name, members) in &song.mixes {
        if members.is_empty() {
            warnings.push(format!("Mix '{}' has no tracks", mix_name));
        }
        for m in members {
            if !track_names.contains(m.as_str()) {
                errors.push(format!(
                    "Mix '{}' references unknown track '{}'",
                    mix_name, m
                ));
            }
        }
    }

    let duration_sec = match TempoMap::from_song(song) {
        Ok(tm) => tm.step_to_sec((song.bars * steps_per_bar) as f64),
        Err(_) => 0.0,
    };

    ValidationReport {
        valid: errors.is_empty(),
        errors,
        warnings,
        summary: SongSummary {
            title: song.title.clone().unwrap_or_else(|| "Untitled".into()),
            bpm: song.bpm,
            bars: song.bars,
            time_signature: ts_label,
            duration_sec: (duration_sec * 1000.0).round() / 1000.0,
            track_count: song.tracks.len(),
            mixes: song.mixes.keys().cloned().collect(),
        },
    }
}

pub fn schema_json() -> serde_json::Value {
    serde_json::json!({
        "format": "AgentDAW Song JSON v1.0.0",
        "top_level_fields": {
            "title": "string (optional)",
            "bpm": "number (20..300, default 120)",
            "bars": "integer (1..256)",
            "time_signature": "string (default '4/4'; supports '3/4', '4/4', '5/4', '6/8', '7/8', '9/8', '12/8', etc.)",
            "tempo_changes": "[{ bar: f64, bpm: f32, curve?: 'step'|'linear'|'ritardando'|'accelerando', duration_bars?: f64 }]",
            "key": "string (optional metadata, e.g. 'A minor', 'D minor')",
            "swing": "number (0.0..0.3, delays odd 16th steps)",
            "humanize": "{ timing_ms: f32, velocity_jitter: f32, seed?: u64 } (global performance humanization)",
            "loop_seamless": "bool (default true; 2-pass render wraps reverb/delay seamlessly into bar 1)",
            "master": {
                "reverb_room": "0.0..1.0 (alias room_size, default 0.68)",
                "reverb_damp": "0.0..1.0 (alias damping, default 0.45)",
                "reverb_wet": "0.0..1.5 (alias wet, default 0.72)",
                "delay_feedback": "0.0..0.85 (default 0.38)",
                "delay_sixteenths": "number (default 3.0 = dotted 8th)",
                "eq": "{ low_db, mid_db, high_db, mid_hz? } (optional master 3-band EQ)",
                "fade_in_sec": "number (default 0.0)",
                "fade_out_sec": "number (default 0.0)",
                "glue_comp": "bool (default true)",
                "limiter_ceiling_db": "number (default -1.0 dBTP true-peak brickwall limiter)"
            },
            "sections": "[{ name, bars, tracks?: [track_names] }]",
            "tracks": "Track[]",
            "mixes": "{ mix_name: [track_names] } (sample-synced adaptive mixes via --stems)"
        },
        "track_fields": {
            "name": "string (unique track id)",
            "preset": "string (built-in synth, physical model 'karplus_strong'/'modal_bell', 'chiptune', or 'soundfont')",
            "volume": "number OR [p0, p1, ...] OR { from, to, curve: 'linear'|'crescendo'|'diminuendo'|'fade_in'|'fade_out' }",
            "pan": "number (-1..1) OR automation curve",
            "cutoff_hz": "number OR [start_hz, end_hz, ...] OR shaped curve",
            "resonance": "0.0..0.95",
            "sidechain": "0.0..1.0 (kick-triggered ducking)",
            "reverb_send": "0.0..1.0",
            "delay_send": "0.0..1.0",
            "drive": "0.0..1.0 (soft tanh saturation)",
            "overdrive": "0.0..1.0 (tube guitar amp overdrive + cabinet)",
            "distortion": "0.0..1.0 (high-gain rock/metal distortion + cabinet)",
            "cabinet_hz": "number (optional 24dB/oct speaker cabinet lowpass, default 3800 Hz when overdrive/distortion > 0)",
            "eq": "{ low_db, mid_db, high_db, mid_hz? } (per-track 3-band EQ)",
            "octave": "integer octave shift",
            "soundfont_fields": {
                "sf2": "string path to .sf2 (fallback: --sf2 CLI flag or AGENTDAW_SF2_PATH env var)",
                "bank": "integer (default 0; 128 for drum_kit)",
                "program": "integer 0..127 (General MIDI patch number)",
                "channel": "integer 1..16 (10 = drums)",
                "drum_kit": "bool (true for GM percussion kit on channel 10)",
                "fallback_synth": "optional built-in preset name if .sf2 file is unavailable"
            },
            "physical_and_retro_fields": {
                "damping": "0.0..1.0 (karplus_strong / modal_bell decay damping)",
                "brightness": "0.0..1.0 (karplus_strong / modal_bell harmonic brightness)",
                "pluck_pos": "0.05..0.95 (karplus_strong pluck point along string)",
                "modal_style": "'bell' | 'marimba' | 'xylophone' | 'vibraphone' | 'metal'",
                "chip_wave": "'pulse' | 'triangle' | 'noise' (for chiptune preset)",
                "duty_cycle": "0.125 | 0.25 | 0.50 (for chiptune pulse)",
                "chip_arp_hz": "number (default 60.0 Hz for arp: 'chip')"
            },
            "expression_fields": {
                "humanize": "{ timing_ms, velocity_jitter, seed? } (per-track override)",
                "vibrato": "{ rate_hz, depth_cents, delay_sec? }",
                "pitch_bend": "number (semitones) OR automation curve",
                "legato": "bool (smooth pitch glide between consecutive notes)",
                "glide_ms": "number (portamento glide duration in ms)"
            },
            "steps": "string rhythm grid: x=1.0, o=0.7, .=0.4, -=rest (spaces and '|' ignored)",
            "notes": "string[] like ['D4:4', 'F4:2:0.8', 'A4:4:bend+2', '-:4'] (NOTE:DUR_16THS[:VEL][:bend±N])",
            "chords": "string[] like ['Dm9:16', 'G9:16', 'Cmaj7:16', 'A7:16'] (CHORD:DUR_16THS[:VEL])",
            "arp": "'none' | 'up16' | 'down16' | 'updown16' | 'pulse8' | 'pulse16' | 'chip'",
            "sections": "{ section_name: { steps?, notes?, chords?, arp?, mute? } }"
        },
        "chord_qualities": ["maj", "m", "7", "m7", "maj7", "m7b5", "dim", "dim7", "aug", "sus2", "sus4", "5", "6", "m6", "add9", "9", "m9", "maj9"],
        "cli_examples": [
            "agentdaw render song.json -o out.wav --analyze",
            "agentdaw render song.json -o out.wav --stems stems_dir --export-midi out.mid --analyze",
            "agentdaw render orchestral.json --sf2 GeneralUser.sf2 -o orch.wav --analyze",
            "agentdaw export-midi song.json -o song.mid",
            "agentdaw sfx explosion --seed 42 -o boom.wav",
            "agentdaw analyze out.wav",
            "agentdaw presets",
            "agentdaw mcp"
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_notes_chords_and_time_signatures() {
        assert_eq!(parse_note_name("C4").unwrap(), 60);
        assert_eq!(parse_note_name("D2").unwrap(), 38);
        assert_eq!(parse_note_name("Bb2").unwrap(), 46);
        assert_eq!(parse_note_name("F#3").unwrap(), 54);

        assert_eq!(parse_chord_symbol("Dm", 3).unwrap(), vec![50, 53, 57]);
        assert_eq!(parse_chord_symbol("Bb", 3).unwrap(), vec![58, 62, 65]);
        assert_eq!(parse_chord_symbol("A7", 3).unwrap(), vec![57, 61, 64, 67]);
        assert_eq!(parse_chord_symbol("D5", 3).unwrap(), vec![50, 57, 62]);
        assert_eq!(parse_chord_symbol("Dm9", 3).unwrap(), vec![50, 53, 57, 60, 64]);

        assert_eq!(parse_time_signature(Some("3/4")).unwrap(), (3, 4, 12));
        assert_eq!(parse_time_signature(Some("4/4")).unwrap(), (4, 4, 16));
        assert_eq!(parse_time_signature(Some("5/4")).unwrap(), (5, 4, 20));
        assert_eq!(parse_time_signature(Some("6/8")).unwrap(), (6, 8, 12));
        assert_eq!(parse_time_signature(Some("7/8")).unwrap(), (7, 8, 14));
    }
}
