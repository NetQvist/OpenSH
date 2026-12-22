// Effects pass (documentation/rendering/effects/README.md, "Effects"): particles as camera-facing
// billboards over the resolved HDR image. Group 0 (`frame`) comes from frame.wgsl, which
// the renderer prepends; DEPTH_TEXTURE_TYPE is replaced by the depth binding's type
// (multisampled or not).
//
// Per particle (src/effects/particles.rs, all CPU-made): centre and size, albedo and
// opacity, emitted radiance, sprite layer and rotation, the air's transmittance and
// in-scattering between the particle and the camera (the sky model, CPU), sun and sky
// visibility through its own group (self-shadow), forward-scattering strength and the
// occlusion share (1 = "over", 0 = additive).
//
// Shading: the sprite's alpha is the coverage, its grey the density detail; a sphere
// normal across the billboard gives the puff volume (wrapped Lambert); thin spray and mist
// scatter forward (Henyey-Greenstein, g = 0.6) and glow towards the sun; hot gas emits.
// Soft particles: the coverage fades over a distance before the scene behind (T. Lorach,
// "Soft Particles", NVIDIA 2007) and close to the camera.
//
// With motion vectors on (documentation/rendering/temporal.md, "Motion vectors"),
// `vs_motion`/`fs_motion` also write each particle's own motion where it owns the pixel
// (its coverage at least `motion.params.y`): this frame's unjittered position against the
// previous frame's, the particle moved back by its velocity over the time since then
// (`inscatter_soft.w`, `sheet.w`: src/effects/particles.rs, `pack_horizontal`); and the
// reactive mask, over-blended: a pixel a particle owns keeps a small share
// (`motion.params.z`), thin or faint ones and particles of unknown motion their coverage.

struct Effects {
    inv_view_proj: mat4x4<f32>,
    camera_right: vec4<f32>,
    camera_up: vec4<f32>,
    // x, y: output size (pixels), z: camera near distance; w: the frame's manual exposure,
    // negative when the auto-exposure (`exposure_state`) multiplies it.
    viewport: vec4<f32>,
};
@group(1) @binding(0) var<uniform> fx: Effects;
@group(1) @binding(1) var scene_depth: DEPTH_TEXTURE_TYPE;
@group(1) @binding(2) var sprites: texture_2d_array<f32>;
@group(1) @binding(3) var sprite_samp: sampler;
// Auto-exposure state (exposure.wgsl) as the frame before left it: x: EV, w: 1 once valid.
@group(1) @binding(4) var<uniform> exposure_state: vec4<f32>;

const HG_G: f32 = 0.6;
// First sprite layer of the hull sprays (src/effects/sprites.rs, HULL_LAYER; 9 procedural
// and 40 data effect layers before it).
const HULL_LAYER: f32 = 49.0;
// The surface mark's picture (src/effects/sprites.rs, MARK_LAYER; after the 24 hull sprays).
const MARK_LAYER: f32 = 73.0;
// The mark's white before the tone curve (*ours*: its colours come out about as stored).
const MARK_WHITE: f32 = 1.4;

struct Instance {
    @location(0) center_size: vec4<f32>,
    @location(1) albedo_opacity: vec4<f32>,
    @location(2) emissive_rotation: vec4<f32>,
    @location(3) through_layer: vec4<f32>,
    // rgb: in-scattering; a: the packed horizontal velocity (-1: unknown).
    @location(4) inscatter_soft: vec4<f32>,
    @location(5) light: vec4<f32>,
    // xyz: half-length vector of a stretched billboard (tracers, bombs, hull wash);
    // zero = round. w: how much it fades as the view turns along it (0 … 1).
    @location(6) streak: vec4<f32>,
    // xyz: half-height vector of a sheet fixed in the world (with `streak` as its
    // half-length; hull wash): nothing about it turns with the view; zero = facing the
    // camera. w: the vertical velocity (m/s).
    @location(7) sheet: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    // Position across the billboard in screen-aligned axes (-1 … 1), for the normal.
    @location(1) corner: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) albedo_opacity: vec4<f32>,
    @location(4) @interpolate(flat) emissive_size: vec4<f32>,
    @location(5) @interpolate(flat) through_layer: vec4<f32>,
    @location(6) @interpolate(flat) inscatter_soft: vec4<f32>,
    @location(7) @interpolate(flat) light: vec4<f32>,
    @location(8) @interpolate(flat) spray_fan: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: Instance) -> VsOut {
    return billboard(vi, inst);
}

fn billboard(vi: u32, inst: Instance) -> VsOut {
    // Triangle strip: (-1,-1), (1,-1), (-1,1), (1,1).
    let c = vec2<f32>(f32(vi & 1u) * 2.0 - 1.0, f32(vi >> 1u) * 2.0 - 1.0);
    let angle = inst.emissive_rotation.w;
    let cs = cos(angle);
    let sn = sin(angle);
    let rc = vec2<f32>(c.x * cs - c.y * sn, c.x * sn + c.y * cs);
    let size = inst.center_size.w;
    var world = inst.center_size.xyz
        + (fx.camera_right.xyz * rc.x + fx.camera_up.xyz * rc.y) * (0.5 * size);
    var corner = rc;
    var edge_fade = 1.0;
    var spray_fan = 0.0;
    if dot(inst.sheet.xyz, inst.sheet.xyz) > 0.0 {
        // A sheet fixed in the world, spanned by the half-length (`streak`, along `v`) and
        // the half-height (`sheet`, `u` from its base at -sheet to its top): it stays where
        // it is whatever the camera does (a view-facing quad turns about its centre, and a
        // heap whose base is on the waterline slid over the sea as the view changed). It
        // fades as the view turns edge-on to it.
        let axis = inst.streak.xyz;
        let rise = inst.sheet.xyz;
        let off = axis * c.y + rise * c.x;
        world = inst.center_size.xyz + off;
        let n = normalize(cross(axis, rise));
        let view = normalize(inst.center_size.xyz - frame.camera_pos.xyz);
        edge_fade = mix(1.0, smoothstep(0.08, 0.4, abs(dot(n, view))), inst.streak.w);
        let reach = max(max(length(axis), length(rise)), 1e-3);
        corner = clamp(
            vec2<f32>(dot(off, fx.camera_right.xyz), dot(off, fx.camera_up.xyz)) / reach,
            vec2<f32>(-1.0),
            vec2<f32>(1.0),
        );
    } else if dot(inst.streak.xyz, inst.streak.xyz) > 0.0 {
        // Stretched: along the axis by its half length, across it (facing the camera) by
        // half the size. A streak seen end-on shrinks to a round dot.
        let axis = inst.streak.xyz;
        let axis_len = length(axis);
        let view = normalize(inst.center_size.xyz - frame.camera_pos.xyz);
        var across = cross(axis / axis_len, view);
        // Sine of the angle between the axis and the line of sight (1: seen broadside).
        let side_on = length(across);
        if side_on > 1e-4 {
            across = across / side_on;
        } else {
            across = fx.camera_right.xyz;
        }
        // Compute the projected direction BEFORE flipping the texture's transverse
        // axis. Otherwise the minimum length correction can cancel the streak.
        let up = normalize(cross(view, across));
        // The sprite's u runs upwards across a stretched quad (white water heaped on the
        // sea keeps its dense edge down).
        if dot(across, fx.camera_up.xyz) < 0.0 {
            across = -across;
        }
        let extra = max(0.5 * size - axis_len * side_on, 0.0);
        let along = axis * c.y + up * (c.y * extra);
        world = inst.center_size.xyz + along + across * c.x * (0.5 * size);
        // Normal in the projected basis, independent of the streak's world size.
        let off = up * c.y + across * c.x;
        corner = vec2<f32>(
            dot(off, fx.camera_right.xyz),
            dot(off, fx.camera_up.xyz),
        );
        spray_fan = select(0.0, 1.0, abs(inst.through_layer.w - 1.0) < 0.5);
        corner = clamp(corner, vec2<f32>(-1.0), vec2<f32>(1.0));
        // Flat sheets fade as the view turns along them (w: how much; tracers keep 0).
        edge_fade = mix(1.0, smoothstep(0.15, 0.6, side_on), inst.streak.w);
    }
    var out: VsOut;
    out.clip = frame.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    out.corner = corner;
    out.uv = vec2<f32>(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5);
    out.albedo_opacity = vec4<f32>(inst.albedo_opacity.rgb, inst.albedo_opacity.a * edge_fade);
    out.emissive_size = vec4<f32>(inst.emissive_rotation.xyz, size);
    out.through_layer = inst.through_layer;
    out.inscatter_soft = inst.inscatter_soft;
    out.light = inst.light;
    out.spray_fan = spray_fan;
    return out;
}

// A shaded fragment: premultiplied radiance with the occlusion share as alpha, and the
// coverage (also of additive particles, whose alpha is 0).
struct Shaded {
    color: vec4<f32>,
    coverage: f32,
};

fn shade(in: VsOut) -> Shaded {
    let tex = textureSample(sprites, sprite_samp, in.uv, i32(in.through_layer.w + 0.5));
    let size = in.emissive_size.w;
    var a = tex.a * in.albedo_opacity.a;
    // Break up a stretched sheet of spray along its flight with the droplet
    // texture. Blend to mean coverage when the fibres become subpixel.
    let footprint = fwidth(in.uv);
    if in.spray_fan > 0.0 {
        let strands = textureSampleLevel(sprites, sprite_samp, in.uv, 5, 0.0).a;
        let resolved = 1.0 - smoothstep(0.025, 0.12, max(footprint.x, footprint.y));
        a *= mix(0.44, 0.25 + 1.6 * strands, resolved);
    }
    // A single hull bubble transmits the background through the middle.
    // Beyond sin(theta) = 1/n the gas interface reflects the water instead.
    // Filter the rim across a pixel and fall back to its area for tiny bubbles.
    let bubble = in.light.z < 0.0;
    let pixel = length(dpdx(in.corner));
    if bubble {
        let radius = length(in.corner);
        let half_px = clamp(0.5 * pixel, 0.01, 0.45);
        let critical = 1.0 / WATER_IOR;
        let rim = smoothstep(critical - half_px, critical + half_px, radius);
        let coverage = mix(0.045 + 0.955 * rim, 1.0 - critical * critical, smoothstep(0.22, 0.8, pixel));
        a *= coverage * (1.0 - smoothstep(1.0 - half_px, 1.0, radius));
    }

    // Soft against the scene behind (depth 0 = nothing drawn: the sky).
    let d_part = distance(in.world, frame.camera_pos.xyz);
    let depth = textureLoad(scene_depth, vec2<i32>(in.clip.xy), 0);
    if depth > 0.0 {
        let ndc = vec2<f32>(
            in.clip.x / fx.viewport.x * 2.0 - 1.0,
            1.0 - in.clip.y / fx.viewport.y * 2.0,
        );
        let p = fx.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
        let d_scene = distance(p.xyz / p.w, frame.camera_pos.xyz);
        a *= clamp((d_scene - d_part) / max(0.35 * size, 0.1), 0.0, 1.0);
    }
    // And close to the eye.
    a *= clamp((d_part - 2.0 * fx.viewport.z) / max(0.5 * size, 0.5), 0.0, 1.0);
    if a < 1e-4 {
        discard;
    }

    // Puff volume: a sphere normal across the billboard.
    let r2 = dot(in.corner, in.corner);
    let back = -frame.camera_forward.xyz;
    let n = normalize(
        fx.camera_right.xyz * in.corner.x + fx.camera_up.xyz * in.corner.y
            + back * (sqrt(max(1.0 - r2, 0.0)) + 0.05),
    );
    let l = frame.sun_dir.xyz;
    let wrap = clamp((dot(n, l) + 0.6) / 1.6, 0.0, 1.0);
    // Forward scattering of thin spray towards the sun (relative to isotropic).
    let view_dir = (in.world - frame.camera_pos.xyz) / max(d_part, 1e-3);
    let cos_vl = dot(view_dir, l);
    let hg = (1.0 - HG_G * HG_G) / pow(1.0 + HG_G * HG_G - 2.0 * HG_G * cos_vl, 1.5);
    let fwd = max(in.light.z, 0.0) * (1.0 - 0.5 * tex.a);
    let sun_term = mix(wrap, min(hg, 8.0) * 0.5, fwd);
    let e_sun = frame.sun_color.rgb * in.light.x * sun_term * wx_cloud_shadow(in.world, l);
    // Spray (sprite layer 1: white water, droplets scattering light many times over) takes
    // the sky's light from all round, not only from above its sphere normal: lit like the
    // sphere a camera-facing burst read grey beside the white foam on the sea under an
    // overcast sky.
    // (Layer 5, droplet streaks, likewise.)
    // (And the hull sprays' layers from HULL_LAYER on: the data's bow and stern spray.)
    let spray = select(0.0, 1.0, abs(in.through_layer.w - 1.0) < 0.5 || abs(in.through_layer.w - 5.0) < 0.5
        || in.through_layer.w > HULL_LAYER - 0.5);
    let e_sky = PI * frame.sky_color.rgb * in.light.y * mix(0.65 + 0.35 * n.y, 1.0, spray)
        + PI * frame.ground_color.rgb * 0.3 * max(-n.y, 0.0);
    let detail = 0.45 + tex.r;
    // White water takes the light's brightness and its own colour (the wake's hue from the
    // data, as the foam on the sea does, ocean.wgsl): lit by the sky's blue it stood
    // blue-white over cream foam.
    let e_all = e_sun + e_sky;
    let lit = in.albedo_opacity.rgb / PI * mix(e_all, vec3<f32>(luminance(e_all)), spray) * detail;
    let glow = in.emissive_size.rgb * (0.4 + tex.r);
    var radiance = lit + glow;
    if in.through_layer.w > MARK_LAYER - 0.5 {
        // The mark over a dived boat: its picture's own colours, unlit, so it reads the
        // same by day and by night. The exposure still to come is taken out; before the
        // meter's first frame it is as bright as a white card lying on the sea.
        let card = PI * frame.sky_color.rgb + frame.sun_color.rgb * max(l.y, 0.0);
        var white = luminance(card) / PI;
        if fx.viewport.w > 0.0 {
            white = MARK_WHITE / fx.viewport.w;
        } else if exposure_state.w > 0.5 {
            white = MARK_WHITE / max(-fx.viewport.w * exp2(exposure_state.x), 1e-9);
        }
        radiance = in.albedo_opacity.rgb * tex.rgb * white;
    }
    var rgb = radiance * in.through_layer.rgb + in.inscatter_soft.rgb;
    if frame.water.y > 0.5 && in.world.y < frame.water.z {
        // Under the sea (bubbles, a blast's flash): daylight dimmed by the water above
        // (its own glow is not daylight), the water's fog and near veil towards an eye below
        // the surface, as on the hulls and the sea bed (frame.wgsl, "Water"): with the fog
        // alone close bubbles kept their full daylight and stood out white against the
        // veiled hull behind them.
        var daylight = lit;
        if bubble {
            // Reflect the bright overhead window on the upper arc. The
            // lower rim looks into darker water. Average unresolved arcs.
            let reflected = reflect(view_dir, n);
            let window = smoothstep(0.48, 0.84, reflected.y);
            let gain = mix(0.055, 0.65, window);
            daylight *= mix(gain, 0.18, smoothstep(0.22, 0.8, pixel));
        }
        rgb = daylight * water_light(water_depth(in.world.y)) + glow;
        if eye_underwater(view_dir) {
            rgb = water_veil(rgb, view_dir, d_part);
        }
    }
    if eye_underwater(view_dir) {
        // Particles above the sea's mean level (spray off the crests) are air-side: from
        // below, their part under a crest stood in front of the surface in full daylight, a
        // sharp white half-disc cut by the wave; the surface hides the rest.
        if frame.water.y > 0.5 && in.world.y >= frame.water.z {
            return Shaded(vec4<f32>(0.0), 0.0);
        }
        return Shaded(vec4<f32>(rgb * a, a * in.light.w), a);
    }
    // Weather fog between the particle and the eye (weather.wgsl).
    return Shaded(vec4<f32>(wx_fog_premultiplied(rgb * a, a, in.world), a * in.light.w), a);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return shade(in).color;
}

// The particles' own motion (with motion vectors on).
struct Motion {
    // This frame's render space → its unjittered clip space.
    current: mat4x4<f32>,
    // This frame's unjittered clip space → the previous frame's, for points fixed in the
    // world (the render origin's move included).
    reproject: mat4x4<f32>,
    // x: seconds since the view's previous frame (0: no own motion); y: the coverage from
    // which a particle owns its pixel (writes its motion); z: the reactive mask of an owned
    // pixel.
    params: vec4<f32>,
};
@group(2) @binding(0) var<uniform> motion: Motion;

struct MotionVsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) corner: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) albedo_opacity: vec4<f32>,
    @location(4) @interpolate(flat) emissive_size: vec4<f32>,
    @location(5) @interpolate(flat) through_layer: vec4<f32>,
    @location(6) @interpolate(flat) inscatter_soft: vec4<f32>,
    @location(7) @interpolate(flat) light: vec4<f32>,
    // The corner in this frame's unjittered clip space and in the previous frame's.
    @location(8) current: vec4<f32>,
    @location(9) previous: vec4<f32>,
    // 1: the particle's motion is known.
    @location(10) @interpolate(flat) known: f32,
    @location(11) @interpolate(flat) spray_fan: f32,
};

@vertex
fn vs_motion(@builtin(vertex_index) vi: u32, inst: Instance) -> MotionVsOut {
    let b = billboard(vi, inst);
    var velocity = vec3<f32>(0.0);
    var known = 0.0;
    let h = inst.inscatter_soft.w;
    if h >= 0.0 {
        // x · 4096 + z, each 12 bits of 1/16 m/s about 2048 (exact in an f32).
        let x = floor(h / 4096.0);
        let z = h - x * 4096.0;
        velocity = vec3<f32>((x - 2048.0) / 16.0, inst.sheet.w, (z - 2048.0) / 16.0);
        known = 1.0;
    }
    let current = motion.current * vec4<f32>(b.world, 1.0);
    let before = b.world - velocity * motion.params.x;
    return MotionVsOut(
        b.clip,
        b.world,
        b.corner,
        b.uv,
        b.albedo_opacity,
        b.emissive_size,
        b.through_layer,
        b.inscatter_soft,
        b.light,
        current,
        motion.reproject * (motion.current * vec4<f32>(before, 1.0)),
        known,
        b.spray_fan,
    );
}

fn uv_of_clip(c: vec4<f32>) -> vec2<f32> {
    let ndc = c.xy / c.w;
    return vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
}

// The colour, the temporal mask's g (the reactive mask, over-blended: rgb · 1 + dst · (1 −
// a)) and the motion vectors (rg: motion, b: depth, a: 1; blended by a, which is 1 where the
// particle owns the pixel and 0 elsewhere, so a faint particle leaves what is behind it).
struct MotionOut {
    @location(0) color: vec4<f32>,
    @location(1) mask: vec4<f32>,
    @location(2) motion: vec4<f32>,
};

@fragment
fn fs_motion(in: MotionVsOut) -> MotionOut {
    let s = shade(VsOut(
        in.clip,
        in.world,
        in.corner,
        in.uv,
        in.albedo_opacity,
        in.emissive_size,
        in.through_layer,
        in.inscatter_soft,
        in.light,
        in.spray_fan,
    ));
    let own = in.known > 0.5 && s.coverage >= motion.params.y;
    var mv = vec2<f32>(0.0);
    if in.previous.w > 1e-6 && in.current.w > 1e-6 {
        mv = uv_of_clip(in.current) - uv_of_clip(in.previous);
    }
    let w = select(0.0, 1.0, own);
    let reactive = select(s.coverage, motion.params.z, own);
    return MotionOut(
        s.color,
        vec4<f32>(0.0, reactive, 0.0, select(s.coverage, 1.0, own)),
        vec4<f32>(mv, in.clip.z, w),
    );
}
