# 🎛️ AgentDAW

![Rust](https://img.shields.io/badge/Rust-2021-orange?style=for-the-badge&logo=rust&logoColor=white)
![Binary Size](https://img.shields.io/badge/Binary-~414%20KB-8b5cf6?style=for-the-badge)
![Zero GUI](https://img.shields.io/badge/Interface-Zero%20GUI%20%2F%20Headless-1f2937?style=for-the-badge)
![MCP Server](https://img.shields.io/badge/MCP%20Server-Built--in%20stdio-009688?style=for-the-badge)
![Seamless Loops](https://img.shields.io/badge/Game%20Loops-Seamless%20(%3C-40dB)-34d399?style=for-the-badge)
![License](https://img.shields.io/badge/License-MIT-3b82f6?style=for-the-badge)

**AgentDAW** (`agentdaw`) is an ultra-lightweight, zero-GUI headless Digital Audio Workstation (DAW) and procedural SFX synthesizer written in Rust, designed from the ground up for **AI coding & game-dev agents**.

---

## 🤔 Why AgentDAW?

Traditional creative suites (FL Studio, Ableton Live, Reaper, Blender) are built around mouse-driven GUIs, gigabytes of VST plugins, and binary project files — creating massive friction when an AI agent needs to compose looping game music or generate sound effects.

**AgentDAW removes all GUI friction:**
- **Declarative JSON Composition** — AI agents author multi-track arrangements with 16-step rhythm grids, duration-tagged notes, and chord progressions with built-in arpeggiators.
- **Studio-Grade Pure-Rust DSP** — Anti-aliased PolyBLEP oscillators, 7-voice stereo Supersaw, 2-op FM synthesis, TPT State Variable Filters, click-free exponential ADSR envelopes, kick-triggered sidechain ducking, `tanh` saturation, BPM-synced stereo ping-pong delay, Freeverb stereo reverb, glue bus compressor, and a `-1.0 dBFS` lookahead brickwall limiter (zero clipping).
- **Seamless Game Loops & Adaptive Stems** — Two-pass reverb/delay tail wrapping (`loop_seamless: true`) keeps loop seam clicks below `-40 dB`, and named `mixes` export sample-identical adaptive layers (e.g., `build.wav` and `battle.wav`) ready for Unity, Godot, or Unreal crossfading.
- **Closed-Loop Mix Telemetry** — Agents can self-verify every render (`peak_db`, `rms_db`, `approx_lufs`, `clipping`, `loop_seam_click_db`, `low_mid_high_ratio`, `stereo_width`) via CLI or MCP without needing ears.
- **Tiny Standalone Binary** — Compiles to a **~414 KB** single executable (`423,936 bytes` on Windows x64) with only `serde` + `serde_json` and zero external runtime dependencies.

---

## ⚡ Quick Start

Download the prebuilt `agentdaw.exe` from **[GitHub Releases](../../releases)** (or [build from source](#-building-from-source)), then run:

```bash
# 1. Inspect the compact JSON schema & syntax reference
agentdaw schema

# 2. List all 28 built-in presets (19 instruments + 9 procedural SFX)
agentdaw presets

# 3. Render a song JSON to a master WAV + mix telemetry
agentdaw render examples/pocket_factory_dieselpunk.json -o out.wav --analyze

# 4. Render sample-synchronized adaptive mixes (e.g. build.wav & battle.wav)
agentdaw render examples/pocket_factory_dieselpunk.json --stems examples/out --analyze

# 5. Synthesize procedural SFX with deterministic seeds
agentdaw sfx explosion --seed 42 -o explosion.wav --analyze
agentdaw sfx tesla_zap --seed 7 --duration 1.1 -o tesla_zap.wav --analyze

# 6. Analyze any 16-bit WAV file
agentdaw analyze examples/out/battle.wav
```

---

## 🔌 MCP Server Integration

AgentDAW ships with a built-in **Model Context Protocol (MCP)** server over `stdin`/`stdout` (JSON-RPC 2.0). Add it to Claude Desktop, Cursor, Antigravity, or any MCP-compatible host:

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

**Exposed MCP tools:**
- `get_schema` — compact JSON song specification & syntax guide
- `list_presets` — all 19 instrument presets and 9 procedural SFX presets
- `validate_song` — check a song JSON before rendering
- `render_song` — render master WAV and/or sample-synced adaptive stems
- `render_sfx` — synthesize deterministic procedural SFX
- `analyze_wav` — return full mix loudness, clipping, loop-seam, stereo width, and frequency balance telemetry

> For an agent-optimized 1-page reference, see [AGENT_GUIDE.md](AGENT_GUIDE.md).

---

## 🎼 Example `song.json` & Mix Analysis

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
    {
      "name": "bass",
      "preset": "diesel_fm_bass",
      "volume": 0.9,
      "sidechain": 0.8,
      "drive": 0.3,
      "cutoff_hz": [800, 2200],
      "notes": ["D2:4", "D2:2", "F2:2", "A2:4", "-:4"]
    },
    {
      "name": "arp",
      "preset": "cyber_arp",
      "volume": 0.65,
      "pan": -0.3,
      "octave": 1,
      "reverb_send": 0.35,
      "delay_send": 0.4,
      "chords": ["Dm:16", "Bb:16", "C:16", "A7:16"],
      "arp": "updown16"
    }
  ],
  "mixes": {
    "build": ["bass", "arp"],
    "battle": ["kick", "bass", "arp"]
  }
}
```

See the full 13-track dieselpunk demo in [`examples/pocket_factory_dieselpunk.json`](examples/pocket_factory_dieselpunk.json).

### Sample `agentdaw analyze` Output

```bash
$ agentdaw analyze examples/out/battle.wav
```

```json
{
  "duration_sec": 15.4839,
  "sample_rate": 44100,
  "samples": 682839,
  "peak_db": -1.0,
  "rms_db": -9.97,
  "approx_lufs": -8.8,
  "clipping": false,
  "loop_seam_click_db": -49.48,
  "low_mid_high_ratio": {
    "low": 0.766,
    "mid": 0.194,
    "high": 0.04
  },
  "stereo_width": 0.258
}
```

---

## 🎹 Built-in Presets (28 Total)

| Category | Presets |
| --- | --- |
| **Drums (8)** | `punchy_kick`, `soft_kick`, `industrial_snare`, `crisp_hat`, `open_hat`, `clap`, `metallic_perc`, `tom` |
| **Basses (4)** | `sub_808`, `acid_bass`, `reese_bass`, `diesel_fm_bass` |
| **Synths (7)** | `supersaw_lead`, `cyber_arp`, `warm_pad`, `diesel_brass`, `plucked_bell`, `dark_strings`, `chiptune_pulse` |
| **SFX (9)** | `explosion`, `laser`, `tesla_zap`, `mortar_launch`, `metal_impact`, `ui_click`, `coin_pickup`, `level_up`, `alarm_siren` |

---

## 🛠️ Building from Source

Requires the [Rust toolchain](https://rustup.rs/) (edition 2021).

```bash
# Build size-optimized standalone release binary (~414 KB)
cargo build --release

# Run integration tests (seamless loop click check + zero-clipping SFX check)
cargo test
```

Release binary output:
- Windows: `target/release/agentdaw.exe`
- Linux / macOS: `target/release/agentdaw`

---

## 📄 License

Licensed under the [MIT License](LICENSE).
