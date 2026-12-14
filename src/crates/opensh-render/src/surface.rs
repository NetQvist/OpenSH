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
    /// The present modes the adapter offers for this surface.
    modes: Vec<wgpu::PresentMode>,
    /// The formats the surface offers.
    formats: Vec<wgpu::TextureFormat>,
    /// The standard-range format (sRGB where offered).
    sdr_format: wgpu::TextureFormat,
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
        tracing::info!(
            "window surface: {format:?}, {width}x{height}, present modes {:?}",
            caps.present_modes
        );
        Ok(Self {
            surface,
            config,
            modes: caps.present_modes,
            formats: caps.formats,
            sdr_format: format,
        })
    }

    /// `true` when the surface offers an HDR format (linear scRGB, `Rgba16Float`; the
    /// backend presents it in the extended sRGB colour space).
    pub fn supports_hdr(&self) -> bool {
        self.formats.contains(&crate::pass::HDR_OUTPUT_FORMAT)
    }

    /// `true` while the surface presents HDR.
    pub fn hdr(&self) -> bool {
        self.config.format == crate::pass::HDR_OUTPUT_FORMAT
    }

    /// Switches HDR output on or off (`documentation/rendering/graphics.md`, "HDR
    /// output"): the surface is reconfigured to linear scRGB, which the renderer writes at
    /// [`crate::GraphicsSettings::paper_white`] with an extended tone curve. Where the
    /// surface offers no HDR format nothing changes. Returns whether HDR is on.
    pub fn set_hdr(&mut self, renderer: &crate::Renderer, on: bool) -> bool {
        let format = if on && self.supports_hdr() {
            crate::pass::HDR_OUTPUT_FORMAT
        } else {
            self.sdr_format
        };
        if self.config.format != format {
            self.config.format = format;
            self.surface
                .configure(&renderer.context().device, &self.config);
            tracing::info!("window surface: {format:?}");
        }
        self.hdr()
    }

    /// The present modes the adapter offers for this surface (`Fifo` always; `FifoRelaxed`
    /// is adaptive vsync, `Mailbox` and `Immediate` present without waiting).
    pub fn present_modes(&self) -> &[wgpu::PresentMode] {
        &self.modes
    }

    /// The present mode in use.
    pub fn present_mode(&self) -> wgpu::PresentMode {
        self.config.present_mode
    }

    /// Sets the present mode; one the surface lacks falls back (`FifoRelaxed` to `Fifo`,
    /// the others to `AutoNoVsync`). Returns the mode set.
    pub fn set_present_mode(
        &mut self,
        renderer: &crate::Renderer,
        mode: wgpu::PresentMode,
    ) -> wgpu::PresentMode {
        use wgpu::PresentMode as P;
        let mode = match mode {
            P::AutoVsync | P::AutoNoVsync => mode,
            m if self.modes.contains(&m) => m,
            P::FifoRelaxed => P::Fifo,
            _ => P::AutoNoVsync,
        };
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            self.surface
                .configure(&renderer.context().device, &self.config);
        }
        mode
    }

    /// Vertical synchronisation on (waits for the display) or off (presents at once where the
    /// display allows).
    pub fn set_vsync(&mut self, renderer: &crate::Renderer, on: bool) {
        let mode = if on {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        self.set_present_mode(renderer, mode);
    }

    /// Sets vertical sync (`Adaptive` falls back to `On` where the surface lacks it);
    /// returns what is in effect.
    pub fn set_vsync_mode(
        &mut self,
        renderer: &crate::Renderer,
        vsync: crate::VSync,
    ) -> crate::VSync {
        use crate::VSync as V;
        let mode = match vsync {
            V::Off => wgpu::PresentMode::AutoNoVsync,
            V::On => wgpu::PresentMode::AutoVsync,
            V::Adaptive => wgpu::PresentMode::FifoRelaxed,
        };
        match self.set_present_mode(renderer, mode) {
            wgpu::PresentMode::FifoRelaxed => V::Adaptive,
            wgpu::PresentMode::AutoNoVsync
            | wgpu::PresentMode::Immediate
            | wgpu::PresentMode::Mailbox => V::Off,
            _ => V::On,
        }
    }

    /// `true` when the surface offers adaptive vertical sync.
    pub fn supports_adaptive_vsync(&self) -> bool {
        self.modes.contains(&wgpu::PresentMode::FifoRelaxed)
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
