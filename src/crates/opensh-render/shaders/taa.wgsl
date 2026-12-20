// Temporal anti-aliasing and upscaling (documentation/rendering/temporal.md): this frame's
// jittered, tonemapped 3D image (display-encoded, at the render size) and the history (the
// previous output, at the output size) → the new output, which is the next frame's history.
//
// After B. Karis, "High Quality Temporal Supersampling" (SIGGRAPH 2014): per output pixel
// - the current frame reconstructed at the pixel's centre from the 3×3 render pixels around
//   it, each weighted by a narrow Gaussian (see KERNEL) over its jittered
//   sample's distance in output pixels (so the same pass upscales, as in AMD FidelityFX
//   Super Resolution 2's published algorithm: the samples land in the output's grid by
//   their jitter);
// - the motion of the nearest surface in that 3×3 (dilated motion vectors: edges of moving
//   objects keep their motion);
// - the history at the reprojected position through a five-tap Catmull-Rom filter (the
//   bilinear reduction from J. Jimenez, "Filmic SMAA", SIGGRAPH 2016);
// - the history clipped to the current neighbourhood's colour box in YCoCg, its size from the
//   mean and standard deviation (variance clipping, M. Salvi, GDC 2016), so stale colours
//   (disocclusion, moving water, particles) do not ghost;
// - blended by the current reconstruction's weight: a new frame counts more where its
//   samples lie close to the pixel's centre (that is the upscaling's accumulation), all of it
//   on a cut, off screen or before any history;
// - on the moving sea a tighter box and more of the new frame (see `waves`);
// - and more where the temporal mask says the history is stale although the motion is right
//   (velocity.wgsl): where the sun's visibility at the still surface seen there changed
//   since the previous frame (the shadow of a moving object over still ground: history
//   rejection on a shadow change), and where particles cover the pixel (a reactive mask as
//   in AMD FidelityFX Super Resolution 2: their coverage, or a small share where a particle
//   with its own motion owns the pixel and its motion vector is written, effects.wgsl).

override SECOND_ENCODED: bool = true;

// The reconstruction kernel exp(−k d²) over a sample's distance d in output pixels: a
// Gaussian of σ ≈ 0.35 px, about the pixel's own footprint (the 3.3 px wide Blackman-Harris
// fit, k = 2.29, blurred texture detail visibly against a supersampled picture).
const KERNEL: f32 = 4.0;
// A change of the sun's visibility (0 … 1) from this much on starts to reject the history,
// fully from SHADOW_FULL (below: rounding in the filtered lookup, 8-bit steps).
const SHADOW_START: f32 = 0.15;
const SHADOW_FULL: f32 = 0.4;
// A fully covered pixel's blend weight from the reactive mask.
const REACTIVE: f32 = 0.9;
// The sea's waves: the clipping box's size (times the usual) and the least blend weight.
const SEA_CLIP: f32 = 0.5;
const SEA_BLEND: f32 = 0.35;
// Motion in output pixels. Limit the history of moving highlights when
// their old luma falls outside the current neighbourhood's core.
const GLINT_MOTION: vec2<f32> = vec2<f32>(0.15, 1.25);
const GLINT_REPAIR: f32 = 0.35;
const GLINT_FILTER: f32 = 0.55;
// With a steady camera, give centred samples a little more weight to
// converge on fine edges without holding onto the first jitter phase.
const STILL_WEIGHT: f32 = 1.15;

struct Params {
    // xy: render size in pixels; zw: output size in pixels.
    size: vec4<f32>,
    // xy: this frame's jitter in render pixels (x right, y down); z: blend weight of a frame
    // whose samples sit at the pixel's centre; w: 1 = no history (cut, first frame).
    jitter: vec4<f32>,
    // x: the clipping box's size in standard deviations; y: the largest colour value (1, or
    // the HDR peak in encoded units).
    clip: vec4<f32>,
};
@group(0) @binding(0) var current_tex: texture_2d<f32>;
@group(0) @binding(1) var motion_tex: texture_2d<f32>;
@group(0) @binding(2) var history_tex: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;
@group(0) @binding(4) var<uniform> params: Params;
// The temporal mask (render size; r: the shadow change, g: particle coverage).
@group(0) @binding(5) var mask_tex: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn to_ycocg(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        0.25 * c.r + 0.5 * c.g + 0.25 * c.b,
        0.5 * c.r - 0.5 * c.b,
        -0.25 * c.r + 0.5 * c.g - 0.25 * c.b,
    );
}

fn from_ycocg(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
}

// Moves `h` towards the box's centre until it lies in the box (clipping, not clamping: the
// hue stays on the line to the mean).
fn clip_to_box(h: vec3<f32>, lo: vec3<f32>, hi: vec3<f32>) -> vec3<f32> {
    let centre = 0.5 * (hi + lo);
    let extent = max(0.5 * (hi - lo), vec3<f32>(1e-5));
    let d = h - centre;
    let units = abs(d / extent);
    let m = max(units.x, max(units.y, units.z));
    if m > 1.0 {
        return centre + d / m;
    }
    return h;
}

fn tap(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(history_tex, samp, uv, 0.0).rgb;
}

// Catmull-Rom through five bilinear taps (the four corner taps of the 4×4 dropped).
fn history_catmull_rom(uv: vec2<f32>) -> vec3<f32> {
    let size = params.size.zw;
    let p = uv * size;
    let t1 = floor(p - 0.5) + 0.5;
    let f = p - t1;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let t0 = (t1 - 1.0) / size;
    let t3 = (t1 + 2.0) / size;
    let t12 = (t1 + w2 / w12) / size;
    var c = tap(vec2<f32>(t12.x, t0.y)) * (w12.x * w0.y);
    c += tap(vec2<f32>(t0.x, t12.y)) * (w0.x * w12.y);
    c += tap(t12) * (w12.x * w12.y);
    c += tap(vec2<f32>(t3.x, t12.y)) * (w3.x * w12.y);
    c += tap(vec2<f32>(t12.x, t3.y)) * (w12.x * w3.y);
    let w = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return max(c / w, vec3<f32>(0.0));
}

struct Out {
    @location(0) history: vec4<f32>,
};

struct OutTwo {
    @location(0) history: vec4<f32>,
    @location(1) picture: vec4<f32>,
};

fn resolve(pos: vec2<f32>) -> vec3<f32> {
    let render = params.size.xy;
    let output = params.size.zw;
    let uv = pos / output;
    // The output pixel's centre in render pixels, and the render pixel whose jittered
    // sample (at its centre minus the jitter) lies nearest.
    let q = uv * render;
    let j = params.jitter.xy;
    let centre = vec2<i32>(floor(q + j));
    let last = vec2<i32>(render) - vec2<i32>(1);
    let to_output = output / render;
    var sum = vec3<f32>(0.0);
    var weight = 0.0;
    var m1 = vec3<f32>(0.0);
    var m2 = vec3<f32>(0.0);
    var nearest = -1.0;
    var motion = vec2<f32>(0.0);
    var reactive = 0.0;
    var shadow_change = 0.0;
    var own = 0.0;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let p = clamp(centre + vec2<i32>(dx, dy), vec2<i32>(0), last);
            let c = textureLoad(current_tex, p, 0).rgb;
            let s = vec2<f32>(p) + 0.5 - j;
            let d = (s - q) * to_output;
            let w = exp(-KERNEL * dot(d, d));
            sum += c * w;
            weight += w;
            let y = to_ycocg(c);
            m1 += y;
            m2 += y * y;
            let mask = textureLoad(mask_tex, p, 0).rg;
            shadow_change = max(shadow_change, mask.r);
            reactive = max(reactive, mask.g);
            let mv = textureLoad(motion_tex, p, 0);
            // Reverse-Z: the nearest surface has the largest depth.
            if mv.b > nearest {
                nearest = mv.b;
                motion = mv.rg;
                own = mv.a;
            }
        }
    }
    let current = sum / max(weight, 1e-6);
    let prev_uv = uv - motion;
    let off_screen = any(prev_uv < vec2<f32>(0.0)) || any(prev_uv > vec2<f32>(1.0));
    if params.jitter.w > 0.5 || off_screen {
        return current;
    }
    let mean = m1 / 9.0;
    let sigma = sqrt(max(m2 / 9.0 - mean * mean, vec3<f32>(0.0)));
    // The sea's waves (own motion 0.5): their shading changes faster than the water moves
    // (the crests and glints run at the waves' phase speeds, the water particles that the
    // motion follows hardly move), so a tighter box and a larger share of the new frame.
    let waves = abs(own - 0.5) < 0.25;
    var g = params.clip.x;
    if waves {
        g *= SEA_CLIP;
    }
    let lo = mean - g * sigma;
    let hi = mean + g * sigma;
    let history = history_catmull_rom(prev_uv);
    let clipped = from_ycocg(clip_to_box(to_ycocg(history), lo, hi));
    // The reconstruction's weight in units of a full-resolution frame's (about 1 for
    // samples a pixel apart), so upscaled frames count by how near their samples fell.
    var alpha = clamp(params.jitter.z * weight, 0.0, 1.0);
    // A stale history the motion cannot tell: a shadow that moved over still ground,
    // particles.
    var shadow = 0.0;
    if own < 0.25 {
        shadow = smoothstep(SHADOW_START, SHADOW_FULL, shadow_change);
    }
    let pixels = length(motion * output);
    if own < 0.25 {
        alpha *= mix(STILL_WEIGHT, 1.0, smoothstep(0.0, GLINT_MOTION.x, pixels));
    }
    if waves {
        alpha = max(alpha, SEA_BLEND);
    }
    // Paused water has only the camera's motion. A highlight moving
    // across another fixed surface can leave the same stale reflection.
    var repair = 0.0;
    var filter_share = 0.0;
    if waves || (own < 0.25 && nearest > 0.0 && pixels > GLINT_MOTION.x) {
        let moving = smoothstep(GLINT_MOTION.x, GLINT_MOTION.y, pixels);
        let mismatch = abs(to_ycocg(history).x - to_ycocg(current).x);
        let stale = smoothstep(0.015, 0.09, mismatch - 0.35 * sigma.x);
        let highlight = smoothstep(0.12, 0.5, mean.x + sigma.x);
        repair = GLINT_REPAIR * moving * highlight * (0.25 + 0.75 * stale);
        // Suppress a single bright sample before it enters the history.
        // Preserve the silhouette of hard edges and reactive particles.
        let soft = 1.0 - smoothstep(0.08, 0.20, sigma.x);
        filter_share = GLINT_FILTER * moving * highlight * soft * (1.0 - reactive);
    }
    alpha = max(alpha, max(shadow, REACTIVE * reactive));
    // A single jittered highlight is a noisy substitute for rejected
    // history. Use the existing neighbourhood estimate for that share.
    let neighborhood = from_ycocg(mean);
    let clean = mix(clipped, neighborhood, repair);
    let sample = mix(current, neighborhood, filter_share);
    return clamp(mix(clean, sample, alpha), vec3<f32>(0.0), vec3<f32>(params.clip.y));
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> Out {
    return Out(vec4<f32>(resolve(pos.xy), 1.0));
}

@fragment
fn fs_two(@builtin(position) pos: vec4<f32>) -> OutTwo {
    let c = resolve(pos.xy);
    var picture = c;
    if !SECOND_ENCODED {
        // An sRGB picture: the hardware encodes, so hand it linear values.
        picture = srgb_to_linear(c);
    }
    return OutTwo(vec4<f32>(c, 1.0), vec4<f32>(picture, 1.0));
}
