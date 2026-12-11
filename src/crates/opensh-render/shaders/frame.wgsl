// Frame bindings (group 0), shared by forward.wgsl and sky.wgsl: the renderer prepends this
// file to both. Layout: `gpu::FrameUniforms` (documentation/rendering.md).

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
    // x: cosine of the sun disc's angular radius, y: its solid angle (sr).
    sun_disc: vec4<f32>,
};
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var shadow_map: texture_depth_2d_array;
@group(0) @binding(2) var shadow_samp: sampler_comparison;
// Sky look-up tables (src/sky.rs): transmittance (256x64) and multiple scattering (32x32).
@group(0) @binding(3) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(4) var multi_scattering_lut: texture_2d<f32>;
@group(0) @binding(5) var lut_samp: sampler;
