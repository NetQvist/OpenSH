// Forward pass: lit, textured meshes into the HDR target (documentation/rendering.md).
//
// Shading v1: Lambert diffuse + GGX specular (Smith height-correlated visibility, Schlick
// Fresnel) from one directional sun, shadowed by cascaded shadow maps (3x3 PCF), plus a
// hemispheric ambient term for diffuse and a matching rough environment estimate for
// specular. Light maps multiply the diffuse part.

// 0 = opaque, 1 = mask (alpha test), 2 = blend (premultiplied output).
override ALPHA_MODE: u32 = 0u;
// Mask only: the pipeline uses alpha-to-coverage (MSAA), so output a sharpened alpha instead
// of discarding, which anti-aliases cut-out edges.
override ALPHA_TO_COVERAGE: bool = false;

// Group 0 (`frame`, shadow map) comes from frame.wgsl, prepended by the renderer.

struct Material {
    base_color: vec4<f32>,
    // x: roughness, y: metallic, z: alpha cutoff, w: unused.
    params: vec4<f32>,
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

// Sun visibility in [0, 1] at `world_pos` with geometric normal `n` (towards the sun side
// when lit). The receiver is offset along the normal by about a texel, more at grazing
// angles, to avoid self-shadowing acne without a large depth bias.
fn sun_shadow(world_pos: vec3<f32>, n: vec3<f32>, n_dot_l: f32) -> f32 {
    let count = u32(frame.shadow_params.x);
    if count == 0u {
        return 1.0;
    }
    let depth = dot(world_pos - frame.camera_pos.xyz, frame.camera_forward.xyz);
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
    let slope = sqrt(max(1.0 - n_dot_l * n_dot_l, 0.0));
    let offset = n * frame.cascade_texel[c] * (0.75 + 1.5 * slope);
    let p = frame.shadow_matrices[c] * vec4<f32>(world_pos + offset, 1.0);
    let uv = p.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let reference = clamp(p.z, 0.0, 1.0);
    let texel = frame.shadow_params.y;
    var lit = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let o = vec2<f32>(f32(x), f32(y)) * texel;
            lit += textureSampleCompareLevel(shadow_map, shadow_samp, uv + o, c, reference);
        }
    }
    lit /= 9.0;
    // Fade out towards the end of the last cascade.
    let fade_start = frame.shadow_params.z;
    let end = frame.cascade_far[count - 1u];
    let fade = clamp((depth - fade_start) / max(end - fade_start, 1e-3), 0.0, 1.0);
    return mix(lit, 1.0, fade);
}

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let base = material.base_color * textureSample(base_tex, base_samp, in.uv0);
    let light_map = textureSample(light_tex, light_samp, in.uv1).rgb;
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
    let l = frame.sun_dir.xyz;
    let h = normalize(l + v);
    let n_dot_l = max(dot(n, l), 0.0);
    let n_dot_v = max(dot(n, v), 1e-4);
    let n_dot_h = max(dot(n, h), 0.0);
    let v_dot_h = max(dot(v, h), 0.0);

    let roughness = clamp(material.params.x, 0.045, 1.0);
    let metallic = clamp(material.params.y, 0.0, 1.0);
    let a = roughness * roughness;
    let a2 = a * a;
    let f0 = mix(vec3<f32>(0.04), base.rgb, metallic);
    let diffuse_color = base.rgb * (1.0 - metallic) * light_map;

    // Direct sun.
    let f = f_schlick(f0, v_dot_h);
    let specular = d_ggx(n_dot_h, a2) * v_smith_ggx_correlated(n_dot_v, n_dot_l, a2) * f;
    let diffuse = (vec3<f32>(1.0) - f) * diffuse_color / PI;
    var shadow = 1.0;
    if n_dot_l > 0.0 {
        shadow = sun_shadow(in.world_pos, n, n_dot_l);
    }
    let direct = (diffuse + specular) * frame.sun_color.rgb * n_dot_l * shadow;

    // Hemispheric ambient: diffuse from the normal, specular from the (roughness-blurred)
    // reflection direction.
    let r = reflect(-v, n);
    let f_env = f0 + (max(vec3<f32>(1.0 - roughness), f0) - f0) * pow(1.0 - n_dot_v, 5.0);
    let ambient = diffuse_color * hemisphere(n.y)
        + f_env * hemisphere(mix(r.y, n.y, roughness)) * (1.0 - 0.5 * roughness);

    let color = direct + ambient;
    if ALPHA_MODE == 2u {
        return vec4<f32>(color * base.a, base.a);
    }
    return vec4<f32>(color, coverage);
}
