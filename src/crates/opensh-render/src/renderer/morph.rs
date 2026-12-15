//! Vertex morphs on the GPU (`documentation/rendering/animation.md`, "Vertex morphs"):
//! a morph's frames live in storage buffers ([`Renderer::add_morph`]); a target binds them
//! to an uploaded mesh with a vertex map ([`Renderer::bind_morph`]); the caller sets each
//! target's pose ([`Renderer::pose_morph`]) and [`Renderer::apply_morphs`] blends the poses
//! that changed into the meshes' vertex buffers in one compute submission
//! (`shaders/morph.wgsl`), ahead of the frame that draws them. Every pass then draws the
//! posed mesh as it is. Without compute shaders morphing is off: meshes keep their rest
//! shape.
//!
//! For the motion vectors (`documentation/rendering/temporal.md`) each morphed mesh keeps
//! the positions it had before the first blend since the last frame in a buffer of its own
//! ([`Morphs::previous`]); the meshes blended since the last frame are
//! [`Morphs::take_posed`]. A mesh not blended since the last frame has not changed shape.

use wgpu::util::DeviceExt;

use super::{MeshHandle, Renderer};
use crate::bounds::Aabb;
use crate::handle::{Handle, Slots};

/// Marker kind for morph handles.
#[derive(Debug)]
pub enum MorphKind {}
/// Marker kind for morph target handles.
#[derive(Debug)]
pub enum MorphTargetKind {}
/// An uploaded morph ([`Renderer::add_morph`]).
pub type MorphHandle = Handle<MorphKind>;
/// A morph bound to a mesh ([`Renderer::bind_morph`]).
pub type MorphTarget = Handle<MorphTargetKind>;

/// A morph's frames for the GPU (engine frame).
#[derive(Debug, Clone, PartialEq)]
pub struct MorphDesc {
    /// Stored positions per frame.
    pub positions: u32,
    /// Per frame: offset (xyz, w unused) and step (xyz, w unused) of the quantisation.
    pub headers: Vec<[f32; 8]>,
    /// Per frame and stored position two words: `x | y << 16` and `z | n << 16` with `n`
    /// the normal's octahedron code (two signed bytes, x then y).
    pub words: Vec<u32>,
    /// Bounds over every frame (object space).
    pub bounds: Aabb,
}

impl MorphDesc {
    /// Number of frames.
    pub fn frames(&self) -> usize {
        self.headers.len()
    }

    /// Whether the sizes agree.
    fn valid(&self) -> bool {
        self.positions > 0
            && !self.headers.is_empty()
            && self.words.len() == self.headers.len() * self.positions as usize * 2
    }
}

/// A morph's pose: two frames and the weight of the second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MorphPoseDesc {
    /// First frame.
    pub a: u32,
    /// Second frame.
    pub b: u32,
    /// Weight of `b` (0..1).
    pub weight: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct MorphParams {
    frame_a: u32,
    frame_b: u32,
    weight: f32,
    vertex_count: u32,
    stored: u32,
    /// 1: copy the positions about to be replaced into the previous-positions buffer (the
    /// first blend since the last frame).
    keep_previous: u32,
    pad: [u32; 2],
}

#[derive(Debug)]
struct GpuMorph {
    headers: wgpu::Buffer,
    words: wgpu::Buffer,
    positions: u32,
    frames: u32,
    bounds: Aabb,
    bytes: u64,
    /// Holders of a shared morph ([`Renderer::share_morph`]) and its key.
    refs: u32,
    key: Option<u64>,
}

#[derive(Debug)]
struct GpuTarget {
    morph: MorphHandle,
    mesh: MeshHandle,
    params: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    vertex_count: u32,
    /// The pose last written into the mesh, and the one to write.
    written: Option<MorphPoseDesc>,
    wanted: Option<MorphPoseDesc>,
}

/// The renderer's morphs, their targets and the blend pipeline (made on first use).
#[derive(Debug, Default)]
pub(crate) struct Morphs {
    morphs: Slots<MorphKind, GpuMorph>,
    targets: Slots<MorphTargetKind, GpuTarget>,
    /// Shared morphs by key ([`Renderer::share_morph`]).
    shared: std::collections::HashMap<u64, MorphHandle>,
    /// The target that last blended into each mesh (several targets may share a mesh:
    /// one per clip of a figure's body).
    writers: std::collections::HashMap<MeshHandle, MorphTarget>,
    pipeline: Option<(wgpu::ComputePipeline, wgpu::BindGroupLayout)>,
    /// Targets blended by the last [`Renderer::apply_morphs`].
    pub(crate) last_dispatches: usize,
    /// Per morphed mesh, its positions before the first blend since the last frame
    /// (`vec4` per vertex), for the motion vectors.
    previous: std::collections::HashMap<MeshHandle, wgpu::Buffer>,
    /// The meshes blended since the last frame.
    posed: std::collections::HashSet<MeshHandle>,
}

impl Morphs {
    /// Frees a mesh's previous positions once no target blends into it.
    fn forget_mesh_if_unbound(&mut self, mesh: MeshHandle) {
        if !self.targets.values().any(|t| t.mesh == mesh) {
            self.previous.remove(&mesh);
            self.posed.remove(&mesh);
            self.writers.remove(&mesh);
        }
    }

    /// A morphed mesh's positions before its blends since the last frame.
    pub(crate) fn previous(&self, mesh: MeshHandle) -> Option<&wgpu::Buffer> {
        self.previous.get(&mesh)
    }

    /// The meshes blended since the last frame.
    pub(crate) fn posed(&self) -> &std::collections::HashSet<MeshHandle> {
        &self.posed
    }

    /// The meshes blended since the last frame (and starts the next frame's set).
    pub(crate) fn take_posed(&mut self) -> std::collections::HashSet<MeshHandle> {
        std::mem::take(&mut self.posed)
    }
}

/// Whether a device can morph: compute shaders and five storage buffers per stage.
pub(crate) fn supported(adapter: &wgpu::Adapter, device: &wgpu::Device) -> bool {
    adapter
        .get_downlevel_capabilities()
        .flags
        .contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
        && device.limits().max_storage_buffers_per_shader_stage >= 5
}

fn pipeline(device: &wgpu::Device) -> (wgpu::ComputePipeline, wgpu::BindGroupLayout) {
    let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let read = wgpu::BufferBindingType::Storage { read_only: true };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("morph"),
        entries: &[
            entry(0, wgpu::BufferBindingType::Uniform),
            entry(1, read),
            entry(2, read),
            entry(3, read),
            entry(4, wgpu::BufferBindingType::Storage { read_only: false }),
            entry(5, wgpu::BufferBindingType::Storage { read_only: false }),
        ],
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("morph"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/morph.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("morph"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("morph"),
        layout: Some(&pipeline_layout),
        module: &shader,
        entry_point: Some("cs_main"),
        compilation_options: Default::default(),
        cache: None,
    });
    (pipeline, layout)
}

impl Renderer {
    /// Whether this device morphs meshes (else they keep their rest shape).
    pub fn morphs_supported(&self) -> bool {
        supported(&self.ctx.adapter, &self.ctx.device)
    }

    /// Uploads a morph's frames; `None` when its sizes disagree or the device cannot
    /// morph.
    pub fn add_morph(&mut self, desc: &MorphDesc) -> Option<MorphHandle> {
        if !desc.valid() || !self.morphs_supported() {
            return None;
        }
        let device = &self.ctx.device;
        let usage = wgpu::BufferUsages::STORAGE;
        let headers = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("morph headers"),
            contents: bytemuck::cast_slice(&desc.headers),
            usage,
        });
        let words = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("morph frames"),
            contents: bytemuck::cast_slice(&desc.words),
            usage,
        });
        let bytes = (desc.headers.len() * 32 + desc.words.len() * 4) as u64;
        Some(self.morphs.morphs.insert(GpuMorph {
            headers,
            words,
            positions: desc.positions,
            frames: desc.headers.len() as u32,
            bounds: desc.bounds,
            bytes,
            refs: 1,
            key: None,
        }))
    }

    /// The morph uploaded under `key` (made by `make` the first time): models showing the
    /// same frames share one upload, each holding it until its [`Self::remove_morph`].
    /// The key must stay unique while a holder lives (the frames' address).
    pub fn share_morph(
        &mut self,
        key: u64,
        make: impl FnOnce() -> MorphDesc,
    ) -> Option<MorphHandle> {
        if let Some(&h) = self.morphs.shared.get(&key)
            && let Some(m) = self.morphs.morphs.get_mut(h)
        {
            m.refs += 1;
            return Some(h);
        }
        let h = self.add_morph(&make())?;
        if let Some(m) = self.morphs.morphs.get_mut(h) {
            m.key = Some(key);
        }
        self.morphs.shared.insert(key, h);
        Some(h)
    }

    /// Binds a morph to an uploaded mesh: `vertex_map` gives each of the mesh's vertices
    /// its stored position. The mesh's bounds grow to the morph's. `None` for stale
    /// handles, a mesh shared between scenes, a map that does not fit the mesh or names a
    /// missing position.
    pub fn bind_morph(
        &mut self,
        morph: MorphHandle,
        mesh: MeshHandle,
        vertex_map: &[u32],
    ) -> Option<MorphTarget> {
        // A mesh shared between scenes is never written (`SceneDesc::shared_meshes`).
        if self.mesh_shares.contains(mesh) {
            return None;
        }
        let m = self.morphs.morphs.get(morph)?;
        let gpu = self.meshes.get_mut(mesh)?;
        let floats = gpu.vertex_bytes() / 4;
        if vertex_map.is_empty()
            || floats != vertex_map.len() as u64 * 10
            || vertex_map.iter().any(|&v| v >= m.positions)
            || !gpu.vertices.usage().contains(wgpu::BufferUsages::STORAGE)
        {
            return None;
        }
        gpu.bounds = gpu.bounds.union(m.bounds);
        let device = &self.ctx.device;
        let previous = self.morphs.previous.entry(mesh).or_insert_with(|| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("morph previous positions"),
                size: vertex_map.len() as u64 * 16,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            })
        });
        let (_, layout) = self.morphs.pipeline.get_or_insert_with(|| pipeline(device));
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("morph params"),
            size: std::mem::size_of::<MorphParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let map = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("morph vertex map"),
            contents: bytemuck::cast_slice(vertex_map),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("morph"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: m.headers.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: m.words.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: map.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: gpu.vertex_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: previous.as_entire_binding(),
                },
            ],
        });
        Some(self.morphs.targets.insert(GpuTarget {
            morph,
            mesh,
            params,
            bind_group,
            vertex_count: vertex_map.len() as u32,
            written: None,
            wanted: None,
        }))
    }

    /// Sets a target's pose for the next [`Self::apply_morphs`] (frames past the morph's
    /// last are clamped). Setting the pose already written does nothing; `false` for a
    /// stale handle.
    pub fn pose_morph(&mut self, target: MorphTarget, pose: MorphPoseDesc) -> bool {
        let Some(t) = self.morphs.targets.get_mut(target) else {
            return false;
        };
        let frames = self.morphs.morphs.get(t.morph).map_or(1, |m| m.frames);
        let last = frames.saturating_sub(1);
        let pose = MorphPoseDesc {
            a: pose.a.min(last),
            b: pose.b.min(last),
            weight: if pose.weight.is_finite() {
                pose.weight.clamp(0.0, 1.0)
            } else {
                0.0
            },
        };
        let current = self.morphs.writers.get(&t.mesh) == Some(&target);
        t.wanted = (!current || t.written != Some(pose)).then_some(pose);
        true
    }

    /// Blends every target whose pose changed into its mesh (one compute submission,
    /// before the frame that draws them); returns how many.
    pub fn apply_morphs(&mut self) -> usize {
        let Some((pipeline, _)) = &self.morphs.pipeline else {
            self.morphs.last_dispatches = 0;
            return 0;
        };
        let mut encoder = None;
        let mut count = 0;
        let writers = &mut self.morphs.writers;
        let posed = &mut self.morphs.posed;
        for (h, t) in self.morphs.targets.iter_mut() {
            let Some(pose) = t.wanted.take() else {
                continue;
            };
            // A target whose mesh or morph is gone stays as it was.
            let Some(m) = self.morphs.morphs.get(t.morph) else {
                continue;
            };
            if self.meshes.get(t.mesh).is_none() {
                continue;
            }
            let params = MorphParams {
                frame_a: pose.a,
                frame_b: pose.b,
                weight: pose.weight,
                vertex_count: t.vertex_count,
                stored: m.positions,
                keep_previous: u32::from(posed.insert(t.mesh)),
                pad: [0; 2],
            };
            self.ctx
                .queue
                .write_buffer(&t.params, 0, bytemuck::bytes_of(&params));
            let enc = encoder.get_or_insert_with(|| {
                self.ctx
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("morph"),
                    })
            });
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("morph"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &t.bind_group, &[]);
                pass.dispatch_workgroups(t.vertex_count.div_ceil(64), 1, 1);
            }
            t.written = Some(pose);
            writers.insert(t.mesh, h);
            count += 1;
        }
        if let Some(enc) = encoder {
            self.ctx.queue.submit([enc.finish()]);
        }
        self.morphs.last_dispatches = count;
        count
    }

    /// Frees a target (its mesh keeps the shape last blended); `false` for a stale handle.
    pub fn unbind_morph(&mut self, target: MorphTarget) -> bool {
        let Some(t) = self.morphs.targets.remove(target) else {
            return false;
        };
        self.morphs.forget_mesh_if_unbound(t.mesh);
        true
    }

    /// Lets go of a morph: a shared one ([`Self::share_morph`]) is freed with its last
    /// holder; freeing it frees every target bound to it. `false` for a stale handle.
    pub fn remove_morph(&mut self, morph: MorphHandle) -> bool {
        let Some(m) = self.morphs.morphs.get_mut(morph) else {
            return false;
        };
        if m.refs > 1 {
            m.refs -= 1;
            return true;
        }
        if let Some(m) = self.morphs.morphs.remove(morph)
            && let Some(k) = m.key
        {
            self.morphs.shared.remove(&k);
        }
        let gone: Vec<MorphTarget> = self
            .morphs
            .targets
            .iter()
            .filter(|(_, t)| t.morph == morph)
            .map(|(h, _)| h)
            .collect();
        for h in gone {
            if let Some(t) = self.morphs.targets.remove(h) {
                self.morphs.forget_mesh_if_unbound(t.mesh);
            }
        }
        true
    }

    /// GPU bytes of the uploaded morph frames.
    pub fn morph_bytes(&self) -> u64 {
        self.morphs.morphs.values().map(|m| m.bytes).sum()
    }
}

impl Renderer {
    /// A mesh's vertices read back (position, normal, uv0, uv1 per vertex: ten floats;
    /// blocking; tests and tools, never in the frame path).
    pub fn read_mesh_vertices(&self, mesh: MeshHandle) -> Result<Vec<f32>, crate::RenderError> {
        let err = |e: &dyn std::fmt::Display| crate::RenderError::Readback(e.to_string());
        let gpu = self
            .meshes
            .get(mesh)
            .ok_or_else(|| err(&"stale mesh handle"))?;
        let device = &self.ctx.device;
        let size = gpu.vertex_bytes();
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mesh readback"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&gpu.vertices, gpu.vertex_offset, &staging, 0, size);
        self.ctx.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        staging.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| err(&e))?;
        rx.recv().map_err(|e| err(&e))?.map_err(|e| err(&e))?;
        let out = {
            let data = staging.get_mapped_range(..).map_err(|e| err(&e))?;
            bytemuck::cast_slice::<u8, f32>(&data).to_vec()
        };
        staging.unmap();
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use glam::{Vec2, Vec3};
    use opensh_assets::morph::{MeshMorph, MorphData, MorphFrame, MorphPose};
    use opensh_assets::{MeshAsset, Submesh};

    use super::*;
    use crate::import::{morph_desc, morph_vertex_map, submesh_data};
    use crate::{RenderError, RendererOptions};

    /// A 3 × 3 grid of stored positions whose 2 × 2 quads are two submeshes with
    /// vertices of their own (the column between them stored once, built twice), and a
    /// morph that lifts and tilts it over three frames.
    fn grid() -> (Arc<MeshAsset>, MeshMorph) {
        let stored: Vec<Vec3> = (0..9)
            .map(|i| Vec3::new((i % 3) as f32, (i / 3) as f32, 0.0))
            .collect();
        let mut built = MeshAsset::default();
        let mut remap = Vec::new();
        for (m, columns) in [[0u32, 1], [1, 2]].iter().enumerate() {
            let first = built.positions.len() as u32;
            for y in 0..3u32 {
                for &x in columns {
                    let s = y * 3 + x;
                    remap.push(s);
                    built.positions.push(stored[s as usize]);
                    built.normals.push(Vec3::Z);
                    built.uv0.push(Vec2::new(x as f32, y as f32));
                }
            }
            let start = built.indices.len() as u32;
            for y in 0..2u32 {
                let i = first + y * 2;
                built.indices.extend([i, i + 1, i + 3, i, i + 3, i + 2]);
            }
            built.submeshes.push(Submesh {
                material: m,
                first_index: start,
                index_count: built.indices.len() as u32 - start,
            });
        }
        built.bounds = (Vec3::ZERO, Vec3::new(2.0, 2.0, 0.0));
        let frame = |k: f32| {
            let p: Vec<Vec3> = stored
                .iter()
                .map(|p| Vec3::new(p.x, p.y, (p.x * 3.0 + p.y) * 0.05 * k))
                .collect();
            let n: Vec<Vec3> = p
                .iter()
                .map(|_| Vec3::new(-0.15 * k, -0.05 * k, 1.0).normalize())
                .collect();
            MorphFrame::quantise(&p, &n).expect("frame")
        };
        let frames = vec![frame(0.0), frame(1.0), frame(2.0), frame(0.0)];
        let data = MorphData {
            keys: vec![(0.0, 0), (0.5, 1), (1.0, 2)],
            frames,
            bounds: (Vec3::ZERO, Vec3::new(2.0, 2.0, 0.7)),
            stored_frames: 3,
        };
        let morph = MeshMorph {
            name: "grid".into(),
            data: Arc::new(data),
            remap: remap.into(),
        };
        (Arc::new(built), morph)
    }

    /// The grid with frames that slide it along x (0, 0.4, 0.8 m).
    fn sliding_grid() -> (Arc<MeshAsset>, MeshMorph) {
        let (built, morph) = grid();
        let frame = |k: f32| {
            let p: Vec<Vec3> = (0..9)
                .map(|i| Vec3::new((i % 3) as f32 + 0.4 * k, (i / 3) as f32, 0.0))
                .collect();
            MorphFrame::quantise(&p, &[Vec3::Z; 9]).expect("frame")
        };
        let data = MorphData {
            keys: vec![(0.0, 0), (0.5, 1), (1.0, 2)],
            frames: vec![frame(0.0), frame(1.0), frame(2.0)],
            bounds: (Vec3::ZERO, Vec3::new(2.8, 2.0, 0.0)),
            stored_frames: 3,
        };
        (
            built,
            MeshMorph {
                data: Arc::new(data),
                ..morph
            },
        )
    }

    /// Motion blur (from the motion vectors) follows a morph's vertices: a pose change
    /// blurs, an unchanged pose (the previous positions equal the current) stays sharp.
    #[test]
    fn gpu_morph_motion_reaches_the_motion_vectors() {
        let mut r = match Renderer::new(RendererOptions::default()) {
            Ok(r) => r,
            Err(RenderError::NoAdapter(why)) => {
                eprintln!("skipping GPU test: {why}");
                return;
            }
            Err(e) => panic!("renderer setup failed: {e}"),
        };
        if !r.morphs_supported() {
            eprintln!("skipping GPU test: no compute shaders");
            return;
        }
        r.set_exposure_settings(crate::exposure::ExposureSettings::MANUAL);
        let (built, morph) = sliding_grid();
        let handle = r.add_morph(&morph_desc(&morph.data)).expect("morph");
        let material = r
            .add_material(&crate::MaterialDesc::default())
            .expect("material");
        let mut targets = Vec::new();
        let mut instances = Vec::new();
        for sub in 0..built.submeshes.len() {
            let data = submesh_data(&built, sub, "grid").expect("submesh");
            let mesh = r.add_mesh(&data).expect("mesh");
            let map = morph_vertex_map(&built, sub, &morph.remap).expect("map");
            targets.push(r.bind_morph(handle, mesh, &map).expect("target"));
            instances.push(crate::DrawInstance {
                mesh,
                material,
                transform: glam::Mat4::IDENTITY,
            });
        }
        let frame = crate::FrameDesc {
            camera: crate::camera::Camera::look_at(
                Vec3::new(1.4, 1.0, 3.0),
                Vec3::new(1.4, 1.0, 0.0),
                0.8,
                0.1,
                100.0,
            ),
            lighting: crate::Lighting::default(),
            instances: &instances,
            delta_time: None,
        };
        let shoot = |r: &mut Renderer, k: u32| {
            for &t in &targets {
                r.pose_morph(
                    t,
                    MorphPoseDesc {
                        a: k,
                        b: k,
                        weight: 0.0,
                    },
                );
            }
            r.apply_morphs();
            r.render_image(&frame, 96, 64).expect("frame")
        };
        let mad = |a: &crate::RgbaImage, b: &crate::RgbaImage| {
            let sum: u64 = a
                .pixels
                .iter()
                .zip(&b.pixels)
                .map(|(x, y)| u64::from(x.abs_diff(*y)))
                .sum();
            sum as f64 / a.pixels.len() as f64
        };
        r.set_graphics(crate::GraphicsSettings {
            motion_blur: 1.0,
            ..Default::default()
        });
        shoot(&mut r, 0);
        let still = shoot(&mut r, 0);
        let moved = shoot(&mut r, 2);
        let settled = shoot(&mut r, 2);
        r.set_graphics(crate::GraphicsSettings::default());
        let sharp = shoot(&mut r, 2);
        // Without the morph's motion the slid frame would equal the settled one (the
        // instances did not move); the streak stays within the grid's outline, so the
        // difference is its edges.
        let blurred = mad(&moved, &settled);
        let rest = mad(&settled, &sharp);
        // `rest`: only the compose pass's rounding (its 8-bit source) against the direct
        // frame.
        assert!(blurred > 0.15, "the slide blurs: {blurred}");
        assert!(
            rest < blurred / 3.0,
            "an unchanged pose stays sharp: {rest} {blurred}"
        );
        assert!(mad(&still, &settled) > 1.0, "the poses differ");
    }

    #[test]
    fn gpu_morph_matches_the_cpu_reference() {
        let mut r = match Renderer::new(RendererOptions::default()) {
            Ok(r) => r,
            Err(RenderError::NoAdapter(why)) => {
                eprintln!("skipping GPU test: {why}");
                return;
            }
            Err(e) => panic!("renderer setup failed: {e}"),
        };
        if !r.morphs_supported() {
            eprintln!("skipping GPU test: no compute shaders");
            return;
        }
        let (built, morph) = grid();
        let morph_handle = r.add_morph(&morph_desc(&morph.data)).expect("morph");
        let mut targets = Vec::new();
        for sub in 0..built.submeshes.len() {
            let data = submesh_data(&built, sub, "grid").expect("submesh");
            let mesh = r.add_mesh(&data).expect("mesh");
            let map = morph_vertex_map(&built, sub, &morph.remap).expect("map");
            assert_eq!(map.len(), data.positions.len());
            let t = r.bind_morph(morph_handle, mesh, &map).expect("target");
            targets.push((t, mesh, data));
        }
        assert!(targets.len() > 1, "two submeshes");
        let (cpu_positions, cpu_normals) = morph.sample(morph.pose_at(0.7));
        let pose = morph.pose_at(0.7);
        for &(t, _, _) in &targets {
            assert!(r.pose_morph(
                t,
                MorphPoseDesc {
                    a: pose.a,
                    b: pose.b,
                    weight: pose.weight
                }
            ));
        }
        assert_eq!(r.apply_morphs(), targets.len());
        // The same pose again blends nothing.
        for &(t, _, _) in &targets {
            r.pose_morph(
                t,
                MorphPoseDesc {
                    a: pose.a,
                    b: pose.b,
                    weight: pose.weight,
                },
            );
        }
        assert_eq!(r.apply_morphs(), 0);
        for (sub, (_, mesh, data)) in targets.iter().enumerate() {
            let v = r.read_mesh_vertices(*mesh).expect("readback");
            // Built vertex of each scene vertex, through the same compaction.
            let tagged = MeshAsset {
                positions: (0..built.positions.len())
                    .map(|i| Vec3::new(i as f32, 0.0, 0.0))
                    .collect(),
                ..(*built).clone()
            };
            let order = submesh_data(&tagged, sub, "t").expect("tagged");
            for (k, p) in order.positions.iter().enumerate() {
                let b = p.x as usize;
                let gpu_p = Vec3::new(v[k * 10], v[k * 10 + 1], v[k * 10 + 2]);
                let gpu_n = Vec3::new(v[k * 10 + 3], v[k * 10 + 4], v[k * 10 + 5]);
                assert!(
                    (gpu_p - cpu_positions[b]).length() < 1e-5,
                    "{gpu_p} {}",
                    cpu_positions[b]
                );
                assert!(
                    (gpu_n - cpu_normals[b]).length() < 1e-4,
                    "{gpu_n} {}",
                    cpu_normals[b]
                );
                // UVs untouched.
                assert_eq!([v[k * 10 + 6], v[k * 10 + 7]], data.uv0[k].to_array());
            }
        }
        // The rest pose puts the stored mesh back.
        for &(t, _, _) in &targets {
            let rest = morph.rest();
            r.pose_morph(
                t,
                MorphPoseDesc {
                    a: rest.a,
                    b: rest.b,
                    weight: 0.0,
                },
            );
        }
        r.apply_morphs();
        let v = r.read_mesh_vertices(targets[0].1).expect("readback");
        for (k, p) in targets[0].2.positions.iter().enumerate() {
            let back = Vec3::new(v[k * 10], v[k * 10 + 1], v[k * 10 + 2]);
            // Within the 16-bit quantisation over the frame's 2 m.
            assert!((back - *p).length() < 1e-4, "{back} {p}");
        }
        assert_eq!(MorphPose::frame(3), morph.rest());
        assert!(r.remove_morph(morph_handle));
        assert!(!r.pose_morph(
            targets[0].0,
            MorphPoseDesc {
                a: 0,
                b: 0,
                weight: 0.0
            }
        ));
    }
}
