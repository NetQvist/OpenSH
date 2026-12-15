//! The renderer's queue: buffer writes through one upload ring
//! (`documentation/rendering/frame-survey.md`, proposal F).
//!
//! `wgpu::Queue::write_buffer` makes a staging buffer per call (create, map, copy; freed by
//! the device's next maintenance): 17–44 writes a frame cost about 0.15 ms and 170
//! allocations. [`FrameQueue::write_buffer`] writes into a [`wgpu::util::StagingBelt`]
//! instead (mapped chunks reused from frame to frame) and records the copies into an
//! uploads encoder that [`FrameQueue::submit`] submits ahead of the given command buffers:
//! the same order as the queue's own writes (every write lands before the next
//! submission's commands, the later of two writes to the same bytes last).
//!
//! [`FrameQueue::write_uniform`] also skips a write equal to the last one into the same
//! bytes (uniform blocks most frames repeat); only for buffers nothing but the CPU writes.
//!
//! Every buffer write of the renderer goes through here (mixing the queue's own writes
//! and the ring's for one buffer would reorder them); textures are written through the
//! queue (`Deref`).

use std::collections::HashMap;
use std::sync::Mutex;

/// The ring's chunk size: the frame's writes (uniforms, instances, particles, interface
/// quads) fit in one or two; a larger write gets a chunk of its own.
const CHUNK: wgpu::BufferAddress = 1 << 20;

/// Most entries [`FrameQueue::write_uniform`] remembers (cleared beyond: buffers made
/// again leave entries behind).
const UNIFORM_MEMORY: usize = 512;

/// The renderer's `wgpu::Queue` with its writes through an upload ring.
#[derive(Debug)]
pub struct FrameQueue {
    queue: wgpu::Queue,
    uploads: Mutex<Uploads>,
}

#[derive(Debug)]
struct Uploads {
    device: wgpu::Device,
    belt: wgpu::util::StagingBelt,
    /// The copies of the writes since the last submission.
    encoder: Option<wgpu::CommandEncoder>,
    /// The last bytes written by [`FrameQueue::write_uniform`] per buffer and offset.
    uniforms: HashMap<(wgpu::Buffer, wgpu::BufferAddress), Vec<u8>>,
}

impl std::ops::Deref for FrameQueue {
    type Target = wgpu::Queue;

    fn deref(&self) -> &wgpu::Queue {
        &self.queue
    }
}

impl FrameQueue {
    pub(crate) fn new(device: &wgpu::Device, queue: wgpu::Queue) -> Self {
        Self {
            queue,
            uploads: Mutex::new(Uploads {
                device: device.clone(),
                belt: wgpu::util::StagingBelt::new(device.clone(), CHUNK),
                encoder: None,
                uniforms: HashMap::new(),
            }),
        }
    }

    fn uploads(&self) -> std::sync::MutexGuard<'_, Uploads> {
        self.uploads.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Writes `data` into `buffer` at `offset` before the next submission's commands (as
    /// `wgpu::Queue::write_buffer`; `offset` and the length multiples of 4).
    pub fn write_buffer(&self, buffer: &wgpu::Buffer, offset: wgpu::BufferAddress, data: &[u8]) {
        self.uploads().write(buffer, offset, data);
    }

    /// [`Self::write_buffer`] unless `data` equals the bytes last written here into
    /// `buffer` at `offset`: for buffers only the CPU writes (uniform blocks).
    pub fn write_uniform(&self, buffer: &wgpu::Buffer, offset: wgpu::BufferAddress, data: &[u8]) {
        let mut u = self.uploads();
        let key = (buffer.clone(), offset);
        match u.uniforms.get_mut(&key) {
            Some(last) if last.as_slice() == data => return,
            // The last bytes' allocation reused.
            Some(last) => {
                last.clear();
                last.extend_from_slice(data);
            }
            None => {
                if u.uniforms.len() >= UNIFORM_MEMORY {
                    u.uniforms.clear();
                }
                u.uniforms.insert(key, data.to_vec());
            }
        }
        u.write(buffer, offset, data);
    }

    /// Submits the writes since the last submission, then `commands`.
    pub fn submit<I: IntoIterator<Item = wgpu::CommandBuffer>>(
        &self,
        commands: I,
    ) -> Option<wgpu::SubmissionIndex> {
        let mut u = self.uploads();
        match u.encoder.take() {
            Some(encoder) => {
                u.belt.finish();
                let index = self
                    .queue
                    .submit(std::iter::once(encoder.finish()).chain(commands));
                u.belt.recall();
                index
            }
            None => self.queue.submit(commands),
        }
    }
}

impl Uploads {
    fn write(&mut self, buffer: &wgpu::Buffer, offset: wgpu::BufferAddress, data: &[u8]) {
        let Some(size) = wgpu::BufferSize::new(data.len() as u64) else {
            return;
        };
        let device = &self.device;
        let encoder = self.encoder.get_or_insert_with(|| {
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame uploads"),
            })
        });
        self.belt
            .write_buffer(encoder, buffer, offset, size)
            .copy_from_slice(data);
    }
}
