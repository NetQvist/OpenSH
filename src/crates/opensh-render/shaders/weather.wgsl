// Weather and the night sky (documentation/rendering/weather.md, "Weather and night"): fog and
// haze, the cloud deck and its shadows, moonlight, wet surfaces, the stars and the moon's
// disc. Prepended after frame.wgsl to every pass shader (src/pass/mod.rs); the inputs are
// `frame.weather` (src/weather.rs `WeatherUniforms`) and the cloud map below. Every term
// is off while its input is zero, so frames without weather look as before.
//
// Names start with `wx_` (WGSL has no namespaces; the pass shaders define their own
// helpers).

// The cloud map (src/weather.rs `cloud_map`): R broken-cloud density (equalised), G
// overcast detail, B macro variation, A the square of R (its mips give the variance of
// the density inside a texel: soft edges where reflections blur the deck). Tiles; repeat
// sampler with mips.
@group(0) @binding(6) var cloud_tex: texture_2d<f32>;
@group(0) @binding(7) var cloud_samp: sampler;
// The data's cloud transition mask (src/weather.rs `WeatherUniforms::wipe`): its alpha is
// the share of the change at which a part of the deck turns to the new cloud texture.
@group(0) @binding(14) var cloud_wipe_tex: texture_2d<f32>;
// The data's cloud textures (src/weather.rs `cloud_layers`), one layer per weather type
// (clear, broken, overcast) as stored: sRGB colour, alpha the opacity. Under the data's sky
// the weather type's layer is drawn on the cloud dome (`wx_layer_*`); under the model sky
// layer 0's alpha is the clear-weather layer over the deck (`wx_thin_*`). Repeat sampler
// with mips.
@group(0) @binding(9) var cloud_thin_tex: texture_2d_array<f32>;

const WX_PI: f32 = 3.14159265;
const WX_EARTH_RADIUS: f32 = 6360000.0;
// Width of the broken clouds' soft edge in the equalised density.
const WX_EDGE: f32 = 0.3;
// Farthest the deck is drawn and sky rays run through the fog layers (m).
const WX_DECK_FAR: f32 = 150000.0;
const WX_FAR: f32 = 200000.0;
// Clear air between the eye and the deck: its contrast halves about every 28 km (a guess
// matching the sky model's horizon haze).
const WX_AIR_SCALE: f32 = 40000.0;
// Share of the deck's optical depth that shadows direct light (the rest scatters forward
// and is in the diffuse light under it).
const WX_SHADOW_DEPTH: f32 = 0.6;
// Moonlight colour (src/weather.rs MOON_TINT).
const WX_MOON_TINT: vec3<f32> = vec3<f32>(1.0, 0.96, 0.90);

// True while a weather is set (fog applies).
fn wx_on() -> bool {
    return frame.weather.fog2.z > 0.5;
}

// ---- Fog -------------------------------------------------------------------------------

// Optical depth along a ray from height `y0` (m above sea level) with up-component `dy`
// over `dist` metres through an exponential layer (extinction `sigma0` at sea level,
// scale height `h`).
fn wx_layer_depth(sigma0: f32, h: f32, y0: f32, dy: f32, dist: f32) -> f32 {
    if sigma0 <= 0.0 {
        return 0.0;
    }
    let start = sigma0 * exp(-max(y0, 0.0) / h);
    let x = max(dy * dist / h, -60.0);
    if abs(x) < 1e-3 {
        return start * dist * (1.0 - 0.5 * x);
    }
    return start * dist * (1.0 - exp(-x)) / x;
}

// Optical depth of fog, precipitation and spray from the camera along `dir` over `dist`.
// The fog's own depth is drawn thinner near the camera (times d / (d + fog2.w), src/weather.rs
// FOG_NEAR_SHARE): the near view keeps its contrast, far away it thickens to the shared
// visibility; and thicker or thinner by the fog patches along the ray.
fn wx_fog_depth(dir: vec3<f32>, dist: f32) -> f32 {
    let w = frame.weather;
    let y0 = frame.camera_pos.y;
    return wx_layer_depth(w.fog.x, w.fog.y, y0, dir.y, dist) * (dist / (dist + w.fog2.w))
            * wx_patch_depth_scale(dir, dist)
        + wx_layer_depth(w.fog.z, w.fog.w, y0, dir.y, dist)
        + wx_layer_depth(w.fog2.x, w.fog2.y, y0, dir.y, dist);
}

// ---- Fog patches -----------------------------------------------------------------------

// Lattice points per side of the fog patches' grid (src/fog_patch_grid.rs SIDE).
const WX_PATCH_SIDE: i32 = 48;
// Farthest along a ray the patches are sampled (m): the grid's half width; beyond it the
// fog is the mean of the part sampled.
const WX_PATCH_REACH: f32 = 29000.0;
// Samples along a ray.
const WX_PATCH_SAMPLES: i32 = 4;

// The patch value at render-frame position `xz` (bilinear on the world-anchored grid, the
// edge's value beyond it).
fn wx_patch_value(xz: vec2<f32>) -> f32 {
    // (Fields read one by one: the grid is never copied.)
    let params = frame.fog_patches.params;
    let top = f32(WX_PATCH_SIDE - 1);
    let q = clamp(params.xy + xz * params.z, vec2<f32>(0.0), vec2<f32>(top));
    let ij = vec2<i32>(min(floor(q), vec2<f32>(top - 1.0)));
    let t = q - vec2<f32>(ij);
    let k = ij.y * WX_PATCH_SIDE + ij.x;
    let a = mix(wx_patch_at(k), wx_patch_at(k + 1), t.x);
    let b = mix(wx_patch_at(k + WX_PATCH_SIDE), wx_patch_at(k + WX_PATCH_SIDE + 1), t.x);
    return mix(a, b, t.y);
}

fn wx_patch_at(k: i32) -> f32 {
    return frame.fog_patches.grid[k / 4][k % 4];
}

// The fog layer's extinction multiplier at render-frame position `xz`: factor(reference)
// / factor(p) (opensh_core::fog_patches; 1 at the player's boat).
fn wx_patch_multiplier(xz: vec2<f32>) -> f32 {
    let s = frame.fog_patches.scale;
    return exp(s.y + s.x * wx_patch_value(xz));
}

// Mean of the patches' multiplier on the fog layer's optical depth along the ray from the
// camera along `dir` over `dist` (up to WX_PATCH_REACH, and on an upward ray up to three
// scale heights of the layer): WX_PATCH_SAMPLES points weighted by the layer's density
// there. 1 without patches.
fn wx_patch_depth_scale(dir: vec3<f32>, dist: f32) -> f32 {
    if frame.fog_patches.params.w < 0.5 {
        return 1.0;
    }
    let h = max(frame.weather.fog.y, 1.0);
    var span = min(dist, WX_PATCH_REACH);
    if dir.y > 1e-4 {
        span = min(span, 3.0 * h / dir.y);
    }
    var sum = 0.0;
    var weights = 0.0;
    for (var i = 0; i < WX_PATCH_SAMPLES; i++) {
        let p = frame.camera_pos.xyz + dir * ((f32(i) + 0.5) / f32(WX_PATCH_SAMPLES) * span);
        let w = exp(-max(p.y, 0.0) / h);
        sum += w * wx_patch_multiplier(p.xz);
        weights += w;
    }
    return sum / max(weights, 1e-12);
}

// Henyey-Greenstein phase function.
fn wx_hg(g: f32, cos_t: f32) -> f32 {
    return (1.0 - g * g) / (4.0 * WX_PI * pow(max(1.0 + g * g - 2.0 * g * cos_t, 1e-4), 1.5));
}

// Radiance the fog scatters towards the eye along `dir`: the isotropic part (sky, ground,
// multiply scattered sun and moon, CPU) and the sun forward-scattered around its direction.
// Sample the moving cloud field at the base of a rain shaft. The fall
// time tilts the shaft downwind. Modulate light only, preserving extinction.
fn wx_storm_light(dir: vec3<f32>, dist: f32) -> f32 {
    let w = frame.weather;
    if w.cloud_map.w < 0.5 || w.precip.x != 1.0 || w.precip.y <= 0.0 {
        return 1.0;
    }
    let eye = frame.camera_pos.xyz;
    let base = max(w.clouds.y, 100.0);
    let range = min(dist, min(3200.0, max(base - eye.y, 0.0) / max(dir.y, 0.05)));
    let p = eye + dir * range;
    let fall = clamp(base - p.y, 0.0, base);
    let source = p.xz - w.wind.xz * (0.65 * fall / 7.0);
    let uv = wx_cloud_uv(source);
    let bank = textureSampleLevel(cloud_tex, cloud_samp, uv, 3.0).r;
    let shaft = textureSampleLevel(cloud_tex, cloud_samp, uv * 3.0, 2.0).r;
    let column = mix(bank, shaft, 0.45 * fall / base);
    let rain = w.precip.y * smoothstep(0.0, 450.0, range);
    return 1.0 + rain * (0.16 - 0.38 * smoothstep(0.22, 0.78, column));
}

fn wx_fog_light(dir: vec3<f32>, dist: f32) -> vec3<f32> {
    let w = frame.weather;
    let sun = frame.sun_color.rgb * w.fog_light.w * wx_hg(0.6, dot(dir, frame.sun_dir.xyz));
    var light = wx_storm_light(dir, dist);
    if w.fog2.x > 0.0 && w.cloud_map.w > 0.5 {
        // Wind-driven mist over low water, limited to the spray layer.
        let p = frame.camera_pos.xyz + dir * min(0.5 * dist, 450.0);
        let haze = textureSampleLevel(cloud_tex, cloud_samp, wx_cloud_uv(p.xz) * 12.0, 2.0).r;
        let spray = wx_layer_depth(w.fog2.x, w.fog2.y, frame.camera_pos.y, dir.y, min(dist, 900.0));
        light += (haze - 0.5) * 0.38 * (1.0 - exp(-4.0 * spray));
    }
    return w.fog_light.rgb * light + sun;
}

// `color` seen through the fog along unit `dir` over `dist` metres from the camera.
fn wx_fog_ray(color: vec3<f32>, dir: vec3<f32>, dist: f32) -> vec3<f32> {
    if !wx_on() {
        return color;
    }
    let t = exp(-wx_fog_depth(dir, dist));
    return color * t + wx_fog_light(dir, dist) * (1.0 - t);
}

// `color` at `world_pos` seen through the fog from the camera.
fn wx_fog(color: vec3<f32>, world_pos: vec3<f32>) -> vec3<f32> {
    let to = world_pos - frame.camera_pos.xyz;
    let dist = length(to);
    return wx_fog_ray(color, to / max(dist, 1e-4), dist);
}

// Premultiplied colour (rgb × alpha) of a blended surface at `world_pos` through the fog.
fn wx_fog_premultiplied(rgb: vec3<f32>, alpha: f32, world_pos: vec3<f32>) -> vec3<f32> {
    if !wx_on() {
        return rgb;
    }
    let to = world_pos - frame.camera_pos.xyz;
    let dist = length(to);
    let dir = to / max(dist, 1e-4);
    let t = exp(-wx_fog_depth(dir, dist));
    return rgb * t + wx_fog_light(dir, dist) * (1.0 - t) * alpha;
}

// ---- Clouds ----------------------------------------------------------------------------

fn wx_cloud_uv(xz: vec2<f32>) -> vec2<f32> {
    return xz * frame.weather.cloud_map.z + frame.weather.cloud_map.xy;
}

fn wx_macro_uv(xz: vec2<f32>) -> vec2<f32> {
    return xz * (0.25 * frame.weather.cloud_map.z) + frame.weather.cloud_map2.xy;
}

// Half-width of the wipe's soft edge, in the mask's values (0 … 1). *Our choice*: the
// data's mask is a ramp across the sky, so this is a share of the front's crossing.
const WX_WIPE_EDGE: f32 = 0.06;

// The overcast texture's share of the deck at local (x, z) (`wx_wipe_share` of the
// deck's blend `clouds.w`).
fn wx_overcast_share(xz: vec2<f32>) -> f32 {
    return wx_wipe_share(frame.weather.clouds.w, xz);
}

// The share of a change of cloud texture at local (x, z) when `share` of it is done.
// Without the data's transition mask the whole sky blends by `share`; with it (`wipe.x` =
// 1) the change sweeps across the sky as the data's mask has it: the mask is laid over
// the cloud dome around the eye along the wind (`wipe.yz`, `wipe.w` = 1 / its span in
// metres) and a part of the sky has turned where the mask's value lies below the share.
fn wx_wipe_share(share: f32, xz: vec2<f32>) -> f32 {
    let w = frame.weather;
    if w.wipe.x < 0.5 {
        return share;
    }
    let along = dot(xz - frame.camera_pos.xz, w.wipe.yz) * w.wipe.w + 0.5;
    let mask = textureSampleLevel(cloud_wipe_tex, cloud_samp, vec2<f32>(clamp(along, 0.0, 1.0), 0.5), 0.0).a;
    // The share runs a little past both ends so the change starts and ends with none and
    // all of the sky turned.
    let s = share * (1.0 + 2.0 * WX_WIPE_EDGE) - WX_WIPE_EDGE;
    return smoothstep(mask - WX_WIPE_EDGE, mask + WX_WIPE_EDGE, s);
}

// Optical depth of the data's clear-weather layer with opacity `a` (the texture's alpha)
// at its share of the sky's look (0 without the layer).
fn wx_thin_depth(a: f32) -> f32 {
    let s = frame.weather.thin.x;
    if s <= 0.0 {
        return 0.0;
    }
    return -log(1.0 - min(a * s, 0.95));
}

// The clear-weather layer's optical depth at local (x, z), mip level `lod`.
fn wx_thin_level(xz: vec2<f32>, lod: f32) -> f32 {
    if frame.weather.thin.x <= 0.0 {
        return 0.0;
    }
    return wx_thin_depth(textureSampleLevel(cloud_thin_tex, cloud_samp, wx_cloud_uv(xz), 0, lod).a);
}

// Density (x, 0 … 1) and detail (y) of the deck from a map texel and the macro noise at
// local (x, z), and the clear-weather layer's optical depth `thin` (z).
fn wx_cloud_density(t: vec4<f32>, macro_noise: f32, xz: vec2<f32>, thin: f32) -> vec3<f32> {
    return wx_cloud_density_edge(t, macro_noise, WX_EDGE, xz, thin);
}

// As `wx_cloud_density` with the broken clouds' edge `edge` wide (in equalised density).
fn wx_cloud_density_edge(t: vec4<f32>, macro_noise: f32, edge: f32, xz: vec2<f32>, thin: f32) -> vec3<f32> {
    let w = frame.weather;
    let cover = w.clouds.x;
    let m = clamp(t.r + (macro_noise - 0.5) * 0.35, 0.0, 1.0);
    let broken = clamp((m - (1.0 - cover)) / edge + 0.5 - 0.5 * WX_EDGE / edge, 0.0, 1.0);
    let overcast = clamp(cover * 1.6 - 0.6 + (t.g - 0.5) * 0.5 + (macro_noise - 0.5) * 0.3, 0.0, 1.0);
    return vec3<f32>(mix(broken, overcast, wx_overcast_share(xz)), t.g, thin);
}

// The deck at local (x, z), at mip level `lod` (reflections, shadows).
fn wx_cloud_level(xz: vec2<f32>, lod: f32) -> vec3<f32> {
    let t = textureSampleLevel(cloud_tex, cloud_samp, wx_cloud_uv(xz), lod);
    let m = textureSampleLevel(cloud_tex, cloud_samp, wx_macro_uv(xz), max(lod - 2.0, 0.0)).b;
    return wx_cloud_density(t, m, xz, wx_thin_level(xz, lod));
}

// The deck at local (x, z) averaged over a footprint of mip level `lod`: the share of the
// footprint under cloud, not a threshold of its mean density. The density's spread inside
// the footprint (from the map's R² channel) widens the edge (about the width of a normal
// distribution's rise), so a blurred deck has blurred edges (sea reflections).
fn wx_cloud_level_filtered(xz: vec2<f32>, lod: f32) -> vec3<f32> {
    let t = textureSampleLevel(cloud_tex, cloud_samp, wx_cloud_uv(xz), lod);
    let m = textureSampleLevel(cloud_tex, cloud_samp, wx_macro_uv(xz), max(lod - 2.0, 0.0)).b;
    let sigma = sqrt(max(t.a - t.r * t.r, 0.0));
    let edge = sqrt(WX_EDGE * WX_EDGE + 6.25 * sigma * sigma);
    return wx_cloud_density_edge(t, m, edge, xz, wx_thin_level(xz, lod));
}

// The deck at local (x, z) with the screen derivatives `dx`, `dy` of (x, z) (anisotropic).
fn wx_cloud_grad(xz: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    let s = frame.weather.cloud_map.z;
    let t = textureSampleGrad(cloud_tex, cloud_samp, wx_cloud_uv(xz), dx * s, dy * s);
    let m = textureSampleGrad(cloud_tex, cloud_samp, wx_macro_uv(xz), dx * (0.25 * s), dy * (0.25 * s)).b;
    var thin = 0.0;
    if frame.weather.thin.x > 0.0 {
        thin = wx_thin_depth(textureSampleGrad(cloud_thin_tex, cloud_samp, wx_cloud_uv(xz), 0, dx * s, dy * s).a);
    }
    return wx_cloud_density(t, m, xz, thin);
}

// Transmittance of direct light arriving along unit `l` at `p` through the deck: the
// deck's density where the ray crosses its base, blurred (soft shadow edges). The mean
// transmittance when the deck is not drawn or the light is too low.
fn wx_cloud_shadow(p: vec3<f32>, l: vec3<f32>) -> f32 {
    let w = frame.weather;
    if wx_layer_on() {
        return wx_layer_shadow(p, l);
    }
    if w.cloud_map.w < 0.5 || l.y < 0.03 {
        return w.cloud_map2.z;
    }
    let h = max(w.clouds.y - p.y, 0.0);
    let d = wx_cloud_level(p.xz + l.xz * (h / l.y), 3.0);
    return exp(-(d.x * w.clouds.z + d.z) * WX_SHADOW_DEPTH);
}

// Distance from the camera along unit `dir` to the deck's base (the curved Earth), or -1
// when the camera is at or above it.
fn wx_deck_distance(dir: vec3<f32>) -> f32 {
    let h0 = max(frame.camera_pos.y, 0.0);
    let base = frame.weather.clouds.y;
    if h0 >= base {
        return -1.0;
    }
    let r0 = WX_EARTH_RADIUS + h0;
    let k = (base - h0) * (2.0 * WX_EARTH_RADIUS + base + h0);
    let b = r0 * dir.y;
    // -b + sqrt(b² + k), in the form that keeps precision.
    return k / max(b + sqrt(b * b + k), 1e-3);
}

// (x, z) where the view ray along `dir` meets the deck, and the distance (z; < 0: none).
fn wx_deck_point(dir: vec3<f32>) -> vec3<f32> {
    let d = min(wx_deck_distance(dir), WX_DECK_FAR);
    return vec3<f32>(frame.camera_pos.xz + dir.xz * max(d, 0.0), d);
}

// Premultiplied radiance (rgb) and opacity (a) of the deck along `dir` with density,
// detail and the clear-weather layer's depth `cd`: the light through the slab (two-stream
// diffuse transmittance, asymmetry 0.85) and the sun scattered forward through thin parts
// (single scattering, HG 0.6).
fn wx_cloud_shade(dir: vec3<f32>, cd: vec3<f32>) -> vec4<f32> {
    let w = frame.weather;
    let tau = cd.x * w.clouds.z * (0.8 + 0.4 * (1.0 - cd.y)) + cd.z;
    let alpha = 1.0 - exp(-tau);
    let diffuse = 1.0 / (1.0 + 0.1125 * tau);
    let base = w.cloud_light.rgb * diffuse / WX_PI * (0.7 + 0.6 * cd.y);
    let sun = frame.sun_dir.xyz;
    let fwd = w.cloud_sun.rgb * wx_hg(0.6, dot(dir, sun)) * tau * exp(-tau) * step(0.0, sun.y);
    return vec4<f32>(base * alpha + fwd, alpha);
}

// `behind` (the sky) with the deck `cloud` in front at `dist` metres, faded by the air.
// The air under the deck is lit through it: far away the deck fades into the sky dimmed
// by the deck's mean transmittance, not into the clear sky.
fn wx_over_sky(behind: vec3<f32>, cloud: vec4<f32>, dist: f32) -> vec3<f32> {
    let air = exp(-dist / WX_AIR_SCALE);
    let grey = vec3<f32>(luminance(behind));
    let hazed = mix(behind, grey, 0.75) * frame.weather.cloud_map2.z;
    return behind * (1.0 - cloud.a) + cloud.rgb * air + hazed * cloud.a * (1.0 - air);
}

// The data's cloud banks' light against the deck's top light (*our fit* to an agent
// playing the original with GWX: the streaks a little paler than the cover behind them;
// documentation/rendering/sky-banks.md).
const SKY_BANK_LIGHT: f32 = 1.6;

// `behind` with the data's cloud banks `b` in front along `view` (a sample of the banks'
// picture, src/pass/sky_banks.rs: rgb the puffs' opacity-weighted colour, a their summed
// opacity, taken as an optical depth), lit as the deck is (its light from above and the
// sun through it) in the puffs' own colour; the air in front, out to the deck's distance
// `deck_dist` along the view, fades them into the hazed sky as it fades the deck. With the
// data's sky picture the puffs' colour is a display colour as the picture's is. Shared by
// the sky pass (sky.wgsl `sky_banked`) and the sea's reflection (ocean.wgsl
// `reflected_banks`).
fn wx_banks_over(behind: vec3<f32>, b: vec4<f32>, view: vec3<f32>, deck_dist: f32) -> vec3<f32> {
    if b.a <= 1e-4 {
        return behind;
    }
    let tau = b.a;
    let alpha = 1.0 - exp(-tau);
    let albedo = b.rgb / b.a;
    if frame.data_sky.tiles.w > 0.5 {
        // With the data's sky picture the puffs' colour is a display colour as the
        // picture's is (keys × texture × the wake's colour), in the picture's radiance;
        // in fog (level 1 and up) and rain or snow they fade into the band's colour as the
        // scene's objects do, by the fog along their direction (the sky behind them is not
        // fogged: the original's heavy-fog sky is fog-coloured puffs over its picture,
        // notes/observed/presentation/clouds.md).
        var puff = albedo * frame.data_sky.sun.z;
        let w = frame.weather;
        if wx_on() {
            // (The rain's share as its haze fades in: opensh_core::visibility::PRECIP_FADE_IN.)
            let fogged = max(w.thin.y, clamp(w.precip.y / 0.2, 0.0, 1.0));
            let veil = (1.0 - exp(-wx_fog_depth(view, WX_FAR))) * fogged;
            puff = mix(puff, frame.data_sky.band_color.rgb, veil);
        }
        return behind * (1.0 - alpha) + puff * alpha;
    }
    let w = frame.weather;
    let sun = frame.sun_dir.xyz;
    let fwd = w.cloud_sun.rgb * wx_hg(0.6, dot(view, sun)) * tau * exp(-tau) * step(0.0, sun.y);
    let lit = albedo * (SKY_BANK_LIGHT * w.cloud_light.rgb / WX_PI * alpha + fwd);
    var dist = WX_DECK_FAR;
    if deck_dist > 0.0 {
        dist = min(deck_dist, WX_DECK_FAR);
    }
    return wx_over_sky(behind, vec4<f32>(lit, alpha), dist);
}

// The sky radiance `behind` along upward `dir` with the deck in front, averaged over a
// cone of `cone` radians around `dir` (for reflections: the spread of the reflected rays
// over the pixel and the unresolved slopes; no screen derivatives here). The cone's
// footprint on the deck sets the mip level and the softness of the cloud edges, so a
// rippled sea reflects blurred clouds instead of a hard cloud/gap mask per pixel.
fn wx_sky_with_clouds(behind: vec3<f32>, dir: vec3<f32>, cone: f32) -> vec3<f32> {
    let w = frame.weather;
    if w.cloud_map.w < 0.5 {
        return behind;
    }
    let deck = wx_deck_point(dir);
    if deck.z <= 0.0 {
        return behind;
    }
    // The cone's footprint on the deck, widened at grazing angles; 1024-texel tiles.
    let footprint = deck.z * max(cone, 0.002) / max(dir.y, 0.05);
    let lod = clamp(log2(footprint * w.cloud_map.z * 1024.0), 0.0, 12.0);
    let c = wx_cloud_shade(dir, wx_cloud_level_filtered(deck.xy, lod));
    return wx_over_sky(behind, c, deck.z);
}

// ---- The data's cloud layer ------------------------------------------------------------
//
// Under the data's sky (`layer.w` = 1) the clouds are the weather
// type's cloud texture as the data stores it, on the data's cloud dome around the eye
// (documentation/rendering/weather.md, "Clouds from the data"): its colour times the tables'
// `CloudsColor` (a display colour, as the sky picture's), its alpha the opacity, mapped by
// the view's direction as the dome's mesh maps it (the texture drawn out into long flat
// streaks towards the horizon), over the layer's place in the world (the deck's tile and
// drift: it drifts with the wind and stays put as the eye moves). The sea's reflection and
// the shadows read the same layer; the volumetric clouds take their coverage and hue from
// it (clouds.wgsl `cl_layer_cover`), and its fog (`cl_layer_fog`).

fn wx_layer_on() -> bool {
    return frame.weather.layer.w > 0.5;
}

// Whether the layer's clouds fade by the data's clouds fog over the cloud dome
// (`ds_cloud_fog`: the data's fog ends are known), not through the weather's fog along the
// view.
fn wx_layer_data_fog() -> bool {
    return wx_layer_on() && frame.data_sky.sun_reflect.w > 0.5;
}

// The cloud texture's UV seen from local (x, z) `origin` along unit `dir`.
fn wx_dome_uv(origin: vec2<f32>, dir: vec3<f32>) -> vec2<f32> {
    let h = length(dir.xz);
    var d = vec2<f32>(1.0, 0.0);
    if h > 1e-6 {
        d = dir.xz / h;
    }
    let el = degrees(asin(clamp(dir.y, -1.0, 1.0)));
    let a = frame.data_sky.cloud_axes;
    let t = vec2<f32>(a.x * d.x + a.y * d.y, a.z * d.x + a.w * d.y) * ds_cloud_ring(el);
    return t + wx_cloud_uv(origin);
}

// Local (x, z) of the layer's texel at `uv` (for the transition mask).
fn wx_layer_xz(uv: vec2<f32>) -> vec2<f32> {
    let w = frame.weather;
    return (uv - w.cloud_map.xy) / max(w.cloud_map.z, 1e-9);
}

// The type in force and the next one blended (premultiplied: rgb the colour times the
// opacity, a the opacity), the next one's share wiped through the transition mask; the
// texture's own colour.
fn wx_layer_blend(uv: vec2<f32>, c0: vec4<f32>, c1: vec4<f32>) -> vec4<f32> {
    let w = frame.weather;
    var c = vec4<f32>(c0.rgb * c0.a, c0.a);
    if w.layer.y > 0.0 {
        let s = wx_wipe_share(w.layer.y, wx_layer_xz(uv));
        c = mix(c, vec4<f32>(c1.rgb * c1.a, c1.a), s);
    }
    return c;
}

// `wx_layer_blend` with the colour times the clouds' colour.
fn wx_layer_mix(uv: vec2<f32>, c0: vec4<f32>, c1: vec4<f32>) -> vec4<f32> {
    let c = wx_layer_blend(uv, c0, c1);
    return vec4<f32>(c.rgb * frame.data_sky.clouds.rgb, c.a);
}

// The layer at `uv` with the screen gradients `dx`, `dy` of the UV.
fn wx_layer_grad(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
    let a = i32(frame.weather.layer.x);
    let c0 = textureSampleGrad(cloud_thin_tex, cloud_samp, uv, a, dx, dy);
    let c1 = textureSampleGrad(cloud_thin_tex, cloud_samp, uv, min(a + 1, 2), dx, dy);
    return wx_layer_mix(uv, c0, c1);
}

// The layer at `uv`, mip level `lod`, in the texture's own colour (the volumetric clouds,
// clouds.wgsl, whose light already has the clouds' colour).
fn wx_layer_raw(uv: vec2<f32>, lod: f32) -> vec4<f32> {
    let a = i32(frame.weather.layer.x);
    let c0 = textureSampleLevel(cloud_thin_tex, cloud_samp, uv, a, lod);
    let c1 = textureSampleLevel(cloud_thin_tex, cloud_samp, uv, min(a + 1, 2), lod);
    return wx_layer_blend(uv, c0, c1);
}

// The layer at `uv`, mip level `lod`.
fn wx_layer_level(uv: vec2<f32>, lod: f32) -> vec4<f32> {
    let c = wx_layer_raw(uv, lod);
    return vec4<f32>(c.rgb * frame.data_sky.clouds.rgb, c.a);
}

// The mip level for the layer along `dir` averaged over a cone of `cone` radians (the
// reflections): the dome's mapping's rate of texture repeats per radian there, across and
// along the elevation (it is steep near the horizon).
fn wx_layer_lod(dir: vec3<f32>, cone: f32) -> f32 {
    let el = degrees(asin(clamp(dir.y, -1.0, 1.0)));
    let across = ds_cloud_ring(el) / max(cos(radians(el)), 0.05);
    let along = abs(ds_cloud_ring(el + 1.0) - ds_cloud_ring(el - 1.0)) * (90.0 / WX_PI);
    let size = f32(textureDimensions(cloud_thin_tex).x);
    return clamp(log2(max(cone, 0.002) * max(across, along) * size), 0.0, 12.0);
}

// `behind` with the layer `c` (premultiplied, `wx_layer_*`) in front along `dir`: its
// colour shown as the data's sky picture is (`ds_display`), faded into the band's colour
// (the tables' `FogColor`) by the data's clouds fog over the cloud dome (`ds_cloud_fog`;
// stock's layer is all fog, so its overcast sky is its `FogColor` as the original's is,
// notes/observed/presentation/clouds.md); without the data's fog ends, seen through the
// weather's fog along the view. The sky picture behind the clouds is not fogged.
fn wx_layer_over(behind: vec3<f32>, c: vec4<f32>, dir: vec3<f32>) -> vec3<f32> {
    if c.a <= 1e-5 {
        return behind;
    }
    var col = ds_display(c.rgb / c.a);
    if wx_layer_data_fog() {
        let el = degrees(asin(clamp(dir.y, -1.0, 1.0)));
        col = mix(col, frame.data_sky.band_color.rgb, ds_cloud_fog(el));
    } else if wx_on() {
        col = wx_fog_ray(col, dir, WX_FAR);
    }
    return mix(behind, col, clamp(c.a, 0.0, 1.0));
}

// Transmittance of direct light along unit `l` at `p` through the layer: the layer's
// opacity seen from `p` towards the light, scaled so its mean over the sky is the deck's
// mean sun transmittance (cloud_map2.z: the light's level stays the weather's, the
// pattern is the drawn clouds').
fn wx_layer_shadow(p: vec3<f32>, l: vec3<f32>) -> f32 {
    let w = frame.weather;
    if l.y < 0.03 || w.layer.z < 1e-3 {
        return w.cloud_map2.z;
    }
    let a = wx_layer_level(wx_dome_uv(p.xz, l), 3.0).a;
    return clamp(1.0 - (1.0 - w.cloud_map2.z) * a / w.layer.z, 0.0, 1.0);
}

// ---- Moon and night sky ---------------------------------------------------------------

// Moonlight on a surface at `p` with normal `n` (Lambert irradiance; 0 without a moon).
fn wx_moon_irradiance(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let w = frame.weather;
    let lm = w.moon_dir.xyz;
    let n_dot_l = dot(n, lm);
    if w.moon_dir.w <= 0.0 || n_dot_l <= 0.0 || lm.y <= 0.0 {
        return vec3<f32>(0.0);
    }
    return w.moon_light.rgb * n_dot_l * wx_cloud_shadow(p, lm);
}

// Mean radiance of the night sky (glow of the moonless sky and the moonlit sky), for
// reflections and ambient terms that do not model it per direction.
fn wx_night_sky_mean() -> vec3<f32> {
    return frame.weather.night_sky.rgb * (1.0 + frame.weather.cloud_map2.w)
        + frame.weather.moon_sky.rgb;
}

// PCG-style hash of three integers to four floats in [0, 1).
fn wx_hash(v: vec3<u32>) -> vec4<f32> {
    var x = v * 1664525u + 1013904223u;
    x.x += x.y * x.z;
    x.y += x.z * x.x;
    x.z += x.x * x.y;
    x = x ^ (x >> vec3<u32>(16u));
    x.x += x.y * x.z;
    x.y += x.z * x.x;
    x.z += x.x * x.y;
    let w = (x.x ^ (x.y >> 7u)) * 747796405u + x.z;
    return vec4<f32>(vec4<u32>(x, w ^ (w >> 13u)) >> vec4<u32>(8u)) / 16777216.0;
}

// Stars cells per cube face edge, and the share of cells holding a star (about 7000 stars
// down to magnitude 6.5, as many as the eye sees).
const WX_STAR_CELLS: f32 = 192.0;
const WX_STAR_SHARE: f32 = 0.032;

// Radiance of the star field along unit `view` for a pixel of `pixel` radians: one star
// at most per cell of a cube map in the celestial frame (rotated by latitude and sidereal
// time, CPU), magnitudes from the number–magnitude law N(<m) ∝ 10^(m/2) up to the
// brightest (about -1), each a Gaussian of a pixel's width carrying its whole light.
fn wx_stars(view: vec3<f32>, pixel: f32) -> vec3<f32> {
    let w = frame.weather;
    let scale = w.stars_x.w;
    if scale <= 0.0 {
        return vec3<f32>(0.0);
    }
    let c = vec3<f32>(dot(w.stars_x.xyz, view), dot(w.stars_y.xyz, view), dot(w.stars_z.xyz, view));
    let a = abs(c);
    var face = 0u;
    var uv: vec2<f32>;
    var major: f32;
    if a.x >= a.y && a.x >= a.z {
        face = select(0u, 1u, c.x < 0.0);
        uv = c.yz / a.x;
        major = sign(c.x);
    } else if a.y >= a.z {
        face = select(2u, 3u, c.y < 0.0);
        uv = c.xz / a.y;
        major = sign(c.y);
    } else {
        face = select(4u, 5u, c.z < 0.0);
        uv = c.xy / a.z;
        major = sign(c.z);
    }
    let cell = floor((uv * 0.5 + 0.5) * WX_STAR_CELLS);
    let h = wx_hash(vec3<u32>(vec2<u32>(cell + 1.0), face));
    if h.x >= WX_STAR_SHARE {
        return vec3<f32>(0.0);
    }
    // The star, kept off the cell's edges.
    let sp = (cell + 0.15 + 0.7 * h.yz) / WX_STAR_CELLS * 2.0 - 1.0;
    var s: vec3<f32>;
    if face < 2u {
        s = vec3<f32>(major, sp.x, sp.y);
    } else if face < 4u {
        s = vec3<f32>(sp.x, major, sp.y);
    } else {
        s = vec3<f32>(sp.x, sp.y, major);
    }
    let d = length(cross(c, normalize(s)));
    let sigma = max(pixel * 0.55, 1e-5);
    let mag = max(6.5 + 2.0 * log2(max(h.w, 1e-6)) * 0.30103, -1.2);
    let flux = pow(10.0, -0.4 * mag) * scale;
    let tint = mix(vec3<f32>(1.0, 0.82, 0.66), vec3<f32>(0.80, 0.88, 1.0), fract(h.x * 977.0));
    return tint * flux * exp(-d * d / (2.0 * sigma * sigma)) / (2.0 * WX_PI * sigma * sigma);
}

// Soft blob for the moon's maria.
fn wx_blob(p: vec2<f32>, c: vec2<f32>, r: f32) -> f32 {
    let d = length(p - c) / r;
    return exp(-d * d * 2.0);
}

// Radiance of the moon's disc along unit `view` (pixel size `pixel` radians): a sphere lit
// by the sun from its true direction (the phase follows from the geometry; Lommel-Seeliger
// shading as for dusty surfaces), a few darker maria, faint earthshine, anti-aliased edge.
fn wx_moon_disc(view: vec3<f32>, pixel: f32) -> vec3<f32> {
    let w = frame.weather;
    let cos_r = w.moon_dir.w;
    if cos_r <= 0.0 {
        return vec3<f32>(0.0);
    }
    let m = w.moon_dir.xyz;
    let nu = dot(view, m);
    if nu < cos_r - 4.0 * pixel {
        return vec3<f32>(0.0);
    }
    let sin_r = sqrt(max(1.0 - cos_r * cos_r, 1e-12));
    let q = (view - m * nu) / sin_r;
    let rq = length(q);
    let edge = clamp((1.0 - rq) * sin_r / max(pixel, 1e-6) + 0.5, 0.0, 1.0);
    if edge <= 0.0 {
        return vec3<f32>(0.0);
    }
    let qq = q / max(rq, 1.0);
    let z = sqrt(max(1.0 - dot(qq, qq), 0.0));
    let n = normalize(qq - m * z);
    let mu0 = max(dot(n, frame.sun_dir.xyz), 0.0);
    let lit = 2.0 * mu0 / (mu0 + max(z, 0.05));
    // Disc coordinates with "up" towards the zenith.
    var e1 = cross(m, vec3<f32>(0.0, 1.0, 0.0));
    if dot(e1, e1) < 1e-6 {
        e1 = vec3<f32>(1.0, 0.0, 0.0);
    }
    e1 = normalize(e1);
    let e2 = cross(e1, m);
    let p = vec2<f32>(dot(qq, e1), dot(qq, e2));
    let maria = 1.0 - 0.28 * (wx_blob(p, vec2<f32>(-0.25, 0.35), 0.3) + wx_blob(p, vec2<f32>(0.2, 0.25), 0.25)
        + wx_blob(p, vec2<f32>(-0.45, -0.1), 0.22) + wx_blob(p, vec2<f32>(0.1, -0.3), 0.18));
    return WX_MOON_TINT * w.moon_light.w * (lit * maria + 0.003) * edge;
}

// ---- Precipitation on surfaces --------------------------------------------------------

// Horizontal response and fall speed shared by visible drops and the film
// they deposit. The latter uses the midpoint of the drop distribution.
fn wx_rain_velocity(wind: vec4<f32>, weight: f32) -> vec3<f32> {
    let speed = length(wind.xz);
    let response = mix(speed / 45.0, 0.8 - 0.3 * weight, smoothstep(6.0, 15.0, speed));
    return vec3<f32>(wind.x * response, -(5.5 + 3.5 * weight), wind.z * response);
}

// Rain falls onto decks and blows against windward faces. A residual film
// remains on the lee side. Use the streaks' mean fall speed and drift.
fn wx_wetness(n: vec3<f32>) -> f32 {
    let w = frame.weather;
    if w.precip.z <= 0.0 {
        return 0.0;
    }
    let incoming = normalize(-wx_rain_velocity(w.wind, 0.5));
    let exposure = max(0.7 * n.y, dot(n, incoming));
    return w.precip.z * (0.25 + 0.75 * smoothstep(-0.35, 0.85, exposure));
}

// Slope (dh/dx, dh/dz) of the rings raindrops make on the water at world-anchored (x, z)
// (local plus frame.anchor.zw), seen
// from `dist` metres (they fade within 60 m): two grids of cells, one drop per cell, each
// a ring that spreads and decays over about 0.8 s.
fn wx_rain_ripples(xz: vec2<f32>, dist: f32) -> vec2<f32> {
    let k = frame.weather.wind.w;
    if k <= 0.0 || dist > 60.0 {
        return vec2<f32>(0.0);
    }
    let fade = (1.0 - dist / 60.0) * (1.0 - dist / 60.0) * k;
    var slope = vec2<f32>(0.0);
    for (var layer = 0u; layer < 2u; layer++) {
        let size = select(0.55, 0.37, layer == 1u);
        let p = xz / size + f32(layer) * 0.37;
        // (Repeating every gpu.rs `RIPPLE_PERIOD_M`: 1850 or 2750 cells, so the world
        // anchor's reduction does not move the rings.)
        let period = select(1850, 2750, layer == 1u);
        let cell = ((vec2<i32>(floor(p)) % period) + period) % period;
        let h = wx_hash(vec3<u32>(bitcast<vec2<u32>>(cell), layer + 7u));
        let to = fract(p) - 0.5 - (h.xy - 0.5) * 0.5;
        let d = length(to);
        let age = fract(frame.weather.precip.w * 1.25 + h.z);
        let x = (d - age * 0.55) * 22.0;
        let amp = (1.0 - age) * (1.0 - age) * exp(-x * x * 0.25) * sin(x);
        slope += to / max(d, 1e-3) * amp;
    }
    return slope * 0.35 * fade;
}
