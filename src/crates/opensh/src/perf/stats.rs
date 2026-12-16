use super::*;

/// A fixed-capacity ring buffer; the oldest entry is overwritten when full.
#[derive(Debug, Clone)]
pub struct Ring<T> {
    pub(super) items: Vec<T>,
    pub(super) capacity: usize,
    /// Next write position once full.
    pub(super) head: usize,
}

impl<T: Copy> Ring<T> {
    /// An empty ring for `capacity` (at least 1) entries.
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            items: Vec::with_capacity(capacity),
            capacity,
            head: 0,
        }
    }

    /// Adds an entry.
    pub fn push(&mut self, item: T) {
        if self.items.len() < self.capacity {
            self.items.push(item);
        } else {
            self.items[self.head] = item;
            self.head = (self.head + 1) % self.capacity;
        }
    }

    /// Entries held.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// No entries.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The entries, newest first.
    pub fn newest(&self) -> impl Iterator<Item = T> + '_ {
        // Before `head`: the newest (written since the last wrap); from it: older ones.
        let (newer, older) = self.items.split_at(self.head);
        newer.iter().rev().chain(older.iter().rev()).copied()
    }
}

/// Mean, 95th percentile and worst of some values.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Summary {
    /// Values.
    pub count: usize,
    /// Mean.
    pub mean: f32,
    /// 95th percentile (nearest rank).
    pub p95: f32,
    /// Largest.
    pub max: f32,
}

/// The [`Summary`] of `values` (all zero when empty).
pub fn summarize(values: impl IntoIterator<Item = f32>) -> Summary {
    let mut v: Vec<f32> = values.into_iter().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return Summary::default();
    }
    v.sort_by(f32::total_cmp);
    let n = v.len();
    let rank = (n * 95).div_ceil(100).clamp(1, n);
    Summary {
        count: n,
        mean: v.iter().sum::<f32>() / n as f32,
        p95: v[rank - 1],
        max: v[n - 1],
    }
}

/// One frame's measurements (times in ms).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sample {
    /// Seconds since the overlay started at the frame's start.
    pub at: f64,
    /// Start to start of the previous frame (what the player sees).
    pub interval: f32,
    /// CPU time of the frame on the main thread.
    pub cpu: f32,
    /// Per [`Stage`] (indexed by the enum's order).
    pub stages: [f32; STAGES],
    /// Waiting for the swap-chain image, recording, submitting and presenting.
    pub acquire: f32,
    /// Recording the main view (renderer's `cpu_micros`).
    pub encode: f32,
    /// Submitting and presenting.
    pub present: f32,
    /// The submission alone (part of [`Self::present`]).
    pub submit: f32,
    /// Finishing the command encoder (part of [`Self::present`], before the submission).
    pub finish: f32,
    /// Heap allocations on the main thread in the frame (`memtrack` builds; zero
    /// otherwise).
    pub allocs: u32,
    /// Their kilobytes.
    pub alloc_kb: f32,
    /// The allocations per [`Stage`].
    pub stage_allocs: [u32; STAGES],
    /// wgpu's work in the frame (`spans` builds; zero otherwise).
    pub wgpu: WgpuWork,
}

/// wgpu's work in a frame, counted from its profiling spans in `spans` builds
/// ([`spans::Totals`]; all zero in other builds).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WgpuWork {
    /// Queued writes (each a new staging buffer).
    pub writes: u32,
    /// Buffers created.
    pub buffers: u32,
    /// Textures created.
    pub textures: u32,
    /// Bind groups created.
    pub bind_groups: u32,
    /// Pipelines created.
    pub pipelines: u32,
    /// Shader modules created.
    pub shaders: u32,
    /// Time creating them, ms.
    pub create_ms: f32,
    /// The device's maintenance, ms.
    pub maintain_ms: f32,
}

impl WgpuWork {
    /// This frame's totals so far (and starts the next frame's).
    pub(super) fn take() -> Self {
        #[cfg(feature = "spans")]
        {
            let t = spans::take();
            Self {
                writes: t.writes,
                buffers: t.buffers,
                textures: t.textures,
                bind_groups: t.bind_groups,
                pipelines: t.pipelines,
                shaders: t.shaders,
                create_ms: t.create_ms,
                maintain_ms: t.maintain_ms,
            }
        }
        #[cfg(not(feature = "spans"))]
        Self::default()
    }
}
