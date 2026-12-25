mod analyze;
mod dsp;
mod engine;
mod mcp;
mod presets;
mod schema;
mod wav;

use std::collections::BTreeMap;
use std::env;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Instant;

use serde_json::{json, Value};

use crate::analyze::analyze_frames;
use crate::engine::render_song_frames;
use crate::mcp::run_mcp_server;
use crate::presets::{presets_json, render_sfx_frames};
use crate::schema::{schema_json, validate_song, Song};
use crate::wav::{read_wav, write_wav_stereo_16, SAMPLE_RATE};

fn print_help() {
    println!(
        "AgentDAW v{} — Headless Studio DAW & MCP Server for AI Agents\n\n\
USAGE:\n\
  agentdaw render <song.json> [-o <out.wav>] [--stems <out_dir>] [--analyze]\n\
  agentdaw sfx <preset> [--seed <u64>] [--duration <f32>] -o <out.wav> [--analyze]\n\
  agentdaw analyze <file.wav>\n\
  agentdaw presets\n\
  agentdaw schema\n\
  agentdaw mcp\n\
  agentdaw --help | --version",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_help();
        return;
    }

    let res = match args[0].as_str() {
        "-h" | "--help" | "help" => {
            print_help();
            Ok(())
        }
        "-V" | "--version" | "version" => {
            println!("agentdaw {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "render" => cmd_render(&args[1..]),
        "sfx" => cmd_sfx(&args[1..]),
        "analyze" => cmd_analyze(&args[1..]),
        "presets" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&presets_json()).unwrap()
            );
            Ok(())
        }
        "schema" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&schema_json()).unwrap()
            );
            Ok(())
        }
        "mcp" => run_mcp_server(),
        other => Err(format!(
            "Unknown subcommand '{}'. Run `agentdaw --help` for usage.",
            other
        )),
    };

    if let Err(e) = res {
        eprintln!("Error: {}", e);
        process::exit(1);
    }
}

fn cmd_render(args: &[String]) -> Result<(), String> {
    let mut song_path: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut stems_dir: Option<String> = None;
    let mut do_analyze = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                i += 1;
                let v = args.get(i).ok_or("Missing value for -o/--output")?;
                out_path = Some(v.clone());
            }
            "--stems" => {
                i += 1;
                let v = args.get(i).ok_or("Missing value for --stems")?;
                stems_dir = Some(v.clone());
            }
            "--analyze" => {
                do_analyze = true;
            }
            flag if flag.starts_with('-') => {
                return Err(format!("Unknown flag '{}' for `render`", flag));
            }
            positional => {
                if song_path.is_none() {
                    song_path = Some(positional.to_string());
                } else {
                    return Err(format!("Unexpected positional argument '{}'", positional));
                }
            }
        }
        i += 1;
    }

    let song_path = song_path.ok_or("Missing <song.json>. Usage: agentdaw render <song.json> [-o <out.wav>] [--stems <dir>] [--analyze]")?;
    if out_path.is_none() && stems_dir.is_none() {
        return Err("Provide -o <out.wav> and/or --stems <out_dir>".to_string());
    }

    let raw_json = std::fs::read_to_string(&song_path)
        .map_err(|e| format!("Failed to read '{}': {}", song_path, e))?;
    let song: Song = serde_json::from_str(&raw_json)
        .map_err(|e| format!("Failed to parse '{}': {}", song_path, e))?;

    let report = validate_song(&song);
    if !report.valid {
        return Err(format!(
            "Song validation failed:\n  - {}",
            report.errors.join("\n  - ")
        ));
    }

    let t0 = Instant::now();
    let mut outputs: BTreeMap<String, Value> = BTreeMap::new();

    if let Some(ref op) = out_path {
        let frames = render_song_frames(&song, None)?;
        write_wav_stereo_16(Path::new(op), &frames, SAMPLE_RATE)?;
        let mut entry = json!({
            "path": op,
            "samples": frames.len(),
        });
        if do_analyze {
            entry["analysis"] =
                serde_json::to_value(analyze_frames(&frames, SAMPLE_RATE)).unwrap();
        }
        outputs.insert("master".to_string(), entry);
    }

    if let Some(ref dir) = stems_dir {
        let dir_path = PathBuf::from(dir);
        std::fs::create_dir_all(&dir_path)
            .map_err(|e| format!("Failed to create stems directory '{}': {}", dir, e))?;

        if !song.mixes.is_empty() {
            for (mix_name, track_names) in &song.mixes {
                let frames = render_song_frames(&song, Some(track_names))?;
                let p = dir_path.join(format!("{}.wav", mix_name));
                write_wav_stereo_16(&p, &frames, SAMPLE_RATE)?;
                let mut entry = json!({
                    "path": p.to_string_lossy(),
                    "samples": frames.len(),
                    "tracks": track_names,
                });
                if do_analyze {
                    entry["analysis"] =
                        serde_json::to_value(analyze_frames(&frames, SAMPLE_RATE)).unwrap();
                }
                outputs.insert(mix_name.clone(), entry);
            }
        } else {
            for t in &song.tracks {
                if t.mute {
                    continue;
                }
                let only = vec![t.name.clone()];
                let frames = render_song_frames(&song, Some(&only))?;
                let p = dir_path.join(format!("{}.wav", t.name));
                write_wav_stereo_16(&p, &frames, SAMPLE_RATE)?;
                let mut entry = json!({
                    "path": p.to_string_lossy(),
                    "samples": frames.len(),
                });
                if do_analyze {
                    entry["analysis"] =
                        serde_json::to_value(analyze_frames(&frames, SAMPLE_RATE)).unwrap();
                }
                outputs.insert(t.name.clone(), entry);
            }
        }
    }

    let elapsed_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
    let summary = json!({
        "status": "ok",
        "title": song.title.unwrap_or_else(|| "Untitled".into()),
        "bpm": song.bpm,
        "bars": song.bars,
        "loop_seamless": song.loop_seamless,
        "render_time_ms": elapsed_ms,
        "outputs": outputs,
    });
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
    Ok(())
}

fn cmd_sfx(args: &[String]) -> Result<(), String> {
    let mut preset: Option<String> = None;
    let mut seed: u64 = 1;
    let mut duration: Option<f32> = None;
    let mut out_path: Option<String> = None;
    let mut do_analyze = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => {
                i += 1;
                let v = args.get(i).ok_or("Missing value for --seed")?;
                seed = v.parse::<u64>().map_err(|_| format!("Invalid --seed '{}'", v))?;
            }
            "--duration" => {
                i += 1;
                let v = args.get(i).ok_or("Missing value for --duration")?;
                duration = Some(
                    v.parse::<f32>()
                        .map_err(|_| format!("Invalid --duration '{}'", v))?,
                );
            }
            "-o" | "--output" => {
                i += 1;
                let v = args.get(i).ok_or("Missing value for -o/--output")?;
                out_path = Some(v.clone());
            }
            "--analyze" => {
                do_analyze = true;
            }
            flag if flag.starts_with('-') => {
                return Err(format!("Unknown flag '{}' for `sfx`", flag));
            }
            positional => {
                if preset.is_none() {
                    preset = Some(positional.to_string());
                } else {
                    return Err(format!("Unexpected positional argument '{}'", positional));
                }
            }
        }
        i += 1;
    }

    let preset = preset.ok_or(
        "Missing <preset>. Usage: agentdaw sfx <preset> [--seed <u64>] [--duration <f32>] -o <out.wav>",
    )?;
    let out_path = out_path.ok_or("Missing -o <out.wav> for `sfx`")?;

    let t0 = Instant::now();
    let frames = render_sfx_frames(&preset, seed, duration, SAMPLE_RATE)?;
    write_wav_stereo_16(Path::new(&out_path), &frames, SAMPLE_RATE)?;
    let elapsed_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;

    let mut result = json!({
        "status": "ok",
        "preset": preset,
        "seed": seed,
        "path": out_path,
        "samples": frames.len(),
        "render_time_ms": elapsed_ms,
    });
    if do_analyze {
        result["analysis"] =
            serde_json::to_value(analyze_frames(&frames, SAMPLE_RATE)).unwrap();
    }
    println!("{}", serde_json::to_string_pretty(&result).unwrap());
    Ok(())
}

fn cmd_analyze(args: &[String]) -> Result<(), String> {
    let path = args
        .first()
        .ok_or("Missing <file.wav>. Usage: agentdaw analyze <file.wav>")?;
    let wav = read_wav(Path::new(path))?;
    let analysis = analyze_frames(&wav.frames, wav.sample_rate);
    println!("{}", serde_json::to_string_pretty(&analysis).unwrap());
    Ok(())
}

#[cfg(test)]
mod integration_tests {
    use super::*;

    #[test]
    fn render_seamless_loop_and_adaptive_mixes_sample_sync() {
        let json_str = r#"{
            "title": "Test Loop",
            "bpm": 124,
            "bars": 4,
            "key": "D minor",
            "swing": 0.08,
            "loop_seamless": true,
            "tracks": [
                { "name": "kick", "preset": "punchy_kick", "volume": 0.95, "steps": "x---x---x---x---" },
                { "name": "bass", "preset": "diesel_fm_bass", "volume": 0.85, "sidechain": 0.7, "notes": ["D2:4", "D2:2", "F2:2", "A2:4", "-:4"] },
                { "name": "arp", "preset": "cyber_arp", "volume": 0.65, "reverb_send": 0.35, "delay_send": 0.35, "chords": ["Dm:16", "Bb:16", "C:16", "A7:16"], "arp": "up16" }
            ],
            "mixes": {
                "build": ["bass", "arp"],
                "battle": ["kick", "bass", "arp"]
            }
        }"#;
        let song: Song = serde_json::from_str(json_str).unwrap();
        let report = validate_song(&song);
        assert!(report.valid, "Errors: {:?}", report.errors);

        let build = render_song_frames(&song, Some(&song.mixes["build"])).unwrap();
        let battle = render_song_frames(&song, Some(&song.mixes["battle"])).unwrap();

        assert_eq!(build.len(), battle.len(), "Adaptive mixes must be sample-identical");

        let a_build = analyze_frames(&build, SAMPLE_RATE);
        let a_battle = analyze_frames(&battle, SAMPLE_RATE);

        assert!(!a_build.clipping);
        assert!(!a_battle.clipping);
        assert!(a_build.peak_db <= -0.95);
        assert!(a_battle.peak_db <= -0.95);
        assert!(
            a_build.loop_seam_click_db < -40.0,
            "build seam click too high: {} dB",
            a_build.loop_seam_click_db
        );
        assert!(
            a_battle.loop_seam_click_db < -40.0,
            "battle seam click too high: {} dB",
            a_battle.loop_seam_click_db
        );
    }

    #[test]
    fn all_sfx_presets_render_without_clipping() {
        for info in crate::presets::SFX_PRESETS {
            let frames = render_sfx_frames(info.name, 42, None, SAMPLE_RATE).unwrap();
            assert!(!frames.is_empty());
            let a = analyze_frames(&frames, SAMPLE_RATE);
            assert!(!a.clipping, "SFX '{}' clipped!", info.name);
            assert!(a.rms_db > -50.0, "SFX '{}' is too quiet: {} dB", info.name, a.rms_db);
        }
    }
}
