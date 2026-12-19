// Sun shafts under water (documentation/rendering/under-water/shafts-and-checks.md, "Sun shafts"): the
// daylight that the moving surface focuses into bright columns and leaves dim between them,
// seen along the view ray. The renderer prepends common.wgsl, frame.wgsl and weather.wgsl;
// DEPTH_TEXTURE_TYPE is replaced by the depth binding's type (multisampled or not).
//
// A ray march along each under-water pixel's view ray (src/pass/sun_shafts.rs): every sample
// is traced up the refracted sun direction to the surface, where a world-anchored, drifting
// light pattern says how much more or less than the mean the surface lets through there.
// Only that difference is added, so the water's mean glow (frame.wgsl `water_inscatter`)
// stays as fitted: the shafts redistribute the light, they do not add to it.

struct Shafts {
    // Clip -> local (the frame's projection, jittered under temporal anti-aliasing).
    inv_view_proj: mat4x4<f32>,
    // x, y: output size (pixels); z: steps; w: the pattern's mean product (mean²).
    params: vec4<f32>,
    // xy: the render origin's world (x, z) modulo the pattern's period; z: the clock (s,
    // wrapped); w: the dither's index (the clock's 60 Hz tick, 0..64).
    anchor: vec4<f32>,
};

@group(1) @binding(0) var<uniform> sh: Shafts;
@group(1) @binding(1) var scene_depth: DEPTH_TEXTURE_TYPE;
@group(1) @binding(2) var pattern: texture_2d<f32>;
@group(1) @binding(3) var pattern_samp: sampler;

// The two pattern layers' tiles (m): whole fractions of the anchor's period (gpu.rs
// `RIPPLE_PERIOD_M` 1017.5 m = 37 × 27.5 = 55 × 18.5), so the pattern runs on seamlessly
// when the render origin moves.
const SHAFT_TILE_A: f32 = 27.5;
const SHAFT_TILE_B: f32 = 18.5;
// How the layers drift (tiles per second): the surface's light network moving with the
// waves.
const SHAFT_DRIFT_A: vec2<f32> = vec2<f32>(0.011, 0.004);
const SHAFT_DRIFT_B: vec2<f32> = vec2<f32>(-0.006, 0.013);
// Share of the sun's in-scattered light the pattern moves about at the surface, and the
// depth over which the columns blur into the even glow (e-folding, m). Ours.
const SHAFT_CONTRAST: f32 = 0.72;
const SHAFT_BLUR_DEPTH: f32 = 18.0;
// How far along the view ray the shafts are marched (m); faded out over the last third.
const SHAFT_RANGE: f32 = 60.0;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn shaft_local(px: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(px.x / sh.params.x * 2.0 - 1.0, 1.0 - px.y / sh.params.y * 2.0);
    let p = sh.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
    return p.xyz / p.w;
}

// The surface's light at local surface point `q` relative to its mean, −1 (no light) up.
fn shaft_signal(q: vec2<f32>) -> f32 {
    let w = q + sh.anchor.xy;
    let t = sh.anchor.z;
    let a = textureSampleLevel(pattern, pattern_samp, w / SHAFT_TILE_A + SHAFT_DRIFT_A * t, 0.0).r;
    let b = textureSampleLevel(pattern, pattern_samp, w / SHAFT_TILE_B + SHAFT_DRIFT_B * t, 0.0).r;
    return a * b / sh.params.w - 1.0;
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let cam = frame.camera_pos.xyz;
    let near = shaft_local(pos.xy, 1.0);
    let dir = normalize(near - cam);
    if !eye_underwater(dir) {
        return vec4<f32>(0.0);
    }
    // The sun's light just under the surface, as the water's glow counts it (frame.wgsl
    // `water_inscatter`): none at night, little under a cloud deck.
    let sun_up = max(frame.sun_dir.y, 0.0);
    let e_sun = luminance(frame.sun_color.rgb) * sun_up * water_sun_transmission() * frame.weather.cloud_map2.z;
    if e_sun <= 1e-5 {
        return vec4<f32>(0.0);
    }
    // How far the ray runs in the water: to what it hits, the surface or the range.
    var dist = SHAFT_RANGE;
    let d = textureLoad(scene_depth, vec2<i32>(pos.xy), 0);
    if d > 0.0 {
        dist = min(dist, distance(shaft_local(pos.xy, d), cam));
    }
    let level = frame.water.z;
    if dir.y > 1e-4 {
        dist = min(dist, max(level - cam.y, 0.0) / dir.y);
    }
    if dist <= 0.0 {
        return vec4<f32>(0.0);
    }
    // The sun's phase as the water's glow has it: strongly forward.
    let s = water_sun_dir();
    let towards = max(dot(dir, -s), 0.0);
    let t2 = towards * towards;
    let phase = 0.6 + 6.0 * pow(towards, 12.0) + 1.2 * t2 + 3.0 * t2 * t2;
    let kd = luminance(water_kd());
    let c = luminance(water_extinction());
    // Interleaved gradient noise (Jimenez 2014) per pixel and frame: the samples' offset.
    let jitter = fract(
        52.9829189 * fract(dot(pos.xy, vec2<f32>(0.06711056, 0.00583715)))
            + 0.61803398875 * sh.anchor.w,
    );
    let steps = max(sh.params.z, 1.0);
    let ds = dist / steps;
    // (Run up the refracted sun direction from depth h to the surface: h / −s.y.)
    let up = s.xz / min(s.y, -0.05);
    // Concentrate the same samples at the brighter end of the ray. The
    // change of variables stays monotonic even for very turbid water.
    let blur = 1.0 / SHAFT_BLUR_DEPTH;
    // Light scattered more than WATER_RISE_DEPTH above the eye arrives as the light of
    // that height (frame.wgsl `water_inscatter`): the columns far overhead are sharper,
    // not brighter without end.
    let ceiling = max(level - cam.y, 0.0) - WATER_RISE_DEPTH;
    let rise = select(kd + blur, blur, dir.y > 0.0 && ceiling > 0.0);
    let bias = clamp((rise * dir.y - c) * dist / 6.0, -0.8, 0.8);
    var sum = 0.0;
    for (var i = 0.0; i < steps; i += 1.0) {
        let u = (i + jitter) / steps;
        let along = dist * (u - bias * u * (1.0 - u));
        let spacing = 1.0 + bias * (2.0 * u - 1.0);
        let p = cam + dir * along;
        let h = level - p.y;
        if h <= 0.0 {
            continue;
        }
        let q = p.xz + up * h;
        let fade = 1.0 - smoothstep(SHAFT_RANGE * 0.66, SHAFT_RANGE, along);
        let weight = exp(-kd * max(h, ceiling) - blur * h - c * along) * fade * spacing;
        sum += shaft_signal(q) * weight;
    }
    // Single scattering of the sun's share, as `water_inscatter` (its hue the albedo's).
    let source = water_scattering() / (4.0 * PI) * e_sun * phase;
    // (Never darker than the glow it moves light within: at most the sun's own share.)
    let shafts = source * SHAFT_CONTRAST * sum * ds;
    // (Pre-exposed like everything an eye under water sees, frame.wgsl `water_eye_gain`.)
    return vec4<f32>(shafts * water_eye_gain(), 0.0);
}
