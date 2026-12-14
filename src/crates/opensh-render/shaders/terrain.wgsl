// Terrain pass (documentation/rendering/terrain.md, "Terrain"): height tiles from the caller,
// drawn inside the forward pass after opaque and masked geometry and before the ocean.
//
// Vertex: tile-local grid position plus the tile's offset from the camera-relative origin
// (computed in f64 on the CPU), morphed towards the coarser grid's height near the far end
// of the tile's LOD range (CDLOD), skirts lowered, and dropped by d^2 / 2R on the map sphere
// like the sea (ADR 0014).
//
// Fragment: per terrain type a low-ground, a plain-ground and a slope layer of a texture
// array, chosen by height and slope as the data's Terrain.cfg describes, blended between
// the tile's two types; the detail layer modulates around its mean; Lambert sun with the
// cascaded shadows, hemispheric ambient, aerial perspective from the atmosphere model, and
// the water volume when seen from below the sea.
//
// Group 0 (`frame`, `sun_shadow`, water helpers) comes from frame.wgsl and the atmosphere
// model from atmosphere.wgsl, both prepended by the renderer.

// The reflection pass's variant (src/pass/reflection.rs): the ground above the mean sea
// only, without aerial perspective and fog (the sea's shading adds them along the path).
override REFLECTION: bool = false;

struct Terrain {
    // Per type: low, plain, slope layer.
    types: array<vec4<u32>, 16>,
    // Per type and slot: tint.
    tints: array<vec4<f32>, 48>,
    // x: macro period (m), y: ground repeats per macro period, z: detail repeats per
    // ground repeat, w: detail layer (-1 none).
    texturing: vec4<f32>,
    // x: low max height (m), y: slope start, z: slope end, w: 1 / mean detail.
    rules: vec4<f32>,
    // x: curvature 1/2R, y: morph on, z: micro detail, w: type count.
    params: vec4<f32>,
};
@group(1) @binding(0) var<uniform> terrain: Terrain;
@group(1) @binding(1) var layers: texture_2d_array<f32>;
@group(1) @binding(2) var layer_samp: sampler;

// Share of the ground colour replaced by its grey on the sea floor (OpenSH choice).
const SEABED_GREY: f32 = 0.8;
const AERIAL_STEPS: u32 = 8u;
// Micro detail: our addition for close views, the detail layer at this many repeats per
// ground repeat, faded out beyond MICRO_FADE metres.
const MICRO_REPEATS: f32 = 16.0;
const MICRO_FADE: f32 = 400.0;

struct VsIn {
    @location(0) pos: vec4<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) attr: vec4<f32>,
    @location(3) offset: vec4<f32>,
    @location(4) morph: vec4<f32>,
    @location(5) phase: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    // Point relative to the camera (before the curvature drop), metres.
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // x: type blend, y: land coverage, z: height above sea level.
    @location(2) attr: vec3<f32>,
    // Texture coordinate in macro periods (phase-corrected).
    @location(3) uv: vec2<f32>,
    @location(4) @interpolate(flat) types: vec2<u32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    let local = in.offset.xyz + vec3<f32>(in.pos.x, 0.0, in.pos.z);
    let flat_rel = local - frame.camera_pos.xyz;
    // Morph by the distance to the camera (horizontal and vertical).
    var h = in.pos.y;
    if terrain.params.y > 0.5 {
        let d = length(vec3<f32>(flat_rel.x, in.pos.y + in.offset.y - frame.camera_pos.y, flat_rel.z));
        let k = clamp((d - in.morph.x) / (in.morph.y - in.morph.x), 0.0, 1.0);
        h = mix(in.pos.y, in.pos.w, k);
    }
    let skirt = in.normal.w * in.phase.z;
    var rel = vec3<f32>(flat_rel.x, h - skirt + in.offset.y - frame.camera_pos.y, flat_rel.z);
    let drop = dot(rel.xz, rel.xz) * terrain.params.x;
    var out: VsOut;
    var clip = frame.view_proj * vec4<f32>(frame.camera_pos.xyz + rel - vec3<f32>(0.0, drop, 0.0), 1.0);
    // Beyond the far plane: keep it just in front of it (reverse-Z), like the sea.
    if clip.w > 0.0 {
        clip.z = max(clip.z, clip.w * 1e-7);
    }
    out.clip = clip;
    out.rel = rel;
    out.normal = in.normal.xyz;
    out.attr = vec3<f32>(in.attr.x, in.attr.y, h - skirt);
    out.uv = in.phase.xy + vec2<f32>(in.pos.x, in.pos.z) / terrain.texturing.x;
    out.types = vec2<u32>(u32(in.morph.z), u32(in.morph.w));
    return out;
}

// A texture layer with explicit gradients (types vary per primitive, so the sampling
// may sit in non-uniform control flow).
fn layer(index: u32, uv: vec2<f32>, g: vec4<f32>) -> vec3<f32> {
    return textureSampleGrad(layers, layer_samp, uv, index, g.xy, g.zw).rgb;
}

// The mean of a layer (its last mip level).
fn layer_mean(index: u32) -> vec3<f32> {
    return textureSampleLevel(layers, layer_samp, vec2<f32>(0.5), index, 16.0).rgb;
}

// Ground albedo of terrain type `t`: the three layers sampled at `uv` (ground repeats,
// gradients `g`), mixed by the low-ground and slope weights.
fn ground(t: u32, uv: vec2<f32>, g: vec4<f32>, low_w: f32, slope_w: f32) -> vec3<f32> {
    let ty = terrain.types[t];
    let low = layer(ty.x, uv, g) * terrain.tints[t * 3u].rgb;
    let plain = layer(ty.y, uv, g) * terrain.tints[t * 3u + 1u].rgb;
    let slope = layer(ty.z, uv, g) * terrain.tints[t * 3u + 2u].rgb;
    return mix(mix(plain, low, low_w), slope, slope_w);
}

fn hemisphere(dir_y: f32) -> vec3<f32> {
    return mix(frame.ground_color.rgb, frame.sky_color.rgb, clamp(dir_y * 0.5 + 0.5, 0.0, 1.0));
}

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let height = in.attr.z;
    let count = max(u32(terrain.params.w), 1u);
    let t0 = min(in.types.x, count - 1u);
    let t1 = min(in.types.y, count - 1u);
    let g_macro = vec4<f32>(dpdx(in.uv), dpdy(in.uv));
    // The reflection pass (src/pass/reflection.rs): only the ground above the mean sea.
    if REFLECTION && frame.camera_pos.y + in.rel.y < frame.water.z {
        discard;
    }

    // Height and slope rules (Terrain.cfg): low ground up to the height limit (a 1 m
    // blend), the slope layer between the two slope values (sine of the slope angle).
    let slope = sqrt(max(1.0 - n.y * n.y, 0.0));
    let low_w = clamp(terrain.rules.x + 0.5 - height, 0.0, 1.0);
    let slope_w = smoothstep(terrain.rules.y, terrain.rules.z, slope);
    let k = terrain.texturing.y;
    let uv = in.uv * k;
    let g = g_macro * k;
    var albedo = ground(t0, uv, g, low_w, slope_w);
    if t1 != t0 && in.attr.x > 0.004 {
        albedo = mix(albedo, ground(t1, uv, g, low_w, slope_w), in.attr.x);
    }
    let dist = max(length(in.rel), 1e-3);
    // Large-scale variation (breaks the repetition at distance): the plain layer's
    // brightness over eight ground repeats against its mean.
    let plain = terrain.types[t0].y;
    let variation = luminance(layer(plain, in.uv, g_macro)) / max(luminance(layer_mean(plain)), 1e-4);
    albedo *= mix(1.0, clamp(variation, 0.6, 1.4), 0.5);
    if terrain.texturing.w >= 0.0 {
        let d = u32(terrain.texturing.w);
        let kd = terrain.texturing.z;
        let detail = layer(d, uv * kd, g * kd) * terrain.rules.w;
        albedo *= mix(vec3<f32>(1.0), detail, 0.8);
        let micro_w = terrain.params.z * clamp(1.0 - dist / MICRO_FADE, 0.0, 1.0);
        let micro = layer(d, uv * MICRO_REPEATS, g * MICRO_REPEATS) * terrain.rules.w;
        albedo *= mix(vec3<f32>(1.0), micro, 0.5 * micro_w);
    }
    // Wet ground just above the waterline is darker; so is ground in the rain.
    albedo *= mix(0.6, 1.0, clamp(height, 0.0, 1.0)) * (1.0 - 0.4 * wx_wetness(n));
    // The sea floor is grey silt rather than the land's ground colour: below 1 m the
    // albedo fades to its luminance by SEABED_GREY over 5 m (the original's floor is grey
    // under the water's tint; the observer's side-by-side screenshot, 2026-12-12).
    let silt = SEABED_GREY * clamp((-height - 1.0) / 5.0, 0.0, 1.0);
    albedo = mix(albedo, vec3<f32>(luminance(albedo)), silt);
    albedo = clamp(albedo, vec3<f32>(0.0), vec3<f32>(1.0));

    let v = -in.rel / dist;
    let l = frame.sun_dir.xyz;
    let n_dot_l = max(dot(n, l), 0.0);
    var shadow = 1.0;
    let world_pos = frame.camera_pos.xyz + in.rel;
    if n_dot_l > 0.0 {
        shadow = sun_shadow(world_pos, n, n_dot_l) * wx_cloud_shadow(world_pos, l);
    }
    // Sun (shadowed by the cloud deck too) and moon.
    let direct = albedo / PI * (frame.sun_color.rgb * n_dot_l * shadow + wx_moon_irradiance(world_pos, n));
    let ambient = albedo * hemisphere(n.y);
    var color = direct + ambient;

    if frame.water.y > 0.5 {
        // Below the sea the daylight has passed through water; seen from under water, the
        // view ray too.
        let world_y = frame.camera_pos.y + in.rel.y;
        color *= water_light(water_depth(world_y));
        if eye_underwater(-v) {
            return vec4<f32>(water_veil(color, -v, dist), 1.0);
        }
    }
    // The reflection pass leaves the air along the reflected path to the sea's shading.
    if REFLECTION {
        return vec4<f32>(color, 1.0);
    }
    // Aerial perspective: the sky model along the view ray from the camera.
    if frame.sun_illuminance.w > 0.5 {
        let r0 = EARTH_RADIUS + clamp(frame.ground_albedo.w, MIN_ALTITUDE, 90000.0);
        let dir = -v;
        let s = integrate_scattering(r0, dir.y, l.y, dot(dir, l), dist, AERIAL_STEPS);
        color = color * s.through + s.light * frame.sun_illuminance.rgb;
    }
    // Weather fog (weather.wgsl).
    return vec4<f32>(wx_fog_ray(color, -v, dist), 1.0);
}
