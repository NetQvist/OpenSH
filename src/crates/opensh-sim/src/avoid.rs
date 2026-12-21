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
//! off water shallower than its keel plus [`SHOAL_MARGIN`]: a velocity whose track from the
//! bow over [`SHOAL_LOOK_AHEAD`] meets such water is unsafe; one exempt from the floor
//! (it started in a harbour the 1 km relief makes too shallow) avoids only water shallower
//! than where it is. So a
//! ship whose course leads onto a bank turns along it or stops short of it rather than run
//! aground.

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
}

/// Avoidance memory of every unit (`SimState::avoid`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AvoidState {
    rows: Vec<Row>,
}

impl AvoidState {
    /// True while unit `id` is steering clear of another hull.
    pub fn active(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.active)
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
    /// The shoal check for unit `id` (`None`: no floor, a submerged boat, or not a hull).
    fn of(state: &'a SimState, me: &Hull) -> Option<Self> {
        if !state.seabed.has_source() {
            return None;
        }
        let body = &state.bodies[me.id.index()];
        let (keel, steer) = match &state.class_of(me.id).params {
            ClassParams::Ship(p) => (p.hull.draught, HullSteer::of_ship(p)),
            ClassParams::Submarine(p) if crate::physics::SubmarineParams::surfaced(body) => {
                (p.keel_depth(body), HullSteer::of_boat(p))
            }
            _ => return None,
        };
        let at = body.speed.max(SHOAL_TURN_SPEED);
        let turn = SHOAL_TURN_SHARE * steer.steady_rate(SHIP_MAX_RUDDER, at).abs() / at;
        let f = body.forward();
        let bow = me.position + DVec2::new(f.x, f.z).normalize_or_zero() * me.half_length;
        // Exempt from the floor (it started where the relief is too shallow for it): only
        // water shallower than here is a shoal.
        let mut need = keel + SHOAL_MARGIN;
        if state.seabed.exempt(me.id) {
            let here = state.seabed.depth_at(bow.x, bow.y).unwrap_or(f64::INFINITY);
            need = need.min(here - SHOAL_MARGIN);
        }
        Some(Self {
            seabed: &state.seabed,
            bow,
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
    /// enough water.
    fn margin(&self, course: f64, speed: f64) -> f64 {
        let run = if speed > 0.0 {
            (speed * SHOAL_LOOK_AHEAD).max(std::f64::consts::PI / self.turn.max(1e-9))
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
            if self
                .seabed
                .depth_at(p.x, p.y)
                .is_some_and(|d| d < self.need)
            {
                return s - len - SHOAL_STEP;
            }
        }
        f64::INFINITY
    }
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
        {
            continue;
        }
        if state.ai.helmsman(me.id).is_none() && !state.asw.controls(me.id) {
            continue;
        }
        let row = state.avoid.rows[i];
        let helm = state.physics.helm(me.id);
        // A ship dodging a torpedo turns hard over, not on the course wanted before: she is
        // judged on her present heading (*ours*: her turn's circle is not predicted).
        let dodging = state.ai.dodging(me.id).is_some();
        let want_course = row
            .want_course
            .or(helm.ordered_course)
            .unwrap_or(state.bodies[i].heading);
        let want_speed = row.want_speed.or(helm.ordered_speed);
        if (tick + i as u64).is_multiple_of(INTERVAL) {
            neighbours(state, hulls, me, near, others);
            let speed = want_speed.unwrap_or(state.bodies[i].speed.max(0.0));
            let reach = speed.max(me.velocity.length()) * LOOK_AHEAD + NEIGHBOUR_MARGIN;
            barriers(state, me, reach, walls, fields_near);
            let shoal = Shoal::of(state, me);
            let floor = |c: f64, v: f64| shoal.as_ref().map_or(f64::INFINITY, |s| s.margin(c, v));
            let heading = state.bodies[i].heading;
            let wish = Wish {
                heading,
                course: if dodging { heading } else { want_course },
                speed: want_speed,
                at: speed,
            };
            // Once avoidance steers a dodging ship, her dodge ends the next tick and gives
            // back its wishes (`ai::may_dodge` refuses while `active`), which this notes.
            let next = choose(me, others, walls, &floor, wish);
            let row = &mut state.avoid.rows[i];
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
                    extra.push(Order {
                        unit: me.id,
                        command: Command::Course(want_course),
                    });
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

/// The avoiding (course, speed) for `me`, or `None` when the wanted velocity is safe
/// from the `others`, the `walls` and the floor (`shoal`: a course and speed's margin, as
/// [`Shoal::margin`]). The cheapest safe candidate, else the one with the best margin.
fn choose(
    me: &Hull,
    others: &[Hull],
    walls: &[Barrier],
    shoal: &dyn Fn(f64, f64) -> f64,
    wish: Wish,
) -> Option<(f64, f64)> {
    let Wish {
        heading,
        course: want_course,
        speed: want_speed,
        at: speed,
    } = wish;
    let margin = |me: &Hull, course: f64, speed: f64, others: &[Hull]| {
        let v = velocity(course, speed);
        let m = margin(me, v, others).min(barrier_margin(me, v, walls));
        if m < 0.0 {
            m
        } else {
            m.min(shoal(course, speed))
        }
    };
    let wanted = margin(me, want_course, speed, others);
    if wanted >= 0.0 {
        return None;
    }
    let speeds: &[f64] = if want_speed.is_some() {
        &SPEEDS
    } else {
        &SPEEDS[..1]
    };
    let mut best: Option<(f64, f64, f64)> = None; // (cost, course, speed)
    let mut fallback = (f64::NEG_INFINITY, want_course, speed);
    for &share in speeds {
        for &deg in &OFFSETS {
            let c = (want_course + deg.to_radians()).rem_euclid(std::f64::consts::TAU);
            let m = margin(me, c, speed * share, others);
            if m >= 0.0 {
                let turn = crate::physics::model::angle_diff(c, heading)
                    .abs()
                    .to_degrees();
                let cost = deg.abs() / COST_PER_OFFSET_DEG
                    + (turn - deg.abs()).max(0.0) / COST_PER_TURN_DEG
                    + (1.0 - share) * SLOWDOWN_COST
                    + if deg < 0.0 { PORT_TURN_COST } else { 0.0 };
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
        let (c, s) = choose(&me, &[], &net, &|_, _| f64::INFINITY, wish).unwrap();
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
