// Volumetric clouds (documentation/rendering/clouds.md): a cloud layer between the cloud base
// and a top, ray-marched and accumulated over frames. This file holds what the marches share
// (the layer's density and light); the entry points are in clouds_march.wgsl. Prepended with
// frame.wgsl and weather.wgsl (src/pass/mod.rs): where the clouds are comes from the clouds
// the flat sky draws, so everything keyed to them stays where the volume's clouds are. Under
// the data's sky that is the data's cloud layer on the cloud dome (`wx_layer_*`: each weather
// type's texture, its transition, the dome's mapping, the texture's colour; `cl_layer_cover`);
// otherwise the deck's cloud map (`wx_cloud_level`: the cloud map, tiling, drift, cover,
// blend and transition, the clear-weather layer).
//
// References: Schneider and Vos 2015 and Schneider 2017 (the layer's shape, erosion,
// Beer-powder), Hillaire 2016 (energy-conserving integration, Beer shadow maps), Wrenninge,
// Kulla and Lundqvist 2013 (multiple scattering octaves), Salvi 2016 (variance clipping),
// Wolfe et al. 2022 (spatiotemporal blue noise; the texture is our own).
//
// Parts follow takram three-geospatial's clouds package (packages/clouds/src/shaders:
// clouds.glsl `sampleMedia`, the detail-erosion step and its modifier in `cl_extinction`;
// clouds.frag `approximateMultipleScattering` and the powder term, in `cl_direct`), MIT licence,
// Copyright (c) 2024 Shota Matsuda; the full notice is in THIRD-PARTY-NOTICES.md.

struct Clouds {
    // The previous frame's clip from camera-relative world (rotation and projection only).
    prev_view_proj: mat4x4<f32>,
    // xyz: the previous camera relative to the current one (m); w: 1 = history usable.
    prev_cam: vec4<f32>,
    // xy: the picture's size (pixels); z: the march's scale (1: every pixel of the picture;
    // 2: one pixel of each 2 x 2 block, `jitter.xy`); w: 1 = the panorama round the camera
    // (weather.wgsl `wx_pano_dir`), 0 = the camera's view.
    size: vec4<f32>,
    // x: cloud base (m), y: thickness (m), z: extinction of the densest cloud (1/m),
    // w: the blue-noise slice of this frame.
    layer: vec4<f32>,
    // xyz: unit direction towards the light on the layer; w: view march steps.
    light_dir: vec4<f32>,
    // rgb: that light's illuminance at the layer; w: the history's blend weight of the new
    // frame.
    light: vec4<f32>,
    // x: base noise repeats per cloud map tile, y: detail noise repeats per tile, z: the
    // clear-weather layer's thickness (m), w: overcast share of the shape (0 … 1).
    shape: vec4<f32>,
    // xy: the pixel of each block marched this frame (scale 2); zw: the blue-noise tile's
    // shift this cycle of its slices (texels).
    jitter: vec4<f32>,
    // x: the storm deck's share of the shape (0 … 1); yzw: unused.
    storm: vec4<f32>,
};

@group(1) @binding(0) var<uniform> clouds: Clouds;
// March: the tiling noise volumes (src/pass/clouds/noise.rs, cloud_noise.wgsl).
@group(1) @binding(1) var noise_base: texture_3d<f32>;
@group(1) @binding(2) var noise_detail: texture_3d<f32>;
@group(1) @binding(3) var noise_samp: sampler;
// Resolve: this frame's march and the previous result.
@group(1) @binding(4) var raw_color: texture_2d<f32>;
@group(1) @binding(5) var raw_aux: texture_2d<f32>;
@group(1) @binding(6) var history_color: texture_2d<f32>;
@group(1) @binding(7) var history_aux: texture_2d<f32>;
@group(1) @binding(8) var history_samp: sampler;
// March: spatiotemporal blue noise (src/pass/clouds/blue_noise.rs), a tile of 64² texels
// per slice, one slice a frame.
@group(1) @binding(9) var blue_noise: texture_3d<f32>;

// Erosion of the layer's shape by the base noise and by the detail noise. *Our fit*.
const CL_EROSION: f32 = 0.8;
const CL_DETAIL: f32 = 0.5;
// The erosion left in a full overcast or storm deck (a continuous layer: no holes), and in
// the data's clouds fog (soft wisps). *Our fit*.
const CL_EROSION_OVERCAST: f32 = 0.35;
const CL_EROSION_FOG: f32 = 0.3;
// The base noise's vertical scale against its horizontal one: above 1 the billows are
// flatter than wide; 1: round billows, as three-geospatial's.
const CL_NOISE_SQUASH: f32 = 1.0;
// The part of the remapped base noise's range in use (it lies in about 0.7 … 1),
// stretched to 0 … 1. *Our fit*.
const CL_NOISE_RANGE: vec2<f32> = vec2<f32>(0.72, 0.98);
// The eroding field where the noise has faded out (far away). *Our fit*.
const CL_FAR_FIELD: f32 = 0.6;
// Rise of the density over the shape past the erosion's threshold: a narrower rise gives
// firmer edges; the rise in a full overcast deck and where the data's clouds fog is total
// (there only the opacity shows: a wide rise keeps the flat layer's soft wisps). *Our fit*.
const CL_RAMP: f32 = 0.26;
const CL_RAMP_OVERCAST: f32 = 0.3;
const CL_RAMP_FOG: f32 = 0.6;
// The density at a cloud's base against its mean (rising with height to twice the mean less
// this at the top): soft, see-through bases under firm tops. *Our fit* (after the usual
// linear density profile of cumulus).
const CL_BASE_DENSITY: f32 = 0.4;
// How far a full overcast or storm deck's underside hangs below the layer's middle base, as
// a share of the thickness, by the base noise (an uneven underside). *Our fit*.
const CL_UNDERSIDE: f32 = 0.3;
// The lowest tops of a storm deck against the layer's top (towers between them, by the
// macro noise). *Our fit*.
const CL_STORM_TOPS: f32 = 0.55;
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
// Multiple scattering octaves (after Wrenninge, Kulla and Lundqvist 2013, as Hillaire
// 2016): each octave scales the light by a, the optical depth by b and the anisotropy by c.
// a <= b keeps every octave a medium that scatters no more than it takes out (its albedo
// (a / b)^i <= 1; a test holds it: src/pass/clouds/tests.rs). *Our fit* within that.
const CL_MS_OCTAVES: i32 = 8;
const CL_MS_A: f32 = 0.5;
const CL_MS_B: f32 = 0.5;
const CL_MS_C: f32 = 0.5;
// The powder term's strength and its exponent (m): three-geospatial's values.
const CL_POWDER: vec2<f32> = vec2<f32>(0.8, 150.0);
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
// are sharp, and tops set from them stood as walls; where the data's clouds fog is total
// (only the opacity shows) the layer is read this fine instead. *Our fit*.
const CL_INTERIOR_BLUR: f32 = 600.0;
const CL_FOG_BLUR: f32 = 200.0;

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

// `cl_cover` from the data's cloud layer: x the layer's coverage at the footprint, y the
// layer's own opacity there, w the smooth coverage (blurred as the deck's map is); no
// clear-weather sheet (the clear weather's own texture is the layer). `fog`: the data's
// clouds fog share over the column (`cl_layer_fog`): in it the coverage follows the opacity
// without a threshold, read finer.
fn cl_layer_cover(p: vec3<f32>, fp: f32, fog: f32) -> vec4<f32> {
    let r = length(p.xz);
    let uv = wx_dome_uv(frame.camera_pos.xz, cl_layer_dir(p.xz));
    let texels = f32(textureDimensions(cloud_thin_tex).x);
    let rate = cl_layer_rate(r) * texels;
    let blur = clamp(log2(max(fp, mix(CL_INTERIOR_BLUR, CL_FOG_BLUR, fog)) * rate), 0.0, 12.0);
    let lo = floor(blur);
    let a = mix(cl_layer_smooth(uv, lo, texels), cl_layer_smooth(uv, lo + 1.0, texels), blur - lo);
    let dens = cl_layer_density(a);
    let edge = dens - 0.5;
    let inside = clamp(edge / CL_INTERIOR + CL_EDGE, 0.0, 1.0);
    // A full overcast or storm deck covers wherever the layer has any opacity (no holes
    // where the flat layer draws cloud), thicker where it is denser.
    let deck = clamp(dens * 1.6, 0.0, 1.0);
    let lit = mix(inside, deck, clouds.shape.w);
    return vec4<f32>(dens, a, 0.0, mix(lit, clamp(a, 0.0, 1.0), fog));
}

// The flat layer's colour over the column at camera-relative `p` as stored (the texture's
// own colour times the tables' `CloudsColor`, a display colour; alpha-weighted over the
// footprint `fp`): the volume's clouds are lit relative to it (`cl_shade`), so a cloud
// seen from below has the colour the data gives that weather and sun height. w: 0 where
// the layer has no colour to give (a clear texel: white stands in).
fn cl_layer_color(p: vec3<f32>, fp: f32) -> vec4<f32> {
    let uv = wx_dome_uv(frame.camera_pos.xz, cl_layer_dir(p.xz));
    let texels = f32(textureDimensions(cloud_thin_tex).x);
    let lod = clamp(log2(fp * cl_layer_rate(length(p.xz)) * texels), 0.0, 12.0);
    var c = wx_layer_level(uv, lod);
    if c.a <= 0.02 {
        // A thin spot: the colour of the clouds round it.
        c = wx_layer_level(uv, max(lod, 5.0));
    }
    if c.a <= 1e-4 {
        return vec4<f32>(0.8, 0.8, 0.8, 0.0);
    }
    return vec4<f32>(c.rgb / c.a, 1.0);
}

// The data's clouds fog share over the column at camera-relative `p`: `ds_cloud_fog` at
// the elevation the flat layer draws the column's clouds (the direction of its base from
// the eye, `cl_layer_dir`), so a nearer column fogs as the flat layer does higher up the
// dome and a far one as it does towards the horizon. 0 without the data's fog ends.
fn cl_layer_fog(p: vec3<f32>) -> f32 {
    if !wx_layer_data_fog() {
        return 0.0;
    }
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
// the data's cloud layer under the data's sky (`fog`: its clouds fog share there), else
// from the deck's map.
fn cl_cover(p: vec3<f32>, fp: f32, fog: f32) -> vec4<f32> {
    if wx_layer_on() {
        return cl_layer_cover(p, fp, fog);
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

// The top of a column of coverage `c` as a share of the layer's thickness: lower where the
// coverage is thin (tops narrower than bases); the overcast deck fills the layer.
fn cl_top(c: f32) -> f32 {
    return mix(mix(0.3, 1.0, c), 1.0, clouds.shape.w);
}

// The macro noise (the cloud map's slow channel) over camera-relative `p`: the storm
// deck's towers.
fn cl_macro(p: vec3<f32>) -> f32 {
    return textureSampleLevel(cloud_tex, cloud_samp, wx_macro_uv(frame.camera_pos.xz + p.xz), 3.0).b;
}

// The share of a fogged column's height its profile fills (the mean of the base's rise and
// the top's fall): `cl_extinction` spreads the layer's optical depth over it; and how much
// the noise mottles the fogged density. *Our fit* (the fogged volume's mean opacity against
// the flat layer's).
const CL_FOG_FILL: f32 = 0.31;
const CL_FOG_NOISE: f32 = 0.7;

// The layer's extinction (1/m) at camera-relative `p`, height `h`, with the column's
// coverage `cov`; `dist` from the camera fades the noise; `detail` adds the fine noise;
// `fog` the data's clouds fog share over the column (0 … 1): as it goes total only the
// clouds' opacity is left to see, so the column turns into the flat layer's soft opacity
// (no threshold, a wide rise, as thick as the layer is opaque there).
fn cl_extinction(p: vec3<f32>, h: f32, cov: vec4<f32>, dist: f32, detail: bool, fog: f32) -> f32 {
    let hb = h - clouds.layer.x;
    let hf = hb / clouds.layer.y;
    if hf < 0.0 || hf > 1.0 {
        return 0.0;
    }
    let layered = wx_layer_on();
    // The clear-weather layer: a thin sheet at the base with its own optical depth.
    var sigma = 0.0;
    if !layered && cov.z > 0.0 && hb < clouds.shape.z {
        sigma = cov.z / clouds.shape.z;
    }
    // The smooth coverage field (the blurred map; the map's own sharp mask, extruded
    // upward, drew the sides as curtains of vertical streaks).
    let c = cov.w;
    if c <= 0.0 {
        return sigma;
    }
    let over = clouds.shape.w;
    let storm = clouds.storm.x;
    // The noise drifting with the cloud map (world-anchored, tiling with it). Far away it
    // fades out and the clouds keep the map's smooth shapes.
    let fade = 1.0 - smoothstep(CL_NOISE_FAR.x, CL_NOISE_FAR.y, dist);
    let uv = wx_cloud_uv(frame.camera_pos.xz + p.xz);
    let cell = 1.0 / (frame.weather.cloud_map.z * clouds.shape.x);
    let uvw = vec3<f32>(uv.x * clouds.shape.x, hb / cell * CL_NOISE_SQUASH, uv.y * clouds.shape.x);
    let n = textureSampleLevel(noise_base, noise_samp, uvw, 0.0);
    let fbm = n.g * 0.625 + n.b * 0.25 + n.a * 0.125;
    let pw = cl_remap(cl_remap(n.r, fbm - 1.0, 1.0), CL_NOISE_RANGE.x, CL_NOISE_RANGE.y);
    let base_noise = mix(CL_FAR_FIELD, pw, fade);
    // The height profile: a flat base, a rounded top lower where the coverage is thin
    // (tops narrower than bases); the overcast deck fills the layer, its underside uneven
    // (hanging lower where the noise's cells are dense); a storm deck's tops stand as
    // towers by the macro noise.
    var top = cl_top(c);
    if storm > 0.0 {
        top = mix(top, mix(CL_STORM_TOPS, 1.0, smoothstep(0.35, 0.75, cl_macro(p))), storm);
    }
    let under = CL_UNDERSIDE * over * (1.0 - fog) * (1.0 - n.g) * fade;
    let g = smoothstep(under, under + mix(0.1, 0.25, over), hf) * (1.0 - smoothstep(top * mix(0.3, 0.6, over), top, hf));
    if g <= 0.0 {
        return sigma;
    }
    // Erode the (height-shaped) coverage with the noise (after Schneider 2015), so the
    // silhouettes are the noise's billows; less in a continuous deck and in the data's fog.
    let erosion = mix(mix(CL_EROSION, CL_EROSION_OVERCAST, over), CL_EROSION_FOG, fog);
    let ramp = mix(mix(CL_RAMP, CL_RAMP_OVERCAST, over), CL_RAMP_FOG, fog);
    let field = c * g - (1.0 - base_noise) * erosion;
    var d = cl_remap(field, 0.0, ramp);
    if d <= 0.0 && fog <= 0.0 {
        return sigma;
    }
    if d > 0.0 && dist < CL_DETAIL_FAR {
        // The fine noise erodes the density; without it (the marches towards the light)
        // its mean does, so they find the optical depth the view's march does.
        var dmod = 0.5;
        if detail {
            let dcell = 1.0 / (frame.weather.cloud_map.z * clouds.shape.y);
            let duv = vec3<f32>(uv.x * clouds.shape.y, hb / dcell * CL_NOISE_SQUASH, uv.y * clouds.shape.y);
            let dn = textureSampleLevel(noise_detail, noise_samp, duv, 0.0);
            let dfbm = dn.r * 0.625 + dn.g * 0.25 + dn.b * 0.125;
            // Wispy at the base, billowy higher up (three-geospatial's modifier).
            dmod = mix(pow(dfbm, 6.0), 1.0 - dfbm, cl_remap(hf, 0.2, 0.4));
        }
        let near = 1.0 - smoothstep(CL_DETAIL_FAR * 0.5, CL_DETAIL_FAR, dist);
        // (The density doubled before the erosion, as takram three-geospatial's detail
        // step does: the core stays solid, the edges fray.)
        let amount = near * fade;
        d = cl_remap(d * mix(1.0, 2.0, amount), dmod * CL_DETAIL * amount, 1.0);
    }
    // Denser with height inside the column (its mean kept).
    let hn = clamp(hf / max(top, 0.05), 0.0, 1.0);
    d *= CL_BASE_DENSITY + 2.0 * (1.0 - CL_BASE_DENSITY) * hn;
    var lit = d * clouds.layer.z;
    if layered && fog > 0.0 {
        // In the data's fog the column is as opaque along the view as the flat layer is
        // there (its opacity `cov.y`), whatever the view's slant: no threshold, the layer's
        // optical depth spread over the column's height (the profile's share of it,
        // CL_FOG_FILL), times the sine of the elevation the column's base is seen at; the
        // noise only mottles it (its mean kept).
        let tau = -log(1.0 - min(cov.y, 0.98));
        let slant = max(cl_layer_dir(p.xz).y, 0.02);
        let soft = g * (1.0 + CL_FOG_NOISE * (2.0 * base_noise - 1.0)) * (CL_BASE_DENSITY + 2.0 * (1.0 - CL_BASE_DENSITY) * hn);
        lit = mix(lit, soft * tau * slant / (clouds.layer.y * top * CL_FOG_FILL), fog);
    }
    return sigma + lit;
}

// Optical depth from camera-relative `p` towards the light (a short march with growing
// steps through the cheaper density: coarser map level, no detail).
fn cl_light_depth(p: vec3<f32>, fp: f32, dist: f32, fog: f32) -> f32 {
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
        let cov = cl_cover(q, fp * 2.0, fog);
        tau += cl_extinction(q, h, cov, dist, false, fog) * stride;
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
    for (var i = 0; i < CL_MS_OCTAVES; i++) {
        sum += a * cl_phase(cos_t, k) * exp(-b * tau);
        a *= CL_MS_A;
        b *= CL_MS_B;
        k *= CL_MS_C;
    }
    // Beer-powder (Schneider 2015, in three-geospatial's form): thin parts scatter less.
    return sum * (1.0 - CL_POWDER.x * exp(-sigma * CL_POWDER.y));
}

// The light the layer's base sends down under the weather's deck, by the model (the deck's
// two-stream rule through its optical depth, the sea's light from below): what the data's
// cloud colour stands for (`cl_shade`).
fn cl_reference() -> f32 {
    let w = frame.weather;
    let over = clouds.shape.w;
    let diffuse = 1.0 / (1.0 + 0.1125 * w.clouds.z * mix(0.5, 1.0, over));
    let base = luminance(w.cloud_light.rgb / WX_PI * diffuse * CL_BASE_SKY + frame.ground_color.rgb * CL_GROUND);
    // Broken clouds show their lit tops and sides: the data's colour stands for a cloud in
    // the light (its shadowed parts and base come out darker); a deck seen from below shows
    // a little into its brighter inside.
    // (A low light reaches less of what the eye sees of a cloud: less of it in the reference.)
    let lit = luminance(cl_sky_light() / WX_PI) * CL_REFERENCE_LIT
        + luminance(clouds.light.rgb) * CL_REFERENCE_SUN * (0.3 + 0.7 * max(clouds.light_dir.y, 0.0));
    return mix(lit, base * CL_REFERENCE_OVERCAST, over);
}

// The light on the layer's top that reaches a sample as diffuse light from above. Broken
// clouds get the sky's light only: the sun lights them along its rays, through the
// scattering octaves (`cl_direct`), so their sides away from it stay shaded (as takram
// three-geospatial lights its clouds). A full deck spreads the sun's light inside itself:
// the whole top light, by the deck's two-stream rule, as the flat deck is lit.
fn cl_sky_light() -> vec3<f32> {
    let w = frame.weather;
    let all = w.cloud_light.rgb;
    let direct = w.cloud_sun.rgb * max(frame.sun_dir.y, 0.0);
    // (The top light is greyed and tinted: the sun's share taken out by luminance.)
    let sky = all * clamp(1.0 - luminance(direct) / max(luminance(all), 1e-12), CL_SKY_FLOOR, 1.0);
    return mix(sky, all, clouds.shape.w);
}

// The least share of the top light counted as the sky's. *Our fit*.
const CL_SKY_FLOOR: f32 = 0.12;

// The reference for broken clouds: the share of the layer's top light and of the direct
// light scattered to the eye; and its gain under a full deck. *Our fit* (stills against the
// flat layer per set: the volume's clouds about as bright as the flat layer's).
const CL_REFERENCE_LIT: f32 = 0.5;
const CL_REFERENCE_SUN: f32 = 0.06;
const CL_REFERENCE_OVERCAST: f32 = 1.5;

// The darkest and the brightest a cloud is lit against the reference, and how much of the
// model's shading a fogged overcast keeps on the tables' `FogColor`. *Our fit*.
const CL_SHADE_RANGE: vec2<f32> = vec2<f32>(0.18, 3.0);
const CL_FOG_SHADE: f32 = 0.3;

// The light a sample sends towards the eye: `model` by the model (sun and ambient), or
// under the data's sky the flat layer's colour `flat_col` (`cl_layer_color`) lit as the
// model lights the sample against the base under the deck (`cl_reference`): the data gives
// the clouds' colour and level, the volume their shading. `fog` fades it into the tables'
// `FogColor` (the flat layer's colour there), which keeps a share of the shading.
// The shading works on the display colour as an exposure does (1 - (1 - c)^rel): a bright
// cloud colour gains towards white without clipping, a dark one keeps its hue.
fn cl_shade(model: vec3<f32>, flat_col: vec4<f32>, fog: f32) -> vec3<f32> {
    if !wx_layer_on() {
        return model;
    }
    let rel = clamp(luminance(model) / max(cl_reference(), 1e-12), CL_SHADE_RANGE.x, CL_SHADE_RANGE.y);
    let stored = clamp(flat_col.rgb, vec3<f32>(0.0), vec3<f32>(0.97));
    let lit = ds_display(vec3<f32>(1.0) - pow(vec3<f32>(1.0) - stored, vec3<f32>(rel)));
    let fogged = frame.data_sky.band_color.rgb * mix(1.0, clamp(rel, 0.6, 1.3), CL_FOG_SHADE * clouds.shape.w);
    return mix(lit, fogged, fog);
}
