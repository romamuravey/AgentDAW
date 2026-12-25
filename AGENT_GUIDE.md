# AgentDAW — 1-Page AI Agent Cheatsheet

Use `agentdaw.exe` via **MCP** (`agentdaw mcp`) or **CLI** to compose studio-quality looping game music and procedural SFX without any GUI.

---

## 1. Connect as MCP Server (Recommended)

```json
{
  "mcpServers": {
    "agentdaw": {
      "command": "/path/to/agentdaw.exe",
      "args": ["mcp"]
    }
  }
}
```

**Workflow:** `get_schema` -> `list_presets` -> write JSON -> `validate_song` -> `render_song` (with `analyze: true`) -> inspect `approx_lufs`, `clipping`, `loop_seam_click_db`, `low_mid_high_ratio` -> iterate if needed.

---

## 2. CLI Quick Reference

```bash
agentdaw schema                                            # Print JSON schema
agentdaw presets                                           # List all 28 presets
agentdaw render song.json -o out.wav --analyze             # Single master WAV
agentdaw render song.json --stems out_dir --analyze        # Adaptive mixes (build.wav, battle.wav)
agentdaw sfx tesla_zap --seed 7 -o zap.wav --analyze       # Procedural SFX
agentdaw analyze out.wav                                   # Mix telemetry JSON
```

---

## 3. Declarative `song.json` Format

```json
{
  "title": "Factory Pulse",
  "bpm": 124,
  "bars": 4,
  "key": "D minor",
  "swing": 0.06,
  "loop_seamless": true,
  "tracks": [
    { "name": "kick", "preset": "punchy_kick", "volume": 1.0, "steps": "x---x---x---x---" },
    { "name": "bass", "preset": "diesel_fm_bass", "volume": 0.9, "sidechain": 0.8, "drive": 0.3,
      "cutoff_hz": [800, 2200], "notes": ["D2:4", "D2:2", "F2:2", "A2:4", "-:4"] },
    { "name": "arp", "preset": "cyber_arp", "volume": 0.65, "pan": -0.3, "octave": 1,
      "reverb_send": 0.35, "delay_send": 0.4, "chords": ["Dm:16", "Bb:16", "C:16", "A7:16"], "arp": "updown16" }
  ],
  "mixes": {
    "build": ["bass", "arp"],
    "battle": ["kick", "bass", "arp"]
  }
}
```

### Three Ways to Write Parts (auto-loop to `bars * 16` steps)
1. **Rhythm Grid (`steps`)**: `x` = 1.0, `o` = 0.7, `.` = 0.4, `-` = rest (`|` and spaces ignored).
2. **Notes (`notes`)**: `"NOTE:DUR_16THS[:VEL]"` — e.g. `["D2:4", "F2:2", "Bb2:2:0.75", "-:8"]`.
3. **Chords + Arp (`chords`, `arp`)**: `"CHORD:DUR_16THS"` (`maj`, `m`, `7`, `m7`, `maj7`, `5`, `sus2`, `sus4`, `dim`, `aug`, `add9`, `9`, `m9`) + `"arp": "none" | "up16" | "down16" | "updown16" | "pulse8" | "pulse16"`.

### Key Mixing Tips for AI Agents
- **Sidechain pump**: Any active `punchy_kick` or `soft_kick` drives the sidechain bus. Set `"sidechain": 0.6..0.85` on bass/pads/leads for punchy groove.
- **Filter movement**: Use `"cutoff_hz": [600, 2800, 1200]` to sweep brightness smoothly across the loop.
- **Seamless loops**: Always keep `"loop_seamless": true` for game BGM (wraps reverb/delay from end into bar 1; target `loop_seam_click_db < -40 dB`).
- **Adaptive music**: Define `"mixes": { "build": [...], "battle": [...] }` and render with `--stems <dir>` — all output `.wav` files are guaranteed identical in exact sample count for crossfading in Unity/Godot/Unreal.
- **Target mix metrics**: `clipping: false`, `peak_db ≈ -1.0`, `approx_lufs` around `-14` to `-9` LUFS, `stereo_width` around `0.20`–`0.45`, balanced `low_mid_high_ratio`.
