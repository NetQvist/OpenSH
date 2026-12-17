//! Display options shared by the renderer (which applies them) and the option pages (which
//! edit them): the interface's filter, sea reflections, temporal upscaling and the clouds.
//! `opensh-render` re-exports them (`graphics`, `weather`).

use std::str::FromStr;

/// Temporal upscaling: the 3D passes draw below the output's size and the temporal
/// history reconstructs the output (`documentation/rendering/temporal.md`). Any mode but
/// `Off` turns the temporal pass on and replaces the render scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Upscaling {
    /// No upscaling (the render scale applies).
    #[default]
    Off,
    /// 1/1.5 of the output per axis (44 % of the pixels).
    Quality,
    /// 1/1.7 per axis (35 %).
    Balanced,
    /// Half per axis (25 %).
    Performance,
}

impl Upscaling {
    /// The output's size over the 3D image's, per axis (1 when off).
    pub fn ratio(self) -> f32 {
        match self {
            Upscaling::Off => 1.0,
            Upscaling::Quality => 1.5,
            Upscaling::Balanced => 1.7,
            Upscaling::Performance => 2.0,
        }
    }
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

/// How the clouds are drawn (a graphics option of our own; `documentation/rendering/
/// clouds.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloudQuality {
    /// No clouds (no deck, no cloud shadows).
    Off,
    /// The 2.5D deck on a sphere shell at the cloud base (`weather.md`, "Shading").
    #[default]
    Flat,
    /// The main view's sky shows a ray-marched cloud layer over the same cloud map
    /// (the renderer's cloud pass); reflections, shadows and the light under the clouds
    /// keep the deck.
    Volumetric,
}

impl CloudQuality {
    /// Any clouds are drawn.
    pub fn on(self) -> bool {
        self != Self::Off
    }
}

impl FromStr for CloudQuality {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s.to_ascii_lowercase().as_str() {
            "off" | "none" => Self::Off,
            "flat" | "deck" => Self::Flat,
            "volumetric" | "volume" => Self::Volumetric,
            _ => return Err(format!("unknown clouds {s:?}: off, flat or volumetric")),
        })
    }
}
