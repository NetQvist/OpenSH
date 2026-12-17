//! The escort AI (owner: asw): patrol (the helmsman's route or the convoy's station),
//! investigate a datum (after a torpedo attack the commander's rough fix, passed on one
//! escort at a time), attack runs rolling depth charges over the expected position or
//! hedgehog salvos, a creeping attack guided by a partner, search after losing contact,
//! and give up. Model,
//! numbers and sources: `documentation/simulation/escorts.md`, "Escorts and depth charges".

use glam::DVec3;
use opensh_core::angle::{angle_diff, bearing_of, heading_vector, horizontal_hypot};

use crate::tdc::solve::{direction, plane};

use super::doctrine::{Doctrine, Skill};
use super::{Launcher, LauncherKind, launch, launch_contact, roll};
use crate::air::RadarSet;
use crate::command::{Command, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::KNOT;
use crate::sensors::acoustic::{Fix, hostile};
use crate::state::{SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};
use approach::*;
pub(crate) use think::*;
mod approach;
mod save;
mod think;

/// Course changes below this are not re-ordered (radians, 0.5°).
const COURSE_EPSILON: f64 = 0.5 * std::f64::consts::PI / 180.0;
/// A fix counts as current for this long after the last detection (s).
const FRESH: f64 = 5.0;
/// An escort rams a surfaced boat it holds a fresh fix on within this range (m). *Guess*
/// (`notes/manual/enemy-threats.md`: surfaced boats face ramming; about the range at which
/// a boat sighted at night or in poor visibility could no longer dive away).
const RAM_RANGE: f64 = 4000.0;
/// Hydrophone range estimate: the true range × (0.6 .. 1.4), redrawn every 30 s. *Guess.*
const HYDRO_RANGE_SPREAD: (f64, f64) = (0.6, 0.8);
/// Hydrophone range estimates are redrawn this often (ticks).
const HYDRO_ESTIMATE_TICKS: u64 = 600;
/// Depth charges roll while the escort is within this of the expected position (m).
/// *Guess* (twoteam/behaviour_spec_two_team.md 2.4 (A): "while its run carries it over the
/// expected position"; no figure): at 15 kt and one charge every 3 s about nine charges
/// from the racks on a run straight across.
const OVER_RADIUS: f64 = 100.0;
/// A contact held within this long counts as fresh for the rate of the charges (s); an
/// older one gets them [`OLD_CONTACT_SLOWER`] times less often. *Guess* (2.4 (A): "a fresh
/// contact", "an old one").
const FRESH_CONTACT: f64 = 30.0;
/// Against an old contact the charges roll this many times less often (2.4 (A): "about
/// half as often").
const OLD_CONTACT_SLOWER: f64 = 2.0;
/// Each charge is set to the target's real depth plus or minus up to this (m;
/// twoteam/behaviour_spec_two_team.md 2.4 (A)); its own `depth_precision` comes on top
/// ([`super::launch`]).
pub const DEPTH_SPREAD: f64 = 25.0;
/// No charges are dropped in water shallower than this (m; 2.4 (A): "about 15 m").
pub const SHALLOW_WATER: f64 = 15.0;
/// The escort commander's rough fix on the attacker lies this far from the victim (m;
/// twoteam/behaviour_spec_two_team.md 2.3 (A): 1.5–2.5 km, after a hit and after a miss).
pub const FIX_DISTANCE: (f64, f64) = (1500.0, 2500.0);
/// The alarm reaches the escorts one at a time, nearest first, this far apart (s). *Guess*
/// (2.3 (A) gives the order, not the step).
pub const ALARM_STEP: f64 = 20.0;
/// A torpedo passing a ship of the other side this close is a miss she notices (m).
/// *Guess* (2.3 (A) gives no distance).
pub const MISS_NOTICE: f64 = 300.0;
/// An escort calls a partner within this range (m). *Guess* (voice radio between
/// escorts of a group).
const CALL_RANGE: f64 = 12_000.0;
/// A director keeps this far from the contact (m). *Guess* (outside the attacker's
/// pattern, inside its own sonar range).
const DIRECT_RANGE: f64 = 1000.0;
/// Spacing of the charges of a creeping attack along the track (m). *Guess.*
const CREEP_SPACING: f64 = 25.0;
/// Bombs in a hedgehog salvo. *Historical*: 24 (\[HH\], `notes/history/asw.md`).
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
/// An escort investigating a datum holds off at [`DIRECT_RANGE`] and sweeps this long
/// before closing it (s). *Guess* (the data's sonar needs minutes on a target:
/// `documentation/simulation/sensors-periscopes-acoustic.md`, "Acoustic sensors").
const DWELL: f64 = 300.0;
/// An escort investigating a datum it has not reached for this long (plus its search
/// time) gives up (s). *Guess*: a datum it cannot reach (beyond land, or moving away as
/// fast as it runs).
const INVESTIGATE_LIMIT: f64 = 3600.0;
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
    /// Holding the contact off at `DIRECT_RANGE` and guiding a partner's creeping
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

/// A run over the expected position: charges roll from the racks every `interval` while
/// the escort is within [`OVER_RADIUS`] of `aim`; the throwers fire once when it comes
/// abeam.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    aim: DVec3,
    dropped: u32,
    thrown: bool,
    next_drop: Tick,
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
    /// An alarm on its way to this escort: when it arrives, and the datum.
    queued_alarm: Option<(Tick, DVec3)>,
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
            queued_alarm: None,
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

    /// Drops the salvo held back for a unit released for good ([`super::AswState::release`]).
    pub(crate) fn release(&mut self) {
        self.pending_salvo = None;
        self.queued_alarm = None;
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

fn flat(p: DVec3) -> DVec3 {
    DVec3::new(p.x, 0.0, p.z)
}

fn age(tick: Tick, at: Tick) -> f64 {
    tick.0.saturating_sub(at.0) as f64 * DT
}

/// True for units the escort AI runs: live AI ships with launchers or a sonar.
fn is_escort(state: &SimState, i: usize) -> bool {
    let info = &state.units[i];
    info.alive
        && !info.player
        && !info.docked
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
    for t in state.live_ids() {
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
        let view: &SimState = state;
        let members = || {
            view.ids().filter(move |&u| {
                view.convoy.convoy_of(u) == Some(convoy) && is_escort(view, u.index())
            })
        };
        let hunting = members()
            .filter(|u| view.asw.rows[u.index()].mode != EscortMode::Patrol)
            .count();
        let allowed = (doctrine.hunters_share * members().count() as f64)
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
        .map(|u| (u, horizontal_hypot(state.bodies[u.index()].position - from)))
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

/// A sighting of a hostile submarine at `position` by another unit of side `side` (an
/// aircraft, `air`): the side's escorts on patrol within `range` of it, with no alarm
/// waiting, get it as a datum and investigate it as they do a torpedoed ship's
/// (`Investigate`). Returns how many were told.
pub(crate) fn report_sighting(
    state: &mut SimState,
    side: crate::state::Side,
    position: DVec3,
    range: f64,
) -> usize {
    let mut told = 0;
    for i in state.live_ids().map(|id| id.index()) {
        if state.units[i].side != side || !is_escort(state, i) {
            continue;
        }
        let r = &state.asw.rows[i];
        if r.mode != EscortMode::Patrol || r.alarm.is_some() {
            continue;
        }
        if horizontal_hypot(state.bodies[i].position - position) <= range {
            state.asw.rows[i].alarm = Some(flat(position));
            told += 1;
        }
    }
    told
}

/// A torpedo attack as the attacked ship's side learns of it: the ship, where the torpedo
/// struck or passed her, the escort commander's rough fix on the attacker, and whether it
/// exploded (only a hit brings the Raspberry star shells).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Attacked {
    victim: UnitId,
    position: DVec3,
    fix: DVec3,
    hit: bool,
}

/// The escort commander's rough fix after `torpedo` struck `victim`
/// (twoteam/behaviour_spec_two_team.md 2.3 (A)): [`FIX_DISTANCE`] from the victim, on a
/// bearing between "towards the shooter" and "away from the convoy" (from the middle of
/// her convoy's other ships; without a convoy, towards the shooter; without a shooter,
/// back along the torpedo's track).
fn hit_fix(state: &SimState, torpedo: UnitId, victim: UnitId) -> DVec3 {
    let tick = state.tick;
    let at = flat(state.bodies[victim.index()].position);
    let back = state.bodies[torpedo.index()].heading + std::f64::consts::PI;
    let toward = state
        .weapons
        .run(torpedo)
        .and_then(|r| state.bodies.get(r.shooter.index()))
        .map(|b| flat(b.position) - at)
        .filter(|d| d.length() > 1.0)
        .map_or(back, bearing_of);
    let away = state.convoy.convoy_of(victim).and_then(|c| {
        let (sum, n) = state
            .live_ids()
            .filter(|&u| u != victim && state.units[u.index()].alive)
            .filter(|&u| state.convoy.convoy_of(u) == Some(c))
            .fold((DVec3::ZERO, 0usize), |(sum, n), u| {
                (sum + flat(state.bodies[u.index()].position), n + 1)
            });
        let out = at - sum / n.max(1) as f64;
        (n > 0 && out.length() > 1.0).then(|| bearing_of(out))
    });
    let away = away.unwrap_or(toward);
    let salt = 0x7F_0000 + 4 * u64::from(torpedo.0);
    let share = roll(state, tick, victim, salt);
    let bearing = toward + share * angle_diff(away, toward);
    at + heading_vector(bearing) * fix_distance(roll(state, tick, victim, salt + 1))
}

/// [`FIX_DISTANCE`] for a draw in `[0, 1)`.
fn fix_distance(r: f64) -> f64 {
    FIX_DISTANCE.0 + (FIX_DISTANCE.1 - FIX_DISTANCE.0) * r
}

/// The running torpedoes that passed a ship of the shooter's enemy within [`MISS_NOTICE`]
/// this tick (their closest approach fell in it), each with the commander's rough fix:
/// back along the torpedo's track [`FIX_DISTANCE`] from where it passed
/// (twoteam/behaviour_spec_two_team.md 2.3 (A)).
fn misses(state: &SimState, out: &mut Vec<Attacked>) {
    let tick = state.tick;
    for t in state.live_ids() {
        let info = &state.units[t.index()];
        if !info.alive || info.kind != UnitKind::Torpedo {
            continue;
        }
        let Some(run) = state.weapons.run(t) else {
            continue;
        };
        let Some(side) = state.units.get(run.shooter.index()).map(|u| u.side) else {
            continue;
        };
        let tb = state.bodies[t.index()];
        for s in state.live_ids() {
            let u = &state.units[s.index()];
            if !u.alive || u.kind != UnitKind::Ship || !hostile(side, u.side) {
                continue;
            }
            let sb = state.bodies[s.index()];
            let rel = plane(tb.position) - plane(sb.position);
            let vel = direction(tb.heading) * tb.speed - direction(sb.heading) * sb.speed;
            let (along, v2) = (rel.dot(vel), vel.length_squared());
            // Past the closest approach, which fell within this tick.
            if v2 <= 0.0 || along <= 0.0 || along > v2 * DT {
                continue;
            }
            if (rel - vel * (along / v2)).length() > MISS_NOTICE {
                continue;
            }
            let r = roll(state, tick, s, 0x7E_0000 + u64::from(t.0));
            let at = flat(tb.position);
            out.push(Attacked {
                victim: s,
                position: at,
                fix: at - heading_vector(tb.heading) * fix_distance(r),
                hit: false,
            });
        }
    }
}

/// Torpedo attacks reach the escorts: on a hit, a dud's strike or a miss
/// ([`MISS_NOTICE`]) the attacked ship's side's escorts within
/// [`super::AswConfig::alarm_range`] of her get the commander's rough fix as their datum,
/// one at a time, nearest first, [`ALARM_STEP`] apart (twoteam/behaviour_spec_two_team.md
/// 2.3 (A)); at night under the Raspberry doctrine a torpedoed ship's convoy escorts fire
/// star shells outward.
pub(crate) fn alarms(
    state: &mut SimState,
    events: &mut Vec<SimEvent>,
    scratch: &mut super::AswScratch,
) {
    let tick = state.tick;
    let range = state.asw.config.alarm_range;
    let doctrine = Doctrine::for_date(state.asw.date);
    let night = state.sensors.environment.daylight < NIGHT;
    let super::AswScratch { hits, flares, .. } = scratch;
    hits.clear();
    let n = state.units.len();
    for e in events.iter().filter(|e| e.tick == tick) {
        let (torpedo, victim, position, hit) = match e.kind {
            SimEventKind::TorpedoHit {
                torpedo,
                target,
                position,
            } => (torpedo, target, position, true),
            SimEventKind::TorpedoDud { torpedo, target } if torpedo.index() < n => (
                torpedo,
                target,
                state.bodies[torpedo.index()].position,
                false,
            ),
            _ => continue,
        };
        if victim.index() >= n || torpedo.index() >= n {
            continue;
        }
        hits.push(Attacked {
            victim,
            position,
            fix: hit_fix(state, torpedo, victim),
            hit,
        });
    }
    misses(state, hits);
    flares.clear();
    let mut told: Vec<(f64, usize)> = Vec::new();
    for a in hits.iter() {
        let side = state.units[a.victim.index()].side;
        let at = state.bodies[a.victim.index()].position;
        told.clear();
        told.extend(
            state
                .live_ids()
                .map(|id| id.index())
                .filter(|&i| state.units[i].side == side && is_escort(state, i))
                .map(|i| (horizontal_hypot(state.bodies[i].position - at), i))
                .filter(|(d, _)| *d <= range),
        );
        told.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        for (k, &(_, i)) in told.iter().enumerate() {
            let due = Tick(tick.0 + (k as f64 * ALARM_STEP / DT).round() as u64);
            state.asw.rows[i].queued_alarm = Some((due, a.fix));
        }
        if !(a.hit && doctrine.raspberry && night) {
            continue;
        }
        let Some(convoy) = state.convoy.convoy_of(a.victim) else {
            continue;
        };
        for i in state.live_ids().map(|id| id.index()) {
            let id = UnitId(i as u32);
            if state.units[i].side != side
                || !is_escort(state, i)
                || state.convoy.convoy_of(id) != Some(convoy)
                || state.asw.rows[i].mode != EscortMode::Patrol
                || star_stock(state, id) <= state.asw.rows[i].stars_fired
            {
                continue;
            }
            let p = state.bodies[i].position;
            let out = flat(p - a.position);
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
    // Alarms due arrive (the nearest escort's in the tick of the attack).
    for i in state.live_ids().map(|id| id.index()) {
        let r = &mut state.asw.rows[i];
        if let Some((due, fix)) = r.queued_alarm
            && due <= tick
        {
            r.queued_alarm = None;
            r.alarm = Some(fix);
        }
    }
    for &(escort, position) in flares.iter() {
        super::fire_star_shell(state, escort, position, events);
    }
}

/// Rolls the depth charges of the runs under way (twoteam/behaviour_spec_two_team.md 2.4
/// (A), no fixed patterns): one from the racks (in turn) every run interval while the
/// escort is within [`OVER_RADIUS`] of the expected position, each thrower once when the
/// position comes abeam (port and starboard in turn); none in water shallower than
/// [`SHALLOW_WATER`]. Each charge is set to the hunted boat's real depth ±
/// [`DEPTH_SPREAD`] (its own precision comes in [`super::launch`]); without a boat, the
/// charge's default depth. The run ends when the escort leaves the expected position or has
/// nothing left to drop. Fires the hedgehog salvos decided this tick.
pub(crate) fn run_patterns(
    state: &mut SimState,
    launches: &mut Vec<(DVec3, usize)>,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    for i in 0..state.units.len() {
        if let Some((aim, h)) = state.asw.rows[i].pending_salvo.take() {
            fire_hedgehog(state, UnitId(i as u32), aim, &h, events);
        }
        let Some(mut run) = state.asw.rows[i].run else {
            continue;
        };
        let id = UnitId(i as u32);
        let body = state.bodies[i];
        if !state.units[i].alive || horizontal_hypot(run.aim - body.position) > OVER_RADIUS {
            state.asw.rows[i].run = None;
            continue;
        }
        let length = state.damage.hull(id).map_or(0.0, |h| h.length);
        let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
        let shallow = state
            .seabed
            .depth_at(body.position.x, body.position.z)
            .is_some_and(|d| d < SHALLOW_WATER);
        let depth = state.asw.rows[i]
            .target
            .filter(|t| {
                state
                    .units
                    .get(t.index())
                    .is_some_and(|u| u.alive && u.kind == UnitKind::Submarine)
            })
            .map(|t| state.bodies[t.index()].depth());
        launches.clear();
        let row = &mut state.asw.rows[i];
        let rack = |l: &Launcher| l.kind == LauncherKind::Rack && l.ammo > 0;
        if !shallow && tick >= run.next_drop {
            let n = row.launchers.iter().filter(|l| rack(l)).count();
            let pick = (0..row.launchers.len())
                .filter(|&k| rack(&row.launchers[k]))
                .nth(run.dropped as usize % n.max(1));
            if let Some(k) = pick {
                row.launchers[k].ammo -= 1;
                launches.push((body.position - body.forward() * (length / 2.0), k));
                run.dropped += 1;
            }
            run.next_drop = Tick(tick.0 + (run.interval / DT).round().max(1.0) as u64);
        }
        if !shallow && !run.thrown && (run.aim - body.position).dot(body.forward()) <= 0.0 {
            let mut side = -1.0;
            for (k, l) in row.launchers.iter_mut().enumerate() {
                if l.kind != LauncherKind::Thrower || l.ammo == 0 {
                    continue;
                }
                l.ammo -= 1;
                launches.push((body.position + right * side * l.throw_range(), k));
                side = -side;
            }
            run.thrown = true;
        }
        row.run = if run.thrown && !row.launchers.iter().any(rack) {
            None
        } else {
            Some(run)
        };
        let attacks = u64::from(row.attacks);
        for (n, &(pos, k)) in launches.iter().enumerate() {
            let params = state.asw.rows[i].launchers[k].charge.clone();
            let salt = (attacks * 256 + u64::from(run.dropped)) * 64 + n as u64;
            let r = roll(state, tick, id, 0xD5_0000_0000 + salt);
            let setting = depth.unwrap_or(params.default_depth) + DEPTH_SPREAD * (2.0 * r - 1.0);
            launch(state, id, pos, setting, &params, salt, events);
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
        let p = aim + heading_vector(a) * r;
        launch_contact(state, escort, p, &h.charge);
    }
}
