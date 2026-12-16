//! A secondary view (`documentation/rendering/secondary-view.md`, "Secondary view"): a small second
//! camera on the same world (the game's event camera following a torpedo), drawn by
//! [`Renderer`] before every main frame into its own persistent targets and shown by the
//! 2D interface as a texture ([`Renderer::secondary_view_texture`]); no CPU readback.
//!
//! It draws the scene, terrain, sea, weather and effects of the main frame from its own
//! camera, tonemapped with the main view's exposure, without the interface and overlay.
//! To keep it cheap it has no sun shadows, no bloom and no exposure metering of its own
//! (MSAA follows the renderer's, as the pipelines are shared).
//!
//! The passes share their per-frame buffers (frame uniforms, ocean and effects uniforms,
//! particles) with the main frame, so the secondary frame is recorded into its own command
//! buffer and submitted just before the main frame's: the queue applies each buffer write
//! before the next submission, so each frame reads its own values.

use super::{FrameDesc, FrameStats, OFFSCREEN_FORMAT, Renderer, RgbaImage};
use crate::RenderError;
use crate::camera::Camera;
use crate::renderer::DrawInstance;
use crate::scene::Lighting;
use crate::targets::FrameTargets;
use crate::ui2d::UiTextureHandle;

/// Largest accepted secondary view edge in pixels.
pub const MAX_SECONDARY_SIZE: u32 = 2048;

/// A second camera drawn before each main frame ([`Renderer::set_secondary_view`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SecondaryView {
    /// The viewpoint, in the same local frame as the main frame's instances.
    pub camera: Camera,
    /// Picture width in pixels (the size it is shown at; the aspect ratio follows).
    pub width: u32,
    /// Picture height in pixels.
    pub height: u32,
    /// The world to draw when the main frame does not show it (an interior): its lighting
    /// and instances. `None` draws the main frame's instances and lighting.
    pub world: Option<SecondaryWorld>,
    /// Blur radius of the picture in pixels (0 = sharp; the event camera's shaken hit shot).
    pub blur: f32,
}

/// The outdoor world for a secondary view while the main frame shows something else.
#[derive(Debug, Clone, PartialEq)]
pub struct SecondaryWorld {
    /// The outdoor lighting.
    pub lighting: Lighting,
    /// The world's draw list.
    pub instances: Vec<DrawInstance>,
}

impl SecondaryView {
    /// `true` when the size is drawable (1 to [`MAX_SECONDARY_SIZE`] each way).
    pub fn size_ok(&self) -> bool {
        (1..=MAX_SECONDARY_SIZE).contains(&self.width)
            && (1..=MAX_SECONDARY_SIZE).contains(&self.height)
    }
}

/// The view with its persistent targets.
#[derive(Debug)]
pub(super) struct Secondary {
    pub(super) view: SecondaryView,
    targets: FrameTargets,
    output: wgpu::Texture,
    output_view: wgpu::TextureView,
    /// The picture as a 2D interface texture.
    handle: UiTextureHandle,
    /// Counters of its last frame.
    stats: Option<FrameStats>,
}

impl Renderer {
    /// Sets (or with `None` removes) the secondary view drawn before every following frame
    /// (call it each frame with that frame's camera). Its targets are created when the size
    /// changes and kept otherwise; the picture is the 2D interface texture
    /// [`Self::secondary_view_texture`] (returned here too), stable while the size stays
    /// the same. Show it with a [`crate::UiCommand::Image`] in [`Self::set_ui`]; the
    /// interface layer is redrawn every frame while a view is set. Do not remove that
    /// texture with [`Self::remove_ui_texture`]: the renderer owns it.
    pub fn set_secondary_view(
        &mut self,
        view: Option<SecondaryView>,
    ) -> Result<Option<UiTextureHandle>, RenderError> {
        let Some(view) = view else {
            if let Some(old) = self.secondary.take() {
                self.ui.remove_texture(old.handle);
                self.reflection
                    .release(crate::pass::reflection::ReflectionSlot::Secondary);
            }
            self.secondary_temporal.reset();
            return Ok(None);
        };
        if !view.size_ok() {
            return Err(RenderError::InvalidSize {
                width: view.width,
                height: view.height,
            });
        }
        if let Some(s) = self.secondary.as_mut()
            && (s.view.width, s.view.height) == (view.width, view.height)
        {
            s.view = view;
            return Ok(Some(s.handle));
        }
        if let Some(old) = self.secondary.take() {
            self.ui.remove_texture(old.handle);
        }
        let device = &self.ctx.device;
        let (width, height) = (view.width, view.height);
        let targets = FrameTargets::new(
            device,
            (width, height),
            self.samples,
            0,
            |_| unreachable!("no bloom chain in the secondary view"),
            |_| None,
            |hdr, bloom| self.tonemap_bind_group(hdr, bloom),
        );
        let output = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("secondary view"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let output_view = output.create_view(&Default::default());
        let handle = self.ui.add_view(device, &output_view);
        self.secondary = Some(Secondary {
            view,
            targets,
            output,
            output_view,
            handle,
            stats: None,
        });
        Ok(Some(handle))
    }

    /// Creates ahead the pipeline variant the secondary view draws its picture with (the
    /// tonemap pass for the picture's format; the window's own format has its variant from
    /// the first frame), so the first view set later builds no pipeline. Call it behind a
    /// loading screen.
    pub fn prepare_secondary_view(&mut self) {
        self.tonemap
            .prepare(&self.ctx.device, OFFSCREEN_FORMAT, false);
        // With temporal anti-aliasing the picture is tonemapped into the temporal source.
        self.tonemap
            .prepare(&self.ctx.device, crate::pass::compose::SOURCE_FORMAT, true);
    }

    /// Remakes the view's frame targets (a new MSAA count) and forgets its history.
    pub(super) fn remake_secondary_targets(&mut self) {
        self.secondary_temporal.reset();
        let Some(mut s) = self.secondary.take() else {
            return;
        };
        s.targets = FrameTargets::new(
            &self.ctx.device,
            (s.targets.width, s.targets.height),
            self.samples,
            0,
            |_| unreachable!("no bloom chain in the secondary view"),
            |_| None,
            |hdr, bloom| self.tonemap_bind_group(hdr, bloom),
        );
        self.secondary = Some(s);
    }

    /// The secondary view's picture as a 2D interface texture (`None` without a view).
    pub fn secondary_view_texture(&self) -> Option<UiTextureHandle> {
        self.secondary.as_ref().map(|s| s.handle)
    }

    /// Counters of the secondary view's last frame (`None` without a view or before its
    /// first frame). [`Self::last_frame_stats`] stays the main frame's.
    pub fn last_secondary_stats(&self) -> Option<FrameStats> {
        self.secondary.as_ref().and_then(|s| s.stats)
    }

    /// Draws the secondary view of `frame` (before the main frame; nothing without a
    /// view) and submits it.
    pub(super) fn render_secondary(&mut self, frame: &FrameDesc<'_>) -> Result<(), RenderError> {
        let Some(mut s) = self.secondary.take() else {
            return Ok(());
        };
        let main_stats = self.stats;
        let desc = match &s.view.world {
            Some(w) => FrameDesc {
                camera: s.view.camera,
                lighting: w.lighting,
                instances: &w.instances,
                delta_time: None,
            },
            None => FrameDesc {
                camera: s.view.camera,
                delta_time: None,
                ..*frame
            },
        };
        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("secondary view"),
            });
        let result = self.encode_frame(
            &mut encoder,
            &desc,
            super::frame::FrameOutput {
                view: &s.output_view,
                format: OFFSCREEN_FORMAT,
                width: s.view.width,
                height: s.view.height,
            },
            Some(super::ViewTargets {
                targets: &s.targets,
                metered: s.view.world.is_none(),
            }),
        );
        if result.is_ok() {
            self.ctx.queue.submit([encoder.finish()]);
            self.ocean.after_submit();
            s.stats = Some(self.stats);
            // The interface shows the new picture.
            self.ui.touch();
        }
        self.stats = main_stats;
        self.secondary = Some(s);
        result
    }

    /// The secondary view's last picture (blocking readback: tests and tools, not per
    /// frame); `None` without a view.
    pub fn read_secondary_view(&self) -> Result<Option<RgbaImage>, RenderError> {
        let Some(s) = &self.secondary else {
            return Ok(None);
        };
        let (width, height) = (s.view.width, s.view.height);
        let padded_row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let device = &self.ctx.device;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("secondary readback"),
            size: u64::from(padded_row) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("secondary readback"),
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &s.output,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.ctx.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| RenderError::Readback(e.to_string()))?;
        rx.recv()
            .map_err(|e| RenderError::Readback(e.to_string()))?
            .map_err(|e| RenderError::Readback(e.to_string()))?;
        let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
        {
            let data = buffer
                .get_mapped_range(..)
                .map_err(|e| RenderError::Readback(e.to_string()))?;
            for row in data.chunks_exact(padded_row as usize) {
                pixels.extend_from_slice(&row[..width as usize * 4]);
            }
        }
        buffer.unmap();
        Ok(Some(RgbaImage {
            width,
            height,
            pixels,
        }))
    }
}
