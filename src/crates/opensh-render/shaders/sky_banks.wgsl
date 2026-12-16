// The data's cloud banks' puffs (src/pass/sky_banks.rs; documentation/rendering/sky-banks.md):
// flat-lying sprites (level quads: long thin streaks low over the horizon, wide soft
// blotches overhead) in the sky's rotation-only view (the viewer at the origin, the sky
// scene's units), summed order-free: rgb opacity × colour, a opacity. The sky pass lights
// and composites the sum (sky.wgsl `sky_banked`).

struct Banks {
    view_proj: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> banks: Banks;
@group(0) @binding(1) var puff_tex: texture_2d_array<f32>;
@group(0) @binding(2) var puff_samp: sampler;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) colour_opacity: vec4<f32>,
    @location(2) @interpolate(flat) layer: i32,
};

@vertex
fn vs_main(
    @builtin(vertex_index) i: u32,
    @location(0) position_size: vec4<f32>,
    @location(1) colour_opacity: vec4<f32>,
    @location(2) turn_layer: vec4<f32>,
) -> VsOut {
    let corner = vec2<f32>(f32(i & 1u), f32((i >> 1u) & 1u)) * 2.0 - 1.0;
    let c = cos(turn_layer.x);
    let s = sin(turn_layer.x);
    let turned = vec2<f32>(c * corner.x - s * corner.y, s * corner.x + c * corner.y);
    let half = 0.5 * position_size.w;
    let p = position_size.xyz + vec3<f32>(turned.x, 0.0, turned.y) * half;
    var out: VsOut;
    out.clip = banks.view_proj * vec4<f32>(p, 1.0);
    // On the far plane whatever the camera's far distance (the sky's units are not
    // metres); behind the viewer (w < 0) still clipped.
    out.clip.z = 0.0;
    out.uv = corner * vec2<f32>(0.5, -0.5) + 0.5;
    out.colour_opacity = colour_opacity;
    out.layer = i32(turn_layer.y);

    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let t = textureSample(puff_tex, puff_samp, in.uv, in.layer);
    let a = in.colour_opacity.a * t.a;
    return vec4<f32>(in.colour_opacity.rgb * t.rgb * a, a);
}
