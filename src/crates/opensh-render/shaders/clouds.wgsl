// Volumetric clouds (documentation/rendering/clouds.md): a cloud layer between the cloud base
// and a top, ray-marched at half resolution for the main view's sky, then accumulated over
// frames. Prepended with frame.wgsl and weather.wgsl (src/pass/mod.rs): where the clouds are
// comes from the clouds the flat sky draws, so everything keyed to them (reflections,
// shadows, the light under the deck) stays where the volume's clouds are. Under the data's
// sky that is the data's cloud layer on the cloud dome (`wx_layer_*`: each weather type's
// texture, its transition, the dome's mapping, the texture's hue; `cl_layer_cover`);
// otherwise the deck's cloud map (`wx_cloud_level`: the cloud map, tiling, drift, cover,
// blend and transition, the clear-weather layer).
//
// fs_march writes the clouds along each view ray: rgb the light they send to the eye
// (premultiplied, through the air, or under the data's sky faded by the data's clouds fog as
// the flat layer is, `cl_layer_fog`), a their transmittance; and (second target) r the share
// of the sky they hide weighted by the air in front of them, g their mean distance (km).
// fs_resolve blends that with the reprojected history (or filters it when there is none);
// the sky pass composites the result over the sky (sky.wgsl `sky_clouded`).

struct Clouds {
    // The previous frame's clip from camera-relative world (rotation and projection only).
    prev_view_proj: mat4x4<f32>,
    // xyz: the previous camera relative to the current one (m); w: 1 = history usable.
    prev_cam: vec4<f32>,
    // Half-resolution target size and its reciprocal.
    size: vec4<f32>,
    // x: cloud base (m), y: thickness (m), z: extinction of the densest cloud (1/m),
    // w: frame number (jitter).
    layer: vec4<f32>,
    // xyz: unit direction towards the light on the layer; w: view march steps.
    light_dir: vec4<f32>,
    // rgb: that light's illuminance at the layer; w: the history's blend weight of the new
    // frame.
    light: vec4<f32>,
    // x: base noise repeats per cloud map tile, y: detail noise repeats per tile, z: the
    // clear-weather layer's thickness (m), w: overcast share of the shape (0 … 1).
    shape: vec4<f32>,
};

@group(1) @binding(0) var<uniform> clouds: Clouds;
// March: the tiling noise volumes (src/pass/clouds.rs, cloud_noise.wgsl).
@group(1) @binding(1) var noise_base: texture_3d<f32>;
@group(1) @binding(2) var noise_detail: texture_3d<f32>;
@group(1) @binding(3) var noise_samp: sampler;
// Resolve: this frame's march and the previous result.
@group(1) @binding(4) var raw_color: texture_2d<f32>;
@group(1) @binding(5) var raw_aux: texture_2d<f32>;
@group(1) @binding(6) var history_color: texture_2d<f32>;
@group(1) @binding(7) var history_aux: texture_2d<f32>;
@group(1) @binding(8) var history_samp: sampler;

// Erosion of the layer's shape by the base noise and by the detail noise. *Our fit*.
const CL_EROSION: f32 = 0.8;
const CL_DETAIL: f32 = 0.5;
// The base noise's vertical scale against its horizontal one: above 1 the billows are
// flatter than wide. *Our fit*.
const CL_NOISE_SQUASH: f32 = 2.0;
// The part of the remapped base noise's range in use (it lies in about 0.7 … 1),
// stretched to 0 … 1. *Our fit*.
const CL_NOISE_RANGE: vec2<f32> = vec2<f32>(0.72, 0.98);
// The eroding field where the noise has faded out (far away). *Our fit*.
const CL_FAR_FIELD: f32 = 0.6;
// Rise of the density over the shape past the erosion's threshold: a narrower rise gives
// firmer edges. *Our fit*.
const CL_RAMP: f32 = 0.1;
// Beyond these distances (m) the noise fades out and the clouds keep the map's shapes (they
// meet the far deck as the flat deck has them); the detail noise is only near.
const CL_NOISE_FAR: vec2<f32> = vec2<f32>(25000.0, 70000.0);
const CL_DETAIL_FAR: f32 = 20000.0;
// Longest stretch of the layer one view ray marches (m).
const CL_MAX_MARCH: f32 = 60000.0;
// Steps and first step (m) of the march towards the light; each step doubles.
const CL_LIGHT_STEPS: u32 = 6u;
const CL_LIGHT_STEP: f32 = 30.0;
// Two-lobe phase function: forward and back lobes and the back lobe's share. *Our fit*
// (forward silver lining against the sun, some light back towards it).
const CL_G_FORWARD: f32 = 0.8;
const CL_G_BACK: f32 = -0.25;
const CL_BACK_SHARE: f32 = 0.3;
// Multiple scattering octaves (after Wrenninge's approximation, as Hillaire 2016): each
// octave scales the light by a, the optical depth by b and the anisotropy by c. *Our fit*.
const CL_MS_A: f32 = 0.6;
const CL_MS_B: f32 = 0.25;
const CL_MS_C: f32 = 0.4;
// Light from the sea below the layer, as a share of the ground's radiance. *Our fit*.
const CL_GROUND: f32 = 0.5;
// The share of the sky light that reaches the layer's base against its top. *Our fit*.
const CL_BASE_SKY: f32 = 0.55;

fn cl_remap(v: f32, lo: f32, hi: f32) -> f32 {
    return clamp((v - lo) / max(hi - lo, 1e-4), 0.0, 1.0);
}

// Distances along a ray from height `h0` with up-component `mu` to the sphere at height
// `h` (the Earth's curve), nearest first; (-1, -1) when it misses. Stable for the large
// radius (products of roots instead of differences).
fn cl_shell(h0: f32, mu: f32, h: f32) -> vec2<f32> {
    let r0 = WX_EARTH_RADIUS + h0;
    let b = r0 * mu;
    let c = (h0 - h) * (2.0 * WX_EARTH_RADIUS + h0 + h);
    let disc = b * b - c;
    if disc < 0.0 {
        return vec2<f32>(-1.0);
    }
    let s = sqrt(disc);
    let q = select(-b - s, -b + s, b < 0.0);
    if abs(q) < 1e-6 {
        return vec2<f32>(0.0);
    }
    let t1 = q;
    let t2 = c / q;
    return vec2<f32>(min(t1, t2), max(t1, t2));
}

// Where the view ray along `dir` runs through the layer: (start, end) in metres from the
// camera (end <= start: it does not), for the camera below, inside or above it.
fn cl_segment(dir: vec3<f32>) -> vec2<f32> {
    let h0 = max(frame.camera_pos.y, 0.0);
    let base = clouds.layer.x;
    let top = base + clouds.layer.y;
    let inner = cl_shell(h0, dir.y, base);
    let outer = cl_shell(h0, dir.y, top);
    if h0 < base {
        return vec2<f32>(inner.y, outer.y);
    }
    var t0 = 0.0;
    if h0 >= top {
        if outer.x <= 0.0 {
            return vec2<f32>(0.0);
        }
        t0 = outer.x;
    }
    if inner.x > 0.0 {
        return vec2<f32>(t0, inner.x);
    }
    return vec2<f32>(t0, outer.y);
}

// Height above the sea of the camera-relative point `p` (the Earth's curve).
fn cl_height(p: vec3<f32>) -> f32 {
    let hy = max(frame.camera_pos.y, 0.0) + p.y;
    let y = WX_EARTH_RADIUS + hy;
    let d2 = p.x * p.x + p.z * p.z;
    return hy + d2 / (sqrt(y * y + d2) + y);
}

// Width of the broken clouds' interior ramp in the map's equalised density: a column's top
// rises from the footprint's edge over this much. *Our fit*.
const CL_INTERIOR: f32 = 0.45;
// The coverage at the map's cloud edge (the flat deck's edge), so the eroded clouds cover
// about as much sky as the flat deck. *Our fit*.
const CL_EDGE: f32 = 0.5;
// The interior is read from the map blurred to about this size (m): the data's cloud edges
// are sharp, and tops set from them stood as walls. *Our fit*.
const CL_INTERIOR_BLUR: f32 = 600.0;

// ---- The data's cloud layer (`wx_layer_*`) ------------------------------------------------
//
// The flat sky draws the layer on the cloud dome by the view's direction (`wx_dome_uv`). A
// column of the volume takes the layer's texel seen in the direction of the column's base
// from the eye, so a view ray meets the volume's clouds where the flat sky draws the
// layer's (exactly at the base; the column stands upright above it).

// Unit direction from the eye to the base of the column at camera-relative (x, z) `rel`
// (the Earth's curve lowers far bases towards the horizon).
fn cl_layer_dir(rel: vec2<f32>) -> vec3<f32> {
    let r2 = dot(rel, rel);
    let h = max(clouds.layer.x - max(frame.camera_pos.y, 0.0) - r2 / (2.0 * WX_EARTH_RADIUS), 1.0);
    return normalize(vec3<f32>(rel.x, h, rel.y));
}

// The layer's UV change per metre over the base at `r` metres from the eye (the larger of
// across and along the direction: near the horizon the dome stretches the texture along).
fn cl_layer_rate(r: f32) -> f32 {
    let h = max(clouds.layer.x - max(frame.camera_pos.y, 0.0) - r * r / (2.0 * WX_EARTH_RADIUS), 1.0);
    let el = degrees(atan2(h, r));
    // (Across: the dome's UV radius over the distance, not below the base's height: the
    // mapping keeps a small radius at the zenith.)
    let across = ds_cloud_ring(el) / max(r, h);
    let per_deg = abs(ds_cloud_ring(el + 1.0) - ds_cloud_ring(el - 1.0)) * 0.5;
    let along = per_deg * degrees(h / (r * r + h * h));
    return max(max(across, along), 1e-9);
}

// The layer's opacity at whole mip level `level` with smoothed texel weights (as
// `cl_smooth_level`).
fn cl_layer_smooth(uv: vec2<f32>, level: f32, texels: f32) -> f32 {
    let n = max(texels / exp2(level), 1.0);
    let x = uv * n - 0.5;
    let i = floor(x);
    let f = x - i;
    return wx_layer_raw((i + f * f * (3.0 - 2.0 * f) + 0.5) / n, level).a;
}

// The layer's opacity as coverage: half at twice the layer's mean opacity (at most 1, for
// opaque overcast), full beyond it, so the data's sparse cloud textures (stock's broken
// texture: mean 0.19, at most 0.78) cover about as much as they draw. *Our fit*.
fn cl_layer_density(a: f32) -> f32 {
    return a / max(min(2.0 * frame.weather.layer.z, 1.0), 1e-3);
}

// `cl_cover` from the data's cloud layer: x the layer's coverage at the footprint, w the
// smooth coverage (blurred as the deck's map is); no clear-weather sheet (the clear
// weather's own texture is the layer).
fn cl_layer_cover(p: vec3<f32>, fp: f32) -> vec4<f32> {
    let r = length(p.xz);
    let uv = wx_dome_uv(frame.camera_pos.xz, cl_layer_dir(p.xz));
    let texels = f32(textureDimensions(cloud_thin_tex).x);
    let rate = cl_layer_rate(r) * texels;
    let blur = clamp(log2(max(fp, CL_INTERIOR_BLUR) * rate), 0.0, 12.0);
    let lo = floor(blur);
    let a = mix(cl_layer_smooth(uv, lo, texels), cl_layer_smooth(uv, lo + 1.0, texels), blur - lo);
    let edge = cl_layer_density(a) - 0.5;
    let inside = clamp(edge / CL_INTERIOR + CL_EDGE, 0.0, 1.0);
    let deck = clamp(edge / 0.2 + 0.7, 0.0, 1.0);
    return vec4<f32>(cl_layer_density(a), 0.0, 0.0, mix(inside, deck, clouds.shape.w));
}

// The hue of the layer's texture over the column at camera-relative `p` (luminance 1,
// each channel at most 2): the volume's light already has the clouds' colour (`light`,
// `cloud_light`), the texture adds its own tint as the flat layer shows it.
fn cl_layer_tint(p: vec3<f32>, fp: f32) -> vec3<f32> {
    let uv = wx_dome_uv(frame.camera_pos.xz, cl_layer_dir(p.xz));
    let texels = f32(textureDimensions(cloud_thin_tex).x);
    let lod = clamp(log2(fp * cl_layer_rate(length(p.xz)) * texels), 0.0, 12.0);
    let c = wx_layer_raw(uv, lod);
    if c.a <= 1e-4 {
        return vec3<f32>(1.0);
    }
    let col = c.rgb / c.a;
    let l = luminance(col);
    if l <= 1e-4 {
        return vec3<f32>(1.0);
    }
    return min(col / l, vec3<f32>(2.0));
}

// The data's clouds fog share over the column at camera-relative `p`: `ds_cloud_fog` at
// the elevation the flat layer draws the column's clouds (the direction of its base from
// the eye, `cl_layer_dir`), so a nearer column fogs as the flat layer does higher up the
// dome and a far one as it does towards the horizon.
fn cl_layer_fog(p: vec3<f32>) -> f32 {
    let d = cl_layer_dir(p.xz);
    return ds_cloud_fog(degrees(asin(clamp(d.y, -1.0, 1.0))));
}

// Coverage of the layer's column at camera-relative `p` from the cloud map (x: the deck's
// density 0 … 1, as `wx_cloud_level`; y: its detail; z: the clear-weather layer's optical
// depth; w: how far inside a cloud the column is, 0 … 1, which sets its height).
fn cl_smooth_level(xz: vec2<f32>, level: f32, texels: f32) -> f32 {
    let n = max(texels / exp2(level), 1.0);
    let x = wx_cloud_uv(xz) * n - 0.5;
    let i = floor(x);
    let f = x - i;
    let smooth_uv = (i + f * f * (3.0 - 2.0 * f) + 0.5) / n;
    return textureSampleLevel(cloud_tex, cloud_samp, smooth_uv, level).r;
}

// The deck map's mip level for a footprint of `fp` metres (1024-texel tiles).
fn cl_map_lod(fp: f32) -> f32 {
    return clamp(log2(fp * frame.weather.cloud_map.z * 1024.0), 0.0, 12.0);
}

// The column's coverage at camera-relative `p` seen with a footprint of `fp` metres: from
// the data's cloud layer under the data's sky, else from the deck's map.
fn cl_cover(p: vec3<f32>, fp: f32) -> vec4<f32> {
    if wx_layer_on() {
        return cl_layer_cover(p, fp);
    }
    let lod = cl_map_lod(fp);
    let xz = frame.camera_pos.xz + p.xz;
    let t = textureSampleLevel(cloud_tex, cloud_samp, wx_cloud_uv(xz), lod);
    let mn = textureSampleLevel(cloud_tex, cloud_samp, wx_macro_uv(xz), max(lod - 2.0, 0.0)).b;
    let d = wx_cloud_density(t, mn, xz, wx_thin_level(xz, lod));
    // (A whole mip level read with smoothed texel weights: plain bilinear weights left
    // faceted, cone-shaped tops.)
    // The level blends smoothly between the two whole levels around it: a level picked
    // per sample (it follows the march's footprint) stepped the clouds' heights in
    // terraces and walls.
    let texels = f32(textureDimensions(cloud_tex).x);
    let blur = max(lod, log2(CL_INTERIOR_BLUR * frame.weather.cloud_map.z * texels));
    let lo = floor(blur);
    let tb = mix(cl_smooth_level(xz, lo, texels), cl_smooth_level(xz, lo + 1.0, texels), blur - lo);
    let m = clamp(tb + (mn - 0.5) * 0.35, 0.0, 1.0);
    let edge = m - (1.0 - frame.weather.clouds.x);
    let inside = clamp(edge / CL_INTERIOR + CL_EDGE, 0.0, 1.0);
    let deck = clamp(edge / 0.2 + 0.7, 0.0, 1.0);
    return vec4<f32>(d, mix(inside, deck, clouds.shape.w));
}

// The layer's extinction (1/m) at camera-relative `p`, height `h`, with the column's
// coverage `cov`; `dist` from the camera fades the noise; `detail` adds the fine noise.
fn cl_extinction(p: vec3<f32>, h: f32, cov: vec4<f32>, dist: f32, detail: bool) -> f32 {
    let hb = h - clouds.layer.x;
    let hf = hb / clouds.layer.y;
    if hf < 0.0 || hf > 1.0 {
        return 0.0;
    }
    // The clear-weather layer: a thin sheet at the base with its own optical depth.
    var sigma = 0.0;
    if cov.z > 0.0 && hb < clouds.shape.z {
        sigma = cov.z / clouds.shape.z;
    }
    // The smooth coverage field (the blurred map; the map's own sharp mask, extruded
    // upward, drew the sides as curtains of vertical streaks).
    let c = cov.w;
    if c <= 0.0 {
        return sigma;
    }
    let over = clouds.shape.w;
    // The height profile: a flat base, a rounded top lower where the coverage is thin
    // (tops narrower than bases); the overcast deck fills the layer.
    let top = mix(mix(0.3, 1.0, c), 1.0, over);
    let g = smoothstep(0.0, mix(0.1, 0.25, over), hf) * (1.0 - smoothstep(top * mix(0.3, 0.6, over), top, hf));
    if g <= 0.0 {
        return sigma;
    }
    // Erode the (height-shaped) coverage with the noise drifting with the cloud map
    // (world-anchored, tiling with it; after Schneider 2015), so the silhouettes are the
    // noise's billows. Far away the noise fades out and the clouds keep the map's smooth
    // shapes.
    let fade = 1.0 - smoothstep(CL_NOISE_FAR.x, CL_NOISE_FAR.y, dist);
    let uv = wx_cloud_uv(frame.camera_pos.xz + p.xz);
    let cell = 1.0 / (frame.weather.cloud_map.z * clouds.shape.x);
    let uvw = vec3<f32>(uv.x * clouds.shape.x, hb / cell * CL_NOISE_SQUASH, uv.y * clouds.shape.x);
    let n = textureSampleLevel(noise_base, noise_samp, uvw, 0.0);
    let fbm = n.g * 0.625 + n.b * 0.25 + n.a * 0.125;
    let pw = cl_remap(cl_remap(n.r, fbm - 1.0, 1.0), CL_NOISE_RANGE.x, CL_NOISE_RANGE.y);
    let base_noise = mix(CL_FAR_FIELD, pw, fade);
    let field = c * g - (1.0 - base_noise) * CL_EROSION;
    var d = cl_remap(field, 0.0, CL_RAMP);
    if detail && d > 0.0 && dist < CL_DETAIL_FAR {
        let dcell = 1.0 / (frame.weather.cloud_map.z * clouds.shape.y);
        let duv = vec3<f32>(uv.x * clouds.shape.y, hb / dcell * CL_NOISE_SQUASH, uv.y * clouds.shape.y);
        let dn = textureSampleLevel(noise_detail, noise_samp, duv, 0.0);
        let dfbm = dn.r * 0.625 + dn.g * 0.25 + dn.b * 0.125;
        // Wispy at the base, billowy higher up.
        let dmod = mix(dfbm, 1.0 - dfbm, clamp(hf * 6.0, 0.0, 1.0));
        let near = 1.0 - smoothstep(CL_DETAIL_FAR * 0.5, CL_DETAIL_FAR, dist);
        d = cl_remap(d, dmod * CL_DETAIL * near * fade, 1.0);
    }
    return sigma + d * clouds.layer.z;
}

// Optical depth from camera-relative `p` towards the light (a short march with growing
// steps through the cheaper density: coarser map level, no detail).
fn cl_light_depth(p: vec3<f32>, fp: f32, dist: f32) -> f32 {
    let l = clouds.light_dir.xyz;
    var tau = 0.0;
    var s = 0.0;
    var stride = CL_LIGHT_STEP * clamp(clouds.layer.y / 1200.0, 0.5, 2.0);
    for (var i = 0u; i < CL_LIGHT_STEPS; i++) {
        let q = p + l * (s + 0.5 * stride);
        let h = cl_height(q);
        if h > clouds.layer.x + clouds.layer.y {
            break;
        }
        let cov = cl_cover(q, fp * 2.0);
        tau += cl_extinction(q, h, cov, dist, false) * stride;
        s += stride;
        stride *= 2.0;
    }
    return tau;
}

// Two-lobe Henyey-Greenstein phase with anisotropy scaled by `k`.
fn cl_phase(cos_t: f32, k: f32) -> f32 {
    return mix(wx_hg(CL_G_FORWARD * k, cos_t), wx_hg(CL_G_BACK * k, cos_t), CL_BACK_SHARE);
}

// The direct light scattered towards the eye at a point with optical depth `tau` to the
// light (several scattering orders), with the powder darkening of thin, sun-facing edges.
fn cl_direct(tau: f32, cos_t: f32, sigma: f32) -> f32 {
    var sum = 0.0;
    var a = 1.0;
    var b = 1.0;
    var k = 1.0;
    for (var i = 0; i < 3; i++) {
        sum += a * cl_phase(cos_t, k) * exp(-b * tau);
        a *= CL_MS_A;
        b *= CL_MS_B;
        k *= CL_MS_C;
    }
    // Beer-powder (Schneider 2015): thin edges look darker away from the light.
    let powder = 1.0 - exp(-2.0 * sigma * 60.0);
    return sum * mix(powder, 1.0, 0.5 + 0.5 * cos_t);
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VsOut {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    var out: VsOut;
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

// The view direction through screen position `uv` (0 … 1, y down).
fn cl_view(uv: vec2<f32>) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let far = frame.sky_inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    return normalize(far.xyz / far.w);
}

struct Out {
    @location(0) color: vec4<f32>,
    @location(1) aux: vec4<f32>,
};

// The flat deck seen along `dir` (beyond the march's reach, at the far deck's distance;
// `pixel` the pixel's angle): the deck's map shaded as the flat deck, or the data's layer
// as coverage of the deck's shade.
fn cl_far_deck(dir: vec3<f32>, pixel: f32) -> Out {
    var out: Out;
    let deck = wx_deck_point(dir);
    if deck.z <= 0.0 {
        out.color = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        out.aux = vec4<f32>(0.0, WX_DECK_FAR * 0.001, 0.0, 0.0);
        return out;
    }
    var c: vec4<f32>;
    if wx_layer_on() {
        let l = wx_layer_raw(wx_dome_uv(frame.camera_pos.xz, dir), wx_layer_lod(dir, pixel));
        c = wx_cloud_shade(dir, vec3<f32>(clamp(cl_layer_density(l.a), 0.0, 1.0), 0.5, 0.0));
    } else {
        c = wx_cloud_shade(dir, wx_cloud_level_filtered(deck.xy, cl_map_lod(WX_DECK_FAR * pixel / max(dir.y, 0.05))));
    }
    var air = exp(-deck.z / WX_AIR_SCALE);
    if wx_layer_data_fog() {
        // The data's clouds fog along `dir`, as the flat layer there (no air fade).
        let f = ds_cloud_fog(degrees(asin(clamp(dir.y, -1.0, 1.0))));
        c = vec4<f32>(mix(c.rgb, frame.data_sky.band_color.rgb * c.a, f), c.a);
        air = 1.0;
    }
    out.color = vec4<f32>(c.rgb * air, 1.0 - c.a);
    out.aux = vec4<f32>(c.a * air, deck.z * 0.001, 0.0, 0.0);
    return out;
}

@fragment
fn fs_march(in: VsOut) -> Out {
    let dir = cl_view(in.uv);
    // A half-resolution pixel's angle (before any branch).
    let pixel = max(length(dpdx(dir)), length(dpdy(dir)));
    var out: Out;
    out.color = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    out.aux = vec4<f32>(0.0, 20.0, 0.0, 0.0);
    let seg = cl_segment(dir);
    var t0 = max(seg.x, 0.0);
    let t1 = min(seg.y, WX_FAR);
    if t1 <= t0 {
        return out;
    }
    if t0 >= WX_DECK_FAR {
        // Far beyond the march: the deck as drawn flat (as the flat deck meets the horizon).
        return cl_far_deck(dir, pixel);
    }
    let len = min(t1 - t0, CL_MAX_MARCH);
    let steps = u32(clouds.light_dir.w);
    let n = f32(steps);
    // Per-pixel white-noise jitter, new each frame (interleaved gradient noise varies
    // mostly along x: with long steps it drew the cloud sides as vertical stripes).
    let jitter = wx_hash(vec3<u32>(vec2<u32>(in.clip.xy), u32(clouds.layer.w))).x;
    let w = frame.weather;
    let l = clouds.light_dir.xyz;
    let cos_t = dot(dir, l);
    // Light from above the layer (the deck's: sun, sky and moon, greyed and tinted as
    // the deck's) and from the sea below.
    let top_light = w.cloud_light.rgb / WX_PI;
    let ground = frame.ground_color.rgb * CL_GROUND;
    var transmit = 1.0;
    var light = vec3<f32>(0.0);
    var hidden_air = 0.0;
    // The data's clouds fog replaces the air's fade (as the flat layer's, `wx_layer_over`).
    let data_fog = wx_layer_data_fog();
    let fog_color = frame.data_sky.band_color.rgb;
    var dist_sum = 0.0;
    var weight_sum = 0.0;
    for (var i = 0u; i < steps; i++) {
        // Steps growing with distance (a square law): short near the camera, where the
        // clouds' sides are seen at full size.
        let s = (f32(i) + jitter) / n;
        let t = t0 + len * s * s;
        let dt = len * 2.0 * max(s, 0.5 / n) / n;
        let p = dir * t;
        let h = cl_height(p);
        let fp = max(t * pixel, dt * 0.25);
        let cov = cl_cover(p, fp);
        if cov.w <= 0.0 && cov.z <= 0.0 {
            continue;
        }
        let sigma = cl_extinction(p, h, cov, t, true);
        if sigma <= 0.0 {
            continue;
        }
        let hf = clamp((h - clouds.layer.x) / clouds.layer.y, 0.0, 1.0);
        // Diffuse light through the column above (the deck's two-stream rule): the deck's
        // own brightness at the base, the full top light at the top.
        let tau_col = cov.w * w.clouds.z + cov.z;
        let tau_above = tau_col * (1.0 - hf);
        let diffuse = 1.0 / (1.0 + 0.1125 * tau_above);
        // (The sky light reaches a base from a narrower piece of sky than a top: bases
        // darker than the tops.)
        let ambient = top_light * diffuse * mix(CL_BASE_SKY, 1.0, hf) + ground * (1.0 - hf);
        // The data's clouds fog over the column (all fog: no light march).
        var fog = 0.0;
        if data_fog {
            fog = cl_layer_fog(p);
        }
        var sun = vec3<f32>(0.0);
        if fog < 1.0 && clouds.light.r + clouds.light.g + clouds.light.b > 0.0 {
            let tau_l = cl_light_depth(p, fp, t);
            sun = clouds.light.rgb * cl_direct(tau_l, cos_t, sigma);
        }
        // The data's layer's own hue (none for the deck's map).
        var tint = vec3<f32>(1.0);
        if wx_layer_on() {
            tint = cl_layer_tint(p, fp);
        }
        let step_t = exp(-sigma * dt);
        // The volume's light, faded into the tables' `FogColor` by the data's clouds fog
        // (the flat layer's colour there); else through the air.
        let scattered = mix((sun + ambient) * tint, fog_color, fog) * (1.0 - step_t);
        var air = exp(-t / WX_AIR_SCALE);
        if data_fog {
            air = 1.0;
        }
        let share = transmit * (1.0 - step_t);
        light += transmit * scattered * air;
        hidden_air += share * air;
        dist_sum += share * t;
        weight_sum += share;
        transmit *= step_t;
        if transmit < 0.01 {
            break;
        }
    }
    out.color = vec4<f32>(light, transmit);
    var mean = 20000.0;
    if weight_sum > 1e-4 {
        mean = dist_sum / weight_sum;
    }
    out.aux = vec4<f32>(hidden_air, mean * 0.001, 0.0, 0.0);
    return out;
}

// ---- Resolve ----------------------------------------------------------------------------

fn cl_raw(p: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(clouds.size.xy);
    return textureLoad(raw_color, clamp(p, vec2<i32>(0), size - 1), 0);
}

fn cl_raw_aux(p: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(clouds.size.xy);
    return textureLoad(raw_aux, clamp(p, vec2<i32>(0), size - 1), 0);
}

@fragment
fn fs_resolve(in: VsOut) -> Out {
    let p = vec2<i32>(in.clip.xy);
    // The 3 × 3 neighbourhood: a lightly filtered value and the colour box.
    var filt = vec4<f32>(0.0);
    var filt_aux = vec4<f32>(0.0);
    var lo = vec4<f32>(1e9);
    var hi = vec4<f32>(-1e9);
    var lo_a = vec4<f32>(1e9);
    var hi_a = vec4<f32>(-1e9);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            // (A light cross: the clouds stay sharp; the march's jitter is fine-grained.)
            let wgt = select(select(0.0, 0.125, abs(x) + abs(y) == 1), 0.5, x == 0 && y == 0);
            let c = cl_raw(p + vec2<i32>(x, y));
            let a = cl_raw_aux(p + vec2<i32>(x, y));
            filt += c * wgt;
            filt_aux += a * wgt;
            lo = min(lo, c);
            hi = max(hi, c);
            lo_a = min(lo_a, a);
            hi_a = max(hi_a, a);
        }
    }
    var out: Out;
    out.color = filt;
    out.aux = filt_aux;
    if clouds.prev_cam.w < 0.5 {
        return out;
    }
    // Reproject: the clouds' point at their mean distance, seen from the previous camera.
    let centre = cl_raw_aux(p);
    let dir = cl_view(in.uv);
    let world = dir * (centre.g * 1000.0) - clouds.prev_cam.xyz;
    let clip = clouds.prev_view_proj * vec4<f32>(world, 1.0);
    if clip.w <= 0.0 {
        return out;
    }
    let ndc = clip.xy / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) {
        return out;
    }
    // The history clamped into this frame's box (a little widened: the march is noisy).
    let spread = (hi - lo) * 0.25;
    let spread_a = (hi_a - lo_a) * 0.25;
    let hist = clamp(textureSampleLevel(history_color, history_samp, uv, 0.0), lo - spread, hi + spread);
    let hist_a = clamp(textureSampleLevel(history_aux, history_samp, uv, 0.0), lo_a - spread_a, hi_a + spread_a);
    let k = clouds.light.w;
    out.color = mix(hist, filt, k);
    out.aux = mix(hist_a, filt_aux, k);
    return out;
}
