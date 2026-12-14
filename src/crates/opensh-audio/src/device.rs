//! Real output through `cpal` (WASAPI on Windows, ALSA/PulseAudio/PipeWire on Linux;
//! ADR 0018). The mixer moves into the device callback, which runs on the driver's
//! high-priority audio thread.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

use crate::AudioError;
use crate::mixer::{Mixer, MixerLink, MixerSettings};

/// Largest device period rendered in one step; longer callbacks are split.
const SCRATCH_FRAMES: usize = 8192;

/// An open output stream. Keep it alive while sound should play; dropping it stops output.
/// Not necessarily `Send` (platform streams may be tied to their thread): keep it on the
/// thread that opened it.
pub struct DeviceOutput {
    _stream: cpal::Stream,
    /// Output sample rate.
    pub sample_rate: u32,
    /// Output channels.
    pub channels: u16,
    /// Requested device period in frames, if the device accepted a fixed size.
    pub buffer_frames: Option<u32>,
    /// Device name as reported by the host.
    pub device_name: String,
    /// Sample format of the stream.
    pub sample_format: String,
}

impl std::fmt::Debug for DeviceOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceOutput")
            .field("sample_rate", &self.sample_rate)
            .field("channels", &self.channels)
            .field("buffer_frames", &self.buffer_frames)
            .field("device_name", &self.device_name)
            .field("sample_format", &self.sample_format)
            .finish()
    }
}

/// Opens the default output device and starts a mixer on it. `buffer_frames` requests a
/// fixed period (lower latency); if the device refuses, its default period is used.
pub(crate) fn open(
    settings: MixerSettings,
    buffer_frames: Option<u32>,
) -> Result<(DeviceOutput, MixerLink), AudioError> {
    let dev_err = |e: &dyn std::fmt::Display| AudioError::Device(e.to_string());
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| AudioError::Device("no default output device".into()))?;
    let device_name = device
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|_| "unknown".into());
    let supported = device.default_output_config().map_err(|e| dev_err(&e))?;
    let format = supported.sample_format();
    let base: cpal::StreamConfig = supported.config();
    let rate = base.sample_rate;
    let channels = base.channels;

    let mut attempts = Vec::new();
    if let Some(n) = buffer_frames {
        attempts.push(cpal::BufferSize::Fixed(n));
    }
    attempts.push(cpal::BufferSize::Default);
    let mut last_err = None;
    for size in attempts {
        let config = cpal::StreamConfig {
            buffer_size: size,
            ..base
        };
        let (mixer, link) = Mixer::new(MixerSettings {
            sample_rate: rate,
            ..settings
        });
        let stream = match format {
            SampleFormat::F32 => build::<f32>(&device, config, mixer),
            SampleFormat::I16 => build::<i16>(&device, config, mixer),
            SampleFormat::U16 => build::<u16>(&device, config, mixer),
            SampleFormat::I32 => build::<i32>(&device, config, mixer),
            SampleFormat::F64 => build::<f64>(&device, config, mixer),
            other => {
                return Err(AudioError::Device(format!(
                    "unsupported sample format {other}"
                )));
            }
        };
        match stream {
            Ok(stream) => {
                stream.play().map_err(|e| dev_err(&e))?;
                tracing::info!(
                    device = %device_name, rate, channels, ?size, %format,
                    "audio output started"
                );
                let fixed = match size {
                    cpal::BufferSize::Fixed(n) => Some(n),
                    cpal::BufferSize::Default => None,
                };
                return Ok((
                    DeviceOutput {
                        _stream: stream,
                        sample_rate: rate,
                        channels,
                        buffer_frames: fixed,
                        device_name,
                        sample_format: format.to_string(),
                    },
                    link,
                ));
            }
            Err(e) => {
                tracing::debug!(error = %e, ?size, "output stream configuration refused");
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| AudioError::Device("no stream configuration".into())))
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut mixer: Mixer,
) -> Result<cpal::Stream, AudioError>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    let mut scratch = vec![0.0f32; SCRATCH_FRAMES * channels];
    device
        .build_output_stream::<T, _, _>(
            config,
            move |data: &mut [T], _info| {
                let started = std::time::Instant::now();
                for chunk in data.chunks_mut(SCRATCH_FRAMES * channels) {
                    let tmp = &mut scratch[..chunk.len()];
                    mixer.render(tmp, channels);
                    for (o, s) in chunk.iter_mut().zip(tmp.iter()) {
                        *o = T::from_sample(*s);
                    }
                }
                cost::add(started.elapsed(), data.len() / channels.max(1));
            },
            |e| tracing::warn!(error = %e, "audio output error"),
            None,
        )
        .map_err(|e| AudioError::Device(e.to_string()))
}

/// The device callback's cost (mixing and conversion), for the load benchmark
/// (`opensh::bench`): time spent and frames rendered since the start; two relaxed atomic adds
/// per callback.
pub mod cost {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    static NS: AtomicU64 = AtomicU64::new(0);
    static FRAMES: AtomicU64 = AtomicU64::new(0);

    pub(super) fn add(d: Duration, frames: usize) {
        NS.fetch_add(d.as_nanos() as u64, Ordering::Relaxed);
        FRAMES.fetch_add(frames as u64, Ordering::Relaxed);
    }

    /// Time in the device callback and frames it rendered, since the start.
    pub fn total() -> (Duration, u64) {
        (
            Duration::from_nanos(NS.load(Ordering::Relaxed)),
            FRAMES.load(Ordering::Relaxed),
        )
    }
}
