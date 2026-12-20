//! How strong each station's crossing looks are, from its own motion through the surface
//! (`documentation/rendering/hulls-in-water.md`, "From the motion"): the speed at which the
//! hull meets the water there (its rise or sink and the share of the forward speed normal to
//! the inclined hull), how deep it still lies, how much water it carries out and how fast
//! that drains. Simple physics with a few fitted constants (*our fit*, to the observed rise
//! of about 1.2 m/s drawing the old fixed look, and to the stills of the five cases). The
//! map ([`super::hull_sample_amp`], `hull_map.wgsl`), the draining and thrown particles and
//! the stream sets' rates all read them.

use super::*;

/// The rise and sink of a boat through the surface (m/s, tuned): the crossing speed of a hull whose crossing was
/// not measured (no cut), and the speed at which the old fixed looks were drawn.
pub const REFERENCE_RATE: f32 = 1.2;
/// The casing's deck half breadth as a share of the beam (*our choice*: about 1.5 m on a
/// Type VIIC of 6.2 m).
pub(super) const DECK_SHARE: f32 = 0.25;
/// Welling: the dome's height for a body rising at `v` with its top `D` under, `K v (R / (R
/// + D))² √(2 (R + D) / g)`, R half the beam (the surface's rise over a rising cylinder,
/// the doublet's `v R² / r²`, kept for the time a hump that wide takes to slump, `√(W / g)`).
const WELL_GAIN: f32 = 0.8;
/// Highest dome (m).
pub const WELL_MAX: f32 = 1.0;
/// Water left on the deck as it breaks the surface at `v`: the depth `h` that drains off
/// its half breadth `b` in the time the deck takes to rise through it, `h / v = b / √(g
/// h)`, so `h = K (v b / √g)^⅔`.
const FILM_GAIN: f32 = 0.65;
/// Deepest water on the deck (m).
pub const FILM_MAX: f32 = 0.8;
/// The film the observed 1.2 m/s rise leaves (m): the old fixed sheet's depth; the shed
/// water's share is the film over this.
const FILM_REFERENCE: f32 = 0.45;
/// The film drains off the deck in `K b / (√(g h) + C u)` seconds: over the sides at the
/// gravity-wave speed of its depth, and aft with the flow over the deck at speed.
const DRAIN_GAIN: f32 = 2.0;
const DRAIN_FLOW: f32 = 0.5;
/// White water of a crossing: `1 − e^(−(v / V)²)` of the speed `v` the hull meets the
/// water at (break: rise; closing over: sink and the flow over the deck).
const WHITE_SPEED: f32 = 1.0;
/// Share of the forward speed that flows over a deck going under (the sea closing over it).
const CLOSE_FLOW: f32 = 0.2;
/// The shed water's trail: falls behind the hull at the forward speed, fading over this
/// (s); only under way (`smoothstep(0.5, 2 m/s, u)`).
const TRAIL_TIME: f32 = 12.0;
/// The shed water of a station counts for the trail this long after its break (s).
const SHED_TIME: f32 = 3.0;

/// A station's motion against the surface, the input of the laws: its deck now, its
/// vertical speed and crossing, and how it crossed (whole hull: the hull's own, crossing at
/// [`REFERENCE_RATE`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Local {
    pub deck: f32,
    /// The drawn wave's rise against this station, after the hull's own wave motion.
    pub wave: f32,
    pub rise_rate: f32,
    pub crossing_age: f32,
    /// Vertical speed (m/s, up) through the surface when it crossed, the forward speed and
    /// the pitch then.
    pub crossing_rate: f32,
    pub crossing_speed: f32,
    pub crossing_pitch: f32,
}

impl Local {
    /// Station `s` of a cut.
    pub fn station(s: &HullStation) -> Self {
        Self {
            deck: s.deck,
            wave: s.wave,
            rise_rate: s.rise_rate,
            crossing_age: s.crossing_age,
            crossing_rate: s.crossing_rate,
            crossing_speed: s.crossing_speed,
            crossing_pitch: s.crossing_pitch,
        }
    }

    /// The whole hull `h` (no cut): its crossing taken at the observed rate.
    pub fn whole(h: &HullWater) -> Self {
        Self {
            deck: h.deck,
            wave: 0.0,
            rise_rate: h.rise_rate,
            crossing_age: h.crossing_age,
            crossing_rate: REFERENCE_RATE.copysign(h.deck),
            crossing_speed: h.speed.max(0.0),
            crossing_pitch: h.pitch,
        }
    }
}

/// The strengths of one station's looks this frame ([`looks`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Looks {
    /// Height (m) of the water welling up over it before its deck breaks the surface.
    pub welling: f32,
    /// Depth (m) of the water still on its deck after the break.
    pub film: f32,
    /// The water it shed off its deck, as a share of the observed surfacing's (0 … 1.8):
    /// the foam round the hull, the aerated water and the rings.
    pub shed: f32,
    /// How violent its crossing was (0 … 1): the white sheet of the break, or the sea
    /// closing over it as it went under.
    pub white: f32,
}

impl Looks {
    pub fn to_array(self) -> [f32; 4] {
        [self.welling, self.film, self.shed, self.white]
    }
}

/// The speed (m/s) at which a hull rising (or sinking) at `w` with the forward speed `u`
/// and pitch `pitch` meets the water: the vertical speed and the forward speed's share
/// normal to the inclined hull, `√(w² + (u sin θ)²)`.
pub fn normal_speed(w: f32, u: f32, pitch: f32) -> f32 {
    let n = u.max(0.0) * pitch.sin();
    (w * w + n * n).sqrt()
}

/// Height (m) of the dome over a station whose deck is `deck` m from the surface (negative:
/// under), rising at `w` with forward speed `u` and pitch `pitch`, on a hull of `beam`; 0
/// unless it rises towards the surface with its deck still under.
pub fn welling(deck: f32, w: f32, u: f32, pitch: f32, beam: f32) -> f32 {
    if !(w > 0.05 && deck < 0.5 && deck > -6.0) {
        return 0.0;
    }
    let r = 0.5 * beam.max(0.5);
    let d = r + (-deck).max(0.0);
    let v = normal_speed(w, u, pitch);
    let dome = (WELL_GAIN * v * (r / d) * (r / d) * (2.0 * d / G).sqrt()).min(WELL_MAX);
    dome * smoothstep(-6.0, -5.0, deck) * (1.0 - smoothstep(0.0, 0.5, deck))
}

/// Depth (m) of the water a deck of a hull of `beam` carries out of the sea when it breaks
/// the surface at the speed `v` ([`normal_speed`]).
pub fn film_depth(v: f32, beam: f32) -> f32 {
    let b = DECK_SHARE * beam.max(0.5);
    (FILM_GAIN * (v.max(0.0) * b / G.sqrt()).powf(2.0 / 3.0)).min(FILM_MAX)
}

/// Seconds the water of depth `film` takes to drain off a deck of a hull of `beam` moving
/// at `u`.
pub fn drain_time(film: f32, u: f32, beam: f32) -> f32 {
    let b = DECK_SHARE * beam.max(0.5);
    DRAIN_GAIN * b / ((G * film.max(1e-3)).sqrt() + DRAIN_FLOW * u.max(0.0))
}

/// White water (0 … 1) of the hull meeting the water at `v` m/s.
pub fn white(v: f32) -> f32 {
    1.0 - (-(v / WHITE_SPEED) * (v / WHITE_SPEED)).exp()
}

/// The speed (m/s) at which the sea closes over a deck going under at `w` (< 0) with the
/// forward speed `u` and pitch `pitch`: its sink, the forward speed's normal share and the
/// flow over the deck.
pub fn closing_speed(w: f32, u: f32, pitch: f32) -> f32 {
    let over = CLOSE_FLOW * u.max(0.0);
    let n = normal_speed(w, u, pitch);
    (n * n + over * over).sqrt()
}

/// The looks of station `l` of a hull of `beam` moving at `u` with pitch `pitch` now.
pub fn looks(l: Local, u: f32, pitch: f32, beam: f32) -> Looks {
    let welling = welling(l.deck - l.wave, l.rise_rate, u, pitch, beam);
    let t = l.crossing_age.max(0.0);
    if t >= SETTLE_TIME {
        return Looks {
            welling,
            ..Looks::default()
        };
    }
    if l.deck >= 0.0 {
        // Out: it broke the surface `t` s ago at its crossing speed.
        let v = normal_speed(l.crossing_rate.max(0.0), l.crossing_speed, l.crossing_pitch);
        let film0 = film_depth(v, beam);
        let film = film0 * (-t / drain_time(film0, l.crossing_speed, beam)).exp();
        Looks {
            welling,
            film,
            shed: film0 / FILM_REFERENCE,
            white: white(v),
        }
    } else {
        let v = closing_speed(l.crossing_rate.min(0.0), l.crossing_speed, l.crossing_pitch);
        Looks {
            welling,
            white: white(v),
            ..Looks::default()
        }
    }
}

/// The looks of a hull's point at the station `l` (its cut's, or the whole hull's).
pub(super) fn looks_of(h: &HullWater, l: Local) -> Looks {
    looks(l, h.speed.max(0.0), h.pitch, h.beam)
}

/// Least share of the data's rate a stream set's node pours at (*our choice*: a boat
/// coming up slowly still drains her casing, only thinner).
const STREAM_MIN: f32 = 0.2;

/// Share of the data's rate (0 … 1) at which a stream set's node coming out of the sea
/// `x` m behind hull `h`'s stem pours: the water its station carries out against the
/// observed surfacing's (whose look the data's rates draw), by the speed it broke the
/// surface at, or while still under or long out, the speed it rises at now. A hull without
/// a cut, and nodes going under (the data's own speed windows gate those): 1.
pub fn stream_strength(h: &HullWater, x: f32) -> f32 {
    let Some(c) = &h.cut else {
        return 1.0;
    };
    let (i, f) = station_at(h.length, x);
    let s = &c.stations[if f < 0.5 { i } else { i + 1 }];
    let (u, pitch) = (h.speed.max(0.0), h.pitch);
    let v = if s.deck >= 0.0 && s.crossing_age < SETTLE_TIME {
        normal_speed(s.crossing_rate.max(0.0), s.crossing_speed, s.crossing_pitch)
    } else {
        normal_speed(s.rise_rate.max(0.0), u, pitch)
    };
    (film_depth(v, h.beam) / film_depth(REFERENCE_RATE, h.beam)).clamp(STREAM_MIN, 1.0)
}

/// Strength at a casing outlet. Keep the data generator's start times
/// and duration, but let the pool on its own side feed the stream.
pub fn outlet_strength(h: &HullWater, x: f32, across: f32) -> f32 {
    let base = stream_strength(h, x);
    let Some(cut) = &h.cut else { return base };
    let (i, t) = station_at(h.length, x);
    let depth = |s: &HullStation| {
        let w = (0.5 + 0.5 * across / s.half_breadth.max(0.1)).clamp(0.0, 1.0);
        s.retained[0] + (s.retained[1] - s.retained[0]) * w
    };
    let a = depth(&cut.stations[i]);
    let film = a + t * (depth(&cut.stations[i + 1]) - a);
    base.max((film / RETAINED_MAX).clamp(0.0, 1.0).sqrt())
}

/// The water a hull under way has shed off its decks since its stations broke the surface,
/// falling behind it ([`trail`]): a band along its sides and behind it from hull-frame `x`
/// `front` to `back` (m behind the stem), its strength (0 … 1).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Trail {
    pub front: f32,
    pub back: f32,
    pub strength: f32,
}

impl Trail {
    pub fn to_array(self) -> [f32; 4] {
        [self.front, self.back, self.strength, 0.0]
    }
}

/// The trail of hull `h`: each station that broke the surface sheds its water for about
/// [`SHED_TIME`] s, and the shed water lies in the sea, falling behind the hull at its
/// speed; the band reaches from the youngest shed water's front to the oldest's back,
/// fading over [`TRAIL_TIME`]. Stopped: none (the water runs off all round, the rings).
pub fn trail(h: &HullWater) -> Trail {
    let u = h.speed.max(0.0);
    let moving = smoothstep(0.5, 2.0, u);
    let Some(c) = &h.cut else {
        // The whole hull: one station over its length.
        let l = Local::whole(h);
        return trail_of([(0.0, h.length, l)].into_iter(), u, moving, h);
    };
    let step = h.length / (STATIONS - 1) as f32;
    trail_of(
        c.stations
            .iter()
            .enumerate()
            .map(|(k, s)| (k as f32 * step, k as f32 * step, Local::station(s))),
        u,
        moving,
        h,
    )
}

fn trail_of(
    stations: impl Iterator<Item = (f32, f32, Local)>,
    u: f32,
    moving: f32,
    h: &HullWater,
) -> Trail {
    if moving <= 0.0 {
        return Trail::default();
    }
    let mut out = Trail {
        front: f32::INFINITY,
        back: f32::NEG_INFINITY,
        strength: 0.0,
    };
    for (x0, x1, l) in stations {
        let t = l.crossing_age;
        if l.deck < 0.0 || !(0.0..SETTLE_TIME).contains(&t) {
            continue;
        }
        let shed = looks_of(h, l).shed.min(1.0) * (-t / TRAIL_TIME).exp();
        if shed <= 1e-3 {
            continue;
        }
        out.front = out.front.min(x0 + u * (t - SHED_TIME).max(0.0));
        out.back = out.back.max(x1 + u * t);
        out.strength = out.strength.max(shed);
    }
    if out.strength <= 0.0 {
        return Trail::default();
    }
    out.strength *= moving;
    // (Within the reach of a crossing's transients: `hull_sample_amp`.)
    out.back = out.back.min(out.front + 1.8 * h.length);
    out
}
