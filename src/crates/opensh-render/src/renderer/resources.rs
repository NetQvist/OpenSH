//! Uploaded resources: meshes, textures, materials and whole scenes (also stepwise).

use super::*;

impl Renderer {
    pub(super) fn create_instance_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instances"),
            size: capacity * std::mem::size_of::<InstanceRaw>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Uploads a mesh.
    pub fn add_mesh(&mut self, mesh: &MeshData) -> Result<MeshHandle, RenderError> {
        mesh.validate()?;
        Ok(self.add_mesh_raw(&mesh.label, &interleave(mesh), &mesh.indices, mesh.bounds()))
    }

    /// Rewrites the vertices of an uploaded mesh (animated meshes: crew bodies and faces).
    /// The mesh must have as many vertices as when it was uploaded; its indices stay.
    /// `false` for a stale handle, a different vertex count or invalid data.
    pub fn write_mesh(&mut self, h: MeshHandle, mesh: &MeshData) -> bool {
        // A mesh shared between scenes is never rewritten (`SceneDesc::shared_meshes`).
        if mesh.validate().is_err() || self.mesh_shares.contains(h) {
            return false;
        }
        let Some(gpu) = self.meshes.get_mut(h) else {
            return false;
        };
        let vertices = interleave(mesh);
        let bytes: &[u8] = bytemuck::cast_slice(&vertices);
        if bytes.len() as u64 != gpu.vertex_bytes() {
            return false;
        }
        self.ctx
            .queue
            .write_buffer(&gpu.vertices, gpu.vertex_offset, bytes);
        gpu.bounds = mesh.bounds();
        true
    }

    /// [`Self::write_mesh`] from vertices already interleaved and checked, with their
    /// bounds (the crew's posed bodies, `import::CrewInstances::flush`).
    pub(crate) fn write_mesh_vertices(
        &mut self,
        h: MeshHandle,
        vertices: &[crate::gpu::Vertex],
        bounds: Aabb,
    ) -> bool {
        if self.mesh_shares.contains(h) {
            return false;
        }
        let Some(gpu) = self.meshes.get_mut(h) else {
            return false;
        };
        let bytes: &[u8] = bytemuck::cast_slice(vertices);
        if bytes.len() as u64 != gpu.vertex_bytes() {
            return false;
        }
        self.ctx
            .queue
            .write_buffer(&gpu.vertices, gpu.vertex_offset, bytes);
        gpu.bounds = bounds;
        true
    }

    pub(super) fn add_mesh_raw(
        &mut self,
        label: &str,
        vertices: &[crate::gpu::Vertex],
        indices: &[u32],
        bounds: Aabb,
    ) -> MeshHandle {
        // In the shared slabs (`mesh_pool.rs`): animated meshes are rewritten in place
        // (`write_mesh`), morphing meshes blended into by the morph pass (`morph.rs`).
        let mesh = self.mesh_pool.add(
            &self.ctx.device,
            &self.ctx.queue,
            label,
            vertices,
            indices,
            bounds,
        );
        self.meshes.insert(mesh)
    }

    /// [`Self::add_mesh_raw`] for a mesh that may be shared between scenes: the mesh
    /// already held under `key` with one more reference, else a new one held under it.
    pub(super) fn add_mesh_shared(
        &mut self,
        key: crate::resources::MeshKey,
        label: &str,
        vertices: &[crate::gpu::Vertex],
        indices: &[u32],
        bounds: Aabb,
    ) -> MeshHandle {
        if let Some(h) = self.mesh_shares.share(&key) {
            return h;
        }
        let h = self.add_mesh_raw(label, vertices, indices, bounds);
        self.mesh_shares.insert(key, h);
        h
    }

    /// Distinct meshes on the GPU and the bytes of their vertices and indices (a mesh
    /// shared between scenes counted once).
    pub fn mesh_memory(&self) -> (usize, u64) {
        self.meshes.iter().fold((0, 0), |(n, b), (_, m)| {
            (n + 1, b + m.vertex_bytes() + u64::from(m.index_count) * 4)
        })
    }

    pub(super) fn upload_texture_view(
        ctx: &GpuContext,
        t: &TextureData,
        alpha: mipmap::AlphaUse,
    ) -> wgpu::TextureView {
        let mips = mipmap::generate_with(t.width, t.height, &t.pixels, t.color_space, alpha);
        Self::upload_texture_mips(ctx, t, &mips)
    }

    /// A linear data texture whose mips average every channel independently
    /// ([`mipmap::generate_unweighted`]; the cloud map).
    pub(super) fn upload_data_texture_view(ctx: &GpuContext, t: &TextureData) -> wgpu::TextureView {
        let mips = mipmap::generate_unweighted(t.width, t.height, &t.pixels);
        Self::upload_texture_mips(ctx, t, &mips)
    }

    pub(super) fn upload_texture_mips(
        ctx: &GpuContext,
        t: &TextureData,
        mips: &[mipmap::MipLevel],
    ) -> wgpu::TextureView {
        let format = match t.color_space {
            ColorSpace::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
            ColorSpace::Linear => wgpu::TextureFormat::Rgba8Unorm,
        };
        let levels = mipmap::mip_count(t.width, t.height);
        let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&t.label),
            size: wgpu::Extent3d {
                width: t.width,
                height: t.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let write = |level: u32, w: u32, h: u32, data: &[u8]| {
            ctx.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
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
        };
        write(0, t.width, t.height, &t.pixels);
        for (i, m) in mips.iter().enumerate() {
            write(i as u32 + 1, m.width, m.height, &m.pixels);
        }
        texture.create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// Uploads a texture and generates its full mip chain, its alpha taken as coverage
    /// ([`mipmap::AlphaUse::Coverage`]; see [`Renderer::add_texture_as`]).
    pub fn add_texture(&mut self, texture: &TextureData) -> Result<TextureHandle, RenderError> {
        self.add_texture_as(texture, mipmap::AlphaUse::Coverage)
    }

    /// Uploads a texture and generates its full mip chain, filtered for what its alpha
    /// means (scene uploads take it from the materials, [`SceneDesc::texture_alpha_uses`]).
    pub fn add_texture_as(
        &mut self,
        texture: &TextureData,
        alpha: mipmap::AlphaUse,
    ) -> Result<TextureHandle, RenderError> {
        texture.validate()?;
        let key = crate::resources::TextureKey::of(texture, alpha);
        if let Some(h) = self.textures.share(&key) {
            return Ok(h);
        }
        let view = Self::upload_texture_view(&self.ctx, texture, alpha);
        Ok(self.textures.insert(GpuTexture { view }, Some(key)))
    }

    /// Creates a material. Textures stay alive while a material uses them, even if removed.
    /// A material equal to one still held (`resources::MaterialKey`: same uniforms,
    /// textures and sides) returns that material's handle with one more reference
    /// ([`Self::remove_material`] drops one); animated materials are always new.
    pub fn add_material(
        &mut self,
        m: &MaterialDesc<TextureHandle>,
    ) -> Result<MaterialHandle, RenderError> {
        let resolve = |r: &Option<crate::TextureRef<TextureHandle>>| -> Result<_, RenderError> {
            Ok(match r {
                Some(r) => {
                    let t = self
                        .textures
                        .get(r.texture)
                        .ok_or_else(|| RenderError::StaleHandle(format!("{:?}", r.texture)))?;
                    (t.view.clone(), r.address)
                }
                None => (self.white_srgb.clone(), AddressMode::Repeat),
            })
        };
        let secondary = if m.light_map.is_some() {
            &m.light_map
        } else {
            &m.crew_normal
        };
        let textures = [resolve(&m.base_color_texture)?, resolve(secondary)?];
        let texture_keys = [&m.base_color_texture, secondary].map(|r| match r {
            Some(r) => (Some(r.texture), r.address),
            None => (None, AddressMode::Repeat),
        });
        let (pass, cutoff) = match m.alpha_mode {
            AlphaMode::Opaque => (PassKind::Opaque, 0.0),
            AlphaMode::Mask { cutoff } => (PassKind::Mask, cutoff),
            AlphaMode::Blend => (PassKind::Blend, 0.0),
        };
        let identity = opensh_assets::texanim::IDENTITY.to_array();
        let caustic_book = m.caustics.map(|c| (c, c.flip_book()));
        let uniforms = MaterialUniforms {
            base_color: m.base_color_factor.to_array(),
            params: [
                m.roughness,
                m.metallic,
                cutoff,
                match (m.light_map.is_some(), m.crew_normal.is_some(), m.crew_face) {
                    (true, _, _) => 1.0,
                    (_, true, false) => 2.0,
                    (_, true, true) => 3.0,
                    _ => 0.0,
                },
            ],
            emissive: m
                .emissive
                .extend(if m.emissive_untinted { 1.0 } else { 0.0 })
                .to_array(),
            uv0: [1.0, 1.0, m.uv_offset.x, m.uv_offset.y],
            uv1: identity,
            caustics: caustic_book.map_or([0.0; 4], |(c, _)| {
                [c.scale[0], c.scale[1], c.scale[2], c.offset_y]
            }),
            caustic_tile: caustic_book.map_or([0.0; 4], |(_, b)| {
                b.sheet_transform(self.animated.clock()).to_array()
            }),
            city: m
                .city_lights
                .map_or([0.0; 4], |c| [c.night, c.day, 1.0, 0.0]),
        };
        // Only animated materials rewrite their uniforms; the others are shared by content.
        let animated = m.animation.is_some() || caustic_book.is_some_and(|(c, _)| c.fps > 0.0);
        let key = (!animated)
            .then(|| crate::resources::MaterialKey::of(&uniforms, texture_keys, m.double_sided));
        if let Some(h) = key.as_ref().and_then(|k| self.material_shares.share(k)) {
            return Ok(h);
        }
        let usage = if animated {
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST
        } else {
            wgpu::BufferUsages::UNIFORM
        };
        let buffer = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&m.label),
                contents: bytemuck::bytes_of(&uniforms),
                usage,
            });
        let bind_group = self.material_bind_group(&m.label, &buffer, &textures);
        let h = self.materials.insert(GpuMaterial {
            bind_group,
            pass,
            double_sided: m.double_sided,
            uniforms: buffer,
            textures,
        });
        if let Some(k) = key {
            self.material_shares.insert(k, h);
        }
        if let Some(a) = m.animation {
            self.animated
                .add(h, a, a.unit.into(), opensh_assets::texanim::IDENTITY);
        }
        if let Some((c, book)) = caustic_book
            && c.fps > 0.0
        {
            self.animated.add(
                h,
                book,
                crate::texanim::Slot::Caustics,
                glam::Vec4::from_array(uniforms.caustic_tile),
            );
        }
        Ok(h)
    }

    /// Sets the world clock (s, any origin) that steps the animated textures of the
    /// following frames: the simulation time, so they pause with the game
    /// (`documentation/rendering/texture-animation.md`).
    pub fn set_material_clock(&mut self, seconds: f64) {
        self.animated.set_clock(seconds);
    }

    /// The animated textures' world clock ([`Self::set_material_clock`]).
    pub fn material_clock(&self) -> f64 {
        self.animated.clock()
    }

    /// Animated transforms registered: animated textures and running caustics (a material
    /// with both counts twice).
    pub fn animated_material_count(&self) -> usize {
        self.animated.len()
    }

    /// Writes the animated materials' tiles at the world clock (only those that changed).
    pub(super) fn write_texture_animations(&mut self) {
        let (materials, queue) = (&self.materials, &self.ctx.queue);
        self.animated.update(|h, unit, t| {
            let Some(m) = materials.get(h) else {
                return;
            };
            let offset = match unit {
                crate::texanim::Slot::Base => std::mem::offset_of!(MaterialUniforms, uv0),
                crate::texanim::Slot::Second => std::mem::offset_of!(MaterialUniforms, uv1),
                crate::texanim::Slot::Caustics => {
                    std::mem::offset_of!(MaterialUniforms, caustic_tile)
                }
            };
            queue.write_buffer(
                &m.uniforms,
                offset as u64,
                bytemuck::bytes_of(&t.to_array()),
            );
        });
    }

    /// A material's bind group: uniforms, base colour and light map with the current
    /// samplers for their address modes.
    fn material_bind_group(
        &self,
        label: &str,
        buffer: &wgpu::Buffer,
        textures: &[(wgpu::TextureView, AddressMode); 2],
    ) -> wgpu::BindGroup {
        let sampler = |a: AddressMode| match a {
            AddressMode::Repeat => &self.sampler_repeat,
            AddressMode::ClampToEdge => &self.sampler_clamp,
        };
        let [(base, base_address), (light, light_address)] = textures;
        self.ctx
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: self.forward.material_layout(),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(base),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(sampler(*base_address)),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(light),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::Sampler(sampler(*light_address)),
                    },
                ],
            })
    }

    /// Rebuilds every material's bind group with the current samplers.
    pub(super) fn rebind_materials(&mut self) {
        let mut materials = std::mem::take(&mut self.materials);
        for m in materials.values_mut() {
            m.bind_group = self.material_bind_group("material", &m.uniforms, &m.textures);
        }
        self.materials = materials;
    }

    /// Frees a mesh; returns `false` for a stale handle. A mesh shared between scenes
    /// (`SceneDesc::shared_meshes`) is freed with its last reference.
    pub fn remove_mesh(&mut self, h: MeshHandle) -> bool {
        if self.mesh_shares.release(h) {
            return true;
        }
        match self.meshes.remove(h) {
            Some(mesh) => {
                self.mesh_pool.free(&mesh, &self.ctx.queue);
                true
            }
            None => false,
        }
    }

    /// Frees a texture (materials using it keep it alive); `false` for a stale handle. A
    /// texture added more than once (the same image, [`Renderer::add_texture_as`]) is freed
    /// with its last handle.
    pub fn remove_texture(&mut self, h: TextureHandle) -> bool {
        self.textures.remove(h)
    }

    /// Distinct scene textures on the GPU (an image added again is counted once).
    pub fn texture_count(&self) -> usize {
        self.textures.len()
    }

    /// Distinct materials on the GPU, each one bind group (equal materials of different
    /// scenes counted once, [`Self::add_material`]).
    pub fn material_count(&self) -> usize {
        self.materials.len()
    }

    /// Frees a material; returns `false` for a stale handle. A material added more than
    /// once (equal content, [`Self::add_material`]) is freed with its last handle.
    pub fn remove_material(&mut self, h: MaterialHandle) -> bool {
        if self.material_shares.release(h) {
            return true;
        }
        self.animated.remove(h);
        self.materials.remove(h).is_some()
    }

    /// Validates and uploads a whole scene description.
    pub fn upload_scene(&mut self, scene: &SceneDesc) -> Result<UploadedScene, RenderError> {
        scene.validate()?;
        let textures = scene
            .textures
            .iter()
            .zip(scene.texture_alpha_uses())
            .map(|(t, alpha)| self.add_texture_as(t, alpha))
            .collect::<Result<Vec<_>, _>>()?;
        let meshes = scene
            .meshes
            .iter()
            .enumerate()
            .map(|(i, m)| {
                if !scene.mesh_shared(i) {
                    return self.add_mesh(m);
                }
                m.validate()?;
                let vertices = interleave(m);
                let key = crate::resources::MeshKey::of(&vertices, &m.indices);
                Ok(self.add_mesh_shared(key, &m.label, &vertices, &m.indices, m.bounds()))
            })
            .collect::<Result<Vec<_>, RenderError>>()?;
        let mut materials = Vec::with_capacity(scene.materials.len());
        for m in &scene.materials {
            let mapped = m.clone().try_map_textures(|i| {
                textures.get(i).copied().ok_or(SceneError::BadIndex {
                    what: "texture",
                    index: i,
                    count: textures.len(),
                })
            })?;
            materials.push(self.add_material(&mapped)?);
        }
        let instances = scene
            .instances
            .iter()
            .map(|i| DrawInstance {
                mesh: meshes[i.mesh],
                material: materials[i.material],
                transform: i.transform,
            })
            .collect();
        Ok(UploadedScene {
            meshes,
            textures,
            materials,
            instances,
            lighting: scene.lighting,
            bounds: scene.bounds(),
        })
    }

    /// Advances an incremental upload by whole resources (a texture, a mesh or a material
    /// each) until `budget` has elapsed; always at least one resource, so it terminates.
    /// Returns the scene once every resource exists (instances only exist then, so nothing
    /// shows half-built), else `None` with the step's cost in the second field. Call once
    /// per frame with a few milliseconds; prepare with [`SceneUpload::prepare`] on a worker.
    ///
    /// Resources already created are freed by [`Renderer::cancel_scene_upload`].
    pub fn step_scene_upload(
        &mut self,
        upload: &mut SceneUpload,
        budget: Duration,
    ) -> Result<(Option<UploadedScene>, UploadStep), RenderError> {
        let start = Instant::now();
        let mut items = 0;
        while !upload.is_complete() && (items == 0 || start.elapsed() < budget) {
            self.upload_next_item(upload)?;
            items += 1;
        }
        let scene = upload.is_complete().then(|| Self::finish_upload(upload));
        Ok((
            scene,
            UploadStep {
                items,
                elapsed: start.elapsed(),
            },
        ))
    }

    pub(super) fn upload_next_item(&mut self, up: &mut SceneUpload) -> Result<(), RenderError> {
        let (nt, nm) = (up.desc.textures.len(), up.desc.meshes.len());
        if up.textures.len() < nt {
            let i = up.textures.len();
            let t = &mut up.desc.textures[i];
            let key = up.keys[i];
            let h = match self.textures.share(&key) {
                Some(h) => h,
                None => {
                    let view = Self::upload_texture_mips(&self.ctx, t, &up.mips[i]);
                    self.textures.insert(GpuTexture { view }, Some(key))
                }
            };
            // The CPU copies are no longer needed.
            t.pixels = Vec::new();
            up.mips[i] = Vec::new();
            up.textures.push(h);
        } else if up.meshes.len() < nm {
            let i = up.meshes.len();
            let (verts, bounds) = std::mem::replace(&mut up.vertices[i], (Vec::new(), Aabb::EMPTY));
            let m = &up.desc.meshes[i];
            let h = match up.mesh_keys.get(i).copied().flatten() {
                Some(key) => self.add_mesh_shared(key, &m.label, &verts, &m.indices, bounds),
                None => self.add_mesh_raw(&m.label, &verts, &m.indices, bounds),
            };
            up.meshes.push(h);
        } else {
            let m = &up.desc.materials[up.materials.len()];
            let textures = &up.textures;
            let mapped = m.clone().try_map_textures(|i| {
                textures.get(i).copied().ok_or(SceneError::BadIndex {
                    what: "texture",
                    index: i,
                    count: textures.len(),
                })
            })?;
            let h = self.add_material(&mapped)?;
            up.materials.push(h);
        }
        Ok(())
    }

    pub(super) fn finish_upload(up: &mut SceneUpload) -> UploadedScene {
        let instances = up
            .desc
            .instances
            .iter()
            .map(|i| DrawInstance {
                mesh: up.meshes[i.mesh],
                material: up.materials[i.material],
                transform: i.transform,
            })
            .collect();
        UploadedScene {
            meshes: std::mem::take(&mut up.meshes),
            textures: std::mem::take(&mut up.textures),
            materials: std::mem::take(&mut up.materials),
            instances,
            lighting: up.desc.lighting,
            bounds: up.bounds,
        }
    }

    /// Frees what an unfinished (or abandoned) incremental upload created so far.
    pub fn cancel_scene_upload(&mut self, upload: SceneUpload) {
        for h in upload.materials {
            self.remove_material(h);
        }
        for h in upload.meshes {
            self.remove_mesh(h);
        }
        for h in upload.textures {
            self.remove_texture(h);
        }
    }

    /// Frees everything an [`UploadedScene`] owns.
    pub fn release_scene(&mut self, scene: UploadedScene) {
        for h in scene.materials {
            self.remove_material(h);
        }
        for h in scene.meshes {
            self.remove_mesh(h);
        }
        for h in scene.textures {
            self.remove_texture(h);
        }
    }
}

/// The data sky's textures in the frame group (`data_sky`): one atlas of the picture, the
/// sea's reflection picture and the sun texture (`data_sky::atlas`; a 1×1 placeholder
/// without data) and its linear clamp sampler.
#[derive(Debug)]
pub(crate) struct SkyTextures {
    pub picture: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
}

impl SkyTextures {
    pub fn new(ctx: &GpuContext, images: Option<&crate::data_sky::SkyImages>) -> Self {
        let blank = TextureData {
            label: "no sky picture".into(),
            width: 1,
            height: 1,
            pixels: vec![0, 0, 0, 0],
            color_space: ColorSpace::Srgb,
        };
        let picture = images.map_or(blank, crate::data_sky::atlas);
        let up =
            |t: &TextureData| Renderer::upload_texture_view(ctx, t, mipmap::AlphaUse::Independent);
        Self {
            picture: up(&picture),
            sampler: ctx.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("data sky sampler"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
        }
    }
}

/// The hull damage marks' textures in the frame group (`hull_marks`): the mask and dirt
/// arrays (one transparent layer each without data) and their repeat sampler.
#[derive(Debug)]
pub(crate) struct MarkTextures {
    pub masks: wgpu::TextureView,
    pub dirt: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
}

impl MarkTextures {
    pub fn new(ctx: &GpuContext, masks: &[TextureData], dirt: &[TextureData]) -> Self {
        Self {
            masks: upload_mark_array(ctx, "hull mark masks", masks),
            dirt: upload_mark_array(ctx, "hull mark dirt", dirt),
            sampler: create_sampler(&ctx.device, wgpu::AddressMode::Repeat, 4),
        }
    }
}

/// One mark texture array with its mips (colour averaged in linear light, alpha on its
/// own: the alpha is the mark's strength, not a cut-out).
fn upload_mark_array(ctx: &GpuContext, label: &str, textures: &[TextureData]) -> wgpu::TextureView {
    let (edge, layers, color_space) = crate::hull_marks::array_layers(textures);
    upload_array(ctx, label, edge, &layers, color_space)
}

/// A texture array of square `edge`-sized RGBA8 layers with their mips (colour averaged in
/// the colour space's light, alpha on its own), as a 2D-array view.
pub(crate) fn upload_array(
    ctx: &GpuContext,
    label: &str,
    edge: u32,
    layers: &[Vec<u8>],
    color_space: ColorSpace,
) -> wgpu::TextureView {
    let format = match color_space {
        ColorSpace::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
        ColorSpace::Linear => wgpu::TextureFormat::Rgba8Unorm,
    };
    let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: edge,
            height: edge,
            depth_or_array_layers: layers.len() as u32,
        },
        mip_level_count: mipmap::mip_count(edge, edge),
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (layer, pixels) in layers.iter().enumerate() {
        let mips = mipmap::generate_with(
            edge,
            edge,
            pixels,
            color_space,
            mipmap::AlphaUse::Independent,
        );
        let levels = std::iter::once((edge, edge, pixels.as_slice())).chain(
            mips.iter()
                .map(|m| (m.width, m.height, m.pixels.as_slice())),
        );
        for (level, (w, h, data)) in levels.enumerate() {
            ctx.queue.write_texture(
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
