use super::*;

/// How far beyond the outline the welling reaches at most (m): its spread at 6 m down
/// (`crossing_terms`).
const WELL_REACH: f32 = 14.0;
/// The welling's height (m) at which the water over the hull is fully pale.
const WELL_PALE: f32 = 0.3;
/// The film's depth (m) drawn at all, and fully white.
pub(super) const FILM_SHOWN: f32 = 0.03;
const FILM_WHITE: f32 = 0.2;
/// The rings round a surfacing hull: their speed (m/s; a hull faster than this leaves
/// them behind, none drawn round it), height (m) for the observed surfacing's shed water
/// and the most of that share.
const RING_SPEED: f32 = 2.2;
const RING_HEIGHT: f32 = 0.45;
const RING_MAX: f32 = 1.5;
/// The shed water's band beside the hull: its width (m) where it starts and its widening
/// per metre aft (*our choice*: a band about as wide as the casing, spreading like the
/// wake's foam).
const TRAIL_WIDTH: f32 = 2.0;
const TRAIL_SPREAD: f32 = 0.08;
/// Fraction of incident wave height reflected by the low casing, capped at run-up
/// (m). Beyond the lip the displaced water goes into a broader return trough.
const WAVE_REFLECTION: f32 = 0.55;
const RUNUP_LIMIT: f32 = 0.75;
/// Head lost per metre of deck crossed and head for full sheet coverage
/// (m). Our fits for a thin wash that retreats with the incident crest.
const SHEET_LOSS: f32 = 0.09;
const SHEET_HEAD: f32 = 0.12;

/// Waterline half breadth `x` metres behind the stem (as the wakes': a fine entry over the
/// first 15 %, narrower at the stern).
pub(crate) fn half_breadth(length: f32, beam: f32, x: f32) -> f32 {
    if !(0.0..=length).contains(&x) {
        return 0.0;
    }
    0.5 * beam
        * (x / (0.15 * length)).clamp(0.0, 1.0).sqrt()
        * (1.0 - 0.35 * smoothstep(0.85 * length, length, x))
}

/// The station of hull-frame `x` on a hull of length `l` ([`HullCutStations`]): the one at
/// or ahead of it and the share of the way to the next (the hull's ends held beyond them).
pub(super) fn station_at(l: f32, x: f32) -> (usize, f32) {
    let last = (STATIONS - 1) as f32;
    let s = (x / l).clamp(0.0, 1.0) * last;
    let i = (s.floor() as usize).min(STATIONS - 2);
    (i, s - i as f32)
}

/// Half breadth (m) of hull `h`'s waterline plan at hull-frame `x` (behind the stem) within
/// its length: its cut's stations, else the generic boat-like plan.
pub(crate) fn plan_half_breadth(h: &HullWater, x: f32) -> f32 {
    match &h.cut {
        Some(c) => {
            let (i, f) = station_at(h.length, x);
            let (a, b) = (c.stations[i].half_breadth, c.stations[i + 1].half_breadth);
            a + (b - a) * f
        }
        None => half_breadth(h.length, h.beam, x),
    }
}

/// Distance (m) from the waterplane's outline, negative inside, at hull-frame (x behind
/// the stem, y to the side): along the hull its plan, beyond its ends the distance to the
/// end's breadth (the generic plan ends in a point at the stem and 0.65 of the beam at the
/// stern).
fn outline_distance(h: &HullWater, x: f32, y: f32) -> f32 {
    let l = h.length;
    let (stem, stern) = match &h.cut {
        Some(c) => (
            c.stations[0].half_breadth,
            c.stations[STATIONS - 1].half_breadth,
        ),
        None => (0.0, 0.5 * h.beam * 0.65),
    };
    if x < 0.0 {
        return Vec2::new(x, (y.abs() - stem).max(0.0)).length();
    }
    if x > l {
        return Vec2::new(x - l, (y.abs() - stern).max(0.0)).length();
    }
    y.abs() - plan_half_breadth(h, x)
}

fn gauss(t: f32) -> f32 {
    (-t * t).exp()
}

/// Rising towards the surface with the deck still under (the water welling up).
fn rising(l: Local) -> bool {
    l.rise_rate > 0.05 && l.deck - l.wave < 0.5 && l.deck - l.wave > -6.0
}

/// Of a whole hull: its youngest crossing (s, at least 0) and whether any part of it rises
/// towards the surface (the bounds of its transient terms; `hull_map.wgsl` takes them from
/// the uniforms, `MapLayout::uniforms`).
pub(super) fn transients(h: &HullWater) -> (f32, bool) {
    let whole = Local::whole(h);
    match &h.cut {
        None => (whole.crossing_age.max(0.0), rising(whole)),
        Some(c) => c.stations.iter().fold((f32::INFINITY, false), |(a, r), s| {
            (
                a.min(s.crossing_age.max(0.0)),
                r || rising(Local::station(s)),
            )
        }),
    }
}

/// Height, foam and aerated water one hull adds at hull-frame (x m behind the stem, y m to
/// the side). Zero far ahead of the stem; zero everywhere when stopped and long settled.
/// `amp` is the hull's bow wave height ([`HullWater::bow_wave`]), `trail` its shed water
/// ([`trail`]). With a cut
/// ([`HullWater::cut`]) the plan is its stations', the steady wave system stands on the
/// part piercing the sea and the crossing looks are each station's, blended between the two
/// stations round `x`. `shaders/hull_map.wgsl` (`hull_sample`) computes the same: keep both
/// in step.
pub(super) fn hull_sample_amp(h: &HullWater, amp: f32, trail: &Trail, x: f32, y: f32) -> [f32; 4] {
    let (l, b) = (h.length, h.beam);
    // Most of the map lies outside every term below; this is most of its cost.
    let ay = y.abs();
    // The steady waves' frame: the part piercing the sea.
    let (wx, wl) = match &h.cut {
        Some(c) => (x - c.wet[0], h.wet_length()),
        None => (x, l),
    };
    // The steady wave system: nothing ahead of the bow wave, nor beyond the widest of its
    // terms (bow, trough, stern, the diverging crests' outer edge).
    let steady_out = wx < -0.12 * wl || {
        let bow_reach = if wx < 0.6 * wl {
            4.0 * (0.6 * b + 0.03 * wl)
        } else {
            0.0
        };
        let side_reach = if wx < 0.9 * wl { 4.0 * b } else { 5.0 * b };
        let crest = 0.5 * b + 0.45 * (wx - 0.05 * wl).max(0.0) + 2.0 + 0.03 * wl + MIN_FEATURE;
        ay > 0.5 * b + bow_reach.max(side_reach).max(crest)
    };
    let o = outline_distance(h, x, y);
    let outside = o.max(0.0);
    // A crossing: nothing beyond its rings and the foam and aerated water round the hull.
    let (age, any_rising) = transients(h);
    let transient_out = (age >= SETTLE_TIME || outside > 25.0 + 3.3 * age)
        && (!any_rising || outside > 2.5 * b + 0.3 * l + WELL_REACH);
    if steady_out && transient_out {
        return [0.0; 4];
    }
    let inside = 1.0 - smoothstep(-0.4, 0.3, o);
    let (mut height, mut foam) = (0.0f32, 0.0f32);

    // Under way: the steady wave system, full with the deck above the water, fading as
    // the hull goes under (its submerged wake is the shader's): the bow's waves with the
    // deck at the wet entry, the stern's with the deck at the wet part's back.
    let u = h.speed.max(0.0);
    let weights = steady_weights(h);
    if amp > 1e-4 && weights[0].max(weights[1]) > 0.0 && !steady_out {
        let (wave, white) = steady_terms(wl, b, amp, (wx, ay, outside), weights, h.bow_churn());
        height += wave;
        foam = foam.max(white.min(1.0) * smoothstep(1.0, 4.0, u));
    }
    let at = Point {
        x,
        ay,
        outside,
        inside,
        u,
    };
    let mut v = match &h.cut {
        None => local_terms(h, Local::whole(h), [height, foam], at),
        Some(c) => {
            let (i, f) = station_at(l, x);
            let (left, right) = (&c.stations[i], &c.stations[i + 1]);
            let a = local_terms(h, Local::station(left), [height, foam], at);
            let mut terms = a;
            if f > 0.0 {
                let next = local_terms(h, Local::station(right), [height, foam], at);
                terms = std::array::from_fn(|k| a[k] + (next[k] - a[k]) * f);
            }
            let mix = |a: f32, b: f32| a + (b - a) * f;
            let cross = mix(left.cross_wave, right.cross_wave);
            let side = (y / (ay - o).max(0.01)).clamp(-1.0, 1.0);
            let wave = mix(left.wave, right.wave) + side * cross;
            let deck = mix(left.deck, right.deck);
            run_up(wave, deck, b, o, inside, &mut terms);
            let pool = |s: &HullStation| {
                s.retained[0] + (s.retained[1] - s.retained[0]) * (0.5 + 0.5 * side)
            };
            runoff(
                mix(pool(left), pool(right)),
                deck - wave,
                outside,
                inside,
                &mut terms,
            );
            terms
        }
    };
    trail_terms(trail, (x, outside, inside), &mut v);
    v
}

/// The water shed off the decks falling behind a hull under way ([`Trail`]): aerated
/// water and broken foam in a band along its sides from where it broke the surface aft,
/// widening as it falls behind, and over the deck it runs along.
fn trail_terms(t: &Trail, (x, outside, inside): (f32, f32, f32), v: &mut [f32; 4]) {
    if t.strength <= 1e-3 || x < t.front - 3.0 || x > t.back + 6.0 {
        return;
    }
    let along = smoothstep(t.front - 3.0, t.front + 4.0, x)
        * (1.0 - smoothstep(t.back - 0.3 * (t.back - t.front), t.back + 6.0, x));
    let width = TRAIL_WIDTH + TRAIL_SPREAD * (x - t.front).max(0.0);
    let band = t.strength * along * (-outside / width).exp() * (1.0 - 0.6 * inside);
    v[1] = v[1].max(band.min(1.0));
    v[2] = v[2].max(band.min(1.0));
}

/// A point of a hull's footprint: hull-frame `x`, `ay` = |y|, the distance `outside` its
/// outline, its `inside` share, and the hull's speed `u`.
#[derive(Debug, Clone, Copy)]
struct Point {
    x: f32,
    ay: f32,
    outside: f32,
    inside: f32,
    u: f32,
}

/// The terms of a hull's footprint that follow its deck, vertical speed and crossing
/// (`local`): the crossing looks, the waves washing along the waterline, the hull hiding the
/// water inside its waterline, the water left on its deck and the contact shading, on top of
/// the steady waves' height and foam (`base`).
fn local_terms(h: &HullWater, local: Local, base: [f32; 2], p: Point) -> [f32; 4] {
    let b = h.beam;
    let freeboard = local.deck - local.wave;
    let piercing = smoothstep(-2.0, 0.3, freeboard);
    // The steady system can span several crests. Suppress the local heap over a
    // drowned section without abruptly ending the travelling waves farther out.
    let near = (-p.outside / b).exp();
    let exposed = 1.0 - near * (1.0 - piercing);
    let mut acc = Terms {
        height: base[0] * exposed,
        foam: base[1] * exposed,
        aerated: 0.0,
        film: None,
    };
    crossing_terms(h, local, (p.x, p.ay, p.outside, p.inside), &mut acc);
    let Terms {
        mut height,
        mut foam,
        mut aerated,
        film,
    } = acc;
    // Waves washing along the waterline, at rest or under way: broken white water against
    // the side, a band about a metre and a half wide (two boats stopped in a 10 m/s wind
    // and in a storm: a faint rim of disturbed water at the waterline, some white water
    // round the hull in the storm).
    if h.wash > 0.0 {
        let rim = h.wash
            * smoothstep(-1.0, 0.3, freeboard)
            * (-p.outside / (0.8 + 0.06 * b)).exp()
            * (1.0 - p.inside);
        foam = foam.max(0.9 * rim);
        aerated = aerated.max(rim);
    }
    // Mask a crest progressively as the casing breaks through.
    if height > 0.0 {
        height *= 1.0 - p.inside * smoothstep(-0.25, 0.15, freeboard);
    }
    if let Some(level) = film {
        height = height.max(level * p.inside);
    }
    let contact = piercing
        * smoothstep(0.0, 2.0, p.u)
        * (1.0 - smoothstep(0.0, (0.45 * b).clamp(2.0, 5.0), p.outside));
    [
        height,
        foam.clamp(0.0, 1.0),
        aerated.clamp(0.0, 1.0),
        contact,
    ]
}

/// The water on the deck detaches from a receding wave. Beyond the
/// attached reach the wet paint and streams carry the flow to the sea.
fn runoff(depth: f32, free: f32, outside: f32, inside: f32, v: &mut [f32; 4]) {
    if depth <= 0.0 {
        return;
    }
    let wet = smoothstep(0.0, FILM_SHOWN, depth) * smoothstep(-0.4, 0.0, free);
    let joined = 1.0 - smoothstep(0.25, 0.75, free);
    let sheet = (free + depth).max(0.0);
    let edge = gauss(outside / 1.5) * wet * (1.0 - inside);
    v[0] += (sheet - v[0]).max(0.0) * inside * joined * wet + depth * edge;
    let broken = depth / FILM_WHITE * (inside * joined * wet + edge);
    v[1] = v[1].max(broken);
    v[2] = v[2].max(broken);
}

pub(super) fn crest_rise(wave: f32, freeboard: f32) -> f32 {
    (WAVE_REFLECTION * wave).clamp(0.0, RUNUP_LIMIT) * smoothstep(-2.0, 0.3, freeboard)
}

/// Incident wave at the posed side, after the hull masks the steady waves.
/// The water can only cross as much deck as its remaining head clears.
/// Merge with water already draining from a surfacing boat.
fn run_up(wave: f32, deck: f32, beam: f32, offset: f32, inside: f32, v: &mut [f32; 4]) {
    let freeboard = deck - wave;
    let rise = crest_rise(wave, freeboard);
    if rise <= 0.0 {
        return;
    }
    let r = offset.max(0.0) / (0.32 * beam).max(1.5);
    let lip = gauss(r);
    let head = (rise + SHEET_LOSS * offset.min(0.0)).max(0.0);
    let spill = smoothstep(0.0, SHEET_HEAD, head - freeboard);
    let outside = rise * (lip - 0.4 * gauss((r - 2.0) / 1.4));
    v[0] += outside * (1.0 - inside) + (head - v[0]).max(0.0) * spill * inside;
    let broken = (rise / RUNUP_LIMIT) * lip * (1.0 - inside * (1.0 - spill));
    v[1] = v[1].max(broken);
    v[2] = v[2].max(broken);
}

/// How much of the steady wave system stands, fading as the deck goes under: of the bow's
/// waves (the bow crest and the bow shoulder's diverging crests) with the deck at the wet
/// entry, of the stern's (the trough, the stern wave and the stern shoulder's crests) with
/// the deck at the wet part's back (no cut: the whole hull's deck). A bow breaking the
/// surface under way raises its bow wave while the rest is still under; a bow going under
/// drives it on up the fore deck. `hull_map.wgsl` takes them from the uniforms.
pub(super) fn steady_weights(h: &HullWater) -> [f32; 2] {
    let weight = |deck: f32| smoothstep(-2.0, 0.3, deck);
    match &h.cut {
        None => [weight(h.deck); 2],
        Some(c) => c.wet.map(|x| {
            let (i, f) = station_at(h.length, x);
            let margin = |s: HullStation| s.deck - s.wave;
            let (a, b) = (margin(c.stations[i]), margin(c.stations[i + 1]));
            weight(a + (b - a) * f)
        }),
    }
}

/// The steady wave system's terms of a hull of length `l` and beam `b` at hull-frame (x, y)
/// with `ay` = |y| and `outside` the distance outside the outline, the bow's and the
/// stern's waves weighted by `[fore, aft]` ([`steady_weights`]): the wave height and the
/// share of white water (before the speed share). `churn` ([`HullWater::bow_churn`]): a
/// churning bow wave is white over more of the heaped water than a smooth crest, which
/// whitens only on its top close against the side.
fn steady_terms(
    l: f32,
    b: f32,
    amp: f32,
    (x, ay, outside): (f32, f32, f32),
    [fore, aft]: [f32; 2],
    churn: f32,
) -> (f32, f32) {
    // Each term only where it is not negligible (most of the map lies outside all of
    // them; this is most of the map's cost). Lengths along the hull no shorter than
    // MIN_FEATURE: a short hull's crests stay as wide as the map can hold.
    let along = (0.07 * l).max(MIN_FEATURE);
    // The bow wave: water heaped against the stem and the bow shoulders.
    // Steep on its outer face (the heaped water seen from the side, foam on its face).
    let bow_scale = 0.35 * b + 0.02 * l;
    // Steep at the stem, a long crest heaped along the fore body behind it (the water
    // piled against the sides from the stem to about the tower, the casing awash in
    // it: the observer's screenshots of the original at 16 kn).
    let bow = if x < 0.6 * l && outside < 4.0 * bow_scale {
        let crest_x = (0.1 * l).max(0.5 * along);
        let run = if x < crest_x {
            along
        } else {
            (0.2 * l).max(along)
        };
        let bow_x = gauss((x - crest_x) / run);
        amp * bow_x * (-outside / bow_scale).exp()
    } else {
        0.0
    };
    // The trough along the sides amidships.
    let trough = if x > 0.3 * l && x < 0.92 * l && outside < 4.0 * b {
        let mid = smoothstep(0.3 * l, 0.45 * l, x) * (1.0 - smoothstep(0.8 * l, 0.92 * l, x));
        -0.45 * amp * mid * (-outside / (0.9 * b)).exp()
    } else {
        0.0
    };
    // The stern wave rising behind the hull, its crest a crest length behind the stern
    // (rising from the transom, not stepping up beside it: a step is more than the
    // ocean's mesh can draw).
    let stern_x = l + along;
    let stern = if (x - stern_x).abs() < 3.5 * along && ay < 5.0 * b {
        // Rounded on the centre line (no cusp for the mesh to clip).
        let across = (ay * ay + 0.25 * b * b).sqrt() - 0.5 * b;
        0.5 * amp * gauss((x - stern_x) / along) * (-across / (1.3 * b)).exp()
    } else {
        0.0
    };
    // Diverging crests from the bow and stern shoulders, about 20° off the track, low
    // and decaying with distance (the slopes of the full pattern are the shader's).
    let mut diverging = 0.0;
    for (start, side, share) in [(0.05 * l, 0.5 * b, 0.44 * fore), (l, 0.35 * b, 0.32 * aft)] {
        let d = x - start;
        let crest = side + 0.36 * d;
        let w = 0.5 * MIN_FEATURE + 0.01 * l + 0.03 * d;
        // Only near the crest (and the trough just inside it).
        if d > 0.0 && ay > crest - 4.5 * w && ay < crest + 2.5 * w {
            let decay = (l / (l + d)).sqrt() * (-d / (2.5 * l)).exp() * smoothstep(0.0, 0.1 * l, d);
            diverging += share
                * amp
                * decay
                * (gauss((ay - crest) / w) - 0.5 * gauss((ay - crest + 1.6 * w) / w));
        }
    }
    let wave = fore * bow + aft * (trough + stern) + diverging;
    // Nothing far ahead of the stem: the bow wave's own reach is a few metres.
    let ahead = smoothstep(-0.12 * l, -0.02 * l, x);
    // White water on the water heaped along the fore body (its face towards a camera
    // near the water carries the foam: the original at 16–17 kn, the observer's
    // screenshots) and on the stern wave's top.
    // (Only on the crest close against the side: spread out to where the heaped water
    // is a tenth of its height it drew a rounded white blob round the bow, the shader's
    // hull foam does the rest: `documentation/rendering/effects/wakes.md`, "Hull foam".)
    let crest = bow / (amp + 1e-4);
    let smooth = 0.8 * smoothstep(0.55, 0.85, crest);
    let churned = 0.95 * smoothstep(0.3, 0.7, crest);
    let white = fore * (smooth + (churned - smooth) * churn) * ahead
        + aft * 0.4 * (stern / (0.45 * amp + 1e-4) - 0.7).clamp(0.0, 1.0);
    (wave * ahead, white)
}

/// The terms a hull adds at one point, before its clamps.
struct Terms {
    height: f32,
    foam: f32,
    aerated: f32,
    /// Water left on the deck just after it broke the surface (m above the sea level).
    film: Option<f32>,
}

/// The surfacing and diving terms of hull `h` with the deck, vertical speed and crossing
/// `local` at hull-frame (x, y) with `ay` = |y|, the distance `outside` its outline and its
/// `inside` share: the water welling up over the hull, the foam and rings of a surfaced
/// hull, the white water over a diving one.
fn crossing_terms(
    h: &HullWater,
    local: Local,
    (x, ay, outside, inside): (f32, f32, f32, f32),
    acc: &mut Terms,
) {
    let (l, b) = (h.length, h.beam);
    let Terms {
        mut height,
        mut foam,
        mut aerated,
        mut film,
    } = *acc;
    let deck = local.deck - local.wave;
    let t = local.crossing_age.max(0.0);
    let looks = looks_of(h, local);
    // Surfacing, before the deck breaks the surface: water welling up over the hull, as
    // wide as the hull and the water over it.
    if looks.welling > 0.0 {
        let spread = 0.5 * b + (-deck).max(0.0) + 1.0;
        let footprint = gauss(outside / spread);
        height += looks.welling * footprint;
        // Pale, churned water over the hull, the first foam as the casing nears the top.
        let strength = (looks.welling / WELL_PALE).min(1.0);
        aerated = aerated.max(strength * footprint);
        foam = foam.max(smoothstep(-1.5, 0.3, deck) * 0.7 * strength * footprint);
    }
    if t < SETTLE_TIME {
        let fade = 1.0 - smoothstep(0.6 * SETTLE_TIME, SETTLE_TIME, t);
        if local.deck >= 0.0 {
            // Surfaced: the water it carried out runs off the deck and casing into foam
            // hugging the hull; stopped, rings spread from it all round (under way the
            // shed water falls behind instead: the trail).
            let shed = looks.shed;
            let off = shed.min(1.0) * (-t / 4.0).exp() * (-outside / 2.5).exp();
            foam = foam.max(off * fade);
            // The water still on the casing, draining over its edges (drawn as the sea's
            // surface over the deck, white).
            if looks.film > FILM_SHOWN {
                let draining = smoothstep(FILM_SHOWN, 2.0 * FILM_SHOWN, looks.film);
                // A trough can pull away from the sheet. Bridge at most one film
                // depth of extra drop, leaving the rest to the falling streams.
                let support = deck.min(local.deck + looks.film);
                film = Some((support + looks.film).max(0.0) * draining);
                foam = foam.max(inside * (looks.film / FILM_WHITE).min(1.0));
                // Runoff piles up just beyond the casing before joining the wake.
                let runoff = looks.film * draining * smoothstep(-0.5, 0.0, deck);
                height += runoff * (1.0 - inside) * gauss(outside / 2.0);
            }
            aerated = aerated.max(shed.min(1.0) * (-t / 8.0).exp() * (-outside / 6.0).exp() * fade);
            let stopped = (1.0 - h.speed.max(0.0) / RING_SPEED).max(0.0);
            let r = 1.0 + RING_SPEED * t;
            let w = 1.5 + 0.35 * t;
            let amp = RING_HEIGHT
                * shed.min(RING_MAX)
                * stopped
                * (b / 6.0).clamp(0.5, 1.5)
                * (-t / 6.0).exp()
                * fade;
            let ring = gauss((outside - r) / w) - 0.6 * gauss((outside - r + 1.8 * w) / w);
            height += amp * ring * (1.0 - inside);
            foam = foam.max(
                0.6 * shed.min(1.0) * stopped * (-t / 3.0).exp() * gauss((outside - r) / w) * fade,
            );
        } else {
            // Diving: white water washing over the deck as it goes under, the sea closing
            // over the hull (a pale patch of churned water),
            // as violent as the sea closed over it.
            let white = looks.white;
            let shallow = 1.0 - smoothstep(0.0, 4.0, -deck);
            let over = gauss(ay / (0.5 * b + 1.0))
                * smoothstep(-0.05 * l, 0.05 * l, x)
                * (1.0 - smoothstep(0.95 * l, 1.1 * l, x));
            foam = foam.max(0.8 * white * shallow * over * (-t / 10.0).exp() * fade);
            let pale = 0.25 + 0.75 * white;
            aerated = aerated.max(pale * shallow.max(0.4 * (-t / 15.0).exp()) * over * fade);
            let sink = (-local.rise_rate).clamp(0.0, 1.5);
            // Return the central drawdown as two converging shoulders. Their
            // combined cross-sectional area matches the displaced Gaussian.
            let width = 0.5 * b + 1.0;
            let front = (0.5 * b - RING_SPEED * t).max(0.0);
            let shoulder =
                gauss((ay - front) / (0.5 * width)) + gauss((ay + front) / (0.5 * width));
            let closing = white
                * shallow
                * (-t / 2.0).exp()
                * fade
                * smoothstep(0.0, 0.5 * b, x)
                * (1.0 - smoothstep(l - 0.5 * b, l, x));
            height += 0.25 * sink * (closing * shoulder - shallow * over);
            foam = foam.max(closing * shoulder);
            // The sea closing behind the tower as its top goes under.
            if h.tower_height > 0.0 {
                let top = deck + h.tower_height;
                let closing = (1.0 - smoothstep(0.0, 2.5, -top)) * smoothstep(-1.0, 0.0, -top);
                let tx = 0.5 * l - h.tower;
                let s = gauss((x - tx - 3.0) / 6.0) * gauss(ay / 2.5);
                foam = foam.max(0.9 * pale * closing * s);
                height += 0.3 * white * closing * s;
            }
            // A low ring drawn in towards the hull.
            let r = (12.0 - 2.0 * t).max(0.0);
            height -= 0.15 * white * (-t / 5.0).exp() * gauss((outside - r) / 2.0) * shallow * fade;
        }
    }
    *acc = Terms {
        height,
        foam,
        aerated,
        film,
    };
}

/// The height (m) hull `h` alone adds to the sea at render-frame (x, z): its footprint as the
/// map holds it, without the map's texels, mips or edge fade. The game times the crossings
/// of the hulls' stream nodes against the sea as drawn (`opensh_present::hull_streams`).
pub fn hull_water_height(h: &HullWater, x: f32, z: f32) -> f32 {
    let fwd = heading_forward(h.heading);
    let side = Vec2::new(-fwd.y, fwd.x);
    let bow = Vec2::new(h.position.x, h.position.z) + fwd * (0.5 * h.length);
    let q = Vec2::new(x, z) - bow;
    hull_sample_amp(h, h.bow_wave(), &trail(h), -q.dot(fwd), q.dot(side))[0]
}

/// Reach of a hull's map entries ahead of, behind and beside it (m).
pub(super) fn reach(h: &HullWater) -> (f32, f32, f32) {
    let l = h.length;
    // The rings of a recent crossing (none once settled).
    let rings = if h.crossing_age < SETTLE_TIME {
        1.0 + 2.2 * h.crossing_age.max(0.0) + 6.0
    } else {
        6.0
    };
    (
        0.15 * l + rings,
        1.8 * l + rings,
        (0.7 * l).max(4.0 * h.beam) + rings,
    )
}
