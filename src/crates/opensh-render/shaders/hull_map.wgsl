// The hull maps on the GPU (documentation/rendering/hulls-in-water.md, "On the GPU", "More
// than one map"): the height, foam and aerated water round the hulls near the camera,
// written into the layers of the ocean's `Rgba16Float` hull map (one map a layer, the
// dispatch's z), then their mip chains (2×2 means). The CPU lays the maps out
// (`hullwater::MapLayout`: the maps, the hulls with the map each is drawn into, their
// frames relative to that map's centre and the texels they reach) and keeps the same
// field for its own queries (`hullwater::HullField`).
// CPU copy of the math: src/hullwater/sample.rs (`hull_sample_amp`) and
// src/hullwater/layout.rs (`MapLayout::texel_with`): keep both in step.

const MAP_SIZE: u32 = 256u;
const MAX_HULLS: u32 = 16u;
// `hullwater::MAX_MAPS`.
const MAX_MAPS: u32 = 8u;
// `hullwater::SETTLE_TIME`, `MIN_FEATURE`, `STATIONS`.
const SETTLE_TIME: f32 = 40.0;
const MIN_FEATURE: f32 = 4.0;
const STATIONS: u32 = 32u;
// `hullwater::sample`'s constants.
const WELL_REACH: f32 = 14.0;
const WELL_PALE: f32 = 0.3;
const FILM_SHOWN: f32 = 0.03;
const FILM_WHITE: f32 = 0.2;
const RING_SPEED: f32 = 2.2;
const RING_HEIGHT: f32 = 0.45;
const RING_MAX: f32 = 1.5;
const TRAIL_WIDTH: f32 = 2.0;
const TRAIL_SPREAD: f32 = 0.08;
const WAVE_REFLECTION: f32 = 0.55;
const RUNUP_LIMIT: f32 = 0.75;
const SHEET_LOSS: f32 = 0.09;
const SHEET_HEAD: f32 = 0.12;

struct Hull {
    // bow (relative to the map's centre, m), forward unit vector
    frame: vec4<f32>,
    // length, beam, speed, deck
    size: vec4<f32>,
    // rise rate, crossing age (seconds, large: long ago), tower, tower height
    motion: vec4<f32>,
    // x: bow wave height (m, `bow_wave_height`), y: waves washing at the waterline (0 … 1),
    // z: 1 with a cut (the stations below), else 0, w: the map (layer) it is drawn into
    extra: vec4<f32>,
    // the cut: the wet part's front and back (hull-frame x), the youngest crossing (s), any
    // part rising (1) (`hullwater::transients`)
    cut: vec4<f32>,
    // texel box, inclusive: i0 (even), i1, j0 (even), j1
    texels: vec4<u32>,
    // the whole hull's looks (`hullwater::Looks`: welling, film, shed, white)
    looks: vec4<f32>,
    // the shed water's trail (`hullwater::Trail`: front, back, strength)
    trail: vec4<f32>,
    // the steady waves' weights of the bow and the stern (`hullwater::steady_weights`), how
    // far the bow wave churns (`HullWater::bow_churn`)
    steady: vec4<f32>,
    // the cut's stations from stem to stern: half breadth, deck, rise rate, crossing age
    stations: array<vec4<f32>, STATIONS>,
    // and their looks
    station_looks: array<vec4<f32>, STATIONS>,
    // Wave height relative to the moving deck, four stations per vector.
    waves: array<vec4<f32>, STATIONS / 4u>,
    cross_waves: array<vec4<f32>, STATIONS / 4u>,
    retained: array<vec4<f32>, STATIONS / 2u>,
};

struct Params {
    // x: hulls, y: maps
    map: vec4<f32>,
    // per map: x texel (m), y half the map's side (m)
    layers: array<vec4<f32>, MAX_MAPS>,
    hulls: array<Hull, MAX_HULLS>,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var dst: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(2) var src: texture_2d_array<f32>;

// The map (layer) hull `k` is drawn into.
fn layer_of(k: u32) -> u32 {
    return u32(params.hulls[k].extra.w + 0.5);
}

// As the CPU's (`effects::particles::smoothstep`), not WGSL's (undefined for e0 ≥ e1).
fn step3(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp((x - e0) / (e1 - e0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn gauss(t: f32) -> f32 {
    return exp(-t * t);
}

fn half_breadth(l: f32, b: f32, x: f32) -> f32 {
    if x < 0.0 || x > l {
        return 0.0;
    }
    return 0.5 * b * sqrt(clamp(x / (0.15 * l), 0.0, 1.0)) * (1.0 - 0.35 * step3(0.85 * l, l, x));
}

// `hullwater::station_at`: the station at or ahead of hull-frame `x` and the share of the
// way to the next.
fn station_at(l: f32, x: f32) -> vec2<f32> {
    let s = clamp(x / l, 0.0, 1.0) * f32(STATIONS - 1u);
    let i = min(floor(s), f32(STATIONS - 2u));
    return vec2<f32>(i, s - i);
}

fn has_cut(k: u32) -> bool {
    return params.hulls[k].extra.z > 0.5;
}

// `hullwater::plan_half_breadth`.
fn plan_half_breadth(k: u32, x: f32) -> f32 {
    let size = params.hulls[k].size;
    if has_cut(k) {
        let sf = station_at(size.x, x);
        let i = u32(sf.x);
        let a = params.hulls[k].stations[i].x;
        let b = params.hulls[k].stations[i + 1u].x;
        return a + (b - a) * sf.y;
    }
    return half_breadth(size.x, size.y, x);
}

// `hullwater::outline_distance`.
fn outline_distance(k: u32, x: f32, y: f32) -> f32 {
    let l = params.hulls[k].size.x;
    var stem = 0.0;
    var stern = 0.5 * params.hulls[k].size.y * 0.65;
    if has_cut(k) {
        stem = params.hulls[k].stations[0].x;
        stern = params.hulls[k].stations[STATIONS - 1u].x;
    }
    if x < 0.0 {
        return length(vec2<f32>(x, max(abs(y) - stem, 0.0)));
    }
    if x > l {
        return length(vec2<f32>(x - l, max(abs(y) - stern, 0.0)));
    }
    return abs(y) - plan_half_breadth(k, x);
}

// The deck, vertical speed and crossing age a crossing look is drawn from, and its looks
// (`hullwater::Local`, `hullwater::looks`: welling, film, shed, white).
struct Local {
    deck: f32,
    wave: f32,
    rise: f32,
    age: f32,
    looks: vec4<f32>,
};

fn is_rising(c: Local) -> bool {
    let freeboard = c.deck - c.wave;
    return c.rise > 0.05 && freeboard < 0.5 && freeboard > -6.0;
}

// `hullwater::local_terms` (with `crossing_terms`): on top of the steady waves' height and
// foam `base`, at hull-frame `x`, |y| `ay`, `outside` the outline, `inside` share, speed `u`.
fn local_terms(k: u32, c: Local, base: vec2<f32>, x: f32, ay: f32, outside: f32, inside: f32, u: f32) -> vec4<f32> {
    let l = params.hulls[k].size.x;
    let b = params.hulls[k].size.y;
    let deck = c.deck - c.wave;
    let piercing = step3(-2.0, 0.3, deck);
    let exposed = 1.0 - exp(-outside / b) * (1.0 - piercing);
    var height = base.x * exposed;
    var foam = base.y * exposed;
    var aerated = 0.0;
    var film = 0.0;
    var has_film = false;
    let t = max(c.age, 0.0);
    let looks = c.looks;
    if looks.x > 0.0 {
        let spread = 0.5 * b + max(-deck, 0.0) + 1.0;
        let footprint = gauss(outside / spread);
        height += looks.x * footprint;
        let strength = min(looks.x / WELL_PALE, 1.0);
        aerated = max(aerated, strength * footprint);
        foam = max(foam, step3(-1.5, 0.3, deck) * 0.7 * strength * footprint);
    }
    if t < SETTLE_TIME {
        let fade = 1.0 - step3(0.6 * SETTLE_TIME, SETTLE_TIME, t);
        if c.deck >= 0.0 {
            let shed = looks.z;
            let off = min(shed, 1.0) * exp(-t / 4.0) * exp(-outside / 2.5);
            foam = max(foam, off * fade);
            if looks.y > FILM_SHOWN {
                let draining = step3(FILM_SHOWN, 2.0 * FILM_SHOWN, looks.y);
                let support = min(deck, c.deck + looks.y);
                film = max(support + looks.y, 0.0) * draining;
                has_film = true;
                foam = max(foam, inside * min(looks.y / FILM_WHITE, 1.0));
                let runoff = looks.y * draining * step3(-0.5, 0.0, deck);
                height += runoff * (1.0 - inside) * gauss(outside / 2.0);
            }
            aerated = max(aerated, min(shed, 1.0) * exp(-t / 8.0) * exp(-outside / 6.0) * fade);
            let stopped = max(1.0 - u / RING_SPEED, 0.0);
            let r = 1.0 + RING_SPEED * t;
            let w = 1.5 + 0.35 * t;
            let ring_amp = RING_HEIGHT * min(shed, RING_MAX) * stopped * clamp(b / 6.0, 0.5, 1.5)
                * exp(-t / 6.0) * fade;
            let ring = gauss((outside - r) / w) - 0.6 * gauss((outside - r + 1.8 * w) / w);
            height += ring_amp * ring * (1.0 - inside);
            foam = max(foam, 0.6 * min(shed, 1.0) * stopped * exp(-t / 3.0) * gauss((outside - r) / w) * fade);
        } else {
            let white = looks.w;
            let shallow = 1.0 - step3(0.0, 4.0, -deck);
            let over = gauss(ay / (0.5 * b + 1.0))
                * step3(-0.05 * l, 0.05 * l, x)
                * (1.0 - step3(0.95 * l, 1.1 * l, x));
            foam = max(foam, 0.8 * white * shallow * over * exp(-t / 10.0) * fade);
            let pale = 0.25 + 0.75 * white;
            aerated = max(aerated, pale * max(shallow, 0.4 * exp(-t / 15.0)) * over * fade);
            let sink = clamp(-c.rise, 0.0, 1.5);
            let width = 0.5 * b + 1.0;
            let front = max(0.5 * b - RING_SPEED * t, 0.0);
            let shoulder = gauss((ay - front) / (0.5 * width)) + gauss((ay + front) / (0.5 * width));
            let surge = white * shallow * exp(-t / 2.0) * fade
                * step3(0.0, 0.5 * b, x) * (1.0 - step3(l - 0.5 * b, l, x));
            height += 0.25 * sink * (surge * shoulder - shallow * over);
            foam = max(foam, surge * shoulder);
            let tower_height = params.hulls[k].motion.w;
            if tower_height > 0.0 {
                let top = deck + tower_height;
                let closing = (1.0 - step3(0.0, 2.5, -top)) * step3(-1.0, 0.0, -top);
                let tx = 0.5 * l - params.hulls[k].motion.z;
                let s = gauss((x - tx - 3.0) / 6.0) * gauss(ay / 2.5);
                foam = max(foam, 0.9 * pale * closing * s);
                height += 0.3 * white * closing * s;
            }
            let r = max(12.0 - 2.0 * t, 0.0);
            height -= 0.15 * white * exp(-t / 5.0) * gauss((outside - r) / 2.0) * shallow * fade;
        }
    }
    // Waves washing along the waterline, at rest or under way: broken white water against
    // the side.
    let wash = params.hulls[k].extra.y;
    if wash > 0.0 {
        let rim = wash * step3(-1.0, 0.3, deck) * exp(-outside / (0.8 + 0.06 * b)) * (1.0 - inside);
        foam = max(foam, 0.9 * rim);
        aerated = max(aerated, rim);
    }
    if height > 0.0 {
        height *= 1.0 - inside * step3(-0.25, 0.15, deck);
    }
    if has_film {
        height = max(height, film * inside);
    }
    // Visual only. The fourth channel follows the displaced hull footprint,
    // growing with the wash and fading away as the deck submerges.
    let contact = piercing * step3(0.0, 2.0, u) * (1.0 - step3(0.0, clamp(0.45 * b, 2.0, 5.0), outside));
    return vec4<f32>(height, clamp(foam, 0.0, 1.0), clamp(aerated, 0.0, 1.0), contact);
}

// hullwater::run_up. A crest clearing the rail carries water onto the
// casing until the remaining head falls below the local freeboard.
fn run_up(wave: f32, deck: f32, beam: f32, offset: f32, inside: f32, v: vec4<f32>) -> vec4<f32> {
    let freeboard = deck - wave;
    let rise = min(WAVE_REFLECTION * wave, RUNUP_LIMIT) * step3(-2.0, 0.3, freeboard);
    if rise <= 0.0 {
        return v;
    }
    let r = max(offset, 0.0) / max(0.32 * beam, 1.5);
    let lip = gauss(r);
    let head = max(rise + SHEET_LOSS * min(offset, 0.0), 0.0);
    let spill = step3(0.0, SHEET_HEAD, head - freeboard);
    let outside = rise * (lip - 0.4 * gauss((r - 2.0) / 1.4));
    let height = v.x + outside * (1.0 - inside) + max(head - v.x, 0.0) * spill * inside;
    let broken = (rise / RUNUP_LIMIT) * lip * (1.0 - inside * (1.0 - spill));
    return vec4<f32>(height, max(v.yz, vec2<f32>(broken)), v.w);
}

fn pool(k: u32, i: u32, side: f32) -> f32 {
    let pair = params.hulls[k].retained[i / 2u];
    let depths = select(pair.xy, pair.zw, i % 2u == 1u);
    return mix(depths.x, depths.y, 0.5 + 0.5 * side);
}

// hullwater::runoff. The sheet detaches before the crest pulls away.
fn runoff(depth: f32, free: f32, outside: f32, inside: f32, v: vec4<f32>) -> vec4<f32> {
    if depth <= 0.0 {
        return v;
    }
    let wet = step3(0.0, FILM_SHOWN, depth) * step3(-0.4, 0.0, free);
    let joined = 1.0 - step3(0.25, 0.75, free);
    let sheet = max(free + depth, 0.0);
    let edge = gauss(outside / 1.5) * wet * (1.0 - inside);
    let height = v.x + max(sheet - v.x, 0.0) * inside * joined * wet + depth * edge;
    let broken = depth / FILM_WHITE * (inside * joined * wet + edge);
    return vec4<f32>(height, max(v.yz, vec2<f32>(broken)), v.w);
}

fn station_local(k: u32, i: u32) -> Local {
    let s = params.hulls[k].stations[i];
    let wave = params.hulls[k].waves[i / 4u][i % 4u];
    return Local(s.y, wave, s.z, s.w, params.hulls[k].station_looks[i]);
}

// `hullwater::trail_terms`: the shed water falling behind a hull under way.
fn trail_terms(k: u32, x: f32, outside: f32, inside: f32, v: vec4<f32>) -> vec4<f32> {
    let t = params.hulls[k].trail;
    if t.z <= 1e-3 || x < t.x - 3.0 || x > t.y + 6.0 {
        return v;
    }
    let along = step3(t.x - 3.0, t.x + 4.0, x) * (1.0 - step3(t.y - 0.3 * (t.y - t.x), t.y + 6.0, x));
    let width = TRAIL_WIDTH + TRAIL_SPREAD * max(x - t.x, 0.0);
    let band = t.z * along * exp(-outside / width) * (1.0 - 0.6 * inside);
    return vec4<f32>(v.x, max(v.y, min(band, 1.0)), max(v.z, min(band, 1.0)), v.w);
}

// `hullwater::hull_sample_amp` of hull `k` at hull-frame (x m behind the stem, y m to the
// side).
fn hull_sample(k: u32, x: f32, y: f32) -> vec4<f32> {
    let size = params.hulls[k].size;
    let motion = params.hulls[k].motion;
    let cut = params.hulls[k].cut;
    let l = size.x;
    let b = size.y;
    let speed = size.z;
    let deck = size.w;
    let ay = abs(y);
    // The steady waves' frame: the part piercing the sea.
    var wx = x;
    var wl = l;
    if has_cut(k) {
        wx = x - cut.x;
        wl = max(cut.y - cut.x, 0.5);
    }
    var steady_out = wx < -0.12 * wl;
    if !steady_out {
        var bow_reach = 0.0;
        if wx < 0.6 * wl {
            bow_reach = 4.0 * (0.6 * b + 0.03 * wl);
        }
        var side_reach = 5.0 * b;
        if wx < 0.9 * wl {
            side_reach = 4.0 * b;
        }
        let crest = 0.5 * b + 0.45 * max(wx - 0.05 * wl, 0.0) + 2.0 + 0.03 * wl + MIN_FEATURE;
        steady_out = ay > 0.5 * b + max(max(bow_reach, side_reach), crest);
    }
    let o = outline_distance(k, x, y);
    let outside = max(o, 0.0);
    let whole = Local(deck, 0.0, motion.x, motion.y, params.hulls[k].looks);
    var age = max(motion.y, 0.0);
    var any_rising = is_rising(whole);
    if has_cut(k) {
        age = cut.z;
        any_rising = cut.w > 0.5;
    }
    let transient_out = (age >= SETTLE_TIME || outside > 25.0 + 3.3 * age)
        && (!any_rising || outside > 2.5 * b + 0.3 * l + WELL_REACH);
    if steady_out && transient_out {
        return vec4<f32>(0.0);
    }
    let inside = 1.0 - step3(-0.4, 0.3, o);
    var height = 0.0;
    var foam = 0.0;

    let u = max(speed, 0.0);
    let amp = params.hulls[k].extra.x;
    let fore = params.hulls[k].steady.x;
    let aft = params.hulls[k].steady.y;
    let churn = params.hulls[k].steady.z;
    if amp > 1e-4 && max(fore, aft) > 0.0 && !steady_out {
        let along = max(0.07 * wl, MIN_FEATURE);
        let bow_scale = 0.35 * b + 0.02 * wl;
        var bow = 0.0;
        if wx < 0.6 * wl && outside < 4.0 * bow_scale {
            let crest_x = max(0.1 * wl, 0.5 * along);
            var run = max(0.2 * wl, along);
            if wx < crest_x {
                run = along;
            }
            let bow_x = gauss((wx - crest_x) / run);
            bow = amp * bow_x * exp(-outside / bow_scale);
        }
        var trough = 0.0;
        if wx > 0.3 * wl && wx < 0.92 * wl && outside < 4.0 * b {
            let mid = step3(0.3 * wl, 0.45 * wl, wx) * (1.0 - step3(0.8 * wl, 0.92 * wl, wx));
            trough = -0.45 * amp * mid * exp(-outside / (0.9 * b));
        }
        let stern_x = wl + along;
        var stern = 0.0;
        if abs(wx - stern_x) < 3.5 * along && ay < 5.0 * b {
            let across = sqrt(ay * ay + 0.25 * b * b) - 0.5 * b;
            stern = 0.5 * amp * gauss((wx - stern_x) / along) * exp(-across / (1.3 * b));
        }
        var diverging = 0.0;
        let starts = array<vec3<f32>, 2>(
            vec3<f32>(0.05 * wl, 0.5 * b, 0.44),
            vec3<f32>(wl, 0.35 * b, 0.32),
        );
        for (var j = 0; j < 2; j++) {
            let s = starts[j];
            let d = wx - s.x;
            let crest = s.y + 0.36 * d;
            let w = 0.5 * MIN_FEATURE + 0.01 * wl + 0.03 * d;
            if d > 0.0 && ay > crest - 4.5 * w && ay < crest + 2.5 * w {
                let decay = sqrt(wl / (wl + d)) * exp(-d / (2.5 * wl)) * step3(0.0, 0.1 * wl, d);
                var weight = aft;
                if j == 0 {
                    weight = fore;
                }
                diverging += s.z * weight * amp * decay
                    * (gauss((ay - crest) / w) - 0.5 * gauss((ay - crest + 1.6 * w) / w));
            }
        }
        let wave = fore * bow + aft * (trough + stern) + diverging;
        let ahead = step3(-0.12 * wl, -0.02 * wl, wx);
        height += wave * ahead;
        let crest = bow / (amp + 1e-4);
        let bow_white = mix(0.8 * step3(0.55, 0.85, crest), 0.95 * step3(0.3, 0.7, crest), churn);
        let white = fore * bow_white * ahead
            + aft * 0.4 * clamp(stern / (0.45 * amp + 1e-4) - 0.7, 0.0, 1.0);
        foam = max(foam, min(white, 1.0) * step3(1.0, 4.0, u));
    }
    let base = vec2<f32>(height, foam);
    if !has_cut(k) {
        return trail_terms(k, x, outside, inside, local_terms(k, whole, base, x, ay, outside, inside, u));
    }
    // Each station's crossing looks, blended between the two round `x`.
    let sf = station_at(l, x);
    let i = u32(sf.x);
    let a = station_local(k, i);
    let j = i + 1u;
    let d = station_local(k, j);
    var v = local_terms(k, a, base, x, ay, outside, inside, u);
    if sf.y > 0.0 {
        let next = local_terms(k, d, base, x, ay, outside, inside, u);
        v = v + (next - v) * sf.y;
    }
    let first_delta = params.hulls[k].cross_waves[i / 4u][i % 4u];
    let delta = mix(first_delta, params.hulls[k].cross_waves[j / 4u][j % 4u], sf.y);
    let side = clamp(y / max(ay - o, 0.01), -1.0, 1.0);
    let wave = mix(a.wave, d.wave, sf.y) + side * delta;
    let local_deck = mix(a.deck, d.deck, sf.y);
    v = run_up(wave, local_deck, b, o, inside, v);
    let depth = mix(pool(k, i, side), pool(k, j, side), sf.y);
    v = runoff(depth, local_deck - wave, outside, inside, v);
    return trail_terms(k, x, outside, inside, v);
}

// Hull `k`'s value at the even texel `(i, j)` of the coarse lattice.
fn lattice(k: u32, i: u32, j: u32) -> vec4<f32> {
    let m = params.layers[layer_of(k)];
    let p = vec2<f32>(f32(i), f32(j)) * m.x - vec2<f32>(m.y);
    let frame = params.hulls[k].frame;
    let q = p - frame.xy;
    let fwd = frame.zw;
    let side = vec2<f32>(-fwd.y, fwd.x);
    return hull_sample(k, -dot(q, fwd), dot(q, side));
}

// Fade over the outer eighth of the map.
fn edge(i: u32) -> f32 {
    let band = f32(MAP_SIZE / 8u);
    return step3(0.0, band, f32(min(i, MAP_SIZE - 1u - i)));
}

// Level 0 of map `gid.z`: each of its hulls' lattice interpolated to the texel (every
// second texel evaluated, as the CPU), heights summed, foam and aerated water the most of
// any hull.
@compute @workgroup_size(8, 8)
fn build(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    let j = gid.y;
    let layer = gid.z;
    if i >= MAP_SIZE || j >= MAP_SIZE {
        return;
    }
    var cell = vec4<f32>(0.0);
    let count = u32(params.map.x);
    let ie = i & ~1u;
    let je = j & ~1u;
    let fi = f32(i & 1u) * 0.5;
    let fj = f32(j & 1u) * 0.5;
    for (var k = 0u; k < count; k++) {
        let b = params.hulls[k].texels;
        if layer_of(k) != layer || i < b.x || i > b.y || j < b.z || j > b.w {
            continue;
        }
        let a00 = lattice(k, ie, je);
        var top = a00;
        if fi > 0.0 {
            top = a00 + (lattice(k, ie + 2u, je) - a00) * fi;
        }
        var v = top;
        if fj > 0.0 {
            let a01 = lattice(k, ie, je + 2u);
            var bottom = a01;
            if fi > 0.0 {
                bottom = a01 + (lattice(k, ie + 2u, je + 2u) - a01) * fi;
            }
            v = top + (bottom - top) * fj;
        }
        cell = vec4<f32>(cell.x + v.x, max(cell.yzw, v.yzw));
    }
    cell *= edge(j) * edge(i);
    textureStore(dst, vec2<i32>(vec2<u32>(i, j)), layer, cell);
}

// A coarser level of map `gid.z`: the mean of four texels of the level below.
@compute @workgroup_size(8, 8)
fn downsample(@builtin(global_invocation_id) gid: vec3<u32>) {
    let n = textureDimensions(dst);
    if gid.x >= n.x || gid.y >= n.y {
        return;
    }
    let l = gid.z;
    let p = vec2<i32>(gid.xy) * 2;
    let sum = textureLoad(src, p, l, 0) + textureLoad(src, p + vec2<i32>(1, 0), l, 0)
        + textureLoad(src, p + vec2<i32>(0, 1), l, 0) + textureLoad(src, p + vec2<i32>(1, 1), l, 0);
    textureStore(dst, vec2<i32>(gid.xy), l, 0.25 * sum);
}
