// The volumetric clouds' Beer shadow map, finished (documentation/rendering/clouds.md,
// "Shadows and light shafts"): from the layer's transmittance along the light's rays
// (clouds_march.wgsl `fs_shadow`) to what the scene reads (weather.wgsl
// `wx_volume_shadow_at`); and the panorama's mip levels (`fs_down`). Stand-alone: it writes
// the maps the frame group binds.

struct Params {
    // x: the deck's mean sun transmittance (the weather's light level), y: 1 = the data's
    // cloud layer (the shadow scaled so its mean is x, as the flat layer's shadow), z: the
    // share of the optical depth that shadows direct light (weather.wgsl WX_SHADOW_DEPTH).
    p: vec4<f32>,
};
@group(0) @binding(0) var<uniform> params: Params;
// The layer's transmittance per ray.
@group(0) @binding(1) var raw: texture_2d<f32>;
// fs_final: the map's mean opacity (1 x 1, from fs_mean).
@group(0) @binding(2) var mean_tex: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}

// The opacity to direct light of a ray with transmittance `t`.
fn opacity(t: f32) -> f32 {
    return 1.0 - pow(clamp(t, 0.0, 1.0), params.p.z);
}

// Samples per side of the mean.
const MEAN_GRID: i32 = 32;

// The mean opacity over the map (a grid of its texels).
@fragment
fn fs_mean() -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(raw));
    var sum = 0.0;
    for (var y = 0; y < MEAN_GRID; y++) {
        for (var x = 0; x < MEAN_GRID; x++) {
            let at = (vec2<i32>(x, y) * 2 + 1) * size / (2 * MEAN_GRID);
            sum += opacity(textureLoad(raw, at, 0).r);
        }
    }
    return vec4<f32>(sum / f32(MEAN_GRID * MEAN_GRID), 0.0, 0.0, 1.0);
}

// A level of the panorama's mip chain from the one above (`raw`): the mean of 2 x 2 texels.
@fragment
fn fs_down(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(pos.xy) * 2;
    let last = vec2<i32>(textureDimensions(raw)) - 1;
    return 0.25 * (textureLoad(raw, min(p, last), 0) + textureLoad(raw, min(p + vec2<i32>(1, 0), last), 0)
        + textureLoad(raw, min(p + vec2<i32>(0, 1), last), 0) + textureLoad(raw, min(p + vec2<i32>(1, 1), last), 0));
}

// r: the sun's share reaching a surface under the layer; g: the light against its mean
// (mean 1), for the fog's light shafts.
@fragment
fn fs_final(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let o = opacity(textureLoad(raw, vec2<i32>(pos.xy), 0).r);
    let mean_o = textureLoad(mean_tex, vec2<i32>(0), 0).r;
    let m = params.p.x;
    // The pattern is the volume's, the level the weather's: opacity over its mean takes
    // the weather's mean shadow away.
    let scaled = clamp(1.0 - (1.0 - m) * o / max(mean_o, 1e-3), 0.0, 1.0);
    let surface = select(1.0 - o, scaled, params.p.y > 0.5);
    // The shafts keep the lobe's mean. Where the volume shades less of the map than the
    // weather's mean asks (few, dense clouds), the scale above clips at black and its mean
    // rises above m; the light then follows the volume's own pattern against its mean.
    var light = scaled;
    if (1.0 - m) > mean_o {
        light = m * (1.0 - o) / max(1.0 - mean_o, 1e-3);
    }
    let shaft = min(light / max(m, 1e-3), 8.0);
    return vec4<f32>(surface, shaft, 0.0, 1.0);
}
