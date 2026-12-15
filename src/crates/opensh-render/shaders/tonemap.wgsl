// Tonemap pass: HDR (resolved, linear) → display (documentation/rendering/README.md).
//
// Bloom mixed in (energy-conserving), exposure (manual, times the auto-exposure), then a
// neutral curve for interiors (params.post.y) or else the ACES filmic fit by Stephen Hill (RRT+ODT approximation with the
// sRGB ↔ ACEScg input/output matrices), output linear for an *_srgb target, or encoded to
// sRGB here when the target format is not an sRGB format.

override ENCODE_SRGB: bool = false;

struct Params {
    // x: exposure; y, z: overlay width and height in pixels (0 = no overlay); w: 1 = auto
    // exposure (multiply by 2^exposure_state.x).
    values: vec4<f32>,
    // x: weight of the scene colour, y: weight of the bloom chain (0 = no bloom); z, w: 2D
    // interface layer width and height in pixels (0 = no layer).
    bloom: vec4<f32>,
    // x: blur radius of the scene in pixels (0 = none); y: 1 = the neutral curve (interiors);
    // z: overexposure in stops (a flash filling an optic whites it out).
    post: vec4<f32>,
    // HDR output: x: 1 = the extended curve, y: its peak in paper-white units, z: the
    // factor on the written values (paper white / 80 nits for scRGB written here, else 1).
    hdr: vec4<f32>,
    // Water drops on the lens (src/storm.rs `lens_params`): x: wetness 0 … 1 (0 = none),
    // y: clock (s), z: the shift through a drop (share of the picture's height), w: run-off
    // speed (picture heights per second).
    lens: vec4<f32>,
    // x: the blur through a drop (a mip level, the data's MaxBlurMipMap), y: the drop
    // texture's repeats over the picture's height.
    lens2: vec4<f32>,
};
@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var<uniform> params: Params;
// 2D overlay (sRGB RGBA8, straight alpha, top-left aligned): help text, search box.
@group(0) @binding(2) var overlay: texture_2d<f32>;
// Bloom chain level 0 (half resolution; the sum of all levels after upsampling).
@group(0) @binding(3) var bloom_tex: texture_2d<f32>;
@group(0) @binding(4) var bloom_samp: sampler;
// Auto-exposure state (exposure.wgsl): x = exposure in EV; read only when params.values.w = 1.
@group(0) @binding(5) var<uniform> exposure_state: vec4<f32>;
// 2D interface layer (ui2d.wgsl): sRGB-encoded (gamma) values, premultiplied, top-left
// aligned; not tonemapped. It blends over the frame in gamma space, as the original's 2D
// interface did (documentation/rendering/ui-backend.md, "Blending").
@group(0) @binding(6) var ui_layer: texture_2d<f32>;
// The data's droplet normal map (R, G: the shift through a drop, 0.5 = none; A: where
// there is water) and its repeat sampler.
@group(0) @binding(7) var drop_tex: texture_2d<f32>;
@group(0) @binding(8) var drop_samp: sampler;

// A drop's life on the lens (s) and the share of it before it runs off. *Our choice*.
const DROP_LIFE: f32 = 6.0;
const DROP_RUN_AT: f32 = 0.55;
// The share of the cells wet on a fully wet lens. *Our choice*.
const LENS_COVER: f32 = 0.45;

fn lens_hash(p: vec3<u32>) -> vec4<f32> {
    var v = p * vec3<u32>(1664525u, 1013904223u, 2654435761u) + vec3<u32>(1013904223u, 1664525u, 374761393u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    let w = v.x ^ v.y ^ (v.z >> 7u);
    return vec4<f32>(vec4<u32>(v, w) & vec4<u32>(0xffffffu)) / 16777216.0;
}

// The drops on the lens at screen point `uv` (0 … 1, y down; `aspect` width / height):
// xy the summed shift (−1 … 1 units of the data's map), z the coverage. The data's map is
// a tile of packed drops; the picture is cut into cells half a tile wide, and a cell shows
// the map (at its own offset) through a soft window in its middle, about one drop, while
// it is wet: it wets, holds, runs down and dries. The share of wet cells is the lens's
// wetness × LENS_COVER; a second layer of smaller drops fills between.
fn lens_drops(uv: vec2<f32>, aspect: f32) -> vec3<f32> {
    let wet = params.lens.x * LENS_COVER;
    let t = params.lens.y;
    var shift = vec2<f32>(0.0);
    var cover = 0.0;
    for (var layer = 0u; layer < 2u; layer++) {
        let tiles = params.lens2.y * select(1.0, 1.6, layer == 1u);
        let q = vec2<f32>(uv.x * aspect, uv.y) * (2.0 * tiles) + vec2<f32>(0.37, 0.61) * f32(layer);
        let cell = floor(q);
        let local = q - cell;
        let ci = vec2<u32>(vec2<i32>(cell) + vec2<i32>(65536));
        let h = lens_hash(vec3<u32>(ci, 11u + layer));
        let life = DROP_LIFE * (0.7 + 0.6 * h.y);
        let phase = t / life + h.x;
        let k = floor(phase);
        let age = phase - k;
        let hk = lens_hash(vec3<u32>(ci.x ^ (u32(k) * 7919u), ci.y, 23u + layer));
        if hk.x >= wet {
            continue;
        }
        // Runs down once it has held a while (picture heights → cells).
        let run = max(age - DROP_RUN_AT, 0.0) * life * params.lens.w * 2.0 * tiles;
        let at = local - vec2<f32>(0.0, run);
        let window = 1.0 - smoothstep(0.18, 0.34, length(at - vec2<f32>(0.5)));
        if window <= 0.0 {
            continue;
        }
        let n = textureSampleLevel(drop_tex, drop_samp, at * 0.5 + hk.yz, 0.0);
        let off = n.rg * 2.0 - 1.0;
        let fade = smoothstep(0.0, 0.08, age) * (1.0 - smoothstep(0.85, 1.0, age));
        let c = n.a * smoothstep(0.03, 0.15, length(off)) * window * fade;
        shift += off * c;
        cover = max(cover, c);
    }
    return vec3<f32>(shift, cover);
}

// The scene seen through the drops at `pos`: shifted and blurred inside them.
fn through_drops(pos: vec2<f32>, color: vec3<f32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(hdr));
    let d = lens_drops(pos / size, size.x / size.y);
    if d.z <= 0.0 {
        return color;
    }
    let maxp = vec2<i32>(size) - vec2<i32>(1);
    let center = pos + d.xy * params.lens.z * size.y;
    // The blur of the data's mip level: its texel size at the picture's height (a 1080-line
    // picture's), sampled as a ring of six around the shifted point.
    let r = 0.5 * exp2(params.lens2.x) * size.y / 1080.0;
    var sum = textureLoad(hdr, clamp(vec2<i32>(center), vec2<i32>(0), maxp), 0).rgb;
    for (var k = 0; k < 6; k++) {
        let a = f32(k) * 1.0471976;
        let o = vec2<f32>(cos(a), sin(a)) * r;
        sum += textureLoad(hdr, clamp(vec2<i32>(center + o), vec2<i32>(0), maxp), 0).rgb;
    }
    return mix(color, sum / 7.0, clamp(d.z, 0.0, 1.0));
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // Full-screen triangle.
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

// Column-major forms of the fit's matrices.
const ACES_IN = mat3x3<f32>(
    vec3<f32>(0.59719, 0.07600, 0.02840),
    vec3<f32>(0.35458, 0.90834, 0.13383),
    vec3<f32>(0.04823, 0.01566, 0.83777),
);
const ACES_OUT = mat3x3<f32>(
    vec3<f32>(1.60475, -0.10208, -0.00327),
    vec3<f32>(-0.53108, 1.10813, -0.07276),
    vec3<f32>(-0.07367, -0.00605, 1.07602),
);

fn rrt_odt_fit(v: vec3<f32>) -> vec3<f32> {
    // The fit's constant term (−0.000090537) is left out: it cut every input below about
    // 0.0035 to black, so night hulls and the twilight sky vanished; without it the curve
    // starts at 0 with the same shape (within 2 % above 0.05).
    let a = v * (v + 0.0245786);
    let b = v * (0.983729 * v + 0.4329510) + 0.238081;
    return a / b;
}

fn aces_fitted(c: vec3<f32>) -> vec3<f32> {
    return clamp(ACES_OUT * rrt_odt_fit(ACES_IN * c), vec3<f32>(0.0), vec3<f32>(1.0));
}

// HDR output: the same fit up to an input of 0.8 (about half of the standard range's white:
// the shadows and middle tones look as in the standard range), then an exponential
// shoulder with the fit's slope there that rolls off to `peak` (paper-white units) instead
// of to white.
const HDR_KNEE: f32 = 0.8;

fn aces_hdr(c: vec3<f32>, peak: f32) -> vec3<f32> {
    let v = ACES_IN * c;
    let f0 = rrt_odt_fit(vec3<f32>(HDR_KNEE)).x;
    let slope = (rrt_odt_fit(vec3<f32>(HDR_KNEE + 1e-3)).x - f0) * 1e3;
    let room = max(peak - f0, 1e-3);
    let shoulder = f0 + room * (1.0 - exp(-slope * max(v - HDR_KNEE, vec3<f32>(0.0)) / room));
    let f = select(rrt_odt_fit(v), shoulder, v > vec3<f32>(HDR_KNEE));
    return clamp(ACES_OUT * f, vec3<f32>(0.0), vec3<f32>(peak));
}

// The neutral curve (interiors): linear up to a shoulder on the brightest channel, which
// rolls off to 1 and fades towards white above it; hue and saturation stay as lit (no toe:
// dark colours are not crushed or saturated, unlike the filmic fit).
fn neutral(c: vec3<f32>) -> vec3<f32> {
    let start = 0.7;
    let peak = max(c.r, max(c.g, c.b));
    if peak <= start {
        return c;
    }
    let d = 1.0 - start;
    let new_peak = 1.0 - d * d / (peak + d - start);
    let scaled = c * (new_peak / peak);
    let g = 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0);
    return mix(scaled, vec3<f32>(new_peak), g);
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    var hdr_color = textureLoad(hdr, vec2<i32>(pos.xy), 0).rgb;
    if params.post.x > 0.5 {
        // A cheap blur: the pixel and a ring of eight and a ring of eight at half the radius.
        let size = vec2<i32>(textureDimensions(hdr)) - vec2<i32>(1);
        let r = params.post.x;
        var sum = hdr_color;
        for (var k = 0; k < 16; k++) {
            let a = f32(k) * 0.3926991 + select(0.0, 0.19634955, k >= 8);
            let ring = select(r, r * 0.5, k >= 8);
            let o = vec2<i32>(round(vec2<f32>(cos(a), sin(a)) * ring));
            sum += textureLoad(hdr, clamp(vec2<i32>(pos.xy) + o, vec2<i32>(0), size), 0).rgb;
        }
        hdr_color = sum / 17.0;
    }
    if params.lens.x > 0.0 {
        hdr_color = through_drops(pos.xy, hdr_color);
    }
    if params.bloom.y > 0.0 {
        let uv = pos.xy / vec2<f32>(textureDimensions(hdr));
        let blur = textureSampleLevel(bloom_tex, bloom_samp, uv, 0.0).rgb;
        hdr_color = hdr_color * params.bloom.x + blur * params.bloom.y;
    }
    var exposure = params.values.x;
    if params.values.w > 0.5 {
        exposure *= exp2(exposure_state.x);
    }
    exposure *= exp2(params.post.z);
    let exposed = max(hdr_color, vec3<f32>(0.0)) * exposure;
    var c: vec3<f32>;
    if params.post.y > 0.5 {
        c = clamp(neutral(exposed), vec3<f32>(0.0), vec3<f32>(1.0));
    } else if params.hdr.x > 0.5 {
        c = aces_hdr(exposed, params.hdr.y);
    } else {
        c = aces_fitted(exposed);
    }
    if pos.x < params.bloom.z && pos.y < params.bloom.w {
        let u = textureLoad(ui_layer, vec2<i32>(pos.xy), 0);
        // Where the interface covers anything: blended in gamma space, back to linear.
        if u.a > 0.0 || any(u.rgb > vec3<f32>(0.0)) {
            c = srgb_to_linear(linear_to_srgb(c) * (1.0 - u.a) + u.rgb);
        }
    }
    if pos.x < params.values.y && pos.y < params.values.z {
        let o = textureLoad(overlay, vec2<i32>(pos.xy), 0);
        c = mix(c, o.rgb, o.a);
    }
    if ENCODE_SRGB {
        c = linear_to_srgb(c);
    }
    return vec4<f32>(c * params.hdr.z, 1.0);
}
