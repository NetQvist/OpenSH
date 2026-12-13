// Shadow casters: depth only into one cascade of the sun's shadow map
// (documentation/rendering/lighting.md, "Shadows"). Opaque casters have no fragment stage; masked
// casters run fs_mask for the alpha test. Blended materials cast no shadow.

struct Cascade {
    view_proj: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> cascade: Cascade;

struct Material {
    base_color: vec4<f32>,
    // x: roughness, y: metallic, z: alpha cutoff, w: unused.
    params: vec4<f32>,
    // rgb: emissive colour (unused here; same layout as forward.wgsl).
    emissive: vec4<f32>,
};
@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var base_tex: texture_2d<f32>;
@group(1) @binding(2) var base_samp: sampler;

struct VsIn {
    @location(0) position: vec3<f32>,
    @location(2) uv0: vec2<f32>,
    @location(4) m0: vec4<f32>,
    @location(5) m1: vec4<f32>,
    @location(6) m2: vec4<f32>,
    @location(7) m3: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv0: vec2<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    let model = mat4x4<f32>(in.m0, in.m1, in.m2, in.m3);
    var out: VsOut;
    out.clip = cascade.view_proj * (model * vec4<f32>(in.position, 1.0));
    out.uv0 = in.uv0;
    return out;
}

@fragment
fn fs_mask(in: VsOut) {
    let a = material.base_color.a * textureSample(base_tex, base_samp, in.uv0).a;
    if a < material.params.z {
        discard;
    }
}
