# AgentDAW v1.0.0 — 1-Page AI Agent Cheatsheet

Use `agentdaw.exe` via **MCP** (`agentdaw mcp`) or **CLI** to compose **any genre** (orchestral, acoustic, rock/metal, jazz, 8-bit chiptune, ambient, electronic) and procedural SFX.

---

## 1. Connect as MCP Server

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

**Tools (7):** `get_schema`, `list_presets`, `validate_song`, `render_song` (`output_path`, `stems_dir`, `export_stems`, `export_midi`, `sf2_path`, `analyze`), `export_midi`, `render_sfx`, `analyze_wav`.

---

## 2. Genre Recipes (Zero External Files Needed)

| Genre | Time Sig / Feel | Recommended Presets & FX |
|---|---|---|
| **RPG / Acoustic Waltz** | `"time_signature": "3/4"`, `tempo_changes` ritardando | `karplus_strong` (harp `pluck_pos: 0.42`, nylon bass), `modal_bell` (`bell`), `dark_strings` + hall reverb (`room_size: 0.84`) |
| **8-Bit Chiptune** | `"4/4"`, 150–175 BPM | `chiptune` (`pulse` duty `0.25`/`0.125`, `arp: "chip"`, `triangle` bass, `noise` drums) |
| **Lo-Fi / Jazz** | `"4/4"`, `swing: 0.22`, `humanize: { timing_ms: 14, velocity_jitter: 0.14 }` | `warm_pad` (`Dm9`, `G9`, `Cmaj9`, `A7`), `karplus_strong` upright bass, `modal_bell` (`vibraphone`), `soft_kick` |
| **Heavy Rock / Metal** | `"4/4"`, `humanize: { timing_ms: 7 }` | Double-tracked `karplus_strong` power chords (`D5`, `G5`) panned `±0.72` with `overdrive: 0.65`, `distortion: 0.85`, `cabinet_hz: 3600`, `eq` mid-scoop |
| **Orchestra / Acoustic (SF2)** | Any (`3/4`, `5/4`, `7/8`) | `"preset": "soundfont"`, `"program": 40` (Violin), `42` (Cello), `60` (Horn), `46` (Harp), `"drum_kit": true` + `"fallback_synth"` |

---

## 3. Expressive `song.json` Features

- **Time signatures:** `"time_signature": "3/4" | "4/4" | "5/4" | "6/8" | "7/8" | "12/8"` (1 bar = `N * 16 / D` sixteenth steps).
- **Tempo map:** `"tempo_changes": [{ "bar": 6.0, "bpm": 92, "curve": "ritardando", "duration_bars": 2.0 }]`.
- **Humanize:** `"humanize": { "timing_ms": 10.0, "velocity_jitter": 0.12, "seed": 42 }` (song-wide or per-track).
- **Vibrato, Glide & Pitch Bend:** `"vibrato": { "rate_hz": 5.5, "depth_cents": 22 }`, `"legato": true`, `"glide_ms": 40`, `"pitch_bend": [0, 2, 0]`, or per-note `"D5:6:0.95:bend+2"`.
- **Automation curves** (`volume`, `pan`, `cutoff_hz`): single number `0.8`, control points `[0.4, 0.9, 0.6]`, or `{ "from": 0.3, "to": 1.0, "curve": "crescendo" | "diminuendo" | "fade_in" | "fade_out" | "smooth" }`.
- **Patterns:** `steps` (`x`/`o`/`.`/`-`), `notes` (`"NOTE:DUR[:VEL][:bend±N]"`), `chords` (`Dm9`, `Cmaj9`, `G9`, `D5`, `A7`, `m7b5`, `sus4`) + `arp` (`none`, `up16`, `down16`, `updown16`, `pulse8`, `pulse16`, `chip`).
- **Stems & MIDI:** `--stems <dir>` renders sample-synced `mixes` (or per-track stems when `mixes` is empty); `--export-midi <out.mid>` exports SMF Type 1 MIDI.
- **Safety guarantee:** True-peak brickwall limiter at `-1.0 dBTP` + NaN sanitizer (`clipping: false`, `has_nan: false`).
