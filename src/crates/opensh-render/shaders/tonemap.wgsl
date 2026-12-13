// Tonemap pass: HDR (resolved, linear) → display (documentation/rendering/README.md).
//
// Bloom mixed in (energy-conserving), exposure (manual, times the auto-exposure), then the ACES filmic fit by Stephen Hill (RRT+ODT approximation with the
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
    // x: blur radius of the scene in pixels (0 = none).
    post: vec4<f32>,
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
// 2D interface layer (ui2d.wgsl): linear, premultiplied, top-left aligned; not tonemapped.
@group(0) @binding(6) var ui_layer: texture_2d<f32>;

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
    let a = v * (v + 0.0245786) - 0.000090537;
    let b = v * (0.983729 * v + 0.4329510) + 0.238081;
    return a / b;
}

fn aces_fitted(c: vec3<f32>) -> vec3<f32> {
    return clamp(ACES_OUT * rrt_odt_fit(ACES_IN * c), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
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
    if params.bloom.y > 0.0 {
        let uv = pos.xy / vec2<f32>(textureDimensions(hdr));
        let blur = textureSampleLevel(bloom_tex, bloom_samp, uv, 0.0).rgb;
        hdr_color = hdr_color * params.bloom.x + blur * params.bloom.y;
    }
    var exposure = params.values.x;
    if params.values.w > 0.5 {
        exposure *= exp2(exposure_state.x);
    }
    var c = aces_fitted(max(hdr_color, vec3<f32>(0.0)) * exposure);
    if pos.x < params.bloom.z && pos.y < params.bloom.w {
        let u = textureLoad(ui_layer, vec2<i32>(pos.xy), 0);
        c = c * (1.0 - u.a) + u.rgb;
    }
    if pos.x < params.values.y && pos.y < params.values.z {
        let o = textureLoad(overlay, vec2<i32>(pos.xy), 0);
        c = mix(c, o.rgb, o.a);
    }
    if ENCODE_SRGB {
        c = linear_to_srgb(c);
    }
    return vec4<f32>(c, 1.0);
}
