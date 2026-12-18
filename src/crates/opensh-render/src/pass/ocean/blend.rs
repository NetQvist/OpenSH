use super::*;

impl OceanPass {
    /// Shows one frame's grids (prepared at once on this thread), or with `None` turns the
    /// ocean off. On an error the previous state is kept.
    pub fn set(
        &mut self,
        device: &wgpu::Device,
        frame: Option<&OceanFrame<'_>>,
    ) -> Result<(), OceanInputError> {
        let Some(frame) = frame else {
            return self.set_blend(None);
        };
        let set = std::sync::Arc::new(OceanSet::build(frame, &self.uploader(device), None)?);
        self.set_blend(Some(OceanBlend::single(set, frame.origin, frame.sea_level)))
    }

    /// Shows the blend of two prepared grid sets, or with `None` turns the ocean off. Only
    /// the statistics are worked out here; the sets go to the GPU and are blended when a
    /// frame draws the sea ([`Self::record_blend`]). On an error the previous state is kept.
    pub fn set_blend(&mut self, blend: Option<OceanBlend>) -> Result<(), OceanInputError> {
        let Some(blend) = blend else {
            self.state = None;
            self.blend = None;
            return Ok(());
        };
        blend.validate()?;
        if blend.a.texels() != self.texels || blend.b.texels() != self.texels {
            return Err(OceanInputError::BadValue("texels"));
        }
        let mut s = blend.stats(&mut self.foam_scratch);
        // The set's own wind for whitecaps (none below it).
        let coverage = crate::ocean::whitecap_coverage_above(s.wind_speed, self.whitecap.onset);
        if coverage.to_bits() != s.coverage.to_bits() {
            s.coverage = coverage;
            s.foam = blend.foam_ramp(coverage, &mut self.foam_scratch);
        }
        self.state = Some(OceanState {
            origin: blend.origin,
            sea_level: blend.sea_level,
            count: blend.b.count,
            resolution: blend.b.resolution,
            patches: s.patches,
            unresolved: s.unresolved,
            height_std: s.height_variance.max(0.0).sqrt(),
            micro: micro_slope_variance(s.wind_speed, s.grid_slope_variance),
            foam: s.foam,
            coverage: s.coverage,
            streaks: foam_streaks(s.wind_speed),
        });
        self.blend = Some(blend);
        Ok(())
    }

    /// Puts the shown blend into the textures the ocean samples (a view that draws the
    /// sea calls it before the forward pass): records the blend of its sets' buffers into
    /// `encoder`; nothing when the textures already hold it. With `motion` (the view
    /// draws motion vectors) a new blend keeps the previous frame's displacement for
    /// [`Self::draw_motion`]; `main`: the main view, the frame's last (the secondary view
    /// draws first).
    pub fn record_blend(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        encoder: &mut wgpu::CommandEncoder,
        motion: bool,
        main: bool,
    ) {
        let m = &mut self.motion;
        if std::mem::take(&mut m.frame_done) {
            m.blended_before = std::mem::take(&mut m.blended);
            m.moving = false;
        }
        m.frame_done = main;
        let Some(blend) = self.blend.as_ref() else {
            return;
        };
        let (n, layers) = (blend.b.resolution, blend.b.count as u32);
        if self
            .textures
            .as_ref()
            .is_none_or(|t| (t.grids.resolution, t.grids.layers) != (n, layers))
        {
            let grids = GpuGrids::new(device, &self.blend_pipeline, self.texels, n, layers);
            let bind_group = Self::bind_group(
                device,
                &self.layout,
                (&self.uniforms, &self.wake_buffer),
                (&grids.displacement, &grids.derivatives, &self.foam),
                (&self.hull_map_view, &self.hull_map_uniforms),
                &self.sampler,
                &self.foam_history.view,
            );
            self.foam_history.bind(
                device,
                (&self.uniforms, &self.wake_buffer),
                (&grids.displacement, &grids.derivatives),
                (&self.hull_map_view, &self.hull_map_uniforms),
                &self.sampler,
            );
            self.textures = Some(OceanTextures { grids, bind_group });
        }
        let t = self.textures.as_mut().expect("made above");
        let m = &mut self.motion;
        // The previous frame's sea is worth keeping only if it was shown in that frame.
        let keep = motion && m.blended_before;
        if t.grids
            .show(device, queue, encoder, &self.blend_pipeline, blend, keep)
        {
            m.moving = true;
        }
        m.blended = true;
        if motion && m.pipeline.is_none() {
            let multisampled = m.samples > 1;
            m.pipeline = Some(motion_pipeline(
                device,
                &m.layouts[usize::from(multisampled)].1,
                &self.module,
                multisampled,
            ));
        }
    }
}
