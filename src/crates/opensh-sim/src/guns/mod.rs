//! Guns (owner: guns): the boat's deck gun and flak, ships' guns, aircraft guns; orders,
//! target choice, rate of fire, ballistics with time of flight and dispersion, hits into
//! the damage model (shells: small holes) and into aircraft. Model, numbers and sources:
//! `documentation/simulation.md`, "Guns".
//!
//! Every unit carries the mounts its data fits ([`equip`]): boats and ships from their
//! `.eqp` links into the gun library, aircraft from their own `.sim`. AI units fire at
//! will; the player's boat holds fire until ordered ([`GunCommand`]). A boat's guns work
//! only surfaced, manned (crew compartments deck gun / flak) and below the rough-sea limit;
//! a dive order with gun crews on deck waits for them to clear the deck
//! ([`defer_dives`]).
//!
//! A round's fate is decided when it is fired (errors drawn then, from the seed), applied
//! when it arrives (`impact` tick): hits at a point fixed in the target's frame, misses at a
//! point on the water (or an air burst). Renderers draw the shells from
//! [`GunState::shells`].

pub mod ballistics;
pub mod data;

use std::sync::Arc;

use glam::DVec3;
use opensh_vfs::Vfs;

pub use data::{AmmoDamage, AmmoKind, GunLibrary, GunParams, GunRole};

use crate::command::{Command, Order};
use crate::crew::{Compartment, CrewCommand, System};
use crate::damage::{REFERENCE_CHARGE, unit_random};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::SubmarineParams;
use crate::sensors::acoustic::hostile;
use crate::state::{ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, Tick};
use ballistics::{dispersion, normal};

/// A boat's gun station (the crew compartments of the same names).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GunStation {
    /// The deck gun(s): surface fire.
    Deck,
    /// The flak guns: anti-aircraft fire.
    Flak,
}

impl GunStation {
    fn index(self) -> usize {
        match self {
            GunStation::Deck => 0,
            GunStation::Flak => 1,
        }
    }

    fn compartment(self) -> Compartment {
        match self {
            GunStation::Deck => Compartment::DeckGun,
            GunStation::Flak => Compartment::Flak,
        }
    }

    fn system(self) -> System {
        match self {
            GunStation::Deck => System::DeckGun,
            GunStation::Flak => System::Flak,
        }
    }

    /// The station of a mount role.
    pub fn of(role: GunRole) -> Self {
        match role {
            GunRole::Surface => GunStation::Deck,
            GunRole::AntiAircraft => GunStation::Flak,
        }
    }
}

/// Fire discipline of a station.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FireMode {
    /// Hold fire (the player's boat starts so).
    #[default]
    Hold,
    /// Engage the ordered target, or the nearest suitable contact.
    FireAtWill,
}

/// A gun order (`Command::Guns`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GunCommand {
    /// Man the station (true) or send its crew below (false). With a crew this is the
    /// crew order "man the deck gun / flak" (refusals as there: submerged, rough sea).
    Man {
        /// Which station.
        station: GunStation,
        /// Manned or not.
        manned: bool,
    },
    /// Set (or clear) the station's target.
    Target {
        /// Which station.
        station: GunStation,
        /// The unit to engage.
        target: Option<UnitId>,
    },
    /// Hold fire or fire at will.
    Mode {
        /// Which station.
        station: GunStation,
        /// The discipline.
        mode: FireMode,
    },
    /// Choose the ammunition.
    Ammo {
        /// Which station.
        station: GunStation,
        /// The kind (ignored if the magazine has none).
        ammo: AmmoKind,
    },
}

/// One gun mount of a unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Mount {
    /// The gun.
    pub gun: Arc<GunParams>,
    /// Its station.
    pub station: GunStation,
    /// Rounds left per magazine slot (same order as `gun.ammo`).
    pub ammo: Vec<u32>,
    /// Rounds left in the clip.
    in_clip: u32,
    /// Seconds to the next round.
    cooldown: f64,
    /// Current target.
    target: Option<UnitId>,
    /// Laid on the target from this tick on.
    laid_at: Tick,
    /// Current training (rad, relative to the bow).
    train: f64,
    /// Range-estimate error still in the fall of shot (m; halved per round).
    bias: f64,
    /// Rounds fired in total.
    pub fired: u32,
}

impl Mount {
    fn new(gun: Arc<GunParams>) -> Self {
        Self {
            station: GunStation::of(gun.role),
            ammo: gun.ammo.iter().map(|a| a.amount).collect(),
            in_clip: gun.clip.max(1),
            cooldown: 0.0,
            target: None,
            laid_at: Tick(0),
            train: 0.0,
            bias: 0.0,
            fired: 0,
            gun,
        }
    }

    /// Rounds left in all slots.
    pub fn rounds(&self) -> u32 {
        self.ammo.iter().sum()
    }

    /// The target the mount is laid on or laying for.
    pub fn target(&self) -> Option<UnitId> {
        self.target
    }
}

/// Where a round ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShellOutcome {
    /// Hits a hull: point relative to the target at impact (along the hull forward,
    /// height above the waterline, across to starboard; m).
    Hull {
        /// Point in the target's frame.
        local: DVec3,
    },
    /// Hits an aircraft.
    Aircraft,
    /// Falls into the sea at this point.
    Water,
    /// Bursts in the air (time fuse) or flies on (m).
    Air,
}

/// A round in flight.
#[derive(Debug, Clone, PartialEq)]
pub struct Shell {
    /// Firing unit.
    pub shooter: UnitId,
    /// Mount index on the shooter.
    pub mount: u8,
    /// The unit aimed at.
    pub target: Option<UnitId>,
    /// Ammunition.
    pub ammo: AmmoKind,
    /// Muzzle position at firing (mission frame).
    pub origin: DVec3,
    /// Where it ends (mission frame; for hull hits the predicted point).
    pub end: DVec3,
    /// Fired.
    pub fired: Tick,
    /// Arrives.
    pub impact: Tick,
    /// Fate.
    pub outcome: ShellOutcome,
    /// Damage record.
    pub damage: AmmoDamage,
    /// Effect if it hits (drawn between `MinEF` and `MaxEF`).
    pub effect: f64,
}

#[derive(Debug, Clone, Default)]
struct Row {
    mounts: Vec<Mount>,
    mode: [FireMode; 2],
    ordered: [Option<UnitId>; 2],
    ammo: [Option<AmmoKind>; 2],
    /// Manned flags of a unit without a crew model (the player's boat in tests).
    manned: [bool; 2],
    /// A dive waiting for the gun crews to get below: when, and the orders.
    clearing: Option<(Tick, Vec<Command>)>,
    player: bool,
}

/// Gun table: one row per unit, plus the shells in flight.
#[derive(Debug, Clone, Default)]
pub struct GunState {
    rows: Vec<Row>,
    /// Rounds in flight.
    pub shells: Vec<Shell>,
    /// The gun library, set by [`equip`].
    pub library: Option<Arc<GunLibrary>>,
}

/// Time for the deck-gun crew to secure the gun and get below before a dive (s;
/// *guess*: historical crash dives took 25–40 s, longer with men on deck).
pub const DECK_CLEAR: f64 = 15.0;
/// Time for the flak crews (s). *Guess.*
pub const FLAK_CLEAR: f64 = 8.0;
/// Both stations manned (s). *Guess.*
pub const BOTH_CLEAR: f64 = 20.0;
/// Rough-sea limit: no gunnery at or above this WMO sea state (the crew rule's
/// `crew::model::ROUGH_SEA_STATE`; manual: guns only in good weather).
pub const GUN_SEA_LIMIT: f64 = crate::crew::model::ROUGH_SEA_STATE;
/// Range at which a boat's deck gun opens fire at will (m). *Guess* (historical gun
/// actions were fought at 1–5 km).
pub const DECK_OPEN_FIRE: f64 = 5000.0;
/// Range at which AI ships' surface guns open fire on a surfaced boat (m). *Guess.*
pub const SHIP_OPEN_FIRE: f64 = 8000.0;
/// Range at which flak opens fire on aircraft (m). *Guess* (20 mm effective about 2 km).
pub const FLAK_OPEN_FIRE: f64 = 2500.0;
/// Range at which AI anti-aircraft guns fire at a surfaced boat (m). *Guess.*
pub const AA_AT_BOATS: f64 = 2000.0;
/// Laying time on a new target, on top of training the mount (s). *Guess.*
pub const LAY_TIME: f64 = 5.0;
/// First-round range error as a share of the range (σ; the range estimated by eye or
/// rangefinder), halved by each round's fall of shot. *Guess.*
pub const RANGE_ESTIMATE_ERROR: f64 = 0.05;
/// Height above the waterline aimed at (m; gunners aimed at the waterline). *Guess.*
pub const AIM_HEIGHT: f64 = 0.5;
/// Hits down to this depth below the waterline count (m; a round short by a little
/// strikes the hull under water). *Guess.*
pub const UNDERWATER_HIT: f64 = 1.0;
/// Height of a boat's casing above the waterline (m; *historical*: VIIC deck 1.3 m).
pub const BOAT_DECK: f64 = 1.3;
/// Height of a boat's tower top (m; *historical*, as `damage`).
pub const BOAT_TOWER: f64 = 4.7;
/// Half length of the tower seen from the side (m). *Guess.*
pub const TOWER_HALF: f64 = 4.0;
/// Visible share of a ship's highest point that shells can hit (as `sensors`' silhouette).
pub const SHIP_TARGET_HEIGHT: f64 = 0.4;
/// Muzzle height of a boat's or ship's gun above the sea (m). *Guess.*
pub const MUZZLE_HEIGHT: f64 = 3.0;
/// Hole diameter as a share of the round's `MinRadius` ×2 (the full-effect radius; reading
/// *guess*): 8.8 cm HE 0.79 m², AP 0.20 m², 20 mm 0.07 m², 4-inch HE 0.79 m², a far
/// smaller hole than a torpedo's 20–40 m².
pub const HOLE_DIAMETER_SHARE: f64 = 0.5;
/// Dispersion of aircraft guns against surface targets as a multiple of a steady mount's.
/// *Guess* (a few per cent of strafing rounds hit a boat).
pub const AIRCRAFT_GUN_SPREAD: f64 = 10.0;
/// Chance per hit on a surfaced boat to wound a man on deck (bridge, guns) at the
/// reference effect 5 (20 mm), scaled with the effect up to 1. *Guess.*
pub const WOUND_CHANCE: f64 = 0.15;
/// Hit points a wound costs. *Guess.*
pub const WOUND_DAMAGE: f64 = 40.0;

impl GunState {
    /// Adds the row of a new unit (no mounts until [`equip`]).
    pub fn on_spawn(&mut self, _id: UnitId, _class: &UnitClass) {
        self.rows.push(Row {
            mode: [FireMode::FireAtWill; 2],
            ..Row::default()
        });
    }

    /// The mounts of a unit.
    pub fn mounts(&self, id: UnitId) -> &[Mount] {
        self.rows.get(id.index()).map_or(&[], |r| &r.mounts)
    }

    /// Gives a unit these mounts (replacing its fit).
    pub fn set_mounts(&mut self, id: UnitId, guns: Vec<Arc<GunParams>>) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.mounts = guns.into_iter().map(Mount::new).collect();
        }
    }

    /// Fire mode of a station.
    pub fn mode(&self, id: UnitId, station: GunStation) -> FireMode {
        self.rows
            .get(id.index())
            .map_or(FireMode::Hold, |r| r.mode[station.index()])
    }

    /// Whether a dive waits for the gun crews (seconds left).
    pub fn clearing(&self, id: UnitId, now: Tick) -> Option<f64> {
        let (until, _) = self.rows.get(id.index())?.clearing.as_ref()?;
        Some(until.0.saturating_sub(now.0) as f64 * DT)
    }

    /// Marks the player's boat (holds fire until ordered).
    fn set_player(&mut self, id: UnitId) {
        if let Some(r) = self.rows.get_mut(id.index())
            && !r.player
        {
            r.player = true;
            r.mode = [FireMode::Hold; 2];
        }
    }
}

/// What the gun page shows for a station of the player's boat.
#[derive(Debug, Clone, PartialEq)]
pub struct StationView {
    /// Which station.
    pub station: GunStation,
    /// Mounts at it (gun names).
    pub guns: Vec<String>,
    /// Manned (crew efficiency above 0, or the manned flag without a crew).
    pub manned: bool,
    /// Usable now (surfaced, manned, sea, deck not clearing).
    pub ready: bool,
    /// Fire discipline.
    pub mode: FireMode,
    /// Ordered target.
    pub target: Option<UnitId>,
    /// Ammunition chosen.
    pub ammo: Option<AmmoKind>,
    /// Rounds left per kind over the station's mounts.
    pub rounds: Vec<(AmmoKind, u32)>,
    /// Firing now.
    pub firing: bool,
}

/// The player's gun stations (empty without mounts).
pub fn station_views(state: &SimState, id: UnitId) -> Vec<StationView> {
    let Some(row) = state.guns.rows.get(id.index()) else {
        return Vec::new();
    };
    [GunStation::Deck, GunStation::Flak]
        .into_iter()
        .filter(|s| row.mounts.iter().any(|m| m.station == *s))
        .map(|s| {
            let mounts: Vec<&Mount> = row.mounts.iter().filter(|m| m.station == s).collect();
            let mut rounds: Vec<(AmmoKind, u32)> = Vec::new();
            for m in &mounts {
                for (slot, left) in m.gun.ammo.iter().zip(&m.ammo) {
                    match rounds.iter_mut().find(|(k, _)| *k == slot.kind) {
                        Some((_, n)) => *n += left,
                        None => rounds.push((slot.kind, *left)),
                    }
                }
            }
            rounds.sort();
            StationView {
                station: s,
                guns: mounts.iter().map(|m| m.gun.name.clone()).collect(),
                manned: manned(state, id, s),
                ready: usable(state, id, s),
                mode: row.mode[s.index()],
                target: row.ordered[s.index()],
                ammo: row.ammo[s.index()],
                rounds,
                firing: mounts
                    .iter()
                    .any(|m| m.target.is_some() && state.tick.0 >= m.laid_at.0),
            }
        })
        .collect()
}

/// Loads the gun library and fits every unit for `date` (`YYYYMMDD`).
pub fn equip(vfs: &Vfs, state: &mut SimState, date: u32) {
    let ids: Vec<UnitId> = state.ids().collect();
    equip_units(vfs, state, date, &ids);
}

/// [`equip`] for some units (groups added later).
pub fn equip_units(vfs: &Vfs, state: &mut SimState, date: u32, ids: &[UnitId]) {
    let lib = state
        .guns
        .library
        .get_or_insert_with(|| Arc::new(GunLibrary::load(vfs)))
        .clone();
    // One fit per class and loadout (units of a class share their files).
    type FitKey = (String, Option<String>);
    let mut fits: std::collections::HashMap<FitKey, Vec<Arc<GunParams>>> =
        std::collections::HashMap::new();
    for &id in ids {
        if !matches!(
            state.units[id.index()].kind,
            UnitKind::Ship | UnitKind::Submarine | UnitKind::Aircraft
        ) {
            continue;
        }
        let model = &state.class_of(id).model;
        let loadout = state.units[id.index()].loadout.clone();
        let guns = fits
            .entry((model.clone(), loadout.clone()))
            .or_insert_with(|| lib.unit_guns(vfs, model, date, loadout.as_deref()))
            .clone();
        state.guns.set_mounts(id, guns);
    }
}

/// Applies a gun order.
pub fn apply_order(state: &mut SimState, order: Order, events: &mut Vec<SimEvent>) {
    let Command::Guns(cmd) = order.command else {
        return;
    };
    let id = order.unit;
    if state.player() == Some(id) {
        state.guns.set_player(id);
    }
    let _ = events;
    match cmd {
        GunCommand::Man { station, manned } => {
            if state.crew.get(id).is_some() {
                let c = station.compartment();
                let command = if manned {
                    CrewCommand::Man(c)
                } else {
                    CrewCommand::ToQuarters(c)
                };
                let _ = crate::crew::apply_command(state, id, command);
            }
            let surfaced = state
                .bodies
                .get(id.index())
                .is_some_and(SubmarineParams::surfaced);
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.manned[station.index()] = manned && surfaced;
            }
        }
        GunCommand::Target { station, target } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.ordered[station.index()] = target;
            }
        }
        GunCommand::Mode { station, mode } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.mode[station.index()] = mode;
            }
        }
        GunCommand::Ammo { station, ammo } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.ammo[station.index()] = Some(ammo);
            }
        }
    }
}

/// Whether a station's crew is at the gun: crew efficiency above 0 with a crew model that
/// has the compartment, else the manned flag (player) or always (AI units).
fn manned(state: &SimState, id: UnitId, station: GunStation) -> bool {
    let row = &state.guns.rows[id.index()];
    match state.crew.get(id) {
        Some(c) if c.layout.has(station.compartment()) => {
            crate::crew::efficiency(state, id, station.system()) > 0.0
        }
        _ if row.player || state.units[id.index()].player => row.manned[station.index()],
        _ => true,
    }
}

/// The sea state for gunnery (the modelled sea's, else the sensors' environment).
fn sea_state(state: &SimState) -> f64 {
    state
        .sea
        .douglas_sea_state()
        .unwrap_or(state.sensors.environment.sea_state)
}

/// Whether a station can fire now: alive, a boat surfaced, manned, sea below the limit,
/// no dive waiting.
fn usable(state: &SimState, id: UnitId, station: GunStation) -> bool {
    let info = &state.units[id.index()];
    if !info.alive {
        return false;
    }
    let row = &state.guns.rows[id.index()];
    if row.clearing.is_some() {
        return false;
    }
    match info.kind {
        UnitKind::Submarine => {
            SubmarineParams::surfaced(&state.bodies[id.index()])
                && sea_state(state) < GUN_SEA_LIMIT
                && manned(state, id, station)
        }
        UnitKind::Ship => manned(state, id, station),
        UnitKind::Aircraft => true,
        UnitKind::Torpedo => false,
    }
}

fn horizontal(d: DVec3) -> f64 {
    (d.x * d.x + d.z * d.z).sqrt()
}

/// A boat counts as a gun target while surfaced.
fn surfaced_boat(state: &SimState, t: UnitId) -> bool {
    state.units[t.index()].kind == UnitKind::Submarine
        && SubmarineParams::surfaced(&state.bodies[t.index()])
}

/// The target a mount engages now, if any.
fn choose_target(state: &SimState, id: UnitId, m: &Mount) -> Option<UnitId> {
    let row = &state.guns.rows[id.index()];
    let s = m.station.index();
    let me = state.bodies[id.index()].position;
    let side = state.units[id.index()].side;
    let kind = state.units[id.index()].kind;
    if kind == UnitKind::Aircraft {
        // Strafe the boat under attack.
        let t = state.air.strafing(id)?;
        let d = (state.bodies[t.index()].position - me).length();
        return (surfaced_boat(state, t) && d <= crate::air::STRAFE_RANGE.min(m.gun.max_range))
            .then_some(t);
    }
    if let Some(t) = row.ordered[s] {
        let u = &state.units[t.index()];
        let ok = u.alive
            && match u.kind {
                UnitKind::Aircraft => m.gun.role == GunRole::AntiAircraft,
                UnitKind::Ship => true,
                UnitKind::Submarine => surfaced_boat(state, t),
                UnitKind::Torpedo => false,
            };
        return ok.then_some(t);
    }
    if row.mode[s] != FireMode::FireAtWill {
        return None;
    }
    let player_side = row.player || state.units[id.index()].player;
    let candidates: Vec<UnitId> = state
        .ids()
        .filter(|&t| {
            let u = &state.units[t.index()];
            t != id && u.alive && hostile(side, u.side) && state.sensors.holds(id, t)
        })
        .collect();
    let (wanted, range): (Box<dyn Fn(UnitId) -> bool>, f64) = match (m.gun.role, player_side) {
        (GunRole::AntiAircraft, _) => {
            // Aircraft first; AI ships' light guns also at a close surfaced boat.
            let air: Vec<UnitId> = candidates
                .iter()
                .copied()
                .filter(|t| state.units[t.index()].kind == UnitKind::Aircraft)
                .filter(|t| (state.bodies[t.index()].position - me).length() <= FLAK_OPEN_FIRE)
                .collect();
            if let Some(t) = nearest(state, me, air.into_iter()) {
                return Some(t);
            }
            if player_side || kind != UnitKind::Ship {
                return None;
            }
            (Box::new(|t| surfaced_boat(state, t)), AA_AT_BOATS)
        }
        (GunRole::Surface, true) => (
            Box::new(|t| state.units[t.index()].kind == UnitKind::Ship),
            DECK_OPEN_FIRE,
        ),
        (GunRole::Surface, false) => (Box::new(|t| surfaced_boat(state, t)), SHIP_OPEN_FIRE),
    };
    let range = range.min(m.gun.table.max_range().max(m.gun.max_range));
    nearest(
        state,
        me,
        candidates
            .into_iter()
            .filter(|&t| wanted(t))
            .filter(|t| horizontal(state.bodies[t.index()].position - me) <= range),
    )
}

fn nearest(state: &SimState, me: DVec3, ids: impl Iterator<Item = UnitId>) -> Option<UnitId> {
    ids.map(|t| (t, (state.bodies[t.index()].position - me).length()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(t, _)| t)
}

/// Defers dive orders of boats with gun crews on deck: the order waits [`DECK_CLEAR`] /
/// [`FLAK_CLEAR`] / [`BOTH_CLEAR`] seconds (guns stop at once, the crews go below), then is
/// given. Runs before the orders are applied.
pub fn defer_dives(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    // Release dives whose deck is clear.
    for i in 0..state.guns.rows.len() {
        if let Some((until, _)) = &state.guns.rows[i].clearing
            && tick.0 >= until.0
        {
            let (_, cmds) = state.guns.rows[i].clearing.take().expect("clearing");
            let unit = UnitId(i as u32);
            orders.extend(cmds.into_iter().map(|command| Order { unit, command }));
        }
    }
    let mut k = 0;
    while k < orders.len() {
        let o = orders[k];
        let i = o.unit.index();
        let dive = match o.command {
            Command::CrashDive => true,
            Command::Depth(d) => {
                match &state.classes[state.units.get(i).map_or(0, |u| u.class.0 as usize)].params {
                    ClassParams::Submarine(p) => d > p.depths.surface + 1.0,
                    _ => false,
                }
            }
            _ => false,
        };
        if !dive
            || state
                .units
                .get(i)
                .is_none_or(|u| u.kind != UnitKind::Submarine)
            || !SubmarineParams::surfaced(&state.bodies[i])
        {
            k += 1;
            continue;
        }
        if let Some((_, cmds)) = state.guns.rows[i].clearing.as_mut() {
            cmds.push(o.command);
            orders.remove(k);
            continue;
        }
        let deck = has_crew_out(state, o.unit, GunStation::Deck);
        let flak = has_crew_out(state, o.unit, GunStation::Flak);
        let wait = match (deck, flak) {
            (true, true) => BOTH_CLEAR,
            (true, false) => DECK_CLEAR,
            (false, true) => FLAK_CLEAR,
            (false, false) => {
                k += 1;
                continue;
            }
        };
        let until = Tick(tick.0 + (wait / DT).round() as u64);
        let row = &mut state.guns.rows[i];
        row.clearing = Some((until, vec![o.command]));
        row.manned = [false; 2];
        for m in &mut row.mounts {
            m.target = None;
        }
        orders.remove(k);
        if state.crew.get(o.unit).is_some() {
            for s in [GunStation::Deck, GunStation::Flak] {
                let _ = crate::crew::apply_command(
                    state,
                    o.unit,
                    CrewCommand::ToQuarters(s.compartment()),
                );
            }
        }
        events.push(SimEvent {
            tick,
            kind: SimEventKind::DeckClearing {
                unit: o.unit,
                seconds: wait,
            },
        });
    }
}

/// Whether men are at a station of a boat (crew model: anyone in the compartment; else the
/// manned flag).
fn has_crew_out(state: &SimState, id: UnitId, station: GunStation) -> bool {
    let row = &state.guns.rows[id.index()];
    if !row.mounts.iter().any(|m| m.station == station) && state.crew.get(id).is_none() {
        return false;
    }
    match state.crew.get(id) {
        Some(c) if c.layout.has(station.compartment()) => {
            !c.members_in(station.compartment()).is_empty()
        }
        _ => row.manned[station.index()],
    }
}

/// Fires the guns and lands the shells (after weapons, before ASW and damage).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let sea = sea_state(state);
    let mut firing_player = [false; 2];
    let player = state.player();
    if let Some(p) = player {
        state.guns.set_player(p);
    }
    for i in 0..state.guns.rows.len() {
        if state.guns.rows[i].mounts.is_empty() {
            continue;
        }
        let id = UnitId(i as u32);
        for mi in 0..state.guns.rows[i].mounts.len() {
            let station = state.guns.rows[i].mounts[mi].station;
            if !usable(state, id, station) {
                state.guns.rows[i].mounts[mi].target = None;
                continue;
            }
            let target = choose_target(state, id, &state.guns.rows[i].mounts[mi]);
            let Some(t) = target else {
                state.guns.rows[i].mounts[mi].target = None;
                continue;
            };
            let body = state.bodies[i];
            let tb = state.bodies[t.index()];
            let bearing = crate::air::flight::bearing(body.position, tb.position);
            let relative = (bearing - body.heading).rem_euclid(std::f64::consts::TAU);
            let crew = crate::crew::efficiency(state, id, station.system()).max(0.0);
            let m = &mut state.guns.rows[i].mounts[mi];
            if !in_arc(&m.gun, relative.to_degrees()) {
                m.target = None;
                continue;
            }
            if m.target != Some(t) {
                let slew = crate::air::flight::angle_to(m.train, relative)
                    .abs()
                    .to_degrees()
                    / m.gun.traverse_speed.max(1.0);
                m.laid_at = Tick(tick.0 + ((slew + LAY_TIME) / DT).round() as u64);
                m.target = Some(t);
                let u = unit_random(state.seed, tick, id, 0x6A_0000 + mi as u64);
                let v = unit_random(state.seed, tick, id, 0x6B_0000 + mi as u64);
                let range = horizontal(tb.position - body.position);
                m.bias = normal(u, v) * RANGE_ESTIMATE_ERROR * range;
            }
            m.train = relative;
            if tick.0 < m.laid_at.0 {
                continue;
            }
            m.cooldown -= DT * crew.max(0.25);
            let mut shots = 0;
            while state.guns.rows[i].mounts[mi].cooldown <= 0.0 && shots < 8 {
                shots += 1;
                if !fire_round(state, id, mi, t, sea, crew, events) {
                    break;
                }
            }
            if Some(id) == player {
                firing_player[station.index()] = true;
            }
        }
    }
    if let Some(p) = player
        && let Some(c) = state.crew.get_mut(p)
    {
        c.set_guns_firing(firing_player[0], firing_player[1]);
    }
    land_shells(state, events);
}

/// Whether a relative bearing (degrees) is inside the mount's traverse arc.
fn in_arc(gun: &GunParams, relative: f64) -> bool {
    let (lo, hi) = gun.traverse;
    if hi - lo >= 359.0 {
        return true;
    }
    let r = relative.rem_euclid(360.0);
    let lo = lo.rem_euclid(360.0);
    let hi = hi.rem_euclid(360.0);
    if lo <= hi {
        (lo..=hi).contains(&r)
    } else {
        r >= lo || r <= hi
    }
}

/// The ammunition slot a mount uses against `t`, if any is left.
fn pick_ammo(state: &SimState, id: UnitId, m: &Mount, t: UnitId) -> Option<usize> {
    let chosen = state.guns.rows[id.index()].ammo[m.station.index()];
    let air = state.units[t.index()].kind == UnitKind::Aircraft;
    let order: [AmmoKind; 3] = if air {
        [
            AmmoKind::AntiAircraft,
            AmmoKind::HighExplosive,
            AmmoKind::ArmourPiercing,
        ]
    } else {
        [
            AmmoKind::HighExplosive,
            AmmoKind::ArmourPiercing,
            AmmoKind::AntiAircraft,
        ]
    };
    let slot = |k: AmmoKind| {
        m.gun
            .ammo
            .iter()
            .position(|a| a.kind == k)
            .filter(|&s| m.ammo[s] > 0)
    };
    chosen
        .and_then(slot)
        .or_else(|| order.into_iter().find_map(slot))
}

/// Fires one round of mount `mi` at `t`; false if it cannot (no ammunition, out of range).
#[allow(clippy::too_many_arguments)]
fn fire_round(
    state: &mut SimState,
    id: UnitId,
    mi: usize,
    t: UnitId,
    sea: f64,
    crew: f64,
    events: &mut Vec<SimEvent>,
) -> bool {
    let tick = state.tick;
    let i = id.index();
    let m = &state.guns.rows[i].mounts[mi];
    let Some(slot) = pick_ammo(state, id, m, t) else {
        return false;
    };
    let gun = m.gun.clone();
    let shell = gun.ammo[slot].shell.clone();
    let damage = shell.as_ref().map_or(AmmoDamage::SMALL, |s| s.damage);
    let kind = gun.ammo[slot].kind;
    let body = state.bodies[i];
    let tb = state.bodies[t.index()];
    let origin = if state.units[i].kind == UnitKind::Aircraft {
        body.position
    } else {
        body.position + DVec3::Y * MUZZLE_HEIGHT
    };
    let salt = u64::from(m.fired) * 16 + mi as u64;
    let draws: [f64; 8] =
        std::array::from_fn(|k| unit_random(state.seed, tick, id, 0x6C_0000 + salt * 8 + k as u64));
    let rnd = |k: usize| draws[k];
    let target_kind = state.units[t.index()].kind;
    let tv = if target_kind == UnitKind::Aircraft {
        tb.forward() * tb.speed + DVec3::Y * tb.vertical_speed
    } else {
        tb.forward() * tb.speed
    };
    let (outcome, end, time) = if target_kind == UnitKind::Aircraft {
        let d = tb.position - origin;
        let dist = d.length();
        if dist > gun.max_range.max(gun.table.max_range()) {
            return false;
        }
        let time = gun.table.time_to(dist);
        let los = d / dist.max(1e-9);
        let crossing = (tv - los * tv.dot(los)).length();
        let area = match &state.class_of(t).params {
            ClassParams::Aircraft(p) => p.presented_area(),
            _ => 100.0,
        };
        let fused = matches!(kind, AmmoKind::AntiAircraft) && shell.is_some();
        let radius = (area / std::f64::consts::PI).sqrt()
            + if fused { 0.5 * damage.max_radius } else { 0.0 };
        let p = ballistics::air_hit_probability(dist, crossing, time, radius, sea, crew);
        let future = tb.position + tv * time;
        if rnd(0) < p {
            (ShellOutcome::Aircraft, future, time)
        } else {
            let off = DVec3::new(
                normal(rnd(1), rnd(2)),
                normal(rnd(3), rnd(4)),
                normal(rnd(5), rnd(6)),
            ) * (radius * 3.0);
            (ShellOutcome::Air, future + off, time)
        }
    } else {
        let range = horizontal(tb.position - origin);
        let Some(traj) = gun.table.at(range) else {
            return false;
        };
        let time = traj.time;
        let future = tb.position + tv * time;
        let los = {
            let d = future - origin;
            DVec3::new(d.x, 0.0, d.z).normalize_or_zero()
        };
        let perp = DVec3::new(-los.z, 0.0, los.x);
        let crossing = tv.dot(perp);
        let mut sigma = dispersion(range, sea, crossing, time, crew);
        if state.units[i].kind == UnitKind::Aircraft {
            // Fixed guns aimed by the aircraft's flight path, or hand-held guns in a
            // moving aircraft.
            sigma.lateral *= AIRCRAFT_GUN_SPREAD;
            sigma.along *= AIRCRAFT_GUN_SPREAD;
        }
        let m = &mut state.guns.rows[i].mounts[mi];
        let along = m.bias + normal(rnd(0), rnd(1)) * sigma.along;
        let lateral = normal(rnd(2), rnd(3)) * sigma.lateral;
        m.bias *= 0.5;
        let z = AIM_HEIGHT + along * traj.descent.tan();
        let hull = state.damage.hull(t);
        let (l, b) = state.class_of(t).length_beam();
        let aspect = (crate::air::flight::bearing(origin, future) - tb.heading)
            .sin()
            .abs();
        let half_width = 0.5 * (l * aspect + b * (1.0 - aspect));
        let top = match target_kind {
            UnitKind::Submarine => {
                if lateral.abs() <= TOWER_HALF.min(half_width) {
                    BOAT_TOWER
                } else {
                    BOAT_DECK
                }
            }
            _ => hull.map_or(5.0, |h| SHIP_TARGET_HEIGHT * h.height),
        };
        let point = future + perp * lateral + DVec3::Y * z;
        // Rounds from an aircraft come down steeply: one short of the hull is in the water.
        let lowest = if state.units[i].kind == UnitKind::Aircraft {
            0.0
        } else {
            -UNDERWATER_HIT
        };
        if lateral.abs() <= half_width && z >= lowest && z <= top {
            let rel = point - future;
            let fwd = tb.forward();
            let right = DVec3::new(tb.heading.cos(), 0.0, tb.heading.sin());
            let local = DVec3::new(rel.dot(fwd), z, rel.dot(right));
            (ShellOutcome::Hull { local }, point, time)
        } else {
            // Short or over: where it meets the water.
            let water = future + perp * lateral + los * (along - z / traj.descent.tan().max(1e-3));
            (ShellOutcome::Water, DVec3::new(water.x, 0.0, water.z), time)
        }
    };
    let effect = damage.min_effect + (damage.max_effect - damage.min_effect) * rnd(7);
    let m = &mut state.guns.rows[i].mounts[mi];
    m.ammo[slot] -= 1;
    m.fired += 1;
    m.in_clip = m.in_clip.saturating_sub(1);
    if m.in_clip == 0 {
        m.in_clip = m.gun.clip.max(1);
        m.cooldown += if m.gun.clip <= 1 {
            m.gun.reload.max(m.gun.round_interval)
        } else {
            m.gun.round_interval + m.gun.reload
        };
    } else {
        m.cooldown += m.gun.round_interval;
    }
    let impact = Tick(tick.0 + (time / DT).round().max(1.0) as u64);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::GunFired {
            unit: id,
            mount: mi as u8,
            position: origin,
            target: Some(t),
            time,
        },
    });
    state.guns.shells.push(Shell {
        shooter: id,
        mount: mi as u8,
        target: Some(t),
        ammo: kind,
        origin,
        end,
        fired: tick,
        impact,
        outcome,
        damage,
        effect,
    });
    true
}

/// Applies the rounds that arrive this tick.
fn land_shells(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let (now, later): (Vec<Shell>, Vec<Shell>) = std::mem::take(&mut state.guns.shells)
        .into_iter()
        .partition(|s| s.impact.0 <= tick.0);
    state.guns.shells = later;
    for (k, s) in now.into_iter().enumerate() {
        match (s.outcome, s.target) {
            (ShellOutcome::Hull { local }, Some(t)) if state.units[t.index()].alive => {
                let tb = state.bodies[t.index()];
                let fwd = tb.forward();
                let right = DVec3::new(tb.heading.cos(), 0.0, tb.heading.sin());
                let p = tb.position + fwd * local.x + right * local.z;
                let point = DVec3::new(p.x, local.y, p.z);
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ShellHit {
                        shooter: s.shooter,
                        target: t,
                        position: point,
                    },
                });
                let charge = s.effect * REFERENCE_CHARGE / data::TORPEDO_EFFECT;
                let d = HOLE_DIAMETER_SHARE * 2.0 * s.damage.min_radius;
                let area = std::f64::consts::PI * d * d / 4.0;
                crate::damage::shell_hit(state, t, point, charge, area, events);
                wound_deck_crew(state, t, s.effect, k as u64);
            }
            (ShellOutcome::Aircraft, Some(t)) if state.units[t.index()].alive => {
                let position = state.bodies[t.index()].position;
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ShellHit {
                        shooter: s.shooter,
                        target: t,
                        position,
                    },
                });
                crate::air::hit(state, t, s.effect, Some(s.shooter), events);
            }
            (ShellOutcome::Air, _) => events.push(SimEvent {
                tick,
                kind: SimEventKind::ShellBurst {
                    position: s.end,
                    air: true,
                },
            }),
            _ => events.push(SimEvent {
                tick,
                kind: SimEventKind::ShellBurst {
                    position: DVec3::new(s.end.x, 0.0, s.end.z),
                    air: false,
                },
            }),
        }
    }
}

/// A hit on a surfaced boat may wound a man on deck (bridge watch or gun crews).
fn wound_deck_crew(state: &mut SimState, t: UnitId, effect: f64, salt: u64) {
    if state.units[t.index()].kind != UnitKind::Submarine
        || !SubmarineParams::surfaced(&state.bodies[t.index()])
    {
        return;
    }
    let tick = state.tick;
    let seed = state.seed;
    let Some(crew) = state.crew.get_mut(t) else {
        return;
    };
    let chance = (WOUND_CHANCE * effect / 5.0).min(1.0);
    if unit_random(seed, tick, t, 0x6D_0000 + salt) >= chance {
        return;
    }
    let on_deck: Vec<u16> = [Compartment::Bridge, Compartment::DeckGun, Compartment::Flak]
        .into_iter()
        .flat_map(|c| crew.members_in(c))
        .collect();
    if on_deck.is_empty() {
        return;
    }
    let pick = (unit_random(seed, tick, t, 0x6E_0000 + salt) * on_deck.len() as f64) as usize;
    let _ = crew.wound(on_deck[pick.min(on_deck.len() - 1)], WOUND_DAMAGE);
}
