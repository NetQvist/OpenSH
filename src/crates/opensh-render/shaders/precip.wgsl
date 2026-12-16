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

// One lightning sprite (src/storm.rs `FlashSpriteRaw`).
struct FlashSprite {
    // xyz: the point the sprite's pivot stands at (render frame); w: texture layer.
    center: vec4<f32>,
    // x, y: half width and half height (m); z, w: the pivot (u, v from the top left).
    size: vec4<f32>,
    // rgb: radiance at full texture; w: bits: 1 flat (facing up; else upright and facing
    // the camera), 2 the texture blended by its alpha (else added by its colour), 4 on the
    // cloud deck's base (lit where the deck is).
    radiance: vec4<f32>,
};

// The storm's draws (src/storm.rs `StormUniforms`).
struct Storm {
    // x: lightning sprites, y: rain splash instances, z: splash strength, w: unused.
    counts: vec4<f32>,
    sprites: array<FlashSprite, 16>,
};
@group(1) @binding(2) var<uniform> storm: Storm;
@group(1) @binding(3) var flash_tex: texture_2d_array<f32>;
@group(1) @binding(4) var flash_samp: sampler;

// Box edge (m) around the camera holding the drops and the flakes. *Guess*: streaks
// farther away are too thin to see; the fog stands in for them.
const RAIN_BOX: f32 = 24.0;
const SNOW_BOX: f32 = 16.0;
// Exposure time a rain streak stands for (s): a drop at 7 m/s draws about 0.2 m, a
// streak of a few per cent of the picture's height at a few metres (*fit to the
// observation*: the original's rain is many short thin streaks,
// notes/observed/presentation/daylight.md, "Rain streaks").
const STREAK_TIME: f32 = 0.03;
// Light-wind drift scale (m/s). In stronger winds the response depends on drop speed.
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
        // Faster, heavier drops follow the air less closely. Keep the
        // response fixed per drop so advancing time never changes its path.
        let speed = length(w.wind.xz);
        let exposure = smoothstep(6.0, 15.0, speed);
        let response = mix(speed / RAIN_SLANT_WIND, 0.8 - 0.3 * r2.x, exposure);
        let drift = w.wind.xz * response;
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

// ---- Rain splashes on decks (documentation/rendering/storm.md, "Rain splashes") ------
//
// Instance i is a splash that comes back every SPLASH_PERIOD seconds at a new hashed point
// of the picture; the vertex stage reads the scene depth there and keeps the splash only
// on a near, upward-facing surface (a deck, a tower's top, a ship's deck nearby, the sea).
// A crown that widens and fades over SPLASH_LIFE, lit like the drops. *Our choice*: the
// data has no rain splash; sizes and times are those of real drops.

const SPLASH_PERIOD: f32 = 0.35;
const SPLASH_LIFE: f32 = 0.12;
// Nearest and farthest splash (m; nearer ones fade in over the next 2 m) and its width at
// full size (m).
const SPLASH_NEAR: f32 = 3.0;
const SPLASH_FAR: f32 = 25.0;
const SPLASH_SIZE: f32 = 0.10;
// Widest splash on screen (pixels).
const SPLASH_MAX_PX: f32 = 24.0;
// Brightness over the rain streaks' (a crown covers more of its quad than a streak).
const SPLASH_GAIN: f32 = 0.5;

struct SplashOut {
    @builtin(position) clip: vec4<f32>,
    // x: across (-1 … 1), y: up (0 … 1).
    @location(0) uv: vec2<f32>,
    // x: age share (0 … 1), y: distance from the camera, z: coverage of the real size.
    @location(1) @interpolate(flat) params: vec4<f32>,
};

fn scene_point(pixel: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(px.viewport.xy) - vec2<i32>(1);
    let q = clamp(pixel, vec2<i32>(0), size);
    let depth = textureLoad(scene_depth, q, 0);
    let ndc = vec2<f32>(
        (f32(q.x) + 0.5) / px.viewport.x * 2.0 - 1.0,
        1.0 - (f32(q.y) + 0.5) / px.viewport.y * 2.0,
    );
    let p = px.inv_view_proj * vec4<f32>(ndc, max(depth, 1e-7), 1.0);
    return vec4<f32>(p.xyz / p.w, depth);
}

@vertex
fn vs_splash(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> SplashOut {
    var out: SplashOut;
    out.clip = vec4<f32>(0.0);
    out.uv = vec2<f32>(0.0);
    out.params = vec4<f32>(0.0);
    let t = frame.weather.precip.w;
    let phase = wx_hash(vec3<u32>(ii, 29u, 7u)).x;
    let cycle_f = floor(t / SPLASH_PERIOD + phase);
    let age = (t / SPLASH_PERIOD + phase - cycle_f) * SPLASH_PERIOD;
    if age > SPLASH_LIFE {
        return out;
    }
    let cycle = u32(i32(cycle_f) & 0x7fffffff);
    let r = wx_hash(vec3<u32>(ii, cycle, 41u));
    let pixel = vec2<i32>(r.xy * px.viewport.xy);
    let p = scene_point(pixel);
    // The sky (depth 0) or too far.
    if p.w <= 0.0 {
        return out;
    }
    let cam = frame.camera_pos.xyz;
    let dist = distance(p.xyz, cam);
    if dist > SPLASH_FAR || dist < SPLASH_NEAR {
        return out;
    }
    // Upward-facing: the surface's normal from the neighbouring depths.
    let px1 = scene_point(pixel + vec2<i32>(2, 0)).xyz;
    let py1 = scene_point(pixel + vec2<i32>(0, 2)).xyz;
    let n = normalize(cross(px1 - p.xyz, py1 - p.xyz));
    if abs(n.y) < 0.7 {
        return out;
    }
    let share = age / SPLASH_LIFE;
    let width = SPLASH_SIZE * (0.6 + 0.8 * r.z) * (0.4 + 0.6 * share);
    let height = width * (0.7 + 0.6 * r.w) * (1.0 - 0.4 * share);
    let to_cam = cam - p.xyz;
    var right = normalize(vec3<f32>(to_cam.z, 0.0, -to_cam.x));
    if length(to_cam.xz) < 1e-3 {
        right = vec3<f32>(1.0, 0.0, 0.0);
    }
    let side = f32(vi & 1u) * 2.0 - 1.0;
    let up = f32(vi >> 1u);
    // At least a pixel and a half wide (coverage keeps the brightness).
    let focal = px.viewport.w;
    let real_px = width * focal / max(dist, 1e-3);
    if real_px > SPLASH_MAX_PX {
        return out;
    }
    let grow = max(1.5 / max(real_px, 1e-4), 1.0);
    let pos = p.xyz + right * (side * 0.5 * width * grow) + vec3<f32>(0.0, up * height * grow + 0.01, 0.0);
    out.clip = frame.view_proj * vec4<f32>(pos, 1.0);
    out.uv = vec2<f32>(side, up);
    let near = smoothstep(SPLASH_NEAR, SPLASH_NEAR + 2.0, dist);
    out.params = vec4<f32>(share, dist, near / (grow * grow), 0.0);
    return out;
}

fn shade_splash(in: SplashOut) -> vec4<f32> {
    if eye_underwater(frame.camera_forward.xyz) {
        discard;
    }
    // A crown: a ring's rim seen from the side (bright at both ends and the base), thin
    // streaks of spray thrown up from it; all fading as it widens.
    let x = in.uv.x;
    let y = in.uv.y;
    let ax = abs(x) - 0.7;
    let rim = exp(-ax * ax / 0.03) * (1.0 - y) * (1.0 - y);
    let base = (1.0 - smoothstep(0.0, 0.2, y)) * (1.0 - x * x) * 0.5;
    let shape = clamp(max(rim, base), 0.0, 1.0);
    let fade = (1.0 - in.params.x) * (1.0 - smoothstep(0.6 * SPLASH_FAR, SPLASH_FAR, in.params.y));
    let a = RAIN_ALPHA * shape * fade * in.params.z * storm.counts.z;
    if a < 1e-4 {
        discard;
    }
    let night = smoothstep(0.0, 1.0, clamp(-frame.sun_dir.y / 0.2079, 0.0, 1.0));
    let radiance = SPLASH_GAIN * (1.6 + RAIN_NIGHT_GAIN * night) * frame.sky_color.rgb;
    return vec4<f32>(radiance * a, a);
}

@fragment
fn fs_splash(in: SplashOut) -> @location(0) vec4<f32> {
    return shade_splash(in);
}

@fragment
fn fs_splash_reactive(in: SplashOut) -> ReactiveOut {
    let c = shade_splash(in);
    return ReactiveOut(c, vec4<f32>(0.0, c.a, 0.0, 0.0));
}

// ---- Lightning (documentation/rendering/storm.md, "Lightning") -----------------------
//
// The flash's sprites from the data (the bolt, the glows on the clouds and the sea) as
// quads around their pivot: upright ones turned to face the camera about the vertical,
// flat ones lying level. Added to the picture (premultiplied, alpha 0), seen through the
// fog, hidden by the scene in front. The glows are light on the cloud base and the sea:
// soft-edged, the cloud glow only where the deck is and as dense as its texture there.

// The share of the fog's depth the lightning's sprites are seen through. *Our choice*:
// the flash, far brighter than the scene, still shows through the rain's haze (the deck at
// the strike, 1.2-1.8 km off, lies beyond the storm's fog and would hide its own glow).
const FLASH_FOG_SHARE: f32 = 0.5;
// The glows' soft rim: the texture faded out from this share of the sprite's radius to its
// edge. *Our choice*: the data's glow textures reach their rim with a few per cent alpha,
// which still showed as an outline against the night.
const FLASH_GLOW_RIM: f32 = 0.35;
// Mip level the cloud glow reads the deck at (a wide soft light, not the deck's detail).
// *Our choice*.
const FLASH_GLOW_DECK_LOD: f32 = 3.0;

struct FlashOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // rgb: radiance; w: texture layer.
    @location(1) @interpolate(flat) radiance: vec4<f32>,
    // x: distance from the camera; y: 1 = blended by the texture's alpha; z: 1 = flat (a
    // glow); w: 1 = on the cloud deck.
    @location(2) @interpolate(flat) params: vec4<f32>,
    @location(3) world: vec3<f32>,
};

@vertex
fn vs_flash(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> FlashOut {
    let s = storm.sprites[ii];
    let u = f32(vi & 1u);
    let v = 1.0 - f32(vi >> 1u);
    let mode = u32(s.radiance.w + 0.5);
    let flat_quad = (mode & 1u) != 0u;
    let cam = frame.camera_pos.xyz;
    var right: vec3<f32>;
    var up: vec3<f32>;
    if flat_quad {
        right = vec3<f32>(1.0, 0.0, 0.0);
        up = vec3<f32>(0.0, 0.0, -1.0);
    } else {
        let to_cam = cam - s.center.xyz;
        right = normalize(vec3<f32>(to_cam.z, 0.0, -to_cam.x) + vec3<f32>(1e-6, 0.0, 0.0));
        up = vec3<f32>(0.0, 1.0, 0.0);
    }
    let pos = s.center.xyz
        + right * ((u - s.size.z) * 2.0 * s.size.x)
        + up * ((s.size.w - v) * 2.0 * s.size.y);
    var out: FlashOut;
    out.clip = frame.view_proj * vec4<f32>(pos, 1.0);
    out.uv = vec2<f32>(u, v);
    out.radiance = vec4<f32>(s.radiance.rgb, s.center.w);
    out.params = vec4<f32>(
        distance(pos, cam),
        select(0.0, 1.0, (mode & 2u) != 0u),
        select(0.0, 1.0, flat_quad),
        select(0.0, 1.0, (mode & 4u) != 0u),
    );
    out.world = pos;
    return out;
}

fn shade_flash(in: FlashOut) -> vec4<f32> {
    if eye_underwater(frame.camera_forward.xyz) {
        discard;
    }
    let dist = distance(in.world, frame.camera_pos.xyz);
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
    let t = textureSample(flash_tex, flash_samp, in.uv, i32(in.radiance.w + 0.5));
    // Added sprites by their colour (black is nothing), blended ones by colour × alpha.
    var level = select(t.rgb, t.rgb * t.a, in.params.y > 0.5);
    let glow = in.params.z > 0.5;
    if glow {
        let r = length(in.uv - vec2<f32>(0.5)) * 2.0;
        level *= 1.0 - smoothstep(FLASH_GLOW_RIM, 1.0, r);
    }
    if in.params.w > 0.5 {
        // Light on the cloud base: none without a deck, else as the deck's density and
        // detail there (the deck's own shading, `wx_cloud_shade`).
        if !wx_on() || frame.weather.cloud_map.w < 0.5 {
            discard;
        }
        let cd = wx_cloud_level(in.world.xz, FLASH_GLOW_DECK_LOD);
        level *= cd.x * (0.7 + 0.6 * cd.y);
    }
    let dir = (in.world - frame.camera_pos.xyz) / max(dist, 1e-3);
    var through = 1.0;
    if wx_on() {
        through = exp(-FLASH_FOG_SHARE * wx_fog_depth(dir, dist));
    }
    let c = in.radiance.rgb * level * through;
    if max(c.r, max(c.g, c.b)) <= 0.0 {
        discard;
    }
    return vec4<f32>(c, 0.0);
}

@fragment
fn fs_flash(in: FlashOut) -> @location(0) vec4<f32> {
    return shade_flash(in);
}

@fragment
fn fs_flash_reactive(in: FlashOut) -> ReactiveOut {
    let c = shade_flash(in);
    return ReactiveOut(c, vec4<f32>(0.0, min(max(c.r, max(c.g, c.b)), 1.0), 0.0, 0.0));
}
