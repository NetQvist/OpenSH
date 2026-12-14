// Motion vectors (documentation/rendering/temporal.md, "Motion vectors"): per pixel of the
// 3D image, where its surface was in the previous frame, as the change of its texture
// coordinate (current minus previous, unjittered), and its depth for the temporal pass's
// nearest-depth search.
//
// Two draws into one Rgba16Float target (rg: motion in uv, b: depth, a: 1 = an object's own
// motion):
// - `fs_camera`, a full-screen triangle: every pixel as part of the static world, from the
//   depth buffer through `reproject` (this frame's unjittered clip space to the previous
//   frame's, the render origin's move included), so the sky, sea and terrain move with the
//   camera only.
// - `vs_object`/`fs_object`: the instances that moved since the previous frame, each vertex
//   through this and the previous frame's transform; a fragment is kept only where it is the
//   surface the forward pass kept (its depth against the depth buffer, a small tolerance),
//   so occluded parts leave the camera motion in place. `vs_morph` is the same for a mesh
//   whose morph changed since the previous frame: each vertex's previous position comes
//   from the morph pass's copy (renderer/morph.rs) instead of the vertex buffer.

struct Params {
    // This frame's view-projection with the jitter: the forward pass's own, so the objects
    // cover the pixels they covered there.
    view_proj: mat4x4<f32>,
    // This frame's view-projection without the jitter.
    current: mat4x4<f32>,
    // The previous frame's view-projection without the jitter (its render space).
    previous: mat4x4<f32>,
    // This frame's unjittered clip space → the previous frame's clip space, for points fixed
    // in the world.
    reproject: mat4x4<f32>,
    // xy: the jitter in pixels (x right, y down); zw: the image size in pixels.
    jitter: vec4<f32>,
};
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var depth_tex: DEPTH_TEXTURE_TYPE;

struct FullScreen {
    @builtin(position) position: vec4<f32>,
};

@vertex
fn vs_camera(@builtin(vertex_index) i: u32) -> FullScreen {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    var out: FullScreen;
    out.position = vec4<f32>(x, y, 0.0, 1.0);
    return out;
}

// The unjittered texture coordinate of the surface seen at pixel centre `pixel`.
fn unjittered_uv(pixel: vec2<f32>) -> vec2<f32> {
    return (pixel - params.jitter.xy) / params.jitter.zw;
}

fn uv_of_clip(c: vec4<f32>) -> vec2<f32> {
    let ndc = c.xy / c.w;
    return vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
}

@fragment
fn fs_camera(in: FullScreen) -> @location(0) vec4<f32> {
    let d = textureLoad(depth_tex, vec2<i32>(in.position.xy), 0);
    let uv = unjittered_uv(in.position.xy);
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let prev = params.reproject * vec4<f32>(ndc, d, 1.0);
    var motion = vec2<f32>(0.0);
    // A point behind the previous camera (w ≤ 0) has no previous position: none.
    if prev.w > 1e-6 {
        motion = uv - uv_of_clip(prev);
    }
    return vec4<f32>(motion, d, 0.0);
}

struct ObjectOut {
    @builtin(position) position: vec4<f32>,
    @location(0) current: vec4<f32>,
    @location(1) previous: vec4<f32>,
};

@vertex
fn vs_object(
    @location(0) position: vec3<f32>,
    @location(4) m0: vec4<f32>,
    @location(5) m1: vec4<f32>,
    @location(6) m2: vec4<f32>,
    @location(7) m3: vec4<f32>,
    @location(8) p0: vec4<f32>,
    @location(9) p1: vec4<f32>,
    @location(10) p2: vec4<f32>,
    @location(11) p3: vec4<f32>,
) -> ObjectOut {
    let model = mat4x4<f32>(m0, m1, m2, m3);
    let before = mat4x4<f32>(p0, p1, p2, p3);
    let world = model * vec4<f32>(position, 1.0);
    var out: ObjectOut;
    out.position = params.view_proj * world;
    out.current = params.current * world;
    out.previous = params.previous * (before * vec4<f32>(position, 1.0));
    return out;
}

// A morphed mesh's positions before this frame's blends (w = 1), by vertex.
@group(1) @binding(0) var<storage, read> morph_previous: array<vec4<f32>>;

@vertex
fn vs_morph(
    @builtin(vertex_index) vertex: u32,
    @location(0) position: vec3<f32>,
    @location(4) m0: vec4<f32>,
    @location(5) m1: vec4<f32>,
    @location(6) m2: vec4<f32>,
    @location(7) m3: vec4<f32>,
    @location(8) p0: vec4<f32>,
    @location(9) p1: vec4<f32>,
    @location(10) p2: vec4<f32>,
    @location(11) p3: vec4<f32>,
) -> ObjectOut {
    let model = mat4x4<f32>(m0, m1, m2, m3);
    let before = mat4x4<f32>(p0, p1, p2, p3);
    let world = model * vec4<f32>(position, 1.0);
    var out: ObjectOut;
    out.position = params.view_proj * world;
    out.current = params.current * world;
    out.previous = params.previous * (before * vec4<f32>(morph_previous[vertex].xyz, 1.0));
    return out;
}

@fragment
fn fs_object(in: ObjectOut) -> @location(0) vec4<f32> {
    let d = textureLoad(depth_tex, vec2<i32>(in.position.xy), 0);
    // Reverse-Z: nearer is larger. Behind the kept surface (beyond a relative tolerance for
    // the depth's sample position and precision): not this object.
    if in.position.z < d * 0.999 - 1e-7 {
        discard;
    }
    var motion = vec2<f32>(0.0);
    if in.previous.w > 1e-6 && in.current.w > 1e-6 {
        motion = uv_of_clip(in.current) - uv_of_clip(in.previous);
    }
    return vec4<f32>(motion, d, 1.0);
}
