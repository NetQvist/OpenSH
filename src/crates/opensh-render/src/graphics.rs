//! Display quality of a frame's last steps (`documentation/rendering/graphics.md`): post
//! anti-aliasing, the render scale of the 3D image, sharpening, the display gamma, the
//! anisotropic filtering of the material samplers and the 2D interface's scaling
//! (`documentation/rendering/ui-scaling.md`). All of it changes live
//! ([`crate::Renderer::set_graphics`]); MSAA is fixed when the renderer is made
//! ([`crate::RendererOptions::msaa_samples`]), shadows and bloom have their own settings.
//!
//! The defaults draw a frame exactly as without these settings (no extra pass), so
//! headless images stay as they were.

/// Anti-aliasing applied to the tonemapped image (edges inside textures and of alpha-tested
/// foliage, which MSAA leaves; the cheap path where MSAA costs too much).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PostAa {
    /// None.
    #[default]
    Off,
    /// Fast approximate anti-aliasing on the display-encoded image (luma edges, one pass).
    Fxaa,
}

/// Vertical synchronisation of a window surface
/// ([`crate::WindowSurface::set_vsync_mode`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VSync {
    /// Present at once (tearing possible; `Mailbox` or `Immediate`).
    #[default]
    Off,
    /// Wait for the display's refresh (`Fifo`).
    On,
    /// Wait for the refresh, but show a late frame at once (`FifoRelaxed`; `Fifo` where the
    /// surface lacks it).
    Adaptive,
}

/// How the 2D interface's images are magnified (minifying is always trilinear over the
/// mip chain; `documentation/rendering/ui-scaling.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiFilter {
    /// Catmull-Rom bicubic: smooth, faithful to painted and photographic art (the CPU
    /// raster's filter).
    #[default]
    Smooth,
    /// Edge-directed (after FSR 1 EASU): smoother diagonals and arcs on dials, scales and
    /// map art, no ringing.
    Edges,
    /// Sharp bilinear: whole texels with a one-pixel blend between them (pixel look).
    Pixels,
}

impl UiFilter {
    /// The value the 2D layer's shader reads.
    pub(crate) fn shader_value(self) -> f32 {
        match self {
            UiFilter::Smooth => 0.0,
            UiFilter::Edges => 1.0,
            UiFilter::Pixels => 2.0,
        }
    }
}

/// Reflections of hulls, buildings and the coast in the sea
/// (`documentation/rendering/reflections.md`): a planar reflection pass at sea level whose
/// picture the sea samples, distorted by the waves; the sky probe where it shows nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Reflections {
    /// Only the sky is reflected (no extra pass).
    #[default]
    Off,
    /// The reflection pass at half the 3D image's width and height.
    Low,
    /// The reflection pass at the 3D image's full size.
    High,
}

impl Reflections {
    /// The reflection picture's size for a 3D image of `width`×`height` (`None` when off).
    pub fn size(self, width: u32, height: u32) -> Option<(u32, u32)> {
        match self {
            Reflections::Off => None,
            Reflections::Low => Some((width.div_ceil(2).max(1), height.div_ceil(2).max(1))),
            Reflections::High => Some((width.max(1), height.max(1))),
        }
    }
}

/// Smallest render scale (half the output's width and height).
pub const MIN_RENDER_SCALE: f32 = 0.5;
/// Largest render scale (twice the output's width and height: 4× supersampling).
pub const MAX_RENDER_SCALE: f32 = 2.0;

/// Display quality settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GraphicsSettings {
    /// Post-process anti-aliasing.
    pub post_aa: PostAa,
    /// Size of the 3D image relative to the output, per axis ([`MIN_RENDER_SCALE`] to
    /// [`MAX_RENDER_SCALE`]); the 2D interface and overlay stay at the output's size.
    pub render_scale: f32,
    /// Display gamma: the encoded image is raised to `1 / gamma` (1 = unchanged; above 1
    /// brightens the dark tones). Clamped to 0.5..=2.
    pub gamma: f32,
    /// Anisotropic filtering of the material samplers: 1 (off), 2, 4, 8 or 16.
    pub anisotropy: u16,
    /// Contrast-adaptive sharpening of the 3D image (after FSR 1 RCAS), 0 (off) to 1
    /// (strongest); the interface is not sharpened.
    pub sharpen: f32,
    /// Magnifying filter of the 2D interface's images.
    pub ui_filter: UiFilter,
    /// Crisp text: glyphs of the interface fonts magnified with a one-pixel edge instead
    /// of a soft one ([`crate::Renderer::set_ui_texture_text`] marks the font atlases).
    pub crisp_text: bool,
    /// Surface detail on the models' textures close up, 0 (off) to 1: where a texel covers
    /// several pixels, the base texture's brightness shapes the surface (bump mapping from
    /// the texture; `documentation/rendering/ui-scaling.md`, "3D textures").
    pub surface_detail: f32,
    /// Reflections of objects in the sea (off: the sea mirrors only the sky).
    pub reflections: Reflections,
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self {
            post_aa: PostAa::Off,
            render_scale: 1.0,
            gamma: 1.0,
            anisotropy: 16,
            sharpen: 0.0,
            ui_filter: UiFilter::Smooth,
            crisp_text: false,
            surface_detail: 0.0,
            reflections: Reflections::Off,
        }
    }
}

impl GraphicsSettings {
    /// The settings in range: scale and gamma clamped (a non-finite value becomes 1),
    /// anisotropy rounded down to a power of two in 1..=16, sharpening and surface detail
    /// clamped to 0..=1 (a non-finite value becomes 0).
    pub fn sanitized(self) -> Self {
        let finite = |v: f32| if v.is_finite() { v } else { 1.0 };
        let unit = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        let a = self.anisotropy.clamp(1, 16);
        Self {
            render_scale: finite(self.render_scale).clamp(MIN_RENDER_SCALE, MAX_RENDER_SCALE),
            gamma: finite(self.gamma).clamp(0.5, 2.0),
            anisotropy: 1 << (15 - a.leading_zeros()),
            sharpen: unit(self.sharpen),
            surface_detail: unit(self.surface_detail),
            ..self
        }
    }

    /// `true` when the frame needs the compose pass (FXAA, a render scale other than 1,
    /// sharpening or a gamma other than 1); else the tonemap writes the output directly.
    pub fn needs_compose(&self) -> bool {
        self.post_aa != PostAa::Off
            || (self.render_scale - 1.0).abs() > 1e-3
            || (self.gamma - 1.0).abs() > 1e-3
            || self.sharpen > 1e-3
    }

    /// The 3D image's size for an output size (at least 1, at most
    /// [`crate::MAX_OUTPUT_SIZE`]).
    pub fn scaled_size(&self, width: u32, height: u32) -> (u32, u32) {
        if (self.render_scale - 1.0).abs() <= 1e-3 {
            return (width, height);
        }
        let s = |v: u32| {
            ((v as f32 * self.render_scale).round() as u32).clamp(1, crate::MAX_OUTPUT_SIZE)
        };
        (s(width), s(height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_need_no_compose_and_values_are_clamped() {
        let d = GraphicsSettings::default();
        assert!(!d.needs_compose());
        assert_eq!(d.scaled_size(1280, 720), (1280, 720));
        let s = GraphicsSettings {
            render_scale: 7.0,
            gamma: f32::NAN,
            anisotropy: 12,
            ..d
        }
        .sanitized();
        assert_eq!((s.render_scale, s.gamma, s.anisotropy), (2.0, 1.0, 8));
        assert!(s.needs_compose());
        assert_eq!(s.scaled_size(1280, 720), (2560, 1440));
        let half = GraphicsSettings {
            render_scale: 0.5,
            ..d
        };
        assert_eq!(half.scaled_size(1, 3), (1, 2));
        let a0 = GraphicsSettings { anisotropy: 0, ..d };
        assert_eq!(a0.sanitized().anisotropy, 1);
        let sharp = GraphicsSettings { sharpen: 3.0, ..d }.sanitized();
        assert_eq!(sharp.sharpen, 1.0);
        assert!(sharp.needs_compose());
        let nan = GraphicsSettings {
            sharpen: f32::NAN,
            ..d
        };
        assert_eq!(nan.sanitized().sharpen, 0.0);
        // Reflections: half or full size, none when off; no compose pass either way.
        assert_eq!(Reflections::Off.size(1280, 720), None);
        assert_eq!(Reflections::Low.size(1281, 721), Some((641, 361)));
        assert_eq!(Reflections::High.size(1280, 720), Some((1280, 720)));
        let refl = GraphicsSettings {
            reflections: Reflections::High,
            ..d
        };
        assert!(!refl.needs_compose());
        // The interface's filter and crisp text need no compose pass.
        let ui = GraphicsSettings {
            ui_filter: UiFilter::Edges,
            crisp_text: true,
            ..d
        };
        assert!(!ui.needs_compose());
        assert!(
            GraphicsSettings {
                post_aa: PostAa::Fxaa,
                ..d
            }
            .needs_compose()
        );
    }
}
