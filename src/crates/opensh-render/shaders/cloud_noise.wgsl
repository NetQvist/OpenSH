// The volumetric clouds' tiling 3D noise (documentation/rendering/clouds.md, "Density"), made
// once on the GPU (src/pass/clouds/noise.rs). Every function repeats over the volume, so the
// textures tile in all three directions.
//
// The recipes (frequencies, octave weights, the squared-distance Worley noise and the
// Perlin-Worley remap) are those of takram three-geospatial's cloud shape textures
// (packages/clouds/src/shaders/cloudShape.frag, cloudShapeDetail.frag, tileableNoise.glsl),
// which are based on Sébastien Hillaire's TileableVolumeNoise; the lattice hashes and the
// gradient noise are our own. Both MIT:
//   Copyright (c) 2024 Shota Matsuda
//   Copyright (c) 2017 Sébastien Hillaire
// (the full notices are in THIRD-PARTY-NOTICES.md).
//
// base (128³): r Perlin-Worley (Perlin octaves at 8, 16, 32 per repeat, remapped by Worley
// octaves at 8, 32, 56 cells); g, b, a Worley fbm from 8, 16 and 32 cells up. The march
// reads the shape as remap(r, fbm - 1, 1) with fbm = 0.625 g + 0.25 b + 0.125 a.
// detail (32³): r, g, b Worley fbm from 2, 4 and 8 cells up (the march weighs them 0.625,
// 0.25, 0.125). Alpha holds a signed, lower-frequency eddy field centred at 0.5.

@group(0) @binding(0) var base_out: texture_storage_3d<rgba8unorm, write>;
@group(0) @binding(1) var detail_out: texture_storage_3d<rgba8unorm, write>;

const BASE_SIZE: u32 = 128u;
const DETAIL_SIZE: u32 = 32u;

// PCG-style hash of three integers to three floats in [0, 1).
fn cell_random(v: vec3<u32>) -> vec3<f32> {
    var x = v * 1664525u + 1013904223u;
    x.x += x.y * x.z;
    x.y += x.z * x.x;
    x.z += x.x * x.y;
    x = x ^ (x >> vec3<u32>(16u));
    x.x += x.y * x.z;
    x.y += x.z * x.x;
    x.z += x.x * x.y;
    return vec3<f32>(x >> vec3<u32>(8u)) / 16777216.0;
}

// The cell `c` wrapped into a lattice of `period` cells (any sign).
fn wrap_cell(c: vec3<i32>, period: i32) -> vec3<u32> {
    return vec3<u32>(((c % period) + period) % period);
}

// Worley (cellular) noise at `p` (0 … 1 over the repeat) with `cells` cells a repeat: 1 minus
// the squared distance (in cells) to the nearest feature point, one point per cell: round,
// billowing cells.
fn worley(p: vec3<f32>, cells: i32) -> f32 {
    let q = p * f32(cells);
    let cell = vec3<i32>(floor(q));
    let f = q - floor(q);
    var d = 9.0;
    for (var z = -1; z <= 1; z++) {
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let o = vec3<i32>(x, y, z);
                let h = cell_random(wrap_cell(cell + o, cells) + vec3<u32>(u32(cells) * 97u));
                let to = vec3<f32>(o) + h - f;
                d = min(d, dot(to, to));
            }
        }
    }
    return 1.0 - clamp(d, 0.0, 1.0);
}

fn fade(t: vec3<f32>) -> vec3<f32> {
    return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

fn gradient(c: vec3<i32>, period: i32) -> vec3<f32> {
    return normalize(cell_random(wrap_cell(c, period) + vec3<u32>(7919u)) * 2.0 - 1.0 + vec3<f32>(1e-4));
}

// Gradient (Perlin) noise at `p` repeating every `period` cells, about -1 … 1.
fn perlin(p: vec3<f32>, period: i32) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = p - floor(p);
    let u = fade(f);
    var n: array<f32, 8>;
    for (var k = 0; k < 8; k++) {
        let o = vec3<i32>(k & 1, (k >> 1) & 1, (k >> 2) & 1);
        n[k] = dot(gradient(i + o, period), f - vec3<f32>(o));
    }
    let x0 = mix(mix(n[0], n[1], u.x), mix(n[2], n[3], u.x), u.y);
    let x1 = mix(mix(n[4], n[5], u.x), mix(n[6], n[7], u.x), u.y);
    return mix(x0, x1, u.z);
}

// `octaves` octaves of gradient noise from `frequency` per repeat, each half the last's
// weight, over the weights' sum (not clamped).
fn perlin_octaves(p: vec3<f32>, frequency: i32, octaves: i32) -> f32 {
    var sum = 0.0;
    var weight = 1.0;
    var total = 0.0;
    var freq = frequency;
    for (var o = 0; o < octaves; o++) {
        sum += perlin(p * f32(freq), freq) * weight;
        total += weight;
        weight *= 0.5;
        freq *= 2;
    }
    return sum / total;
}

fn remap(v: f32, lo: f32, hi: f32, new_lo: f32, new_hi: f32) -> f32 {
    return new_lo + (v - lo) / max(hi - lo, 1e-5) * (new_hi - new_lo);
}

@compute @workgroup_size(4, 4, 4)
fn cs_base(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= vec3<u32>(BASE_SIZE)) {
        return;
    }
    let uvw = (vec3<f32>(id) + 0.5) / f32(BASE_SIZE);
    // Perlin-Worley: the Perlin octaves' upper half lifted over a Worley fbm.
    let perlin_part = clamp(perlin_octaves(uvw, 8, 3), 0.0, 1.0);
    let lift = worley(uvw, 8) * 0.625 + worley(uvw, 32) * 0.25 + worley(uvw, 56) * 0.125;
    let pw = remap(perlin_part, 0.0, 1.0, lift, 1.0);
    // The Worley fbm that erodes it: three sums over the octaves 8, 16, 32, 64.
    let w = vec4<f32>(worley(uvw, 8), worley(uvw, 16), worley(uvw, 32), worley(uvw, 64));
    let g = dot(w.xyz, vec3<f32>(0.625, 0.25, 0.125));
    let b = dot(w.yzw, vec3<f32>(0.625, 0.25, 0.125));
    let a = dot(w.zw, vec2<f32>(0.75, 0.25));
    textureStore(base_out, id, vec4<f32>(clamp(pw, 0.0, 1.0), g, b, a));
}

@compute @workgroup_size(4, 4, 4)
fn cs_detail(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= vec3<u32>(DETAIL_SIZE)) {
        return;
    }
    let uvw = (vec3<f32>(id) + 0.5) / f32(DETAIL_SIZE);
    let w = vec4<f32>(worley(uvw, 2), worley(uvw, 4), worley(uvw, 8), worley(uvw, 16));
    let r = dot(w.xyz, vec3<f32>(0.625, 0.25, 0.125));
    let g = dot(w.yzw, vec3<f32>(0.625, 0.25, 0.125));
    let b = dot(w.zw, vec2<f32>(0.75, 0.25));
    let eddy = 0.5 + perlin_octaves(uvw, 4, 3);
    textureStore(detail_out, id, vec4<f32>(r, g, b, eddy));
}
