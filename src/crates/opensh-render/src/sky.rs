//! Physically based sky: a model of the Earth's clear atmosphere (Rayleigh, Mie and ozone
//! absorption) with single scattering raymarched and multiple scattering from a look-up
//! table, after S. Hillaire, "A Scalable and Production Ready Sky and Atmosphere Rendering
//! Technique" (EGSR 2020). Used twice with the same constants and formulas:
//!
//! - on the GPU by `shaders/atmosphere.wgsl`, which `sky.wgsl` raymarches per pixel for
//!   the background and `ocean.wgsl` for the sea's sky reflection and aerial perspective;
//! - here on the CPU by [`Lighting::daylight`], which derives the sun colour at the ground
//!   and the hemispheric ambient from it, so lit objects match the sky behind them.
//!
//! Both read the same two look-up tables, built once on the CPU by [`luts`] (they do not
//! depend on the sun):
//!
//! - **transmittance** (256×64): transmittance to the top of the atmosphere by altitude and
//!   view angle (Bruneton's parameterisation);
//! - **multiple scattering** (32×32): Hillaire's isotropic multiple-scattering term Ψ by sun
//!   angle and altitude, for a sun of illuminance 1.
//!
//! **Keep the CPU and GPU copies in step:** a change to a constant or formula here must be
//! made in `atmosphere.wgsl` too (`documentation/rendering/sky.md`, "Sky").
//!
//! Model: a spherical planet (radius 6360 km) under a 100 km atmosphere with exponential
//! Rayleigh (scale height 8 km) and Mie (1.2 km) layers and a tent-shaped ozone layer around
//! 25 km; coefficients are the paper's clear-sky Earth values. Radiance is in the renderer's
//! relative units: the sun's illuminance at the top of the atmosphere is
//! [`SkyDesc::sun_illuminance`]. The engine frame (ADR 0011) has +Y up and y = 0 at sea
//! level; altitudes are clamped to at least [`MIN_ALTITUDE`].

use std::f32::consts::PI;
use std::sync::OnceLock;

use glam::Vec3;

use crate::scene::{Background, Lighting};

/// Inputs of the sky that the sun direction does not give.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyDesc {
    /// Sun illuminance at the top of the atmosphere (linear RGB, relative units).
    pub sun_illuminance: Vec3,
    /// Diffuse albedo of the ground seen below the horizon (linear RGB).
    pub ground_albedo: Vec3,
    /// Apparent angular radius of the sun's disc in radians (the real sun: 0.00465, about
    /// 0.27°). Art direction only: the disc's total light stays the sun illuminance, so a
    /// larger disc is dimmer per pixel and the lighting does not change.
    pub sun_angular_radius: f32,
}

impl Default for SkyDesc {
    /// A white sun giving roughly the v1 default sun colour at noon, over a dark blue-grey
    /// sea (a stand-in until the ocean pass draws the water).
    fn default() -> Self {
        Self {
            sun_illuminance: Vec3::splat(3.4),
            ground_albedo: Vec3::new(0.04, 0.06, 0.08),
            sun_angular_radius: DEFAULT_SUN_RADIUS_DEG.to_radians(),
        }
    }
}

/// Default apparent sun radius in degrees: about twice the real sun, so the disc reads at
/// game fields of view (the original also draws its sun larger than life).
pub const DEFAULT_SUN_RADIUS_DEG: f32 = 0.55;

/// Planet radius in metres.
const EARTH_RADIUS: f32 = 6_360_000.0;
/// Radius of the top of the atmosphere in metres.
const ATMOSPHERE_RADIUS: f32 = 6_460_000.0;
/// Lowest altitude used for the viewpoint (metres above sea level).
pub const MIN_ALTITUDE: f32 = 1.0;
/// Highest altitude used for the viewpoint (inside the atmosphere).
const MAX_ALTITUDE: f32 = 90_000.0;

const RAYLEIGH_SCATTERING: Vec3 = Vec3::new(5.802e-6, 13.558e-6, 33.1e-6);
const RAYLEIGH_SCALE_HEIGHT: f32 = 8_000.0;
const MIE_SCATTERING: f32 = 3.996e-6;
const MIE_EXTINCTION: f32 = 4.40e-6;
const MIE_SCALE_HEIGHT: f32 = 1_200.0;
const MIE_G: f32 = 0.8;
const OZONE_ABSORPTION: Vec3 = Vec3::new(0.650e-6, 1.881e-6, 0.085e-6);
const OZONE_CENTER: f32 = 25_000.0;
const OZONE_HALF_WIDTH: f32 = 15_000.0;
/// Ground albedo assumed for light bouncing back into the air (the multiple-scattering
/// table); the visible ground uses [`SkyDesc::ground_albedo`].
const MS_GROUND_ALBEDO: f32 = 0.3;

/// Raymarch steps along a view ray (the shader uses the same count).
const VIEW_STEPS: u32 = 24;

/// Transmittance table size (width: view angle, height: altitude).
pub(crate) const TRANSMITTANCE_SIZE: (u32, u32) = (256, 64);
/// Multiple-scattering table size (width: sun angle, height: altitude).
pub(crate) const MULTI_SCATTERING_SIZE: (u32, u32) = (32, 32);
const TRANSMITTANCE_STEPS: u32 = 40;
const MS_STEPS: u32 = 20;
/// Directions over the sphere for the multiple-scattering table (8 × 8).
const MS_DIRECTIONS: u32 = 8;

/// Densities (Rayleigh, Mie, ozone) relative to sea level at altitude `h` metres.
fn densities(h: f32) -> (f32, f32, f32) {
    let rayleigh = (-h / RAYLEIGH_SCALE_HEIGHT).exp();
    let mie = (-h / MIE_SCALE_HEIGHT).exp();
    let ozone = (1.0 - (h - OZONE_CENTER).abs() / OZONE_HALF_WIDTH).max(0.0);
    (rayleigh, mie, ozone)
}

fn extinction(h: f32) -> Vec3 {
    let (r, m, o) = densities(h);
    RAYLEIGH_SCATTERING * r + Vec3::splat(MIE_EXTINCTION * m) + OZONE_ABSORPTION * o
}

/// `r² (mu² − 1) + radius²`, written to keep precision near the ground.
fn discriminant(r: f32, mu: f32, radius: f32) -> f32 {
    r * r * mu * mu - (r - radius) * (r + radius)
}

/// `true` if the ray from radius `r` with cosine `mu` to the local up hits the ground.
fn hits_ground(r: f32, mu: f32) -> bool {
    mu < 0.0 && discriminant(r, mu, EARTH_RADIUS) >= 0.0
}

fn distance_to_top(r: f32, mu: f32) -> f32 {
    (-r * mu + discriminant(r, mu, ATMOSPHERE_RADIUS).max(0.0).sqrt()).max(0.0)
}

fn distance_to_ground(r: f32, mu: f32) -> f32 {
    (-r * mu - discriminant(r, mu, EARTH_RADIUS).max(0.0).sqrt()).max(0.0)
}

/// Radius after travelling `t` metres from radius `r` along up-cosine `mu`, and the cosine
/// of a direction (up-cosine `mu_dir` at the start, cosine `nu` with the ray) to the new
/// local up.
fn advance(r: f32, mu: f32, t: f32, mu_dir: f32, nu: f32) -> (f32, f32) {
    let r_t = (r * r + 2.0 * r * mu * t + t * t).sqrt();
    (r_t, ((r * mu_dir + t * nu) / r_t).clamp(-1.0, 1.0))
}

fn rayleigh_phase(nu: f32) -> f32 {
    3.0 / (16.0 * PI) * (1.0 + nu * nu)
}

/// Cornette–Shanks phase function.
fn mie_phase(nu: f32) -> f32 {
    let g2 = MIE_G * MIE_G;
    let k = 3.0 / (8.0 * PI) * (1.0 - g2) / (2.0 + g2);
    k * (1.0 + nu * nu) / (1.0 + g2 - 2.0 * MIE_G * nu).max(1e-4).powf(1.5)
}

/// Scattering coefficient (Rayleigh + Mie, no phase) at altitude `h`.
fn scattering(h: f32) -> Vec3 {
    let (r, m, _) = densities(h);
    RAYLEIGH_SCATTERING * r + Vec3::splat(MIE_SCATTERING * m)
}

/// A table of RGB values sampled bilinearly with clamping. Texel centres sit on the unit
/// coordinates 0 and 1 at the edges ("unit range to texel centre"), on the GPU as here.
#[derive(Debug, Clone)]
pub(crate) struct Lut {
    pub width: u32,
    pub height: u32,
    /// Row-major, row 0 at v = 0.
    pub data: Vec<Vec3>,
}

impl Lut {
    fn build(width: u32, height: u32, f: impl Fn(f32, f32) -> Vec3) -> Self {
        let mut data = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                let u = x as f32 / (width - 1) as f32;
                let v = y as f32 / (height - 1) as f32;
                data.push(f(u, v));
            }
        }
        Self {
            width,
            height,
            data,
        }
    }

    fn sample(&self, u: f32, v: f32) -> Vec3 {
        let fx = u.clamp(0.0, 1.0) * (self.width - 1) as f32;
        let fy = v.clamp(0.0, 1.0) * (self.height - 1) as f32;
        let (x0, y0) = (fx.floor() as u32, fy.floor() as u32);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let at = |x: u32, y: u32| self.data[(y * self.width + x) as usize];
        let top = at(x0, y0).lerp(at(x1, y0), tx);
        let bottom = at(x0, y1).lerp(at(x1, y1), tx);
        top.lerp(bottom, ty)
    }

    /// The table as `Rgba16Float` texels (alpha 1), for upload.
    pub fn to_rgba16f(&self) -> Vec<u8> {
        let one = f32_to_f16(1.0).to_le_bytes();
        let mut out = Vec::with_capacity(self.data.len() * 8);
        for v in &self.data {
            for c in v.to_array() {
                out.extend_from_slice(&f32_to_f16(c).to_le_bytes());
            }
            out.extend_from_slice(&one);
        }
        out
    }
}

/// IEEE half-precision bits of `x`, rounded to nearest (subnormals kept, overflow → ∞).
pub(crate) fn f32_to_f16(x: f32) -> u16 {
    let bits = x.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let man = bits & 0x7f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if man != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 31 {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = man | 0x80_0000;
        let shift = (14 - e) as u32;
        let half = m >> shift;
        let round = (m >> (shift - 1)) & 1;
        return sign | (half + round) as u16;
    }
    let half = ((e as u32) << 10) | (man >> 13);
    let round = (man >> 12) & 1;
    sign | (half + round) as u16
}

/// The sky's look-up tables.
#[derive(Debug, Clone)]
pub(crate) struct Luts {
    pub transmittance: Lut,
    pub multi_scattering: Lut,
}

/// The look-up tables, built on first use (tens of milliseconds) and shared.
pub(crate) fn luts() -> &'static Luts {
    static LUTS: OnceLock<Luts> = OnceLock::new();
    LUTS.get_or_init(|| {
        let transmittance = Lut::build(TRANSMITTANCE_SIZE.0, TRANSMITTANCE_SIZE.1, |u, v| {
            let (r, mu) = transmittance_r_mu(u, v);
            raymarch_transmittance(r, mu)
        });
        let multi_scattering =
            Lut::build(MULTI_SCATTERING_SIZE.0, MULTI_SCATTERING_SIZE.1, |u, v| {
                let mu_s = u * 2.0 - 1.0;
                let r = EARTH_RADIUS + (v * (ATMOSPHERE_RADIUS - EARTH_RADIUS)).max(MIN_ALTITUDE);
                multiple_scattering(&transmittance, r, mu_s)
            });
        Luts {
            transmittance,
            multi_scattering,
        }
    })
}

/// Horizon distance from the top of the atmosphere to the ground tangent point.
fn top_horizon() -> f32 {
    ((ATMOSPHERE_RADIUS - EARTH_RADIUS) * (ATMOSPHERE_RADIUS + EARTH_RADIUS)).sqrt()
}

/// Transmittance table coordinates of (`r`, `mu`) (Bruneton's parameterisation).
fn transmittance_uv(r: f32, mu: f32) -> (f32, f32) {
    let h = top_horizon();
    let rho = ((r - EARTH_RADIUS) * (r + EARTH_RADIUS)).max(0.0).sqrt();
    let d = distance_to_top(r, mu);
    let d_min = ATMOSPHERE_RADIUS - r;
    let d_max = rho + h;
    ((d - d_min) / (d_max - d_min).max(1e-3), rho / h)
}

/// Inverse of [`transmittance_uv`].
fn transmittance_r_mu(u: f32, v: f32) -> (f32, f32) {
    let h = top_horizon();
    let rho = h * v;
    let r = (rho * rho + EARTH_RADIUS * EARTH_RADIUS).sqrt();
    let d_min = ATMOSPHERE_RADIUS - r;
    let d_max = rho + h;
    let d = d_min + u * (d_max - d_min);
    let mu = if d <= 0.0 {
        1.0
    } else {
        ((h * h - rho * rho - d * d) / (2.0 * r * d)).clamp(-1.0, 1.0)
    };
    (r, mu)
}

/// Transmittance to the top of the atmosphere by raymarching (builds the table).
fn raymarch_transmittance(r: f32, mu: f32) -> Vec3 {
    let dt = distance_to_top(r, mu) / TRANSMITTANCE_STEPS as f32;
    let mut depth = Vec3::ZERO;
    for i in 0..TRANSMITTANCE_STEPS {
        let t = (i as f32 + 0.5) * dt;
        let r_t = (r * r + 2.0 * r * mu * t + t * t).sqrt();
        depth += extinction(r_t - EARTH_RADIUS) * dt;
    }
    (-depth).exp()
}

/// Transmittance from radius `r` to the top of the atmosphere along up-cosine `mu`, from
/// the table; zero when the ray hits the ground.
fn transmittance(t: &Lut, r: f32, mu: f32) -> Vec3 {
    if hits_ground(r, mu) {
        return Vec3::ZERO;
    }
    let (u, v) = transmittance_uv(r, mu);
    t.sample(u, v)
}

/// Hillaire's Ψ_ms at radius `r` for a sun at up-cosine `mu_s` (sun illuminance 1): the
/// second-order light from all directions, isotropic phase, divided by (1 − f_ms) for the
/// infinite series of higher orders.
fn multiple_scattering(t_lut: &Lut, r: f32, mu_s: f32) -> Vec3 {
    let sun = Vec3::new((1.0 - mu_s * mu_s).max(0.0).sqrt(), mu_s, 0.0);
    let iso = 1.0 / (4.0 * PI);
    let mut l_sum = Vec3::ZERO;
    let mut f_sum = Vec3::ZERO;
    for i in 0..MS_DIRECTIONS {
        let cos_t = 1.0 - 2.0 * (i as f32 + 0.5) / MS_DIRECTIONS as f32;
        let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
        for j in 0..MS_DIRECTIONS {
            let phi = (j as f32 + 0.5) / MS_DIRECTIONS as f32 * std::f32::consts::TAU;
            let dir = Vec3::new(sin_t * phi.cos(), cos_t, sin_t * phi.sin());
            let (mu, nu) = (dir.y, dir.dot(sun));
            let ground = hits_ground(r, mu);
            let length = if ground {
                distance_to_ground(r, mu)
            } else {
                distance_to_top(r, mu)
            };
            let dt = length / MS_STEPS as f32;
            let mut through = Vec3::ONE;
            let mut l = Vec3::ZERO;
            let mut f = Vec3::ZERO;
            for s in 0..MS_STEPS {
                let t = (s as f32 + 0.5) * dt;
                let (r_t, mu_s_t) = advance(r, mu, t, mu_s, nu);
                let h = r_t - EARTH_RADIUS;
                let ext = extinction(h);
                let scat = scattering(h);
                let step = (-ext * dt).exp();
                // Exact integral of a constant source over the step: S (1 − e^(−σt dt)) / σt.
                let weight = through * (Vec3::ONE - step) / ext;
                l += weight * scat * transmittance(t_lut, r_t, mu_s_t) * iso;
                f += weight * scat;
                through *= step;
            }
            if ground {
                let (_, mu_s_g) = advance(r, mu, length, mu_s, nu);
                l += through
                    * transmittance(t_lut, EARTH_RADIUS, mu_s_g)
                    * mu_s_g.max(0.0)
                    * (MS_GROUND_ALBEDO / PI);
            }
            l_sum += l;
            f_sum += f;
        }
    }
    let n = (MS_DIRECTIONS * MS_DIRECTIONS) as f32;
    // Integrals over the sphere with the isotropic phase 1/(4π) are plain averages over
    // the equal-area directions.
    let l2 = l_sum / n;
    let f_ms = f_sum / n;
    l2 / (Vec3::ONE - f_ms).max(Vec3::splat(1e-3))
}

fn multi_scattering_at(luts: &Luts, r: f32, mu_s: f32) -> Vec3 {
    let u = mu_s * 0.5 + 0.5;
    let v = (r - EARTH_RADIUS) / (ATMOSPHERE_RADIUS - EARTH_RADIUS);
    luts.multi_scattering.sample(u, v)
}

/// Single + multiple scattering along a ray from radius `r` (cosines `mu` of the ray,
/// `mu_s` of the sun, `nu` between them) over `length` metres in `steps` quadratically
/// spaced steps: (in-scattered light per unit sun illuminance, transmittance). The CPU
/// twin of `integrate_scattering` in `atmosphere.wgsl`.
fn integrate(
    luts: &Luts,
    (r, mu, mu_s, nu): (f32, f32, f32, f32),
    length: f32,
    steps: u32,
) -> (Vec3, Vec3) {
    let (phase_r, phase_m) = (rayleigh_phase(nu), mie_phase(nu));
    let mut through = Vec3::ONE;
    let mut light = Vec3::ZERO;
    for i in 0..steps {
        // Quadratic step distribution: short steps near the viewer, where the air is densest
        // for near-horizontal rays.
        let x0 = i as f32 / steps as f32;
        let x1 = (i + 1) as f32 / steps as f32;
        let t = 0.5 * (x0 * x0 + x1 * x1) * length;
        let dt = (x1 * x1 - x0 * x0) * length;
        let (r_t, mu_s_t) = advance(r, mu, t, mu_s, nu);
        let h = r_t - EARTH_RADIUS;
        let ext = extinction(h);
        let (dr, dm, _) = densities(h);
        let single = (RAYLEIGH_SCATTERING * (dr * phase_r)
            + Vec3::splat(MIE_SCATTERING * dm * phase_m))
            * transmittance(&luts.transmittance, r_t, mu_s_t);
        let multiple = scattering(h) * multi_scattering_at(luts, r_t, mu_s_t);
        let step = (-ext * dt).exp();
        light += through * (single + multiple) * (Vec3::ONE - step) / ext;
        through *= step;
    }
    (light, through)
}

/// Aerial perspective between a viewer at `altitude` and a point `distance` metres away
/// along unit `dir`: (in-scattered radiance, transmittance), as the ocean shader applies
/// it (8 steps). Used for effect particles, which get it per particle on the CPU.
pub(crate) fn aerial(
    altitude: f32,
    dir: Vec3,
    distance: f32,
    sun: Vec3,
    sky: &SkyDesc,
) -> (Vec3, Vec3) {
    let r = EARTH_RADIUS + altitude.clamp(MIN_ALTITUDE, MAX_ALTITUDE);
    let (light, through) = integrate(luts(), (r, dir.y, sun.y, dir.dot(sun)), distance, 8);
    (
        light * sky.sun_illuminance * twilight_scatter(sun.y),
        through,
    )
}

/// Sun elevations (degrees) over which the sky's scattered sunlight fades out once the sun
/// has set ([`twilight_scatter`]).
pub const TWILIGHT_SCATTER_DEG: (f32, f32) = (-3.5, 0.0);

/// Share of the atmosphere model's scattered sunlight (sky, aerial perspective, the sky's
/// ambient) kept for a sun at height `sun_y` (sine of its elevation): 1 with the sun up,
/// fading to 0 between [`TWILIGHT_SCATTER_DEG`] below the horizon. *Art direction* after the
/// original (observed by an agent playing the original stock game,
/// `notes/observed/presentation/daylight.md`): once the sun is down its sky is the same
/// blue-grey all round (04:00 and 21:00 alike looking east and west), where the model kept
/// a pink glow over the set sun; the weather's twilight glow (`weather::twilight_glow`, in
/// the data's fog colour) lights the sky from there on.
pub fn twilight_scatter(sun_y: f32) -> f32 {
    let (a, b) = TWILIGHT_SCATTER_DEG;
    let e = sun_y.clamp(-1.0, 1.0).asin().to_degrees();
    let t = ((e - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Radiance of the sky (or the ground below the horizon, seen through the air) towards a
/// viewer at `altitude` metres looking along unit `view`, with the sun along unit `sun`.
/// The sun's disc itself is not included.
pub fn radiance(altitude: f32, view: Vec3, sun: Vec3, sky: &SkyDesc) -> Vec3 {
    let luts = luts();
    let r = EARTH_RADIUS + altitude.clamp(MIN_ALTITUDE, MAX_ALTITUDE);
    let mu = view.y;
    let mu_s = sun.y;
    let nu = view.dot(sun);
    let ground = hits_ground(r, mu);
    let length = if ground {
        distance_to_ground(r, mu)
    } else {
        distance_to_top(r, mu)
    };
    let (light, through) = integrate(luts, (r, mu, mu_s, nu), length, VIEW_STEPS);
    let mut result = light * sky.sun_illuminance * twilight_scatter(mu_s);
    if ground {
        let (_, mu_s_g) = advance(r, mu, length, mu_s, nu);
        let sun_at_ground = sky.sun_illuminance
            * transmittance(&luts.transmittance, EARTH_RADIUS, mu_s_g)
            * mu_s_g.max(0.0);
        result += through * sky.ground_albedo / PI * sun_at_ground;
    }
    result
}

/// Sun illuminance arriving at `altitude` along unit direction `sun` (zero below the
/// horizon).
pub fn sun_at(altitude: f32, sun: Vec3, sky: &SkyDesc) -> Vec3 {
    let r = EARTH_RADIUS + altitude.clamp(MIN_ALTITUDE, MAX_ALTITUDE);
    sky.sun_illuminance * transmittance(&luts().transmittance, r, sun.y)
}

/// Irradiance on an upward-facing surface at `altitude` from the sky dome alone (no direct
/// sun): the cosine-weighted integral of [`radiance`] over the upper hemisphere.
pub fn sky_irradiance(altitude: f32, sun: Vec3, sky: &SkyDesc) -> Vec3 {
    // Midpoint rule on (cos²θ, φ) cells, which are equal in cos-weighted solid angle:
    // each cell carries π / cells of the integral.
    const RINGS: u32 = 8;
    const SECTORS: u32 = 16;
    let mut sum = Vec3::ZERO;
    for i in 0..RINGS {
        let cos2 = 1.0 - (i as f32 + 0.5) / RINGS as f32;
        let (cos_t, sin_t) = (cos2.sqrt(), (1.0 - cos2).sqrt());
        for j in 0..SECTORS {
            let phi = (j as f32 + 0.5) / SECTORS as f32 * std::f32::consts::TAU;
            let dir = Vec3::new(sin_t * phi.cos(), cos_t, sin_t * phi.sin());
            sum += radiance(altitude, dir, sun, sky);
        }
    }
    sum * (PI / (RINGS * SECTORS) as f32)
}

impl Lighting {
    /// Daylight from the atmosphere model for a sun along `direction_to_sun` (engine frame),
    /// seen at sea level: the sun colour after the air, the sky dome as the ambient from
    /// above, the lit ground as the ambient from below, and the sky as the background.
    /// Consistent at any sun height, including twilight (sun below the horizon: no direct
    /// light, a dim sky).
    pub fn daylight(direction_to_sun: Vec3, sky: SkyDesc) -> Self {
        let sun = direction_to_sun.try_normalize().unwrap_or(Vec3::Y);
        let altitude = MIN_ALTITUDE;
        let sun_color = sun_at(altitude, sun, &sky);
        let sky_irradiance = sky_irradiance(altitude, sun, &sky);
        let ground_irradiance = sun_color * sun.y.max(0.0) + sky_irradiance;
        Self {
            direction_to_sun: sun,
            sun_color,
            // A uniform radiance L gives irradiance π L on a surface facing it.
            sky_color: sky_irradiance / PI,
            ground_color: sky.ground_albedo * ground_irradiance / PI,
            background: Background::Sky(sky),
            ambient_fill: 0.0,
            object_sun: 1.0,
            exposure: 1.0,
        }
    }
}

/// Unit direction towards the sun from compass azimuth and elevation in degrees: azimuth 0
/// is −Z ("north" in the viewer's default view direction), 90 is +X; elevation 0 is the
/// horizon, 90 straight up.
pub fn sun_direction(azimuth_deg: f32, elevation_deg: f32) -> Vec3 {
    let (az, el) = (azimuth_deg.to_radians(), elevation_deg.to_radians());
    Vec3::new(el.cos() * az.sin(), el.sin(), -el.cos() * az.cos())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noon_sun_is_slightly_yellow_and_dims_at_sunset() {
        let sky = SkyDesc::default();
        let noon = sun_at(1.0, Vec3::Y, &sky);
        assert!(noon.x > noon.y && noon.y > noon.z, "{noon}");
        assert!(noon.z > 0.7 * sky.sun_illuminance.z, "{noon}");
        let low = sun_at(1.0, sun_direction(0.0, 2.0), &sky);
        assert!(
            low.x < noon.x && low.z < 0.3 * low.x,
            "sunset is red: {low}"
        );
        assert_eq!(sun_at(1.0, sun_direction(0.0, -5.0), &sky), Vec3::ZERO);
    }

    #[test]
    fn the_set_sun_leaves_no_glow_in_the_sky() {
        let sky = SkyDesc::default();
        assert_eq!(twilight_scatter(sun_direction(0.0, 1.0).y), 1.0);
        assert_eq!(twilight_scatter(sun_direction(0.0, -4.0).y), 0.0);
        let sun = sun_direction(0.0, -4.0);
        assert_eq!(
            radiance(1.0, sun_direction(0.0, 2.0), sun, &sky),
            Vec3::ZERO
        );
        let up = sun_direction(0.0, 0.5);
        assert!(radiance(1.0, sun_direction(0.0, 2.0), up, &sky).x > 0.0);
    }

    #[test]
    fn transmittance_table_matches_raymarching() {
        let t = &luts().transmittance;
        for (h, mu) in [(1.0, 1.0), (1.0, 0.1), (5_000.0, 0.02), (30_000.0, -0.05)] {
            let r = EARTH_RADIUS + h;
            let exact = raymarch_transmittance(r, mu);
            let table = transmittance(t, r, mu);
            assert!(
                (exact - table).abs().max_element() < 0.02,
                "h {h} mu {mu}: {exact} vs {table}"
            );
        }
    }

    #[test]
    fn transmittance_mapping_round_trips() {
        for (u, v) in [(0.0, 0.0), (0.3, 0.1), (0.9, 0.5), (1.0, 1.0)] {
            let (r, mu) = transmittance_r_mu(u, v);
            let (u2, v2) = transmittance_uv(r, mu);
            assert!(
                (u - u2).abs() < 2e-3 && (v - v2).abs() < 2e-3,
                "{u},{v} → {u2},{v2}"
            );
        }
    }

    #[test]
    fn clear_sky_is_blue_and_brighter_towards_the_sun() {
        let sky = SkyDesc::default();
        let sun = sun_direction(0.0, 40.0);
        let zenith = radiance(1.0, Vec3::Y, sun, &sky);
        assert!(zenith.z > zenith.y && zenith.y > zenith.x, "{zenith}");
        let near_sun = radiance(1.0, sun_direction(0.0, 45.0), sun, &sky);
        let away = radiance(1.0, sun_direction(180.0, 45.0), sun, &sky);
        assert!(
            near_sun.length() > 2.0 * away.length(),
            "{near_sun} vs {away}"
        );
        // Below the horizon: the dark ground seen through the air, dimmer than the sky.
        let down = radiance(1.0, -Vec3::Y, sun, &sky);
        assert!(down.length() < zenith.length(), "{down} vs {zenith}");
    }

    #[test]
    fn multiple_scattering_brightens_the_sky() {
        let luts = luts();
        let psi = multi_scattering_at(luts, EARTH_RADIUS + 1.0, 0.6);
        assert!(psi.min_element() > 0.0 && psi.z > psi.x, "{psi}");
        let night = multi_scattering_at(luts, EARTH_RADIUS + 1.0, -1.0);
        assert!(night.max_element() < 0.01 * psi.max_element(), "{night}");
    }

    #[test]
    fn daylight_is_consistent() {
        let day = Lighting::daylight(sun_direction(30.0, 50.0), SkyDesc::default());
        assert!(day.sun_color.min_element() > 1.0);
        assert!(day.sky_color.z > day.sky_color.x && day.sky_color.min_element() > 0.0);
        assert!(day.ground_color.max_element() < day.sky_color.max_element());
        let night = Lighting::daylight(sun_direction(30.0, -30.0), SkyDesc::default());
        assert_eq!(night.sun_color, Vec3::ZERO);
        assert!(night.sky_color.max_element() < 0.01 * day.sky_color.max_element());
    }

    #[test]
    fn half_floats() {
        assert_eq!(f32_to_f16(1.0), 0x3c00);
        assert_eq!(f32_to_f16(0.5), 0x3800);
        assert_eq!(f32_to_f16(-2.0), 0xc000);
        assert_eq!(f32_to_f16(65504.0), 0x7bff);
        assert_eq!(f32_to_f16(1e6), 0x7c00);
        assert_eq!(f32_to_f16(0.0), 0);
        assert_eq!(f32_to_f16(5.960_464_5e-8), 1); // smallest subnormal
    }

    #[test]
    fn sun_direction_matches_convention() {
        assert!(sun_direction(0.0, 0.0).abs_diff_eq(Vec3::NEG_Z, 1e-6));
        assert!(sun_direction(90.0, 0.0).abs_diff_eq(Vec3::X, 1e-6));
        assert!(sun_direction(0.0, 90.0).abs_diff_eq(Vec3::Y, 1e-6));
    }
}
