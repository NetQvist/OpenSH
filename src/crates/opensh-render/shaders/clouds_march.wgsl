// Volumetric clouds: the entry points (documentation/rendering/clouds.md, "Pass"); after
// clouds.wgsl, which holds the layer's density and light.
//
// fs_march writes the clouds along each view ray: rgb the light they send to the eye
// (premultiplied, through the air, or under the data's sky faded by the data's clouds fog as
// the flat layer is, `cl_layer_fog`), a their transmittance; and (second target) r the share
// of the sky they hide weighted by the air in front of them, g their mean distance (km). It
// marches every pixel of the picture, or one pixel of each 2 x 2 block (`clouds.size.z`,
// `clouds.jitter.xy`: another one each frame). fs_resolve builds the picture from that and
// the reprojected history; the sky pass composites it over the sky (sky.wgsl `sky_clouded`).
// fs_shadow marches the layer towards the light for the Beer shadow map
// (cloud_shadow.wgsl finishes it; weather.wgsl `wx_volume_shadow_at` reads it).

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

// The direction through the picture's position `uv` (0 … 1, y down): the camera's view ray,
// or the panorama's direction.
fn cl_view(uv: vec2<f32>) -> vec3<f32> {
    if clouds.size.w > 0.5 {
        return wx_pano_dir(uv);
    }
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let far = frame.sky_inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    return normalize(far.xyz / far.w);
}

struct Out {
    @location(0) color: vec4<f32>,
    @location(1) aux: vec4<f32>,
};

// Model sky beyond the march's reach. The data sky fades into haze before this.
fn cl_far_deck(dir: vec3<f32>, pixel: f32) -> Out {
    var out: Out;
    let deck = wx_deck_point(dir);
    if deck.z <= 0.0 {
        out.color = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        out.aux = vec4<f32>(0.0, WX_DECK_FAR * 0.001, 0.0, 0.0);
        return out;
    }
    let air = exp(-deck.z / WX_AIR_SCALE);
    let c = wx_cloud_shade(dir, wx_cloud_level_filtered(deck.xy, cl_map_lod(WX_DECK_FAR * pixel / max(dir.y, 0.05))));
    out.color = vec4<f32>(c.rgb * air, 1.0 - c.a);
    out.aux = vec4<f32>(c.a * air, deck.z * 0.001, 0.0, 0.0);
    return out;
}

// Rain under the deck (documentation/rendering/clouds.md, "Overcast and storm"): where the
// weather has rain, shafts hang from the cloud base to the sea under the denser banks of the
// drifting cloud map, slanted downwind by the fall time (as weather.wgsl `wx_storm_light`
// shapes the rain's own light). Marched from CL_RAIN_NEAR out to where the ray meets the
// base (`t_base`), a few steps: rgb the shafts' light towards the eye (premultiplied), a
// their transmittance.
const CL_RAIN_NEAR: f32 = 1500.0;
const CL_RAIN_FAR: f32 = 30000.0;
const CL_RAIN_STEPS: i32 = 6;
// A full shaft's extinction (1/m) in heavy rain, and its light against the light under the
// deck. *Our fit*.
const CL_RAIN_SIGMA: f32 = 0.00035;
const CL_RAIN_SHADE: f32 = 0.6;

fn cl_rain(dir: vec3<f32>, t_base: f32, jitter: f32) -> vec4<f32> {
    let w = frame.weather;
    let end = min(t_base, CL_RAIN_FAR);
    if w.precip.x != 1.0 || w.precip.y <= 0.0 || end <= CL_RAIN_NEAR || clouds.shape.w <= 0.0 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let base = max(clouds.layer.x, 50.0);
    let dt = (end - CL_RAIN_NEAR) / f32(CL_RAIN_STEPS);
    var tau = 0.0;
    for (var i = 0; i < CL_RAIN_STEPS; i++) {
        let t = CL_RAIN_NEAR + (f32(i) + jitter) * dt;
        let p = dir * t;
        let fall = clamp(base - cl_height(p), 0.0, base);
        let source = frame.camera_pos.xz + p.xz - w.wind.xz * (0.65 * fall / 7.0);
        let bank = textureSampleLevel(cloud_tex, cloud_samp, wx_cloud_uv(source), 3.0).r;
        tau += smoothstep(0.5, 0.85, bank) * dt;
    }
    let t_rain = exp(-tau * CL_RAIN_SIGMA * w.precip.y * clouds.shape.w);
    var shade = w.fog_light.rgb;
    if frame.data_sky.tiles.w > 0.5 {
        shade = frame.data_sky.band_color.rgb;
    }
    return vec4<f32>(shade * CL_RAIN_SHADE * (1.0 - t_rain), t_rain);
}

@fragment
fn fs_march(in: VsOut) -> Out {
    // The picture's pixel this fragment marches (at scale 2 the block's pixel of this frame).
    let px = (in.clip.xy - vec2<f32>(0.5)) * clouds.size.z + clouds.jitter.xy + vec2<f32>(0.5);
    let dir = cl_view(px / clouds.size.xy);
    // A picture pixel's angle (before any branch).
    let pixel = max(length(dpdx(dir)), length(dpdy(dir))) / clouds.size.z;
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
        if wx_layer_on() {
            return out;
        }
        return cl_far_deck(dir, pixel);
    }
    let len = min(t1 - t0, CL_MAX_MARCH);
    let steps = u32(clouds.light_dir.w);
    let n = f32(steps);
    // Index the actual ray, not the quarter-size scratch target. Panorama
    // directions never rotate, so keep their quadrature fixed. In the main
    // view centre the sequence in the interval to limit noise at thin edges.
    let pano = clouds.size.w > 0.5;
    let shift = select(vec2<i32>(clouds.jitter.zw), vec2<i32>(0), pano);
    let cell = (vec2<i32>(px) + shift) & vec2<i32>(63);
    let slice = select(i32(clouds.layer.w), 0, pano);
    let noise = textureLoad(blue_noise, vec3<i32>(cell, slice), 0).r;
    let jitter = 0.5 + (noise - 0.5) * select(0.55, 0.72, pano);
    let w = frame.weather;
    let l = clouds.light_dir.xyz;
    let cos_t = dot(dir, l);
    // Light from above the layer (the deck's: sun, sky and moon, greyed and tinted as
    // the deck's) and from the sea below.
    let top_light = cl_sky_light() / WX_PI;
    let ground = frame.ground_color.rgb * CL_GROUND;
    var transmit = 1.0;
    var light = vec3<f32>(0.0);
    var hidden_air = 0.0;
    // The data's clouds fog replaces the air's fade (as the flat layer's, `wx_layer_over`).
    let data_fog = wx_layer_data_fog();
    let layered = wx_layer_on();
    let lit = clouds.light.r + clouds.light.g + clouds.light.b > 0.0;
    // Colour the shadow side with light from the sky, the rim with the
    // spectrum reaching the cloud top. Take the hues once per view ray.
    let daylight = smoothstep(0.0, 0.25, frame.sun_dir.y) * (1.0 - clouds.shape.w);
    var fill = vec3<f32>(1.0);
    let direct = clamp(w.cloud_sun.rgb / max(luminance(w.cloud_sun.rgb), 1e-8), vec3<f32>(0.6), vec3<f32>(1.4));
    if layered && daylight > 0.0 {
        let sky = ds_sky(normalize(vec3<f32>(0.0, 1.0, -0.5))).rgb;
        fill = clamp(sky / max(luminance(sky), 1e-8), vec3<f32>(0.65), vec3<f32>(1.6));
    }
    var dist_sum = 0.0;
    var weight_sum = 0.0;
    for (var i = 0u; i < steps; i++) {
        // Steps growing with distance (a square law): short near the camera, where the
        // clouds' sides are seen at full size.
        // Jitter inside each interval. The lengths still sum to len for every ray.
        let s = f32(i) / n;
        let dt = len * (2.0 * s + 1.0 / n) / n;
        let t = t0 + len * s * s + jitter * dt;
        let p = dir * t;
        let h = cl_height(p);
        let fp = max(t * pixel, dt * 0.25);
        // The data's clouds fog over the column (all fog: no light march).
        let fog = cl_layer_fog(p);
        let cov = cl_cover(p, fp, fog);
        if cov.w <= 0.0 && cov.z <= 0.0 {
            continue;
        }
        let medium = cl_extinction(p, h, cov, t, true, fog);
        let sigma = medium.sigma;
        if sigma <= 0.0 {
            continue;
        }
        // The height in the column, from its base to its own top.
        let hf = medium.height;
        // Diffuse light through the column above (the deck's two-stream rule): the deck's
        // own brightness at the base, the full top light at the top.
        var tau_col = cov.w * w.clouds.z;
        if !layered {
            tau_col += cov.z;
        }
        let tau_above = tau_col * (1.0 - hf) * (1.0 + 0.65 * medium.bank);
        let diffuse = 1.0 / (1.0 + 0.1125 * tau_above);
        // (The sky light reaches a base from a narrower piece of sky than a top: bases
        // darker than the tops.)
        let ambient = top_light * diffuse * mix(CL_BASE_SKY, 1.0, hf) + ground * (1.0 - hf);
        var sun = vec3<f32>(0.0);
        var beam = 0.0;
        if lit && (fog < 1.0 || daylight > 0.0) {
            let tau_l = cl_light_depth(p, fp, t, fog);
            sun = clouds.light.rgb * cl_direct(tau_l, cos_t, sigma);
            beam = exp(-WX_SHADOW_DEPTH * tau_l);
        }
        // The data's layer's own colour there (none for the deck's map).
        var flat_col = vec4<f32>(1.0);
        if layered && fog < 1.0 {
            flat_col = cl_layer_color(p, fp);
        }
        let step_t = exp(-sigma * dt);
        // The sample's light (under the data's sky in the data's colour, faded into the
        // tables' `FogColor` by the data's clouds fog); else through the air.
        var source = cl_shade(sun + ambient, flat_col, fog, medium);
        if layered && daylight > 0.0 {
            let tint = mix(fill, direct, beam);
            // In the data's fog retain the band colour and only modulate
            // brightness. Thin sunlit edges transmit more than the core.
            let colour = mix(vec3<f32>(1.0), tint, 0.48 * (1.0 - fog));
            let gain = mix(0.74, 1.34, beam);
            source *= mix(vec3<f32>(1.0), colour * gain, daylight);
        }
        let scattered = source * (1.0 - step_t);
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
    var mean = 20000.0;
    if weight_sum > 1e-4 {
        mean = dist_sum / weight_sum;
    }
    // Soften the contrast of distant banks against the sky. Apply to the
    // premultiplied picture, including the panorama, before nearby rain.
    if layered {
        let haze = max(mean - 3500.0, 0.0) / (0.65 * WX_AIR_SCALE);
        let visibility = exp(-haze * haze) * (1.0 - smoothstep(0.75 * WX_DECK_FAR, WX_DECK_FAR, t0));
        light *= visibility;
        hidden_air *= visibility;
        transmit = mix(1.0, transmit, visibility);
    }
    // Rain shafts under the base, in front of the layer.
    if frame.camera_pos.y < clouds.layer.x {
        let rain = cl_rain(dir, t0, jitter);
        if rain.a < 1.0 {
            let o = 1.0 - rain.a;
            light = rain.rgb + light * rain.a;
            hidden_air = o + hidden_air * rain.a;
            mean = mix(mean, 0.5 * (CL_RAIN_NEAR + min(t0, CL_RAIN_FAR)), o / max(o + (1.0 - transmit) * rain.a, 1e-4));
            transmit *= rain.a;
        }
    }
    out.color = vec4<f32>(light, transmit);
    out.aux = vec4<f32>(hidden_air, mean * 0.001, 0.0, 0.0);
    return out;
}

// ---- The Beer shadow map -------------------------------------------------------------------

// Steps of the march towards the light through the layer's whole thickness.
const CL_SHADOW_STEPS: i32 = 24;

// The layer's transmittance along the light's ray through the map's texel: the ray is named
// by where it meets the sea (`frame.cloud_volume.shadow`: the map's centre and extent), so
// every point under the layer finds its ray's texel (weather.wgsl `wx_volume_shadow_at`).
// The same density as the view's march, without the detail noise.
@fragment
fn fs_shadow(in: VsOut) -> @location(0) vec4<f32> {
    let sv = frame.cloud_volume.shadow;
    let l = clouds.light_dir.xyz;
    let q = sv.xy + (in.uv - vec2<f32>(0.5)) / sv.z;
    let texel = max(length(dpdx(q)), length(dpdy(q)));
    let up = max(l.y, 0.02);
    let s0 = clouds.layer.x / up;
    let ds = clouds.layer.y / up / f32(CL_SHADOW_STEPS);
    // Camera-relative, heights from the sea (`cl_height`).
    let origin = vec3<f32>(q.x - frame.camera_pos.x, -max(frame.camera_pos.y, 0.0), q.y - frame.camera_pos.z);
    var tau = 0.0;
    for (var i = 0; i < CL_SHADOW_STEPS; i++) {
        let p = origin + l * (s0 + (f32(i) + 0.5) * ds);
        let fog = cl_layer_fog(p);
        let cov = cl_cover(p, texel, fog);
        if cov.w <= 0.0 && cov.z <= 0.0 {
            continue;
        }
        tau += cl_extinction(p, cl_height(p), cov, length(p), false, fog).sigma * ds;
    }
    return vec4<f32>(exp(-tau), 0.0, 0.0, 1.0);
}

// ---- Resolve ----------------------------------------------------------------------------

// The march's texel `p` (clamped to the marched part of the target).
fn cl_raw_at(p: vec2<i32>) -> vec2<i32> {
    let size = vec2<i32>(ceil(clouds.size.xy / clouds.size.z));
    return clamp(p, vec2<i32>(0), size - 1);
}

// How far the history may lie from this frame's neighbourhood mean, in its standard
// deviations (variance clipping, Salvi 2016). *Our fit*.
const CL_CLIP_GAMMA: f32 = 1.5;

// `h` pulled towards `mean` until it lies in the box of half-size `ext` round it.
fn cl_clip(h: vec4<f32>, mean: vec4<f32>, ext: vec4<f32>) -> vec4<f32> {
    let d = h - mean;
    let r = abs(d) / max(ext, vec4<f32>(1e-6));
    let m = max(max(r.x, r.y), max(r.z, r.w));
    if m <= 1.0 {
        return h;
    }
    return mean + d / m;
}

@fragment
fn fs_resolve(in: VsOut) -> Out {
    let p = vec2<i32>(in.clip.xy);
    let scale = i32(clouds.size.z);
    // The march's texel over this pixel, and whether this pixel is the one it marched.
    let q = p / scale;
    let marched = scale == 1 || all(p - q * scale == vec2<i32>(clouds.jitter.xy));
    if clouds.size.w > 0.5 {
        // The panorama has fixed rays and fixed integration points. Retain
        // the other three directions exactly instead of repeatedly clipping
        // them against whichever neighbour the block happened to march.
        var pano: Out;
        if clouds.prev_cam.w < 0.5 {
            pano.color = textureLoad(raw_color, q, 0);
            pano.aux = textureLoad(raw_aux, q, 0);
            return pano;
        }
        let last = textureLoad(history_color, p, 0);
        pano.color = last;
        pano.aux = textureLoad(history_aux, p, 0);
        if marched {
            let fresh = textureLoad(raw_color, q, 0);
            let k = mix(0.55, 1.0, smoothstep(0.08, 0.45, abs(fresh.a - last.a)));
            pano.color = mix(last, fresh, k);
            pano.aux = mix(pano.aux, textureLoad(raw_aux, q, 0), k);
        }
        return pano;
    }
    // The 3 × 3 neighbourhood of the march: a lightly filtered value, the colour box and
    // the moments.
    var filt = vec4<f32>(0.0);
    var filt_aux = vec4<f32>(0.0);
    var lo = vec4<f32>(1e9);
    var hi = vec4<f32>(-1e9);
    var lo_a = vec4<f32>(1e9);
    var hi_a = vec4<f32>(-1e9);
    var m1 = vec4<f32>(0.0);
    var m2 = vec4<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            // (A light cross: the clouds stay sharp; the march's jitter is fine-grained.)
            let wgt = select(select(0.0, 0.125, abs(x) + abs(y) == 1), 0.5, x == 0 && y == 0);
            let at = cl_raw_at(q + vec2<i32>(x, y));
            let c = textureLoad(raw_color, at, 0);
            let a = textureLoad(raw_aux, at, 0);
            filt += c * wgt;
            filt_aux += a * wgt;
            lo = min(lo, c);
            hi = max(hi, c);
            lo_a = min(lo_a, a);
            hi_a = max(hi_a, a);
            m1 += c;
            m2 += c * c;
        }
    }
    let centre = textureLoad(raw_color, cl_raw_at(q), 0);
    let centre_aux = textureLoad(raw_aux, cl_raw_at(q), 0);
    var out: Out;
    out.color = filt;
    out.aux = filt_aux;
    if clouds.prev_cam.w < 0.5 {
        return out;
    }
    // Reproject: the clouds' point at their mean distance, seen from the previous camera
    // (the panorama keeps its directions).
    var uv = in.uv;
    if clouds.size.w < 0.5 {
        let dir = cl_view(in.uv);
        let world = dir * (centre_aux.g * 1000.0) - clouds.prev_cam.xyz;
        let clip = clouds.prev_view_proj * vec4<f32>(world, 1.0);
        if clip.w <= 0.0 {
            return out;
        }
        let ndc = clip.xy / clip.w;
        uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) {
            return out;
        }
    }
    let spread_a = (hi_a - lo_a) * 0.25;
    let hist_a = clamp(textureSampleLevel(history_aux, history_samp, uv, 0.0), lo_a - spread_a, hi_a + spread_a);
    let hist_raw = textureSampleLevel(history_color, history_samp, uv, 0.0);
    let k = clouds.light.w;
    if scale == 1 {
        // Every pixel marched: the history clamped into this frame's box (a little
        // widened: the march is noisy), a share of the new frame blended in.
        let spread = (hi - lo) * 0.25;
        let hist = clamp(hist_raw, lo - spread, hi + spread);
        out.color = mix(hist, filt, k);
        out.aux = mix(hist_a, filt_aux, k);
        return out;
    }
    // One pixel of the block marched: the history clipped to the neighbourhood's mean and
    // spread; the marched pixel takes a share of its new value, the others keep the
    // history (in four frames every pixel has been marched).
    let mean = m1 / 9.0;
    let sigma = sqrt(max(m2 / 9.0 - mean * mean, vec4<f32>(0.0)));
    let clipped = cl_clip(hist_raw, mean, sigma * CL_CLIP_GAMMA + abs(mean) * 0.02 + vec4<f32>(1e-5));
    // A block's sample changes corner every frame. A single sparse
    // neighbourhood must not erase a valid edge on the other three rays.
    // Retire actual disocclusions quickly when the whole box disagrees.
    let outside = max(lo.a - hist_raw.a, hist_raw.a - hi.a);
    let reject = smoothstep(0.08, 0.5, outside);
    let hist = mix(hist_raw, clipped, mix(0.12, 1.0, reject));
    if marched {
        let weight = mix(k, 1.0, reject);
        out.color = mix(hist, centre, weight);
        out.aux = mix(hist_a, centre_aux, weight);
    } else {
        out.color = hist;
        out.aux = hist_a;
    }
    return out;
}
