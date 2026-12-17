use super::*;

impl OceanPass {
    /// The wake uniforms' foam rows: the layers, the foam's hue and its colour from below,
    /// and the foam pattern's mean and spread (in the first size ratio's place, always 1,
    /// and the last row's free slot; `ocean.wgsl`, `wake_lace`).
    fn foam_uniform(&self) -> [[f32; 4]; 6] {
        let [mut a, b, c, d] = self.foam_layers.uniform();
        a[0] = self.foam_stats[1];
        let hue = self.look.wake_chroma();
        let under = self.look.wake_under_linear();
        [
            a,
            b,
            c,
            d,
            [hue.x, hue.y, hue.z, self.look.wake_over_body()],
            [under.x, under.y, under.z, self.foam_stats[0]],
        ]
    }

    /// Sets the layers the wake foam plays in (invalid values keep the current ones).
    pub fn set_foam_layers(&mut self, layers: WakeFoamLayers) {
        if layers.is_valid() {
            self.foam_layers = layers;
        }
    }

    /// Writes this frame's wakes (`count` = 0: none; written once after wakes were shown)
    /// with the foam layers. The foam rows also without wakes, whenever they change: the
    /// whitecaps seen from below take the foam's colour from under the water from them.
    pub fn write_wakes(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        wakes: &WakeUniforms,
        count: u32,
    ) {
        let foam = self.foam_uniform();
        let foam_changed = self.foam_written != Some(foam);
        if count == 0 && !self.wakes_written && !foam_changed {
            return;
        }
        if count > 0 {
            queue.write_buffer(&self.wake_buffer, 0, bytemuck::bytes_of(wakes));
        } else if self.wakes_written {
            queue.write_buffer(&self.wake_buffer, 0, bytemuck::bytes_of(&[0.0f32; 4]));
        }
        if count > 0 || foam_changed {
            queue.write_buffer(
                &self.wake_buffer,
                std::mem::offset_of!(WakeUniforms, foam) as u64,
                bytemuck::bytes_of(&foam),
            );
        }
        self.foam_written = Some(foam);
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
        (self.foam, self.foam_stats) = if frames.is_empty() {
            let procedural = procedural_foam();
            let stats = foam_frame_stats(std::slice::from_ref(&procedural));
            (upload_foam(device, queue, &[procedural]), stats)
        } else {
            (upload_foam(device, queue, frames), foam_frame_stats(frames))
        };
        if let Some(t) = &mut self.textures {
            t.bind_group = Self::bind_group(
                device,
                &self.layout,
                (&self.uniforms, &self.wake_buffer),
                (&t.grids.displacement, &t.grids.derivatives, &self.foam),
                (&self.hull_map_view, &self.hull_map_uniforms),
                &self.sampler,
                &self.foam_history.view,
            );
        }
        Ok(())
    }
}
