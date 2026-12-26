# 🎛️ AgentDAW

![Rust](https://img.shields.io/badge/Rust-2021-orange?style=for-the-badge&logo=rust&logoColor=white)
![Release](https://img.shields.io/badge/Release-v1.0.0-34d399?style=for-the-badge)
![Binary Size](https://img.shields.io/badge/Binary-~574.5%20KB-8b5cf6?style=for-the-badge)
![MCP Server](https://img.shields.io/badge/MCP%20Server-7%20Tools%20(stdio)-009688?style=for-the-badge)
![License](https://img.shields.io/badge/License-MIT-3b82f6?style=for-the-badge)

**AgentDAW** (`agentdaw`) is an ultra-lightweight (~574.5 KB), zero-GUI, universal headless **Digital Audio Workstation (DAW)**, SoundFont2 player, physical-modeling & 8-bit synthesizer, MIDI exporter, and **MCP server** written in pure Rust for **AI agents**.

Compose **any genre** — orchestral scores, acoustic waltzes, heavy rock/metal, lo-fi jazz, NES/GameBoy chiptune, adaptive game soundtracks, and procedural SFX — directly from declarative JSON with closed-loop mix telemetry.

---

## ✨ v1.0.0 Capabilities

| Feature | Details |
| --- | --- |
| **SoundFont2 (`.sf2`) Sampler** | Pure-Rust playback via `rustysynth` (`sf2`, `--sf2`, `AGENTDAW_SF2_PATH`, `bank`, `program`, `channel` / `drum_kit`, optional `fallback_synth`). Zero C dependencies. |
| **Physical Modeling (`karplus_strong`)** | Plucked strings (acoustic/electric guitar, harp, upright bass) with `damping`, `brightness`, and `pluck_pos`. |
| **Modal Percussion (`modal_bell`)** | 6-mode modal resonator (`bell`, `marimba`, `xylophone`, `vibraphone`, `metal`). |
| **Authentic 8-Bit (`chiptune`)** | NES/GameBoy `pulse` (`12.5%`/`25%`/`50%` duty), 4-bit stepped `triangle`, 15-bit LFSR `noise`, and 60 Hz chord arpeggio (`arp: "chip"`). |
| **Studio Electronic + SFX** | 19 built-in electronic synths & drums + 9 deterministic procedural SFX (`32` total instruments/SFX, 100% backwards-compatible with v0.1.0). |
| **Expressive Musicality** | Arbitrary time signatures (`3/4`, `4/4`, `5/4`, `6/8`, `7/8`, `12/8`), tempo maps (`step`, `linear`, `ritardando`, `accelerando`), deterministic `humanize` (`timing_ms`, `velocity_jitter`, `seed`), `vibrato`, `legato` / `glide_ms`, per-note `pitch_bend`, and automation curves (`crescendo`, `diminuendo`, `fade_in`, `fade_out`, `smooth`). |
| **Studio Mix & Master Bus** | Algorithmic stereo reverb (Freeverb / FDN-style hall & room), BPM-synced stereo ping-pong delay, guitar amp `overdrive`/`distortion` + 24 dB/oct `cabinet_hz` lowpass, 3-band stereo EQ, kick-triggered sidechain ducking, glue compressor, and `-1.0 dBTP` true-peak lookahead brickwall limiter (zero clipping, zero NaN). |
| **Seamless Loops, Stems & MIDI** | Two-pass tail wrapping (`loop_seamless: true`, seam click `< -40 dB`), sample-identical adaptive `mixes` & per-track `--stems`, plus Standard MIDI File Type 1 (`.mid`) export. |
| **Closed-Loop Mix Analyzer** | JSON telemetry (`peak_db`, `true_peak_db`, `rms_db`, `approx_lufs`, `clipping`, `has_nan`, `loop_seam_click_db`, `low_mid_high_ratio`, `stereo_width`). |

---

## ⚡ Quick MCP Setup (10 seconds)

Download `agentdaw.exe` from **[GitHub Releases v1.0.0](https://github.com/romamuravey/AgentDAW/releases/tag/v1.0.0)** (or build with `cargo build --release`) and drop this block into **Claude Desktop**, **Cursor**, **Windsurf**, or **Antigravity**:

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

**Exposed MCP tools (7):** `get_schema`, `list_presets`, `validate_song`, `render_song`, `export_midi`, `render_sfx`, `analyze_wav`.

> See **[AGENT_GUIDE.md](AGENT_GUIDE.md)** for the 1-page AI agent cheatsheet & genre recipes.

---

## 🎼 v1.0 Showcase Examples

All showcase JSONs live in [`examples/v1_showcase/`](examples/v1_showcase/) and render cleanly out of the box:

| Example | Style & Demonstrated Features |
| --- | --- |
| [`rpg_waltz.json`](examples/v1_showcase/rpg_waltz.json) | `3/4` acoustic RPG waltz with `karplus_strong` harp/bass, `modal_bell`, `dark_strings`, hall reverb, and `ritardando` tempo map |
| [`chiptune_boss.json`](examples/v1_showcase/chiptune_boss.json) | High-energy 8-bit boss theme with `pulse` duty cycles, 60 Hz `arp: "chip"`, 4-bit `triangle` bass, and LFSR `noise` drums |
| [`lofi_jazz.json`](examples/v1_showcase/lofi_jazz.json) | Swung lo-fi jazz with `humanize`, `Dm9`/`G9`/`Cmaj9` chords, `karplus_strong` upright bass, and `vibraphone` |
| [`heavy_rock.json`](examples/v1_showcase/heavy_rock.json) | Double-tracked `karplus_strong` power-chord guitars panned `±0.72` through `overdrive` + `distortion` + `cabinet_hz` amp sim |
| [`orchestral_sf2_template.json`](examples/v1_showcase/orchestral_sf2_template.json) | General MIDI SoundFont2 (`.sf2`) orchestral template with automatic `fallback_synth` when no `.sf2` is passed |

Additional adaptive game-audio demos: [`examples/pocket_factory_dieselpunk.json`](examples/pocket_factory_dieselpunk.json) and the full 5-track suite in [`examples/pocket_factory_ost/`](examples/pocket_factory_ost/).

---

## 🖥️ CLI Quick Start

```bash
# Render a song to 16-bit 44.1 kHz stereo WAV + mix telemetry
agentdaw render examples/v1_showcase/rpg_waltz.json -o out/rpg_waltz.wav --analyze

# Render master + per-track stems + Standard MIDI File (.mid Type 1)
agentdaw render examples/v1_showcase/heavy_rock.json -o out/heavy_rock.wav --stems out/stems --export-midi out/heavy_rock.mid --analyze

# Render with any General MIDI SoundFont (.sf2)
agentdaw render examples/v1_showcase/orchestral_sf2_template.json --sf2 path/to/GeneralUser.sf2 -o out/orch.wav --analyze

# Render sample-synced adaptive game mixes (build.wav & battle.wav)
agentdaw render examples/pocket_factory_dieselpunk.json --stems out/mixes --analyze

# Export MIDI directly & generate procedural SFX
agentdaw export-midi examples/v1_showcase/rpg_waltz.json -o out/rpg_waltz.mid
agentdaw sfx explosion --seed 42 -o out/explosion.wav --analyze

# Inspect mix metrics, presets, and compact schema
agentdaw analyze out/rpg_waltz.wav
agentdaw presets
agentdaw schema
```

---

## 🛠️ Building from Source

Requires the [Rust toolchain](https://rustup.rs/) (edition 2021):

```bash
cargo test
cargo build --release
```

Release binary: `target/release/agentdaw.exe` (Windows, **~574.5 KB**) or `target/release/agentdaw` (Linux / macOS).

---

## 🤝 Companion MCP Tool — Full Creative Suite for AI Agents

Pair **AgentDAW** with **[AgentSprite](https://github.com/romamuravey/AgentSprite)** to give your AI agent a complete, zero-GUI, sub-1.2 MB Rust creative suite for **game audio + 2D/2.5D game art**:

| Tool | Purpose | Binary |
| --- | --- | --- |
| **🎛️ AgentDAW** *(this repo)* | Universal headless DAW, `.sf2` sampler, physical modeling, chiptune, MIDI, SFX & mix analyzer | ~574.5 KB |
| **[🎨 AgentSprite](https://github.com/romamuravey/AgentSprite)** | Universal headless 2D/2.5D SDF renderer: PBR, pixel art, cel-shaded, isometric, seamless tiles & sprite-sheet animations | ~608 KB |

---

## 📄 License

Licensed under the [MIT License](LICENSE).
