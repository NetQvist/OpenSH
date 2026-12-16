//! Streaming decode for long files (music, long ambience), ADR 0018.
//!
//! A [`Pump`] decodes a file chunk by chunk into a wait-free ring of stereo `i16` samples;
//! the mixer's stream voices only read that ring, they never decode (audio-thread rule,
//! ADR 0010). [`spawn`] runs the pump on its own thread; tests drive [`Pump::step`] by hand.
//! Looping restarts the decoder at the end of the file and keeps pushing, so the ring holds
//! one continuous signal and the loop has no gap beyond what the file itself contains.

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

use crate::AudioError;
use crate::mp3::Mp3Reader;
use crate::pcm::{self, Encoding, PcmBuffer};

/// Seconds of decoded audio the ring holds by default (also the longest look-ahead the
/// game can use to start a cross-fade before a piece ends).
pub const DEFAULT_RING_SECONDS: f32 = 4.0;

/// Samples a step needs free in the ring before it decodes another chunk.
const MIN_FREE_SAMPLES: usize = 2048;

/// State shared between the pump, the mixer's stream voice and the game thread.
#[derive(Debug, Default)]
pub struct StreamShared {
    /// The decoder has pushed its last sample (never set for a looping stream).
    pub ended: AtomicBool,
    /// Frames the decoder has pushed into the ring.
    pub pushed_frames: AtomicU64,
    /// Blocks in which the mixer found the ring empty while the stream was running.
    pub underruns: AtomicU32,
    /// Frames the mixer has taken from the ring.
    pub consumed_frames: AtomicU64,
    /// Asks the decoder thread to stop.
    pub stop: AtomicBool,
}

/// A decoder producing stereo `i16` chunks.
pub trait PcmSource: Send {
    /// Sample rate of the produced audio.
    fn sample_rate(&self) -> u32;
    /// Appends the next chunk (interleaved stereo) to `out`; false at the end.
    fn next_chunk(&mut self, out: &mut Vec<i16>) -> Result<bool, AudioError>;
    /// Restarts at the beginning.
    fn rewind(&mut self) -> Result<(), AudioError>;
}

/// Appends interleaved `channels`-wide samples as stereo.
fn push_stereo(src: &[i16], channels: usize, out: &mut Vec<i16>) {
    match channels {
        1 => {
            for &s in src {
                out.push(s);
                out.push(s);
            }
        }
        2 => out.extend_from_slice(src),
        n => {
            for f in src.chunks_exact(n) {
                out.push(f[0]);
                out.push(f[1]);
            }
        }
    }
}

/// A fully decoded buffer as a source (WAV files, tests).
#[derive(Debug)]
pub struct BufferSource {
    buffer: Arc<PcmBuffer>,
    pos: usize,
}

impl BufferSource {
    /// Wraps a buffer.
    pub fn new(buffer: Arc<PcmBuffer>) -> BufferSource {
        BufferSource { buffer, pos: 0 }
    }
}

impl PcmSource for BufferSource {
    fn sample_rate(&self) -> u32 {
        self.buffer.sample_rate
    }

    fn next_chunk(&mut self, out: &mut Vec<i16>) -> Result<bool, AudioError> {
        let ch = self.buffer.channels.max(1) as usize;
        let total = self.buffer.frames();
        if self.pos >= total {
            return Ok(false);
        }
        let n = (total - self.pos).min(1024);
        push_stereo(
            &self.buffer.samples[self.pos * ch..(self.pos + n) * ch],
            ch,
            out,
        );
        self.pos += n;
        Ok(true)
    }

    fn rewind(&mut self) -> Result<(), AudioError> {
        self.pos = 0;
        Ok(())
    }
}

type VorbisReader = lewton::inside_ogg::OggStreamReader<Cursor<Arc<[u8]>>>;

struct VorbisSource {
    bytes: Arc<[u8]>,
    reader: VorbisReader,
    path: String,
}

impl VorbisSource {
    fn open(bytes: Arc<[u8]>, path: &str) -> Result<VorbisSource, AudioError> {
        let reader = Self::reader(&bytes, path)?;
        Ok(VorbisSource {
            bytes,
            reader,
            path: path.to_string(),
        })
    }

    fn reader(bytes: &Arc<[u8]>, path: &str) -> Result<VorbisReader, AudioError> {
        let reader =
            lewton::inside_ogg::OggStreamReader::new(Cursor::new(bytes.clone())).map_err(|e| {
                AudioError::Decode {
                    path: path.to_string(),
                    message: e.to_string(),
                }
            })?;
        if reader.ident_hdr.audio_channels == 0 || reader.ident_hdr.audio_sample_rate == 0 {
            return Err(AudioError::Decode {
                path: path.to_string(),
                message: "zero channels or sample rate".into(),
            });
        }
        Ok(reader)
    }
}

impl PcmSource for VorbisSource {
    fn sample_rate(&self) -> u32 {
        self.reader.ident_hdr.audio_sample_rate
    }

    fn next_chunk(&mut self, out: &mut Vec<i16>) -> Result<bool, AudioError> {
        let ch = self.reader.ident_hdr.audio_channels as usize;
        loop {
            match self.reader.read_dec_packet_itl() {
                Ok(Some(p)) if p.is_empty() => continue,
                Ok(Some(p)) => {
                    push_stereo(&p, ch, out);
                    return Ok(true);
                }
                Ok(None) => return Ok(false),
                Err(e) => {
                    return Err(AudioError::Decode {
                        path: self.path.clone(),
                        message: e.to_string(),
                    });
                }
            }
        }
    }

    fn rewind(&mut self) -> Result<(), AudioError> {
        self.reader = Self::reader(&self.bytes, &self.path)?;
        Ok(())
    }
}

struct Mp3Source {
    bytes: Arc<[u8]>,
    reader: Mp3Reader,
    path: String,
    scratch: Vec<i16>,
    /// A Vorbis file `lewton` refused, decoded by `symphonia` instead.
    vorbis: bool,
}

impl Mp3Source {
    fn open(bytes: Arc<[u8]>, path: &str, vorbis: bool) -> Result<Mp3Source, AudioError> {
        let reader = if vorbis {
            Mp3Reader::vorbis(bytes.clone(), path)?
        } else {
            Mp3Reader::new(bytes.clone(), path)?
        };
        Ok(Mp3Source {
            bytes,
            reader,
            path: path.to_string(),
            scratch: Vec::new(),
            vorbis,
        })
    }
}

impl PcmSource for Mp3Source {
    fn sample_rate(&self) -> u32 {
        self.reader.sample_rate
    }

    fn next_chunk(&mut self, out: &mut Vec<i16>) -> Result<bool, AudioError> {
        self.scratch.clear();
        if !self.reader.next_chunk(&mut self.scratch)? {
            return Ok(false);
        }
        push_stereo(&self.scratch, self.reader.channels as usize, out);
        Ok(true)
    }

    fn rewind(&mut self) -> Result<(), AudioError> {
        self.reader = if self.vorbis {
            Mp3Reader::vorbis(self.bytes.clone(), &self.path)?
        } else {
            Mp3Reader::new(self.bytes.clone(), &self.path)?
        };
        Ok(())
    }
}

/// Opens the right streaming decoder for a file's bytes (by magic).
pub fn open_source(bytes: Vec<u8>, path: &str) -> Result<Box<dyn PcmSource>, AudioError> {
    match pcm::sniff(&bytes) {
        Encoding::Ogg => {
            let bytes: Arc<[u8]> = Arc::from(bytes);
            match VorbisSource::open(bytes.clone(), path) {
                Ok(s) => Ok(Box::new(s)),
                // `lewton` refuses a few valid streams; `symphonia` takes them.
                Err(e) => Mp3Source::open(bytes, path, true)
                    .map(|s| Box::new(s) as Box<dyn PcmSource>)
                    .map_err(|_| e),
            }
        }
        Encoding::Mp3 => Ok(Box::new(Mp3Source::open(Arc::from(bytes), path, false)?)),
        // WAV has no frames to decode incrementally: decode once, then feed in chunks.
        Encoding::Wav => Ok(Box::new(BufferSource::new(Arc::new(pcm::decode_wav(
            &bytes, path,
        )?)))),
        Encoding::Unknown => Err(AudioError::Decode {
            path: path.to_string(),
            message: "not a WAV, Ogg or MP3 file".into(),
        }),
    }
}

/// What one [`Pump::step`] achieved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Samples were pushed; call again.
    Progress,
    /// The ring is full; wait for the mixer to drain it.
    Idle,
    /// The source is exhausted (and not looping) or failed.
    Ended,
}

/// Fills a ring from a source.
pub struct Pump {
    source: Box<dyn PcmSource>,
    producer: rtrb::Producer<i16>,
    shared: Arc<StreamShared>,
    looping: bool,
    chunk: Vec<i16>,
    chunk_pos: usize,
    produced: usize,
    done: bool,
}

impl std::fmt::Debug for Pump {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pump")
            .field("looping", &self.looping)
            .field("done", &self.done)
            .finish_non_exhaustive()
    }
}

impl Pump {
    /// Decodes and pushes until the ring is full or the source ends.
    pub fn step(&mut self) -> Step {
        if self.done {
            return Step::Ended;
        }
        let mut progress = false;
        loop {
            if self.chunk_pos < self.chunk.len() {
                let n = (self.chunk.len() - self.chunk_pos).min(self.free_slots()) & !1;
                if n == 0 {
                    return if progress { Step::Progress } else { Step::Idle };
                }
                if let Ok(w) = self.producer.write_chunk_uninit(n) {
                    w.fill_from_iter(
                        self.chunk[self.chunk_pos..self.chunk_pos + n]
                            .iter()
                            .copied(),
                    );
                    self.chunk_pos += n;
                    self.shared
                        .pushed_frames
                        .fetch_add(n as u64 / 2, Ordering::Release);
                    progress = true;
                }
                continue;
            }
            if self.free_slots() < MIN_FREE_SAMPLES {
                return if progress { Step::Progress } else { Step::Idle };
            }
            self.chunk.clear();
            self.chunk_pos = 0;
            match self.source.next_chunk(&mut self.chunk) {
                Ok(true) => self.produced += self.chunk.len(),
                Ok(false) if self.looping && self.produced > 0 => {
                    self.produced = 0;
                    if let Err(e) = self.source.rewind() {
                        tracing::warn!(error = %e, "stream cannot loop");
                        return self.finish();
                    }
                }
                Ok(false) => return self.finish(),
                Err(e) => {
                    tracing::warn!(error = %e, "stream decode failed; ending the stream");
                    return self.finish();
                }
            }
        }
    }

    fn finish(&mut self) -> Step {
        self.done = true;
        self.shared.ended.store(true, Ordering::Release);
        Step::Ended
    }

    /// Steps until at least `frames` frames are queued or the source ends.
    pub fn prime(&mut self, frames: usize) {
        while self.queued_frames() < frames {
            if self.step() != Step::Progress {
                break;
            }
        }
    }

    /// Free sample slots in the ring. `Producer::slots` only knows the consumer's position
    /// as of its last refresh; asking for a chunk larger than the ring refreshes it and
    /// reports the true number.
    fn free_slots(&mut self) -> usize {
        match self
            .producer
            .write_chunk_uninit(self.producer.buffer().capacity() + 1)
        {
            Err(rtrb::chunks::ChunkError::TooFewSlots(n)) => n,
            Ok(_) => 0,
        }
    }

    /// Frames in the ring: pushed minus taken by the mixer.
    pub fn queued_frames(&self) -> usize {
        let pushed = self.shared.pushed_frames.load(Ordering::Acquire);
        let taken = self.shared.consumed_frames.load(Ordering::Acquire);
        pushed.saturating_sub(taken) as usize
    }

    /// True when the consumer end is gone or a stop was requested.
    fn abandoned(&self) -> bool {
        self.producer.is_abandoned() || self.shared.stop.load(Ordering::Relaxed)
    }

    /// Fills the ring as far as it goes now, on the caller's thread (the offline backend's
    /// streams, `Audio::pump_streams`: filled before each render, a mix is the same every
    /// run). False once the pump is done: the source ended or the stream was dropped.
    pub fn fill(&mut self) -> bool {
        loop {
            match self.step() {
                Step::Progress => {}
                Step::Idle => return !self.abandoned(),
                Step::Ended => return false,
            }
        }
    }

    /// Runs on a thread until the source ends or the stream is dropped.
    pub fn run(mut self) {
        loop {
            match self.step() {
                Step::Progress => {}
                Step::Ended => return,
                Step::Idle => {
                    if self.abandoned() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(8));
                }
            }
            if self.abandoned() {
                return;
            }
        }
    }
}

/// The two ends of a stream before they are split between mixer and game.
#[derive(Debug)]
pub struct Stream {
    /// Producer side: step it by hand or run it on a thread ([`Pump::run`]).
    pub pump: Pump,
    /// Consumer side for the mixer.
    pub consumer: rtrb::Consumer<i16>,
    /// Shared counters.
    pub shared: Arc<StreamShared>,
    /// Source sample rate.
    pub sample_rate: u32,
}

/// Builds a stream from a source with a ring of `ring_seconds` of audio.
pub fn open(source: Box<dyn PcmSource>, looping: bool, ring_seconds: f32) -> Stream {
    let rate = source.sample_rate().max(1);
    let frames = ((ring_seconds.max(0.5) * rate as f32) as usize).max(MIN_FREE_SAMPLES);
    let (producer, consumer) = rtrb::RingBuffer::new(frames * 2);
    let shared = Arc::new(StreamShared::default());
    Stream {
        pump: Pump {
            source,
            producer,
            shared: shared.clone(),
            looping,
            chunk: Vec::new(),
            chunk_pos: 0,
            produced: 0,
            done: false,
        },
        consumer,
        shared,
        sample_rate: rate,
    }
}

/// Spawns the decoder thread for a pump.
pub fn spawn(pump: Pump) {
    let r = std::thread::Builder::new()
        .name("opensh-stream-decode".into())
        .spawn(move || {
            let _tag = opensh_memtrack::scope(opensh_memtrack::Tag::SOUND);
            pump.run()
        });
    if let Err(e) = r {
        tracing::warn!(error = %e, "cannot start a stream decoder thread");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(frames: usize, rate: u32) -> Arc<PcmBuffer> {
        Arc::new(PcmBuffer {
            sample_rate: rate,
            channels: 1,
            samples: (0..frames).map(|i| (i % 30000) as i16).collect(),
        })
    }

    fn drain(c: &mut rtrb::Consumer<i16>) -> Vec<i16> {
        let mut v = Vec::new();
        while let Ok(s) = c.pop() {
            v.push(s);
        }
        v
    }

    #[test]
    fn plays_a_source_once_and_reports_the_end() {
        let mut s = open(Box::new(BufferSource::new(ramp(5000, 8000))), false, 1.0);
        assert!(!s.shared.ended.load(Ordering::Acquire));
        while s.pump.step() == Step::Progress {}
        assert!(s.shared.ended.load(Ordering::Acquire));
        let v = drain(&mut s.consumer);
        assert_eq!(v.len(), 10_000, "mono is widened to stereo");
        assert_eq!(v[2 * 4999], 4999);
        assert_eq!(v[2 * 4999 + 1], 4999);
    }

    #[test]
    fn loops_without_a_gap() {
        let mut s = open(Box::new(BufferSource::new(ramp(3000, 8000))), true, 2.0);
        let mut got = Vec::new();
        for _ in 0..8 {
            s.pump.step();
            got.extend(drain(&mut s.consumer));
        }
        assert!(got.len() > 2 * 3000 * 2, "wrapped: {}", got.len());
        // One continuous signal: after sample 2999 comes 0 again, nothing in between.
        assert_eq!(got[2 * 2999], 2999);
        assert_eq!(got[2 * 3000], 0);
        assert!(!s.shared.ended.load(Ordering::Acquire));
    }

    #[test]
    fn full_ring_is_idle_until_drained() {
        let mut s = open(Box::new(BufferSource::new(ramp(200_000, 8000))), false, 1.0);
        while s.pump.step() == Step::Progress {}
        assert_eq!(s.pump.step(), Step::Idle);
        assert!(s.pump.queued_frames() >= 8000 - 4096);
        drain(&mut s.consumer);
        assert_eq!(s.pump.step(), Step::Progress);
    }

    #[test]
    fn empty_source_ends_even_when_looping() {
        let mut s = open(
            Box::new(BufferSource::new(Arc::new(PcmBuffer {
                sample_rate: 8000,
                channels: 2,
                samples: vec![],
            }))),
            true,
            1.0,
        );
        assert_eq!(s.pump.step(), Step::Ended);
    }
}
