// Motion vectors (documentation/rendering/temporal.md, "Motion vectors"): per pixel of the
// 3D image, where its surface was in the previous frame, as the change of its texture
// coordinate (current minus previous, unjittered), and its depth for the temporal pass's
// nearest-depth search.
//
// Draws into an Rgba16Float target (rg: motion in uv, b: depth, a: own motion, 1 an
// object's, 0.5 the sea's), the
// temporal mask (Rg8Unorm; r: the shadow change, g: the particles' reactive mask, written
// later by the effects and precipitation passes; the effects pass also writes its
// particles' own motion over these motion vectors where they own the pixel) and the sun's
// visibility (Rg32Float; r: the
// sun's visibility at the pixel's surface, g: its depth; kept for the next frame):
// - `fs_camera`, a full-screen triangle: every pixel as part of the static world, from the
//   depth buffer through `reproject` (this frame's unjittered clip space to the previous
//   frame's, the render origin's move included), so the sky and terrain move with the
//   camera only. And the shadow change: the surface the previous frame saw at the pixel's
//   previous position (its depth and the sun's visibility kept then) is looked up in this
//   frame's shadow map (frame.wgsl's, which the renderer prepends with group
//   0); the same point in both maps, so the jitter does not change it, only a shadow that
//   moved (the temporal pass then rejects the history there).
// - The sea's own motion (ocean.wgsl `vs_motion`, drawn by the ocean pass in between).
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
    // This frame's unjittered clip space → render space.
    inv_current: mat4x4<f32>,
    // The previous frame's unjittered clip space → this frame's render space.
    unproject_previous: mat4x4<f32>,
    // xy: the jitter in pixels (x right, y down); zw: the image size in pixels.
    jitter: vec4<f32>,
};
@group(1) @binding(0) var<uniform> params: Params;
@group(1) @binding(1) var depth_tex: DEPTH_TEXTURE_TYPE;
// The previous frame's sun visibility and depth per pixel.
@group(1) @binding(2) var previous_sun: texture_2d<f32>;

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

struct CameraOut {
    @location(0) motion: vec4<f32>,
    @location(1) mask: vec4<f32>,
    @location(2) sun: vec4<f32>,
};

fn ndc_of_uv(uv: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
}

// The sun's visibility at a point (offset towards the sun against acne): the cascade
// frame.wgsl's `sun_shadow` picks, one filtered comparison (2 × 2 texels) instead of its
// nine: enough to see a shadow move, and the same point gives the same value.
fn sun_at(h: vec4<f32>) -> f32 {
    let count = u32(frame.shadow_params.x);
    let p = h.xyz / h.w;
    let depth = dot(p - frame.camera_pos.xyz, frame.camera_forward.xyz);
    var c = count;
    for (var i = 0u; i < count; i++) {
        if depth < frame.cascade_far[i] {
            c = i;
            break;
        }
    }
    if c >= count {
        return 1.0;
    }
    let offset = frame.sun_dir.xyz * frame.cascade_texel[c];
    let q = frame.shadow_matrices[c] * vec4<f32>(p + offset, 1.0);
    let uv = q.xy * vec2<f32>(0.5, -0.5) + 0.5;
    return textureSampleCompareLevel(shadow_map, shadow_samp, uv, c, clamp(q.z, 0.0, 1.0));
}

@fragment
fn fs_camera(in: FullScreen) -> CameraOut {
    let d = textureLoad(depth_tex, vec2<i32>(in.position.xy), 0);
    let uv = unjittered_uv(in.position.xy);
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let prev = params.reproject * vec4<f32>(ndc, d, 1.0);
    var motion = vec2<f32>(0.0);
    // A point behind the previous camera (w ≤ 0) has no previous position: none.
    if prev.w > 1e-6 {
        motion = uv - uv_of_clip(prev);
    }
    // The sun's visibility at the depth seen on the ray through the pixel's centre (the
    // sky is lit), kept for the next frame: a point found again from the pixel and the
    // depth alone, whatever the jitter was.
    let size = params.jitter.zw;
    var sun = 1.0;
    if d > 0.0 {
        let centre = ndc_of_uv(in.position.xy / size);
        sun = sun_at(params.inv_current * vec4<f32>(centre, d, 1.0));
    }
    // The point kept at the previous position last frame, in this frame's shadow map.
    var change = 0.0;
    let before = (uv - motion) * size;
    if all(before >= vec2<f32>(0.0)) && all(before < size) {
        let kept = textureLoad(previous_sun, vec2<i32>(before), 0);
        if kept.g > 0.0 {
            let centre = (floor(before) + 0.5) / size;
            let p = params.unproject_previous * vec4<f32>(ndc_of_uv(centre), kept.g, 1.0);
            change = abs(sun_at(p) - kept.r);
        }
    }
    return CameraOut(
        vec4<f32>(motion, d, 0.0),
        vec4<f32>(change, 0.0, 0.0, 0.0),
        vec4<f32>(sun, d, 0.0, 0.0),
    );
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
@group(2) @binding(0) var<storage, read> morph_previous: array<vec4<f32>>;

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
