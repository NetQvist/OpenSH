// Bloom (documentation/rendering/lighting.md, "Bloom"): a mip chain of the resolved HDR image, after
// J. Jimenez, "Next Generation Post Processing in Call of Duty: Advanced Warfare" (2014).
// Down: 13-tap filter, each pass halving the size; the first pass weights its four groups by
// 1 / (1 + luma) (Karis average) so single very bright pixels do not flicker. Up: 3x3 tent
// filter added onto the next larger level. The tonemap pass mixes the result in.

// First downsample pass (from the full-resolution HDR image): Karis average.
override KARIS: bool = false;

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VsOut {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    var out: VsOut;
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

fn tap(uv: vec2<f32>, texel: vec2<f32>, x: f32, y: f32) -> vec3<f32> {
    return textureSampleLevel(src, samp, uv + vec2<f32>(x, y) * texel, 0.0).rgb;
}

fn karis(c: vec3<f32>) -> f32 {
    return 1.0 / (1.0 + dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)));
}

@fragment
fn fs_down(in: VsOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(src));
    let a = tap(in.uv, texel, -2.0, -2.0);
    let b = tap(in.uv, texel, 0.0, -2.0);
    let c = tap(in.uv, texel, 2.0, -2.0);
    let d = tap(in.uv, texel, -2.0, 0.0);
    let e = tap(in.uv, texel, 0.0, 0.0);
    let f = tap(in.uv, texel, 2.0, 0.0);
    let g = tap(in.uv, texel, -2.0, 2.0);
    let h = tap(in.uv, texel, 0.0, 2.0);
    let i = tap(in.uv, texel, 2.0, 2.0);
    let j = tap(in.uv, texel, -1.0, -1.0);
    let k = tap(in.uv, texel, 1.0, -1.0);
    let l = tap(in.uv, texel, -1.0, 1.0);
    let m = tap(in.uv, texel, 1.0, 1.0);
    // Five overlapping 2x2 boxes: the centre one weighs 0.5, the corner ones 0.125 each.
    let centre = (j + k + l + m) * 0.25;
    let tl = (a + b + d + e) * 0.25;
    let tr = (b + c + e + f) * 0.25;
    let bl = (d + e + g + h) * 0.25;
    let br = (e + f + h + i) * 0.25;
    var color: vec3<f32>;
    if KARIS {
        let w0 = 0.5 * karis(centre);
        let w1 = 0.125 * karis(tl);
        let w2 = 0.125 * karis(tr);
        let w3 = 0.125 * karis(bl);
        let w4 = 0.125 * karis(br);
        color = (centre * w0 + tl * w1 + tr * w2 + bl * w3 + br * w4) / (w0 + w1 + w2 + w3 + w4);
    } else {
        color = centre * 0.5 + (tl + tr + bl + br) * 0.125;
    }
    return vec4<f32>(max(color, vec3<f32>(0.0)), 1.0);
}

@fragment
fn fs_up(in: VsOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(src));
    var sum = tap(in.uv, texel, 0.0, 0.0) * 4.0;
    sum += (tap(in.uv, texel, -1.0, 0.0) + tap(in.uv, texel, 1.0, 0.0)
        + tap(in.uv, texel, 0.0, -1.0) + tap(in.uv, texel, 0.0, 1.0)) * 2.0;
    sum += tap(in.uv, texel, -1.0, -1.0) + tap(in.uv, texel, 1.0, -1.0)
        + tap(in.uv, texel, -1.0, 1.0) + tap(in.uv, texel, 1.0, 1.0);
    // Added onto the target by the pipeline's blend state.
    return vec4<f32>(sum / 16.0, 1.0);
}
