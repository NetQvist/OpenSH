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

// Group 0 (`frame`, shadow map, `sun_shadow`) comes from frame.wgsl, prepended by the
// renderer.

struct Material {
    base_color: vec4<f32>,
    // x: roughness, y: metallic, z: alpha cutoff, w: unused.
    params: vec4<f32>,
    // rgb: emissive colour (times the base colour, unlit; tinted by frame.interior[0]).
    emissive: vec4<f32>,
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
    out.uv0 = in.uv0;
    out.uv1 = in.uv1;
    return out;
}

const PI: f32 = 3.14159265;

fn d_ggx(n_dot_h: f32, a2: f32) -> f32 {
    let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

fn v_smith_ggx_correlated(n_dot_v: f32, n_dot_l: f32, a2: f32) -> f32 {
    let gv = n_dot_l * sqrt(n_dot_v * n_dot_v * (1.0 - a2) + a2);
    let gl = n_dot_v * sqrt(n_dot_l * n_dot_l * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
}

fn f_schlick(f0: vec3<f32>, cos_theta: f32) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - cos_theta, 5.0);
}

fn hemisphere(dir_y: f32) -> vec3<f32> {
    return mix(frame.ground_color.rgb, frame.sky_color.rgb, clamp(dir_y * 0.5 + 0.5, 0.0, 1.0));
}

// Cosine of Snell's window's half-angle seen from the water (sin = 1 / WATER_IOR).
const SNELL_COS: f32 = 0.666;

// How far a point is inside the water volume: 0 at and above the mean sea level, 1 from
// 0.6 m below it (documentation/rendering/under-water.md, "Under water", "Surfaces under water").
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
    let glow = water_inscatter(down, 1e4, 0.0);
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

// Diffuse light under water by the normal's up component: the window's sky (it carries
// the whole sky's light, so a surface facing up gets the sky's light) and the water's glow
// from every other direction (below, and the total internal reflection of the glow above
// the window's edge). A side facing sideways gets a fifth of the window's light, one
// facing down none of it (before 2026-12-12 a linear blend gave a side half the sky's
// light and lit light-painted hull sides pale under water).
fn water_hemisphere(n_y: f32) -> vec3<f32> {
    let glow = water_inscatter(vec3<f32>(0.0, -1.0, 0.0), 1e4, 0.0);
    let share = window_share(n_y);
    return glow * (1.0 - share) + frame.sky_color.rgb * (share / (1.0 - SNELL_COS * SNELL_COS));
}

// ---- Sunlight under water: Fresnel and caustics ------------------------------------------
// (documentation/rendering/under-water.md, "Caustics"). A procedural caustic network (two
// drifting layers of ridged value noise, the common real-time stand-in for the focused
// light of the waves; no texture), laid along the refracted sun from the point of the
// surface the light came through. Mean 1, so the light's average stays.

fn caustic_hash(i: vec2<i32>) -> f32 {
    var x = u32(i.x) * 1664525u + u32(i.y) * 1013904223u;
    x = (x ^ (x >> 16u)) * 0x7feb352du;
    x = (x ^ (x >> 15u)) * 0x846ca68bu;
    x = x ^ (x >> 16u);
    return f32(x) * (1.0 / 4294967296.0);
}

fn caustic_noise(q: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(q));
    let f = q - floor(q);
    let u = f * f * (3.0 - 2.0 * f);
    let a = caustic_hash(i);
    let b = caustic_hash(i + vec2<i32>(1, 0));
    let c = caustic_hash(i + vec2<i32>(0, 1));
    let d = caustic_hash(i + vec2<i32>(1, 1));
    return a + (b - a) * u.x + (c - a) * u.y + (a - b - c + d) * u.x * u.y;
}

// Caustic cell size (m) and drift (m/s); the second layer is turned and 1.3 times finer.
const CAUSTIC_CELL: f32 = 1.6;
const CAUSTIC_DRIFT: f32 = 0.25;
// Mean of the two ridged layers to the 4th power (measured over 200 000 samples).
const CAUSTIC_MEAN: f32 = 0.604;
// Strength just under the surface, and the depth (m) over which it fades (the network
// blurs as the light spreads).
const CAUSTIC_STRENGTH: f32 = 0.85;
const CAUSTIC_FADE: f32 = 14.0;
// Share of the caustics' contrast in the diffuse light from the window.
const CAUSTIC_AMBIENT: f32 = 0.5;

// Caustic brightness (mean 1) at world point `p` under water, and its strength (0..1).
fn caustics(p: vec3<f32>) -> vec2<f32> {
    let up = -water_sun_dir();
    let depth = water_depth(p.y);
    let s = (p.xz + up.xz / max(up.y, 0.2) * depth) / CAUSTIC_CELL;
    let t = frame.weather.precip.w * CAUSTIC_DRIFT / CAUSTIC_CELL;
    let r1 = 1.0 - abs(2.0 * caustic_noise(s + vec2<f32>(t, 0.7 * t)) - 1.0);
    let s2 = vec2<f32>(0.8 * s.x + 0.6 * s.y + 37.0, -0.6 * s.x + 0.8 * s.y + 11.0) * 1.3;
    let r2 = 1.0 - abs(2.0 * caustic_noise(s2 - vec2<f32>(0.6 * t, t)) - 1.0);
    let r1s = r1 * r1;
    let r2s = r2 * r2;
    let pattern = (r1s * r1s + r2s * r2s) / CAUSTIC_MEAN;
    // Strongest under a clear sky with the sun up; gone under overcast and by night.
    let sun_up = max(frame.sun_dir.y, 0.0);
    let strength = CAUSTIC_STRENGTH * frame.weather.cloud_map2.z * smoothstep(0.0, 0.08, sun_up)
        * exp(-depth / CAUSTIC_FADE);
    return vec2<f32>(pattern, strength);
}

// The share of the direct sun reaching under-water point `p`: what the surface lets
// through (Fresnel, Schlick on the air side: about a third at sunrise) times the caustics.
// `c` is `caustics(p)`.
fn water_sun(c: vec2<f32>) -> f32 {
    let mu = max(frame.sun_dir.y, 0.0);
    let through = 1.0 - (0.02 + 0.98 * pow(1.0 - mu, 5.0));
    return through * mix(1.0, c.x, c.y);
}

// Damaged ships (src/sinking.rs, documentation/rendering/sinking.md "Sinking ships"): inside a
// ship's hull box, wet below its intact waterline and within the wash band just above the
// sea (darker, glossier); soot around fires; fires light surfaces (point lights, no
// shadows).
fn ship_wetness(p: vec3<f32>) -> f32 {
    var wet = 0.0;
    let count = u32(frame.wet_params.x);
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
    let count = u32(frame.lights_params.x);
    for (var i = 0u; i < count; i++) {
        let l = frame.lights[2u * i];
        if l.w > 0.0 {
            soot = max(soot, 1.0 - smoothstep(0.3 * l.w, l.w, distance(p, l.xyz)));
        }
    }
    return soot;
}

fn fire_light(p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, diffuse_color: vec3<f32>, f0: vec3<f32>, a2: f32) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    let count = u32(frame.lights_params.x);
    for (var i = 0u; i < count; i++) {
        let to = frame.lights[2u * i].xyz - p;
        let d2 = max(dot(to, to), 1.0);
        let l = to * inverseSqrt(d2);
        let n_dot_l = dot(n, l);
        if n_dot_l <= 0.0 {
            continue;
        }
        let e = frame.lights[2u * i + 1u].rgb / d2 * n_dot_l;
        let h = normalize(l + v);
        let spec = d_ggx(max(dot(n, h), 0.0), a2)
            * v_smith_ggx_correlated(max(dot(n, v), 1e-4), n_dot_l, a2)
            * f_schlick(f0, max(dot(v, h), 0.0));
        sum += (diffuse_color / PI + spec) * e;
    }
    return sum;
}

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let base = material.base_color * textureSample(base_tex, base_samp, in.uv0);
    // Light maps are atlases of small baked patches on black: their mip levels would bleed
    // the black gaps into the patches (dark seams and darkened parts at a distance), and
    // the baked light is smooth anyway, so they are sampled at full resolution.
    let light_map = textureSampleLevel(light_tex, light_samp, in.uv1, 0.0).rgb;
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

    var n = normalize(in.normal);
    if !front {
        n = -n;
    }
    let v = normalize(frame.camera_pos.xyz - in.world_pos);
    // Under water the sun shines along its refracted direction, weakened by the surface's
    // reflection and broken into caustics (water_sun).
    let under = underwater_weight(in.world_pos.y);
    let l = normalize(mix(frame.sun_dir.xyz, -water_sun_dir(), under));
    var caustic = vec2<f32>(1.0, 0.0);
    if under > 0.0 {
        caustic = caustics(in.world_pos);
    }
    let sun_in_water = mix(1.0, water_sun(caustic), under);
    let h = normalize(l + v);
    let n_dot_l = max(dot(n, l), 0.0);
    let n_dot_v = max(dot(n, v), 1e-4);
    let n_dot_h = max(dot(n, h), 0.0);
    let v_dot_h = max(dot(v, h), 0.0);

    // Rain wets surfaces: darker (water fills the pores) and glossier.
    let wet = max(wx_wetness(n), ship_wetness(in.world_pos));
    let roughness = mix(clamp(material.params.x, 0.045, 1.0), 0.12, 0.7 * wet);
    let metallic = clamp(material.params.y, 0.0, 1.0);
    let a = roughness * roughness;
    let a2 = a * a;
    // Under water a painted surface meets water (IOR 1.34), not air: its reflectance at
    // normal incidence drops from 4 % to about 0.3 % ((1.5 − 1.34)² / (1.5 + 1.34)²).
    let f0 = mix(vec3<f32>(mix(0.04, 0.003, under)), base.rgb, metallic);
    let soot = fire_soot(in.world_pos);
    let diffuse_color = base.rgb * (1.0 - metallic) * light_map * (1.0 - 0.45 * wet)
        * (1.0 - 0.75 * soot);

    // Indoors the light maps already hold the lamps' diffuse light: the lamps add only
    // their highlights (on gauge glass, pipes, the crew).
    var lamp_diffuse = diffuse_color;
    if frame.interior[0].w > 0.5 {
        lamp_diffuse = vec3<f32>(0.0);
    }

    // Direct sun.
    let f = f_schlick(f0, v_dot_h);
    let specular = d_ggx(n_dot_h, a2) * v_smith_ggx_correlated(n_dot_v, n_dot_l, a2) * f;
    let diffuse = (vec3<f32>(1.0) - f) * diffuse_color / PI;
    var shadow = 1.0;
    if n_dot_l > 0.0 {
        shadow = sun_shadow(in.world_pos, n, n_dot_l) * wx_cloud_shadow(in.world_pos, l);
    }
    let direct = (diffuse + specular) * frame.sun_color.rgb * n_dot_l * shadow * sun_in_water
        + diffuse_color / PI * wx_moon_irradiance(in.world_pos, n)
        + fire_light(in.world_pos, n, v, lamp_diffuse, f0, a2);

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
        sky_fill = mix(sky_fill, water_hemisphere(n.y) * fill_caustic, under);
    }
    if frame.interior[0].w < 0.5 {
        // Outdoors: the art-directed fill light (src/weather.rs `object_fill`), greyer
        // than the sky's blue.
        let fill_grey = vec3<f32>(dot(sky_fill, vec3<f32>(0.2126, 0.7152, 0.0722)));
        sky_fill += frame.sky_color.w * (1.0 - under) * mix(fill_grey, sky_fill, 0.35);
    }
    var env_spec = f_env * env * (1.0 - 0.5 * roughness);
    if frame.interior[0].w > 0.5 {
        env_spec *= light_map * base.rgb;
    }
    var ambient = diffuse_color * sky_fill + env_spec;
    if frame.interior[0].w > 0.5 {
        // Indoors part of the ambient is not shaped by the light map: the corners the maps
        // leave black keep their texture (documentation/rendering/interiors.md).
        ambient += base.rgb * (1.0 - metallic) * frame.interior[2].z * sky_fill;
    }

    var color = direct + ambient + material.emissive.rgb * base.rgb * frame.interior[0].rgb;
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
            color = water_fog(color, dir, dist);
        }
    }
    if !eye_underwater(normalize(in.world_pos - frame.camera_pos.xyz)) {
        color = wx_fog(color, in.world_pos);
    }
    if ALPHA_MODE == 2u {
        return vec4<f32>(color * base.a, base.a);
    }
    return vec4<f32>(color, coverage);
}
