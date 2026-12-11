// Ocean pass (documentation/rendering.md, "Ocean"): the sea surface from the wave grids of
// the caller's spectral wave model (documentation/ocean.md), drawn inside the forward pass
// after opaque and masked geometry, before the sky.
//
// Geometry: a camera-centred polar grid (relative to the camera, metres) displaced by the
// summed cascades, each sampled at the mip level of the local vertex spacing (so the mesh
// never aliases the waves; far away the surface becomes the flat mean), and dropped by
// d^2 / 2R on the map sphere so it ends at the true horizon.
//
// Shading, per pixel: normal and Jacobian from the filtered derivative grids (Tessendorf,
// "Simulating Ocean Water", 2001); Schlick Fresnel for water (IOR 1.33); the reflected sky
// from the atmosphere model; a GGX sun glint whose roughness is the slope variance the
// pixel does not resolve (Bruneton, Neyret, Holzschuch, Eurographics 2010) plus the
// sub-grid ripples (Cox and Munk 1954); light from the water body and through thin wave
// crests; whitecap foam where the Jacobian folds; sun shadows; aerial perspective along
// the view ray with the sky's own model.
//
// Group 0 (`frame`, `sun_shadow`) comes from frame.wgsl and the atmosphere model from
// atmosphere.wgsl, both prepended by the renderer.

struct Ocean {
    // Per cascade: x = 1 / patch size, yz = texture offset of the camera, w = cell size.
    cascades: array<vec4<f32>, 4>,
    // Unresolved slope variance per cascade and mip level (4 vec4 = 16 levels each).
    slope_variance: array<vec4<f32>, 16>,
    // x: cascade count, y: resolution, z: mip levels, w: sea level (local y).
    params: vec4<f32>,
    // x: curvature 1 / 2R, y: grid segments, z: foam strength, w: height std dev (m).
    surface: vec4<f32>,
    // x: sub-grid slope variance, y: foam Jacobian threshold, z: whitecap coverage.
    micro: vec4<f32>,
};
@group(1) @binding(0) var<uniform> ocean: Ocean;
// (Dx, h, Dz, dDx/dz), one layer per cascade, full mip chains.
@group(1) @binding(1) var displacement_tex: texture_2d_array<f32>;
// (dh/dx, dh/dz, dDx/dx, dDz/dz).
@group(1) @binding(2) var derivatives_tex: texture_2d_array<f32>;
@group(1) @binding(3) var ocean_samp: sampler;

const TAU: f32 = 6.28318531;
// Normal-incidence reflectance of water: ((1.33 - 1) / (1.33 + 1))^2.
const WATER_F0: f32 = 0.02;
// Diffuse reflectance of the deep water body (light scattered back out of the water,
// irradiance-weighted): deep blue-green open ocean.
const BODY_ALBEDO: vec3<f32> = vec3<f32>(0.0035, 0.014, 0.020);
// Light through thin, sunlit wave crests (subsurface scattering, green-tinted).
const CREST_COLOR: vec3<f32> = vec3<f32>(0.004, 0.030, 0.026);
const FOAM_ALBEDO: f32 = 0.8;
// Foam ramps in over this Jacobian range around the threshold (ocean.micro.y, set on the
// CPU so whitecaps cover the measured fraction of the sea for the wind).
const FOAM_EDGE: f32 = 0.12;
// Slope variance of the sun's own disc (about 0.5 degrees): keeps the glint finite.
const SUN_SLOPE_VARIANCE: f32 = 0.0001;
const REFLECTION_STEPS: u32 = 12u;
const AERIAL_STEPS: u32 = 8u;
// Cap of the glint radiance (half-float target).
const GLINT_MAX: f32 = 30000.0;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    // Displaced surface point relative to the camera.
    @location(0) rel: vec3<f32>,
    // Undisplaced reference point (x, z) relative to the camera.
    @location(1) ref_xz: vec2<f32>,
};

fn cascade_uv(c: u32, ref_xz: vec2<f32>) -> vec2<f32> {
    return ref_xz * ocean.cascades[c].x + ocean.cascades[c].yz;
}

@vertex
fn vs_main(@location(0) grid: vec2<f32>) -> VsOut {
    let count = u32(ocean.params.x);
    let cells = ocean.params.y;
    // Radial spacing of the polar grid here (3x the angular one, ocean::polar_grid).
    let spacing = max(length(grid) * 3.0 * TAU / ocean.surface.y, 1e-3);
    var d = vec3<f32>(0.0);
    for (var c = 0u; c < count; c++) {
        // One texel per vertex step: waves shorter than two steps are filtered out.
        let lod = max(log2(spacing * ocean.cascades[c].x * cells) + 0.5, 0.0);
        d += textureSampleLevel(displacement_tex, ocean_samp, cascade_uv(c, grid), c, lod).xyz;
    }
    let horizontal = grid + d.xz;
    let drop = dot(horizontal, horizontal) * ocean.surface.x;
    let rel = vec3<f32>(horizontal.x, ocean.params.w + d.y - drop - frame.camera_pos.y, horizontal.y);
    var out: VsOut;
    var clip = frame.view_proj * vec4<f32>(frame.camera_pos.xyz + rel, 1.0);
    // Beyond the camera's far plane: keep the sea just in front of it (reverse-Z), so it
    // still reaches the horizon.
    if clip.w > 0.0 {
        clip.z = max(clip.z, clip.w * 1e-7);
    }
    out.clip = clip;
    out.rel = rel;
    out.ref_xz = grid;
    return out;
}

// Slope variance a cascade leaves unresolved at mip level `lod` (CPU table, linear).
fn unresolved_variance(c: u32, lod: f32) -> f32 {
    let top = ocean.params.z - 1.0;
    let l = clamp(lod, 0.0, top);
    let i = u32(floor(l));
    let j = min(i + 1u, u32(top));
    let a = ocean.slope_variance[c * 4u + i / 4u][i % 4u];
    let b = ocean.slope_variance[c * 4u + j / 4u][j % 4u];
    return mix(a, b, l - f32(i));
}

fn hash(p: vec2<i32>) -> f32 {
    var h = u32(p.x) * 1664525u + u32(p.y) * 1013904223u + 374761393u;
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h) * (1.0 / 4294967295.0);
}

// Value noise with `period` cells per unit of `uv`, tiling with the cascade's patch.
fn tiled_noise(uv: vec2<f32>, period: i32) -> f32 {
    let p = uv * f32(period);
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash(((i % period) + period) % period);
    let b = hash((((i + vec2<i32>(1, 0)) % period) + period) % period);
    let c = hash((((i + vec2<i32>(0, 1)) % period) + period) % period);
    let d = hash((((i + vec2<i32>(1, 1)) % period) + period) % period);
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

// One foam octave (`period` noise cells per patch of cascade `c`), faded to its mean once
// the pixel footprint covers its cells, so distant foam does not sparkle.
fn foam_octave(c: u32, period: i32, ref_xz: vec2<f32>, footprint: f32) -> f32 {
    let cell = 1.0 / (ocean.cascades[c].x * f32(period));
    let fade = clamp(footprint / cell - 0.5, 0.0, 1.0);
    return mix(tiled_noise(cascade_uv(c, ref_xz), period), 0.5, fade);
}

fn d_ggx(n_dot_h: f32, a2: f32) -> f32 {
    let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

fn v_smith_ggx_correlated(n_dot_v: f32, n_dot_l: f32, a2: f32) -> f32 {
    let gv = n_dot_l * sqrt(n_dot_v * n_dot_v * (1.0 - a2) + a2);
    let gl = n_dot_v * sqrt(n_dot_l * n_dot_l * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
}

fn fresnel_water(cos_theta: f32) -> f32 {
    return WATER_F0 + (1.0 - WATER_F0) * pow(1.0 - clamp(cos_theta, 0.0, 1.0), 5.0);
}

// Sky radiance along `dir` (upwards) seen from the sea surface.
fn sky_radiance(dir: vec3<f32>) -> vec3<f32> {
    if frame.sun_illuminance.w < 0.5 {
        return frame.sky_color.rgb;
    }
    let r = EARTH_RADIUS + MIN_ALTITUDE;
    let sun = frame.sun_dir.xyz;
    let s = integrate_scattering(r, dir.y, sun.y, dot(dir, sun), distance_to_top(r, dir.y), REFLECTION_STEPS);
    return s.light * frame.sun_illuminance.rgb;
}

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let count = u32(ocean.params.x);
    let cells = ocean.params.y;

    // Filtered grids (implicit derivatives: sample before any non-uniform branch).
    let footprint = sqrt(max(length(dpdx(in.ref_xz)) * length(dpdy(in.ref_xz)), 1e-12));
    var disp = vec4<f32>(0.0);
    var der = vec4<f32>(0.0);
    var unresolved = 0.0;
    var total = 0.0;
    // Foam folds come from all but the smallest cascade (ocean::foam_cascades).
    let foam_count = select(count, count - 1u, count > 1u);
    var foam_der = vec4<f32>(0.0);
    var foam_dxz = 0.0;
    for (var c = 0u; c < count; c++) {
        let uv = cascade_uv(c, in.ref_xz);
        disp += textureSample(displacement_tex, ocean_samp, uv, c);
        der += textureSample(derivatives_tex, ocean_samp, uv, c);
        unresolved += unresolved_variance(c, log2(footprint * ocean.cascades[c].x * cells));
        total += ocean.slope_variance[c * 4u + 3u].w;
        if c + 1u == foam_count {
            foam_der = der;
            foam_dxz = disp.w;
        }
    }
    // Share of the wave slopes this pixel no longer resolves (0 near, 1 far away).
    let filtered = clamp(unresolved / max(total, 1e-6), 0.0, 1.0);
    // Foam texture: three octaves of value noise tiling with the two smallest cascades.
    let small = max(count, 1u) - 1u;
    let mid = max(count, 2u) - 2u;
    let foam_pattern = 0.5 * foam_octave(small, 48, in.ref_xz, footprint)
        + 0.3 * foam_octave(small, 16, in.ref_xz, footprint)
        + 0.2 * foam_octave(mid, 32, in.ref_xz, footprint);

    let l = frame.sun_dir.xyz;
    let sun_up = max(l.y, 0.0);
    if !front && in.rel.y > 0.0 {
        // Seen from below (underwater view is not modelled yet): flat dark water.
        let e = frame.sun_color.rgb * sun_up + PI * frame.sky_color.rgb;
        return vec4<f32>(BODY_ALBEDO / PI * e * 0.5, 1.0);
    }

    let dist = max(length(in.rel), 1e-3);
    let v = -in.rel / dist;
    let t_x = vec3<f32>(1.0 + der.z, der.x, disp.w);
    let t_z = vec3<f32>(disp.w, der.y, 1.0 + der.w);
    var n = normalize(cross(t_z, t_x));
    // Normals facing away from the eye (grazing views over filtered slopes): bend back.
    let n_dot_v_raw = dot(n, v);
    if n_dot_v_raw < 0.01 {
        n = normalize(n + v * (0.01 - n_dot_v_raw));
    }
    let n_dot_v = max(dot(n, v), 1e-4);
    let jacobian = (1.0 + foam_der.z) * (1.0 + foam_der.w) - foam_dxz * foam_dxz;

    // Sun visibility at the surface (geometric normal up).
    var shadow = 0.0;
    if sun_up > 0.0 {
        shadow = sun_shadow(frame.camera_pos.xyz + in.rel, vec3<f32>(0.0, 1.0, 0.0), max(l.y, 0.05));
    }
    let e_sun = frame.sun_color.rgb * shadow;
    let e_sky = PI * frame.sky_color.rgb;

    // Reflected sky (rays turned down by steep slopes graze the horizon instead).
    var r = reflect(-v, n);
    r = normalize(vec3<f32>(r.x, max(r.y, 0.0), r.z));
    let fresnel = fresnel_water(n_dot_v);
    let reflected = sky_radiance(r) * fresnel;

    // Sun glint: GGX with the unresolved slope variance as roughness (alpha^2).
    let a2 = clamp(unresolved + ocean.micro.x + SUN_SLOPE_VARIANCE, 1e-4, 1.0);
    let h = normalize(l + v);
    let n_dot_l = max(dot(n, l), 0.0);
    let glint = min(
        d_ggx(max(dot(n, h), 0.0), a2) * v_smith_ggx_correlated(n_dot_v, n_dot_l, a2)
            * fresnel_water(max(dot(v, h), 0.0)) * n_dot_l * e_sun,
        vec3<f32>(GLINT_MAX),
    );

    // Water body and thin crests lit through (stronger looking towards the sun).
    let body = BODY_ALBEDO / PI * (e_sun * sun_up + e_sky);
    let crest = clamp(disp.y / max(2.0 * ocean.surface.w, 0.05), 0.0, 1.0);
    let towards_sun = pow(clamp(dot(-v, l), 0.0, 1.0), 4.0);
    let through = CREST_COLOR * e_sun * crest * (0.2 + towards_sun);
    var color = reflected + glint + (1.0 - fresnel) * (body + through);

    // Whitecaps where the surface is most compressed; where the waves are filtered away,
    // their average coverage instead.
    // Dense where the fold is strong, lacy towards its edges.
    let local = clamp((ocean.micro.y - jacobian) / FOAM_EDGE + 0.5, 0.0, 1.0);
    let lacy = clamp((foam_pattern - (1.0 - local)) * 4.0, 0.0, 1.0);
    let foam = clamp(mix(lacy, ocean.micro.z, filtered) * ocean.surface.z, 0.0, 1.0);
    // Foam lit as a diffuse surface, thinner (darker, more transparent) in the pattern's gaps.
    let foam_light = FOAM_ALBEDO * (0.7 + 0.3 * foam_pattern) / PI
        * (e_sun * max(dot(n, l), 0.0) + e_sky);
    color = mix(color, foam_light, foam * 0.9);

    // Aerial perspective: the sky model along the view ray from the camera.
    if frame.sun_illuminance.w > 0.5 {
        let r0 = EARTH_RADIUS + clamp(frame.ground_albedo.w, MIN_ALTITUDE, 90000.0);
        let dir = -v;
        let s = integrate_scattering(r0, dir.y, l.y, dot(dir, l), dist, AERIAL_STEPS);
        color = color * s.through + s.light * frame.sun_illuminance.rgb;
    }
    return vec4<f32>(color, 1.0);
}
