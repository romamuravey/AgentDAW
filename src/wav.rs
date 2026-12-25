use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

pub const SAMPLE_RATE: u32 = 44100;

/// Write stereo f32 samples (interleaved as [L, R] frames in -1.0..=1.0) to a 16-bit PCM WAV file.
pub fn write_wav_stereo_16(path: &Path, frames: &[[f32; 2]], sample_rate: u32) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory {}: {}", parent.display(), e))?;
        }
    }

    let file = File::create(path)
        .map_err(|e| format!("Failed to create WAV file {}: {}", path.display(), e))?;
    let mut w = BufWriter::new(file);

    let num_channels: u16 = 2;
    let bits_per_sample: u16 = 16;
    let byte_rate: u32 = sample_rate * num_channels as u32 * (bits_per_sample as u32 / 8);
    let block_align: u16 = num_channels * (bits_per_sample / 8);
    let data_bytes: u32 = (frames.len() * 4)
        .try_into()
        .map_err(|_| "WAV data exceeds 4 GB limit".to_string())?;
    let riff_size: u32 = 36u32
        .checked_add(data_bytes)
        .ok_or_else(|| "WAV file exceeds RIFF size limit".to_string())?;

    let mut write_err = |e: std::io::Error| format!("Failed writing WAV {}: {}", path.display(), e);

    w.write_all(b"RIFF").map_err(&mut write_err)?;
    w.write_all(&riff_size.to_le_bytes()).map_err(&mut write_err)?;
    w.write_all(b"WAVE").map_err(&mut write_err)?;

    // fmt chunk
    w.write_all(b"fmt ").map_err(&mut write_err)?;
    w.write_all(&16u32.to_le_bytes()).map_err(&mut write_err)?;
    w.write_all(&1u16.to_le_bytes()).map_err(&mut write_err)?; // PCM
    w.write_all(&num_channels.to_le_bytes()).map_err(&mut write_err)?;
    w.write_all(&sample_rate.to_le_bytes()).map_err(&mut write_err)?;
    w.write_all(&byte_rate.to_le_bytes()).map_err(&mut write_err)?;
    w.write_all(&block_align.to_le_bytes()).map_err(&mut write_err)?;
    w.write_all(&bits_per_sample.to_le_bytes()).map_err(&mut write_err)?;

    // data chunk
    w.write_all(b"data").map_err(&mut write_err)?;
    w.write_all(&data_bytes.to_le_bytes()).map_err(&mut write_err)?;

    // Subtle TPDF dither for clean 16-bit quantization
    let mut rng_state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_u = || -> f32 {
        rng_state ^= rng_state << 13;
        rng_state ^= rng_state >> 7;
        rng_state ^= rng_state << 17;
        ((rng_state >> 40) as f32) / (16_777_216.0)
    };

    for &[l, r] in frames {
        let dl = (next_u() - next_u()) / 32768.0;
        let dr = (next_u() - next_u()) / 32768.0;
        let il = ((l + dl).clamp(-1.0, 1.0) * 32767.0).round() as i16;
        let ir = ((r + dr).clamp(-1.0, 1.0) * 32767.0).round() as i16;
        w.write_all(&il.to_le_bytes()).map_err(&mut write_err)?;
        w.write_all(&ir.to_le_bytes()).map_err(&mut write_err)?;
    }

    w.flush().map_err(&mut write_err)?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct WavData {
    pub sample_rate: u32,
    #[allow(dead_code)]
    pub channels: u16,
    pub frames: Vec<[f32; 2]>,
}

/// Read a 16-bit PCM WAV file (mono or stereo) into stereo f32 frames.
pub fn read_wav(path: &Path) -> Result<WavData, String> {
    let file = File::open(path)
        .map_err(|e| format!("Failed to open WAV file {}: {}", path.display(), e))?;
    let mut r = BufReader::new(file);
    let mut buf = Vec::new();
    r.read_to_end(&mut buf)
        .map_err(|e| format!("Failed to read WAV file {}: {}", path.display(), e))?;

    if buf.len() < 44 || &buf[0..4] != b"RIFF" || &buf[8..12] != b"WAVE" {
        return Err(format!("Invalid RIFF/WAVE header in {}", path.display()));
    }

    let mut pos = 12usize;
    let mut audio_format: u16 = 0;
    let mut channels: u16 = 0;
    let mut sample_rate: u32 = 0;
    let mut bits_per_sample: u16 = 0;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= buf.len() {
        let id = &buf[pos..pos + 4];
        let size = u32::from_le_bytes([buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]]) as usize;
        pos += 8;
        let end = (pos + size).min(buf.len());
        let chunk = &buf[pos..end];

        if id == b"fmt " && chunk.len() >= 16 {
            audio_format = u16::from_le_bytes([chunk[0], chunk[1]]);
            channels = u16::from_le_bytes([chunk[2], chunk[3]]);
            sample_rate = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
            bits_per_sample = u16::from_le_bytes([chunk[14], chunk[15]]);
        } else if id == b"data" {
            data_slice = Some(chunk);
        }

        // RIFF chunks are word-aligned (padded to even byte boundary)
        pos += size + (size & 1);
    }

    if audio_format != 1 && audio_format != 3 {
        return Err(format!("Unsupported WAV format tag {} (expected PCM=1 or Float=3)", audio_format));
    }
    if channels != 1 && channels != 2 {
        return Err(format!("Unsupported channel count {} (expected 1 or 2)", channels));
    }
    if sample_rate == 0 {
        return Err("Missing fmt chunk in WAV file".to_string());
    }

    let data = data_slice.ok_or_else(|| "Missing data chunk in WAV file".to_string())?;
    let mut frames = Vec::new();

    if audio_format == 1 && bits_per_sample == 16 {
        let bytes_per_frame = channels as usize * 2;
        frames.reserve(data.len() / bytes_per_frame);
        let mut i = 0;
        while i + bytes_per_frame <= data.len() {
            let l = i16::from_le_bytes([data[i], data[i + 1]]) as f32 / 32768.0;
            let r = if channels == 2 {
                i16::from_le_bytes([data[i + 2], data[i + 3]]) as f32 / 32768.0
            } else {
                l
            };
            frames.push([l, r]);
            i += bytes_per_frame;
        }
    } else if audio_format == 3 && bits_per_sample == 32 {
        let bytes_per_frame = channels as usize * 4;
        frames.reserve(data.len() / bytes_per_frame);
        let mut i = 0;
        while i + bytes_per_frame <= data.len() {
            let l = f32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
            let r = if channels == 2 {
                f32::from_le_bytes([data[i + 4], data[i + 5], data[i + 6], data[i + 7]])
            } else {
                l
            };
            frames.push([l, r]);
            i += bytes_per_frame;
        }
    } else {
        return Err(format!(
            "Unsupported WAV format={} bits={}",
            audio_format, bits_per_sample
        ));
    }

    Ok(WavData {
        sample_rate,
        channels,
        frames,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_roundtrip() {
        let path = std::env::temp_dir().join("agentdaw_test_roundtrip.wav");
        let input = vec![[0.5, -0.5], [0.25, 0.75], [-0.8, 0.1], [0.0, 0.0]];
        write_wav_stereo_16(&path, &input, SAMPLE_RATE).unwrap();
        let read_back = read_wav(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(read_back.sample_rate, SAMPLE_RATE);
        assert_eq!(read_back.channels, 2);
        assert_eq!(read_back.frames.len(), input.len());
        for (a, b) in input.iter().zip(read_back.frames.iter()) {
            assert!((a[0] - b[0]).abs() < 0.001);
            assert!((a[1] - b[1]).abs() < 0.001);
        }
    }
}
