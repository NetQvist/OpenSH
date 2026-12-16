use super::*;

/// A lightning flash's light `flash` (radiance) on the frame: the ambient from above and
/// (by the sea's albedo) below, the fog's light and the deck (`documentation/rendering/
/// storm.md`, "Lightning").
pub(super) fn add_flash(l: &mut Lighting, u: &mut WeatherUniforms, flash: Vec3) {
    l.sky_color += flash;
    let albedo = match l.background {
        Background::Sky(desc) => desc.ground_albedo,
        Background::Color(_) => Vec3::splat(0.1),
    };
    l.ground_color += albedo * flash;
    let add = |v: &mut [f32; 4], c: Vec3| {
        v[0] += c.x;
        v[1] += c.y;
        v[2] += c.z;
    };
    add(&mut u.fog_light, flash);
    add(&mut u.cloud_light, flash * (PI * FLASH_DECK_GAIN));
}

/// The lighting under `weather` and by the `night` sky, from the clear-sky `lighting`
/// (e.g. `Lighting::daylight`), plus the uniform block. Without either input it returns
/// `lighting` unchanged and a block that switches every weather term off.
///
/// What changes: the ambient gains the moonlit sky and the night glow, and under cloud
/// becomes the grey light through the deck; the ground light follows. The direct sun
/// colour stays the clear-sky one: the shaders dim it per pixel by the cloud shadow.
pub fn weather_lighting(
    lighting: &Lighting,
    weather: Option<&Weather>,
    night: Option<&NightSky>,
) -> Lighting {
    let mut state = WeatherState {
        weather: weather.copied(),
        night: night.copied(),
        ..WeatherState::default()
    };
    state.prepare(lighting).0
}

/// Height above the horizon (degrees) of the clear sky whose brightness the haze keeps at
/// least ([`haze_light`]), as the sea's body colours are measured against it
/// (`ocean::body_scale`).
const HAZE_HORIZON_DEG: f32 = 1.5;

/// Mean clear-sky radiance [`HAZE_HORIZON_DEG`] above the horizon over four azimuths.
pub(super) fn horizon_radiance(sun: Vec3, desc: &SkyDesc) -> Vec3 {
    let el = HAZE_HORIZON_DEG.to_radians();
    (0..4)
        .map(|i| {
            let az = i as f32 * std::f32::consts::FRAC_PI_2 + 0.4;
            let dir = Vec3::new(el.cos() * az.sin(), el.sin(), -el.cos() * az.cos());
            sky::radiance(MIN_ALTITUDE, dir, sun, desc)
        })
        .sum::<Vec3>()
        / 4.0
}

/// The fog's isotropic in-scattered light `iso` (linear) with the hue of the data's haze
/// colour `haze_srgb` (the colour tables' `FogColor` by sun height and weather, which the
/// original's horizon shows: observed by an agent playing the original stock game,
/// 2026-12-13, `notes/observed/presentation/daylight.md`) and at least the brightness
/// `horizon` (luminance of the clear sky just above the horizon): the haze at the horizon
/// is then pale blue-grey by day, grey under a deck and blue at dusk, and never darker
/// than the sky over it. In fog (`fog_share` 1 from fog level 1, 0 for the clear day's haze,
/// [`fog_share`]) it is also no brighter than that sky ([`HAZE_OVER_HORIZON`]). Unchanged for
/// a black haze colour.
pub fn haze_light(iso: Vec3, haze_srgb: Vec3, horizon: f32, fog_share: f32) -> Vec3 {
    let lin = srgb_to_linear_rgb_clamped(haze_srgb);
    let l = luminance(lin);
    if l < 1e-4 {
        return iso;
    }
    let horizon = horizon.max(0.0);
    let clear = luminance(iso).max(horizon);
    let capped = if horizon > 0.0 {
        clear.min(HAZE_OVER_HORIZON * horizon)
    } else {
        clear
    };
    let fog_share = fog_share.clamp(0.0, 1.0);
    // In fog the haze takes the colour's whole hue (the original's fog is the stored
    // colour), but not the night tables' near-pure blues.
    let full = fog_share * smoothstep(HAZE_FULL_HUE_LUMA.0, HAZE_FULL_HUE_LUMA.1, l);
    haze_hue_share(haze_srgb, HAZE_HUE + (1.0 - HAZE_HUE) * full)
        * (clear + (capped - clear) * fog_share)
}

/// How far the shared fog extinction `fog` is from the clear day's haze (0) to fog level 1
/// (1), log-linear in the visibility ([`haze_light`]).
pub fn fog_share(fog: f32) -> f32 {
    let k = visibility::KOSCHMIEDER as f32;
    let clear = visibility::CLEAR_AIR_EXTINCTION as f32;
    let v = k / (fog + clear).max(1e-9);
    let (v0, v1) = (FOG_LEVEL_VISIBILITY_M[0], FOG_LEVEL_VISIBILITY_M[1]);
    ((v0 / v).ln() / (v0 / v1).ln()).clamp(0.0, 1.0)
}

/// Brightest the haze's isotropic light gets over the horizon sky's luminance
/// ([`haze_light`]). *Our fit*: in the original fog (levels 1 and 2 at noon) the far sea
/// fades towards the colour of the sky at the horizon, not a brighter white (observed by an
/// agent playing the original stock game, `notes/observed/presentation/daylight.md`, "Fog
/// profile"); our fog's sunlit in-scatter was about twice as bright.
const HAZE_OVER_HORIZON: f32 = 1.0;

/// The hue ([`HAZE_HUE`] of it, no channel above [`HAZE_HUE_MAX`]) of a haze colour (sRGB):
/// only part of it, as the dark tables' near-pure blues (0, 2, 9 at night) would turn a
/// lifted night horizon saturated blue (the original's night horizon is near black).
pub(super) fn haze_hue(haze_srgb: Vec3) -> Vec3 {
    haze_hue_share(haze_srgb, HAZE_HUE)
}

/// [`haze_hue`] with `share` of the colour's hue.
fn haze_hue_share(haze_srgb: Vec3, share: f32) -> Vec3 {
    let lin = srgb_to_linear_rgb_clamped(haze_srgb);
    let l = luminance(lin);
    if l < 1e-4 {
        return Vec3::ONE;
    }
    Vec3::ONE
        .lerp(lin / l, share)
        .min(Vec3::splat(HAZE_HUE_MAX))
}

/// The outdoor fill light's hue (linear, luminance 1) for the data's ambient light colour
/// `ambient_srgb` (the tables' `AmbientLightColor` by sun height and weather): [`FILL_HUE`]
/// of its hue, no channel above [`FILL_HUE_MAX`]. `None` for a black colour (no tint).
/// *Data* hue, our share: the tables' ambient is warm brown from 2° above to 2° below the
/// horizon (stock Atlantic 56, 29, 14 and 53, 30, 17), grey at 9° below and blue at night
/// (13, 19, 30), as the original's hulls are (observed by an agent playing the original
/// stock game, `notes/observed/presentation/daylight.md`: warm brown 31, 22, 15 at 04:00,
/// grey at 03:00, blue-grey at night).
pub fn fill_hue(ambient_srgb: Vec3) -> Option<Vec3> {
    unit_hue(ambient_srgb).map(|h| Vec3::ONE.lerp(h, FILL_HUE).min(Vec3::splat(FILL_HUE_MAX)))
}

/// The direct sun `sun_color` (linear) along `to_sun` with the hue of the data's sunlight
/// colour `sun_srgb` (the tables' `SunLightColor`, warm orange at 2°: stock Atlantic 221,
/// 171, 130; a cool white at 15°) blended in as the sun sinks below [`SUN_HUE_FROM_DEG`]
/// ([`SUN_HUE`] of it, full from [`SUN_HUE_FULL_DEG`]): the atmosphere model's low sun is a
/// deep red that turned the original's warm cream and brown hulls at sunrise and sunset
/// (observed by an agent playing the original stock game,
/// `notes/observed/presentation/daylight.md`: 117, 97, 78 lit at 05:00, 35, 24, 16 at
/// 20:00) bright orange-red. Same luminance; unchanged for a black colour.
pub fn low_sun_hue(sun_color: Vec3, to_sun: Vec3, sun_srgb: Vec3) -> Vec3 {
    let e = to_sun
        .normalize_or_zero()
        .y
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees();
    let t = ((SUN_HUE_FROM_DEG - e) / (SUN_HUE_FROM_DEG - SUN_HUE_FULL_DEG)).clamp(0.0, 1.0);
    let w = SUN_HUE * t * t * (3.0 - 2.0 * t);
    let l = luminance(sun_color);
    if w <= 0.0 || l <= 0.0 {
        return sun_color;
    }
    let Some(hue) = unit_hue(sun_srgb) else {
        return sun_color;
    };
    (sun_color / l).lerp(hue, w) * l
}

/// Share of the sunlight colour's hue a low sun takes ([`low_sun_hue`]): all of it. *Our
/// fit* to the daylight comparison (the sources above): with 0.7 from 12° the lit hulls at
/// 05:00, 19:00 and 20:00 stayed warmer than the original's (148, 119, 89 against 117, 97,
/// 78 at 05:00; 44, 23, 16 against 35, 24, 16 at 20:00).
const SUN_HUE: f32 = 1.0;

/// Sun elevation (degrees) below which a low sun starts to take the sunlight colour's hue
/// ([`low_sun_hue`]). *Our fit* (above); the clear day from 07:00 on is above it.
const SUN_HUE_FROM_DEG: f32 = 20.0;

/// Sun elevation (degrees) from which a low sun takes [`SUN_HUE`] of the sunlight colour's
/// hue ([`low_sun_hue`]).
const SUN_HUE_FULL_DEG: f32 = 4.0;

/// A colour's hue (sRGB in, linear out, luminance 1); `None` for black.
pub(super) fn unit_hue(srgb: Vec3) -> Option<Vec3> {
    let lin = srgb_to_linear_rgb_clamped(srgb);
    let l = luminance(lin);
    (l >= 1e-5).then(|| lin / l)
}

/// Share of the ambient colour's hue the fill light takes ([`fill_hue`]). *Our fit*: the
/// original's dawn hull (31, 22, 15) is less saturated than the table's ambient.
const FILL_HUE: f32 = 0.6;

/// Largest channel of [`fill_hue`] (per unit luminance).
const FILL_HUE_MAX: f32 = 2.0;

/// Largest channel of [`haze_hue`] (per unit luminance).
const HAZE_HUE_MAX: f32 = 1.4;

/// Luminance (linear) of the haze colour over which the fog takes all of its hue
/// ([`haze_light`]), from none at the first to all at the second. *Our choice*: the
/// original's fog is the tables' `FogColor` as stored (GWX 19:35 haze 116–126, 141–146,
/// 156–160 against the table's 126, 146, 160; GWX storm 62, 72, 80 as stored; observed by
/// an agent playing the original game with the GWX mod pack, `notes/observed/presentation/
/// clouds.md`), the night tables' blues (0, 2, 9) stay a share.
const HAZE_FULL_HUE_LUMA: (f32, f32) = (0.005, 0.03);

/// Share of the haze colour's hue the fog takes ([`haze_light`]).
const HAZE_HUE: f32 = 0.6;

/// The least ambient multiplier of the fill light, per unit of [`Lighting::ambient_fill`]:
/// with the game's share of 0.5 the ambient on objects is at least 1.7 times the physical,
/// also under a full deck and at night, where the sun gives no fill (tuned on the daylight
/// comparison with the original, `notes/observed/presentation/daylight.md`: the overcast
/// hull about twice our physical ambient, the night hull just readable above black). The
/// floors below were fitted at a share of 0.35 and scaled by 0.7 when the share became 0.5,
/// so they stayed what they were.
const FILL_FLOOR: f32 = 1.4;

/// The fill floor's growth as the sun goes down (per unit of [`Lighting::ambient_fill`],
/// full with the sun 12° below the horizon): the original's night hull stays readable
/// against the sea (sRGB about 5, 8, 11 on a 7, 13, 17 sea), where our moonless sky light
/// alone leaves it black; at 21:00 and 03:00 (sun about 10° below) its hull is 9–10, which
/// a larger floor overshot under the display exposure.
const NIGHT_FILL_FLOOR: f32 = 3.5;

/// The fill floor's growth with the cloud cover (per unit of [`Lighting::ambient_fill`], full
/// under a full deck). *Our fit*: the original's overcast hull is nearly as bright as its sky
/// (74–82 under 84, 97, 107 at noon; `notes/observed/presentation/daylight.md`).
const OVERCAST_FILL_FLOOR: f32 = 2.1;

/// The fill multiplier's scale under a full overcast deck with the sun high
/// ([`overcast_shares`]): without rain, and in heavy rain (between them with the
/// rain's intensity). *Our fit* to the daylight comparison with the original
/// (`notes/observed/presentation/daylight.md`, "Sixth round"): its dry overcast noon tower is
/// 46-49 and hull 74-87, ours 65 and 92-97; its rain hulls are brighter than its dry overcast
/// ones (the rain's mist lights them), rain 2 tower 59-63 against ours 51. At a low sun
/// (19:00 overcast, ours already darker than the original's) none. Under the display
/// exposure (the data's sky as stored, `crate::exposure::display_exposure`) the noon hulls
/// need more fill, not less: dry overcast hull 74–82 in the original, ours 37 at a scale
/// of 1 and 53 at 2.
const OVERCAST_FILL_SCALE: (f32, f32) = (2.0, 2.0);

/// Sine of the sun's height over which the overcast fits ([`OVERCAST_FILL_SCALE`],
/// [`OVERCAST_SKY_SEEN`]) come in: none below 15°, all from 35°.
const OVERCAST_SUN: (f32, f32) = (0.26, 0.57);

/// The overcast sky as seen (the sky pass only, not its reflection or the light it passes
/// down) under a full deck without precipitation or fog and with the sun high
/// ([`overcast_shares`]). *Our fit* to the daylight comparison with the original
/// (`notes/observed/presentation/daylight.md`, "Sixth round"): its dry overcast noon sky is
/// 84, 97, 107 over a sea like ours, where ours was 130, 141, 150; with rain its share goes
/// with the intensity (the rain's mist is the horizon there: rain 2 and the storm already
/// matched); at a low sun (19:00 overcast, ours darker than the original's) and in fog none.
/// Only for the model sky: the data's sky picture is shown as stored (its overcast band
/// is the tables' fog colour, the original's 84, 97, 107), so the renderer clears it there.
pub(super) const OVERCAST_SKY_SEEN: f32 = 0.45;

/// The fill's least ambient on a vertical surface relative to the horizon sky's light
/// (π × its radiance), per unit of [`Lighting::ambient_fill`]. *Our fit* to the daylight
/// comparison with the original (`notes/observed/presentation/daylight.md`): a hull keeps
/// its detail against the sky and the sea through twilight (the original's hull about 0.1–0.2
/// of the sky's linear brightness at 03:00 and 04:00, brown-lit at dawn), where our
/// physical ambient fell far faster than the sky at the horizon and hulls went black from
/// 19:00 to 05:00. The water body follows the horizon the same way (`ocean::body_scale`).
const HORIZON_FILL: f32 = 0.525;

/// The frame's ambient multiplier on outdoor objects for the fill share `share`
/// ([`Lighting::ambient_fill`]): the hemisphere ambient on a vertical surface,
/// `π (sky + ground) / 2`, is raised to at least `share` × the direct sun's irradiance
/// (`sun_transmittance`: the clouds' mean share of it), to at least `share` ×
/// [`HORIZON_FILL`] × π × `horizon` (the luminance of the sky just above the horizon; 0 for
/// none), and by at least `share` × [`FILL_FLOOR`] (more as the sun sets,
/// [`NIGHT_FILL_FLOOR`], and under the cloud `cover`, [`OVERCAST_FILL_FLOOR`]). Returns the extra factor `m` (the shader multiplies the ambient by
/// `1 + m`); 0 for a share of 0.
pub fn object_fill(
    lighting: &Lighting,
    sun_transmittance: f32,
    share: f32,
    horizon: f32,
    cover: f32,
) -> f32 {
    if share <= 0.0 {
        return 0.0;
    }
    let sun = luminance(lighting.sun_color) * sun_transmittance.clamp(0.0, 1.0);
    let vertical = luminance(PI * 0.5 * (lighting.sky_color + lighting.ground_color));
    let (from_sun, from_horizon) = if vertical > 1e-12 {
        (
            share * sun / vertical - 1.0,
            share * HORIZON_FILL * PI * horizon.max(0.0) / vertical - 1.0,
        )
    } else {
        (0.0, 0.0)
    };
    let sun_y = lighting.direction_to_sun.normalize_or_zero().y;
    let night = night_share(sun_y);
    from_sun.max(from_horizon).clamp(0.0, 50.0).max(
        share
            * (FILL_FLOOR
                + NIGHT_FILL_FLOOR * night
                + DAWN_FILL_FLOOR * dawn_share(sun_y)
                + OVERCAST_FILL_FLOOR * cover.clamp(0.0, 1.0)),
    )
}

/// The scale of the fill multiplier under the weather `w`'s deck with the sun at `sun_y` (sine
/// of its height): [`OVERCAST_FILL_SCALE`], 1 under broken clouds or a low sun.
pub(super) fn overcast_fill_scale(w: &Weather, sun_y: f32) -> f32 {
    let (dry, wet) = overcast_shares(w, sun_y);
    let (dry_scale, wet_scale) = OVERCAST_FILL_SCALE;
    1.0 + (dry_scale - 1.0) * dry + (wet_scale - 1.0) * wet
}

/// The shares of a full overcast deck with the sun high (sine of its height from
/// [`OVERCAST_SUN`].0 to .1) without precipitation and with it (by its intensity).
pub(super) fn overcast_shares(w: &Weather, sun_y: f32) -> (f32, f32) {
    let wet = if w.precipitation != PrecipitationKind::None {
        w.precipitation_intensity.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (lo, hi) = OVERCAST_SUN;
    let t = ((sun_y - lo) / (hi - lo)).clamp(0.0, 1.0);
    let deck = w.cloud_cover.clamp(0.0, 1.0) * w.overcast_blend() * t * t * (3.0 - 2.0 * t);
    (deck * (1.0 - wet), deck * wet)
}

/// The fill floor's growth just before sunrise and after sunset (per unit of
/// [`Lighting::ambient_fill`], full at [`dawn_share`] 1). *Our fit*: at 04:00 (sun 2.4° below
/// the horizon at the comparison's fitted position) the original's hull is a warm brown
/// (31, 22, 15) as bright as a third of the sea's light, where ours was near black; at
/// 21:00 (6.9° below) and 20:00 (1° above) ours already matched (observed by an agent
/// playing the original stock game, `notes/observed/presentation/daylight.md`). Refitted
/// under the display exposure (the data's sky as stored), where 5.6 lit the 04:00 hull at
/// 45, 32, 27.
const DAWN_FILL_FLOOR: f32 = 3.0;

/// How close the sun's height `sun_y` (sine of its elevation) is to the band just below the
/// horizon where hulls take the dawn fill ([`DAWN_FILL_FLOOR`]): 1 from 3° to 1° below, 0
/// above the horizon and from 5.5° below.
pub(crate) fn dawn_share(sun_y: f32) -> f32 {
    let e = sun_y.clamp(-1.0, 1.0).asin().to_degrees();
    smoothstep(-5.5, -3.0, e) * (1.0 - smoothstep(-1.0, 0.5, e))
}

/// How far into the night the sun's height `sun_y` (sine of its elevation) is: 0 with the
/// sun at or above the horizon, 1 from 12° below it (smooth between).
pub(crate) fn night_share(sun_y: f32) -> f32 {
    let t = (-sun_y / 12f32.to_radians().sin()).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of the clear day's haze (fog level 0, [`FOG_LEVEL_VISIBILITY_M`]) that is drawn.
/// *Our fit* to the daylight comparison with the original (observed by an agent playing the
/// original stock game, `notes/observed/presentation/daylight.md`): the original's clear sky
/// is blue down to a pale band about 1° high and the sea stays dark teal up to a crisp
/// horizon; the full 20 km haze whitened the lowest 3° of sky and the sea within a few km.
/// The simulation's visibility is unchanged (the haze is mostly beyond what it decides).
/// Now all of it: the sky is the data's picture (not fogged; its band is the tables' fog
/// colour) and the original's far sea fades into that band (its sea 5 pixels below the
/// horizon at 08:00 141, 154, 165; ours 96, 115, 132 at 0.15 and 126, 138, 150 at 1).
pub const HAZE_DRAWN_SHARE: f32 = 1.0;

/// The fog extinction (1/m over the clear air's) the passes draw for the shared one `fog`:
/// all of it less the part of the clear day's haze that is not drawn ([`HAZE_DRAWN_SHARE`]),
/// so thicker fog keeps nearly its full extinction.
pub fn drawn_fog_extinction(fog: f32) -> f32 {
    let haze = (visibility::KOSCHMIEDER / f64::from(FOG_LEVEL_VISIBILITY_M[0])
        - visibility::CLEAR_AIR_EXTINCTION)
        .max(0.0) as f32;
    (fog - (1.0 - HAZE_DRAWN_SHARE) * haze.min(fog)).max(0.0)
}

/// The clear near range `R` of fog levels 1 to 3 as a multiple of their visibility: the fog's
/// depth is drawn × d / (d + R), with the extinction raised by (1 + R / V) so a dark object
/// keeps 2 % of its contrast at the shared visibility `V` (the watch's range, one table:
/// `FOG_LEVEL_VISIBILITY_M`). *Our fit* to the original's fog profile (observed by an agent
/// playing the original stock game, `notes/observed/presentation/daylight.md`, "Fog
/// profile": the sea's fog share 0.05 at 1.2 km, 0.16 at 2.9 km, 0.40 at 4.8 km, 0.73 at
/// 6.2 km in fog 1; nearly quadratic in the distance): ours 0.05, 0.25, 0.52, 0.69.
pub const FOG_NEAR_RANGE: f32 = 3.0;

/// The drawn fog for the shared fog extinction `fog` (1/m over the clear air's): its
/// extinction and its clear near range `R` (the fog's depth is drawn × d / (d + R)). The
/// clear day's haze and anything thinner as before ([`drawn_fog_extinction`],
/// [`FOG_NEAR_SHARE`]); from fog level 1 on, `R` = [`FOG_NEAR_RANGE`] × the visibility `V`
/// and the extinction `K (1 + R / V) / V`, so the picture's 2 % contrast range is `V`
/// (sea level, horizontal); between the clear day and level 1 log-log in the visibility.
pub fn drawn_fog(fog: f32) -> (f32, f32) {
    let k = visibility::KOSCHMIEDER as f32;
    let clear = visibility::CLEAR_AIR_EXTINCTION as f32;
    let v = k / (fog + clear).max(1e-9);
    let (v0, v1) = (FOG_LEVEL_VISIBILITY_M[0], FOG_LEVEL_VISIBILITY_M[1]);
    let thick = |v: f32| {
        (
            (k * (1.0 + FOG_NEAR_RANGE) / v - clear).max(0.0),
            FOG_NEAR_RANGE * v,
        )
    };
    if v >= v0 {
        return (drawn_fog_extinction(fog), (FOG_NEAR_SHARE * v).min(1.0e5));
    }
    if v <= v1 {
        return thick(v);
    }
    let haze = (k / v0 - clear).max(0.0);
    let a = (drawn_fog_extinction(haze).max(1e-9), FOG_NEAR_SHARE * v0);
    let b = thick(v1);
    let t = (v / v0).ln() / (v1 / v0).ln();
    let sigma = (a.0.ln() + (b.0.max(1e-9).ln() - a.0.ln()) * t).exp();
    (sigma, a.1 + (b.1 - a.1) * t)
}

/// Brightness of the overcast deck as seen, relative to the light it passes down (which
/// lights the sea and the hulls). *Art direction*, fitted to the daylight comparison with
/// the original (`notes/observed/presentation/daylight.md`): its overcast noon sky is
/// 84, 97, 107 (the stock tables' weather-2 `FogColor`) over a hull of about 74–82, about
/// 1.35 times the hull's linear brightness; ours was 3.7 times (133, 144, 153).
pub(super) const OVERCAST_DECK_RADIANCE: f32 = 1.2;

/// The fog is drawn with its optical depth times `d / (d + R)`, `R` this share of its
/// visibility: about clear within a few hundred metres, the shared extinction far away (the
/// drawn visibility about 1.24 × the shared one). *Our fit*: in the original fog levels 1
/// and 2 barely change the view at 136 m (observed by an agent playing the original stock
/// game, `notes/observed/presentation/daylight.md`); its fog thickens with distance faster
/// than exponentially. The shared visibility table is unchanged (no long-range observation).
pub const FOG_NEAR_SHARE: f32 = 0.3;

/// Exposure multiplier under a full overcast deck (scaled by the cover and the overcast
/// texture's share). *Our fit*: the original's overcast noon is darker as a whole than its
/// clear noon (sky 84, 97, 107, hull 74–82, `notes/observed/presentation/daylight.md`),
/// where the auto-exposure alone lifted ours to sky 121–134 and hull 96.
pub(super) const OVERCAST_EXPOSURE: f32 = 0.75;

/// Tint of the light under a full deck, linear (observation: the storm overcast's sRGB
/// 80, 85, 97 in linear ratios, normalised to luminance 1).
pub(super) const OVERCAST_TINT: Vec3 = Vec3::new(0.88, 1.0, 1.32);
