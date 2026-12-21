//! Where frames go: offscreen images read back to the CPU, and window surfaces.

use super::*;

impl Renderer {
    pub(super) fn ensure_offscreen(&mut self, width: u32, height: u32) {
        if let Some(o) = &self.offscreen
            && (o.width, o.height) == (width, height)
        {
            return;
        }
        let device = &self.ctx.device;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen output"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let padded_row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(padded_row) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.offscreen = Some(Offscreen {
            width,
            height,
            texture,
            view,
            readback,
            padded_row,
        });
    }

    /// Renders `frame` headless at `width`×`height` and reads the result back (blocking).
    pub fn render_image(
        &mut self,
        frame: &FrameDesc<'_>,
        width: u32,
        height: u32,
    ) -> Result<RgbaImage, RenderError> {
        if width == 0 || height == 0 || width > MAX_OUTPUT_SIZE || height > MAX_OUTPUT_SIZE {
            return Err(RenderError::InvalidSize { width, height });
        }
        self.ctx.check_device()?;
        self.render_secondary(frame)?;
        self.ensure_offscreen(width, height);
        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("offscreen frame"),
            });
        let out = self.offscreen.take().expect("created above");
        let result = self.encode_frame(
            &mut encoder,
            frame,
            FrameOutput {
                view: &out.view,
                format: OFFSCREEN_FORMAT,
                width,
                height,
            },
            None,
        );
        let out = self.offscreen.insert(out);
        result?;
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &out.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &out.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(out.padded_row),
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
        self.gpu_timer.after_submit();
        self.ocean.after_submit();

        let (tx, rx) = std::sync::mpsc::channel();
        out.readback.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        self.ctx
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| RenderError::Readback(e.to_string()))?;
        rx.recv()
            .map_err(|e| RenderError::Readback(e.to_string()))?
            .map_err(|e| RenderError::Readback(e.to_string()))?;
        let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
        {
            let data = out
                .readback
                .get_mapped_range(..)
                .map_err(|e| RenderError::Readback(e.to_string()))?;
            for row in data.chunks_exact(out.padded_row as usize) {
                pixels.extend_from_slice(&row[..width as usize * 4]);
            }
        }
        out.readback.unmap();
        Ok(RgbaImage {
            width,
            height,
            pixels,
        })
    }

    /// Creates a window surface from anything wgpu accepts as a surface target (e.g. an
    /// `Arc<winit::window::Window>`), configured for `width`×`height`.
    pub fn create_surface(
        &self,
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<WindowSurface, RenderError> {
        WindowSurface::new(&self.ctx, target, width, height)
    }

    /// Renders `frame` into the window surface and presents it. Skips the frame (Ok) when
    /// the surface is temporarily unavailable (minimised, occluded, timeout) and
    /// reconfigures it when outdated or lost; [`RenderError::DeviceLost`] once the GPU device
    /// is lost.
    pub fn render_to_surface(
        &mut self,
        surface: &mut WindowSurface,
        frame: &FrameDesc<'_>,
    ) -> Result<(), RenderError> {
        self.ctx.check_device()?;
        let acquire = Instant::now();
        let Some(texture) = surface.acquire(&self.ctx) else {
            return Ok(());
        };
        let acquire_micros = acquire.elapsed().as_micros() as u64;
        self.render_secondary(frame)?;
        let (width, height, format) = surface.size_and_format();
        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(format),
            ..Default::default()
        });
        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("window frame"),
            });
        let out = FrameOutput {
            view: &view,
            format,
            width,
            height,
        };
        self.split_finish = true;
        let encoded = self.encode_frame(&mut encoder, frame, out, None);
        self.split_finish = false;
        let early = self.early_commands.take();
        encoded?;
        let present = Instant::now();
        let commands = finish_parallel(early, encoder);
        let submit = Instant::now();
        self.ctx.queue.submit(commands.into_iter().flatten());
        self.stats.finish_micros = (submit - present).as_micros() as u64;
        self.stats.submit_micros = submit.elapsed().as_micros() as u64;
        self.gpu_timer.after_submit();
        self.ocean.after_submit();
        self.ctx.queue.present(texture);
        self.stats.acquire_micros = acquire_micros;
        self.stats.present_micros = present.elapsed().as_micros() as u64;
        Ok(())
    }
}

/// Finishes the frame's shadow and reflection encoder (if any) on a worker of the shared
/// pool while this thread finishes `main` (wgpu encodes each encoder's passes at its
/// `finish`); the command buffers in submission order.
fn finish_parallel(
    early: Option<wgpu::CommandEncoder>,
    main: wgpu::CommandEncoder,
) -> [Option<wgpu::CommandBuffer>; 2] {
    let Some(early) = early else {
        return [None, Some(main.finish())];
    };
    let jobs = [
        std::sync::Mutex::new(Some(early)),
        std::sync::Mutex::new(Some(main)),
    ];
    let mut done = opensh_core::parallel::map(2, 2, |i| {
        jobs[i]
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
            .map(wgpu::CommandEncoder::finish)
    });
    let main = done.pop().flatten();
    [done.pop().flatten(), main]
}
