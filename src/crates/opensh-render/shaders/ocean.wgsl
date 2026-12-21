// Ocean pass (documentation/rendering/ocean/README.md, "Ocean"): the sea surface from the wave grids of
// the caller's spectral wave model (documentation/ocean.md), drawn inside the forward pass
// after opaque and masked geometry, before the sky.
//
// Geometry: a camera-centred polar grid (relative to the camera, metres) displaced by the
// summed cascades, each sampled at the mip level of the local vertex spacing (so the mesh
// never aliases the waves; far away the surface becomes the flat mean), and dropped by
// d^2 / 2R on the map sphere so it ends at the true horizon.
//
// Shading, per pixel: normal and Jacobian from the filtered derivative grids (Tessendorf,
// "Simulating Ocean Water", 2001); Schlick Fresnel for water (IOR 1.33); the reflected sky
// from the atmosphere model; a GGX sun glint whose roughness is the slope variance the
// pixel does not resolve (Bruneton, Neyret, Holzschuch, Eurographics 2010) plus the
// sub-grid ripples (Cox and Munk 1954); light from the water body and through thin wave
// crests; whitecap foam where the Jacobian folds; sun shadows; aerial perspective along
// the view ray with the sky's own model.
//
// Weather (weather.wgsl): the cloud deck in the reflected sky and its shadow on the sun
// light, the night sky and moon glint, rain rings and a rougher surface in rain, and the
// fog towards the camera.
//
// Group 0 (`frame`, `sun_shadow`) comes from frame.wgsl and the atmosphere model from
// atmosphere.wgsl, both prepended by the renderer.

struct Ocean {
    // Per cascade: x = 1 / patch size, yz = texture offset of the camera, w = cell size.
    cascades: array<vec4<f32>, 4>,
    // Unresolved slope variance per cascade and mip level (4 vec4 = 16 levels each).
    slope_variance: array<vec4<f32>, 16>,
    // x: cascade count, y: resolution, z: mip levels, w: sea level (local y).
    params: vec4<f32>,
    // x: curvature 1 / 2R, y: grid segments, z: foam strength, w: height std dev (m).
    surface: vec4<f32>,
    // x: sub-grid slope variance, y: foam Jacobian threshold, z: whitecap coverage,
    // w: width of the foam ramp around the threshold (narrower on a calm sea).
    micro: vec4<f32>,
    // The water look (ocean::WaterLook, documentation/rendering/ocean/water-look.md "Water look"):
    // [0] lit body reflectance (linear, scaled to the frame's light), w = weight of the
    // smallest cascade's slopes in the shading normal; [1] dark body reflectance, w = crest
    // light strength; [2] reflectance straight down, at grazing angles, Fresnel exponent;
    // w = weight of the middle cascade's slopes; [3] camera offset in the turned copy of
    // the smallest cascade (xy), its cos and sin.
    look: array<vec4<f32>, 4>,
    // xy: unit axis the waves run along (sign unknown), z: strength of the foam streaks
    // along the wind (ocean::foam_streaks), w unused.
    wind: vec4<f32>,
    // The field's height scale by position (opensh_core::sea_scale, the weather's fronts):
    // xy = the camera's position in the lattice (cells), z = 1 / cell size, w = corners
    // per side; the corners' values, row-major, four per vec4 (12 x 12).
    scale: vec4<f32>,
    scale_grid: array<vec4<f32>, 36>,
    // The wave-length levels (opensh_core::sea_scale::length_levels), three vec4 per level
    // from the lowest (LEVEL_MIN): the camera's texture offsets in each cascade sampled at
    // p / length (two per vec4), then the turned copy's offset, 1 / length, unused.
    levels: array<vec4<f32>, 51>,
    // The data's whitecap foam (EnvSim.SeaFoam, ocean::WhitecapFoam): [0] x = slope gate on,
    // y = slope angle (rad) foam starts to build, z = angle it builds fully, w = 1 / metres
    // of a foam tile (0: no foam texture); [1] x = foam frames a second, yz = the foam
    // history's corner relative to the camera (m), w = 1 / its side (1/m; 0: no history, or
    // the data's foam does not linger); the lingering foam (src/pass/ocean/linger.rs): [2]
    // xy the same map's corner, z 1 / its side (0: off), w the share of a whitecap's level
    // that lingers (linger::WHITECAP_CAPTURE); [3] xy its drift with the water (m, added
    // to the corner).
    whitecap: array<vec4<f32>, 4>,
};
@group(1) @binding(0) var<uniform> ocean: Ocean;

// The wave-length levels (opensh_core::sea_scale: LEVEL_STEP_LOG2, LEVEL_RANGE,
// LEVEL_BLEND; the same function as `length_levels`).
const LEVEL_STEP_LOG2: f32 = 0.25;
const LEVEL_MIN: f32 = -8.0;
const LEVEL_MAX: f32 = 8.0;
const LEVEL_BLEND: vec2<f32> = vec2<f32>(0.25, 0.75);

// The sea drawn at a point as up to two levels of the field, each x = level index, y =
// length, z = amplitude (`second.z` 0: one level alone). The surface is
// sum(amplitude * D(p / length)), its slopes sum(amplitude / length * grad D(p / length)).
struct SeaLevels {
    first: vec3<f32>,
    second: vec3<f32>,
};

// The levels for the sea scale `s` (opensh_core::sea_scale::length_levels): the two
// levels round `s`, cross-faded, the amplitudes keeping the RMS height `s`; at `s` = 1
// the field alone at its own lengths.
fn sea_levels(s: f32) -> SeaLevels {
    if !(s > 0.0) {
        return SeaLevels(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, exp2(LEVEL_STEP_LOG2), 0.0));
    }
    let x = clamp(log2(s) / LEVEL_STEP_LOG2, LEVEL_MIN, LEVEL_MAX);
    let k0 = min(floor(x), LEVEL_MAX - 1.0);
    let w1 = smoothstep(LEVEL_BLEND.x, LEVEL_BLEND.y, x - k0);
    let l0 = exp2(k0 * LEVEL_STEP_LOG2);
    let l1 = exp2((k0 + 1.0) * LEVEL_STEP_LOG2);
    if w1 <= 0.0 {
        return SeaLevels(vec3<f32>(k0, l0, s), vec3<f32>(k0 + 1.0, l1, 0.0));
    }
    if w1 >= 1.0 {
        return SeaLevels(vec3<f32>(k0 + 1.0, l1, s), vec3<f32>(k0, l0, 0.0));
    }
    let w0 = 1.0 - w1;
    let n = sqrt((w0 * l0) * (w0 * l0) + (w1 * l1) * (w1 * l1));
    let e0 = vec3<f32>(k0, l0, s * w0 * l0 / n);
    let e1 = vec3<f32>(k0 + 1.0, l1, s * w1 * l1 / n);
    if w0 >= w1 {
        return SeaLevels(e0, e1);
    }
    return SeaLevels(e1, e0);
}

// Row `r` of level `k`'s uniform rows.
fn level_row(k: f32, r: u32) -> vec4<f32> {
    return ocean.levels[u32(i32(k) - i32(LEVEL_MIN)) * 3u + r];
}

// Texture coordinates of cascade `c` at reference point `p` (relative to the camera) in
// level `k` (1 / length `inv`): the field at world p / length, anchored to the world.
fn level_uv(c: u32, k: f32, inv: f32, p: vec2<f32>) -> vec2<f32> {
    let row = level_row(k, c / 2u);
    let offset = select(row.xy, row.zw, c % 2u == 1u);
    return p * (ocean.cascades[c].x * inv) + offset;
}

// One corner's scale (clamped to the block).
fn sea_scale_corner(i: i32, j: i32) -> f32 {
    let side = i32(ocean.scale.w);
    let k = clamp(j, 0, side - 1) * side + clamp(i, 0, side - 1);
    return ocean.scale_grid[k / 4][k % 4];
}

// The field's height scale at `rel` (x, z relative to the camera): bilinear between the
// world-anchored lattice corners, as the simulation's hulls ride it.
fn sea_scale_at(rel: vec2<f32>) -> f32 {
    let top = ocean.scale.w - 1.0;
    let q = clamp(ocean.scale.xy + rel * ocean.scale.z, vec2<f32>(0.0), vec2<f32>(top));
    let ij = vec2<i32>(min(floor(q), vec2<f32>(top - 1.0)));
    let t = q - vec2<f32>(ij);
    let a = mix(sea_scale_corner(ij.x, ij.y), sea_scale_corner(ij.x + 1, ij.y), t.x);
    let b = mix(sea_scale_corner(ij.x, ij.y + 1), sea_scale_corner(ij.x + 1, ij.y + 1), t.x);
    return mix(a, b, t.y);
}
// (Dx, h, Dz, dDx/dz), one layer per cascade, full mip chains.
@group(1) @binding(1) var displacement_tex: texture_2d_array<f32>;
// (dh/dx, dh/dz, dDx/dx, dDz/dz).
@group(1) @binding(2) var derivatives_tex: texture_2d_array<f32>;
@group(1) @binding(3) var ocean_samp: sampler;

// Caps of the wake arrays (src/effects/wake.rs `MAX_WAKES`, src/sinking.rs `MAX_PATCHES`;
// a test keeps them equal): loops take at most these, whatever the count.
const MAX_WAKES: u32 = 32u;
const MAX_PATCHES: u32 = 24u;

// Wakes (src/effects/wake.rs, documentation/rendering/effects/README.md "Effects"): 4 vec4 per wake and a
// polyline of trail points per wake, all relative to the camera.
struct Wakes {
    // x: wake count (0 = none: every wake term is skipped), y: 1 = Kelvin waves, z: patch
    // count (sinking ships: waterline foam, boils, oil slicks; src/sinking.rs), w: effects
    // time (s, wrapped every hour) for the foam animation.
    params: vec4<f32>,
    // Per wake: [0] bow (x, z), forward (x, z); [1] speed, length, beam, kind (0 hull,
    // 1 submerged, 2 bubbles, 3 a torpedo's surface strip); [2] Kelvin amplitude, Kelvin
    // range, bow foam, point count; [3] first point, bounding circle centre (x, z) and radius.
    wakes: array<vec4<f32>, 128>,
    // Trail: (x, z), half width, intensity (a smooth curve resampled by arc length and
    // turning, src/effects/wake.rs `curve_trail`).
    points: array<vec4<f32>, 1024>,
    // Per trail point its world-fixed coordinate along the trail (m), four per vec4.
    along: array<vec4<f32>, 256>,
    // Per trail point the foam's texture drift (s at the full scroll: the age times the
    // share of the scroll the strip's Speed[] table gives at the speed it was laid at,
    // wake::drift_at), four per vec4.
    drift: array<vec4<f32>, 256>,
    // Per trail point the calm band's damping (0 … 1, wake::CalmBand::at: the smooth band a
    // surface hull leaves behind its foam), four per vec4.
    calm: array<vec4<f32>, 256>,
    // Per patch: [0] centre (x, z), unit long axis (x, z); [1] half length, half width,
    // kind (0 waterline, 1 boil, 2 oil), strength.
    patches: array<vec4<f32>, 48>,
    // Per wake (two per vec4): the bow's coordinate along the track (m, the way the hull has
    // run: wake::run_coordinate) and signed bow sweep as a fraction of headway.
    flow: array<vec4<f32>, 16>,
    // Per wake (four per vec4): a surface hull's strip of foam, its half width (m) from the
    // centre line at full width (wake::strip_half_width: from the data's wake strip).
    skirt: array<vec4<f32>, 8>,
    // Per wake: x the radius round the bow within which its Kelvin waves and hull foam
    // reach (0: none), y its first trail chunk, z its number of chunks, w the foam layers
    // it draws (bit n for layer n + 1: the data's DisplayLayerN).
    reach: array<vec4<f32>, 32>,
    // Per trail chunk (wake::CHUNK_SEGMENTS segments): the bounding circle of its points
    // (centre x, z, radius) and their largest half width (negated where none of them has
    // foam: the calm band's alone).
    chunks: array<vec4<f32>, 160>,
    // Per wake: x the signed curvature of the path behind the bow (1/m, + towards `side`:
    // wake::kelvin_bend), y the tangent of the Kelvin pattern's bright arms (wake::kelvin_arm).
    kelvin: array<vec4<f32>, 32>,
    // The foam layers from the data's wake strip (wake::WakeFoamLayers): [0] tile sizes
    // relative to the first layer's WAKE_FOAM_TILE, [1] frame rates (frames a second),
    // [2] drifts of layers 1 and 2, [3] of layers 3 and 4 (tiles a second), [4] the foam's
    // hue (rgb over its luminance: the data's ShipWakeAboveWaterColor, ocean::WaterLook)
    // and w its brightness over the lit water body's in the data (ocean::WaterLook
    // wake_over_body), [5] its colour seen from under the water (linear rgb: the data's
    // ShipWakeUnderWaterColor, ocean::WaterLook::wake_under_linear).
    foam: array<vec4<f32>, 6>,
};
@group(1) @binding(4) var<uniform> wakes: Wakes;
// Foam pattern for wakes: the frames of the data's foam animation (or one procedural
// frame), one per layer; tiles in the world.
@group(1) @binding(5) var foam_tex: texture_2d_array<f32>;
// Hulls in the water (src/hullwater.rs, documentation/rendering/hulls-in-water.md "Hulls in the water",
// "More than one map"): height (m), foam, aerated water, contact round the hulls near the
// camera, one map a layer.
@group(1) @binding(6) var hull_map_tex: texture_2d_array<f32>;
// Most hull maps (hullwater::MAX_MAPS).
const MAX_HULL_MAPS: u32 = 8u;
// Where the hull maps lie (hullwater::HullMapPlacement): count.x the maps in use (0: none);
// per map xy the corner of its texel (0, 0) relative to the camera (x, z), z its texel
// size (m).
struct HullMaps {
    count: vec4<f32>,
    layers: array<vec4<f32>, MAX_HULL_MAPS>,
};
@group(1) @binding(7) var<uniform> hull_maps: HullMaps;
// The whitecaps' foam history round the camera (src/pass/ocean/foam_history.rs,
// documentation/rendering/ocean/shading.md "Foam rise and fade"): x the foam level kept, y the
// folds' own level when it was stepped. Placed by ocean.whitecap[1].
@group(1) @binding(8) var foam_history_tex: texture_2d<f32>;

// Most splashes feeding the lingering foam (src/pass/ocean/linger.rs `MAX_SOURCES`).
const MAX_FOAM_SOURCES: u32 = 32u;

// The history's step (compute entry `foam_history_step` only; its own bind group 1). The
// map's z and w hold the lingering foam (documentation/rendering/ocean/lingering-foam.md):
// z what whitecaps leave, w what hull wakes, splashes and sinkings leave.
struct FoamHistory {
    // xy: corner of texel (0, 0) relative to the camera (m), z: texel size (m), w: texels
    // per side.
    corner: vec4<f32>,
    // xy: shift (texels) from the map before, z: most level gained this step, w: most lost.
    step: vec4<f32>,
    // x: 1 = start afresh from the folds, y: 1 = keep the lingering foam, zw: its drift
    // offset (m) from the texels.
    flags: vec4<f32>,
    // The lingering channels: xy their shift (texels) from the map before, z the share of
    // a whitecap's lingering foam kept this step, w of the others'.
    linger: vec4<f32>,
    // x: splashes, y: share of a whitecap's foam level that lingers, z: of the others'.
    counts: vec4<f32>,
    // Per splash: x, z relative to the camera (m), radius (m), amount (0 … 1).
    sources: array<vec4<f32>, MAX_FOAM_SOURCES>,
};
@group(1) @binding(9) var<uniform> foam_history: FoamHistory;
@group(1) @binding(10) var foam_history_prev: texture_2d<f32>;
@group(1) @binding(11) var foam_history_out: texture_storage_2d<rgba16float, write>;

// Reflections of objects (src/pass/reflection.rs, documentation/rendering/reflections.md):
// the reflection pass's picture of the view mirrored at sea level (premultiplied colour,
// alpha = covered; transparent where it shows sky) and its depth.
struct Reflection {
    // World -> clip of the mirrored view.
    view_proj: mat4x4<f32>,
    // x: 1 = a picture is drawn, y: projection p22, z: p32 (reverse-Z depth = p32 / d - p22
    // at view depth d), w: largest distortion distance (m).
    params: vec4<f32>,
    // xyz: the mirrored eye.
    eye: vec4<f32>,
    // xyz: the mirrored eye's forward direction.
    forward: vec4<f32>,
    // xy: the picture's size, zw: the 3D image's size (px).
    size: vec4<f32>,
};
@group(2) @binding(0) var<uniform> reflection: Reflection;
@group(2) @binding(1) var reflection_tex: texture_2d<f32>;
@group(2) @binding(2) var reflection_depth: texture_depth_2d;
@group(2) @binding(3) var reflection_samp: sampler;
// The data's cloud banks mirrored at the horizon (src/pass/sky_banks.rs, sky_banks.wgsl;
// documentation/rendering/sky-banks.md): the banks the data reflects (`WaterReflection`)
// drawn by the sky's view after the mirror y -> -y, at a quarter of the image's size;
// rgb the puffs' opacity-weighted colour, a their summed opacity.
struct SeaBanks {
    // The mirrored picture's view: an upward direction projects to where it holds the
    // banks seen along it.
    view_proj: mat4x4<f32>,
    // x: 1 = drawn.
    on: vec4<f32>,
};
@group(3) @binding(0) var<uniform> sea_banks: SeaBanks;
@group(3) @binding(1) var sea_bank_tex: texture_2d<f32>;
@group(3) @binding(2) var sea_bank_samp: sampler;

// Texels along a side of the hull map (hullwater::MAP_SIZE).
const HULL_MAP_SIZE: f32 = 256.0;

// Mip levels of the hull map (hullwater::MAP_LEVELS).
const HULL_MAP_LEVELS: f32 = 9.0;

// The hull maps in use.
fn hull_map_count() -> u32 {
    return min(u32(hull_maps.count.x + 0.5), MAX_HULL_MAPS);
}

// Hull map `k` at the camera-relative surface point `p` (x, z) and mip level `lod`; zero
// outside it.
fn hull_layer_at(k: u32, p: vec2<f32>, lod: f32) -> vec4<f32> {
    let m = hull_maps.layers[k];
    let uv = (p - m.xy) / (m.z * HULL_MAP_SIZE);
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) {
        return vec4<f32>(0.0);
    }
    return textureSampleLevel(hull_map_tex, ocean_samp, uv, k, lod);
}

// The hull maps at the camera-relative surface point `p` (x, z), each at the mip level of
// a mesh of radial `spacing` (0: full detail): heights summed (each hull is in one map),
// foam, aerated water and contact the most of any map (hullwater::HullField::sample).
fn hull_map_at(p: vec2<f32>, spacing: f32) -> vec4<f32> {
    var v = vec4<f32>(0.0);
    let n = hull_map_count();
    for (var k = 0u; k < n; k++) {
        let s = hull_layer_at(k, p, hull_lod(spacing, hull_maps.layers[k].z));
        v = vec4<f32>(v.x + s.x, max(v.yzw, s.yzw));
    }
    return v;
}

// The slope (d/dx, d/dz) of the hull maps' height at `p`: central differences over a
// texel of the level each map draws at a mesh of radial `spacing`, so the shading follows
// the drawn surface.
fn hull_map_slope(p: vec2<f32>, spacing: f32) -> vec2<f32> {
    var g = vec2<f32>(0.0);
    let n = hull_map_count();
    for (var k = 0u; k < n; k++) {
        let texel = hull_maps.layers[k].z;
        let lod = hull_lod(spacing, texel);
        let e = texel * exp2(floor(lod));
        let hx = hull_layer_at(k, p + vec2<f32>(e, 0.0), lod).x - hull_layer_at(k, p - vec2<f32>(e, 0.0), lod).x;
        let hz = hull_layer_at(k, p + vec2<f32>(0.0, e), lod).x - hull_layer_at(k, p - vec2<f32>(0.0, e), lod).x;
        g += vec2<f32>(hx, hz) / (2.0 * e);
    }
    return g;
}

// Radial spacing (m) of the camera-centred grid at reference point `grid` (3x the angular
// one, ocean::polar_grid).
fn grid_spacing(grid: vec2<f32>) -> f32 {
    return max(length(grid) * 3.0 * TAU / ocean.surface.y, 1e-3);
}

// Levels finer than the radial spacing's that the mesh reads (hullwater::MESH_LOD_BIAS;
// the grid's angular spacing is a third of the radial one).
const HULL_MESH_LOD_BIAS: f32 = 1.0;

// A hull map's mip level for a mesh of radial `spacing` (hullwater::mesh_lod; 0: level 0)
// and the map's `texel` (m): the map low-passed to what the mesh can draw there, so its
// crests do not alias into spikes that change with the camera distance.
fn hull_lod(spacing: f32, texel: f32) -> f32 {
    if spacing <= 0.0 {
        return 0.0;
    }
    return clamp(log2(spacing / texel) - HULL_MESH_LOD_BIAS, 0.0, HULL_MAP_LEVELS - 1.0);
}

// Share of the sea's tint lost on a rainy night, which also takes no NIGHT_SEA_GAIN. *Our
// choice*, after an agent playing the original with OAE on a rainy night: a dark slate sea
// under a lighter sky.
const NIGHT_RAIN_GREY: f32 = 0.6;

const TAU: f32 = 6.28318531;
// Normal-incidence reflectance of water: ((1.33 - 1) / (1.33 + 1))^2.
const WATER_F0: f32 = 0.02;
// The water body's diffuse reflectance comes from the water look (ocean.look[0..1]).
// Light through thin, sunlit wave crests (subsurface scattering, green-tinted).
const CREST_COLOR: vec3<f32> = vec3<f32>(0.004, 0.030, 0.026);
const FOAM_ALBEDO: f32 = 0.8;
// Whitecaps (documentation/rendering/ocean/shading.md "Whitecaps"): the fold is also read this
// many mip levels coarser at the same point (a blurred fold), so a breaking crest's foam
// lies in a soft halo round it; the halo counts this much. (Read 6 m either side along the
// waves instead, a thin crest showed as two or three parallel dashes from above.)
const WHITECAP_HALO_BIAS: f32 = 1.5;
const WHITECAP_HALO_WEIGHT: f32 = 0.35;
// How far (in foam ramps) the whitecap pattern moves the cover's edge: the edge follows the
// noise, not the straight iso-lines of the bilinearly read 4 m texels (which drew flat
// white triangles and diamonds).
const WHITECAP_EDGE_NOISE: f32 = 0.8;
// Finest texel (m) the whitecaps' folds are read at (ocean::WHITECAP_TEXEL).
const WHITECAP_TEXEL: f32 = 4.0;
// Share of the data's foam frames in the whitecap pattern (our choice).
const WHITECAP_TEXTURE_WEIGHT: f32 = 0.4;
// Most a whitecap hides of the water under it (thin foam: the water shows through).
const WHITECAP_OPACITY: f32 = 0.5;
// The same in a gale under a full deck (`gale_share`): thick, freshly broken foam.
const WHITECAP_GALE_OPACITY: f32 = 0.9;
// The water body in a gale under a full deck: the share of its light it keeps and the share
// of its tint it loses (documentation/rendering/ocean/shading.md, "Gale sea").
const GALE_BODY: f32 = 0.5;
const GALE_GREY: f32 = 0.5;
// How far rain alone goes towards the gale's sea, and the brightness of a gale's foam over
// the haze round it: fresh foam is the brightest thing in the picture.
const GALE_RAIN: f32 = 0.6;
const GALE_FOAM_OVER_HAZE: f32 = 1.45;
// The torn foam's second reading of the data's frames: tiles across a whitecap tile, turned
// so the two do not line up.
const GALE_LACE_TILES: vec2<f32> = vec2<f32>(2.3, 1.1);
// Foam streaks along the wind (high winds): length (m) over which the streak noise is
// averaged along the axis, and how far beyond the whitecaps (in foam ramps) the streaks
// reach over the wave faces.
const STREAK_LENGTH: f32 = 14.0;
const STREAK_REACH: f32 = 3.0;
// Slope variance of the sun's own disc (about 0.5 degrees): keeps the glint finite.
const SUN_SLOPE_VARIANCE: f32 = 0.0001;
// Steps of the reflected sky (the flattened reflection varies slowly; 8 instead of 12 pays
// for the second detail sample).
const REFLECTION_STEPS: u32 = 8u;
const AERIAL_STEPS: u32 = 8u;
// Cap of the glint radiance (half-float target).
const GLINT_MAX: f32 = 30000.0;
// The sun glint's soft upper limit, relative to the luminance of the sky just above the
// horizon, and a broad, faint second lobe (its extra roughness alpha^2 and weight): *our fit*.
// The glitter is a wide, soft silver sheen, never clipped (peak about 206, 208, 206 against a
// 171-185 horizon), still there with the sun at 50-57 degrees; it was a clipped white
// column at a low sun and nothing at mid-day.
const GLINT_OVER_HORIZON: f32 = 2.0;
const GLINT_BROAD_A2: f32 = 0.03;
const GLINT_BROAD_WEIGHT: f32 = 0.35;
// Share of the capped glint's colour taken by its brightness alone: the glitter is
// silver even with a warm low sun (the tables' `SunReflectColor` is a grey at 15
// degrees and above).
const GLINT_NEUTRAL: f32 = 0.5;
// The glint's soft cap falls towards steeper views as (1 − sin depression)^this: *our fit*
// to the daylight look: the glitter is brightest just under the horizon and a dim sheen close
// below the camera (sRGB 72-104 about 12 degrees down at every sun height from 9.5 to 35
// degrees), where it had stayed at the cap down to the sun's mirror point (148 at 08:00, 205
// at 18:00).
const GLINT_CAP_VIEW_POWER: f32 = 8.0;
// The moon's glitter path's soft upper limit (radiance) per unit of the moonlight's
// illuminance (luminance of `weather.moon_light`), without the sun's fall towards steeper
// views. *Our choice*:
// under the sun's cap (2 x the night horizon, near black) the path was gone; at 0.5 a full
// moon 21 degrees up over a 6 m/s sea draws a clear silver path (sRGB 56 against the sea's
// 25) that never clips.
const MOON_GLINT_OVER_LIGHT: f32 = 0.5;
// Wakes: foam pattern tile (m), white of wake foam, light scattered by bubbly (aerated)
// water under it.
const WAKE_FOAM_TILE: f32 = 9.0;
const AERATED_ALBEDO: vec3<f32> = vec3<f32>(0.025, 0.075, 0.080);
// Share of the water body's light taken by brightness alone, not tint (the look's colours
// are already the colours seen; *our fit* to the original's grey-teal sea).
const BODY_NEUTRAL_LIGHT: f32 = 0.8;
// Share of the dark body colour looking straight down (*our fit* to the observer's
// screenshots of the original under overcast, the near water about a third of the horizon
// sky's brightness; it was 1).
const STEEP_DARK: f32 = 0.35;
// Light scattered out of the water body relative to the look's colours (*our fit*: the
// observer's overcast screenshots of the original and the agent's daylight series,
// 2026-12-13, show the near sea about 0.15 of the horizon sky's linear brightness; the
// look alone gave about 0.1). The light the water scatters back up, the subsurface term
// of the Sea of Thieves talk (Ang, SIGGRAPH 2018), lumped into the body.
const BODY_GAIN: f32 = 1.6;
// Wake foam seen towards grazing is at least this bright relative to the sky it hides
// (*our fit* to white along a hull seen from near the water).
const WAKE_FOAM_OVER_SKY: f32 = 1.25;
// Share of the direct sun on wake foam, and share of the sky's light on it taken by its
// brightness alone (*our fit*): the foam is a soft neutral white, about 210-220 at its
// brightest in the noon sun and grey-white, not blue, under a grey sky; it was a stark 220
// beside the hull at noon and blue-white (124, 130, 144) under overcast.
const WAKE_FOAM_SUN: f32 = 0.75;
const WAKE_FOAM_NEUTRAL: f32 = 0.7;
// Wake foam as a soft lace (wake_lace; *our fit* to external views at flank): the
// cover of foam of density 1 runs from WAKE_LACE_THIN where the foam sheet is thinnest to
// 0.9 where it is thickest (the water showing through, a continuous range of greys), and
// closes into solid white between WAKE_LACE_CORE's densities (only against the hull and
// right behind the stern). The grain: the foam pattern's deviation from its mean in its own
// standard deviations, times WAKE_LACE_CONTRAST, about WAKE_LACE_MEAN (also the cover where
// the grain is below the pixel).
const WAKE_LACE_THIN: f32 = 0.15;
// A surface hull's strip (the band along the hull and its trail, one band): full density
// out to this share of its half width, falling smoothly to nothing at it. Along the hull
// it is the hull's half breadth plus 0.3 m and this share of the beam over the fore body,
// widening to the trail's width between these shares of the length behind the stem, and
// this much as dense alongside as behind the stern (*our fit* to the band seen from
// above and from ahead: nothing ahead of the stem, narrow and fainter along the fore body, the
// trail's width about the after body, straight soft edges behind).
const WAKE_STRIP_EDGE: f32 = 0.45;
const WAKE_STRIP_FORE_MARGIN: f32 = 0.15;
const WAKE_STRIP_WIDEN: vec2<f32> = vec2<f32>(0.3, 1.0);
const WAKE_STRIP_ALONGSIDE: f32 = 0.65;
// Extra lace where a high wave runs up a moving hull in streaking seas.
const HULL_RUNUP_FOAM: f32 = 0.85;
// Maximum variation of the unresolved wave variance across wind patches.
const PATCH_VARIANCE: f32 = 0.55;
// Dark adaptation on the nearby sea under a data sky. Limit the gain
// to shadows, and reach it gradually by the end of civil twilight.
const NIGHT_SEA_GAIN: f32 = 1.65;
const NIGHT_SEA_SHOULDER: f32 = 0.014;
// A hull's trail per recorded intensity (about 1.25 at flank): below WAKE_LACE_CORE, a lace.
const WAKE_TRAIL_GAIN: f32 = 0.7;
const WAKE_LACE_CORE: vec2<f32> = vec2<f32>(0.95, 1.45);
const WAKE_LACE_MEAN: f32 = 0.4;
const WAKE_LACE_CONTRAST: f32 = 0.35;
// Wake foam fades with the camera's distance (*our fit*: the data's wake strips carry no
// distance; in the original's views from high over a convoy the trails get fainter and
// shorter as the camera draws away and are gone on the farthest ships): from x to y metres
// the foam's density loses up to WAKE_FADE_DEPTH, so thin foam (the end of a trail, a slow
// ship's) goes first and a dense trail grows shorter, smoothly.
const WAKE_FADE_RANGE: vec2<f32> = vec2<f32>(200.0, 1600.0);
const WAKE_FADE_DEPTH: f32 = 0.7;
// Share of the short ripples (slopes and slope variance) a hull's lee and its wake damp at
// full `slick` (*our fit* to the original's glossy water beside a hull at speed).
const WAKE_CALM_DAMP: f32 = 0.7;
// Share of the sun's light the water body keeps under a hull's shadow (*our choice*).
const BODY_SHADOW_LIGHT: f32 = 0.6;
const GRAVITY: f32 = 9.81;
// Scale of the turned copy of the smallest cascade (ocean::DETAIL_SCALE).
const DETAIL_SCALE: f32 = 0.77;
// The shading normal is read this many mip levels coarser than the pixel footprint; the
// slopes it drops count as unresolved (glint roughness). Soft, broad waves instead of a
// fine pattern of bright dashes at grazing angles (fitted to the original's sea).
const NORMAL_BIAS: f32 = 1.0;
// Elevation scale of the reflected sky ray (1 = a mirror); fitted to the original's grey
// sea under a blue sky, and with the data's reflection picture (`data_sky_reflected`) to
// the original's sea brightening towards the horizon (08:00 away from the sun, 5 pixels
// below it 141, 154, 165; ours 96, 115, 132 as a mirror, 129, 141, 153 at 0.5).
const REFLECTION_FLATTEN: f32 = 0.5;
// Share of the reflected sky taken from above the haze band at the horizon, per unit of the
// twilight glow's extra gain (src/weather.rs twilight_sky_gain, full gain 5: all of it).
// *Our fit*: at 21:00 the far sea
// (76, 82, 89) is twice as bright as the dark horizon band (40, 56, 69) and about 0.6 of
// the sky over it (86, 108, 120), as if the haze band were not reflected; by day the two
// skies are alike.
const TWILIGHT_REFLECTION_CLEAR: f32 = 0.25;
// The reflection's extra gain on the twilight glow, grey, per unit of the sky's extra gain
// (above): at the full gain the reflected glow 9 × where the dome's is 5 × (*our fit*, the
// same 21:00 pictures: the far sea grey, about 0.6 of the sky over the band, where ours
// reflected 0.3 of it in the band's blue).
const TWILIGHT_REFLECTION_EXTRA: f32 = 1.0;
// Tint of that reflected glow (linear; *our fit*, the same 21:00 pictures: the original's far
// sea is a warm grey, 76, 82, 89, where the grey glow over the blue band left ours 70, 81, 90).
const TWILIGHT_REFLECTION_TINT: vec3<f32> = vec3<f32>(1.25, 1.0, 0.92);
// Share of the outdoor fill light's hue (frame.weather.fill_tint, the data's
// `AmbientLightColor` by sun height) the water body's light takes at night (from the sun
// 12° down; none with the sun up). *Our fit*: the original's night sea is navy (10, 18,
// 24 near, 4, 8, 17 far) where the data's teal body colours alone left ours green-black.
const BODY_NIGHT_HUE: f32 = 0.5;
// Sine of the sun's depression (12°) from which the night is full (src/weather.rs
// night_share).
const NIGHT_FULL_SIN: f32 = 0.20791169;
// Half-angle of the reflected rays' cone per unit of the glint roughness alpha (sqrt 2:
// slope s.d. alpha / sqrt 2, doubled by the reflection).
const REFLECTION_CONE: f32 = 1.41421356;
// tan of the Kelvin wedge half-angle, asin(1/3) = 19.47°: 1 / (2 sqrt 2).
const KELVIN_TAN: f32 = 0.35355339;
// Width (in tan of the polar angle) of the bright arm where the waves fall off as r^(−1/3),
// and what is left of the waves outside a narrowed arm (*ours*, kelvin_slope).
const KELVIN_CUSP_WIDTH: f32 = 0.05;
const KELVIN_OUTSIDE_ARM: f32 = 0.35;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    // Displaced surface point relative to the camera.
    @location(0) rel: vec3<f32>,
    // Undisplaced reference point (x, z) relative to the camera.
    @location(1) ref_xz: vec2<f32>,
};

fn cascade_uv(c: u32, ref_xz: vec2<f32>) -> vec2<f32> {
    return ref_xz * ocean.cascades[c].x + ocean.cascades[c].yz;
}

// The displacement of one level (`SeaLevels`) at reference point `grid`, amplitude
// applied, each cascade at the mip level of the grid's `spacing` in that level's texels:
// one texel per vertex step, waves shorter than two steps filtered out.
fn level_displacement(level: vec3<f32>, grid: vec2<f32>, spacing: f32) -> vec3<f32> {
    let count = u32(ocean.params.x);
    let cells = ocean.params.y;
    let inv = 1.0 / level.y;
    var d = vec3<f32>(0.0);
    for (var c = 0u; c < count; c++) {
        let lod = max(log2(spacing * inv * ocean.cascades[c].x * cells) + 0.5, 0.0);
        d += textureSampleLevel(displacement_tex, ocean_samp, level_uv(c, level.x, inv, grid), c, lod).xyz;
    }
    return d * level.z;
}

@vertex
fn vs_main(@location(0) grid: vec2<f32>) -> VsOut {
    let count = u32(ocean.params.x);
    let cells = ocean.params.y;
    // Radial spacing of the polar grid here (3x the angular one, ocean::polar_grid).
    let spacing = grid_spacing(grid);
    let levels = sea_levels(sea_scale_at(grid));
    var d = level_displacement(levels.first, grid, spacing);
    if levels.second.z > 0.0 {
        d += level_displacement(levels.second, grid, spacing);
    }
    let horizontal = grid + d.xz;
    // The water raised and lowered round the hulls.
    d.y += hull_map_at(horizontal, spacing).x;
    let rel = sea_point(horizontal, d.y);
    var out: VsOut;
    var clip = frame.view_proj * vec4<f32>(frame.camera_pos.xyz + rel, 1.0);
    // Beyond the camera's far plane: keep the sea just in front of it (reverse-Z), so it
    // still reaches the horizon.
    if clip.w > 0.0 {
        clip.z = max(clip.z, clip.w * 1e-7);
    }
    out.clip = clip;
    out.rel = rel;
    out.ref_xz = grid;
    return out;
}

// Slope variance a cascade leaves unresolved at mip level `lod` (CPU table, linear).
fn unresolved_variance(c: u32, lod: f32) -> f32 {
    let top = ocean.params.z - 1.0;
    let l = clamp(lod, 0.0, top);
    let i = u32(floor(l));
    let j = min(i + 1u, u32(top));
    let a = ocean.slope_variance[c * 4u + i / 4u][i % 4u];
    let b = ocean.slope_variance[c * 4u + j / 4u][j % 4u];
    return mix(a, b, l - f32(i));
}

fn hash(p: vec2<i32>) -> f32 {
    var h = u32(p.x) * 1664525u + u32(p.y) * 1013904223u + 374761393u;
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h) * (1.0 / 4294967295.0);
}

// Value noise with `period` cells per unit of `uv`, tiling with the cascade's patch.
fn tiled_noise(uv: vec2<f32>, period: i32) -> f32 {
    let p = uv * f32(period);
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash(((i % period) + period) % period);
    let b = hash((((i + vec2<i32>(1, 0)) % period) + period) % period);
    let c = hash((((i + vec2<i32>(0, 1)) % period) + period) % period);
    let d = hash((((i + vec2<i32>(1, 1)) % period) + period) % period);
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

// One foam octave (`period` noise cells per patch of cascade `c`), faded to its mean once
// the pixel footprint covers its cells, so distant foam does not sparkle.
fn foam_octave(c: u32, period: i32, ref_xz: vec2<f32>, footprint: f32) -> f32 {
    let cell = 1.0 / (ocean.cascades[c].x * f32(period));
    let fade = clamp(footprint / cell - 0.5, 0.0, 1.0);
    return mix(tiled_noise(cascade_uv(c, ref_xz), period), 0.5, fade);
}

// The Jacobian of the foam cascades (ocean::foam_cascades) at `p` (reference x, z), each
// cascade read at its mip level for `footprint` plus `bias`, and no finer than texels of
// WHITECAP_TEXEL: whitecaps break on the larger waves' crests, not on every short wave's
// (the CPU's threshold samples the same levels, ocean::foam_samples).
fn foam_jacobian_at(p: vec2<f32>, footprint: f32, bias: f32) -> f32 {
    let levels = sea_levels(sea_scale_at(p));
    var j = foam_jacobian_terms(levels.first, p, footprint, bias);
    if levels.second.z > 0.0 {
        j += foam_jacobian_terms(levels.second, p, footprint, bias);
    }
    return (1.0 + j.x) * (1.0 + j.y) - j.z * j.z;
}

// One level's share of the Jacobian's terms (dDx/dx, dDz/dz, dDx/dz), amplitude / length
// applied: the level's texels are `length` times the field's.
fn foam_jacobian_terms(level: vec3<f32>, p: vec2<f32>, footprint: f32, bias: f32) -> vec3<f32> {
    let count = u32(ocean.params.x);
    let foam_count = select(count, count - 1u, count > 1u);
    let inv = 1.0 / level.y;
    var d = vec4<f32>(0.0);
    var dxz = 0.0;
    for (var c = 0u; c < foam_count; c++) {
        let uv = level_uv(c, level.x, inv, p);
        let finest = max(round(log2(WHITECAP_TEXEL / (ocean.cascades[c].w * level.y))), 0.0);
        let lod = max(log2(footprint * inv * ocean.cascades[c].x * ocean.params.y) + bias, finest);
        d += textureSampleLevel(derivatives_tex, ocean_samp, uv, c, lod);
        dxz += textureSampleLevel(displacement_tex, ocean_samp, uv, c, lod).w;
    }
    let g = level.z * inv;
    return vec3<f32>(g * d.z, g * d.w, g * dxz);
}

// Whitecap foam texture at `p`: value noise in cells of about 4.2, 1.6 and 0.8 m, the
// middle octave in the turned frame of the smallest cascade's copy (so no cell edges line
// up), each faded to its mean where the pixel covers its cells.
fn whitecap_pattern(p: vec2<f32>, footprint: f32) -> f32 {
    let count = max(u32(ocean.params.x), 1u);
    let small = count - 1u;
    let mid = select(0u, count - 2u, count > 1u);
    let t = ocean.look[3];
    let q = vec2<f32>(t.z * p.x - t.w * p.y, t.w * p.x + t.z * p.y);
    let uv2 = q * (DETAIL_SCALE * ocean.cascades[small].x) + t.xy;
    let cell2 = 1.0 / (DETAIL_SCALE * ocean.cascades[small].x * 24.0);
    let turned = mix(tiled_noise(uv2, 24), 0.5, clamp(footprint / cell2 - 0.5, 0.0, 1.0));
    // Bend the fine gaps across the crest with the larger cells. The offset is
    // in world metres and vanishes with the turned octave at distance.
    let across = ocean.wind.xy * (turned - 0.5);
    let fine = foam_octave(small, 48, p + across, footprint);
    return 0.3 * foam_octave(mid, 64, p, footprint) + 0.3 * turned + 0.4 * fine;
}

// Streak noise at `p`: the smallest cascade's noise (cells about 1.6 m) averaged over
// STREAK_LENGTH along `axis`, so it runs in long thin lines along the wind; faded to its
// mean where the pixel covers the lines' width.
fn streak_noise(p: vec2<f32>, axis: vec2<f32>, footprint: f32) -> f32 {
    let small = max(u32(ocean.params.x), 1u) - 1u;
    var sum = 0.0;
    for (var i = 0; i < 5; i++) {
        let s = (f32(i) / 4.0 - 0.5) * STREAK_LENGTH;
        sum += tiled_noise(cascade_uv(small, p + axis * s), 24);
    }
    // The mean of five values has a smaller spread: stretched back round 0.5.
    let n = 0.5 + 1.8 * (sum / 5.0 - 0.5);
    let cell = 1.0 / (ocean.cascades[small].x * 24.0);
    return mix(n, 0.5, clamp(footprint / cell - 0.5, 0.0, 1.0));
}

fn fresnel_water(cos_theta: f32) -> f32 {
    return WATER_F0 + (1.0 - WATER_F0) * pow(1.0 - clamp(cos_theta, 0.0, 1.0), 5.0);
}

// View elevation over the facet (degrees) at which the sea is half sky reflection: the sea
// is mostly the reflected sky from about 10 degrees above the horizon down, fully at the
// horizon (no data key holds it).
const REFLECTION_MOSTLY_DEG: f32 = 10.0;
// How fast the low angles' reflection falls with the elevation `e` over the facet:
// 1 / (1 + (e / REFLECTION_MOSTLY_DEG)^REFLECTION_TAIL). At 2.5 it is water's own
// (unpolarised Fresnel, n = 1.34) reflectance from 17 degrees up (0.15 at 20, 0.06 at 30,
// 0.03 at 40 degrees, against 0.135, 0.061, 0.035) and within 0.015 of the ramp it
// replaces up to 10 degrees. That ramp, 1 - smoothstep(0, 20 degrees, e), ended at 20
// degrees: seen from above, a calm sea reflected nothing inside a cone of 70 degrees
// round the point under the camera, a dark disc with a clear edge that followed the
// camera (documentation/rendering/ocean/shading.md, "Shading").
const REFLECTION_TAIL: f32 = 2.5;

// Mean reflectance of the sky in the water by the water look: the look's bias (the data's
// `ReflBias`, added at every angle, not a floor) plus its intensity (the wind band's
// `ReflIntensity`) times a rise from straight down to grazing
// (`documentation/rendering/ocean/water-look.md`). The rise is the larger of the look's exponent
// (Schlick's form with the data's `FresnelCoef`; the defaults are water's) and the low angles'
// curve: full at grazing, half at REFLECTION_MOSTLY_DEG over the facet, then falling without an end
// as water's own reflectance does (REFLECTION_TAIL). Averaged over the slopes the pixel does not
// resolve (variance `var_v` along the view): the exponent of the fit of Bruneton, Neyret and
// Holzschuch 2010 (eq. 15, the look's exponent for their 5) widens the rise towards grazing on
// rough water, and their damping 1 / (1 + 22.7 sigma^1.5) lowers it where the pixel holds many
// unresolved slopes (facets turned away from the eye or hidden behind crests): the far sea reflects
// about 0.6 of the sky, the near, resolved water keeps the look's full rise. Without it the far sea
// was the horizon's colour and the horizon vanished (the sea stays dark teal up to a
// crisp horizon line).
fn fresnel_look(cos_theta: f32, var_v: f32) -> f32 {
    let f = ocean.look[2];
    let sigma = sqrt(max(var_v, 0.0));
    let c = clamp(cos_theta, 0.0, 1.0);
    let schlick = pow(1.0 - c, f.z * exp(-2.69 * sigma));
    let low = 1.0 / (1.0 + pow(asin(c) / radians(REFLECTION_MOSTLY_DEG), REFLECTION_TAIL));
    let grazing = max(schlick, low);
    return min(f.x + f.y * grazing / (1.0 + 60.0 * sigma * sqrt(sigma)), 1.0);
}

// Sky radiance along `dir` (upwards) seen from the sea surface, the cloud deck averaged
// over a cone of `cone` radians (the spread of the reflected rays in the pixel).
fn sky_radiance(dir: vec3<f32>, cone: f32) -> vec3<f32> {
    if frame.sun_illuminance.w < 0.5 {
        return frame.sky_color.rgb;
    }
    if data_sky_reflects() {
        return data_sky_reflected(dir, cone);
    }
    let r = EARTH_RADIUS + MIN_ALTITUDE;
    let sun = frame.sun_dir.xyz;
    let s = integrate_scattering(r, dir.y, sun.y, dot(dir, sun), distance_to_top(r, dir.y), REFLECTION_STEPS);
    let sky = wx_sky_with_clouds(s.light * frame.sun_illuminance.rgb + wx_night_sky_mean(), dir, cone);
    // Through the weather's fog as the sky pass draws it (sky.wgsl): reflected rays near
    // the horizon then carry the visible horizon's colour, not the dark far deck behind
    // the fog (thin dark lines on wave faces turned away at grazing views).
    let fogged = wx_fog_ray(sky, dir, WX_FAR);
    // Through the twilight glow's gain (frame.weather.cloud_map2.w, the gain minus 1) the
    // reflection sees the bright sky over the dark haze band (TWILIGHT_REFLECTION_CLEAR).
    let gain = frame.weather.cloud_map2.w;
    let clear = clamp(gain * TWILIGHT_REFLECTION_CLEAR, 0.0, 1.0);
    let glow = TWILIGHT_REFLECTION_TINT
        * luminance(frame.weather.night_sky.rgb)
        * gain * TWILIGHT_REFLECTION_EXTRA;
    return mix(fogged, sky + glow, clear);
}

// Whether the sea reflects the data's sky picture (`sky_radiance`): the sun is drawn and the
// data's dome and halo are on.
fn data_sky_reflects() -> bool {
    return frame.sun_illuminance.w >= 0.5 && frame.data_sky.tiles.w > 0.5
        && frame.data_sky.halo_color.w > 0.5;
}

// The data's sky as the sea reflects it (documentation/rendering/sky.md, "Sky from the
// data"): the dome's reflection picture (`reflex_*`, its alpha over the night sky's glow)
// in the sky picture's place, the haze band over the horizon, the data's cloud layer (by
// its `CloudsReflection`) or the cloud deck and the fog as the sky pass draws them over the
// picture (sky.wgsl).
fn data_sky_reflected(dir: vec3<f32>, cone: f32) -> vec3<f32> {
    return data_sky_over(ds_reflection(dir), dir, cone);
}

// The data's sky seen up through the surface from under water: the sky picture itself, not
// the reflection picture, whose painted sun-glint streak every wave facet in Snell's window
// showed again as a flat white blob (the sun's own spot is `underside`'s lobe).
fn sky_from_below(dir: vec3<f32>, cone: f32) -> vec3<f32> {
    if frame.sun_illuminance.w >= 0.5 && frame.data_sky.tiles.w > 0.5
        && frame.data_sky.halo_color.w > 0.5 {
        return data_sky_over(ds_sky(dir), dir, cone);
    }
    return sky_radiance(dir, cone);
}

// The data's dome picture `pic` along `dir` over the night sky's glow, with the haze band,
// the cloud layer or deck and the fog as the sky pass draws them.
fn data_sky_over(pic: vec4<f32>, dir: vec3<f32>, cone: f32) -> vec3<f32> {
    let w = frame.weather;
    let el = degrees(asin(clamp(dir.y, -1.0, 1.0)));
    var sky = pic.rgb * pic.a + wx_night_sky_mean() * (1.0 - pic.a);
    sky = mix(sky, frame.data_sky.band_color.rgb, ds_band(el));
    sky += ds_low_sun(dir);
    if wx_volume_sky_on() && w.cloud_map.w > 0.5 {
        // The volumetric clouds as the sky pass composites them (sky.wgsl), from their
        // panorama; under the data's layer by the data's `CloudsReflection`.
        let layered = wx_layer_on();
        let c = wx_volume_over(wx_sky_behind_deck(sky), dir, cone, select(1.0, frame.data_sky.clouds.w, layered));
        sky = c.rgb;
        if !wx_layer_data_fog() {
            let cover = select(1.0 - w.cloud_map2.z, c.a, layered);
            sky = mix(sky, wx_fog_ray(sky, dir, WX_FAR), cover);
        }
    } else if wx_layer_on() {
        // The data's cloud layer as the sky shows it, by the data's `CloudsReflection`.
        let c = wx_layer_level(wx_dome_uv(frame.camera_pos.xz, dir), wx_layer_lod(dir, cone));
        sky = wx_layer_over(sky, c * frame.data_sky.clouds.w, dir);
    } else if w.cloud_map.w > 0.5 {
        let clouded = wx_sky_with_clouds(sky, dir, cone);
        let cover = 1.0 - w.cloud_map2.z;
        sky = mix(clouded, wx_fog_ray(clouded, dir, WX_FAR), cover);
    }
    if wx_on() && w.precip.y > 0.0 {
        sky = wx_fog_ray(sky, dir, WX_FAR);
    } else {
        sky = wx_sky_fog(sky, dir);
    }
    return sky;
}

// `glint` softly capped at `cap` (luminance; 0 = no cap), partly greyed (GLINT_NEUTRAL).
fn soft_glint_cap(glint: vec3<f32>, cap: f32) -> vec3<f32> {
    if cap <= 0.0 {
        return glint;
    }
    let l = luminance(glint);
    return mix(glint, vec3<f32>(l), GLINT_NEUTRAL) * (cap / (cap + l));
}

// Reflected light of a directional source (sun or moon) of irradiance `e` along unit `l`:
// GGX with the slope variance `a2` as roughness.
fn glint_of(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, a2: f32, n_dot_v: f32, e: vec3<f32>) -> vec3<f32> {
    let h = normalize(l + v);
    let n_dot_l = max(dot(n, l), 0.0);
    return min(
        d_ggx(max(dot(n, h), 0.0), a2) * v_smith_ggx_correlated(n_dot_v, n_dot_l, a2)
            * fresnel_water(max(dot(v, h), 0.0)) * n_dot_l * e,
        vec3<f32>(GLINT_MAX),
    );
}

// The fog layer's depth counts this much for the sun's glitter: light the fog scatters
// even a little off the sun's direction no longer flashes on the facets (*our choice*;
// heavy fog under a clear sky left a warm sheen on every wave face).
const FOG_GLITTER_LOSS: f32 = 2.5;

// The data's reflection paints the broad sky glow. Resolve the direct
// solar image on wave facets separately, with a Gaussian slope density.
// Variance already includes the unresolved ripples and the finite disc.
fn solar_glitter(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, variance: f32, nv: f32) -> vec3<f32> {
    let nl = dot(n, l);
    if nl <= 0.0 || l.y <= 0.0 {
        return vec3<f32>(0.0);
    }
    let h = normalize(v + l);
    let nh = clamp(dot(n, h), 0.0, 1.0);
    let nh2 = max(nh * nh, 1e-4);
    let slope2 = (1.0 - nh2) / nh2;
    let density = exp(-slope2 / variance) / (PI * variance * nh2 * nh2);
    let brdf = density * v_smith_ggx_correlated(nv, nl, variance) * fresnel_water(dot(v, h));
    // Limit peak radiance before visibility so a partly shaded facet dims
    // even when a clear-sky highlight would have saturated the shoulder.
    // In a clear view without a weather block only the dome has a
    // horizon measurement.
    let sky = max(select(luminance(frame.data_sky.band_color.rgb),
        frame.weather.night_sky.w, frame.weather.night_sky.w > 0.0), 1e-6);
    let cap = min(GLINT_MAX, sky * mix(6.0, 4.0, smoothstep(0.0, 0.75, l.y)));
    let beam = frame.sun_color.rgb * (0.11 * brdf * nl);
    let limited = beam * (cap / (cap + luminance(beam)));
    return limited * frame.data_sky.sun_reflect.rgb * smoothstep(0.0, 0.025, l.y);
}

struct WakeSample {
    // Slope of the wake's waves (dh/dx, dh/dz).
    slope: vec2<f32>,
    // White foam coverage before the pattern (0 … 1+).
    foam: f32,
    // Bubbly water under and around the foam (0 … 1).
    aerated: f32,
    // Smoothed band (ripples damped by the turbulence) (0 … 1).
    slick: f32,
    // The calm band behind a surface hull's foam (0 … 1, wake::CalmBand: an enhancement
    // seen from above the water; documentation/rendering/ocean/lingering-foam.md).
    calm: f32,
    // The foam's texture drift here (s at the full scroll; wake::drift_at), the wakes'
    // own drifts weighted by their foam (normalised by `weight`, finish_wakes).
    drift: f32,
    // The foam layers drawn here (1 drawn, 0 not: the wakes' DisplayLayerN weighted by
    // their foam), and the sum of the weights.
    layers: vec4<f32>,
    weight: f32,
};

// The foam layers of a wake's bit mask (wakes.reach[w].w) as weights 0 or 1.
fn wake_layer_mask(bits: f32) -> vec4<f32> {
    let b = u32(bits + 0.5);
    return vec4<f32>(vec4<u32>(b, b >> 1u, b >> 2u, b >> 3u) & vec4<u32>(1u));
}

// The drift and drawn layers of `s` normalised by their weights (none: no drift, every
// layer drawn).
fn finish_wakes(s: WakeSample) -> WakeSample {
    var out = s;
    if s.weight > 1e-5 {
        out.drift = s.drift / s.weight;
        out.layers = s.layers / s.weight;
    } else {
        out.drift = 0.0;
        out.layers = vec4<f32>(1.0);
    }
    return out;
}

// Kelvin ship waves at (x behind the bow, y across) for a hull at wavenumber k0 = g / U²:
// the two stationary-phase wave systems of the wedge (transverse and divergent), with
// wave angle tan θ = (1 ∓ sqrt(1 − 8 tan²α)) / (4 tan α) at polar angle α and phase
// k0 r cos(θ − α) / cos²θ (Lamb, "Hydrodynamics", §256; Lighthill, "Waves in Fluids",
// 1978, ch. 3.10); on the cusp line the two meet at 35.26° to the track, 2/3 of the
// transverse wavelength long. Returns the slope (along x, along y); waves shorter than the
// pixel footprint are faded out, the wedge edge decays like an Airy tail. Inside the
// wedge the waves fall off as r^(−1/2), along its bright arms (the cusp lines, at
// `tan_arm`) only as r^(−1/3) (Havelock 1908 in Reed and Milgram 2002); above Froude
// number 0.49 the bright arms move in (tan_arm below the wedge's, wake::kelvin_arm) and
// the waves outside them, out to the wedge, are faint (Rabaud and Moisy 2013; Darmon,
// Benzaquen and Raphaël 2014; documentation/rendering/effects/wake-physics.md, section 1).
fn kelvin_slope(x: f32, y: f32, k0: f32, amp: f32, hull_len: f32, range: f32, footprint: f32, tan_arm: f32) -> vec2<f32> {
    if x <= 0.0 {
        return vec2<f32>(0.0);
    }
    let ay = abs(y);
    let r = sqrt(x * x + y * y);
    let ta = ay / x;
    let near = hull_len / (hull_len + r);
    let arm = (ta - tan_arm) / KELVIN_CUSP_WIDTH;
    let decay = mix(sqrt(near), pow(near, 1.0 / 3.0), exp(-arm * arm));
    var envelope = amp * decay
        * smoothstep(0.0, 0.5 * hull_len, x) * (1.0 - smoothstep(0.7 * range, range, r));
    if ta > tan_arm {
        envelope *= mix(1.0, KELVIN_OUTSIDE_ARM, smoothstep(tan_arm, tan_arm + KELVIN_CUSP_WIDTH, ta));
    }
    if ta > KELVIN_TAN {
        let o = (ta - KELVIN_TAN) / 0.04;
        envelope *= exp(-o * o);
    }
    let tc = clamp(ta, 1e-4, KELVIN_TAN * 0.999);
    let disc = sqrt(max(1.0 - 8.0 * tc * tc, 0.0));
    var slope = vec2<f32>(0.0);
    var roots = array<vec2<f32>, 2>(
        // tan θ and weight: transverse, divergent.
        vec2<f32>((1.0 - disc) / (4.0 * tc), 0.55),
        vec2<f32>((1.0 + disc) / (4.0 * tc), 0.8),
    );
    // Short divergent waves are lower (their slope stays bounded near the track).
    for (var i = 0; i < 2; i++) {
        let t = roots[i].x;
        let sec = sqrt(1.0 + t * t);
        let k = k0 * (1.0 + t * t);
        let aa = clamp(1.0 - k * footprint * 0.6, 0.0, 1.0);
        if aa <= 0.0 {
            continue;
        }
        let phase = k * (x + ay * t) / sec;
        let s = -envelope * roots[i].y * aa * sin(phase) * k0;
        slope += s * vec2<f32>(1.0 / sec, sign(y) * t / sec);
    }
    return slope;
}

// The Kelvin pattern's frame at `q` (relative to the bow; `fwd`, `side` the hull's axes)
// bent onto a path of signed curvature `kappa` (1/m, + towards `side`; wake::kelvin_bend):
// x the distance behind the bow along the circle through the bow, y the signed distance
// from it, and the axes there (back along the path, across it). The pattern a turning ship
// leaves is the familiar one laid onto its curved path, its divergent waves crowded on the
// inside and stretched on the outside (Stoker 1957; Pethiyagoda et al. 2021;
// wake-physics.md, section 1, "Curved paths"). Straight below 1/20 km.
struct KelvinFrame {
    x: f32,
    y: f32,
    back: vec2<f32>,
    side: vec2<f32>,
};

fn kelvin_frame(q: vec2<f32>, fwd: vec2<f32>, side: vec2<f32>, kappa: f32) -> KelvinFrame {
    let x = -dot(q, fwd);
    let y = dot(q, side);
    if abs(kappa) < 5e-5 {
        return KelvinFrame(x, y, -fwd, side);
    }
    let s = sign(kappa);
    let radius = 1.0 / abs(kappa);
    // Towards the circle's centre, and the distance from it: the bent coordinates, stable
    // for wide circles (the difference of two large radii taken without cancelling).
    let yi = y * s;
    let rho = sqrt(x * x + (radius - yi) * (radius - yi));
    let yb = s * (2.0 * radius * yi - yi * yi - x * x) / (radius + rho);
    let xb = radius * atan2(x, radius - yi);
    let u = (q - side * (s * radius)) / max(rho, 1e-3);
    return KelvinFrame(xb, yb, -s * vec2<f32>(-u.y, u.x), -s * u);
}

// Wake foam layers (documentation/rendering/effects/wake-foam-trail.md, "Soft foam"; the data's
// wake strips, notes/formats/val.md `ShipWake`), in `wakes.foam`: tile sizes relative to the first
// layer's WAKE_FOAM_TILE (`LayerNTextureSize`), frame rates (frames a second,
// `LayerNSpeed`) and slow world drifts (tiles a second: the data's texture scroll at full
// speed times 0.35; our choice of direction, the strip's frame is not known). Each pixel
// drifts by its wakes' own drift (WakeSample.drift: the foam's age there times the share
// of the scroll its strip's Speed[] table gives at the speed it was laid at).

// One layer of the animated foam at texture coordinate `uv` (tiles; `ddx`, `ddy` its
// screen derivatives): the frame `rate` frames a second into the loop, crossfaded into the
// next (the data's frames change little from one to the next), as the pattern 0 … 1 (mean
// of RGB times alpha). Explicit gradients: callable in non-uniform control flow.
fn foam_layer(uv: vec2<f32>, ddx: vec2<f32>, ddy: vec2<f32>, rate: f32) -> f32 {
    let n = textureNumLayers(foam_tex);
    let f = wakes.params.w * rate;
    let i = u32(floor(f));
    let w = f - floor(f);
    let a = textureSampleGrad(foam_tex, ocean_samp, uv, i % n, ddx, ddy);
    let b = textureSampleGrad(foam_tex, ocean_samp, uv, (i + 1u) % n, ddx, ddy);
    return mix(dot(a.rgb, vec3<f32>(1.0 / 3.0)) * a.a, dot(b.rgb, vec3<f32>(1.0 / 3.0)) * b.a, w);
}

// Layers 2 to 4 of the wake foam at world-anchored base coordinate `base` (cascade
// texture coordinate of the smallest patch; `patch_tiles` the patch's size in the first
// layer's tiles): each its own whole number of tiles per patch (seamless where the
// cascade's offset wraps), turned or mirrored by a lattice symmetry and shifted, so the
// layers do not line up; drifted `drift` seconds at the full scroll.
fn foam_layers_234(base: vec2<f32>, dbx: vec2<f32>, dby: vec2<f32>, patch_tiles: f32, drift: f32) -> vec3<f32> {
    let r = max(vec3<f32>(1.0), round(vec3<f32>(patch_tiles) / max(wakes.foam[0].yzw, vec3<f32>(0.01))));
    let q2 = vec2<f32>(base.y, -base.x) * r.x;
    let q3 = vec2<f32>(-base.x, base.y) * r.y;
    let q4 = vec2<f32>(-base.y, -base.x) * r.z;
    let l2 = foam_layer(q2 + vec2<f32>(0.37, 0.61) + fract(wakes.foam[2].zw * drift), vec2<f32>(dbx.y, -dbx.x) * r.x, vec2<f32>(dby.y, -dby.x) * r.x, wakes.foam[1].y);
    let l3 = foam_layer(q3 + vec2<f32>(0.71, 0.13) + fract(wakes.foam[3].xy * drift), vec2<f32>(-dbx.x, dbx.y) * r.y, vec2<f32>(-dby.x, dby.y) * r.y, wakes.foam[1].z);
    let l4 = foam_layer(q4 + vec2<f32>(0.19, 0.83) + fract(wakes.foam[3].zw * drift), vec2<f32>(-dbx.y, -dbx.x) * r.z, vec2<f32>(-dby.y, -dby.x) * r.z, wakes.foam[1].w);
    return vec3<f32>(l2, l3, l4);
}

// Wake foam as a soft lace (documentation/rendering/effects/wake-foam-trail.md, "Soft foam"): the
// cover (0 … 1) of foam of density `f` (0 … 1.6) over the data's foam pattern `sheet` (the
// mixed layers as foam_layer reads them), stretched by the frames' own mean and spread
// (wakes.foam[5].w, wakes.foam[0].x: wake::foam_frame_stats) so every set's frames give
// the same cover. Linear in the pattern (a continuous range of greys, so its mips and the
// far mean agree), the water showing through the thin parts; only dense foam (from
// WAKE_LACE_CORE) closes into solid white. `far` (0 … 1) takes the mean where the grain is
// below the pixel.
fn wake_lace(f: f32, sheet: f32, far: f32) -> f32 {
    let z = (sheet - wakes.foam[5].w) / max(wakes.foam[0].x, 0.02);
    // Open gaps between strands as the wash thins. Use the sheet's own
    // normalized grain, retaining its mean once individual strands disappear.
    let thin = 1.0 - smoothstep(0.0, WAKE_LACE_CORE.x, f);
    let strand = WAKE_LACE_MEAN + WAKE_LACE_CONTRAST * z * (1.0 + 0.65 * thin);
    let g = mix(clamp(strand, 0.0, 1.0), WAKE_LACE_MEAN, far);
    let core = smoothstep(WAKE_LACE_CORE.x, WAKE_LACE_CORE.y, f);
    return clamp(f * mix(WAKE_LACE_THIN + (1.0 - WAKE_LACE_THIN - 0.1) * g, 1.0, core), 0.0, 1.0);
}

// Value noise (not tiling) for streaks in wake foam.
fn wake_value_noise(q: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(q));
    let f = fract(q);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash(i);
    let b = hash(i + vec2<i32>(1, 0));
    let c = hash(i + vec2<i32>(0, 1));
    let d = hash(i + vec2<i32>(1, 1));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

// Value noise repeating every `period` cells (the hull's breakup in its flow frame: whole
// periods per wake::FLOW_PERIOD, so the wrap of the CPU's run coordinate does not show).
fn wake_tiled_noise(q: vec2<f32>, period: vec2<i32>) -> f32 {
    let i = vec2<i32>(floor(q));
    let f = fract(q);
    let s = f * f * (3.0 - 2.0 * f);
    let i0 = ((i % period) + period) % period;
    let i1 = (i0 + vec2<i32>(1)) % period;
    let a = hash(i0);
    let b = hash(vec2<i32>(i1.x, i0.y));
    let c = hash(vec2<i32>(i0.x, i1.y));
    let d = hash(i1);
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

// Streaks of wake foam at `q` = (along, across) in the hull's world-anchored flow frame
// (metres; cells about 7 m long, 1.6 m across, and a finer octave), so the foam stays with
// the water; repeating every wake::FLOW_PERIOD (910 m along, 168 m across). 0 … 1, mean 0.5.
fn wake_flow_streaks(q: vec2<f32>) -> f32 {
    return 0.65 * wake_tiled_noise(q * vec2<f32>(1.0 / 7.0, 1.0 / 1.6), vec2<i32>(130, 105))
        + 0.35 * wake_tiled_noise(q * vec2<f32>(1.0 / 2.5, 1.0 / 0.6) + vec2<f32>(17.3, 5.1), vec2<i32>(364, 280));
}

// The streak noise at `q` = (along, across) in metres.
fn wake_streaks_at(q: vec2<f32>) -> f32 {
    return 0.65 * wake_value_noise(q * vec2<f32>(1.0 / 7.0, 1.0 / 1.6))
        + 0.35 * wake_value_noise(q * vec2<f32>(1.0 / 2.5, 1.0 / 0.6) + vec2<f32>(17.3, 5.1));
}

// The coordinate along the trail of point `i`, fixed to the water (the way the stern had
// run there).
fn wake_along(i: u32) -> f32 {
    return wakes.along[i / 4u][i % 4u];
}

fn wake_drift(i: u32) -> f32 {
    return wakes.drift[i / 4u][i % 4u];
}

fn wake_calm(i: u32) -> f32 {
    return wakes.calm[i / 4u][i % 4u];
}

// Trail segments per chunk (wake::CHUNK_SEGMENTS).
const WAKE_CHUNK_SEGMENTS: u32 = 8u;

// Every wake at the surface point `p` (camera-relative x, z; undisplaced, so trail foam
// moves with the water). `hp` is the same point where the waves moved it (the displaced
// surface): the bow wave and the wash along the hull are laid out on it, so they stay on
// the hull's waterline however far the waves move the water sideways (laid on `p`, the
// band once slid metres off the hull in a sea with long waves, and ahead of the stem).
// `pattern` is the foam texture value there (0 … 1).
// `hull_only`: surface hulls' wakes alone, without their Kelvin waves (the lingering
// foam's sources: no torpedo tracks, no submerged hulls).
fn sample_wakes(p: vec2<f32>, hp: vec2<f32>, footprint: f32, pattern: f32, patches: f32, hull_only: bool) -> WakeSample {
    // `footprint`: the longer axis of the pixel on the surface (grazing views alias first).
    var out = WakeSample(vec2<f32>(0.0), 0.0, 0.0, 0.0, 0.0, 0.0, vec4<f32>(0.0), 0.0);
    let count = min(u32(wakes.params.x), MAX_WAKES);
    for (var w = 0u; w < count; w++) {
        let a = wakes.wakes[4u * w];
        let b = wakes.wakes[4u * w + 1u];
        let c = wakes.wakes[4u * w + 2u];
        let d = wakes.wakes[4u * w + 3u];
        if min(distance(p, d.yz), distance(hp, d.yz)) > d.w {
            continue;
        }
        if hull_only && u32(b.w + 0.5) != 0u {
            continue;
        }
        let e = wakes.reach[w];
        let mask = wake_layer_mask(e.w);
        let speed = b.x;
        let hull_len = b.y;
        let beam = b.z;
        let kind = u32(b.w + 0.5);
        let fwd = a.zw;
        let side = vec2<f32>(-fwd.y, fwd.x);
        let q = p - a.xy;
        let x = -dot(q, fwd);
        let y = dot(q, side);
        // The hull's frame on the displaced surface.
        let qh = hp - a.xy;
        let xh = -dot(qh, fwd);
        let yh = dot(qh, side);
        // The hull's own terms only round the bow (the wake's bounds span its trail).
        let at_hull = min(distance(p, a.xy), distance(hp, a.xy)) <= e.x;
        // Kelvin waves behind the bow.
        if at_hull && !hull_only && c.x > 0.0 && wakes.params.y > 0.5 {
            let k0 = GRAVITY / max(speed * speed, 0.25);
            let kv = wakes.kelvin[w];
            let kf = kelvin_frame(q, fwd, side, kv.x);
            let s = kelvin_slope(kf.x, kf.y, k0, c.x, hull_len, c.y, footprint, kv.y);
            out.slope += s.x * kf.back + s.y * kf.side;
        }
        // Foam laid by the hull (documentation/rendering/effects/wakes.md "Wakes", "Hull foam"):
        // one band with the trail, following the hull's plan: from the stem's waterline
        // point (nothing ahead of it) it hugs the hull, the hull's breadth and a narrow
        // margin over the fore body, widening along the after body to the trail's half width
        // at the stern (wake::strip_half_width, from the strip's start width), evenly dense
        // across with soft edges (WAKE_STRIP_EDGE), a little fainter alongside than behind
        // (the band at speed seen from above and from ahead).
        // A small wash right at the stem.
        // (The flow frame: along the heading and across from the bow, plus the way the bow
        // has run, wake::run_coordinate: the foam stays with the water as the hull runs on
        // and turns with the hull, the same coordinate along as the trail's. Laid on the
        // bow's world position along the heading it raced across the hull in a turn.)
        if at_hull && c.z > 0.0 && xh > -0.02 * hull_len && xh < 1.3 * hull_len {
            let fo = wakes.flow[w / 2u];
            let motion = select(fo.xy, fo.zw, (w & 1u) == 1u);
            let flow = vec2<f32>(motion.x - x, y);
            let streak = wake_flow_streaks(flow);
            let large = wake_tiled_noise(flow * vec2<f32>(1.0 / 26.0, 1.0 / 7.0) + vec2<f32>(3.7, 11.2), vec2<i32>(35, 24));
            let ay = abs(yh);
            let xp = max(xh, 0.0);
            // Waterline half breadth: a fine entry over the first 15 %, narrower at the stern.
            let hb = 0.5 * beam * sqrt(clamp(xp / (0.15 * hull_len), 0.0, 1.0))
                * (1.0 - 0.35 * smoothstep(0.85 * hull_len, hull_len, xp));
            let sp = smoothstep(1.0, 8.0, speed);
            // The strip's half width from the centre line: the hull's breadth and a narrow
            // margin over the fore body (a pointed entry like the hull's), widening along the
            // after body to the trail's width at the stern.
            let strip = wakes.skirt[w / 4u][w % 4u];
            let fore = hb + 0.3 + WAKE_STRIP_FORE_MARGIN * beam;
            let half = mix(fore, max(strip, fore), smoothstep(WAKE_STRIP_WIDEN.x * hull_len, WAKE_STRIP_WIDEN.y * hull_len, xp));
            // The trail's edge, softness and lace (the same terms as the trail below).
            let ragged = 1.0 + 0.25 * (streak - 0.5) + 0.05 * (pattern - 0.5) + 0.1 * (patches - 0.5)
                + 0.2 * (large - 0.5);
            let rel = ay * ragged / max(half, 0.1);
            var dens = (1.0 - smoothstep(WAKE_STRIP_EDGE, 1.0, rel))
                * (0.85 + 0.3 * streak) * (0.9 + 0.2 * large)
                * mix(WAKE_STRIP_ALONGSIDE, 1.0, smoothstep(0.4 * hull_len, 1.1 * hull_len, xp));
            // The wash at the stem: a little white round its waterline.
            let stem = exp(-xp / (0.04 * hull_len)) * (1.0 - smoothstep(0.2, 0.5 + 0.9 * sp, max(ay - hb, 0.0)));
            dens = max(dens, stem * (0.4 + 0.6 * sp));
            // The churned wash round the moving hull at speed: it opens out from the stem
            // like the bow wave that lays it, to about a beam of white each side by
            // mid-length (a hull at speed sits in white water some three beams wide), and
            // meets the trail's width at the stern. It surges in and out and is thicker
            // and thinner along the hull (the surges stay with the water, so they run aft
            // along the hull; each side has its own). It stays continuous when the stern
            // swings out.
            let churn = smoothstep(3.0, 5.7, speed);
            let surge = wake_tiled_noise(flow * vec2<f32>(1.0 / 13.0, 1.0 / 6.0) + vec2<f32>(9.4, 1.7), vec2<i32>(70, 28));
            let shoulder = smoothstep(0.02 * hull_len, 0.1 * hull_len, xp) * (1.0 - smoothstep(0.2 * hull_len, 0.5 * hull_len, xp));
            let open = smoothstep(0.0, 0.45 * hull_len, xp);
            // Sideways motion reverses towards the stern. Water piles up
            // on the advancing side and draws away on the lee side.
            let sweep = motion.y * (1.0 - 2.0 * smoothstep(0.08, 0.97, xp / hull_len));
            let load_side = clamp(2.0 * sweep * sign(yh), -0.55, 0.55);
            let wide = beam * (0.26 + 0.68 * open + 0.27 * shoulder) * (0.55 + 0.9 * surge)
                * (0.75 + 0.5 * streak) * (1.0 + load_side);
            let reach = mix(wide, max(strip - hb, 0.3 * beam), smoothstep(0.85 * hull_len, 1.15 * hull_len, xp));
            let off = max(ay - hb, 0.0) * (1.0 + 0.3 * (pattern - 0.5) + 0.3 * (patches - 0.5));
            let rim = 1.0 - smoothstep(0.2 * reach, reach, off);
            // The crest peels away from the shoulder along the diverging
            // wave in hullwater::steady_terms. Leave a darker trough inboard.
            let behind = max(xp - 0.05 * hull_len, 0.0);
            let crest_y = 0.5 * beam + 0.36 * behind;
            let width = max(0.12 * beam + 0.045 * behind, 0.45);
            let cross_wave = (ay - crest_y + (surge - 0.5) * width) / width;
            let breaking = exp(-cross_wave * cross_wave) * shoulder * churn;
            let streams = smoothstep(0.22, 0.78, streak + 0.35 * (large - 0.5));
            let sheet = rim * (0.32 + 0.63 * streams + 0.22 * surge);
            dens = max(dens * mix(1.0, 0.55, churn), churn * sheet);
            dens = max(dens, breaking * (0.35 + 0.65 * streams));
            dens *= 1.0 + load_side * churn * 0.62;
            // Fade in behind the stem's waterline point (the wake's bow is the hull's
            // foremost point; the stem meets the water a little aft of it) and out past
            // the stern, under the trail of the same width.
            dens *= smoothstep(0.0, max(0.03 * hull_len, 0.8), xh)
                * (1.0 - smoothstep(1.0 * hull_len, 1.3 * hull_len, xh));
            let band = 0.85 * min(c.z * dens, 1.6);
            out.foam = max(out.foam, band);
            out.aerated = max(out.aerated, 0.3 * min(c.z * dens, 1.0));
            // (The band moves with the hull over foam just laid: no drift yet.)
            out.weight += band;
            out.layers += band * mask;
            // Calm water beside the hull, out to about a beam past its band of foam (the
            // hull's lee and the water it pushes aside smooth the ripples): glossy.
            let lee = (1.0 - smoothstep(strip + 0.5 * beam, strip + 1.5 * beam + 4.0, ay))
                * smoothstep(-0.02 * hull_len, 0.05 * hull_len, xh)
                * (1.0 - smoothstep(1.0 * hull_len, 1.4 * hull_len, xh));
            out.slick = max(out.slick, lee * smoothstep(0.5, 3.0, speed));
        }
        // Foam trail along the stern positions.
        let first = u32(d.x);
        let n = u32(c.w);
        // The trail's chunks (wake::CHUNK_SEGMENTS segments each, their bounding circles
        // and largest half widths): a chunk out of the foam's reach is skipped, and the
        // whole trail when none is in reach (it adds nothing there). The foam ends where
        // `rel` = distance × ragged / half width passes `cut` (1.1 for a hull's trail, 2
        // for the others); `ragged` (below) is at least `r_lo` (the trail's noises are
        // 0 … 1).
        let ch0 = u32(e.y);
        let chn = u32(e.z);
        var r_lo = 1.0 + 0.4 * (pattern - 0.5) + 0.7 * (patches - 0.5);
        var cut = 2.0;
        var trail_p = p;
        if kind == 0u {
            // Fresh churn meets the displaced hull wash at the stern.
            // Release it to travel with the waves over the first hull length.
            let from_stern = length(qh + fwd * hull_len);
            trail_p = mix(hp, p, smoothstep(0.15, 1.0, from_stern / max(hull_len, 1.0)));
            r_lo = 0.775 + 0.05 * (pattern - 0.5) + 0.1 * (patches - 0.5);
            cut = 1.1;
        } else if kind == 3u {
            r_lo = 1.0;
        }
        var in_reach = false;
        for (var k = 0u; k < chn; k++) {
            let ch = wakes.chunks[ch0 + k];
            // (A chunk with the calm band alone adds no foam: the lingering foam's sources
            // skip it.)
            if hull_only && ch.w < 0.0 {
                continue;
            }
            let hw = select(abs(ch.w), max(abs(ch.w), 0.6 * footprint), kind == 3u);
            if r_lo <= 0.0 || (distance(trail_p, ch.xy) - ch.z) * r_lo < 1.01 * cut * hw {
                in_reach = true;
                break;
            }
        }
        if !in_reach {
            continue;
        }
        var best = 0.0;
        var core = 0.0;
        // The calm band behind a surface hull's foam (wake::CalmBand), as wide as the trail.
        var calm = 0.0;
        // The trail's own frame at this point: the nearest segment's world-fixed coordinate
        // along the curve and the signed distance across it, so the streaks follow the
        // curve (laid along the hull's heading they ran across an arc, and swam as the
        // hull turned) and stay with the water as the hull runs on.
        // (A chunk whose circle is no nearer than the nearest segment so far cannot hold a
        // nearer one.)
        var near = 1e9;
        var near_width = 1.0;
        var uv = vec2<f32>(0.0);
        var near_drift = 0.0;
        for (var k = 0u; k < chn; k++) {
            let ch = wakes.chunks[ch0 + k];
            if (hull_only && ch.w < 0.0) || distance(trail_p, ch.xy) - ch.z >= near {
                continue;
            }
            let s0 = first + k * WAKE_CHUNK_SEGMENTS;
            let s1 = min(s0 + WAKE_CHUNK_SEGMENTS, first + n - 1u);
            for (var i = s0; i < s1; i++) {
                let p0 = wakes.points[i];
                let p1 = wakes.points[i + 1u];
                let ab = p1.xy - p0.xy;
                let t = clamp(dot(trail_p - p0.xy, ab) / max(dot(ab, ab), 1e-6), 0.0, 1.0);
                let off = trail_p - (p0.xy + ab * t);
                let dist = length(off);
                if dist < near {
                    near = dist;
                    near_width = max(mix(p0.z, p1.z, t), 0.1);
                    uv = vec2<f32>(
                        mix(wake_along(i), wake_along(i + 1u), t),
                        sign(ab.x * off.y - ab.y * off.x) * dist,
                    );
                    near_drift = mix(wake_drift(i), wake_drift(i + 1u), t);
                }
            }
        }
        // Large patches along the trail (tens of metres long, a few across): the churned
        // water is thicker and thinner in places.
        let trail_large = wake_value_noise(uv * vec2<f32>(1.0 / 32.0, 1.0 / 6.0) + vec2<f32>(7.1, 2.9));
        // Bend the strands across the trail with the same eddies that shape
        // its edges. Fade their contrast where pixels span several strands.
        let strand_uv = vec2<f32>(0.38 * uv.x, uv.y + 1.8 * (trail_large - 0.5) + 2.0 * (patches - 0.5));
        let resolved = 1.0 - smoothstep(0.5, 2.0, footprint);
        let trail_streak = mix(0.5, wake_streaks_at(strand_uv), resolved);
        // Ragged, meandering edges from the streaks, the foam pattern and the large patches
        // (a hull's trail: gently, its edges feathered rather than torn).
        var ragged = 1.0 + 0.4 * (pattern - 0.5) + 0.7 * (patches - 0.5);
        if kind == 0u {
            ragged = 1.0 + 0.25 * (trail_streak - 0.5) + 0.05 * (pattern - 0.5) + 0.1 * (patches - 0.5)
                + 0.2 * (trail_large - 0.5);
        }
        // The trail starts at the stern: nothing ahead of the bow on the track (a track
        // given in the wrong order or direction must not draw a band there).
        let gate = max(
            smoothstep(-0.1 * hull_len, 0.1 * hull_len, xh),
            smoothstep(1.5 * beam, 4.0 * beam, abs(yh)),
        );
        // (Chunks out of reach at this pixel's `ragged` are skipped.)
        let r_cull = select(ragged, 1.0, kind == 3u);
        for (var k = 0u; k < chn; k++) {
            let ch = wakes.chunks[ch0 + k];
            let ch_hw = select(abs(ch.w), max(abs(ch.w), 0.6 * footprint), kind == 3u);
            if (hull_only && ch.w < 0.0) || (r_cull > 0.0 && (distance(trail_p, ch.xy) - ch.z) * r_cull >= 1.01 * cut * ch_hw) {
                continue;
            }
            let s0 = first + k * WAKE_CHUNK_SEGMENTS;
            let s1 = min(s0 + WAKE_CHUNK_SEGMENTS, first + n - 1u);
            for (var i = s0; i < s1; i++) {
                let p0 = wakes.points[i];
                let p1 = wakes.points[i + 1u];
                let ab = p1.xy - p0.xy;
                let t_raw = dot(trail_p - p0.xy, ab) / max(dot(ab, ab), 1e-6);
                let t = clamp(t_raw, 0.0, 1.0);
                let dist = distance(trail_p, p0.xy + ab * t);
                var hw = mix(p0.z, p1.z, t);
                // No round cap past the old end of the strip (the distance to a polyline is a
                // capsule there): beyond its last point it ends within a third of its half
                // width. (The cap at the stern lies under the hull and its band of foam, and
                // carries the white over the stern quarter.)
                var over = 0.0;
                if i + 2u == first + n {
                    over = max(t_raw - 1.0, 0.0);
                }
                let end_cap = 1.0 - smoothstep(0.0, 0.33 * hw, over * length(ab));
                var cover = 1.0;
                if kind == 3u {
                    // A torpedo's surface strip: a line thinner than a pixel is widened to
                    // about a pixel and dimmed by as much (no flicker, no gaps).
                    let wide = max(hw, 0.6 * footprint);
                    cover = hw / wide;
                    hw = wide;
                    ragged = 1.0;
                }
                let rel = dist * ragged / hw;
                if rel < 2.0 {
                    let intensity = mix(p0.w, p1.w, t) * gate * end_cap;
                    if kind == 3u {
                        best = max(best, intensity * cover * (1.0 - smoothstep(0.5, 1.0, rel)));
                    } else if kind == 0u {
                        // The strip: evenly dense across, soft at its edges (as the band
                        // along the hull).
                        let across = 1.0 - smoothstep(WAKE_STRIP_EDGE, 1.0, rel);
                        best = max(best, intensity * across);
                        calm = max(calm, mix(wake_calm(i), wake_calm(i + 1u), t) * gate * end_cap * across);
                    } else {
                        best = max(best, intensity * exp(-2.5 * rel * rel));
                        core = max(core, intensity * exp(-14.0 * rel * rel));
                    }
                }
            }
        }
        var trail_foam = 0.0;
        if kind == 3u {
            // A torpedo's surface strip: a thin white line.
            trail_foam = best;
            out.foam = max(out.foam, best);
            out.aerated = max(out.aerated, 0.3 * best);
            out.slick = max(out.slick, min(best * 2.0, 1.0));
        } else if kind == 2u {
            // Bubble track: a white line, little aerated water around it.
            trail_foam = best + 0.5 * core;
            out.foam = max(out.foam, best + 0.5 * core);
            out.aerated = max(out.aerated, 0.4 * best);
            out.slick = max(out.slick, min(best * 2.0, 1.0));
        } else if kind == 0u {
            // A surface hull's white strip, fading over its time, then a broad pale band:
            // an even band of lace, a little thicker and thinner along long streaks and
            // large patches, as bright as the band along the hull (the flank
            // trail: evenly bright and finely textured along most of its length, fading
            // softly at its end).
            // New foam is a little denser, still a lace the water shows through like the
            // band along the hull (closed into a sheet it lay as a flat pale slab with a
            // round end at the stern). As the recorded intensity falls, gaps open first
            // between strands and then across eddies.
            let churn = smoothstep(0.65, 1.15, best);
            let strand = smoothstep(0.2, 0.8, trail_streak) - 0.5;
            let eddy = (trail_large - 0.5) * (1.0 - smoothstep(2.0, 7.0, footprint));
            // The screw wash mixes out into longer streaks. Keep both
            // shearing edges in the trail frame even on a tight curve.
            let astern = max(wake_along(first) - uv.x, 0.0);
            let young = exp(-astern / max(hull_len, 1.0));
            // The turbulent core spreads into two uneven shear lines.
            // Eddies open gaps in the older foam between them.
            let across = abs(uv.y / near_width + eddy * (0.36 - 0.22 * young));
            let shear = (across - mix(0.64, 0.42, young)) / (0.14 + 0.1 * young);
            let edges = exp(-shear * shear);
            let screws = exp(-12.0 * across * across) * young * young;
            let breakup = mix(1.0, 0.8, churn) * (1.04 * strand + 0.94 * eddy + 0.62 * (patches - 0.5));
            let density = 0.32 + 0.34 * young + 0.47 * edges + 0.52 * screws;
            trail_foam = WAKE_TRAIL_GAIN * min(best * density * max(0.04, 1.0 + breakup), 1.6);
            out.foam = max(out.foam, trail_foam);
            out.aerated = max(out.aerated, (0.19 + 0.17 * screws) * min(best, 1.0));
            out.slick = max(out.slick, min(best * 4.0, 1.0));
            out.calm = max(out.calm, calm);
        } else {
            // Submerged hull: pale aerated water and a smoother band, white only when strong.
            trail_foam = smoothstep(0.7, 1.8, 0.7 * best + 0.6 * core);
            out.foam = max(out.foam, trail_foam);
            out.aerated = max(out.aerated, min(best, 1.0));
            out.slick = max(out.slick, min(best * 3.0, 1.0));
        }
        out.weight += trail_foam;
        out.drift += trail_foam * near_drift;
        out.layers += trail_foam * mask;
    }
    return finish_wakes(out);
}

// Sea-surface patches of sinking ships at `p` (camera-relative x, z): foam and aerated
// water around a hull's waterline and where it went under, oil slicks. `pattern` is the
// foam texture value, `patches` the large-scale noise (ragged edges).
struct PatchSample {
    foam: f32,
    aerated: f32,
    oil: f32,
};

fn sample_patches(p: vec2<f32>, pattern: f32, patches: f32) -> PatchSample {
    var out = PatchSample(0.0, 0.0, 0.0);
    let count = min(u32(wakes.params.z), MAX_PATCHES);
    for (var i = 0u; i < count; i++) {
        let a = wakes.patches[2u * i];
        let b = wakes.patches[2u * i + 1u];
        let axis = a.zw;
        let side = vec2<f32>(-axis.y, axis.x);
        let q = p - a.xy;
        let local = vec2<f32>(dot(q, axis), dot(q, side));
        let kind = u32(b.z + 0.5);
        let strength = b.w;
        if kind == 2u {
            // Oil: a ragged ellipse, thicker in streaks.
            let e = length(local / max(b.xy, vec2<f32>(1.0)));
            let edge = e + 0.35 * (patches - 0.5) + 0.1 * (pattern - 0.5);
            let thick = 1.0 - smoothstep(0.6, 1.0, edge);
            out.oil = max(out.oil, strength * thick * (0.75 + 0.25 * patches));
        } else if kind == 3u {
            // A screw's boil: narrow turbulent water right behind the screw, stretched along
            // the way the ship goes (an ellipse of half length `b.x`, half width `b.y`),
            // filled, its edge soft and ragged; a little pale water just round it. (A disc
            // of the half length with a wide haze drew a pale cap, wider than the hull's
            // foam band, round the stern.)
            let e = length(local / max(b.xy, vec2<f32>(0.3)));
            let edge = e + 0.3 * (patches - 0.5) + 0.2 * (pattern - 0.5);
            let fill = strength * (1.0 - smoothstep(0.55, 1.0, edge));
            out.foam = max(out.foam, fill * (0.7 + 0.5 * pattern));
            out.aerated = max(out.aerated, strength * (1.0 - smoothstep(0.8, 1.5, edge)));
        } else {
            // Signed distance to the footprint (a box), or to the boil's disc.
            var d: f32;
            if kind == 0u {
                // A hull's waterplane: full amidships, pointed towards the ends (a
                // superellipse; about the distance in metres near the sides).
                let q = abs(local) / max(b.xy, vec2<f32>(0.5));
                d = (sqrt(pow(q.x, 3.0) + q.y * q.y) - 1.0) * b.y;
            } else {
                d = length(local) - b.x;
            }
            let w = 2.0 + 0.15 * b.y;
            let ragged = d + w * (0.8 * (patches - 0.5) + 0.4 * (pattern - 0.5));
            // A band of foam along the waterline (both sides of it: water washing over a
            // sinking deck), pale boiling water wider around it.
            // The tails end at a fixed distance: a tail that is merely small still lets the
            // foam pattern's brightest bits through (white cracks over the whole sea).
            let away = abs(ragged) / w;
            let ring = strength * exp(-away) * (1.0 - smoothstep(2.5, 4.0, away));
            out.foam = max(out.foam, 1.4 * ring);
            let inside = select(1.0, 0.35, ragged < 0.0);
            let haze = strength * inside * exp(-away / 3.0) * (1.0 - smoothstep(6.0, 9.0, away));
            out.aerated = max(out.aerated, haze);
        }
    }
    return out;
}

// Light from the frame's point lights (fires) reflected by the sea at `pos` with normal
// `n`, seen along `v`: a GGX glint of roughness `a2` per light (no shadows).
// Only the lights reaching `pos` with their glints (frame.wgsl `pl_mask`, grid 1).
fn fire_glint(pos: vec3<f32>, n: vec3<f32>, v: vec3<f32>, a2: f32, n_dot_v: f32) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    var mask = pl_mask(pos, 1u);
    loop {
        let i = pl_next(&mask);
        if i >= MAX_SHIP_LIGHTS {
            break;
        }
        let lp = frame.point_lights.lights[2u * i];
        let to = lp.xyz - pos;
        let raw_d2 = dot(to, to);
        let d2 = max(raw_d2, 1.0);
        let l = to * inverseSqrt(d2);
        let e = frame.point_lights.lights[2u * i + 1u].rgb / d2 * pl_window(i, raw_d2, true);
        sum += glint_of(n, v, l, a2, n_dot_v, e) + ocean.look[0].rgb / PI * e * max(l.y, 0.0);
    }
    return sum;
}

// The surface seen from under water along `ray` (unit, from the camera) at `dist` metres:
// inside Snell's window the sky and sun refracted through the waves, outside it total
// internal reflection of the water below; then the water between the camera and the
// surface (documentation/rendering/under-water/surfaces-and-caustics.md, "The surface from below").
// Cosine of the critical angle for WATER_IOR. Only a narrow range
// of ripple slopes straddles the boundary of Snell's window.
const UNDERSIDE_WINDOW_COS: f32 = 0.6657;

// Direct sunlight travels from the air into the water. Measure angular
// error on the water side, where refraction remains well conditioned even
// for a grazing sun. The derivative of the transmitted angle with respect
// to facet tilt converts slope variance into angular variance.
fn underside_sun(ray: vec3<f32>, facet: vec3<f32>, variance: f32, dist: f32) -> vec3<f32> {
    let l = frame.sun_dir.xyz;
    let air = dot(l, facet);
    if l.y <= 0.0 || air <= 0.0 {
        return vec3<f32>(0.0);
    }
    let beam = -refract(-l, facet, 1.0 / WATER_IOR);
    let water = dot(beam, facet);
    let bend = 1.0 - air / (WATER_IOR * water);
    let d = beam - ray;
    let d2 = dot(d, d);
    // A compact core on the resolved facets, then a soft forward-scattering
    // shoulder. Spread both over more solid angle with distance, preserving
    // their integrals. Avoid a hard radiance clamp across the solar image.
    let path = dist * luminance(water_extinction());
    let width = 0.00006 + variance * bend * bend + 0.000012 * dist + 0.021 * path * path;
    let skirt = width + 0.006 + 0.0003 * dist;
    let core = 0.011 * exp(-d2 / width) / width;
    let halo = 0.004 * exp(-d2 / skirt) / skirt;
    let weather = (1.0 - frame.weather.clouds.w) * (1.0 - frame.weather.precip.y);
    return frame.sun_color.rgb * (core + halo) * water_transmission(air, water)
        * weather * smoothstep(0.0, 0.04, l.y);
}

// Brightness of the wake's foam seen from below against the diffuse light on the surface
// (fitted: the wake overhead about 1.6 times as bright as the water beside it,
// a pale grey-blue).
const UNDERSIDE_FOAM_GAIN: f32 = 1.0;
// Share of the lace's cover the wake shows from below (*our fit* to views
// from under a boat and a ship at speed: a mottled grey a little
// brighter than the surface beside it, not a sheet).
const UNDERSIDE_FOAM_COVER: f32 = 0.6;
// The wake from below is at most this many times as bright as the water beside it (tuned).
const UNDERSIDE_FOAM_OVER_WATER: f32 = 1.6;

// Foam seen from below (the wake's and the whitecaps'): a pale sheet of bubbles that sends
// down the light coming through the surface, in the data's ShipWakeUnderWaterColor
// (wakes.foam[5], written with or without wakes; its brightness as the window's sky,
// documentation/rendering/effects/wake-foam-trail.md, "Foam from below"). `foam` its cover
// (0 … 1).
fn underside(ray: vec3<f32>, dist: f32, n_up: vec3<f32>, detail: vec2<f32>,
             unresolved: f32, spread: f32, foam: f32) -> vec3<f32> {
    // Restore the short waves for the direct beam. Keep some of their
    // motion in the sky and mirror, easing it out across larger pixels.
    let slope = vec3<f32>(detail.x, 0.0, detail.y);
    let facet = normalize(n_up - slope);
    let normal = normalize(n_up - slope * 0.55);
    let n = normalize(-normal + ray * min(dot(ray, normal) - 0.01, 0.0));
    let reflected = reflect(ray, n);
    let r = normalize(vec3<f32>(reflected.x, min(reflected.y, -0.02), reflected.z));
    let reach = min(dist, dist * max(ray.y, 0.0) / UNDERSIDE_WINDOW_COS);
    let glow = water_glow(r);
    let kd = luminance(water_kd());
    let below = glow * exp(-kd * reach);
    let l = frame.sun_dir.xyz;
    let open_sun = wx_cloud_shadow(frame.camera_pos.xyz + ray * dist, l);
    let variance = clamp(unresolved + 0.2 * ocean.micro.x + spread * spread / 6.0, 0.0, 1.0);

    // Integrate a small band of slopes across the critical angle. The
    // fraction transmitting sky goes to zero continuously. Use the centre
    // of the transmitting part for Snell's law, away from its singularity.
    let cosine = clamp(dot(ray, -n), 0.0, 1.0);
    let band = clamp(0.65 * sqrt(variance), 0.012, 0.12);
    let visible = smoothstep(-band, band, cosine - UNDERSIDE_WINDOW_COS);
    var color = below;
    var behind = glow;
    if visible > 0.0 {
        let water = max(cosine, 0.5 * (cosine + band + UNDERSIDE_WINDOW_COS));
        let air = sqrt(max(1.0 - WATER_IOR * WATER_IOR * (1.0 - water * water), 0.0));
        let t = ray * WATER_IOR + n * (WATER_IOR * cosine - air);
        let sky_dir = normalize(vec3<f32>(t.x, max(t.y, 0.001), t.z));
        let sky = sky_from_below(sky_dir, 0.55 * sqrt(variance) + spread);
        let sun = underside_sun(ray, facet, variance, dist) * open_sun;
        let through = visible * water_transmission(air, water);
        let window = (sky * through + sun * visible) * water_light(dist);
        color = below * (1.0 - through) + window;
        behind = glow * (1.0 - through) + window;
    }
    if foam > 0.0 {
        let e = frame.sun_color.rgb * max(l.y, 0.0) * open_sun + PI * frame.sky_color.rgb;
        let lit = wakes.foam[5].rgb * UNDERSIDE_FOAM_GAIN * e / PI * water_light(dist);
        // Foam only lightens the water behind it, in that water's hue: the lit foam's colour
        // through tens of metres of water lost its red and read as saturated blue blotches
        // over rough seas. Its brightness against the water's at the surface, from 1 (as
        // bright) to at most UNDERSIDE_FOAM_OVER_WATER (a set whose under-water wake colour
        // is near white drew white blotches overhead). The foam's own light fades over the
        // view ray, so what it adds is gone some tens of metres down or along.
        let water_l = max(luminance(behind), 1e-6);
        let gain = clamp(luminance(lit) / water_l, 1.0, UNDERSIDE_FOAM_OVER_WATER);
        color += behind * (gain - 1.0) * foam;
    }
    // The game's fog tables specify visibility but no spectral attenuation
    // for the downwelling image. Scatter its contrast into the same far
    // water as the hull and background, progressively losing red first.
    // The optical model already attenuates the transmitted light above.
    if kd <= 0.0 {
        let path = dist * luminance(water_extinction());
        let direct = exp(-vec3<f32>(6.5, 2.7, 2.1) * path - 3.0 * path * path)
            * (1.0 - water_fade(dist));
        return water_stored(mix(water_far(ray), color, direct));
    }
    let lost = 0.6 * max(kd - luminance(water_extinction()), 0.0);
    return water_fog(color * exp(-lost * max(reach - WATER_RISE_DEPTH, 0.0)), ray, dist);
}

// The whitecaps' fold at reference point `p` (x: in foam ramps round the threshold, 0.5 at
// it) and the foam level of the fold with its halo (y: before the pattern, 0 … 1+).
// Foam ramps in over ocean.micro.w around the threshold ocean.micro.y (both set on the CPU
// so whitecaps cover the measured fraction of the sea for the wind).
fn whitecap_folds(p: vec2<f32>, footprint: f32) -> vec2<f32> {
    let ramp = max(ocean.micro.w, 1e-4);
    let fold = (ocean.micro.y - foam_jacobian_at(p, footprint, 0.0)) / ramp + 0.5;
    // The fold blurred (read coarser at the same point): the foam of a breaking crest lies
    // in a soft halo round it.
    let halo = foam_jacobian_at(p, footprint, WHITECAP_HALO_BIAS);
    let halo_fold = (ocean.micro.y - halo) / ramp + 0.5;
    return vec2<f32>(fold, max(fold, WHITECAP_HALO_WEIGHT * halo_fold));
}

// The foam history at reference point `p`: x the level kept, y the kept level minus the
// folds' own (> 0 where foam lingers after a crest, < 0 where it is still building), faded
// to 0 towards the map's edge; (0, 0) outside it or without a history.
fn foam_lag(p: vec2<f32>) -> vec2<f32> {
    let inv = ocean.whitecap[1].w;
    if inv <= 0.0 {
        return vec2<f32>(0.0);
    }
    let uv = (p - ocean.whitecap[1].yz) * inv;
    let edge = min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y));
    if edge <= 0.0 {
        return vec2<f32>(0.0);
    }
    let h = textureSampleLevel(foam_history_tex, ocean_samp, uv, 0.0).xy;
    return vec2<f32>(h.x, (h.x - h.y) * smoothstep(0.0, 0.1, edge));
}

// The lingering foam at reference point `p`: what crests, hull wakes, splashes and
// sinkings left there and is no longer foam now, faded towards the map's edge (0 outside
// it, or when off). The whitecaps' share counts only as far as it is more than the
// lingering share of the level the history holds now (x: the folds' own where the data's
// foam does not linger): none on a crest, growing as its foam fades.
fn lingering_foam(p: vec2<f32>) -> f32 {
    let inv = ocean.whitecap[2].z;
    if inv <= 0.0 {
        return 0.0;
    }
    let corner = ocean.whitecap[2].xy;
    let uv = (p - corner - ocean.whitecap[3].xy) * inv;
    let edge = min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y));
    if edge <= 0.0 {
        return 0.0;
    }
    let h = textureSampleLevel(foam_history_tex, ocean_samp, uv, 0.0).zw;
    let kept = textureSampleLevel(foam_history_tex, ocean_samp, (p - corner) * inv, 0.0).x;
    let caps = max(h.x - ocean.whitecap[2].w * whitecap_cover_of(kept), 0.0);
    return max(caps, h.y) * smoothstep(0.0, 0.1, edge);
}

// The share of the sea a whitecap level covers (`whitecaps`' soft edge, before the pattern):
// the folds' level ramps up through the threshold, only its upper part shows as foam.
fn whitecap_cover_of(level: f32) -> f32 {
    return smoothstep(0.25, 0.95, level);
}

// The foam of hull wakes, the hulls' map and the sinking ships' patches, and the splashes,
// at reference point `p` (camera-relative): what feeds the lingering foam's w (0 … 1).
fn lingering_sources(p: vec2<f32>, footprint: f32) -> f32 {
    var f = 0.0;
    if wakes.params.x > 0.5 {
        f = sample_wakes(p, p, footprint, 0.5, 0.5, true).foam;
    }
    if hull_map_count() > 0u {
        f = max(f, WAKE_STRIP_ALONGSIDE * hull_map_at(p, 0.0).y);
    }
    if wakes.params.z > 0.5 {
        f = max(f, sample_patches(p, 0.5, 0.5).foam);
    }
    let count = min(u32(foam_history.counts.x), MAX_FOAM_SOURCES);
    for (var i = 0u; i < count; i++) {
        let s = foam_history.sources[i];
        let q = p - s.xy;
        let r = max(s.z, 0.1);
        if dot(q, q) > r * r {
            continue;
        }
        // A ragged disc: denser in its middle, its edge torn by noise fixed to the splash.
        let ragged = length(q) / r + 0.3 * (wake_value_noise(q / 4.0) - 0.5);
        f = max(f, s.w * (1.0 - smoothstep(0.55, 1.0, ragged)));
    }
    return clamp(f, 0.0, 1.0);
}

// One step of the foam history (src/pass/ocean/foam_history.rs): each texel's level moves
// towards the folds' foam there (`whitecap_folds`, read at the texel's size) by at most the
// step's rise or fall; a texel new to the map (or a fresh start) takes the folds' level.
// The lingering foam (z, w; src/pass/ocean/linger.rs) keeps its share of the step before,
// shifted with the water's drift, at least the share of its sources now; a fresh start
// starts it empty and feeds it from the next step on.
@compute @workgroup_size(8, 8)
fn foam_history_step(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = u32(foam_history.corner.w);
    if id.x >= n || id.y >= n {
        return;
    }
    let t = foam_history.corner.z;
    let p = foam_history.corner.xy + (vec2<f32>(id.xy) + 0.5) * t;
    let target_level = clamp(whitecap_folds(p, t).y, 0.0, 1.0);
    var level = target_level;
    let fresh = foam_history.flags.x > 0.5;
    if !fresh {
        let q = vec2<i32>(id.xy) + vec2<i32>(foam_history.step.xy);
        if all(q >= vec2<i32>(0)) && all(q < vec2<i32>(i32(n))) {
            let old = textureLoad(foam_history_prev, q, 0).x;
            level = clamp(target_level, old - foam_history.step.w, old + foam_history.step.z);
        }
    }
    var left_foam = vec2<f32>(0.0);
    if foam_history.flags.y > 0.5 && !fresh {
        let q = vec2<i32>(id.xy) + vec2<i32>(foam_history.linger.xy);
        if all(q >= vec2<i32>(0)) && all(q < vec2<i32>(i32(n))) {
            left_foam = textureLoad(foam_history_prev, q, 0).zw * foam_history.linger.zw;
        }
        // The water this texel holds now (moved by the drift from the grid's point).
        let pw = p + foam_history.flags.zw;
        left_foam = max(left_foam, vec2<f32>(
            foam_history.counts.y * whitecap_cover_of(level),
            foam_history.counts.z * lingering_sources(pw, t),
        ));
    }
    textureStore(foam_history_out, vec2<i32>(id.xy), vec4<f32>(level, target_level, left_foam));
}

// The whitecaps' cover at reference point `p` (x) and their foam pattern there (y): `crest`
// the height over the waves' (0 … 1), `steep` how steep the face is (0 … 1), `filtered` the
// share of the slopes the pixel no longer resolves, `n_y` the surface normal's y (the
// slope angle is its arc cosine). Drawn over the surface from above (`fs_main`) and from
// below (`underside`).
fn whitecaps(p: vec2<f32>, footprint: f32, crest: f32, steep: f32, filtered: f32, n_y: f32) -> vec2<f32> {
    let count = u32(ocean.params.x);
    // Dense where the fold is strong, lacy towards its edges.
    let folds = whitecap_folds(p, footprint);
    let fold = folds.x;
    let axis = ocean.wind.xy;
    // Dense in the core, broken up towards the soft edges (solid patches read as floating
    // sheets from above). The pattern fades to its mean 0.5 far away: there the cover is
    // about half, soft.
    var wpat = whitecap_pattern(p, footprint);
    // The data's foam frames (SeaFoam.TextureScale metres a tile, AnimationSpeed frames a
    // second) mixed into the pattern, stretched by the frames' own mean and spread.
    let tile = ocean.whitecap[0].w;
    if tile > 0.0 {
        let g = footprint * tile;
        let tex = foam_layer(p * tile, vec2<f32>(g, 0.0), vec2<f32>(0.0, g), ocean.whitecap[1].x);
        let z = (tex - wakes.foam[5].w) / max(wakes.foam[0].x, 0.02);
        wpat = mix(wpat, clamp(0.5 + 0.25 * z, 0.0, 1.0), WHITECAP_TEXTURE_WEIGHT);
    }
    // The foam's rise and fade (the data's SeaFoam speeds, `foam_lag`): less where it is
    // still building, at least the level kept where a crest has passed.
    let lag = foam_lag(p);
    let kept = max(folds.y + min(lag.y, 0.0), mix(-1.0, lag.x, smoothstep(0.0, 0.1, lag.y)));
    // The edge moved by the pattern (no straight texel edges), so small soft patches.
    let local = clamp(kept + WHITECAP_EDGE_NOISE * (wpat - 0.5), 0.0, 1.0);
    // No foam at all where the surface is not folding: the brightest bits of the pattern
    // used to survive everywhere as small white cracks.
    // Soft-edged patches, denser towards the fold's core, mottled throughout by the
    // pattern (thin, translucent foam between thicker lumps).
    // Let compressed water spill farther down high crests, but leave gaps
    // in the troughs. Keep both the fold gate and the far coverage intact.
    let breaking = smoothstep(0.15, 0.9, crest);
    let lip = local * (1.0 - local) * (breaking - 0.35);
    let cover = smoothstep(0.25, 0.95, local + lip);
    let grain = smoothstep(0.3, 0.7, wpat + 0.16 * (local - 0.5));
    var lacy = cover * mix(0.12, 1.0, grain);
    // Foam builds on the wave faces steeper than SeaFoam.IncreaseAngleMin, fully from
    // IncreaseAngleMax (the data's `UseSlope`).
    if ocean.whitecap[0].x > 0.5 {
        let tilt = acos(clamp(n_y, 0.0, 1.0));
        let span = max(ocean.whitecap[0].z - ocean.whitecap[0].y, 1e-4);
        let build = clamp((tilt - ocean.whitecap[0].y) / span, 0.0, 1.0);
        lacy *= build * build * (3.0 - 2.0 * build);
    }
    // High winds: foam streaks along the wind over the wave faces round the whitecaps.
    if ocean.wind.z > 0.0 {
        let reach = clamp(fold / STREAK_REACH + 1.0, 0.0, 1.0);
        let streak = smoothstep(0.58, 0.8, streak_noise(p, axis, footprint));
        // A steep, compressed crest sheds a torn veil down the face.
        // It collapses with the wave even if wind stays high.
        let spill = steep * breaking * smoothstep(-1.5, 0.55, fold);
        let torn = smoothstep(0.27, 0.74, wpat + 0.18 * streak);
        // Thin out windrows below the crest. Resolve smaller holes near
        // the eye, returning to the mean where the pixel spans a cell.
        let flecks = foam_octave(count - 1u, 128, p, footprint);
        let gaps = smoothstep(0.25, 0.75, flecks + 0.45 * (wpat - 0.5));
        let windrow = reach * streak * (0.25 + 0.45 * breaking);
        lacy = max(lacy, ocean.wind.z * max(windrow, spill * torn));
        lacy *= 1.0 + ocean.wind.z * (gaps - 0.5);
        // Near the eye a gale's foam is torn into a lace of the data's foam frames, two
        // sizes across each other (soft blots as wide as the fold's texels otherwise).
        let near = 1.0 - smoothstep(0.03, 0.25, footprint);
        if tile > 0.0 && near > 0.0 {
            let fine = tile * GALE_LACE_TILES;
            let q = vec2<f32>(p.x * fine.x - p.y * fine.y, p.x * fine.y + p.y * fine.x);
            let gq = length(fine) * footprint;
            let a = foam_layer(q, vec2<f32>(gq, 0.0), vec2<f32>(0.0, gq), ocean.whitecap[1].x);
            let z = (a - wakes.foam[5].w) / max(wakes.foam[0].x, 0.02);
            let hole = smoothstep(-0.9, 0.7, z + 2.4 * (local - 0.45));
            lacy *= mix(1.0, hole, near * ocean.wind.z);
        }
    }
    // Far away the mean cover: the whitecaps' coverage, more with their halo and streaks.
    let far_cover = ocean.micro.z * (1.2 + 2.0 * ocean.wind.z);
    let foam = clamp(mix(lacy, far_cover, filtered) * ocean.surface.z, 0.0, 1.0);
    return vec2<f32>(foam, wpat);
}

// How far the sea shows as a gale's (0 ... 1): the foam streaks' share of the wind, or a
// share of the rain in lighter winds, under an overcast deck, by day (the night's sea keeps
// its own fit).
fn gale_share(sun_y: f32) -> f32 {
    if !wx_on() {
        return 0.0;
    }
    let deck = clamp(frame.weather.clouds.x * frame.weather.clouds.w, 0.0, 1.0);
    let rough = max(ocean.wind.z, GALE_RAIN * frame.weather.precip.y);
    return rough * deck * smoothstep(-0.05, 0.15, sun_y);
}

// Distance (m) from the mirrored eye to what the reflection picture shows at `uv` along the
// mirrored ray `dir` (unit), or a negative value where it shows nothing.
fn reflection_distance(uv: vec2<f32>, dir: vec3<f32>) -> f32 {
    let last = vec2<i32>(reflection.size.xy) - vec2<i32>(1);
    let px = clamp(vec2<i32>(uv * reflection.size.xy), vec2<i32>(0), last);
    let depth = textureLoad(reflection_depth, px, 0);
    if depth <= 0.0 {
        return -1.0;
    }
    let view_depth = reflection.params.z / (depth + reflection.params.y);
    return view_depth / max(dot(dir, reflection.forward.xyz), 1e-3);
}

// The reflected sky `behind` along the upward ray `dir` with the data's cloud banks in
// front (the mirrored banks' picture where `dir` projects into it, lit as the sky pass
// lights them, weather.wgsl `wx_banks_over`); fades out over the picture's outer 2 % as
// the reflected objects do (rays turned off the screen keep the bare sky).
fn reflected_banks(behind: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    if sea_banks.on.x < 0.5 {
        return behind;
    }
    let q = sea_banks.view_proj * vec4<f32>(dir, 0.0);
    if q.w <= 1e-4 {
        return behind;
    }
    let ndc = q.xy / q.w;
    let uv = vec2<f32>(0.5 + 0.5 * ndc.x, 0.5 - 0.5 * ndc.y);
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    let keep = clamp(edge / 0.02, 0.0, 1.0);
    if keep <= 0.0 {
        return behind;
    }
    let b = textureSampleLevel(sea_bank_tex, sea_bank_samp, uv, 0.0) * keep;
    return wx_banks_over(behind, b, dir, wx_deck_point(dir).z);
}

// How far (m) before the water an object may stand and still be mirrored in it: the waves
// lift the surface over the mean level the picture is mirrored at (*our choice*).
const REFLECTION_BEHIND: f32 = 1.0;

// The objects the sea reflects at surface point `p` (local) along the reflected ray `r`
// (unit, from the shading normal), seen at screen position `frag` (px): the reflection
// pass's picture read where the ray meets them (planar reflection, distorted by the
// waves: the point `p + r d` projected into the mirrored view, `d` the distance from the
// surface to the object seen in a flat sea), lit along that path by the air (aerial
// perspective and the weather's fog; the camera's side of the path is the sea's own).
// Premultiplied by its cover (alpha); zero where the ray leaves the picture.
fn reflected_objects(p: vec3<f32>, r: vec3<f32>, frag: vec2<f32>) -> vec4<f32> {
    let eye = reflection.eye.xyz;
    let to_p = p - eye;
    let eye_p = length(to_p);
    // The flat sea's reflection of this pixel: the same screen position in the picture.
    let uv0 = frag / reflection.size.zw;
    let total0 = reflection_distance(uv0, to_p / eye_p);
    var d = reflection.params.w;
    if total0 > 0.0 {
        d = clamp(total0 - eye_p, 0.0, reflection.params.w);
    }
    // Aimed at that distance, then once more at the distance of what was found there: a ray
    // aimed far past a near hull read it where it never passes.
    var uv = uv0;
    var dist = d;
    for (var step = 0; step < 2; step++) {
        // (The mirrored view's matrix mirrors the point itself.)
        let aim = p + r * dist;
        let q = reflection.view_proj * vec4<f32>(aim, 1.0);
        if q.w <= 1e-4 {
            return vec4<f32>(0.0);
        }
        let ndc = q.xy / q.w;
        uv = vec2<f32>(0.5 + 0.5 * ndc.x, 0.5 - 0.5 * ndc.y);
        let total = reflection_distance(uv, normalize(aim - eye));
        if total <= 0.0 {
            // Nothing there (or only the picture's soft edge).
            break;
        }
        // An object nearer than the water itself stands in front of it, not in it: the
        // water behind a boat does not mirror the boat.
        if total < eye_p - REFLECTION_BEHIND {
            return vec4<f32>(0.0);
        }
        dist = clamp(total - eye_p, 0.0, reflection.params.w);
    }
    // Fade out over the picture's outer 2 % (the ray leaves the screen: the sky probe).
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    let keep = clamp(edge / 0.02, 0.0, 1.0);
    if keep <= 0.0 {
        return vec4<f32>(0.0);
    }
    let c = textureSampleLevel(reflection_tex, reflection_samp, uv, 0.0);
    if c.a <= 1e-3 {
        return vec4<f32>(0.0);
    }
    // The air between the surface and the object.
    var seen = c.rgb / c.a;
    if frame.sun_illuminance.w > 0.5 {
        let l = frame.sun_dir.xyz;
        let s = integrate_scattering(EARTH_RADIUS + MIN_ALTITUDE, r.y, l.y, dot(r, l), dist, AERIAL_STEPS);
        seen = seen * s.through + s.light * frame.sun_illuminance.rgb;
    }
    seen = wx_fog_ray(seen, r, dist);
    let a = c.a * keep;
    return vec4<f32>(seen * a, a);
}

// The filtered wave grids at one level of the sea (`SeaLevels`), amplitude applied.
struct FieldSample {
    // (Dx, h, Dz, dDx/dz).
    disp: vec4<f32>,
    // (dh/dx, dh/dz, dDx/dx, dDz/dz), the short ripples' and the middle cascade's slopes
    // weighted for the shading normal.
    der: vec4<f32>,
    // Slope variance the pixel does not resolve, and the cascades' whole.
    unresolved: f32,
    total: f32,
    // Slope variance of the smaller cascades moved from the normal into the glint.
    softened: f32,
    // The short ripples' slopes and slope variance (resolved and not).
    short_slopes: vec2<f32>,
    short_variance: f32,
    // Resolved slopes left out of the softer sky reflection.
    sun_detail: vec2<f32>,
};

// The wave grids of level `level` at reference point `p`, filtered over the pixel (the
// reference point's screen derivatives `dx`, `dy`; geometric mean `footprint`). Explicit
// gradients: the level, and so the texture coordinates' scale, changes between pixels.
fn sample_field(level: vec3<f32>, p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, footprint: f32, turn_mix: f32) -> FieldSample {
    let count = u32(ocean.params.x);
    let cells = ocean.params.y;
    let inv = 1.0 / level.y;
    // The normal is read NORMAL_BIAS levels coarser: gradients times 2^bias.
    let bias = exp2(NORMAL_BIAS);
    var f: FieldSample;
    for (var c = 0u; c < count; c++) {
        let uv = level_uv(c, level.x, inv, p);
        let scale = ocean.cascades[c].x * inv;
        let gx = dx * scale;
        let gy = dy * scale;
        let lod = log2(footprint * inv * ocean.cascades[c].x * cells);
        f.disp += textureSampleGrad(displacement_tex, ocean_samp, uv, c, gx, gy);
        var g = textureSampleGrad(derivatives_tex, ocean_samp, uv, c, gx * bias, gy * bias);
        let u_c = unresolved_variance(c, lod + NORMAL_BIAS);
        if count > 1u && c + 1u == count {
            // The short ripples: shaded from two copies of the patch (the second turned and
            // scaled, mixed by a large-scale noise with weights a^2 + b^2 = 1, so the slope
            // statistics stay), at a reduced weight; the rest of their resolved slope
            // variance widens the glint (ocean::DETAIL_WEIGHT).
            let t = ocean.look[3];
            let turn = mat2x2<f32>(t.z, t.w, -t.w, t.z);
            let s2_scale = DETAIL_SCALE * scale;
            let uv2 = (turn * p) * s2_scale + level_row(level.x, 2u).xy;
            let g2 = textureSampleGrad(
                derivatives_tex, ocean_samp, uv2, c,
                (turn * dx) * (s2_scale * bias), (turn * dy) * (s2_scale * bias),
            ).xy;
            // Slopes of the turned copy back in the world frame (R^T).
            let s2 = vec2<f32>(t.z * g2.x + t.w * g2.y, -t.w * g2.x + t.z * g2.y);
            let w = smoothstep(0.25, 0.75, turn_mix) * (0.5 * PI);
            let slope = cos(w) * g.xy + sin(w) * s2;
            let k = ocean.look[0].w;
            f.sun_detail += slope * (1.0 - k);
            g = vec4<f32>(slope * k, g.zw);
            let resolved = max(ocean.slope_variance[c * 4u + 3u].w - u_c, 0.0);
            f.softened += (1.0 - k * k) * resolved;
            f.short_slopes = g.xy;
            f.short_variance = (1.0 - k * k) * resolved + u_c;
        } else if count > 2u && c + 2u == count {
            // The middle cascade's short waves, softened less: the swells read broad.
            let k = ocean.look[2].w;
            f.sun_detail += g.xy * (1.0 - k);
            g = vec4<f32>(g.xy * k, g.zw);
            let resolved = max(ocean.slope_variance[c * 4u + 3u].w - u_c, 0.0);
            f.softened += (1.0 - k * k) * resolved;
        }
        f.der += g;
        f.unresolved += u_c;
        f.total += ocean.slope_variance[c * 4u + 3u].w;
    }
    // Heights by the amplitude; slopes and the Jacobian's terms by amplitude / length,
    // slope variances by its square.
    let a = level.z;
    let g = a * inv;
    f.disp = vec4<f32>(f.disp.xyz * a, f.disp.w * g);
    f.der *= g;
    f.short_slopes *= g;
    f.sun_detail *= g;
    f.unresolved *= g * g;
    f.total *= g * g;
    f.softened *= g * g;
    f.short_variance *= g * g;
    return f;
}

// A narrow strip against the actual cut of each nearby boat. Unlike the
// broad wake it persists at rest. Test the displaced position, including
// height, so that a crest in front of the boat does not acquire a stripe.
const BOAT_RIM_WIDTH: f32 = 0.85;
const BOAT_RIM_SLOPE: f32 = 0.10;
const BOAT_RIM_SHADE: f32 = 0.38;

// xy is outward, z the contact weight, w distance forward from midships.
fn boat_rim(p: vec3<f32>) -> vec4<f32> {
    var rim = vec4<f32>(0.0);
    for (var i = 0u; i < u32(frame.wet_params.y); i++) {
        let at = 5u * (u32(frame.wet_params.x) + i);
        let pose = frame.wet[at];
        let size = frame.wet[at + 1u];
        let delta = p.xz - pose.xy;
        let along = dot(delta, pose.zw);
        let outward = vec2<f32>(-pose.w, pose.z);
        let across = dot(delta, outward);
        let beyond = max(abs(along) - 0.5 * size.x, 0.0);
        if beyond > 1.0 || abs(across) > 0.5 * size.y + 1.0 {
            continue;
        }
        let section = boat_section(i, 0.5 - along / size.x, across);
        let gap = abs(abs(across) - section.y);
        let d = length(vec2<f32>(gap, beyond));
        let meets = 1.0 - smoothstep(0.12, 0.65, abs(p.y - section.x));
        let weight = (1.0 - smoothstep(0.0, BOAT_RIM_WIDTH, d)) * section.z * size.w * meets;
        if weight > rim.z {
            rim = vec4<f32>(outward * sign(across), weight, along);
        }
    }
    return rim;
}

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let count = u32(ocean.params.x);
    let cells = ocean.params.y;

    // Filtered grids (implicit derivatives: sample before any non-uniform branch).
    let footprint = sqrt(max(length(dpdx(in.ref_xz)) * length(dpdy(in.ref_xz)), 1e-12));
    // Large-scale blend between the smallest cascade and its turned copy (world-anchored,
    // tens of metres; tiles with the largest patch).
    let broad = tiled_noise(cascade_uv(0u, in.ref_xz), 40);
    // Break up uniform runs of ripples within each large patch.
    let turn_mix = broad + 0.4 * (foam_octave(0u, 128, in.ref_xz, footprint) - 0.5);
    // The sea by position: the field at one or two wave-length levels, heights and
    // displacements scaled by the amplitude, slopes by amplitude / length, slope variances
    // by its square (opensh_core::sea_scale::length_levels). Gradients given (the levels
    // change from pixel to pixel), so a second level is read only where it has weight.
    let ref_dx = dpdx(in.ref_xz);
    let ref_dy = dpdy(in.ref_xz);
    let levels = sea_levels(sea_scale_at(in.ref_xz));
    var field = sample_field(levels.first, in.ref_xz, ref_dx, ref_dy, footprint, turn_mix);
    if levels.second.z > 0.0 {
        let more = sample_field(levels.second, in.ref_xz, ref_dx, ref_dy, footprint, turn_mix);
        field.disp += more.disp;
        field.der += more.der;
        field.unresolved += more.unresolved;
        field.total += more.total;
        field.softened += more.softened;
        field.short_slopes += more.short_slopes;
        field.sun_detail += more.sun_detail;
        field.short_variance += more.short_variance;
    }
    let disp = field.disp;
    var der = field.der;
    let unresolved = field.unresolved;
    let total = field.total;
    // Slope variance of the smallest cascade's ripples moved from the normal into the glint.
    let softened = field.softened;
    // The short ripples' slopes and slope variance (resolved and not), for the calm water a
    // hull and its wake leave (`wake.slick`, below).
    let short_slopes = field.short_slopes;
    let short_variance = field.short_variance;
    // Share of the wave slopes this pixel no longer resolves (0 near, 1 far away).
    let filtered = clamp(unresolved / max(total, 1e-6), 0.0, 1.0);
    let small = max(count, 1u) - 1u;
    let mid = max(count, 2u) - 2u;
    // Wake foam pattern, tiling with the smallest cascade's patch (world-anchored): the
    // first layer of the animated foam (the others only where there is wake foam, below).
    let foam_patch_tiles = 1.0 / (ocean.cascades[small].x * WAKE_FOAM_TILE);
    let foam_repeats = max(1.0, round(foam_patch_tiles));
    let foam_base = cascade_uv(small, in.ref_xz);
    let foam_dbx = dpdx(foam_base);
    let foam_dby = dpdy(foam_base);
    var wake = WakeSample(vec2<f32>(0.0), 0.0, 0.0, 0.0, 0.0, 0.0, vec4<f32>(1.0), 0.0);
    let footprint_max = max(length(dpdx(in.ref_xz)), length(dpdy(in.ref_xz)));
    // (Still: the foam's drift is each wake's own, wake.drift, applied where there is wake
    // foam below.)
    let wake_pattern = foam_layer(
        foam_base * foam_repeats,
        foam_dbx * foam_repeats,
        foam_dby * foam_repeats,
        wakes.foam[1].x,
    );
    // (the texture's mips soften the lace first; its mean takes over once the grain,
    // about a sixteenth of the tile, is below the pixel)
    let wake_far = smoothstep(1.0, 4.0, footprint_max * 16.0 / WAKE_FOAM_TILE);
    var wake_patches = 0.5;
    if wakes.params.x > 0.5 {
        // Large patches of thicker and thinner foam (tens of metres).
        wake_patches = foam_octave(mid, 6, in.ref_xz, footprint);
        wake = sample_wakes(in.ref_xz, in.rel.xz, footprint_max, wake_pattern, wake_patches, false);
        // Fainter with the camera's distance, thin foam first (WAKE_FADE_RANGE).
        let fade = WAKE_FADE_DEPTH * smoothstep(WAKE_FADE_RANGE.x, WAKE_FADE_RANGE.y, length(in.rel));
        wake.foam = max(wake.foam - fade, 0.0);
        der.x += wake.slope.x;
        der.y += wake.slope.y;
    }
    // Hulls in the water: the slopes of their waves (central differences over a texel of
    // the level the mesh draws here, so the shading follows the drawn surface), their
    // white and aerated water (full detail), from every hull map.
    var contact = 0.0;
    if hull_map_count() > 0u {
        let hm = hull_map_at(in.rel.xz, 0.0);
        contact = hm.w;
        let slope = hull_map_slope(in.rel.xz, grid_spacing(in.ref_xz));
        der.x += slope.x;
        der.y += slope.y;
        // The contact map already fades with speed, submergence and distance
        // from the hull. Break up the strip as individual crests reach it.
        let runup = contact * sqrt(ocean.wind.z) * smoothstep(0.0, 1.5, disp.y / max(ocean.surface.w, 0.05));
        let strip = WAKE_STRIP_ALONGSIDE * hm.y + HULL_RUNUP_FOAM * runup;
        wake.foam = max(wake.foam, min(strip, 1.0));
        wake.aerated = max(wake.aerated, hm.z);
    }

    var sea_patch = PatchSample(0.0, 0.0, 0.0);
    if wakes.params.z > 0.5 {
        let big = foam_octave(mid, 6, in.ref_xz, footprint);
        sea_patch = sample_patches(in.ref_xz, wake_pattern, big);
        wake.foam = max(wake.foam, sea_patch.foam);
        wake.aerated = max(wake.aerated, sea_patch.aerated);
        // Oil damps the ripples (smoother) and the foam.
        wake.slick = max(wake.slick, sea_patch.oil);
        wake.foam *= 1.0 - 0.8 * sea_patch.oil;
        wake.aerated *= 1.0 - sea_patch.oil;
    }
    // The lingering foam (documentation/rendering/ocean/lingering-foam.md): what crests,
    // wakes, splashes and sinkings left on the water, drawn as the wakes' lace where it is
    // more than the foam here now, fainter with the camera's distance as the wakes' foam.
    if ocean.whitecap[2].z > 0.0 {
        let left_foam = lingering_foam(in.ref_xz)
            - WAKE_FADE_DEPTH * smoothstep(WAKE_FADE_RANGE.x, WAKE_FADE_RANGE.y, length(in.rel));
        wake.foam = max(wake.foam, left_foam * (1.0 - 0.8 * sea_patch.oil));
    }

    // Calm water beside a moving hull and along its wake (`wake.slick`): the hull and its
    // turbulence damp the short ripples, so the water there is smoother and mirrors the sky
    // more evenly (glossy), the long waves unchanged (at 16–17 kn, overcast: the water
    // beside the hull silvery with the reflected sky).
    // The calm band past the foam, from above the water only (from below its smoother
    // surface would show through the water's fog).
    let glassy = max(wake.slick, select(wake.calm, 0.0, eye_underwater(in.rel / max(length(in.rel), 1e-3))));
    let calm = WAKE_CALM_DAMP * glassy;
    der.x -= calm * short_slopes.x;
    der.y -= calm * short_slopes.y;
    let calm_variance = calm * short_variance;

    // Raindrop rings near the camera (anchored to the world, frame.anchor.zw).
    let ripples = wx_rain_ripples(frame.camera_pos.xz + in.rel.xz + frame.anchor.zw, length(in.rel));
    der.x += ripples.x;
    der.y += ripples.y;

    // How fast the shading normal turns across the pixel (screen derivatives here, in
    // uniform control flow): the reflected rays spread over about twice that angle.
    let n_screen = normalize(vec3<f32>(-der.x, 1.0, -der.y));
    let normal_spread = max(length(dpdx(n_screen)), length(dpdy(n_screen)));
    let detail = field.sun_detail * (1.0 - calm);
    let sun_normal = normalize(n_screen - vec3<f32>(detail.x, 0.0, detail.y));
    let sun_spread = max(length(dpdx(sun_normal)), length(dpdy(sun_normal)));

    let l = frame.sun_dir.xyz;
    let sun_up = max(l.y, 0.0);
    let ray_len = max(length(in.rel), 1e-3);
    let ray = in.rel / ray_len;
    if eye_underwater(ray) {
        // The wake's foam from below: its lace in the still pattern, thinner than seen from
        // above (the original's wake overhead: a subtle grey mottle a little brighter than
        // the surface round it, UNDERSIDE_FOAM_COVER).
        let surface_foam = UNDERSIDE_FOAM_COVER
            * wake_lace(wake.foam * (0.85 + 0.3 * wake_patches), wake_pattern, wake_far);
        // Looking up through the entrained bubbles, the gaps between
        // surface streaks still scatter some of the downwelling light.
        let bubbles = 1.0 - exp(-0.9 * wake.aerated);
        let below_foam = surface_foam + (1.0 - surface_foam) * bubbles;
        // The whitecaps from below: the same patches as seen from above (`whitecaps`), at
        // their opacity there, pale where they hide the dark surface, a shadow in the
        // window (one foam layer with the wake's: the larger cover).
        let n_up = normalize(cross(vec3<f32>(disp.w, der.y, 1.0 + der.w), vec3<f32>(1.0 + der.z, der.x, disp.w)));
        let caps = whitecaps(
            in.ref_xz,
            footprint,
            clamp(disp.y / max(2.0 * ocean.surface.w, 0.05), 0.0, 1.0),
            smoothstep(0.025, 0.16, 1.0 - n_up.y),
            filtered,
            n_up.y,
        );
        let foam_below = max(below_foam, WHITECAP_OPACITY * caps.x);
        return vec4<f32>(underside(ray, ray_len, n_up, detail, unresolved, sun_spread, foam_below), 1.0);
    }
    if !front && in.rel.y > 0.0 {
        // The underside seen from above the water (a wave face turned away): dark water.
        let e = frame.sun_color.rgb * sun_up + PI * frame.sky_color.rgb;
        return vec4<f32>(ocean.look[1].rgb / PI * e, 1.0);
    }

    let dist = max(length(in.rel), 1e-3);
    let v = -in.rel / dist;
    let edge = boat_rim(frame.camera_pos.xyz + in.rel);
    let rim = edge.z * (1.0 - smoothstep(0.25, 1.0, footprint_max / BOAT_RIM_WIDTH));
    if rim > 0.0 {
        // The last little curl turns the reflected sky away from the hull.
        // Vary it with the animated foam grain, normalized across data sets.
        let grain = (wake_pattern - wakes.foam[5].w) / max(wakes.foam[0].x, 0.02);
        let broken = smoothstep(-0.9, 1.3, grain);
        // Short eddies advect aft in hull coordinates. The two bands
        // reinforce at irregular intervals, strongest against a rising
        // face. Fade before the smaller wavelets become subpixel.
        let agitation = max(contact, ocean.wind.z);
        let crest = smoothstep(-0.2, 1.0, disp.y / max(ocean.surface.w, 0.05));
        let resolved = 1.0 - smoothstep(0.06, 0.22, footprint_max);
        let phase = TAU * fract(wakes.params.w * vec2<f32>(1.25, 0.75));
        let turn = phase.x + 4.0 * edge.w + 1.4 * sin(phase.y + 2.2 * edge.w);
        let swirl = agitation * resolved * (0.25 + 0.75 * crest) * broken;
        let tangent = vec2<f32>(-edge.y, edge.x);
        let eddy = sin(turn) * edge.xy + cos(turn) * tangent;
        let curl = BOAT_RIM_SLOPE * rim * ((0.45 + broken) * edge.xy + swirl * eddy);
        der.x -= curl.x;
        der.y -= curl.y;
        // The contact channel follows speed, so still water gets no white line.
        let breaker = swirl * smoothstep(0.0, 0.8, sin(turn));
        let wash = rim * (agitation * (0.08 + 0.74 * broken) + 0.18 * breaker);
        wake.foam = max(wake.foam, wash * (1.0 - sea_patch.oil));
    }
    let t_x = vec3<f32>(1.0 + der.z, der.x, disp.w);
    let t_z = vec3<f32>(disp.w, der.y, 1.0 + der.w);
    var n = normalize(cross(t_z, t_x));
    // Measure the wave before the view-dependent grazing correction.
    let steep = smoothstep(0.025, 0.16, 1.0 - n.y);
    let slope_y = n.y;
    // Normals facing away from the eye (grazing views over filtered slopes): bend back.
    let n_dot_v_raw = dot(n, v);
    if n_dot_v_raw < 0.01 {
        n = normalize(n + v * (0.01 - n_dot_v_raw));
    }
    let n_dot_v = max(dot(n, v), 1e-4);

    // Sun visibility at the surface (geometric normal up).
    var shadow = 0.0;
    // Sun not hidden by the clouds (the hulls' shadows aside).
    var open_sun = 0.0;
    let surface_pos = frame.camera_pos.xyz + in.rel;
    if sun_up > 0.0 {
        open_sun = wx_cloud_shadow(surface_pos, l);
        shadow = sun_shadow(surface_pos, vec3<f32>(0.0, 1.0, 0.0), max(l.y, 0.05)) * open_sun;
    }
    let e_sun = frame.sun_color.rgb * shadow;
    // The water body under a hull's shadow is still lit by the light entering the water
    // round the shadow and scattered under it: a shadow on deep water only greys it (the
    // glint and the foam's direct light go). Fully dark, a tower's shadow read as a black
    // blot beside the hull.
    let e_sun_body = frame.sun_color.rgb * max(shadow, BODY_SHADOW_LIGHT * open_sun);
    let e_sky = PI * frame.sky_color.rgb;

    // Reflected sky (rays turned down by steep slopes graze the horizon instead).
    var r = reflect(-v, n);
    r = normalize(vec3<f32>(r.x, max(r.y, 0.0), r.z));
    // Sun glint: GGX with the unresolved slope variance as roughness (alpha^2).
    // Rain roughens the surface: a duller, wider glint.
    var micro = ocean.micro.x + 0.006 * frame.weather.wind.w;
    if glassy > 0.0 {
        // Turbulence damps the ripples: a smoother, glossier band.
        micro *= 1.0 - 0.6 * glassy;
    }
    // At range the small ripples survive only as a nearly uniform sheen.
    // Vary their variance about its mean with the same world-space field
    // as the resolved ripples. Leave glassy patches and calm seas alone.
    let patch_cells = footprint_max * 40.0 * ocean.cascades[0].x;
    let patches = smoothstep(80.0, 350.0, dist) * smoothstep(0.04, 0.20, ocean.surface.w)
        * (1.0 - smoothstep(0.5, 1.5, patch_cells)) * (1.0 - glassy)
        * PATCH_VARIANCE * (2.0 * broad - 1.0);
    let roughness = unresolved * (1.0 + patches);
    let a2 = clamp(roughness + softened - calm_variance + micro + SUN_SLOPE_VARIANCE, 1e-4, 1.0);
    let fresnel = fresnel_look(n_dot_v, 0.5 * a2);
    // The sky is reflected as if lower than it is (REFLECTION_FLATTEN): the sea carries the
    // pale horizon colour, not the deep blue of the upper sky. The clouds in it are
    // averaged over the reflected rays' cone: the slopes the pixel does not resolve
    // (slope s.d. about alpha / sqrt 2, doubled by the reflection) and the turn of the
    // resolved normal across the pixel. A single sharp ray per pixel turned the rippled
    // sea into a hard, pixel-sharp cloud/gap mask (grey and dark blotches, and dotted
    // white lines at grazing views).
    let cone = REFLECTION_CONE * sqrt(a2) + 2.0 * normal_spread;
    // The data's reflection picture (the sky as the sea shows it) is looked up flattened
    // too: the original's sea brightens towards the horizon like that.
    let sky_dir = normalize(vec3<f32>(r.x, r.y * REFLECTION_FLATTEN, r.z));
    // The data's cloud banks in front of the reflected sky, along the same flattened ray
    // as the sky picture and the cloud layer they stand among.
    let sky_r = reflected_banks(sky_radiance(sky_dir, cone), sky_dir);
    // Hulls, buildings and the coast in front of the sky (the reflection pass's picture),
    // the sky where it shows none.
    var mirrored = sky_r;
    var reflected_sky = 1.0;
    if reflection.params.x > 0.5 {
        let objects = reflected_objects(surface_pos, r, in.clip.xy);
        reflected_sky = 1.0 - objects.a;
        mirrored = sky_r * reflected_sky + objects.rgb;
    }
    let reflected = mirrored * fresnel;
    var glint: vec3<f32>;
    if data_sky_reflects() {
        // Restore the short waves for direct light. The dome already
        // contains the diffuse skirt of the glitter. Use only the core
        // of the sub-grid distribution, narrowing it on a glassy sea.
        let facet = normalize(n - vec3<f32>(detail.x, 0.0, detail.y));
        let nv = max(dot(v, facet), 0.0);
        let core = mix(0.06, 0.32, smoothstep(0.0, 0.16, ocean.surface.w));
        let variance = clamp((1.0 - calm) * roughness + micro * core
            + sun_spread * sun_spread / 6.0 + SUN_SLOPE_VARIANCE, 1e-4, 1.0);
        let cover = (1.0 - frame.weather.clouds.w) * (1.0 - frame.weather.precip.y);
        let facing = smoothstep(0.0, 0.025, nv);
        glint = solar_glitter(facet, v, l, variance, nv) * shadow * reflected_sky * cover * facing;
    } else {
        glint = glint_of(n, v, l, a2, n_dot_v, e_sun)
            + GLINT_BROAD_WEIGHT * glint_of(n, v, l, a2 + GLINT_BROAD_A2, n_dot_v, e_sun);
    }
    if wx_on() {
        // In fog (level 1 and up, its share in thin.y) the sun's light reaches the sea
        // through the fog layer along its own direction: a low sun in heavy fog leaves no
        // glitter (*our fit* to an agent playing the original with GWX).
        let w = frame.weather;
        glint *= exp(-w.thin.y * FOG_GLITTER_LOSS * wx_layer_depth(w.fog.x, w.fog.y, eye_height(), max(l.y, 0.0), WX_FAR));
    }
    // The moon's glint (its light dimmed by the deck), and its light in the water body.
    let lm = frame.weather.moon_dir.xyz;
    var e_moon = vec3<f32>(0.0);
    var moon_glint = vec3<f32>(0.0);
    if frame.weather.moon_dir.w > 0.0 && lm.y > 0.0 {
        e_moon = frame.weather.moon_light.rgb * wx_cloud_shadow(surface_pos, lm);
        moon_glint = glint_of(n, v, lm, a2, n_dot_v, e_moon);
    }
    // Soft cap relative to the sky at the horizon: a broad silver sheen with the swell in it,
    // never a clipped white column (and the meter no longer exposes for it).
    let view_falloff = pow(1.0 - clamp(v.y, 0.0, 1.0), GLINT_CAP_VIEW_POWER);
    if !data_sky_reflects() {
        glint = soft_glint_cap(glint, GLINT_OVER_HORIZON * frame.weather.night_sky.w * view_falloff);
    }
    // The moon's path has its own cap, relative to the moonlight (the night's horizon is
    // too dark to hold it): a grey sheen with the swell in it, not an orange column.
    let moon_l = luminance(frame.weather.moon_light.rgb);
    glint += soft_glint_cap(moon_glint, MOON_GLINT_OVER_LIGHT * moon_l);

    // Fires reflected in the water.
    if frame.point_lights.params.x > 0.5 {
        glint += fire_glint(surface_pos, n, v, a2, n_dot_v);
    }
    // Oil: a dark film without glint (*guess*: the look of slicks from a ship's deck).
    glint *= 1.0 - 0.9 * sea_patch.oil;

    // Water body: the look's dark colour looking straight down, its light colour towards
    // grazing views (light scattered out of the water travels a shorter path), modulated
    // by the wave faces turned to or from the sun (soft broad swells); thin crests lit
    // through (stronger looking towards the sun).
    var shade = 1.0;
    if sun_up > 0.0 {
        shade = clamp(1.0 + 2.0 * (dot(n, l) - l.y), 0.7, 1.3);
    }
    // (Looking steeply down the water keeps most of the light colour: the original's sea
    // close below the camera is grey-teal, not dark; the dark colour is mostly for faces
    // turned from the light.)
    var albedo = mix(ocean.look[1].rgb, ocean.look[0].rgb, 1.0 - STEEP_DARK * n_dot_v * n_dot_v) * shade;
    // A gale's sea is slate dark between its white crests.
    let gale = gale_share(l.y);
    albedo = mix(albedo, vec3<f32>(luminance(albedo)), GALE_GREY * gale) * mix(1.0, GALE_BODY, gale);
    // The look's colours are the colours seen (the original's water, relative to its
    // haze), so they are lit mostly by the light's brightness, little by its tint: lit by
    // the bluish sky of an overcast day they turned navy instead of the observed grey-teal
    // (observed by an agent playing the original stock game, 2026-12-13: overcast, the sea
    // grey-teal near the camera; at sunset the sea stays dusky blue under an orange sun).
    let e_body = e_sun_body * sun_up + e_moon * max(lm.y, 0.0) + e_sky;
    let e_grey = vec3<f32>(luminance(e_body));
    var body_light = mix(e_body, e_grey, BODY_NEUTRAL_LIGHT);
    if frame.weather.fill_tint.w > 0.5 {
        // At night the body's light takes the ambient's (blue) hue.
        let t = clamp(-l.y / NIGHT_FULL_SIN, 0.0, 1.0);
        let night = t * t * (3.0 - 2.0 * t);
        body_light *= mix(vec3<f32>(1.0), frame.weather.fill_tint.rgb, BODY_NIGHT_HUE * night);
    }
    let body = BODY_GAIN * albedo / PI * body_light * (1.0 - 0.85 * sea_patch.oil);
    let crest = clamp(disp.y / max(2.0 * ocean.surface.w, 0.05), 0.0, 1.0);
    let towards_sun = pow(clamp(dot(-v, l), 0.0, 1.0), 4.0);
    let through = CREST_COLOR * ocean.look[1].w * e_sun * crest * (0.2 + towards_sun);
    var color = reflected * (1.0 - 0.45 * sea_patch.oil) + glint
        + (1.0 - fresnel) * (body + through * (1.0 - sea_patch.oil));
    if data_sky_reflects() && l.y < 0.0 {
        // Work in the sky's own exposure. A soft shoulder preserves the
        // moon path and leaves zero radiance black. Fade before the horizon.
        let shoulder = ds_display(vec3<f32>(NIGHT_SEA_SHOULDER)).x;
        let relative = luminance(color) / max(shoulder, 1e-12);
        let shadows = 1.0 / (1.0 + relative * relative);
        let dark = smoothstep(0.0, sin(radians(6.0)), -l.y);
        let near = 1.0 - smoothstep(100.0, 600.0, dist);
        let rain = frame.weather.precip.y;
        color *= 1.0 + (NIGHT_SEA_GAIN - 1.0) * dark * near * shadows * (1.0 - rain);
        color = mix(color, vec3<f32>(luminance(color)), NIGHT_RAIN_GREY * dark * rain);
    }
    // A rough trough sees less sky between the swells. Approximate the
    // occlusion from signed elevation in units of local wave height.
    let trough = smoothstep(0.0, 1.5, -disp.y / max(ocean.surface.w, 0.05));
    color *= 1.0 - 0.25 * trough * ocean.wind.z * (1.0 - filtered);
    if wake.aerated > 0.0 {
        // Bubbly water scatters light back up: pale turquoise.
        color += (1.0 - fresnel) * AERATED_ALBEDO / PI * (e_sun * sun_up + e_sky) * wake.aerated;
    }

    // Whitecaps where the surface is most compressed; where the waves are filtered away,
    // their average coverage instead (`whitecaps`).
    let caps = whitecaps(in.ref_xz, footprint, crest, steep, filtered, slope_y);
    let foam = caps.x;
    let wpat = caps.y;
    // Foam lit as a diffuse surface, thinner (darker, more transparent) in the pattern's gaps.
    var foam_light = FOAM_ALBEDO * (0.7 + 0.3 * wpat) / PI
        * (e_sun * max(dot(n, l), 0.0) + mix(e_sky, vec3<f32>(luminance(e_sky)), WAKE_FOAM_NEUTRAL));
    if gale > 0.0 {
        let air = frame.weather.fog_light.rgb;
        let lit = GALE_FOAM_OVER_HAZE * (0.7 + 0.3 * wpat) * mix(air, vec3<f32>(luminance(air)), 0.5);
        foam_light = mix(foam_light, max(foam_light, lit), gale);
    }
    // The hull blocks part of the sky at the waterline. Leave the bright
    // scattering foam above this shaded water and fade with distance.
    color *= 1.0 - max(0.22 * contact * (1.0 - filtered), BOAT_RIM_SHADE * rim);
    color = mix(color, foam_light, foam * mix(WHITECAP_OPACITY, WHITECAP_GALE_OPACITY, gale));
    if wake.foam > 0.0 {
        // Wake foam: dense where strong, lacy towards its edges (the pattern decides which
        // bits survive), lit like the whitecaps.
        // The first layer drifted by the wakes' own drift (the still pattern above shapes
        // the edges and the other foam).
        var pattern = wake_pattern;
        if wake.drift > 0.0 {
            pattern = foam_layer(
                foam_base * foam_repeats + fract(wakes.foam[2].xy * wake.drift),
                foam_dbx * foam_repeats,
                foam_dby * foam_repeats,
                wakes.foam[1].x,
            );
        }
        // The foam's density, a little thicker and thinner in large patches.
        let amount = wake.foam * (0.85 + 0.3 * wake_patches);
        // The four layers of the data's animated foam, mixed (dominated by the first, the
        // others breaking up its tiling and keeping it moving), drawn as a soft lace: a
        // continuous range of greys over the sheet, the water showing through the thin
        // parts, solid white only where the foam is dense (against the hull, right behind
        // the stern). Where the sheet's grain is finer than the
        // pixel the lace takes its mean cover (no shimmer far off or at grazing views).
        let layers = foam_layers_234(foam_base, foam_dbx, foam_dby, foam_patch_tiles, wake.drift);
        // Mixed 0.45 / 0.25 / 0.15 / 0.15 over the layers the wakes draw (DisplayLayerN).
        let mix_w = vec4<f32>(0.45, 0.25, 0.15, 0.15) * wake.layers;
        let mix_sum = mix_w.x + mix_w.y + mix_w.z + mix_w.w;
        let mix_n = select(vec4<f32>(0.45, 0.25, 0.15, 0.15), mix_w / max(mix_sum, 1e-3), mix_sum > 1e-3);
        let wake_sheet = dot(mix_n, vec4<f32>(pattern, layers));
        let cover = wake_lace(amount, wake_sheet, wake_far) * min(ocean.surface.z, 1.0);
        // A thick, multiply-scattering layer, lit through the bright water round it: a hull's
        // shadow only greys it (fully shadowed, it read as a band of dark water beside the
        // hull; observed, the foam along the hull stays white).
        let e_foam = WAKE_FOAM_SUN * frame.sun_color.rgb * max(shadow, 0.55 * open_sun);
        let e_foam_sky = mix(e_sky, vec3<f32>(luminance(e_sky)), WAKE_FOAM_NEUTRAL);
        var wake_light = FOAM_ALBEDO * (0.75 + 0.25 * pattern) / PI
            * (e_foam * max(dot(n, l), 0.0) + e_foam_sky);
        // Towards grazing views the bare sea mirrors the bright horizon about as brightly as
        // diffuse foam is lit, and the white along a hull seen from near the water vanished.
        // Foam is a rough, standing layer that catches that low sky light too: at least a
        // little brighter than the sky it replaces (foam reads white beside
        // the hull from near the water).
        let sky_r_grey = vec3<f32>(luminance(sky_r));
        wake_light = max(wake_light, WAKE_FOAM_OVER_SKY * mix(sky_r, sky_r_grey, WAKE_FOAM_NEUTRAL)
            * smoothstep(0.0, 0.6, 1.0 - n_dot_v));
        // The data's wake colour gives the foam its hue (white by day, warm at dusk, blue
        // at night); its brightness stays the light on it.
        wake_light = luminance(wake_light) * wakes.foam[4].xyz;
        // At least the data's wake colour against its water colour, times the foam
        // texture (the foam is drawn in that colour, about as bright against the
        // water as the tables give: at night a pale blue-white wake brighter than the sea).
        let body_lum = BODY_GAIN / PI * luminance(ocean.look[0].rgb)
            * luminance(body_light);
        wake_light = max(wake_light, body_lum * wakes.foam[4].w * pattern * wakes.foam[4].xyz);
        // Even fresh white water loses part of the sky at the hull.
        wake_light *= 1.0 - 0.26 * contact * (1.0 - filtered);
        color = mix(color, wake_light, cover * 0.95);
    }

    // Aerial perspective: the sky model along the view ray from the camera.
    if frame.sun_illuminance.w > 0.5 {
        let r0 = EARTH_RADIUS + clamp(frame.ground_albedo.w, MIN_ALTITUDE, 90000.0);
        let dir = -v;
        let s = integrate_scattering(r0, dir.y, l.y, dot(dir, l), dist, AERIAL_STEPS);
        color = color * s.through + s.light * frame.sun_illuminance.rgb;
    }
    return vec4<f32>(wx_fog_ray(color, -v, dist), 1.0);
}

// ---- Motion vectors ---------------------------------------------------------------------
// The sea's own motion for the temporal passes (documentation/rendering/temporal.md, "Motion
// vectors"), drawn by the motion vectors pass (pass/velocity.rs) over the camera's motion:
// each vertex of the grid at this frame's displacement and at the previous frame's (the
// grids the ocean showed then, kept by pass/ocean/grids.rs) for the same reference point,
// so a pixel follows the water particle seen there (the foam and the shading, which are
// functions of the reference point, move with it); alpha 0.5 marks the sea's own motion
// for the temporal pass (taa.wgsl, `waves`). Group 3: the motion vectors' uniforms
// (velocity.wgsl `Params`), the previous displacement grids and the depth buffer.

struct SeaMotion {
    view_proj: mat4x4<f32>,
    current: mat4x4<f32>,
    previous: mat4x4<f32>,
    // This frame's unjittered clip space → the previous frame's, for points fixed in the
    // world.
    reproject: mat4x4<f32>,
    inv_current: mat4x4<f32>,
    jitter: vec4<f32>,
};
@group(3) @binding(0) var<uniform> sea_motion: SeaMotion;
@group(3) @binding(1) var previous_displacement_tex: texture_2d_array<f32>;
@group(3) @binding(2) var motion_depth: texture_depth_2d;
@group(3) @binding(3) var motion_depth_ms: texture_depth_multisampled_2d;

struct MotionOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) current: vec4<f32>,
    @location(1) previous: vec4<f32>,
};

// The surface point (relative to the camera) of a displaced reference point.
fn sea_point(horizontal: vec2<f32>, height: f32) -> vec3<f32> {
    let drop = dot(horizontal, horizontal) * ocean.surface.x;
    var y = ocean.params.w + height - drop - frame.camera_pos.y;
    // Both the colour and velocity passes must clip to the same tangent.
    let lens = frame.water_lens;
    if lens.w > 0.0 {
        let tangent = frame.water.x - frame.camera_pos.y + dot(lens.xy, horizontal);
        let lock = lens.w * (1.0 - smoothstep(lens.z, 2.0 * lens.z, length(horizontal)));
        y += (tangent - y) * lock;
    }
    return vec3<f32>(horizontal.x, y, horizontal.y);
}

// `level_displacement` of the previous frame's grids.
fn previous_level_displacement(level: vec3<f32>, grid: vec2<f32>, spacing: f32) -> vec3<f32> {
    let count = u32(ocean.params.x);
    let cells = ocean.params.y;
    let inv = 1.0 / level.y;
    var d = vec3<f32>(0.0);
    for (var c = 0u; c < count; c++) {
        let lod = max(log2(spacing * inv * ocean.cascades[c].x * cells) + 0.5, 0.0);
        let uv = level_uv(c, level.x, inv, grid);
        d += textureSampleLevel(previous_displacement_tex, ocean_samp, uv, c, lod).xyz;
    }
    return d * level.z;
}

@vertex
fn vs_motion(@location(0) grid: vec2<f32>) -> MotionOut {
    let count = u32(ocean.params.x);
    let cells = ocean.params.y;
    let spacing = grid_spacing(grid);
    let levels = sea_levels(sea_scale_at(grid));
    var d = level_displacement(levels.first, grid, spacing);
    var before = previous_level_displacement(levels.first, grid, spacing);
    if levels.second.z > 0.0 {
        d += level_displacement(levels.second, grid, spacing);
        before += previous_level_displacement(levels.second, grid, spacing);
    }
    // The hulls' raised water as now in both (it moves with the hulls, slowly).
    let hull = hull_map_at(grid + d.xz, spacing).x;
    let rel = sea_point(grid + d.xz, d.y + hull);
    let rel_before = sea_point(grid + before.xz, before.y + hull);
    let world = vec4<f32>(frame.camera_pos.xyz + rel, 1.0);
    var clip = frame.view_proj * world;
    if clip.w > 0.0 {
        clip.z = max(clip.z, clip.w * 1e-7);
    }
    var out: MotionOut;
    out.clip = clip;
    out.current = sea_motion.current * world;
    out.previous = sea_motion.reproject
        * (sea_motion.current * vec4<f32>(frame.camera_pos.xyz + rel_before, 1.0));
    return out;
}

fn sea_motion_at(in: MotionOut, d: f32) -> vec4<f32> {
    // Reverse-Z: behind the kept surface (a small tolerance), not the sea.
    if in.clip.z < d * 0.999 - 1e-7 {
        discard;
    }
    var m = vec2<f32>(0.0);
    if in.previous.w > 1e-6 && in.current.w > 1e-6 {
        let now = in.current.xy / in.current.w;
        let then = in.previous.xy / in.previous.w;
        m = vec2<f32>(now.x - then.x, then.y - now.y) * 0.5;
    }
    return vec4<f32>(m, d, 0.5);
}

@fragment
fn fs_motion(in: MotionOut) -> @location(0) vec4<f32> {
    return sea_motion_at(in, textureLoad(motion_depth, vec2<i32>(in.clip.xy), 0));
}

@fragment
fn fs_motion_ms(in: MotionOut) -> @location(0) vec4<f32> {
    return sea_motion_at(in, textureLoad(motion_depth_ms, vec2<i32>(in.clip.xy), 0));
}
