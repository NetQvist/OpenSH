// Mip levels of a 2D interface texture made on the GPU (`pass/ui2d_mips.rs`): level n from
// level n-1, the same filter as the CPU's `mipmap::generate` (sRGB colour averaged in linear
// light weighted by alpha, alpha a plain average, odd edges clamped). Both levels are read
// and written as raw bytes (an `Rgba8Unorm` view of the sRGB texture); the decode table and
// the encode thresholds are the CPU's, so a level matches the CPU's to within the rounding
// of the GPU's arithmetic (at most one step on rare texels).

@group(0) @binding(0) var src: texture_2d<f32>;
// Linear value of each sRGB code.
@group(0) @binding(1) var<storage, read> decode: array<f32, 256>;
// `up[k]`: the least linear value that encodes to code k + 1 or more.
@group(0) @binding(2) var<storage, read> up: array<f32, 255>;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// The texel's bytes.
fn texel(p: vec2<i32>, last: vec2<i32>) -> vec4<u32> {
    let c = textureLoad(src, min(p, last), 0);
    return vec4<u32>(round(c * 255.0));
}

// The sRGB code of a linear value: the number of thresholds at or below it.
fn encode(v: f32) -> u32 {
    if !(v > 0.0) {
        return 0u;
    }
    if v >= 1.0 {
        return 255u;
    }
    var lo = 0u;
    var hi = 255u;
    while lo < hi {
        let mid = (lo + hi) / 2u;
        if v >= up[mid] {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return lo;
}

fn channel(a: vec4<u32>, b: vec4<u32>, c: vec4<u32>, d: vec4<u32>, i: u32, alpha_sum: u32) -> u32 {
    if alpha_sum > 0u {
        let sum = decode[a[i]] * f32(a.w) + decode[b[i]] * f32(b.w) + decode[c[i]] * f32(c.w)
            + decode[d[i]] * f32(d.w);
        return encode(sum / f32(alpha_sum));
    }
    let sum = decode[a[i]] + decode[b[i]] + decode[c[i]] + decode[d[i]];
    return encode(sum / 4.0);
}

@fragment
fn fs_mip(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let last = vec2<i32>(textureDimensions(src)) - 1;
    let o = vec2<i32>(pos.xy) * 2;
    let a = texel(o, last);
    let b = texel(o + vec2<i32>(1, 0), last);
    let c = texel(o + vec2<i32>(0, 1), last);
    let d = texel(o + vec2<i32>(1, 1), last);
    let alpha_sum = a.w + b.w + c.w + d.w;
    let rgb = vec3<u32>(
        channel(a, b, c, d, 0u, alpha_sum),
        channel(a, b, c, d, 1u, alpha_sum),
        channel(a, b, c, d, 2u, alpha_sum),
    );
    let alpha = (alpha_sum + 2u) / 4u;
    return vec4<f32>(vec4<u32>(rgb, alpha)) / 255.0;
}
