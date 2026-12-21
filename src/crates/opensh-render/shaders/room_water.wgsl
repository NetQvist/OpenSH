// Flood water in a room (documentation/rendering/interiors.md, "Flood water"; src/pass/room_water.rs):
// a full-screen pass over the resolved HDR image after the forward pass of an interior frame.
// Each pixel's scene point comes back from the depth; the ray to it is cut by the water's
// plane. Seen from above, the surface reflects the room's light and the lamps (ripples and
// the rings of falling drops shape it) and the water hides what lies under it by the way
// through it; from below, the water fogs the view and the surface mirrors beyond the critical
// angle. Surfaces just above the water show wet; drops fall from the ceiling while water comes
// in. Premultiplied output: rgb added, the scene kept by 1 − alpha. Group 0 (`frame`) comes
// from frame.wgsl; DEPTH_TEXTURE_TYPE is replaced by the depth binding's type.

const MAX_DRIPS: u32 = 6u;
// The ripples' clock period (s; src/interior/flood.rs `RIPPLE_PERIOD`): every wave's
// frequency is a whole number of turns over it.
const RIPPLE_PERIOD: f32 = 600.0;

struct RoomWater {
    // Clip -> world (the frame's view and projection, jitter included).
    inv_view_proj: mat4x4<f32>,
    // xyz: a point of the surface; w: the wet band above it (m).
    plane_point: vec4<f32>,
    // xyz: the surface's up; w: the ripples' clock (s).
    plane_normal: vec4<f32>,
    // rgb: extinction per metre; w: drip count.
    extinction: vec4<f32>,
    // rgb: in-scattered share of the room's light; w: the surface's roughness.
    albedo: vec4<f32>,
    // rgb: the room's light on the water (its ambient as the light maps shape it); w: the
    // share of the lamps' direct light the water's body takes in.
    light: vec4<f32>,
    // xy: output size (pixels); z: the drops' radius (m); w: the wet surfaces' darkening.
    viewport: vec4<f32>,
    // Per drip: [2k] xyz drop centre, w 1 = falling or hanging; [2k + 1] xyz ring centre,
    // w ring age (s, < 0: none).
    drips: array<vec4<f32>, 12>,
};
@group(1) @binding(0) var<uniform> rw: RoomWater;
@group(1) @binding(1) var scene_depth: DEPTH_TEXTURE_TYPE;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VsOut {
    var out: VsOut;
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    out.clip = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// Light from the room's lamps (the frame's point lights) reaching `p`, irradiance per lamp
// summed, no direction (the water's body).
fn lamps_at(p: vec3<f32>) -> vec3<f32> {
    var e = vec3<f32>(0.0);
    let n = min(u32(frame.point_lights.params.x), MAX_SHIP_LIGHTS);
    for (var i = 0u; i < n; i++) {
        let d = frame.point_lights.lights[2u * i].xyz - p;
        e += frame.point_lights.lights[2u * i + 1u].rgb / max(dot(d, d), 1.0);
    }
    return e;
}

// The lamps' specular reflection off a surface of normal `n` and roughness `rough` seen
// along `v` (towards the eye), with reflectance at normal incidence `f0`.
fn lamps_specular(p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, rough: f32, f0: f32) -> vec3<f32> {
    let a = rough * rough;
    let a2 = a * a;
    let n_dot_v = max(dot(n, v), 1e-3);
    var s = vec3<f32>(0.0);
    let count = min(u32(frame.point_lights.params.x), MAX_SHIP_LIGHTS);
    for (var i = 0u; i < count; i++) {
        let to = frame.point_lights.lights[2u * i].xyz - p;
        let d2 = max(dot(to, to), 1e-4);
        let l = to * inverseSqrt(d2);
        let n_dot_l = dot(n, l);
        if n_dot_l <= 0.0 {
            continue;
        }
        let h = normalize(l + v);
        let f = f0 + (1.0 - f0) * pow(1.0 - clamp(dot(h, v), 0.0, 1.0), 5.0);
        let spec = d_ggx(max(dot(n, h), 0.0), a2) * v_smith_ggx_correlated(n_dot_v, n_dot_l, a2) * f;
        s += frame.point_lights.lights[2u * i + 1u].rgb / max(d2, 1.0) * n_dot_l * spec;
    }
    return s;
}

// Schlick's reflectance of water (n = 1.33) for the cosine `c` on the side of incidence;
// `below`: from inside the water (total reflection past the critical angle).
fn water_fresnel(c: f32, below: bool) -> f32 {
    var cos_i = clamp(c, 0.0, 1.0);
    if below {
        let sin_t2 = 1.33 * 1.33 * (1.0 - cos_i * cos_i);
        if sin_t2 >= 1.0 {
            return 1.0;
        }
        cos_i = sqrt(1.0 - sin_t2);
    }
    let f0 = 0.02;
    return f0 + (1.0 - f0) * pow(1.0 - cos_i, 5.0);
}

// The surface's normal at `w`: small ripples and the rings round the drops that fell in.
fn surface_normal(w: vec3<f32>) -> vec3<f32> {
    let n = rw.plane_normal.xyz;
    let t = rw.plane_normal.w;
    let tau = 6.2831853 / RIPPLE_PERIOD;
    // Three trains of short ripples (k in rad/m, slope amplitudes), each running at the deep
    // water speed sqrt(g k) rounded to a whole number of turns over the clock's period.
    var g = vec2<f32>(0.0);
    let k1 = vec2<f32>(14.0, 6.0);
    let k2 = vec2<f32>(-9.0, 22.0);
    let k3 = vec2<f32>(30.0, -17.0);
    g += k1 * 0.0012 * cos(dot(k1, w.xz) - tau * 1166.0 * t);
    g += k2 * 0.0008 * cos(dot(k2, w.xz) - tau * 1460.0 * t);
    g += k3 * 0.0005 * cos(dot(k3, w.xz) - tau * 1757.0 * t);
    let count = min(u32(rw.extinction.w), MAX_DRIPS);
    for (var k = 0u; k < count; k++) {
        let ring = rw.drips[2u * k + 1u];
        if ring.w < 0.0 {
            continue;
        }
        let d = w.xz - ring.xz;
        let r = length(d);
        let front = 0.35 * ring.w;
        let x = r - front;
        let env = exp(-x * x / 0.004) * exp(-2.0 * ring.w);
        g += d / max(r, 1e-3) * 0.6 * env * cos(60.0 * x);
    }
    // The gradient tilts the plane's normal (its own tangents from `n`).
    var tx = cross(n, vec3<f32>(0.0, 0.0, 1.0));
    if dot(tx, tx) < 1e-6 {
        tx = vec3<f32>(1.0, 0.0, 0.0);
    }
    tx = normalize(tx);
    let tz = cross(tx, n);
    return normalize(n - tx * g.x - tz * g.y);
}

// The nearest falling drop on the ray (`t` along it, < `t_max`): (distance, 1) or (t_max, 0).
fn drop_hit(o: vec3<f32>, dir: vec3<f32>, t_max: f32) -> vec2<f32> {
    var best = vec2<f32>(t_max, 0.0);
    let count = min(u32(rw.extinction.w), MAX_DRIPS);
    let r = rw.viewport.z;
    for (var k = 0u; k < count; k++) {
        let c = rw.drips[2u * k];
        if c.w < 0.5 {
            continue;
        }
        // A drop stretched along its fall: the sphere test in space squeezed 2.5x in y.
        let s = vec3<f32>(1.0, 0.4, 1.0);
        let oc = (o - c.xyz) * s;
        let ds = dir * s;
        let a = dot(ds, ds);
        let b = dot(oc, ds);
        let cc = dot(oc, oc) - r * r;
        let disc = b * b - a * cc;
        if disc < 0.0 {
            continue;
        }
        let t = (-b - sqrt(disc)) / a;
        if t > 0.0 && t < best.x {
            best = vec2<f32>(t, 1.0);
        }
    }
    return best;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let size = rw.viewport.xy;
    let q = vec2<i32>(in.clip.xy);
    let depth = textureLoad(scene_depth, q, 0);
    let ndc = vec2<f32>(in.clip.x / size.x * 2.0 - 1.0, 1.0 - in.clip.y / size.y * 2.0);
    // Nothing drawn: a point far off along the ray.
    let h = rw.inv_view_proj * vec4<f32>(ndc, max(depth, 1e-6), 1.0);
    let p = h.xyz / h.w;
    // The scene's normal from the point's neighbours (the wet sheen), before any branch.
    let dpx = dpdx(p);
    let dpy = dpdy(p);
    let eye = frame.camera_pos.xyz;
    let to_p = p - eye;
    let t_scene = length(to_p);
    let dir = to_p / max(t_scene, 1e-6);
    let v = -dir;
    let n = rw.plane_normal.xyz;
    let o = rw.plane_point.xyz;
    let eye_h = dot(eye - o, n);
    let p_h = dot(p - o, n);
    let denom = dot(dir, n);
    var t_hit = -1.0;
    if abs(denom) > 1e-6 {
        let t = -eye_h / denom;
        if t > 0.0 && t < t_scene {
            t_hit = t;
        }
    }
    let sigma = dot(rw.extinction.rgb, vec3<f32>(1.0 / 3.0));
    let ambient = rw.light.rgb;
    let albedo = rw.albedo.rgb;
    let rough = rw.albedo.w;
    var rgb = vec3<f32>(0.0);
    var alpha = 0.0;
    if eye_h >= 0.0 {
        if t_hit > 0.0 {
            // The surface from above; under it the way to the scene point through water.
            let w = eye + dir * t_hit;
            let wn = surface_normal(w);
            let trans = exp(-sigma * (t_scene - t_hit));
            let body = (ambient + rw.light.w * lamps_at(w)) * albedo * (1.0 - trans);
            let f = water_fresnel(dot(wn, v), false);
            let mirror = ambient * 0.5;
            rgb = (1.0 - f) * body + f * mirror + lamps_specular(w, wn, v, rough, 0.02);
            alpha = 1.0 - (1.0 - f) * trans;
        } else if p_h < rw.plane_point.w && depth > 0.0 {
            // Wet just above the water: darker, with a sheen.
            let wet = 1.0 - clamp(p_h / max(rw.plane_point.w, 1e-3), 0.0, 1.0);
            var ng = normalize(cross(dpy, dpx));
            if dot(ng, v) < 0.0 {
                ng = -ng;
            }
            alpha = rw.viewport.w * wet * wet;
            rgb = lamps_specular(p, ng, v, 0.3, 0.04) * wet;
        }
    } else {
        // The eye under the water: fogged up to the surface or the scene point.
        let t_water = select(t_scene, t_hit, t_hit > 0.0);
        let trans = exp(-sigma * t_water);
        let body = (ambient + rw.light.w * lamps_at(eye + dir * (0.5 * t_water))) * albedo;
        rgb = body * (1.0 - trans);
        alpha = 1.0 - trans;
        if t_hit > 0.0 {
            let w = eye + dir * t_hit;
            let wn = -surface_normal(w);
            let f = water_fresnel(dot(wn, v), true);
            rgb += trans * (f * body + lamps_specular(w, -wn, -v, rough, 0.02) * (1.0 - f));
            alpha = 1.0 - trans * (1.0 - f);
        }
    }
    // A drop in front of everything else on the ray (above the water: the eye's side).
    let t_front = select(t_scene, t_hit, t_hit > 0.0);
    let drop = drop_hit(eye, dir, t_front);
    if drop.y > 0.5 {
        let c = eye + dir * drop.x;
        let shine = (ambient + rw.light.w * lamps_at(c)) * 0.4;
        rgb = rgb * 0.3 + shine;
        alpha = max(alpha, 0.7);
    }
    return vec4<f32>(rgb, alpha);
}
