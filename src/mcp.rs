use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{json, Value};

use crate::analyze::analyze_frames;
use crate::engine::{render_song_frames_with_options, RenderOptions};
use crate::midi::export_song_midi;
use crate::presets::{presets_json, render_sfx_frames};
use crate::schema::{schema_json, validate_song, Song};
use crate::wav::{read_wav, write_wav_stereo_16, SAMPLE_RATE};

pub fn run_mcp_server() -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line_res in stdin.lock().lines() {
        let line = match line_res {
            Ok(l) => l,
            Err(e) => return Err(format!("MCP stdin read error: {}", e)),
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {}", e) }
                });
                writeln!(out, "{}", err_resp).map_err(|e| e.to_string())?;
                out.flush().map_err(|e| e.to_string())?;
                continue;
            }
        };

        if let Some(resp) = handle_jsonrpc_request(&req) {
            writeln!(out, "{}", resp).map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

pub fn handle_jsonrpc_request(req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap_or(Value::Null);

    match method {
        "initialize" => {
            let client_ver = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2024-11-05");
            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": client_ver,
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": "agentdaw",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }))
        }
        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        })),
        "tools/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "tools": tool_definitions()
            }
        })),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            let (is_error, payload) = match dispatch_tool(name, &args) {
                Ok(val) => (false, serde_json::to_string_pretty(&val).unwrap_or_default()),
                Err(msg) => (true, json!({ "error": msg }).to_string()),
            };

            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [
                        { "type": "text", "text": payload }
                    ],
                    "isError": is_error
                }
            }))
        }
        _ => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": -32601,
                "message": format!("Method not found: {}", method)
            }
        })),
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "get_schema",
            "description": "Return the complete AgentDAW v1.0.0 song.json schema and multi-genre authoring guide (SoundFont2 .sf2, physical modeling karplus_strong & modal_bell, 8-bit chiptune, time_signature, tempo_changes, humanize, vibrato/pitch_bend/legato, automation curves, guitar overdrive/cabinet, 3-band EQ, mixes, and MIDI export).",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "list_presets",
            "description": "List all built-in studio instruments (electronic drums/basses/synths, karplus_strong plucked strings, modal_bell mallets/bells, authentic 8-bit chiptune, and soundfont .sf2 sampler) plus 9 procedural SFX presets.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "validate_song",
            "description": "Validate a declarative song JSON (inline object/string via song_json or file path via song_path), checking time_signature, tempo_changes, presets, soundfont fallbacks, notes/chords, and mixes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "song_json": { "description": "Song JSON object or JSON string" },
                    "song_path": { "type": "string", "description": "Path to a song.json file on disk" }
                }
            }
        },
        {
            "name": "render_song",
            "description": "Render any genre song JSON to 16-bit 44100 Hz stereo WAV(s) with true-peak brickwall limiting (0 clipping, 0 NaN). Supports SoundFont2 (--sf2), sample-synced stems/adaptive mixes (stems_dir / export_stems), optional Standard MIDI File export (export_midi), and mix telemetry analysis.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "song_json": { "description": "Song JSON object or JSON string" },
                    "song_path": { "type": "string", "description": "Path to a song.json file on disk" },
                    "output_path": { "type": "string", "description": "Output WAV path for the full mix" },
                    "stems_dir": { "type": "string", "description": "Directory to render sample-synced adaptive mixes (or per-track stems if mixes is empty)" },
                    "export_stems": { "type": "boolean", "description": "When true, export separate per-track WAV stems into stems_dir (or <output_dir>/stems)" },
                    "export_midi": { "type": "string", "description": "Optional output path to also export Standard MIDI File (.mid Type 1)" },
                    "sf2_path": { "type": "string", "description": "Optional fallback SoundFont (.sf2) file path for soundfont tracks" },
                    "analyze": { "type": "boolean", "description": "Include mix analysis JSON in result (default true)" }
                }
            }
        },
        {
            "name": "export_midi",
            "description": "Export a declarative song JSON directly to a Standard MIDI File (.mid Type 1, 480 PPQ) preserving time_signature, tempo_changes (ritardando/accelerando), tracks, GM programs, percussion channel 10, swing, and notes/chords.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "song_json": { "description": "Song JSON object or JSON string" },
                    "song_path": { "type": "string", "description": "Path to a song.json file on disk" },
                    "output_path": { "type": "string", "description": "Destination .mid file path" }
                },
                "required": ["output_path"]
            }
        },
        {
            "name": "render_sfx",
            "description": "Synthesize a procedural sound effect preset to a 16-bit 44100 Hz stereo WAV file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "preset": { "type": "string", "description": "SFX preset name (explosion, laser, tesla_zap, mortar_launch, metal_impact, ui_click, coin_pickup, level_up, alarm_siren)" },
                    "output_path": { "type": "string", "description": "Destination WAV file path" },
                    "seed": { "type": "integer", "description": "Deterministic random seed (default 1)" },
                    "duration": { "type": "number", "description": "Optional duration override in seconds" },
                    "analyze": { "type": "boolean", "description": "Include audio analysis in response (default true)" }
                },
                "required": ["preset", "output_path"]
            }
        },
        {
            "name": "analyze_wav",
            "description": "Analyze an existing WAV file and return peak_db, true_peak_db, rms_db, approx_lufs, clipping, has_nan, loop_seam_click_db, low_mid_high_ratio, and stereo_width.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Path to WAV file to analyze" }
                },
                "required": ["path"]
            }
        }
    ])
}

fn load_song_from_args(args: &Value) -> Result<Song, String> {
    if let Some(sj) = args.get("song_json") {
        if let Some(s) = sj.as_str() {
            return serde_json::from_str::<Song>(s)
                .map_err(|e| format!("Invalid song_json string: {}", e));
        }
        return serde_json::from_value::<Song>(sj.clone())
            .map_err(|e| format!("Invalid song_json object: {}", e));
    }
    if let Some(path) = args.get("song_path").and_then(|v| v.as_str()) {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read song_path '{}': {}", path, e))?;
        return serde_json::from_str::<Song>(&content)
            .map_err(|e| format!("Invalid JSON in '{}': {}", path, e));
    }
    Err("Provide either 'song_json' or 'song_path'".to_string())
}

fn dispatch_tool(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "get_schema" => Ok(schema_json()),
        "list_presets" => Ok(presets_json()),
        "validate_song" => {
            let song = load_song_from_args(args)?;
            let report = validate_song(&song);
            serde_json::to_value(report).map_err(|e| e.to_string())
        }
        "export_midi" => {
            let song = load_song_from_args(args)?;
            let report = validate_song(&song);
            if !report.valid {
                return Err(format!(
                    "Song validation failed: {}",
                    report.errors.join("; ")
                ));
            }
            let output_path = args
                .get("output_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required argument 'output_path'".to_string())?;
            let notes = export_song_midi(&song, Path::new(output_path))?;
            Ok(json!({
                "status": "ok",
                "path": output_path,
                "notes_exported": notes,
                "summary": report.summary
            }))
        }
        "render_song" => {
            let song = load_song_from_args(args)?;
            let report = validate_song(&song);
            if !report.valid {
                return Err(format!(
                    "Song validation failed: {}",
                    report.errors.join("; ")
                ));
            }

            let out_path = args.get("output_path").and_then(|v| v.as_str());
            let export_stems = args
                .get("export_stems")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let stems_dir_opt: Option<PathBuf> = args
                .get("stems_dir")
                .and_then(|v| v.as_str())
                .map(PathBuf::from)
                .or_else(|| {
                    if export_stems {
                        out_path.map(|op| {
                            Path::new(op)
                                .parent()
                                .unwrap_or_else(|| Path::new("."))
                                .join("stems")
                        })
                    } else {
                        None
                    }
                });
            let midi_path = args.get("export_midi").and_then(|v| v.as_str());
            let sf2_override = args
                .get("sf2_path")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let do_analyze = args.get("analyze").and_then(|v| v.as_bool()).unwrap_or(true);

            if out_path.is_none() && stems_dir_opt.is_none() && midi_path.is_none() {
                return Err(
                    "Provide at least 'output_path', 'stems_dir'/'export_stems', or 'export_midi'"
                        .to_string(),
                );
            }

            let opts = RenderOptions { sf2_override };
            let t0 = Instant::now();
            let mut outputs: BTreeMap<String, Value> = BTreeMap::new();
            let mut all_warnings: Vec<String> = Vec::new();

            if let Some(op) = out_path {
                let (frames, warns) = render_song_frames_with_options(&song, None, &opts)?;
                all_warnings.extend(warns);
                write_wav_stereo_16(Path::new(op), &frames, SAMPLE_RATE)?;
                let mut entry = json!({ "path": op, "samples": frames.len() });
                if do_analyze {
                    entry["analysis"] = serde_json::to_value(analyze_frames(&frames, SAMPLE_RATE))
                        .map_err(|e| e.to_string())?;
                }
                outputs.insert("master".to_string(), entry);
            }

            if let Some(dir_path) = stems_dir_opt {
                std::fs::create_dir_all(&dir_path).map_err(|e| {
                    format!(
                        "Failed to create stems_dir '{}': {}",
                        dir_path.display(),
                        e
                    )
                })?;

                if !song.mixes.is_empty() && !export_stems {
                    for (mix_name, tracks) in &song.mixes {
                        let (frames, warns) =
                            render_song_frames_with_options(&song, Some(tracks), &opts)?;
                        all_warnings.extend(warns);
                        let p = dir_path.join(format!("{}.wav", mix_name));
                        write_wav_stereo_16(&p, &frames, SAMPLE_RATE)?;
                        let mut entry = json!({
                            "path": p.to_string_lossy(),
                            "samples": frames.len(),
                            "tracks": tracks
                        });
                        if do_analyze {
                            entry["analysis"] =
                                serde_json::to_value(analyze_frames(&frames, SAMPLE_RATE))
                                    .map_err(|e| e.to_string())?;
                        }
                        outputs.insert(mix_name.clone(), entry);
                    }
                } else {
                    for t in &song.tracks {
                        if t.mute {
                            continue;
                        }
                        let only = vec![t.name.clone()];
                        let (frames, warns) =
                            render_song_frames_with_options(&song, Some(&only), &opts)?;
                        all_warnings.extend(warns);
                        let p = dir_path.join(format!("{}.wav", t.name));
                        write_wav_stereo_16(&p, &frames, SAMPLE_RATE)?;
                        let mut entry = json!({
                            "path": p.to_string_lossy(),
                            "samples": frames.len()
                        });
                        if do_analyze {
                            entry["analysis"] =
                                serde_json::to_value(analyze_frames(&frames, SAMPLE_RATE))
                                    .map_err(|e| e.to_string())?;
                        }
                        outputs.insert(t.name.clone(), entry);
                    }
                }
            }

            if let Some(mp) = midi_path {
                let notes = export_song_midi(&song, Path::new(mp))?;
                outputs.insert(
                    "midi".to_string(),
                    json!({ "path": mp, "notes_exported": notes }),
                );
            }

            all_warnings.sort();
            all_warnings.dedup();

            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let mut resp = json!({
                "status": "ok",
                "render_time_ms": (elapsed_ms * 100.0).round() / 100.0,
                "outputs": outputs
            });
            if !all_warnings.is_empty() {
                resp["warnings"] = json!(all_warnings);
            }
            Ok(resp)
        }
        "render_sfx" => {
            let preset = args
                .get("preset")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required argument 'preset'".to_string())?;
            let output_path = args
                .get("output_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required argument 'output_path'".to_string())?;
            let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(1);
            let duration = args
                .get("duration")
                .and_then(|v| v.as_f64())
                .map(|d| d as f32);
            let do_analyze = args.get("analyze").and_then(|v| v.as_bool()).unwrap_or(true);

            let t0 = Instant::now();
            let frames = render_sfx_frames(preset, seed, duration, SAMPLE_RATE)?;
            write_wav_stereo_16(Path::new(output_path), &frames, SAMPLE_RATE)?;
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

            let mut resp = json!({
                "status": "ok",
                "preset": preset,
                "seed": seed,
                "path": output_path,
                "render_time_ms": (elapsed_ms * 100.0).round() / 100.0
            });
            if do_analyze {
                resp["analysis"] = serde_json::to_value(analyze_frames(&frames, SAMPLE_RATE))
                    .map_err(|e| e.to_string())?;
            }
            Ok(resp)
        }
        "analyze_wav" => {
            let path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required argument 'path'".to_string())?;
            let wav = read_wav(Path::new(path))?;
            let analysis = analyze_frames(&wav.frames, wav.sample_rate);
            serde_json::to_value(analysis).map_err(|e| e.to_string())
        }
        other => Err(format!("Unknown tool '{}'", other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_initialize_list_and_presets() {
        let init = handle_jsonrpc_request(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2024-11-05" }
        }))
        .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "agentdaw");
        assert_eq!(init["result"]["serverInfo"]["version"], "1.0.0");

        let list = handle_jsonrpc_request(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list"
        }))
        .unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 7);

        let call = handle_jsonrpc_request(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "list_presets", "arguments": {} }
        }))
        .unwrap();
        assert_eq!(call["result"]["isError"], false);
        let text = call["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("diesel_fm_bass"));
        assert!(text.contains("karplus_strong"));
        assert!(text.contains("modal_bell"));
        assert!(text.contains("chiptune"));
        assert!(text.contains("soundfont"));
        assert!(text.contains("tesla_zap"));
    }
}
