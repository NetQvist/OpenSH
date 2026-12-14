// Precipitation pass (documentation/rendering/weather.md, "Weather and night"): rain streaks and
// snow flakes around the camera, over the resolved HDR image after the effects. Group 0
// (`frame`, weather) comes from frame.wgsl and weather.wgsl, which the renderer prepends;
// DEPTH_TEXTURE_TYPE is replaced by the depth binding's type.
//
// No vertex buffers: instance i is a drop with hashed start position in a box that
// wraps around the camera (so drops stay put in the world as the camera moves), falling
// and drifting with the wind on the weather clock. Rain is a streak along its velocity
// over a short exposure time (motion blur, as the observed slanted streaks); snow a soft
// round flake that sways. Each is at least about a pixel wide, its opacity scaled by
// the coverage it really has, so thin streaks do not alias. Hidden behind the scene by
// the depth buffer (as the effects' soft particles).

struct Precip {
    inv_view_proj: mat4x4<f32>,
    camera_right: vec4<f32>,
    camera_up: vec4<f32>,
    // x, y: output size (pixels), z: camera near distance, w: focal length (pixels).
    viewport: vec4<f32>,
};
@group(1) @binding(0) var<uniform> px: Precip;
@group(1) @binding(1) var scene_depth: DEPTH_TEXTURE_TYPE;

// Box edge (m) around the camera holding the drops and the flakes. *Guess*: streaks
// farther away are too thin to see; the fog stands in for them.
const RAIN_BOX: f32 = 24.0;
const SNOW_BOX: f32 = 16.0;
// Exposure time a rain streak stands for (s): a drop at 7 m/s draws about 0.2 m, a
// streak of a few per cent of the picture's height at a few metres (*fit to the
// observation*: the original's rain is many short thin streaks,
// notes/observed/presentation/daylight.md, "Rain streaks").
const STREAK_TIME: f32 = 0.03;
// Drift of the drops with the wind: the horizontal speed is wind × |wind| / this (m/s).
// *Fit to the observation*: near-vertical streaks at 3 m/s, about 35° from the vertical in
// the 15 m/s storm (5 m/s across a 7 m/s fall).
const RAIN_SLANT_WIND: f32 = 45.0;
// Distance (m) from the eye over which streaks fade in: nearer ones would draw as long
// strokes across the picture.
const RAIN_NEAR: vec2<f32> = vec2<f32>(1.5, 4.0);
// Drop width and flake diameter (m). Physics: drops of 1-4 mm, flakes of 1-2 cm.
const DROP_WIDTH: f32 = 0.003;
const FLAKE_SIZE: f32 = 0.02;
// Opacity of a rain streak's core and its brightness over the sky's at night (sun 12°
// and more below the horizon). *Fit to the observation*: by day the original's streaks are
// about 20 levels over a grey sky (sRGB 94), at night about 40 over a black one
// (notes/observed/presentation/daylight.md, "Rain streaks"); the drops stand in for the
// dark-adapted eye catching every glint.
const RAIN_ALPHA: f32 = 0.5;
const RAIN_NIGHT_GAIN: f32 = 16.0;
// Least width drawn (pixels).
const MIN_WIDTH: f32 = 1.2;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    // x: across (-1 … 1), y: along, tail 0 … head 1 (with the half-pixel ends outside).
    @location(0) uv: vec2<f32>,
    // x: coverage of the real drop in the drawn width, y: distance from the camera.
    @location(1) @interpolate(flat) params: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VsOut {
    let w = frame.weather;
    let snow = w.precip.x > 1.5;
    let r = wx_hash(vec3<u32>(ii, 17u, 3u));
    let r2 = wx_hash(vec3<u32>(ii, 91u, 5u));
    let box_size = select(RAIN_BOX, SNOW_BOX, snow);
    let t = w.precip.w;
    // Fall speeds (physics): rain drops 5-9 m/s, snow flakes about 1 m/s.
    var vel: vec3<f32>;
    if snow {
        vel = vec3<f32>(w.wind.x * 0.7, -(0.7 + 0.6 * r2.x), w.wind.z * 0.7);
    } else {
        let drift = w.wind.xz * (length(w.wind.xz) / RAIN_SLANT_WIND);
        vel = vec3<f32>(drift.x, -(5.5 + 3.5 * r2.x), drift.y);
    }
    var p = r.xyz * box_size + vel * t;
    if snow {
        let phase = r2.zw * 6.2831853;
        p += vec3<f32>(sin(t * (1.1 + r2.y) + phase.x), 0.0, cos(t * (0.9 + r2.y) + phase.y)) * 0.3;
    }
    let cam = frame.camera_pos.xyz;
    let rel = (fract((p - cam) / box_size) - 0.5) * box_size;
    let head = cam + rel;
    var tail = head;
    if !snow {
        tail = head - vel * STREAK_TIME;
    }
    var out: VsOut;
    out.clip = vec4<f32>(0.0);
    out.uv = vec2<f32>(0.0);
    out.params = vec4<f32>(0.0);
    let ch = frame.view_proj * vec4<f32>(head, 1.0);
    let ct = frame.view_proj * vec4<f32>(tail, 1.0);
    let near = 2.0 * px.viewport.z;
    if ch.w < near || ct.w < near {
        // Behind or at the eye: a degenerate triangle.
        return out;
    }
    let half_vp = px.viewport.xy * 0.5;
    let ph = ch.xy / ch.w * half_vp;
    let pt = ct.xy / ct.w * half_vp;
    let along = ph - pt;
    let len = length(along);
    var dir = vec2<f32>(0.0, 1.0);
    if len > 1e-3 {
        dir = along / len;
    }
    let perp = vec2<f32>(-dir.y, dir.x);
    let size = select(DROP_WIDTH, FLAKE_SIZE, snow);
    let real = size * px.viewport.w / ch.w;
    let width = max(real, MIN_WIDTH);
    // Corners: end 0 = tail, 1 = head; side -1 / +1. The quad reaches half a width past
    // both ends (round ends, and a flake's square).
    let end = f32(vi >> 1u);
    let side = f32(vi & 1u) * 2.0 - 1.0;
    let c = mix(ct, ch, end);
    let pos = mix(pt, ph, end) + perp * (side * 0.5 * width) + dir * ((end * 2.0 - 1.0) * 0.5 * width);
    out.clip = vec4<f32>(pos / half_vp * c.w, c.z, c.w);
    let pad = 0.5 * width / max(len + width, 1e-3);
    out.uv = vec2<f32>(side, mix(-pad, 1.0 + pad, end));
    out.params = vec4<f32>(real / width, length(rel), box_size, len);
    return out;
}

// Premultiplied radiance and coverage.
fn shade(in: VsOut) -> vec4<f32> {
    let dist = in.params.y;
    // Hidden by the scene in front (depth 0 = the sky).
    let depth = textureLoad(scene_depth, vec2<i32>(in.clip.xy), 0);
    if depth > 0.0 {
        let ndc = vec2<f32>(
            in.clip.x / px.viewport.x * 2.0 - 1.0,
            1.0 - in.clip.y / px.viewport.y * 2.0,
        );
        let p = px.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
        if distance(p.xyz / p.w, frame.camera_pos.xyz) < dist {
            discard;
        }
    }
    // No rain under water.
    if eye_underwater(frame.camera_forward.xyz) {
        discard;
    }
    let w = frame.weather;
    let snow = w.precip.x > 1.5;
    // Fade in from the eye and out towards the box's edge.
    let box_half = 0.5 * in.params.z;
    let near = select(RAIN_NEAR, vec2<f32>(0.25, 1.2), snow);
    let fade = smoothstep(near.x, near.y, dist) * (1.0 - smoothstep(0.7 * box_half, box_half, dist));
    var shape: f32;
    var alpha: f32;
    var radiance: vec3<f32>;
    let sun_e = frame.sun_color.rgb * max(frame.sun_dir.y, 0.0) * w.cloud_map2.z;
    if snow {
        // A round flake: the distance to the centre of the (square) quad.
        let q = vec2<f32>(in.uv.x, in.uv.y * 2.0 - 1.0);
        shape = clamp(1.0 - dot(q, q), 0.0, 1.0);
        alpha = 0.85;
        radiance = 0.85 / WX_PI * (sun_e + WX_PI * frame.sky_color.rgb);
    } else {
        // A streak: thicker in the middle across, tapering at both ends.
        let across = 1.0 - in.uv.x * in.uv.x;
        let ends = smoothstep(-0.05, 0.25, in.uv.y) * (1.0 - smoothstep(0.75, 1.05, in.uv.y));
        shape = across * ends;
        alpha = RAIN_ALPHA;
        // Drops show the bright sky above them (refraction and reflection), more than the
        // mean ambient, and a little of the sun; at night much more (RAIN_NIGHT_GAIN).
        let night = smoothstep(0.0, 1.0, clamp(-frame.sun_dir.y / 0.2079, 0.0, 1.0));
        radiance = (1.6 + RAIN_NIGHT_GAIN * night) * frame.sky_color.rgb + 0.02 * sun_e;
    }
    let a = alpha * shape * fade * in.params.x;
    if a < 1e-4 {
        discard;
    }
    return vec4<f32>(radiance * a, a);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return shade(in);
}

// Under temporal anti-aliasing: the coverage also into the temporal mask's g (the reactive
// mask, documentation/rendering/temporal.md), where the history counts less.
struct ReactiveOut {
    @location(0) color: vec4<f32>,
    @location(1) mask: vec4<f32>,
};

@fragment
fn fs_reactive(in: VsOut) -> ReactiveOut {
    let c = shade(in);
    return ReactiveOut(c, vec4<f32>(0.0, c.a, 0.0, 0.0));
}
