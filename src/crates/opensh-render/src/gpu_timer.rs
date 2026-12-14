//! GPU time per pass of the main frame from timestamp queries (`documentation/rendering/gpu.md`,
//! "GPU timing"; the game's performance overlay).
//!
//! Needs the device features `TIMESTAMP_QUERY` and `TIMESTAMP_QUERY_INSIDE_ENCODERS`
//! (requested when the adapter has both); without them [`GpuTimer::enable`] reports `false`
//! and nothing is recorded. Off by default: a frame then writes no query. When on, the
//! frame graph writes a timestamp before the first pass and after each pass
//! ([`GpuTimer::mark`]), resolves them into one of [`SLOTS`] readback buffers and maps it
//! after the submission; a later frame reads it without waiting ([`GpuTimer::collect`]),
//! so the times shown are a frame or two old. A frame finding no free buffer is not timed.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

/// The passes timed, in frame-graph order (`Renderer::encode_frame`).
pub const PASSES: [&str; 10] = [
    "shadow", "reflect", "forward", "effects", "precip", "exposure", "bloom", "ui", "tonemap",
    "compose",
];

/// Timestamps per frame: one before the first pass, one after each.
const QUERIES: u32 = PASSES.len() as u32 + 1;
/// Readback buffers in flight.
const SLOTS: usize = 3;
const FREE: u8 = 0;
const MAPPING: u8 = 1;
const READY: u8 = 2;

/// GPU time of one frame's passes, ms (in [`PASSES`] order).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GpuTimes {
    /// Per pass.
    pub passes: [f32; PASSES.len()],
    /// First timestamp to last.
    pub total: f32,
}

#[derive(Debug)]
struct Slot {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
}

#[derive(Debug)]
struct Queries {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    slots: Vec<Slot>,
    /// Nanoseconds per tick.
    period: f32,
}

/// The timer (see the module documentation).
#[derive(Debug, Default)]
pub(crate) struct GpuTimer {
    queries: Option<Queries>,
    /// The slot this frame resolves into (between `begin` and `after_submit`).
    current: Option<usize>,
    latest: Option<GpuTimes>,
}

const BYTES: u64 = QUERIES as u64 * 8;

impl GpuTimer {
    /// The device has what the timer needs.
    pub fn supported(device: &wgpu::Device) -> bool {
        device.features().contains(
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS,
        )
    }

    /// Turns timing on or off; `false` when asked on but unsupported.
    pub fn enable(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, on: bool) -> bool {
        if !on {
            self.queries = None;
            self.current = None;
            self.latest = None;
            return true;
        }
        if self.queries.is_some() {
            return true;
        }
        if !Self::supported(device) {
            return false;
        }
        let set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("gpu timer"),
            ty: wgpu::QueryType::Timestamp,
            count: QUERIES,
        });
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("gpu timer resolve"),
            size: BYTES,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let slots = (0..SLOTS)
            .map(|_| Slot {
                buffer: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("gpu timer readback"),
                    size: BYTES,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                state: Arc::new(AtomicU8::new(FREE)),
            })
            .collect();
        self.queries = Some(Queries {
            set,
            resolve,
            slots,
            period: queue.get_timestamp_period(),
        });
        true
    }

    /// Timing is on.
    pub fn enabled(&self) -> bool {
        self.queries.is_some()
    }

    /// The newest frame's times.
    pub fn latest(&self) -> Option<GpuTimes> {
        self.latest
    }

    /// Reads the buffers that are ready (without waiting) and starts a frame: true if this
    /// frame is timed (a free buffer was found).
    pub fn begin(&mut self, device: &wgpu::Device) -> bool {
        self.current = None;
        let Some(q) = &self.queries else {
            return false;
        };
        let _ = device.poll(wgpu::PollType::Poll);
        for slot in &q.slots {
            if slot.state.load(Ordering::Acquire) != READY {
                continue;
            }
            if let Ok(view) = slot.buffer.get_mapped_range(..) {
                let ticks: Vec<u64> = view
                    .chunks_exact(8)
                    .map(|c| u64::from_le_bytes(c.try_into().unwrap_or_default()))
                    .collect();
                drop(view);
                self.latest = Some(times(&ticks, q.period));
            }
            slot.buffer.unmap();
            slot.state.store(FREE, Ordering::Release);
        }
        self.current = q
            .slots
            .iter()
            .position(|s| s.state.load(Ordering::Acquire) == FREE);
        self.current.is_some()
    }

    /// Writes timestamp `index` (0 before the first pass, `i + 1` after pass `i`).
    pub fn mark(&self, encoder: &mut wgpu::CommandEncoder, index: u32) {
        if let (Some(q), Some(_)) = (&self.queries, self.current) {
            encoder.write_timestamp(&q.set, index);
        }
    }

    /// Resolves this frame's timestamps into its buffer (after the last pass).
    pub fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        if let (Some(q), Some(i)) = (&self.queries, self.current) {
            encoder.resolve_query_set(&q.set, 0..QUERIES, &q.resolve, 0);
            encoder.copy_buffer_to_buffer(&q.resolve, 0, &q.slots[i].buffer, 0, BYTES);
        }
    }

    /// Maps this frame's buffer once its commands are submitted.
    pub fn after_submit(&mut self) {
        let (Some(q), Some(i)) = (&self.queries, self.current.take()) else {
            return;
        };
        let slot = &q.slots[i];
        slot.state.store(MAPPING, Ordering::Release);
        let state = Arc::clone(&slot.state);
        slot.buffer.map_async(wgpu::MapMode::Read, .., move |r| {
            state.store(if r.is_ok() { READY } else { FREE }, Ordering::Release);
        });
    }
}

/// Pass times (ms) from the raw timestamps; a pass whose stamps go backwards counts 0.
fn times(ticks: &[u64], period: f32) -> GpuTimes {
    let ms = |a: u64, b: u64| b.saturating_sub(a) as f64 * f64::from(period) / 1e6;
    let mut out = GpuTimes::default();
    for (i, p) in out.passes.iter_mut().enumerate() {
        if let (Some(&a), Some(&b)) = (ticks.get(i), ticks.get(i + 1)) {
            *p = ms(a, b) as f32;
        }
    }
    if let (Some(&a), Some(&b)) = (ticks.first(), ticks.get(QUERIES as usize - 1)) {
        out.total = ms(a, b) as f32;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pass_times_from_ticks() {
        // 1 tick = 2 ns: 1e6 ticks = 2 ms.
        let ticks = [
            0, 1_000_000, 1_500_000, 1_500_000, 1_400_000, 2_000_000, 2_000_000, 2_000_000,
            2_500_000, 2_500_000, 2_500_000,
        ];
        let t = times(&ticks, 2.0);
        assert_eq!(t.passes[0], 2.0);
        assert_eq!(t.passes[1], 1.0);
        assert_eq!(t.passes[2], 0.0);
        // Backwards: 0, not a wrap-around.
        assert_eq!(t.passes[3], 0.0);
        assert!((t.passes[4] - 1.2).abs() < 1e-6);
        assert_eq!(t.total, 5.0);
    }
}
