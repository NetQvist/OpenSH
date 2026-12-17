use super::*;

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

/// The deck, vertical speed and crossing a crossing look is drawn from: the whole hull's
/// (no cut) or one station's.
#[derive(Debug, Clone, Copy)]
struct Local {
    deck: f32,
    rise_rate: f32,
    crossing_age: f32,
}

impl From<HullStation> for Local {
    fn from(s: HullStation) -> Self {
        Self {
            deck: s.deck,
            rise_rate: s.rise_rate,
            crossing_age: s.crossing_age,
        }
    }
}

/// Rising towards the surface with the deck still under (the water welling up).
fn rising(l: Local) -> bool {
    l.rise_rate > 0.05 && l.deck < 0.5 && l.deck > -6.0
}

/// Of a whole hull: its youngest crossing (s, at least 0) and whether any part of it rises
/// towards the surface (the bounds of its transient terms; `hull_map.wgsl` takes them from
/// the uniforms, `MapLayout::uniforms`).
pub(super) fn transients(h: &HullWater) -> (f32, bool) {
    let whole = Local {
        deck: h.deck,
        rise_rate: h.rise_rate,
        crossing_age: h.crossing_age,
    };
    match &h.cut {
        None => (whole.crossing_age.max(0.0), rising(whole)),
        Some(c) => c.stations.iter().fold((f32::INFINITY, false), |(a, r), s| {
            (a.min(s.crossing_age.max(0.0)), r || rising((*s).into()))
        }),
    }
}

/// Height, foam and aerated water one hull adds at hull-frame (x m behind the stem, y m to
/// the side). Zero far ahead of the stem; zero everywhere when stopped and long settled.
/// `amp` is the hull's bow wave height ([`bow_wave_height`] of its wet length). With a cut
/// ([`HullWater::cut`]) the plan is its stations', the steady wave system stands on the
/// part piercing the sea and the crossing looks are each station's, blended between the two
/// stations round `x`. `shaders/hull_map.wgsl` (`hull_sample`) computes the same: keep both
/// in step.
pub(super) fn hull_sample_amp(h: &HullWater, amp: f32, x: f32, y: f32) -> [f32; 4] {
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
        && (!any_rising || outside > 2.5 * b + 0.3 * l);
    if steady_out && transient_out {
        return [0.0; 4];
    }
    let inside = 1.0 - smoothstep(-0.4, 0.3, o);
    let (mut height, mut foam) = (0.0f32, 0.0f32);

    // Under way: the steady wave system, full with the deck above the water, fading as
    // the hull goes under (its submerged wake is the shader's).
    let u = h.speed.max(0.0);
    let steady = smoothstep(-2.0, 0.3, h.deck);
    if amp > 1e-4 && steady > 0.0 && !steady_out {
        let (wave, ahead, white) = steady_terms(wl, b, amp, (wx, ay, outside));
        height += steady * wave * ahead;
        foam = foam.max(steady * white.min(1.0) * smoothstep(1.0, 4.0, u));
    }
    let at = Point {
        x,
        ay,
        outside,
        inside,
        u,
    };
    match &h.cut {
        None => local_terms(
            h,
            Local {
                deck: h.deck,
                rise_rate: h.rise_rate,
                crossing_age: h.crossing_age,
            },
            [height, foam],
            at,
        ),
        Some(c) => {
            let (i, f) = station_at(l, x);
            let a = local_terms(h, c.stations[i].into(), [height, foam], at);
            if f > 0.0 {
                let next = local_terms(h, c.stations[i + 1].into(), [height, foam], at);
                std::array::from_fn(|k| a[k] + (next[k] - a[k]) * f)
            } else {
                a
            }
        }
    }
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
    let mut acc = Terms {
        height: base[0],
        foam: base[1],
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
    // the side, a band about a metre and a half wide (observed in the original stock game,
    // two boats stopped in a 10 m/s wind and in a storm: a faint rim of disturbed water at
    // the waterline, some white water round the hull in the storm,
    // `notes/observed/presentation/wake.md`).
    if h.wash > 0.0 {
        let rim = h.wash
            * smoothstep(-1.0, 0.3, local.deck)
            * (-p.outside / (0.8 + 0.06 * b)).exp()
            * (1.0 - p.inside);
        foam = foam.max(0.9 * rim);
        aerated = aerated.max(rim);
    }
    // The hull hides the water inside its waterline: no crest pokes through the deck.
    if height > 0.0 && local.deck > 0.0 {
        height *= 1.0 - p.inside;
    }
    if let Some(level) = film {
        height = height.max(level * p.inside);
    }
    let contact = smoothstep(-2.0, 0.3, local.deck)
        * smoothstep(0.0, 2.0, p.u)
        * (1.0 - smoothstep(0.0, (0.45 * b).clamp(2.0, 5.0), p.outside));
    [
        height,
        foam.clamp(0.0, 1.0),
        aerated.clamp(0.0, 1.0),
        contact,
    ]
}

/// The steady wave system's terms of a hull of length `l` and beam `b` at hull-frame (x, y)
/// with `ay` = |y| and `outside` the distance outside the outline: the wave height before
/// the fade ahead of the stem, that fade, and the share of white water (before the speed
/// and steady shares).
fn steady_terms(l: f32, b: f32, amp: f32, (x, ay, outside): (f32, f32, f32)) -> (f32, f32, f32) {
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
    for (start, side, share) in [(0.05 * l, 0.5 * b, 0.44), (l, 0.35 * b, 0.32)] {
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
    let wave = bow + trough + stern + diverging;
    // Nothing far ahead of the stem: the bow wave's own reach is a few metres.
    let ahead = smoothstep(-0.12 * l, -0.02 * l, x);
    // White water on the water heaped along the fore body (its face towards a camera
    // near the water carries the foam: the original at 16–17 kn, the observer's
    // screenshots) and on the stern wave's top.
    // (Only on the crest close against the side: spread out to where the heaped water
    // is a tenth of its height it drew a rounded white blob round the bow, the shader's
    // hull foam does the rest: `documentation/rendering/effects/wakes.md`, "Hull foam".)
    let white = 0.8 * smoothstep(0.55, 0.85, bow / (amp + 1e-4)) * ahead
        + 0.4 * (stern / (0.45 * amp + 1e-4) - 0.7).clamp(0.0, 1.0);
    (wave, ahead, white)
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
    let deck = local.deck;
    let t = local.crossing_age.max(0.0);
    // Surfacing, before the deck breaks the surface: water welling up over the hull.
    if rising(local) {
        let footprint = gauss((x - 0.5 * l) / (0.45 * l)) * gauss(ay / (0.8 * b + 2.0));
        let lift = 0.6 * local.rise_rate.min(1.5) * (deck.min(0.0) / 3.0).exp();
        height += lift * footprint;
        // Pale, churned water over the hull, the first foam as the casing nears the top.
        aerated = aerated.max((3.0 * lift).min(1.0) * footprint);
        foam = foam.max(smoothstep(-1.5, 0.3, deck) * 0.7 * footprint);
    }
    if t < SETTLE_TIME {
        let fade = 1.0 - smoothstep(0.6 * SETTLE_TIME, SETTLE_TIME, t);
        if deck >= 0.0 {
            // Surfaced: water streaming off deck and casing into a ring of foam hugging
            // the hull, rings spreading out and settling.
            let off = (-t / 4.0).exp() * (-outside / 2.5).exp();
            foam = foam.max(off * fade);
            // A sheet of water on the casing, draining over its edges within a few seconds
            // (drawn as the sea's surface over the deck, white).
            let depth = 0.45 * (-t / 1.5).exp();
            if depth > 0.03 {
                film = Some(deck + depth);
                foam = foam.max(inside * (-t / 2.5).exp());
            }
            aerated = aerated.max((-t / 8.0).exp() * (-outside / 6.0).exp() * fade);
            let r = 1.0 + 2.2 * t;
            let w = 1.5 + 0.35 * t;
            let amp = 0.45 * (b / 6.0).clamp(0.5, 1.5) * (-t / 6.0).exp() * fade;
            let ring = gauss((outside - r) / w) - 0.6 * gauss((outside - r + 1.8 * w) / w);
            height += amp * ring * (1.0 - inside);
            foam = foam.max(0.6 * (-t / 3.0).exp() * gauss((outside - r) / w) * fade);
        } else {
            // Diving: white water washing over the deck as it goes under, the sea closing
            // over the hull (a pale patch of churned water, `notes/observed/handling/diving.md`).
            let shallow = 1.0 - smoothstep(0.0, 4.0, -deck);
            let over = gauss(ay / (0.5 * b + 1.0))
                * smoothstep(-0.05 * l, 0.05 * l, x)
                * (1.0 - smoothstep(0.95 * l, 1.1 * l, x));
            foam = foam.max(0.8 * shallow * over * (-t / 10.0).exp() * fade);
            aerated = aerated.max(shallow.max(0.4 * (-t / 15.0).exp()) * over * fade);
            let sink = (-local.rise_rate).clamp(0.0, 1.5);
            height -= 0.25 * sink * shallow * over;
            // The sea closing behind the tower as its top goes under.
            if h.tower_height > 0.0 {
                let top = deck + h.tower_height;
                let closing = (1.0 - smoothstep(0.0, 2.5, -top)) * smoothstep(-1.0, 0.0, -top);
                let tx = 0.5 * l - h.tower;
                let s = gauss((x - tx - 3.0) / 6.0) * gauss(ay / 2.5);
                foam = foam.max(0.9 * closing * s);
                height += 0.3 * closing * s;
            }
            // A low ring drawn in towards the hull.
            let r = (12.0 - 2.0 * t).max(0.0);
            height -= 0.15 * (-t / 5.0).exp() * gauss((outside - r) / 2.0) * shallow * fade;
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
    let amp = bow_wave_height(h.speed.max(0.0), h.wet_length(), h.beam);
    hull_sample_amp(h, amp, -q.dot(fwd), q.dot(side))[0]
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
