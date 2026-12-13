//! Ocean pass (`documentation/rendering/ocean.md`, "Ocean"): the sea surface from the caller's
//! wave grids, drawn inside the forward pass after opaque and masked geometry and before
//! the sky and blended geometry (same MSAA targets and depth buffer).
//!
//! Geometry: a camera-centred polar grid (`ocean::polar_grid`), displaced in the vertex
//! shader by the summed cascades at a mip level that matches the local vertex spacing.
//! Shading (`shaders/ocean.wgsl`): per-pixel normals and foam from the filtered grids, sky
//! reflection and aerial perspective from the atmosphere model, a sun glint whose
//! roughness carries the unresolved slope variance, sun shadows, water body colour.

use glam::DVec2;
use wgpu::util::DeviceExt;

use super::{DEPTH_FORMAT, HDR_FORMAT, uniform_entry};
use crate::camera::Camera;
use crate::effects::sprites::{FOAM_SIZE, foam_pattern};
use crate::effects::wake::WakeUniforms;
use crate::gpu::OceanUniforms;
use crate::mipmap;
use crate::ocean::{
    CREST_STRENGTH, DETAIL_TURN, DETAIL_WEIGHT, FOAM_EDGE, FoamRamp, HeightProbe, MAP_RADIUS,
    MAX_OCEAN_CASCADES, MID_WEIGHT, OceanFrame, OceanInputError, OceanSettings, PreparedCascade,
    VARIANCE_LEVELS, WaterLook, body_scale, cascade_offset, detail_offset, foam_ramp,
    micro_slope_variance, mip_levels, polar_grid, whitecap_coverage,
};
use crate::renderer::FrameStats;
use crate::scene::{ColorSpace, Lighting, SceneError, TextureData};

/// The camera-centred grid on the GPU.
#[derive(Debug)]
struct GridMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    /// `(segments, max_distance)` it was built for.
    built_for: (u32, f32),
}

/// The wave grids on the GPU: two 2D-array textures (one layer per cascade, full mips).
#[derive(Debug)]
struct OceanTextures {
    displacement: wgpu::TextureView,
    derivatives: wgpu::TextureView,
    resolution: u32,
    layers: u32,
    bind_group: wgpu::BindGroup,
}

/// What the last [`OceanPass::set`] uploaded, for the per-frame uniforms.
#[derive(Debug, Clone, Copy)]
struct OceanState {
    origin: DVec2,
    sea_level: f32,
    count: usize,
    resolution: u32,
    patches: [f64; MAX_OCEAN_CASCADES],
    unresolved: [[f32; VARIANCE_LEVELS]; MAX_OCEAN_CASCADES],
    height_std: f32,
    micro: f32,
    foam: FoamRamp,
    coverage: f32,
}

#[derive(Debug)]
pub(crate) struct OceanPass {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    sampler: wgpu::Sampler,
    /// `Rgba32Float` when the adapter filters it, else `Rgba16Float`.
    format: wgpu::TextureFormat,
    settings: OceanSettings,
    mesh: Option<GridMesh>,
    textures: Option<OceanTextures>,
    prepared: Vec<PreparedCascade>,
    state: Option<OceanState>,
    half_scratch: Vec<u16>,
    /// CPU copy of the wave heights (is the camera under water?).
    probe: HeightProbe,
    /// Wakes for the shader (`effects::wake`); count 0 skips every wake term.
    wake_buffer: wgpu::Buffer,
    /// Whether the wake buffer holds wakes (so clearing it is written once).
    wakes_written: bool,
    /// Foam pattern of wakes: the procedural one or one set by the caller.
    foam: wgpu::TextureView,
    /// Water colours and reflectance.
    look: WaterLook,
    /// Hulls in the water (`crate::hullwater`): height, foam and aerated water round the
    /// hulls, `MAP_SIZE²` texels, and where it lies.
    hull_map: wgpu::Texture,
    hull_map_view: wgpu::TextureView,
    hull_map_uniforms: wgpu::Buffer,
    /// Whether the map in use holds hulls (so clearing it is written once).
    hull_map_written: bool,
    hull_map_scratch: Vec<u16>,
    /// [`body_scale`] for the last lighting it was computed for.
    body_scale: Option<(Lighting, f32)>,
}

impl OceanPass {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let format = if device
            .features()
            .contains(wgpu::Features::FLOAT32_FILTERABLE)
        {
            wgpu::TextureFormat::Rgba32Float
        } else {
            wgpu::TextureFormat::Rgba16Float
        };
        let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let array = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ocean"),
            entries: &[
                uniform_entry(0, both),
                array(1, both),
                array(2, wgpu::ShaderStages::FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: both,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                uniform_entry(4, wgpu::ShaderStages::FRAGMENT),
                // The wake foam frames (an array: the data's animation, or one frame).
                array(5, wgpu::ShaderStages::FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    visibility: both,
                    ..super::texture_entry(6, true)
                },
                uniform_entry(7, both),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ocean.wgsl"),
            source: wgpu::ShaderSource::Wgsl(with_frame!("atmosphere.wgsl", "ocean.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ocean"),
            bind_group_layouts: &[Some(frame_layout), Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ocean"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                // Both sides: the underside is seen from below the surface.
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
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(HDR_FORMAT.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ocean uniforms"),
            size: std::mem::size_of::<OceanUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ocean"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let wake_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wakes"),
            size: std::mem::size_of::<WakeUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let foam = upload_foam(device, queue, &[procedural_foam()]);
        let (hull_map, hull_map_view) = hull_map_texture(device);
        let hull_map_uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hull map"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&hull_map_uniforms, 0, bytemuck::bytes_of(&[0.0f32; 4]));
        Self {
            layout,
            pipeline,
            uniforms,
            sampler,
            format,
            settings: OceanSettings::default(),
            mesh: None,
            textures: None,
            prepared: Vec::new(),
            state: None,
            half_scratch: Vec::new(),
            probe: HeightProbe::default(),
            wake_buffer,
            wakes_written: false,
            foam,
            look: WaterLook::default(),
            body_scale: None,
            hull_map,
            hull_map_view,
            hull_map_uniforms,
            hull_map_written: false,
            hull_map_scratch: Vec::new(),
        }
    }

    /// Writes this frame's hull map relative to `camera` (`None`: no hulls; the shader then
    /// skips the map; written once after hulls were shown).
    pub fn write_hull_map(
        &mut self,
        queue: &wgpu::Queue,
        map: Option<&crate::hullwater::HullMap>,
        camera: glam::Vec3,
    ) {
        let Some(map) = map else {
            if self.hull_map_written {
                queue.write_buffer(&self.hull_map_uniforms, 0, bytemuck::bytes_of(&[0.0f32; 4]));
                self.hull_map_written = false;
            }
            return;
        };
        // Every mip level (the ocean's vertices read the level of their spacing).
        for level in 0..crate::hullwater::MAP_LEVELS {
            let (texels, n) = map.level(level);
            self.hull_map_scratch.clear();
            self.hull_map_scratch
                .extend(texels.iter().flatten().map(|&v| crate::sky::f32_to_f16(v)));
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.hull_map,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                bytemuck::cast_slice(&self.hull_map_scratch),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(n as u32 * 8),
                    rows_per_image: Some(n as u32),
                },
                wgpu::Extent3d {
                    width: n as u32,
                    height: n as u32,
                    depth_or_array_layers: 1,
                },
            );
        }
        // The corner of texel (0, 0) relative to the camera, the texel size, on.
        let corner =
            map.origin - glam::Vec2::splat(0.5 * map.texel) - glam::Vec2::new(camera.x, camera.z);
        queue.write_buffer(
            &self.hull_map_uniforms,
            0,
            bytemuck::bytes_of(&[corner.x, corner.y, map.texel, 1.0]),
        );
        self.hull_map_written = true;
    }

    pub fn look(&self) -> WaterLook {
        self.look
    }

    pub fn set_look(&mut self, look: WaterLook) {
        self.look = look.sanitized();
    }

    /// Writes this frame's wakes (`count` = 0: none; written once after wakes were shown).
    pub fn write_wakes(&mut self, queue: &wgpu::Queue, wakes: &WakeUniforms, count: u32) {
        if count == 0 && !self.wakes_written {
            return;
        }
        if count == 0 {
            queue.write_buffer(&self.wake_buffer, 0, bytemuck::bytes_of(&[0.0f32; 4]));
        } else {
            queue.write_buffer(&self.wake_buffer, 0, bytemuck::bytes_of(wakes));
        }
        self.wakes_written = count > 0;
    }

    /// Replaces the wake foam pattern with the frames of its animation (empty: the
    /// procedural pattern, one frame). The frames share one size (any size); they tile
    /// about every 9 m in the world and play in up to four layers at the data's rates
    /// (`ocean.wgsl`, `foam_layer`); the mean of RGB times alpha is the pattern.
    pub fn set_foam_frames(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frames: &[TextureData],
    ) -> Result<(), SceneError> {
        for t in frames {
            t.validate()?;
            if (t.width, t.height, t.color_space)
                != (frames[0].width, frames[0].height, frames[0].color_space)
            {
                // (Every frame must match the first: one array.)
                return Err(SceneError::TextureSize {
                    label: format!("{} (foam frames differ from {})", t.label, frames[0].label),
                    width: t.width,
                    height: t.height,
                    len: t.pixels.len(),
                });
            }
        }
        let frames = &frames[..frames.len().min(MAX_FOAM_FRAMES)];
        self.foam = if frames.is_empty() {
            upload_foam(device, queue, &[procedural_foam()])
        } else {
            upload_foam(device, queue, frames)
        };
        if let Some(t) = &mut self.textures {
            t.bind_group = Self::bind_group(
                device,
                &self.layout,
                (&self.uniforms, &self.wake_buffer),
                (&t.displacement, &t.derivatives, &self.foam),
                (&self.hull_map_view, &self.hull_map_uniforms),
                &self.sampler,
            );
        }
        Ok(())
    }

    fn bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        (uniforms, wakes): (&wgpu::Buffer, &wgpu::Buffer),
        (displacement, derivatives, foam): (
            &wgpu::TextureView,
            &wgpu::TextureView,
            &wgpu::TextureView,
        ),
        (hull_map, hull_uniforms): (&wgpu::TextureView, &wgpu::Buffer),
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ocean"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(displacement),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(derivatives),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wakes.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(foam),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(hull_map),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: hull_uniforms.as_entire_binding(),
                },
            ],
        })
    }

    pub fn settings(&self) -> OceanSettings {
        self.settings
    }

    pub fn set_settings(&mut self, settings: OceanSettings) {
        self.settings = settings.sanitized();
    }

    /// Texel format of the wave grids on the GPU.
    pub fn texture_format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Uploads a frame's grids (mips and variance tables built on the CPU), or with `None`
    /// turns the ocean off. On an error the previous state is kept.
    pub fn set(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: Option<&OceanFrame<'_>>,
    ) -> Result<(), OceanInputError> {
        let Some(frame) = frame else {
            self.state = None;
            return Ok(());
        };
        frame.validate()?;
        self.probe.update(frame);
        let count = frame.cascades.len();
        let n = frame.cascades[0].resolution;
        self.ensure_textures(device, n, count as u32);
        self.prepared.resize_with(count, PreparedCascade::default);
        let mut state = OceanState {
            origin: frame.origin,
            sea_level: frame.sea_level,
            count,
            resolution: n,
            patches: [0.0; MAX_OCEAN_CASCADES],
            unresolved: [[0.0; VARIANCE_LEVELS]; MAX_OCEAN_CASCADES],
            height_std: 0.0,
            micro: 0.0,
            foam: FoamRamp {
                threshold: 0.0,
                edge: FOAM_EDGE,
            },
            coverage: whitecap_coverage(frame.wind_speed),
        };
        state.foam = foam_ramp(frame, state.coverage);
        let mut height_variance = 0.0;
        let mut grid_slope_variance = 0.0;
        let textures = self.textures.as_ref().expect("created above");
        let (displacement, derivatives) = (
            textures.displacement.texture(),
            textures.derivatives.texture(),
        );
        for (i, c) in frame.cascades.iter().enumerate() {
            let p = &mut self.prepared[i];
            p.prepare(c);
            state.patches[i] = c.patch_size;
            state.unresolved[i] = p.unresolved;
            height_variance += p.height_variance;
            grid_slope_variance += p.total_slope_variance();
            for (texture, level0, mips) in [
                (displacement, c.displacement, &p.displacement_mips),
                (derivatives, c.derivatives, &p.derivative_mips),
            ] {
                let levels = std::iter::once(level0).chain(mips.iter().map(Vec::as_slice));
                for (level, data) in levels.enumerate() {
                    write_level(
                        queue,
                        texture,
                        self.format,
                        (i as u32, level as u32, n >> level),
                        data,
                        &mut self.half_scratch,
                    );
                }
            }
        }
        state.height_std = height_variance.sqrt();
        state.micro = micro_slope_variance(frame.wind_speed, grid_slope_variance);
        self.state = Some(state);
        Ok(())
    }

    fn ensure_textures(&mut self, device: &wgpu::Device, resolution: u32, layers: u32) {
        if let Some(t) = &self.textures
            && (t.resolution, t.layers) == (resolution, layers)
        {
            return;
        }
        let make = |label| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: resolution,
                    height: resolution,
                    depth_or_array_layers: layers,
                },
                mip_level_count: mip_levels(resolution),
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
            })
        };
        let displacement = make("ocean displacement");
        let derivatives = make("ocean derivatives");
        let view = |t: &wgpu::Texture| {
            t.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        let (displacement, derivatives) = (view(&displacement), view(&derivatives));
        let bind_group = Self::bind_group(
            device,
            &self.layout,
            (&self.uniforms, &self.wake_buffer),
            (&displacement, &derivatives, &self.foam),
            (&self.hull_map_view, &self.hull_map_uniforms),
            &self.sampler,
        );
        self.textures = Some(OceanTextures {
            displacement,
            derivatives,
            resolution,
            layers,
            bind_group,
        });
    }

    /// Writes this frame's uniforms (camera offsets reduced in `f64`; the water look scaled
    /// to `lighting`, the frame's clear-sky light before the weather) and builds the grid
    /// mesh when the settings changed. Returns whether the ocean is drawn.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        camera: &Camera,
        lighting: &Lighting,
    ) -> bool {
        let Some(state) = self.state else {
            return false;
        };
        let s = self.settings;
        let key = (s.segments, s.max_distance);
        if self.mesh.as_ref().is_none_or(|m| m.built_for != key) {
            let (vertices, indices) = polar_grid(s.segments, s.max_distance);
            self.mesh = Some(GridMesh {
                vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("ocean grid"),
                    contents: bytemuck::cast_slice(&vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("ocean grid"),
                    contents: bytemuck::cast_slice(&indices),
                    usage: wgpu::BufferUsages::INDEX,
                }),
                index_count: indices.len() as u32,
                built_for: key,
            });
        }
        let camera_world =
            state.origin + DVec2::new(f64::from(camera.position.x), f64::from(camera.position.z));
        let n = state.resolution;
        let k = match self.body_scale {
            Some((l, k)) if l == *lighting => k,
            _ => {
                let k = body_scale(lighting);
                self.body_scale = Some((*lighting, k));
                k
            }
        };
        let (light, dark) = self.look.relative_body();
        let (light, dark) = (light * k, dark * k);
        let smallest = state.count - 1;
        let [dx, dz] = detail_offset(camera_world, state.patches[smallest], n);
        let (sin_t, cos_t) = DETAIL_TURN.sin_cos();
        let mut u = OceanUniforms {
            cascades: [[0.0; 4]; MAX_OCEAN_CASCADES],
            slope_variance: [[0.0; 4]; 4 * MAX_OCEAN_CASCADES],
            params: [
                state.count as f32,
                n as f32,
                mip_levels(n) as f32,
                state.sea_level,
            ],
            surface: [
                if s.curvature {
                    (0.5 / MAP_RADIUS) as f32
                } else {
                    0.0
                },
                s.segments as f32,
                s.foam,
                state.height_std,
            ],
            micro: [
                state.micro,
                state.foam.threshold,
                state.coverage,
                state.foam.edge,
            ],
            look: [
                [light.x, light.y, light.z, DETAIL_WEIGHT],
                [dark.x, dark.y, dark.z, CREST_STRENGTH],
                [
                    self.look.reflect_min,
                    self.look.reflect_max,
                    self.look.fresnel_power,
                    MID_WEIGHT,
                ],
                [dx, dz, cos_t as f32, sin_t as f32],
            ],
        };
        for i in 0..state.count {
            let patch = state.patches[i];
            let [ox, oz] = cascade_offset(camera_world, patch, n);
            u.cascades[i] = [(1.0 / patch) as f32, ox, oz, (patch / f64::from(n)) as f32];
            for (k, chunk) in state.unresolved[i].chunks_exact(4).enumerate() {
                u.slope_variance[4 * i + k] = [chunk[0], chunk[1], chunk[2], chunk[3]];
            }
        }
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&u));
        true
    }

    /// Local `y` of the sea surface (waves included) above local `(x, z)`, if a sea is set.
    pub fn surface_height(&self, x: f32, z: f32) -> Option<f32> {
        let state = self.state.as_ref()?;
        let world = state.origin + DVec2::new(f64::from(x), f64::from(z));
        Some(state.sea_level + self.probe.height_at(world))
    }

    /// Local `y` of the mean sea surface, if a sea is set.
    pub fn sea_level(&self) -> Option<f32> {
        self.state.as_ref().map(|s| s.sea_level)
    }

    /// Draws the surface into the open forward pass (after [`Self::prepare`] returned true).
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, stats: &mut FrameStats) {
        let (Some(mesh), Some(textures)) = (&self.mesh, &self.textures) else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &textures.bind_group, &[]);
        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
        pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        stats.draw_calls += 1;
        stats.ocean_triangles = u64::from(mesh.index_count / 3);
        stats.triangles += stats.ocean_triangles;
    }
}

/// Writes one mip level of one layer: `(layer, level, size)`; converts to half floats for
/// an `Rgba16Float` texture.
fn write_level(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    format: wgpu::TextureFormat,
    (layer, level, size): (u32, u32, u32),
    data: &[[f32; 4]],
    half: &mut Vec<u16>,
) {
    let bytes: &[u8] = if format == wgpu::TextureFormat::Rgba16Float {
        half.clear();
        half.extend(data.iter().flatten().map(|&v| crate::sky::f32_to_f16(v)));
        bytemuck::cast_slice(half)
    } else {
        bytemuck::cast_slice(data)
    };
    let texel = if format == wgpu::TextureFormat::Rgba16Float {
        8
    } else {
        16
    };
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: level,
            origin: wgpu::Origin3d {
                x: 0,
                y: 0,
                z: layer,
            },
            aspect: wgpu::TextureAspect::All,
        },
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size * texel),
            rows_per_image: Some(size),
        },
        wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
    );
}

/// Most foam frames kept (the data names twelve).
pub(crate) const MAX_FOAM_FRAMES: usize = 16;

/// The procedural foam pattern as one frame.
fn procedural_foam() -> TextureData {
    TextureData {
        label: "wake foam (procedural)".into(),
        width: FOAM_SIZE,
        height: FOAM_SIZE,
        pixels: foam_pattern(),
        color_space: ColorSpace::Linear,
    }
}

/// Uploads the wake foam frames (one size, checked by the caller) as the layers of an array
/// with their mip chains (`Rgba8Unorm`, or `…Srgb` for sRGB data).
fn upload_foam(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    frames: &[TextureData],
) -> wgpu::TextureView {
    let t = &frames[0];
    let format = match t.color_space {
        ColorSpace::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
        ColorSpace::Linear => wgpu::TextureFormat::Rgba8Unorm,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(&t.label),
        size: wgpu::Extent3d {
            width: t.width,
            height: t.height,
            depth_or_array_layers: frames.len() as u32,
        },
        mip_level_count: mipmap::mip_count(t.width, t.height),
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (layer, t) in frames.iter().enumerate() {
        let mips = mipmap::generate(t.width, t.height, &t.pixels, t.color_space);
        let levels = std::iter::once((t.width, t.height, t.pixels.as_slice())).chain(
            mips.iter()
                .map(|m| (m.width, m.height, m.pixels.as_slice())),
        );
        for (level, (w, h, data)) in levels.enumerate() {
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
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

/// The hull map's texture (`Rgba16Float`, filterable everywhere, a full mip chain): height,
/// foam, aerated.
fn hull_map_texture(device: &wgpu::Device) -> (wgpu::Texture, wgpu::TextureView) {
    let n = crate::hullwater::MAP_SIZE as u32;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hull map"),
        size: wgpu::Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: 1,
        },
        mip_level_count: crate::hullwater::MAP_LEVELS as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}
