// Sky pass: the physically based atmosphere (single scattering raymarched, multiple
// scattering and transmittance from look-up tables) as the background (documentation/rendering.md,
// "Sky"). Drawn inside the forward pass after opaque and masked geometry, as a full-screen
// triangle at the far plane (reverse-Z depth 0) with depth test GreaterEqual, so only
// pixels no geometry covered are shaded.
//
// The atmosphere model is the GPU copy of src/sky.rs: keep constants and formulas in step.
// Group 0 (`frame`) comes from frame.wgsl, prepended by the renderer.

const PI: f32 = 3.14159265;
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
const VIEW_STEPS: u32 = 24u;
const TRANSMITTANCE_SIZE: vec2<f32> = vec2<f32>(256.0, 64.0);
const MULTI_SCATTERING_SIZE: vec2<f32> = vec2<f32>(32.0, 32.0);
// Sun disc radiance cap (half-float range; the disc size comes from frame.sun_disc).
const SUN_DISC_MAX: f32 = 30000.0;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VsOut {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    var out: VsOut;
    // Depth 0 = the far plane in reverse-Z.
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    out.ndc = vec2<f32>(x, y);
    return out;
}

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

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let far = frame.sky_inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let view = normalize(far.xyz / far.w);
    let sun = frame.sun_dir.xyz;
    let sun_e = frame.sun_illuminance.rgb;
    let albedo = frame.ground_albedo.rgb;
    let r = EARTH_RADIUS + clamp(frame.ground_albedo.w, MIN_ALTITUDE, 90000.0);
    let mu = view.y;
    let mu_s = sun.y;
    let nu = dot(view, sun);
    let ground = hits_ground(r, mu);
    var ray_length: f32;
    if ground {
        ray_length = distance_to_ground(r, mu);
    } else {
        ray_length = distance_to_top(r, mu);
    }
    let phase_r = rayleigh_phase(nu);
    let phase_m = mie_phase(nu);
    var through = vec3<f32>(1.0);
    var light = vec3<f32>(0.0);
    for (var i = 0u; i < VIEW_STEPS; i++) {
        let x0 = f32(i) / f32(VIEW_STEPS);
        let x1 = f32(i + 1u) / f32(VIEW_STEPS);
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
        // Exact integral of a constant source over the step.
        let step = exp(-ext * dt);
        light += through * (single + multiple) * (vec3<f32>(1.0) - step) / ext;
        through *= step;
    }
    var color = light * sun_e;
    let view_t = through;
    if ground {
        let r_g = sqrt(r * r + 2.0 * r * mu * ray_length + ray_length * ray_length);
        let mu_s_g = clamp((r * mu_s + ray_length * nu) / r_g, -1.0, 1.0);
        let sun_at_ground = sun_e * transmittance(EARTH_RADIUS, mu_s_g) * max(mu_s_g, 0.0);
        color += view_t * albedo / PI * sun_at_ground;
    } else if nu > frame.sun_disc.x {
        // The sun's disc, seen through the air, with simple limb darkening; its total light
        // is the sun illuminance whatever the apparent size.
        let cos_radius = frame.sun_disc.x;
        let edge = clamp((nu - cos_radius) / (1.0 - cos_radius), 0.0, 1.0);
        let limb = 0.6 + 0.4 * sqrt(edge);
        color += min(sun_e * view_t / frame.sun_disc.y * limb, vec3<f32>(SUN_DISC_MAX));
    }
    return vec4<f32>(color, 1.0);
}
