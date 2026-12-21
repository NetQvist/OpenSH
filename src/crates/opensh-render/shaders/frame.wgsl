// Frame bindings (group 0) and the sun shadow lookup, shared by forward.wgsl, sky.wgsl and
// ocean.wgsl: the renderer prepends this file to each.
// Layout: `gpu::FrameUniforms` (documentation/rendering/README.md).

// Caps of the frame's light and wet-box arrays (src/sinking.rs `MAX_SHIP_LIGHTS`,
// `MAX_WET_BOXES`; a test keeps them equal): loops take at most these, whatever the count.
const MAX_SHIP_LIGHTS: u32 = 64u;
const MAX_WET_BOXES: u32 = 8u;
const WATERLINE_STATIONS: u32 = 32u;
// Cells per side of the point lights' grids (src/sinking/light_grid.rs `LIGHT_GRID`).
const LIGHT_GRID: u32 = 16u;

struct Frame {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    // xyz: unit direction towards the sun.
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sky_color: vec4<f32>,
    ground_color: vec4<f32>,
    // xyz: unit camera forward; view depth = dot(p - camera_pos, camera_forward); w: the
    // material textures' LOD bias (negative when upscaling).
    camera_forward: vec4<f32>,
    shadow_matrices: array<mat4x4<f32>, 4>,
    // View depth where each cascade ends.
    cascade_far: vec4<f32>,
    // World size of one shadow texel per cascade.
    cascade_texel: vec4<f32>,
    // x: cascade count (0 = off), y: 1 / shadow map resolution, z: fade start depth;
    // w: surface detail strength (forward.wgsl `surface_detail`; a free slot, not shadows).
    shadow_params: vec4<f32>,
    // Clip -> world direction (camera rotation only).
    sky_inv_view_proj: mat4x4<f32>,
    // xyz: sun illuminance at the top of the atmosphere; w: 1 = sky enabled.
    sun_illuminance: vec4<f32>,
    // xyz: ground albedo below the horizon; w: viewer altitude (m).
    ground_albedo: vec4<f32>,
    // x: cosine of the sun disc's angular radius, y: its solid angle (sr), z: 1 = the ocean
    // covers everything below the horizon.
    sun_disc: vec4<f32>,
    // Water (see "Water" below): x: local y of the wavy surface above the camera, y: 1 = a
    // sea is drawn, z: mean sea level, w: camera near-plane distance.
    water: vec4<f32>,
    // Surface slope (x,z), lens radius and mesh alignment weight.
    water_lens: vec4<f32>,
    // Weather and the night sky (weather.wgsl; src/weather.rs `WeatherUniforms`).
    weather: Weather,
    // The point lights: fires, flashes, a room's lamps (src/sinking/light_grid.rs).
    point_lights: PointLights,
    // x wet hull boxes, y boat films after them (at most MAX_WET_BOXES total).
    wet_params: vec4<f32>,
    // Per box: three rows of world -> model, (min, wetness), (max, 0).
    // Per film: centre and heading, length/beam/top/fade, twelve wash heights.
    wet: array<vec4<f32>, 40>,
    // Port and starboard surface y, half breadth (m), exposed share.
    waterlines: array<array<vec4<f32>, WATERLINE_STATIONS>, 2>,
    // Interior frames (src/interior.rs): [0] rgb glow tint, w 1 = interior; [1] rgb fog
    // colour, w fog max; [2] x fog near, y fog far (m), z ambient share not shaped by the
    // light maps.
    interior: array<vec4<f32>, 3>,
    // The water volume's optics (src/ocean.rs `UnderwaterLook`), per metre, rgb: [0]
    // extinction c, [1] scattering b, [2] daylight falloff K_d; [0].w: the pre-exposure of
    // what an eye under water sees (`water_eye_gain`; 1 above the water).
    water_optics: array<vec4<f32>, 3>,
    // World anchoring of procedural patterns (gpu.rs `pattern_anchor`): x unused, y
    // the height of the render origin over the sea (`eye_height`), zw the render origin's
    // world (x, z) modulo the rain rings' period.
    anchor: vec4<f32>,
    // The sky from the data (src/data_sky.rs `DataSkyUniforms`; tiles.w 0 = off).
    data_sky: DataSky,
    // Hull damage marks (src/hull_marks.rs `HullMarkUniforms`; forward.wgsl `hull_marks`).
    marks: HullMarks,
    // The volumetric clouds' shared maps (src/pass/clouds.rs; weather.wgsl `wx_volume_*`).
    cloud_volume: CloudVolume,
};

// The volumetric clouds' Beer shadow map and panorama (documentation/rendering/clouds.md,
// "Shadows and light shafts", "Reflection"): marched round the main camera.
struct CloudVolume {
    // The shadow map: xy its centre (local x, z), z 1 / its extent (1/m), w 1 = drawn. A
    // texel holds the light's ray that meets the sea there.
    shadow: vec4<f32>,
    // xyz: the unit direction towards the light the map was marched along (the sun, or the
    // moon when it lights the clouds); w: 1 = the panorama is drawn.
    light: vec4<f32>,
};

// The frame's point lights (src/sinking/light_grid.rs `LightUniforms`;
// documentation/rendering/lighting.md, "Point lights"): irradiance I / max(d², 1), windowed
// to nothing at each light's reach; two grids over the sea plane list the lights reaching
// each cell, one for surfaces and one with the wider reach of the sea's glints.
struct PointLights {
    // x: light count (at most MAX_SHIP_LIGHTS); y: 1 = the grids select (0: every light
    // everywhere, unwindowed); z: (surface reach / glint reach)².
    params: vec4<f32>,
    // Per grid (0 surfaces, 1 glints): xy its corner (x, z), zw cells per metre.
    grids: array<vec4<f32>, 2>,
    // Per light: (position, soot radius), (radiant intensity, 1 / reach² on surfaces).
    lights: array<vec4<f32>, 128>,
    // Per cell (rows along z): the lights reaching it as bits, xy surfaces, zw glints.
    cells: array<vec4<u32>, 256>,
};

// Hull damage marks: up to 8 marked hull parts and 64 marks.
struct HullMarks {
    // x: set count, y: mark count.
    params: vec4<f32>,
    // Per set: three rows of world -> model, (min, first mark), (max, mark count),
    // (mask layer, dirt layer, dirt tiles, dirt turn).
    sets: array<vec4<f32>, 48>,
    // Per mark: (centre, radius), (side, alpha, turn, kind).
    marks: array<vec4<f32>, 128>,
};

// The data's sky picture, sun and haze band (src/data_sky.rs, documentation/rendering/sky.md,
// "Sky from the data").
struct DataSky {
    // Tile a, tile b, blend, 1 = drawn.
    tiles: vec4<f32>,
    // Columns, rows, azimuth sign, the band's top (degrees).
    grid: vec4<f32>,
    // x: tan of the sun's core radius (0 = no sun), y: halo strength, z: radiance per
    // linear unit of the data's colours, w: tan of the halo's half-size.
    sun: vec4<f32>,
    // w: the atlas's layer count.
    sun_color: vec4<f32>,
    // w: the atlas layer of the sun texture.
    band_color: vec4<f32>,
    // rgb: the linear halo colour from the tables' `SunHaloColor`; w: the
    // atlas layer of the sea's reflection picture (0 = none).
    halo_color: vec4<f32>,
    // Distance from a tile's middle at 32 elevations from -10 to 90 degrees.
    rings: array<vec4<f32>, 8>,
    // The band's opacity at 8 elevations from 0 to grid.w degrees.
    band: array<vec4<f32>, 2>,
    // rgb: the clouds' colour (the tables' `CloudsColor`, linear display); w: how much of
    // the cloud layer the sea reflects (the data's `CloudsReflection`).
    clouds: vec4<f32>,
    // The cloud texture's axes over the unit horizontal direction (x, z): u = x x + y z,
    // v = z x + w z.
    cloud_axes: vec4<f32>,
    // Texture repeats from the cloud dome's middle at 32 elevations from -10 to 90 degrees
    // (all zero: no cloud dome).
    cloud_rings: array<vec4<f32>, 8>,
    // rgb: the sun's glitter on the sea against the set's clear midday (the tables'
    // `SunReflectColor`, src/data_sky.rs `SkyLook::sun_reflect`); w: 1 = the cloud layer's
    // fog is the data's (`cloud_fog`).
    sun_reflect: vec4<f32>,
    // The cloud layer's fog share (towards the band's colour) at 32 elevations from -10 to
    // 90 degrees (src/data_sky.rs `cloud_fog_share`).
    cloud_fog: array<vec4<f32>, 8>,
    // The moon's picture: x tan of the quad's half-angle (0 = none), y the phase tile (of
    // the 4 x 4 atlas), z the opacity, w the atlas layer.
    moon: vec4<f32>,
};

// Weather block of the frame (src/weather.rs `WeatherUniforms`, field by field).
struct Weather {
    // Extinction at sea level (1/m) and scale height (m): x, y fog/haze; z, w precipitation.
    fog: vec4<f32>,
    // x, y: spray extinction and height; z: 1 = weather on.
    fog2: vec4<f32>,
    // rgb: isotropic in-scattered radiance of the fog; w: sun share for forward scattering.
    fog_light: vec4<f32>,
    // Cover, base (m), optical depth, overcast blend.
    clouds: vec4<f32>,
    // xy: map offset (tiles), z: 1 / tile size, w: 1 = clouds drawn.
    cloud_map: vec4<f32>,
    // xy: macro offset, z: mean sun transmittance of the deck; w: the twilight glow's gain
    // in the sky and its reflections, minus 1 (src/weather.rs twilight_sky_gain).
    cloud_map2: vec4<f32>,
    // rgb: irradiance on the deck's top.
    cloud_light: vec4<f32>,
    // rgb: direct sun at the deck.
    cloud_sun: vec4<f32>,
    // xyz: towards the moon; w: cos of its disc radius (0 = no moon).
    moon_dir: vec4<f32>,
    // rgb: moonlight at the ground; w: radiance of the full disc.
    moon_light: vec4<f32>,
    // rgb: mean moonlit sky radiance; w: moon illuminance above the air.
    moon_sky: vec4<f32>,
    // Celestial -> world rotation columns; stars_x.w: star brightness (0 = off); stars_y.w:
    // how much the sky pass dims the overcast sky (src/weather.rs OVERCAST_SKY_SEEN);
    // stars_z.w: how dark the sky is for the eye (src/weather/night.rs dark_sky_visibility).
    stars_x: vec4<f32>,
    stars_y: vec4<f32>,
    stars_z: vec4<f32>,
    // rgb: moonless night sky and twilight glow radiance; w: luminance of the sky just above
    // the horizon (the sea glint's soft cap).
    night_sky: vec4<f32>,
    // Kind (0 none, 1 rain, 2 snow), intensity, wetness, clock (s).
    precip: vec4<f32>,
    // xyz: wind velocity (m/s); w: rain ripple strength.
    wind: vec4<f32>,
    // rgb: hue of the outdoor fill light (luminance 1, from the data's ambient colour);
    // w: 1 = set (else the sky's grey-blue by day, the night's blue).
    fill_tint: vec4<f32>,
    // The cloud transition wipe: x 1 = the data's mask is set; y, z: the unit direction
    // the change sweeps along (x, z); w: 1 / the span of the mask (1/m).
    wipe: vec4<f32>,
    // The data's clear-weather cloud layer (weather.wgsl `wx_thin_depth`): x its share
    // (0 = not drawn); y: the fog's share, by which the data sky's clouds fade into it; z: the fog banks' strength
    // (`wx_fog_bank`).
    thin: vec4<f32>,
    // The data's cloud layer on the cloud dome (weather.wgsl `wx_layer_*`): x the weather
    // type in force, y the share of the next, z the layer's mean opacity, w 1 = drawn.
    layer: vec4<f32>,
};
@group(0) @binding(0) var<uniform> frame: Frame;

// Height (m) of the local point `p` over the sea, and of the eye. The render origin moves
// with the view (in the free camera it is the eye), so a local y is no height.
fn sea_height(p: vec3<f32>) -> f32 {
    return p.y + frame.anchor.y;
}

fn eye_height() -> f32 {
    return sea_height(frame.camera_pos.xyz);
}

@group(0) @binding(1) var shadow_map: texture_depth_2d_array;
@group(0) @binding(2) var shadow_samp: sampler_comparison;
// Sky look-up tables (src/sky.rs): transmittance (256x64) and multiple scattering (32x32).
@group(0) @binding(3) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(4) var multi_scattering_lut: texture_2d<f32>;
@group(0) @binding(5) var lut_samp: sampler;
// The data's sky atlas (sRGB; src/data_sky.rs `atlas`): layers of the picture's size
// stacked from the top: the sky picture, the sea's reflection picture, the sun texture in
// the first tile of its layer. Linear clamp sampler.
@group(0) @binding(8) var sky_picture: texture_2d<f32>;
@group(0) @binding(10) var sky_samp: sampler;
// Hull damage marks' textures (src/hull_marks.rs): mask and dirt layers (sRGB), repeat
// sampler.
@group(0) @binding(11) var mark_masks: texture_2d_array<f32>;
@group(0) @binding(12) var mark_dirt: texture_2d_array<f32>;
@group(0) @binding(13) var mark_samp: sampler;

// Same cross-section for the paint and the water alongside. t runs from
// the stem (0) to the stern (1), across is positive to starboard.
fn boat_section(i: u32, t: f32, across: f32) -> vec3<f32> {
    let s = clamp(t, 0.0, 1.0) * f32(WATERLINE_STATIONS - 1u);
    let k = min(u32(s), WATERLINE_STATIONS - 2u);
    let line = mix(frame.waterlines[i][k], frame.waterlines[i][k + 1u], s - f32(k));
    let side = clamp(across / max(line.z, 0.1), -1.0, 1.0);
    return vec3<f32>(mix(line.x, line.y, 0.5 + 0.5 * side), line.zw);
}

// The data's sky (src/data_sky.rs; documentation/rendering/sky.md, "Sky from the data").
fn ds_ring_at(i: u32) -> f32 {
    return frame.data_sky.rings[i / 4u][i % 4u];
}

// Distance from a tile's middle (tile units) at an elevation (degrees): the dome's mapping.
fn ds_ring(el: f32) -> f32 {
    let x = clamp((el + 10.0) / 100.0 * 31.0, 0.0, 31.0);
    let i = u32(floor(x));
    let j = min(i + 1u, 31u);
    return mix(ds_ring_at(i), ds_ring_at(j), x - f32(i));
}

// The haze band's opacity at an elevation (degrees).
fn ds_band(el: f32) -> f32 {
    let top = frame.data_sky.grid.w;
    if top <= 0.0 || el > top {
        return 0.0;
    }
    let x = clamp(el / top * 7.0, 0.0, 7.0);
    let i = u32(floor(x));
    let j = min(i + 1u, 7u);
    let a = frame.data_sky.band[i / 4u][i % 4u];
    let b = frame.data_sky.band[j / 4u][j % 4u];
    return mix(a, b, x - f32(i));
}

// Tile `tile` of atlas layer `layer` at `uv` (0 … 1 across the tile, clamped inside it).
fn ds_tile(layer: f32, tile: f32, uv: vec2<f32>) -> vec4<f32> {
    let grid = frame.data_sky.grid.xy;
    let cell = vec2<f32>(tile % grid.x, floor(tile / grid.x));
    let at = (cell + clamp(uv, vec2<f32>(0.004), vec2<f32>(0.996))) / grid;
    let layers = max(frame.data_sky.sun_color.w, 1.0);
    return textureSampleLevel(sky_picture, sky_samp, vec2<f32>(at.x, (at.y + layer) / layers), 0.0);
}

// The sky picture in a direction (linear colour × the brightness scale; alpha its opacity):
// the two tiles of the sun height blended, turned so the tiles' +u side faces the sun.
fn ds_sky(view: vec3<f32>) -> vec4<f32> {
    return ds_dome(0.0, view);
}

// The sea's reflection picture (the dome's `reflex_*` map, its atlas layer in
// halo_color.w) in an upward direction, as `ds_sky`.
fn ds_reflection(dir: vec3<f32>) -> vec4<f32> {
    return ds_dome(frame.data_sky.halo_color.w, dir);
}

// Atlas layer `layer` mapped over the dome as the sky picture is.
fn ds_dome(layer: f32, view: vec3<f32>) -> vec4<f32> {
    let pic = ds_dome_stored(layer, view);
    // The picture's colours are display colours: drawn through the tonemap's curve undone,
    // scaled so the haze band's luminance keeps its radiance, they show as stored at the
    // exposure that shows the band so (src/data_sky.rs `display_exposure`).
    // The sea's reflection is undone up to DS_REFLECTION_TOP only: its painted glitter,
    // undone in full, outshone everything.
    var shown = pic.rgb;
    if layer > 0.5 {
        shown = min(shown, vec3<f32>(DS_REFLECTION_TOP));
    }
    return vec4<f32>(ds_display(shown), pic.a);
}

// Atlas layer `layer` over the dome as stored (linear display colour, alpha its opacity).
fn ds_dome_stored(layer: f32, view: vec3<f32>) -> vec4<f32> {
    let ds = frame.data_sky;
    let el = degrees(asin(clamp(view.y, -1.0, 1.0)));
    let r = ds_ring(el);
    var sun_h = frame.sun_dir.xz;
    if dot(sun_h, sun_h) < 1e-8 {
        sun_h = vec2<f32>(1.0, 0.0);
    }
    sun_h = normalize(sun_h);
    let v_h = view.xz;
    let c = dot(v_h, sun_h);
    let s = sun_h.x * v_h.y - sun_h.y * v_h.x;
    let phi = atan2(s, c) * ds.grid.z;
    let uv = vec2<f32>(0.5) + r * vec2<f32>(cos(phi), sin(phi));
    return mix(ds_tile(layer, ds.tiles.x, uv), ds_tile(layer, ds.tiles.y, uv), ds.tiles.z);
}

// The radiance that shows the data's display colour `c` (linear, as stored) as it is: the
// tonemap's curve undone, scaled so the haze band's luminance keeps its radiance (the
// exposure shows the band as stored: src/data_sky.rs `display_exposure`).
fn ds_display(c: vec3<f32>) -> vec3<f32> {
    let ds = frame.data_sky;
    let band = luminance(ds.band_color.rgb) / max(ds.sun.z, 1e-30);
    let norm = band / max(ds_tone_inverse(vec3<f32>(band)).x, 1e-12);
    return ds_tone_inverse(c) * norm * ds.sun.z;
}

// Texture repeats from the cloud dome's middle at an elevation (degrees): the dome's
// mapping (src/data_sky.rs `cloud_rings`).
fn ds_cloud_ring(el: f32) -> f32 {
    let x = clamp((el + 10.0) / 100.0 * 31.0, 0.0, 31.0);
    let i = u32(floor(x));
    let j = min(i + 1u, 31u);
    let r = frame.data_sky.cloud_rings;
    return mix(r[i / 4u][i % 4u], r[j / 4u][j % 4u], x - f32(i));
}

// The cloud layer's fog share at an elevation (degrees): the data's clouds fog ends over the
// cloud dome (src/data_sky.rs `cloud_fog_share`).
fn ds_cloud_fog(el: f32) -> f32 {
    let x = clamp((el + 10.0) / 100.0 * 31.0, 0.0, 31.0);
    let i = u32(floor(x));
    let j = min(i + 1u, 31u);
    let f = frame.data_sky.cloud_fog;
    return mix(f[i / 4u][i % 4u], f[j / 4u][j % 4u], x - f32(i));
}

// Brightest display value (linear) of the sea's reflection picture that is undone through the
// tonemap's curve (`ds_dome`). *Our fit*.
const DS_REFLECTION_TOP: f32 = 0.6;

// The grey input of the tonemap's filmic curve (tonemap.wgsl `rrt_odt_fit`) that shows as
// the linear display value `y`, per channel (src/exposure.rs `tone_curve_inverse`).
fn ds_tone_inverse(y: vec3<f32>) -> vec3<f32> {
    let yy = clamp(y, vec3<f32>(0.0), vec3<f32>(0.98));
    let qa = yy * 0.983729 - 1.0;
    let qb = yy * 0.432951 - 0.0245786;
    let qc = yy * 0.238081;
    let disc = max(qb * qb - 4.0 * qa * qc, vec3<f32>(0.0));
    return max((-qb - sqrt(disc)) / (2.0 * qa), vec3<f32>(0.0));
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
    // A wide filter and its matching bias erase the small shadows below
    // caps and between hands and binoculars. Tighten both near the eye.
    let footprint = mix(0.55, 1.0, smoothstep(2.0, 8.0, depth));
    let offset = n * frame.cascade_texel[c] * (0.75 + 1.5 * slope) * footprint;
    let p = frame.shadow_matrices[c] * vec4<f32>(world_pos + offset, 1.0);
    let uv = p.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let reference = clamp(p.z, 0.0, 1.0);
    let texel = frame.shadow_params.y * footprint;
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

// ---- Water ------------------------------------------------------------------------------
// The water volume under the sea surface (documentation/rendering/under-water/water-volume.md, "Under water"):
// what an eye under water sees fades in a straight line with its distance into the far
// water (`water_fade`, `water_far`): the light scattered into a view ray (b) from the
// downwelling light. Light may fall off with depth (Beer–Lambert with the diffuse
// attenuation K_d; none in the game: the depth's
// look is the tonemap pass's tint). Per channel R, G, B; the values come from
// `frame.water_optics` (src/ocean/look.rs `UnderwaterLook`: clear ocean by default, the
// data's under-water fog colour and fade in the game).
fn water_scattering() -> vec3<f32> {
    return frame.water_optics[1].xyz;
}
fn water_kd() -> vec3<f32> {
    return frame.water_optics[2].xyz;
}
// Refractive index of sea water.
const WATER_IOR: f32 = 1.34;
// Least downwelling irradiance the water's glow counts (the renderer's units, noon sun
// about 3): keeps a moonless night's water a dim blue as in the original.
const WATER_NIGHT_LIGHT: f32 = 0.009;

fn water_extinction() -> vec3<f32> {
    return frame.water_optics[0].xyz;
}

// True when the view ray `dir` (unit, from the camera) starts under water: its point on
// the near plane lies below the surface above the camera. Splits the screen along the
// waterline when the camera crosses the waves.
fn eye_underwater(dir: vec3<f32>) -> bool {
    if frame.water.y < 0.5 {
        return false;
    }
    let along = max(dot(dir, frame.camera_forward.xyz), 0.05);
    let rise = dir.y - dot(frame.water_lens.xy, dir.xz);
    return rise * frame.water.w < (frame.water.x - frame.camera_pos.y) * along;
}

// Depth of local point `y` below the mean sea surface (0 above it).
fn water_depth(y: f32) -> f32 {
    return max(frame.water.z - y, 0.0);
}

// Depth (m) over which the daylight's hue goes on shifting towards the water's (its
// falloff's spread between the channels): below it only the brightness falls. A fitted
// choice: with no end, the blue left of the light was tens of times the red by 60 m and a
// dived hull showed a saturated blue against the water's own grey-blue glow.
const WATER_HUE_DEPTH: f32 = 24.0;

// Light left of the daylight at `depth` metres (per channel): its brightness by the
// falloff's luminance, its hue by the spread between the channels over at most
// WATER_HUE_DEPTH.
fn water_light(depth: f32) -> vec3<f32> {
    let kd = water_kd();
    let mean = luminance(kd);
    return exp(-mean * depth - (kd - vec3<f32>(mean)) * min(depth, WATER_HUE_DEPTH));
}

// How far above the eye (m) the brighter water still shows brighter: light from higher up
// has come down to the eye's level through the water like all daylight and arrives as the
// light of that height (the in-scattered glow of a rising ray, a hull overhead, the sun
// shafts; the surface itself: ocean.wgsl `underside`). A fitted choice: the data's view
// extinction is a ninth of the daylight's falloff, so with no such end every ray more than
// 6° above level showed the surface's light undimmed, e^((K̄−c)·depth) times the level
// glow: from some 50 m down a white upper half over a black lower half. Views from less
// than this depth are as they were.
const WATER_RISE_DEPTH: f32 = 12.0;

// The pre-exposure of everything an eye under water sees (src/renderer/prepare/uniforms.rs,
// `water_eye_gain`: exp(K̄ · the eye's depth), times what lifts a dim water's glow to a
// fixed level; 1 above the water): the daylight left at the eye's depth is scaled back to
// the surface's, so the stored radiance stays in the 16-bit float targets' normal range at
// any depth. Without it the glow 45 m down, about 2^-15, lay in their subnormals, which
// the filtered passes do not keep: where a channel fell under 2^-14 the picture changed
// hue, an oval round the view's centre looking down; from some 60 m down the frame was 0.
// The tonemap pass or the meter takes it out again
// (documentation/rendering/under-water/exposure-and-tint.md, "Pre-exposure").
fn water_eye_gain() -> f32 {
    return frame.water_optics[0].w;
}

// The most a pre-exposed pixel stores (a 16-bit float holds 65504): a blast's flash deep
// down, pre-exposed like the dim water round it, would overflow to infinity.
const WATER_STORE_MAX: f32 = 30000.0;

// `color` as an eye under water has it stored. The lower bound first: it turns a pixel
// that is not a number (a degenerate normal on a model) into black, as the tonemap pass
// would; the upper bound alone made it the brightest pixel of the frame, a white glare.
fn water_stored(color: vec3<f32>) -> vec3<f32> {
    return min(max(color * water_eye_gain(), vec3<f32>(0.0)), vec3<f32>(WATER_STORE_MAX));
}

// Direction sunlight travels in the water (refracted at a flat surface).
fn water_sun_dir() -> vec3<f32> {
    let incident = -frame.sun_dir.xyz;
    let t = refract(incident, vec3<f32>(0.0, 1.0, 0.0), 1.0 / WATER_IOR);
    if dot(t, t) < 1e-6 {
        return vec3<f32>(0.0, -1.0, 0.0);
    }
    return normalize(t);
}

// Unpolarised Fresnel transmission for a ray crossing the interface, in either
// direction. The two cosines are measured against the same local wave normal.
fn water_transmission(air: f32, water: f32) -> f32 {
    let s = (air - WATER_IOR * water) / max(air + WATER_IOR * water, 1e-6);
    let p = (WATER_IOR * air - water) / max(WATER_IOR * air + water, 1e-6);
    return 1.0 - 0.5 * (s * s + p * p);
}

fn water_sun_transmission() -> f32 {
    return water_transmission(max(frame.sun_dir.y, 0.0), -water_sun_dir().y);
}

// Solar flux through a horizontal patch, including the cloud deck's mean
// transmission. Both the water column and diffuse light on models see it.
fn water_solar_flux() -> vec3<f32> {
    return frame.sun_color.rgb * max(frame.sun_dir.y, 0.0)
        * water_sun_transmission() * frame.weather.cloud_map2.z;
}

// Light scattered into the view ray `dir` over `dist` metres, starting at `depth` metres
// below the surface (single scattering of the downwelling light; analytic along the ray).
fn water_inscatter(dir: vec3<f32>, dist: f32, depth: f32) -> vec3<f32> {
    let c = water_extinction();
    let e_sun = water_solar_flux();
    // The sky's light, with the night sky's glow and the moonlit sky, and the moon (the
    // only light at night; without them the water was black after dusk).
    let w = frame.weather;
    let e_sky = 3.14159265 * (frame.sky_color.rgb + w.night_sky.rgb + w.moon_sky.rgb) * 0.93
        + w.moon_light.rgb * max(w.moon_dir.y, 0.0) * step(0.0, w.moon_dir.w - 1e-6) * 0.97;
    // Strongly forward scattering: brighter looking up towards the refracted sun.
    let towards = max(dot(dir, -water_sun_dir()), 0.0);
    // (A broad glow round it too: the original's bright patch high up towards the sun.)
    let t2 = towards * towards;
    let phase_sun = 0.6 + 6.0 * pow(towards, 12.0) + 1.2 * t2 + 3.0 * t2 * t2;
    // The light's colour is left to the water's albedo (the data's fog colour carries the
    // hue): the downwelling light counts by its luminance.
    let e = e_sun * phase_sun + e_sky;
    // At least the dark-adapted night's light (the original's water stays a dim blue at
    // midnight; documentation/rendering/under-water/water-volume.md, "Night").
    let e_lum = max(luminance(e), WATER_NIGHT_LIGHT);
    let source = water_scattering() / (4.0 * 3.14159265) * e_lum;
    // Depth along the ray: depth − s·dir.y; integrand exp(−K̄·depth(s) − c·s). The
    // water's own glow fades with depth by the falloff's luminance K̄, so its hue stays the
    // albedo's (the data's fog colour); lit surfaces take the falloff's tint (water_light).
    let kd = luminance(water_kd());
    // A rising ray ends at the mean surface, and the light along it grows only over the
    // first WATER_RISE_DEPTH of its rise (`near`); from there on (`beyond`) it is the
    // light of that height.
    let rising = dir.y > 0.0;
    let up = max(dir.y, 1e-7);
    let path = select(dist, min(dist, depth / up), rising);
    let near = select(path, min(path, WATER_RISE_DEPTH / up), rising);
    let k = c - vec3<f32>(kd * dir.y);
    let grown = near * water_mean(k * near);
    let beyond = exp(kd * near * max(dir.y, 0.0)) * (exp(-c * near) - exp(-c * path)) / c;
    return source * exp(-kd * depth) * (grown + beyond);
}

// (1 − e^(−x)) / x per channel, for either sign of x (1 at 0): the mean of e^(−k·s) over a
// stretch of optical length x; negative where the light grows along the ray faster than
// the water takes it away.
fn water_mean(x: vec3<f32>) -> vec3<f32> {
    let small = abs(x) < vec3<f32>(0.001);
    return select((vec3<f32>(1.0) - exp(-x)) / select(x, vec3<f32>(1.0), small),
                  vec3<f32>(1.0) - 0.5 * x, small);
}

// Share of the light of a point `dist` metres along `dir` that reaches an eye `depth`
// metres down, where the point lies more than WATER_RISE_DEPTH above it: a hull at the
// surface seen from far below is lit like one WATER_RISE_DEPTH over the eye.
fn water_from_above(dir: vec3<f32>, dist: f32, depth: f32) -> f32 {
    let rise = min(dist * dir.y, depth);
    return exp(-luminance(water_kd()) * max(rise - WATER_RISE_DEPTH, 0.0));
}

// Share of a surface's own colour faded into the far water at `dist` metres from the
// camera: a straight line from the fade's start to its end (the data's `Underwater.Fog`,
// `frame.water_optics[1].w`, `[2].w`; stock: from 40 m behind the eye to 180 m), complete
// beyond (`documentation/rendering/under-water/water-volume.md`; src/ocean/look.rs
// `UnderwaterLook::fade_at`).
fn water_fade(dist: f32) -> f32 {
    let start = frame.water_optics[1].w;
    let end = max(frame.water_optics[2].w, start + 1.0);
    return clamp((dist - start) / (end - start), 0.0, 1.0);
}

// The far water along `dir` from the eye, what everything fades into and the empty
// background: the glow to infinity looking at most level, or a rising ray's glow up to the
// surface where that is brighter (a water whose light falls with depth: brighter above;
// with the data's, whose light does not, the level glow, the same in every direction but
// for the sun's phase). Not pre-exposed.
fn water_far(dir: vec3<f32>) -> vec3<f32> {
    let depth = max(frame.water.x - frame.camera_pos.y, 0.0);
    // The level reference needs only the horizontal part of the sun
    // phase on a rising ray. Keep the projection's length. Normalizing
    // it selected a different bright horizon bearing either side of the
    // zenith and produced a rotating wedge when the sun was low.
    let far_dir = vec3<f32>(dir.x, min(dir.y, 0.0), dir.z);
    let level = water_inscatter(far_dir, 1e4, depth);
    if dir.y <= 0.0 {
        return level;
    }
    return max(level, water_inscatter(dir, 1e4, depth));
}

// `color` seen through `dist` metres of water along `dir` from the camera (an eye under
// water: pre-exposed, `water_eye_gain`): faded into the far water by `water_fade`.
fn water_fog(color: vec3<f32>, dir: vec3<f32>, dist: f32) -> vec3<f32> {
    return water_stored(mix(color, water_far(dir), water_fade(dist)));
}

// `color` of a lit surface seen through `dist` metres of water along `dir`: `water_fog`,
// the light of a surface far over the eye counted as that of one WATER_RISE_DEPTH over it
// (`water_from_above`; none from the data, whose light does not fall with depth).
fn water_veil(color: vec3<f32>, dir: vec3<f32>, dist: f32) -> vec3<f32> {
    let depth = max(frame.water.x - frame.camera_pos.y, 0.0);
    return water_fog(color * water_from_above(dir, dist, depth), dir, dist);
}

// Share of the water's sideways glow mixed into the light from below and the total
// internal reflection of the surface (the single-scattering glow looking steeply down is
// a tenth of the sideways one: a hull's underside and the surface outside Snell's window
// seen from below were black; a fitted choice, documentation/rendering/under-water/surfaces-and-caustics.md,
// "Surfaces under water"). A mix, not a floor, so the waves' streaks keep their contrast.
const WATER_GLOW_FLOOR: f32 = 0.6;

// The horizontal unit direction of `dir` (east when `dir` is vertical).
fn water_side(dir: vec3<f32>) -> vec3<f32> {
    let h = length(dir.xz);
    if h > 1e-3 {
        return vec3<f32>(dir.x / h, 0.0, dir.z / h);
    }
    return vec3<f32>(1.0, 0.0, 0.0);
}

// The water's glow along `dir` from a point just under the surface (to infinity), mixed
// with up to WATER_GLOW_FLOOR of the glow along the horizontal of `dir` (in full from 49°
// below the horizontal, none above 20°).
fn water_glow(dir: vec3<f32>) -> vec3<f32> {
    let flat_dir = normalize(water_side(dir) + vec3<f32>(0.0, -0.02, 0.0));
    // Only steep rays (the surface's reflection seen from below, a face looking down): the
    // reflection seen along the water keeps its fitted brightness.
    let steep = smoothstep(0.35, 0.75, -dir.y);
    return mix(water_inscatter(dir, 1e4, 0.0), water_inscatter(flat_dir, 1e4, 0.0), WATER_GLOW_FLOOR * steep);
}

// ---- Point lights ------------------------------------------------------------------------
// The lights reaching world point `p` (render frame) in grid `g` (0 surfaces, 1 the sea's
// glints) as bits over two words: walk them with `pl_next`.
fn pl_mask(p: vec3<f32>, g: u32) -> vec2<u32> {
    let pl = frame.point_lights.params;
    let count = min(u32(pl.x), MAX_SHIP_LIGHTS);
    if count == 0u {
        return vec2<u32>(0u);
    }
    if pl.y < 0.5 {
        // Every light (rooms): the first `count` bits.
        let lo = select((1u << min(count, 31u)) - 1u, 0xffffffffu, count >= 32u);
        let hi = select((1u << min(max(count, 32u) - 32u, 31u)) - 1u, 0xffffffffu, count >= 64u);
        return vec2<u32>(lo, hi);
    }
    let grid = frame.point_lights.grids[g];
    let c = (p.xz - grid.xy) * grid.zw;
    let size = f32(LIGHT_GRID);
    if any(c < vec2<f32>(0.0)) || any(c >= vec2<f32>(size)) {
        return vec2<u32>(0u);
    }
    let cell = frame.point_lights.cells[u32(c.y) * LIGHT_GRID + u32(c.x)];
    return select(cell.xy, cell.zw, g == 1u);
}

// The next light of `mask` (its index; its bit cleared), or MAX_SHIP_LIGHTS when none is left.
fn pl_next(mask: ptr<function, vec2<u32>>) -> u32 {
    let m = *mask;
    if m.x != 0u {
        (*mask).x = m.x & (m.x - 1u);
        return firstTrailingBit(m.x);
    }
    if m.y != 0u {
        (*mask).y = m.y & (m.y - 1u);
        return 32u + firstTrailingBit(m.y);
    }
    return MAX_SHIP_LIGHTS;
}

// Light `i`'s window at squared distance `d2` (`glint`: the sea's wider reach): 1 near it,
// falling smoothly to 0 at its reach, where its irradiance has become too faint to show.
fn pl_window(i: u32, d2: f32, glint: bool) -> f32 {
    var inv = frame.point_lights.lights[2u * i + 1u].w;
    if glint {
        inv *= frame.point_lights.params.z;
    }
    let f = clamp(1.0 - (d2 * inv) * (d2 * inv), 0.0, 1.0);
    return f * f;
}

// The ambient light for a direction's height: the ground colour up to the sky colour.
fn hemisphere(dir_y: f32) -> vec3<f32> {
    return mix(frame.ground_color.rgb, frame.sky_color.rgb, clamp(dir_y * 0.5 + 0.5, 0.0, 1.0));
}
