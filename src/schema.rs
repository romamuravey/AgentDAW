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
fn default_volume() -> f32 {
    0.8
}
fn default_reverb_room() -> f32 {
    0.68
}
fn default_reverb_damp() -> f32 {
    0.45
}
fn default_delay_feedback() -> f32 {
    0.38
}
fn default_delay_sixteenths() -> f32 {
    3.0 // dotted 8th
}
fn default_glue() -> bool {
    true
}
fn default_limiter_ceiling() -> f32 {
    -1.0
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
    pub key: Option<String>,
    #[serde(default)]
    pub swing: f32,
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
pub struct MasterConfig {
    #[serde(default = "default_reverb_room")]
    pub reverb_room: f32,
    #[serde(default = "default_reverb_damp")]
    pub reverb_damp: f32,
    #[serde(default = "default_delay_feedback")]
    pub delay_feedback: f32,
    #[serde(default = "default_delay_sixteenths")]
    pub delay_sixteenths: f32,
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
            delay_feedback: default_delay_feedback(),
            delay_sixteenths: default_delay_sixteenths(),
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

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum CutoffParam {
    Fixed(f32),
    Automated(Vec<f32>),
}

impl CutoffParam {
    /// Evaluate cutoff frequency in Hz at normalized song progress t in [0.0, 1.0].
    pub fn eval(&self, t: f32) -> f32 {
        match self {
            CutoffParam::Fixed(v) => v.clamp(40.0, 19500.0),
            CutoffParam::Automated(pts) => {
                if pts.is_empty() {
                    return 4000.0;
                }
                if pts.len() == 1 {
                    return pts[0].clamp(40.0, 19500.0);
                }
                let scaled = t.clamp(0.0, 1.0) * (pts.len() - 1) as f32;
                let i = (scaled.floor() as usize).min(pts.len() - 2);
                let frac = scaled - i as f32;
                // Exponential frequency interpolation feels musical to the ear
                let a = pts[i].clamp(40.0, 19500.0);
                let b = pts[i + 1].clamp(40.0, 19500.0);
                (a * (b / a).powf(frac)).clamp(40.0, 19500.0)
            }
        }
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
    pub volume: f32,
    #[serde(default)]
    pub pan: f32,
    #[serde(default)]
    pub sidechain: f32,
    #[serde(default)]
    pub reverb_send: f32,
    #[serde(default)]
    pub delay_send: f32,
    #[serde(default)]
    pub drive: f32,
    #[serde(default)]
    pub cutoff_hz: Option<CutoffParam>,
    #[serde(default)]
    pub resonance: Option<f32>,
    #[serde(default)]
    pub octave: i32,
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

/// Parse chord symbol like "Dm", "Bb", "C", "A7", "F#m7", "Cmaj7", "D5", "Gsus4", "Dm3" into MIDI notes.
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
    // Optional trailing octave digit after quality, e.g. "Dm3" or "Bb2" — only when not a chord extension like 5,7,9,2,4
    let (quality, octave) = match rest {
        "" | "maj" => ("maj", default_octave),
        "m" | "min" => ("m", default_octave),
        "7" => ("7", default_octave),
        "m7" | "min7" => ("m7", default_octave),
        "maj7" | "M7" => ("maj7", default_octave),
        "dim" => ("dim", default_octave),
        "dim7" => ("dim7", default_octave),
        "aug" | "+" => ("aug", default_octave),
        "sus2" => ("sus2", default_octave),
        "sus4" | "sus" => ("sus4", default_octave),
        "5" => ("5", default_octave),
        "add9" => ("add9", default_octave),
        "m9" => ("m9", default_octave),
        "9" => ("9", default_octave),
        "madd9" => ("madd9", default_octave),
        other => {
            // Check explicit octave syntax like "Dm@3" or "Bb@4"
            if let Some((q, oct_str)) = other.split_once('@') {
                let oct = oct_str
                    .parse::<i32>()
                    .map_err(|_| format!("Invalid chord octave in '{}'", s))?;
                (q, oct)
            } else {
                return Err(format!("Unsupported chord quality '{}' in '{}'", other, s));
            }
        }
    };

    let root_midi = (octave + 1) * 12 + root_pc + acc;
    let intervals: &[i32] = match quality {
        "" | "maj" => &[0, 4, 7],
        "m" | "min" => &[0, 3, 7],
        "7" => &[0, 4, 7, 10],
        "m7" | "min7" => &[0, 3, 7, 10],
        "maj7" | "M7" => &[0, 4, 7, 11],
        "dim" => &[0, 3, 6],
        "dim7" => &[0, 3, 6, 9],
        "aug" | "+" => &[0, 4, 8],
        "sus2" => &[0, 2, 7],
        "sus4" | "sus" => &[0, 5, 7],
        "5" => &[0, 7, 12],
        "add9" => &[0, 4, 7, 14],
        "m9" => &[0, 3, 7, 10, 14],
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
                    });
                }
            }
        }
    }

    if let Some(note_list) = notes {
        if !note_list.is_empty() {
            // Parse sequence once
            let mut parsed: Vec<(Option<i32>, usize, f32)> = Vec::with_capacity(note_list.len());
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
                let vel: f32 = if parts.len() >= 3 {
                    parts[2]
                        .parse::<f32>()
                        .map_err(|_| format!("Invalid velocity in '{}'", tok))?
                        .clamp(0.05, 1.0)
                } else {
                    0.9
                };
                let pitch = if parts[0] == "-" || parts[0].eq_ignore_ascii_case("R") {
                    None
                } else {
                    Some((parse_note_name(parts[0])? + semitone_shift).clamp(12, 115))
                };
                parsed.push((pitch, dur, vel));
                pattern_len += dur;
            }
            if pattern_len > 0 {
                let mut cursor = 0usize;
                while cursor < total_steps {
                    for &(pitch, dur, vel) in &parsed {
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
                                                });
                                            }
                                        }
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

/// Compile a full track across all bars (respecting song.sections if present).
pub fn compile_track_events(song: &Song, track: &Track) -> Result<Vec<GridEvent>, String> {
    if track.mute {
        return Ok(Vec::new());
    }
    let default_midi = 48; // C3 default for unpitched steps

    if song.sections.is_empty() {
        let total_steps = song.bars * 16;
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
    let max_steps = song.bars * 16;

    for sec in &song.sections {
        if step_cursor >= max_steps {
            break;
        }
        let sec_steps = (sec.bars * 16).min(max_steps - step_cursor);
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

    // If song.bars is longer than sum(sections.bars), tile track's base pattern for remainder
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

    let duration_sec = if song.bpm > 0.0 {
        (song.bars as f64) * 4.0 * 60.0 / (song.bpm as f64)
    } else {
        0.0
    };

    ValidationReport {
        valid: errors.is_empty(),
        errors,
        warnings,
        summary: SongSummary {
            title: song.title.clone().unwrap_or_else(|| "Untitled".into()),
            bpm: song.bpm,
            bars: song.bars,
            duration_sec: (duration_sec * 1000.0).round() / 1000.0,
            track_count: song.tracks.len(),
            mixes: song.mixes.keys().cloned().collect(),
        },
    }
}

pub fn schema_json() -> serde_json::Value {
    serde_json::json!({
        "format": "AgentDAW Song JSON v1",
        "top_level_fields": {
            "title": "string (optional)",
            "bpm": "number (20..300, default 120)",
            "bars": "integer (1..256, 4/4 bars, 1 bar = 16 sixteenth steps)",
            "key": "string (optional metadata, e.g. 'D minor')",
            "swing": "number (0.0..0.3, delays odd 16th steps)",
            "loop_seamless": "bool (default true; 2-pass render wraps reverb/delay seamlessly into bar 1)",
            "master": {
                "reverb_room": "0.0..1.0 (default 0.68)",
                "reverb_damp": "0.0..1.0 (default 0.45)",
                "delay_feedback": "0.0..0.85 (default 0.38)",
                "delay_sixteenths": "number (default 3.0 = dotted 8th)",
                "glue_comp": "bool (default true)",
                "limiter_ceiling_db": "number (default -1.0)"
            },
            "sections": "[{ name, bars, tracks?: [track_names] }] (optional song sections)",
            "tracks": "Track[]",
            "mixes": "{ mix_name: [track_names] } (rendered to sample-synced <dir>/<mix>.wav via --stems)"
        },
        "track_fields": {
            "name": "string (unique track id)",
            "preset": "string (instrument preset name; run `agentdaw presets`)",
            "volume": "0.0..2.0 (default 0.8)",
            "pan": "-1.0..1.0 (default 0.0)",
            "sidechain": "0.0..1.0 (ducking triggered by active kick tracks)",
            "reverb_send": "0.0..1.0",
            "delay_send": "0.0..1.0",
            "drive": "0.0..1.0 (tanh saturation)",
            "cutoff_hz": "number OR [start_hz, end_hz, ...] (filter automation across song)",
            "resonance": "0.0..0.95",
            "octave": "integer semitone octave shift (e.g. -1, 0, +1)",
            "steps": "string rhythm grid: x=1.0, o=0.7, .=0.4, -=rest (spaces and '|' ignored)",
            "notes": "string[] like ['D2:4', 'F2:2', 'A2:2:0.7', '-:4'] (NOTE:DUR_16THS[:VEL])",
            "chords": "string[] like ['Dm:16', 'Bb:16', 'C:16', 'A7:16'] (CHORD:DUR_16THS[:VEL])",
            "arp": "'none' | 'up16' | 'down16' | 'updown16' | 'pulse8' | 'pulse16'",
            "sections": "{ section_name: { steps?, notes?, chords?, arp?, mute? } } (optional overrides)"
        },
        "chord_qualities": ["maj", "m", "7", "m7", "maj7", "dim", "dim7", "aug", "sus2", "sus4", "5", "add9", "9", "m9"],
        "cli_examples": [
            "agentdaw render song.json -o out.wav --analyze",
            "agentdaw render song.json --stems out_dir --analyze",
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
    fn parse_notes_and_chords() {
        assert_eq!(parse_note_name("C4").unwrap(), 60);
        assert_eq!(parse_note_name("D2").unwrap(), 38);
        assert_eq!(parse_note_name("Bb2").unwrap(), 46);
        assert_eq!(parse_note_name("F#3").unwrap(), 54);

        assert_eq!(parse_chord_symbol("Dm", 3).unwrap(), vec![50, 53, 57]);
        assert_eq!(parse_chord_symbol("Bb", 3).unwrap(), vec![58, 62, 65]);
        assert_eq!(parse_chord_symbol("A7", 3).unwrap(), vec![57, 61, 64, 67]);
        assert_eq!(parse_chord_symbol("D5", 3).unwrap(), vec![50, 57, 62]);
    }
}
