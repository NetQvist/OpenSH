//! Window surface: swapchain configuration and frame acquisition. Drawing itself shares the
//! offscreen path ([`crate::Renderer::render_to_surface`]).

use crate::RenderError;
use crate::context::GpuContext;

/// A configured window surface. Create with [`crate::Renderer::create_surface`]; call
/// [`WindowSurface::resize`] when the window size changes.
#[derive(Debug)]
pub struct WindowSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl WindowSurface {
    pub(crate) fn new(
        ctx: &GpuContext,
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self, RenderError> {
        let surface = ctx
            .instance
            .create_surface(target)
            .map_err(|e| RenderError::Surface(e.to_string()))?;
        if !ctx.adapter.is_surface_supported(&surface) {
            return Err(RenderError::Surface(
                "the selected adapter cannot present to this window".into(),
            ));
        }
        let caps = surface.get_capabilities(&ctx.adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| crate::pass::is_srgb(*f))
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| RenderError::Surface("no supported surface format".into()))?;
        let mut config = surface
            .get_default_config(&ctx.adapter, width.max(1), height.max(1))
            .ok_or_else(|| RenderError::Surface("surface not supported by adapter".into()))?;
        config.format = format;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&ctx.device, &config);
        tracing::info!("window surface: {format:?}, {width}x{height}");
        Ok(Self { surface, config })
    }

    /// Vertical synchronisation on (waits for the display) or off (presents at once where the
    /// display allows).
    pub fn set_vsync(&mut self, renderer: &crate::Renderer, on: bool) {
        let mode = if on {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            self.surface
                .configure(&renderer.context().device, &self.config);
        }
    }

    /// Reconfigures for a new size (ignored while either side is zero, e.g. minimised).
    pub fn resize(&mut self, renderer: &crate::Renderer, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface
            .configure(&renderer.context().device, &self.config);
    }

    /// Current size and colour format.
    pub fn size_and_format(&self) -> (u32, u32, wgpu::TextureFormat) {
        (self.config.width, self.config.height, self.config.format)
    }

    /// Next swapchain texture, or `None` if this frame should be skipped.
    pub(crate) fn acquire(&mut self, ctx: &GpuContext) -> Option<wgpu::SurfaceTexture> {
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => Some(t),
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                drop(t);
                self.surface.configure(&ctx.device, &self.config);
                None
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&ctx.device, &self.config);
                None
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => None,
        }
    }
}
