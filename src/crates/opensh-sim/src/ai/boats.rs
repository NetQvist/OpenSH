//! AI U-boats' tactics (`documentation/simulation/ai.md`, "AI U-boats"): an AI submarine on
//! a helmsman's route dives and turns away from escorts and aircraft, shadows a convoy by
//! day at the edge of sight ahead and abeam (surfaced, reporting it) and closes in at night
//! to attack. It gives its orders through the normal [`Order`] path (course, speed, depth,
//! crash dive), so the submarine physics moves it exactly as the player's boat; the
//! helmsman is suspended meanwhile ([`BoatsState::controls`]) and resumes its route after.
//!
//! The rules and numbers are *ours* (`documentation/open-values.md`, "AI U-boats"): the
//! data has no AI submarine tactics (the units' `.cfg`, `Sim.cfg` and `AI_Sensors.dat` of
//! the three sets searched); the observer's account (`notes/observed/career/campaign-world.md`)
//! says only that other boats join attacks. The night attack, the day shadowing and the
//! hourly homing signal follow the historical pack tactics and the data's own pack lines
//! ("Homing signals every hour", the packs' radio strings).
//!
//! - **Evade**: a hostile aircraft held within [`AIR_THREAT_RANGE`] while surfaced: crash
//!   dive; a hostile warship held within [`ESCORT_CLOSE_RANGE`], or within
//!   [`ESCORT_THREAT_RANGE`] and hunting or heading for the boat: dive to the class's crash
//!   depth (`CrashDepth`, *data*). Course straight away from the threat at half the
//!   electric flank speed. Once no threat has been held for [`QUIET_S`] the boat comes back
//!   to its route's depth (or surfaces) and its route.
//! - **Shadow** (by day, a boat with a loaded tube): the nearest hostile merchant held
//!   within [`SHADOW_SEEK_RANGE`], or its convoy's guide point and base course. The station
//!   lies [`SHADOW_ANGLE`] off the convoy's bow on the side the boat is on, at
//!   [`SHADOW_SHARE`] of the visibility (between [`SHADOW_MIN`] and [`SHADOW_MAX`]);
//!   surfaced, at flank speed until near it, then at the convoy's speed. A report
//!   ([`ShadowReport`]) on taking up the shadow and every [`REPORT_S`].
//! - **Attack** (in the dark: the visual model's night light): the boat closes the
//!   nearest merchant surfaced to [`ATTACK_RANGE`] and keeps abeam of it at its speed (the
//!   game's AI torpedo fire takes its shots from there).
//! - **Lost**: no merchant held for [`LOST_S`]: back to the route.

use glam::DVec3;
use opensh_core::angle::{angle_diff, bearing_of, heading_vector, horizontal};

use crate::command::{Command, Order};
use crate::physics::SubmarineParams;
use crate::sensors::acoustic::hostile;
use crate::state::{ClassParams, SimState, UnitId, UnitKind};
use crate::time::{TICKS_PER_SECOND, Tick};

/// A hostile aircraft held this close sends a surfaced boat down (m). *Guess* (a lookout's
/// sighting with time to dive).
pub const AIR_THREAT_RANGE: f64 = 12_000.0;
/// A hostile warship held this close sends the boat down whatever it does (m). *Guess.*
pub const ESCORT_CLOSE_RANGE: f64 = 2500.0;
/// A hostile warship held this close that hunts the boat or heads for it sends the boat
/// down (m). *Guess.*
pub const ESCORT_THREAT_RANGE: f64 = 6000.0;
/// "Heads for it": its course within this of the bearing to the boat (rad). *Guess.*
const HEADING_FOR: f64 = 30.0 * std::f64::consts::PI / 180.0;
/// With no threat held this long the boat comes back to its route (s). *Guess.*
pub const QUIET_S: f64 = 900.0;
/// Evading speed: this share of the electric flank speed. *Guess* (slow and quiet).
pub const EVADE_SPEED_SHARE: f64 = 0.5;
/// A hostile merchant held this close is shadowed (m). *Guess.*
pub const SHADOW_SEEK_RANGE: f64 = 25_000.0;
/// The shadowing station: this share of the visibility from the convoy. *Guess* (at the
/// edge of sight: the boat sees the masts, the convoy hardly the low tower).
pub const SHADOW_SHARE: f64 = 0.8;
/// Nearest shadowing distance (m). *Guess.*
pub const SHADOW_MIN: f64 = 4000.0;
/// Farthest shadowing distance (m). *Guess.*
pub const SHADOW_MAX: f64 = 15_000.0;
/// The station's bearing off the convoy's bow (rad): ahead and abeam. *Guess.*
pub const SHADOW_ANGLE: f64 = 60.0 * std::f64::consts::PI / 180.0;
/// Within this of the station the boat keeps the convoy's course and speed (m). *Guess.*
const STATION_RADIUS: f64 = 1500.0;
/// At night the boat closes a merchant to this range (m). *Guess* (inside the game's AI
/// torpedo range, 3 km).
pub const ATTACK_RANGE: f64 = 2000.0;
/// A target not held this long is given up (s). *Guess.*
pub const LOST_S: f64 = 1800.0;
/// A shadowing boat reports every this many seconds: the data's pack line "Homing
/// signals every hour" (the packs' radio strings).
pub const REPORT_S: f64 = 3600.0;
/// Course changes smaller than this are not ordered again (rad, 1°).
const COURSE_STEP: f64 = std::f64::consts::PI / 180.0;
/// Speed changes smaller than this are not ordered again (m/s).
const SPEED_STEP: f64 = 0.1;

/// What an AI boat does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BoatMode {
    /// Its route (the helmsman steers).
    #[default]
    Patrol,
    /// Dived and turning away from an escort or aircraft.
    Evade,
    /// Shadowing a convoy at the edge of sight by day.
    Shadow,
    /// Closing a merchant at night.
    Attack,
}

/// One AI boat's tactics.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Row {
    pub(crate) mode: BoatMode,
    /// When it last held a threat.
    pub(crate) threat_at: Option<Tick>,
    /// Where the threat was.
    pub(crate) threat: Option<DVec3>,
    /// The merchant shadowed or attacked (unit number).
    pub(crate) target: Option<u32>,
    /// When it last held the target.
    pub(crate) seen_at: Option<Tick>,
    /// When it last reported the convoy.
    pub(crate) reported: Option<Tick>,
}

/// A shadowing boat's report of the convoy it holds (the game turns it into a contact
/// report and its orders).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShadowReport {
    /// The reporting boat.
    pub boat: UnitId,
    /// The ship it holds.
    pub target: UnitId,
}

/// The AI boats' tactics (`SimState::ai.boats`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoatsState {
    pub(crate) rows: Vec<Row>,
    /// Reports not yet taken by the game (not saved: taken at the next streaming step).
    reports: Vec<ShadowReport>,
}

impl BoatsState {
    /// True while the tactics, not the helmsman, steer unit `id`.
    pub fn controls(&self, id: UnitId) -> bool {
        self.mode(id) != BoatMode::Patrol
    }

    /// What unit `id` does.
    pub fn mode(&self, id: UnitId) -> BoatMode {
        self.rows
            .get(id.index())
            .map_or(BoatMode::Patrol, |r| r.mode)
    }

    /// The merchant unit `id` shadows or attacks.
    pub fn target(&self, id: UnitId) -> Option<UnitId> {
        self.rows
            .get(id.index())
            .filter(|r| matches!(r.mode, BoatMode::Shadow | BoatMode::Attack))
            .and_then(|r| r.target)
            .map(UnitId)
    }

    /// The shadowing reports since the last call.
    pub fn take_reports(&mut self) -> Vec<ShadowReport> {
        std::mem::take(&mut self.reports)
    }
}

/// True for an AI submarine on a helmsman's route.
fn ai_boat(state: &SimState, id: UnitId) -> bool {
    let u = &state.units[id.index()];
    u.alive
        && !u.removed
        && !u.player
        && !u.docked
        && u.kind == UnitKind::Submarine
        && state.ai.helmsman(id).is_some()
}

/// The threat a boat holds now: (where, an aircraft).
fn threat(state: &SimState, id: UnitId, surfaced: bool) -> Option<(DVec3, bool)> {
    let me = state.bodies[id.index()].position;
    let side = state.units[id.index()].side;
    let mut best: Option<(f64, DVec3, bool)> = None;
    for t in state.live_ids() {
        let u = &state.units[t.index()];
        if !u.alive || u.removed || !hostile(side, u.side) || !state.sensors.holds(id, t) {
            continue;
        }
        let tb = &state.bodies[t.index()];
        let d = horizontal(tb.position - me);
        let danger = match (&state.class_of(t).params, u.kind) {
            (ClassParams::Aircraft(_), UnitKind::Aircraft) => surfaced && d <= AIR_THREAT_RANGE,
            (ClassParams::Ship(p), UnitKind::Ship) if p.is_warship() => {
                let towards = angle_diff(tb.heading, bearing_of(me - tb.position)).abs();
                d <= ESCORT_CLOSE_RANGE
                    || d <= ESCORT_THREAT_RANGE
                        && (state.asw.controls(t) || towards <= HEADING_FOR && tb.speed > 0.5)
            }
            _ => false,
        };
        if danger && best.is_none_or(|b| d < b.0) {
            best = Some((d, tb.position, u.kind == UnitKind::Aircraft));
        }
    }
    best.map(|(_, p, air)| (p, air))
}

/// The nearest hostile merchant `id` holds within [`SHADOW_SEEK_RANGE`].
fn merchant_in_sight(state: &SimState, id: UnitId) -> Option<UnitId> {
    let me = state.bodies[id.index()].position;
    let side = state.units[id.index()].side;
    state
        .ids()
        .filter(|&t| {
            let u = &state.units[t.index()];
            u.alive
                && !u.removed
                && u.kind == UnitKind::Ship
                && hostile(side, u.side)
                && matches!(&state.class_of(t).params, ClassParams::Ship(p) if p.is_merchant())
                && state.sensors.holds(id, t)
        })
        .map(|t| (t, horizontal(state.bodies[t.index()].position - me)))
        .filter(|(_, d)| *d <= SHADOW_SEEK_RANGE)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(t, _)| t)
}

/// A boat with a torpedo in a tube.
fn armed(state: &SimState, id: UnitId) -> bool {
    state.weapons.tubes(id).iter().any(|t| t.loaded.is_some())
}

/// What a convoy (or a lone merchant) shows: guide point, course, speed.
fn formation(state: &SimState, t: UnitId) -> (DVec3, f64, f64) {
    if let Some(v) = state.convoy.convoy_of(t).and_then(|c| state.convoy.view(c)) {
        return (v.position, v.course, v.speed);
    }
    let b = &state.bodies[t.index()];
    (b.position, b.heading, b.speed.max(0.0))
}

/// The shadowing station for a boat at `me` on a formation at `guide` steering `course`.
pub fn shadow_station(me: DVec3, guide: DVec3, course: f64, visibility: f64) -> DVec3 {
    let side = {
        let f = heading_vector(course);
        let r = me - guide;
        // Starboard (+) or port (−) of the formation's track: the cross product of the
        // course and the offset in east/north coordinates is negative to starboard.
        if f.x * (-r.z) - (-f.z) * r.x <= 0.0 {
            1.0
        } else {
            -1.0
        }
    };
    let d = (SHADOW_SHARE * visibility).clamp(SHADOW_MIN, SHADOW_MAX);
    guide + heading_vector(course + side * SHADOW_ANGLE) * d
}

/// The orders that bring the boat's helm to `course`, `speed` and `depth` (only what
/// differs from what it holds).
fn give(
    state: &SimState,
    id: UnitId,
    course: f64,
    speed: f64,
    depth: Option<f64>,
    orders: &mut Vec<Order>,
) {
    let helm = state.physics.helm(id);
    let mut emit = |command| orders.push(Order { unit: id, command });
    if helm
        .ordered_course
        .is_none_or(|c| angle_diff(c, course).abs() > COURSE_STEP)
    {
        emit(Command::Course(course.rem_euclid(std::f64::consts::TAU)));
    }
    if helm
        .ordered_speed
        .is_none_or(|s| (s - speed).abs() > SPEED_STEP)
    {
        emit(Command::Speed(speed));
    }
    if let Some(depth) = depth.filter(|d| (helm.ordered_depth - d).abs() > 0.5) {
        emit(Command::Depth(depth));
    }
}

/// Runs the AI boats' tactics (once a second per boat, staggered) and appends their
/// orders; called by the helmsmen's update before they steer.
pub(crate) fn update(state: &mut SimState, orders: &mut Vec<Order>) {
    let n = state.units.len();
    if state.ai.boats.rows.len() < n {
        state.ai.boats.rows.resize(n, Row::default());
    }
    let tick = state.tick;
    let dark = crate::land::dark(state);
    let visibility = state.sensors.environment.visibility.max(0.0);
    for i in 0..n {
        if !(tick.0 + i as u64).is_multiple_of(u64::from(TICKS_PER_SECOND)) {
            continue;
        }
        let id = UnitId(i as u32);
        if !ai_boat(state, id) {
            if state.ai.boats.rows[i].mode != BoatMode::Patrol {
                state.ai.boats.rows[i] = Row::default();
            }
            continue;
        }
        let ClassParams::Submarine(p) = &state.class_of(id).params else {
            continue;
        };
        let p = p.clone();
        let body = state.bodies[i];
        let surfaced = SubmarineParams::surfaced(&body);
        let mut row = state.ai.boats.rows[i].clone();
        let was = row.mode;
        let seconds = |since: Option<Tick>| {
            since.map_or(f64::INFINITY, |t| {
                tick.0.saturating_sub(t.0) as f64 / f64::from(TICKS_PER_SECOND)
            })
        };
        // Threats first.
        let mut crash = false;
        if let Some((at, air)) = threat(state, id, surfaced) {
            row.threat_at = Some(tick);
            row.threat = Some(at);
            if was != BoatMode::Evade && air && surfaced {
                crash = true;
                orders.push(Order {
                    unit: id,
                    command: Command::CrashDive,
                });
            }
            row.mode = BoatMode::Evade;
        } else if was == BoatMode::Evade && seconds(row.threat_at) >= QUIET_S {
            row.mode = BoatMode::Patrol;
        }
        // Shadowing and attacking.
        if row.mode != BoatMode::Evade {
            let seen = merchant_in_sight(state, id).filter(|_| armed(state, id));
            if let Some(t) = seen {
                row.target = Some(t.0);
                row.seen_at = Some(tick);
            }
            let target = row.target.map(UnitId).filter(|t| {
                state
                    .units
                    .get(t.index())
                    .is_some_and(|u| u.alive && !u.removed)
            });
            row.mode = match target {
                Some(_) if seconds(row.seen_at) < LOST_S => {
                    if dark {
                        BoatMode::Attack
                    } else {
                        BoatMode::Shadow
                    }
                }
                _ => {
                    row.target = None;
                    BoatMode::Patrol
                }
            };
        }
        let surface_flank = p.ship.max_speed().max(1.0);
        match row.mode {
            BoatMode::Patrol => {
                if was != BoatMode::Patrol {
                    // Back to the route: its depth (or the surface) and its orders.
                    let depth = state
                        .ai
                        .helmsman(id)
                        .and_then(|h| h.route.depth)
                        .unwrap_or(0.0);
                    orders.push(Order {
                        unit: id,
                        command: Command::Depth(depth),
                    });
                    state.ai.resume(id);
                }
            }
            BoatMode::Evade => {
                let from = row.threat.unwrap_or(body.position);
                let away = bearing_of(body.position - from);
                let speed = EVADE_SPEED_SHARE * p.electric.max_speed.max(0.5);
                let depth = (!crash).then_some(p.depths.crash);
                give(state, id, away, speed, depth, orders);
            }
            BoatMode::Shadow => {
                let t = UnitId(row.target.unwrap_or_default());
                let (guide, course, speed) = formation(state, t);
                let station = shadow_station(body.position, guide, course, visibility);
                let to = station - body.position;
                let (c, s) = if horizontal(to) <= STATION_RADIUS {
                    (course, speed)
                } else {
                    (bearing_of(to), surface_flank)
                };
                give(state, id, c, s, Some(0.0), orders);
                if seconds(row.reported) >= REPORT_S || was != BoatMode::Shadow {
                    row.reported = Some(tick);
                    state.ai.boats.reports.push(ShadowReport {
                        boat: id,
                        target: t,
                    });
                }
            }
            BoatMode::Attack => {
                let t = UnitId(row.target.unwrap_or_default());
                let tb = state.bodies[t.index()];
                let to = tb.position - body.position;
                let d = horizontal(to);
                let (c, s) = if d <= ATTACK_RANGE {
                    (tb.heading, tb.speed.max(0.0))
                } else {
                    let lead =
                        tb.position + heading_vector(tb.heading) * tb.speed * (d / surface_flank);
                    (bearing_of(lead - body.position), surface_flank)
                };
                give(state, id, c, s, Some(0.0), orders);
            }
        }
        state.ai.boats.rows[i] = row;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{Route, Waypoint};
    use crate::physics::{HullDims, ShipParams};
    use crate::state::{Body, Side, UnitClass};
    use crate::weapons::load::{StoreSlots, SubmarineFit};

    /// A state with an armed AI boat (unit 0, Axis) on a route north at 4 m/s, surfaced at
    /// the origin, and one Allied ship of `unit_type` at `at` heading `heading`.
    fn scene(unit_type: i32, at: DVec3, heading: f64) -> (SimState, UnitId, UnitId) {
        let mut s = SimState::new(1);
        let torpedo = s.add_class(UnitClass {
            name: "G7e".into(),
            model: String::new(),
            params: ClassParams::Torpedo(Default::default()),
        });
        let kind = s.classes[torpedo.0 as usize].clone();
        s.weapons.register_fit(
            "boat",
            SubmarineFit {
                unit: "boat".into(),
                class_name: "boat".into(),
                fore_tubes: 1,
                aft_tubes: 0,
                kinds: vec![kind],
                tubes: vec![Some(0)],
                fore_reserve: vec![],
                aft_reserve: vec![],
                fore_external: vec![],
                aft_external: vec![],
                fore_reload_seconds: 600.0,
                aft_reload_seconds: 600.0,
                transfer_seconds: 396.0,
                eject_seconds: crate::weapons::EJECT_SECONDS,
                salvos: Vec::new(),
                slots: StoreSlots::default(),
            },
        );
        let boat_class = s.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let ship_class = s.add_class(UnitClass {
            name: "ship".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams {
                hull: HullDims {
                    length: 100.0,
                    beam: 12.0,
                    draught: 5.0,
                },
                unit_type,
                ..ShipParams::default()
            }),
        });
        let boat = s.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            boat_class,
            false,
            Body::default(),
        );
        let ship = s.spawn(
            "ship",
            UnitKind::Ship,
            Side::Allies,
            ship_class,
            false,
            Body {
                position: at,
                heading,
                speed: 4.0,
                ..Body::default()
            },
        );
        s.ai.set_route(
            boat,
            Route::new(
                vec![Waypoint::new(DVec3::new(0.0, 0.0, -50_000.0), 4.0)],
                4.0,
            ),
        );
        s.sensors.environment.visibility = 10_000.0;
        s.sensors.environment.daylight = 1.0;
        s.sensors.force_hold(boat, ship);
        (s, boat, ship)
    }

    fn run(s: &mut SimState) -> Vec<Order> {
        let mut orders = Vec::new();
        update(s, &mut orders);
        orders
    }

    #[test]
    fn an_escort_coming_at_the_boat_sends_it_down_and_away() {
        // A destroyer 4 km east heading west, at the boat.
        let (mut s, boat, _) = scene(4, DVec3::new(4000.0, 0.0, 0.0), 1.5 * std::f64::consts::PI);
        let orders = run(&mut s);
        assert_eq!(s.ai.boats.mode(boat), BoatMode::Evade);
        assert!(s.ai.boats.controls(boat));
        let course = orders.iter().find_map(|o| match o.command {
            Command::Course(c) => Some(c),
            _ => None,
        });
        // Straight away from it: west.
        assert!((course.unwrap() - 1.5 * std::f64::consts::PI).abs() < 0.02);
        assert!(
            orders
                .iter()
                .any(|o| matches!(o.command, Command::Depth(d) if d > 20.0))
        );
        // The same destroyer steaming away: no threat beyond the close range.
        let (mut s, boat, _) = scene(4, DVec3::new(4000.0, 0.0, 0.0), 0.5 * std::f64::consts::PI);
        run(&mut s);
        assert_ne!(s.ai.boats.mode(boat), BoatMode::Evade);
    }

    #[test]
    fn a_merchant_is_shadowed_by_day_reported_and_attacked_at_night() {
        let (mut s, boat, ship) = scene(100, DVec3::new(9000.0, 0.0, -3000.0), 0.0);
        let orders = run(&mut s);
        assert_eq!(s.ai.boats.mode(boat), BoatMode::Shadow);
        assert_eq!(s.ai.boats.target(boat), Some(ship));
        assert!(
            orders
                .iter()
                .any(|o| matches!(o.command, Command::Course(_)))
        );
        let reports = s.ai.boats.take_reports();
        assert_eq!(reports, vec![ShadowReport { boat, target: ship }]);
        // Night: the boat closes in.
        s.sensors.environment.daylight = 0.0;
        s.tick = Tick(u64::from(TICKS_PER_SECOND));
        run(&mut s);
        assert_eq!(s.ai.boats.mode(boat), BoatMode::Attack);
        // An unarmed boat (a tanker) does not shadow.
        let (mut s, boat, _) = scene(100, DVec3::new(9000.0, 0.0, -3000.0), 0.0);
        s.weapons = Default::default();
        s.weapons.on_spawn(boat, &s.classes[1].clone());
        s.weapons.on_spawn(UnitId(1), &s.classes[2].clone());
        run(&mut s);
        assert_eq!(s.ai.boats.mode(boat), BoatMode::Patrol);
    }

    #[test]
    fn the_station_lies_ahead_and_abeam_on_the_boats_side() {
        // Convoy at the origin steering north; the boat to the east (starboard).
        let st = shadow_station(DVec3::new(5000.0, 0.0, 0.0), DVec3::ZERO, 0.0, 10_000.0);
        let d = horizontal(st);
        assert!((d - 8000.0).abs() < 1e-6, "{d}");
        assert!(
            st.x > 0.0 && st.z < 0.0,
            "ahead (north, −z) and to starboard: {st}"
        );
        // To port: the mirror.
        let st = shadow_station(DVec3::new(-5000.0, 0.0, 0.0), DVec3::ZERO, 0.0, 10_000.0);
        assert!(st.x < 0.0 && st.z < 0.0, "{st}");
        // Poor visibility: not nearer than the least distance.
        let st = shadow_station(DVec3::new(5000.0, 0.0, 0.0), DVec3::ZERO, 0.0, 1000.0);
        assert!((horizontal(st) - SHADOW_MIN).abs() < 1e-6);
    }
}
