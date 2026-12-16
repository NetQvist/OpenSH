//! Guns (owner: guns): the boat's deck gun and flak, ships' guns, aircraft guns; orders,
//! target choice, rate of fire, ballistics with time of flight and dispersion, hits into
//! the damage model (shells: small holes) and into aircraft. Model, numbers and sources:
//! `documentation/simulation/guns.md`, "Guns".
//!
//! Every unit carries the mounts its data fits ([`equip`]): boats and ships from their
//! `.eqp` links into the gun library, aircraft from their own `.sim`. AI units fire at
//! will; the player's boat holds fire until ordered ([`GunCommand`]). A boat's guns work
//! only surfaced, manned (crew compartments deck gun / flak) and below the rough-sea limit;
//! nothing holds a dive: the crews go below when she goes under (`crew`).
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
mod constants;
pub mod crew_ai;
pub mod data;
mod firing;
pub mod fitted;
mod hand;
pub mod manning;
mod save;
mod shells;
mod sites;
pub mod stock;
mod targeting;

use std::sync::Arc;

use glam::DVec3;
use opensh_core::angle::horizontal;
use opensh_vfs::Vfs;

pub use data::{AmmoDamage, AmmoKind, GunLibrary, GunParams, GunRole};
pub use manning::{StormLimit, deck_too_rough, guns_too_rough, storm_limit};

pub use constants::*;
pub use crew_ai::CrewGunnery;
pub use firing::*;
pub use hand::{GunLay, MountPose, TRIGGER_HOLD, train_towards};
use shells::*;
pub(crate) use shells::{ShellScratch, wound_crew};
use sites::*;
pub use targeting::*;

use crate::command::{Command, Order};
use crate::crew::{Compartment, CrewCommand, System};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::SubmarineParams;
use crate::rng::{Stream, unit_random};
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
    /// Set (or clear) a land site (`land`, index into `LandState::sites`) as the station's
    /// target; a unit target clears it and it clears the unit target.
    TargetSite {
        /// Which station.
        station: GunStation,
        /// The site to engage.
        site: Option<u32>,
    },
    /// Hold fire or fire at will.
    Mode {
        /// Which station.
        station: GunStation,
        /// The discipline.
        mode: FireMode,
    },
    /// Lay the station's guns at this range (m, the gun page's range dial), or back to
    /// the crew's own estimate (`None`).
    Range {
        /// Which station.
        station: GunStation,
        /// The range set by hand.
        range: Option<f64>,
    },
    /// Fire at will only within this range (m): the watch officer's "short / medium / long
    /// range" orders (a value of the manual's ladder [`DECK_ENGAGE_RANGES`] /
    /// [`FLAK_ENGAGE_RANGES`] is its band, the data's `CrewAI.cfg` range,
    /// [`CrewGunnery::engage_range`]); `None`: back to the station's default open-fire range
    /// ([`CrewGunnery`]'s selection ranges).
    Engage {
        /// Which station.
        station: GunStation,
        /// The engagement range.
        range: Option<f64>,
    },
    /// Where the deck gun's crew aims on a ship (the watch officer's "aim for ..." orders).
    Aim {
        /// Which station.
        station: GunStation,
        /// The aim point.
        aim: AimPoint,
    },
    /// Which aircraft the flak crews take first (the watch officer's flak orders).
    AirTargets {
        /// The priority.
        priority: AirPriority,
    },
    /// Choose the ammunition.
    Ammo {
        /// Which station.
        station: GunStation,
        /// The kind (ignored if the magazine has none).
        ammo: AmmoKind,
    },
    /// The player lays one of the station's mounts himself (`Some`, the gun station's hand
    /// laying, [`hand`]): its crew stops choosing targets and firing; `None` gives it back
    /// to the crew.
    Lay {
        /// Which station.
        station: GunStation,
        /// Where the player lays it.
        lay: Option<GunLay>,
    },
    /// The player pulls the trigger of the mount he lays (held for [`TRIGGER_HOLD`]; the
    /// data's `Fire_gun`). Nothing without [`GunCommand::Lay`].
    Fire {
        /// Which station.
        station: GunStation,
    },
}

/// Where the deck gun's crew aims on a ship (*our choice*, [`aim_height`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AimPoint {
    /// The hull ([`AIM_HEIGHT`] above the waterline).
    #[default]
    Hull,
    /// The waterline.
    Waterline,
    /// The command deck (the bridge and superstructure).
    CommandDeck,
    /// The weapons: the hull, with a better chance to strike a gun mount.
    Weapons,
}

/// Which aircraft the flak crews take first (*our choice*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AirPriority {
    /// The nearest.
    #[default]
    Any,
    /// Fighters first.
    Fighters,
    /// Bombers first.
    Bombers,
    /// Those closing on the boat first.
    Closing,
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
    /// Rounds left in the clip (0: empty, waiting for a reload a badly damaged mount does
    /// not make, [`MOUNT_DISABLED`]).
    in_clip: u32,
    /// Rounds left in the current volley (at most [`VOLLEY_MAX`]).
    volley_left: u32,
    /// Health of a ship's or aircraft's mount 0..1 (shell hits, [`mount_health`]; a boat's
    /// stations take their equipment's health instead).
    pub health: f64,
    /// Seconds to the next round.
    cooldown: f64,
    /// Current target.
    target: Option<UnitId>,
    /// Current land-site target (`land`; with no unit target).
    site: Option<u32>,
    /// Laid on the target from this tick on.
    laid_at: Tick,
    /// Current training (rad, relative to the bow).
    train: f64,
    /// Range-estimate error still in the fall of shot (m; halved per round).
    bias: f64,
    /// Rounds fired in total.
    pub fired: u32,
    /// Volleys finished (a new aim point on a surfaced boat each, [`silhouette_aim`]).
    volleys: u32,
    /// Volleys finished at the current target (an AI gun's ranging, [`ranging_factor`]).
    ranged: u32,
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
            volley_left: gun.clip.clamp(1, VOLLEY_MAX),
            health: 1.0,
            cooldown: 0.0,
            target: None,
            site: None,
            laid_at: Tick(0),
            train: 0.0,
            bias: 0.0,
            fired: 0,
            volleys: 0,
            ranged: 0,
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
    /// of the new kind (the observer, 2026-12-12, from play); nothing if it is already that
    /// kind or nothing is loaded yet.
    fn change_ammo(&mut self, kind: AmmoKind) {
        match self.loaded_kind {
            Some(k) if k != kind => {
                self.cooldown = self.cooldown.max(0.0) + self.reload_cycle();
                self.in_clip = self.gun.clip.max(1);
                self.volley_left = self.gun.clip.clamp(1, VOLLEY_MAX);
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

    /// The land site the mount is laid on or laying for.
    pub fn site(&self) -> Option<u32> {
        self.site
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
    /// Falls at a land site (`land`): on it (`hit`) or on the ground beside it.
    Site {
        /// Index of the site.
        site: u32,
        /// Strikes the site.
        hit: bool,
    },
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
    /// A land site ordered as the station's target (`land`).
    site: [Option<u32>; 2],
    ammo: [Option<AmmoKind>; 2],
    /// The range the player set by hand per station (m; not saved).
    laid: [Option<f64>; 2],
    /// The engagement range the officer's orders set per station (m; not saved, like `laid`).
    engage: [Option<f64>; 2],
    /// The deck gun's aim point on ships (not saved).
    aim: [AimPoint; 2],
    /// The flak's air-target priority (not saved).
    air: AirPriority,
    /// Manned flags of a unit without a crew model (the player's boat in tests).
    manned: [bool; 2],
    /// The player's hand on a mount of the station ([`hand`]; not saved).
    hand: [Option<hand::Hand>; 2],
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
    /// The boat's crews' range rules (`CrewAI.cfg`; stock values until [`equip`] reads
    /// the data).
    pub crew: CrewGunnery,
}

/// One class of AI guns (`Sim.cfg` `[AI Cannons]` or `[AI AA guns]`; *data*,
/// `notes/content/rules/sim.md`).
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

/// Share of the data's `Max error angle` an AI crew of `skill` ([`crate::asw::Skill`]) scatters
/// its rounds over: 1 − skill (green 0.8, veteran 0.2, elite dead on; the observer,
/// 2026-12-13).
pub fn skill_error_factor(skill: f64) -> f64 {
    1.0 - skill.clamp(0.0, 1.0)
}

/// Share of the data's `Max fire wait` an AI crew of `skill` ([`crate::asw::Skill`]) pauses at
/// most before a volley: 1.2 − skill (green 1.0, then 0.8, 0.6, 0.4, elite 0.2; the observer,
/// 2026-12-13).
pub fn skill_pause_factor(skill: f64) -> f64 {
    1.2 - skill.clamp(0.0, 1.0)
}

impl GunState {
    /// Adds the row of a new unit (no mounts until [`equip`]).
    pub fn on_spawn(&mut self, _id: UnitId, _class: &UnitClass) {
        self.rows.push(Row {
            mode: [FireMode::FireAtWill; 2],
            ..Row::default()
        });
    }

    /// A unit taken out of the scenario for good (`SimState::release_unit`): its mounts
    /// (and the player's hand on one) are freed; the row's stations stay. A round of the
    /// unit still in flight takes its gun's calibre from the mount when it lands, so the
    /// mounts go once the last of them is down ([`update`] releases them then).
    pub(crate) fn release(&mut self, id: UnitId) {
        if self.shells.iter().any(|s| s.shooter == id) {
            return;
        }
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.mounts = Vec::new();
            r.hand = [None; 2];
        }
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
    /// Usable now (surfaced, manned, sea).
    pub ready: bool,
    /// Fire discipline.
    pub mode: FireMode,
    /// Ordered target.
    pub target: Option<UnitId>,
    /// Ammunition chosen.
    pub ammo: Option<AmmoKind>,
    /// The range set by hand (m).
    pub range: Option<f64>,
    /// The engagement range ordered (m); `None`: the default open-fire range.
    pub engage: Option<f64>,
    /// The aim point ordered.
    pub aim: AimPoint,
    /// The boat's flak priority (the same on both stations).
    pub air: AirPriority,
    /// Rounds left per kind over the station's mounts.
    pub rounds: Vec<(AmmoKind, u32)>,
    /// Firing now.
    pub firing: bool,
    /// Rounds ready at the first mount: left in its clip (a one-round clip: the round in the
    /// breech), 0 while a clip loads.
    pub clip: u32,
    /// Loading of the first mount's next round or clip, 0..1 (1 = loaded).
    pub loaded: f32,
    /// The station's mounts: training, elevation, limits and whether the player lays it.
    pub mounts: Vec<MountPose>,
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
                range: row.laid[s.index()],
                engage: row.engage[s.index()],
                aim: row.aim[s.index()],
                air: row.air,
                rounds,
                firing: mounts
                    .iter()
                    .any(|m| m.target.is_some() && state.tick.0 >= m.laid_at.0)
                    || row.hand[s.index()].is_some_and(|h| state.tick.0 < h.trigger.0),
                clip,
                loaded,
                mounts: hand::poses(row, s),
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
        state.guns.crew = CrewGunnery::load(vfs);
    }
    let lib = state
        .guns
        .library
        .get_or_insert_with(|| GunLibrary::shared(vfs))
        .clone();
    // One fit per class, loadout and fit date (units of a class share their files).
    type FitKey = (String, Option<String>, u32);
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
        // The mission's `CfgDate` dates an AI unit's fit (`UnitInfo::fit_date`).
        let fit_date = state.fit_date(id, date);
        let guns = fits
            .entry((model.clone(), loadout.clone(), fit_date))
            .or_insert_with(|| lib.unit_guns(vfs, model, fit_date, loadout.as_deref()))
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
        // Ships' searchlights come from the same `.eqp` (`L` mounts).
        crate::searchlight::fit_unit(vfs, state, id, model, fit_date, loadout.as_deref());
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
            // gradual penalty; the observer, 2026-12-12, from play); men already at the guns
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
                if target.is_some() {
                    r.site[station.index()] = None;
                }
            }
        }
        GunCommand::TargetSite { station, site } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.site[station.index()] = site;
                if site.is_some() {
                    r.ordered[station.index()] = None;
                }
            }
        }
        GunCommand::Mode { station, mode } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.mode[station.index()] = mode;
            }
        }
        GunCommand::Range { station, range } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.laid[station.index()] = range.map(|m| m.clamp(0.0, 20_000.0));
            }
        }
        GunCommand::Engage { station, range } => {
            let crew = state.guns.crew;
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.engage[station.index()] =
                    range.map(|m| crew.engage_range(station, m).clamp(0.0, 20_000.0));
            }
        }
        GunCommand::Aim { station, aim } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.aim[station.index()] = aim;
            }
        }
        GunCommand::AirTargets { priority } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.air = priority;
            }
        }
        GunCommand::Lay { station, lay } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                let h = &mut r.hand[station.index()];
                *h = lay.map(|lay| match *h {
                    // The same mount keeps its present elevation and trigger.
                    Some(was) if was.lay.mount == lay.mount => hand::Hand { lay, ..was },
                    _ => hand::Hand {
                        lay,
                        elevation: 0.0,
                        trigger: Tick(0),
                    },
                });
            }
        }
        GunCommand::Fire { station } => {
            let until = Tick(state.tick.0 + (TRIGGER_HOLD / DT).round() as u64);
            if let Some(r) = state.guns.rows.get_mut(id.index())
                && let Some(h) = r.hand[station.index()].as_mut()
            {
                h.trigger = until;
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

#[cfg(test)]
mod tests;
