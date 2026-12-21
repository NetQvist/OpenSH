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
// The volumetric clouds' Beer shadow map (src/pass/clouds/shadow.rs): r the sun's share
// reaching the surfaces under the layer along the light's ray through the texel, g that
// light against its mean (the light shafts); `frame.cloud_volume.shadow` places it. Read
// with the clamping sampler `lut_samp`.
@group(0) @binding(16) var cloud_shadow_tex: texture_2d<f32>;
// The volumetric clouds seen from the main camera in every upward direction
// (src/pass/clouds.rs, `wx_pano_uv`): rgb their light (premultiplied), a their
// transmittance. Read with the repeating sampler `cloud_samp`.
@group(0) @binding(17) var cloud_pano_tex: texture_2d<f32>;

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

// Fog banks (documentation/rendering/weather.md, "Fog banks"): the world size (m) of the
// drifting pattern's repeat, how far along the ray it is read at most, and how much a bank
// thickens or thins the fog and brightens or darkens its light. *Our choice*: banks a few
// hundred metres across; about even in the mean, so the drawn visibility stays the level's.
const WX_BANK_TILE: f32 = 4600.0;
const WX_BANK_REACH: f32 = 1500.0;
const WX_BANK_THICK: f32 = 0.8;
const WX_BANK_THIN: f32 = 0.35;
const WX_BANK_LIGHT: f32 = 0.10;

// How thick the drifting fog stands along `dir` over `dist` metres: -1 (a gap) … 1 (a bank),
// 0 without fog or banks (thin.z). Read from the cloud map, drifting with the wind, at two
// places along the ray, so banks pass each other as they and the eye move.
fn wx_fog_bank(dir: vec3<f32>, dist: f32) -> f32 {
    let w = frame.weather;
    if w.thin.z <= 0.0 || w.cloud_map.z <= 0.0 {
        return 0.0;
    }
    let eye = frame.camera_pos.xyz;
    // Up to where the ray leaves the fog layer: a bank's top shows against the sky.
    let reach = min(min(dist, WX_BANK_REACH), 1.2 * w.fog.y / max(dir.y, 1e-3));
    // A whole number of repeats of the map's tile, so the drift still wraps unseen.
    let repeats = max(round(1.0 / (w.cloud_map.z * WX_BANK_TILE)), 1.0);
    // The pattern leans over with the height, so a bank is a low billow three times as wide
    // as tall, not a curtain.
    let lean = vec2<f32>(3.0, -1.7) * (eye_height() + dir.y * reach);
    let far = eye.xz + dir.xz * reach + lean;
    let near = eye.xz + dir.xz * reach * 0.4 + 0.4 * lean;
    let broad = textureSampleLevel(cloud_tex, cloud_samp, wx_cloud_uv(far) * repeats, 3.0).r;
    let wisp = textureSampleLevel(cloud_tex, cloud_samp, wx_cloud_uv(near) * repeats * 3.0, 3.0).r;
    let n = 2.0 * mix(broad, wisp, 0.4) - 1.0;
    // None close to the eye.
    return clamp(1.6 * n, -1.0, 1.0) * w.thin.z * smoothstep(60.0, 500.0, dist);
}

// The fog's optical depth over its even one along `dir`.
fn wx_bank_depth(dir: vec3<f32>, dist: f32) -> f32 {
    let bank = wx_fog_bank(dir, dist);
    return 1.0 + bank * select(WX_BANK_THIN, WX_BANK_THICK, bank > 0.0);
}

// Optical depth of fog, precipitation and spray from the camera along `dir` over `dist`.
// The fog's own depth is drawn thinner near the camera (times d / (d + fog2.w), src/weather.rs
// FOG_NEAR_SHARE): the near view keeps its contrast, far away it thickens to the shared
// visibility.
fn wx_fog_depth(dir: vec3<f32>, dist: f32) -> f32 {
    let w = frame.weather;
    let y0 = eye_height();
    return wx_layer_depth(w.fog.x, w.fog.y, y0, dir.y, dist) * (dist / (dist + w.fog2.w))
            * wx_bank_depth(dir, dist)
        + wx_layer_depth(w.fog.z, w.fog.w, y0, dir.y, dist)
        + wx_layer_depth(w.fog2.x, w.fog2.y, y0, dir.y, dist);
}

// Henyey-Greenstein phase function.
fn wx_hg(g: f32, cos_t: f32) -> f32 {
    return (1.0 - g * g) / (4.0 * WX_PI * pow(max(1.0 + g * g - 2.0 * g * cos_t, 1e-4), 1.5));
}

// World size (m) of the cloud map's repeat the rain shafts are read at (stock's).
const WX_SHAFT_TILE: f32 = 13000.0;
// Light of the rain shafts along `dir` over `dist` (1 without rain): sample the moving cloud field at the base of a rain shaft. The fall
// time tilts the shaft downwind. Modulate light only, preserving extinction.
fn wx_storm_light(dir: vec3<f32>, dist: f32) -> f32 {
    let w = frame.weather;
    if w.cloud_map.w < 0.5 || w.precip.x != 1.0 || w.precip.y <= 0.0 {
        return 1.0;
    }
    let eye = frame.camera_pos.xyz;
    let base = max(w.clouds.y, 100.0);
    // The shaft along this bearing, at the same place for the sky and for the sea below it:
    // sampled at the sea's own distance the pattern crowded into a pale line at the horizon.
    let reach = min(3200.0, max(base - eye_height(), 0.0) / max(dir.y, 0.05));
    let range = min(dist, reach);
    let p = eye + dir * reach;
    let fall = clamp(base - sea_height(p), 0.0, base);
    let source = p.xz - w.wind.xz * (0.65 * fall / 7.0);
    // Shafts of one size in the world whatever the cloud map's tile (13 to 63 km between
    // the sets): a whole number of repeats, so the drifting map still wraps unseen.
    let uv = wx_cloud_uv(source) * max(round(1.0 / (w.cloud_map.z * WX_SHAFT_TILE)), 1.0);
    let bank = textureSampleLevel(cloud_tex, cloud_samp, uv, 3.0).r;
    let shaft = textureSampleLevel(cloud_tex, cloud_samp, uv * 3.0, 2.0).r;
    let column = mix(bank, shaft, 0.45 * fall / base);
    // Fog in front of the shaft hides it (the drawn fog's depth, `wx_fog_depth`).
    let veil = wx_layer_depth(w.fog.x, w.fog.y, eye_height(), dir.y, reach) * (reach / (reach + w.fog2.w));
    let rain = w.precip.y * smoothstep(0.0, 450.0, range) * exp(-veil * w.thin.y);
    return 1.0 + rain * (0.16 - 0.38 * smoothstep(0.22, 0.78, column));
}

// The wet air's light along `dir`: the rain shafts' and the wind-driven mist's over low
// water (limited to the spray layer). One value for the sky and the sea.
fn wx_air_light(dir: vec3<f32>, dist: f32) -> f32 {
    let w = frame.weather;
    var light = wx_storm_light(dir, dist) + WX_BANK_LIGHT * wx_fog_bank(dir, dist);
    if w.fog2.x > 0.0 && w.cloud_map.w > 0.5 {
        let p = frame.camera_pos.xyz + dir * min(0.5 * dist, 450.0);
        let haze = textureSampleLevel(cloud_tex, cloud_samp, wx_cloud_uv(p.xz) * 12.0, 2.0).r;
        let spray = wx_layer_depth(w.fog2.x, w.fog2.y, eye_height(), dir.y, min(dist, 900.0));
        light += (haze - 0.5) * 0.38 * (1.0 - exp(-4.0 * spray));
    }
    return light;
}

// Radiance the fog scatters towards the eye along `dir`: the isotropic part (sky, ground,
// multiply scattered sun and moon, CPU) and the sun forward-scattered around its direction.
fn wx_fog_light(dir: vec3<f32>, dist: f32) -> vec3<f32> {
    let w = frame.weather;
    var sun = frame.sun_color.rgb * w.fog_light.w * wx_hg(0.6, dot(dir, frame.sun_dir.xyz));
    if w.fog_light.w > 0.0 {
        // Light shafts: the lobe only where the volumetric clouds let the sun through.
        sun *= wx_shaft_light(dir, dist);
    }
    return w.fog_light.rgb * wx_air_light(dir, dist) + sun;
}

// The layer's mean opacity from which its deck closes over the sky, and is closed.
const WX_CLOSED_DECK: vec2<f32> = vec2<f32>(0.6, 0.95);

// The data's clear sky `sky` behind the volumetric clouds: under a closed deck there is no
// blue to see where the far clouds fade into the air, but the tables' haze (`FogColor`).
fn wx_sky_behind_deck(sky: vec3<f32>) -> vec3<f32> {
    if !wx_layer_on() {
        return sky;
    }
    let closed = smoothstep(WX_CLOSED_DECK.x, WX_CLOSED_DECK.y, frame.weather.layer.z);
    return mix(sky, frame.data_sky.band_color.rgb, closed);
}

// The sky `sky` along the upward unit `dir` seen through a fog bank (fog levels 1 to 3; the
// clear day's haze leaves the sky as it is): the fog layer the sea fades into, opaque at the
// horizon and thin overhead, so sea and sky meet in one colour.
fn wx_sky_fog(sky: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    let w = frame.weather;
    if !wx_on() || w.thin.y <= 0.0 {
        return sky;
    }
    let up = max(dir.y, 0.0);
    // The way through the layer, for the drawn fog's clear near range.
    let path = w.fog.y / max(up, 1e-3);
    let depth = wx_layer_depth(w.fog.x, w.fog.y, eye_height(), up, WX_FAR) * (path / (path + w.fog2.w))
        * wx_bank_depth(dir, WX_FAR);
    return mix(sky, wx_fog_light(dir, WX_FAR), (1.0 - exp(-depth)) * w.thin.y);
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
    if wx_volume_shadow_on(l) {
        // The volumetric clouds' own shadow; the mean beyond the map.
        let s = wx_volume_shadow_at(p);
        return mix(w.cloud_map2.z, s.x, s.z);
    }
    if wx_layer_on() {
        return wx_layer_shadow(p, l);
    }
    if w.cloud_map.w < 0.5 || l.y < 0.03 {
        return w.cloud_map2.z;
    }
    let h = max(w.clouds.y - sea_height(p), 0.0);
    let d = wx_cloud_level(p.xz + l.xz * (h / l.y), 3.0);
    return exp(-(d.x * w.clouds.z + d.z) * WX_SHADOW_DEPTH);
}

// Distance from the camera along unit `dir` to the deck's base (the curved Earth), or -1
// when the camera is at or above it.
fn wx_deck_distance(dir: vec3<f32>) -> f32 {
    let h0 = max(eye_height(), 0.0);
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
        // fogged: the heavy-fog sky is fog-coloured puffs over its picture).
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
    if wx_volume_sky_on() {
        return wx_volume_over(behind, dir, cone, 1.0).rgb;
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

// ---- The volumetric clouds' shared maps ---------------------------------------------------
//
// With the volumetric clouds (documentation/rendering/clouds.md) the shadows on the sea and
// the scene, the fog's light shafts and the clouds the sea reflects come from the volume
// itself: a Beer shadow map marched towards the light and a panorama marched round the main
// camera (src/pass/clouds.rs), so they lie where the volume's clouds are drawn.

// Whether light along unit `l` has the volume's shadow map (it was marched along `l`).
fn wx_volume_shadow_on(l: vec3<f32>) -> bool {
    let v = frame.cloud_volume;
    return v.shadow.w > 0.5 && dot(l, v.light.xyz) > 0.9998;
}

// The shadow map at the light's ray through `p`: x the light reaching a surface, y the
// light against its mean, z 1 inside the map falling to 0 at its edge.
fn wx_volume_shadow_at(p: vec3<f32>) -> vec3<f32> {
    let v = frame.cloud_volume;
    let l = v.light.xyz;
    // Where the ray meets the sea: the map's key.
    let q = p.xz - l.xz * (sea_height(p) / max(l.y, 0.02));
    let uv = (q - v.shadow.xy) * v.shadow.z + vec2<f32>(0.5);
    let edge = max(abs(uv.x - 0.5), abs(uv.y - 0.5));
    let s = textureSampleLevel(cloud_shadow_tex, lut_samp, uv, 0.0).rg;
    return vec3<f32>(s, 1.0 - smoothstep(0.44, 0.5, edge));
}

// Samples of the shadow map along a view ray for the light shafts.
const WX_SHAFT_STEPS: i32 = 8;

// The sun's light in the fog along `dir` over `dist` metres against its mean (1 without the
// volume's shadow map): the share of the fog's lit stretch the clouds leave in the sun,
// sampled where the fog scatters towards the eye (equal shares of its in-scattering).
// Light shafts under broken cloud; it scales only the fog's sun lobe (`wx_fog_light`).
fn wx_shaft_light(dir: vec3<f32>, dist: f32) -> f32 {
    let v = frame.cloud_volume;
    if !wx_volume_shadow_on(frame.sun_dir.xyz) {
        return 1.0;
    }
    let d = min(dist, 0.5 / v.shadow.z);
    let tau = wx_fog_depth(dir, d);
    if tau < 1e-3 || d < 1.0 {
        return 1.0;
    }
    let sigma = tau / d;
    let lit = 1.0 - exp(-tau);
    var sum = 0.0;
    for (var i = 0; i < WX_SHAFT_STEPS; i++) {
        let xi = (f32(i) + 0.5) / f32(WX_SHAFT_STEPS);
        let t = -log(1.0 - xi * lit) / sigma;
        let s = wx_volume_shadow_at(frame.camera_pos.xyz + dir * t);
        sum += mix(1.0, s.y, s.z);
    }
    return sum / f32(WX_SHAFT_STEPS);
}

// Whether the volume's panorama is drawn (the sea reflects the volumetric clouds).
fn wx_volume_sky_on() -> bool {
    return frame.cloud_volume.light.w > 0.5;
}

// The panorama's place for unit `dir`: u the bearing, v the height to the power 2/3 (more
// rows near the horizon, where the sea's reflections look).
fn wx_pano_uv(dir: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(atan2(dir.x, -dir.z) / (2.0 * WX_PI) + 0.5, pow(clamp(dir.y, 0.0, 1.0), 2.0 / 3.0));
}

// The direction of the panorama's place `uv`.
fn wx_pano_dir(uv: vec2<f32>) -> vec3<f32> {
    let az = (uv.x - 0.5) * 2.0 * WX_PI;
    let y = uv.y * sqrt(uv.y);
    let h = sqrt(max(1.0 - y * y, 0.0));
    return vec3<f32>(h * sin(az), y, -h * cos(az));
}

// The volumetric clouds' transmittance along unit `dir` from the main camera (1 without the
// panorama): what the sun's halo keeps behind them.
fn wx_volume_transmittance(dir: vec3<f32>) -> f32 {
    if !wx_volume_sky_on() {
        return 1.0;
    }
    let size = vec2<f32>(textureDimensions(cloud_pano_tex));
    var uv = wx_pano_uv(dir);
    uv.y = clamp(uv.y, 0.5 / size.y, 1.0 - 0.5 / size.y);
    return clamp(textureSampleLevel(cloud_pano_tex, cloud_samp, uv, 0.0).a, 0.0, 1.0);
}

// `behind` (rgb) with the volumetric clouds in front along upward `dir`, as the sky pass
// composites their picture (sky.wgsl `sky_clouded`), from the panorama averaged over a cone
// of `cone` radians (its mip levels: a rippled sea reflects blurred clouds); `k` the share
// of the clouds shown (the data's `CloudsReflection`). a: the clouds' opacity there.
fn wx_volume_over(behind: vec3<f32>, dir: vec3<f32>, cone: f32, k: f32) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(cloud_pano_tex));
    var uv = wx_pano_uv(dir);
    let lod = clamp(log2(max(cone, 1e-4) * size.x / (2.0 * WX_PI)), 0.0, f32(textureNumLevels(cloud_pano_tex)) - 1.0);
    // The sampler wraps in both axes. At the horizon clamp each mip
    // separately so a varying wave slope never jumps a whole texel row.
    let level = floor(lod);
    let pad = 0.5 * exp2(level) / size.y;
    var c: vec4<f32>;
    if min(uv.y, 1.0 - uv.y) < 2.0 * pad {
        let a = vec2<f32>(uv.x, clamp(uv.y, pad, 1.0 - pad));
        let b = vec2<f32>(uv.x, clamp(uv.y, 2.0 * pad, 1.0 - 2.0 * pad));
        c = mix(textureSampleLevel(cloud_pano_tex, cloud_samp, a, level),
                textureSampleLevel(cloud_pano_tex, cloud_samp, b, level + 1.0), fract(lod));
    } else {
        c = textureSampleLevel(cloud_pano_tex, cloud_samp, uv, lod);
    }
    // At the zenith all bearings converge. The final row is sampled
    // below that pole, so using one azimuth there stretches clouds into
    // spokes through Snell's window. Close the cap with one common mean.
    let cap = (1.0 - uv.y) * size.y;
    if cap < 1.0 {
        let top = 1.0 - 0.5 / size.y;
        var pole = vec4<f32>(0.0);
        for (var i = 0; i < 8; i++) {
            let at = vec2<f32>((f32(i) + 0.5) / 8.0, top);
            pole += textureSampleLevel(cloud_pano_tex, cloud_samp, at, 0.0);
        }
        c = mix(pole * 0.125, c, smoothstep(0.0, 1.0, cap));
    }
    let t = mix(1.0, clamp(c.a, 0.0, 1.0), k);
    // The air in front of the clouds (none under the data's clouds fog, as the march).
    var air = 1.0;
    if !wx_layer_data_fog() {
        let d = wx_deck_distance(dir);
        air = exp(-select(WX_DECK_FAR, min(d, WX_DECK_FAR), d > 0.0) / WX_AIR_SCALE);
    }
    let grey = vec3<f32>(luminance(behind));
    let hazed = mix(behind, grey, 0.75) * frame.weather.cloud_map2.z;
    return vec4<f32>(behind * t + c.rgb * k + hazed * (1.0 - t) * (1.0 - air), 1.0 - t);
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
// stock's layer is all fog, so its overcast sky is its `FogColor`);
// without the data's fog ends, seen through the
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
