// Frame bindings (group 0) and the sun shadow lookup, shared by forward.wgsl, sky.wgsl and
// ocean.wgsl: the renderer prepends this file to each.
// Layout: `gpu::FrameUniforms` (documentation/rendering.md).

struct Frame {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    // xyz: unit direction towards the sun.
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sky_color: vec4<f32>,
    ground_color: vec4<f32>,
    // xyz: unit camera forward; view depth = dot(p - camera_pos, camera_forward).
    camera_forward: vec4<f32>,
    shadow_matrices: array<mat4x4<f32>, 4>,
    // View depth where each cascade ends.
    cascade_far: vec4<f32>,
    // World size of one shadow texel per cascade.
    cascade_texel: vec4<f32>,
    // x: cascade count (0 = off), y: 1 / shadow map resolution, z: fade start depth.
    shadow_params: vec4<f32>,
    // Clip -> world direction (camera rotation only).
    sky_inv_view_proj: mat4x4<f32>,
    // xyz: sun illuminance at the top of the atmosphere; w: 1 = sky enabled.
    sun_illuminance: vec4<f32>,
    // xyz: ground albedo below the horizon; w: viewer altitude (m).
    ground_albedo: vec4<f32>,
    // x: cosine of the sun disc's angular radius, y: its solid angle (sr), z: 1 = the ocean
    // covers everything below the horizon.
    sun_disc: vec4<f32>,
};
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var shadow_map: texture_depth_2d_array;
@group(0) @binding(2) var shadow_samp: sampler_comparison;
// Sky look-up tables (src/sky.rs): transmittance (256x64) and multiple scattering (32x32).
@group(0) @binding(3) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(4) var multi_scattering_lut: texture_2d<f32>;
@group(0) @binding(5) var lut_samp: sampler;

// Sun visibility in [0, 1] at `world_pos` with geometric normal `n` (towards the sun side
// when lit). The receiver is offset along the normal by about a texel, more at grazing
// angles, to avoid self-shadowing acne without a large depth bias.
fn sun_shadow(world_pos: vec3<f32>, n: vec3<f32>, n_dot_l: f32) -> f32 {
    let count = u32(frame.shadow_params.x);
    if count == 0u {
        return 1.0;
    }
    let depth = dot(world_pos - frame.camera_pos.xyz, frame.camera_forward.xyz);
    var c = count;
    for (var i = 0u; i < count; i++) {
        if depth < frame.cascade_far[i] {
            c = i;
            break;
        }
    }
    if c >= count {
        return 1.0;
    }
    let slope = sqrt(max(1.0 - n_dot_l * n_dot_l, 0.0));
    let offset = n * frame.cascade_texel[c] * (0.75 + 1.5 * slope);
    let p = frame.shadow_matrices[c] * vec4<f32>(world_pos + offset, 1.0);
    let uv = p.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let reference = clamp(p.z, 0.0, 1.0);
    let texel = frame.shadow_params.y;
    var lit = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let o = vec2<f32>(f32(x), f32(y)) * texel;
            lit += textureSampleCompareLevel(shadow_map, shadow_samp, uv + o, c, reference);
        }
    }
    lit /= 9.0;
    // Fade out towards the end of the last cascade.
    let fade_start = frame.shadow_params.z;
    let end = frame.cascade_far[count - 1u];
    let fade = clamp((depth - fade_start) / max(end - fade_start, 1e-3), 0.0, 1.0);
    return mix(lit, 1.0, fade);
}
