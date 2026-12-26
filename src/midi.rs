use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use crate::presets::{is_drum_preset, preset_to_gm_program};
use crate::schema::{compile_track_events, parse_time_signature, Song, TempoMap};

const PPQ: u16 = 480;
const TICKS_PER_16TH: u32 = (PPQ as u32) / 4; // 120 ticks per 16th note

fn push_vlq(buf: &mut Vec<u8>, mut val: u32) {
    let mut bytes = [0u8; 4];
    let mut n = 0usize;
    bytes[n] = (val & 0x7F) as u8;
    n += 1;
    val >>= 7;
    while val > 0 {
        bytes[n] = ((val & 0x7F) as u8) | 0x80;
        n += 1;
        val >>= 7;
    }
    for i in (0..n).rev() {
        buf.push(bytes[i]);
    }
}

fn write_track_chunk(w: &mut BufWriter<File>, data: &[u8]) -> Result<(), String> {
    w.write_all(b"MTrk")
        .map_err(|e| format!("Failed writing MIDI track header: {}", e))?;
    let len = data.len() as u32;
    w.write_all(&len.to_be_bytes())
        .map_err(|e| format!("Failed writing MIDI track length: {}", e))?;
    w.write_all(data)
        .map_err(|e| format!("Failed writing MIDI track data: {}", e))?;
    Ok(())
}

fn push_meta_text(track: &mut Vec<u8>, delta: u32, meta_type: u8, text: &str) {
    push_vlq(track, delta);
    track.push(0xFF);
    track.push(meta_type);
    let b = text.as_bytes();
    push_vlq(track, b.len() as u32);
    track.extend_from_slice(b);
}

fn push_tempo_event(track: &mut Vec<u8>, delta: u32, bpm: f64) {
    let us_per_quarter = (60_000_000.0 / bpm.clamp(20.0, 300.0)).round() as u32;
    push_vlq(track, delta);
    track.push(0xFF);
    track.push(0x51);
    track.push(0x03);
    track.push(((us_per_quarter >> 16) & 0xFF) as u8);
    track.push(((us_per_quarter >> 8) & 0xFF) as u8);
    track.push((us_per_quarter & 0xFF) as u8);
}

fn drum_preset_to_gm_note(preset: &str, fallback_midi: i32) -> u8 {
    match preset {
        "punchy_kick" | "soft_kick" => 36,     // Acoustic Bass Drum
        "industrial_snare" => 38,              // Acoustic Snare
        "crisp_hat" => 42,                     // Closed Hi-Hat
        "open_hat" => 46,                      // Open Hi-Hat
        "clap" => 39,                          // Hand Clap
        "metallic_perc" => 56,                 // Cowbell / metallic perc
        "tom" => 45,                           // Low Tom
        _ => fallback_midi.clamp(0, 127) as u8,
    }
}

#[derive(Debug, Clone)]
struct MidiEvent {
    tick: u32,
    priority: u8, // 0 = note_off before 1 = note_on at identical tick
    bytes: Vec<u8>,
}

/// Export a Song to a Standard MIDI File (SMF Type 1, 480 PPQ).
pub fn export_song_midi(song: &Song, path: &Path) -> Result<usize, String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating directory {}: {}", parent.display(), e))?;
        }
    }

    let (ts_num, ts_den, steps_per_bar) = parse_time_signature(song.time_signature.as_deref())?;
    let tm = TempoMap::from_song(song)?;
    let total_steps = song.bars.max(1) * steps_per_bar;
    let swing = song.swing.clamp(0.0, 0.3) as f64;

    // Build Meta Track (Track 0): title, time signature, tempo map
    let mut meta_track = Vec::new();
    let title = song.title.as_deref().unwrap_or("AgentDAW Song");
    push_meta_text(&mut meta_track, 0, 0x03, title);

    // Time Signature meta event (FF 58 04 nn dd cc bb)
    let dd: u8 = match ts_den {
        2 => 1,
        4 => 2,
        8 => 3,
        16 => 4,
        _ => 2,
    };
    push_vlq(&mut meta_track, 0);
    meta_track.extend_from_slice(&[0xFF, 0x58, 0x04, ts_num, dd, 24, 8]);

    // Tempo events
    let mut last_tick: u32 = 0;
    push_tempo_event(&mut meta_track, 0, song.bpm as f64);

    if !song.tempo_changes.is_empty() {
        let mut prev_bpm = song.bpm as f64;
        // Sample tempo map every 2 sixteenth steps (eighth note) for smooth ritardando/accelerando
        let mut step = 2usize;
        while step < total_steps {
            let cur_bpm = tm.bpm_at_step(step as f64);
            if (cur_bpm - prev_bpm).abs() > 0.25 {
                let tick = (step as u32) * TICKS_PER_16TH;
                push_tempo_event(&mut meta_track, tick.saturating_sub(last_tick), cur_bpm);
                last_tick = tick;
                prev_bpm = cur_bpm;
            }
            step += 2;
        }
    }
    // End of track
    push_vlq(&mut meta_track, 0);
    meta_track.extend_from_slice(&[0xFF, 0x2F, 0x00]);

    // Build Instrument Tracks (Tracks 1..N)
    let mut tracks_data: Vec<Vec<u8>> = Vec::new();
    let mut next_melodic_ch: u8 = 0;
    let mut total_notes: usize = 0;

    for tr in &song.tracks {
        if tr.mute {
            continue;
        }
        let grid_events = compile_track_events(song, tr)?;
        if grid_events.is_empty() {
            continue;
        }

        let is_drums = tr.drum_kit || tr.channel == Some(10) || is_drum_preset(&tr.preset);
        let ch: u8 = if is_drums {
            9
        } else if let Some(c) = tr.channel {
            (c.clamp(1, 16) - 1) & 0x0F
        } else {
            let assigned = next_melodic_ch;
            next_melodic_ch = (next_melodic_ch + 1) % 16;
            if next_melodic_ch == 9 {
                next_melodic_ch = 10;
            }
            assigned
        };

        let mut tbuf = Vec::new();
        push_meta_text(&mut tbuf, 0, 0x03, &tr.name);

        // Bank select & Program change
        let program: u8 = if tr.preset == "soundfont" {
            if tr.bank > 0 {
                push_vlq(&mut tbuf, 0);
                tbuf.extend_from_slice(&[0xB0 | ch, 0x00, (tr.bank.clamp(0, 127)) as u8]);
            }
            tr.program.clamp(0, 127) as u8
        } else {
            preset_to_gm_program(&tr.preset)
        };
        if !is_drums {
            push_vlq(&mut tbuf, 0);
            tbuf.extend_from_slice(&[0xC0 | ch, program]);
        }

        // Initial CC7 Volume & CC10 Pan
        let vol_cc = ((tr.volume.eval_linear(0.0, 0.0, 1.5) / 1.2).clamp(0.0, 1.0) * 127.0).round() as u8;
        let pan_cc = ((tr.pan.eval_linear(0.0, -1.0, 1.0) * 0.5 + 0.5) * 127.0).round() as u8;
        push_vlq(&mut tbuf, 0);
        tbuf.extend_from_slice(&[0xB0 | ch, 0x07, vol_cc.min(127)]);
        push_vlq(&mut tbuf, 0);
        tbuf.extend_from_slice(&[0xB0 | ch, 0x0A, pan_cc.min(127)]);

        let mut evs: Vec<MidiEvent> = Vec::with_capacity(grid_events.len() * 2);
        for ev in &grid_events {
            if ev.start_step >= total_steps {
                continue;
            }
            let swing_ticks = if ev.start_step % 2 == 1 {
                (swing * TICKS_PER_16TH as f64).round() as u32
            } else {
                0
            };
            let start_tick = (ev.start_step as u32) * TICKS_PER_16TH + swing_ticks;
            let dur_ticks = ((ev.dur_steps.max(1) as u32) * TICKS_PER_16TH).saturating_sub(4).max(15);
            let end_tick = start_tick + dur_ticks;

            let vel = ((ev.velocity.clamp(0.05, 1.0) * 127.0).round() as u8).clamp(1, 127);

            // If arp == "chip" with chord offsets, expand chord notes cleanly into MIDI
            if !ev.chip_arp_semitones.is_empty() {
                for &off in &ev.chip_arp_semitones {
                    let note = (ev.midi + off).clamp(0, 127) as u8;
                    evs.push(MidiEvent {
                        tick: start_tick,
                        priority: 1,
                        bytes: vec![0x90 | ch, note, vel],
                    });
                    evs.push(MidiEvent {
                        tick: end_tick,
                        priority: 0,
                        bytes: vec![0x80 | ch, note, 0],
                    });
                    total_notes += 1;
                }
            } else {
                let note = if is_drum_preset(&tr.preset) {
                    drum_preset_to_gm_note(&tr.preset, ev.midi)
                } else {
                    ev.midi.clamp(0, 127) as u8
                };
                evs.push(MidiEvent {
                    tick: start_tick,
                    priority: 1,
                    bytes: vec![0x90 | ch, note, vel],
                });
                evs.push(MidiEvent {
                    tick: end_tick,
                    priority: 0,
                    bytes: vec![0x80 | ch, note, 0],
                });
                total_notes += 1;
            }
        }

        evs.sort_by_key(|e| (e.tick, e.priority));

        let mut prev_tick = 0u32;
        for e in evs {
            let delta = e.tick.saturating_sub(prev_tick);
            prev_tick = e.tick;
            push_vlq(&mut tbuf, delta);
            tbuf.extend_from_slice(&e.bytes);
        }

        // End of track
        push_vlq(&mut tbuf, 0);
        tbuf.extend_from_slice(&[0xFF, 0x2F, 0x00]);
        tracks_data.push(tbuf);
    }

    let file = File::create(path)
        .map_err(|e| format!("Failed creating MIDI file {}: {}", path.display(), e))?;
    let mut w = BufWriter::new(file);

    // MThd header
    let num_tracks = (1 + tracks_data.len()) as u16;
    w.write_all(b"MThd")
        .map_err(|e| format!("Failed writing MThd: {}", e))?;
    w.write_all(&6u32.to_be_bytes())
        .map_err(|e| format!("Failed writing MThd length: {}", e))?;
    w.write_all(&1u16.to_be_bytes()) // SMF Type 1
        .map_err(|e| format!("Failed writing SMF format: {}", e))?;
    w.write_all(&num_tracks.to_be_bytes())
        .map_err(|e| format!("Failed writing track count: {}", e))?;
    w.write_all(&PPQ.to_be_bytes())
        .map_err(|e| format!("Failed writing PPQ: {}", e))?;

    write_track_chunk(&mut w, &meta_track)?;
    for td in &tracks_data {
        write_track_chunk(&mut w, td)?;
    }

    w.flush()
        .map_err(|e| format!("Failed flushing MIDI file: {}", e))?;
    Ok(total_notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_type1_export_valid_header_and_tracks() {
        let json = r#"{
            "title": "Waltz Test",
            "bpm": 108,
            "bars": 2,
            "time_signature": "3/4",
            "tempo_changes": [{ "bar": 1.0, "bpm": 96, "curve": "linear", "duration_bars": 1.0 }],
            "tracks": [
                { "name": "harp", "preset": "karplus_strong", "chords": ["Am:12", "E7:12"], "arp": "up16" },
                { "name": "kick", "preset": "soft_kick", "steps": "x-----------" }
            ]
        }"#;
        let song: Song = serde_json::from_str(json).unwrap();
        let path = std::env::temp_dir().join("agentdaw_test_waltz.mid");
        let notes = export_song_midi(&song, &path).unwrap();
        assert!(notes >= 24);
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(&bytes[0..4], b"MThd");
        assert_eq!(u16::from_be_bytes([bytes[8], bytes[9]]), 1); // Type 1
        assert_eq!(u16::from_be_bytes([bytes[10], bytes[11]]), 3); // Meta + 2 tracks
        assert_eq!(u16::from_be_bytes([bytes[12], bytes[13]]), 480); // 480 PPQ
    }
}
