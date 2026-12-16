// The hull map on the GPU (documentation/rendering/hulls-in-water.md, "On the GPU"): the
// height, foam and aerated water round the hulls near the camera, written into the ocean's
// `Rgba16Float` hull map, then its mip chain (2×2 means). The CPU lays the map out
// (`hullwater::MapLayout`: the hulls, their frames relative to the map's centre and the
// texels they reach) and keeps the same field for its own queries (`hullwater::HullField`).
// CPU copy of the math: src/hullwater.rs (`hull_sample`, `HullField::texel`): keep both in
// step.

const MAP_SIZE: u32 = 256u;
const MAX_HULLS: u32 = 16u;
// `hullwater::SETTLE_TIME`, `MIN_FEATURE`.
const SETTLE_TIME: f32 = 40.0;
const MIN_FEATURE: f32 = 4.0;

struct Hull {
    // bow (relative to the map's centre, m), forward unit vector
    frame: vec4<f32>,
    // length, beam, speed, deck
    size: vec4<f32>,
    // rise rate, crossing age (seconds, large: long ago), tower, tower height
    motion: vec4<f32>,
    // x: bow wave height (m, `bow_wave_height`), y: waves washing at the waterline (0 … 1)
    extra: vec4<f32>,
    // texel box, inclusive: i0 (even), i1, j0 (even), j1
    texels: vec4<u32>,
};

struct Params {
    // x: texel (m), y: half the map's side (m), z: hulls
    map: vec4<f32>,
    hulls: array<Hull, MAX_HULLS>,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var dst: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var src: texture_2d<f32>;

// As the CPU's (`effects::particles::smoothstep`), not WGSL's (undefined for e0 ≥ e1).
fn step3(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp((x - e0) / (e1 - e0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn gauss(t: f32) -> f32 {
    return exp(-t * t);
}

fn half_breadth(l: f32, b: f32, x: f32) -> f32 {
    if x < 0.0 || x > l {
        return 0.0;
    }
    return 0.5 * b * sqrt(clamp(x / (0.15 * l), 0.0, 1.0)) * (1.0 - 0.35 * step3(0.85 * l, l, x));
}

fn outline_distance(l: f32, b: f32, x: f32, y: f32) -> f32 {
    if x < 0.0 {
        return length(vec2<f32>(x, y));
    }
    if x > l {
        let end = 0.5 * b * 0.65;
        return length(vec2<f32>(x - l, max(abs(y) - end, 0.0)));
    }
    return abs(y) - half_breadth(l, b, x);
}

// `hullwater::hull_sample` at hull-frame (x m behind the stem, y m to the side).
fn hull_sample(h: Hull, x: f32, y: f32) -> vec4<f32> {
    let l = h.size.x;
    let b = h.size.y;
    let speed = h.size.z;
    let deck = h.size.w;
    let rise_rate = h.motion.x;
    let crossing_age = h.motion.y;
    let ay = abs(y);
    var steady_out = x < -0.12 * l;
    if !steady_out {
        var bow_reach = 0.0;
        if x < 0.6 * l {
            bow_reach = 4.0 * (0.6 * b + 0.03 * l);
        }
        var side_reach = 5.0 * b;
        if x < 0.9 * l {
            side_reach = 4.0 * b;
        }
        let crest = 0.5 * b + 0.45 * max(x - 0.05 * l, 0.0) + 2.0 + 0.03 * l + MIN_FEATURE;
        steady_out = ay > 0.5 * b + max(max(bow_reach, side_reach), crest);
    }
    let o = outline_distance(l, b, x, y);
    let outside = max(o, 0.0);
    let rising = rise_rate > 0.05 && deck < 0.5 && deck > -6.0;
    let age = max(crossing_age, 0.0);
    let transient_out = (age >= SETTLE_TIME || outside > 25.0 + 3.3 * age)
        && (!rising || outside > 2.5 * b + 0.3 * l);
    if steady_out && transient_out {
        return vec4<f32>(0.0);
    }
    let inside = 1.0 - step3(-0.4, 0.3, o);
    var height = 0.0;
    var foam = 0.0;
    var aerated = 0.0;
    var film = 0.0;
    var has_film = false;

    let u = max(speed, 0.0);
    let amp = h.extra.x;
    let steady = step3(-2.0, 0.3, deck);
    if amp > 1e-4 && steady > 0.0 && !steady_out {
        let along = max(0.07 * l, MIN_FEATURE);
        let bow_scale = 0.35 * b + 0.02 * l;
        var bow = 0.0;
        if x < 0.6 * l && outside < 4.0 * bow_scale {
            let crest_x = max(0.1 * l, 0.5 * along);
            var run = max(0.2 * l, along);
            if x < crest_x {
                run = along;
            }
            let bow_x = gauss((x - crest_x) / run);
            bow = amp * bow_x * exp(-outside / bow_scale);
        }
        var trough = 0.0;
        if x > 0.3 * l && x < 0.92 * l && outside < 4.0 * b {
            let mid = step3(0.3 * l, 0.45 * l, x) * (1.0 - step3(0.8 * l, 0.92 * l, x));
            trough = -0.45 * amp * mid * exp(-outside / (0.9 * b));
        }
        let stern_x = l + along;
        var stern = 0.0;
        if abs(x - stern_x) < 3.5 * along && ay < 5.0 * b {
            let across = sqrt(ay * ay + 0.25 * b * b) - 0.5 * b;
            stern = 0.5 * amp * gauss((x - stern_x) / along) * exp(-across / (1.3 * b));
        }
        var diverging = 0.0;
        let starts = array<vec3<f32>, 2>(
            vec3<f32>(0.05 * l, 0.5 * b, 0.44),
            vec3<f32>(l, 0.35 * b, 0.32),
        );
        for (var k = 0; k < 2; k++) {
            let s = starts[k];
            let d = x - s.x;
            let crest = s.y + 0.36 * d;
            let w = 0.5 * MIN_FEATURE + 0.01 * l + 0.03 * d;
            if d > 0.0 && ay > crest - 4.5 * w && ay < crest + 2.5 * w {
                let decay = sqrt(l / (l + d)) * exp(-d / (2.5 * l)) * step3(0.0, 0.1 * l, d);
                diverging += s.z * amp * decay
                    * (gauss((ay - crest) / w) - 0.5 * gauss((ay - crest + 1.6 * w) / w));
            }
        }
        let wave = bow + trough + stern + diverging;
        let ahead = step3(-0.12 * l, -0.02 * l, x);
        height += steady * wave * ahead;
        let white = 0.8 * step3(0.55, 0.85, bow / (amp + 1e-4)) * ahead
            + 0.4 * clamp(stern / (0.45 * amp + 1e-4) - 0.7, 0.0, 1.0);
        foam = max(foam, steady * min(white, 1.0) * step3(1.0, 4.0, u));
    }

    let t = max(crossing_age, 0.0);
    if rising {
        let footprint = gauss((x - 0.5 * l) / (0.45 * l)) * gauss(ay / (0.8 * b + 2.0));
        let lift = 0.6 * min(rise_rate, 1.5) * exp(min(deck, 0.0) / 3.0);
        height += lift * footprint;
        aerated = max(aerated, min(3.0 * lift, 1.0) * footprint);
        foam = max(foam, step3(-1.5, 0.3, deck) * 0.7 * footprint);
    }
    if t < SETTLE_TIME {
        let fade = 1.0 - step3(0.6 * SETTLE_TIME, SETTLE_TIME, t);
        if deck >= 0.0 {
            let off = exp(-t / 4.0) * exp(-outside / 2.5);
            foam = max(foam, off * fade);
            let depth = 0.45 * exp(-t / 1.5);
            if depth > 0.03 {
                film = deck + depth;
                has_film = true;
                foam = max(foam, inside * exp(-t / 2.5));
            }
            aerated = max(aerated, exp(-t / 8.0) * exp(-outside / 6.0) * fade);
            let r = 1.0 + 2.2 * t;
            let w = 1.5 + 0.35 * t;
            let ring_amp = 0.45 * clamp(b / 6.0, 0.5, 1.5) * exp(-t / 6.0) * fade;
            let ring = gauss((outside - r) / w) - 0.6 * gauss((outside - r + 1.8 * w) / w);
            height += ring_amp * ring * (1.0 - inside);
            foam = max(foam, 0.6 * exp(-t / 3.0) * gauss((outside - r) / w) * fade);
        } else {
            let shallow = 1.0 - step3(0.0, 4.0, -deck);
            let over = gauss(ay / (0.5 * b + 1.0))
                * step3(-0.05 * l, 0.05 * l, x)
                * (1.0 - step3(0.95 * l, 1.1 * l, x));
            foam = max(foam, 0.8 * shallow * over * exp(-t / 10.0) * fade);
            aerated = max(aerated, max(shallow, 0.4 * exp(-t / 15.0)) * over * fade);
            let sink = clamp(-rise_rate, 0.0, 1.5);
            height -= 0.25 * sink * shallow * over;
            let tower_height = h.motion.w;
            if tower_height > 0.0 {
                let top = deck + tower_height;
                let closing = (1.0 - step3(0.0, 2.5, -top)) * step3(-1.0, 0.0, -top);
                let tx = 0.5 * l - h.motion.z;
                let s = gauss((x - tx - 3.0) / 6.0) * gauss(ay / 2.5);
                foam = max(foam, 0.9 * closing * s);
                height += 0.3 * closing * s;
            }
            let r = max(12.0 - 2.0 * t, 0.0);
            height -= 0.15 * exp(-t / 5.0) * gauss((outside - r) / 2.0) * shallow * fade;
        }
    }
    // Waves washing along the waterline, at rest or under way: broken white water against
    // the side (`hullwater::WASH_FOAM`, `wash_width`).
    let wash = h.extra.y;
    if wash > 0.0 {
        let rim = wash * step3(-1.0, 0.3, deck) * exp(-outside / (0.8 + 0.06 * b)) * (1.0 - inside);
        foam = max(foam, 0.9 * rim);
        aerated = max(aerated, rim);
    }
    if height > 0.0 && deck > 0.0 {
        height *= 1.0 - inside;
    }
    if has_film {
        height = max(height, film * inside);
    }
    // Visual only. The fourth channel follows the displaced hull footprint,
    // growing with the wash and fading away as the deck submerges.
    let contact = steady * step3(0.0, 2.0, u) * (1.0 - step3(0.0, clamp(0.45 * b, 2.0, 5.0), outside));
    return vec4<f32>(height, clamp(foam, 0.0, 1.0), clamp(aerated, 0.0, 1.0), contact);
}

// The hull's value at the even texel `(i, j)` of the coarse lattice.
fn lattice(h: Hull, i: u32, j: u32) -> vec4<f32> {
    let p = vec2<f32>(f32(i), f32(j)) * params.map.x - vec2<f32>(params.map.y);
    let q = p - h.frame.xy;
    let fwd = h.frame.zw;
    let side = vec2<f32>(-fwd.y, fwd.x);
    return hull_sample(h, -dot(q, fwd), dot(q, side));
}

// Fade over the outer eighth of the map.
fn edge(i: u32) -> f32 {
    let band = f32(MAP_SIZE / 8u);
    return step3(0.0, band, f32(min(i, MAP_SIZE - 1u - i)));
}

// Level 0: each hull's lattice interpolated to the texel (every second texel evaluated, as
// the CPU), heights summed, foam and aerated water the most of any hull.
@compute @workgroup_size(8, 8)
fn build(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    let j = gid.y;
    if i >= MAP_SIZE || j >= MAP_SIZE {
        return;
    }
    var cell = vec4<f32>(0.0);
    let count = u32(params.map.z);
    let ie = i & ~1u;
    let je = j & ~1u;
    let fi = f32(i & 1u) * 0.5;
    let fj = f32(j & 1u) * 0.5;
    for (var k = 0u; k < count; k++) {
        let h = params.hulls[k];
        let b = h.texels;
        if i < b.x || i > b.y || j < b.z || j > b.w {
            continue;
        }
        let a00 = lattice(h, ie, je);
        var top = a00;
        if fi > 0.0 {
            top = a00 + (lattice(h, ie + 2u, je) - a00) * fi;
        }
        var v = top;
        if fj > 0.0 {
            let a01 = lattice(h, ie, je + 2u);
            var bottom = a01;
            if fi > 0.0 {
                bottom = a01 + (lattice(h, ie + 2u, je + 2u) - a01) * fi;
            }
            v = top + (bottom - top) * fj;
        }
        cell = vec4<f32>(cell.x + v.x, max(cell.yzw, v.yzw));
    }
    cell *= edge(j) * edge(i);
    textureStore(dst, vec2<i32>(vec2<u32>(i, j)), cell);
}

// A coarser level: the mean of four texels of the level below.
@compute @workgroup_size(8, 8)
fn downsample(@builtin(global_invocation_id) gid: vec3<u32>) {
    let n = textureDimensions(dst);
    if gid.x >= n.x || gid.y >= n.y {
        return;
    }
    let p = vec2<i32>(gid.xy) * 2;
    let sum = textureLoad(src, p, 0) + textureLoad(src, p + vec2<i32>(1, 0), 0)
        + textureLoad(src, p + vec2<i32>(0, 1), 0) + textureLoad(src, p + vec2<i32>(1, 1), 0);
    textureStore(dst, vec2<i32>(gid.xy), 0.25 * sum);
}
