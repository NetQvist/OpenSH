//! Guns (owner: guns): the boat's deck gun and flak, ships' guns, aircraft guns; orders,
//! target choice, rate of fire, ballistics with time of flight and dispersion, hits into
//! the damage model (shells: small holes) and into aircraft. Model, numbers and sources:
//! `documentation/simulation/guns.md`, "Guns".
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
pub mod fitted;
pub mod manning;
mod save;
pub mod stock;

use std::sync::Arc;

use glam::DVec3;
use opensh_core::angle::horizontal;
use opensh_vfs::Vfs;

pub use data::{AmmoDamage, AmmoKind, GunLibrary, GunParams, GunRole};
pub use manning::{StormLimit, deck_too_rough, guns_too_rough, storm_limit};

use crate::command::{Command, Order};
use crate::crew::{Compartment, CrewCommand, System};
use crate::damage::REFERENCE_CHARGE;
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
/// its rounds over: 1 − skill (green 0.8, veteran 0.2, elite dead on; the owner,
/// 2026-12-13).
pub fn skill_error_factor(skill: f64) -> f64 {
    1.0 - skill.clamp(0.0, 1.0)
}

/// Share of the data's `Max fire wait` an AI crew of `skill` ([`crate::asw::Skill`]) pauses at
/// most before a volley: 1.2 − skill (green 1.0, then 0.8, 0.6, 0.4, elite 0.2; the owner,
/// 2026-12-13).
pub fn skill_pause_factor(skill: f64) -> f64 {
    1.2 - skill.clamp(0.0, 1.0)
}

/// A volley is never more than this many rounds, however many the ready-use load holds; a
/// long flak magazine fires in bursts of it with the crew's pause between (the owner,
/// 2026-12-13: "about 10 shots").
pub const VOLLEY_MAX: u32 = 10;

/// A mount at or below this health is badly damaged: it fires what is in its ready-use
/// load and falls silent, reloading no more (the owner, 2026-12-13; the threshold is the
/// equipment's "not working" level, `damage`'s 30 %).
pub const MOUNT_DISABLED: f64 = 0.3;

/// Chance that a shell striking a ship's hull hits one of its gun mounts (*guess*: the
/// mounts are a small share of the hull's side).
pub const MOUNT_HIT_CHANCE: f64 = 0.15;

/// Charge (damage-model units) that wrecks a ship's gun mount (*guess*: about two 4-inch
/// HE hits, the hull's `REFERENCE_CHARGE` 2000 being one torpedo).
pub const MOUNT_HIT_POINTS: f64 = 500.0;

/// The health of a unit's mount 0..1: a boat's deck gun or flak takes the lowest health of
/// its station's equipment (`damage` items located at the deck gun or the flak), other
/// units the mount's own ([`Mount::health`]).
pub fn mount_health(state: &SimState, id: UnitId, mi: usize) -> f64 {
    let Some(m) = state.guns.mounts(id).get(mi) else {
        return 1.0;
    };
    if state.units[id.index()].kind != UnitKind::Submarine {
        return m.health;
    }
    let c = m.station.compartment();
    state
        .damage
        .equipment(id)
        .iter()
        .filter(|e| e.location == c)
        .map(|e| state.damage.equipment_health(id, e.slot))
        .fold(1.0, f64::min)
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
/// Range at which the player's flak opens fire on aircraft at will (m). *Guess* (20 mm
/// effective about 2 km). AI ships' flak opens fire at `[AI AA guns] Max fire range`
/// instead (the owner, 2026-12-13, `notes/observed/combat/flak.md`).
pub const FLAK_OPEN_FIRE: f64 = 2500.0;
/// Laying time on a new target, on top of training the mount (s). *Guess.*
pub const LAY_TIME: f64 = 5.0;
/// First-round range error as a share of the range (σ; the range estimated by eye or
/// rangefinder), halved by each round's fall of shot. *Guess.*
pub const RANGE_ESTIMATE_ERROR: f64 = 0.05;
/// Height above the waterline aimed at (m; gunners aimed at the waterline). *Guess.*
pub const AIM_HEIGHT: f64 = 0.5;
/// Error in elevation of an AI gun's laying (σ, radians, × the crew factor
/// [`skill_error_factor`]): the vertical spread at the target is this × the range (about
/// 1.4 m at 900 m). *Guess* (a layer's error of about a mil); the range error alone gives
/// almost none on a flat trajectory.
pub const AI_ELEVATION_ERROR: f64 = 0.0015;

/// The skill of the default `CrewRating` 3 ([`crate::asw::Skill::from_rating`]): the crew the fitted
/// [`AI_ELEVATION_ERROR`] is for (the rating scales it in proportion to
/// [`skill_error_factor`]: green 4 ×, elite none).
pub const DEFAULT_SKILL: f64 = 0.8;
/// Hits down to this depth below the waterline count (m): the low end of the spread
/// strikes at or just below the waterline, a round falling well short splashes (the
/// owner, 2026-12-13). *Guess* (was 1 m, unsupported).
pub const UNDERWATER_HIT: f64 = 0.2;
/// Height of a boat's casing above the waterline (m; *historical*: VIIC deck 1.3 m).
pub const BOAT_DECK: f64 = 1.3;
/// Half length of the tower seen from the side (m). *Guess.*
pub const TOWER_HALF: f64 = 4.0;
/// Half the tower's width seen from ahead (m). *Guess.*
pub const TOWER_BEAM_HALF: f64 = 1.0;

/// Where a gunner lays on a surfaced boat for one volley (the owner, 2026-12-13): a
/// random point on the part of her above the water, the conning tower with its platforms
/// (2 × [`TOWER_HALF`] long, from the casing at [`BOAT_DECK`] to `tower_height`) or the
/// deck casing and the strip of upper hull (her `length`, from the waterline to the
/// casing), each by its area seen from the side. `u`, `v`, `w` uniform in 0..1. Returns
/// the point's place along the hull (m forward of midships) and its height above the
/// waterline (m).
pub fn silhouette_aim(length: f64, tower_height: f64, u: f64, v: f64, w: f64) -> (f64, f64) {
    let rise = (tower_height - BOAT_DECK).max(0.0);
    let hull = length * BOAT_DECK;
    let tower = 2.0 * TOWER_HALF * rise;
    if u * (hull + tower) < tower {
        ((2.0 * v - 1.0) * TOWER_HALF, BOAT_DECK + w * rise)
    } else {
        ((2.0 * v - 1.0) * 0.5 * length, w * BOAT_DECK)
    }
}

/// Half the span across the line of fire that the tower covers (m); `k` is the boat's
/// heading vector dotted with the unit vector across the line of fire (1 broadside, 0
/// bow-on).
pub fn tower_half_span(k: f64) -> f64 {
    TOWER_HALF * k.abs() + TOWER_BEAM_HALF
}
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
    /// The range set by hand (m).
    pub range: Option<f64>,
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
                range: row.laid[s.index()],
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
        // Ships' searchlights come from the same `.eqp` (`L` mounts).
        crate::searchlight::fit_unit(vfs, state, id, model, date, loadout.as_deref());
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

/// How far an AI unit's surface guns reach a boat (m): `Sim.cfg [AI Cannons] Max fire
/// range`, the AI's open-fire distance, whatever the guns' own rated range (the owner,
/// 2026-12-13, `notes/observed/combat/flak.md`); `None` without a surface gun that fires
/// (`ai::alarm`: an armed merchant that sees a surfaced boat within it is alerted).
pub fn surface_reach(state: &SimState, id: UnitId) -> Option<f64> {
    state
        .guns
        .mounts(id)
        .iter()
        .any(|m| m.gun.role == GunRole::Surface && m.gun.fires())
        .then_some(state.guns.ai.cannons.max_fire_range)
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
            // Aircraft first; AI ships' light guns also at a surfaced boat when there is no
            // aircraft. AI ships' flak has one open-fire distance for both, `[AI AA guns]
            // Max fire range` (the owner, 2026-12-13).
            let open = if !player_side && kind == UnitKind::Ship {
                ai.aa.max_fire_range
            } else {
                FLAK_OPEN_FIRE
            };
            let air: Vec<UnitId> = candidates
                .iter()
                .copied()
                .filter(|t| state.units[t.index()].kind == UnitKind::Aircraft)
                .filter(|t| (state.bodies[t.index()].position - me).length() <= open)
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
    // The AI's open-fire distance is its only limit (the owner, 2026-12-13: the weapon's
    // rated range does not hold it back); the player's guns open fire within their reach.
    let range = if player_side {
        range.min(m.gun.table.max_range().max(m.gun.max_range))
    } else {
        range
    };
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

/// Clears the deck for dive orders of boats with gun crews on deck: the guns stop at once
/// and the crews go below. A crash dive waits [`DECK_CLEAR`] / [`FLAK_CLEAR`] /
/// [`BOTH_CLEAR`] seconds for them, then is given; an ordinary depth order goes on at once
/// (the owner, 2026-12-13). Runs before the orders are applied.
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
        // An ordinary dive does not wait: the crews leave their posts as the vents open (the
        // owner, 2026-12-13, `notes/observed/handling/dive-sequence.md`); a crash dive waits for them.
        let ordinary = !matches!(o.command, Command::CrashDive);
        let until = Tick(tick.0 + (wait / DT).round() as u64);
        let row = &mut state.guns.rows[i];
        if !ordinary {
            row.clearing = Some((until, vec![o.command]));
        }
        row.manned = [false; 2];
        for m in &mut row.mounts {
            m.target = None;
        }
        if !ordinary {
            orders.remove(k);
        }
        if state.crew.get(o.unit).is_some() {
            for s in [GunStation::Deck, GunStation::Flak] {
                let _ = crate::crew::apply_command(
                    state,
                    o.unit,
                    CrewCommand::ToQuarters(s.compartment()),
                );
            }
        }
        if ordinary {
            k += 1;
            continue;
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
                // No unit to engage: a land site, if ordered or in reach firing at will.
                let site = choose_site(state, id, &state.guns.rows[i].mounts[mi]);
                if site.is_none() {
                    state.guns.rows[i].mounts[mi].site = None;
                }
                if let Some(si) = site
                    && engage_site(state, id, mi, si, sea, events)
                    && Some(id) == player
                {
                    firing_player[station.index()] = true;
                }
                continue;
            };
            state.guns.rows[i].mounts[mi].site = None;
            let body = state.bodies[i];
            let tb = state.bodies[t.index()];
            let bearing = crate::air::flight::bearing(body.position, tb.position);
            let relative = (bearing - body.heading).rem_euclid(std::f64::consts::TAU);
            let crew = crate::crew::efficiency(state, id, station.system()).max(0.0);
            let disabled = mount_health(state, id, mi) <= MOUNT_DISABLED;
            let m = &mut state.guns.rows[i].mounts[mi];
            if m.in_clip == 0 {
                // Spent while badly damaged: silent until repaired, then a reload.
                if disabled {
                    continue;
                }
                reload_mount(m, false, 0.0);
            }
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
                let u = unit_random(state.seed, tick, id, Stream::GunLayX.salt() + mi as u64);
                let v = unit_random(state.seed, tick, id, Stream::GunLayY.salt() + mi as u64);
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
    pick_slot(
        state,
        id,
        m,
        state.units[t.index()].kind == UnitKind::Aircraft,
    )
}

/// The ammunition slot a mount uses against an aircraft (`air`) or a surface target.
fn pick_slot(state: &SimState, id: UnitId, m: &Mount, air: bool) -> Option<usize> {
    let chosen = state.guns.rows[id.index()].ammo[m.station.index()];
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
    if m.in_clip == 0 {
        return false;
    }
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
    let draws: [f64; 8] = std::array::from_fn(|k| {
        unit_random(
            state.seed,
            tick,
            id,
            Stream::GunShot.salt() + salt * 8 + k as u64,
        )
    });
    let rnd = |k: usize| draws[k];
    // AI guns (ships; not the player's, not aircraft) lay by the data's AI gunnery.
    let row_player = state.guns.rows[i].player || state.units[i].player;
    let ai_class = (!row_player && state.units[i].kind == UnitKind::Ship)
        .then(|| *state.guns.ai.class(gun.role));
    let ai_skill = crate::asw::crew_skill(state, id);
    let badly_damaged = mount_health(state, id, mi) <= MOUNT_DISABLED;
    let ai_draws: [f64; 2] = std::array::from_fn(|k| {
        unit_random(
            state.seed,
            tick,
            id,
            Stream::GunAi.salt() + salt * 4 + k as u64,
        )
    });
    let target_kind = state.units[t.index()].kind;
    let tv = if target_kind == UnitKind::Aircraft {
        tb.forward() * tb.speed + DVec3::Y * tb.vertical_speed
    } else {
        tb.forward() * tb.speed
    };
    let (outcome, end, time) = if target_kind == UnitKind::Aircraft {
        let d = tb.position - origin;
        let dist = d.length();
        if ai_class.is_none() && dist > gun.max_range.max(gun.table.max_range()) {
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
        let target_range = horizontal(tb.position - origin);
        // AI guns fire beyond their reach too (their open-fire distance is the only limit):
        // laid at the longest range, the round falls short.
        let Some((traj, beyond)) = gun.table.at(target_range).map(|t| (t, 0.0)).or_else(|| {
            let max = gun.table.max_range();
            ai_class
                .and_then(|_| gun.table.at(max))
                .map(|t| (t, target_range - max))
        }) else {
            return false;
        };
        let range = traj.range;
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
                let skill = crate::asw::crew_skill(state, id);
                let angle = (c.max_error_deg * skill_error_factor(skill)).to_radians();
                (2.0 * ai_draws[0] - 1.0) * angle.tan() * range
                    + normal(rnd(2), rnd(3)) * range * ballistics::SEA_ANGULAR_SIGMA * sea.max(0.0)
            }
            None => normal(rnd(2), rnd(3)) * sigma.lateral,
        };
        let (l, b) = state.class_of(t).length_beam();
        let fwd = tb.forward();
        let tower_height = match &state.class_of(t).params {
            ClassParams::Submarine(p) => p.tower_height(),
            _ => crate::physics::params::TOWER_HEIGHT,
        };
        // AI guns on a surfaced boat lay on a random point of what she shows above the
        // water, a new one each volley (the owner, 2026-12-13); the rounds scatter round it.
        let boat_aim = match ai_class {
            Some(_) if target_kind == UnitKind::Submarine => {
                let volley = state.guns.rows[i].mounts[mi].volleys;
                let v = |k: u64| {
                    unit_random(
                        state.seed,
                        Tick(u64::from(volley)),
                        id,
                        Stream::BoatAimPoint.salt() + mi as u64 * 4 + k,
                    )
                };
                Some(silhouette_aim(l, tower_height, v(0), v(1), v(2)))
            }
            _ => None,
        };
        let lateral = lateral + boat_aim.map_or(0.0, |(a, _)| a * fwd.dot(perp));
        // A range set by hand: the round falls where it is laid, whatever the target's range.
        let by_hand = state.guns.rows[i].laid[GunStation::of(gun.role).index()]
            .map_or(0.0, |l| l - target_range);
        let m = &mut state.guns.rows[i].mounts[mi];
        let along = if by_hand != 0.0 {
            by_hand + normal(rnd(0), rnd(1)) * sigma.along
        } else {
            m.bias + normal(rnd(0), rnd(1)) * sigma.along
        };
        m.bias *= 0.5;
        // ... with an error in elevation.
        let z = match boat_aim {
            Some((_, height)) => {
                let skill = crate::asw::crew_skill(state, id);
                height
                    + along * traj.descent.tan()
                    + normal(rnd(4), rnd(5)) * AI_ELEVATION_ERROR * skill_error_factor(skill)
                        / skill_error_factor(DEFAULT_SKILL)
                        * range
            }
            _ => AIM_HEIGHT + along * traj.descent.tan(),
        };
        let hull = state.damage.hull(t);
        let aspect = (crate::air::flight::bearing(origin, future) - tb.heading)
            .sin()
            .abs();
        let half_width = 0.5 * (l * aspect + b * (1.0 - aspect));
        let top = match target_kind {
            UnitKind::Submarine => {
                if lateral.abs() <= tower_half_span(fwd.dot(perp)).min(half_width) {
                    // The tower's top, from the boat's model (`SubmarineParams::tower_height`).
                    tower_height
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
        if beyond <= 0.0 && lateral.abs() <= half_width && z >= lowest && z <= top {
            let right = DVec3::new(tb.heading.cos(), 0.0, tb.heading.sin());
            let tower = target_kind == UnitKind::Submarine && z > BOAT_DECK;
            let along_hull = first_struck(fwd, right, los, perp, lateral, l, b, tower);
            let across = (point - future).dot(right).clamp(-0.5 * b, 0.5 * b);
            let local = DVec3::new(along_hull, z, across);
            let point = future + fwd * along_hull + right * across + DVec3::Y * z;
            (ShellOutcome::Hull { local }, point, time)
        } else {
            // Short or over: where it meets the water (out of reach: at the gun's longest
            // range).
            let water = if beyond > 0.0 {
                DVec3::new(origin.x, 0.0, origin.z) + los * (range + along) + perp * lateral
            } else {
                future + perp * lateral + los * (along - z / traj.descent.tan().max(1e-3))
            };
            (ShellOutcome::Water, DVec3::new(water.x, 0.0, water.z), time)
        }
    };
    let effect = damage.min_effect + (damage.max_effect - damage.min_effect) * rnd(7);
    let m = &mut state.guns.rows[i].mounts[mi];
    m.ammo[slot] -= 1;
    m.fired += 1;
    m.loaded_kind = Some(kind);
    // AI crews wait a random moment before each volley, up to the data's `Max fire wait`
    // scaled by their rating (the owner, 2026-12-13); the player's crews and aircraft fire
    // when ready.
    let pause = ai_class.map_or(0.0, |c| {
        ai_draws[1] * c.max_fire_wait * skill_pause_factor(ai_skill)
    });
    after_round(m, pause, badly_damaged);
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

/// The land site mount `m` of `id` engages when it has no unit target (`land`): the
/// station's ordered site, else, firing at will, the nearest hostile site in reach. Only
/// the player's side and surface guns (the deck gun; the owner's request, 2026-12-13); a
/// site must be in action, hostile, within the gun's range and the visibility.
fn choose_site(state: &SimState, id: UnitId, m: &Mount) -> Option<u32> {
    let row = &state.guns.rows[id.index()];
    let player_side = row.player || state.units[id.index()].player;
    if !player_side || m.gun.role == GunRole::AntiAircraft || state.land.sites.is_empty() {
        return None;
    }
    let me = state.bodies[id.index()].position;
    let side = state.units[id.index()].side;
    let reach = m
        .gun
        .max_range
        .min(m.gun.table.max_range())
        .min(state.sensors.environment.visibility.max(0.0));
    let ok = |s: &crate::land::LandSite| {
        s.in_action() && hostile(side, s.side) && horizontal(s.position - me) <= reach
    };
    let st = m.station.index();
    if let Some(si) = row.site[st] {
        return state
            .land
            .sites
            .get(si as usize)
            .filter(|s| ok(s))
            .map(|_| si);
    }
    if row.mode[st] != FireMode::FireAtWill || row.ordered[st].is_some() {
        return None;
    }
    state
        .land
        .sites
        .iter()
        .enumerate()
        .filter(|(_, s)| ok(s))
        .min_by(|a, b| horizontal(a.1.position - me).total_cmp(&horizontal(b.1.position - me)))
        .map(|(i, _)| i as u32)
}

/// Lays mount `mi` of `id` on land site `si` and fires its rounds that are due; true if it
/// is laid on the site (firing or about to).
fn engage_site(
    state: &mut SimState,
    id: UnitId,
    mi: usize,
    si: u32,
    sea: f64,
    events: &mut Vec<SimEvent>,
) -> bool {
    let tick = state.tick;
    let i = id.index();
    let station = state.guns.rows[i].mounts[mi].station;
    let body = state.bodies[i];
    let at = state.land.sites[si as usize].position;
    let bearing = crate::air::flight::bearing(body.position, at);
    let relative = (bearing - body.heading).rem_euclid(std::f64::consts::TAU);
    let crew = crate::crew::efficiency(state, id, station.system()).max(0.0);
    let disabled = mount_health(state, id, mi) <= MOUNT_DISABLED;
    let m = &mut state.guns.rows[i].mounts[mi];
    if m.in_clip == 0 {
        if disabled {
            return false;
        }
        reload_mount(m, false, 0.0);
    }
    if !in_arc(&m.gun, relative.to_degrees()) {
        m.site = None;
        return false;
    }
    if m.site != Some(si) {
        let slew = crate::air::flight::angle_to(m.train, relative)
            .abs()
            .to_degrees()
            / m.gun.traverse_speed.max(1.0);
        m.laid_at = Tick(tick.0 + ((slew + LAY_TIME) / DT).round() as u64);
        m.site = Some(si);
        let u = unit_random(state.seed, tick, id, Stream::ShoreLayX.salt() + mi as u64);
        let v = unit_random(state.seed, tick, id, Stream::ShoreLayY.salt() + mi as u64);
        m.bias = normal(u, v) * RANGE_ESTIMATE_ERROR * horizontal(at - body.position);
    }
    m.train = relative;
    if tick.0 < m.laid_at.0 {
        return true;
    }
    m.cooldown -= DT * crew.max(0.25);
    let mut shots = 0;
    while state.guns.rows[i].mounts[mi].cooldown <= 0.0 && shots < 8 {
        shots += 1;
        if !fire_at_site(state, id, mi, si, sea, crew, events) {
            break;
        }
    }
    true
}

/// Fires one round of mount `mi` at land site `si`: laid on the site's position (or at the
/// range set by hand), with the player's gunnery's dispersion ([`dispersion`]) and range
/// bias; it strikes the site when it falls on the footprint widened by the round's
/// full-damage radius (`land::site_at`). False if it cannot fire (no ammunition, out of
/// range).
#[allow(clippy::too_many_arguments)]
fn fire_at_site(
    state: &mut SimState,
    id: UnitId,
    mi: usize,
    si: u32,
    sea: f64,
    crew: f64,
    events: &mut Vec<SimEvent>,
) -> bool {
    let tick = state.tick;
    let i = id.index();
    let m = &state.guns.rows[i].mounts[mi];
    if m.in_clip == 0 {
        return false;
    }
    let Some(slot) = pick_slot(state, id, m, false) else {
        return false;
    };
    let kind = m.gun.ammo[slot].kind;
    if m.loaded_kind.is_some_and(|k| k != kind) {
        state.guns.rows[i].mounts[mi].change_ammo(kind);
        return false;
    }
    let gun = m.gun.clone();
    let damage = gun.ammo[slot]
        .shell
        .as_ref()
        .map_or(AmmoDamage::SMALL, |s| s.damage);
    let body = state.bodies[i];
    let origin = body.position + DVec3::Y * MUZZLE_HEIGHT;
    let site = state.land.sites[si as usize].position;
    let target_range = horizontal(site - origin);
    let Some(traj) = gun.table.at(target_range) else {
        return false;
    };
    let salt = u64::from(m.fired) * 16 + mi as u64;
    let rnd: [f64; 7] = std::array::from_fn(|k| {
        unit_random(
            state.seed,
            tick,
            id,
            Stream::ShoreShot.salt() + salt * 8 + k as u64,
        )
    });
    let los = {
        let d = site - origin;
        DVec3::new(d.x, 0.0, d.z).normalize_or_zero()
    };
    let perp = DVec3::new(-los.z, 0.0, los.x);
    let sigma = dispersion(traj.range, sea, 0.0, traj.time, crew);
    let by_hand =
        state.guns.rows[i].laid[GunStation::of(gun.role).index()].map(|l| l - target_range);
    let m = &mut state.guns.rows[i].mounts[mi];
    let along = by_hand.unwrap_or(m.bias) + normal(rnd[0], rnd[1]) * sigma.along;
    m.bias *= 0.5;
    let lateral = normal(rnd[2], rnd[3]) * sigma.lateral;
    let end = site + los * along + perp * lateral;
    let hit = crate::land::site_at(state, end, damage.min_radius) == Some(si as usize);
    let effect = damage.min_effect + (damage.max_effect - damage.min_effect) * rnd[4];
    let badly_damaged = mount_health(state, id, mi) <= MOUNT_DISABLED;
    let m = &mut state.guns.rows[i].mounts[mi];
    m.ammo[slot] -= 1;
    m.fired += 1;
    m.loaded_kind = Some(kind);
    after_round(m, 0.0, badly_damaged);
    let impact = Tick(tick.0 + (traj.time / DT).round().max(1.0) as u64);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::GunFired {
            unit: id,
            mount: mi as u8,
            position: origin,
            target: None,
            time: traj.time,
        },
    });
    state.guns.shells.push(Shell {
        shooter: id,
        mount: mi as u8,
        target: None,
        ammo: kind,
        origin,
        end,
        fired: tick,
        impact,
        outcome: ShellOutcome::Site { site: si, hit },
        damage,
        effect,
    });
    true
}

/// A hull hit on a ship may strike one of its gun mounts ([`MOUNT_HIT_CHANCE`], the mount
/// drawn at random), which loses `charge / MOUNT_HIT_POINTS` of its health.
fn hit_mount(state: &mut SimState, t: UnitId, charge: f64, salt: u64) {
    if state.units[t.index()].kind != UnitKind::Ship {
        return;
    }
    let n = state.guns.mounts(t).len();
    if n == 0 {
        return;
    }
    let tick = state.tick;
    let seed = state.seed;
    if unit_random(seed, tick, t, Stream::MountHit.salt() + salt) >= MOUNT_HIT_CHANCE {
        return;
    }
    let k = ((unit_random(seed, tick, t, Stream::MountHitPick.salt() + salt) * n as f64) as usize)
        .min(n - 1);
    if let Some(row) = state.guns.rows.get_mut(t.index()) {
        let m = &mut row.mounts[k];
        m.health = (m.health - charge / MOUNT_HIT_POINTS).max(0.0);
    }
}

/// The mount's schedule after a round: the next round of the volley after the gun's round
/// time; after a volley of [`VOLLEY_MAX`] rounds (a long magazine) the round time plus the
/// crew's `pause`; with the ready-use load spent the reload plus the `pause`
/// ([`reload_mount`]; a `disabled` mount stays silent).
fn after_round(m: &mut Mount, pause: f64, disabled: bool) {
    m.in_clip = m.in_clip.saturating_sub(1);
    m.volley_left = m.volley_left.saturating_sub(1);
    if m.in_clip == 0 || m.volley_left == 0 {
        m.volleys = m.volleys.wrapping_add(1);
    }
    if m.in_clip == 0 {
        reload_mount(m, disabled, pause);
    } else if m.volley_left == 0 {
        m.volley_left = m.in_clip.min(VOLLEY_MAX);
        m.cooldown += m.gun.round_interval + pause;
    } else {
        m.cooldown += m.gun.round_interval;
    }
}

/// Starts the reload of a mount whose ready-use load is spent: the gun's own reload time
/// (a one-round clip: its round time) plus the crew's `pause`. A badly damaged mount
/// (`disabled`) stays empty and silent.
fn reload_mount(m: &mut Mount, disabled: bool, pause: f64) {
    if disabled {
        m.in_clip = 0;
        m.volley_left = 0;
        return;
    }
    let own = if m.gun.clip <= 1 {
        m.gun.reload.max(m.gun.round_interval)
    } else {
        m.gun.round_interval + m.gun.reload
    };
    m.in_clip = m.gun.clip.max(1);
    m.volley_left = m.in_clip.min(VOLLEY_MAX);
    m.cooldown = m.cooldown.max(0.0) + own + pause;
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
                crate::damage::shell_hit(
                    state,
                    t,
                    point,
                    charge,
                    s.damage.penetration,
                    area,
                    events,
                );
                wound_crew(state, t, point, s.effect, s.damage.penetration, k as u64);
                hit_mount(state, t, charge, k as u64);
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
            (ShellOutcome::Site { site, hit: true }, _) => crate::land::shell_on_site(
                state,
                site as usize,
                s.shooter,
                s.end,
                s.effect,
                &s.damage,
                events,
            ),
            // On the ground beside the site: a burst where it falls.
            (ShellOutcome::Site { hit: false, .. }, _) => events.push(SimEvent {
                tick,
                kind: SimEventKind::ShellBurst {
                    position: s.end,
                    air: false,
                },
            }),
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
fn wound_crew(
    state: &mut SimState,
    t: UnitId,
    point: DVec3,
    effect: f64,
    penetration: f64,
    salt: u64,
) {
    if state.units[t.index()].kind != UnitKind::Submarine
        || !SubmarineParams::surfaced(&state.bodies[t.index()])
    {
        return;
    }
    let places: Vec<Compartment> = if point.y > BOAT_DECK {
        vec![Compartment::Bridge, Compartment::Flak]
    } else if point.y >= crate::damage::SHELL_WATERLINE_BAND {
        vec![Compartment::DeckGun]
    } else if state.damage.hull_share(t, penetration) <= 0.0 {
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
    if unit_random(seed, tick, t, Stream::Wound.salt() + salt) >= chance {
        return;
    }
    let men: Vec<u16> = places
        .into_iter()
        .flat_map(|c| crew.members_in(c))
        .collect();
    if men.is_empty() {
        return;
    }
    let pick =
        (unit_random(seed, tick, t, Stream::WoundPick.salt() + salt) * men.len() as f64) as usize;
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

    /// The surfaced boat at the origin, an AI escort `north` m north of it with `gun`, and an
    /// enemy patrol aircraft; the escort has had 20 s to see both. Returns (state, escort,
    /// boat, plane).
    fn escort_scene(north: f64, gun: GunParams) -> (SimState, UnitId, UnitId, UnitId) {
        let (mut state, boat, ship) = world(0.0);
        state.bodies[ship.index()].position = DVec3::new(0.0, 0.0, -80_000.0);
        let e = state.add_class(class(ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 100.0,
                beam: 10.0,
                draught: 3.5,
            },
            mass: 1.8e6,
            unit_type: 4,
            ..ShipParams::default()
        })));
        let escort = state.spawn(
            "escort",
            UnitKind::Ship,
            Side::Allies,
            e,
            false,
            Body {
                position: DVec3::new(0.0, 0.0, -north),
                ..Body::default()
            },
        );
        let p = state.add_class(UnitClass {
            name: "plane".into(),
            model: String::new(),
            params: ClassParams::Aircraft(crate::air::AircraftParams::stand_in_patrol()),
        });
        let plane = state.spawn(
            "plane",
            UnitKind::Aircraft,
            Side::Axis,
            p,
            false,
            Body {
                position: DVec3::new(500.0, 300.0, -north),
                speed: 60.0,
                ..Body::default()
            },
        );
        state.guns.set_mounts(escort, vec![Arc::new(gun)]);
        let mut events = Vec::new();
        for _ in 0..(20.0 / DT) as u64 {
            state.bodies[plane.index()].position = DVec3::new(500.0, 300.0, -north);
            state.bodies[escort.index()].position = DVec3::new(0.0, 0.0, -north);
            state.bodies[boat.index()].position = DVec3::ZERO;
            step(&mut state, &[], &mut events);
        }
        (state, escort, boat, plane)
    }

    /// The escort's flak target with the aircraft `plane_range` m from the escort.
    fn flak_target(
        state: &mut SimState,
        escort: UnitId,
        plane: UnitId,
        plane_range: f64,
    ) -> Option<UnitId> {
        let at = state.bodies[escort.index()].position;
        state.bodies[plane.index()].position = at + DVec3::new(plane_range, 300.0, 0.0);
        let m = state.guns.mounts(escort)[0].clone();
        choose_target(state, escort, &m)
    }

    #[test]
    fn ai_flak_has_one_open_fire_distance_and_ranks_aircraft_first() {
        // The owner, 2026-12-13: `[AI AA guns] Max fire range` for aircraft and a surfaced
        // boat alike, an aircraft ranks higher, the weapon's rated range does not hold the
        // gunners back. A short-ranged flak mount (800 m rated).
        let mut flak = GunParams::stand_in_flak();
        flak.max_range = 800.0;
        flak.table = ballistics::RangeTable::new(flak.muzzle_speed, 800.0, 45.0, 75.0);
        let (mut state, escort, boat, plane) = escort_scene(900.0, flak);
        assert!(
            state.sensors.holds(escort, boat),
            "the escort sees the boat"
        );
        assert!(
            state.sensors.holds(escort, plane),
            "the escort sees the aircraft"
        );
        let open = state.guns.ai.aa.max_fire_range;
        assert_eq!(open, 1000.0);
        // Aircraft within the distance first; beyond it the boat (900 m, past the rated 800).
        assert_eq!(flak_target(&mut state, escort, plane, 950.0), Some(plane));
        assert_eq!(flak_target(&mut state, escort, plane, 1500.0), Some(boat));
        // The boat beyond the distance: nothing.
        state.bodies[escort.index()].position = DVec3::new(0.0, 0.0, -1100.0);
        assert_eq!(flak_target(&mut state, escort, plane, 1500.0), None);
        // A pack's longer distance (OAE 2500 m) holds for aircraft too.
        state.guns.ai.aa.max_fire_range = 2500.0;
        assert_eq!(flak_target(&mut state, escort, plane, 2400.0), Some(plane));
        assert_eq!(flak_target(&mut state, escort, plane, 2600.0), Some(boat));
    }

    #[test]
    fn ai_main_guns_fire_beyond_their_reach_and_fall_short() {
        // Open-fire distance `[AI Cannons] Max fire range` (6000 m stock) is the only limit;
        // a gun rated for 1000 m fires at the boat 1500 m off and its rounds fall short.
        let mut gun = GunParams::stand_in_ship_gun();
        gun.max_range = 1000.0;
        gun.table = ballistics::RangeTable::new(gun.muzzle_speed, 1000.0, 30.0, 30.0);
        let (mut state, escort, boat, plane) = escort_scene(1500.0, gun);
        state.units[plane.index()].alive = false;
        assert_eq!(surface_reach(&state, escort), Some(6000.0));
        let mut events = Vec::new();
        let mut shells = Vec::new();
        for _ in 0..(60.0 / DT) as u64 {
            step(&mut state, &[], &mut events);
            for sh in &state.guns.shells {
                if sh.shooter == escort && !shells.iter().any(|s: &Shell| s.fired == sh.fired) {
                    shells.push(sh.clone());
                }
            }
        }
        assert!(!shells.is_empty(), "the escort opens fire");
        for sh in &shells {
            assert_eq!(sh.outcome, ShellOutcome::Water);
            assert!(horizontal(sh.end - sh.origin) < 1300.0, "{:?}", sh.end);
        }
        assert!(state.damage.integrity(boat) >= 1.0 - 1e-9);
    }

    #[test]
    fn crew_rating_scales_the_pause_and_the_spread() {
        // The owner's table (2026-12-13): rating → skill, spread share, pause share.
        for (rating, skill, spread, pause) in [
            (0, 0.2, 0.8, 1.0),
            (1, 0.4, 0.6, 0.8),
            (2, 0.6, 0.4, 0.6),
            (3, 0.8, 0.2, 0.4),
            (4, 1.0, 0.0, 0.2),
        ] {
            let s = crate::asw::Skill::from_rating(rating).0;
            assert!((s - skill).abs() < 1e-9, "rating {rating}: skill {s}");
            assert!(
                (skill_error_factor(s) - spread).abs() < 1e-9,
                "rating {rating}: spread"
            );
            assert!(
                (skill_pause_factor(s) - pause).abs() < 1e-9,
                "rating {rating}: pause"
            );
        }
        assert!((crate::asw::Skill::default().0 - DEFAULT_SKILL).abs() < 1e-9);
        // A unit takes its rating; without one, the default.
        let (mut state, escort, _boat, _plane) =
            escort_scene(900.0, GunParams::stand_in_ship_gun());
        assert!((crate::asw::crew_skill(&state, escort) - 0.8).abs() < 1e-9);
        crate::asw::set_crew_rating(&mut state, escort, 0);
        assert!((crate::asw::crew_skill(&state, escort) - 0.2).abs() < 1e-9);
    }

    #[test]
    fn aim_points_cover_the_silhouette_by_area() {
        // A VIIC-sized boat: 67 m × 1.3 m of hull and casing, 8 m × 3.5 m of tower.
        let (mut tower, mut n) = (0, 0);
        for a in 0..20 {
            for b in 0..5 {
                let (u, v, w) = (f64::from(a) / 20.0 + 0.025, f64::from(b) / 5.0, 0.5);
                let (along, height) = silhouette_aim(67.0, 4.8, u, v, w);
                n += 1;
                if height > BOAT_DECK {
                    tower += 1;
                    assert!(along.abs() <= TOWER_HALF && height <= 4.8);
                } else {
                    assert!(along.abs() <= 33.5 && height >= 0.0);
                }
            }
        }
        // The tower is 28 of 115 m² seen from the side: about a quarter of the points.
        let share = f64::from(tower) / f64::from(n);
        assert!((0.2..=0.3).contains(&share), "{share}");
    }

    #[test]
    fn volleys_of_at_most_ten_then_reload() {
        // A 20 mm with a 60-round magazine, 0.1 s a round, 2 s reload: six volleys of ten,
        // a pause after each, the reload after the last.
        let mut gun = GunParams::stand_in_flak();
        gun.clip = 60;
        gun.round_interval = 0.1;
        gun.reload = 2.0;
        let mut m = Mount::new(Arc::new(gun));
        let mut waits = Vec::new();
        for _ in 0..60 {
            let before = m.cooldown;
            after_round(&mut m, 3.0, false);
            waits.push(m.cooldown - before);
        }
        let pauses: Vec<usize> = (0..60).filter(|&k| waits[k] > 0.15).collect();
        assert_eq!(pauses, [9, 19, 29, 39, 49, 59]);
        assert!((waits[9] - 3.1).abs() < 1e-9, "a volley's pause");
        assert!(
            (waits[59] - (0.1 + 2.0 + 3.0)).abs() < 1e-9,
            "reload and pause"
        );
        assert_eq!(m.in_clip, 60);
        // A twin 4-inch (clip 2, 1 s, reload 3 s): both rounds, then the reload.
        let mut gun = GunParams::stand_in_ship_gun();
        gun.clip = 2;
        gun.round_interval = 1.0;
        gun.reload = 3.0;
        let mut m = Mount::new(Arc::new(gun));
        after_round(&mut m, 0.0, false);
        assert!((m.cooldown - 1.0).abs() < 1e-9);
        after_round(&mut m, 0.0, false);
        assert!((m.cooldown - 5.0).abs() < 1e-9);
    }

    #[test]
    fn a_badly_damaged_mount_fires_its_load_and_falls_silent() {
        let mut gun = GunParams::stand_in_flak();
        gun.clip = 4;
        let mut m = Mount::new(Arc::new(gun));
        for _ in 0..4 {
            after_round(&mut m, 0.0, true);
        }
        assert_eq!(m.in_clip, 0, "no reload");
        // In a fight: an escort's damaged 4-inch fires the round in its breech, then no more.
        let (mut state, escort, _boat, plane) = escort_scene(900.0, GunParams::stand_in_ship_gun());
        state.units[plane.index()].alive = false;
        state.guns.rows[escort.index()].mounts[0].health = 0.2;
        let mut events = Vec::new();
        for _ in 0..(60.0 / DT) as u64 {
            step(&mut state, &[], &mut events);
        }
        assert_eq!(fired(&events), 1);
        // Repaired, it reloads and fires again.
        state.guns.rows[escort.index()].mounts[0].health = 1.0;
        events.clear();
        for _ in 0..(60.0 / DT) as u64 {
            step(&mut state, &[], &mut events);
        }
        assert!(fired(&events) > 1);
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
