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
//! AI guns lay by the data's `Sim.cfg` `[AI Cannons]` / `[AI AA guns]` ([`AiGunnery`]):
//! a bearing error up to `Max error angle` (scaled by the crew's `CrewRating`), a pause of
//! up to `Max fire wait` between rounds, fire opened within `Max fire range`. Merchants
//! hold fire until they are attacked (`ai::alarm`).
//!
//! A round's fate is decided when it is fired (errors drawn then, from the seed), applied
//! when it arrives (`impact` tick): hits at a point fixed in the target's frame, misses at a
//! point on the water (or an air burst). Renderers draw the shells from
//! [`GunState::shells`].

pub mod ballistics;
pub mod data;
pub mod manning;
pub mod stock;

use std::sync::Arc;

use glam::DVec3;
use opensh_vfs::Vfs;

pub use data::{AmmoDamage, AmmoKind, GunLibrary, GunParams, GunRole};
pub use manning::{StormLimit, deck_too_rough, guns_too_rough, storm_limit};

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
    /// The kind of round in the breech (or the clip): a round of another kind first costs
    /// one reload cycle ([`Mount::change_ammo`]). `None` before the first round.
    loaded_kind: Option<AmmoKind>,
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
            loaded_kind: None,
            gun,
        }
    }

    /// One reload cycle of the gun (s): the clip reload (a one-round clip: the round time).
    fn reload_cycle(&self) -> f64 {
        if self.gun.clip <= 1 {
            self.gun.reload.max(self.gun.round_interval)
        } else {
            self.gun.round_interval + self.gun.reload
        }
    }

    /// Changes the round in the breech to `kind`: one reload cycle before the first round
    /// of the new kind (the owner, 2026-12-12, from play); nothing if it is already that
    /// kind or nothing is loaded yet.
    fn change_ammo(&mut self, kind: AmmoKind) {
        match self.loaded_kind {
            Some(k) if k != kind => {
                self.cooldown = self.cooldown.max(0.0) + self.reload_cycle();
                self.in_clip = self.gun.clip.max(1);
                self.loaded_kind = Some(kind);
            }
            _ => {}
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
    /// The boat's storm limit (`StormConditions`), read by [`equip`].
    storm: Option<StormLimit>,
}

/// Gun table: one row per unit, plus the shells in flight.
#[derive(Debug, Clone, Default)]
pub struct GunState {
    rows: Vec<Row>,
    /// Rounds in flight.
    pub shells: Vec<Shell>,
    /// The gun library, set by [`equip`].
    pub library: Option<Arc<GunLibrary>>,
    /// How AI guns lay and fire (`Sim.cfg`; stock values until [`equip`] reads the data).
    pub ai: AiGunnery,
}

/// One class of AI guns (`Sim.cfg` `[AI Cannons]` or `[AI AA guns]`; *data*,
/// `notes/content/rules-sim.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiGunClass {
    /// `Max error angle` (degrees): the largest bearing error of a round at the default
    /// crew rating (reading: the round's line is off by up to this angle, uniformly;
    /// Likely).
    pub max_error_deg: f64,
    /// `Max fire range` (m): fire is opened within this range (and the gun's own).
    pub max_fire_range: f64,
    /// `Max fire wait` (s): the longest pause between two rounds (bursts of a clip gun);
    /// each pause is drawn between the gun's own round time and this (reading: Likely).
    pub max_fire_wait: f64,
}

/// The AI's gunnery constants (`Sim.cfg`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiGunnery {
    /// Surface guns (`[AI Cannons]`; stock 3°, 6000 m, 12 s; OAE 4°, 20 000 m, 6 s; GWX
    /// 3°, 31 000 m, 6 s).
    pub cannons: AiGunClass,
    /// Anti-aircraft guns (`[AI AA guns]`; stock 5°, 1000 m, 7 s; OAE 5°, 2500 m, 4 s;
    /// GWX 5°, 3500 m, 6 s).
    pub aa: AiGunClass,
}

impl Default for AiGunnery {
    fn default() -> Self {
        Self {
            cannons: AiGunClass {
                max_error_deg: 3.0,
                max_fire_range: 6000.0,
                max_fire_wait: 12.0,
            },
            aa: AiGunClass {
                max_error_deg: 5.0,
                max_fire_range: 1000.0,
                max_fire_wait: 7.0,
            },
        }
    }
}

impl AiGunnery {
    /// Reads `data/Cfg/Sim.cfg`; a missing file or key keeps the stock value (logged).
    pub fn load(vfs: &Vfs) -> Self {
        let mut g = Self::default();
        let ini = match vfs.read("data/Cfg/Sim.cfg") {
            Ok(b) => opensh_formats::ini::Ini::parse(&b, opensh_formats::ini::Comments::Inline),
            Err(e) => {
                tracing::warn!("data/Cfg/Sim.cfg: {e}; stock AI gunnery used");
                return g;
            }
        };
        for (section, class) in [("AI Cannons", &mut g.cannons), ("AI AA guns", &mut g.aa)] {
            let sec = ini.section(section);
            for (key, field) in [
                ("Max error angle", &mut class.max_error_deg),
                ("Max fire range", &mut class.max_fire_range),
                ("Max fire wait", &mut class.max_fire_wait),
            ] {
                match sec.and_then(|s| s.get_f64(key)) {
                    Some(v) if v.is_finite() && v >= 0.0 => *field = v,
                    _ => tracing::warn!("[{section}] {key} missing; stock {field} used"),
                }
            }
        }
        g
    }

    /// The class of a mount's role.
    pub fn class(&self, role: GunRole) -> &AiGunClass {
        match role {
            GunRole::Surface => &self.cannons,
            GunRole::AntiAircraft => &self.aa,
        }
    }
}

/// Factor on the AI's error angle for a crew skill (`asw::Skill`, 0.2 poor .. 1 elite from
/// the unit's `CrewRating`): 1.7 − skill, so the default rating (3, skill 0.7) lays with
/// the data's angle, an elite crew with 0.7 of it, a poor one with 1.5. *Guess.*
pub fn skill_error_factor(skill: f64) -> f64 {
    1.7 - skill.clamp(0.0, 1.0)
}

/// Time for the deck-gun crew to secure the gun and get below before a dive (s;
/// *guess*: historical crash dives took 25–40 s, longer with men on deck).
pub const DECK_CLEAR: f64 = 15.0;
/// Time for the flak crews (s). *Guess.*
pub const FLAK_CLEAR: f64 = 8.0;
/// Both stations manned (s). *Guess.*
pub const BOTH_CLEAR: f64 = 20.0;
/// Rough-sea limit for manning the guns when the boat's storm limit or the wind is not
/// known ([`guns_too_rough`]): at or above this WMO sea state (the crew rule's
/// `crew::model::ROUGH_SEA_STATE`; manual: guns only in good weather).
pub const GUN_SEA_LIMIT: f64 = crate::crew::model::ROUGH_SEA_STATE;
/// Range at which a boat's deck gun opens fire at will (m). *Guess* (historical gun
/// actions were fought at 1–5 km).
pub const DECK_OPEN_FIRE: f64 = 5000.0;
/// Range at which flak opens fire on aircraft (m). *Guess* (20 mm effective about 2 km).
pub const FLAK_OPEN_FIRE: f64 = 2500.0;
/// Laying time on a new target, on top of training the mount (s). *Guess.*
pub const LAY_TIME: f64 = 5.0;
/// First-round range error as a share of the range (σ; the range estimated by eye or
/// rangefinder), halved by each round's fall of shot. *Guess.*
pub const RANGE_ESTIMATE_ERROR: f64 = 0.05;
/// Height above the waterline aimed at (m; gunners aimed at the waterline). *Guess.*
pub const AIM_HEIGHT: f64 = 0.5;
/// Height above the waterline at which AI guns lay on a surfaced boat (m): the tower,
/// most of what a boat shows above the sea. *Guess.*
pub const BOAT_AIM_HEIGHT: f64 = 1.5;
/// Error in elevation of an AI gun's laying (σ, radians, × the crew factor
/// [`skill_error_factor`]): the vertical spread at the target is this × the range (about
/// 1.4 m at 900 m). *Guess* (a layer's error of about a mil); the range error alone gives
/// almost none on a flat trajectory.
pub const AI_ELEVATION_ERROR: f64 = 0.0015;
/// Hits down to this depth below the waterline count (m; a round short by a little
/// strikes the hull under water). *Guess.*
pub const UNDERWATER_HIT: f64 = 1.0;
/// Height of a boat's casing above the waterline (m; *historical*: VIIC deck 1.3 m).
pub const BOAT_DECK: f64 = 1.3;
/// Half length of the tower seen from the side (m). *Guess.*
pub const TOWER_HALF: f64 = 4.0;
/// Visible share of a ship's highest point that shells can hit (as `sensors`' silhouette).
pub const SHIP_TARGET_HEIGHT: f64 = 0.4;
/// Muzzle height of a boat's or ship's gun above the sea (m). *Guess.*
pub const MUZZLE_HEIGHT: f64 = 3.0;
/// Hole diameter as a share of the round's `MinRadius` ×2 (the full-effect radius; reading
/// *guess*), for rounds whose gun names no calibre.
pub const HOLE_DIAMETER_SHARE: f64 = 0.5;
/// Hole of a solid (AP) round, in calibres: it punches through about its own bore.
/// *Guess* (history: a 20 mm round holes about 0.0003 m² of plating).
pub const SOLID_HOLE_CALIBRES: f64 = 1.0;
/// Hole of a bursting round (HE, AA, star) in plating, in calibres. *Guess* (a burst
/// tears plating a few calibres wide).
pub const BURST_HOLE_CALIBRES: f64 = 3.0;

/// Diameter (m) of the hole a round makes: from the gun's calibre (*data*: the library
/// name) × [`SOLID_HOLE_CALIBRES`] for AP, × [`BURST_HOLE_CALIBRES`] otherwise; without a
/// calibre [`HOLE_DIAMETER_SHARE`] × 2 `MinRadius`. 8.8 cm AP 0.006 m², HE 0.055 m²;
/// 20 mm AP 0.0003 m²; 5-inch AP 0.013 m².
pub fn hole_diameter(calibre: Option<f64>, ammo: AmmoKind, damage: &AmmoDamage) -> f64 {
    match calibre {
        Some(c) if ammo == AmmoKind::ArmourPiercing => SOLID_HOLE_CALIBRES * c,
        Some(c) => BURST_HOLE_CALIBRES * c,
        None => HOLE_DIAMETER_SHARE * 2.0 * damage.min_radius,
    }
}
/// Dispersion of aircraft guns against surface targets as a multiple of a steady mount's.
/// *Guess* (a few per cent of strafing rounds hit a boat).
pub const AIRCRAFT_GUN_SPREAD: f64 = 10.0;
/// Chance per hit on a surfaced boat's tower to wound a man on deck (bridge, guns) at the
/// reference effect 5 (20 mm), scaled with the effect up to [`WOUND_CHANCE_MAX`]. *Guess.*
pub const WOUND_CHANCE: f64 = 0.15;
/// Largest chance of a wound per tower hit. *Guess* (most splinters miss the few men on
/// the bridge).
pub const WOUND_CHANCE_MAX: f64 = 0.5;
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
    /// Rounds ready at the first mount: left in its clip (a one-round clip: the round in the
    /// breech), 0 while a clip loads.
    pub clip: u32,
    /// Loading of the first mount's next round or clip, 0..1 (1 = loaded).
    pub loaded: f32,
}

impl Mount {
    /// (rounds ready, loading 0..1) for the gun page.
    fn load_state(&self) -> (u32, f32) {
        if self.cooldown <= 0.0 {
            return (self.in_clip, 1.0);
        }
        let interval = self.gun.round_interval.max(1e-3);
        // Within a clip the wait is at most one round interval; longer is a reload.
        let reloading = self.cooldown > interval + 1e-6;
        let total = if !reloading {
            interval
        } else if self.gun.clip <= 1 {
            self.gun.reload.max(interval)
        } else {
            interval + self.gun.reload
        };
        let loaded = (1.0 - self.cooldown / total.max(1e-3)).clamp(0.0, 1.0) as f32;
        (if reloading { 0 } else { self.in_clip }, loaded)
    }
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
            let (clip, loaded) = mounts.first().map_or((0, 0.0), |m| m.load_state());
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
                clip,
                loaded,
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
    if state.guns.library.is_none() {
        state.guns.ai = AiGunnery::load(vfs);
    }
    let lib = state
        .guns
        .library
        .get_or_insert_with(|| Arc::new(GunLibrary::load(vfs)))
        .clone();
    // One fit per class and loadout (units of a class share their files).
    type FitKey = (String, Option<String>);
    let mut fits: std::collections::HashMap<FitKey, Vec<Arc<GunParams>>> =
        std::collections::HashMap::new();
    let mut storms: std::collections::HashMap<String, Option<StormLimit>> =
        std::collections::HashMap::new();
    for &id in ids {
        if !matches!(
            state.units[id.index()].kind,
            UnitKind::Ship | UnitKind::Submarine | UnitKind::Aircraft
        ) {
            continue;
        }
        let model = state.class_of(id).model.clone();
        let model = &model;
        let loadout = state.units[id.index()].loadout.clone();
        let guns = fits
            .entry((model.clone(), loadout.clone()))
            .or_insert_with(|| lib.unit_guns(vfs, model, date, loadout.as_deref()))
            .clone();
        state.guns.set_mounts(id, guns);
        if state.units[id.index()].kind == UnitKind::Submarine {
            let storm = *storms
                .entry(model.clone())
                .or_insert_with(|| manning::load_storm_limit(vfs, model));
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.storm = storm;
            }
        }
        // The player's guns are stocked from `Basic.cfg` ([`stock`]).
        if state.units[id.index()].player && state.units[id.index()].kind == UnitKind::Submarine {
            stock::stock_player(vfs, state, id, date);
        }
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
            // Above the boat's storm limit the crew will not man the guns (one cutoff, no
            // gradual penalty; the owner, 2026-12-12, from play); men already at the guns
            // stay ([`usable`]).
            let rough = manned && guns_too_rough(state, id);
            if rough {
                tracing::debug!(?id, ?station, "too rough to man the guns");
            }
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                let was = r.manned[station.index()];
                r.manned[station.index()] = manned && surfaced && (!rough || was);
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
                for m in r.mounts.iter_mut().filter(|m| m.station == station) {
                    let has = m
                        .gun
                        .ammo
                        .iter()
                        .zip(&m.ammo)
                        .any(|(a, &n)| a.kind == ammo && n > 0);
                    if has {
                        m.change_ammo(ammo);
                    }
                }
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

/// Whether a station can fire now: alive, a boat surfaced, manned, no dive waiting. The
/// sea limit applies when the guns are manned ([`guns_too_rough`]): a crew at the guns
/// stays and fires (the owner, 2026-12-12, from play: crews are not washed off).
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
            SubmarineParams::surfaced(&state.bodies[id.index()]) && manned(state, id, station)
        }
        UnitKind::Ship => manned(state, id, station),
        UnitKind::Aircraft => true,
        UnitKind::Torpedo => false,
    }
}

fn horizontal(d: DVec3) -> f64 {
    (d.x * d.x + d.z * d.z).sqrt()
}

/// How far an AI unit's surface guns reach a boat (m): the longest of its surface mounts'
/// ranges, each capped at `Sim.cfg [AI Cannons] Max fire range`; `None` without a surface
/// gun (`ai::alarm`: an armed merchant that sees a surfaced boat within it is alerted).
pub fn surface_reach(state: &SimState, id: UnitId) -> Option<f64> {
    let cap = state.guns.ai.cannons.max_fire_range;
    state
        .guns
        .mounts(id)
        .iter()
        .filter(|m| m.gun.role == GunRole::Surface && m.gun.fires())
        .map(|m| cap.min(m.gun.table.max_range().max(m.gun.max_range)))
        .reduce(f64::max)
}

/// A boat counts as a gun target while surfaced.
pub(crate) fn surfaced_boat(state: &SimState, t: UnitId) -> bool {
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
    // A merchant holds fire until it is attacked (`ai::alarm`).
    if !player_side
        && kind == UnitKind::Ship
        && matches!(&state.class_of(id).params, ClassParams::Ship(p) if p.is_merchant())
        && !state.ai.alerted(id)
    {
        return None;
    }
    let ai = &state.guns.ai;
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
            (Box::new(|t| surfaced_boat(state, t)), ai.aa.max_fire_range)
        }
        (GunRole::Surface, true) => (
            Box::new(|t| state.units[t.index()].kind == UnitKind::Ship),
            DECK_OPEN_FIRE,
        ),
        (GunRole::Surface, false) => (
            Box::new(|t| surfaced_boat(state, t)),
            ai.cannons.max_fire_range,
        ),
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
    // Release dives whose deck is clear (after the loop below: men who cannot get below,
    // the wounded and the dead, are left on deck rather than holding the boat up).
    let mut released = Vec::new();
    for i in 0..state.guns.rows.len() {
        if let Some((until, _)) = &state.guns.rows[i].clearing
            && tick.0 >= until.0
        {
            let (_, cmds) = state.guns.rows[i].clearing.take().expect("clearing");
            let unit = UnitId(i as u32);
            released.extend(cmds.into_iter().map(|command| Order { unit, command }));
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
    orders.extend(released);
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
        // A dived boat has no men at the guns, however she went under (a dive order waits
        // for the deck to clear, [`defer_dives`]; flooding or a forced dive does not): the
        // guns must be manned again after surfacing.
        if state.units[i].kind == UnitKind::Submarine
            && !SubmarineParams::surfaced(&state.bodies[i])
        {
            state.guns.rows[i].manned = [false; 2];
        }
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

/// Where along the hull (m forward of midships) a round on the line of fire `los` (unit,
/// horizontal), passing `lateral` m from the target's centre across it (`perp`), strikes
/// first: the part of the hull (length `l`, beam `b`; the tower's span only for a round
/// above a boat's casing) whose outline it crosses, nearest the gun. Broadside this is
/// the point the round passes; bow-on (or stern-on) the near end.
#[allow(clippy::too_many_arguments)]
fn first_struck(
    fwd: DVec3,
    right: DVec3,
    los: DVec3,
    perp: DVec3,
    lateral: f64,
    l: f64,
    b: f64,
    tower: bool,
) -> f64 {
    let (lo, hi) = if tower {
        (-TOWER_HALF, TOWER_HALF)
    } else {
        (-0.5 * l, 0.5 * l)
    };
    let k = fwd.dot(perp);
    let half = 0.5 * b * right.dot(perp).abs() + 0.5;
    let (mut a, mut z) = if k.abs() < 1e-6 {
        (lo, hi)
    } else {
        let (p, q) = ((lateral - half) / k, (lateral + half) / k);
        (p.min(q).max(lo), p.max(q).min(hi))
    };
    if a > z {
        // The aspect test said hit but the outline is just missed: the nearer end.
        let mid = 0.5 * (a + z);
        a = mid.clamp(lo, hi);
        z = a;
    }
    // The round travels along `los`: the first point is the one with the smallest
    // projection on it.
    if fwd.dot(los) > 0.0 { a } else { z }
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
    // A slot without a shell link fires nothing (the mods' props: directors, range
    // finders, torpedo tubes carry rounds but no shell; [`GunParams::fires`]).
    let slot = |k: AmmoKind| {
        m.gun
            .ammo
            .iter()
            .position(|a| a.kind == k && a.shell.is_some())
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
    // A round of another kind than the one in the breech (the ordered kind ran out, or
    // the first round after an order): one reload cycle first.
    let kind = m.gun.ammo[slot].kind;
    if m.loaded_kind.is_some_and(|k| k != kind) {
        state.guns.rows[i].mounts[mi].change_ammo(kind);
        return false;
    }
    let m = &state.guns.rows[i].mounts[mi];
    let gun = m.gun.clone();
    let shell = gun.ammo[slot].shell.clone();
    let damage = shell.as_ref().map_or(AmmoDamage::SMALL, |s| s.damage);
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
    // AI guns (ships; not the player's, not aircraft) lay by the data's AI gunnery.
    let row_player = state.guns.rows[i].player || state.units[i].player;
    let ai_class = (!row_player && state.units[i].kind == UnitKind::Ship)
        .then(|| *state.guns.ai.class(gun.role));
    let ai_draws: [f64; 2] =
        std::array::from_fn(|k| unit_random(state.seed, tick, id, 0x6F_0000 + salt * 4 + k as u64));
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
        let lateral = match ai_class {
            // A bearing error up to the data's angle (uniform), scaled by the crew's
            // rating, plus the sea's share of the dispersion.
            Some(c) => {
                let skill = state.asw.rows.get(i).map_or(0.7, |r| r.skill.0);
                let angle = (c.max_error_deg * skill_error_factor(skill)).to_radians();
                (2.0 * ai_draws[0] - 1.0) * angle.tan() * range
                    + normal(rnd(2), rnd(3)) * range * ballistics::SEA_ANGULAR_SIGMA * sea.max(0.0)
            }
            None => normal(rnd(2), rnd(3)) * sigma.lateral,
        };
        let m = &mut state.guns.rows[i].mounts[mi];
        let along = m.bias + normal(rnd(0), rnd(1)) * sigma.along;
        m.bias *= 0.5;
        // AI guns on a surfaced boat lay on its tower with an error in elevation.
        let z = match ai_class {
            Some(_) if target_kind == UnitKind::Submarine => {
                let skill = state.asw.rows.get(i).map_or(0.7, |r| r.skill.0);
                BOAT_AIM_HEIGHT
                    + along * traj.descent.tan()
                    + normal(rnd(4), rnd(5))
                        * AI_ELEVATION_ERROR
                        * skill_error_factor(skill)
                        * range
            }
            _ => AIM_HEIGHT + along * traj.descent.tan(),
        };
        let hull = state.damage.hull(t);
        let (l, b) = state.class_of(t).length_beam();
        let aspect = (crate::air::flight::bearing(origin, future) - tb.heading)
            .sin()
            .abs();
        let half_width = 0.5 * (l * aspect + b * (1.0 - aspect));
        let top = match target_kind {
            UnitKind::Submarine => {
                if lateral.abs() <= TOWER_HALF.min(half_width) {
                    // The tower's top, from the boat's model (`SubmarineParams::tower_height`).
                    match &state.class_of(t).params {
                        ClassParams::Submarine(p) => p.tower_height(),
                        _ => crate::physics::params::TOWER_HEIGHT,
                    }
                } else {
                    BOAT_DECK
                }
            }
            _ => hull.map_or(5.0, |h| SHIP_TARGET_HEIGHT * h.height),
        };
        let point = future + perp * lateral + DVec3::Y * z;
        // Rounds from an aircraft come down steeply: one short of the hull is in the water.
        // Fused rounds (HE, AA) burst on the water short of the hull (*guess*); only solid
        // shot (AP, star) runs on to strike it under water.
        let lowest = if state.units[i].kind == UnitKind::Aircraft
            || matches!(kind, AmmoKind::HighExplosive | AmmoKind::AntiAircraft)
        {
            0.0
        } else {
            -UNDERWATER_HIT
        };
        if lateral.abs() <= half_width && z >= lowest && z <= top {
            let fwd = tb.forward();
            let right = DVec3::new(tb.heading.cos(), 0.0, tb.heading.sin());
            let tower = target_kind == UnitKind::Submarine && z > BOAT_DECK;
            let along_hull = first_struck(fwd, right, los, perp, lateral, l, b, tower);
            let across = (point - future).dot(right).clamp(-0.5 * b, 0.5 * b);
            let local = DVec3::new(along_hull, z, across);
            let point = future + fwd * along_hull + right * across + DVec3::Y * z;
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
    m.loaded_kind = Some(kind);
    m.in_clip = m.in_clip.saturating_sub(1);
    if m.in_clip == 0 {
        m.in_clip = m.gun.clip.max(1);
        let own = if m.gun.clip <= 1 {
            m.gun.reload.max(m.gun.round_interval)
        } else {
            m.gun.round_interval + m.gun.reload
        };
        // AI crews pause up to the data's longest wait between rounds (bursts).
        let wait = ai_class.map_or(own, |c| {
            own + ai_draws[1] * (c.max_fire_wait - own).max(0.0)
        });
        m.cooldown += wait;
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
                let calibre = state
                    .guns
                    .mounts(s.shooter)
                    .get(usize::from(s.mount))
                    .and_then(|m| m.gun.calibre());
                let d = hole_diameter(calibre, s.ammo, &s.damage);
                let area = std::f64::consts::PI * d * d / 4.0;
                crate::damage::shell_hit(state, t, point, charge, area, events);
                wound_crew(state, t, point, s.effect, k as u64);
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

/// A hit on a surfaced boat may wound a man where it strikes: on the tower the bridge
/// watch and the flak crews, on the casing the deck-gun crew, through the pressure hull
/// (below [`crate::damage::SHELL_WATERLINE_BAND`]) the men in that compartment.
fn wound_crew(state: &mut SimState, t: UnitId, point: DVec3, effect: f64, salt: u64) {
    if state.units[t.index()].kind != UnitKind::Submarine
        || !SubmarineParams::surfaced(&state.bodies[t.index()])
    {
        return;
    }
    let places: Vec<Compartment> = if point.y > BOAT_DECK {
        vec![Compartment::Bridge, Compartment::Flak]
    } else if point.y >= crate::damage::SHELL_WATERLINE_BAND {
        vec![Compartment::DeckGun]
    } else if effect < state.damage.hull_armour(t) {
        // Short of the hull's armour: nobody inside is hurt.
        Vec::new()
    } else {
        crate::damage::boat_compartment(state, t, point)
            .and_then(crate::damage::equipment::location_of_hull)
            .into_iter()
            .collect()
    };
    let tick = state.tick;
    let seed = state.seed;
    let Some(crew) = state.crew.get_mut(t) else {
        return;
    };
    let chance = (WOUND_CHANCE * effect / 5.0).min(WOUND_CHANCE_MAX);
    if unit_random(seed, tick, t, 0x6D_0000 + salt) >= chance {
        return;
    }
    let men: Vec<u16> = places
        .into_iter()
        .flat_map(|c| crew.members_in(c))
        .collect();
    if men.is_empty() {
        return;
    }
    let pick = (unit_random(seed, tick, t, 0x6E_0000 + salt) * men.len() as f64) as usize;
    let _ = crew.wound(men[pick.min(men.len() - 1)], WOUND_DAMAGE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{HullDims, KNOT, Propulsion, ShipParams};
    use crate::state::{Side, UnitClass};
    use crate::{Body, Order, step};

    fn class(params: ClassParams) -> UnitClass {
        UnitClass {
            name: "unit".into(),
            model: String::new(),
            params,
        }
    }

    /// The player's boat (deck gun and one flak gun) with a merchant 1.5 km north, the
    /// boat's reference point `depth` m under the sea.
    fn world(depth: f64) -> (SimState, UnitId, UnitId) {
        let mut state = SimState::new(3);
        let hull = HullDims {
            length: 67.1,
            beam: 6.2,
            draught: 4.8,
        };
        let b = state.add_class(class(ClassParams::Submarine(SubmarineParams {
            ship: ShipParams {
                hull,
                mass: 761.0e3,
                propulsion: Propulsion {
                    max_speed: 17.0 * KNOT,
                    ..Propulsion::default()
                },
                ..ShipParams::default()
            },
            submerged_mass: 865.0e3,
            ..SubmarineParams::default()
        })));
        let s = state.add_class(class(ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 78.3,
                beam: 10.6,
                draught: 6.8,
            },
            mass: 2.325e6,
            unit_type: 102,
            ..ShipParams::default()
        })));
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            b,
            true,
            Body {
                position: DVec3::new(0.0, -depth, 0.0),
                ..Body::default()
            },
        );
        let ship = state.spawn(
            "ship",
            UnitKind::Ship,
            Side::Allies,
            s,
            false,
            Body {
                position: DVec3::new(0.0, 0.0, -1500.0),
                ..Body::default()
            },
        );
        state.guns.set_mounts(
            boat,
            vec![
                Arc::new(GunParams::stand_in_deck_gun()),
                Arc::new(GunParams::stand_in_flak()),
            ],
        );
        (state, boat, ship)
    }

    fn man_and_fire(state: &mut SimState, boat: UnitId, ship: UnitId, events: &mut Vec<SimEvent>) {
        let mut orders = Vec::new();
        for station in [GunStation::Deck, GunStation::Flak] {
            for c in [
                GunCommand::Man {
                    station,
                    manned: true,
                },
                GunCommand::Target {
                    station,
                    target: Some(ship),
                },
                GunCommand::Mode {
                    station,
                    mode: FireMode::FireAtWill,
                },
            ] {
                orders.push(Order {
                    unit: boat,
                    command: Command::Guns(c),
                });
            }
        }
        step(state, &orders, events);
    }

    fn fired(events: &[SimEvent]) -> usize {
        events
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::GunFired { .. }))
            .count()
    }

    /// Holds the boat at `depth` for `seconds` (no physics order keeps her there).
    fn hold(state: &mut SimState, boat: UnitId, depth: f64, seconds: f64, ev: &mut Vec<SimEvent>) {
        for _ in 0..(seconds / DT).round() as u64 {
            state.bodies[boat.index()].position.y = -depth;
            step(state, &[], ev);
        }
    }

    #[test]
    fn submerged_guns_cannot_be_manned_aimed_or_fired() {
        // At periscope depth (and just awash, the casing under) nothing is manned, laid
        // or fired, whatever the scripted orders.
        for depth in [1.0, 7.5] {
            let (mut state, boat, ship) = world(depth);
            let mut events = Vec::new();
            man_and_fire(&mut state, boat, ship, &mut events);
            hold(&mut state, boat, depth, 60.0, &mut events);
            assert_eq!(fired(&events), 0, "{depth} m");
            let row = &state.guns.rows[boat.index()];
            assert_eq!(row.manned, [false; 2], "{depth} m");
            assert!(row.mounts.iter().all(|m| m.target.is_none()), "{depth} m");
            assert!(
                station_views(&state, boat)
                    .iter()
                    .all(|v| !v.ready && !v.firing),
                "{depth} m"
            );
        }
    }

    #[test]
    fn a_mount_without_a_shell_never_fires() {
        // The mods' directors and range finders: rounds in the magazine, no shell link.
        let (mut state, boat, ship) = world(0.0);
        let mut prop = GunParams::stand_in_deck_gun();
        for slot in &mut prop.ammo {
            slot.shell = None;
            slot.amount = 1000;
        }
        let prop = Arc::new(prop);
        state.guns.set_mounts(boat, vec![prop.clone()]);
        state.guns.set_mounts(ship, vec![prop]);
        assert_eq!(surface_reach(&state, ship), None);
        let mut events = Vec::new();
        man_and_fire(&mut state, boat, ship, &mut events);
        hold(&mut state, boat, 0.0, 30.0, &mut events);
        assert_eq!(fired(&events), 0);
    }

    #[test]
    fn surfaced_guns_fire_and_a_dive_sends_the_crews_below() {
        let (mut state, boat, ship) = world(0.0);
        let mut events = Vec::new();
        man_and_fire(&mut state, boat, ship, &mut events);
        hold(&mut state, boat, 0.0, 60.0, &mut events);
        assert!(fired(&events) > 0, "surfaced: the deck gun fires");
        // Pushed under without a dive order (no deck clearing): the men are gone at once
        // and stay gone when she comes up again.
        hold(&mut state, boat, 3.0, 1.0, &mut events);
        events.clear();
        hold(&mut state, boat, 3.0, 30.0, &mut events);
        assert_eq!(fired(&events), 0, "under: no rounds");
        hold(&mut state, boat, 0.0, 60.0, &mut events);
        assert_eq!(
            fired(&events),
            0,
            "surfaced again: the guns wait to be manned"
        );
        assert_eq!(state.guns.rows[boat.index()].manned, [false; 2]);
    }
}
