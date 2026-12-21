//! Hull integrity, flooding and sinking (owner: damage). Model, numbers and what is a guess:
//! `documentation/simulation/damage.md`, section "Damage".
//!
//! Surface ships ([`ship`]): one hull per unit, split lengthwise into watertight compartments
//! whose length, permeability and freeboard follow the cargo kind. Explosions (this tick's
//! `TorpedoHit`/`Explosion` events) do structural damage against the hull's hit points and
//! open holes in the compartments they reach below the waterline; the sea comes in with
//! Torricelli's law, spreads over leaking bulkheads and deck openings, the pumps fight it,
//! and the posture (sinkage, trim, list against the effective GM) follows the water. The ship
//! is lost by founder, plunge, capsize or break, whichever the physics reaches first, and
//! this module then drives the wreck's motion through `bodies`. A ship whose data marks out
//! her buoyant spaces (`Zones.cfg` `Flotability` and the hull's `.zon` boxes,
//! [`flotation`]) takes her water by those zones instead of by holes: each zone a blast
//! wrecks under the sea fills at its own rate, holds its share of the reserve buoyancy, and
//! the water goes into the compartments the zone spans, so the posture and the loss follow
//! as above. A ship's hit points are her `.zon` hull record's `Hit_Points` × 4 (blasts and
//! shells wear them by their effect × 4); spent from any source (blasts, shells, fire,
//! collisions, the crush of a hull settled past her `CrashDepth`), she dies at once. Shells
//! act on her zones as any explosive hit does.
//!
//! Submarines have the boat compartments of `Zones.cfg` instead (hit points, buoyancy share,
//! flooding time) with their repairable systems. Every blast on a boat (a torpedo, a depth
//! charge, a mine, a bomb, any other explosion) acts by its own damage record and the
//! distance to each room's box ([`boat_depth_charge_damage`] for the hull): it damages the
//! hull, the rooms and their systems, holes them (water comes in once the holed share
//! reaches the zone's `Critic Flotation`, at the holed share of its `FloodingTime` rate; the
//! structure repair closes the hole), and destroys a room at its hit points (it floods in
//! its flooding time). Shells, collisions and the sea floor hole the rooms they strike by
//! the same rule. A room's water is weight at its own place ([`loads`]: its `Flotability`
//! share of the boat's reserve when full), which the physics carries; the boat is lost only
//! when her hull's hit points are spent (blows, or the pressure below the crush depth,
//! which falls as the hull is damaged).
//!
//! A boat's equipment ([`equipment`]: the `[SUBMARINEn]` slots of `Basic.cfg` with their
//! `Zones.cfg` hit points) takes the damage of the compartment it sits in; damage control
//! ([`repair`]) seals leaks, repairs structure and equipment with the local crews and the
//! damage-control team, and pumps; the aggregate [`BoatSystem`] health is what physics,
//! weapons and sensors read.

mod api;
mod apply;
mod constants;
pub mod equipment;
mod flooding;
pub mod flotation;
mod hits;
pub mod keel;
mod loads;
pub mod overload;
pub mod repair;
mod row;
mod save;
mod shells;
pub mod ship;
mod sinking;

use glam::DVec3;

use crate::event::{SimEvent, SimEventKind};
use crate::rng::{Stream, unit_random};
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId};
use crate::time::{DT, Tick};

pub use equipment::{BoatEquipment, EquipmentDef};
pub use repair::{
    BoatDamageView, DamageLevel, EquipmentView, FloodLevel, LocationView, RepairState, SystemStatus,
};
pub use ship::{CargoKind, LossMode, ShipModel};

pub use api::*;
pub(crate) use apply::*;
pub use constants::*;
use flooding::*;
pub use hits::*;
pub use loads::*;
use row::*;
pub use save::HullDamage;
pub use shells::*;
pub(crate) use sinking::*;

/// A boat compartment: `Zones.cfg` zone and its place along the hull. Each boat reads its
/// set's values ([`equipment::compartment_zones`]); [`BOAT_COMPARTMENTS`] holds the stock
/// ones for boats whose data is not loaded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompartmentZone {
    /// Zone name in `Zones.cfg`.
    pub name: &'static str,
    /// Zone id (`[Zones List]` index).
    pub zone: u16,
    /// `Flotability` (its share of the buoyancy, relative).
    pub flotability: f64,
    /// `HitPoints`.
    pub hit_points: f64,
    /// `FloodingTime` (s): a destroyed compartment fills in this time; one holed to share
    /// `h` of its strength fills at `h` × that rate (`compartment_hole_inflow`).
    pub flooding_time: f64,
    /// `Critic Flotation`: the share of its strength a compartment's hole must pass
    /// before water comes in (stock 0.1–0.3, the packs 0.01–0.03).
    pub critic_flotation: f64,
}

/// The pressure-hull compartments of a Type VII/IX boat, stern first (*data*: stock
/// `Zones.cfg` values (the packs' are higher: OAE and GWX 400–450 hit points), `notes/content/rules/damage-zones.md`; the order along the hull is
/// the historical Type VIIC layout, `notes/history/uboat-performance.md`; equal lengths
/// *(guess)*).
pub const BOAT_COMPARTMENTS: [CompartmentZone; 8] = [
    CompartmentZone {
        name: "TorpedoRoomStern",
        zone: 37,
        flotability: 20.0,
        hit_points: 200.0,
        flooding_time: 120.0,
        critic_flotation: 0.1,
    },
    CompartmentZone {
        name: "ElectricEngineRoom",
        zone: 30,
        flotability: 12.0,
        hit_points: 200.0,
        flooding_time: 120.0,
        critic_flotation: 0.15,
    },
    CompartmentZone {
        name: "DieselEngineRoom",
        zone: 29,
        flotability: 20.0,
        hit_points: 200.0,
        flooding_time: 120.0,
        critic_flotation: 0.15,
    },
    CompartmentZone {
        name: "Quarters2",
        zone: 25,
        flotability: 10.0,
        hit_points: 200.0,
        flooding_time: 120.0,
        critic_flotation: 0.2,
    },
    CompartmentZone {
        name: "CommandRoom",
        zone: 32,
        flotability: 30.0,
        hit_points: 200.0,
        flooding_time: 120.0,
        critic_flotation: 0.25,
    },
    CompartmentZone {
        name: "CommunicationsRoom",
        zone: 42,
        flotability: 12.0,
        hit_points: 200.0,
        flooding_time: 120.0,
        critic_flotation: 0.3,
    },
    CompartmentZone {
        name: "Quarters1",
        zone: 24,
        flotability: 30.0,
        hit_points: 200.0,
        flooding_time: 120.0,
        critic_flotation: 0.2,
    },
    CompartmentZone {
        name: "TorpedoRoomFront",
        zone: 36,
        flotability: 30.0,
        hit_points: 200.0,
        flooding_time: 120.0,
        critic_flotation: 0.1,
    },
];

/// A zone of a boat outside the pressure hull: the tower, the deck casing or the flak
/// (`Zones.cfg` `TowerWatch` 31, `DeckGun` 43, `Flak` 44). It holds no water
/// (`Flotability` 0 and `Destructible=No` in all three sets): its damage is the structure
/// the original reports as "Watch Tower damaged" / "Forward Deck damaged", repaired by the
/// men posted there. Each boat reads its set's values ([`equipment::outer_zones`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OuterZone {
    /// Zone name in `Zones.cfg`.
    pub name: &'static str,
    /// Zone id (`[Zones List]` index).
    pub zone: u16,
    /// The crew location it is (the bridge, the deck gun, the flak).
    pub location: crate::crew::Compartment,
    /// `HitPoints`.
    pub hit_points: f64,
    /// `Armor Level` (`None`: -1, none): a round's penetration is held against it
    /// ([`equipment::Penetration::share`]).
    pub armour: Option<f64>,
}

/// The zones outside the pressure hull with the stock `Zones.cfg` values (*data*: 200 hit
/// points each; armour 15 the tower, 1 the casing and the flak;
/// `notes/content/rules/damage-zones.md`), for boats whose data is not loaded.
pub const OUTER_ZONES: [OuterZone; 3] = [
    OuterZone {
        name: "TowerWatch",
        zone: 31,
        location: crate::crew::Compartment::Bridge,
        hit_points: 200.0,
        armour: Some(15.0),
    },
    OuterZone {
        name: "DeckGun",
        zone: 43,
        location: crate::crew::Compartment::DeckGun,
        hit_points: 200.0,
        armour: Some(1.0),
    },
    OuterZone {
        name: "Flak",
        zone: 44,
        location: crate::crew::Compartment::Flak,
        hit_points: 200.0,
        armour: Some(1.0),
    },
];

/// The boat systems other modules read: each the aggregate of its equipment items
/// ([`equipment::system_of`]; health = the mean of its items' working health).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BoatSystem {
    /// Hydrophone (communications room, 200 hp).
    Hydrophone,
    /// Active sonar set (communications room, 100 hp).
    Sonar,
    /// Diesel engines (diesel room, 100 hp).
    Diesels,
    /// Electric motors (electric room, 100 hp).
    ElectricMotors,
    /// Batteries (forward quarters, 150 hp).
    Batteries,
    /// Bilge pumps (command room, 300 hp).
    Pumps,
    /// Bow planes (bow torpedo room, 100 hp).
    BowPlanes,
    /// Stern planes (stern room, 100 hp).
    SternPlanes,
    /// Rudder (stern room, 150 hp).
    Rudder,
    /// Propellers (stern room, 200 hp).
    Propellers,
    /// Bow tubes (bow torpedo room, 200 hp).
    BowTubes,
    /// Stern tube (stern room, 200 hp).
    SternTubes,
}

impl BoatSystem {
    /// Every system.
    pub const ALL: [BoatSystem; 12] = [
        BoatSystem::Hydrophone,
        BoatSystem::Sonar,
        BoatSystem::Diesels,
        BoatSystem::ElectricMotors,
        BoatSystem::Batteries,
        BoatSystem::Pumps,
        BoatSystem::BowPlanes,
        BoatSystem::SternPlanes,
        BoatSystem::Rudder,
        BoatSystem::Propellers,
        BoatSystem::BowTubes,
        BoatSystem::SternTubes,
    ];
}

/// A surface ship's flooding posture ([`DamageState::posture`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Posture {
    /// Sinkage below the intact waterline (m).
    pub sinkage: f64,
    /// Trim (rad, bow up positive).
    pub trim: f64,
    /// List (rad, starboard down positive).
    pub list: f64,
    /// Effective metacentric height, less the free surfaces (m).
    pub gm: f64,
    /// The hull girder broke.
    pub broken: bool,
}

/// One compartment as the damage screen shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompartmentView {
    /// Zone name.
    pub name: &'static str,
    /// Water in it, share of its floodable volume 0..1.
    pub flooding: f64,
    /// Damage, share of its hit points 0..1.
    pub damage: f64,
    /// Water is coming in.
    pub leaking: bool,
    /// Destroyed (flooding through the open hull).
    pub destroyed: bool,
}

/// What damage and sensors need of a hull (metres, tonnes): built from the class's
/// `physics::ShipParams` (length, beam, draught, mass, mast; the mast is estimated from
/// the length where the cfg has none); a submarine's height is its tower's
/// (`SubmarineParams::tower_height`, from the model).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullProfile {
    /// Length overall.
    pub length: f64,
    /// Beam.
    pub beam: f64,
    /// Draft (waterline to keel).
    pub draft: f64,
    /// Height of the highest point above the waterline (mast; tower for submarines).
    pub height: f64,
    /// Displacement in tonnes.
    pub displacement: f64,
}

impl HullProfile {
    /// The profile of a class; `None` for torpedoes (not damageable, not visible) and aircraft
    /// (their damage is `air`'s).
    pub fn for_class(class: &UnitClass) -> Option<HullProfile> {
        let (ship, tower) = match &class.params {
            ClassParams::Ship(p) => (p, None),
            ClassParams::Submarine(p) => (&p.ship, Some(p.tower_height())),
            ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => return None,
        };
        let h = ship.hull;
        Some(HullProfile {
            length: h.length,
            beam: h.beam,
            draft: h.draught,
            height: tower.unwrap_or_else(|| {
                ship.mast
                    .filter(|m| m.is_finite() && *m > 0.0)
                    .unwrap_or_else(|| Self::mast_estimate(h.length))
            }),
            displacement: ship.mass / 1000.0,
        })
    }

    /// Mast height estimate from the length for classes without a cfg `Mast` (stock
    /// merchants: 78 m → 20 m, 150 m → 26-29 m; a guess).
    pub fn mast_estimate(length: f64) -> f64 {
        (0.15 * length + 8.0).clamp(8.0, 45.0)
    }

    /// Freeboard estimate: deck height above the waterline (m).
    pub fn freeboard(&self) -> f64 {
        (0.45 * self.draft).max(1.5)
    }
}

/// Hull values derived once from the dimensions.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Hull {
    dims: HullProfile,
    submarine: bool,
    /// The flooding model of a surface ship.
    ship: Option<ShipModel>,
    /// Displaced volume (m³).
    volume: f64,
    /// A ship's floodable volume that sinks her (m³); a boat's reserve of buoyancy, her
    /// `.sim` submerged less surfaced displacement as sea water (m³), the reserve the
    /// physics uses: each boat room's full water is its `Flotability` share of it
    /// ([`boat_capacities`]).
    reserve: f64,
    /// Number of compartments.
    compartments: usize,
    /// Floodable volume of one compartment of a surface hull without a flooding model (m³;
    /// boats: [`boat_capacities`]).
    capacity: f64,
    /// Structural hit points: a boat's or a ship's `.zon` `Hit_Points` ×
    /// [`HULL_POINT_HIT_POINTS`] where the data has them, else the size rule.
    hit_points: f64,
    /// A ship's own hull record (`.zon`; `None` for boats and for ships without one): her
    /// crush depth and pace ([`ship_crush`]).
    record: Option<crate::physics::params::HullRecord>,
}

impl Hull {
    /// A boat hull (`ship` `None`, her reserve from the data's fallback share,
    /// [`Hull::boat`]) or a surface hull with its flooding model.
    fn new(dims: HullProfile, ship: Option<ShipModel>) -> Self {
        match ship {
            None => Self::boat(dims, None),
            Some(m) => Self::ship(dims, m, None),
        }
    }

    /// A surface hull with its flooding model and her own hull record (`None`: her hit
    /// points follow her size, [`ship_size_points`]).
    fn ship(
        dims: HullProfile,
        m: ShipModel,
        record: Option<crate::physics::params::HullRecord>,
    ) -> Self {
        let mut hull = Self::build(dims, Some(m), m.reserve(), m.compartments);
        if let Some(r) = record {
            hull.hit_points = r.hit_points * HULL_POINT_HIT_POINTS;
            hull.record = Some(r);
        }
        hull
    }

    /// A boat hull with her reserve of buoyancy `reserve` (m³: the `.sim` submerged less
    /// surfaced displacement over the sea's density); `None`: the physics' fallback share
    /// of the displacement ([`crate::physics::vertical::RESERVE_SHARE`], as
    /// `SubmarineParams::reserve` takes it for a boat whose `.sim` gives no submerged mass).
    fn boat(dims: HullProfile, reserve: Option<f64>) -> Self {
        let fallback =
            dims.displacement.max(1.0) * 1000.0 * crate::physics::vertical::RESERVE_SHARE
                / crate::physics::vertical::WATER_DENSITY;
        let reserve = reserve
            .filter(|r| r.is_finite() && *r > 0.0)
            .unwrap_or(fallback);
        Self::build(dims, None, reserve, BOAT_COMPARTMENTS.len())
    }

    fn build(
        dims: HullProfile,
        ship: Option<ShipModel>,
        reserve: f64,
        compartments: usize,
    ) -> Self {
        let submarine = ship.is_none();
        let volume = dims.displacement.max(1.0) / SEA_WATER;
        Self {
            dims,
            submarine,
            ship,
            volume,
            reserve,
            compartments,
            capacity: if submarine {
                reserve / compartments.max(1) as f64
            } else {
                volume * PERMEABILITY / compartments.max(1) as f64
            },
            hit_points: match &ship {
                None => {
                    HIT_POINTS_PER_SURFACE_SUBMARINE * dims.displacement.max(1.0).powf(2.0 / 3.0)
                }
                Some(m) => ship_size_points(m),
            },
            record: None,
        }
    }
}

/// The hit points of a ship whose data has no hull record (on the scale of
/// [`HULL_POINT_HIT_POINTS`]): 6 charge units × (tonnes)^(2/3), armoured hulls × 2, in hull
/// points by the stock torpedo's effect ([`ship_points`] with the stock scale).
fn ship_size_points(m: &ShipModel) -> f64 {
    let per_surface = if m.armoured {
        HIT_POINTS_PER_SURFACE * ARMOUR_FACTOR
    } else {
        HIT_POINTS_PER_SURFACE
    };
    ship_points(
        &EffectScale::default(),
        per_surface * m.displacement.max(1.0).powf(2.0 / 3.0),
    )
}

/// A blast's charge (damage-model units) as hull points of a ship: its effect on the
/// data's scale × [`HULL_POINT_HIT_POINTS`], the scale of a ship's `.zon` `Hit_Points` × 4
/// (one stock torpedo: 150 × 4 = 600).
pub fn ship_points(scale: &EffectScale, charge: f64) -> f64 {
    scale.effect(charge.max(0.0)) * HULL_POINT_HIT_POINTS
}

/// Phase of a lost unit's motion.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
enum Phase {
    /// Settling until the deck is awash.
    Founder,
    /// Going down.
    Plunge,
    /// At rest on (for now) a fixed depth.
    Rest,
}

/// Motion of a lost unit; deterministic from its state at the moment of loss.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Sinking {
    phase: Phase,
    since: Tick,
    y0: f64,
    pitch0: f64,
    roll0: f64,
    trim: f64,
    list: f64,
    founder_seconds: f64,
    awash_y: f64,
    rest_y: f64,
}

/// A value drawn once when the boat is set up ([`Row::crush_spread`]). Saved, yet a loaded
/// game draws again from its saved mission's start, taken as the save time
/// (twoteam/answers_round6_keeping.md DIV 8.5 (A?); `SimState::apply_load_resets`); only a
/// load in step with a running game keeps it (`crate::save::restore_in_step`).
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Drawn(Option<f64>);

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Row {
    #[serde(skip)]
    hull: Option<Hull>,
    damage: f64,
    flooded: Vec<f64>,
    inflow: Vec<f64>,
    /// Floodable volume per compartment (m³).
    capacity: Vec<f64>,
    /// Leak inflow per compartment (m³/s at the 50 m reference depth; submarines; sealed
    /// by the crew over time).
    leak: Vec<f64>,
    /// Breach inflow per compartment (m³/s at 50 m; submarines; not sealed at sea).
    breach: Vec<f64>,
    /// Shock damage per compartment (charge units; submarines).
    zone_damage: Vec<f64>,
    /// The part of `zone_damage` that opened the compartment to the sea (charge units;
    /// hits at or below the waterline, any hit submerged: [`Row::open_to_sea`]).
    hole: Vec<f64>,
    /// Compartments destroyed (submarines).
    destroyed: Vec<bool>,
    /// The boat's equipment (submarines).
    #[serde(skip)]
    equipment: Vec<EquipmentDef>,
    /// Damage per equipment item (charge units).
    item_damage: Vec<f64>,
    /// The boat's compartment zones (submarines: its set's `Zones.cfg` values, stock until
    /// loaded; empty for ships).
    #[serde(skip)]
    zones: Vec<CompartmentZone>,
    /// Items destroyed (not repairable at sea).
    item_destroyed: Vec<bool>,
    /// Last reported status per item.
    item_status: Vec<SystemStatus>,
    /// Last reported flooding level per compartment.
    flood_level: Vec<FloodLevel>,
    /// Damage control.
    repair: RepairState,
    /// The boat's depths (submarines).
    #[serde(skip)]
    depths: Option<crate::physics::Depths>,
    /// The hull's own crush values (`.zon`; submarines with them).
    #[serde(skip)]
    hull_crush: Option<crate::physics::HullCrush>,
    /// Signed share added to the hull's own crush depth: the mission's random spread of the
    /// player boat's (`Tuning::crush_depth_spread`, [`crush_spread`]); 0 otherwise. Drawn
    /// once when the boat is set up, fixed for the mission; a loaded game draws again at the
    /// save time (twoteam/diving_spec_two_team.md 8.5 (A; the load A?)); `None` until drawn.
    crush_spread: Drawn,
    /// Last crush-depth warning.
    crush_warned: Option<Tick>,
    broken: bool,
    sinking: Option<Sinking>,
    /// Holes, bulkheads and posture (surface ships).
    flood: Option<ship::Flood>,
    /// How the unit was lost (surface ships).
    loss: Option<LossMode>,
    /// The bilge pumps ran this tick (submarines).
    pumping: bool,
    /// The hull's armour × the armour factor, held against a shell's penetration (`AP`;
    /// boats with their data loaded; 0 = every hit, [`equipment::HullArmour::threshold`]).
    #[serde(skip)]
    armour: f64,
    /// The data's armour rule for the boat's equipment ([`equipment::Penetration`]).
    #[serde(skip)]
    penetration: equipment::Penetration,
    /// Boat compartments whose lowest point stands above the sea this tick (no water comes
    /// in through their holes, [`Row::hole_inflow`]); empty: all under water. Set by the
    /// flooding step, and read by the hits and the repairs before that step runs in a tick,
    /// so it is saved (a save without it loads empty).
    dry: Vec<bool>,
    /// Where each boat compartment ([`BOAT_COMPARTMENTS`] order) lies along the hull,
    /// metres forward of midships (`[aft, fore]`); `None`: the class has no such
    /// compartment (the Type II's and XXI's stern torpedo room). Equal lengths until the
    /// class's `.zon` is read ([`DamageState::set_compartment_spans`]); empty for ships.
    #[serde(skip)]
    spans: Vec<Option<[f64; 2]>>,
    /// The zones outside the pressure hull ([`OUTER_ZONES`] order; `None`: the boat has no
    /// such place, as the Type II's and XXI's deck casing; all `None` for ships).
    #[serde(skip)]
    outer: [Option<OuterZone>; 3],
    /// Damage of each outer zone (charge units, at most its hit points × [`ZONE_HP_SCALE`]).
    outer_damage: [f64; 3],
    /// Where each outer zone lies along the hull (metres forward of midships), from its
    /// `.zon` box ([`equipment::outer_spans`]); `None` without a box.
    #[serde(skip)]
    outer_spans: [Option<[f64; 2]>; 3],
    /// Share of each location's hit points (index as [`equipment::location_index`]: the eight
    /// hull compartments, tower, deck casing, flak) its structure lost since the crew was last
    /// told: the men there are hit for it (`crew::Crew::hit_by_damage`, twoteam/
    /// behaviour_spec_two_team.md 1.5 (A)). Not saved.
    #[serde(skip)]
    crew_share: [f64; 11],
}

/// Equal lengths along a hull of `length` m for the compartments a boat has (stern first;
/// `None` for the others): the layout before the class's `.zon` is read.
pub fn equal_spans(length: f64, present: &[bool; 8]) -> [Option<[f64; 2]>; 8] {
    let n = present.iter().filter(|p| **p).count().max(1) as f64;
    let seg = length / n;
    let mut k = 0.0;
    std::array::from_fn(|c| {
        present[c].then(|| {
            let lo = -length / 2.0 + k * seg;
            k += 1.0;
            [lo, lo + seg]
        })
    })
}

/// Damage table: one row per unit.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DamageState {
    rows: Vec<Row>,
    /// Keel zones and hull sections from the data ([`keel`]).
    pub keel: keel::KeelState,
    /// The data's effect scale (the torpedo's record; set with the keel zones,
    /// `keel::equip_units`).
    #[serde(skip)]
    pub scale: EffectScale,
}

/// Applies this tick's hits (from the event list: every event of this tick, also those a
/// caller queued before the step), flooding and sinking.
/// The mission's spread of `id`'s hull crush depth, a signed share: on the player's boat in a
/// data set with `Tuning::crush_depth_spread` (OAE 0.05) a uniform draw within plus or minus
/// that share, else 0 (twoteam/diving_spec_two_team.md 8.5 (A), round 4). The draw depends
/// only on the hour and minute of the mission's start, which the sky takes as UT
/// ([`clock_minute`], drawn at the boat's setup; a loaded game's at the save time, A?): two
/// starts at the same clock time give the same crush depth (round 6).
pub fn crush_spread(state: &SimState, id: UnitId) -> f64 {
    let Some(share) = state.tuning.crush_depth_spread else {
        return 0.0;
    };
    if !state.units.get(id.index()).is_some_and(|u| u.player) {
        return 0.0;
    }
    let u = unit_random(
        clock_minute(state),
        Tick(0),
        UnitId(0),
        Stream::CrushSpread.salt(),
    );
    share * (2.0 * u - 1.0)
}

/// The game clock's hour and minute now as minutes of the day: the mission's sky clock (UT,
/// which is the mission's start time as the sky takes it; twoteam/answers_round6_keeping.md
/// DIV 8.5 (A)), else the mission's elapsed time from midnight.
fn clock_minute(state: &SimState) -> u64 {
    let seconds = state.tick.seconds().max(0.0) as u64;
    match state.sensors.sky {
        Some(clock) => {
            let t = clock.time_at(seconds).to_utc();
            u64::from(t.hour) * 60 + u64::from(t.minute)
        }
        None => (seconds / 60) % (24 * 60),
    }
}

pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let mut scratch = std::mem::take(&mut state.scratch.damage);
    collect_hits(state, events, &mut scratch);
    let HitScratch { hits, damaged, .. } = &mut scratch;
    damaged.clear();
    for (k, hit) in hits.iter().enumerate() {
        // Every blast on a boat goes by its own record to her hull and rooms (`apply_hit_into`).
        if state.units[hit.unit.index()].alive {
            crate::fire::hit(state, hit.unit, hit.position, hit.charge);
        }
        apply_hit_into(state, hit, k as u64, events);
        if !damaged.contains(&hit.unit) {
            damaged.push(hit.unit);
        }
    }
    damaged.sort();
    for &unit in damaged.iter() {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::Damaged {
                unit,
                integrity: state.damage.integrity(unit),
            },
        });
    }
    state.scratch.damage = scratch;
    overload::update(state, events);
    for id in state.ids() {
        // A unit out of play (`detail`) is whole (any damage brings it into play): nothing
        // to flood or keep up.
        if state.units[id.index()].alive && !state.detail.full(id) {
            continue;
        }
        if state.units[id.index()].alive {
            boat_upkeep(state, id, events);
            ship_upkeep(state, id);
            flood(state, id, events);
            if state.units[id.index()].alive
                && state.damage.rows[id.index()]
                    .hull
                    .is_some_and(|h| h.submarine)
            {
                repair::report_flooding(state, id, events);
            }
        } else if state.damage.rows[id.index()].sinking.is_some() {
            sink_motion(state, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falloff() {
        assert_eq!(explosion_effect(2000.0, 0.0), 2000.0);
        assert_eq!(explosion_effect(2000.0, 5.0), 2000.0);
        assert!((explosion_effect(2000.0, 10.0) - 500.0).abs() < 1e-9);
        assert_eq!(explosion_effect(100.0, 100.0), 0.0);
    }

    #[test]
    fn blast_fall_is_an_inverse_square_of_the_stretched_distance() {
        // The stock charge (4.5 / 40 m; twoteam/behaviour_spec_two_team.md 6.5 (A), round 5).
        let record = crate::guns::data::AmmoDamage {
            min_effect: 170.0,
            max_effect: 230.0,
            penetration: 0.0,
            min_radius: 4.5,
            max_radius: 40.0,
        };
        let at = |d: f64| hull_blast_fall(&record, d);
        assert_eq!(at(4.0), 1.0);
        for (d, want) in [(5.0, 0.92), (8.0, 0.60), (11.0, 0.42), (20.0, 0.19)] {
            assert!((at(d) - want).abs() < 0.006, "{d} m: {}", at(d));
        }
        assert!((at(40.0) - 1.0 / 16.0).abs() < 1e-12);
        assert_eq!(at(40.1), 0.0);
    }

    #[test]
    fn a_ship_takes_her_hit_points_from_her_hull_record() {
        use crate::physics::params::HullRecord;
        let dims = HullProfile {
            length: 78.3,
            beam: 10.6,
            draft: 6.8,
            height: 20.1,
            displacement: 2325.0,
        };
        let m = ShipModel::new(&dims, 102, None);
        let record = HullRecord {
            hit_points: 300.0,
            armour: 2.0,
            crash_depth: 40.0,
            crash_speed: 1.5,
        };
        let h = Hull::ship(dims, m, Some(record));
        assert_eq!(h.hit_points, 300.0 * HULL_POINT_HIT_POINTS);
        assert_eq!(h.record, Some(record));
        // Without a record her size decides: 6 charge units per t^(2/3) in hull points.
        let h = Hull::ship(dims, m, None);
        let want = ship_points(&EffectScale::default(), 6.0 * 2325f64.powf(2.0 / 3.0));
        assert!((h.hit_points - want).abs() < 1e-9, "{}", h.hit_points);
        // One stock torpedo: 150 × 4 hull points.
        let torpedo = ship_points(&EffectScale::default(), REFERENCE_CHARGE);
        assert!((torpedo - 600.0).abs() < 1e-9);
    }

    #[test]
    fn a_hull_record_reads_its_values_and_defaults() {
        use crate::physics::params::HullRecord;
        let values = |k: &str| match k {
            "Hit_Points" => Some(450.0),
            "ArmorLevel" => Some(0.0),
            "CrashDepth" => Some(-3.0),
            _ => None,
        };
        let r = HullRecord::from_values(values);
        assert_eq!(r.hit_points, 450.0);
        assert_eq!(r.armour, 0.0);
        // A negative depth and a missing speed take the defaults.
        assert_eq!(r.crash_depth, 300.0);
        assert_eq!(r.crash_speed, 1.0);
        let r = HullRecord::from_values(|_| None);
        assert_eq!(r, HullRecord::DEFAULT);
        assert_eq!(HullRecord::from_values(|_| Some(0.0)).hit_points, 120.0);
    }

    #[test]
    fn crush_depth_shrinks_with_the_hit_points() {
        // 10 m plus the share of the rest; a 10 m hull or less by the share alone.
        assert_eq!(crush_limit(300.0, 1.0), 300.0);
        assert_eq!(crush_limit(300.0, 0.5), 155.0);
        assert_eq!(crush_limit(300.0, 0.0), 10.0);
        assert_eq!(crush_limit(8.0, 0.5), 4.0);
        assert_eq!(crush_limit(10.0, 1.0), 10.0);
        // Wear starts at 0.7 of it and grows without a cap.
        assert_eq!(crush_wear(1.0, 300.0, 210.0), 0.0);
        assert_eq!(crush_wear(1.0, 300.0, 150.0), 0.0);
        assert!((crush_wear(1.0, 300.0, 300.0) - 1.0).abs() < 1e-12);
        assert!((crush_wear(2.0, 300.0, 255.0) - 1.0).abs() < 1e-12);
        assert!((crush_wear(1.0, 300.0, 390.0) - 2.0).abs() < 1e-12);
        assert_eq!(crush_wear(1.0, 0.0, 5.0), 0.0);
    }

    #[test]
    fn a_zone_crushes_past_four_fifths_of_its_depth() {
        // 18 m at full strength: from 14.4 m, a whole zone's hit points (200) per crash
        // speed of 200 at 18 m.
        assert_eq!(zone_crush(18.0, 1.0, 1.0, 200.0, 14.4), 0.0);
        assert!((zone_crush(18.0, 1.0, 200.0, 200.0, 18.0) - 1.0).abs() < 1e-12);
        assert!((zone_crush(18.0, 1.0, 1.0, 200.0, 16.2) - 0.0025).abs() < 1e-12);
        // At half strength the limit halves: from 7.2 m.
        assert_eq!(zone_crush(18.0, 0.5, 1.0, 200.0, 7.2), 0.0);
        assert!(zone_crush(18.0, 0.5, 1.0, 200.0, 8.0) > 0.0);
        // No crush depth, no crush.
        assert_eq!(zone_crush(0.0, 1.0, 1.0, 200.0, 100.0), 0.0);
    }

    #[test]
    fn small_merchant_hull() {
        let dims = HullProfile {
            length: 78.3,
            beam: 10.6,
            draft: 6.8,
            height: 20.1,
            displacement: 2325.0,
        };
        let m = ShipModel::new(&dims, 102, None);
        let h = Hull::new(dims, Some(m));
        assert_eq!(m.kind, CargoKind::Ore);
        assert_eq!(h.compartments, 4);
        // Two flooded holds exceed the reserve buoyancy; one does not.
        let hold = m.capacity(1);
        assert!(
            hold < h.reserve && 2.0 * hold > h.reserve,
            "{hold} {}",
            h.reserve
        );
    }

    #[test]
    fn ruined_rooms_are_destroyed_or_nearly_full_of_water() {
        use crate::crew::Compartment;
        let dims = HullProfile {
            length: 67.0,
            beam: 6.2,
            draft: 4.8,
            height: 9.6,
            displacement: 760.0,
        };
        let mut row = Row::new(Some(Hull::new(dims, None)), None);
        let at = Compartment::CommandRoom;
        let c = equipment::hull_index(at).unwrap();
        let share = crate::crew::arrange::SKIPPED_FLOODING;
        assert!(!row.ruined(at, share));
        row.flooded[c] = 0.5 * row.capacity[c];
        assert!(!row.ruined(at, share), "half flooded still gets men");
        row.flooded[c] = 0.95 * row.capacity[c];
        assert!(!row.ruined(at, share));
        row.flooded[c] = 0.995 * row.capacity[c];
        assert!(row.ruined(at, share));
        row.flooded[c] = 0.0;
        row.destroyed[c] = true;
        assert!(row.ruined(at, share));
        assert!(!row.ruined(Compartment::Bridge, share));
    }

    #[test]
    fn hull_repairs_by_share() {
        let dims = HullProfile {
            length: 67.0,
            beam: 6.2,
            draft: 4.8,
            height: 9.6,
            displacement: 760.0,
        };
        let mut row = Row::new(Some(Hull::new(dims, None)), None);
        let n = row.flooded.len();
        assert!(n > 0);
        row.damage = 0.4 * row.hull.unwrap().hit_points;
        row.flooded[0] = 10.0;
        row.leak[0] = 0.2;
        row.zone_damage[0] = 3.0;
        row.destroyed[0] = true;
        let mut state = DamageState::default();
        state.rows.push(row);
        let id = UnitId(0);
        let before = state.integrity(id);
        // A U-tanker's share: a quarter of the damage goes, destroyed rooms stay.
        state.repair_hull(id, 0.25);
        let r = &state.rows[0];
        assert!((r.flooded[0] - 7.5).abs() < 1e-9 && (r.leak[0] - 0.15).abs() < 1e-9);
        assert!(r.destroyed[0]);
        assert!(state.integrity(id) > before);
        // A port's full repair: all of it, destroyed rooms included.
        state.repair_hull(id, 1.0);
        let r = &state.rows[0];
        assert_eq!((r.damage, r.flooded[0], r.zone_damage[0]), (0.0, 0.0, 0.0));
        assert!(!r.destroyed[0]);
        assert_eq!(state.integrity(id), 1.0);
        // An unknown unit is left alone.
        state.repair_hull(UnitId(9), 1.0);
    }
}
