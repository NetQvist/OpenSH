use super::*;

/// Least haze luminance the body colours are measured against ([`WaterLook::relative_body`]):
/// low enough that the night tables' near-black haze (0, 2, 9 at 15° below) leaves the
/// water brighter than the sky, as observed (the original's night sea about 10, 18, 24 under
/// a 4, 5, 6 sky, `notes/observed/presentation/daylight.md`); not so low that the body's
/// per-channel limit of 1 greys its teal.
pub(super) const HAZE_LUMINANCE_FLOOR: f32 = 0.008;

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
/// at 15 m/s). Linear between the rows of `WHITECAP_COVERAGE`, none below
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

/// [`whitecap_coverage`] with the set's own onset: none up to `onset` (m/s; 0 or below the
/// table's own: the table alone), the table's coverage ramped in linearly over
/// [`WHITECAP_ONSET_RAMP`] above it. The sets' onsets: stock 9, OAE 7, GWX 5 m/s
/// (twoteam/behaviour_spec_two_team.md 5.10 (A); no data key holds them,
/// `opensh_app::foam::WHITECAP_ONSET_M_S`).
pub fn whitecap_coverage_above(u: f32, onset: f32) -> f32 {
    let c = whitecap_coverage(u);
    if onset.is_nan() || onset <= WHITECAP_ONSET {
        return c;
    }
    c * ((u - onset) / WHITECAP_ONSET_RAMP).clamp(0.0, 1.0)
}

/// Wind (m/s) over which whitecaps ramp in above a set's onset
/// ([`whitecap_coverage_above`]): *our choice*, so the stock sea keeps the observed few per
/// cent at 10 m/s (`notes/observed/presentation/sea-state.md`) one m/s above its 9 m/s onset.
pub const WHITECAP_ONSET_RAMP: f32 = 1.0;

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
    smoothstep(10.0, 17.0, u)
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
pub(super) fn mean_square_slope(grid: &[[f32; 4]]) -> f64 {
    let sum: f64 = grid
        .iter()
        .map(|t| f64::from(t[0]).powi(2) + f64::from(t[1]).powi(2))
        .sum();
    sum / grid.len().max(1) as f64
}
