// Vertex morphs (documentation/rendering/animation.md, "Vertex morphs"): blends two stored
// frames of a morphing mesh into its vertex buffer, so every pass that draws the mesh
// (forward, shadow, reflection) sees the posed shape without a change to its shaders.
//
// Frames are per stored position: two words, x | y << 16 and z | normal << 16 (the normal
// octahedron-encoded in two signed bytes), dequantised with the frame's offset and step.
// The vertex map gives each vertex of the drawn mesh its stored position. The CPU
// reference is `opensh_assets::morph::MeshMorph::sample`.

struct Params {
    // The two frames and the weight of the second.
    frame_a: u32,
    frame_b: u32,
    weight: f32,
    // Vertices of the drawn mesh.
    vertex_count: u32,
    // Stored positions per frame.
    stored: u32,
    // 1: keep the positions about to be replaced in `previous` (the first blend since the
    // last frame), for the motion vectors (documentation/rendering/temporal.md).
    keep_previous: u32,
    _pad1: u32,
    _pad2: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
// Per frame two vec4: offset (xyz), step (xyz).
@group(0) @binding(1) var<storage, read> headers: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> words: array<u32>;
@group(0) @binding(3) var<storage, read> vertex_map: array<u32>;
// The mesh's vertices: position (3), normal (3), uv0 (2), uv1 (2) floats each.
@group(0) @binding(4) var<storage, read_write> vertices: array<f32>;
// The mesh's positions before the blends since the last frame (w = 1).
@group(0) @binding(5) var<storage, read_write> previous: array<vec4<f32>>;

const VERTEX_FLOATS: u32 = 10u;

fn position(frame: u32, i: u32) -> vec3<f32> {
    let base = (frame * params.stored + i) * 2u;
    let w0 = words[base];
    let w1 = words[base + 1u];
    let q = vec3<f32>(f32(w0 & 0xffffu), f32(w0 >> 16u), f32(w1 & 0xffffu));
    return headers[frame * 2u].xyz + q * headers[frame * 2u + 1u].xyz;
}

fn oct_decode(e: vec2<f32>) -> vec3<f32> {
    let p = e / 127.0;
    let z = 1.0 - abs(p.x) - abs(p.y);
    let t = max(-z, 0.0);
    let x = p.x + select(t, -t, p.x >= 0.0);
    let y = p.y + select(t, -t, p.y >= 0.0);
    let v = vec3<f32>(x, y, z);
    let l = length(v);
    return select(vec3<f32>(0.0, 0.0, 1.0), v / l, l > 0.0);
}

fn normal(frame: u32, i: u32) -> vec3<f32> {
    let w1 = words[(frame * params.stored + i) * 2u + 1u];
    // Sign-extend the two bytes above the z word.
    let ex = f32(bitcast<i32>(w1 << 8u) >> 24u);
    let ey = f32(bitcast<i32>(w1) >> 24u);
    return oct_decode(vec2<f32>(ex, ey));
}

@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let v = id.x;
    if v >= params.vertex_count {
        return;
    }
    let s = vertex_map[v];
    let w = clamp(params.weight, 0.0, 1.0);
    let p = mix(position(params.frame_a, s), position(params.frame_b, s), w);
    let n0 = mix(normal(params.frame_a, s), normal(params.frame_b, s), w);
    let l = length(n0);
    let n = select(vec3<f32>(0.0, 0.0, 1.0), n0 / l, l > 0.0);
    let o = v * VERTEX_FLOATS;
    if params.keep_previous != 0u {
        previous[v] = vec4<f32>(vertices[o], vertices[o + 1u], vertices[o + 2u], 1.0);
    }
    vertices[o] = p.x;
    vertices[o + 1u] = p.y;
    vertices[o + 2u] = p.z;
    vertices[o + 3u] = n.x;
    vertices[o + 4u] = n.y;
    vertices[o + 5u] = n.z;
}
