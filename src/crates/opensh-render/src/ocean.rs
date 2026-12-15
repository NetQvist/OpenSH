//! Ocean surface input and its CPU preparation (ADR 0009 "Ocean", ADR 0015 wave model;
//! `documentation/rendering/ocean.md`, "Ocean").
//!
//! The renderer knows nothing about the wave model: the caller hands it, per frame, the
//! evaluated grids of each periodic cascade (texel layouts as in `documentation/ocean.md`)
//! as plain slices in an [`OceanFrame`], plus the world `(x, z)` of the render frame's local
//! origin. The renderer reduces the camera's world position modulo each patch size in `f64`
//! (ADR 0013/0014), so the `f32` shader math stays exact far from the world origin.
//!
//! Preparing a grid set ([`OceanSet`], on the caller's sea worker; or at once in
//! [`crate::Renderer::set_ocean`]) builds each grid's mip chain (2×2 box) and, per mip
//! level, the slope variance that the level no longer resolves. The shader turns that variance into the
//! sun glint's roughness, so filtered (distant) waves keep their glitter instead of
//! aliasing (after E. Bruneton, F. Neyret, N. Holzschuch, "Real-time Realistic Ocean
//! Lighting using Seamless Transitions from Geometry to BRDF", Eurographics 2010).

use glam::DVec2;
use thiserror::Error;

/// Most cascades the ocean pass samples.
pub const MAX_OCEAN_CASCADES: usize = 4;

/// Largest grid resolution (cells per side) accepted.
pub const MAX_OCEAN_RESOLUTION: u32 = 4096;

/// Radius of the map sphere (ADR 0014: circumference 43,200 km), for the visual curvature
/// drop `d² / 2R` (`opensh_core::coords::curvature_drop`).
pub const MAP_RADIUS: f64 = 43_200_000.0 / std::f64::consts::TAU;

/// Mip levels of the variance table per cascade (enough for [`MAX_OCEAN_RESOLUTION`]).
pub(crate) const VARIANCE_LEVELS: usize = 16;

/// Smallest sub-grid slope variance (calm-water capillaries; keeps the glint finite).
const MIN_MICRO_SLOPE_VARIANCE: f32 = 0.002;

/// One evaluated cascade: a periodic patch of `resolution²` cells, row-major (cell `(ix, iz)`
/// at index `iz · resolution + ix`, reference point `(ix, iz) · patch_size / resolution`).
#[derive(Debug, Clone, Copy)]
pub struct OceanCascade<'a> {
    /// Patch side in metres (the patch tiles the plane).
    pub patch_size: f64,
    /// Cells per side: a power of two, 4 … [`MAX_OCEAN_RESOLUTION`].
    pub resolution: u32,
    /// `(Dx, h, Dz, ∂Dx/∂z)` per cell (metres; dimensionless).
    pub displacement: &'a [[f32; 4]],
    /// `(∂h/∂x, ∂h/∂z, ∂Dx/∂x, ∂Dz/∂z)` per cell.
    pub derivatives: &'a [[f32; 4]],
}

/// The sea surface for the frames that follow ([`crate::Renderer::set_ocean`]).
#[derive(Debug, Clone)]
pub struct OceanFrame<'a> {
    /// Cascades, largest patch first (1 … [`MAX_OCEAN_CASCADES`], equal resolutions).
    pub cascades: Vec<OceanCascade<'a>>,
    /// World `(x, z)` (ADR 0014, metres, `f64`) of the render frame's local origin: the
    /// local point `(x, y, z)` lies at world `(origin.x + x, origin.y + z)`.
    pub origin: DVec2,
    /// Local `y` of the mean sea surface (usually 0).
    pub sea_level: f32,
    /// Wind speed `U₁₀` in m/s, for the slope variance of the ripples shorter than the
    /// grids (Cox–Munk; see [`cox_munk_slope_variance`]).
    pub wind_speed: f32,
}

/// Invalid [`OceanFrame`] input.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum OceanInputError {
    /// No cascade, or more than [`MAX_OCEAN_CASCADES`].
    #[error("ocean: {0} cascades (1 to {MAX_OCEAN_CASCADES} supported)")]
    CascadeCount(usize),
    /// Resolution not a power of two in range, or different between cascades.
    #[error(
        "ocean: cascade {cascade} has resolution {resolution} (power of two 4..=4096, equal for all)"
    )]
    Resolution {
        /// Cascade index.
        cascade: usize,
        /// Its resolution.
        resolution: u32,
    },
    /// A grid has the wrong number of texels.
    #[error("ocean: cascade {cascade} has {len} texels, expected {expected}")]
    GridLength {
        /// Cascade index.
        cascade: usize,
        /// Texels given.
        len: usize,
        /// `resolution²`.
        expected: usize,
    },
    /// Non-positive or non-finite patch size, origin or sea level.
    #[error("ocean: invalid value for {0}")]
    BadValue(&'static str),
}

impl OceanFrame<'_> {
    /// Checks counts, sizes and values.
    pub fn validate(&self) -> Result<(), OceanInputError> {
        let count = self.cascades.len();
        if count == 0 || count > MAX_OCEAN_CASCADES {
            return Err(OceanInputError::CascadeCount(count));
        }
        let n = self.cascades[0].resolution;
        for (i, c) in self.cascades.iter().enumerate() {
            if !c.resolution.is_power_of_two()
                || !(4..=MAX_OCEAN_RESOLUTION).contains(&c.resolution)
                || c.resolution != n
            {
                return Err(OceanInputError::Resolution {
                    cascade: i,
                    resolution: c.resolution,
                });
            }
            let expected = (n as usize).pow(2);
            for len in [c.displacement.len(), c.derivatives.len()] {
                if len != expected {
                    return Err(OceanInputError::GridLength {
                        cascade: i,
                        len,
                        expected,
                    });
                }
            }
            if !(c.patch_size.is_finite() && c.patch_size > 0.0) {
                return Err(OceanInputError::BadValue("patch_size"));
            }
        }
        if !self.origin.is_finite() {
            return Err(OceanInputError::BadValue("origin"));
        }
        if !self.sea_level.is_finite() {
            return Err(OceanInputError::BadValue("sea_level"));
        }
        if !(self.wind_speed.is_finite() && self.wind_speed >= 0.0) {
            return Err(OceanInputError::BadValue("wind_speed"));
        }
        Ok(())
    }
}

/// Ocean quality ([`crate::Renderer::set_ocean_settings`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OceanSettings {
    /// Angular segments of the camera-centred grid (64 … 4096; 512 default, 256 cheap,
    /// 1024 high). The ring count follows from it and `max_distance`.
    pub segments: u32,
    /// Radius of the grid in metres (beyond the horizon from any ship's height).
    pub max_distance: f32,
    /// Drop the surface by `d² / 2R` on the map sphere (ADR 0014), so the sea ends at the
    /// true horizon.
    pub curvature: bool,
    /// Foam strength multiplier (0 = no foam).
    pub foam: f32,
}

impl Default for OceanSettings {
    fn default() -> Self {
        Self {
            segments: 512,
            max_distance: 100_000.0,
            curvature: true,
            foam: 1.0,
        }
    }
}

impl OceanSettings {
    /// Clamped to supported values.
    pub fn sanitized(self) -> Self {
        Self {
            segments: self.segments.clamp(64, 4096),
            max_distance: if self.max_distance.is_finite() {
                self.max_distance.clamp(100.0, 1.0e6)
            } else {
                100_000.0
            },
            curvature: self.curvature,
            foam: if self.foam.is_finite() {
                self.foam.clamp(0.0, 4.0)
            } else {
                1.0
            },
        }
    }
}

/// The sea's colours and reflectance ([`crate::Renderer::set_water_look`];
/// `documentation/rendering/ocean.md`, "Ocean", "Water look"). The game fills it from the data's
/// environment tables by sun altitude and weather (`WaterLightColor`, `WaterDarkColor`,
/// `FogColor`, and the reflection constants of `EnvData`/`EnvSim`); the default is the
/// original's open sea at noon as observed.
///
/// The colours are display colours (sRGB `0..1`) as the data gives them. The renderer uses
/// them relative to `haze`: the water body gets the hue of `light`/`dark` and their
/// brightness relative to the haze, lit by the frame's sun and sky, so the sea keeps its
/// relation to the horizon at every exposure and sun height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterLook {
    /// The lit water body, seen steeply (sRGB `0..1`).
    pub light: glam::Vec3,
    /// The water body on wave faces turned away from the light (sRGB `0..1`).
    pub dark: glam::Vec3,
    /// The haze at the horizon the body colours are relative to (sRGB `0..1`).
    pub haze: glam::Vec3,
    /// The ambient light's colour (sRGB `0..1`; the tables' `AmbientLightColor`): outdoor
    /// models' fill light takes its hue (`weather::fill_hue`). Black: no tint (the fill
    /// keeps the sky's grey-blue by day and the night's blue).
    pub ambient: glam::Vec3,
    /// The sunlight's colour (sRGB `0..1`; the tables' `SunLightColor`): a low sun takes its
    /// hue (`weather::low_sun_hue`). Black: the atmosphere model's colour.
    pub sun: glam::Vec3,
    /// The clouds' colour (sRGB `0..1`; the tables' `CloudsColor`): the cloud deck takes
    /// its hue (`weather::cloud_hue`). Black: no tint.
    pub clouds: glam::Vec3,
    /// Reflectance looking straight down (water: 0.02).
    pub reflect_min: f32,
    /// Reflectance at grazing angles (1 = a perfect mirror).
    pub reflect_max: f32,
    /// Exponent of `(1 − cos θ)` between the two (Schlick: 5).
    pub fresnel_power: f32,
    /// The wake foam's colour (sRGB `0..1`; the tables' `ShipWakeAboveWaterColor`): the
    /// foam takes its hue, its brightness stays the frame's light on it
    /// ([`Self::wake_chroma`]; `documentation/rendering/effects/wakes.md`, "Foam colour").
    pub wake: glam::Vec3,
    /// The wake foam's colour seen from under the water (sRGB `0..1`; the tables'
    /// `ShipWakeUnderWaterColor`): the underside of the foam, lit by the light coming down
    /// through it ([`Self::wake_under_linear`]; `documentation/rendering/effects/wakes.md`,
    /// "Foam from below").
    pub wake_under: glam::Vec3,
    /// The water volume seen from below the surface (`frame.wgsl`, "Water").
    pub underwater: UnderwaterLook,
}

/// Optics of the water volume, per channel R, G, B (`documentation/rendering/README.md`, "Under
/// water"): what a view ray through water keeps (`exp(−extinction·d)`), the share of the
/// extinction that scatters light into the ray (`albedo`), and how daylight fades with
/// depth (`light_falloff`). The default is clear open-ocean water (history-grade
/// constants); the game sets it from the data's under-water fog colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnderwaterLook {
    /// Beam attenuation `c = a + b` (1/m).
    pub extinction: glam::Vec3,
    /// Single-scattering albedo `b / c` (0..1).
    pub albedo: glam::Vec3,
    /// Diffuse attenuation of the daylight with depth `K_d` (1/m).
    pub light_falloff: glam::Vec3,
}

/// Scale from the luminance of the data's under-water fog colour (linear light) to the
/// water's single-scattering albedo in [`UnderwaterLook::from_fog`] (fitted with
/// [`UNDERWATER_EXPOSURE_EV`]: the far water shows about the fog colour's display values,
/// as in the original, `notes/observed/presentation/underwater.md`).
pub const UNDERWATER_FOG_GAIN: f32 = 3.0;
/// Exponent from the fog colour's display values to the albedo's hue in
/// [`UnderwaterLook::from_fog`] (fitted like [`UNDERWATER_FOG_GAIN`]).
pub const UNDERWATER_HUE_GAMMA: f32 = 1.25;
/// Daylight falloff with depth of the clearest channel in [`UnderwaterLook::from_fog`]
/// (1/m; fitted like [`UNDERWATER_FOG_GAIN`]: the floor 20 m down is dark grey-blue there).
pub const UNDERWATER_KD_BASE: f32 = 0.1;
/// Extra falloff per unit of the luminance of `ln(max / channel)` of the fog colour (1/m;
/// same fit): with [`UNDERWATER_KD_BASE`] it sets the falloff's luminance, which dims the
/// light and the water's glow with depth.
pub const UNDERWATER_KD_LUMA: f32 = 0.02;
/// Spread of the falloff between the channels per unit of `ln(max / channel)` of the fog
/// colour (1/m), around the luminance set by [`UNDERWATER_KD_LUMA`]: the light reaching a
/// surface and the light it sends to the eye lose red, then green, so a sunlit hull a few
/// metres down takes the water's blue-grey (the fog colour's hue after 10 m; fitted to the
/// observer's screenshot of the original's dived boat close up,
/// `notes/observed/presentation/underwater.md`). Before it was the luminance's 0.02 and
/// the light stayed nearly white: the hull showed its textures' raw green and rust.
pub const UNDERWATER_KD_HUE: f32 = 0.04;
/// Auto-exposure while the camera is under water: the frame is metered in full
/// (adaptation strength 1, so the water shows its fog colour at every time of day and in
/// every weather, as the original's does, instead of a fraction of the daylight's change)
/// with this compensation (EV); night stays dark at the exposure's upper limit
/// ([`UNDERWATER_MAX_EV_RAISE`]; fitted by
/// rendering the views beside a surfaced boat against an agent's screenshots of the
/// original stock game, `notes/observed/presentation/underwater.md`).
pub const UNDERWATER_EXPOSURE_EV: f32 = 0.0;
/// Raise of the auto exposure's upper limit (EV) while the camera is under water: the
/// water at sunrise and dusk is shown in full like the day's; only night stays darker
/// (fitted like [`UNDERWATER_EXPOSURE_EV`]).
pub const UNDERWATER_MAX_EV_RAISE: f32 = 2.5;
/// Exposure lift (EV) of a secondary view (the event camera) whose camera is under water
/// while it borrows the main view's above-water exposure (fitted by rendering the torpedo
/// camera's inset at noon against an agent's screenshots of the original stock game,
/// `notes/observed/combat/torpedo-camera.md`: about 60/90/110 over the water).
pub const SECONDARY_UNDERWATER_EV: f32 = 4.0;

impl Default for UnderwaterLook {
    /// Clear oceanic water: absorption of pure water (history: Pope & Fry 1997) plus a
    /// little chlorophyll (guess), Petzold's clear-ocean scattering (history), Jerlov type
    /// I–IA diffuse attenuation (history).
    fn default() -> Self {
        let a = glam::Vec3::new(0.29, 0.048, 0.018);
        let b = glam::Vec3::new(0.025, 0.032, 0.036);
        let c = a + b;
        Self {
            extinction: c,
            albedo: b / c,
            light_falloff: glam::Vec3::new(0.30, 0.052, 0.026),
        }
    }
}

impl UnderwaterLook {
    /// Clamped to sensible values (extinction and falloff 0.001 … 5 /m, albedo 0 … 0.99);
    /// non-finite values fall back to the default's.
    pub fn sanitized(self) -> Self {
        let d = Self::default();
        let v = |x: glam::Vec3, f: glam::Vec3, lo: f32, hi: f32| {
            if x.is_finite() {
                x.clamp(glam::Vec3::splat(lo), glam::Vec3::splat(hi))
            } else {
                f
            }
        };
        Self {
            extinction: v(self.extinction, d.extinction, 1e-3, 5.0),
            albedo: v(self.albedo, d.albedo, 0.0, 0.99),
            light_falloff: v(self.light_falloff, d.light_falloff, 1e-3, 5.0),
        }
    }

    /// Water whose far colour has the hue and brightness of `fog` (the data's under-water
    /// fog colour, sRGB `0..1`); `extinction` (1/m) is the same in every channel, so objects
    /// keep their own hue as they fade, like the original's distance fog. The albedo is the
    /// fog colour's luminance in linear light times [`UNDERWATER_FOG_GAIN`], in the hue of
    /// its display values raised to [`UNDERWATER_HUE_GAMMA`]. Daylight fades with depth
    /// towards the fog's hue: with `h = ln(max / channel)` of the fog colour in linear
    /// light, `K_d = KD_BASE + KD_LUMA · lum(h) + KD_HUE · (h − lum(h))`
    /// ([`UNDERWATER_KD_BASE`], [`UNDERWATER_KD_LUMA`], [`UNDERWATER_KD_HUE`]): its
    /// luminance (the glow's fade) from the first two, its spread between the channels
    /// (the light's colour on surfaces) from the third.
    pub fn from_fog(fog: glam::Vec3, extinction: f32) -> Self {
        let lin = |c: glam::Vec3| {
            glam::Vec3::new(
                srgb_to_linear(c.x),
                srgb_to_linear(c.y),
                srgb_to_linear(c.z),
            )
        };
        // Brightness from the fog colour's luminance in linear light, hue from its display
        // values raised to UNDERWATER_HUE_GAMMA (the linear values' hue came out far too
        // saturated after tone mapping, the display values' too grey).
        let top_srgb = fog.max_element();
        let tint = if top_srgb > 1e-4 {
            (fog / top_srgb).powf(UNDERWATER_HUE_GAMMA)
        } else {
            glam::Vec3::ONE
        };
        let fog = lin(fog);
        let albedo = (tint / luminance(tint).max(1e-4) * luminance(fog) * UNDERWATER_FOG_GAIN)
            .min(glam::Vec3::splat(0.95));
        // ln(max / channel), at most 3 (a channel at 5 % of the brightest); a black fog
        // colour is neutral.
        let top = fog.max_element();
        let hue = if top > 1e-4 {
            (glam::Vec3::splat(top) / fog.max(glam::Vec3::splat(top * 0.05))).ln()
        } else {
            glam::Vec3::ZERO
        };
        let hue_luma = luminance(hue);
        Self {
            extinction: glam::Vec3::splat(extinction),
            albedo,
            light_falloff: glam::Vec3::splat(UNDERWATER_KD_BASE + UNDERWATER_KD_LUMA * hue_luma)
                + UNDERWATER_KD_HUE * (hue - glam::Vec3::splat(hue_luma)),
        }
        .sanitized()
    }

    /// Distance (metres) at which a dark object fades to 1 % of its contrast in the
    /// clearest channel (`ln 100 / min(c)`).
    pub fn visibility(&self) -> f32 {
        100f32.ln() / self.extinction.min_element().max(1e-6)
    }
}

impl Default for WaterLook {
    /// The original's open sea at noon as observed (`notes/observed/presentation/environment.md`: steep
    /// water 36,55,61, the horizon 165,177,187; the dark faces a guess) with water's
    /// reflectance straight down (0.02) and the grazing rise fitted to the same
    /// observations (at most 0.9, exponent 10; Schlick's 5 made the sea at a few hundred
    /// metres far brighter than observed).
    fn default() -> Self {
        let c = |r: u8, g: u8, b: u8| glam::Vec3::new(r.into(), g.into(), b.into()) / 255.0;
        Self {
            light: c(36, 55, 61),
            dark: c(18, 33, 36),
            haze: c(165, 177, 187),
            ambient: glam::Vec3::ZERO,
            sun: glam::Vec3::ZERO,
            clouds: glam::Vec3::ZERO,
            reflect_min: 0.02,
            reflect_max: 0.9,
            fresnel_power: 10.0,
            wake: c(240, 244, 243),
            wake_under: c(200, 214, 222),
            underwater: UnderwaterLook::default(),
        }
    }
}

impl WaterLook {
    /// Clamped to sensible values (colours `0..1`, `reflect_min ≤ reflect_max ≤ 1`,
    /// power 1 … 16); non-finite values fall back to the default's.
    pub fn sanitized(self) -> Self {
        let d = Self::default();
        let col = |v: glam::Vec3, f: glam::Vec3| {
            if v.is_finite() {
                v.clamp(glam::Vec3::ZERO, glam::Vec3::ONE)
            } else {
                f
            }
        };
        let num = |v: f32, f: f32, lo: f32, hi: f32| {
            if v.is_finite() { v.clamp(lo, hi) } else { f }
        };
        let reflect_max = num(self.reflect_max, d.reflect_max, 0.0, 1.0);
        Self {
            light: col(self.light, d.light),
            dark: col(self.dark, d.dark),
            haze: col(self.haze, d.haze),
            ambient: col(self.ambient, d.ambient),
            sun: col(self.sun, d.sun),
            clouds: col(self.clouds, d.clouds),
            reflect_min: num(self.reflect_min, d.reflect_min, 0.0, reflect_max),
            reflect_max,
            fresnel_power: num(self.fresnel_power, d.fresnel_power, 1.0, 16.0),
            wake: col(self.wake, d.wake),
            wake_under: col(self.wake_under, d.wake_under),
            underwater: self.underwater.sanitized(),
        }
    }

    /// How much brighter the wake foam is than the lit water body in the data: the
    /// luminance of [`Self::wake`] over that of [`Self::light`] in linear light (stock: about
    /// 23 by day, 10 at night). 0 without a water colour.
    pub fn wake_over_body(&self) -> f32 {
        let lum = |c: glam::Vec3| {
            0.2126 * srgb_to_linear(c.x)
                + 0.7152 * srgb_to_linear(c.y)
                + 0.0722 * srgb_to_linear(c.z)
        };
        let (w, b) = (lum(self.wake), lum(self.light));
        if b > 1e-5 && w.is_finite() {
            (w / b).min(200.0)
        } else {
            0.0
        }
    }

    /// The wake foam's colour seen from under the water ([`Self::wake_under`]) in linear
    /// light: the share of the light through the surface its underside sends down.
    pub fn wake_under_linear(&self) -> glam::Vec3 {
        glam::Vec3::new(
            srgb_to_linear(self.wake_under.x),
            srgb_to_linear(self.wake_under.y),
            srgb_to_linear(self.wake_under.z),
        )
    }

    /// The wake foam's hue: [`Self::wake`] in linear light over its luminance (Rec. 709),
    /// each channel at most 2.5 (white: about 1 in each; the stock table's night blue
    /// 50, 75, 101 about 0.5, 1.05, 2.0, the dusk 202, 172, 159 about 1.35, 0.94, 0.82).
    /// Black or invalid: white.
    pub fn wake_chroma(&self) -> glam::Vec3 {
        let lin = glam::Vec3::new(
            srgb_to_linear(self.wake.x),
            srgb_to_linear(self.wake.y),
            srgb_to_linear(self.wake.z),
        );
        let lum = lin.dot(glam::Vec3::new(0.2126, 0.7152, 0.0722));
        if lum.is_finite() && lum > 1e-4 {
            (lin / lum).min(glam::Vec3::splat(2.5))
        } else {
            glam::Vec3::ONE
        }
    }

    /// The body colours as linear reflectances relative to the haze: each colour in
    /// linear light divided by the haze's luminance (at most 1 per channel).
    pub(crate) fn relative_body(&self) -> (glam::Vec3, glam::Vec3) {
        let lin = |c: glam::Vec3| {
            glam::Vec3::new(
                srgb_to_linear(c.x),
                srgb_to_linear(c.y),
                srgb_to_linear(c.z),
            )
        };
        let haze = luminance(lin(self.haze)).max(HAZE_LUMINANCE_FLOOR);
        let rel = |c| (lin(c) / haze).min(glam::Vec3::ONE);
        (rel(self.light), rel(self.dark))
    }
}

/// Least haze luminance the body colours are measured against ([`WaterLook::relative_body`]):
/// low enough that the night tables' near-black haze (0, 2, 9 at 15° below) leaves the
/// water brighter than the sky, as observed (the original's night sea about 10, 18, 24 under
/// a 4, 5, 6 sky, `notes/observed/presentation/daylight.md`); not so low that the body's
/// per-channel limit of 1 greys its teal.
const HAZE_LUMINANCE_FLOOR: f32 = 0.008;

/// Weight of the smallest cascade's slopes in the shading normal. The rest of their
/// variance goes into the glint's roughness, so the short ripples widen the glitter
/// instead of drawing a fine, high-contrast pattern of dashes over the whole sea (fitted to
/// the original's soft surface, `notes/observed/presentation/environment.md`).
pub(crate) const DETAIL_WEIGHT: f32 = 0.55;
/// Weight of the middle cascade's slopes in the shading normal (with three or more
/// cascades); the rest of their variance goes into the glint like [`DETAIL_WEIGHT`]'s.
pub(crate) const MID_WEIGHT: f32 = 0.7;
/// The smallest cascade is shaded from two copies blended by a large-scale noise: itself and
/// one turned by this angle (radians) and scaled by [`DETAIL_SCALE`], so its 37.5 m patch
/// does not repeat visibly.
pub(crate) const DETAIL_TURN: f64 = 1.1;
/// Scale of the turned copy (world metres per patch metre).
pub(crate) const DETAIL_SCALE: f64 = 0.77;
/// Strength of the light through thin sunlit crests relative to the physical guess.
pub(crate) const CREST_STRENGTH: f32 = 0.3;

/// Texture offset of the camera in the turned and scaled copy of a cascade
/// ([`DETAIL_TURN`], [`DETAIL_SCALE`]): the copy at world `w` samples the cascade at
/// `S·R·w`, reduced in `f64` like [`cascade_offset`].
pub(crate) fn detail_offset(camera: DVec2, patch_size: f64, resolution: u32) -> [f32; 2] {
    let (s, c) = DETAIL_TURN.sin_cos();
    let turned = DVec2::new(c * camera.x - s * camera.y, s * camera.x + c * camera.y);
    cascade_offset(turned * DETAIL_SCALE, patch_size, resolution)
}

/// Scale from the haze-relative body colours ([`WaterLook`]) to reflectances under a
/// frame's light: `π · L_horizon / E`, with `L_horizon` the sky's mean radiance 1.5° above
/// the horizon (4 azimuths) and `E` the sun and sky irradiance on the water. A body of the
/// resulting reflectance then shows the colour's brightness relative to the horizon haze,
/// as the data's colours do, at any sun height. With a flat background colour the
/// hemisphere's mean sky radiance stands in for the horizon. `glow` is the direction-less
/// radiance the weather adds to the whole sky (night glow, twilight glow, moonlit air,
/// `weather::twilight_glow`): it lights the horizon and the water alike, so through twilight
/// and at night the body keeps its colour relative to the horizon instead of rising to the
/// clamp (the night sea read brighter than its sky). Under an overcast deck (`deck`, its
/// share of the sky) the horizon is the deck's own even light, whose radiance is the
/// irradiance it gives over π: the scale goes to 1 with the deck's share (the clear sky's
/// ratio at a low sun made the sea under the deck several times as bright as its sky).
pub(crate) fn body_scale(lighting: &crate::scene::Lighting, glow: glam::Vec3, deck: f32) -> f32 {
    let deck = deck.clamp(0.0, 1.0);
    clear_body_scale(lighting, glow) * (1.0 - deck) + deck
}

/// [`body_scale`] under a clear sky.
fn clear_body_scale(lighting: &crate::scene::Lighting, glow: glam::Vec3) -> f32 {
    use std::f32::consts::PI;
    let l = lighting.direction_to_sun;
    let e = lighting.sun_color * l.y.max(0.0) + PI * (lighting.sky_color + glow);
    let horizon = match lighting.background {
        crate::scene::Background::Sky(sky) => {
            let el = 1.5f32.to_radians();
            (0..4)
                .map(|i| {
                    let az = i as f32 * std::f32::consts::FRAC_PI_2 + 0.4;
                    let dir = glam::Vec3::new(el.cos() * az.sin(), el.sin(), -el.cos() * az.cos());
                    crate::sky::radiance(crate::sky::MIN_ALTITUDE, dir, l, &sky)
                })
                .sum::<glam::Vec3>()
                / 4.0
        }
        crate::scene::Background::Color(_) => lighting.sky_color,
    } + glow;
    let e = luminance(e);
    if e > 1e-9 {
        (PI * luminance(horizon) / e).clamp(0.0, 4.0)
    } else {
        1.0
    }
}

/// Relative luminance (Rec. 709) of a linear colour.
pub(crate) fn luminance(c: glam::Vec3) -> f32 {
    c.dot(glam::Vec3::new(0.2126, 0.7152, 0.0722))
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Total mean-square slope of a clean sea surface at wind speed `u` (m/s, at 12.5 m), from
/// C. Cox and W. Munk, "Measurement of the roughness of the sea surface from photographs
/// of the sun's glitter", J. Opt. Soc. Am. 44 (1954): `0.003 + 5.12·10⁻³ U`.
pub fn cox_munk_slope_variance(u: f32) -> f32 {
    0.003 + 5.12e-3 * u.max(0.0)
}

/// Share of the sea surface whose waves break into whitecaps at wind speed `u` (m/s, at
/// 10 m): the original's sea, *our fit* to observations of the original stock game
/// (`notes/observed/presentation/sea-state.md`: none at 3 m/s, white patches over a few per
/// cent of the near sea at 10 m/s, white crests all over at 15 m/s), several times the
/// open ocean's (Monahan & O'Muircheartaigh 1980, `3.84·10⁻⁶ U^3.41`: 1 % at 10 m/s, 4 %
/// at 15 m/s). Linear between the rows of [`WHITECAP_COVERAGE`], none below
/// [`WHITECAP_ONSET`], at most the last row's.
pub fn whitecap_coverage(u: f32) -> f32 {
    let u = u.max(0.0);
    if u <= WHITECAP_ONSET {
        return 0.0;
    }
    let mut prev = (WHITECAP_ONSET, 0.0);
    for &(w, c) in &WHITECAP_COVERAGE {
        if u <= w {
            return prev.1 + (c - prev.1) * (u - prev.0) / (w - prev.0);
        }
        prev = (w, c);
    }
    prev.1
}

/// Wind speed (m/s at 10 m) below which there are no whitecaps (history: open-ocean
/// observations put the onset of breaking at 3 to 4 m/s; the original shows none at 3 m/s).
pub const WHITECAP_ONSET: f32 = 3.5;

/// `(wind m/s, whitecap coverage)` above [`WHITECAP_ONSET`] (*our fit*, see
/// [`whitecap_coverage`]).
const WHITECAP_COVERAGE: [(f32, f32); 6] = [
    (5.0, 0.004),
    (8.0, 0.02),
    (10.0, 0.04),
    (12.0, 0.06),
    (15.0, 0.09),
    (20.0, 0.13),
];

/// Strength (0 … 1) of the foam streaks blown along the wind at wind speed `u` (m/s): none
/// up to 10 m/s, full from 17 m/s (Beaufort 6 to 8: "foam blown in streaks along the
/// wind", `notes/history/weather-and-sea.md`; the original's storm, 15 m/s, shows them).
pub fn foam_streaks(u: f32) -> f32 {
    let t = ((u - 10.0) / 7.0).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Widest Jacobian range over which whitecap foam ramps in around the threshold.
pub(crate) const FOAM_EDGE: f32 = 0.12;

/// Where whitecap foam starts and how sharply: the Jacobian threshold below which the
/// requested coverage lies, and the width of the ramp around it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FoamRamp {
    pub threshold: f32,
    pub edge: f32,
    /// Unit `(x, z)` axis the waves run along (sign unknown), from the displacement
    /// derivatives: the axis foam is smeared and streaked along.
    pub axis: [f32; 2],
}

// ---- CPU preparation -------------------------------------------------------------------

/// Mip levels of a `n²` grid down to 1×1.
pub(crate) fn mip_levels(n: u32) -> u32 {
    n.max(1).ilog2() + 1
}

/// The next mip level of a row-major `n²` grid (2×2 box average; `n` even).
pub(crate) fn downsample(n: usize, src: &[[f32; 4]], dst: &mut Vec<[f32; 4]>) {
    let m = n / 2;
    dst.clear();
    dst.reserve(m * m);
    for z in 0..m {
        let (r0, r1) = (2 * z * n, (2 * z + 1) * n);
        for x in 0..m {
            let (a, b, c, d) = (
                src[r0 + 2 * x],
                src[r0 + 2 * x + 1],
                src[r1 + 2 * x],
                src[r1 + 2 * x + 1],
            );
            dst.push(std::array::from_fn(|i| {
                0.25 * ((a[i] + b[i]) + (c[i] + d[i]))
            }));
        }
    }
}

/// Mean `(∂h/∂x)² + (∂h/∂z)²` over a derivatives grid.
fn mean_square_slope(grid: &[[f32; 4]]) -> f64 {
    let sum: f64 = grid
        .iter()
        .map(|t| f64::from(t[0]).powi(2) + f64::from(t[1]).powi(2))
        .sum();
    sum / grid.len().max(1) as f64
}

/// One cascade prepared for upload: mip levels 1… of both grids and the slope variance
/// each level leaves unresolved.
#[derive(Debug, Default)]
pub(crate) struct PreparedCascade {
    pub displacement_mips: Vec<Vec<[f32; 4]>>,
    pub derivative_mips: Vec<Vec<[f32; 4]>>,
    /// Per level (0 = full resolution): mean square slope of level 0 minus that of the
    /// level, i.e. the slope variance lost by averaging; padded with the last value.
    pub unresolved: [f32; VARIANCE_LEVELS],
    /// Mean `h²` (m²).
    pub height_variance: f32,
}

impl PreparedCascade {
    /// Rebuilds the mips and the variance table from a cascade (allocations are reused).
    pub fn prepare(&mut self, c: &OceanCascade<'_>) {
        let n = c.resolution as usize;
        let levels = mip_levels(c.resolution) as usize;
        for mips in [&mut self.displacement_mips, &mut self.derivative_mips] {
            mips.resize_with(levels - 1, Vec::new);
        }
        for (src0, mips) in [
            (c.displacement, &mut self.displacement_mips),
            (c.derivatives, &mut self.derivative_mips),
        ] {
            let mut size = n;
            for level in 0..levels - 1 {
                let (done, rest) = mips.split_at_mut(level);
                let src = if level == 0 { src0 } else { &done[level - 1] };
                downsample(size, src, &mut rest[0]);
                size /= 2;
            }
        }
        let total = mean_square_slope(c.derivatives);
        self.unresolved = [0.0; VARIANCE_LEVELS];
        let mut last = 0.0;
        for (level, v) in self.unresolved.iter_mut().enumerate() {
            if level >= 1 && level < levels {
                let kept = mean_square_slope(&self.derivative_mips[level - 1]);
                last = (total - kept).max(0.0) as f32;
            }
            *v = last;
        }
        let h2: f64 = c
            .displacement
            .iter()
            .map(|t| f64::from(t[1]).powi(2))
            .sum::<f64>()
            / (n * n) as f64;
        self.height_variance = h2 as f32;
    }

    /// Total slope variance of the cascade (what its coarsest level leaves unresolved).
    pub fn total_slope_variance(&self) -> f32 {
        self.unresolved[VARIANCE_LEVELS - 1]
    }
}

/// Sub-grid slope variance for a frame: Cox–Munk's total minus what the grids hold,
/// at least [`MIN_MICRO_SLOPE_VARIANCE`].
pub(crate) fn micro_slope_variance(wind_speed: f32, grid_total: f32) -> f32 {
    (cox_munk_slope_variance(wind_speed) - grid_total).max(MIN_MICRO_SLOPE_VARIANCE)
}

/// Sample points per side for [`foam_threshold`].
const FOAM_SAMPLES: usize = 64;

/// Bilinear sample of a periodic row-major `n²` grid at cell coordinates `(x, z)`.
fn sample_periodic(grid: &[[f32; 4]], n: usize, x: f64, z: f64) -> [f32; 4] {
    let (x0, z0) = (x.floor(), z.floor());
    let (fx, fz) = ((x - x0) as f32, (z - z0) as f32);
    let wrap = |v: f64| (v as i64).rem_euclid(n as i64) as usize;
    let (x0, z0) = (wrap(x0), wrap(z0));
    let (x1, z1) = ((x0 + 1) % n, (z0 + 1) % n);
    let at = |x: usize, z: usize| grid[z * n + x];
    let (a, b, c, d) = (at(x0, z0), at(x1, z0), at(x0, z1), at(x1, z1));
    std::array::from_fn(|i| {
        let top = a[i] + (b[i] - a[i]) * fx;
        let bottom = c[i] + (d[i] - c[i]) * fx;
        top + (bottom - top) * fz
    })
}

/// The Jacobian below which the fraction `coverage` of the surface lies, so that whitecaps
/// (foam where the Jacobian is lower) cover that fraction. The Jacobian is that of the
/// [`foam_cascades`] (whitecaps break on the larger waves, not on the shortest ripples).
/// Estimated from a fixed set of points over the largest patch (deterministic).
///
/// The ramp is [`FOAM_EDGE`] wide, narrowed to the Jacobian's standard deviation over the
/// samples: on a calm sea the Jacobian hardly varies, and a fixed ramp would spread foam
/// over most of the surface. Without coverage the threshold lies far below every sample.
#[cfg(test)]
pub(crate) fn foam_ramp(frame: &OceanFrame<'_>, coverage: f32) -> FoamRamp {
    if coverage <= 0.0 {
        return NO_FOAM;
    }
    foam_ramp_of(&foam_samples(frame), None, coverage, &mut Vec::new())
}

/// No whitecaps: a threshold far below every Jacobian.
const NO_FOAM: FoamRamp = FoamRamp {
    threshold: -1000.0,
    edge: FOAM_EDGE,
    axis: [1.0, 0.0],
};

/// The displacement derivatives `(∂Dx/∂z, ∂Dx/∂x, ∂Dz/∂z)` of the [`foam_cascades`],
/// summed, at [`foam_ramp`]'s fixed points (linear in the grids, so the samples of two
/// grid sets blend into those of the blended grids).
pub(crate) fn foam_samples(frame: &OceanFrame<'_>) -> Vec<[f32; 3]> {
    let Some(first) = frame.cascades.first() else {
        return Vec::new();
    };
    let k = FOAM_SAMPLES;
    let mut samples = Vec::with_capacity(k * k);
    for i in 0..k {
        for j in 0..k {
            // A lattice skewed by irrational steps, so it does not line up with the grids.
            let x = (i as f64 + 0.618_034 * j as f64 / k as f64) / k as f64 * first.patch_size;
            let z = (j as f64 + 0.414_214 * i as f64 / k as f64) / k as f64 * first.patch_size;
            let (mut dxz, mut dxx, mut dzz) = (0.0f32, 0.0f32, 0.0f32);
            for c in &frame.cascades[..foam_cascades(frame.cascades.len())] {
                let n = c.resolution as usize;
                let cell = c.patch_size / n as f64;
                let (cx, cz) = (x / cell, z / cell);
                // The shader reads the folds no finer than WHITECAP_TEXEL: a box of `b`
                // cells, as its mip level of that texel.
                let b = whitecap_box(cell);
                let w = 1.0 / (b * b) as f32;
                for (u, v) in (0..b * b).map(|i| (i % b, i / b)) {
                    let ox = u as f64 - 0.5 * (b - 1) as f64;
                    let oz = v as f64 - 0.5 * (b - 1) as f64;
                    dxz += w * sample_periodic(c.displacement, n, cx + ox, cz + oz)[3];
                    let g = sample_periodic(c.derivatives, n, cx + ox, cz + oz);
                    dxx += w * g[2];
                    dzz += w * g[3];
                }
            }
            samples.push([dxz, dxx, dzz]);
        }
    }
    samples
}

/// Finest texel (m) whitecaps read the folds at (`ocean.wgsl` `WHITECAP_TEXEL`): the folds
/// of the larger waves, which break, not of every short wave (read at full resolution,
/// whitecaps sat in rows on the crests of the 8–15 m waves).
pub(crate) const WHITECAP_TEXEL: f64 = 4.0;

/// Cells per side of the box [`foam_samples`] averages a cascade of cell size `cell` over:
/// its mip level whose texels are about [`WHITECAP_TEXEL`] (as the shader rounds it).
fn whitecap_box(cell: f64) -> usize {
    1 << ((WHITECAP_TEXEL / cell).log2().round().max(0.0) as u32)
}

/// [`foam_ramp`] from [`foam_samples`], blended towards `other`'s by its weight when given
/// (`scratch` holds the Jacobians).
pub(crate) fn foam_ramp_of(
    samples: &[[f32; 3]],
    other: Option<(&[[f32; 3]], f32)>,
    coverage: f32,
    scratch: &mut Vec<f32>,
) -> FoamRamp {
    if coverage <= 0.0 || samples.is_empty() {
        return NO_FOAM;
    }
    let jacobian = |[dxz, dxx, dzz]: [f32; 3]| (1.0 + dxx) * (1.0 + dzz) - dxz * dxz;
    // The axis: for one wave along (cos θ, sin θ), ∂Dx/∂x ∝ cos²θ, ∂Dz/∂z ∝ sin²θ and
    // ∂Dx/∂z ∝ cos θ sin θ, so ⟨dxx² − dzz²⟩ ∝ cos 2θ and ⟨2 dxz (dxx + dzz)⟩ ∝ sin 2θ.
    let (mut c2, mut s2) = (0.0f64, 0.0f64);
    let mut take = |[dxz, dxx, dzz]: [f32; 3]| {
        c2 += f64::from(dxx * dxx - dzz * dzz);
        s2 += f64::from(2.0 * dxz * (dxx + dzz));
        jacobian([dxz, dxx, dzz])
    };
    scratch.clear();
    match other {
        Some((b, w)) if b.len() == samples.len() => {
            scratch.extend(
                samples
                    .iter()
                    .zip(b)
                    .map(|(p, q)| take(std::array::from_fn(|i| p[i] + (q[i] - p[i]) * w))),
            );
        }
        _ => scratch.extend(samples.iter().map(|&p| take(p))),
    }
    let theta = 0.5 * s2.atan2(c2);
    let axis = [theta.cos() as f32, theta.sin() as f32];
    let jacobians = &mut scratch[..];
    let count = jacobians.len() as f32;
    let mean = jacobians.iter().sum::<f32>() / count;
    let std = (jacobians.iter().map(|j| (j - mean).powi(2)).sum::<f32>() / count).sqrt();
    let edge = std.clamp(1e-4, FOAM_EDGE);
    let threshold = quantile(jacobians, coverage);
    FoamRamp {
        threshold,
        edge,
        axis,
    }
}

/// The `coverage` quantile of `jacobians` (reordered), interpolated; below the lowest
/// sample it is extrapolated downwards.
fn quantile(jacobians: &mut [f32], coverage: f32) -> f32 {
    let rank = coverage.clamp(0.0, 1.0) * jacobians.len() as f32;
    let i = rank.floor() as usize;
    if i + 1 >= jacobians.len() {
        return jacobians.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    }
    // The `i`-th and `i + 1`-th smallest (a selection, not a full sort).
    let (_, &mut lo, rest) = jacobians.select_nth_unstable_by(i, f32::total_cmp);
    let hi = rest.iter().copied().fold(f32::INFINITY, f32::min);
    // Interpolated quantile; below the lowest sample, extrapolate (no foam at coverage 0).
    let f = rank - i as f32;
    if i == 0 {
        lo - (hi - lo) * (1.0 - f) * 4.0
    } else {
        lo + (hi - lo) * f
    }
}

/// The wave displacement of the last [`OceanFrame`], kept on the CPU to find the height of
/// the sea surface above a point (the camera: above or under water).
#[derive(Debug, Clone, Default)]
pub(crate) struct HeightProbe {
    /// Per cascade: patch size, cells per side, `(Dx, h, Dz)` per cell.
    cascades: Vec<(f64, usize, Vec<[f32; 3]>)>,
}

impl HeightProbe {
    /// Copies the displacement of `frame`'s cascades (reusing the buffers).
    pub(crate) fn update(&mut self, frame: &OceanFrame<'_>) {
        self.cascades
            .resize_with(frame.cascades.len(), Default::default);
        for (dst, c) in self.cascades.iter_mut().zip(&frame.cascades) {
            dst.0 = c.patch_size;
            dst.1 = c.resolution as usize;
            dst.2.clear();
            dst.2
                .extend(c.displacement.iter().map(|d| [d[0], d[1], d[2]]));
        }
    }

    /// Displacement `(Dx, h, Dz)` of the surface point whose undisplaced reference point is
    /// world `(x, z)` (metres, relative to the frame's origin is fine: patches tile).
    pub(crate) fn displacement(&self, world: DVec2) -> [f32; 3] {
        let mut d = [0.0f32; 3];
        for (patch, n, grid) in &self.cascades {
            let cell = patch / *n as f64;
            let s = sample_periodic3(grid, *n, world.x / cell, world.y / cell);
            for i in 0..3 {
                d[i] += s[i];
            }
        }
        d
    }

    /// Height of the displaced surface above the mean sea level at world `(x, z)`: finds the
    /// reference point whose horizontal displacement lands on `(x, z)` by fixed-point
    /// iteration (the choppy waves move points sideways by less than their spacing).
    pub(crate) fn height_at(&self, world: DVec2) -> f32 {
        if self.cascades.is_empty() {
            return 0.0;
        }
        solve_height(world, |p| self.displacement(p))
    }

    /// [`Self::height_at`] of the surface blended from `a` towards `b` by `w` (the
    /// displacements blended at each sample: the same as a probe of blended grids, up to
    /// rounding).
    pub(crate) fn height_at_mix(a: &Self, b: &Self, w: f32, world: DVec2) -> f32 {
        if a.cascades.is_empty() {
            return b.height_at(world);
        }
        solve_height(world, |p| {
            let (x, y) = (a.displacement(p), b.displacement(p));
            std::array::from_fn(|i| x[i] + (y[i] - x[i]) * w)
        })
    }
}

/// The height of the displaced surface over `world`, by fixed-point iteration on the
/// reference point (`displacement` gives `(Dx, h, Dz)` at a reference point).
fn solve_height(world: DVec2, displacement: impl Fn(DVec2) -> [f32; 3]) -> f32 {
    let mut reference = world;
    for _ in 0..4 {
        let d = displacement(reference);
        reference = world - DVec2::new(f64::from(d[0]), f64::from(d[2]));
    }
    displacement(reference)[1]
}

/// Bilinear sample of a periodic row-major `n²` grid of 3-vectors at cell coordinates.
fn sample_periodic3(grid: &[[f32; 3]], n: usize, x: f64, z: f64) -> [f32; 3] {
    if grid.len() < n * n || n == 0 {
        return [0.0; 3];
    }
    let (x0, z0) = (x.floor(), z.floor());
    let (fx, fz) = ((x - x0) as f32, (z - z0) as f32);
    let wrap = |v: f64| (v as i64).rem_euclid(n as i64) as usize;
    let (x0, z0) = (wrap(x0), wrap(z0));
    let (x1, z1) = ((x0 + 1) % n, (z0 + 1) % n);
    let at = |x: usize, z: usize| grid[z * n + x];
    let (a, b, c, d) = (at(x0, z0), at(x1, z0), at(x0, z1), at(x1, z1));
    std::array::from_fn(|i| {
        let top = a[i] + (b[i] - a[i]) * fx;
        let bottom = c[i] + (d[i] - c[i]) * fx;
        top + (bottom - top) * fz
    })
}

/// Cascades whose Jacobian makes foam: all but the smallest, when there are several.
pub(crate) fn foam_cascades(count: usize) -> usize {
    if count > 1 { count - 1 } else { count }
}

/// Texture-coordinate offset of a cascade for a camera at world `(x, z)` = `camera`: the
/// shader samples at `(p − camera) / patch + offset` for a camera-relative reference point
/// `p − camera`. Reduced in `f64`, so it is exact anywhere in the world; includes the
/// half-texel shift between cell corners (the grid's reference points) and texel centres.
pub(crate) fn cascade_offset(camera: DVec2, patch_size: f64, resolution: u32) -> [f32; 2] {
    let p = camera.rem_euclid(DVec2::splat(patch_size)) / patch_size;
    let half = 0.5 / f64::from(resolution);
    [(p.x + half) as f32, (p.y + half) as f32]
}

/// Grid ring spacing: radial step over angular step at the same radius. Radial steps are
/// foreshortened by the grazing view, so they can be longer than the angular ones.
const RADIAL_ASPECT: f32 = 3.0;
/// Radius of the first ring around the centre vertex (metres).
const FIRST_RING: f32 = 0.25;

/// The camera-centred polar grid in the `(x, z)` plane, relative to the camera: a centre
/// vertex and rings of `segments` vertices whose radius grows geometrically from
/// [`FIRST_RING`] to at least `max_distance`, so cells keep a roughly constant size on
/// screen. Triangles wind counter-clockwise seen from above (+Y normal).
pub(crate) fn polar_grid(segments: u32, max_distance: f32) -> (Vec<[f32; 2]>, Vec<u32>) {
    let a = segments.max(3) as usize;
    let step = std::f32::consts::TAU / a as f32;
    let growth = 1.0 + RADIAL_ASPECT * step;
    let mut radii = vec![FIRST_RING];
    while *radii.last().expect("non-empty") < max_distance {
        let r = radii.last().expect("non-empty") * growth;
        radii.push(r.min(max_distance.max(FIRST_RING)));
        if r >= max_distance {
            break;
        }
    }
    let mut vertices = Vec::with_capacity(1 + radii.len() * a);
    vertices.push([0.0, 0.0]);
    for r in &radii {
        for j in 0..a {
            let (s, c) = (j as f32 * step).sin_cos();
            vertices.push([r * c, r * s]);
        }
    }
    let ring = |i: usize, j: usize| (1 + i * a + j % a) as u32;
    let mut indices = Vec::with_capacity(a * 3 * (1 + 2 * (radii.len() - 1)));
    for j in 0..a {
        indices.extend_from_slice(&[0, ring(0, j + 1), ring(0, j)]);
    }
    for i in 0..radii.len() - 1 {
        for j in 0..a {
            let (p, q) = (ring(i, j), ring(i, j + 1));
            let (r, s) = (ring(i + 1, j), ring(i + 1, j + 1));
            indices.extend_from_slice(&[p, q, r, q, s, r]);
        }
    }
    (vertices, indices)
}

pub(crate) mod set;
pub(crate) use set::texel_offset;
pub use set::{OceanBlend, OceanSet, OceanTexels, OceanUploader};

#[cfg(test)]
mod mesh_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_look_sanitizes_and_is_relative_to_the_haze() {
        let bad = WaterLook {
            light: glam::Vec3::splat(f32::NAN),
            reflect_min: 0.8,
            reflect_max: 0.5,
            fresnel_power: 100.0,
            ..WaterLook::default()
        }
        .sanitized();
        assert_eq!(bad.light, WaterLook::default().light);
        assert_eq!((bad.reflect_min, bad.reflect_max), (0.5, 0.5));
        assert_eq!(bad.fresnel_power, 16.0);
        let murky = UnderwaterLook {
            extinction: glam::Vec3::new(f32::NAN, 0.0, 0.0),
            albedo: glam::Vec3::splat(2.0),
            ..UnderwaterLook::default()
        }
        .sanitized();
        assert_eq!(murky.extinction, UnderwaterLook::default().extinction);
        assert_eq!(murky.albedo, glam::Vec3::splat(0.99));
        // Clear ocean: a dark hull fades within about 60-90 m (the blue channel).
        let v = UnderwaterLook::default().visibility();
        assert!((60.0..100.0).contains(&v), "{v}");
        // The haze itself is about its own luminance (1); darker water much less.
        let look = WaterLook {
            light: glam::Vec3::splat(0.5),
            haze: glam::Vec3::splat(0.5),
            ..WaterLook::default()
        };
        let (light, dark) = look.relative_body();
        assert!(
            (light - glam::Vec3::ONE).abs().max_element() < 1e-4,
            "{light}"
        );
        assert!(dark.max_element() < 0.1, "{dark}");
        // The wake foam's hue from the data's colour: white by day, blue at night.
        let c = |r: f32, g: f32, b: f32| glam::Vec3::new(r, g, b) / 255.0;
        let day = WaterLook::default().wake_chroma();
        assert!((day - glam::Vec3::ONE).abs().max_element() < 0.06, "{day}");
        let night_look = WaterLook {
            wake: c(50.0, 75.0, 101.0),
            light: c(11.0, 20.0, 21.0),
            ..WaterLook::default()
        };
        let night = night_look.wake_chroma();
        // About ten times the water body's brightness at night, twenty by day.
        let ratio = night_look.wake_over_body();
        assert!(ratio > 8.0 && ratio < 13.0, "{ratio}");
        let day = WaterLook::default().wake_over_body();
        assert!(day > 18.0 && day < 30.0, "{day}");
        assert!(night.z > 1.8 && night.x < 0.6, "{night}");
        let black = WaterLook {
            wake: glam::Vec3::ZERO,
            ..WaterLook::default()
        };
        assert_eq!(black.wake_chroma(), glam::Vec3::ONE);
    }

    #[test]
    fn body_scale_follows_the_horizon_over_the_irradiance() {
        use crate::scene::{Background, Lighting};
        use crate::sky::{SkyDesc, sun_direction};
        let noon = Lighting::daylight(sun_direction(160.0, 60.0), SkyDesc::default());
        let k = body_scale(&noon, glam::Vec3::ZERO, 0.0);
        assert!(k > 0.05 && k < 2.0, "{k}");
        // Low sun: less light on the water relative to the horizon.
        let low = Lighting::daylight(sun_direction(160.0, 5.0), SkyDesc::default());
        assert!(body_scale(&low, glam::Vec3::ZERO, 0.0) > k);
        let flat = Lighting {
            background: Background::Color(glam::Vec3::ONE),
            ..noon
        };
        assert!(body_scale(&flat, glam::Vec3::ZERO, 0.0).is_finite());
        // Under a full deck the horizon is the deck's even light: the scale is 1.
        assert!((body_scale(&low, glam::Vec3::ZERO, 1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn detail_offset_is_reduced_into_the_patch() {
        // The turned copy repeats with the patch: a camera move by a whole patch along the
        // turned, scaled axes leaves the offset unchanged.
        let (s, c) = DETAIL_TURN.sin_cos();
        let step = DVec2::new(c, -s) * (37.5 / DETAIL_SCALE);
        let a = detail_offset(DVec2::new(10.0, -3.0), 37.5, 256);
        let b = detail_offset(DVec2::new(10.0, -3.0) + step, 37.5, 256);
        assert!(
            (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5,
            "{a:?} {b:?}"
        );
        for v in detail_offset(DVec2::new(2.5e6, -1.2e6), 37.5, 256) {
            assert!((0.0..=1.01).contains(&v), "{v}");
        }
    }

    fn cascade<'a>(n: u32, d: &'a [[f32; 4]], g: &'a [[f32; 4]]) -> OceanCascade<'a> {
        OceanCascade {
            patch_size: 10.0,
            resolution: n,
            displacement: d,
            derivatives: g,
        }
    }

    #[test]
    fn validation() {
        let grid = vec![[0.0f32; 4]; 16];
        let ok = OceanFrame {
            cascades: vec![cascade(4, &grid, &grid)],
            origin: DVec2::new(1e7, -3e6),
            sea_level: 0.0,
            wind_speed: 5.0,
        };
        assert_eq!(ok.validate(), Ok(()));
        let mut bad = ok.clone();
        bad.cascades.clear();
        assert_eq!(bad.validate(), Err(OceanInputError::CascadeCount(0)));
        let mut bad = ok.clone();
        bad.cascades[0].resolution = 8;
        assert!(matches!(
            bad.validate(),
            Err(OceanInputError::GridLength { len: 16, .. })
        ));
        let mut bad = ok.clone();
        bad.cascades.push(cascade(8, &grid, &grid));
        assert!(matches!(
            bad.validate(),
            Err(OceanInputError::Resolution { cascade: 1, .. })
        ));
        let mut bad = ok.clone();
        bad.cascades[0].patch_size = 0.0;
        assert!(bad.validate().is_err());
        let mut bad = ok;
        bad.wind_speed = f32::NAN;
        assert!(bad.validate().is_err());
    }

    #[test]
    fn downsample_averages_blocks() {
        let src: Vec<[f32; 4]> = (0..16).map(|i| [i as f32, 1.0, 0.0, -1.0]).collect();
        let mut dst = Vec::new();
        downsample(4, &src, &mut dst);
        assert_eq!(dst.len(), 4);
        assert_eq!(dst[0], [2.5, 1.0, 0.0, -1.0]); // (0 + 1 + 4 + 5) / 4
        assert_eq!(dst[3][0], 12.5); // (10 + 11 + 14 + 15) / 4
    }

    #[test]
    fn unresolved_variance_grows_to_the_total() {
        // A checkerboard slope: unresolved from level 1 on (it averages to zero).
        let n = 8u32;
        let d = vec![[0.0f32; 4]; 64];
        let g: Vec<[f32; 4]> = (0..64)
            .map(|i| {
                let s = if (i % 8 + i / 8) % 2 == 0 { 0.1 } else { -0.1 };
                [s, 0.0, 0.0, 0.0]
            })
            .collect();
        let mut p = PreparedCascade::default();
        p.prepare(&cascade(n, &d, &g));
        assert_eq!(p.displacement_mips.len(), 3);
        assert_eq!(p.derivative_mips[2].len(), 1);
        assert_eq!(p.unresolved[0], 0.0);
        assert!((p.unresolved[1] - 0.01).abs() < 1e-6);
        assert!((p.total_slope_variance() - 0.01).abs() < 1e-6);
        // A wave as long as the patch stays mostly resolved at level 1.
        let g: Vec<[f32; 4]> = (0..64)
            .map(|i| {
                let x = (i % 8) as f32 / 8.0 * std::f32::consts::TAU;
                [0.1 * x.cos(), 0.0, 0.0, 0.0]
            })
            .collect();
        p.prepare(&cascade(n, &d, &g));
        assert!(p.unresolved[1] < 0.2 * p.total_slope_variance());
        assert!(p.unresolved.windows(2).all(|w| w[0] <= w[1] + 1e-9));
    }

    #[test]
    fn offsets_are_exact_far_away() {
        let near = cascade_offset(DVec2::new(12.5, -2.5), 37.5, 256);
        // The same point one world wrap (43,200 km, a multiple of 37.5 m) further east.
        let far = cascade_offset(DVec2::new(12.5 + 43_200_000.0, -2.5), 37.5, 256);
        assert_eq!(near, far);
        let half = 0.5 / 256.0;
        assert!((near[0] - (12.5 / 37.5 + half)).abs() < 1e-6);
        assert!((near[1] - (35.0 / 37.5 + half)).abs() < 1e-6);
    }

    #[test]
    fn polar_grid_winds_upwards_and_reaches_the_edge() {
        let (v, idx) = polar_grid(64, 1000.0);
        assert!(idx.iter().all(|&i| (i as usize) < v.len()));
        let max_r = v
            .iter()
            .map(|p| (p[0] * p[0] + p[1] * p[1]).sqrt())
            .fold(0.0f32, f32::max);
        assert!((max_r - 1000.0).abs() < 1.0, "{max_r}");
        for t in idx.chunks_exact(3) {
            let [a, b, c] = [v[t[0] as usize], v[t[1] as usize], v[t[2] as usize]];
            let (e1, e2) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
            // y of (e1 × e2) for vectors in the (x, z) plane.
            assert!(
                e1[1] * e2[0] - e1[0] * e2[1] > 0.0,
                "triangle {t:?} faces down"
            );
        }
    }

    #[test]
    fn foam_threshold_matches_coverage() {
        // Jacobian falls linearly from 1 to 0 across the patch along x (via ∂Dx/∂x).
        let n = 64u32;
        let d = vec![[0.0f32; 4]; 64 * 64];
        let g: Vec<[f32; 4]> = (0..64 * 64)
            .map(|i| [0.0, 0.0, -((i % 64) as f32 / 64.0), 0.0])
            .collect();
        let frame = OceanFrame {
            cascades: vec![OceanCascade {
                patch_size: 100.0,
                resolution: n,
                displacement: &d,
                derivatives: &g,
            }],
            origin: DVec2::ZERO,
            sea_level: 0.0,
            wind_speed: 10.0,
        };
        let ramp = foam_ramp(&frame, 0.25);
        // J = 1 − x/64 over the patch: a quarter of the surface lies below about 0.25; the
        // spread (std 0.29) is wider than the widest ramp.
        assert!((ramp.threshold - 0.25).abs() < 0.03, "{ramp:?}");
        assert_eq!(ramp.edge, FOAM_EDGE);
        assert!(foam_ramp(&frame, 0.0).threshold < -100.0);
        // The waves run along x (only ∂Dx/∂x varies).
        assert!(ramp.axis[0].abs() > 0.99, "{ramp:?}");
        assert!((whitecap_coverage(10.0) - 0.04).abs() < 1e-6);
        assert!((whitecap_coverage(15.0) - 0.09).abs() < 1e-6);
        assert!(whitecap_coverage(0.0) == 0.0);
        assert!(whitecap_coverage(2.0) == 0.0 && whitecap_coverage(3.5) == 0.0);
        assert!(whitecap_coverage(5.0) > 0.003);
        assert!(whitecap_coverage(30.0) == 0.13);
        assert!(foam_streaks(10.0) == 0.0 && foam_streaks(17.0) == 1.0);
    }

    #[test]
    fn height_probe_follows_displaced_points() {
        // Height h = x (metres) along a 64 m patch, every point shifted 2 m towards +x: the
        // surface above world x = 10 comes from reference point 8, so its height is 8.
        let n = 64u32;
        let d: Vec<[f32; 4]> = (0..64 * 64)
            .map(|i| [2.0, (i % 64) as f32, 0.0, 0.0])
            .collect();
        let g = vec![[0.0f32; 4]; 64 * 64];
        let frame = OceanFrame {
            cascades: vec![OceanCascade {
                patch_size: 64.0,
                resolution: n,
                displacement: &d,
                derivatives: &g,
            }],
            origin: DVec2::ZERO,
            sea_level: 0.0,
            wind_speed: 5.0,
        };
        let mut probe = HeightProbe::default();
        assert_eq!(probe.height_at(DVec2::new(10.0, 3.0)), 0.0);
        probe.update(&frame);
        let h = probe.height_at(DVec2::new(10.0, 3.0));
        assert!((h - 8.0).abs() < 1e-3, "{h}");
    }

    #[test]
    fn foam_ramp_narrows_on_a_calm_sea() {
        // Jacobian within 1 ± 0.01: the ramp shrinks to that spread.
        let n = 64u32;
        let d = vec![[0.0f32; 4]; 64 * 64];
        let g: Vec<[f32; 4]> = (0..64 * 64)
            .map(|i| [0.0, 0.0, 0.01 * (((i % 64) as f32 / 32.0) - 1.0), 0.0])
            .collect();
        let frame = OceanFrame {
            cascades: vec![OceanCascade {
                patch_size: 100.0,
                resolution: n,
                displacement: &d,
                derivatives: &g,
            }],
            origin: DVec2::ZERO,
            sea_level: 0.0,
            wind_speed: 4.0,
        };
        let ramp = foam_ramp(&frame, 0.001);
        assert!(ramp.edge < 0.01, "{ramp:?}");
        assert!(ramp.threshold < 0.991, "{ramp:?}");
    }

    #[test]
    fn cox_munk_and_micro_variance() {
        assert!((cox_munk_slope_variance(10.0) - 0.0542).abs() < 1e-6);
        assert_eq!(micro_slope_variance(5.0, 1.0), MIN_MICRO_SLOPE_VARIANCE);
        assert!((micro_slope_variance(10.0, 0.02) - 0.0342).abs() < 1e-6);
    }
}
