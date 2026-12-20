//! Scene kinds and the frame's metering inputs (`documentation/rendering/lighting.md`,
//! "Exposure", "Scene kinds").
//!
//! The meter's settings change with where the camera is: outdoors by day, outdoors by
//! night, under water, in a room without a fixed exposure. [`ExposureScene::settings`]
//! derives each from the user's [`ExposureSettings`] (the outdoor values), so every
//! override lives here and nowhere else.

use glam::Vec3;

use super::{ANCHOR_BELOW_HORIZON_EV, ExposureSettings, SKY_FADE_SIN};

/// Below this sun height (sine of the elevation: −6°, the end of civil twilight) an
/// outdoor scene is a night scene.
pub const NIGHT_SUN_SIN: f32 = -0.1045;
/// Share of the brighten speed by night: the eye adapts to the dark slower still (*our
/// choice*).
pub const NIGHT_BRIGHTEN_SHARE: f32 = 0.5;

/// Where the camera is, for the meter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExposureScene {
    /// Outdoors above the water, the sun above [`NIGHT_SUN_SIN`].
    Outside,
    /// Outdoors above the water at night.
    Night,
    /// The camera below the sea surface.
    UnderWater,
    /// In a room without a fixed exposure (`InteriorLook::exposure` `None`).
    Interior,
}

impl ExposureScene {
    /// The scene kind for a camera `interior` (a room is set), `under_water`, with the sun
    /// at `sun_sin`.
    pub fn of(interior: bool, under_water: bool, sun_sin: f32) -> Self {
        if interior {
            Self::Interior
        } else if under_water {
            Self::UnderWater
        } else if sun_sin < NIGHT_SUN_SIN {
            Self::Night
        } else {
            Self::Outside
        }
    }

    /// The meter's settings in this scene from the outdoor settings `base` (sanitized):
    ///
    /// | Scene | Changes |
    /// |---|---|
    /// | Outside | none |
    /// | Night | brighten speed × [`NIGHT_BRIGHTEN_SHARE`] |
    /// | Under water | adaptation strength 1, compensation `UNDERWATER_EXPOSURE_EV` (the renderer adds the water's own key, `UnderwaterLook::key_ev`, and moves the limits by the frame's pre-exposure), upper limit + `UNDERWATER_MAX_EV_RAISE`, no ceiling, no sky weighting, no anchor |
    /// | Interior | no ceiling, no sky weighting, no anchor |
    pub fn settings(self, base: &ExposureSettings) -> ExposureSettings {
        let mut s = *base;
        match self {
            Self::Outside => {}
            Self::Night => s.brighten_speed *= NIGHT_BRIGHTEN_SHARE,
            Self::UnderWater => {
                // The water shows its fog colour whatever the daylight (the original's
                // look; documentation/rendering/under-water/exposure-and-tint.md, "Exposure").
                s.adaptation_strength = 1.0;
                s.compensation_ev = crate::ocean::UNDERWATER_EXPOSURE_EV;
                s.max_ev += crate::ocean::UNDERWATER_MAX_EV_RAISE;
                s.horizon_ceiling_ev = None;
                s.sky_weight = 1.0;
                s.anchor_share = 0.0;
            }
            Self::Interior => {
                s.horizon_ceiling_ev = None;
                s.sky_weight = 1.0;
                s.anchor_share = 0.0;
            }
        }
        s
    }
}

/// The settings that show the data sky's colours as stored (`display`: the exposure
/// multiplier, `DataSkyState::display_exposure`): no adaptation to the frame, the
/// compensation `log2 display`, no ceiling (`documentation/rendering/lighting.md`,
/// "Display exposure under the data's sky").
pub fn display_settings(base: &ExposureSettings, display: f32) -> ExposureSettings {
    ExposureSettings {
        adaptation_strength: 0.0,
        compensation_ev: display.log2(),
        horizon_ceiling_ev: None,
        ..*base
    }
}

/// A short dip should not leave the sky overexposed on the next crest.
/// Blend targets in stops in the stored frame's units. Keep the existing
/// adaptation clock, and leave the full underwater meter alone at depth.
pub(crate) fn surface_meter(s: &mut ExposureSettings, depth: f32, display: f32, pre: f32) {
    const FULL_DEPTH: f32 = 0.85;
    let submerged = opensh_core::math::smoothstep(0.0, FULL_DEPTH, depth);
    if submerged < 1.0 {
        let surface = (display / pre).log2();
        s.compensation_ev = surface + submerged * (s.compensation_ev - surface);
        s.adaptation_strength *= submerged;
    }
}

/// Largest change (EV) of the exposure target under the data's sky from one frame to the
/// next that the adaptation follows; a larger one snaps ([`display_snaps`]). *Our choice*:
/// the sky's own drift (dusk at the highest compression the 3D view allows) moves the
/// target by hundredths of an EV a frame, a clock step of ten minutes or more at dusk by
/// more than this.
pub const DISPLAY_SNAP_EV: f32 = 0.5;

/// Whether the exposure under the data's sky snaps to `target` instead of adapting from the
/// last frame's target `prev` (EV): the target there follows the sky, not the view, so a
/// jump is a cut (a clock step), not something the eye adapts to (at night it would leave
/// the picture near black for seconds). Not while a flash lights the view or the sky
/// (`flashing`): the flash's darkening keeps its adaptation, and the snap back after it
/// brings the night's exposure at once.
pub fn display_snaps(prev: Option<f32>, target: f32, flashing: bool) -> bool {
    !flashing && prev.is_some_and(|p| (target - p).abs() > DISPLAY_SNAP_EV)
}

/// The camera as the meter sees it: the height (world y) of its forward, right and up
/// axes and the tangents of its half fields of view, so a pixel's ray tells sky from sea.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeterView {
    /// World y of the forward axis.
    pub forward_y: f32,
    /// World y of the right axis.
    pub right_y: f32,
    /// World y of the up axis.
    pub up_y: f32,
    /// Tangent of half the horizontal field of view.
    pub tan_x: f32,
    /// Tangent of half the vertical field of view.
    pub tan_y: f32,
}

impl MeterView {
    /// The view of `camera` at `aspect` (width / height).
    pub fn new(camera: &crate::camera::Camera, aspect: f32) -> Self {
        let r = camera.rotation;
        let tan_y = (0.5 * camera.fov_y).tan();
        Self {
            forward_y: (r * Vec3::NEG_Z).y,
            right_y: (r * Vec3::X).y,
            up_y: (r * Vec3::Y).y,
            tan_x: tan_y * aspect.max(1e-3),
            tan_y,
        }
    }

    /// How far the ray through the point (`x`, `y`) in normalised device coordinates
    /// (−1..1, y up) looks above the horizon: 0 at and below it, 1 from
    /// [`SKY_FADE_SIN`] up (smooth).
    pub fn sky_share(&self, x: f32, y: f32) -> f32 {
        let (px, py) = (x * self.tan_x, y * self.tan_y);
        let up = self.forward_y + px * self.right_y + py * self.up_y;
        let sin = up / (1.0 + px * px + py * py).sqrt();
        opensh_core::math::smoothstep(0.0, SKY_FADE_SIN, sin)
    }
}

/// What the meter needs of a frame beyond the settings.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MeterFrame {
    /// Luminance of the sky just above the horizon (the mean over all azimuths; 0 =
    /// unknown: no ceiling, no anchor).
    pub horizon: f32,
    /// [`super::glitter_weight`] of the frame.
    pub glitter: f32,
    /// The camera, for the sky weighting (`None`: every pixel counts as below the horizon).
    pub view: Option<MeterView>,
    /// How much of the adaptation is held (0–1): a flash filling the view
    /// (`effects/particles.md`, "White-out") holds it, so the exposure does not pump with
    /// the flash.
    pub hold: f32,
}

impl MeterFrame {
    /// The expected metered level (log2 luminance) the meter mixes in
    /// ([`super::anchored`]): [`ANCHOR_BELOW_HORIZON_EV`] under the horizon sky; `None`
    /// without a horizon sky or with no anchor share in `s`.
    pub fn anchor_log2(&self, s: &ExposureSettings) -> Option<f32> {
        (self.horizon > 0.0 && self.horizon.is_finite() && s.anchor_share > 0.0)
            .then(|| self.horizon.log2() - ANCHOR_BELOW_HORIZON_EV)
    }
}
