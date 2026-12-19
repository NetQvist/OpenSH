//! The AI's inner state as plain data, for headless runs (`--dump`, `documentation/game/running.md`):
//! what every unit does, what it holds, what its guns and escorts' sonars do, and the weapons in
//! the water. Built on [`crate::debug_view`] (the in-game debug overlays' reading).
//!
//! [`report`] reads `&SimState` only: no order, no contact, no random draw, so a run that
//! takes reports is the same run as one that does not. It costs nothing until called.

use std::collections::BTreeSet;

use glam::DVec3;

use crate::ai::boats::BoatMode;
use crate::debug_view::{self, DebugView, UnitDebug};
use crate::state::{SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// Everything the inspector reads at one tick.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Report {
    /// The tick.
    pub tick: u64,
    /// Simulated seconds.
    pub seconds: f64,
    /// Every unit not taken out of the scenario, in id order.
    pub units: Vec<UnitReport>,
    /// The contacts units hold (units holding none are left out).
    pub contacts: Vec<ContactsReport>,
    /// Torpedoes running.
    pub torpedoes: Vec<TorpedoReport>,
    /// Shells in flight, per firing unit.
    pub shells: Vec<ShellsReport>,
    /// Depth charges sinking.
    pub depth_charges: Vec<ChargeReport>,
}

/// One unit.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct UnitReport {
    /// Unit id.
    pub id: u32,
    /// What the debug view's label shows (`investigating : aware`).
    pub label: String,
    /// The activity word alone.
    pub activity: &'static str,
    /// The unit it hunts, shadows, attacks or fires at.
    pub target: Option<u32>,
    /// Where it steers for.
    pub goal: Option<[f64; 3]>,
    /// Seconds since it was alerted.
    pub alerted_for: Option<f64>,
    /// An alarm (a datum) waits on it.
    pub alarm: bool,
    /// Hull integrity 0..1.
    pub integrity: f64,
    /// Flooded share 0..1.
    pub flooding: f64,
    /// Fires aboard.
    pub fires: usize,
    /// The AI's kind (`ai::kinds::AiKind` by name): what it is to the gunnery and hunt rules.
    pub role: String,
    /// Afloat (false: sunk or destroyed; the AI lines no longer apply).
    pub alive: bool,
    /// The escort's hunt.
    pub escort: Option<EscortReport>,
    /// The AI boat's mode.
    pub boat: Option<String>,
    /// The route zig-zags.
    pub zigzag: bool,
    /// The aircraft's task.
    pub air: Option<AirReport>,
    /// Depth-charge launchers and charges left.
    pub launchers: usize,
    /// Charges (hedgehog salvos) left.
    pub charges: u32,
    /// Gun mounts.
    pub guns: Vec<GunReport>,
}

/// An escort's hunt.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct EscortReport {
    /// `EscortMode` by name.
    pub mode: String,
    /// The contact hunted.
    pub target: Option<u32>,
    /// The datum.
    pub datum: [f64; 3],
    /// Horizontal distance from the datum to the target's true position (m).
    pub datum_err: Option<f64>,
    /// Seconds since the hunt's plan began.
    pub plan_age: f64,
    /// Seconds since the target was last fixed.
    pub fix_age: Option<f64>,
    /// The active sonar is on.
    pub sonar: bool,
    /// The sonar's range held (m), if any.
    pub sonar_range: Option<f64>,
    /// The sonar's last strength against the target and the set's threshold S.
    pub sonar_reading: Option<(f64, f64)>,
    /// Seconds since the hydrophone's last catch of the target.
    pub hydro_fix_age: Option<f64>,
    /// Runs over the boat started.
    pub attacks: u32,
    /// Attack run phase while attacking.
    pub run: Option<&'static str>,
}

/// An aircraft's task.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct AirReport {
    /// Mode by name.
    pub mode: String,
    /// Stores left.
    pub stores: usize,
    /// Fuel share.
    pub fuel: f64,
}

/// One gun mount.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct GunReport {
    /// Mount index on the unit.
    pub mount: usize,
    /// The gun's library name.
    pub name: String,
    /// The unit it is laid on.
    pub target: Option<u32>,
    /// Rounds fired so far.
    pub fired: u32,
    /// Rounds left.
    pub rounds: u32,
    /// A round can leave now.
    pub ready: bool,
    /// Loading (or out of clips).
    pub reloading: bool,
    /// Health 0..1.
    pub health: f64,
    /// Health is gone: out of action.
    pub out_of_action: bool,
}

/// What one unit holds.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ContactsReport {
    /// The observer.
    pub unit: u32,
    /// Its contacts.
    pub held: Vec<HeldContact>,
}

/// One held contact: the sensors and each one's fix age (s).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct HeldContact {
    /// The target.
    pub target: u32,
    /// Eyes' fix age.
    pub eye: Option<f64>,
    /// Hydrophone fix age.
    pub hydrophone: Option<f64>,
    /// Sonar fix age.
    pub sonar: Option<f64>,
    /// A radar holds it.
    pub radar: bool,
}

/// A running torpedo.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct TorpedoReport {
    /// Unit id.
    pub id: u32,
    /// The boat that fired it.
    pub owner: Option<u32>,
    /// Position.
    pub pos: [f64; 3],
    /// Compass heading (degrees).
    pub heading: f64,
    /// Speed (m/s).
    pub speed: f64,
    /// Distance run (m).
    pub travelled: Option<f64>,
}

/// Shells in flight from one unit.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ShellsReport {
    /// The firing unit.
    pub shooter: u32,
    /// Shells in the air.
    pub count: usize,
}

/// A depth charge in the water.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ChargeReport {
    /// The launching escort.
    pub escort: u32,
    /// Position.
    pub pos: [f64; 3],
    /// Depth it explodes at (m).
    pub detonation_depth: f64,
}

fn v3(v: DVec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

fn age(now: Tick, at: Tick) -> f64 {
    now.0.saturating_sub(at.0) as f64 * DT
}

/// Reads the inspector's report of `state` (read only: see the module docs).
pub fn report(state: &SimState) -> Report {
    let view = DebugView::capture(state);
    let units: Vec<UnitReport> = view.units.iter().map(|d| unit(state, d)).collect();
    let contacts = view
        .units
        .iter()
        .filter(|d| state.units[d.id.index()].alive)
        .filter_map(|d| contacts_of(state, d.id))
        .collect();
    let mut torpedoes = Vec::new();
    for d in &view.units {
        let info = &state.units[d.id.index()];
        if info.kind == UnitKind::Torpedo && info.alive {
            let b = &state.bodies[d.id.index()];
            let run = state.weapons.run(d.id);
            torpedoes.push(TorpedoReport {
                id: d.id.0,
                owner: run.map(|r| r.shooter.0),
                pos: v3(b.position),
                heading: opensh_core::angle::compass_degrees(b.heading),
                speed: b.speed,
                travelled: run.map(|r| r.travelled),
            });
        }
    }
    let shooters: BTreeSet<u32> = state.guns.shells.iter().map(|s| s.shooter.0).collect();
    let shells = shooters
        .into_iter()
        .map(|s| ShellsReport {
            shooter: s,
            count: state
                .guns
                .shells
                .iter()
                .filter(|x| x.shooter.0 == s)
                .count(),
        })
        .collect();
    let depth_charges = state
        .asw
        .charges()
        .iter()
        .map(|c| ChargeReport {
            escort: c.escort.0,
            pos: v3(c.position),
            detonation_depth: c.detonation_depth,
        })
        .collect();
    Report {
        tick: state.tick.0,
        seconds: state.tick.seconds(),
        units,
        contacts,
        torpedoes,
        shells,
        depth_charges,
    }
}

fn unit(state: &SimState, d: &UnitDebug) -> UnitReport {
    let label = match d.player {
        Some(p) => format!("{} : {}", d.activity.label(), p.label()),
        None => d.activity.label().to_string(),
    };
    let mounts = state.guns.mounts(d.id);
    let guns = mounts
        .iter()
        .enumerate()
        .map(|(i, m)| GunReport {
            mount: i,
            name: m.gun.name.clone(),
            target: m.target().map(|t| t.0),
            fired: m.fired,
            rounds: m.rounds(),
            ready: m.cooldown_s() <= 0.0 && m.rounds() > 0,
            reloading: m.cooldown_s() > 0.0 && m.rounds() > 0,
            health: m.health,
            out_of_action: m.health <= 0.0,
        })
        .collect();
    let boat = (state.units[d.id.index()].kind == UnitKind::Submarine
        && state.units[d.id.index()].alive)
        .then(|| state.ai.boats.mode(d.id))
        .filter(|m| *m != BoatMode::Patrol)
        .map(|m| format!("{m:?}"));
    UnitReport {
        id: d.id.0,
        label,
        activity: d.activity.label(),
        target: d.target.map(|t| t.0),
        goal: d.goal.map(v3),
        alerted_for: d.alerted_for,
        alarm: d.alarm,
        integrity: d.damage.integrity,
        flooding: d.damage.flooding,
        fires: d.damage.fires,
        role: format!("{:?}", crate::ai::kinds::AiKind::of(state, d.id)),
        alive: state.units[d.id.index()].alive,
        escort: escort_of(state, d),
        boat,
        zigzag: state
            .ai
            .helmsman(d.id)
            .is_some_and(|h| !h.finished && h.route.zigzag.is_some()),
        air: d.air.and_then(|(stores, fuel)| {
            state.air.view(d.id).map(|a| AirReport {
                mode: format!("{:?}", a.mode),
                stores,
                fuel,
            })
        }),
        launchers: d.weapons.launchers,
        charges: d.weapons.charges,
        guns,
    }
}

fn escort_of(state: &SimState, d: &UnitDebug) -> Option<EscortReport> {
    let e = state.asw.escort(d.id)?;
    let (plan_since, fix_at, sonar_range) = state.asw.debug_plan(d.id)?;
    let now = state.tick;
    let acoustic = &state.sensors.acoustic;
    let datum_err = e.target.map(|t| {
        let p = state.bodies[t.index()].position;
        (e.datum.x - p.x).hypot(e.datum.z - p.z)
    });
    Some(EscortReport {
        mode: format!("{:?}", e.mode),
        target: e.target.map(|t| t.0),
        datum: v3(e.datum),
        datum_err,
        plan_age: age(now, plan_since),
        fix_age: fix_at.map(|t| age(now, t)),
        sonar: acoustic.sonar_active(d.id),
        sonar_range,
        sonar_reading: e.target.and_then(|t| acoustic.sonar_look(d.id, t)),
        hydro_fix_age: e
            .target
            .and_then(|t| acoustic.hydrophone_fix(d.id, t))
            .map(|f| age(now, f.at)),
        attacks: e.attacks,
        run: d.run.map(|r| r.label()),
    })
}

fn contacts_of(state: &SimState, id: UnitId) -> Option<ContactsReport> {
    let a = &state.sensors.acoustic;
    let mut targets: BTreeSet<u32> = state.sensors.held_by(id).map(|t| t.0).collect();
    targets.extend(a.held_catches(id).into_iter().map(|(t, _)| t.0));
    let held: Vec<HeldContact> = targets
        .into_iter()
        .map(|t| {
            let t = UnitId(t);
            HeldContact {
                target: t.0,
                eye: state
                    .sensors
                    .visual_fix(id, t)
                    .map(|f| age(state.tick, f.at)),
                hydrophone: a.hydrophone_fix(id, t).map(|f| age(state.tick, f.at)),
                sonar: a.sonar_fix(id, t).map(|f| age(state.tick, f.at)),
                radar: debug_view::senses(state, id, t).radar,
            }
        })
        .collect();
    (!held.is_empty()).then_some(ContactsReport { unit: id.0, held })
}
