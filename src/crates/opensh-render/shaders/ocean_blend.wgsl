// Ocean grid blend (`documentation/rendering/ocean/grids.md`, "Upload"): one mip level of the
// wave grids the ocean samples, blended from two grid sets in storage buffers:
// `a + (b - a) * w` per texel, every cascade (array layer) at once. The sets' mip chains
// were built on the CPU's sea worker; the box filter is linear, so blending each level
// equals the mip chain of the blended grids. `TEXEL_FORMAT` is replaced by the storage
// format (`rgba32float` or `rgba16float`) and `TEXEL` by a buffer element (`vec4<f32>`,
// or `vec2<u32>` holding four halves) when the pipeline is made.

struct Level {
    // Texels per side of this level.
    size: u32,
    // First texel of cascade 0's displacement and derivatives at this level.
    displacement: u32,
    derivatives: u32,
    // Texels from one cascade to the next.
    cascade_stride: u32,
    // Weight of `b`.
    w: f32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

@group(0) @binding(0) var dst_displacement: texture_storage_2d_array<TEXEL_FORMAT, write>;
@group(0) @binding(1) var dst_derivatives: texture_storage_2d_array<TEXEL_FORMAT, write>;
@group(1) @binding(0) var<uniform> level: Level;
@group(1) @binding(1) var<storage, read> set_a: array<TEXEL>;
@group(1) @binding(2) var<storage, read> set_b: array<TEXEL>;

fn unpack_texel(t: vec4<f32>) -> vec4<f32> {
    return t;
}

fn unpack_texel_half(t: vec2<u32>) -> vec4<f32> {
    return vec4<f32>(unpack2x16float(t.x), unpack2x16float(t.y));
}

fn blend(i: u32) -> vec4<f32> {
    let a = UNPACK(set_a[i]);
    let b = UNPACK(set_b[i]);
    return a + (b - a) * level.w;
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= level.size || id.y >= level.size {
        return;
    }
    let p = vec2<i32>(id.xy);
    let at = id.z * level.cascade_stride + id.y * level.size + id.x;
    textureStore(dst_displacement, p, i32(id.z), blend(level.displacement + at));
    textureStore(dst_derivatives, p, i32(id.z), blend(level.derivatives + at));
}
