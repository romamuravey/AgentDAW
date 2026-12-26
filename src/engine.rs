use std::collections::HashSet;

use crate::dsp::fx::{
    sanitize_frame, soft_saturate_stereo, Eq3Band, GlueCompressor, LookaheadLimiter, OverdriveCab,
    SidechainBus, StereoPingPongDelay, StereoReverb,
};
use crate::dsp::{midi_to_hz, pan_gains, Rng};
use crate::presets::{
    is_kick_preset, preset_defaults, ChipWave, ModalStyle, Voice, VoiceConfig,
};
use crate::schema::{compile_track_events, Song, TempoMap, Track};
use crate::sf2::{resolve_sf2_path, Sf2Cache, Sf2TrackSynth};
use crate::wav::SAMPLE_RATE;

#[derive(Debug, Clone)]
struct SampleEvent {
    start_sample: usize,
    end_sample: usize,
    dur_samples: usize,
    midi: i32,
    velocity: f32,
    bend_semitones: f32,
    chip_arp_semitones: Vec<i32>,
}

#[derive(Debug, Clone)]
struct PendingSf2NoteOff {
    off_sample: usize,
    midi: i32,
}

struct TrackRuntime<'a> {
    track: &'a Track,
    effective_preset: String,
    events: Vec<SampleEvent>,
    next_ev_idx: usize,
    voices: Vec<Voice>,
    sf2_synth: Option<Sf2TrackSynth>,
    sf2_note_offs: Vec<PendingSf2NoteOff>,
    is_kick: bool,
    default_cutoff: f32,
    default_res: f32,
    amp_cab: OverdriveCab,
    eq: Eq3Band,
    last_freq: Option<f32>,
    rng: Rng,
}

#[derive(Debug, Clone, Default)]
pub struct RenderOptions {
    pub sf2_override: Option<String>,
}

/// Exact sample count for one loop pass of `song` (shared across all adaptive mixes & stems).
pub fn song_loop_samples(song: &Song) -> Result<usize, String> {
    let tm = TempoMap::from_song(song)?;
    let total_steps = (song.bars.max(1) * tm.steps_per_bar()) as f64;
    let sec = tm.step_to_sec(total_steps);
    Ok(((sec * SAMPLE_RATE as f64).round() as usize).max(1))
}

/// Render a song (or a named subset of tracks for adaptive mixes/stems) to stereo f32 frames at 44100 Hz.
#[allow(dead_code)]
pub fn render_song_frames(
    song: &Song,
    active_track_names: Option<&[String]>,
) -> Result<Vec<[f32; 2]>, String> {
    let (frames, _warnings) =
        render_song_frames_with_options(song, active_track_names, &RenderOptions::default())?;
    Ok(frames)
}

/// Render with options (e.g. CLI/MCP `--sf2` override), also returning any soft fallback warnings.
pub fn render_song_frames_with_options(
    song: &Song,
    active_track_names: Option<&[String]>,
    opts: &RenderOptions,
) -> Result<(Vec<[f32; 2]>, Vec<String>), String> {
    let sr = SAMPLE_RATE as f32;
    let tm = TempoMap::from_song(song)?;
    let total_steps = song.bars.max(1) * tm.steps_per_bar();
    let loop_samples = song_loop_samples(song)?;
    let swing = song.swing.clamp(0.0, 0.3) as f64;

    let filter_set: Option<HashSet<&str>> =
        active_track_names.map(|list| list.iter().map(|s| s.as_str()).collect());

    let mut sf2_cache = Sf2Cache::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut runtimes: Vec<TrackRuntime<'_>> = Vec::new();

    for (ti, track) in song.tracks.iter().enumerate() {
        if track.mute {
            continue;
        }
        if let Some(ref allowed) = filter_set {
            if !allowed.contains(track.name.as_str()) {
                continue;
            }
        }

        // Resolve SoundFont2 or soft fallback_synth
        let mut effective_preset = track.preset.clone();
        let mut sf2_synth: Option<Sf2TrackSynth> = None;

        if track.preset == "soundfont" {
            let resolved = resolve_sf2_path(track.sf2.as_deref(), opts.sf2_override.as_deref());
            match resolved {
                Some(path) => match sf2_cache.load(&path) {
                    Ok(sf) => {
                        let synth = Sf2TrackSynth::new(
                            &sf,
                            SAMPLE_RATE,
                            track.bank,
                            track.program,
                            track.channel,
                            track.drum_kit,
                        )?;
                        sf2_synth = Some(synth);
                    }
                    Err(err) => {
                        if let Some(ref fb) = track.fallback_synth {
                            warnings.push(format!(
                                "Track '{}': {} — falling back to built-in preset '{}'",
                                track.name, err, fb
                            ));
                            effective_preset = fb.clone();
                        } else {
                            return Err(format!("Track '{}': {}", track.name, err));
                        }
                    }
                },
                None => {
                    if let Some(ref fb) = track.fallback_synth {
                        warnings.push(format!(
                            "Track '{}': no SoundFont (.sf2) configured — falling back to built-in preset '{}'",
                            track.name, fb
                        ));
                        effective_preset = fb.clone();
                    } else {
                        return Err(format!(
                            "Track '{}' uses preset 'soundfont', but no .sf2 path was provided. Set track `sf2`, pass `--sf2 <file.sf2>`, set env `AGENTDAW_SF2_PATH`, or specify `fallback_synth`.",
                            track.name
                        ));
                    }
                }
            }
        }

        // Effective humanize settings (track overrides song global)
        let hum = track.humanize.as_ref().or(song.humanize.as_ref());
        let hum_timing_ms = hum.map(|h| h.timing_ms.clamp(0.0, 60.0)).unwrap_or(0.0);
        let hum_vel_jit = hum
            .map(|h| h.velocity_jitter.clamp(0.0, 0.5))
            .unwrap_or(0.0);
        let hum_seed = hum
            .and_then(|h| h.seed)
            .unwrap_or(0x5A17_0001u64)
            ^ ((ti as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut hum_rng = Rng::new(hum_seed);

        let grid_events = compile_track_events(song, track)?;
        let mut sample_events: Vec<SampleEvent> = grid_events
            .into_iter()
            .filter(|ev| ev.start_step < total_steps)
            .map(|ev| {
                let swing_steps = if ev.start_step % 2 == 1 { swing } else { 0.0 };
                let start_step_f = ev.start_step as f64 + swing_steps;
                let end_step_f = (ev.start_step + ev.dur_steps).min(total_steps) as f64;

                let mut start_sec = tm.step_to_sec(start_step_f);
                let end_sec = tm.step_to_sec(end_step_f);

                if hum_timing_ms > 0.01 {
                    let jitter_sec = (hum_rng.next_bipolar() * hum_timing_ms * 0.001) as f64;
                    start_sec = (start_sec + jitter_sec).max(0.0);
                }

                let start_sample = ((start_sec * SAMPLE_RATE as f64).round() as usize)
                    .min(loop_samples.saturating_sub(1));
                let end_sample = ((end_sec * SAMPLE_RATE as f64).round() as usize)
                    .clamp(start_sample + 1, loop_samples);
                let dur_samples = (end_sample - start_sample).max(1);

                let vel = if hum_vel_jit > 1e-4 {
                    (ev.velocity * (1.0 + hum_rng.next_bipolar() * hum_vel_jit)).clamp(0.08, 1.0)
                } else {
                    ev.velocity
                };

                SampleEvent {
                    start_sample,
                    end_sample,
                    dur_samples,
                    midi: ev.midi,
                    velocity: vel,
                    bend_semitones: ev.bend_semitones,
                    chip_arp_semitones: ev.chip_arp_semitones,
                }
            })
            .collect();
        sample_events.sort_by_key(|e| e.start_sample);

        let (default_cutoff, default_res) = preset_defaults(&effective_preset);
        let seed = 0x1337_CAFE_0000_0001u64 ^ ((ti as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));

        let amp_cab = OverdriveCab::new(sr, track.overdrive, track.distortion, track.cabinet_hz);
        let eq = match &track.eq {
            Some(e) => Eq3Band::new(sr, e.low_db, e.mid_db, e.high_db, e.mid_hz),
            None => Eq3Band::new(sr, 0.0, 0.0, 0.0, 1000.0),
        };

        runtimes.push(TrackRuntime {
            track,
            effective_preset: effective_preset.clone(),
            events: sample_events,
            next_ev_idx: 0,
            voices: Vec::with_capacity(16),
            sf2_synth,
            sf2_note_offs: Vec::with_capacity(16),
            is_kick: is_kick_preset(&effective_preset),
            default_cutoff,
            default_res,
            amp_cab,
            eq,
            last_freq: None,
            rng: Rng::new(seed),
        });
    }

    let mut sidechain = SidechainBus::new(sr, song.bpm);
    let mut reverb = StereoReverb::new(sr, song.master.reverb_room, song.master.reverb_damp);
    let reverb_wet = song.master.reverb_wet.clamp(0.0, 1.5);
    let mut delay = StereoPingPongDelay::new(
        sr,
        song.bpm,
        song.master.delay_sixteenths,
        song.master.delay_feedback,
    );
    let mut master_eq = match &song.master.eq {
        Some(e) => Eq3Band::new(sr, e.low_db, e.mid_db, e.high_db, e.mid_hz),
        None => Eq3Band::new(sr, 0.0, 0.0, 0.0, 1000.0),
    };
    let mut glue = GlueCompressor::new(sr, song.master.glue_comp);
    let mut limiter = LookaheadLimiter::new(sr, song.master.limiter_ceiling_db);
    let latency = limiter.latency_samples();

    let seam_fade = if song.loop_seamless {
        64usize.min(loop_samples / 8)
    } else {
        0
    };
    let render_samples = if song.loop_seamless {
        loop_samples * 2 + seam_fade
    } else {
        loop_samples
    };

    let fade_in_samples = ((song.master.fade_in_sec.max(0.0) * sr).round() as usize).min(loop_samples);
    let fade_out_samples =
        ((song.master.fade_out_sec.max(0.0) * sr).round() as usize).min(loop_samples);

    let mut out_raw = Vec::with_capacity(render_samples + latency);

    for global_i in 0..(render_samples + latency) {
        let master_in = if global_i >= render_samples {
            [0.0, 0.0]
        } else {
            let local_i = global_i % loop_samples;
            if local_i == 0 {
                for rt in &mut runtimes {
                    rt.next_ev_idx = 0;
                    // Flush any lingering sf2 note offs at pass boundary if needed
                    if let Some(ref mut sf_s) = rt.sf2_synth {
                        for off in rt.sf2_note_offs.drain(..) {
                            sf_s.note_off(off.midi);
                        }
                    }
                }
            }
            let norm_progress = local_i as f32 / loop_samples as f32;

            // Step 1: Process scheduled note-offs for SF2 + trigger new events & kick sidechain
            for rt in &mut runtimes {
                if let Some(ref mut sf_s) = rt.sf2_synth {
                    let mut idx = 0;
                    while idx < rt.sf2_note_offs.len() {
                        if rt.sf2_note_offs[idx].off_sample <= local_i {
                            let off = rt.sf2_note_offs.swap_remove(idx);
                            sf_s.note_off(off.midi);
                        } else {
                            idx += 1;
                        }
                    }
                }

                while rt.next_ev_idx < rt.events.len()
                    && rt.events[rt.next_ev_idx].start_sample <= local_i
                {
                    let ev = &rt.events[rt.next_ev_idx];
                    if rt.is_kick {
                        sidechain.trigger(ev.velocity);
                    }

                    if let Some(ref mut sf_s) = rt.sf2_synth {
                        sf_s.note_on(ev.midi, ev.velocity);
                        rt.sf2_note_offs.push(PendingSf2NoteOff {
                            off_sample: ev.end_sample,
                            midi: ev.midi,
                        });
                    } else {
                        if rt.voices.len() >= 20 {
                            rt.voices.remove(0);
                        }
                        let glide_ms = if rt.track.glide_ms > 0.0 {
                            rt.track.glide_ms
                        } else if rt.track.legato {
                            35.0
                        } else {
                            0.0
                        };
                        let (vib_rate, vib_depth, vib_delay) = match &rt.track.vibrato {
                            Some(v) => (v.rate_hz, v.depth_cents, v.delay_sec),
                            None => (0.0, 0.0, 0.08),
                        };
                        let vcfg = VoiceConfig {
                            damping: rt.track.damping.unwrap_or(0.25),
                            brightness: rt.track.brightness.unwrap_or(0.70),
                            pluck_pos: rt.track.pluck_pos.unwrap_or(0.22),
                            modal_style: rt
                                .track
                                .modal_style
                                .as_deref()
                                .map(ModalStyle::from_str)
                                .unwrap_or(ModalStyle::Bell),
                            chip_wave: rt
                                .track
                                .chip_wave
                                .as_deref()
                                .map(ChipWave::from_str)
                                .unwrap_or(ChipWave::Pulse),
                            duty_cycle: rt.track.duty_cycle.unwrap_or(0.25),
                            chip_arp_hz: rt.track.chip_arp_hz.unwrap_or(60.0),
                            chip_arp_semitones: ev.chip_arp_semitones.clone(),
                            vibrato_rate_hz: vib_rate,
                            vibrato_depth_cents: vib_depth,
                            vibrato_delay_sec: vib_delay,
                            start_freq: if glide_ms > 0.5 { rt.last_freq } else { None },
                            glide_ms,
                            note_bend_semitones: ev.bend_semitones,
                        };
                        rt.last_freq = Some(midi_to_hz(ev.midi as f32));
                        let v = Voice::spawn(
                            &rt.effective_preset,
                            ev.midi,
                            ev.velocity,
                            ev.dur_samples,
                            sr,
                            &mut rt.rng,
                            &vcfg,
                        );
                        rt.voices.push(v);
                    }
                    rt.next_ev_idx += 1;
                }
            }

            let sc_env = sidechain.next();

            // Step 2: Sum tracks, apply overdrive/cab, EQ, drive, sidechain, pan/vol automation, FX sends
            let mut mix = [0.0_f32, 0.0_f32];
            let mut rev_send = [0.0_f32, 0.0_f32];
            let mut dly_send = [0.0_f32, 0.0_f32];

            for rt in &mut runtimes {
                let mut tr_frame = [0.0_f32, 0.0_f32];
                let track_bend = rt
                    .track
                    .pitch_bend
                    .as_ref()
                    .map(|pb| pb.eval_linear(norm_progress, -24.0, 24.0))
                    .unwrap_or(0.0);

                if let Some(ref mut sf_s) = rt.sf2_synth {
                    // Apply vibrato + track pitch bend to SF2 pitch wheel
                    let mut sf_bend = track_bend;
                    if let Some(ref vib) = rt.track.vibrato {
                        if vib.rate_hz > 0.01 && vib.depth_cents.abs() > 0.01 {
                            let t_s = global_i as f32 / sr;
                            let cents =
                                (t_s * vib.rate_hz * std::f32::consts::TAU).sin() * vib.depth_cents;
                            sf_bend += cents / 100.0;
                        }
                    }
                    if sf_bend.abs() > 1e-3 || rt.track.pitch_bend.is_some() {
                        sf_s.set_pitch_bend_semitones(sf_bend);
                    }
                    tr_frame = sf_s.next_frame();
                } else {
                    if rt.voices.is_empty() {
                        continue;
                    }
                    let cutoff = match &rt.track.cutoff_hz {
                        Some(c) => c.eval_freq(norm_progress),
                        None => rt.default_cutoff,
                    };
                    let res = rt.track.resonance.unwrap_or(rt.default_res);

                    for v in &mut rt.voices {
                        let s = v.next(cutoff, res, track_bend);
                        tr_frame[0] += s[0];
                        tr_frame[1] += s[1];
                    }
                    rt.voices.retain(|v| v.is_active());
                }

                // Guitar amp overdrive/distortion + speaker cabinet
                tr_frame = rt.amp_cab.process(tr_frame);

                // Per-track 3-band EQ
                tr_frame = rt.eq.process(tr_frame);

                // Track soft tanh saturation
                if rt.track.drive > 1e-4 {
                    tr_frame = soft_saturate_stereo(tr_frame, rt.track.drive);
                }

                // Sidechain ducking
                let sc_gain = if rt.track.sidechain > 1e-4 {
                    SidechainBus::duck_gain(sc_env, rt.track.sidechain)
                } else {
                    1.0
                };

                let vol = rt.track.volume.eval_linear(norm_progress, 0.0, 2.5) * sc_gain;
                let pan_val = rt.track.pan.eval_linear(norm_progress, -1.0, 1.0);
                let (pan_l, pan_r) = pan_gains(pan_val);
                let l = tr_frame[0] * pan_l * vol;
                let r = tr_frame[1] * pan_r * vol;

                mix[0] += l;
                mix[1] += r;

                let rs = rt.track.reverb_send.clamp(0.0, 1.5);
                if rs > 1e-4 {
                    rev_send[0] += l * rs;
                    rev_send[1] += r * rs;
                }
                let ds = rt.track.delay_send.clamp(0.0, 1.5);
                if ds > 1e-4 {
                    dly_send[0] += l * ds;
                    dly_send[1] += r * ds;
                }
            }

            // Step 3: Global stereo sends (BPM ping-pong delay + algorithmic reverb)
            let dly_out = delay.process(dly_send);
            let rev_out = reverb.process([
                rev_send[0] + dly_out[0] * 0.18,
                rev_send[1] + dly_out[1] * 0.18,
            ]);

            let mut bus = sanitize_frame([
                (mix[0] + dly_out[0] * 0.65 + rev_out[0] * reverb_wet) * 0.72,
                (mix[1] + dly_out[1] * 0.65 + rev_out[1] * reverb_wet) * 0.72,
            ]);

            // Master 3-band EQ + Glue Compressor
            bus = master_eq.process(bus);
            glue.process(bus)
        };

        out_raw.push(limiter.process(master_in));
    }

    let aligned = &out_raw[latency..latency + render_samples];

    let mut result = if song.loop_seamless {
        let mut pass2 = aligned[loop_samples..loop_samples * 2].to_vec();
        if seam_fade > 0 {
            let cont = &aligned[loop_samples * 2..loop_samples * 2 + seam_fade];
            for i in 0..seam_fade {
                let frac = i as f32 / seam_fade as f32;
                let w_pass2 = 0.5 - 0.5 * (frac * std::f32::consts::PI).cos();
                let w_cont = 1.0 - w_pass2;
                pass2[i][0] = cont[i][0] * w_cont + pass2[i][0] * w_pass2;
                pass2[i][1] = cont[i][1] * w_cont + pass2[i][1] * w_pass2;
            }
        }
        pass2
    } else {
        aligned[0..loop_samples].to_vec()
    };

    // Optional master fade-in / fade-out (only applied when non-zero)
    if fade_in_samples > 0 {
        for i in 0..fade_in_samples {
            let g = i as f32 / fade_in_samples as f32;
            result[i][0] *= g;
            result[i][1] *= g;
        }
    }
    if fade_out_samples > 0 {
        let start = result.len().saturating_sub(fade_out_samples);
        for i in start..result.len() {
            let g = (result.len() - 1 - i) as f32 / fade_out_samples.max(1) as f32;
            result[i][0] *= g;
            result[i][1] *= g;
        }
    }

    Ok((result, warnings))
}
