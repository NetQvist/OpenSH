//! The escort AI: patrol (the helmsman's route), investigate a datum, attack runs with
//! depth-charge patterns, search after losing contact (owner: asw).

use glam::DVec3;

use super::{Launcher, LauncherKind, launch, roll};
use crate::command::{Command, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::sensors::acoustic::{Fix, hostile};
use crate::state::{SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// Course changes below this are not re-ordered (radians, 0.5°).
const COURSE_EPSILON: f64 = 0.5 * std::f64::consts::PI / 180.0;
/// A fix counts as current for this long after the last detection (s).
const FRESH: f64 = 5.0;
/// An escort rams a surfaced boat it holds a fresh fix on within this range (m). *Guess*
/// (`notes/manual/enemy-threats.md`: surfaced boats face ramming; about the range at which
/// a boat sighted at night or in poor visibility could no longer dive away).
const RAM_RANGE: f64 = 4000.0;
/// A sonar contact lost closer than this during an attack run is taken as lost under the
/// beam: the escort estimates the depth from that range (m). *Guess.*
const LOST_UNDER_BEAM: f64 = 800.0;
/// Hydrophone range estimate: the true range × (0.6 .. 1.4), redrawn every 30 s. *Guess.*
const HYDRO_RANGE_SPREAD: (f64, f64) = (0.6, 0.8);
/// Hydrophone range estimates are redrawn this often (ticks).
const HYDRO_ESTIMATE_TICKS: u64 = 600;
/// Shortest release distance (m).
const MIN_RELEASE: f64 = 20.0;

/// What an escort is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EscortMode {
    /// Following its route (the helmsman steers); sonar silent.
    Patrol,
    /// Running to a datum (a hydrophone bearing, a torpedoed ship); sonar pinging.
    Investigate,
    /// Attack runs on a contact; sonar pinging.
    Attack,
    /// Searching around the last datum after losing the contact; sonar pinging.
    Search,
}

/// An escort's state for tests and the HUD.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EscortView {
    /// Mode.
    pub mode: EscortMode,
    /// The contact hunted.
    pub target: Option<UnitId>,
    /// Estimated contact position (or the datum searched).
    pub datum: DVec3,
    /// Estimated contact depth, if any.
    pub depth: Option<f64>,
    /// Patterns started.
    pub attacks: u32,
    /// A pattern is being laid.
    pub laying: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Approach,
    /// Running out past the aim point before the next run.
    Opening(DVec3),
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    racks_left: u32,
    rack_total: u32,
    dropped: u32,
    thrown: bool,
    next_drop: Tick,
    setting: f64,
}

/// One row of the ASW table.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Escort {
    pub(crate) launchers: Vec<Launcher>,
    pub(crate) mode: EscortMode,
    target: Option<UnitId>,
    datum: DVec3,
    velocity: DVec3,
    depth: Option<f64>,
    fix_at: Option<Tick>,
    since: Tick,
    alarm: Option<DVec3>,
    phase: Phase,
    run: Option<Run>,
    attacks: u32,
    sonar_range: Option<f64>,
    leg: u32,
    last_course: Option<f64>,
    last_speed: Option<f64>,
}

impl Escort {
    pub(crate) fn new(launchers: Vec<Launcher>) -> Self {
        Self {
            launchers,
            mode: EscortMode::Patrol,
            target: None,
            datum: DVec3::ZERO,
            velocity: DVec3::ZERO,
            depth: None,
            fix_at: None,
            since: Tick(0),
            alarm: None,
            phase: Phase::Approach,
            run: None,
            attacks: 0,
            sonar_range: None,
            leg: 0,
            last_course: None,
            last_speed: None,
        }
    }

    pub(crate) fn view(&self) -> EscortView {
        EscortView {
            mode: self.mode,
            target: self.target,
            datum: self.datum,
            depth: self.depth,
            attacks: self.attacks,
            laying: self.run.is_some(),
        }
    }

    fn ammo(&self) -> u32 {
        self.launchers.iter().map(|l| l.ammo).sum()
    }

    fn set_mode(&mut self, mode: EscortMode, tick: Tick) {
        if self.mode != mode {
            self.mode = mode;
            self.since = tick;
            self.phase = Phase::Approach;
        }
    }
}

fn horizontal(d: DVec3) -> f64 {
    d.x.hypot(d.z)
}

fn flat(p: DVec3) -> DVec3 {
    DVec3::new(p.x, 0.0, p.z)
}

fn bearing_of(d: DVec3) -> f64 {
    d.x.atan2(-d.z).rem_euclid(std::f64::consts::TAU)
}

fn angle_diff(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(std::f64::consts::TAU);
    if d > std::f64::consts::PI {
        d - std::f64::consts::TAU
    } else {
        d
    }
}

fn age(tick: Tick, at: Tick) -> f64 {
    tick.0.saturating_sub(at.0) as f64 * DT
}

/// True for units the escort AI runs: live AI ships with launchers or a sonar.
fn is_escort(state: &SimState, i: usize) -> bool {
    let info = &state.units[i];
    info.alive
        && !info.player
        && info.kind == UnitKind::Ship
        && (!state.asw.rows[i].launchers.is_empty()
            || state.sensors.acoustic.sonar_set(UnitId(i as u32)).is_some())
}

/// The best current knowledge of a hostile submarine: (target, fix, quality 2 sonar,
/// 1 visual, 0 hydrophone with an estimated range).
fn best_fix(state: &SimState, id: UnitId) -> Option<(UnitId, Fix, u8)> {
    let me = &state.units[id.index()];
    let from = state.bodies[id.index()].position;
    let mut best: Option<(UnitId, Fix, u8)> = None;
    for t in state.ids() {
        let info = &state.units[t.index()];
        if t == id
            || !info.alive
            || info.kind != UnitKind::Submarine
            || !hostile(me.side, info.side)
        {
            continue;
        }
        let a = &state.sensors.acoustic;
        let candidates = [
            a.sonar_fix(id, t).map(|f| (f, 2u8)),
            state.sensors.visual_fix(id, t).map(|f| (f, 1u8)),
            a.hydrophone_fix(id, t).map(|f| {
                let d = f.position - from;
                let r = roll(
                    state,
                    Tick(f.at.0 / HYDRO_ESTIMATE_TICKS),
                    id,
                    u64::from(t.0),
                );
                let k = HYDRO_RANGE_SPREAD.0 + HYDRO_RANGE_SPREAD.1 * r;
                let est = from + DVec3::new(d.x, 0.0, d.z) * k;
                (
                    Fix {
                        position: est,
                        velocity: DVec3::ZERO,
                        at: f.at,
                    },
                    0u8,
                )
            }),
        ];
        for (f, q) in candidates.into_iter().flatten() {
            let better = best.is_none_or(|(_, bf, bq)| q > bq || (q == bq && f.at > bf.at));
            if better {
                best = Some((t, f, q));
            }
        }
    }
    best
}

/// Escorts decide and steer.
pub(crate) fn think(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let cfg = state.asw.config;
    for i in 0..state.units.len() {
        if !is_escort(state, i) {
            continue;
        }
        let id = UnitId(i as u32);
        let body = state.bodies[i];
        let keel = body.depth() + state.damage.hull(id).map_or(0.0, |h| h.draft);
        let max_speed = match &state.class_of(id).params {
            crate::state::ClassParams::Ship(p) => p.max_speed(),
            _ => 0.0,
        };
        let best = best_fix(state, id);
        let sonar = state.sensors.acoustic.sonar_set(id).cloned();
        let row = &mut state.asw.rows[i];

        // Depth from the range at which the sonar lost the contact under its beam.
        let held = row
            .target
            .and_then(|t| state.sensors.acoustic.sonar_fix(id, t));
        let echo = held.filter(|f| age(tick, f.at) <= 2.0 * DT);
        match (echo, row.sonar_range) {
            (Some(f), _) => row.sonar_range = Some(horizontal(f.position - body.position)),
            (None, Some(r)) if held.is_none_or(|f| age(tick, f.at) > FRESH) => {
                if row.mode == EscortMode::Attack
                    && r < LOST_UNDER_BEAM
                    && let Some(set) = &sonar
                {
                    let down = (set.elevations.1 - std::f64::consts::FRAC_PI_2).max(0.01);
                    row.depth = Some(r * down.tan() + keel);
                }
                row.sonar_range = None;
            }
            _ => {}
        }

        // New knowledge.
        let mut fresh_quality = None;
        if let Some((t, f, q)) = best {
            if row.fix_at.is_none_or(|at| f.at >= at) {
                if row.target != Some(t) {
                    row.depth = None;
                }
                row.target = Some(t);
                row.datum = flat(f.position);
                row.velocity = if q > 0 { f.velocity } else { DVec3::ZERO };
                row.fix_at = Some(f.at);
            }
            if age(tick, f.at) <= FRESH {
                fresh_quality = Some(q);
            }
        }
        let fix_age = row.fix_at.map_or(f64::INFINITY, |at| age(tick, at));
        let armed = row.ammo() > 0;

        // Mode changes.
        let was = row.mode;
        match row.mode {
            EscortMode::Patrol => {
                if let Some(q) = fresh_quality {
                    let mode = if q >= 1 && armed {
                        EscortMode::Attack
                    } else {
                        EscortMode::Investigate
                    };
                    row.set_mode(mode, tick);
                } else if let Some(a) = row.alarm.take() {
                    row.datum = flat(a);
                    row.fix_at = Some(tick);
                    row.set_mode(EscortMode::Investigate, tick);
                }
            }
            EscortMode::Investigate | EscortMode::Search => {
                if fresh_quality.is_some_and(|q| q >= 1) && armed {
                    row.set_mode(EscortMode::Attack, tick);
                } else if row.mode == EscortMode::Investigate
                    && horizontal(row.datum - body.position) <= cfg.datum_radius
                {
                    row.set_mode(EscortMode::Search, tick);
                } else if row.mode == EscortMode::Search && fresh_quality == Some(0) {
                    row.set_mode(EscortMode::Investigate, tick);
                } else if fix_age > cfg.lost_contact_time
                    && age(tick, row.since) > cfg.lost_contact_time
                {
                    row.set_mode(EscortMode::Patrol, tick);
                }
            }
            EscortMode::Attack => {
                if !armed && row.run.is_none() {
                    row.set_mode(EscortMode::Search, tick);
                }
            }
        }
        row.alarm = None;

        // Steering.
        let (mut course, mut speed) = match row.mode {
            EscortMode::Patrol => {
                row.last_course = None;
                row.last_speed = None;
                if was != EscortMode::Patrol {
                    state.sensors.acoustic.set_sonar_active(id, false);
                }
                state.ai.resume(id);
                continue;
            }
            EscortMode::Investigate => {
                let to = row.datum - body.position;
                let speed = if horizontal(to) > cfg.standoff {
                    cfg.search_speed
                } else {
                    cfg.sweep_speed
                };
                (bearing_of(to), speed.min(max_speed))
            }
            EscortMode::Search => {
                // A star: legs through the datum to points on a growing circle, 135° apart.
                let radius = cfg.search_radius + cfg.search_growth * age(tick, row.since);
                let point = |leg: u32| {
                    let a = (f64::from(leg) * 135.0).to_radians();
                    row.datum + DVec3::new(a.sin(), 0.0, -a.cos()) * radius
                };
                if horizontal(point(row.leg) - body.position) < cfg.datum_radius {
                    row.leg += 1;
                }
                (
                    bearing_of(point(row.leg) - body.position),
                    cfg.sweep_speed.min(max_speed),
                )
            }
            EscortMode::Attack => {
                let speed = cfg.attack_speed.min(0.8 * max_speed).max(1.0);
                match row.phase {
                    Phase::Opening(aim) => {
                        if row.run.is_none() && horizontal(aim - body.position) >= cfg.open_distance
                        {
                            if fix_age <= cfg.attack_fix_age {
                                row.phase = Phase::Approach;
                            } else {
                                row.datum = flat(row.datum + row.velocity * fix_age);
                                row.set_mode(EscortMode::Search, tick);
                            }
                        }
                        (row.last_course.unwrap_or(body.heading), speed)
                    }
                    Phase::Approach => {
                        let charge = row
                            .launchers
                            .iter()
                            .find(|l| l.ammo > 0)
                            .map(|l| l.charge.clone())
                            .unwrap_or_default();
                        let depth = row.depth.unwrap_or(charge.default_depth);
                        let to_datum = horizontal(row.datum - body.position);
                        let lead = fix_age + to_datum / speed + depth / charge.fall_speed.max(0.1);
                        let aim = flat(row.datum + row.velocity * lead);
                        let dist = horizontal(aim - body.position);
                        let (racks, rack_total, throwers) =
                            pattern_counts(&row.launchers, cfg.pattern_size);
                        let release = (f64::from(rack_total.saturating_sub(1)) / 2.0
                            * cfg.drop_interval
                            * speed)
                            .max(MIN_RELEASE);
                        if dist <= release && row.run.is_none() {
                            row.run = Some(Run {
                                racks_left: rack_total,
                                rack_total,
                                dropped: 0,
                                thrown: throwers == 0,
                                next_drop: tick,
                                setting: depth,
                            });
                            row.attacks += 1;
                            row.phase = Phase::Opening(aim);
                            let _ = racks;
                            events.push(SimEvent {
                                tick,
                                kind: SimEventKind::DepthChargesInWater {
                                    escort: id,
                                    count: rack_total + throwers,
                                },
                            });
                            (row.last_course.unwrap_or(body.heading), speed)
                        } else {
                            (bearing_of(aim - body.position), speed)
                        }
                    }
                }
            }
        };
        // A surfaced boat in sight and close: ram it (`notes/manual/enemy-threats.md`).
        if let Some((c, s)) = ram_course(state, id, fix_age, max_speed) {
            (course, speed) = (c, s);
        }
        state.sensors.acoustic.set_sonar_active(id, true);
        let row = &mut state.asw.rows[i];
        let course = course.rem_euclid(std::f64::consts::TAU);
        if row
            .last_course
            .is_none_or(|c| angle_diff(course, c).abs() > COURSE_EPSILON)
        {
            row.last_course = Some(course);
            orders.push(Order {
                unit: id,
                command: Command::Course(course),
            });
        }
        if row.last_speed != Some(speed) {
            row.last_speed = Some(speed);
            orders.push(Order {
                unit: id,
                command: Command::Speed(speed),
            });
        }
    }
}

/// (racks with ammo, charges from the racks, throwers firing) for one pattern.
/// The intercept course and flank speed to ram the escort's target if it is a surfaced
/// submarine with a fresh fix within [`RAM_RANGE`] (aimed at the boat's position one
/// closing time ahead).
fn ram_course(state: &SimState, id: UnitId, fix_age: f64, max_speed: f64) -> Option<(f64, f64)> {
    let target = state.asw.rows[id.index()].target?;
    let info = state.units.get(target.index())?;
    if !info.alive || info.kind != crate::state::UnitKind::Submarine || fix_age > FRESH {
        return None;
    }
    let boat = state.bodies[target.index()];
    if !crate::physics::SubmarineParams::surfaced(&boat) || max_speed <= 0.0 {
        return None;
    }
    let me = state.bodies[id.index()].position;
    let range = horizontal(boat.position - me);
    if range > RAM_RANGE {
        return None;
    }
    let lead = range / max_speed;
    let aim = flat(boat.position + boat.forward() * boat.speed * lead);
    Some((bearing_of(aim - me), max_speed))
}

fn pattern_counts(launchers: &[Launcher], size: u32) -> (u32, u32, u32) {
    let throwers = launchers
        .iter()
        .filter(|l| l.kind == LauncherKind::Thrower && l.ammo > 0)
        .count() as u32;
    let racks = launchers
        .iter()
        .filter(|l| l.kind == LauncherKind::Rack && l.ammo > 0)
        .count() as u32;
    let rack_ammo: u32 = launchers
        .iter()
        .filter(|l| l.kind == LauncherKind::Rack)
        .map(|l| l.ammo)
        .sum();
    let rack_total = size.saturating_sub(throwers).min(rack_ammo);
    (racks, rack_total, throwers)
}

/// Escorts near a torpedoed ship of their side get a datum (this tick's hits).
pub(crate) fn alarms(state: &mut SimState, events: &[SimEvent]) {
    let tick = state.tick;
    let range = state.asw.config.alarm_range;
    for e in events.iter().filter(|e| e.tick == tick) {
        let SimEventKind::TorpedoHit {
            target, position, ..
        } = &e.kind
        else {
            continue;
        };
        let side = state.units[target.index()].side;
        for i in 0..state.units.len() {
            if state.units[i].side == side
                && is_escort(state, i)
                && horizontal(state.bodies[i].position - *position) <= range
            {
                state.asw.rows[i].alarm = Some(*position);
            }
        }
    }
}

/// Lays the patterns under way: rack charges one per drop interval off the stern
/// (alternating racks), the throwers once at the middle of the rack sequence (alternating
/// port and starboard); every second charge set [`super::AswConfig::layer`] deeper.
pub(crate) fn run_patterns(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let cfg = state.asw.config;
    for i in 0..state.units.len() {
        let Some(mut run) = state.asw.rows[i].run else {
            continue;
        };
        let id = UnitId(i as u32);
        if !state.units[i].alive {
            state.asw.rows[i].run = None;
            continue;
        }
        let body = state.bodies[i];
        let length = state.damage.hull(id).map_or(0.0, |h| h.length);
        let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
        let mut launches: Vec<(DVec3, f64, super::DepthChargeParams)> = Vec::new();
        let row = &mut state.asw.rows[i];
        if run.racks_left > 0 && tick >= run.next_drop {
            let racks: Vec<usize> = (0..row.launchers.len())
                .filter(|&k| {
                    row.launchers[k].kind == LauncherKind::Rack && row.launchers[k].ammo > 0
                })
                .collect();
            if let Some(&k) = racks.get(run.dropped as usize % racks.len().max(1)) {
                row.launchers[k].ammo -= 1;
                let setting = run.setting + if run.dropped % 2 == 1 { cfg.layer } else { 0.0 };
                launches.push((
                    body.position - body.forward() * (length / 2.0),
                    setting,
                    row.launchers[k].charge.clone(),
                ));
                run.dropped += 1;
                run.racks_left -= 1;
            } else {
                run.racks_left = 0;
            }
            run.next_drop = Tick(tick.0 + (cfg.drop_interval / DT).round().max(1.0) as u64);
        }
        if !run.thrown && run.dropped * 2 >= run.rack_total {
            let mut side = -1.0;
            for (k, l) in row.launchers.iter_mut().enumerate() {
                if l.kind != LauncherKind::Thrower || l.ammo == 0 {
                    continue;
                }
                l.ammo -= 1;
                let setting = run.setting + if k % 2 == 1 { cfg.layer } else { 0.0 };
                launches.push((
                    body.position + right * side * l.throw_range(),
                    setting,
                    l.charge.clone(),
                ));
                side = -side;
            }
            run.thrown = true;
        }
        row.run = if run.racks_left == 0 && run.thrown {
            None
        } else {
            Some(run)
        };
        let attacks = u64::from(row.attacks);
        for (n, (pos, setting, params)) in launches.into_iter().enumerate() {
            launch(
                state,
                id,
                pos,
                setting,
                &params,
                attacks * 64 + n as u64,
                events,
            );
        }
    }
}
