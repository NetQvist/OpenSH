// Sun glare pass (documentation/rendering/sky.md, "Sky from the data"): the data's sun halo
// as a sprite round the sun, added to the resolved HDR image after the particles. The
// vertex shader reads the scene depth over the sun's disc: the halo shows by the share of
// the disc nothing covers (sky pixels keep the reverse-Z far depth 0), so it disappears
// when a hull, a mast or the sea's horizon stands in front of the sun; and by the data's
// cloud layer's clear share towards the sun. Group 0 (`frame`) and the weather come from
// frame.wgsl and weather.wgsl; DEPTH_TEXTURE_TYPE is replaced by the depth binding's type.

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
    for (var k = 0u; k < TAPS; k++) {
        var p = centre.xy;
        if k > 0u {
            let ring = select(0.5, 1.0, k > 6u);
            let a = f32(k) * 1.0471976 + select(0.0, 0.5236, k > 6u);
            p += vec2<f32>(cos(a), sin(a)) * radius * ring;
        }
        let d = depth_at(p);
        if d == 0.0 {
            open += 1.0;
        }
    }
    // Count offscreen taps as hidden so crossing the edge fades the glare.
    out.seen = open / f32(TAPS);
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

// Add scattered light in linear HDR so the same tone curve rolls off
// the disc and the surrounding sky. The texture modulates a radial
// envelope which fades to zero before the edge of the quad.
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let ds = frame.data_sky;
    let sun = frame.sun_dir.xyz;
    let r = length(in.uv * 2.0 - 1.0);
    var seen = in.seen;
    if wx_volume_sky_on() && sun.y > 0.0 {
        seen *= wx_volume_transmittance(sun);
    } else if wx_layer_on() && sun.y > 0.0 {
        seen *= 1.0 - clamp(wx_layer_level(wx_dome_uv(frame.camera_pos.xz, sun), 3.0).a, 0.0, 1.0);
    }
    let tex = textureSampleLevel(halo_tex, halo_samp, in.uv, 0.0).r;
    // Humid skies spread the visible light over a wider angle.
    let spread = mix(24.0, 13.0, frame.weather.clouds.w);
    let falloff = (1.0 - smoothstep(0.52, 1.0, r)) / (1.0 + spread * r * r);
    let halo = (0.72 + 0.28 * tex) * falloff;
    // Scale to the sky's own white point across weather and exposure.
    let white = luminance(ds_display(vec3<f32>(0.72)));
    let through = mix(0.56, 1.16, smoothstep(0.02, 0.22, sun.y));
    let c = ds.halo_color.rgb * ((ds.sun.z + white) * ds.sun.y * seen * halo * through);
    return vec4<f32>(min(c, vec3<f32>(30000.0)), 0.0);
}
