//! Shared mesh buffers (`documentation/rendering/frame-survey.md`, proposal A (1)).
//!
//! Every uploaded mesh lives in a few large vertex and index buffers ("slabs"),
//! sub-allocated: a draw names its range (`first_index`, `base_vertex`) and the passes set
//! the vertex and index buffers only when the slab changes ([`BoundMesh`]), so most draws
//! are one command for wgpu to encode instead of three. A mesh larger than a slab gets a
//! buffer of its own.
//!
//! Vertex ranges start on a multiple of the vertex size (`base_vertex`) and, where the
//! morph pass writes vertices (storage buffers), of the storage offset alignment: a
//! morphed mesh is bound by its range. A freed range is reused only after the next
//! submission (writes to the old mesh still queued in the upload ring land first,
//! `frame_queue.rs`).

use std::ops::Range;

use crate::bounds::Aabb;
use crate::frame_queue::FrameQueue;
use crate::gpu::Vertex;

/// Size of a vertex slab (bytes).
const VERTEX_SLAB: u64 = 64 << 20;
/// Size of an index slab (bytes).
const INDEX_SLAB: u64 = 32 << 20;
const VERTEX_SIZE: u64 = std::mem::size_of::<Vertex>() as u64;

/// An uploaded mesh: its range in a vertex and an index slab.
#[derive(Debug)]
pub(crate) struct GpuMesh {
    /// The vertex slab (shared with other meshes).
    pub vertices: wgpu::Buffer,
    /// The index slab (shared with other meshes).
    pub indices: wgpu::Buffer,
    vertex_slab: u32,
    index_slab: u32,
    /// The first vertex's byte offset in [`Self::vertices`].
    pub vertex_offset: u64,
    pub vertex_count: u32,
    first_index: u32,
    pub index_count: u32,
    /// Object-space bounds (for the shadow casters' extent).
    pub bounds: Aabb,
}

impl GpuMesh {
    /// The mesh's vertex bytes in [`Self::vertices`].
    pub fn vertex_range(&self) -> Range<u64> {
        self.vertex_offset..self.vertex_offset + self.vertex_bytes()
    }

    pub fn vertex_bytes(&self) -> u64 {
        u64::from(self.vertex_count) * VERTEX_SIZE
    }

    /// The mesh's vertices as a binding (the morph pass writes them).
    pub fn vertex_binding(&self) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: &self.vertices,
            offset: self.vertex_offset,
            size: wgpu::BufferSize::new(self.vertex_bytes()),
        })
    }

    /// Records the mesh's draw with its own vertex and index buffer ranges (indices from
    /// 0: passes that read vertices by `vertex_index`, the motion vectors' morph).
    pub fn draw_alone(&self, pass: &mut wgpu::RenderPass<'_>, instances: Range<u32>) {
        pass.set_vertex_buffer(0, self.vertices.slice(self.vertex_range()));
        let first = u64::from(self.first_index) * 4;
        pass.set_index_buffer(
            self.indices
                .slice(first..first + u64::from(self.index_count) * 4),
            wgpu::IndexFormat::Uint32,
        );
        pass.draw_indexed(0..self.index_count, 0, instances);
    }
}

/// The slabs bound in a render pass (vertex slot 0, the index buffer): a draw sets them
/// only when its mesh lies in another slab. Make a new one for each pass, and after drawing
/// anything else into slot 0 or the index buffer.
#[derive(Debug, Default)]
pub(crate) struct BoundMesh {
    vertex: Option<u32>,
    index: Option<u32>,
}

impl BoundMesh {
    /// Records `mesh`'s draw into a render pass or a render bundle.
    pub fn draw<'a>(
        &mut self,
        pass: &mut impl wgpu::util::RenderEncoder<'a>,
        mesh: &GpuMesh,
        instances: Range<u32>,
    ) {
        if self.vertex != Some(mesh.vertex_slab) {
            pass.set_vertex_buffer(0, Some(mesh.vertices.slice(..)));
            self.vertex = Some(mesh.vertex_slab);
        }
        if self.index != Some(mesh.index_slab) {
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            self.index = Some(mesh.index_slab);
        }
        let base_vertex = (mesh.vertex_offset / VERTEX_SIZE) as i32;
        pass.draw_indexed(
            mesh.first_index..mesh.first_index + mesh.index_count,
            base_vertex,
            instances,
        );
    }
}

/// The mesh slabs and their free ranges.
#[derive(Debug)]
pub(crate) struct MeshPool {
    vertex_usage: wgpu::BufferUsages,
    /// Vertex ranges' alignment (bytes): the vertex size, and the storage offset alignment
    /// when vertices are storage (morphs).
    vertex_align: u64,
    vertex: Vec<Slab>,
    index: Vec<Slab>,
    /// Ranges freed and the submission count then: free again after the next submission.
    pending: Vec<(bool, u32, Range<u64>, u64)>,
    next_id: u32,
}

#[derive(Debug)]
struct Slab {
    id: u32,
    buffer: wgpu::Buffer,
    free: RangeAlloc,
}

impl MeshPool {
    /// `storage`: vertices are also storage buffers (the morph pass), their ranges aligned
    /// to `storage_align`.
    pub fn new(storage: bool, storage_align: u32) -> Self {
        let mut vertex_usage = wgpu::BufferUsages::VERTEX
            | wgpu::BufferUsages::COPY_DST
            // Read back by tests (`Renderer::read_mesh_vertices`).
            | wgpu::BufferUsages::COPY_SRC;
        let mut vertex_align = VERTEX_SIZE;
        if storage {
            vertex_usage |= wgpu::BufferUsages::STORAGE;
            vertex_align = lcm(VERTEX_SIZE, u64::from(storage_align.max(4)));
        }
        Self {
            vertex_usage,
            vertex_align,
            vertex: Vec::new(),
            index: Vec::new(),
            pending: Vec::new(),
            next_id: 0,
        }
    }

    /// Uploads a mesh into the slabs (a slab is made when none has room).
    pub fn add(
        &mut self,
        device: &wgpu::Device,
        queue: &FrameQueue,
        label: &str,
        vertices: &[Vertex],
        indices: &[u32],
        bounds: Aabb,
    ) -> GpuMesh {
        self.reclaim(queue.submissions());
        let vbytes: &[u8] = bytemuck::cast_slice(vertices);
        let ibytes: &[u8] = bytemuck::cast_slice(indices);
        // Zero-sized ranges still get a range of their own (one alignment unit).
        let (vi, voff) = self.alloc(
            device,
            true,
            label,
            vbytes.len().max(1) as u64,
            self.vertex_align,
        );
        let (ii, ioff) = self.alloc(device, false, label, ibytes.len().max(4) as u64, 4);
        // Mesh uploads go to the queue directly (not the upload ring, which would keep
        // chunks as large as the scene's meshes); a reused range is free only after the
        // ring's writes to it were submitted (`reclaim`).
        if !vbytes.is_empty() {
            queue.write_buffer_direct(&self.vertex[vi].buffer, voff, vbytes);
        }
        if !ibytes.is_empty() {
            queue.write_buffer_direct(&self.index[ii].buffer, ioff, ibytes);
        }
        GpuMesh {
            vertices: self.vertex[vi].buffer.clone(),
            indices: self.index[ii].buffer.clone(),
            vertex_slab: self.vertex[vi].id,
            index_slab: self.index[ii].id,
            vertex_offset: voff,
            vertex_count: vertices.len() as u32,
            first_index: (ioff / 4) as u32,
            index_count: indices.len() as u32,
            bounds,
        }
    }

    /// Frees a removed mesh's ranges (reused after the next submission).
    pub fn free(&mut self, mesh: &GpuMesh, queue: &FrameQueue) {
        let at = queue.submissions();
        let vsize = mesh.vertex_bytes().max(1);
        let isize = (u64::from(mesh.index_count) * 4).max(4);
        let first = u64::from(mesh.first_index) * 4;
        self.pending.push((
            true,
            mesh.vertex_slab,
            mesh.vertex_offset..mesh.vertex_offset + round_up(vsize, self.vertex_align),
            at,
        ));
        self.pending.push((
            false,
            mesh.index_slab,
            first..first + round_up(isize, 4),
            at,
        ));
    }

    fn reclaim(&mut self, submissions: u64) {
        let (vertex, index) = (&mut self.vertex, &mut self.index);
        self.pending.retain(|(is_vertex, id, range, at)| {
            if submissions <= *at {
                return true;
            }
            let slabs = if *is_vertex {
                &mut *vertex
            } else {
                &mut *index
            };
            if let Some(s) = slabs.iter_mut().find(|s| s.id == *id) {
                s.free.free(range.clone());
            }
            false
        });
    }

    fn alloc(
        &mut self,
        device: &wgpu::Device,
        vertex: bool,
        label: &str,
        size: u64,
        align: u64,
    ) -> (usize, u64) {
        let size = round_up(size, align);
        let slabs = if vertex {
            &mut self.vertex
        } else {
            &mut self.index
        };
        for (i, s) in slabs.iter_mut().enumerate() {
            if let Some(off) = s.free.alloc(size, align) {
                return (i, off);
            }
        }
        // A slab of the standard size, or one of the mesh's own size when larger.
        let standard = if vertex { VERTEX_SLAB } else { INDEX_SLAB };
        let slab_size = standard.max(size);
        let (usage, name) = if vertex {
            (self.vertex_usage, "mesh vertices")
        } else {
            (
                wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                "mesh indices",
            )
        };
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(if slab_size > standard { label } else { name }),
            size: slab_size,
            usage,
            mapped_at_creation: false,
        });
        let mut free = RangeAlloc::new(slab_size);
        let off = free.alloc(size, align).expect("a new slab fits the mesh");
        slabs.push(Slab {
            id: self.next_id,
            buffer,
            free,
        });
        self.next_id += 1;
        (slabs.len() - 1, off)
    }
}

fn round_up(v: u64, align: u64) -> u64 {
    v.div_ceil(align) * align
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn lcm(a: u64, b: u64) -> u64 {
    a / gcd(a, b) * b
}

/// First-fit allocator over `0..size`: free ranges sorted by start, neighbours merged.
#[derive(Debug)]
struct RangeAlloc {
    free: Vec<Range<u64>>,
}

impl RangeAlloc {
    fn new(size: u64) -> Self {
        Self {
            free: std::iter::once(0..size).collect(),
        }
    }

    /// A range of `size` bytes starting on a multiple of `align`.
    fn alloc(&mut self, size: u64, align: u64) -> Option<u64> {
        let i = self
            .free
            .iter()
            .position(|r| round_up(r.start, align) + size <= r.end)?;
        let r = self.free[i].clone();
        let start = round_up(r.start, align);
        let end = start + size;
        match (r.start < start, end < r.end) {
            (false, false) => {
                self.free.remove(i);
            }
            (false, true) => self.free[i].start = end,
            (true, false) => self.free[i].end = start,
            (true, true) => {
                self.free[i].end = start;
                self.free.insert(i + 1, end..r.end);
            }
        }
        Some(start)
    }

    fn free(&mut self, range: Range<u64>) {
        let i = self.free.partition_point(|r| r.start < range.start);
        self.free.insert(i, range);
        // Merge with the following and the preceding range.
        if i + 1 < self.free.len() && self.free[i].end == self.free[i + 1].start {
            self.free[i].end = self.free[i + 1].end;
            self.free.remove(i + 1);
        }
        if i > 0 && self.free[i - 1].end == self.free[i].start {
            self.free[i - 1].end = self.free[i].end;
            self.free.remove(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_aligned_reused_and_merged() {
        let mut a = RangeAlloc::new(1000);
        assert_eq!(a.alloc(40, 40), Some(0));
        assert_eq!(a.alloc(30, 40), Some(40));
        assert_eq!(a.alloc(40, 40), Some(80));
        a.free(40..70);
        // The gap (40..80) is too small for 50 bytes.
        assert_eq!(a.alloc(50, 10), Some(120));
        a.free(0..40);
        a.free(80..120);
        a.free(120..170);
        assert_eq!((a.free.len(), a.free[0].clone()), (1, 0..1000));
        assert_eq!(a.alloc(1000, 4), Some(0));
        assert_eq!(a.alloc(4, 4), None);
    }

    #[test]
    fn vertex_alignment_keeps_base_vertex_whole() {
        assert_eq!(lcm(VERTEX_SIZE, 256), 1280);
        assert_eq!(lcm(VERTEX_SIZE, 4), VERTEX_SIZE);
    }
}
