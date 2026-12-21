//! Decoded sample buffers and the two decoders the data needs (`notes/formats/media.md`):
//! RIFF/WAVE PCM (own reader), Ogg Vorbis (`lewton`) and MP3 (`symphonia`, [`crate::mp3`]).
//!
//! Buffers are kept as interleaved 16-bit samples (half the memory of `f32`; every sound
//! file in the data is 8- or 16-bit or Vorbis), mono or stereo. Files with more channels
//! are down-mixed to stereo on decode.

use std::io::Cursor;
use std::sync::Arc;

use crate::AudioError;

/// A decoded sound: interleaved signed 16-bit samples.
#[derive(Debug, Clone, PartialEq)]
pub struct PcmBuffer {
    /// Frames per second of the file.
    pub sample_rate: u32,
    /// 1 (mono) or 2 (stereo).
    pub channels: u16,
    /// Interleaved samples (`frames * channels`).
    pub samples: Vec<i16>,
}

impl PcmBuffer {
    /// Number of sample frames.
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1) as usize
    }

    /// Length in seconds.
    pub fn duration(&self) -> f64 {
        self.frames() as f64 / self.sample_rate.max(1) as f64
    }

    /// How loud the recording is: the root mean square of all its samples in decibels
    /// below full scale (0 the loudest possible); `None` for an empty or silent one.
    pub fn loudness_db(&self) -> Option<f32> {
        let sum: f64 = self.samples.iter().map(|&s| f64::from(s).powi(2)).sum();
        let mean = sum / self.samples.len().max(1) as f64;
        (mean > 0.0).then(|| (10.0 * (mean / 32768f64.powi(2)).log10()) as f32)
    }

    /// Bytes of sample memory (for the cache budget).
    pub fn bytes(&self) -> usize {
        self.samples.len() * 2
    }

    /// Sample `frame` of `channel` as `f32` in -1..1 (no bounds wrap; caller checks).
    #[inline]
    pub(crate) fn get(&self, frame: usize, channel: usize) -> f32 {
        self.samples[frame * self.channels as usize + channel] as f32 * (1.0 / 32768.0)
    }
}

/// Container kind recognised from the first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// RIFF/WAVE.
    Wav,
    /// Ogg (Vorbis).
    Ogg,
    /// MPEG audio (Layer III, via `symphonia`; one file per data set).
    Mp3,
    /// Anything else.
    Unknown,
}

/// Recognises the container from its magic bytes.
pub fn sniff(bytes: &[u8]) -> Encoding {
    match bytes {
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'A',
            b'V',
            b'E',
            ..,
        ] => Encoding::Wav,
        [b'O', b'g', b'g', b'S', ..] => Encoding::Ogg,
        [b'I', b'D', b'3', ..] => Encoding::Mp3,
        [0xFF, b, ..] if b & 0xE0 == 0xE0 => Encoding::Mp3,
        _ => Encoding::Unknown,
    }
}

/// Decodes a WAV, Ogg Vorbis or MP3 file (chosen by magic, not by name). `path` is only used in
/// error messages.
pub fn decode(bytes: &[u8], path: &str) -> Result<PcmBuffer, AudioError> {
    match sniff(bytes) {
        Encoding::Wav => decode_wav(bytes, path),
        Encoding::Ogg => decode_vorbis(bytes, path),
        Encoding::Mp3 => decode_mp3(bytes, path),
        Encoding::Unknown => Err(err(path, "not a WAV or Ogg file")),
    }
}

fn err(path: &str, message: impl Into<String>) -> AudioError {
    AudioError::Decode {
        path: path.to_string(),
        message: message.into(),
    }
}

const FORMAT_PCM: u16 = 1;
const FORMAT_FLOAT: u16 = 3;
const FORMAT_EXTENSIBLE: u16 = 0xFFFE;

/// Decodes RIFF/WAVE: integer PCM of 8/16/24/32 bits or 32-bit float, any channel count,
/// standard or extensible format chunk. Unknown chunks are skipped; a `data` chunk that
/// claims more bytes than the file has is cut to the file (logged).
pub fn decode_wav(bytes: &[u8], path: &str) -> Result<PcmBuffer, AudioError> {
    if sniff(bytes) != Encoding::Wav {
        return Err(err(path, "no RIFF/WAVE header"));
    }
    let u16_at = |o: usize| u16::from_le_bytes([bytes[o], bytes[o + 1]]);
    let u32_at =
        |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    let mut fmt: Option<(u16, u16, u32, u16, u16)> = None;
    let mut data: Option<&[u8]> = None;
    let mut pos = 12;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32_at(pos + 4) as usize;
        let body = pos + 8;
        let end = body.saturating_add(size);
        match id {
            b"fmt " => {
                if size < 16 || end > bytes.len() {
                    return Err(err(path, "format chunk too short"));
                }
                let mut tag = u16_at(body);
                let channels = u16_at(body + 2);
                let rate = u32_at(body + 4);
                let align = u16_at(body + 12);
                let bits = u16_at(body + 14);
                if tag == FORMAT_EXTENSIBLE {
                    if size < 40 {
                        return Err(err(path, "extensible format chunk too short"));
                    }
                    tag = u16_at(body + 24);
                }
                fmt = Some((tag, channels, rate, align, bits));
            }
            b"data" => {
                let end = if end > bytes.len() {
                    tracing::warn!(path, "WAV data chunk runs past the end of the file");
                    bytes.len()
                } else {
                    end
                };
                data = Some(&bytes[body..end]);
            }
            _ => {}
        }
        // Chunks are padded to an even size.
        pos = end.saturating_add(size & 1);
    }
    let (tag, channels, rate, align, bits) = fmt.ok_or_else(|| err(path, "no format chunk"))?;
    let data = data.ok_or_else(|| err(path, "no data chunk"))?;
    if channels == 0 || rate == 0 {
        return Err(err(path, "zero channels or sample rate"));
    }
    let width = match (tag, bits) {
        (FORMAT_PCM, 8) => 1,
        (FORMAT_PCM, 16) => 2,
        (FORMAT_PCM, 24) => 3,
        (FORMAT_PCM, 32) | (FORMAT_FLOAT, 32) => 4,
        _ => {
            return Err(err(
                path,
                format!("unsupported format {tag} with {bits} bits"),
            ));
        }
    };
    let frame_bytes = width * channels as usize;
    if align as usize != frame_bytes {
        tracing::debug!(
            path,
            align,
            frame_bytes,
            "WAV block align differs from frame size"
        );
    }
    let sample = |s: &[u8]| -> i16 {
        match (tag, width) {
            (_, 1) => ((s[0] as i16) - 128) << 8,
            (_, 2) => i16::from_le_bytes([s[0], s[1]]),
            (_, 3) => i16::from_le_bytes([s[1], s[2]]),
            (FORMAT_FLOAT, _) => {
                let f = f32::from_le_bytes([s[0], s[1], s[2], s[3]]);
                (f.clamp(-1.0, 1.0) * 32767.0) as i16
            }
            _ => i16::from_le_bytes([s[2], s[3]]),
        }
    };
    let frames = data.chunks_exact(frame_bytes);
    let out_channels = channels.min(2);
    let mut samples = Vec::with_capacity(frames.len() * out_channels as usize);
    for frame in frames {
        let mut it = frame.chunks_exact(width).map(sample);
        if channels <= 2 {
            samples.extend(it);
        } else {
            // Down-mix: even channels left, odd right (front pair dominates in practice).
            let (mut l, mut r, mut nl, mut nr) = (0i32, 0i32, 0i32, 0i32);
            for (i, s) in it.by_ref().enumerate() {
                if i % 2 == 0 {
                    l += s as i32;
                    nl += 1;
                } else {
                    r += s as i32;
                    nr += 1;
                }
            }
            samples.push((l / nl.max(1)) as i16);
            samples.push((r / nr.max(1)) as i16);
        }
    }
    Ok(PcmBuffer {
        sample_rate: rate,
        channels: out_channels,
        samples,
    })
}

/// Decodes an Ogg Vorbis file (first logical stream; `lewton`, with a `symphonia` fallback).
pub fn decode_vorbis(bytes: &[u8], path: &str) -> Result<PcmBuffer, AudioError> {
    let mut reader = match lewton::inside_ogg::OggStreamReader::new(Cursor::new(bytes)) {
        Ok(r) => r,
        Err(e) => {
            // `lewton` refuses a few valid streams (one speech file of the GWX set): retry
            // with `symphonia`, whose Vorbis decoder accepts them.
            tracing::debug!(path, error = %e, "lewton refused the stream; trying symphonia");
            return decode_vorbis_fallback(bytes, path, &e.to_string());
        }
    };
    let channels = reader.ident_hdr.audio_channels as usize;
    let rate = reader.ident_hdr.audio_sample_rate;
    if channels == 0 || rate == 0 {
        return Err(err(path, "zero channels or sample rate"));
    }
    let out_channels = channels.min(2);
    let mut samples = Vec::new();
    loop {
        match reader.read_dec_packet_itl() {
            Ok(Some(packet)) => {
                if channels <= 2 {
                    samples.extend_from_slice(&packet);
                } else {
                    for f in packet.chunks_exact(channels) {
                        samples.push(f[0]);
                        samples.push(f[1]);
                    }
                }
            }
            Ok(None) => break,
            Err(e) => {
                // A damaged tail should not lose the whole sound.
                if samples.is_empty() {
                    return Err(err(path, e.to_string()));
                }
                tracing::warn!(path, error = %e, "Vorbis stream ends with an error; kept what decoded");
                break;
            }
        }
    }
    Ok(PcmBuffer {
        sample_rate: rate,
        channels: out_channels as u16,
        samples,
    })
}

/// Whole-file Vorbis decode through `symphonia` (see [`decode_vorbis`]); `first_error` is
/// `lewton`'s message, reported if this fails too.
fn decode_vorbis_fallback(
    bytes: &[u8],
    path: &str,
    first_error: &str,
) -> Result<PcmBuffer, AudioError> {
    let mut reader = crate::mp3::Mp3Reader::vorbis(Arc::from(bytes), path)
        .map_err(|e| err(path, format!("{first_error}; fallback: {e}")))?;
    let mut samples = Vec::new();
    loop {
        match reader.next_chunk(&mut samples) {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) if samples.is_empty() => return Err(e),
            Err(e) => {
                tracing::warn!(path, error = %e, "Vorbis stream ends with an error; kept what decoded");
                break;
            }
        }
    }
    Ok(PcmBuffer {
        sample_rate: reader.sample_rate,
        channels: reader.channels,
        samples,
    })
}

/// Decodes a whole MP3 file (a long track: prefer streaming, [`crate::stream`]).
pub fn decode_mp3(bytes: &[u8], path: &str) -> Result<PcmBuffer, AudioError> {
    let mut reader = crate::mp3::Mp3Reader::new(Arc::from(bytes), path)?;
    let mut samples = Vec::with_capacity(bytes.len() * 12);
    loop {
        match reader.next_chunk(&mut samples) {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) if samples.is_empty() => return Err(e),
            Err(e) => {
                tracing::warn!(path, error = %e, "MP3 stream ends with an error; kept what decoded");
                break;
            }
        }
    }
    Ok(PcmBuffer {
        sample_rate: reader.sample_rate,
        channels: reader.channels,
        samples,
    })
}

/// Encodes a 16-bit PCM WAV file (for tests and tools; OpenSH never writes into data roots).
pub fn encode_wav(buffer: &PcmBuffer) -> Vec<u8> {
    let data_len = buffer.samples.len() * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&FORMAT_PCM.to_le_bytes());
    out.extend_from_slice(&buffer.channels.to_le_bytes());
    out.extend_from_slice(&buffer.sample_rate.to_le_bytes());
    let align = 2 * buffer.channels as u32;
    out.extend_from_slice(&(buffer.sample_rate * align).to_le_bytes());
    out.extend_from_slice(&(align as u16).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for s in &buffer.samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_ogg_fails_in_both_decoders_without_panic() {
        // An Ogg page header with no Vorbis headers: `lewton` refuses, the fallback too.
        let mut bytes = b"OggS\0\x02".to_vec();
        bytes.extend_from_slice(&[0; 20]);
        bytes.push(1);
        bytes.push(4);
        bytes.extend_from_slice(b"junk");
        assert!(decode_vorbis(&bytes, "x.ogg").is_err());
        assert!(decode_vorbis(b"OggS", "y.ogg").is_err());
    }

    fn buf(channels: u16, samples: Vec<i16>) -> PcmBuffer {
        PcmBuffer {
            sample_rate: 22050,
            channels,
            samples,
        }
    }

    #[test]
    fn wav_round_trip_and_chunks() {
        let b = buf(2, vec![0, 1, -2, 3, i16::MAX, i16::MIN]);
        let wav = encode_wav(&b);
        assert_eq!(sniff(&wav), Encoding::Wav);
        assert_eq!(decode(&wav, "t").unwrap(), b);
        assert_eq!(b.frames(), 3);
        assert_eq!(b.bytes(), 12);

        // An odd-sized unknown chunk before `data` is skipped with its pad byte.
        let mut w = wav[..36].to_vec();
        w.extend_from_slice(b"LIST\x03\x00\x00\x00abc\x00");
        w.extend_from_slice(&wav[36..]);
        assert_eq!(decode_wav(&w, "t").unwrap(), b);

        // Truncated data chunk keeps whole frames only.
        let cut = &wav[..wav.len() - 1];
        assert_eq!(decode_wav(cut, "t").unwrap().frames(), 2);
    }

    #[test]
    fn wav_8_bit_and_errors() {
        let mut wav = encode_wav(&buf(1, vec![]));
        // Patch to 8-bit mono and append three samples.
        wav[32] = 1; // block align
        wav[34] = 8; // bits
        wav[40..44].copy_from_slice(&3u32.to_le_bytes());
        wav.extend_from_slice(&[0, 128, 255]);
        let d = decode_wav(&wav, "t").unwrap();
        assert_eq!(d.samples, vec![-32768, 0, 127 << 8]);

        let mut bad = wav.clone();
        bad[34] = 12;
        assert!(decode_wav(&bad, "t").is_err());
        assert!(decode(b"RIFF\0\0\0\0WAVE", "t").is_err());
        assert!(decode(b"nothing", "t").is_err());
        assert!(decode(b"OggS garbage", "t").is_err());
        assert!(matches!(
            decode(b"ID3\x03", "t"),
            Err(AudioError::Decode { .. })
        ));
    }
}
