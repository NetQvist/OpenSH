//! Display quality of a frame's last steps (`documentation/rendering/graphics.md`): post
//! anti-aliasing, the render scale of the 3D image, the display gamma and the anisotropic
//! filtering of the material samplers. All of it changes live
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
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self {
            post_aa: PostAa::Off,
            render_scale: 1.0,
            gamma: 1.0,
            anisotropy: 16,
        }
    }
}

impl GraphicsSettings {
    /// The settings in range: scale and gamma clamped (a non-finite value becomes 1),
    /// anisotropy rounded down to a power of two in 1..=16.
    pub fn sanitized(self) -> Self {
        let finite = |v: f32| if v.is_finite() { v } else { 1.0 };
        let a = self.anisotropy.clamp(1, 16);
        Self {
            post_aa: self.post_aa,
            render_scale: finite(self.render_scale).clamp(MIN_RENDER_SCALE, MAX_RENDER_SCALE),
            gamma: finite(self.gamma).clamp(0.5, 2.0),
            anisotropy: 1 << (15 - a.leading_zeros()),
        }
    }

    /// `true` when the frame needs the compose pass (FXAA, a render scale other than 1 or
    /// a gamma other than 1); else the tonemap writes the output directly.
    pub fn needs_compose(&self) -> bool {
        self.post_aa != PostAa::Off
            || (self.render_scale - 1.0).abs() > 1e-3
            || (self.gamma - 1.0).abs() > 1e-3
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
        assert!(
            GraphicsSettings {
                post_aa: PostAa::Fxaa,
                ..d
            }
            .needs_compose()
        );
    }
}
