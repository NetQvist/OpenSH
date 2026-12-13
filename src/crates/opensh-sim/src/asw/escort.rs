//! The escort AI (owner: asw): patrol (the helmsman's route or the convoy's station),
//! investigate a datum, attack runs with depth-charge patterns or hedgehog salvos, a
//! creeping attack guided by a partner, search after losing contact, and give up. Model,
//! numbers and sources: `documentation/simulation/escorts.md`, "Escorts and depth charges".

use glam::DVec3;

use super::doctrine::{Doctrine, Skill};
use super::{Launcher, LauncherKind, launch, launch_contact, roll};
use crate::air::RadarSet;
use crate::command::{Command, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::KNOT;
use crate::sensors::acoustic::{Fix, hostile};
use crate::state::{SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};
mod save;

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
/// An escort calls a partner within this range (m). *Guess* (voice radio between
/// escorts of a group).
const CALL_RANGE: f64 = 12_000.0;
/// A director keeps this far from the contact (m). *Guess* (outside the attacker's
/// pattern, inside its own sonar range).
const DIRECT_RANGE: f64 = 1000.0;
/// Spacing of the charges of a creeping pattern along the track (m). *Guess.*
const CREEP_SPACING: f64 = 25.0;
/// A creeping pattern has this many times the doctrine's charges. *Guess* (a long
/// pattern laid slowly).
const CREEP_FACTOR: u32 = 2;
/// Bombs in a hedgehog salvo. *Historical*: 24 ([HH], `notes/history/asw.md`).
pub const HEDGEHOG_BOMBS: u32 = 24;
/// Speed of a hedgehog attack (m/s). *Guess* (slow enough to keep the sonar).
const HEDGEHOG_SPEED: f64 = 10.0 * KNOT;
/// A hedgehog is only fired on a sonar fix at most this old (s). *Guess.*
const HEDGEHOG_FIX_AGE: f64 = 20.0;
/// An approach that has not released after this long runs out and tries again (s).
/// *Guess* (no escort circles a datum it cannot reach).
const APPROACH_LIMIT: f64 = 600.0;
/// Star shells only below this daylight (0..1). *Guess.*
const NIGHT: f64 = 0.3;
/// One star shell per escort this often while it hunts at night (s). *Guess.*
const STAR_INTERVAL: f64 = 60.0;
/// Star shells are fired at a datum at most this far away (m). *Data*: `Sim.cfg [AI
/// Cannons] Max fire range` (6000 m stock).
const STAR_RANGE: f64 = 6000.0;
/// An escort investigating a datum holds off at [`DIRECT_RANGE`] and sweeps this long
/// before closing it (s). *Guess* (the data's sonar needs minutes on a target:
/// `documentation/simulation/sensors.md`, "Acoustic sensors").
const DWELL: f64 = 300.0;
/// Raspberry star shells burst this far outward of the escort (m). *Guess.*
const RASPBERRY_OUT: f64 = 1500.0;

/// What an escort is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EscortMode {
    /// Following its route or convoy station (the helmsman or the convoy steers).
    Patrol,
    /// Running to a datum (a hydrophone bearing, a torpedoed ship, a partner's call);
    /// sonar pinging.
    Investigate,
    /// Attack runs on a contact; sonar pinging (off while creeping).
    Attack,
    /// Searching around the last datum after losing the contact; sonar pinging.
    Search,
    /// Holding the contact off at [`DIRECT_RANGE`] and guiding a partner's creeping
    /// attack; sonar pinging.
    Direct,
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
    /// Hedgehog salvos fired.
    pub hedgehog_salvos: u32,
    /// A pattern is being laid.
    pub laying: bool,
    /// The escort it hunts with.
    pub partner: Option<UnitId>,
    /// It makes a creeping attack (sonar off, guided by its partner).
    pub creeping: bool,
    /// It has a radar.
    pub radar: bool,
    /// Crew skill (0.2 .. 1).
    pub skill: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Approach,
    /// Running out past the aim point (this far) before the next run.
    Opening(DVec3, f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    racks_left: u32,
    rack_total: u32,
    dropped: u32,
    thrown: bool,
    next_drop: Tick,
    setting: f64,
    interval: f64,
}

/// One row of the ASW table.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Escort {
    pub(crate) launchers: Vec<Launcher>,
    pub(crate) mode: EscortMode,
    pub(crate) skill: Skill,
    pub(crate) radar: Option<RadarSet>,
    pub(crate) radar_tracks: Vec<super::radar::RadarTrack>,
    target: Option<UnitId>,
    datum: DVec3,
    velocity: DVec3,
    depth: Option<f64>,
    fix_at: Option<Tick>,
    since: Tick,
    pub(crate) alarm: Option<DVec3>,
    phase: Phase,
    run: Option<Run>,
    attacks: u32,
    sonar_range: Option<f64>,
    leg: u32,
    last_course: Option<f64>,
    last_speed: Option<f64>,
    partner: Option<UnitId>,
    creeping: bool,
    /// A contact noticed on patrol: when, and the best fix quality since (0 hydrophone,
    /// 1 visual or radar, 2 sonar). Acted on after the crew's reaction delay even if the
    /// contact fades meanwhile.
    noticed: Option<(Tick, u8)>,
    approach_since: Tick,
    hedgehog_ready: Tick,
    hedgehog_salvos: u32,
    stars_fired: u32,
    next_star: Tick,
    pending_salvo: Option<(DVec3, Launcher)>,
    dwell_since: Option<Tick>,
}

impl Escort {
    pub(crate) fn new(launchers: Vec<Launcher>) -> Self {
        Self {
            launchers,
            mode: EscortMode::Patrol,
            skill: Skill::default(),
            radar: None,
            radar_tracks: Vec::new(),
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
            partner: None,
            creeping: false,
            noticed: None,
            approach_since: Tick(0),
            hedgehog_ready: Tick(0),
            hedgehog_salvos: 0,
            stars_fired: 0,
            next_star: Tick(0),
            pending_salvo: None,
            dwell_since: None,
        }
    }

    pub(crate) fn view(&self) -> EscortView {
        EscortView {
            mode: self.mode,
            target: self.target,
            datum: self.datum,
            depth: self.depth,
            attacks: self.attacks,
            hedgehog_salvos: self.hedgehog_salvos,
            laying: self.run.is_some(),
            partner: self.partner,
            creeping: self.creeping,
            radar: self.radar.is_some(),
            skill: self.skill.0,
        }
    }

    fn ammo(&self) -> u32 {
        self.launchers.iter().map(|l| l.ammo).sum()
    }

    /// Depth charges left (racks and throwers).
    fn charges(&self) -> u32 {
        self.launchers
            .iter()
            .filter(|l| l.kind != LauncherKind::Hedgehog)
            .map(|l| l.ammo)
            .sum()
    }

    /// The hedgehog with a salvo left.
    fn hedgehog(&self) -> Option<&Launcher> {
        self.launchers
            .iter()
            .find(|l| l.kind == LauncherKind::Hedgehog && l.ammo > 0)
    }

    fn set_mode(&mut self, mode: EscortMode, tick: Tick) {
        if self.mode != mode {
            self.mode = mode;
            self.since = tick;
            self.phase = Phase::Approach;
            self.approach_since = tick;
            self.dwell_since = None;
            if mode != EscortMode::Attack {
                self.creeping = false;
            }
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

/// True if knowledge `a` is better than `b`: higher quality, or as good and newer.
fn better(a: (UnitId, Fix, u8), b: Option<(UnitId, Fix, u8)>) -> bool {
    b.is_none_or(|(_, bf, bq)| a.2 > bq || (a.2 == bq && a.1.at > bf.at))
}

/// The best current knowledge of a hostile submarine: (target, fix, quality 2 sonar,
/// 1 visual or radar, 0 hydrophone with an estimated range or the boat's radar heard).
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
            super::radar::fix(state, id, t).map(|f| (f, 1u8)),
            // The boat's own radar heard (`sensors::intercept`: bearing, rough range).
            state.sensors.intercept.fix(id, t).map(|f| (f, 0u8)),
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
            if better((t, f, q), best) {
                best = Some((t, f, q));
            }
        }
    }
    best
}

/// Star shells a unit's guns carry (`SS` slots; the escort AI counts what it fires).
fn star_stock(state: &SimState, id: UnitId) -> u32 {
    state
        .guns
        .mounts(id)
        .iter()
        .map(|m| {
            m.gun
                .ammo
                .iter()
                .zip(&m.ammo)
                .filter(|(slot, _)| slot.kind == crate::guns::data::AmmoKind::Star)
                .map(|(_, n)| *n)
                .sum::<u32>()
        })
        .sum()
}

/// Escorts decide and steer.
pub(crate) fn think(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let cfg = state.asw.config;
    let doctrine = Doctrine::for_date(state.asw.date);
    super::radar::sweep(state);
    let n = state.units.len();
    let escorts: Vec<bool> = (0..n).map(|i| is_escort(state, i)).collect();
    let own: Vec<Option<(UnitId, Fix, u8)>> = (0..n)
        .map(|i| {
            if escorts[i] {
                best_fix(state, UnitId(i as u32))
            } else {
                None
            }
        })
        .collect();
    let night = state.sensors.environment.daylight < NIGHT;
    let mut calls: Vec<UnitId> = Vec::new();
    let mut creep: Vec<(UnitId, UnitId)> = Vec::new();
    let mut released: Vec<UnitId> = Vec::new();
    let mut flares: Vec<(UnitId, DVec3)> = Vec::new();
    for i in 0..n {
        if !escorts[i] {
            continue;
        }
        let id = UnitId(i as u32);
        let body = state.bodies[i];
        let keel = body.depth() + state.damage.hull(id).map_or(0.0, |h| h.draft);
        let max_speed = match &state.class_of(id).params {
            crate::state::ClassParams::Ship(p) => p.max_speed(),
            _ => 0.0,
        };
        // The partner's knowledge, when better (voice radio).
        let mut best = own[i];
        let mut relayed = false;
        let mut partner_creeping = false;
        if let Some(p) = state.asw.rows[i].partner {
            if escorts.get(p.index()).copied().unwrap_or(false) {
                if let Some(pb) = own[p.index()]
                    && better(pb, best)
                {
                    best = Some(pb);
                    relayed = true;
                }
                let pr = &state.asw.rows[p.index()];
                partner_creeping = pr.creeping && pr.mode == EscortMode::Attack;
            } else {
                state.asw.rows[i].partner = None;
            }
        }
        let station = state.convoy.station_position(id);
        let sonar = state.sensors.acoustic.sonar_set(id).cloned();
        let attacks = state.asw.rows[i].attacks;
        let aim_roll = (
            roll(state, Tick(u64::from(attacks)), id, 0xA1),
            roll(state, Tick(u64::from(attacks)), id, 0xA2),
            roll(state, Tick(u64::from(attacks)), id, 0xA3),
        );
        let stars = star_stock(state, id).saturating_sub(state.asw.rows[i].stars_fired);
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
        let search_time = cfg.lost_contact_time * doctrine.persistence * row.skill.persistence();

        // Mode changes.
        let was = row.mode;
        let mut give_up = false;
        match row.mode {
            EscortMode::Patrol => {
                // A contact once reported is acted on after the reaction delay, on its
                // last fix: a brief one (a boat heard for a few seconds as she passes)
                // used to be forgotten the moment it faded and was never investigated.
                if let Some(q) = fresh_quality {
                    let n = row.noticed.get_or_insert((tick, q));
                    n.1 = n.1.max(q);
                }
                if row
                    .target
                    .is_none_or(|t| !state.units.get(t.index()).is_some_and(|u| u.alive))
                {
                    row.noticed = None;
                }
                if let Some((since, q)) = row.noticed {
                    if age(tick, since) >= row.skill.reaction() {
                        row.noticed = None;
                        let mode = if q >= 1 && armed && fix_age <= cfg.attack_fix_age {
                            EscortMode::Attack
                        } else {
                            EscortMode::Investigate
                        };
                        row.set_mode(mode, tick);
                        if doctrine.coordinated && row.partner.is_none() {
                            calls.push(id);
                        }
                    }
                } else if let Some(a) = row.alarm.take() {
                    row.noticed = None;
                    row.datum = flat(a);
                    row.velocity = DVec3::ZERO;
                    row.fix_at = Some(tick);
                    row.set_mode(EscortMode::Investigate, tick);
                } else {
                    row.noticed = None;
                }
            }
            EscortMode::Investigate | EscortMode::Search => {
                if fresh_quality.is_some_and(|q| q >= 1) && armed {
                    row.set_mode(EscortMode::Attack, tick);
                    if doctrine.coordinated && row.partner.is_none() {
                        calls.push(id);
                    }
                } else if row.mode == EscortMode::Investigate
                    && horizontal(row.datum - body.position) <= cfg.datum_radius
                {
                    row.set_mode(EscortMode::Search, tick);
                } else if row.mode == EscortMode::Search && fresh_quality == Some(0) {
                    row.set_mode(EscortMode::Investigate, tick);
                } else if fix_age > search_time && age(tick, row.since) > search_time {
                    give_up = true;
                }
            }
            EscortMode::Attack => {
                if !armed && row.run.is_none() {
                    row.set_mode(EscortMode::Search, tick);
                } else if doctrine.creeping
                    && !row.creeping
                    && row.run.is_none()
                    && fresh_quality == Some(2)
                    && !relayed
                    && let Some(p) = row.partner
                {
                    row.set_mode(EscortMode::Direct, tick);
                    creep.push((id, p));
                }
            }
            EscortMode::Direct => {
                if fix_age > cfg.attack_fix_age || row.partner.is_none() {
                    row.set_mode(EscortMode::Search, tick);
                } else if !partner_creeping && age(tick, row.since) > 60.0 {
                    // The partner is done (or never came): attack again ourselves.
                    row.set_mode(EscortMode::Attack, tick);
                }
            }
        }
        // A convoy escort far from its station without a fresh contact goes back.
        if row.mode != EscortMode::Patrol
            && row.run.is_none()
            && fresh_quality.is_none()
            && station.is_some_and(|s| horizontal(s - body.position) > doctrine.leash)
        {
            give_up = true;
        }
        if give_up {
            row.set_mode(EscortMode::Patrol, tick);
            row.creeping = false;
            if let Some(p) = row.partner.take() {
                released.push(p);
            }
            events.push(SimEvent {
                tick,
                kind: SimEventKind::EscortGaveUp { escort: id },
            });
        }
        row.alarm = None;

        // Star shells over the datum at night.
        if night
            && row.mode != EscortMode::Patrol
            && stars > 0
            && tick >= row.next_star
            && horizontal(row.datum - body.position) <= STAR_RANGE
        {
            row.stars_fired += 1;
            row.next_star = Tick(tick.0 + (STAR_INTERVAL / DT) as u64);
            flares.push((id, row.datum));
        }

        // Steering.
        let mut sonar_on = true;
        let (mut course, mut speed) = match row.mode {
            EscortMode::Patrol => {
                row.last_course = None;
                row.last_speed = None;
                if was != EscortMode::Patrol {
                    state.sensors.acoustic.set_sonar_active(id, false);
                }
                state.ai.resume(id);
                if state.ram.target(id).is_some() {
                    state.ram.set(id, None, false);
                }
                continue;
            }
            EscortMode::Investigate => {
                let to = row.datum - body.position;
                if horizontal(to) > cfg.standoff {
                    row.dwell_since = None;
                    (bearing_of(to), cfg.search_speed.min(max_speed))
                } else {
                    // Hold off bow on and sweep before closing (the sonar needs time on
                    // a target outside its blind cone).
                    let since = *row.dwell_since.get_or_insert(tick);
                    if age(tick, since) < DWELL {
                        standoff(row, &body, cfg.sweep_speed.min(max_speed))
                    } else {
                        (bearing_of(to), cfg.sweep_speed.min(max_speed))
                    }
                }
            }
            EscortMode::Search => {
                let radius = cfg.search_radius + cfg.search_growth * age(tick, row.since);
                let point = |leg: u32| {
                    if let Some(p) = row.partner {
                        // A box round the datum, the partner on the opposite corner.
                        let start = if p.0 < id.0 { 2 } else { 0 };
                        let a = (45.0 + 90.0 * f64::from(leg + start)).to_radians();
                        row.datum
                            + DVec3::new(a.sin(), 0.0, -a.cos()) * radius * std::f64::consts::SQRT_2
                    } else {
                        // A star: legs through the datum to a growing circle, 135° apart.
                        let a = (f64::from(leg) * 135.0).to_radians();
                        row.datum + DVec3::new(a.sin(), 0.0, -a.cos()) * radius
                    }
                };
                if horizontal(point(row.leg) - body.position) < cfg.datum_radius {
                    row.leg += 1;
                }
                (
                    bearing_of(point(row.leg) - body.position),
                    cfg.sweep_speed.min(max_speed),
                )
            }
            EscortMode::Direct => standoff(row, &body, cfg.sweep_speed.min(max_speed)),
            EscortMode::Attack => {
                let speed = if row.creeping {
                    sonar_on = false;
                    cfg.sweep_speed.min(max_speed)
                } else {
                    cfg.attack_speed.min(0.8 * max_speed).max(1.0)
                };
                match row.phase {
                    Phase::Opening(aim, distance) => {
                        if row.run.is_none() && horizontal(aim - body.position) >= distance {
                            if fix_age <= cfg.attack_fix_age {
                                row.phase = Phase::Approach;
                                row.approach_since = tick;
                            } else {
                                row.datum = flat(row.datum + row.velocity * fix_age);
                                row.set_mode(EscortMode::Search, tick);
                            }
                        }
                        (row.last_course.unwrap_or(body.heading), speed)
                    }
                    Phase::Approach => {
                        let hedgehog = row
                            .hedgehog()
                            .filter(|_| {
                                !row.creeping
                                    && tick >= row.hedgehog_ready
                                    && fix_age <= HEDGEHOG_FIX_AGE
                                    && (row.sonar_range.is_some() || age(tick, row.since) < 1.0)
                            })
                            .cloned();
                        if let Some(h) = hedgehog {
                            hedgehog_approach(row, &body, &h, fix_age, aim_roll, speed, tick)
                        } else if row.charges() == 0 {
                            // Only the hedgehog left and reloading: stand off.
                            standoff(row, &body, cfg.sweep_speed.min(max_speed))
                        } else {
                            charge_approach(
                                row, &body, &cfg, &doctrine, fix_age, aim_roll, speed, tick, id,
                                events,
                            )
                        }
                    }
                }
            }
        };
        // A surfaced boat in sight and close: ram it (`notes/manual/enemy-threats.md`).
        match ram_course(state, id, fix_age, max_speed) {
            Some((c, s, target, opening)) => {
                (course, speed) = (c, s);
                state.ram.set(id, Some(target), opening);
            }
            None => state.ram.set(id, None, false),
        }
        state.sensors.acoustic.set_sonar_active(id, sonar_on);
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
    for p in released {
        if let Some(r) = state.asw.rows.get_mut(p.index()) {
            r.partner = None;
            r.creeping = false;
        }
    }
    for caller in calls {
        call_help(state, caller, &doctrine, events);
    }
    for (director, p) in creep {
        if let Some(r) = state.asw.rows.get_mut(p.index())
            && r.ammo() > 0
        {
            r.partner = Some(director);
            r.creeping = true;
            if r.mode != EscortMode::Attack {
                r.set_mode(EscortMode::Attack, tick);
                r.creeping = true;
            }
        }
    }
    for (escort, position) in flares {
        super::fire_star_shell(state, escort, position, events);
    }
}

/// Keeps [`DIRECT_RANGE`] from the datum, bow on, slowly.
fn standoff(row: &mut Escort, body: &crate::state::Body, speed: f64) -> (f64, f64) {
    let to = row.datum - body.position;
    let d = horizontal(to);
    if d > DIRECT_RANGE + 300.0 {
        (bearing_of(to), speed)
    } else if d < DIRECT_RANGE - 300.0 {
        (bearing_of(to) + std::f64::consts::PI, speed)
    } else {
        (bearing_of(to), 0.6 * speed)
    }
}

/// The approach of a depth-charge attack: aim at the boat's position one run ahead (plus
/// the crew's aim error), release when the aim point is half a pattern astern.
#[allow(clippy::too_many_arguments)]
fn charge_approach(
    row: &mut Escort,
    body: &crate::state::Body,
    cfg: &super::AswConfig,
    doctrine: &Doctrine,
    fix_age: f64,
    aim_roll: (f64, f64, f64),
    speed: f64,
    tick: Tick,
    id: UnitId,
    events: &mut Vec<SimEvent>,
) -> (f64, f64) {
    let charge = row
        .launchers
        .iter()
        .find(|l| l.ammo > 0 && l.kind != LauncherKind::Hedgehog)
        .map(|l| l.charge.clone())
        .unwrap_or_default();
    let err = row.skill.depth_error() * (2.0 * aim_roll.2 - 1.0);
    let depth =
        (row.depth.unwrap_or(charge.default_depth) + err).max(charge.default_depth.min(10.0));
    let to_datum = horizontal(row.datum - body.position);
    let lead = fix_age + to_datum / speed + depth / charge.fall_speed.max(0.1);
    let miss = {
        let a = aim_roll.0 * std::f64::consts::TAU;
        DVec3::new(a.sin(), 0.0, -a.cos()) * row.skill.aim_error() * aim_roll.1
    };
    let aim = flat(row.datum + row.velocity * lead + miss);
    let dist = horizontal(aim - body.position);
    let size = if row.creeping {
        doctrine.pattern_size * CREEP_FACTOR
    } else {
        doctrine.pattern_size
    };
    let interval = if row.creeping {
        CREEP_SPACING / speed.max(0.5)
    } else {
        cfg.drop_interval
    };
    let (rack_total, throwers) = pattern_counts(&row.launchers, size);
    let release =
        (f64::from(rack_total.saturating_sub(1)) / 2.0 * interval * speed).max(MIN_RELEASE);
    if dist <= release && row.run.is_none() {
        row.run = Some(Run {
            racks_left: rack_total,
            rack_total,
            dropped: 0,
            thrown: throwers == 0,
            next_drop: tick,
            setting: depth,
            interval,
        });
        row.attacks += 1;
        row.phase = Phase::Opening(aim, cfg.open_distance);
        events.push(SimEvent {
            tick,
            kind: SimEventKind::DepthChargesInWater {
                escort: id,
                count: rack_total + throwers,
            },
        });
        (row.last_course.unwrap_or(body.heading), speed)
    } else {
        if age(tick, row.approach_since) > APPROACH_LIMIT && row.run.is_none() {
            // Could not get there: run out and come in again.
            row.phase = Phase::Opening(flat(body.position), cfg.open_distance);
        }
        (bearing_of(aim - body.position), speed)
    }
}

/// The approach of a hedgehog attack: aim at the boat's position when the bombs reach
/// it; fire when the aim point is at the throw range ahead (the salvo leaves in
/// [`run_patterns`]).
fn hedgehog_approach(
    row: &mut Escort,
    body: &crate::state::Body,
    h: &Launcher,
    fix_age: f64,
    aim_roll: (f64, f64, f64),
    speed: f64,
    tick: Tick,
) -> (f64, f64) {
    let speed = speed.min(HEDGEHOG_SPEED);
    let range = h.throw_range().max(50.0);
    let depth = row.depth.unwrap_or(50.0);
    let to_datum = horizontal(row.datum - body.position);
    let run = (to_datum - range).max(0.0) / speed.max(0.5);
    let lead = fix_age + run + depth / h.charge.fall_speed.max(0.1);
    let miss = {
        let a = aim_roll.0 * std::f64::consts::TAU;
        DVec3::new(a.sin(), 0.0, -a.cos()) * 0.5 * row.skill.aim_error() * aim_roll.1
    };
    let aim = flat(row.datum + row.velocity * lead + miss);
    let to = aim - body.position;
    let dist = horizontal(to);
    let off = angle_diff(bearing_of(to), body.heading).abs();
    if dist <= range + 15.0 && dist >= range - 60.0 && off < 20f64.to_radians() {
        if let Some(l) = row
            .launchers
            .iter_mut()
            .find(|l| l.kind == LauncherKind::Hedgehog && l.ammo > 0)
        {
            l.ammo -= 1;
        }
        row.hedgehog_ready = Tick(tick.0 + (h.reload / DT) as u64);
        row.hedgehog_salvos += 1;
        row.pending_salvo = Some((aim, h.clone()));
        row.phase = Phase::Opening(aim, 400.0);
        (row.last_course.unwrap_or(body.heading), speed)
    } else if dist < range - 60.0 {
        row.phase = Phase::Opening(aim, 600.0);
        (row.last_course.unwrap_or(body.heading), speed)
    } else {
        if age(tick, row.approach_since) > APPROACH_LIMIT {
            row.phase = Phase::Opening(flat(body.position), 600.0);
        }
        (bearing_of(to), speed)
    }
}

/// The course and flank speed to ram the escort's target if it is a surfaced submarine
/// with a fresh fix within [`RAM_RANGE`], with the target and whether the escort opens out
/// from it: the turning-circle tangent onto the intercept point (`ram::steer`; a pure
/// pursuit of a hull with the yaw lag overshoots, and circles a boat inside the circle).
fn ram_course(
    state: &SimState,
    id: UnitId,
    fix_age: f64,
    max_speed: f64,
) -> Option<(f64, f64, UnitId, bool)> {
    let target = state.asw.rows[id.index()].target?;
    let info = state.units.get(target.index())?;
    if !info.alive || info.kind != crate::state::UnitKind::Submarine || fix_age > FRESH {
        return None;
    }
    let boat = state.bodies[target.index()];
    if !crate::physics::SubmarineParams::surfaced(&boat) || max_speed <= 0.0 {
        return None;
    }
    let me = state.bodies[id.index()];
    if horizontal(boat.position - me.position) > RAM_RANGE {
        return None;
    }
    let crate::state::ClassParams::Ship(p) = &state.class_of(id).params else {
        return None;
    };
    let rammer = crate::ram::Rammer {
        max_speed,
        ..crate::ram::Rammer::of(p, me.speed, true)
    };
    let (course, opening) = crate::ram::steer(state, id, target, &rammer, state.ram.opening(id));
    Some((course, max_speed, target, opening))
}

/// (charges from the racks, throwers firing) for a pattern of `size`.
fn pattern_counts(launchers: &[Launcher], size: u32) -> (u32, u32) {
    let throwers = launchers
        .iter()
        .filter(|l| l.kind == LauncherKind::Thrower && l.ammo > 0)
        .count() as u32;
    let rack_ammo: u32 = launchers
        .iter()
        .filter(|l| l.kind == LauncherKind::Rack)
        .map(|l| l.ammo)
        .sum();
    let rack_total = size.saturating_sub(throwers).min(rack_ammo);
    (rack_total, throwers)
}

/// Asks the nearest free escort of the caller's side to join its hunt, within
/// [`CALL_RANGE`] and, for a convoy escort, while no more than the doctrine's share of the
/// convoy's escorts hunt.
fn call_help(
    state: &mut SimState,
    caller: UnitId,
    doctrine: &Doctrine,
    events: &mut Vec<SimEvent>,
) {
    let side = state.units[caller.index()].side;
    let from = state.bodies[caller.index()].position;
    let datum = state.asw.rows[caller.index()].datum;
    if let Some(convoy) = state.convoy.convoy_of(caller) {
        let members: Vec<UnitId> = state
            .ids()
            .filter(|&u| state.convoy.convoy_of(u) == Some(convoy) && is_escort(state, u.index()))
            .collect();
        let hunting = members
            .iter()
            .filter(|u| state.asw.rows[u.index()].mode != EscortMode::Patrol)
            .count();
        let allowed = (doctrine.hunters_share * members.len() as f64)
            .floor()
            .max(1.0) as usize;
        if hunting + 1 > allowed {
            return;
        }
    }
    let helper = state
        .ids()
        .filter(|&u| u != caller && is_escort(state, u.index()))
        .filter(|&u| state.units[u.index()].side == side)
        .filter(|&u| {
            let r = &state.asw.rows[u.index()];
            r.mode == EscortMode::Patrol && r.partner.is_none() && r.ammo() > 0
        })
        .map(|u| (u, horizontal(state.bodies[u.index()].position - from)))
        .filter(|(_, d)| *d <= CALL_RANGE)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(u, _)| u);
    let Some(helper) = helper else {
        return;
    };
    let r = &mut state.asw.rows[helper.index()];
    r.partner = Some(caller);
    r.alarm = Some(datum);
    state.asw.rows[caller.index()].partner = Some(helper);
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::EscortCalled {
            escort: helper,
            by: caller,
        },
    });
}

/// Escorts near a torpedoed ship of their side get a datum (this tick's hits); at night
/// under the Raspberry doctrine the torpedoed ship's convoy escorts fire star shells
/// outward.
pub(crate) fn alarms(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let range = state.asw.config.alarm_range;
    let doctrine = Doctrine::for_date(state.asw.date);
    let night = state.sensors.environment.daylight < NIGHT;
    let hits: Vec<(UnitId, DVec3)> = events
        .iter()
        .filter(|e| e.tick == tick)
        .filter_map(|e| match &e.kind {
            SimEventKind::TorpedoHit {
                target, position, ..
            } => Some((*target, *position)),
            _ => None,
        })
        .collect();
    let mut flares = Vec::new();
    for (target, position) in hits {
        let side = state.units[target.index()].side;
        let convoy = state.convoy.convoy_of(target);
        for i in 0..state.units.len() {
            if state.units[i].side != side || !is_escort(state, i) {
                continue;
            }
            let p = state.bodies[i].position;
            if horizontal(p - position) <= range {
                state.asw.rows[i].alarm = Some(position);
            }
            let id = UnitId(i as u32);
            if doctrine.raspberry
                && night
                && convoy.is_some()
                && state.convoy.convoy_of(id) == convoy
                && state.asw.rows[i].mode == EscortMode::Patrol
                && star_stock(state, id) > state.asw.rows[i].stars_fired
            {
                let out = flat(p - position);
                let dir = if out.length() > 1.0 {
                    out.normalize()
                } else {
                    state.bodies[i].forward()
                };
                let r = &mut state.asw.rows[i];
                r.stars_fired += 1;
                r.next_star = Tick(tick.0 + (STAR_INTERVAL / DT) as u64);
                flares.push((id, flat(p + dir * RASPBERRY_OUT)));
            }
        }
    }
    for (escort, position) in flares {
        super::fire_star_shell(state, escort, position, events);
    }
}

/// Lays the patterns under way: rack charges one per drop interval off the stern
/// (alternating racks), the throwers once at the middle of the rack sequence (alternating
/// port and starboard); every second charge set [`super::AswConfig::layer`] deeper. Fires
/// the hedgehog salvos decided this tick.
pub(crate) fn run_patterns(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let cfg = state.asw.config;
    for i in 0..state.units.len() {
        if let Some((aim, h)) = state.asw.rows[i].pending_salvo.take() {
            fire_hedgehog(state, UnitId(i as u32), aim, &h, events);
        }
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
            run.next_drop = Tick(tick.0 + (run.interval / DT).round().max(1.0) as u64);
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

/// A hedgehog salvo: [`HEDGEHOG_BOMBS`] bombs on a ring of the launcher's diameter round
/// `aim` (an ellipse in the original's pattern; a circle here).
fn fire_hedgehog(
    state: &mut SimState,
    escort: UnitId,
    aim: DVec3,
    h: &Launcher,
    events: &mut Vec<SimEvent>,
) {
    let r = 0.5 * h.spread.max(1.0);
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::HedgehogFired {
            escort,
            position: aim,
            count: HEDGEHOG_BOMBS,
        },
    });
    for k in 0..HEDGEHOG_BOMBS {
        let a = std::f64::consts::TAU * f64::from(k) / f64::from(HEDGEHOG_BOMBS);
        let p = aim + DVec3::new(a.sin(), 0.0, -a.cos()) * r;
        launch_contact(state, escort, p, &h.charge);
    }
}
