use std::collections::HashSet;

use crate::dsp::fx::{
    soft_saturate_stereo, GlueCompressor, LookaheadLimiter, SidechainBus, StereoPingPongDelay,
    StereoReverb,
};
use crate::dsp::{pan_gains, Rng};
use crate::presets::{is_kick_preset, preset_defaults, Voice};
use crate::schema::{compile_track_events, Song, Track};
use crate::wav::SAMPLE_RATE;

#[derive(Debug, Clone)]
struct SampleEvent {
    start_sample: usize,
    dur_samples: usize,
    midi: i32,
    velocity: f32,
}

struct TrackRuntime<'a> {
    track: &'a Track,
    events: Vec<SampleEvent>,
    next_ev_idx: usize,
    voices: Vec<Voice>,
    is_kick: bool,
    pan_l: f32,
    pan_r: f32,
    default_cutoff: f32,
    default_res: f32,
    rng: Rng,
}

/// Exact sample count for one loop pass of `song` (shared across all adaptive mixes).
pub fn song_loop_samples(song: &Song) -> usize {
    let beats = (song.bars.max(1) as f64) * 4.0;
    let sec = beats * 60.0 / (song.bpm.clamp(20.0, 300.0) as f64);
    ((sec * SAMPLE_RATE as f64).round() as usize).max(1)
}

/// Render a song (or a named subset of tracks for adaptive mixes) to stereo f32 frames at 44100 Hz.
pub fn render_song_frames(
    song: &Song,
    active_track_names: Option<&[String]>,
) -> Result<Vec<[f32; 2]>, String> {
    let sr = SAMPLE_RATE as f32;
    let loop_samples = song_loop_samples(song);
    let total_steps = song.bars.max(1) * 16;
    let step_samples_f = loop_samples as f64 / total_steps as f64;
    let swing = song.swing.clamp(0.0, 0.3) as f64;

    let filter_set: Option<HashSet<&str>> = active_track_names
        .map(|list| list.iter().map(|s| s.as_str()).collect());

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

        let grid_events = compile_track_events(song, track)?;
        let mut sample_events: Vec<SampleEvent> = grid_events
            .into_iter()
            .filter(|ev| ev.start_step < total_steps)
            .map(|ev| {
                let swing_offset = if ev.start_step % 2 == 1 {
                    swing * step_samples_f
                } else {
                    0.0
                };
                let start_sample = ((ev.start_step as f64 * step_samples_f + swing_offset).round()
                    as usize)
                    .min(loop_samples.saturating_sub(1));
                let dur_samples = ((ev.dur_steps as f64 * step_samples_f).round() as usize).max(1);
                SampleEvent {
                    start_sample,
                    dur_samples,
                    midi: ev.midi,
                    velocity: ev.velocity,
                }
            })
            .collect();
        sample_events.sort_by_key(|e| e.start_sample);

        let (pan_l, pan_r) = pan_gains(track.pan);
        let (default_cutoff, default_res) = preset_defaults(&track.preset);
        let seed = 0x1337_CAFE_0000_0001u64 ^ ((ti as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));

        runtimes.push(TrackRuntime {
            track,
            events: sample_events,
            next_ev_idx: 0,
            voices: Vec::with_capacity(16),
            is_kick: is_kick_preset(&track.preset),
            pan_l,
            pan_r,
            default_cutoff,
            default_res,
            rng: Rng::new(seed),
        });
    }

    let mut sidechain = SidechainBus::new(sr, song.bpm);
    let mut reverb = StereoReverb::new(sr, song.master.reverb_room, song.master.reverb_damp);
    let mut delay = StereoPingPongDelay::new(
        sr,
        song.bpm,
        song.master.delay_sixteenths,
        song.master.delay_feedback,
    );
    let mut glue = GlueCompressor::new(sr, song.master.glue_comp);
    let mut limiter = LookaheadLimiter::new(sr, song.master.limiter_ceiling_db);
    let latency = limiter.latency_samples();

    // Seamless loop: render 2 full passes + short continuation tail for sample-exact seam blending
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

    let mut out_raw = Vec::with_capacity(render_samples + latency);

    for global_i in 0..(render_samples + latency) {
        let master_in = if global_i >= render_samples {
            [0.0, 0.0]
        } else {
            let local_i = global_i % loop_samples;
            // Wrap event cursors at the start of each new pass
            if local_i == 0 {
                for rt in &mut runtimes {
                    rt.next_ev_idx = 0;
                }
            }
            let norm_progress = local_i as f32 / loop_samples as f32;

            // Step 1: Trigger new events & detect kick sidechain triggers first
            for rt in &mut runtimes {
                while rt.next_ev_idx < rt.events.len()
                    && rt.events[rt.next_ev_idx].start_sample <= local_i
                {
                    let ev = &rt.events[rt.next_ev_idx];
                    if rt.is_kick {
                        sidechain.trigger(ev.velocity);
                    }
                    // Cap polyphony per track to keep rendering blazingly fast
                    if rt.voices.len() >= 18 {
                        rt.voices.remove(0);
                    }
                    let v = Voice::spawn(
                        &rt.track.preset,
                        ev.midi,
                        ev.velocity,
                        ev.dur_samples,
                        sr,
                        &mut rt.rng,
                    );
                    rt.voices.push(v);
                    rt.next_ev_idx += 1;
                }
            }

            let sc_env = sidechain.next();

            // Step 2: Sum tracks, apply per-track saturation/sidechain/pan/volume, accumulate FX sends
            let mut mix = [0.0_f32, 0.0_f32];
            let mut rev_send = [0.0_f32, 0.0_f32];
            let mut dly_send = [0.0_f32, 0.0_f32];

            for rt in &mut runtimes {
                if rt.voices.is_empty() {
                    continue;
                }
                let cutoff = match &rt.track.cutoff_hz {
                    Some(c) => c.eval(norm_progress),
                    None => rt.default_cutoff,
                };
                let res = rt.track.resonance.unwrap_or(rt.default_res);

                let mut tr_frame = [0.0_f32, 0.0_f32];
                for v in &mut rt.voices {
                    let s = v.next(cutoff, res);
                    tr_frame[0] += s[0];
                    tr_frame[1] += s[1];
                }
                rt.voices.retain(|v| v.is_active());

                // Track drive (soft saturation)
                if rt.track.drive > 1e-4 {
                    tr_frame = soft_saturate_stereo(tr_frame, rt.track.drive);
                }

                // Sidechain ducking
                let sc_gain = if rt.track.sidechain > 1e-4 {
                    SidechainBus::duck_gain(sc_env, rt.track.sidechain)
                } else {
                    1.0
                };

                let vol = rt.track.volume.clamp(0.0, 2.5) * sc_gain;
                let l = tr_frame[0] * rt.pan_l * vol;
                let r = tr_frame[1] * rt.pan_r * vol;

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
            // Feed a touch of delay return into reverb for extra lush space
            let rev_out = reverb.process([
                rev_send[0] + dly_out[0] * 0.18,
                rev_send[1] + dly_out[1] * 0.18,
            ]);

            let bus = [
                (mix[0] + dly_out[0] * 0.65 + rev_out[0] * 0.72) * 0.72,
                (mix[1] + dly_out[1] * 0.65 + rev_out[1] * 0.72) * 0.72,
            ];

            glue.process(bus)
        };

        out_raw.push(limiter.process(master_in));
    }

    // Remove limiter lookahead latency
    let aligned = &out_raw[latency..latency + render_samples];

    if song.loop_seamless {
        // Extract pass 2 [loop_samples .. 2 * loop_samples]
        let mut pass2 = aligned[loop_samples..loop_samples * 2].to_vec();
        // Micro-crossfade first `seam_fade` samples from pass-3 continuation into pass-2 start
        // so the wrap from sample[N-1] -> sample[0] is C1-smooth even with noise/reverb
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
        Ok(pass2)
    } else {
        Ok(aligned[0..loop_samples].to_vec())
    }
}
