// The volumetric clouds' tiling 3D noise (documentation/rendering/clouds.md, "Density"), made
// once on the GPU (src/pass/clouds.rs). Every function repeats over the volume, so the
// textures tile in all three directions.
//
// base (64³): r Perlin-Worley (Perlin fbm remapped by inverted Worley), g, b, a Worley fbm at
// 4, 8 and 16 cells per repeat. detail (32³): r, g, b Worley fbm at 2, 4 and 8 cells.

@group(0) @binding(0) var base_out: texture_storage_3d<rgba8unorm, write>;
@group(0) @binding(1) var detail_out: texture_storage_3d<rgba8unorm, write>;

const BASE_SIZE: u32 = 64u;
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

// Worley (cellular) noise at `p` (in cells) repeating every `period` cells: 1 minus the
// distance to the nearest feature point, one point per cell.
fn worley(p: vec3<f32>, period: i32, seed: u32) -> f32 {
    let cell = vec3<i32>(floor(p));
    let f = p - floor(p);
    var d = 9.0;
    for (var z = -1; z <= 1; z++) {
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let o = vec3<i32>(x, y, z);
                let h = cell_random(wrap_cell(cell + o, period) + vec3<u32>(seed * 97u));
                let to = vec3<f32>(o) + h - f;
                d = min(d, dot(to, to));
            }
        }
    }
    return clamp(1.0 - sqrt(d), 0.0, 1.0);
}

// Three octaves of Worley noise (0.625, 0.25, 0.125).
fn worley_fbm(p: vec3<f32>, period: i32, seed: u32) -> f32 {
    return worley(p, period, seed) * 0.625 + worley(p * 2.0, period * 2, seed + 1u) * 0.25
        + worley(p * 4.0, period * 4, seed + 2u) * 0.125;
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

fn perlin_fbm(p: vec3<f32>, period: i32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var freq = 1.0;
    var per = period;
    for (var o = 0; o < 4; o++) {
        sum += perlin(p * freq, per) * amp;
        amp *= 0.5;
        freq *= 2.0;
        per *= 2;
    }
    return sum;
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
    let p = clamp(perlin_fbm(uvw * 4.0, 4) * 0.7 + 0.5, 0.0, 1.0);
    let w = worley_fbm(uvw * 4.0, 4, 0u);
    let pw = clamp(remap(p, 0.0, 1.0, w, 1.0), 0.0, 1.0);
    let g = worley_fbm(uvw * 4.0, 4, 3u);
    let b = worley_fbm(uvw * 8.0, 8, 6u);
    let a = worley_fbm(uvw * 16.0, 16, 9u);
    textureStore(base_out, id, vec4<f32>(pw, g, b, a));
}

@compute @workgroup_size(4, 4, 4)
fn cs_detail(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= vec3<u32>(DETAIL_SIZE)) {
        return;
    }
    let uvw = (vec3<f32>(id) + 0.5) / f32(DETAIL_SIZE);
    let r = worley_fbm(uvw * 2.0, 2, 12u);
    let g = worley_fbm(uvw * 4.0, 4, 15u);
    let b = worley_fbm(uvw * 8.0, 8, 18u);
    textureStore(detail_out, id, vec4<f32>(r, g, b, 1.0));
}
