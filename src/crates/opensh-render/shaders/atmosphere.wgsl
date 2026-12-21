// The clear-sky atmosphere model (documentation/rendering/sky.md, "Sky"): the GPU copy of
// src/sky.rs, shared by the sky background (sky.wgsl) and the ocean's sky reflection and
// aerial perspective (ocean.wgsl). Keep constants and formulas in step with src/sky.rs.
// Needs the frame bindings (frame.wgsl) for the look-up tables.

const EARTH_RADIUS: f32 = 6360000.0;
const ATMOSPHERE_RADIUS: f32 = 6460000.0;
const MIN_ALTITUDE: f32 = 1.0;
const RAYLEIGH_SCATTERING: vec3<f32> = vec3<f32>(5.802e-6, 13.558e-6, 33.1e-6);
const RAYLEIGH_SCALE_HEIGHT: f32 = 8000.0;
const MIE_SCATTERING: f32 = 3.996e-6;
const MIE_EXTINCTION: f32 = 4.40e-6;
const MIE_SCALE_HEIGHT: f32 = 1200.0;
const MIE_G: f32 = 0.8;
const OZONE_ABSORPTION: vec3<f32> = vec3<f32>(0.650e-6, 1.881e-6, 0.085e-6);
const OZONE_CENTER: f32 = 25000.0;
const OZONE_HALF_WIDTH: f32 = 15000.0;
const TRANSMITTANCE_SIZE: vec2<f32> = vec2<f32>(256.0, 64.0);
const MULTI_SCATTERING_SIZE: vec2<f32> = vec2<f32>(32.0, 32.0);

// x: Rayleigh, y: Mie, z: ozone density relative to sea level.
fn densities(h: f32) -> vec3<f32> {
    return vec3<f32>(
        exp(-h / RAYLEIGH_SCALE_HEIGHT),
        exp(-h / MIE_SCALE_HEIGHT),
        max(1.0 - abs(h - OZONE_CENTER) / OZONE_HALF_WIDTH, 0.0),
    );
}

fn extinction(h: f32) -> vec3<f32> {
    let d = densities(h);
    return RAYLEIGH_SCATTERING * d.x + vec3<f32>(MIE_EXTINCTION * d.y) + OZONE_ABSORPTION * d.z;
}

fn discriminant(r: f32, mu: f32, radius: f32) -> f32 {
    return r * r * mu * mu - (r - radius) * (r + radius);
}

fn hits_ground(r: f32, mu: f32) -> bool {
    return mu < 0.0 && discriminant(r, mu, EARTH_RADIUS) >= 0.0;
}

fn distance_to_top(r: f32, mu: f32) -> f32 {
    return max(-r * mu + sqrt(max(discriminant(r, mu, ATMOSPHERE_RADIUS), 0.0)), 0.0);
}

fn distance_to_ground(r: f32, mu: f32) -> f32 {
    return max(-r * mu - sqrt(max(discriminant(r, mu, EARTH_RADIUS), 0.0)), 0.0);
}

fn top_horizon() -> f32 {
    return sqrt((ATMOSPHERE_RADIUS - EARTH_RADIUS) * (ATMOSPHERE_RADIUS + EARTH_RADIUS));
}

// Unit coordinates to texture coordinates with texel centres on the edges (as Lut::sample).
fn lut_coord(unit: vec2<f32>, size: vec2<f32>) -> vec2<f32> {
    return (0.5 + clamp(unit, vec2<f32>(0.0), vec2<f32>(1.0)) * (size - 1.0)) / size;
}

// Transmittance to the top of the atmosphere from the table; zero into the ground.
fn transmittance(r: f32, mu: f32) -> vec3<f32> {
    if hits_ground(r, mu) {
        return vec3<f32>(0.0);
    }
    let h = top_horizon();
    let rho = sqrt(max((r - EARTH_RADIUS) * (r + EARTH_RADIUS), 0.0));
    let d = distance_to_top(r, mu);
    let d_min = ATMOSPHERE_RADIUS - r;
    let d_max = rho + h;
    let uv = vec2<f32>((d - d_min) / max(d_max - d_min, 1e-3), rho / h);
    return textureSampleLevel(transmittance_lut, lut_samp, lut_coord(uv, TRANSMITTANCE_SIZE), 0.0).rgb;
}

// Hillaire's isotropic multiple-scattering term (sun illuminance 1) from the table.
fn multi_scattering(r: f32, mu_s: f32) -> vec3<f32> {
    let uv = vec2<f32>(mu_s * 0.5 + 0.5, (r - EARTH_RADIUS) / (ATMOSPHERE_RADIUS - EARTH_RADIUS));
    return textureSampleLevel(multi_scattering_lut, lut_samp, lut_coord(uv, MULTI_SCATTERING_SIZE), 0.0).rgb;
}

fn scattering(h: f32) -> vec3<f32> {
    let d = densities(h);
    return RAYLEIGH_SCATTERING * d.x + vec3<f32>(MIE_SCATTERING * d.y);
}

fn rayleigh_phase(nu: f32) -> f32 {
    return 3.0 / (16.0 * PI) * (1.0 + nu * nu);
}

fn mie_phase(nu: f32) -> f32 {
    let g2 = MIE_G * MIE_G;
    let k = 3.0 / (8.0 * PI) * (1.0 - g2) / (2.0 + g2);
    return k * (1.0 + nu * nu) / pow(max(1.0 + g2 - 2.0 * MIE_G * nu, 1e-4), 1.5);
}

// Forward scattering over the data's dome and its reflection. Approximate
// the sun path through the lower atmosphere at one aerosol scale height.
// The dome supplies the background and the brightness scale for each set.
fn ds_low_sun(dir: vec3<f32>) -> vec3<f32> {
    let sun = frame.sun_dir.xyz;
    let low = smoothstep(-0.02, 0.0, sun.y) * (1.0 - smoothstep(0.04, 0.24, sun.y));
    if low <= 0.0 {
        return vec3<f32>(0.0);
    }
    let through = transmittance(EARTH_RADIUS + MIE_SCALE_HEIGHT, sun.y);
    let phase = mie_phase(clamp(dot(dir, sun), -1.0, 1.0)) / mie_phase(1.0);
    let beam = frame.data_sky.sun_color.rgb * through;
    return beam * (0.42 * low * phase * frame.weather.cloud_map2.z);
}

// In-scattered radiance (for a sun illuminance of 1) and transmittance along a ray that
// starts at radius `r` with view cosine `mu`, sun cosine `mu_s` and view-sun cosine `nu`,
// over `ray_length` metres in `steps` quadratically spaced steps (single scattering with
// table transmittance to the sun, plus Hillaire's multiple-scattering term; each step is
// integrated exactly for a constant source).
struct Scattering {
    light: vec3<f32>,
    through: vec3<f32>,
};

fn integrate_scattering(r: f32, mu: f32, mu_s: f32, nu: f32, ray_length: f32, steps: u32) -> Scattering {
    let phase_r = rayleigh_phase(nu);
    let phase_m = mie_phase(nu);
    var through = vec3<f32>(1.0);
    var light = vec3<f32>(0.0);
    for (var i = 0u; i < steps; i++) {
        let x0 = f32(i) / f32(steps);
        let x1 = f32(i + 1u) / f32(steps);
        let t = 0.5 * (x0 * x0 + x1 * x1) * ray_length;
        let dt = (x1 * x1 - x0 * x0) * ray_length;
        let r_t = sqrt(r * r + 2.0 * r * mu * t + t * t);
        let mu_s_t = clamp((r * mu_s + t * nu) / r_t, -1.0, 1.0);
        let h = r_t - EARTH_RADIUS;
        let ext = extinction(h);
        let d = densities(h);
        let single = (RAYLEIGH_SCATTERING * (d.x * phase_r) + vec3<f32>(MIE_SCATTERING * d.y * phase_m))
            * transmittance(r_t, mu_s_t);
        let multiple = scattering(h) * multi_scattering(r_t, mu_s_t);
        let step = exp(-ext * dt);
        // (A ray far above the air, as at the sea's horizon, has no extinction left: 0 / 0.)
        light += through * (single + multiple) * (vec3<f32>(1.0) - step) / max(ext, vec3<f32>(1e-12));
        through *= step;
    }
    return Scattering(light, through);
}
