//! Hull integrity, flooding and sinking (owner: damage). Model, numbers and what is a guess:
//! `documentation/simulation.md`, section "Damage".
//!
//! Surface ships ([`ship`]): one hull per unit, split lengthwise into watertight compartments
//! whose length, permeability and freeboard follow the cargo kind. Explosions (this tick's
//! `TorpedoHit`/`Explosion` events) do structural damage against the hull's hit points and
//! open holes in the compartments they reach below the waterline; the sea comes in with
//! Torricelli's law, spreads over leaking bulkheads and deck openings, the pumps fight it,
//! and the posture (sinkage, trim, list against the effective GM) follows the water. The ship
//! is lost by founder, plunge, capsize or break, whichever the physics reaches first, and
//! this module then drives the wreck's motion through `bodies`. Damage zones from
//! `Zones.cfg` and the `.zon` boxes replace the uniform compartments later (see the doc).
//!
//! Submarines have the boat compartments of `Zones.cfg` instead (hit points, buoyancy share,
//! flooding time) with their repairable systems. Depth-charge explosions (an `Explosion`
//! matched by a `DepthChargeDetonated` of the same tick) act on them as a shock that depends
//! on the charge's damage record and the distance alone ([`boat_depth_charge_damage`]): it damages the hull, the nearest
//! compartments and their systems, opens
//! leaks (pumped out and slowly stopped by the crew), and destroys a compartment past its
//! hit points (it floods in its flooding time: the boat is lost). Below the crush depth,
//! which falls as the hull is damaged, the pressure breaks the hull.
//!
//! A boat's equipment ([`equipment`]: the `[SUBMARINEn]` slots of `Basic.cfg` with their
//! `Zones.cfg` hit points) takes the damage of the compartment it sits in; damage control
//! ([`repair`]) seals leaks, repairs structure and equipment with the local crews and the
//! damage-control team, and pumps; the aggregate [`BoatSystem`] health is what physics,
//! weapons and sensors read.

pub mod equipment;
pub mod keel;
pub mod overload;
pub mod repair;
mod save;
pub mod ship;

use glam::DVec3;

use crate::event::{SimEvent, SimEventKind};
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId};
use crate::time::{DT, Tick};

pub use equipment::{BoatEquipment, EquipmentDef};
pub use repair::{
    BoatDamageView, DamageLevel, EquipmentView, FloodLevel, LocationView, RepairState, SystemStatus,
};
pub use ship::{CargoKind, LossMode, ShipModel};

/// Flooded share of the reserve buoyancy above which a boat rigged for silent running
/// pumps anyway (the crew would rather be heard than sink). *Guess.*
pub const SILENT_PUMP_LIMIT: f64 = 0.25;
/// Seepage into a whole boat rigged for silent running at the seepage depth (m³/s), for
/// data sets that have it (`tuning::SilentSeepage`; OAE's profile). *Guess*: the documents
/// only say the boat sinks "very slowly".
pub const SILENT_SEEPAGE_RATE: f64 = 0.0002;
/// Charge of the stock torpedo warhead (`amun_Torpedo.Detonating.impulse`, `.sim`); the
/// reference for all damage constants below.
pub const REFERENCE_CHARGE: f64 = 2000.0;
/// Charge for a `TorpedoHit` with neither a matching `Explosion` event in the same tick nor
/// a torpedo class impulse.
pub const DEFAULT_TORPEDO_CHARGE: f64 = REFERENCE_CHARGE;
/// Within this distance of the hull an explosion acts with full strength (metres).
pub const CONTACT_RADIUS: f64 = 5.0;
/// Effective charges below this do nothing (absorbed by plating and frames).
pub const MIN_EFFECT: f64 = 20.0;
/// Structural hit points of surface ships per (displacement in tonnes)^(2/3), i.e. per
/// hull surface. Guess calibrated to history (`notes/history/sinking.md`: about half of
/// the ships hit once sank, nearly all hit twice did): one reference charge breaks ships
/// up to about 6100 t, two up to about 17 000 t (a loaded 6000–8000 GRT freighter), three
/// up to about 32 000 t.
const HIT_POINTS_PER_SURFACE: f64 = 6.0;
/// Armoured hulls (cruisers, carriers, battleships: `UnitType` 6–11) have this many times
/// the hit points. *Guess* (history: battleships took three to five torpedoes and capsized
/// rather than broke, `physics-review-ships.md`).
const ARMOUR_FACTOR: f64 = 2.0;
/// The same for submarines (guess, calibrated to history: a Type VIIC has about 1000, so
/// one depth charge within about 5 m breaks it, as only charges exploding within about
/// 3–6 m did (`notes/history/asw.md`); one torpedo breaks it).
const HIT_POINTS_PER_SURFACE_SUBMARINE: f64 = 12.0;
/// Inflow through the breach of one reference charge into a submarine (m³/s), summed over
/// its compartments (*guess*; ships use [`ship::REFERENCE_HOLE`] and Torricelli's law).
const REFERENCE_INFLOW: f64 = 6.0;
/// Length of hull a contact explosion opens, per cube root of the charge (m).
const BREACH_LENGTH_PER_CBRT: f64 = 1.6;
/// Breaches only from explosions below this height above the sea (m).
const BREACH_MAX_HEIGHT: f64 = 1.0;
/// Share of a boat compartment's volume that water can fill.
const PERMEABILITY: f64 = 0.85;
/// Reserve buoyancy of a surfaced submarine as a share of its displacement.
const RESERVE_SUBMARINE: f64 = 0.12;
/// Chance that a contact hit sets off a magazine, boiler or cargo and breaks the hull
/// (`Zones.cfg` `Critical Chance` of keels, engine rooms, fuel and ammunition bunkers).
pub const CRITICAL_CHANCE: f64 = 0.05;
/// A broken boat hull fills each compartment in this time (s; guess).
const BROKEN_FILL_TIME: f64 = 180.0;
/// Sea water density (t/m³).
const SEA_WATER: f64 = 1.025;
/// Founder phase: base and per-tonne duration (s), clamped to [60, 600] s.
const FOUNDER_BASE: f64 = 60.0;
const FOUNDER_PER_TONNE: f64 = 0.02;
/// Plunge: vertical acceleration (m/s²) and terminal sinking speed (m/s).
const PLUNGE_ACCELERATION: f64 = 0.15;
const PLUNGE_SPEED: f64 = 3.0;
/// Depth where a wreck comes to rest where the sea floor is unknown (no `seabed` source,
/// or none under the wreck) (m). With a known floor the wreck rests with its keel on it.
pub const WRECK_REST_DEPTH: f64 = 150.0;
/// Time constant of a wreck losing its way (s).
const WRECK_SPEED_DECAY: f64 = 30.0;

/// Charge units per zone hit point (`Zones.cfg` `HitPoints`) of a boat compartment or
/// system. *Guess*: a compartment (200) is destroyed by 500, one depth charge within about
/// 7 m of it.
pub const ZONE_HP_SCALE: f64 = 2.5;
/// Share of a shock that reaches the compartments next to the nearest one. *Guess.*
const NEIGHBOUR_SHOCK: f64 = 0.5;
/// Shock below which no leak opens (charge units; a depth charge at about 20 m). *Guess.*
pub const LEAK_THRESHOLD: f64 = 50.0;
/// Leak inflow per 1000 charge units at 50 m keel depth (m³/s); it grows with
/// √(depth / 50 m) (pressure) as the boat's depth changes. *Guess.*
pub const LEAK_RATE: f64 = 0.05;
/// Time constant in which the crew stops a leak (s), at Normal damage-control efficiency
/// (divided by the repair rate: the team's `crew::efficiency(.., Repair)`, at least
/// [`LOCAL_REPAIR`]; 0 while rigged for silent running). *Guess.*
pub const LEAK_REPAIR_TIME: f64 = 600.0;
/// Repair rate of the local crew without a damage-control team, relative to a team at
/// Normal efficiency (manual: crew present repair minor damage on their own). *Guess.*
pub const LOCAL_REPAIR: f64 = 0.5;
/// Leak inflow (m³/s at 50 m) below which the leak counts as stopped (`LeakStopped`).
pub const LEAK_STOPPED: f64 = 1e-5;
/// Bilge pumping rate of an undamaged boat at the surface (m³/s; it falls with depth,
/// [`repair::pump_capacity`]). *Guess.*
pub const PUMP_RATE: f64 = 0.05;
/// OpenSH hull hit points per point of the data's damage scale (a weapon's damage effect,
/// a hull's `Hit_Points`). The stock Type VIIC's hull is 250 points (*data*:
/// `ColisionableObject` `Hit_Points`; the owner, 2026-12-12: "a hull of about 250") and
/// OpenSH's size rule gives it about 1000 hit points, so 4. A boat whose data is loaded
/// gets `Hit_Points` × 4 ([`DamageState::set_hull_armour`]; OAE and GWX VIIC 500 → 2000).
pub const HULL_POINT_HIT_POINTS: f64 = 4.0;
/// Where a depth charge's damage on a boat ends, as a share of the way from its
/// full-effect radius (`MinRadius`) to its outer radius (`MaxRadius`): the effect falls
/// linearly from the one to the hull-damage edge `MinRadius + share × (MaxRadius −
/// MinRadius)`. Fitted to the owner, 2026-12-12, on the stock charge (4.5 m and 40 m): at
/// about 8–10 m it barely gets through the plating (two at 8 m leave the boat alive, three
/// finish it), beyond about 11 m nothing (a dozen at 20 m leave it untouched); the same at
/// any depth. This gives 11.0 m on stock; the packs follow from their own radii (OAE
/// `MinRadius` 6–8, `MaxRadius` 40–50: 12.2–15.7 m). Past the edge, out to the outer
/// radius and the charge's `explosion_range`, the blast only jolts the boat
/// (`asw::Detonation`).
pub const DC_DAMAGE_EDGE: f64 = 0.183;

/// Distance (m) beyond which a depth charge with the record `damage` no longer damages a
/// boat's hull ([`DC_DAMAGE_EDGE`]).
pub fn dc_damage_edge(damage: &crate::guns::data::AmmoDamage) -> f64 {
    let r0 = damage.min_radius.max(0.0);
    r0 + DC_DAMAGE_EDGE * (damage.max_radius - r0).max(0.0)
}

/// Hull damage (hit points) a depth charge of `effect` (rolled within the record's
/// `MinEF`..`MaxEF`) with the record `damage` does to a boat `distance` m from its hull:
/// `effect` × [`HULL_POINT_HIT_POINTS`] within `MinRadius`, falling linearly to nothing at
/// [`dc_damage_edge`]. The impulse plays no part (the owner, 2026-12-12: it is only the
/// jolt).
pub fn boat_depth_charge_damage(
    effect: f64,
    damage: &crate::guns::data::AmmoDamage,
    distance: f64,
) -> f64 {
    let r0 = damage.min_radius.max(0.0);
    let edge = dc_damage_edge(damage);
    let fall = if distance <= r0 {
        1.0
    } else if edge > r0 {
        ((edge - distance) / (edge - r0)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    effect.max(0.0) * HULL_POINT_HIT_POINTS * fall
}

/// Charge (damage-model units) a depth charge of `effect` does to a ship `distance` m from
/// its hull: the effect on the torpedo scale (`effect × REFERENCE_CHARGE /
/// TORPEDO_EFFECT`, as shells) with the explosion falloff, nothing beyond `range`
/// (`explosion_range`, *data*).
pub fn ship_depth_charge_effect(effect: f64, distance: f64, range: f64) -> f64 {
    let charge = effect.max(0.0) * REFERENCE_CHARGE / crate::guns::data::TORPEDO_EFFECT;
    depth_charge_effect(charge, distance, range)
}

/// Share of the class's `MaxDepth` (*data*) at which the sea starts to hurt a healthy hull.
/// The owner, 2026-12-12 (stock Type VIIC, `MaxDepth` 300 m: no pressure damage until
/// about 240 m).
pub const CRUSH_ONSET: f64 = 0.8;
/// Share of `MaxDepth` the onset falls with a fully damaged hull structure (linear in the
/// damage). Fitted to the owner, 2026-12-12 (VIIC: at about 80 % hull it starts at about
/// 195 m, at half hull about 125 m; this gives 194 and 125 m).
pub const CRUSH_LOSS: f64 = 0.77;
/// Hull wear below the onset: share of the hull's hit points per second at an excess of one
/// whole `MaxDepth`, × (excess / `MaxDepth`)^[`CRUSH_EXPONENT`]. With the onset rising as
/// the hull wears, fitted to the owner, 2026-12-12 (a healthy VIIC holding 300 m lasts
/// 3½–4 min, at 350 m about 2 min; this gives 225 s and 120 s).
pub const CRUSH_WEAR: f64 = 0.017;
/// Exponent of the excess depth in [`CRUSH_WEAR`] (fitted with it).
pub const CRUSH_EXPONENT: f64 = 1.7;
/// Interval of the crush-depth warning event (s).
const CRUSH_WARNING_INTERVAL: f64 = 10.0;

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
    /// `FloodingTime` (s): a destroyed compartment fills in this time.
    pub flooding_time: f64,
}

/// The pressure-hull compartments of a Type VII/IX boat, stern first (*data*: stock
/// `Zones.cfg` values (the packs' are higher: OAE and GWX 400–450 hit points), `notes/content/rules-damage-zones.md`; the order along the hull is
/// the historical Type VIIC layout, `notes/history/uboat-performance.md`; equal lengths
/// *(guess)*).
pub const BOAT_COMPARTMENTS: [CompartmentZone; 8] = [
    CompartmentZone {
        name: "TorpedoRoomStern",
        zone: 37,
        flotability: 20.0,
        hit_points: 200.0,
        flooding_time: 120.0,
    },
    CompartmentZone {
        name: "ElectricEngineRoom",
        zone: 30,
        flotability: 12.0,
        hit_points: 200.0,
        flooding_time: 120.0,
    },
    CompartmentZone {
        name: "DieselEngineRoom",
        zone: 29,
        flotability: 20.0,
        hit_points: 200.0,
        flooding_time: 120.0,
    },
    CompartmentZone {
        name: "Quarters2",
        zone: 25,
        flotability: 10.0,
        hit_points: 200.0,
        flooding_time: 120.0,
    },
    CompartmentZone {
        name: "CommandRoom",
        zone: 32,
        flotability: 30.0,
        hit_points: 200.0,
        flooding_time: 120.0,
    },
    CompartmentZone {
        name: "CommunicationsRoom",
        zone: 42,
        flotability: 12.0,
        hit_points: 200.0,
        flooding_time: 120.0,
    },
    CompartmentZone {
        name: "Quarters1",
        zone: 24,
        flotability: 30.0,
        hit_points: 200.0,
        flooding_time: 120.0,
    },
    CompartmentZone {
        name: "TorpedoRoomFront",
        zone: 36,
        flotability: 30.0,
        hit_points: 200.0,
        flooding_time: 120.0,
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
    /// Floodable volume that sinks the unit (m³).
    reserve: f64,
    /// Number of compartments.
    compartments: usize,
    /// Floodable volume of one compartment (m³).
    capacity: f64,
    /// Structural hit points (charge units).
    hit_points: f64,
}

impl Hull {
    /// A boat hull (`ship` `None`) or a surface hull with its flooding model.
    fn new(dims: HullProfile, ship: Option<ShipModel>) -> Self {
        let submarine = ship.is_none();
        let volume = dims.displacement.max(1.0) / SEA_WATER;
        let (reserve, compartments) = match &ship {
            Some(m) => (m.reserve(), m.compartments),
            None => (volume * RESERVE_SUBMARINE, BOAT_COMPARTMENTS.len()),
        };
        Self {
            dims,
            submarine,
            ship,
            volume,
            reserve,
            compartments,
            capacity: volume * (1.0 + RESERVE_SUBMARINE) * PERMEABILITY / compartments as f64,
            hit_points: match &ship {
                None => HIT_POINTS_PER_SURFACE_SUBMARINE,
                Some(m) if m.armoured => HIT_POINTS_PER_SURFACE * ARMOUR_FACTOR,
                Some(_) => HIT_POINTS_PER_SURFACE,
            } * dims.displacement.max(1.0).powf(2.0 / 3.0),
        }
    }
}

/// Phase of a lost unit's motion.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// Settling until the deck is awash.
    Founder,
    /// Going down.
    Plunge,
    /// At rest on (for now) a fixed depth.
    Rest,
}

/// Motion of a lost unit; deterministic from its state at the moment of loss.
#[derive(Debug, Clone, Copy, PartialEq)]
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

#[derive(Debug, Clone, Default)]
struct Row {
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
    /// Compartments destroyed (submarines).
    destroyed: Vec<bool>,
    /// The boat's equipment (submarines).
    equipment: Vec<EquipmentDef>,
    /// Damage per equipment item (charge units).
    item_damage: Vec<f64>,
    /// The boat's compartment zones (submarines: its set's `Zones.cfg` values, stock until
    /// loaded; empty for ships).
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
    depths: Option<crate::physics::Depths>,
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
    /// Least damage effect of a shell that counts against the hull (boats with their
    /// data loaded; 0 = every hit, [`equipment::HullArmour::threshold`]).
    armour: f64,
    /// The data's armour rule for the boat's equipment ([`equipment::Penetration`]).
    penetration: equipment::Penetration,
    /// First shell hit on the boat and the hull wear shells have done since
    /// ([`SHELL_WEAR_STOPGAP`]).
    shell_start: Option<Tick>,
    shell_wear: f64,
}

impl Row {
    fn new(hull: Option<Hull>, depths: Option<crate::physics::Depths>) -> Self {
        let n = hull.map_or(0, |h| h.compartments);
        let capacity = match hull {
            Some(Hull { ship: Some(m), .. }) => (0..n).map(|i| m.capacity(i)).collect(),
            Some(h) if h.submarine => boat_capacities(&h, &BOAT_COMPARTMENTS),
            Some(h) => vec![h.capacity; n],
            None => Vec::new(),
        };
        let submarine = submarine_hull(hull);
        let mut row = Self {
            hull,
            flooded: vec![0.0; n],
            inflow: vec![0.0; n],
            capacity,
            leak: vec![0.0; n],
            breach: vec![0.0; n],
            zone_damage: vec![0.0; n],
            destroyed: vec![false; n],
            flood_level: vec![FloodLevel::None; n],
            zones: if submarine_hull(hull) {
                BOAT_COMPARTMENTS.to_vec()
            } else {
                Vec::new()
            },
            depths,
            flood: hull.and_then(|h| h.ship).map(|m| ship::Flood::new(&m)),
            ..Self::default()
        };
        if submarine {
            row.set_equipment(BoatEquipment::type_vii().items);
        }
        row
    }

    /// Replaces the equipment (undamaged).
    fn set_equipment(&mut self, items: Vec<EquipmentDef>) {
        let n = items.len();
        self.equipment = items;
        self.item_damage = vec![0.0; n];
        self.item_destroyed = vec![false; n];
        self.item_status = vec![SystemStatus::Functional; n];
    }

    /// Replaces a boat's compartment zones (their hit points, flotability and flooding
    /// times) and splits the floodable volume by the new flotability shares.
    fn set_zones(&mut self, zones: &[CompartmentZone]) {
        let Some(h) = self.hull.filter(|h| h.submarine) else {
            return;
        };
        if zones.len() != self.capacity.len() {
            return;
        }
        self.zones = zones.to_vec();
        self.capacity = boat_capacities(&h, zones);
        for (f, c) in self.flooded.iter_mut().zip(&self.capacity) {
            *f = f.min(*c);
        }
    }

    /// Compartment zone `c` (the stock values for a row without its own).
    pub(crate) fn zone(&self, c: usize) -> &CompartmentZone {
        self.zones
            .get(c)
            .unwrap_or(&BOAT_COMPARTMENTS[c.min(BOAT_COMPARTMENTS.len() - 1)])
    }

    /// Working health of item `k`: 0 when destroyed or not working.
    fn item_health(&self, k: usize) -> f64 {
        let h = 1.0 - self.item_damage[k] / (self.equipment[k].hit_points * ZONE_HP_SCALE);
        if self.item_destroyed[k] || h <= repair::NOT_WORKING {
            0.0
        } else {
            h.clamp(0.0, 1.0)
        }
    }

    /// Health of an aggregate system (1 without items).
    fn system_health(&self, system: BoatSystem) -> f64 {
        let (sum, n) = (0..self.equipment.len())
            .filter(|&k| self.equipment[k].system == Some(system))
            .fold((0.0, 0usize), |(s, n), k| (s + self.item_health(k), n + 1));
        if n == 0 { 1.0 } else { sum / n as f64 }
    }

    /// Flooded volume, weighted by each compartment's water density factor (oil tanks
    /// gain only the difference between sea water and oil), m³.
    fn flooded_total(&self) -> f64 {
        match self.hull.and_then(|h| h.ship) {
            Some(m) => self
                .flooded
                .iter()
                .enumerate()
                .map(|(i, w)| w * m.compartment(i).1)
                .sum(),
            None => self.flooded.iter().sum(),
        }
    }

    fn integrity(&self) -> f64 {
        let Some(h) = &self.hull else { return 1.0 };
        let structure = 1.0 - self.damage / h.hit_points;
        let buoyancy = 1.0 - self.flooded_total() / h.reserve;
        structure.min(buoyancy).clamp(0.0, 1.0)
    }
}

/// A submarine hull.
fn submarine_hull(hull: Option<Hull>) -> bool {
    hull.is_some_and(|h| h.submarine)
}

/// Floodable volume of each boat compartment (m³): the hull's total split by the zones'
/// `Flotability` shares (equal shares if they sum to zero).
fn boat_capacities(h: &Hull, zones: &[CompartmentZone]) -> Vec<f64> {
    let n = zones.len().max(1) as f64;
    let total: f64 = zones.iter().map(|c| c.flotability.max(0.0)).sum();
    zones
        .iter()
        .map(|c| {
            let share = if total > 0.0 {
                c.flotability.max(0.0) / total
            } else {
                1.0 / n
            };
            h.capacity * h.compartments as f64 * share
        })
        .collect()
}

/// Damage table: one row per unit.
#[derive(Debug, Clone, Default)]
pub struct DamageState {
    rows: Vec<Row>,
    /// Keel zones and hull sections from the data ([`keel`]).
    pub keel: keel::KeelState,
}

impl DamageState {
    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass) {
        let hull = HullProfile::for_class(class).map(|dims| {
            let model = match &class.params {
                ClassParams::Ship(p) => Some(ShipModel::new(
                    &dims,
                    p.unit_type,
                    Some(crate::physics::HullResponse::for_ship(p, false).gm),
                )),
                _ => None,
            };
            Hull::new(dims, model)
        });
        let depths = match &class.params {
            ClassParams::Submarine(p) => Some(p.depths),
            _ => None,
        };
        self.rows.push(Row::new(hull, depths));
        self.keel.on_spawn();
    }

    /// Hull integrity 0..1: the lower of structural strength left and reserve buoyancy left.
    pub fn integrity(&self, id: UnitId) -> f64 {
        self.rows[id.index()].integrity()
    }

    /// The hull dimensions of a unit (`None` for torpedoes).
    pub fn hull(&self, id: UnitId) -> Option<HullProfile> {
        self.rows.get(id.index())?.hull.map(|h| h.dims)
    }

    /// Replaces a unit's hull dimensions (until the class data carries them; call right
    /// after spawning). Resets its damage.
    pub fn set_hull(&mut self, id: UnitId, dims: HullProfile) {
        let row = &mut self.rows[id.index()];
        let model = match row.hull {
            Some(Hull { ship: None, .. }) => None,
            Some(Hull { ship: Some(m), .. }) => Some(ShipModel::new(&dims, m.unit_type, None)),
            None => Some(ShipModel::new(&dims, -1, None)),
        };
        let equipment = std::mem::take(&mut row.equipment);
        *row = Row::new(Some(Hull::new(dims, model)), row.depths);
        if !equipment.is_empty() {
            row.set_equipment(equipment);
        }
    }

    /// Gives a boat its equipment and compartment zones (from the data:
    /// [`BoatEquipment::load`]; at spawn every boat has the stock Type VII table and the
    /// stock zones). Resets the equipment's damage. Ignored for ships.
    pub fn set_equipment(&mut self, id: UnitId, equipment: BoatEquipment) {
        if let Some(row) = self.rows.get_mut(id.index())
            && row.hull.is_some_and(|h| h.submarine)
        {
            row.set_equipment(equipment.items);
            row.set_zones(&equipment.compartments);
            row.penetration = equipment.penetration;
        }
    }

    /// Sets a boat's hull armour and strength from its data: shells below the threshold
    /// no longer count against the hull, and the hull's hit points become the data's
    /// `Hit_Points` × [`HULL_POINT_HIT_POINTS`].
    pub fn set_hull_armour(&mut self, id: UnitId, armour: equipment::HullArmour) {
        if let Some(row) = self.rows.get_mut(id.index())
            && let Some(h) = row.hull.as_mut().filter(|h| h.submarine)
        {
            h.hit_points = armour.hit_points * HULL_POINT_HIT_POINTS;
            row.armour = armour.threshold();
        }
    }

    /// A unit's hull hit points (0 without a hull).
    pub fn hull_hit_points(&self, id: UnitId) -> f64 {
        self.rows
            .get(id.index())
            .and_then(|r| r.hull)
            .map_or(0.0, |h| h.hit_points)
    }

    /// The least damage effect of a shell that counts against a boat's hull (0: every
    /// hit; [`set_hull_armour`](Self::set_hull_armour)).
    pub fn hull_armour(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| r.armour)
    }

    /// A boat's compartment zones, stern first (empty for ships).
    pub fn compartment_zones(&self, id: UnitId) -> &[CompartmentZone] {
        self.rows.get(id.index()).map_or(&[], |r| &r.zones)
    }

    /// A boat's equipment (empty for ships).
    pub fn equipment(&self, id: UnitId) -> &[EquipmentDef] {
        self.rows.get(id.index()).map_or(&[], |r| &r.equipment)
    }

    /// Health 0..1 of one equipment item by slot (1 if the boat has no such slot); 0 when
    /// destroyed or not working.
    pub fn equipment_health(&self, id: UnitId, slot: u16) -> f64 {
        let Some(row) = self.rows.get(id.index()) else {
            return 1.0;
        };
        row.equipment
            .iter()
            .position(|e| e.slot == slot)
            .map_or(1.0, |k| row.item_health(k))
    }

    /// Sets one item's health 0..1 by slot (scripts and tests; no event); 0 destroys a
    /// `Destructible` item.
    pub fn set_equipment_health(&mut self, id: UnitId, slot: u16, health: f64) {
        let Some(row) = self.rows.get_mut(id.index()) else {
            return;
        };
        if let Some(k) = row.equipment.iter().position(|e| e.slot == slot) {
            let h = health.clamp(0.0, 1.0);
            row.item_damage[k] = (1.0 - h) * row.equipment[k].hit_points * ZONE_HP_SCALE;
            row.item_destroyed[k] = h <= 0.0 && row.equipment[k].destructible;
            row.item_status[k] = SystemStatus::of(h, row.item_destroyed[k]);
        }
    }

    /// Opens a breach of `rate` m³/s at the 50 m reference depth in a boat compartment
    /// (the crew cannot seal it; scripts and tests; no event).
    pub fn add_breach(&mut self, id: UnitId, compartment: usize, rate: f64) {
        if let Some(b) = self
            .rows
            .get_mut(id.index())
            .and_then(|r| r.breach.get_mut(compartment))
        {
            *b += rate.max(0.0);
        }
    }

    /// Damages a boat compartment's structure to `share` 0..1 of its hit points (scripts
    /// and tests; no event, its equipment untouched).
    pub fn set_compartment_damage(&mut self, id: UnitId, compartment: usize, share: f64) {
        if let Some(row) = self.rows.get_mut(id.index())
            && compartment < row.zone_damage.len()
        {
            let hp = row.zone(compartment).hit_points;
            row.zone_damage[compartment] = share.clamp(0.0, 1.0) * hp * ZONE_HP_SCALE;
        }
    }

    /// The damage-control state of a boat.
    pub fn repair_state(&self, id: UnitId) -> RepairState {
        self.rows
            .get(id.index())
            .map_or_else(RepairState::default, |r| r.repair)
    }

    /// The boat's bilge pumps are running (heard by the enemy; submarines).
    pub fn pumping(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.pumping)
    }

    /// How a lost surface ship went down (`None` while afloat and for submarines).
    pub fn loss_mode(&self, id: UnitId) -> Option<LossMode> {
        self.rows.get(id.index())?.loss
    }

    /// A surface ship's flooding model (`None` for submarines and torpedoes).
    pub fn ship_model(&self, id: UnitId) -> Option<ShipModel> {
        self.rows.get(id.index())?.hull?.ship
    }

    /// A flooding surface ship's posture: sinkage (m), trim and list (rad, as `Body`
    /// pitch and roll) and effective metacentric height (m). `None` for submarines.
    pub fn posture(&self, id: UnitId) -> Option<Posture> {
        let f = self.rows.get(id.index())?.flood.as_ref()?;
        Some(Posture {
            sinkage: f.sinkage,
            trim: f.trim,
            list: f.list,
            gm: f.gm,
            broken: f.broken,
        })
    }

    /// Flooded share of the reserve buoyancy, 0..1 (1 = lost).
    pub fn flooding(&self, id: UnitId) -> f64 {
        let row = &self.rows[id.index()];
        row.hull
            .map_or(0.0, |h| (row.flooded_total() / h.reserve).min(1.0))
    }

    /// Number of compartments and how full each is (0..1), stern first.
    pub fn compartments(&self, id: UnitId) -> Vec<f64> {
        let row = &self.rows[id.index()];
        row.flooded
            .iter()
            .zip(&row.capacity)
            .map(|(f, c)| f / c)
            .collect()
    }

    /// Health 0..1 of a boat system: the mean working health of its equipment items (an
    /// item not working or destroyed counts 0); 1 for units without it.
    pub fn system_health(&self, id: UnitId, system: BoatSystem) -> f64 {
        self.rows
            .get(id.index())
            .map_or(1.0, |row| row.system_health(system))
    }

    /// Sets a boat system's health 0..1: every item of it (scenario scripts and tests; no
    /// event; items are not destroyed). Ignored for units without the system.
    pub fn set_system_health(&mut self, id: UnitId, system: BoatSystem, health: f64) {
        let Some(row) = self.rows.get_mut(id.index()) else {
            return;
        };
        let h = health.clamp(0.0, 1.0);
        for k in 0..row.equipment.len() {
            if row.equipment[k].system == Some(system) {
                row.item_damage[k] = (1.0 - h) * row.equipment[k].hit_points * ZONE_HP_SCALE;
                row.item_destroyed[k] = false;
                row.item_status[k] = SystemStatus::of(h, false);
            }
        }
    }

    /// Opens a leak of `rate` m³/s at the 50 m reference depth in a compartment (it scales
    /// with √(keel depth / 50 m); scenario scripts and tests; no event).
    pub fn add_leak(&mut self, id: UnitId, compartment: usize, rate: f64) {
        if let Some(l) = self
            .rows
            .get_mut(id.index())
            .and_then(|r| r.leak.get_mut(compartment))
        {
            *l += rate.max(0.0);
        }
    }

    /// Puts `volume` m³ of water into a compartment, up to its capacity (scenario scripts
    /// and tests).
    pub fn add_water(&mut self, id: UnitId, compartment: usize, volume: f64) {
        if let Some(row) = self.rows.get_mut(id.index())
            && let (Some(f), Some(c)) = (
                row.flooded.get_mut(compartment),
                row.capacity.get(compartment),
            )
        {
            *f = (*f + volume.max(0.0)).min(*c);
        }
    }

    /// Reserve buoyancy of a unit in m³ (flooding beyond it loses the unit; 0 without a
    /// hull).
    pub fn reserve_buoyancy(&self, id: UnitId) -> f64 {
        self.rows
            .get(id.index())
            .and_then(|r| r.hull)
            .map_or(0.0, |h| h.reserve)
    }

    /// Every boat system with its health 0..1 (empty for ships).
    pub fn systems(&self, id: UnitId) -> Vec<(BoatSystem, f64)> {
        let Some(row) = self.rows.get(id.index()) else {
            return Vec::new();
        };
        if row.equipment.is_empty() {
            return Vec::new();
        }
        BoatSystem::ALL
            .iter()
            .map(|&s| (s, row.system_health(s)))
            .collect()
    }

    /// The boat's compartments for the damage screen (empty for ships).
    pub fn compartment_views(&self, id: UnitId) -> Vec<CompartmentView> {
        let Some(row) = self.rows.get(id.index()) else {
            return Vec::new();
        };
        if !row.hull.is_some_and(|h| h.submarine) {
            return Vec::new();
        }
        row.zones
            .iter()
            .enumerate()
            .map(|(c, z)| CompartmentView {
                name: z.name,
                flooding: (row.flooded[c] / row.capacity[c]).clamp(0.0, 1.0),
                damage: (row.zone_damage[c] / (z.hit_points * ZONE_HP_SCALE)).clamp(0.0, 1.0),
                leaking: row.leak[c] > 1e-4 || row.inflow[c] > 0.0 || row.breach[c] > 0.0,
                destroyed: row.destroyed[c],
            })
            .collect()
    }

    /// The keel depth below which the sea now wears the boat's hull (m): [`CRUSH_ONSET`]
    /// of the class's `MaxDepth`, less [`CRUSH_LOSS`] of it with a fully damaged structure.
    /// `None` for ships.
    pub fn crush_depth(&self, id: UnitId) -> Option<f64> {
        let row = self.rows.get(id.index())?;
        let (h, d) = (row.hull?, row.depths?);
        let structure = (row.damage / h.hit_points).clamp(0.0, 1.0);
        Some(d.max * (CRUSH_ONSET - CRUSH_LOSS * structure))
    }

    /// True once the unit is lost and its wreck is moving or resting.
    pub fn is_sinking(&self, id: UnitId) -> bool {
        self.rows[id.index()].sinking.is_some()
    }

    /// Share of the engines' speed a flooding unit can still make, 0..1 (for physics).
    pub fn speed_factor(&self, id: UnitId) -> f64 {
        1.0 - 0.7 * self.flooding(id)
    }
}

/// Loads a boat's equipment from the data (`Basic.cfg`, `Zones.cfg`) for its class and
/// gives it to the boat ([`DamageState::set_equipment`]). Ships are left alone.
pub fn load_equipment(
    vfs: &opensh_vfs::Vfs,
    state: &mut SimState,
    unit: UnitId,
) -> Result<(), crate::data::DataError> {
    let class = state.class_of(unit);
    if !matches!(class.params, ClassParams::Submarine(_)) {
        return Ok(());
    }
    let model = class.model.clone();
    let eq = BoatEquipment::load(vfs, &class.name.clone())?;
    state.damage.set_equipment(unit, eq);
    if let Some(armour) = equipment::HullArmour::load(vfs, &model) {
        state.damage.set_hull_armour(unit, armour);
    }
    Ok(())
}

/// Effective charge of an explosion of `strength` at `distance` metres from a hull:
/// full within [`CONTACT_RADIUS`], falling with the square of the distance, zero below
/// [`MIN_EFFECT`].
pub fn explosion_effect(strength: f64, distance: f64) -> f64 {
    let d = distance.max(CONTACT_RADIUS);
    let e = strength * (CONTACT_RADIUS / d).powi(2);
    if e < MIN_EFFECT { 0.0 } else { e }
}

/// Where a point lies relative to a hull: distance to the hull box, and the nearest box
/// point's coordinates along (forward +) and across (starboard +) the hull.
fn hull_relation(body: &Body, dims: &HullProfile, point: DVec3) -> (f64, f64, f64) {
    let fwd = body.forward();
    let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let rel = point - body.position;
    let local = DVec3::new(rel.dot(fwd), rel.y, rel.dot(right));
    let clamped = DVec3::new(
        local.x.clamp(-dims.length / 2.0, dims.length / 2.0),
        local.y.clamp(-dims.draft, dims.freeboard()),
        local.z.clamp(-dims.beam / 2.0, dims.beam / 2.0),
    );
    ((local - clamped).length(), clamped.x, clamped.z)
}

/// A deterministic 64-bit hash of the seed, tick, unit and a salt (SplitMix64 finaliser).
pub(crate) fn mix(seed: u64, tick: Tick, unit: UnitId, salt: u64) -> u64 {
    fn split(mut z: u64) -> u64 {
        z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    split(seed ^ split(tick.0 ^ split(u64::from(unit.0) ^ split(salt))))
}

/// A deterministic number in [0, 1) from [`mix`].
pub(crate) fn unit_random(seed: u64, tick: Tick, unit: UnitId, salt: u64) -> f64 {
    (mix(seed, tick, unit, salt) >> 11) as f64 / (1u64 << 53) as f64
}

/// One hit to apply: target, where, effective charge, contact or not, and whether it is a
/// depth-charge shock.
struct Hit {
    unit: UnitId,
    position: DVec3,
    charge: f64,
    contact: bool,
    shock: bool,
}

/// Effective charge of a depth charge of `strength` at `distance` metres from a hull: the
/// falloff of [`explosion_effect`], zero beyond the charge's `explosion_range` (data).
pub fn depth_charge_effect(strength: f64, distance: f64, range: f64) -> f64 {
    if distance > range {
        0.0
    } else {
        explosion_effect(strength, distance)
    }
}

/// Applies this tick's hits (from the event list), flooding and sinking.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let hits = collect_hits(state, events);
    let mut damaged: Vec<UnitId> = Vec::new();
    for (k, hit) in hits.iter().enumerate() {
        if hit.shock
            && state.damage.rows[hit.unit.index()]
                .hull
                .is_some_and(|h| h.submarine)
        {
            apply_shock(state, hit, events);
        } else {
            if state.units[hit.unit.index()].alive {
                crate::fire::hit(state, hit.unit, hit.position, hit.charge);
            }
            apply_hit(state, hit, k as u64);
        }
        if !damaged.contains(&hit.unit) {
            damaged.push(hit.unit);
        }
    }
    damaged.sort();
    for unit in damaged {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::Damaged {
                unit,
                integrity: state.damage.integrity(unit),
            },
        });
    }
    overload::update(state, events);
    for id in state.ids() {
        if state.units[id.index()].alive {
            boat_upkeep(state, id, events);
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

/// Turns this tick's `TorpedoHit` and `Explosion` events into hits. A torpedo hit takes the
/// charge of the explosion at its position (within 2 m) and that explosion then spares the
/// hit unit; other units get the explosion with distance falloff.
fn collect_hits(state: &SimState, events: &[SimEvent]) -> Vec<Hit> {
    let now: Vec<&SimEventKind> = events
        .iter()
        .filter(|e| e.tick == state.tick)
        .map(|e| &e.kind)
        .collect();
    let explosions: Vec<(DVec3, f64)> = now
        .iter()
        .filter_map(|k| match k {
            SimEventKind::Explosion { position, strength } => Some((*position, *strength)),
            _ => None,
        })
        .collect();
    let mut spared: Vec<(usize, UnitId)> = Vec::new();
    let mut hits = Vec::new();
    for kind in &now {
        if let SimEventKind::TorpedoHit {
            torpedo,
            target,
            position,
        } = kind
        {
            let matched = explosions
                .iter()
                .position(|(p, _)| p.distance(*position) <= 2.0);
            let warhead = match state
                .units
                .get(torpedo.index())
                .map(|_| state.class_of(*torpedo))
            {
                Some(UnitClass {
                    params: ClassParams::Torpedo(t),
                    ..
                }) if t.impulse > 0.0 => t.impulse,
                _ => DEFAULT_TORPEDO_CHARGE,
            };
            let charge = matched.map_or(warhead, |i| explosions[i].1);
            if let Some(i) = matched {
                spared.push((i, *target));
            }
            hits.push(Hit {
                unit: *target,
                position: *position,
                charge,
                contact: true,
                shock: false,
            });
        }
    }
    // Depth charges: their damage comes from the charge's damage record and the rolled
    // effect (`asw::Detonation`), never from the impulse of the `Explosion`.
    let detonations = state.asw.detonations().to_vec();
    for (i, (position, strength)) in explosions.iter().enumerate() {
        let dc = detonations
            .iter()
            .find(|d| d.position.distance(*position) <= 0.5);
        for id in state.ids() {
            if !state.units[id.index()].alive || spared.contains(&(i, id)) {
                continue;
            }
            let Some(hull) = state.damage.rows[id.index()].hull else {
                continue;
            };
            let (distance, ..) = hull_relation(&state.bodies[id.index()], &hull.dims, *position);
            let charge = match dc {
                Some(d) if hull.submarine => {
                    boat_depth_charge_damage(d.effect, &d.damage, distance)
                }
                Some(d) => ship_depth_charge_effect(d.effect, distance, d.range),
                None => explosion_effect(*strength, distance),
            };
            if charge > 0.0 {
                hits.push(Hit {
                    unit: id,
                    position: *position,
                    charge,
                    contact: distance <= CONTACT_RADIUS,
                    shock: dc.is_some(),
                });
            }
        }
    }
    hits
}

/// Damage from a collision (`collision`): a non-explosive contact hit of `charge` at
/// `position` (hit points and a breach as for a charge, no critical roll). Emits
/// `Damaged`.
pub(crate) fn collision_hit(
    state: &mut SimState,
    unit: UnitId,
    position: DVec3,
    charge: f64,
    salt: u64,
    events: &mut Vec<SimEvent>,
) {
    if state.damage.rows[unit.index()].hull.is_none() || charge <= 0.0 {
        return;
    }
    let hit = Hit {
        unit,
        position,
        charge,
        contact: false,
        shock: false,
    };
    apply_hit(state, &hit, 0xC0_0000 + salt);
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::Damaged {
            unit,
            integrity: state.damage.integrity(unit),
        },
    });
}

/// What a boat's contact with the sea floor does to one compartment (`seabed`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct SeabedBlow<'a> {
    /// Compartment index (stern first).
    pub compartment: usize,
    /// Charge units against the hull's hit points and the compartment's structure (not its
    /// equipment inside: the keel and the pressure hull take it).
    pub structure: f64,
    /// Systems whose gear outside the hull (planes, rudder, screws) is hit, if hosted in
    /// this compartment.
    pub systems: &'a [BoatSystem],
    /// Charge units against each item of `systems`.
    pub external: f64,
    /// New leak (m³/s at 50 m; the crew can stop it).
    pub leak: f64,
    /// New breach (m³/s at 50 m; not sealed at sea).
    pub breach: f64,
}

/// A submarine hits the sea floor (`seabed`): structure, outside gear, leaks and breaches
/// of one compartment (`SeabedBlow`). A hull past its hit points breaks. Emits
/// `CompartmentDestroyed`, `SystemDamaged`, `EquipmentDamaged` and `Leak` as other hits do;
/// the caller sends the one `Damaged`. Live submarines only.
pub(crate) fn seabed_hit(
    state: &mut SimState,
    unit: UnitId,
    blow: &SeabedBlow,
    events: &mut Vec<SimEvent>,
) {
    let i = unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) {
        return;
    }
    let Some(hull) = state.damage.rows[i].hull.filter(|h| h.submarine) else {
        return;
    };
    let tick = state.tick;
    let row = &mut state.damage.rows[i];
    let c = blow.compartment.min(hull.compartments.saturating_sub(1));
    if c >= row.zone_damage.len() {
        return;
    }
    row.damage += blow.structure.max(0.0);
    row.zone_damage[c] += blow.structure.max(0.0);
    let zone = *row.zone(c);
    if !row.destroyed[c] && row.zone_damage[c] >= zone.hit_points * ZONE_HP_SCALE {
        row.destroyed[c] = true;
        row.inflow[c] += row.capacity[c] / zone.flooding_time.max(1.0);
        events.push(SimEvent {
            tick,
            kind: SimEventKind::CompartmentDestroyed {
                unit,
                compartment: c as u8,
            },
        });
    }
    if blow.external > 0.0 {
        let mut hit_systems: Vec<BoatSystem> = Vec::new();
        for k in 0..row.equipment.len() {
            let Some(system) = row.equipment[k].system else {
                continue;
            };
            if !blow.systems.contains(&system)
                || equipment::host_index(row.equipment[k].location) != Some(c)
                || row.item_destroyed[k]
            {
                continue;
            }
            let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
            if row.item_damage[k] >= cap {
                continue;
            }
            row.item_damage[k] = (row.item_damage[k] + blow.external).min(cap);
            if row.item_damage[k] >= cap && row.equipment[k].destructible {
                row.item_destroyed[k] = true;
            }
            if !hit_systems.contains(&system) {
                hit_systems.push(system);
            }
            report_item(row, unit, k, tick, events);
        }
        for system in hit_systems {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::SystemDamaged {
                    unit,
                    system,
                    health: row.system_health(system),
                },
            });
        }
    }
    if blow.leak > 0.0 || blow.breach > 0.0 {
        row.leak[c] += blow.leak.max(0.0);
        row.breach[c] += blow.breach.max(0.0);
        events.push(SimEvent {
            tick,
            kind: SimEventKind::Leak {
                unit,
                compartment: c as u8,
            },
        });
    }
    if row.damage >= hull.hit_points && !row.broken {
        row.broken = true;
        row.damage = hull.hit_points;
        for k in 0..hull.compartments {
            row.inflow[k] += row.capacity[k] / BROKEN_FILL_TIME;
        }
    }
}

/// Share of a shell's charge that counts against a surface ship's hull girder: a shell
/// bursts in the side plating or the superstructure, not under the keel as a torpedo does.
/// *Guess.*
pub const SHELL_STRUCTURE: f64 = 0.1;

/// Share of a shell's charge one exposed item takes (the bridge's and the guns' equipment
/// on the tower or the casing, struck directly). *Guess*, fitted to the observation (by an
/// agent playing the original stock game, 2026-12-12) of a boat shelled for ten minutes
/// at 900 m: the deck gun and the bridge items were damaged, not destroyed, and repaired.
pub const SHELL_EXPOSED_ITEM: f64 = 0.25;
/// Share of a shell's charge a boat's compartment (and one item in it) takes from a round
/// that strikes below the water line: only solid shot gets there, and it punches a hole
/// (the leak does the rest) rather than bursting inside. *Guess* (was 0.5, which let one
/// of the packs' 5-inch AP rounds, effect up to 400, destroy a compartment).
pub const SHELL_BELOW_WATER: f64 = 0.1;
/// Share of a shell hole below a boat's water line that opens the pressure hull (the rest
/// holes the saddle tanks and the free-flooding casing around it). *Guess*; *history*:
/// the Type VII's saddle tanks flank the pressure hull at the water line.
pub const SHELL_PRESSURE_HULL: f64 = 0.15;
/// Largest opening one shell tears in a boat's pressure hull (m²; a hand's breadth by a
/// foot or so, which the crew can plug). *Guess.*
pub const SHELL_OPENING_MAX: f64 = 0.04;
/// Charge of a shell that the saddle tank and the casing take before the pressure hull
/// behind them is opened (charge units; about a 3-inch round on stock's scale). *Guess.*
pub const SHELL_CASING_CHARGE: f64 = 100.0;
/// **Stopgap, not a value**: shells wear a boat's hull by at most this share of its hit
/// points per minute since the first hit (plus one minute). With the armour rule and the
/// data's effects OAE's merchant guns still sank the boat in 4–9 min on three seeds of four
/// where the owner (2026-12-12) has OAE badly hurt in 3–5 min next to an armed merchant;
/// this holds the hull to about 0.6 at 3 min and 0.4 at 5 min. To be replaced once an OAE
/// shelling run is observed (`open-values.md`).
pub const SHELL_WEAR_STOPGAP: f64 = 0.1;
/// Share of a shell's hull wear that a hit on a boat's tower (above the casing) takes
/// from the hull's hit points: the tower is a light fairing round a small pressure
/// cylinder. *Guess.*
pub const SHELL_TOWER_STRUCTURE: f64 = 0.5;
/// Height above a boat's water line (m) below which a round reaches the pressure hull
/// (holes it and its compartment, as below the water). *Guess.*
pub const SHELL_WATERLINE_BAND: f64 = 0.5;
/// Share of a boat compartment's hit points that rounds bursting above the water (on the
/// casing or the tower, outside the pressure hull) can take at most. *Guess* (was 0.99:
/// the packs' hundreds of 5-inch bursts then left every compartment one hit from
/// destruction).
pub const SHELL_CASING_LIMIT: f64 = 0.5;

/// A shell hit (`guns`): `charge` on the damage model's scale (the `AmmoDamageInfo`
/// effect × `REFERENCE_CHARGE / guns::data::TORPEDO_EFFECT`), a hole of `hole_area` m² at
/// `position` if it is within [`BREACH_MAX_HEIGHT`] of the sea, no critical roll and no
/// girder rule. Ships take [`SHELL_STRUCTURE`] of the charge as structural damage; so do
/// submarines. A boat's round strikes one place ([`boat_shell_hit`]): below the water line
/// the compartment and one item in it take [`SHELL_BELOW_WATER`] of the charge and the
/// hole becomes a leak
/// (`DISCHARGE · A · √(2g·max(depth, 1 m))`, *Torricelli; the 1 m floor a guess*); above
/// it the round bursts in the casing or the tower: one exposed item there (the tower's
/// bridge and flak items, the casing's deck gun) takes [`SHELL_EXPOSED_ITEM`] of the
/// charge, or one item inside [`SHELL_STRUCTURE`], and the compartment under it
/// [`SHELL_STRUCTURE`], never past destruction (a hole above the water does not flood
/// it). Emits `Damaged`.
pub(crate) fn shell_hit(
    state: &mut SimState,
    unit: UnitId,
    position: DVec3,
    charge: f64,
    hole_area: f64,
    events: &mut Vec<SimEvent>,
) {
    let i = unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) || charge <= 0.0 {
        return;
    }
    let Some(hull) = state.damage.rows[i].hull else {
        return;
    };
    // Shells start no fires on a boat (*guess*: none in the observed ten minutes of
    // shelling; a boat carries little that burns above the pressure hull).
    if !hull.submarine {
        crate::fire::hit(state, unit, position, charge);
    }
    let tick = state.tick;
    let body = state.bodies[i];
    let (_, along, across) = hull_relation(&body, &hull.dims, position);
    let row = &mut state.damage.rows[i];
    if let (Some(m), Some(flood)) = (hull.ship, row.flood.as_mut()) {
        row.damage += charge * SHELL_STRUCTURE;
        if position.y <= BREACH_MAX_HEIGHT && hole_area > 0.0 {
            let half = (hole_area / std::f64::consts::PI).sqrt();
            let height = position.y - body.position.y + m.draft;
            flood.breach(&m, along, half, hole_area, height, across);
        }
        if row.damage >= hull.hit_points && !row.broken {
            row.broken = true;
            row.damage = hull.hit_points;
            flood.break_hull(&m, along);
        }
    } else {
        // A boat's hull worn to its hit points by shells is holed beyond saving: every
        // compartment floods (below, as a broken hull). The tower is mostly fairing: its
        // hits wear the hull less.
        let tower = hull.submarine && position.y > crate::guns::BOAT_DECK;
        // A shell counts against a boat's hull only if its damage effect reaches the
        // hull's armour level × the armour factor (the owner, 2026-12-12; *data*:
        // `ColisionableObject` `ArmorLevel`, `Zones.cfg` `Armor Level Factor`): lighter
        // rounds only hurt what stands outside the pressure hull.
        let pierced = !hull.submarine
            || charge * crate::guns::data::TORPEDO_EFFECT / REFERENCE_CHARGE >= row.armour;
        if pierced && hull.submarine {
            // On the data's scale: the round's effect against the hull's points
            // (`HULL_POINT_HIT_POINTS`), held to the stopgap wear rate.
            let effect = charge * crate::guns::data::TORPEDO_EFFECT / REFERENCE_CHARGE;
            let wear =
                effect * HULL_POINT_HIT_POINTS * if tower { SHELL_TOWER_STRUCTURE } else { 1.0 };
            let start = *row.shell_start.get_or_insert(tick);
            let minutes = (tick.0 - start.0) as f64 * DT / 60.0 + 1.0;
            let allowed = SHELL_WEAR_STOPGAP * hull.hit_points * minutes - row.shell_wear;
            let wear = wear.min(allowed.max(0.0));
            row.shell_wear += wear;
            row.damage += wear;
        } else if pierced {
            row.damage += charge * SHELL_STRUCTURE;
        }
        let c = compartment_along(&hull, along);
        if hull.submarine {
            let roll = unit_random(
                state.seed,
                tick,
                unit,
                0x5E_0000 ^ position.x.to_bits() ^ position.z.to_bits().rotate_left(21),
            );
            let row = &mut state.damage.rows[i];
            boat_shell_hit(
                row, unit, c, position.y, charge, pierced, roll, tick, events,
            );
        }
        let row = &mut state.damage.rows[i];
        let reaches = if hull.submarine {
            position.y < SHELL_WATERLINE_BAND
        } else {
            position.y < 0.0
        };
        if reaches && pierced && hole_area > 0.0 {
            let head = (-position.y).max(1.0);
            let pf = repair::pressure_factor(keel_of(row, &body));
            let area = if hull.submarine {
                pressure_hull_opening(charge, hole_area)
            } else {
                hole_area
            };
            row.leak[c] += ship::DISCHARGE * area * (2.0 * 9.81 * head).sqrt() / pf;
            events.push(SimEvent {
                tick,
                kind: SimEventKind::Leak {
                    unit,
                    compartment: c as u8,
                },
            });
        }
        if row.damage >= hull.hit_points && !row.broken {
            row.broken = true;
            row.damage = hull.hit_points;
            for k in 0..hull.compartments {
                row.inflow[k] += row.capacity[k] / BROKEN_FILL_TIME;
            }
        }
    }
    events.push(SimEvent {
        tick,
        kind: SimEventKind::Damaged {
            unit,
            integrity: state.damage.integrity(unit),
        },
    });
}

/// Index of the compartment (stern first) `along` metres forward of midships.
fn compartment_along(hull: &Hull, along: f64) -> usize {
    let seg = hull.dims.length / hull.compartments as f64;
    (((along + hull.dims.length / 2.0) / seg).floor() as isize)
        .clamp(0, hull.compartments as isize - 1) as usize
}

/// The pressure-hull compartment (stern first) of a boat under `position` (mission frame),
/// `None` for other units.
pub(crate) fn boat_compartment(state: &SimState, unit: UnitId, position: DVec3) -> Option<usize> {
    let hull = state.damage.rows.get(unit.index())?.hull?;
    if !hull.submarine {
        return None;
    }
    let (_, along, _) = hull_relation(&state.bodies[unit.index()], &hull.dims, position);
    Some(compartment_along(&hull, along))
}

/// Opening (m²) a shell of `charge` with a hole of `hole_area` m² tears in a boat's
/// pressure hull: [`SHELL_PRESSURE_HULL`] × the charge in reference charges, at most the
/// hole itself (a heavier burst tears the saddle tank and the pressure hull behind it, a
/// light one mostly the outer plating).
pub fn pressure_hull_opening(charge: f64, hole_area: f64) -> f64 {
    (SHELL_PRESSURE_HULL * (charge - SHELL_CASING_CHARGE).max(0.0) / REFERENCE_CHARGE)
        .min(hole_area.max(0.0))
        .min(SHELL_OPENING_MAX)
}

/// Damage `inside` (charge units) to boat compartment `c` and the equipment in it, and
/// `outside` to the equipment of the locations over it (bridge, guns:
/// [`equipment::host_index`]); destroys the compartment past its hit points (it floods in
/// its flooding time). `SystemDamaged` once per aggregate system hit, `EquipmentDamaged`
/// when an item's status changes.
fn compartment_hit(
    row: &mut Row,
    unit: UnitId,
    c: usize,
    inside: f64,
    outside: f64,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    if c >= row.zone_damage.len() {
        return;
    }
    row.zone_damage[c] += inside;
    let zone = *row.zone(c);
    if !row.destroyed[c] && row.zone_damage[c] >= zone.hit_points * ZONE_HP_SCALE {
        row.destroyed[c] = true;
        row.inflow[c] += row.capacity[c] / zone.flooding_time.max(1.0);
        events.push(SimEvent {
            tick,
            kind: SimEventKind::CompartmentDestroyed {
                unit,
                compartment: c as u8,
            },
        });
    }
    let mut hit_systems: Vec<BoatSystem> = Vec::new();
    for k in 0..row.equipment.len() {
        let loc = row.equipment[k].location;
        if equipment::host_index(loc) != Some(c) || row.item_destroyed[k] {
            continue;
        }
        let e = if equipment::hull_index(loc).is_some() {
            inside
        } else {
            outside
        };
        let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
        if e <= 0.0 || row.item_damage[k] >= cap {
            continue;
        }
        row.item_damage[k] = (row.item_damage[k] + e).min(cap);
        if row.item_damage[k] >= cap && row.equipment[k].destructible {
            row.item_destroyed[k] = true;
        }
        if let Some(s) = row.equipment[k].system
            && !hit_systems.contains(&s)
        {
            hit_systems.push(s);
        }
        report_item(row, unit, k, tick, events);
    }
    for system in hit_systems {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::SystemDamaged {
                unit,
                system,
                health: row.system_health(system),
            },
        });
    }
}

/// One shell on boat compartment `c` (see [`shell_hit`]) at `height` above the sea:
/// the structure share and one item, picked by `roll` (0..1) among the places the round
/// can reach: on the tower (above the casing) the bridge and flak items over `c`'s host,
/// on the casing the exposed items over `c` and the items inside, below the water the
/// items inside.
#[allow(clippy::too_many_arguments)]
fn boat_shell_hit(
    row: &mut Row,
    unit: UnitId,
    c: usize,
    height: f64,
    charge: f64,
    pierced: bool,
    roll: f64,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    use crate::crew::Compartment;
    if c >= row.zone_damage.len() {
        return;
    }
    // Rounds at or near the water line reach the pressure hull (`SHELL_WATERLINE_BAND`).
    let below = height < SHELL_WATERLINE_BAND;
    let tower = height > crate::guns::BOAT_DECK;
    let exposed = |loc: Compartment| {
        matches!(
            loc,
            Compartment::Bridge | Compartment::Flak | Compartment::DeckGun
        )
    };
    let candidates: Vec<usize> = (0..row.equipment.len())
        .filter(|&k| !row.item_destroyed[k])
        .filter(|&k| {
            let loc = row.equipment[k].location;
            if tower {
                matches!(loc, Compartment::Bridge | Compartment::Flak)
            } else if !pierced {
                // Short of the armour: only what stands on the casing.
                equipment::host_index(loc) == Some(c) && exposed(loc)
            } else if below {
                equipment::hull_index(loc) == Some(c)
            } else {
                equipment::host_index(loc) == Some(c)
                    && (exposed(loc) || equipment::hull_index(loc) == Some(c))
            }
        })
        .collect();
    // Structure: the pressure hull under the burst (the tower stands over its host).
    let zone = *row.zone(c);
    let limit = zone.hit_points * ZONE_HP_SCALE;
    if !pierced {
        // The pressure hull holds: no structure damage.
    } else if below {
        row.zone_damage[c] += charge * SHELL_BELOW_WATER;
    } else if row.zone_damage[c] < SHELL_CASING_LIMIT * limit {
        row.zone_damage[c] =
            (row.zone_damage[c] + charge * SHELL_STRUCTURE).min(SHELL_CASING_LIMIT * limit);
    }
    if !row.destroyed[c] && row.zone_damage[c] >= limit {
        row.destroyed[c] = true;
        row.inflow[c] += row.capacity[c] / zone.flooding_time.max(1.0);
        events.push(SimEvent {
            tick,
            kind: SimEventKind::CompartmentDestroyed {
                unit,
                compartment: c as u8,
            },
        });
    }
    if candidates.is_empty() {
        return;
    }
    let k = candidates[((roll * candidates.len() as f64) as usize).min(candidates.len() - 1)];
    let amount = if below {
        charge * SHELL_BELOW_WATER
    } else if exposed(row.equipment[k].location) {
        charge * SHELL_EXPOSED_ITEM
    } else {
        charge * SHELL_STRUCTURE
    };
    // The item's own armour (the zone's `Armor Level`) holds off light rounds.
    let effect = charge * crate::guns::data::TORPEDO_EFFECT / REFERENCE_CHARGE;
    let amount = amount * row.penetration.share(row.equipment[k].armour, effect);
    if amount <= 0.0 {
        return;
    }
    let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
    row.item_damage[k] = (row.item_damage[k] + amount).min(cap);
    if row.item_damage[k] >= cap && row.equipment[k].destructible {
        row.item_destroyed[k] = true;
    }
    report_item(row, unit, k, tick, events);
    if let Some(system) = row.equipment[k].system {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::SystemDamaged {
                unit,
                system,
                health: row.system_health(system),
            },
        });
    }
}

/// Reports a change of item `k`'s status: `EquipmentDamaged` when it got worse,
/// `EquipmentRepaired` when it is whole again.
fn report_item(row: &mut Row, unit: UnitId, k: usize, tick: Tick, events: &mut Vec<SimEvent>) {
    let health =
        (1.0 - row.item_damage[k] / (row.equipment[k].hit_points * ZONE_HP_SCALE)).clamp(0.0, 1.0);
    let status = SystemStatus::of(health, row.item_destroyed[k]);
    let last = row.item_status[k];
    if status == last {
        return;
    }
    row.item_status[k] = status;
    let slot = row.equipment[k].slot;
    let kind = if status > last {
        SimEventKind::EquipmentDamaged {
            unit,
            slot,
            status,
            health,
        }
    } else if status == SystemStatus::Functional {
        SimEventKind::EquipmentRepaired { unit, slot }
    } else {
        return;
    };
    events.push(SimEvent { tick, kind });
}

/// Damage from a fire (`fire`): `amount` charge units against the hull girder (at
/// `along`, metres forward of midships, where it would break), and for a boat
/// compartment `compartment` also against that compartment and its systems. A girder
/// past its hit points breaks as under explosions, except a ship with keel data (her keel
/// decides, [`keel`]). Live units only.
pub(crate) fn fire_damage(
    state: &mut SimState,
    unit: UnitId,
    amount: f64,
    along: f64,
    compartment: Option<usize>,
    events: &mut Vec<SimEvent>,
) {
    let i = unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) || amount <= 0.0 {
        return;
    }
    let tick = state.tick;
    let keeled = state.damage.keel.of(unit).is_some();
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull else { return };
    if let Some(c) = compartment
        && hull.submarine
    {
        compartment_hit(row, unit, c, amount, 0.0, tick, events);
    }
    row.damage += amount;
    if !keeled && row.damage >= hull.hit_points && !row.broken {
        row.broken = true;
        row.damage = hull.hit_points;
        if let (Some(m), Some(flood)) = (hull.ship, row.flood.as_mut()) {
            flood.break_hull(&m, along);
        } else {
            for k in 0..hull.compartments {
                row.inflow[k] += row.capacity[k] / BROKEN_FILL_TIME;
            }
        }
    }
}

/// A cargo explosion inside `source` (`fire`): an `Explosion` event and its hits on every
/// other live hull (falloff of [`explosion_effect`]; contact within [`CONTACT_RADIUS`]),
/// applied at once with a `Damaged` event per hull. The source takes the full charge
/// against its girder with the critical roll (magazine) but no new hole: the blast vents
/// through the decks, and the hit that set it off has already holed the hull.
pub(crate) fn explode(
    state: &mut SimState,
    source: UnitId,
    position: DVec3,
    strength: f64,
    salt: u64,
    events: &mut Vec<SimEvent>,
) {
    if state.units.get(source.index()).is_some_and(|u| u.alive)
        && let Some(hull) = state.damage.rows[source.index()].hull
    {
        let body = state.bodies[source.index()];
        let (_, along, _) = hull_relation(&body, &hull.dims, position);
        let roll = unit_random(state.seed, state.tick, source, 0xF4_0000 + salt);
        // A ship with keel data breaks where the blast loads her keel past its hit points
        // (`keel`), not by the hull's hit points.
        let keel = keel_load(state, source, &body, position, strength);
        let row = &mut state.damage.rows[source.index()];
        row.damage += strength;
        let hull_gone = keel.is_none() && row.damage >= hull.hit_points;
        if (roll < CRITICAL_CHANCE || hull_gone || keel == Some(true)) && !row.broken {
            row.broken = true;
            row.damage = row.damage.max(hull.hit_points);
            if let (Some(m), Some(flood)) = (hull.ship, row.flood.as_mut()) {
                flood.break_hull(&m, along);
            } else {
                for k in 0..hull.compartments {
                    row.inflow[k] += row.capacity[k] / BROKEN_FILL_TIME;
                }
            }
        }
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::Damaged {
                unit: source,
                integrity: state.damage.integrity(source),
            },
        });
    }
    let tick = state.tick;
    events.push(SimEvent {
        tick,
        kind: SimEventKind::Explosion { position, strength },
    });
    let hits: Vec<Hit> = state
        .ids()
        .filter(|id| *id != source && state.units[id.index()].alive)
        .filter_map(|id| {
            let hull = state.damage.rows[id.index()].hull?;
            let (d, ..) = hull_relation(&state.bodies[id.index()], &hull.dims, position);
            let charge = explosion_effect(strength, d);
            (charge > 0.0).then_some(Hit {
                unit: id,
                position,
                charge,
                contact: d <= CONTACT_RADIUS,
                shock: false,
            })
        })
        .collect();
    for (k, hit) in hits.iter().enumerate() {
        crate::fire::hit(state, hit.unit, hit.position, hit.charge);
        apply_hit(state, hit, 0xF1_0000 + salt * 64 + k as u64);
        events.push(SimEvent {
            tick,
            kind: SimEventKind::Damaged {
                unit: hit.unit,
                integrity: state.damage.integrity(hit.unit),
            },
        });
    }
}

fn apply_hit(state: &mut SimState, hit: &Hit, salt: u64) {
    let i = hit.unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) {
        return;
    }
    let Some(hull) = state.damage.rows[i].hull else {
        return;
    };
    let body = state.bodies[i];
    let roll = unit_random(state.seed, state.tick, hit.unit, 0xDA_0000 + salt);
    // A contact hit that loads a keel box of the data past its hit points breaks the keel
    // (`keel`): the ship is lost moments later. Such a ship breaks only so (or on the
    // critical roll), not by the hull's hit points or the short-hull rule.
    let keel = if hit.contact {
        keel_load(state, hit.unit, &body, hit.position, hit.charge)
    } else {
        state.damage.keel.of(hit.unit).map(|_| false)
    };
    let keel_break = keel == Some(true);
    let row = &mut state.damage.rows[i];
    row.damage += hit.charge;
    let (_, along, across) = hull_relation(&body, &hull.dims, hit.position);
    let half = BREACH_LENGTH_PER_CBRT * hit.charge.cbrt() / 2.0;
    let critical = hit.contact && roll < CRITICAL_CHANCE;
    if let (Some(m), Some(flood)) = (hull.ship, row.flood.as_mut()) {
        if hit.position.y <= BREACH_MAX_HEIGHT {
            let area = ship::REFERENCE_HOLE * (hit.charge / REFERENCE_CHARGE).powf(2.0 / 3.0);
            let height = hit.position.y - body.position.y + m.draft;
            flood.breach(&m, along, half, area, height, across);
        }
        // The girder breaks under too much damage, a critical hit (magazine, boiler, keel),
        // or a contact hit amidships on a short hull past half its hit points.
        let girder = keel.is_none()
            && hit.contact
            && m.length < ship::GIRDER_LENGTH
            && along.abs() <= ship::GIRDER_ZONE * m.length
            && row.damage > 0.5 * hull.hit_points;
        let hull_gone = keel.is_none() && row.damage >= hull.hit_points;
        if critical || girder || keel_break || hull_gone {
            row.broken = true;
            row.damage = row.damage.max(hull.hit_points);
            flood.break_hull(&m, along);
        }
        return;
    }
    if hit.position.y <= BREACH_MAX_HEIGHT {
        // The breach's inflow at this depth, kept as its 50 m rate (it scales with depth).
        let pf = repair::pressure_factor(keel_of(row, &body));
        let inflow = REFERENCE_INFLOW * hit.charge / REFERENCE_CHARGE / pf;
        let seg = hull.dims.length / hull.compartments as f64;
        for c in 0..hull.compartments {
            let lo = -hull.dims.length / 2.0 + c as f64 * seg;
            let overlap = ((along + half).min(lo + seg) - (along - half).max(lo)).max(0.0);
            row.breach[c] += inflow * overlap / (2.0 * half);
        }
    }
    if (critical || row.damage >= hull.hit_points) && !row.broken {
        row.broken = true;
        row.damage = row.damage.max(hull.hit_points);
        for c in 0..hull.compartments {
            row.inflow[c] += row.capacity[c] / BROKEN_FILL_TIME;
        }
    }
}

/// Loads the keel of `unit` (a ship with keel data) with an explosion of `charge` at
/// `position` (mission frame, [`keel::KeelState::load`]). `None` without keel data;
/// `Some(true)` when the keel breaks now: it is marked broken (the loss follows) and the
/// burn zones near the break go up (`fire::break_fires`).
fn keel_load(
    state: &mut SimState,
    unit: UnitId,
    body: &Body,
    position: DVec3,
    charge: f64,
) -> Option<bool> {
    let at = crate::fire::model_position(body, position);
    let strain = state.damage.keel.load(unit, at, charge)?;
    if strain < 1.0 {
        return Some(false);
    }
    if state.damage.keel.is_broken(unit) {
        return Some(true);
    }
    state.damage.keel.broke(unit, state.tick);
    crate::fire::break_fires(state, unit, at);
    Some(true)
}

/// Keel depth of a boat's row (the gauge, [`crate::physics::Depths::keel_depth`]).
fn keel_of(row: &Row, body: &Body) -> f64 {
    row.depths
        .map_or(body.depth(), |d| d.keel_depth(body.depth()))
}

/// A depth-charge shock on a submarine (`hit.charge` = [`boat_depth_charge_damage`], hull hit
/// points): damages the hull, the nearest
/// compartment (the same share of its strength) and its neighbours ([`NEIGHBOUR_SHOCK`])
/// with their systems; opens leaks; destroys compartments past their hit points. Close
/// charges add up: nothing is restored at sea.
fn apply_shock(state: &mut SimState, hit: &Hit, events: &mut Vec<SimEvent>) {
    let i = hit.unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) {
        return;
    }
    crate::fire::hit(state, hit.unit, hit.position, hit.charge);
    let tick = state.tick;
    let body = state.bodies[i];
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull else { return };
    let keel = keel_of(row, &body);
    // The hull's share from the distance alone (the same at any depth; `hit.charge`).
    let share_of_hull = hit.charge / hull.hit_points;
    let charge = hit.charge;
    row.damage += charge;
    let (_, along, _) = hull_relation(&body, &hull.dims, hit.position);
    let seg = hull.dims.length / hull.compartments as f64;
    let nearest = (((along + hull.dims.length / 2.0) / seg).floor() as isize)
        .clamp(0, hull.compartments as isize - 1) as usize;
    // Leaks open at this depth's pressure (√(max(depth, 10 m) / 50 m)) and are kept as
    // their 50 m rate, scaling with the boat's depth from then on.
    let pressure = (keel.max(10.0) / 50.0).sqrt() / repair::pressure_factor(keel);
    for c in nearest.saturating_sub(1)..=(nearest + 1).min(hull.compartments - 1) {
        let share = if c == nearest { 1.0 } else { NEIGHBOUR_SHOCK };
        let e = charge * share;
        if e >= LEAK_THRESHOLD && !row.destroyed[c] {
            row.leak[c] += LEAK_RATE * e / 1000.0 * pressure;
            events.push(SimEvent {
                tick,
                kind: SimEventKind::Leak {
                    unit: hit.unit,
                    compartment: c as u8,
                },
            });
        }
        // The compartment loses the same share of its own strength.
        let z = share_of_hull * share * row.zone(c).hit_points * ZONE_HP_SCALE;
        compartment_hit(row, hit.unit, c, z, z, tick, events);
    }
    if row.damage >= hull.hit_points && !row.broken {
        row.broken = true;
        row.damage = row.damage.max(hull.hit_points);
        for c in 0..hull.compartments {
            row.inflow[c] += row.capacity[c] / BROKEN_FILL_TIME;
        }
    }
}

/// Per tick for a live submarine: the crew stops leaks, the pumps work, and below the
/// crush depth the pressure damages the hull.
fn boat_upkeep(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    if !state.damage.rows[i].hull.is_some_and(|h| h.submarine) {
        return;
    }
    // Damage control: leaks sealed, repairs by the local crews and the team (none while
    // silent, manual); the bilge pumps' output now (stopped while silent unless the boat
    // must pump, `physics`; less the deeper the boat).
    let pump_output = repair::upkeep(state, id, events);
    let crush = state.damage.crush_depth(id);
    let body = state.bodies[i];
    let tick = state.tick;
    // Water the boat's pumps put overboard submerged (`physics`, trimming against damage
    // water) leaves the compartments.
    let pumped_out = state.physics.take_pumped_out(id);
    let seepage = state
        .tuning
        .silent_seepage
        .filter(|_| state.sensors.acoustic.silent_running(id));
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull.filter(|h| h.submarine) else {
        return;
    };
    // A data set's seepage while rigged for silent running deep (`tuning::SilentSeepage`;
    // stock none), shared out by the intact compartments' volumes.
    if let Some(s) = seepage
        && !row.broken
    {
        let water = s.inflow(keel_of(row, &body)) * DT;
        let room: f64 = (0..hull.compartments)
            .filter(|&c| !row.destroyed[c])
            .map(|c| row.capacity[c])
            .sum();
        if water > 0.0 && room > 0.0 {
            for c in (0..hull.compartments).filter(|&c| !row.destroyed[c]) {
                row.flooded[c] =
                    (row.flooded[c] + water * row.capacity[c] / room).min(row.capacity[c]);
            }
        }
    }
    // The bilge pumps empty the fullest compartment first (not a destroyed one, nor a
    // broken hull), together with the water the trim pump put overboard (`physics`).
    row.pumping = false;
    if !row.broken {
        let bilge = (pump_output * DT).min(row.flooded_total());
        row.pumping = bilge > 0.0;
        let mut left = pumped_out * hull.reserve + bilge;
        while left > 0.0 {
            let fullest = (0..hull.compartments)
                .filter(|&c| !row.destroyed[c] && row.flooded[c] > 0.0)
                .max_by(|&a, &b| row.flooded[a].total_cmp(&row.flooded[b]));
            let Some(c) = fullest else { break };
            let take = left.min(row.flooded[c]);
            row.flooded[c] -= take;
            left -= take;
        }
    }
    let keel = keel_of(row, &body);
    if let Some(crush) = crush
        && keel > crush
    {
        let max = row.depths.map_or(crush, |d| d.max).max(1.0);
        row.damage +=
            hull.hit_points * CRUSH_WEAR * ((keel - crush) / max).powf(CRUSH_EXPONENT) * DT;
        let warn = row
            .crush_warned
            .is_none_or(|t| (tick.0 - t.0) as f64 * DT >= CRUSH_WARNING_INTERVAL);
        if warn {
            row.crush_warned = Some(tick);
            events.push(SimEvent {
                tick,
                kind: SimEventKind::CrushDepth {
                    unit: id,
                    depth: keel,
                    crush,
                },
            });
        }
        if row.damage >= hull.hit_points && !row.broken {
            row.broken = true;
            row.damage = hull.hit_points;
            for c in 0..hull.compartments {
                row.inflow[c] += row.capacity[c] / BROKEN_FILL_TIME;
            }
        }
    }
}

/// Integrates flooding of a live unit, poses a flooding surface ship, and declares the
/// unit lost when the physics says so (ships: [`ship::Flood::loss`]; submarines: flooded
/// volume beyond the reserve buoyancy).
fn flood(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let keel = keel_of(&state.damage.rows[i], &state.bodies[i]);
    let keel_loss = state.damage.keel.loss_due(id, state.tick);
    let sections = state.damage.keel.has_sections(id);
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull else { return };
    let mode = match (hull.ship, row.flood.as_mut()) {
        (Some(m), Some(flood)) => {
            if flood.holes.is_empty() && row.flooded.iter().all(|w| *w <= 0.0) {
                return;
            }
            flood.step(&m, &mut row.flooded);
            let body = &mut state.bodies[i];
            body.position.y = -flood.sinkage;
            body.pitch = flood.trim;
            body.roll = flood.list;
            match flood.loss(&m) {
                Some(mode) => mode,
                None if keel_loss => LossMode::Break,
                None => return,
            }
        }
        _ => {
            // Leaks and breaches come in faster the deeper the boat (Torricelli).
            let pf = repair::pressure_factor(keel);
            for c in 0..hull.compartments {
                let q = row.inflow[c] + (row.leak[c] + row.breach[c]) * pf;
                row.flooded[c] = (row.flooded[c] + q * DT).min(row.capacity[c]);
            }
            if row.flooded_total() < hull.reserve {
                return;
            }
            LossMode::Founder
        }
    };
    row.loss = Some(mode);
    let body = state.bodies[i];
    // The reference point's height with the keel on the sea floor, where one is known.
    let keel = row.depths.map_or(hull.dims.draft, |d| d.datum());
    let on_floor = state
        .seabed
        .depth_at(body.position.x, body.position.z)
        .map(|f| keel - f);
    row.sinking = Some(Sinking::start(
        state.seed,
        state.tick,
        id,
        &hull.dims,
        &body,
        (mode, sections),
        on_floor,
    ));
    state.units[i].alive = false;
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::Sunk { unit: id },
    });
}

impl Sinking {
    /// The wreck's motion from its pose at the loss (`body`) and the loss mode: founder
    /// settles over 60 s + 0.02 s/t to deck awash, trimmed 8–20° by the heavier end and
    /// listed 5–20°; a plunge goes by its end in a third of that time, steepening to
    /// 35–60°; a capsize rolls her over to 150–175° in 30–70 s; a broken hull goes in
    /// 30–60 s, its heavier end first, 25–45°. *Guesses*; signs follow the pose, else a
    /// seeded coin. A broken hull whose model has sections (`sections`, the data's hull
    /// halves) stays level where it is for [`keel::SECTIONS_GONE`] while the sections roll
    /// over and go under on their own (drawn by the renderer), then goes down. The wreck comes to rest with its keel on the sea floor (`on_floor`: the
    /// reference point's height then, from `seabed`), else at [`WRECK_REST_DEPTH`]; in water
    /// shallower than the awash depth it settles onto the bottom with its upper works out
    /// of the water.
    fn start(
        seed: u64,
        tick: Tick,
        id: UnitId,
        d: &HullProfile,
        body: &Body,
        (mode, sections): (LossMode, bool),
        on_floor: Option<f64>,
    ) -> Self {
        let r1 = unit_random(seed, tick, id, 0x51_0001);
        let r2 = unit_random(seed, tick, id, 0x51_0002);
        let r3 = unit_random(seed, tick, id, 0x51_0003);
        let coin = |r: f64| if r < 0.5 { -1.0 } else { 1.0 };
        let trim_sign = if body.pitch.abs() > 1e-4 {
            body.pitch.signum()
        } else {
            coin(r1)
        };
        let list_sign = if body.roll.abs() > 1e-4 {
            body.roll.signum()
        } else {
            coin(r2)
        };
        let founder = (FOUNDER_BASE + FOUNDER_PER_TONNE * d.displacement).clamp(60.0, 600.0);
        let (seconds, trim, list) = match mode {
            LossMode::Founder => (
                founder,
                trim_sign * (8.0 + 12.0 * r1).to_radians(),
                list_sign * (5.0 + 15.0 * r2).to_radians(),
            ),
            LossMode::PlungeBow | LossMode::PlungeStern => (
                founder / 3.0,
                (if mode == LossMode::PlungeBow {
                    -1.0
                } else {
                    1.0
                }) * (35.0 + 25.0 * r1).to_radians(),
                list_sign * (3.0 + 12.0 * r2).to_radians(),
            ),
            LossMode::Capsize => (
                30.0 + 40.0 * r3,
                trim_sign * (3.0 + 7.0 * r1).to_radians(),
                list_sign * (150.0 + 25.0 * r2).to_radians(),
            ),
            LossMode::Break if sections => (keel::SECTIONS_GONE, 0.0, 0.0),
            LossMode::Break => (
                30.0 + 30.0 * r3,
                trim_sign * (25.0 + 20.0 * r1).to_radians(),
                list_sign * (5.0 + 15.0 * r2).to_radians(),
            ),
        };
        let y0 = body.position.y;
        let awash_y = if mode == LossMode::Break && sections {
            y0
        } else {
            -(d.freeboard() + 1.0)
        };
        let rest_y = match on_floor {
            // Keel on the floor, never above where she is now.
            Some(y) if y.is_finite() => y.min(y0),
            _ => -(WRECK_REST_DEPTH.max(-y0 + 50.0)),
        };
        Sinking {
            phase: Phase::Founder,
            since: tick,
            y0,
            pitch0: body.pitch,
            roll0: body.roll,
            trim,
            list,
            founder_seconds: seconds,
            awash_y: awash_y.max(rest_y),
            rest_y,
        }
    }
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Drives a lost unit's body: founder (settles to deck awash, trims and lists), plunge
/// (accelerates down to a terminal speed, trim steepens), rest.
fn sink_motion(state: &mut SimState, id: UnitId) {
    let i = id.index();
    let Some(mut s) = state.damage.rows[i].sinking else {
        return;
    };
    let body = &mut state.bodies[i];
    let t = state.tick.0.saturating_sub(s.since.0) as f64 * DT;
    body.speed *= (-DT / WRECK_SPEED_DECAY).exp();
    body.turn_rate = 0.0;
    body.position += body.forward() * body.speed * DT;
    match s.phase {
        Phase::Founder => {
            // Already below the awash depth: straight down (a broken hull with sections
            // stays at its depth, awash = start).
            if s.y0 < s.awash_y {
                s.phase = Phase::Plunge;
            } else {
                let k = smoothstep(t / s.founder_seconds);
                body.position.y = s.y0 + (s.awash_y - s.y0) * k;
                body.pitch = s.pitch0 + (s.trim - s.pitch0) * k;
                body.roll = s.roll0 + (s.list - s.roll0) * k;
                body.vertical_speed = 0.0;
                if t >= s.founder_seconds {
                    s.phase = Phase::Plunge;
                }
            }
        }
        Phase::Plunge => {
            body.vertical_speed =
                (body.vertical_speed - PLUNGE_ACCELERATION * DT).max(-PLUNGE_SPEED);
            body.position.y += body.vertical_speed * DT;
            let steep = if s.trim.abs() > 30f64.to_radians() {
                s.trim
            } else {
                (s.trim * 1.8).clamp(-40f64.to_radians(), 40f64.to_radians())
            };
            body.pitch += (steep - body.pitch) * (DT / 20.0);
            body.roll += (s.list - body.roll) * (DT / 20.0);
            if body.position.y <= s.rest_y {
                body.position.y = s.rest_y;
                body.vertical_speed = 0.0;
                s.phase = Phase::Rest;
            }
        }
        Phase::Rest => {
            body.vertical_speed = 0.0;
            body.speed = 0.0;
        }
    }
    state.damage.rows[i].sinking = Some(s);
}

/// Distance (m) from the hull of `unit` to `point` (`None` without a hull).
pub(crate) fn distance_to_hull(state: &SimState, unit: UnitId, point: DVec3) -> Option<f64> {
    let hull = state.damage.rows.get(unit.index())?.hull?;
    Some(hull_relation(&state.bodies[unit.index()], &hull.dims, point).0)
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
    fn random_is_deterministic() {
        let a = unit_random(7, Tick(10), UnitId(3), 1);
        assert_eq!(a, unit_random(7, Tick(10), UnitId(3), 1));
        assert_ne!(a, unit_random(7, Tick(11), UnitId(3), 1));
        assert!((0.0..1.0).contains(&a));
    }
}
