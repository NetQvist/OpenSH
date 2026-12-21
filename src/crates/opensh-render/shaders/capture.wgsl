// Frame capture (documentation/rendering/frame-capture.md): copies one of the frame's
// buffers, whatever its format, into an Rgba32Float target of the same size. One texel is
// one texel: nothing is filtered, so a NaN or an infinity arrives as it was stored.

@group(0) @binding(0) var color_tex: texture_2d<f32>;
@group(0) @binding(0) var depth_tex: texture_depth_2d;
@group(0) @binding(0) var depth_msaa_tex: texture_depth_multisampled_2d;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_color(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(color_tex, vec2<i32>(p.xy), 0);
}

@fragment
fn fs_depth(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(textureLoad(depth_tex, vec2<i32>(p.xy), 0), 0.0, 0.0, 0.0);
}

// The first sample stands for the pixel.
@fragment
fn fs_depth_msaa(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(textureLoad(depth_msaa_tex, vec2<i32>(p.xy), 0), 0.0, 0.0, 0.0);
}
