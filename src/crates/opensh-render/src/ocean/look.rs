use super::*;

/// The sea's colours and reflectance ([`crate::Renderer::set_water_look`];
/// `documentation/rendering/ocean/water-look.md`, "Ocean", "Water look"). The game fills it from the data's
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
    /// Reflectance added at every angle, the whole of it looking straight down (the data's
    /// `ReflBias`, scaled; water: 0.02).
    pub reflect_min: f32,
    /// Scale of the reflection's rise towards grazing angles (the data's `ReflIntensity`;
    /// the reflectance at grazing is `reflect_min + reflect_max`, at most 1).
    pub reflect_max: f32,
    /// Exponent of `(1 − cos θ)` of the rise (Schlick: 5; the data's `FresnelCoef`); the
    /// low angles' curve (`ocean.wgsl` `fresnel_look`) lifts it near the horizon.
    pub fresnel_power: f32,
    /// The wake foam's colour (sRGB `0..1`; the tables' `ShipWakeAboveWaterColor`): the
    /// foam takes its hue, its brightness stays the frame's light on it
    /// ([`Self::wake_chroma`]; `documentation/rendering/effects/wake-foam-trail.md`,
    /// "Foam colour from the data").
    pub wake: glam::Vec3,
    /// The wake foam's colour seen from under the water (sRGB `0..1`; the tables'
    /// `ShipWakeUnderWaterColor`): the underside of the foam, lit by the light coming down
    /// through it ([`Self::wake_under_linear`];
    /// `documentation/rendering/effects/wake-foam-trail.md`, "Foam from below").
    pub wake_under: glam::Vec3,
    /// The water volume seen from below the surface (`frame.wgsl`, "Water").
    pub underwater: UnderwaterLook,
}

/// Optics of the water volume, per channel R, G, B (`documentation/rendering/under-water.md`,
/// "Under water"): what a view ray through water keeps (`exp(−extinction·d)`), the share of the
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
/// The darkest under-water fog colour [`UnderwaterLook::from_fog`] uses as it is (sRGB
/// `0..1`; *our choice*: the stock tables' night water, 12,21,24). A darker one is mixed
/// with it up to its luminance: a mod pack's table that is black at night or nearly black
/// at high sun (1,2,3) left a water with no glow at all, the frame black from any depth
/// and a lit hull hundreds of times brighter than the water round it.
pub const UNDERWATER_FOG_FLOOR: glam::Vec3 =
    glam::Vec3::new(12.0 / 255.0, 21.0 / 255.0, 24.0 / 255.0);
/// Auto-exposure while the camera is under water: the frame is metered in full
/// (adaptation strength 1, so the water shows its fog colour at every time of day and in
/// every weather, as the original's does, instead of a fraction of the daylight's change)
/// and its average shown at the fog colour's own display brightness
/// ([`UnderwaterLook::key_ev`]) plus this compensation (EV; fitted by rendering the views
/// beside a surfaced boat against an agent's screenshots of the original stock game,
/// `notes/observed/presentation/underwater.md`: the stock day's water, 50,84,103 in the
/// tables, shows at 58,91,107 against the original's 58,87,107).
pub const UNDERWATER_EXPOSURE_EV: f32 = 0.25;
/// Raise of the auto exposure's upper limit (EV) while the camera is under water: the
/// water at sunrise and dusk is shown in full like the day's; only night stays darker
/// (fitted like [`UNDERWATER_EXPOSURE_EV`]). The limit counts from the eye's depth: the
/// frame is stored pre-exposed by [`UnderwaterLook::eye_gain`].
pub const UNDERWATER_MAX_EV_RAISE: f32 = 2.5;
/// Largest exponent of [`UnderwaterLook::eye_gain`] (`e^60`: far past any depth a boat
/// reaches in the data's water, and finite in 32-bit floats).
pub const UNDERWATER_EYE_GAIN_MAX_LN: f32 = 60.0;
/// The level glow of the water (luminance, the renderer's units) below which an
/// under-water frame is stored brighter ([`UnderwaterLook::store_gain`]): the stock day's
/// water glows at about this, so its frames are stored as they are; a night's or a dark
/// pack's water is lifted to it. Four stops under it (looking straight down, the red of a
/// blue water) is still well inside a 16-bit float's normal range (from 2^-14).
pub const UNDERWATER_STORE_LEVEL: f32 = 1.0 / 32.0;
/// Largest [`UnderwaterLook::store_gain`] (2^20).
pub const UNDERWATER_STORE_GAIN_MAX: f32 = 1_048_576.0;
/// Least downwelling light the water's glow counts (`frame.wgsl` `WATER_NIGHT_LIGHT`;
/// keep in step).
pub const WATER_NIGHT_LIGHT: f32 = 0.009;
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
    /// fog colour, sRGB `0..1`; one darker than [`UNDERWATER_FOG_FLOOR`] mixed with it up
    /// to its luminance); `extinction` (1/m) is the same in every channel, so objects
    /// keep their own hue as they fade, like the original's distance fog. The albedo is the
    /// fog colour's luminance in linear light times [`UNDERWATER_FOG_GAIN`], in the hue of
    /// its display values raised to [`UNDERWATER_HUE_GAMMA`]. Daylight fades with depth
    /// towards the fog's hue: with `h = ln(max / channel)` of the fog colour in linear
    /// light, `K_d = KD_BASE + KD_LUMA · lum(h) + KD_HUE · (h − lum(h))`
    /// ([`UNDERWATER_KD_BASE`], [`UNDERWATER_KD_LUMA`], [`UNDERWATER_KD_HUE`]): its
    /// luminance (the glow's fade) from the first two, its spread between the channels
    /// (the light's colour on surfaces) from the third.
    pub fn from_fog(fog: glam::Vec3, extinction: f32) -> Self {
        let lin = srgb_to_linear_rgb;
        // A colour darker than the floor: mixed with the floor colour up to its luminance
        // (in linear light, so the hue goes over smoothly as the tables fade to black).
        let fog = {
            let (f, floor) = (lin(fog.max(glam::Vec3::ZERO)), lin(UNDERWATER_FOG_FLOOR));
            let short = 1.0 - (luminance(f) / luminance(floor)).clamp(0.0, 1.0);
            (f + floor * short).map(opensh_core::color::linear_to_srgb)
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

    /// The display brightness of the far water (linear luminance, `0..1`): the fog colour's
    /// that [`Self::from_fog`] made the albedo from (the albedo's luminance over
    /// [`UNDERWATER_FOG_GAIN`]; the clear-ocean default: about mid-grey).
    pub fn display_luminance(&self) -> f32 {
        luminance(self.albedo) / UNDERWATER_FOG_GAIN
    }

    /// Exposure compensation (EV) that shows a frame metered to mid-grey at the far
    /// water's display brightness instead ([`Self::display_luminance`] through the
    /// tonemap's curve): the stock day's water about as metered (−0.2 EV), a night's or a
    /// dark pack's water as dark as its tables say, with a lit hull no brighter against the
    /// frame than by day. Mid-grey itself would show every water alike and a hull in dark
    /// water white.
    pub fn key_ev(&self) -> f32 {
        let shown = crate::exposure::tone_curve_inverse(self.display_luminance());
        (shown.max(1e-6) / crate::exposure::KEY).log2()
    }

    /// The depth share of the pre-exposure of what an eye `depth` metres under water sees
    /// (`frame.wgsl`, `water_eye_gain`): `exp(K̄·depth)`, the inverse of the glow's fade
    /// with depth (`K̄` the luminance of [`Self::light_falloff`]); 1 at and above the
    /// surface.
    pub fn eye_gain(&self, depth: f32) -> f32 {
        let k = luminance(self.sanitized().light_falloff);
        let x = k * depth.max(0.0);
        if x.is_finite() {
            x.min(UNDERWATER_EYE_GAIN_MAX_LN).exp()
        } else {
            1.0
        }
    }

    /// The water's glow looking level just under the surface (luminance) under a
    /// downwelling light of luminance `downwelling` (`frame.wgsl` `water_inscatter` to
    /// infinity: `b / (4π c)` of the light).
    pub fn level_glow(&self, downwelling: f32) -> f32 {
        let l = self.sanitized();
        luminance(l.extinction * l.albedo) / (4.0 * std::f32::consts::PI * luminance(l.extinction))
            * downwelling.max(WATER_NIGHT_LIGHT)
    }

    /// The light share of the pre-exposure: what lifts a dim water's glow (a night's, a
    /// dark pack's) to [`UNDERWATER_STORE_LEVEL`] in the stored frame; 1 for a water that
    /// glows brighter.
    pub fn store_gain(&self, downwelling: f32) -> f32 {
        let glow = self.level_glow(downwelling);
        if glow.is_finite() && glow > 0.0 {
            (UNDERWATER_STORE_LEVEL / glow).clamp(1.0, UNDERWATER_STORE_GAIN_MAX)
        } else {
            1.0
        }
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
    /// Clamped to sensible values (colours `0..1`, reflectances `0..1`, power 1 … 16);
    /// non-finite values fall back to the default's.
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
            reflect_min: num(self.reflect_min, d.reflect_min, 0.0, 1.0),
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
        let lum = |c: glam::Vec3| luminance_rgb(c.to_array().map(srgb_to_linear));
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
        srgb_to_linear_rgb(self.wake_under)
    }

    /// The wake foam's hue: [`Self::wake`] in linear light over its luminance (Rec. 709),
    /// each channel at most 2.5 (white: about 1 in each; the stock table's night blue
    /// 50, 75, 101 about 0.5, 1.05, 2.0, the dusk 202, 172, 159 about 1.35, 0.94, 0.82).
    /// Black or invalid: white.
    pub fn wake_chroma(&self) -> glam::Vec3 {
        let lin = srgb_to_linear_rgb(self.wake);
        let lum = luminance(lin);
        if lum.is_finite() && lum > 1e-4 {
            (lin / lum).min(glam::Vec3::splat(2.5))
        } else {
            glam::Vec3::ONE
        }
    }

    /// The body colours as linear reflectances relative to the haze: each colour in
    /// linear light divided by the haze's luminance (at most 1 per channel).
    pub(crate) fn relative_body(&self) -> (glam::Vec3, glam::Vec3) {
        let lin = srgb_to_linear_rgb;
        let haze = luminance(lin(self.haze)).max(HAZE_LUMINANCE_FLOOR);
        let rel = |c| (lin(c) / haze).min(glam::Vec3::ONE);
        (rel(self.light), rel(self.dark))
    }
}
