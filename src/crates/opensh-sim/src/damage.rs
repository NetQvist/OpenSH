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
//! this module then drives the wreck's motion through `bodies`. Damage zones from
//! `Zones.cfg` and the `.zon` boxes replace the uniform compartments later (see the doc).
//!
//! Submarines have the boat compartments of `Zones.cfg` instead (hit points, buoyancy share,
//! flooding time) with their repairable systems. Depth-charge explosions (an `Explosion`
//! matched by a `DepthChargeDetonated` of the same tick) act on them as a shock that depends
//! on the charge's damage record and the distance alone ([`boat_depth_charge_damage`]): it damages the hull, the nearest
//! compartments and their systems, holes them (water comes in past the zone's `Critic
//! Flotation` at the holed share of its `FloodingTime` rate, the original's rule; the
//! structure repair closes the hole), and destroys a compartment past its hit points (it
//! floods in its flooding time: the boat is lost). Below the crush depth,
//! which falls as the hull is damaged, the pressure breaks the hull.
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
mod hits;
pub mod keel;
pub mod overload;
pub mod repair;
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
    /// `h` of its strength fills at `h` × that rate ([`compartment_hole_inflow`]).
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
    /// Floodable volume that sinks the unit (m³).
    reserve: f64,
    /// Number of compartments.
    compartments: usize,
    /// Floodable volume of one compartment (m³; a boat's: half her reserve,
    /// [`LOST_COMPARTMENTS`], before the `Flotability` weights).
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
            capacity: if submarine {
                reserve / LOST_COMPARTMENTS
            } else {
                volume * (1.0 + RESERVE_SUBMARINE) * PERMEABILITY / compartments as f64
            },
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
    /// The part of `zone_damage` that opened the compartment to the sea (charge units;
    /// hits at or below the waterline, any hit submerged: [`Row::open_to_sea`]).
    hole: Vec<f64>,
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
    /// The hull's armour × the armour factor, held against a shell's penetration (`AP`;
    /// boats with their data loaded; 0 = every hit, [`equipment::HullArmour::threshold`]).
    armour: f64,
    /// The data's armour rule for the boat's equipment ([`equipment::Penetration`]).
    penetration: equipment::Penetration,
    /// First shell hit on the boat and the hull wear shells have done since
    /// ([`SHELL_WEAR_STOPGAP`]).
    shell_start: Option<Tick>,
    shell_wear: f64,
    /// Where each boat compartment ([`BOAT_COMPARTMENTS`] order) lies along the hull,
    /// metres forward of midships (`[aft, fore]`); `None`: the class has no such
    /// compartment (the Type II's and XXI's stern torpedo room). Equal lengths until the
    /// class's `.zon` is read ([`DamageState::set_compartment_spans`]); empty for ships.
    spans: Vec<Option<[f64; 2]>>,
    /// The zones outside the pressure hull ([`OUTER_ZONES`] order; `None`: the boat has no
    /// such place, as the Type II's and XXI's deck casing; all `None` for ships).
    outer: [Option<OuterZone>; 3],
    /// Damage of each outer zone (charge units, at most its hit points × [`ZONE_HP_SCALE`]).
    outer_damage: [f64; 3],
    /// Where each outer zone lies along the hull (metres forward of midships), from its
    /// `.zon` box ([`equipment::outer_spans`]); `None` without a box.
    outer_spans: [Option<[f64; 2]>; 3],
}

impl Row {
    fn new(hull: Option<Hull>, depths: Option<crate::physics::Depths>) -> Self {
        let n = hull.map_or(0, |h| h.compartments);
        let spans = match hull {
            Some(h) if h.submarine => equal_spans(h.dims.length, &[true; 8]).to_vec(),
            _ => Vec::new(),
        };
        let capacity = match hull {
            Some(Hull { ship: Some(m), .. }) => (0..n).map(|i| m.capacity(i)).collect(),
            Some(h) if h.submarine => boat_capacities(&h, &BOAT_COMPARTMENTS, &spans),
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
            hole: vec![0.0; n],
            destroyed: vec![false; n],
            flood_level: vec![FloodLevel::None; n],
            zones: if submarine_hull(hull) {
                BOAT_COMPARTMENTS.to_vec()
            } else {
                Vec::new()
            },
            depths,
            flood: hull.and_then(|h| h.ship).map(|m| ship::Flood::new(&m)),
            spans,
            outer: if submarine {
                OUTER_ZONES.map(Some)
            } else {
                [None; 3]
            },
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
        self.capacity = boat_capacities(&h, zones, &self.spans);
        for (f, c) in self.flooded.iter_mut().zip(&self.capacity) {
            *f = f.min(*c);
        }
    }

    /// Water in compartment `c`, share of its floodable volume 0..1 (0 for one that holds
    /// none: a compartment the boat lacks).
    pub(crate) fn fill(&self, c: usize) -> f64 {
        let cap = self.capacity.get(c).copied().unwrap_or(0.0);
        if cap > 0.0 {
            (self.flooded[c] / cap).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Whether the crew compartment `at` is destroyed or flooded to `share` of its capacity
    /// (false for rooms outside the pressure hull, absent rooms and ships).
    pub(crate) fn ruined(&self, at: crate::crew::Compartment, share: f64) -> bool {
        if self.hull.is_none_or(|h| !h.submarine) {
            return false;
        }
        let Some(c) =
            equipment::hull_index(at).filter(|&c| c < self.capacity.len() && self.present(c))
        else {
            return false;
        };
        self.destroyed[c] || self.flooded[c] >= share * self.capacity[c]
    }

    /// Whether boat compartment `c` exists on this boat (ships: every compartment).
    pub(crate) fn present(&self, c: usize) -> bool {
        self.spans.is_empty() || self.spans.get(c).is_some_and(Option::is_some)
    }

    /// The boat compartment `along` metres forward of midships: the one whose span holds
    /// it (the shortest where spans nest, as the Type II's radio room in its control
    /// room; on a bulkhead the forward one), else the nearest; `None` for ships.
    pub(crate) fn compartment_at(&self, along: f64) -> Option<usize> {
        let gap = |[lo, hi]: [f64; 2]| (lo - along).max(along - hi).max(0.0);
        self.spans
            .iter()
            .enumerate()
            .filter_map(|(c, s)| s.map(|s| (c, gap(s), s[1] - s[0])))
            // On a bulkhead the forward one (as equal lengths did).
            .min_by(|a, b| {
                a.1.total_cmp(&b.1)
                    .then(a.2.total_cmp(&b.2))
                    .then(b.0.cmp(&a.0))
            })
            .map(|(c, ..)| c)
    }

    /// Boat compartment `c` if the boat has it, else the nearest one it has (by its place
    /// in the stern-first order; the sea floor's stations, a stand-in fire zone).
    pub(crate) fn nearest_present(&self, c: usize) -> usize {
        if self.present(c) {
            return c;
        }
        (0..self.spans.len())
            .filter(|&k| self.present(k))
            .min_by_key(|&k| k.abs_diff(c))
            .unwrap_or(c)
    }

    /// Compartment zone `c` (the stock values for a row without its own).
    pub(crate) fn zone(&self, c: usize) -> &CompartmentZone {
        self.zones
            .get(c)
            .unwrap_or(&BOAT_COMPARTMENTS[c.min(BOAT_COMPARTMENTS.len() - 1)])
    }

    /// Damage share 0..1 of outer zone `k` (0 for one the boat lacks).
    pub(crate) fn outer_share(&self, k: usize) -> f64 {
        match self.outer.get(k).copied().flatten() {
            Some(z) if z.hit_points > 0.0 => {
                (self.outer_damage[k] / (z.hit_points * ZONE_HP_SCALE)).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    /// The pressure-hull compartment under outer zone `k`, which shares its blasts: the one
    /// under the middle of its `.zon` box, else the one under its location
    /// ([`equipment::host_index`]: the tower and the flak over the control room, the casing
    /// over the forward quarters), the nearest the boat has.
    pub(crate) fn outer_host(&self, k: usize) -> Option<usize> {
        let z = self.outer.get(k).copied().flatten()?;
        match self.outer_spans[k] {
            Some([lo, hi]) => self.compartment_at(0.5 * (lo + hi)),
            None => equipment::host_index(z.location).map(|c| self.nearest_present(c)),
        }
    }

    /// Adds `amount` (charge units) to outer zone `k`'s damage, at most its hit points (the
    /// zones are not `Destructible`: a wrecked tower stays a location, *data*);
    /// `CompartmentDamaged` with its location index (8 + `k`) when it was whole.
    pub(crate) fn damage_outer(
        &mut self,
        unit: UnitId,
        k: usize,
        amount: f64,
        tick: Tick,
        events: &mut Vec<SimEvent>,
    ) {
        let Some(z) = self.outer.get(k).copied().flatten() else {
            return;
        };
        if amount <= 0.0 {
            return;
        }
        let was = self.outer_damage[k];
        self.outer_damage[k] = (was + amount).min(z.hit_points * ZONE_HP_SCALE);
        if was <= 0.0 && self.outer_damage[k] > 0.0 {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::CompartmentDamaged {
                    unit,
                    compartment: (BOAT_COMPARTMENTS.len() + k) as u8,
                },
            });
        }
    }

    /// Damage `charge` (charge units, already added to `zone_damage`) to compartment `c`
    /// that holes it to the sea (shared by the shock and shell paths).
    pub(crate) fn open_to_sea(&mut self, c: usize, charge: f64) {
        if let Some(h) = self.hole.get_mut(c) {
            *h += charge.max(0.0);
        }
    }

    /// Share of compartment `c`'s strength that is holed (0..1): its hole, at most its
    /// damage (repairs close it with the structure), 1 once the compartment is wrecked.
    pub(crate) fn hole_share(&self, c: usize) -> f64 {
        let cap = self.zone(c).hit_points * ZONE_HP_SCALE;
        let damage = self.zone_damage.get(c).copied().unwrap_or(0.0);
        if cap <= 0.0 {
            return 0.0;
        }
        if damage >= cap {
            return 1.0;
        }
        let hole = self.hole.get(c).copied().unwrap_or(0.0);
        (hole.min(damage) / cap).clamp(0.0, 1.0)
    }

    /// Inflow through compartment `c`'s hole, the same at any depth (m³/s; the observer,
    /// 2026-12-13, the original's rule): none until the holed share passes the zone's
    /// `Critic Flotation`, nor into a compartment of `Flotability` 0; then the
    /// compartment fills at the holed share × its volume / `FloodingTime`. A destroyed
    /// compartment floods through its own `inflow` instead.
    pub(crate) fn hole_inflow(&self, c: usize) -> f64 {
        let zone = self.zone(c);
        let share = self.hole_share(c);
        if self.destroyed.get(c).copied().unwrap_or(true)
            || zone.flotability <= 0.0
            || share <= zone.critic_flotation
        {
            return 0.0;
        }
        self.capacity[c] * share / zone.flooding_time.max(1.0)
    }

    /// No repair work anywhere ([`repair::upkeep`]'s fast path): no leak, no hole letting
    /// water in, no structure damage in a compartment that stands or in a zone outside the
    /// hull, no damage on an item that is not destroyed. Every location's urgency is then 0
    /// and the team has nothing to do.
    pub(crate) fn nothing_to_repair(&self) -> bool {
        let n = self.zone_damage.len();
        !self.leak.iter().any(|&l| l > 0.0)
            && (0..n).all(|c| {
                (self.destroyed[c] || self.zone_damage[c] <= 0.0) && self.hole_inflow(c) <= 0.0
            })
            && !self.outer_damage.iter().any(|&d| d > 0.0)
            && self
                .item_damage
                .iter()
                .zip(&self.item_destroyed)
                .all(|(&d, &gone)| gone || d <= 0.0)
    }

    /// All sea water coming into compartment `c` (m³/s): its hole's at any depth (the observer,
    /// 2026-12-13: flooding does not get faster with depth), leaks and breaches at pressure
    /// factor `pf` ([`repair::pressure_factor`] of the keel depth).
    pub(crate) fn sea_inflow(&self, c: usize, pf: f64) -> f64 {
        self.inflow[c] + self.hole_inflow(c) + (self.leak[c] + self.breach[c]) * pf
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

/// Floodable volume of each boat compartment (m³): the hull's total split by the
/// `Flotability` shares of the compartments the boat has (`spans`; equal shares if they
/// sum to zero); a compartment she lacks holds none.
fn boat_capacities(h: &Hull, zones: &[CompartmentZone], spans: &[Option<[f64; 2]>]) -> Vec<f64> {
    let has = |c: usize| spans.is_empty() || spans.get(c).is_some_and(Option::is_some);
    let n = (0..zones.len()).filter(|&c| has(c)).count().max(1) as f64;
    let total: f64 = (0..zones.len())
        .filter(|&c| has(c))
        .map(|c| zones[c].flotability.max(0.0))
        .sum();
    zones
        .iter()
        .enumerate()
        .map(|(c, z)| {
            let share = if !has(c) {
                0.0
            } else if total > 0.0 {
                z.flotability.max(0.0) / total
            } else {
                1.0 / n
            };
            h.capacity * h.compartments as f64 * share
        })
        .collect()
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
#[derive(Debug, Clone, Default)]
pub struct DamageState {
    rows: Vec<Row>,
    /// Keel zones and hull sections from the data ([`keel`]).
    pub keel: keel::KeelState,
    /// The data's effect scale (the torpedo's record; set with the keel zones,
    /// `keel::equip_units`).
    pub scale: EffectScale,
}

/// Applies this tick's hits (from the event list: every event of this tick, also those a
/// caller queued before the step), flooding and sinking.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let mut scratch = std::mem::take(&mut state.scratch.damage);
    collect_hits(state, events, &mut scratch);
    let HitScratch { hits, damaged, .. } = &mut scratch;
    damaged.clear();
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
