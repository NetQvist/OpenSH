//! The 2D layers over the frame: the debug overlay and the interface (`crate::ui2d`).

use super::*;
use crate::overlay::PixelRect;

impl Renderer {
    pub(super) fn tonemap_bind_group(
        &self,
        hdr: &wgpu::TextureView,
        bloom: Option<&wgpu::TextureView>,
    ) -> wgpu::BindGroup {
        self.tonemap.bind_group(
            &self.ctx.device,
            &TonemapInputs {
                hdr,
                bloom,
                overlay: &self.overlay_view,
                ui: self.ui.layer_view(),
                bloom_fallback: &self.white_srgb,
                sampler: &self.linear_clamp,
                exposure_state: self.exposure_pass.state(),
                droplets: (&self.storm.droplets, &self.storm.droplet_sampler),
            },
        )
    }

    pub(super) fn create_overlay_texture(
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("overlay"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    /// Sets (or with `None` clears) the 2D overlay drawn over every following frame:
    /// sRGB RGBA8 with straight alpha, aligned to the output's top-left corner (parts outside
    /// the output are ignored). Build one with [`crate::overlay::OverlayCanvas`]. Uploads
    /// once; frames reuse it until it is set again.
    pub fn set_overlay(&mut self, image: Option<&RgbaImage>) {
        let Some(image) = image.filter(|i| i.width > 0 && i.height > 0) else {
            self.overlay_size = (0, 0);
            return;
        };
        let size = (image.width, image.height);
        self.ensure_overlay_texture(size);
        self.write_overlay(image, None);
        self.overlay_retained = false;
        self.overlay_size = size;
    }

    /// [`Self::set_overlay`] of an image kept across calls that changed only within
    /// `changed` since the last call of this method (`None`: unchanged), as
    /// [`crate::overlay::OverlayCanvas::take_changed`] reports it: writes that rectangle
    /// alone, straight from the image's rows (no copy of the rest). The whole image is
    /// written when the texture is new or resized, or a [`Self::set_overlay`] image was
    /// written since. Clearing with `set_overlay(None)` keeps what was written.
    pub fn update_overlay(&mut self, image: &RgbaImage, changed: Option<PixelRect>) {
        if image.width == 0 || image.height == 0 {
            self.overlay_size = (0, 0);
            return;
        }
        let size = (image.width, image.height);
        if self.ensure_overlay_texture(size) || !self.overlay_retained {
            self.write_overlay(image, None);
        } else if let Some(r) = changed {
            self.write_overlay(image, Some(r));
        }
        self.overlay_retained = true;
        self.overlay_size = size;
    }

    /// Recreates the overlay texture at `size` unless it has that size; `true` if it did.
    fn ensure_overlay_texture(&mut self, size: (u32, u32)) -> bool {
        let current = self.overlay.size();
        if (current.width, current.height) == size {
            return false;
        }
        self.overlay = Self::create_overlay_texture(&self.ctx.device, size.0, size.1);
        self.overlay_view = self.overlay.create_view(&Default::default());
        if let Some(t) = &self.targets {
            let bg = self.tonemap_bind_group(&t.hdr, t.bloom.as_ref().map(|b| &b.views[0]));
            self.targets.as_mut().expect("checked").tonemap_bind_group = bg;
        }
        self.compose.invalidate();
        true
    }

    /// Writes `rect` of `image` (`None`: all of it) to the same place in the overlay
    /// texture (of the image's size); the rectangle is clipped to the image.
    fn write_overlay(&self, image: &RgbaImage, rect: Option<PixelRect>) {
        let full = PixelRect {
            x: 0,
            y: 0,
            width: image.width,
            height: image.height,
        };
        let r = rect.unwrap_or(full);
        let x = r.x.min(image.width);
        let y = r.y.min(image.height);
        let w = r.width.min(image.width - x);
        let h = r.height.min(image.height - y);
        if w == 0 || h == 0 {
            return;
        }
        self.ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.overlay,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &image.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: (u64::from(y) * u64::from(image.width) + u64::from(x)) * 4,
                bytes_per_row: Some(image.width * 4),
                rows_per_image: Some(image.height),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Uploads a 2D interface texture with its mip chain (level 0 first, RGBA8 sRGB with
    /// straight alpha, each level half the previous rounded down; e.g. `mipmap::generate`).
    pub fn add_ui_texture(
        &mut self,
        levels: &[mipmap::MipLevel],
    ) -> Result<UiTextureHandle, RenderError> {
        self.ui
            .add_texture(&self.ctx.device, &self.ctx.queue, levels)
    }

    /// Gives a 2D interface texture uploaded with level 0 only its mip chain, made on the GPU
    /// with the filter of `mipmap::generate` (for one drawn smaller than its size; the
    /// interface uploads level 0 alone until then, `documentation/ui/gpu-backend.md`).
    /// `false` (nothing done) for a stale handle, a rendered view or a texture with mips.
    pub fn add_ui_mips(&mut self, handle: UiTextureHandle) -> bool {
        self.ui.add_mips(&self.ctx.device, &self.ctx.queue, handle)
    }

    /// Marks a 2D interface texture as a font atlas (or not): with
    /// [`crate::GraphicsSettings::crisp_text`] its glyphs are magnified with a one-pixel
    /// edge (`documentation/rendering/ui-scaling.md`). Only for atlases of opaque glyphs
    /// with anti-aliased edges. `false` if the handle is stale.
    pub fn set_ui_texture_text(&mut self, handle: UiTextureHandle, text: bool) -> bool {
        self.ui.set_text(handle, text)
    }

    /// Gives a 2D interface texture a shape field (or replaces it): with
    /// [`crate::GraphicsSettings::crisp_text`] its magnified quads whose source rectangle
    /// lies on one tagged rectangle of the field take their coverage from it (sharp outlines
    /// at any size; `documentation/rendering/ui-scaling.md`, "Shape fields"). `false`
    /// (nothing done) for a stale handle, a rendered view or a malformed field.
    pub fn set_ui_texture_field(
        &mut self,
        handle: UiTextureHandle,
        field: &crate::ui2d::UiField<'_>,
    ) -> bool {
        self.ui
            .set_field(&self.ctx.device, &self.ctx.queue, handle, field)
    }

    /// Writes new pixels (`width`×`height` RGBA8 sRGB, straight alpha) into a 2D interface
    /// texture uploaded with one level, of the same size, and redraws the interface layer with it on the next frame (even when the
    /// interface set is unchanged). `false` (nothing written) for a stale handle, a mip
    /// chain or another size: free it and add a new one then.
    pub fn write_ui_texture(
        &mut self,
        handle: UiTextureHandle,
        size: (u32, u32),
        pixels: &[u8],
    ) -> bool {
        self.ui.write_texture(&self.ctx.queue, handle, size, pixels)
    }

    /// [`Self::write_ui_texture`] of the rows `rows` of `pixels` (the whole image) only.
    pub fn write_ui_texture_rows(
        &mut self,
        handle: UiTextureHandle,
        size: (u32, u32),
        pixels: &[u8],
        rows: std::ops::Range<u32>,
    ) -> bool {
        self.ui
            .write_texture_rows(&self.ctx.queue, handle, size, pixels, rows)
    }

    /// Frees a 2D interface texture; `false` if the handle was stale.
    pub fn remove_ui_texture(&mut self, handle: UiTextureHandle) -> bool {
        self.ui.remove_texture(handle)
    }

    /// Sets (or with `None` clears) the 2D interface drawn over every following frame,
    /// after tonemapping and under the debug overlay ([`crate::ui2d`]). The layer is drawn
    /// once by the next frame and reused until set again; call this whenever the interface
    /// changes. Images with removed textures are skipped.
    pub fn set_ui(&mut self, frame: Option<&UiFrame<'_>>) -> Result<(), RenderError> {
        let recreated = self.ui.set(&self.ctx.device, &self.ctx.queue, frame)?;
        self.ui_recreated(recreated);
        Ok(())
    }

    /// Sets the 2D commands drawn over every following interface frame's own (and alone,
    /// on a `width`×`height` layer, while no interface is set); empty removes them. For
    /// diagnostics panels that must show over whichever screen sets the interface.
    pub fn set_ui_top(
        &mut self,
        width: u32,
        height: u32,
        commands: &[UiCommand],
    ) -> Result<(), RenderError> {
        let recreated =
            self.ui
                .set_top(&self.ctx.device, &self.ctx.queue, (width, height), commands)?;
        self.ui_recreated(recreated);
        Ok(())
    }

    pub(super) fn ui_recreated(&mut self, recreated: bool) {
        if recreated {
            self.compose.invalidate();
        }
        if recreated && let Some(t) = &self.targets {
            let bg = self.tonemap_bind_group(&t.hdr, t.bloom.as_ref().map(|b| &b.views[0]));
            self.targets.as_mut().expect("checked").tonemap_bind_group = bg;
        }
    }
}

/// The renderer as the 2D interface's backend (`opensh_ui::gpu::GpuUi`): each method is the
/// renderer's own of the same name; [`crate::ui2d::UiBackend::render_ui_image`] renders the layer over
/// [`crate::ui2d::blank_frame`].
impl crate::ui2d::UiBackend for Renderer {
    type Error = RenderError;

    fn add_ui_texture(
        &mut self,
        levels: &[mipmap::MipLevel],
    ) -> Result<UiTextureHandle, RenderError> {
        Renderer::add_ui_texture(self, levels)
    }

    fn add_ui_mips(&mut self, handle: UiTextureHandle) -> bool {
        Renderer::add_ui_mips(self, handle)
    }

    fn set_ui_texture_text(&mut self, handle: UiTextureHandle, text: bool) -> bool {
        Renderer::set_ui_texture_text(self, handle, text)
    }

    fn set_ui_texture_field(
        &mut self,
        handle: UiTextureHandle,
        field: &crate::ui2d::UiField<'_>,
    ) -> bool {
        Renderer::set_ui_texture_field(self, handle, field)
    }

    fn remove_ui_texture(&mut self, handle: UiTextureHandle) -> bool {
        Renderer::remove_ui_texture(self, handle)
    }

    fn set_ui(&mut self, frame: Option<&UiFrame<'_>>) -> Result<(), RenderError> {
        Renderer::set_ui(self, frame)
    }

    fn render_ui_image(&mut self, width: u32, height: u32) -> Result<RgbaImage, RenderError> {
        self.render_image(&crate::ui2d::blank_frame(), width, height)
    }
}
