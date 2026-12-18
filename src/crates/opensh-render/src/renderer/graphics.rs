//! Display quality ([`GraphicsSettings`]): post anti-aliasing, render scale, sharpening,
//! gamma, the material samplers' anisotropy and the 2D interface's filter and crisp text,
//! all changed live.

use super::*;

impl Renderer {
    /// Display quality in use (sanitized).
    pub fn graphics(&self) -> GraphicsSettings {
        self.graphics
    }

    /// Changes the display quality (sanitized). A new render scale resizes the 3D targets
    /// on the next frame; a new anisotropy remakes the material samplers and every
    /// material's bind group at once (a few milliseconds with thousands of materials).
    pub fn set_graphics(&mut self, settings: GraphicsSettings) {
        let s = settings.sanitized();
        if s.anisotropy != self.graphics.anisotropy {
            let device = &self.ctx.device;
            self.sampler_repeat = create_sampler(device, wgpu::AddressMode::Repeat, s.anisotropy);
            self.sampler_clamp =
                create_sampler(device, wgpu::AddressMode::ClampToEdge, s.anisotropy);
            self.rebind_materials();
        }
        self.ui
            .set_options(&self.ctx.queue, s.ui_filter, s.crisp_text);
        self.graphics = s;
    }

    /// Changes the MSAA count at run time (1, 2, 4 or 8; an unsupported count falls back to
    /// the next lower supported one with a warning). Remakes the 3D pipelines that draw
    /// into the multisampled targets (forward, sky, sea, terrain, and the effects and
    /// precipitation, which read the multisampled depth) and drops the frame targets, so
    /// the next frame makes them anew; the secondary view's targets are remade at once.
    /// Uploaded meshes, textures and materials stay. Returns the count in use.
    pub fn set_msaa_samples(&mut self, samples: u32) -> u32 {
        let samples = Self::usable_msaa(&self.ctx.adapter, samples);
        if samples == self.samples {
            return samples;
        }
        let device = &self.ctx.device;
        self.forward.set_samples(device, samples);
        self.ocean.set_samples(device, samples);
        self.terrain.set_samples(device, samples);
        self.effects_pass
            .set_samples(device, self.forward.frame_layout(), samples);
        self.precip
            .set_samples(device, self.forward.frame_layout(), samples);
        self.glare
            .set_samples(device, self.forward.frame_layout(), samples);
        self.room_water
            .set_samples(device, self.forward.frame_layout(), samples);
        self.sun_shafts
            .set_samples(device, self.forward.frame_layout(), samples);
        self.velocity
            .set_samples(device, self.forward.frame_layout(), samples);
        self.samples = samples;
        self.targets = None;
        self.temporal.reset();
        self.remake_secondary_targets();
        samples
    }

    /// Sets the render origin of the following frames: where the local frame of the
    /// cameras and instances lies in the world (`f64`, ADR 0013). The motion vectors take a
    /// moved origin as a move of everything drawn; without it a moving origin reads as the
    /// world moving (only the temporal history and motion blur use it).
    pub fn set_view_origin(&mut self, origin: glam::DVec3) {
        self.render_origin = origin;
    }

    /// Forgets the temporal history of the main and secondary views: the next frame starts
    /// afresh (a cut: a station change, a jump of the camera). A camera that moves more
    /// than 50 m or turns more than 30° in a frame is taken as a cut by itself.
    pub fn reset_temporal(&mut self) {
        self.temporal.reset();
        self.secondary_temporal.reset();
    }

    /// The sizes the 3D passes draw at and whether the compose pass runs, for the main
    /// view's output of `width`×`height`.
    pub(super) fn main_view_size(&self, width: u32, height: u32) -> ((u32, u32), bool) {
        if self.graphics.needs_compose() {
            (self.graphics.scaled_size(width, height), true)
        } else {
            ((width, height), false)
        }
    }

    /// Prepares the compose pass for an output and returns its source (the tonemap's
    /// target): `temporal` is the temporal pass's output when it runs, `motion` the motion
    /// vectors for the motion blur, `hdr` (peak, scRGB scale) for an HDR output.
    pub(super) fn prepare_compose(
        &mut self,
        source: (u32, u32),
        output: (u32, u32, wgpu::TextureFormat),
        temporal: Option<&wgpu::TextureView>,
        motion: Option<&wgpu::TextureView>,
        hdr: Option<(f32, f32)>,
    ) -> wgpu::TextureView {
        let format = if hdr.is_some() {
            crate::pass::compose::HDR_SOURCE_FORMAT
        } else {
            crate::pass::compose::SOURCE_FORMAT
        };
        let view = self
            .compose
            .source(&self.ctx.device, source, format)
            .clone();
        let inputs = ComposeInputs {
            ui: (self.ui.layer_view(), self.ui.layer_size()),
            overlay: (&self.overlay_view, self.overlay_size),
            sampler: &self.linear_clamp,
            temporal,
            motion,
            hdr,
        };
        self.compose.prepare(
            &self.ctx.device,
            &self.ctx.queue,
            &self.graphics,
            output,
            &inputs,
        );
        view
    }
}
