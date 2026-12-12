//! MPEG-1/2 Layer III decoding with `symphonia` (MPL-2.0, ADR 0018), also used as the Ogg
//! Vorbis fallback: the data has one MP3
//! per set (`notes/formats/media.md`). A pull decoder so the same code serves the
//! whole-file [`crate::pcm::decode`] and the streaming path ([`crate::stream`]).

use std::io::Cursor;
use std::sync::Arc;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::AudioError;

/// Incremental MP3 decoder producing interleaved 16-bit samples.
pub struct Mp3Reader {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    scratch: Option<SampleBuffer<i16>>,
    /// Sample rate of the stream.
    pub sample_rate: u32,
    /// 1 or 2 (more is cut to the first two on read).
    pub channels: u16,
    first: Option<Vec<i16>>,
    path: String,
}

impl std::fmt::Debug for Mp3Reader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mp3Reader")
            .field("sample_rate", &self.sample_rate)
            .field("channels", &self.channels)
            .finish_non_exhaustive()
    }
}

fn err(path: &str, e: impl std::fmt::Display) -> AudioError {
    AudioError::Decode {
        path: path.to_string(),
        message: e.to_string(),
    }
}

impl Mp3Reader {
    /// Opens an MP3 (probes the stream, decodes the first frame to learn the format).
    pub fn new(bytes: Arc<[u8]>, path: &str) -> Result<Mp3Reader, AudioError> {
        Self::open(bytes, path, "mp3")
    }

    /// Opens an Ogg Vorbis file with `symphonia`: the fallback for streams `lewton` refuses
    /// (see [`crate::pcm::decode_vorbis`]).
    pub fn vorbis(bytes: Arc<[u8]>, path: &str) -> Result<Mp3Reader, AudioError> {
        Self::open(bytes, path, "ogg")
    }

    fn open(bytes: Arc<[u8]>, path: &str, ext: &str) -> Result<Mp3Reader, AudioError> {
        let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
        let mut hint = Hint::new();
        hint.with_extension(ext);
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .map_err(|e| err(path, e))?;
        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or_else(|| err(path, "no audio track"))?;
        let track_id = track.id;
        let decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())
            .map_err(|e| err(path, e))?;
        let mut r = Mp3Reader {
            format,
            decoder,
            track_id,
            scratch: None,
            sample_rate: 0,
            channels: 0,
            first: None,
            path: path.to_string(),
        };
        let mut chunk = Vec::new();
        if !r.decode_next(&mut chunk)? {
            return Err(err(path, "no audio frames"));
        }
        r.first = Some(chunk);
        Ok(r)
    }

    /// Appends the next decoded frame(s) to `out`; false at the end of the stream.
    pub fn next_chunk(&mut self, out: &mut Vec<i16>) -> Result<bool, AudioError> {
        if let Some(first) = self.first.take() {
            out.extend_from_slice(&first);
            return Ok(true);
        }
        self.decode_next(out)
    }

    fn decode_next(&mut self, out: &mut Vec<i16>) -> Result<bool, AudioError> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymError::IoError(_)) | Err(SymError::ResetRequired) => return Ok(false),
                Err(e) => return Err(err(&self.path, e)),
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buf) => {
                    let spec = *buf.spec();
                    let channels = spec.channels.count();
                    if channels == 0 || buf.frames() == 0 {
                        continue;
                    }
                    if self.channels == 0 {
                        self.sample_rate = spec.rate;
                        self.channels = channels.min(2) as u16;
                    }
                    let sb = self
                        .scratch
                        .get_or_insert_with(|| SampleBuffer::new(buf.capacity() as u64, spec));
                    sb.copy_interleaved_ref(buf);
                    let s = sb.samples();
                    if channels <= 2 {
                        out.extend_from_slice(s);
                    } else {
                        for f in s.chunks_exact(channels) {
                            out.push(f[0]);
                            out.push(f[1]);
                        }
                    }
                    return Ok(true);
                }
                // A bad frame is skipped (the decoder resynchronises).
                Err(SymError::DecodeError(e)) => {
                    tracing::debug!(path = %self.path, error = e, "skipped a bad MP3 frame");
                }
                Err(e) => return Err(err(&self.path, e)),
            }
        }
    }
}
