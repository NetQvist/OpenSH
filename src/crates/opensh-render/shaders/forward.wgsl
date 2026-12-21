// Forward pass: lit, textured meshes into the HDR target (documentation/rendering/README.md).
//
// Shading v1: Lambert diffuse + GGX specular (Smith height-correlated visibility, Schlick
// Fresnel) from one directional sun, shadowed by cascaded shadow maps (3x3 PCF), plus a
// hemispheric ambient term for diffuse and a matching rough environment estimate for
// specular. Light maps multiply the diffuse part.
//
// Weather (weather.wgsl): the cloud deck's shadow on the sun, moonlight (diffuse), wet
// surfaces (darker, glossier) and the fog towards the camera.

// 0 = opaque, 1 = mask (alpha test), 2 = blend (premultiplied output).
override ALPHA_MODE: u32 = 0u;
// Mask only: the pipeline uses alpha-to-coverage (MSAA), so output a sharpened alpha instead
// of discarding, which anti-aliases cut-out edges.
override ALPHA_TO_COVERAGE: bool = false;
// The reflection pass (src/pass/reflection.rs, documentation/rendering/reflections.md): the
// view mirrored at sea level; geometry below the mean sea surface (frame.water.z) is cut
// away and the fog is left to the sea's shading, which fogs the reflected path.
override REFLECTION: bool = false;

// Group 0 (`frame`, shadow map, `sun_shadow`) comes from frame.wgsl, prepended by the
// renderer.

struct Material {
    base_color: vec4<f32>,
    // x: roughness, y: metallic, z: alpha cutoff, w: 0 none, 1 baked,
    // 2 crew fabric/gear normal, 3 head normal.
    params: vec4<f32>,
    // rgb: emissive colour (times the base colour, unlit; tinted by frame.interior[0]
    // unless w is 1: an indicator bulb's own colour).
    emissive: vec4<f32>,
    // UV scale (xy) and offset (zw) of the base texture and the light map: an animated
    // texture's tile (src/texanim.rs), the identity otherwise.
    uv0: vec4<f32>,
    uv1: vec4<f32>,
    // The data's `Caustics` placement (ScaleX, ScaleY, ScaleZ, OffsetY) and the caustics
    // picture's frame as a tile transform (scale xy, offset zw; all zero: no caustics).
    caustics: vec4<f32>,
    caustic_tile: vec4<f32>,
    // Lit windows (`CityLights`, src/import.rs; documentation/rendering/state-materials.md):
    // x the daylight level at which they are fully on, y the level from which they are
    // off, z 1: the light map is the windows' picture, added as a glow, not multiplied.
    city: vec4<f32>,
};
@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var base_tex: texture_2d<f32>;
@group(1) @binding(2) var base_samp: sampler;
@group(1) @binding(3) var light_tex: texture_2d<f32>;
@group(1) @binding(4) var light_samp: sampler;

struct VsIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv0: vec2<f32>,
    @location(3) uv1: vec2<f32>,
    // Per instance: model matrix columns and normal matrix columns.
    @location(4) m0: vec4<f32>,
    @location(5) m1: vec4<f32>,
    @location(6) m2: vec4<f32>,
    @location(7) m3: vec4<f32>,
    @location(8) n0: vec4<f32>,
    @location(9) n1: vec4<f32>,
    @location(10) n2: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv0: vec2<f32>,
    @location(3) uv1: vec2<f32>,
    // The vertex in the drawing node's own frame (the caustics' placement).
    @location(4) local_pos: vec3<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    let model = mat4x4<f32>(in.m0, in.m1, in.m2, in.m3);
    let normal_matrix = mat3x3<f32>(in.n0.xyz, in.n1.xyz, in.n2.xyz);
    let world = model * vec4<f32>(in.position, 1.0);
    var out: VsOut;
    out.clip = frame.view_proj * world;
    out.world_pos = world.xyz;
    out.normal = normal_matrix * in.normal;
    out.uv0 = in.uv0 * material.uv0.xy + material.uv0.zw;
    out.uv1 = in.uv1 * material.uv1.xy + material.uv1.zw;
    out.local_pos = in.position;
    return out;
}

fn f_schlick(f0: vec3<f32>, cos_theta: f32) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - min(cos_theta, 1.0), 5.0);
}

// Cosine of Snell's window's half-angle seen from the water (sin = 1 / WATER_IOR).
const SNELL_COS: f32 = 0.666;

// How far a point is inside the water volume: 0 at and above the mean sea level, 1 from
// 0.6 m below it (documentation/rendering/under-water/water-volume.md, "Under water"; surfaces-and-caustics.md, "Surfaces under water").
fn underwater_weight(y: f32) -> f32 {
    if frame.water.y < 0.5 {
        return 0.0;
    }
    return smoothstep(0.0, 0.6, water_depth(y));
}

// The light arriving from direction `dir` at a point just under the surface (the depth
// falloff is applied with the rest of the lighting): the sky inside Snell's window, the
// water's own glow outside it (below, and the total internal reflection of that glow
// above the window's edge). Replaces the above-water sky/ground hemisphere there.
fn water_environment(dir_y: f32, dir: vec3<f32>) -> vec3<f32> {
    let down = normalize(vec3<f32>(dir.x, -max(abs(dir_y), 0.05), dir.z));
    let glow = water_glow(down);
    let window = smoothstep(SNELL_COS - 0.06, SNELL_COS + 0.06, dir_y);
    return mix(glow, frame.sky_color.rgb, window);
}

// The share of the light of a uniformly bright Snell's window (a cone of half-angle α
// round the zenith, cos α = SNELL_COS) that falls on a surface whose normal has up
// component `n_y`, as a fraction of a whole hemisphere of that brightness: sin²α facing
// up, (α − sin α cos α) / π facing sideways (about a fifth of the upward value), nothing
// facing more than 90° + α from the zenith. The cap is partly below the surface's horizon
// in between (the horizon-clipped sphere-light form, Snyder 1996).
fn window_share(n_y: f32) -> f32 {
    let sin2a = 1.0 - SNELL_COS * SNELL_COS;
    let sin_a = sqrt(sin2a);
    let cos_b = clamp(n_y, -1.0, 1.0);
    if cos_b >= sin_a {
        return cos_b * sin2a;
    }
    if cos_b <= -sin_a {
        return 0.0;
    }
    let sin_b = sqrt(max(1.0 - cos_b * cos_b, 1e-6));
    let x = SNELL_COS / sin_a;
    let y = clamp(-x * cos_b / sin_b, -1.0, 1.0);
    let s = sqrt(max(1.0 - y * y, 0.0));
    return max((cos_b * acos(y) - x * sin_b * s) * sin2a / PI + atan(sin_b * s / x) / PI, 0.0);
}

// Share of the transmitted sun retained in the direct beam (our fit).
const WATER_SUN_DIRECT: f32 = 0.3;

// Diffuse light under water by the normal's up component: the window's sky (it carries
// the whole sky's light, so a surface facing up gets the sky's light) and the water's glow
// from every other direction (below, and the total internal reflection of the glow above
// the window's edge). A side facing sideways gets a fifth of the window's light, one
// facing down none of it (before 2026-12-12 a linear blend gave a side half the sky's
// light and lit light-painted hull sides pale under water).
fn water_hemisphere(n_y: f32, depth: f32, focus: f32) -> vec3<f32> {
    let glow = water_glow(vec3<f32>(0.0, -1.0, 0.0));
    let share = window_share(n_y);
    // As the field diffuses, spread a fraction of the window light over all
    // orientations. The mean projected share of a cone is its solid angle / 4π.
    // Only the directional part retains the moving caustic pattern.
    let scattered = 0.45 * (1.0 - exp(-luminance(water_kd()) * depth));
    let diffuse_share = 0.5 * (1.0 - SNELL_COS);
    let window = mix(share * focus, diffuse_share, scattered);
    // Of the flux lost from the direct beam, scatter the water's albedo
    // back through the window. It is diffuse, without the caustic pattern.
    let albedo = water_scattering() / water_extinction();
    let indirect = water_solar_flux() * ((1.0 - WATER_SUN_DIRECT) / PI) * albedo;
    let sky = 0.93 * frame.sky_color.rgb * window + indirect * mix(share, diffuse_share, scattered);
    return glow * (1.0 - share) + sky / (1.0 - SNELL_COS * SNELL_COS);
}

// Full underwater metering can expose pale paint like a light source in
// dark water. Roll off reflected daylight relative to the diffuse water
// field. Measure across the sun, independently of camera angle and framing.
fn submerged_reflection(light: vec3<f32>, depth: f32) -> vec3<f32> {
    let axis = water_side(frame.sun_dir.xyz);
    let across = vec3<f32>(axis.z, 0.0, -axis.x);
    let background = luminance(water_inscatter(across, 1e4, 0.0));
    let optical = luminance(water_kd()) * depth;
    let ratio = luminance(light) / max(1.35 * background, 1e-5);
    // Both terms are still at surface brightness. The spectral falloff
    // applies once, below. Keep a positive slope even for very bright paint.
    let strength = 1.0 - exp(-optical);
    return light * pow(1.0 + ratio * ratio, -0.37 * strength);
}

// ---- Sunlight under water: Fresnel and caustics ------------------------------------------
// (documentation/rendering/under-water/surfaces-and-caustics.md, "Caustics"). The data's caustics picture
// (frame binding 15, data/Misc/caustics.tga: four frames stacked as bands, each a pattern
// at its top fading to an even grey at its bottom) on the materials of the nodes that carry
// the data's `Caustics` controller (material.caustics), its frame stepped at the
// controller's FPS (material.caustic_tile, src/texanim.rs). Placed along the node's own
// axes (our reading of the controller's names): across the band by
// ScaleX * x + ScaleZ * z, down it by OffsetY + ScaleY * y, so the pattern sits round the
// node's waterline and fades below it.
@group(0) @binding(15) var caustics_tex: texture_2d<f32>;

// A frame's band is eight times as wide as tall (512 x 64 texels): `u` runs along it in
// eighths so its texels come out square when ScaleZ and |ScaleY| match (our choice).
const CAUSTIC_BAND_ASPECT: f32 = 8.0;
// The depth (m) over which the pattern fades (the light spreads; ours).
const CAUSTIC_FADE: f32 = 14.0;
// Share of the caustics' contrast in the diffuse light from the window.
const CAUSTIC_AMBIENT: f32 = 0.5;

// Caustic brightness at world point `p` under water (`local`: the point in the node's
// frame), the picture's grey doubled (mid-grey 1, a modulate-2x reading), and its strength
// (0..1). No caustics on materials without the controller.
fn caustics(p: vec3<f32>, local: vec3<f32>) -> vec2<f32> {
    let tile = material.caustic_tile;
    if tile.y <= 0.0 {
        return vec2<f32>(1.0, 0.0);
    }
    let c = material.caustics;
    let u = (c.x * local.x + c.z * local.z) / CAUSTIC_BAND_ASPECT;
    // Down the band, kept half a texel inside the frame so the next frame never bleeds in.
    let inset = 0.5 / max(f32(textureDimensions(caustics_tex).y) * tile.y, 1.0);
    let v = clamp(c.w + c.y * local.y, inset, 1.0 - inset);
    let grey = textureSampleLevel(caustics_tex, cloud_samp, vec2<f32>(u, v * tile.y + tile.w), 0.0).r;
    // Strongest under a clear sky with the sun up; gone under overcast and by night.
    let sun_up = max(frame.sun_dir.y, 0.0);
    let strength = frame.weather.cloud_map2.z * smoothstep(0.0, 0.08, sun_up)
        * exp(-water_depth(p.y) / CAUSTIC_FADE);
    return vec2<f32>(2.0 * grey, strength);
}

// Preserve flux through a horizontal patch as refraction bends the beam
// downwards. The final water_light already accounts for the vertical path.
fn water_sun(c: vec2<f32>, depth: f32) -> f32 {
    let mu = max(frame.sun_dir.y, 0.0);
    let down = max(-water_sun_dir().y, 0.05);
    let extra_path = depth * max(1.0 / down - 1.0, 0.0);
    let beam = water_sun_transmission() * (mu / down) * exp(-luminance(water_kd()) * extra_path);
    return beam * WATER_SUN_DIRECT * mix(1.0, c.x, c.y);
}

const WET_EDGE_HEIGHT: vec2<f32> = vec2<f32>(0.045, 0.42);
const WET_EDGE_SHARE: f32 = 0.84;

// Casing and tower within a nearby submarine's footprint. x is the
// material's exposure to marine light, y the water film, z the freshly
// wetted edge where the sea meets the side. The wash
// line comes from the same hull and sea as the wake (HullField::paint_films).
fn boat_paint(p: vec3<f32>) -> vec3<f32> {
    var paint = vec3<f32>(0.0);
    for (var i = 0u; i < u32(frame.wet_params.y); i++) {
        let at = 5u * (u32(frame.wet_params.x) + i);
        let pose = frame.wet[at];
        let size = frame.wet[at + 1u];
        let delta = p.xz - pose.xy;
        let along = dot(delta, pose.zw);
        let across = dot(delta, vec2<f32>(-pose.w, pose.z));
        let edge = max(abs(along) - 0.5 * size.x, abs(across) - 0.5 * size.y);
        if edge > 1.0 {
            continue;
        }
        let t = clamp(0.5 - along / size.x, 0.0, 1.0);
        let s = t * 11.0;
        let a = min(u32(s), 10u);
        let b = a + 1u;
        let line = mix(frame.wet[at + 2u + a / 4u][a % 4u],
                       frame.wet[at + 2u + b / 4u][b % 4u], s - f32(a));
        let top = frame.water.z + size.z;
        let mask = size.w * (1.0 - smoothstep(0.0, 1.0, edge))
            * (1.0 - smoothstep(top, top + 1.5, p.y));
        let film = 1.0 - smoothstep(-0.4, 1.65, p.y - line);
        let section = boat_section(i, t, across);
        let rim = (1.0 - smoothstep(WET_EDGE_HEIGHT.x, WET_EDGE_HEIGHT.y, p.y - section.x)) * section.z;
        paint = max(paint, mask * vec3<f32>(1.0, film, rim));
    }
    return paint;
}

// Damaged ships (src/sinking.rs, documentation/rendering/sinking.md "Sinking ships"): inside a
// ship's hull box, wet below its intact waterline and within the wash band just above the
// sea (darker, glossier); soot around fires; fires light surfaces (point lights, no
// shadows).
fn ship_wetness(p: vec3<f32>) -> f32 {
    var wet = 0.0;
    let count = min(u32(frame.wet_params.x), MAX_WET_BOXES);
    let band = frame.water.z + 1.2;
    for (var i = 0u; i < count; i++) {
        let p4 = vec4<f32>(p, 1.0);
        let m = vec3<f32>(
            dot(frame.wet[5u * i], p4),
            dot(frame.wet[5u * i + 1u], p4),
            dot(frame.wet[5u * i + 2u], p4),
        );
        let lo = frame.wet[5u * i + 3u];
        let hi = frame.wet[5u * i + 4u];
        if all(m >= lo.xyz) && all(m <= hi.xyz) {
            var w = 0.0;
            if m.y < 0.3 || (frame.water.y > 0.5 && p.y < band) {
                w = lo.w;
            }
            wet = max(wet, w);
        }
    }
    return wet;
}

fn fire_soot(p: vec3<f32>) -> f32 {
    var soot = 0.0;
    // (Only the lights reaching `p`: a light's reach is at least its soot radius.)
    var mask = pl_mask(p, 0u);
    loop {
        let i = pl_next(&mask);
        if i >= MAX_SHIP_LIGHTS {
            break;
        }
        let l = frame.point_lights.lights[2u * i];
        if l.w > 0.0 {
            soot = max(soot, 1.0 - smoothstep(0.3 * l.w, l.w, distance(p, l.xyz)));
        }
    }
    return soot;
}

// Hull damage marks (src/hull_marks.rs, documentation/rendering/hull-marks.md).
// Mark kinds (src/hull_marks.rs `MarkKind`; 0 is the data's scorch on a side or under the
// keel).
const MARK_DECK: u32 = 1u;
// A mark laid from above reaches this far (m) up and down at least: the deck under a
// burst is found within it (the presenter's deck line is a guess).
const MARK_DECK_REACH: f32 = 3.0;

fn mark_rot(t: f32) -> mat2x2<f32> {
    return mat2x2<f32>(cos(t), sin(t), -sin(t), cos(t));
}

struct HullDamage {
    paint: vec4<f32>,
    slope: vec3<f32>,
};

// The marks over the surface at `p` (render frame) with normal `n`, as (colour times
// coverage, coverage); `dpx`, `dpy` are the screen derivatives of `p`, for the textures'
// gradients (the loops are not in uniform control flow). A scorch struck on a side is
// projected across the hull onto that side's surfaces facing sideways (its square in the
// hull's length and height); one on the centre line from below onto the surfaces facing
// down. The mask gives the splotch's shape and colour, the dirt (tiled and turned as the
// data says) its grain: the colour is mask times dirt, the coverage the mark's opacity
// times both alphas. A deck mark is the same splotch laid from above on the surfaces facing
// up near its height.
fn hull_marks(p: vec3<f32>, n: vec3<f32>, dpx: vec3<f32>, dpy: vec3<f32>) -> HullDamage {
    var rgb = vec3<f32>(0.0);
    var slope = vec3<f32>(0.0);
    var keep = 1.0;
    // (Bounded by the arrays: 8 sets, 64 marks. A fragment of an unmarked unit leaves each
    // set at its box test: three dot products a set.)
    let sets = min(u32(frame.marks.params.x), 8u);
    let p4 = vec4<f32>(p, 1.0);
    for (var s = 0u; s < sets; s++) {
        let r0 = frame.marks.sets[6u * s];
        let r1 = frame.marks.sets[6u * s + 1u];
        let r2 = frame.marks.sets[6u * s + 2u];
        let m = vec3<f32>(dot(r0, p4), dot(r1, p4), dot(r2, p4));
        let lo = frame.marks.sets[6u * s + 3u];
        let hi = frame.marks.sets[6u * s + 4u];
        if any(m < lo.xyz) || any(m > hi.xyz) {
            continue;
        }
        let nm = vec3<f32>(dot(r0.xyz, n), dot(r1.xyz, n), dot(r2.xyz, n));
        let mx = vec3<f32>(dot(r0.xyz, dpx), dot(r1.xyz, dpx), dot(r2.xyz, dpx));
        let my = vec3<f32>(dot(r0.xyz, dpy), dot(r1.xyz, dpy), dot(r2.xyz, dpy));
        let style = frame.marks.sets[6u * s + 5u];
        let dirt_turn = mark_rot(style.w);
        let first = u32(lo.w);
        let last = min(first + u32(hi.w), 64u);
        for (var k = first; k < last; k++) {
            let c = frame.marks.marks[2u * k];
            let q = frame.marks.marks[2u * k + 1u];
            let d = m - c.xyz;
            let kind = u32(q.w + 0.5);
            let inv_r = 1.0 / c.w;
            let tile = 0.5 * style.z * inv_r;
            let on_side = q.x != 0.0 && kind != MARK_DECK;
            var plane: vec2<f32>;
            var gx: vec2<f32>;
            var gy: vec2<f32>;
            var weight: f32;
            if on_side {
                if m.x * q.x < 0.0 {
                    continue;
                }
                plane = d.zy;
                gx = mx.zy;
                gy = my.zy;
                weight = smoothstep(0.2, 0.7, abs(nm.x));
            } else {
                plane = d.xz;
                gx = mx.xz;
                gy = my.xz;
                if kind == 0u {
                    // Under the keel: the surfaces facing down.
                    weight = smoothstep(0.2, 0.7, -nm.y);
                } else {
                    // From above: the surfaces facing up near the mark's height.
                    let reach = max(c.w, MARK_DECK_REACH);
                    weight = smoothstep(0.2, 0.7, nm.y) * (1.0 - smoothstep(0.5, 1.0, abs(d.y) / reach));
                }
            }
            let turn = mark_rot(q.z);
            let a = turn * (plane * inv_r);
            let reach = max(abs(a.x), abs(a.y));
            if reach >= 1.0 || weight <= 0.0 {
                continue;
            }
            let dirt = textureSampleGrad(
                mark_dirt, mark_samp, dirt_turn * plane * tile + 0.5, i32(style.y),
                dirt_turn * gx * tile, dirt_turn * gy * tile,
            );
            let edge = 1.0 - smoothstep(0.85, 1.0, reach);
            let uv = a * 0.5 + 0.5;
            let dx = turn * gx * (0.5 * inv_r);
            let dy = turn * gy * (0.5 * inv_r);
            let mask = textureSampleGrad(mark_masks, mark_samp, uv, i32(style.x), dx, dy);
            let alpha = clamp(mask.a * dirt.a * q.y * weight * edge, 0.0, 1.0);
            var paint = mask.rgb * dirt.rgb;
            // Large side hits buckle the plating. Use the actual mask contour for
            // the lip and a broader inward slope beneath it. The two samples follow
            // model Z and Y even when the mask is rotated or the ship rolls.
            if on_side && c.w > 1.0 && alpha > 0.0 {
                let damage = smoothstep(1.0, 4.0, c.w);
                let hollow = damage * (1.0 - smoothstep(0.18, 0.68, length(a)));
                paint *= 1.0 - 0.78 * hollow * mask.a;
                let resolved = 1.0 - smoothstep(0.015, 0.065, max(length(dx), length(dy)));
                if resolved > 0.0 {
                    let z = textureSampleGrad(mark_masks, mark_samp, uv + turn[0] * 0.018, i32(style.x), dx, dy);
                    let y = textureSampleGrad(mark_masks, mark_samp, uv + turn[1] * 0.018, i32(style.x), dx, dy);
                    let lip = vec2<f32>(z.a, y.a) - mask.aa;
                    let bend = (lip * (2.4 * damage) - plane * inv_r * (2.6 * hollow)) * resolved;
                    let fold = r2.xyz * bend.x + r1.xyz * bend.y;
                    slope = mix(slope, fold, alpha);
                }
            }
            rgb = rgb * (1.0 - alpha) + paint * alpha;
            keep *= 1.0 - alpha;
        }
    }
    return HullDamage(vec4<f32>(rgb, 1.0 - keep), slope);
}

// The point lights reaching `p` (fires, flashes, a room's lamps; frame.wgsl `pl_mask`).
fn fire_light(p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, diffuse_color: vec3<f32>, f0: vec3<f32>, a2: f32) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    var mask = pl_mask(p, 0u);
    loop {
        let i = pl_next(&mask);
        if i >= MAX_SHIP_LIGHTS {
            break;
        }
        let to = frame.point_lights.lights[2u * i].xyz - p;
        let raw_d2 = dot(to, to);
        let d2 = max(raw_d2, 1.0);
        let l = to * inverseSqrt(d2);
        let n_dot_l = dot(n, l);
        if n_dot_l <= 0.0 {
            continue;
        }
        let e = frame.point_lights.lights[2u * i + 1u].rgb / d2 * n_dot_l * pl_window(i, raw_d2, false);
        let h = normalize(l + v);
        let spec = d_ggx(max(dot(n, h), 0.0), a2)
            * v_smith_ggx_correlated(max(dot(n, v), 1e-4), n_dot_l, a2)
            * f_schlick(f0, max(dot(v, h), 0.0));
        sum += (diffuse_color / PI + spec) * e;
    }
    return sum;
}

// Hue of the outdoor fill light at night (luminance 1, linear): the white paint of the
// bridge at night, sRGB about 14, 23, 30 (tuned).
const NIGHT_FILL_TINT: vec3<f32> = vec3<f32>(0.55, 1.07, 1.61);

// Strength of lit windows' glow on their picture as stored (`CityLights`; our choice):
// at the auto-exposure of a harbour at night the windows come out about
// 163, 168, 138 on screen (tuned; documentation/rendering/state-materials.md).
const CITY_GLOW: f32 = 0.003;

// How far into the night the sun is: 0 at the horizon, 1 from 12° below it.
fn night_share() -> f32 {
    return smoothstep(0.0, 1.0, clamp(-frame.sun_dir.y / 0.2079, 0.0, 1.0));
}

// Surface detail (graphics option; documentation/rendering/ui-scaling.md, "3D textures"):
// close up, where a texel of the base texture covers several pixels, the texture's
// perceptual brightness becomes a height and tilts the normal. The height's slope comes
// from four extra samples a texel apart (smooth, no 2x2-quad steps), turned into world
// space by the surface's own uv derivatives (a cotangent frame, no stored tangents:
// Mikkelsen 2010, "Bump Mapping Unparametrized Surfaces on the GPU"; Schüler 2013,
// "Normal Mapping without Precomputed Tangents"). The height is in texel widths, so the
// relief looks alike at any texture density.
const DETAIL_RELIEF: f32 = 3.0;

struct Detail {
    // Screen derivatives of the uv and of the world position.
    duvx: vec2<f32>,
    duvy: vec2<f32>,
    dpx: vec3<f32>,
    dpy: vec3<f32>,
    // 0..1: how much of the detail applies (strength times the close-up fade).
    weight: f32,
};

// The derivatives; must run in uniform control flow (before any discard).
fn surface_detail(uv: vec2<f32>, world_pos: vec3<f32>) -> Detail {
    var d: Detail;
    d.duvx = dpdx(uv);
    d.duvy = dpdy(uv);
    d.dpx = dpdx(world_pos);
    d.dpy = dpdy(world_pos);
    let dims = vec2<f32>(textureDimensions(base_tex));
    // Texels per pixel: full from four pixels per texel, none at one and a third; none on
    // flat colours (tiny textures).
    let footprint = max(length(d.duvx * dims), length(d.duvy * dims));
    let textured = select(0.0, 1.0, min(dims.x, dims.y) >= 8.0);
    d.weight = frame.shadow_params.w * textured * clamp((0.75 - footprint) / 0.5, 0.0, 1.0);
    return d;
}

fn detail_height(uv: vec2<f32>, d: Detail) -> f32 {
    let c = textureSampleGrad(base_tex, base_samp, uv, d.duvx, d.duvy).rgb;
    return sqrt(max(luminance(c), 0.0));
}

fn detail_normal(n: vec3<f32>, uv: vec2<f32>, d: Detail) -> vec3<f32> {
    let dims = vec2<f32>(textureDimensions(base_tex));
    let ts = 1.0 / dims;
    // Height slope per texel along u and v (central differences).
    let gu = 0.5 * (detail_height(uv + vec2<f32>(ts.x, 0.0), d)
        - detail_height(uv - vec2<f32>(ts.x, 0.0), d));
    let gv = 0.5 * (detail_height(uv + vec2<f32>(0.0, ts.y), d)
        - detail_height(uv - vec2<f32>(0.0, ts.y), d));
    // World gradients of u and v on the surface.
    let r1 = cross(d.dpy, n);
    let r2 = cross(n, d.dpx);
    let det = dot(d.dpx, r1);
    if abs(det) < 1e-20 {
        return n;
    }
    let grad_u = (r1 * d.duvx.x + r2 * d.duvy.x) / det;
    let grad_v = (r1 * d.duvx.y + r2 * d.duvy.y) / det;
    // Per texel to per metre: a texel is 1 / (dims * |grad|) metres wide, and the height
    // is in texel widths, so the two cancel to the slope per texel along each direction.
    let lu = length(grad_u) * dims.x;
    let lv = length(grad_v) * dims.y;
    let texel_world = 2.0 / max(lu + lv, 1e-12);
    let surf_grad = DETAIL_RELIEF * texel_world * (gu * dims.x * grad_u + gv * dims.y * grad_v);
    let bumped = normalize(n - surf_grad);
    return normalize(mix(n, bumped, d.weight));
}

// The mesh normal toward the viewer. Some meshes carry vertices without a normal (thin
// trimmings whose two sides cancel out); there the triangle's own normal stands in, since
// normalising a zero vector would give a NaN texel.
fn shading_normal(in: VsOut, front: bool, d: Detail) -> vec3<f32> {
    if dot(in.normal, in.normal) > 1e-12 {
        return normalize(in.normal) * select(-1.0, 1.0, front);
    }
    let v = frame.camera_pos.xyz - in.world_pos;
    let flat_n = cross(d.dpx, d.dpy);
    if dot(flat_n, flat_n) < 1e-30 {
        return normalize(v);
    }
    return normalize(flat_n) * select(-1.0, 1.0, dot(flat_n, v) >= 0.0);
}

// The crew's linear maps store U, outward and V in R, G and B. Build
// the local axes from the posed mesh so folds follow moving arms and faces.
fn crew_normal(n: vec3<f32>, uv: vec2<f32>, d: Detail, strength: f32) -> vec3<f32> {
    let det = d.duvx.x * d.duvy.y - d.duvx.y * d.duvy.x;
    let du = (d.dpx * d.duvy.y - d.dpy * d.duvx.y) * sign(det);
    let dv = (d.dpy * d.duvx.x - d.dpx * d.duvy.x) * sign(det);
    let tangent = du - n * dot(n, du);
    if dot(tangent, tangent) < 1e-22 || abs(det) < 1e-14 {
        return n;
    }
    let t = normalize(tangent);
    let b = cross(n, t);
    let map = textureSampleGrad(light_tex, light_samp, uv, d.duvx, d.duvy).rgb;
    let slope = (map.rb * 255.0 - 128.0) / max(map.g * 255.0 - 128.0, 64.0);
    return normalize(n + strength * (slope.x * t + slope.y * b * sign(dot(b, dv))));
}

// How much a `CityLights` material's windows glow (0..1): fully at the data's night level
// of daylight and below, not at its day level and above, linear between. The daylight is
// the sine of the sun's elevation (0 under the horizon; our reading,
// opensh_assets::statetex::CityLights::on_at).
fn city_lights_on() -> f32 {
    let lo = min(material.city.x, material.city.y);
    let hi = max(material.city.x, material.city.y);
    let daylight = max(frame.sun_dir.y, 0.0);
    if hi - lo < 1e-6 {
        return select(0.0, 1.0, daylight <= hi);
    }
    return clamp(1.0 - (daylight - lo) / (hi - lo), 0.0, 1.0);
}

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    // Mirrored view. Only the main view has matching contact depth.
    return shade_model(in, front, vec2<f32>(1.0));
}

fn shade_model(in: VsOut, front: bool, contact: vec2<f32>) -> vec4<f32> {
    // The LOD bias (frame.camera_forward.w) is negative when upscaling: the textures keep
    // the output's detail (documentation/rendering/temporal.md, "Upscaling").
    let base = material.base_color
        * textureSampleBias(base_tex, base_samp, in.uv0, frame.camera_forward.w);
    let detail = surface_detail(in.uv0, in.world_pos);
    // Light maps are atlases of small baked patches on black: their mip levels would bleed
    // the black gaps into the patches (dark seams and darkened parts at a distance), and
    // the baked light is smooth anyway, so they are sampled at full resolution.
    let crew = material.params.w >= 2.0;
    let face = material.params.w == 3.0;
    var light_map = vec3<f32>(1.0);
    if material.params.w == 1.0 {
        light_map = textureSampleLevel(light_tex, light_samp, in.uv1, 0.0).rgb;
    }
    // Lit windows: the map is their picture, a glow of its own instead of a light map.
    var city_glow = vec3<f32>(0.0);
    if material.city.z > 0.5 {
        city_glow = light_map * city_lights_on();
        light_map = vec3<f32>(1.0);
    }
    var coverage = 1.0;
    if ALPHA_MODE == 1u {
        let cutoff = material.params.z;
        if ALPHA_TO_COVERAGE {
            // Screen-space sharpening: a crisp edge one pixel wide at the cutoff.
            coverage = clamp((base.a - cutoff) / max(fwidth(base.a), 1e-4) + 0.5, 0.0, 1.0);
            if coverage <= 0.0 {
                discard;
            }
        } else if base.a < cutoff {
            discard;
        }
    }
    if REFLECTION && in.world_pos.y < frame.water.z {
        discard;
    }

    var n = shading_normal(in, front, detail);
    let geometric = n;
    if crew {
        // Authored normals are independent of the optional relief generated
        // from diffuse colour. Filter distant movement down to the mesh normal.
        let fade = 1.0 - smoothstep(10.0, 35.0, distance(in.world_pos, frame.camera_pos.xyz));
        if fade > 0.0 {
            n = crew_normal(n, in.uv0, detail, fade * select(0.65, 0.38, face));
        }
    } else if detail.weight > 0.0 {
        n = detail_normal(n, in.uv0, detail);
    }
    let damage = hull_marks(in.world_pos, n, detail.dpx, detail.dpy);
    let marks = damage.paint;
    if dot(damage.slope, damage.slope) > 0.0 {
        n = normalize(n + damage.slope - n * dot(n, damage.slope));
    }
    let v = normalize(frame.camera_pos.xyz - in.world_pos);
    // Under water the sun shines along its refracted direction, weakened by the surface's
    // reflection and broken into caustics (water_sun).
    let under = underwater_weight(in.world_pos.y);
    let l = normalize(mix(frame.sun_dir.xyz, -water_sun_dir(), under));
    var caustic = vec2<f32>(1.0, 0.0);
    var sun_in_water = 1.0;
    if under > 0.0 {
        caustic = caustics(in.world_pos, in.local_pos);
        sun_in_water = mix(1.0, water_sun(caustic, water_depth(in.world_pos.y)), under);
    }
    let h = normalize(l + v);
    let n_dot_l = max(dot(n, l), 0.0);
    // At most 1: rounding can carry the product of two unit vectors past it, and the
    // ambient Fresnel power below would then take a negative base (NaN).
    let n_dot_v = clamp(dot(n, v), 1e-4, 1.0);
    let n_dot_h = max(dot(n, h), 0.0);
    let v_dot_h = max(dot(v, h), 0.0);

    // Rain wets surfaces: darker (water fills the pores) and glossier.
    let rain_film = wx_wetness(n) * (1.0 - under);
    var paint = vec3<f32>(0.0);
    if !crew && ALPHA_MODE != 2u && under < 1.0 && frame.wet_params.y > 0.0 {
        paint = boat_paint(in.world_pos) * ((1.0 - under) * (1.0 - marks.a));
    }
    let wet = max(max(rain_film, ship_wetness(in.world_pos)), 0.78 * paint.y);
    // Damp cloth still scatters light across the fibres. Avoid the tight
    // highlights of rain on paint, especially on shoulders and caps.
    let dry = select(clamp(material.params.x, 0.045, 1.0), select(0.82, 0.56, face), crew);
    // Keep a broad glint on weathered paint. Dark flecks in the diffuse
    // texture interrupt the film, so even a flat panel has some variation.
    let grain = smoothstep(0.0, 0.25, luminance(base.rgb));
    let enamel = mix(0.12, 0.38 - 0.12 * grain, paint.x);
    let wet_target = select(enamel, select(0.55, 0.34, face), crew);
    let roughness = mix(mix(dry, wet_target, 0.7 * wet), 1.0, marks.a);
    let metallic = clamp(material.params.y, 0.0, 1.0) * (1.0 - marks.a);
    let a = roughness * roughness;
    let a2 = a * a;
    // Under water a painted surface meets water (IOR 1.34), not air: its reflectance at
    // normal incidence drops from 4 % to about 0.3 % ((1.5 − 1.34)² / (1.5 + 1.34)²).
    let f0 = mix(vec3<f32>(mix(0.04, 0.003, under)), base.rgb, metallic);
    let soot = fire_soot(in.world_pos);
    let diffuse_color = (base.rgb * (1.0 - metallic) * (1.0 - marks.a) + marks.rgb) * light_map
        * (1.0 - (0.45 - 0.24 * paint.x) * wet) * (1.0 - 0.75 * soot);

    // The maps already contain diffuse lamplight. On unbaked opaque surfaces
    // (especially the moving crew), let the same lamps shape the diffuse term.
    var lamp_diffuse = diffuse_color;
    if frame.interior[0].w > 0.5 {
        lamp_diffuse = select(vec3<f32>(0.0), diffuse_color * 3.0,
            material.params.w != 1.0 && ALPHA_MODE != 2u);
    }

    // Direct sun.
    let f = f_schlick(f0, v_dot_h);
    let specular = d_ggx(n_dot_h, a2) * v_smith_ggx_correlated(n_dot_v, n_dot_l, a2) * f;
    let diffuse = (vec3<f32>(1.0) - f) * diffuse_color / PI;
    var shadow = 1.0;
    // Soften the diffuse terminator on heads, keeping the cap's cast
    // shadow and the specular response independent of the wrap.
    let wrap = select(0.0, 0.18, face);
    let diffuse_cos = max(dot(n, l) + wrap, 0.0) / ((1.0 + wrap) * (1.0 + wrap));
    var visibility = 1.0;
    if diffuse_cos > 0.0 {
        visibility = sun_shadow(in.world_pos, geometric, max(dot(geometric, l), 0.0));
        shadow = min(visibility, contact.y) * wx_cloud_shadow(in.world_pos, l);
    }
    // Outdoors above water the sun's direct light on models is the art-directed share
    // `frame.sun_color.w` (src/scene.rs `Lighting::object_sun`; 1 = physical).
    let object_sun = mix(frame.sun_color.w, 1.0, max(under, frame.interior[0].w));
    let direct = (diffuse * diffuse_cos + specular * n_dot_l) * frame.sun_color.rgb * object_sun * shadow
        * sun_in_water
        + diffuse_color / PI * wx_moon_irradiance(in.world_pos, n)
            * mix(vec3<f32>(1.0), NIGHT_FILL_TINT, night_share());
    let local_light = fire_light(in.world_pos, n, v, lamp_diffuse, f0, a2);

    // Hemispheric ambient: diffuse from the normal, specular from the (roughness-blurred)
    // reflection direction.
    let r = reflect(-v, n);
    let f_env = f0 + (max(vec3<f32>(1.0 - roughness), f0) - f0) * pow(1.0 - n_dot_v, 5.0);
    // Indoors the room is the environment: its reflection is as dark as the baked light map
    // says (no bright rims on dark pipes).
    let env_y = mix(r.y, n.y, roughness);
    var env = hemisphere(env_y);
    var sky_fill = hemisphere(n.y);
    if under > 0.0 {
        // Under water the surroundings are the water, not the sky and the sea: a hull
        // seen from below reflects the dark water at grazing angles, not a bright sky.
        env = mix(env, water_environment(env_y, r), under);
        // The window's light is focused by the waves too: half the caustics' contrast.
        let fill_caustic = mix(1.0, caustic.x, CAUSTIC_AMBIENT * caustic.y);
        sky_fill = mix(sky_fill, water_hemisphere(n.y, water_depth(in.world_pos.y), fill_caustic), under);
    }
    if frame.interior[0].w < 0.5 {
        // Outdoors: the art-directed fill light (src/weather.rs `object_fill`), greyer
        // than the sky's blue.
        let fill_luma = luminance(sky_fill);
        // At night the fill (and the moonlight above) takes the night's blue
        // (NIGHT_FILL_TINT): faces and hands read blue-grey as on the hull, not in their
        // daylight colours.
        var fill_hue = mix(
            mix(vec3<f32>(fill_luma), sky_fill, 0.35),
            fill_luma * NIGHT_FILL_TINT,
            night_share(),
        );
        // With the data's ambient colour (src/weather.rs `fill_hue`) the fill takes its
        // hue: warm brown round sunrise and sunset, grey in twilight, blue at night.
        if frame.weather.fill_tint.w > 0.5 {
            fill_hue = fill_luma * frame.weather.fill_tint.rgb;
        }
        // More of the upper sky reaches shoulders and rail tops than the
        // underside of a cap. Keep the low sun's warm fill on its own side,
        // letting the cooler sky light the shaded side at dawn and dusk.
        let day = 1.0 - night_share();
        let open_sky = smoothstep(-0.75, 0.95, n.y);
        let dusk = day * (1.0 - smoothstep(0.0, 0.24, frame.sun_dir.y));
        fill_hue = mix(fill_hue, sky_fill, dusk * (1.0 - n_dot_l) * 0.55);
        let shape = mix(1.0, 0.55 + 0.62 * open_sky, day);
        if crew {
            // Cloth folds and the cap brim interrupt part of the sky fill.
            let occlusion = (1.0 - visibility) * smoothstep(0.0, 0.35, diffuse_cos);
            fill_hue *= 1.0 - day * (0.25 * occlusion + 0.16 * (1.0 - open_sky));
        }
        sky_fill += frame.sky_color.w * (1.0 - under) * fill_hue * shape;
        // A thin film catches the bright horizon at grazing angles. Keep
        // the roughness blur and Fresnel falloff of the underlying material.
        if frame.data_sky.tiles.w > 0.5 && rain_film > 0.0 {
            let sky_view = smoothstep(-0.35, 0.15, env_y);
            env = mix(env, frame.data_sky.band_color.rgb, rain_film * sky_view * (1.0 - marks.a));
        }
        if frame.data_sky.tiles.w > 0.5 && paint.x > 0.0 && frame.sun_dir.y > 0.0 {
            // A rough coat sees a broad band of bright sky along the horizon.
            // Water on paint narrows that band and picks up the sky overhead.
            let daylight = smoothstep(0.0, 0.22, frame.sun_dir.y);
            // A dark haze band sets the camera exposure even on a bright
            // day. Use the sky's own display scale for the open hemisphere,
            // keeping its hue and falling back to the haze colour in fog.
            let band = frame.data_sky.band_color.rgb;
            let haze = luminance(band);
            let clear = (1.0 - smoothstep(0.00025, 0.001, frame.weather.fog.x))
                * (1.0 - frame.weather.clouds.w);
            let noon = min(3.0 * haze, 0.58 * frame.data_sky.sun.z);
            let horizon = band * (1.0 + clear * max(noon / max(haze, 1e-8) - 1.0, 0.0));
            let sea = mix(frame.ground_color.rgb, horizon, 0.24);
            let width = 0.1 + 0.6 * a;
            let above = smoothstep(-width, width, env_y);
            var sky = horizon;
            if paint.y > 0.0 && r.y > 0.0 {
                let pic = ds_sky(r);
                var colour = mix(horizon, pic.rgb, pic.a);
                if wx_volume_sky_on() {
                    colour = wx_volume_over(colour, r, a, 1.0).rgb;
                }
                sky = mix(horizon, min(colour, 2.0 * horizon), paint.y * smoothstep(0.0, 0.4, r.y));
            }
            let strength = paint.x * daylight;
            env = mix(env, mix(sea, sky, above) * (0.5 + 0.5 * grain), strength);
            // Diffuse bounce from the open sky and sea, modulated by the
            // paint texture. Keep vents and overhangs darker than deck tops.
            let bounce = mix(horizon, vec3<f32>(luminance(horizon)), 0.55)
                * (0.25 + 0.95 * open_sky);
            sky_fill += strength * max(bounce - sky_fill, vec3<f32>(0.0));
        }
    }
    var env_spec = f_env * env * (1.0 - 0.5 * roughness);
    if frame.interior[0].w > 0.5 {
        env_spec *= light_map * base.rgb;
    }
    var ambient = diffuse_color * sky_fill * contact.x + env_spec * mix(1.0, contact.x, roughness);
    if frame.interior[0].w > 0.5 {
        // Indoors part of the ambient is not shaped by the light map: the corners the maps
        // leave black keep their texture (documentation/rendering/interiors.md).
        ambient += base.rgb * (1.0 - metallic) * frame.interior[2].z * sky_fill;
    }

    let glow_tint = mix(frame.interior[0].rgb, vec3<f32>(1.0), material.emissive.w);
    var reflected = direct + ambient;
    if under > 0.0 && frame.interior[0].w < 0.5 {
        reflected = submerged_reflection(reflected, water_depth(in.world_pos.y));
    }
    var color = reflected + local_light + material.emissive.rgb * base.rgb * glow_tint
        + city_glow * CITY_GLOW;
    if frame.interior[0].w > 0.5 {
        // Interior room fog (src/interior.rs), linear in the distance from the eye.
        let d = distance(in.world_pos, frame.camera_pos.xyz);
        let fog = frame.interior[1].w
            * clamp((d - frame.interior[2].x) / (frame.interior[2].y - frame.interior[2].x), 0.0, 1.0);
        color = mix(color, frame.interior[1].rgb, fog);
    }
    if frame.water.y > 0.5 {
        // Under the sea surface the daylight has passed through water.
        color *= water_light(water_depth(in.world_pos.y));
        let to_point = in.world_pos - frame.camera_pos.xyz;
        let dist = length(to_point);
        let dir = to_point / max(dist, 1e-4);
        if eye_underwater(dir) {
            color = water_veil(color, dir, dist);
        }
    }
    if !REFLECTION && !eye_underwater(normalize(in.world_pos - frame.camera_pos.xyz)) {
        // Less open sky reaches the vertical paint just above the waves.
        // Keep the deck and the dry band higher on the casing distinct.
        let side = 1.0 - smoothstep(0.55, 0.95, abs(n.y));
        let water_bounce = mix(frame.ground_color.rgb, frame.sky_color.rgb, 0.12);
        color += WET_EDGE_SHARE * paint.z * side * (water_bounce - reflected);
        color = wx_fog(color, in.world_pos);
    }
    if ALPHA_MODE == 2u {
        return vec4<f32>(color * base.a, base.a);
    }
    return vec4<f32>(color, coverage);
}
