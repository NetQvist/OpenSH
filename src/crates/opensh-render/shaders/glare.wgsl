// Sun glare pass (documentation/rendering/sky.md, "Sky from the data"): the data's sun halo
// as a sprite round the sun, added to the resolved HDR image after the particles. The
// vertex shader reads the scene depth over the sun's disc: the halo shows by the share of
// the disc nothing covers (sky pixels keep the reverse-Z far depth 0), so it disappears
// when a hull, a mast or the sea's horizon stands in front of the sun. Group 0 (`frame`)
// comes from frame.wgsl; DEPTH_TEXTURE_TYPE is replaced by the depth binding's type.

struct Glare {
    // x, y: output size (pixels).
    viewport: vec4<f32>,
};
@group(1) @binding(0) var<uniform> gl: Glare;
@group(1) @binding(1) var scene_depth: DEPTH_TEXTURE_TYPE;
@group(1) @binding(2) var halo_tex: texture_2d<f32>;
@group(1) @binding(3) var halo_samp: sampler;

// Depth taps over the disc: the centre and two rings.
const TAPS: u32 = 13u;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) seen: f32,
};

fn sun_basis(sun: vec3<f32>) -> mat2x3<f32> {
    var side = cross(sun, vec3<f32>(0.0, 1.0, 0.0));
    if dot(side, side) < 1e-6 {
        side = vec3<f32>(1.0, 0.0, 0.0);
    }
    let e1 = normalize(side);
    return mat2x3<f32>(e1, cross(e1, sun));
}

// Pixel of a world direction (w = 0: a point at infinity); z < 0 behind the camera.
fn to_pixel(dir: vec3<f32>) -> vec3<f32> {
    let c = frame.view_proj * vec4<f32>(dir, 0.0);
    let ndc = c.xy / max(c.w, 1e-6);
    return vec3<f32>((ndc.x * 0.5 + 0.5) * gl.viewport.x, (0.5 - ndc.y * 0.5) * gl.viewport.y, c.w);
}

fn depth_at(p: vec2<f32>) -> f32 {
    let size = vec2<i32>(gl.viewport.xy);
    let q = vec2<i32>(p);
    if q.x < 0 || q.y < 0 || q.x >= size.x || q.y >= size.y {
        return -1.0;
    }
    return textureLoad(scene_depth, q, 0);
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VsOut {
    var out: VsOut;
    out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    out.uv = vec2<f32>(0.0);
    out.seen = 0.0;
    let ds = frame.data_sky;
    let sun = frame.sun_dir.xyz;
    if ds.tiles.w < 0.5 || ds.sun.y <= 0.0 {
        return out;
    }
    let basis = sun_basis(sun);
    let centre = to_pixel(sun);
    if centre.z <= 0.0 {
        return out;
    }
    // The disc's radius in pixels (at least a pixel).
    let rim = to_pixel(sun + basis[0] * max(ds.sun.x, 1e-4));
    let radius = max(length(rim.xy - centre.xy) * 0.8, 1.0);
    var open = 0.0;
    var counted = 0.0;
    for (var k = 0u; k < TAPS; k++) {
        var p = centre.xy;
        if k > 0u {
            let ring = select(0.5, 1.0, k > 6u);
            let a = f32(k) * 1.0471976 + select(0.0, 0.5236, k > 6u);
            p += vec2<f32>(cos(a), sin(a)) * radius * ring;
        }
        let d = depth_at(p);
        if d >= 0.0 {
            counted += 1.0;
            if d <= 0.0 {
                open += 1.0;
            }
        }
    }
    out.seen = select(0.0, open / counted, counted > 0.0);
    // The sprite: a quad round the sun, HALO half-size (tan) in its own plane.
    let s = vec2<f32>(f32(i & 1u), f32((i >> 1u) & 1u)) * 2.0 - 1.0;
    let dir = sun + (basis[0] * s.x + basis[1] * s.y) * ds.sun.w;
    out.clip = frame.view_proj * vec4<f32>(dir, 0.0);
    // Depth 0 (far, reverse-Z): drawn over everything; the share `seen` hides it.
    out.clip.z = 0.0;
    out.uv = s * 0.5 + 0.5;
    if out.seen <= 0.0 {
        out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let halo = textureSampleLevel(halo_tex, halo_samp, in.uv, 0.0).r;
    let ds = frame.data_sky;
    let c = ds.halo_color.rgb * halo * ds.sun.y * in.seen;
    return vec4<f32>(c, 0.0);
}
