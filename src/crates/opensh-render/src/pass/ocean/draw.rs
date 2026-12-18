use super::*;

impl OceanPass {
    /// Draws the sea's own motion into the open motion vectors pass (after the camera's
    /// motion; `pass::velocity`): nothing unless the sea changed since the previous frame
    /// and that frame's displacement is kept ([`Self::record_blend`] with `motion`).
    /// Sets bind groups 1 and 3; group 0 is the frame's, as set by the caller.
    pub fn draw_motion(
        &self,
        device: &wgpu::Device,
        pass: &mut wgpu::RenderPass<'_>,
        uniforms: &wgpu::Buffer,
        depth: &wgpu::TextureView,
    ) {
        let m = &self.motion;
        let (Some(mesh), Some(textures), Some(pipeline), true) =
            (&self.mesh, &self.textures, &m.pipeline, m.moving)
        else {
            return;
        };
        let Some((_, previous)) = &textures.grids.previous else {
            return;
        };
        let multisampled = m.samples > 1;
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ocean motion"),
            layout: &m.layouts[usize::from(multisampled)].0,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(previous),
                },
                wgpu::BindGroupEntry {
                    binding: if multisampled { 3 } else { 2 },
                    resource: wgpu::BindingResource::TextureView(depth),
                },
            ],
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, &textures.bind_group, &[]);
        pass.set_bind_group(3, &group, &[]);
        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
        pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
    }

    /// Writes this frame's uniforms (camera offsets reduced in `f64`; the water look scaled
    /// to `lighting`, the frame's clear-sky light before the weather) and builds the grid
    /// mesh when the settings changed. Returns whether the ocean is drawn.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        camera: &Camera,
        lighting: &Lighting,
        glow: glam::Vec3,
        deck: f32,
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
            Some((l, g, d, k)) if l == *lighting && g == glow && d.to_bits() == deck.to_bits() => k,
            _ => {
                let k = body_scale(lighting, glow, deck);
                self.body_scale = Some((*lighting, glow, deck, k));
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
            wind: [state.foam.axis[0], state.foam.axis[1], state.streaks, 0.0],
            scale: sea_scale_params(&self.sea_scale, camera_world),
            scale_grid: sea_scale_grid(&self.sea_scale),
            levels: level_offsets(&state.patches[..state.count], camera_world, n),
            whitecap: {
                let [a, b] = self.whitecap.uniform();
                [a, b, [0.0; 4], [0.0; 4]]
            },
        };
        // The whitecaps' foam history round the camera ([1] yz its corner, w 1 / its side;
        // 0: none), with the lingering foam ([2] the same map, [3] its drift; `linger`).
        if self.whitecap.lingers() || self.lingering {
            let [x, z, inv] = self.foam_history.place(camera_world);
            if self.whitecap.lingers() {
                u.whitecap[1][1..].copy_from_slice(&[x, z, inv]);
            }
            if self.lingering {
                let [ox, oz] = self.foam_history.drift_offset();
                u.whitecap[2] = [x, z, inv, linger::WHITECAP_CAPTURE];
                u.whitecap[3] = [ox, oz, 0.0, 0.0];
            }
        } else {
            self.foam_history.reset();
        }
        for i in 0..state.count {
            let patch = state.patches[i];
            let [ox, oz] = cascade_offset(camera_world, patch, n);
            u.cascades[i] = [(1.0 / patch) as f32, ox, oz, (patch / f64::from(n)) as f32];
            for (k, chunk) in state.unresolved[i].chunks_exact(4).enumerate() {
                u.slope_variance[4 * i + k] = [chunk[0], chunk[1], chunk[2], chunk[3]];
            }
        }
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(&u));
        true
    }
}

impl OceanPass {
    /// Draws the surface into the open forward pass (after [`Self::prepare`] returned true);
    /// `reflection` is the reflection pass's picture for this view (group 2,
    /// `pass::reflection`), `banks` the data's cloud banks mirrored for it (group 3,
    /// `pass::sky_banks`).
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        (reflection, banks): (&wgpu::BindGroup, &wgpu::BindGroup),
        stats: &mut FrameStats,
    ) {
        let (Some(mesh), Some(textures)) = (&self.mesh, &self.textures) else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &textures.bind_group, &[]);
        pass.set_bind_group(2, reflection, &[]);
        pass.set_bind_group(3, banks, &[]);
        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
        pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        stats.draw_calls += 1;
        stats.ocean_triangles = u64::from(mesh.index_count / 3);
        stats.triangles += stats.ocean_triangles;
    }
}
