// Compose pass: the tonemapped 3D image (display-encoded, at the render scale, or the
// temporal pass's output at the output size) → the output
// (documentation/rendering/graphics.md): post anti-aliasing (FXAA), the scale to the
// output size, motion blur (documentation/rendering/temporal.md), sharpening
// (documentation/rendering/ui-scaling.md), display gamma, then the 2D interface layer and
// the overlay at the output's own resolution, and the sRGB encode for non-sRGB outputs or
// the scRGB scale of an HDR output. Runs only when one of these is in use; otherwise the
// tonemap pass writes the output itself.

override ENCODE_SRGB: bool = false;

struct Params {
    // xy: source (3D image) size in pixels; zw: output size in pixels.
    size: vec4<f32>,
    // x: 1 = FXAA; y: 1 / gamma; z: 1 = the source is larger than the output (four taps);
    // w: sharpening strength (0 = off, 1 = strongest).
    mode: vec4<f32>,
    // xy: overlay size in pixels (0 = none); zw: 2D interface layer size (0 = none).
    layers: vec4<f32>,
    // x: motion blur strength (0 = off; 1 = a half-frame shutter); y: longest streak in
    // parts of the image.
    motion: vec4<f32>,
    // x: 1 = HDR output (linear scRGB, no encode); y: paper white / 80 nits; z: the largest
    // encoded value (the HDR peak; 1 for standard range).
    hdr: vec4<f32>,
};
// The tonemapped image, sRGB-encoded values in a linear (UNORM) texture.
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> params: Params;
// 2D interface layer (ui2d.wgsl): sRGB-encoded (gamma) values, premultiplied, top-left
// aligned.
@group(0) @binding(3) var ui_layer: texture_2d<f32>;
// 2D overlay (sRGB RGBA8, straight alpha, top-left aligned).
@group(0) @binding(4) var overlay: texture_2d<f32>;
// Motion vectors (velocity.wgsl; rg: this frame's uv minus the previous frame's).
@group(0) @binding(5) var motion_tex: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn tap(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(src, samp, uv, 0.0).rgb;
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

// FXAA: the edge direction from the luma of the four diagonal neighbours, then two or four
// taps along it; the wider blend is kept only while its luma stays within the
// neighbourhood's range (else it crossed another edge).
const FXAA_REDUCE_MIN: f32 = 1.0 / 128.0;
const FXAA_REDUCE_MUL: f32 = 1.0 / 8.0;
const FXAA_SPAN_MAX: f32 = 8.0;

fn fxaa(uv: vec2<f32>, texel: vec2<f32>) -> vec3<f32> {
    let nw = luma(tap(uv + vec2<f32>(-1.0, -1.0) * texel));
    let ne = luma(tap(uv + vec2<f32>(1.0, -1.0) * texel));
    let sw = luma(tap(uv + vec2<f32>(-1.0, 1.0) * texel));
    let se = luma(tap(uv + vec2<f32>(1.0, 1.0) * texel));
    let centre = tap(uv);
    let m = luma(centre);
    let lo = min(m, min(min(nw, ne), min(sw, se)));
    let hi = max(m, max(max(nw, ne), max(sw, se)));
    if hi - lo < max(0.0312, hi * 0.125) {
        return centre;
    }
    var dir = vec2<f32>(-((nw + ne) - (sw + se)), (nw + sw) - (ne + se));
    let reduce = max((nw + ne + sw + se) * 0.25 * FXAA_REDUCE_MUL, FXAA_REDUCE_MIN);
    let scale = 1.0 / (min(abs(dir.x), abs(dir.y)) + reduce);
    dir = clamp(dir * scale, vec2<f32>(-FXAA_SPAN_MAX), vec2<f32>(FXAA_SPAN_MAX)) * texel;
    let a = 0.5 * (tap(uv + dir * (1.0 / 3.0 - 0.5)) + tap(uv + dir * (2.0 / 3.0 - 0.5)));
    let b = a * 0.5 + 0.25 * (tap(uv - dir * 0.5) + tap(uv + dir * 0.5));
    let lb = luma(b);
    return select(b, a, lb < lo || lb > hi);
}

// Contrast-adaptive sharpening after AMD FidelityFX FSR 1 RCAS (MIT; credits in
// documentation/rendering/ui-scaling.md): a negative lobe on the four cross neighbours
// `step` apart, as strong as it can be without pushing the centre `e` out of the
// neighbourhood's range (no halos, no clipping), times `strength`.
const RCAS_LIMIT: f32 = 0.25 - 1.0 / 16.0;

fn sharpen(uv: vec2<f32>, e: vec3<f32>, step: vec2<f32>, strength: f32) -> vec3<f32> {
    let b = tap(uv - vec2<f32>(0.0, step.y));
    let d = tap(uv - vec2<f32>(step.x, 0.0));
    let f = tap(uv + vec2<f32>(step.x, 0.0));
    let h = tap(uv + vec2<f32>(0.0, step.y));
    let mn = min(min(b, d), min(f, h));
    let mx = max(max(b, d), max(f, h));
    let hit_min = min(mn, e) / max(4.0 * mx, vec3<f32>(1e-5));
    let hit_max = (1.0 - max(mx, e)) / min(4.0 * mn - 4.0, vec3<f32>(-1e-5));
    let l = max(-hit_min, hit_max);
    let lobe = clamp(max(l.r, max(l.g, l.b)), -RCAS_LIMIT, 0.0) * strength;
    return (lobe * (b + d + f + h) + e) / (4.0 * lobe + 1.0);
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy / params.size.zw;
    let texel = 1.0 / params.size.xy;
    var e: vec3<f32>;
    if params.mode.x > 0.5 {
        e = fxaa(uv, texel);
    } else if params.mode.z > 0.5 {
        // A larger source: four taps a quarter output pixel apart (a box over the
        // footprint at 2x, bilinear in between).
        let d = 0.25 / params.size.zw;
        e = 0.25 * (tap(uv + vec2<f32>(-d.x, -d.y)) + tap(uv + vec2<f32>(d.x, -d.y))
            + tap(uv + vec2<f32>(-d.x, d.y)) + tap(uv + d));
    } else {
        e = tap(uv);
    }
    var blurred = false;
    if params.motion.x > 0.0 {
        // Motion blur: eight taps along the pixel's motion over the shutter, centred on it
        // (camera and objects alike; a moving object's streak stays within its outline).
        var m = textureSampleLevel(motion_tex, samp, uv, 0.0).rg * params.motion.x;
        let len = length(m);
        if len > params.motion.y {
            m *= params.motion.y / len;
        }
        if length(m * params.size.zw) > 0.5 {
            var sum = vec3<f32>(0.0);
            for (var k = 0; k < 8; k++) {
                sum += tap(uv - m * ((f32(k) + 0.5) / 8.0 - 0.5));
            }
            e = sum / 8.0;
            blurred = true;
        }
    }
    if params.mode.w > 0.0 && !blurred {
        // Neighbours a source texel or an output pixel apart, whichever is wider.
        e = sharpen(uv, e, max(texel, 1.0 / params.size.zw), params.mode.w);
    }
    e = pow(clamp(e, vec3<f32>(0.0), vec3<f32>(params.hdr.z)), vec3<f32>(params.mode.y));
    // The interface blends over the encoded image (gamma space, as the original's 2D).
    if pos.x < params.layers.z && pos.y < params.layers.w {
        let u = textureLoad(ui_layer, vec2<i32>(pos.xy), 0);
        e = e * (1.0 - u.a) + u.rgb;
    }
    var c = srgb_to_linear(e);
    if pos.x < params.layers.x && pos.y < params.layers.y {
        let o = textureLoad(overlay, vec2<i32>(pos.xy), 0);
        c = mix(c, o.rgb, o.a);
    }
    if ENCODE_SRGB {
        c = linear_to_srgb(c);
    }
    return vec4<f32>(c * params.hdr.y, 1.0);
}
