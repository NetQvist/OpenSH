//! Terrain pass (`documentation/rendering/terrain.md`, "Terrain"): the caller's height tiles, drawn
//! inside the forward pass after opaque and masked geometry and before the ocean (same MSAA
//! targets and depth buffer), one draw per visible tile.
//!
//! Per tile a vertex buffer (grid + skirt), one shared index buffer per grid size, and one
//! instance record per frame with the tile's offset from the camera-relative origin
//! (computed in `f64`), its morph range, terrain types and texture phase. Shading
//! (`shaders/terrain.wgsl`): ground layers by height and slope per terrain type, the detail
//! texture, sun with shadows, hemispheric ambient, aerial perspective, water below the sea.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3, Mat4, Vec3, Vec4};
use opensh_core::color::srgb_u8_to_linear;
use wgpu::util::DeviceExt;

use super::{DEPTH_FORMAT, HDR_FORMAT, uniform_entry};
use crate::camera::Camera;
use crate::mipmap;
use crate::ocean::MAP_RADIUS;
use crate::renderer::FrameStats;
use crate::scene::{ColorSpace, SceneError};
use crate::terrain::{
    MAX_LAYER_SIZE, MAX_TERRAIN_TYPES, PreparedTerrainLook, TerrainFrame, TerrainLook,
    TerrainSettings, TerrainTileDesc, grid_indices, skirt_vertices, texture_phase,
};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct TerrainVertex {
    /// Local x, height, local z, coarse height.
    pos: [f32; 4],
    /// Normal, skirt flag (1 = lowered skirt copy).
    normal: [f32; 4],
    attr: [u8; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct TileInstance {
    /// Offset of vertex (0, 0) from the local origin (x, y, z); vertex spacing.
    offset: [f32; 4],
    /// Morph start, end (camera distance), type 0, type 1.
    morph: [f32; 4],
    /// Texture phase of the macro period at the origin (x, z), skirt depth, unused.
    phase: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct TerrainUniforms {
    /// Per type: low, plain, slope layer, unused.
    types: [[u32; 4]; MAX_TERRAIN_TYPES],
    /// Per type and slot (low, plain, slope): tint rgb.
    tints: [[f32; 4]; MAX_TERRAIN_TYPES * 3],
    /// x: macro period (m), y: ground repeats per macro period, z: detail repeats per ground
    /// repeat, w: detail layer (−1 = none).
    texturing: [f32; 4],
    /// x: low max height, y: slope start, z: slope end, w: 1 / mean detail value.
    rules: [f32; 4],
    /// x: curvature 1/2R (0 = off), y: morph on, z: micro detail, w: type count.
    params: [f32; 4],
}

/// Ground repeats per macro (variation) period.
const MACRO_REPEATS: f64 = 8.0;

#[derive(Debug)]
struct GpuTile {
    vertices: wgpu::Buffer,
    side: u32,
    origin: DVec2,
    spacing: f32,
    types: [u8; 2],
    morph: [f32; 2],
    min_height: f32,
    max_height: f32,
}

#[derive(Debug)]
struct Layers {
    bind_group: wgpu::BindGroup,
}

#[derive(Debug)]
pub(crate) struct TerrainPass {
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    module: wgpu::ShaderModule,
    pipeline: wgpu::RenderPipeline,
    /// The reflection pass's variant (`pass::reflection`): one sample, cut at the sea, no
    /// aerial perspective or fog.
    reflection_pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    sampler: wgpu::Sampler,
    layers: Layers,
    look: TerrainUniforms,
    settings: TerrainSettings,
    tiles: HashMap<u64, GpuTile>,
    indices: HashMap<u32, (wgpu::Buffer, u32)>,
    frame: Option<(DVec3, Vec<u64>)>,
    instance_buffer: wgpu::Buffer,
    /// (tile id, instance index) drawn this frame.
    draws: Vec<(u64, u32)>,
}

impl TerrainPass {
    /// Remakes the main view's pipeline for an MSAA count (the reflection's has one sample).
    pub fn set_samples(&mut self, device: &wgpu::Device, samples: u32) {
        self.pipeline = terrain_pipeline(
            device,
            &self.pipeline_layout,
            &self.module,
            "terrain",
            samples,
            0.0,
        );
    }

    pub fn new(
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain"),
            entries: &[
                uniform_entry(0, both),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                super::sampler_entry(2),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("terrain.wgsl"),
            source: wgpu::ShaderSource::Wgsl(with_frame!("atmosphere.wgsl", "terrain.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain"),
            bind_group_layouts: &[Some(frame_layout), Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = terrain_pipeline(device, &pipeline_layout, &module, "terrain", samples, 0.0);
        let reflection_pipeline = terrain_pipeline(
            device,
            &pipeline_layout,
            &module,
            "terrain reflection",
            1,
            1.0,
        );
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain uniforms"),
            size: std::mem::size_of::<TerrainUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("terrain"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let look = TerrainLook::default()
            .prepare()
            .expect("the default terrain look is valid");
        let (layers, uniforms_data) =
            Self::build_look(device, queue, &layout, &uniforms, &sampler, &look);
        let mut pass = TerrainPass {
            layout,
            pipeline_layout,
            module,
            pipeline,
            reflection_pipeline,
            uniforms,
            sampler,
            layers,
            look: uniforms_data,
            settings: TerrainSettings::default(),
            tiles: HashMap::new(),
            indices: HashMap::new(),
            frame: None,
            instance_buffer: Self::instance_buffer(device, 64),
            draws: Vec::new(),
        };
        pass.write_uniforms(queue);
        pass
    }

    fn instance_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain instances"),
            size: capacity * std::mem::size_of::<TileInstance>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub fn settings(&self) -> TerrainSettings {
        self.settings
    }

    pub fn set_settings(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        settings: TerrainSettings,
    ) {
        self.settings = settings.sanitized();
        self.write_uniforms(queue);
    }

    fn write_uniforms(&mut self, queue: &crate::frame_queue::FrameQueue) {
        let s = self.settings;
        self.look.params[0] = if s.curvature {
            (0.5 / MAP_RADIUS) as f32
        } else {
            0.0
        };
        self.look.params[1] = if s.morph { 1.0 } else { 0.0 };
        self.look.params[2] = s.micro_detail;
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(&self.look));
    }

    /// Uploads the texture layers and type table.
    pub fn set_look(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        look: &TerrainLook,
    ) -> Result<(), SceneError> {
        self.set_prepared_look(device, queue, &look.prepare()?);
        Ok(())
    }

    /// [`Self::set_look`] with the layers prepared already ([`TerrainLook::prepare`]).
    pub fn set_prepared_look(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        prepared: &PreparedTerrainLook,
    ) {
        let (layers, data) = Self::build_look(
            device,
            queue,
            &self.layout,
            &self.uniforms,
            &self.sampler,
            prepared,
        );
        self.layers = layers;
        let params = self.look.params;
        self.look = data;
        self.look.params[..3].copy_from_slice(&params[..3]);
        self.write_uniforms(queue);
    }

    fn build_look(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        uniforms: &wgpu::Buffer,
        sampler: &wgpu::Sampler,
        prepared: &PreparedTerrainLook,
    ) -> (Layers, TerrainUniforms) {
        let (look, size) = (&prepared.look, prepared.size);
        let levels = mipmap::mip_count(size, size);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain layers"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: prepared.levels.len() as u32,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let detail_mean = prepared.detail_mean;
        for (layer, chain) in prepared.levels.iter().enumerate() {
            for (level, m) in chain.iter().enumerate() {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: level as u32,
                        origin: wgpu::Origin3d {
                            x: 0,
                            y: 0,
                            z: layer as u32,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    &m.pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(m.width * 4),
                        rows_per_image: Some(m.height),
                    },
                    wgpu::Extent3d {
                        width: m.width,
                        height: m.height,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("terrain"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        let mut u = TerrainUniforms::zeroed();
        let count = look.types.len().min(MAX_TERRAIN_TYPES);
        for (i, t) in look.types.iter().take(count).enumerate() {
            u.types[i] = [t.low, t.plain, t.slope, 0];
            for (slot, tint) in t.tints.iter().enumerate() {
                u.tints[i * 3 + slot] = [tint[0], tint[1], tint[2], 1.0];
            }
        }
        let ground = 1000.0 / f64::from(look.tiles_per_km.max(0.01));
        u.texturing = [
            (ground * MACRO_REPEATS) as f32,
            MACRO_REPEATS as f32,
            look.detail_factor.round().max(1.0),
            look.detail.map_or(-1.0, |d| d as f32),
        ];
        u.rules = [
            look.low_max_height,
            look.slope_start,
            look.slope_end.max(look.slope_start + 1e-3),
            1.0 / detail_mean,
        ];
        u.params[3] = count as f32;
        (Layers { bind_group }, u)
    }

    /// Uploads (or replaces) a tile.
    pub fn add_tile(
        &mut self,
        device: &wgpu::Device,
        desc: &TerrainTileDesc<'_>,
    ) -> Result<(), SceneError> {
        desc.validate()?;
        let side = desc.side;
        let n = (side * side) as usize;
        let ring = skirt_vertices(side);
        let mut vertices = Vec::with_capacity(n + ring.len());
        for k in 0..n {
            let (i, j) = (k as u32 % side, k as u32 / side);
            let n3 = desc.normals[k];
            vertices.push(TerrainVertex {
                pos: [
                    i as f32 * desc.spacing,
                    desc.heights[k],
                    j as f32 * desc.spacing,
                    desc.coarse[k],
                ],
                normal: [n3[0], n3[1], n3[2], 0.0],
                attr: desc.attributes[k],
            });
        }
        for &k in &ring {
            let mut v = vertices[k as usize];
            v.normal[3] = 1.0;
            vertices.push(v);
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("terrain tile"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        self.indices.entry(side).or_insert_with(|| {
            let idx = grid_indices(side);
            let b = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("terrain grid indices"),
                contents: bytemuck::cast_slice(&idx),
                usage: wgpu::BufferUsages::INDEX,
            });
            (b, idx.len() as u32)
        });
        let (min_height, max_height) = desc
            .heights
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        self.tiles.insert(
            desc.id,
            GpuTile {
                vertices: buffer,
                side,
                origin: desc.origin,
                spacing: desc.spacing,
                types: desc.types,
                morph: desc.morph,
                min_height,
                max_height,
            },
        );
        Ok(())
    }

    pub fn remove_tile(&mut self, id: u64) -> bool {
        self.tiles.remove(&id).is_some()
    }

    pub fn clear_tiles(&mut self) {
        self.tiles.clear();
    }

    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    pub fn set_frame(&mut self, frame: Option<&TerrainFrame<'_>>) {
        self.frame = frame.map(|f| (f.origin, f.tiles.to_vec()));
    }

    /// Culls the frame's tiles against the view and writes their instance records. Returns
    /// whether anything is drawn.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        camera: &Camera,
        aspect: f32,
    ) -> bool {
        self.draws.clear();
        let Some((origin, ids)) = &self.frame else {
            return false;
        };
        let view_proj = camera.view_projection(aspect);
        let curvature = f64::from(self.look.params[0]);
        let skirt = self.settings.skirt;
        let mut instances = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some(t) = self.tiles.get(&id) else {
                continue;
            };
            let size = f64::from(t.spacing) * f64::from(t.side - 1);
            let offset = DVec3::new(t.origin.x - origin.x, -origin.y, t.origin.y - origin.z);
            // Bounds in the local frame, lowered by the curvature at the far corner.
            let lo = offset.as_vec3() + Vec3::new(0.0, t.min_height - skirt * t.spacing, 0.0);
            let hi = offset.as_vec3() + Vec3::new(size as f32, t.max_height, size as f32);
            let far = {
                let c = camera.position;
                let dx = (c.x - lo.x).abs().max((c.x - hi.x).abs());
                let dz = (c.z - lo.z).abs().max((c.z - hi.z).abs());
                f64::from(dx * dx + dz * dz) * curvature
            };
            if !box_visible(&view_proj, lo - Vec3::Y * far as f32, hi) {
                continue;
            }
            let phase = texture_phase(t.origin, f64::from(self.look.texturing[0]));
            instances.push(TileInstance {
                offset: [offset.x as f32, offset.y as f32, offset.z as f32, t.spacing],
                morph: [
                    t.morph[0],
                    t.morph[1].max(t.morph[0] + 1.0),
                    f32::from(t.types[0]),
                    f32::from(t.types[1]),
                ],
                phase: [phase[0], phase[1], skirt * t.spacing, 0.0],
            });
            self.draws.push((id, instances.len() as u32 - 1));
        }
        if instances.is_empty() {
            return false;
        }
        let needed = (instances.len() * std::mem::size_of::<TileInstance>()) as u64;
        if needed > self.instance_buffer.size() {
            self.instance_buffer =
                Self::instance_buffer(device, (instances.len() as u64).next_power_of_two());
        }
        queue.write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(&instances));
        true
    }

    /// Draws the tiles prepared for the view into the open reflection pass (its mirrored
    /// view sees about what the view sees); returns the draw calls.
    pub fn draw_reflection(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        let mut stats = FrameStats::default();
        self.draw_with(pass, &self.reflection_pipeline, &mut stats);
        stats.draw_calls
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, stats: &mut FrameStats) {
        self.draw_with(pass, &self.pipeline, stats);
    }

    fn draw_with(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        stats: &mut FrameStats,
    ) {
        if self.draws.is_empty() {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, &self.layers.bind_group, &[]);
        pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
        let mut bound_side = None;
        for &(id, instance) in &self.draws {
            let t = &self.tiles[&id];
            let (indices, count) = &self.indices[&t.side];
            if bound_side != Some(t.side) {
                pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                bound_side = Some(t.side);
            }
            pass.set_vertex_buffer(0, t.vertices.slice(..));
            pass.draw_indexed(0..*count, 0, instance..instance + 1);
            stats.draw_calls += 1;
            stats.triangles += u64::from(*count / 3);
            stats.terrain_triangles += u64::from(*count / 3);
            stats.terrain_tiles += 1;
        }
    }
}

/// False if the box lies entirely outside one clip plane (reverse-Z: depth in 0..=w).
fn box_visible(view_proj: &Mat4, lo: Vec3, hi: Vec3) -> bool {
    let corners: [Vec4; 8] = std::array::from_fn(|i| {
        let p = Vec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        );
        *view_proj * p.extend(1.0)
    });
    let outside = |f: &dyn Fn(&Vec4) -> bool| corners.iter().all(f);
    !(outside(&|c| c.x < -c.w)
        || outside(&|c| c.x > c.w)
        || outside(&|c| c.y < -c.w)
        || outside(&|c| c.y > c.w)
        || outside(&|c| c.z > c.w))
}

/// A terrain pipeline: `samples` MSAA, `reflection` 1 for the reflection pass's variant.
fn terrain_pipeline(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    label: &str,
    samples: u32,
    reflection: f64,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TerrainVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4, 1 => Float32x4, 2 => Unorm8x4
                    ],
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TileInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        3 => Float32x4, 4 => Float32x4, 5 => Float32x4
                    ],
                }),
            ],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            // Skirts and the underside (seen from under water) need both sides.
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &[("REFLECTION", reflection)],
                ..Default::default()
            },
            targets: &[Some(HDR_FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl TerrainLook {
    /// Validates the look, resamples its layers to their common size and makes their mip
    /// chains: the CPU half of [`TerrainPass::set_look`], for any thread.
    pub fn prepare(&self) -> Result<PreparedTerrainLook, SceneError> {
        self.validate()?;
        let size = self
            .layers
            .iter()
            .map(|t| t.width.max(t.height))
            .max()
            .unwrap_or(1)
            .next_power_of_two()
            .min(MAX_LAYER_SIZE);
        let mut detail_mean = 0.5f32;
        let mut levels = Vec::with_capacity(self.layers.len());
        for (layer, t) in self.layers.iter().enumerate() {
            let pixels = crate::terrain::resample(t, size, size);
            if Some(layer as u32) == self.detail {
                // Mean of the detail texture in linear light: the shader divides by it, so
                // the detail modulates the ground around its own brightness.
                let sum: f32 = pixels
                    .chunks_exact(4)
                    .map(|p| {
                        (srgb_u8_to_linear(p[0])
                            + srgb_u8_to_linear(p[1])
                            + srgb_u8_to_linear(p[2]))
                            / 3.0
                    })
                    .sum();
                detail_mean = (sum / (size * size) as f32).max(1e-3);
            }
            let mips = mipmap::generate(size, size, &pixels, ColorSpace::Srgb);
            let mut chain = vec![mipmap::MipLevel {
                width: size,
                height: size,
                pixels,
            }];
            chain.extend(mips);
            levels.push(chain);
        }
        Ok(PreparedTerrainLook {
            look: TerrainLook {
                layers: Vec::new(),
                types: self.types.clone(),
                ..*self
            },
            size,
            levels,
            detail_mean,
        })
    }
}
