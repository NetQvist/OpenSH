//! Collision avoidance for AI ships (`documentation/simulation/ai.md`, "Collision avoidance").
//!
//! Runs on the tick's orders after the helmsmen and the escorts: it remembers what each AI
//! unit wants (its last course and speed orders) and, about once a second per unit, checks
//! that velocity against every nearby hull by the closest point of approach (constant
//! velocities, [`LOOK_AHEAD`]). If the wanted velocity passes closer than the safe distance,
//! it picks the nearest safe one from a fan of course offsets (starboard first, as the
//! rule of the road) and reduced speeds, and holds it until the wanted velocity is safe
//! again; then it gives the wanted course and speed back. A simple velocity-obstacle rule:
//! enough for convoy station keeping, escorts weaving through a convoy, and ships keeping
//! clear of a surfaced boat. A ship whose hull mass is above [`RAM_MASS`] does not steer
//! clear of a hostile submarine (twoteam/ai_escorts_spec_two_team.md 7.5 (A); no ramming
//! run): lighter ships avoid it like any other hull, and a heavy ship still avoids friendly
//! and neutral boats.
//!
//! Hazards (`barriers`): the nets and minefields that would hold or mine the unit
//! (`hazards`: a net whose top its keel reaches, a minefield whose shallowest mines it
//! reaches, of an owner that threatens it) are fixed lines widened by the field's band; a
//! velocity whose path over the look-ahead comes within the unit's half length plus
//! [`BARRIER_CLEARANCE`] of one is unsafe, and a unit already that close may only open
//! the range or run along the line. So a ship held at a net turns along it and goes round
//! its end (or through the gap between two nets), then takes its course again.
//!
//! Shoals (`Shoal`): with a sea floor (`seabed`), a ship (or a surfaced boat) also keeps
//! off water shallower than its keel as it lies now (settled and trimmed by flooding) plus
//! [`SHOAL_MARGIN`]: a velocity whose track from the
//! bow over [`SHOAL_LOOK_AHEAD`] meets such water is unsafe; one exempt from the floor
//! (it started in a harbour the 1 km relief makes too shallow) avoids only water shallower
//! than where it is. So a
//! ship whose course leads onto a bank turns along it rather than run aground.
//!
//! Coast routing (`Coast`): while the floor blocks a unit's wanted course she rounds the land
//! on one side, chosen once by probing the water either way ([`Shoal::pick_side`]: the side
//! whose first clear ray leaves the shorter way on to her goal), and keeps the blocked side
//! at the shoal margin by taking the smallest clear offset on that side. A stop is then only
//! a brake: any safe course under way beats it, and a ship with no safe course ahead backs
//! off astern along her own track (going on astern a hull length past the first clear turn,
//! so she does not shuttle) before she turns away, and keeps out of the dead end while she
//! remembers it ([`DeadEnd`]). A dodging ship is judged on her heading, by the coast routing
//! as by the choice. The helmsman (`ai`) takes the next waypoint when the one steered for
//! lies on land within [`COAST_PROBE`] of her or she makes no progress towards it for a
//! while (`ai::COAST_PROGRESS_TIME`).

mod save;

use glam::DVec2;

use crate::broad::{IdSet, SweepIndex};
use crate::command::{Command, Order};
use crate::physics::handling::{HullSteer, SHIP_MAX_RUDDER};
use crate::scratch::refill;
use crate::state::{ClassParams, SimState, UnitId, UnitKind};

/// How far ahead the closest point of approach is checked (s). *Guess* (a merchant needs
/// about 2-4 minutes to turn clear).
pub const LOOK_AHEAD: f64 = 240.0;
/// Extra clearance beyond the hulls' half lengths (m). *Guess.*
pub const CLEARANCE: f64 = 100.0;
/// Seconds a hull goes on at its present velocity before a new course and speed take
/// hold, in the closest-approach check. *Guess* (a ship's helm and engines answer in
/// tens of seconds; two escorts swinging for the same datum close fast meanwhile).
pub const TURN_LAG: f64 = 20.0;
/// Units are re-evaluated every this many ticks (staggered by id).
pub const INTERVAL: u64 = 20;
/// A ship heavier than this (kg; 800 long tons, twoteam/ai_escorts_spec_two_team.md 7.5
/// (A)) does not avoid hostile submarines. The mass is the hull's `.sim` `obj_Hydro.mass`
/// (its surfaced `displacement` when that is missing), not the cfg `Displacement`
/// (`ShipParams::mass`, *data*).
pub const RAM_MASS: f64 = 800.0 * 1016.047;
/// Submarines with the keel deeper than this (m) are not obstacles to ships.
pub const SUBMERGED_KEEL: f64 = 15.0;
/// Clearance kept from a net or a minefield's band beyond the half length (m). *Guess*
/// (as [`CLEARANCE`], plus room to turn along the line).
pub const BARRIER_CLEARANCE: f64 = 150.0;
/// Water kept under the keel (m). *Guess* (a ship's squat and the sea's swell).
pub const SHOAL_MARGIN: f64 = 1.0;
/// How far ahead (s at the velocity checked) the track is checked for shoals. *Guess*
/// (a merchant's 90° turn at 10 kt advances about 500 m, a minute and a half; twice that).
pub const SHOAL_LOOK_AHEAD: f64 = 180.0;
/// Seconds of her present speed a ship still carries when she slows or stops: the way a
/// stop order leaves her (s). *Guess* (a merchant at 10 kt stopped runs on some hundreds of
/// metres).
pub const SHOAL_BRAKE: f64 = 60.0;
/// Share of her own steady hard-over turn rate a ship's or a surfaced boat's heading is
/// planned to swing at onto a new course, for the shoal track (*ours*: the helmsman, the
/// rudder's travel and the hull's yaw lag come first).
pub const SHOAL_TURN_SHARE: f64 = 0.8;
/// The least speed (m/s) the shoal track's turn is reckoned at: a hull at rest turns on
/// the spot of her first way (*ours*).
const SHOAL_TURN_SPEED: f64 = 1.0;
/// Spacing of the floor samples along the track (m). *Guess* (the relief's coast ramp is
/// a few hundred metres wide).
const SHOAL_STEP: f64 = 50.0;
/// Closing on a barrier slower than this (m/s) still counts as running along it (the
/// tolerance of the fan's course steps).
const ALONG_TOLERANCE: f64 = 0.05;
/// How far the rays that choose the side to round the land on reach (m; tunable
/// `avoid.coast_probe`). *Guess* (a few look-ahead tracks: far enough to see past a
/// headland's tip, short enough that a channel's rays still clear).
pub const COAST_PROBE: f64 = 3000.0;
/// A wanted course that turns more than this (rad) between two checks (a new waypoint, a
/// zig-zag leg) chooses the side to round the land on again (*ours*).
const COAST_REPICK: f64 = std::f64::consts::FRAC_PI_4;
/// Extra offsets tried on the side a unit rounds the land on (degrees, signed by the side),
/// so she can follow a coast round to the reverse course (*ours*).
const COAST_OFFSETS: [f64; 6] = [75.0, 105.0, 120.0, 135.0, 150.0, 165.0];
/// Extra cost of a course on the other side while rounding the land: taken only when nothing
/// on her side is safe (*ours*).
const COAST_WRONG_SIDE_COST: f64 = 6.0;
/// Cost taken off the course a unit holds while rounding the land, while it stays safe
/// (*ours*: a little more than one step of the fan, [`COST_PER_OFFSET_DEG`]).
const COAST_SWITCH_COST: f64 = 0.3;
/// Cost of backing off astern while rounding the land: above any safe course ahead (*ours*).
const COAST_ASTERN_COST: f64 = 20.0;
/// Extra cost of a stop while rounding the land: a brake only, below backing off (*ours*).
const COAST_STOP_COST: f64 = 30.0;
/// After backing off, the least turn off the heading she backed on (rad) of a course she goes
/// ahead on, until she is [`COAST_PROBE`] from where she began to back off or her wanted
/// course is clear and turned that far (*ours*: she backed out because the water that way is
/// closed; [`DeadEnd`]).
const COAST_TURN_AWAY: f64 = std::f64::consts::FRAC_PI_2;
/// Share of the wanted speed a unit backs off at (*ours*: the slowest share of [`SPEEDS`]
/// under way).
const ASTERN_SHARE: f64 = 0.3;
/// No backing off slower than this (m/s): a unit that wants (almost) no way stops.
const ASTERN_LEAST: f64 = 0.05;

/// Course offsets tried, in order of preference (degrees; + = starboard).
const OFFSETS: [f64; 13] = [
    0.0, 15.0, 30.0, -15.0, 45.0, -30.0, 60.0, -45.0, 90.0, -60.0, 120.0, -90.0, 180.0,
];
/// Speed shares tried.
const SPEEDS: [f64; 4] = [1.0, 0.6, 0.3, 0.0];

/// One unit's avoidance memory.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Row {
    /// The course and speed the unit's helmsman wants.
    want_course: Option<f64>,
    want_speed: Option<f64>,
    /// The avoiding course and speed while active.
    course: Option<f64>,
    speed: Option<f64>,
    active: bool,
    /// The last check judged her dodging a torpedo, on her heading: a dodge that starts or
    /// ends is judged again at once.
    dodging: bool,
}

/// One unit's coast routing memory.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Coast {
    /// The side she rounds the land on (+1 starboard, −1 port); 0 while the floor does not
    /// block her wanted course.
    side: f64,
    /// The course she was judged on at the last check (rad): the wanted course, her
    /// heading while she dodges.
    course: f64,
    /// She is backing off astern.
    astern: bool,
    /// The dead end she last backed out of, while she remembers it.
    dead_end: Option<DeadEnd>,
}

/// Where a unit began to back off astern (midships, x and z in m) and her heading then
/// (rad): the way into a dead end. While she remembers it (until she is [`COAST_PROBE`]
/// from it, her wanted course is clear and at least [`COAST_TURN_AWAY`] off that heading, or
/// a stop is all that is left to her) no course ahead within [`COAST_TURN_AWAY`] of the
/// heading is safe, so she does not go back in (*ours*).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
struct DeadEnd {
    x: f64,
    z: f64,
    heading: f64,
}

/// Avoidance memory of every unit (`SimState::avoid`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AvoidState {
    rows: Vec<Row>,
    /// Coast routing, one row per unit.
    coast: Vec<Coast>,
}

impl AvoidState {
    /// True while unit `id` is steering clear of another hull.
    pub fn active(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.active)
    }

    /// True while the sea floor blocks unit `id`'s wanted course and she follows the coast
    /// round it.
    pub fn coasting(&self, id: UnitId) -> bool {
        self.coast.get(id.index()).is_some_and(|c| c.side != 0.0)
    }

    /// True while unit `id` backs off astern from a coast.
    pub fn backing(&self, id: UnitId) -> bool {
        self.coast.get(id.index()).is_some_and(|c| c.astern)
    }

    /// True while avoidance has unit `id` stop or back off astern (the helmsman's throttle
    /// then answers the order, `ai`, so she brakes in time).
    pub fn braking(&self, id: UnitId) -> bool {
        self.rows
            .get(id.index())
            .is_some_and(|r| r.active && r.speed.is_some_and(|s| s <= 0.0))
    }

    /// True while unit `id` steers clear of another hull, a net or a minefield, or stops or
    /// backs off from the floor: avoidance is active and she is not just rounding the land
    /// under way ([`AvoidState::coasting`]). A ship that only follows a coast still dodges
    /// torpedoes (`ai`); avoidance then judges her on her heading.
    pub fn steering_clear(&self, id: UnitId) -> bool {
        self.active(id) && (!self.coasting(id) || self.braking(id))
    }

    /// The course and speed unit `id`'s helmsman last ordered (what avoidance and
    /// ramming give back).
    pub fn wanted(&self, id: UnitId) -> (Option<f64>, Option<f64>) {
        self.rows
            .get(id.index())
            .map_or((None, None), |r| (r.want_course, r.want_speed))
    }
}

/// A hull for the check.
#[derive(Debug, Clone, Copy)]
struct Hull {
    id: UnitId,
    position: DVec2,
    velocity: DVec2,
    half_length: f64,
    beam: f64,
    submarine: bool,
    hostile_side: crate::state::Side,
}

fn hull(state: &SimState, id: UnitId) -> Option<Hull> {
    let info = &state.units[id.index()];
    if !info.alive {
        return None;
    }
    let body = &state.bodies[id.index()];
    let (length, beam, submarine) = match &state.class_of(id).params {
        ClassParams::Ship(p) => (p.hull.length, p.hull.beam, false),
        ClassParams::Submarine(p) => {
            if p.keel_depth(body) > SUBMERGED_KEEL {
                return None;
            }
            (p.ship.hull.length, p.ship.hull.beam, true)
        }
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => return None,
    };
    let f = body.forward();
    Some(Hull {
        id,
        position: DVec2::new(body.position.x, body.position.z),
        velocity: DVec2::new(f.x, f.z) * body.speed,
        half_length: length / 2.0,
        beam,
        submarine,
        hostile_side: info.side,
    })
}

/// A fixed line the unit must keep clear of: a segment of a net or of a minefield's band.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Barrier {
    a: DVec2,
    b: DVec2,
    /// Half the band's width (0 for a net).
    half_width: f64,
}

/// Distance from `p` to segment `a`–`b`, and the closest point.
fn point_segment(p: DVec2, a: DVec2, b: DVec2) -> (f64, DVec2) {
    let ab = b - a;
    let len2 = ab.length_squared();
    let t = if len2 > 1e-12 {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = a + ab * t;
    (p.distance(q), q)
}

/// Distance between segments `p0`–`p1` and `q0`–`q1` (0 if they cross).
fn segment_segment(p0: DVec2, p1: DVec2, q0: DVec2, q1: DVec2) -> f64 {
    let cross = |o: DVec2, a: DVec2, b: DVec2| (a - o).perp_dot(b - o);
    let (d1, d2) = (cross(q0, q1, p0), cross(q0, q1, p1));
    let (d3, d4) = (cross(p0, p1, q0), cross(p0, p1, q1));
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        return 0.0;
    }
    point_segment(p0, q0, q1)
        .0
        .min(point_segment(p1, q0, q1).0)
        .min(point_segment(q0, p0, p1).0)
        .min(point_segment(q1, p0, p1).0)
}

/// The clearance margin of velocity `v` for `me` against the fixed `barriers` within the
/// look-ahead (as [`margin`]); a unit already within the safe distance of one may only open
/// the range or run along it.
fn barrier_margin(me: &Hull, v: DVec2, barriers: &[Barrier]) -> f64 {
    let mut worst = f64::INFINITY;
    for b in barriers {
        let safe = me.half_length + b.half_width + BARRIER_CLEARANCE;
        let (now, q) = point_segment(me.position, b.a, b.b);
        let m = if now < safe {
            let away = (me.position - q).normalize_or_zero();
            v.dot(away) + ALONG_TOLERANCE
        } else {
            let end = me.position + v * LOOK_AHEAD;
            segment_segment(me.position, end, b.a, b.b) - safe
        };
        worst = worst.min(m);
    }
    worst
}

/// Fills `out` with the net and minefield segments within `range` of `me` that would
/// hold or mine it: an active field whose owner threatens the unit (a ship only by a field
/// of a known other side, `FieldOwner::threatens_ship`), a net whose top the keel reaches
/// (a surfaced boat passes over), a minefield whose shallowest mines the keel reaches.
fn barriers(
    state: &SimState,
    me: &Hull,
    range: f64,
    out: &mut Vec<Barrier>,
    near: &mut Vec<usize>,
) {
    out.clear();
    let fields = state.hazards.fields();
    if fields.is_empty() {
        return;
    }
    let i = me.id.index();
    let info = &state.units[i];
    let body = &state.bodies[i];
    let (keel, ship, surfaced) = match &state.class_of(me.id).params {
        ClassParams::Ship(p) => (p.hull.draught, true, false),
        ClassParams::Submarine(p) => (
            p.keel_depth(body),
            false,
            crate::physics::SubmarineParams::surfaced(body),
        ),
        _ => return,
    };
    let now = state.tick.seconds();
    let net_top = state.hazards.config.net_top;
    // Every field when pairing by brute force (`SimState::set_brute_force_pairs`).
    if state.scratch.brute_force {
        near.clear();
        near.extend((0..fields.len()).filter(|&fi| fields[fi].near(me.position, range)));
    } else {
        state.hazards.near_fields(me.position, range, near);
    }
    for f in near.iter().map(|&fi| &fields[fi]) {
        if !f.active_at(now) {
            continue;
        }
        // A minefield hurts everyone (twoteam/behaviour_spec_two_team.md 11.2 (A)).
        let threatened = if f.kind == crate::hazards::FieldKind::Mines {
            true
        } else if ship {
            f.owner.threatens_ship(info.side)
        } else {
            f.owner.threatens(info.side)
        };
        if !threatened {
            continue;
        }
        let reaches = match f.kind {
            crate::hazards::FieldKind::Net => !surfaced && keel > -(f.height + net_top).min(0.0),
            crate::hazards::FieldKind::Mines => keel >= f.depth_top,
        };
        if !reaches {
            continue;
        }
        out.extend(f.segments().map(|(_, a, b)| Barrier {
            a: DVec2::new(a.position.x, a.position.z),
            b: DVec2::new(b.position.x, b.position.z),
            half_width: a.half_width.max(b.half_width),
        }));
    }
}

/// The floor ahead of a ship: water shallower than `need` is a shoal.
struct Shoal<'a> {
    seabed: &'a crate::seabed::SeabedState,
    /// The bow (x, z).
    bow: DVec2,
    /// The stern (x, z): where a track astern starts.
    stern: DVec2,
    /// Metres added to every track under way ahead: a hull length while she backs off, so
    /// she backs on past the first turn that clears (*ours*), else 0.
    slack: f64,
    /// How far abeam of the track the water is also checked: a quarter of her length (*ours*:
    /// her bow and stern swing about the pivot in a turn, and the helm does not hold the
    /// planned arc to the metre).
    berth: f64,
    /// The least water allowed [`Shoal::berth`] abeam of the track, starboard then port
    /// ([`Shoal::shallow_abeam`]).
    abeam: [f64; 2],
    /// The least water the track may cross (m).
    need: f64,
    /// Her speed now (m/s): she cannot stop at once ([`SHOAL_BRAKE`]).
    speed: f64,
    /// Her heading now (rad): she cannot turn at once ([`Shoal::turn`]).
    heading: f64,
    /// Her heading's swing per metre run (rad/m): [`SHOAL_TURN_SHARE`] of her own steady
    /// hard-over turn (her steering forces, `physics::handling::HullSteer`) at her speed
    /// (at least [`SHOAL_TURN_SPEED`]), over that speed.
    turn: f64,
}

impl<'a> Shoal<'a> {
    /// The shoal check for unit `id` (`None`: no floor, a submerged boat, or not a hull),
    /// with `slack` metres added to the tracks under way ahead.
    fn of(state: &'a SimState, me: &Hull, slack: f64) -> Option<Self> {
        if !state.seabed.has_source() {
            return None;
        }
        let body = &state.bodies[me.id.index()];
        // Her keel as she lies now, as the floor contact takes it (`seabed`): a flooded ship
        // settles and trims, so the deepest station at her trim counts, never less than
        // her class's draught.
        let (keel, steer) = match &state.class_of(me.id).params {
            ClassParams::Ship(p) => (
                body.depth().max(0.0) + p.hull.draught,
                HullSteer::of_ship(p),
            ),
            ClassParams::Submarine(p) if crate::physics::SubmarineParams::surfaced(body) => {
                (p.keel_depth(body), HullSteer::of_boat(p))
            }
            _ => return None,
        };
        let keel =
            keel + crate::seabed::STATIONS[2] * 2.0 * me.half_length * body.pitch.sin().abs();
        let at = body.speed.max(SHOAL_TURN_SPEED);
        let turn = SHOAL_TURN_SHARE * steer.steady_rate(SHIP_MAX_RUDDER, at).abs() / at;
        let f = body.forward();
        let ahead = DVec2::new(f.x, f.z).normalize_or_zero() * me.half_length;
        let bow = me.position + ahead;
        // Exempt from the floor (it started where the relief is too shallow for it): only
        // water shallower than here is a shoal.
        let mut need = keel + SHOAL_MARGIN;
        if state.seabed.exempt(me.id) {
            let here = state.seabed.depth_at(bow.x, bow.y).unwrap_or(f64::INFINITY);
            need = need.min(here - SHOAL_MARGIN);
        }
        let berth = me.half_length / 2.0;
        let side = velocity(body.heading + std::f64::consts::FRAC_PI_2, berth);
        let least = |q: DVec2| {
            let now = state.seabed.depth_at(q.x, q.y).unwrap_or(f64::INFINITY);
            need.min(now - SHOAL_MARGIN)
        };
        Some(Self {
            seabed: &state.seabed,
            bow,
            stern: me.position - ahead,
            slack,
            berth,
            abeam: [least(bow + side), least(bow - side)],
            need,
            speed: body.speed.max(0.0),
            heading: body.heading,
            turn,
        })
    }

    /// The clearance margin of a course and speed (as [`margin`]): the distance along the
    /// track (an arc from her heading onto the course at her own turn, [`Shoal::turn`]; the
    /// speed over [`SHOAL_LOOK_AHEAD`], under way at least the half circle of her turn, so
    /// that a slow track still sees the water she needs to turn about in (*ours*), plus the
    /// way she still carries, her present speed over [`SHOAL_BRAKE`]) to the first shoal
    /// less the track's length (negative: unsafe), infinite when the track stays in deep
    /// enough water. Under way the track is longer by [`Shoal::slack`].
    fn margin(&self, course: f64, speed: f64) -> f64 {
        let run = if speed > 0.0 {
            (speed * SHOAL_LOOK_AHEAD).max(std::f64::consts::PI / self.turn.max(1e-9)) + self.slack
        } else {
            0.0
        };
        let len = run + self.speed * SHOAL_BRAKE;
        if len < 1e-3 {
            return f64::INFINITY;
        }
        // She swings from her heading onto the course at her own turn, at her present
        // speed: an arc of radius speed / rate, then straight on.
        let per_metre = self.turn;
        let n = (len / SHOAL_STEP).ceil().max(1.0) as u32;
        let step = len / f64::from(n);
        let (mut p, mut heading) = (self.bow, self.heading);
        for k in 1..=n {
            let s = step * f64::from(k);
            let turn = crate::physics::model::angle_diff(course, heading);
            let swing = turn.clamp(-per_metre * step, per_metre * step);
            p += velocity(heading + swing / 2.0, step);
            heading += swing;
            if self.shallow(p) || self.shallow_abeam(p, heading) {
                return s - len - SHOAL_STEP;
            }
        }
        f64::INFINITY
    }

    /// Whether the water [`Shoal::berth`] abeam of a track point `p` (heading `heading`) on
    /// either side is too shallow: shallower than she needs and than it is abeam of her bow
    /// now less [`SHOAL_MARGIN`] (a ship already close along a shore may run along it, not
    /// close it).
    fn shallow_abeam(&self, p: DVec2, heading: f64) -> bool {
        let side = velocity(heading + std::f64::consts::FRAC_PI_2, self.berth);
        [(p + side, self.abeam[0]), (p - side, self.abeam[1])]
            .into_iter()
            .any(|(q, least)| self.seabed.depth_at(q.x, q.y).is_some_and(|d| d < least))
    }

    /// Whether the water at `p` is too shallow for her.
    fn shallow(&self, p: DVec2) -> bool {
        self.seabed
            .depth_at(p.x, p.y)
            .is_some_and(|d| d < self.need)
    }

    /// How far a straight line from `from` along `course` runs in deep enough water, up to
    /// `len` (m; floor samples every [`SHOAL_STEP`]).
    fn free_run(&self, from: DVec2, course: f64, len: f64) -> f64 {
        let n = (len / SHOAL_STEP).ceil().max(1.0) as u32;
        let step = len / f64::from(n);
        let dir = velocity(course, 1.0);
        for k in 1..=n {
            let s = step * f64::from(k);
            if self.shallow(from + dir * s) {
                return s - step;
            }
        }
        len
    }

    /// The clearance margin of backing off astern at `speed` (m/s, > 0) on her heading (as
    /// [`Shoal::margin`]): the way she still carries ahead (her present speed over
    /// [`SHOAL_BRAKE`], straight on from the bow) and the track astern from the stern (the
    /// speed over [`SHOAL_LOOK_AHEAD`]) must both stay in deep enough water.
    fn astern_margin(&self, speed: f64) -> f64 {
        let ahead = self.speed * SHOAL_BRAKE;
        let back = speed * SHOAL_LOOK_AHEAD;
        let free_ahead = self.free_run(self.bow, self.heading, ahead);
        let free_back = self.free_run(self.stern, self.heading + std::f64::consts::PI, back);
        if free_ahead < ahead || free_back < back {
            (free_ahead - ahead).min(free_back - back) - SHOAL_STEP
        } else {
            f64::INFINITY
        }
    }

    /// The side (+1 starboard, −1 port) to round the land on when the floor blocks the
    /// wanted `course`: rays from the bow every 15° off the course on either side, `probe`
    /// metres long; of those that stay in deep enough water all the way, the one that leaves
    /// the shortest way on to `goal` (its length plus the straight line from its end; without
    /// a goal a point `probe` ahead on the course) decides; without a clear ray on either
    /// side, or with both alike (within a sample), the side with more open water along its
    /// rays; then starboard.
    fn pick_side(&self, course: f64, goal: Option<DVec2>, probe: f64) -> f64 {
        let goal = goal.unwrap_or(self.bow + velocity(course, probe));
        let mut sides = [(f64::INFINITY, 0.0); 2]; // (shortest way, open water)
        for (k, side) in [1.0, -1.0].into_iter().enumerate() {
            for step in 1..=12 {
                let c = course + side * (15.0 * f64::from(step)).to_radians();
                let free = self.free_run(self.bow, c, probe);
                sides[k].1 += free;
                if free >= probe {
                    let end = self.bow + velocity(c, probe);
                    sides[k].0 = sides[k].0.min(probe + end.distance(goal));
                }
            }
        }
        let [(s_way, s_open), (p_way, p_open)] = sides;
        let alike =
            (s_way.is_infinite() && p_way.is_infinite()) || (s_way - p_way).abs() < SHOAL_STEP;
        if (!alike && p_way < s_way) || (alike && p_open > s_open + SHOAL_STEP) {
            -1.0
        } else {
            1.0
        }
    }
}

/// Whether the water at `(x, z)` is too shallow for unit `id` by the shoal rule ([`Shoal`]:
/// her keel plus [`SHOAL_MARGIN`]; false without a floor, for a submerged boat or a unit
/// that is not a hull).
pub(crate) fn too_shallow(state: &SimState, id: UnitId, x: f64, z: f64) -> bool {
    hull(state, id)
        .and_then(|me| Shoal::of(state, &me, 0.0))
        .is_some_and(|s| s.shallow(DVec2::new(x, z)))
}

/// Velocity (x, z) for a compass course (0 = north = −z) and speed.
fn velocity(course: f64, speed: f64) -> DVec2 {
    DVec2::new(course.sin(), -course.cos()) * speed
}

/// The smallest clearance margin (CPA distance − safe distance) of velocity `v` for `me`
/// against `others` within the look-ahead; for a pair already too close, whether `v`
/// opens the range (+) or not (−).
fn margin(me: &Hull, v: DVec2, others: &[Hull]) -> f64 {
    let mut worst = f64::INFINITY;
    for o in others {
        let safe = me.half_length + o.half_length + 2.0 * me.beam.max(o.beam) + CLEARANCE;
        let p = o.position - me.position;
        let rel = o.velocity - v;
        let now = p.length();
        // Where the other lies once she has answered the helm: both hulls go on as they
        // are for the lag, then she takes `v`.
        let lagged = p + (o.velocity - me.velocity) * TURN_LAG;
        let then = lagged.length();
        let m = if now < safe {
            // Already inside: anything that opens the range is acceptable.
            p.dot(rel) / now.max(1.0) - 0.1
        } else if then < safe {
            // Inside by the time she answers: only a velocity that opens the range then.
            lagged.dot(rel) / then.max(1.0) - 0.1
        } else {
            let vv = rel.length_squared();
            let t = if vv > 1e-9 {
                (-lagged.dot(rel) / vv).clamp(0.0, LOOK_AHEAD - TURN_LAG)
            } else {
                0.0
            };
            (lagged + rel * t).length() - safe
        };
        worst = worst.min(m);
    }
    worst
}

/// Distance added to the look-ahead travel when picking the hulls worth checking (m).
/// *Guess.*
const NEIGHBOUR_MARGIN: f64 = 2000.0;
/// Course offset (degrees) that costs one unit when ranking avoiding candidates.
const COST_PER_OFFSET_DEG: f64 = 60.0;
/// Cost of a full stop relative to full speed; the cost grows with the speed given up.
const SLOWDOWN_COST: f64 = 1.5;
/// Extra cost of turning to port (the rule of the road prefers starboard).
const PORT_TURN_COST: f64 = 0.1;
/// Heading change from the present heading beyond the course offset (degrees) that costs
/// one unit: a ship heading off the wanted course keeps to the side it is already turned
/// to rather than swing across (through a shoal or a hull) to an equally cheap course on
/// the other. *Guess.*
const COST_PER_TURN_DEG: f64 = 180.0;
/// A held course closer than this (rad) to the helm's ordered course is not re-ordered.
const COURSE_EPSILON: f64 = 1e-6;

/// Applies avoidance to this tick's orders (after AI and escorts, before the orders are
/// applied).
pub fn update(state: &mut SimState, orders: &mut Vec<Order>) {
    let n = state.units.len();
    if state.avoid.rows.len() < n {
        state.avoid.rows.resize(n, Row::default());
    }
    if state.avoid.coast.len() < n {
        state.avoid.coast.resize(n, Coast::default());
    }
    let probe = state
        .tunables
        .get(crate::tunables::Tunable::CoastProbe)
        .max(SHOAL_STEP);
    note_wishes(state, orders);
    state.hazards.refresh_cache();
    let mut scratch = std::mem::take(&mut state.scratch.avoid);
    let AvoidScratch {
        hulls,
        others,
        walls,
        extra,
        near,
        fields_near,
    } = &mut scratch;
    refill(hulls, state.live_ids().filter_map(|id| hull(state, id)));
    extra.clear();
    near.built = false;
    near.brute = state.scratch.brute_force;
    let tick = state.tick.0;
    for me in hulls.iter() {
        let i = me.id.index();
        let info = &state.units[i];
        if info.player
            || info.docked
            || (me.submarine && info.kind != UnitKind::Submarine)
            || !state.detail.full(me.id)
            || (state.ai.helmsman(me.id).is_none() && !state.asw.controls(me.id))
        {
            state.avoid.coast[i] = Coast::default();
            continue;
        }
        let row = state.avoid.rows[i];
        let helm = state.physics.helm(me.id);
        let heading = state.bodies[i].heading;
        // A ship dodging a torpedo turns hard over, not on the course wanted before: she is
        // judged on her present heading (*ours*: her turn's circle is not predicted), by the
        // coast routing as by the choice.
        let dodging = state.ai.dodging(me.id).is_some();
        let want_course = row.want_course.or(helm.ordered_course).unwrap_or(heading);
        let judged = if dodging { heading } else { want_course };
        let want_speed = row.want_speed.or(helm.ordered_speed);
        if (tick + i as u64).is_multiple_of(INTERVAL) || dodging != row.dodging {
            neighbours(state, hulls, me, near, others);
            let speed = want_speed.unwrap_or(state.bodies[i].speed.max(0.0));
            let reach = speed.max(me.velocity.length()) * LOOK_AHEAD + NEIGHBOUR_MARGIN;
            barriers(state, me, reach, walls, fields_near);
            let mut coast = state.avoid.coast[i];
            let slack = if coast.astern {
                2.0 * me.half_length
            } else {
                0.0
            };
            let shoal = Shoal::of(state, me, slack);
            let floor = |c: f64, v: f64| shoal.as_ref().map_or(f64::INFINITY, |s| s.margin(c, v));
            // Far enough from the dead end she backed out of, she may head that way again.
            if coast
                .dead_end
                .is_some_and(|d| me.position.distance(DVec2::new(d.x, d.z)) > probe)
            {
                coast.dead_end = None;
            }
            let bar = coast
                .dead_end
                .map(|d| d.heading)
                .or(coast.astern.then_some(heading));
            // Coast routing: while the floor blocks the wanted course (or it leads back into
            // the dead end) she rounds the land on one side, chosen when it first blocks or
            // when the wanted course jumps.
            let plan = match &shoal {
                Some(s) if s.margin(judged, speed) < 0.0 || barred(bar, judged, speed) => {
                    let jumped = crate::physics::model::angle_diff(judged, coast.course).abs()
                        > COAST_REPICK;
                    if coast.side == 0.0 || jumped {
                        let goal = state
                            .ai
                            .helmsman(me.id)
                            .and_then(crate::ai::Helmsman::target)
                            .map(|p| DVec2::new(p.x, p.z));
                        coast.side = s.pick_side(judged, goal, probe);
                    }
                    let astern = want_speed
                        .map(|_| ASTERN_SHARE * speed)
                        .filter(|&back| back > ASTERN_LEAST)
                        .map(|back| (heading, -back, s.astern_margin(back)));
                    let row = state.avoid.rows[i];
                    CoastPlan {
                        side: coast.side,
                        astern,
                        held: row.course.zip(row.speed).filter(|_| row.active),
                        bar,
                    }
                }
                _ => {
                    coast.side = 0.0;
                    coast.dead_end = None;
                    CoastPlan::default()
                }
            };
            coast.course = judged;
            let wish = Wish {
                heading,
                course: judged,
                speed: want_speed,
                at: speed,
            };
            // Once avoidance steers a dodging ship clear of a hull, a barrier or the floor
            // ahead, her dodge ends the next tick and gives back its wishes (`ai::may_dodge`
            // refuses while `steering_clear`), which this notes. Rounding the land under way
            // she goes on dodging, and avoidance takes the helm only while her heading is
            // unsafe.
            let next = choose(me, others, walls, &floor, wish, plan);
            let coasting = plan.side != 0.0;
            let astern = coasting && next.is_some_and(|(_, s)| s < 0.0);
            if astern && !coast.astern {
                coast.dead_end = Some(DeadEnd {
                    x: me.position.x,
                    z: me.position.y,
                    heading,
                });
            }
            // Boxed in, a stop all that is left: she forgets the dead end, so she may go
            // ahead into it again rather than lie stopped for good.
            if coasting && next.is_some_and(|(_, s)| s == 0.0) {
                coast.dead_end = None;
            }
            coast.astern = astern;
            state.avoid.coast[i] = coast;
            let row = &mut state.avoid.rows[i];
            row.dodging = dodging;
            match next {
                Some((c, s)) => {
                    row.active = true;
                    row.course = Some(c);
                    row.speed = want_speed.map(|_| s);
                }
                None if row.active => {
                    row.active = false;
                    row.course = None;
                    row.speed = None;
                    // A dodging ship keeps her rudder: the dodge gives the course back when
                    // it ends.
                    if !dodging {
                        extra.push(Order {
                            unit: me.id,
                            command: Command::Course(want_course),
                        });
                    }
                    if let Some(s) = want_speed {
                        extra.push(Order {
                            unit: me.id,
                            command: Command::Speed(s),
                        });
                    }
                }
                None => {}
            }
        }
        let row = state.avoid.rows[i];
        if row.active {
            replace_orders(orders, extra, me.id, &row, &helm);
        }
    }
    orders.append(extra);
    state.scratch.avoid = scratch;
}

/// Avoidance's per-tick buffers (`scratch`).
#[derive(Default)]
pub(crate) struct AvoidScratch {
    /// Every hull this tick.
    hulls: Vec<Hull>,
    /// The hulls near the one deciding.
    others: Vec<Hull>,
    /// The nets and minefields near it that would hold or mine it.
    walls: Vec<Barrier>,
    /// Orders added (restored course and speed, avoiding orders).
    extra: Vec<Order>,
    /// The minefields and nets near the hull deciding (`hazards::near_fields`).
    fields_near: Vec<usize>,
    /// The hulls by position (broad phase).
    near: Near,
}

/// The broad phase of [`neighbours`]: the hulls by position, built at the first decision of
/// a tick, and the fastest hull's speed.
#[derive(Default)]
struct Near {
    index: SweepIndex,
    visit: IdSet,
    fastest: f64,
    built: bool,
    /// Every hull is a candidate (`SimState::set_brute_force_pairs`).
    brute: bool,
}

/// Remembers what the helmsmen want this tick.
fn note_wishes(state: &mut SimState, orders: &[Order]) {
    for o in orders {
        let Some(row) = state.avoid.rows.get_mut(o.unit.index()) else {
            continue;
        };
        match o.command {
            Command::Course(c) => row.want_course = Some(c),
            Command::Speed(s) => row.want_speed = Some(s),
            _ => {}
        }
    }
}

/// Fills `out` with the hulls near enough to matter to `me` (a ship heavier than
/// [`RAM_MASS`] ignores hostile submarines).
fn neighbours(state: &SimState, hulls: &[Hull], me: &Hull, near: &mut Near, out: &mut Vec<Hull>) {
    let side = state.units[me.id.index()].side;
    let heavy = matches!(&state.class_of(me.id).params,
        ClassParams::Ship(p) if p.mass > RAM_MASS);
    let range = me.velocity.length() * LOOK_AHEAD + NEIGHBOUR_MARGIN;
    if !near.built {
        near.built = true;
        near.index.rebuild(
            hulls
                .iter()
                .enumerate()
                .map(|(k, h)| (k as u32, h.position.x, h.position.y)),
        );
        // A NaN speed searches everywhere.
        near.fastest = hulls.iter().fold(0.0, |m: f64, h| {
            let v = h.velocity.length();
            if v.is_nan() { f64::INFINITY } else { m.max(v) }
        });
    }
    // Every hull within the widest `r` below, in id order (`hulls` is).
    near.visit.reset(hulls.len());
    let radius = if near.brute {
        f64::INFINITY
    } else {
        range + near.fastest * LOOK_AHEAD
    };
    let visit = &mut near.visit;
    near.index.query(me.position.x, me.position.y, radius, |k| {
        visit.insert(k as usize)
    });
    let near = near
        .visit
        .iter()
        .map(|k| &hulls[k])
        .filter(|o| o.id != me.id)
        .filter(|o| {
            !(heavy && o.submarine && crate::sensors::acoustic::hostile(side, o.hostile_side))
        })
        .filter(|o| {
            let r = range + o.velocity.length() * LOOK_AHEAD;
            o.position.distance_squared(me.position) < r * r
        })
        .copied();
    refill(out, near);
}

/// What a unit's helmsman wants, and where it heads now.
#[derive(Debug, Clone, Copy)]
struct Wish {
    /// The present heading (rad).
    heading: f64,
    /// The wanted course (rad).
    course: f64,
    /// The wanted speed, if ordered (m/s).
    speed: Option<f64>,
    /// The speed the candidates are scaled from (m/s).
    at: f64,
}

/// Coast routing's part in a choice ([`choose`]).
#[derive(Debug, Clone, Copy, Default)]
struct CoastPlan {
    /// The side the unit rounds the land on (+1 starboard, −1 port); 0: the floor does not
    /// block her wanted course.
    side: f64,
    /// Backing off: her heading, the speed astern (m/s, negative) and the floor's margin of
    /// it ([`Shoal::astern_margin`]); `None`: no speed is ordered, so none astern.
    astern: Option<(f64, f64, f64)>,
    /// The course and speed she holds now, if avoiding.
    held: Option<(f64, f64)>,
    /// The way into the dead end she backs or backed out of ([`DeadEnd`]; her heading while
    /// she backs off): a course ahead must turn at least [`COAST_TURN_AWAY`] off it, so she
    /// does not go back in.
    bar: Option<f64>,
}

/// Whether a course `c` at speed `v` (m/s) leads ahead back into a dead end (`bar`, as
/// [`CoastPlan::bar`]).
fn barred(bar: Option<f64>, c: f64, v: f64) -> bool {
    v > 0.0 && bar.is_some_and(|h| crate::physics::model::angle_diff(c, h).abs() < COAST_TURN_AWAY)
}

/// The avoiding (course, speed) for `me`, or `None` when the wanted velocity is safe
/// from the `others`, the `walls` and the floor (`shoal`: a course and speed's margin, as
/// [`Shoal::margin`]). The cheapest safe candidate, else the one with the best margin.
/// While the floor blocks the wanted course (`coast`) the candidates on the side she rounds
/// the land on reach the reverse course, those on the other side cost
/// [`COAST_WRONG_SIDE_COST`] more, backing off astern costs [`COAST_ASTERN_COST`] and a stop
/// [`COAST_STOP_COST`] more: under way beats backing off, backing off beats stopping; and the
/// course she holds, while safe, costs [`COAST_SWITCH_COST`] less, so she does not swing
/// to and fro between two neighbouring courses along a shore; backing off, and after it
/// while she remembers the dead end, she goes ahead only on a course [`COAST_TURN_AWAY`] or
/// more off the heading she backed on ([`CoastPlan::bar`]; the wanted course too).
fn choose(
    me: &Hull,
    others: &[Hull],
    walls: &[Barrier],
    shoal: &dyn Fn(f64, f64) -> f64,
    wish: Wish,
    coast: CoastPlan,
) -> Option<(f64, f64)> {
    let Wish {
        heading,
        course: want_course,
        speed: want_speed,
        at: speed,
    } = wish;
    let hulls = |me: &Hull, v: DVec2| margin(me, v, others).min(barrier_margin(me, v, walls));
    let margin = |me: &Hull, course: f64, speed: f64| {
        let m = hulls(me, velocity(course, speed));
        if m < 0.0 {
            m
        } else {
            m.min(shoal(course, speed))
        }
    };
    let wanted = margin(me, want_course, speed);
    if wanted >= 0.0 && !barred(coast.bar, want_course, speed) {
        return None;
    }
    let speeds: &[f64] = if want_speed.is_some() {
        &SPEEDS
    } else {
        &SPEEDS[..1]
    };
    let side = coast.side;
    let mut best: Option<(f64, f64, f64)> = None; // (cost, course, speed)
    let mut fallback = (f64::NEG_INFINITY, want_course, speed);
    // Backing off first, so that it wins a tie of the least unsafe.
    if let Some((c, s, floor)) = coast.astern {
        let m = hulls(me, velocity(c, s)).min(floor);
        if m >= 0.0 {
            best = Some((COAST_ASTERN_COST, c, s));
        } else {
            fallback = (m, c, s);
        }
    }
    let cost = |deg: f64, c: f64, share: f64| {
        let turn = crate::physics::model::angle_diff(c, heading)
            .abs()
            .to_degrees();
        let wrong_side = deg * side < 0.0 && deg.abs() < 180.0;
        let side_cost = if side == 0.0 {
            if deg < 0.0 { PORT_TURN_COST } else { 0.0 }
        } else {
            let stop = if share <= 0.0 { COAST_STOP_COST } else { 0.0 };
            stop + if wrong_side {
                COAST_WRONG_SIDE_COST
            } else {
                0.0
            }
        };
        deg.abs() / COST_PER_OFFSET_DEG
            + (turn - deg.abs()).max(0.0) / COST_PER_TURN_DEG
            + (1.0 - share) * SLOWDOWN_COST
            + side_cost
    };
    // The course held, while rounding the land under way (no faster than now wanted).
    if let Some((c, s)) = coast
        .held
        .map(|(c, s)| (c, s.min(speed)))
        .filter(|&(c, s)| side != 0.0 && s > 0.0 && !barred(coast.bar, c, s))
        && margin(me, c, s) >= 0.0
    {
        let deg = crate::physics::model::angle_diff(c, want_course).to_degrees();
        best = Some((cost(deg, c, s / speed) - COAST_SWITCH_COST, c, s));
    }
    let extra = COAST_OFFSETS.iter().map(|d| d * side);
    let offsets = OFFSETS.iter().copied().chain(extra.filter(|_| side != 0.0));
    for &share in speeds {
        for deg in offsets.clone() {
            let c = (want_course + deg.to_radians()).rem_euclid(std::f64::consts::TAU);
            let m = margin(me, c, speed * share);
            if m >= 0.0 && !barred(coast.bar, c, speed * share) {
                let cost = cost(deg, c, share);
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, c, speed * share));
                }
            } else if m > fallback.0 {
                fallback = (m, c, speed * share);
            }
        }
    }
    Some(best.map_or((fallback.1, fallback.2), |b| (b.1, b.2)))
}

/// While avoiding, the avoiding course and speed replace the helmsman's orders.
fn replace_orders(
    orders: &mut Vec<Order>,
    extra: &mut Vec<Order>,
    id: UnitId,
    row: &Row,
    helm: &crate::physics::Helm,
) {
    orders.retain(|o| o.unit != id || !matches!(o.command, Command::Course(_) | Command::Speed(_)));
    if let Some(c) = row.course
        && helm
            .ordered_course
            .is_none_or(|h| crate::physics::model::angle_diff(h, c).abs() > COURSE_EPSILON)
    {
        extra.push(Order {
            unit: id,
            command: Command::Course(c),
        });
    }
    if let Some(s) = row.speed
        && helm.ordered_speed != Some(s)
    {
        extra.push(Order {
            unit: id,
            command: Command::Speed(s),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    fn hull_at(x: f64, z: f64, v: DVec2) -> Hull {
        Hull {
            id: UnitId(1),
            position: DVec2::new(x, z),
            velocity: v,
            half_length: 70.0,
            beam: 19.0,
            submarine: false,
            hostile_side: crate::state::Side::Allies,
        }
    }

    #[test]
    fn head_on_is_unsafe_and_a_turn_clears_it() {
        let me = hull_at(0.0, 0.0, velocity(0.0, 5.0));
        let other = [hull_at(0.0, -2000.0, velocity(std::f64::consts::PI, 5.0))];
        assert!(margin(&me, velocity(0.0, 5.0), &other) < 0.0);
        assert!(margin(&me, velocity(60f64.to_radians(), 5.0), &other) > 0.0);
        // Parallel at the same speed 500 m abeam: safe.
        let beside = [hull_at(500.0, 0.0, velocity(0.0, 5.0))];
        assert!(margin(&me, velocity(0.0, 5.0), &beside) > 0.0);
    }

    #[test]
    fn a_net_ahead_turns_the_ship_along_it() {
        // A net east-west 600 m north of a ship heading north at 5 m/s.
        let me = hull_at(0.0, 0.0, velocity(0.0, 5.0));
        let net = [Barrier {
            a: DVec2::new(-2000.0, -600.0),
            b: DVec2::new(400.0, -600.0),
            half_width: 0.0,
        }];
        assert!(barrier_margin(&me, velocity(0.0, 5.0), &net) < 0.0);
        let wish = Wish {
            heading: 0.0,
            course: 0.0,
            speed: Some(5.0),
            at: 5.0,
        };
        let (c, s) = choose(
            &me,
            &[],
            &net,
            &|_, _| f64::INFINITY,
            wish,
            CoastPlan::default(),
        )
        .unwrap();
        // It turns to starboard, towards the near (east) end, and keeps clear.
        assert!(c > 0.0 && c < std::f64::consts::PI, "{c}");
        assert!(barrier_margin(&me, velocity(c, s), &net) >= 0.0);
        // Held at the net: it may run along it or back off, not on into it.
        let held = hull_at(0.0, -580.0, DVec2::ZERO);
        assert!(barrier_margin(&held, velocity(0.0, 3.0), &net) < 0.0);
        assert!(barrier_margin(&held, velocity(FRAC_PI_2, 3.0), &net) >= 0.0);
        assert!(barrier_margin(&held, velocity(PI, 3.0), &net) > 0.0);
        // Past the net's end the course north is free.
        let past = hull_at(800.0, 0.0, velocity(0.0, 5.0));
        assert!(barrier_margin(&past, velocity(0.0, 5.0), &net) >= 0.0);
    }

    /// A synthetic floor: `depth(x, z)` (negative: land).
    #[derive(Debug)]
    struct Chart(fn(f64, f64) -> f64);

    impl crate::seabed::SeabedSource for Chart {
        fn depth_at(&self, x: f64, z: f64) -> Option<f64> {
            Some((self.0)(x, z))
        }
    }

    /// 10 m above the sea on land, 1 in 5 down to 60 m from the shore (`d` m out).
    fn shore(d: f64) -> f64 {
        if d <= 0.0 {
            -10.0
        } else {
            (-10.0 + 0.2 * d).min(60.0)
        }
    }

    fn seabed(chart: fn(f64, f64) -> f64) -> crate::seabed::SeabedState {
        let mut s = crate::seabed::SeabedState::default();
        s.set_source(Some(std::sync::Arc::new(Chart(chart))));
        s
    }

    /// The shoal check of a 140 m hull with an 8.5 m keel at `at` heading `heading` at
    /// `speed`, turning on a 690 m radius.
    fn shoal_at(
        seabed: &crate::seabed::SeabedState,
        at: DVec2,
        heading: f64,
        speed: f64,
    ) -> Shoal<'_> {
        let ahead = velocity(heading, 70.0);
        let side = velocity(heading + FRAC_PI_2, 35.0);
        let need = 8.5 + SHOAL_MARGIN;
        let least = |q: DVec2| need.min(seabed.depth_at(q.x, q.y).unwrap() - SHOAL_MARGIN);
        Shoal {
            seabed,
            bow: at + ahead,
            stern: at - ahead,
            slack: 0.0,
            berth: 35.0,
            abeam: [least(at + ahead + side), least(at + ahead - side)],
            need,
            speed,
            heading,
            turn: 1.0 / 690.0,
        }
    }

    /// Land x < 1500, −3000 < z < −2000: a peninsula from the west, its tip to the east.
    fn west_peninsula(x: f64, z: f64) -> f64 {
        let dz = (-3000.0 - z).max(z + 2000.0).max(0.0);
        shore((x - 1500.0).max(0.0).hypot(dz))
    }

    /// The same from the east, its tip at x = −1500.
    fn east_peninsula(x: f64, z: f64) -> f64 {
        west_peninsula(-x, z)
    }

    /// The sea south of z = 0 and an inlet 500 m wide 2.5 km north into the land (the
    /// distance to the shore, roughly: enough for the checks below).
    fn inlet(x: f64, z: f64) -> f64 {
        if z > 0.0 {
            return shore(z.max(250.0 - x.abs()));
        }
        if x.abs() < 250.0 && z > -2500.0 {
            return shore((250.0 - x.abs()).min(z + 2500.0));
        }
        -10.0
    }

    #[test]
    fn rounding_the_land_under_way_is_no_steering_clear() {
        let mut a = AvoidState::default();
        let active = |speed| Row {
            active: true,
            course: Some(1.0),
            speed: Some(speed),
            ..Row::default()
        };
        a.rows = vec![active(5.0), active(5.0), active(0.0), active(-1.5)];
        let coasting = Coast {
            side: 1.0,
            ..Coast::default()
        };
        a.coast = vec![Coast::default(), coasting, coasting, coasting];
        let clear: Vec<_> = (0..4).map(|i| a.steering_clear(UnitId(i))).collect();
        // Clear of a hull; following a coast under way (she may dodge); stopped; backing off.
        assert_eq!(clear, [true, false, true, true]);
        let braking: Vec<_> = (0..4).map(|i| a.braking(UnitId(i))).collect();
        assert_eq!(braking, [false, false, true, true]);
    }

    /// Water 12 m deep everywhere.
    fn twelve_metres(_: f64, _: f64) -> f64 {
        12.0
    }

    #[test]
    fn a_flooded_ship_keeps_off_water_her_level_hull_could_cross() {
        let mut state = SimState::new(1);
        let class = state.add_class(crate::state::UnitClass {
            name: "cargo".into(),
            model: String::new(),
            params: ClassParams::Ship(crate::physics::ShipParams {
                hull: crate::physics::HullDims {
                    length: 140.0,
                    beam: 19.0,
                    draught: 8.5,
                },
                ..crate::physics::ShipParams::default()
            }),
        });
        let id = state.spawn(
            "cargo",
            UnitKind::Ship,
            crate::state::Side::Allies,
            class,
            false,
            crate::state::Body::default(),
        );
        state.set_seabed(Some(std::sync::Arc::new(Chart(twelve_metres))));
        // Level, her 8.5 m keel and the metre's margin clear 12 m of water.
        assert!(!too_shallow(&state, id, 0.0, -500.0));
        // Down by the head 3° her bow draws 8.5 + 56 sin 3° ≈ 11.4 m: too deep with the margin.
        state.bodies[id.index()].pitch = -3f64.to_radians();
        assert!(too_shallow(&state, id, 0.0, -500.0));
        // Level but settled 2.6 m.
        state.bodies[id.index()].pitch = 0.0;
        state.bodies[id.index()].position.y = -2.6;
        assert!(too_shallow(&state, id, 0.0, -500.0));
    }

    #[test]
    fn coast_side_rounds_the_nearer_tip() {
        // The waypoint 8 km north beyond a peninsula: round its tip, east or west.
        let goal = Some(DVec2::new(0.0, -8000.0));
        let west = seabed(west_peninsula);
        let s = shoal_at(&west, DVec2::ZERO, 0.0, 5.0);
        assert!(s.margin(0.0, 5.0) < 0.0, "the peninsula blocks north");
        assert_eq!(s.pick_side(0.0, goal, COAST_PROBE), 1.0);
        let east = seabed(east_peninsula);
        let s = shoal_at(&east, DVec2::ZERO, 0.0, 5.0);
        assert_eq!(s.pick_side(0.0, goal, COAST_PROBE), -1.0);
        // Without a goal the ray along the course decides the same way.
        assert_eq!(s.pick_side(0.0, None, COAST_PROBE), -1.0);
    }

    #[test]
    fn coast_a_ship_at_the_head_of_an_inlet_may_only_back_off() {
        // Stopped 400 m from the head of a 500 m inlet, too narrow for her turn.
        let floor = seabed(inlet);
        let s = shoal_at(&floor, DVec2::new(0.0, -2000.0), 0.0, 0.0);
        for deg in [0.0, 30.0, 90.0, 150.0, 180.0, -90.0] {
            assert!(s.margin(f64::to_radians(deg), 5.0) < 0.0, "{deg}°");
        }
        assert!(s.astern_margin(1.5) >= 0.0);
        // Backed out to sea she can turn.
        let out = shoal_at(&floor, DVec2::new(0.0, 1500.0), 0.0, 0.0);
        assert!(out.margin(PI, 5.0) >= 0.0);
    }

    #[test]
    fn close_along_a_shore_she_may_run_on_but_not_close_it() {
        // 120 m off the peninsula's south shore heading east: the water 35 m abeam to port
        // is already shallower than she needs.
        let floor = seabed(west_peninsula);
        let s = shoal_at(&floor, DVec2::new(-5000.0, -1880.0), FRAC_PI_2, 3.0);
        assert!(s.abeam[1] < s.need);
        assert!(s.margin(FRAC_PI_2, 3.0) >= 0.0);
        assert!(s.margin(80f64.to_radians(), 3.0) < 0.0);
        assert!(s.margin(100f64.to_radians(), 3.0) >= 0.0);
    }

    fn coast_wish() -> Wish {
        Wish {
            heading: 0.0,
            course: 0.0,
            speed: Some(5.0),
            at: 5.0,
        }
    }

    #[test]
    fn rounding_the_land_a_ship_stays_under_way() {
        let me = hull_at(0.0, 0.0, velocity(0.0, 5.0));
        // Only 105° to starboard is clear under way; a stop is always clear.
        let floor = |c: f64, v: f64| {
            let off = crate::physics::model::angle_diff(c, 0.0).to_degrees();
            if v == 0.0 || (off - 105.0).abs() < 1.0 {
                f64::INFINITY
            } else {
                -100.0
            }
        };
        let plain = choose(&me, &[], &[], &floor, coast_wish(), CoastPlan::default());
        assert_eq!(plain.unwrap().1, 0.0, "without coast routing she stops");
        let plan = CoastPlan {
            side: 1.0,
            ..CoastPlan::default()
        };
        let (c, s) = choose(&me, &[], &[], &floor, coast_wish(), plan).unwrap();
        assert!((c.to_degrees() - 105.0).abs() < 1e-6 && s == 5.0, "{c} {s}");
    }

    #[test]
    fn with_nothing_clear_ahead_she_backs_off_then_turns_away() {
        let me = hull_at(0.0, 0.0, DVec2::ZERO);
        let closed = |_: f64, v: f64| if v == 0.0 { f64::INFINITY } else { -100.0 };
        let plan = CoastPlan {
            side: 1.0,
            astern: Some((0.0, -1.5, f64::INFINITY)),
            ..CoastPlan::default()
        };
        let (c, s) = choose(&me, &[], &[], &closed, coast_wish(), plan).unwrap();
        assert_eq!((c, s), (0.0, -1.5));
        // Astern closed too: she stops.
        let boxed = CoastPlan {
            astern: Some((0.0, -1.5, -10.0)),
            ..plan
        };
        let (_, s) = choose(&me, &[], &[], &closed, coast_wish(), boxed).unwrap();
        assert_eq!(s, 0.0);
        // Backing off heading north, her course south: the way she backed out of (ahead
        // on her heading) and a turn away to 240° are both clear: she turns away.
        let open = |c: f64, _: f64| {
            let deg = c.to_degrees().rem_euclid(360.0);
            if !(1.0..=359.0).contains(&deg) || (deg - 240.0).abs() < 1.0 {
                f64::INFINITY
            } else {
                -100.0
            }
        };
        let backing = CoastPlan {
            bar: Some(0.0),
            ..plan
        };
        let south = Wish {
            course: PI,
            ..coast_wish()
        };
        let (c, s) = choose(&me, &[], &[], &open, south, backing).unwrap();
        assert!((c.to_degrees() - 240.0).abs() < 1e-6 && s > 0.0, "{c} {s}");
        // Only ahead on her heading clear: she backs on; with no dead end, she goes ahead.
        let ahead = |c: f64, _: f64| {
            if crate::physics::model::angle_diff(c, 0.0).abs() < 1e-3 {
                f64::INFINITY
            } else {
                -100.0
            }
        };
        let (_, s) = choose(&me, &[], &[], &ahead, south, backing).unwrap();
        assert_eq!(s, -1.5);
        let (c, s) = choose(&me, &[], &[], &ahead, south, plan).unwrap();
        assert!(c.abs() < 1e-6 && s > 0.0, "{c} {s}");
    }

    #[test]
    fn along_a_shore_she_holds_her_course_while_it_is_clear() {
        let me = hull_at(0.0, 0.0, velocity(60f64.to_radians(), 5.0));
        let wish = Wish {
            heading: 60f64.to_radians(),
            ..coast_wish()
        };
        // 45° and more to starboard are clear; she holds 60°.
        let floor = |c: f64, _: f64| {
            let off = crate::physics::model::angle_diff(c, 0.0).to_degrees();
            if off >= 44.0 { f64::INFINITY } else { -100.0 }
        };
        let held = CoastPlan {
            side: 1.0,
            held: Some((60f64.to_radians(), 5.0)),
            ..CoastPlan::default()
        };
        let (c, _) = choose(&me, &[], &[], &floor, wish, held).unwrap();
        assert!((c.to_degrees() - 60.0).abs() < 1e-6, "{}", c.to_degrees());
        // Once 15° is clear too she turns back towards her course.
        let wider = |c: f64, _: f64| {
            let off = crate::physics::model::angle_diff(c, 0.0).to_degrees();
            if off >= 14.0 { f64::INFINITY } else { -100.0 }
        };
        let (c, _) = choose(&me, &[], &[], &wider, wish, held).unwrap();
        assert!((c.to_degrees() - 15.0).abs() < 1e-6, "{}", c.to_degrees());
        // Held at more than she now wants, she slows to the wanted speed.
        let faster = CoastPlan {
            held: Some((60f64.to_radians(), 8.0)),
            ..held
        };
        let (c, s) = choose(&me, &[], &[], &floor, wish, faster).unwrap();
        assert!((c.to_degrees() - 60.0).abs() < 1e-6 && s == 5.0, "{c} {s}");
    }

    #[test]
    fn a_dead_end_she_backed_out_of_stays_closed() {
        let me = hull_at(0.0, 0.0, velocity(0.0, 5.0));
        let clear = |_: f64, _: f64| f64::INFINITY;
        assert!(choose(&me, &[], &[], &clear, coast_wish(), CoastPlan::default()).is_none());
        // The dead end lies north: her wanted course north, though clear, is not taken; the
        // least turn 90° off it is.
        let plan = CoastPlan {
            side: 1.0,
            bar: Some(0.0),
            ..CoastPlan::default()
        };
        let (c, s) = choose(&me, &[], &[], &clear, coast_wish(), plan).unwrap();
        assert!((c.to_degrees() - 90.0).abs() < 1e-6 && s == 5.0, "{c} {s}");
        assert!(barred(Some(0.0), 0.5, 5.0) && !barred(Some(0.0), 0.5, -1.5));
        assert!(!barred(Some(0.0), PI, 5.0) && !barred(None, 0.0, 5.0));
    }

    #[test]
    fn segments_cross_or_keep_their_distance() {
        let d = segment_segment(
            DVec2::new(0.0, -1.0),
            DVec2::new(0.0, 1.0),
            DVec2::new(-1.0, 0.0),
            DVec2::new(1.0, 0.0),
        );
        assert_eq!(d, 0.0);
        let d = segment_segment(
            DVec2::new(0.0, 0.0),
            DVec2::new(0.0, 10.0),
            DVec2::new(3.0, 5.0),
            DVec2::new(9.0, 5.0),
        );
        assert!((d - 3.0).abs() < 1e-9);
    }
}
