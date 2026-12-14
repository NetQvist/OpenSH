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
    /// target).
    pub(super) fn prepare_compose(
        &mut self,
        source: (u32, u32),
        output: (u32, u32, wgpu::TextureFormat),
    ) -> wgpu::TextureView {
        let view = self.compose.source(&self.ctx.device, source).clone();
        let inputs = ComposeInputs {
            ui: (self.ui.layer_view(), self.ui.layer_size()),
            overlay: (&self.overlay_view, self.overlay_size),
            sampler: &self.linear_clamp,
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
