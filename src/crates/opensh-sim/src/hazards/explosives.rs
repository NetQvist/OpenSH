//! Explosive scene objects (`documentation/simulation/hazards.md`, "Explosive objects"): an
//! object of the scene whose model carries the data's `Explossive` controller goes off once
//! when it is struck, damages the ships and boats in its radius and is gone.
//!
//! - **Which**: any object placed with [`HazardState::add_explosive`], its record read from
//!   its model's damage file ([`explosive_record`]: `AmmoDamageInfo` `MinEF`, `MaxEF`, `AP`,
//!   `MinRadius`, `MaxRadius`, `Explosion_Effect`, `Water_Effect`, *data*) and its body
//!   from its model ([`Explosive::from_model`]). The minefields' mines read the same record
//!   (`NavalMine.zon`) and keep their own rules (`contact`).
//! - **Struck**: a weapon going off within the object's body radius this tick (a shell's hit
//!   or burst, a torpedo's or bomb's hit, any other explosion that is not another
//!   explosive's: a mine's or a ship's cargo), a depth charge within its `explosion_range`
//!   (*data*) of the body, as it sets off mines, a hull touching it, or an aircraft flying
//!   into it (*ours*: the body radius is the model's, the data gives no trigger radius).
//! - **Once**: the struck objects are found first, from the tick's events before this pass
//!   and the hulls where they are, then each goes off in key order and leaves the scene in
//!   the same pass. An object is set off by its key only while it is in the list, so it
//!   cannot go off twice, and nothing refers to it once it is gone.
//! - **Blast**: an `Explosion` at the object and a blast for the damage model (the effect
//!   drawn between `MinEF` and `MaxEF`, applied by `damage` as a mine's: the record's
//!   fall-off out to `MaxRadius`, nothing past it), and its effect: `Water_Effect` for an
//!   object at or below the sea's surface, `Explosion_Effect` above it
//!   ([`HazardState::explosive_blasts`]).
//! - **No chains** (*ours*): an explosion never sets off another explosive. The strikes are
//!   read before any object of the pass goes off, and a mine's, a ship's cargo's or an
//!   object's own blast is never one of them; the mines' pass runs before this one, so an object's blast sets off
//!   no mine either.
//! - **Saved**: the keys of the objects gone ([`HazardState::explosives_gone`]); the objects
//!   themselves come back with the scenario's rebuild, and those gone are left out of it.

use glam::DVec3;
use opensh_vfs::Vfs;

use super::config::first_controller;
use super::{HazardState, MineBlast, tick::unit_hull};
use crate::event::{SimEvent, SimEventKind};
use crate::guns::data::AmmoDamage;
use crate::state::{SimState, UnitId, UnitKind};

/// The controller class of an explosive's record in a model's damage file.
pub const EXPLOSIVE_CONTROLLER: &str = "Explossive";

/// Salt of an explosive's effect draw (with the object's key and the tick).
const EXPLOSIVE_SALT: u64 = 0x4558_504C_4F53;
/// Two events this close (m) are at the same point (as the damage model matches an
/// `Explosion` with its blast).
const SAME_POINT: f64 = 0.5;

/// An explosive's record: the `Explossive` controller of its model's damage file.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ExplosiveRecord {
    /// `AmmoDamageInfo`: effect range, armour piercing and radii.
    pub damage: AmmoDamage,
    /// `Explosion_Effect`: the particle library's effect for a blast in the air (object id).
    pub explosion_effect: Option<u64>,
    /// `Water_Effect`: the particle library's effect for a blast in the water (object id).
    pub water_effect: Option<u64>,
}

impl ExplosiveRecord {
    /// The effect of a blast in the water (`Water_Effect`) or in the air
    /// (`Explosion_Effect`).
    pub fn effect_for(&self, in_water: bool) -> Option<u64> {
        if in_water {
            self.water_effect
        } else {
            self.explosion_effect
        }
    }
}

/// The explosive record of damage file `path` (its first `Explossive` controller with an
/// effect; `None` without one).
pub fn explosive_record(vfs: &Vfs, path: &str) -> Option<ExplosiveRecord> {
    first_controller(vfs, path, EXPLOSIVE_CONTROLLER, |t| {
        let damage = crate::guns::data::ammo_damage(t, "AmmoDamageInfo.");
        let id = |k: &str| {
            t.get(k)
                .and_then(opensh_formats::controllers::Value::as_id)
                .map(|id| id.0)
                .filter(|&id| id != 0)
        };
        (damage.max_effect > 0.0).then(|| ExplosiveRecord {
            damage,
            explosion_effect: id("Explosion_Effect"),
            water_effect: id("Water_Effect"),
        })
    })
}

/// An explosive object standing in the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Explosive {
    /// Stable key given by whoever places it (the same on every rebuild of the scenario).
    pub key: u64,
    /// Name (its class or the placing record), for the log.
    pub name: String,
    /// Centre of its body (mission frame).
    pub position: DVec3,
    /// Radius of its body (m): a weapon going off within it, or a hull or aircraft that
    /// comes within it, strikes it.
    pub radius: f64,
    /// Its record.
    pub record: ExplosiveRecord,
}

impl Explosive {
    /// The explosive of model `model` (`.dat`) at `position`: its record from the model's
    /// damage file (the `.zon` beside it) and its body radius from the geometry of the
    /// model's root node, measured as the minefields measure the mine (the farthest
    /// horizontal extent about the node's origin, cables left out). `None` when the model
    /// carries no explosive record or has no geometry.
    pub fn from_model(
        vfs: &Vfs,
        model: &str,
        key: u64,
        name: &str,
        position: DVec3,
    ) -> Option<Self> {
        let zon = vfs
            .companion(model, "zon")
            .unwrap_or_else(|| opensh_vfs::sibling(model, "zon"));
        let record = explosive_record(vfs, &zon)?;
        let radius = super::config::body_radius(vfs, model, None)?;
        Some(Self {
            key,
            name: name.to_string(),
            position,
            radius,
            record,
        })
    }

    /// True if a weapon going off at `p`, reaching `reach` (m) beyond the body, strikes it.
    fn struck_at(&self, p: DVec3, reach: f64) -> bool {
        p.distance(self.position) <= self.radius + reach
    }
}

/// An explosive object that went off this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExplosiveBlast {
    /// The object's key.
    pub key: u64,
    /// Where (mission frame).
    pub position: DVec3,
    /// Effect drawn within its record's `MinEF`..`MaxEF`.
    pub effect: f64,
    /// It went off at or below the sea's surface.
    pub in_water: bool,
    /// The particle effect to play (`Water_Effect` in the water, else `Explosion_Effect`).
    pub visual: Option<u64>,
}

impl HazardState {
    /// Places explosive `e`; false (and nothing placed) when an object with its key stands
    /// already or went off before (a detonated object stays gone, after a load too).
    pub fn add_explosive(&mut self, e: Explosive) -> bool {
        if self.explosives_gone.binary_search(&e.key).is_ok() {
            return false;
        }
        match self.explosives.binary_search_by_key(&e.key, |x| x.key) {
            Ok(_) => false,
            Err(at) => {
                self.explosives.insert(at, e);
                true
            }
        }
    }

    /// The explosive objects standing, by key.
    pub fn explosives(&self) -> &[Explosive] {
        &self.explosives
    }

    /// The keys of the explosive objects that went off, sorted.
    pub fn explosives_gone(&self) -> &[u64] {
        &self.explosives_gone
    }

    /// The explosive objects that went off this tick (the presentation plays their effect).
    pub fn explosive_blasts(&self) -> &[ExplosiveBlast] {
        &self.explosive_blasts
    }

    /// Drops the standing objects whose key is in `gone` (sorted), after a load.
    pub(super) fn drop_gone_explosives(&mut self) {
        let gone = &self.explosives_gone;
        self.explosives
            .retain(|e| gone.binary_search(&e.key).is_err());
    }
}

/// The points where a weapon went off in `events` (this tick's, before this pass) with the
/// reach (m) beyond an object's body at which each strikes it: shells' hits and bursts,
/// torpedoes', bombs' and land guns' hits and every other explosion (reach nil), and depth
/// charges (their `explosion_range`, *data*, as they set off mines). Left out: the blasts of
/// other explosives (a mine's, a ship's cargo going off).
fn strike_points(events: &[SimEvent]) -> Vec<(DVec3, f64)> {
    let explosives: Vec<DVec3> = events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::MineDetonated { position, .. }
            | SimEventKind::CargoExploded { position, .. } => Some(position),
            _ => None,
        })
        .collect();
    events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::Explosion { position, .. } => (!explosives
                .iter()
                .any(|m| m.distance(position) <= SAME_POINT))
            .then_some((position, 0.0)),
            SimEventKind::DepthChargeDetonated {
                position, range, ..
            } => Some((position, range.max(0.0))),
            SimEventKind::ShellHit { position, .. }
            | SimEventKind::ShellBurst { position, .. }
            | SimEventKind::LandShellHit { position, .. }
            | SimEventKind::TorpedoHit { position, .. }
            | SimEventKind::AirTorpedoHit { position, .. }
            | SimEventKind::HomingTorpedoHit { position, .. }
            | SimEventKind::StoreHit { position, .. } => Some((position, 0.0)),
            _ => None,
        })
        .collect()
}

/// The objects struck this tick, by key: by a weapon in `events[first..]`, a hull touching
/// one or an aircraft inside one.
fn struck(state: &SimState, events: &[SimEvent]) -> Vec<u64> {
    let points = strike_points(events);
    let hulls: Vec<_> = state
        .live_ids()
        .filter(|&id| state.detail.full(id))
        .filter_map(|id| unit_hull(state, id))
        .collect();
    let aircraft: Vec<DVec3> = state
        .live_ids()
        .filter(|&id| {
            let u = &state.units[id.index()];
            u.alive && !u.removed && u.kind == UnitKind::Aircraft
        })
        .map(|id| state.bodies[id.index()].position)
        .collect();
    state
        .hazards
        .explosives
        .iter()
        .filter(|e| {
            points.iter().any(|&(p, reach)| e.struck_at(p, reach))
                || hulls.iter().any(|h| h.touches(e.position, e.radius))
                || aircraft.iter().any(|&p| e.struck_at(p, 0.0))
        })
        .map(|e| e.key)
        .collect()
}

/// The explosive objects' pass of the tick (after the mines' blasts, before damage): finds
/// the objects struck by `events[first..]` and the hulls and aircraft, then sets each off
/// once, in key order.
pub(super) fn update(state: &mut SimState, first: usize, events: &mut Vec<SimEvent>) {
    state.hazards.explosive_blasts.clear();
    if state.hazards.explosives.is_empty() {
        return;
    }
    let keys = struck(state, &events[first.min(events.len())..]);
    for key in keys {
        set_off(state, key, events);
    }
}

/// Sets off the standing object `key`: it leaves the scene, its blast is drawn and handed to
/// the damage model, and an `Explosion` and an `ExplosiveDetonated` (its effect) are raised.
/// Nothing for a key not standing.
fn set_off(state: &mut SimState, key: u64, events: &mut Vec<SimEvent>) {
    let h = &mut state.hazards;
    let Ok(at) = h.explosives.binary_search_by_key(&key, |e| e.key) else {
        return;
    };
    let e = h.explosives.remove(at);
    if let Err(g) = h.explosives_gone.binary_search(&key) {
        h.explosives_gone.insert(g, key);
    }
    let damage = e.record.damage;
    let roll = crate::rng::unit_random(
        state.seed ^ key,
        state.tick,
        UnitId(u32::MAX),
        crate::rng::Stream::MineContact.salt() ^ EXPLOSIVE_SALT,
    );
    let effect = damage.min_effect + (damage.max_effect - damage.min_effect) * roll;
    let in_water = e.position.y <= 0.0;
    h.blasts.push(MineBlast {
        position: e.position,
        effect,
        damage,
    });
    let visual = e.record.effect_for(in_water);
    h.explosive_blasts.push(ExplosiveBlast {
        key,
        position: e.position,
        effect,
        in_water,
        visual,
    });
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::Explosion {
            position: e.position,
            strength: state.damage.scale.charge(effect),
        },
    });
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::ExplosiveDetonated {
            key,
            position: e.position,
            in_water,
            effect: visual,
        },
    });
    tracing::debug!(key, name = %e.name, "explosive object set off");
}
