//! The collision hulls of the classes from the data (owner: collision).
//!
//! A class's hull is the set of its model's `.zon` damage boxes (`notes/formats/zon.md`:
//! the `…ZonesCtrl` `Boxes[]`, placed in model space through the paired `.dat`'s node chain
//! as the fire zones and the keel read them, `fire::data::placed_boxes`): axis-aligned in
//! model space (engine frame, metres: +X starboard, +Y up, −Z bow), each with its zone id
//! (`Zones.cfg` `[Zones List]`). A class without boxes keeps the box of its cfg hull
//! (`collision`'s `Shape`). Its `ColisionableObject`'s `Rebound` (`notes/formats/zon.md`)
//! is the hull's restitution.

use std::collections::HashMap;
use std::sync::Arc;

use glam::DVec3;
use opensh_vfs::Vfs;

use crate::fire::data::placed_boxes;
use crate::state::{ClassId, ClassParams, SimState, UnitId, UnitKind};

/// Boxes thinner than this on any axis (m) are left out: markers, not hull (*ours*).
pub const MIN_BOX: f64 = 0.05;
/// A box reaching further from the model's centre line than this many half beams of the
/// cfg hull, or further fore or aft than this many half lengths, is left out (*ours*: a
/// few models carry a box far off the hull, a 100 m destroyer one 28 m to starboard, a
/// barrier piece one 630 m long).
pub const REACH_BEAMS: f64 = 1.5;
/// … half lengths.
pub const REACH_LENGTHS: f64 = 1.2;
/// The boxes are the hull only if they reach this share of the cfg draught below the
/// waterline (*ours*: the stock and pack Type II boats' boxes all lie 4–5 m above it, a
/// placement this reading does not get right; such a class keeps its cfg box).
pub const KEEL_REACH: f64 = 0.25;

/// One box of a hull (model space).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullBox {
    /// Zone id (`Zones.cfg` `[Zones List]`), `None` for a box of no zone (type −1).
    pub zone: Option<u32>,
    /// Centre.
    pub centre: DVec3,
    /// Half extents.
    pub half: DVec3,
}

/// The collision hull of a class: its boxes and their bound (model space).
#[derive(Debug, Clone, PartialEq)]
pub struct HullShape {
    /// The boxes, in the data's order.
    pub boxes: Vec<HullBox>,
    /// Lower corner of the bound of every box.
    pub lo: DVec3,
    /// Upper corner of the bound.
    pub hi: DVec3,
}

/// What the data gives a class's collisions: its boxes (`None`: the cfg box) and its
/// restitution.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HullData {
    /// The boxes.
    pub shape: Option<HullShape>,
    /// `ColisionableObject` `Rebound` (0..1; stock and packs 0.45 on nearly every hull,
    /// *data*, read as the coefficient of restitution, Likely by its name).
    pub rebound: Option<f64>,
}

impl HullData {
    /// The data of `model` (`.dat` path) for a hull of cfg length `length` and beam
    /// `beam` and draught `draught` (m).
    pub fn load(vfs: &Vfs, model: &str, length: f64, beam: f64, draught: f64) -> Self {
        let rebound = crate::damage::equipment::colisionable_object(vfs, model)
            .and_then(|t| t.number("Rebound"))
            .filter(|r| (0.0..=1.0).contains(r));
        Self {
            shape: HullShape::load(vfs, model, length, beam, draught),
            rebound,
        }
    }
}

impl HullShape {
    /// A hull of `boxes`; `None` without any.
    pub fn new(boxes: Vec<HullBox>) -> Option<Self> {
        if boxes.is_empty() {
            return None;
        }
        let lo = boxes
            .iter()
            .fold(DVec3::splat(f64::MAX), |m, b| m.min(b.centre - b.half));
        let hi = boxes
            .iter()
            .fold(DVec3::splat(f64::MIN), |m, b| m.max(b.centre + b.half));
        Some(Self { boxes, lo, hi })
    }

    /// The hull of `model` (`.dat` path; the `.zon` beside it) for a cfg hull of `length`,
    /// `beam` and `draught` (m): every damage box of its `.zon` of finite size, at least
    /// [`MIN_BOX`] on each axis, within [`REACH_BEAMS`] and [`REACH_LENGTHS`] of the cfg
    /// hull; `None` without any or when they do not reach [`KEEL_REACH`] of the draught
    /// under the waterline.
    pub fn load(vfs: &Vfs, model: &str, length: f64, beam: f64, draught: f64) -> Option<Self> {
        let (across, along) = (REACH_BEAMS * beam / 2.0, REACH_LENGTHS * length / 2.0);
        let boxes = placed_boxes(vfs, model)
            .into_iter()
            .filter(|b| b.lo.is_finite() && b.hi.is_finite())
            .filter(|b| (b.hi - b.lo).min_element() >= MIN_BOX)
            .filter(|b| {
                b.lo.x.abs().max(b.hi.x.abs()) <= across && b.lo.z.abs().max(b.hi.z.abs()) <= along
            })
            .map(|b| HullBox {
                zone: u32::try_from(b.zone).ok(),
                centre: (b.lo + b.hi) / 2.0,
                half: (b.hi - b.lo) / 2.0,
            })
            .collect();
        Self::new(boxes).filter(|h| h.lo.y <= -KEEL_REACH * draught)
    }
}

/// The collision data of the classes in play (loaded by [`equip`]; not saved: a restore
/// equips again).
#[derive(Debug, Clone, Default)]
pub struct Hulls {
    /// By model path.
    models: HashMap<String, Arc<HullData>>,
    /// By class id (`None`: not equipped, the cfg box and the default restitution).
    classes: Vec<Option<Arc<HullData>>>,
}

impl Hulls {
    /// The collision data of a class (`None`: not equipped).
    pub fn of_class(&self, class: ClassId) -> Option<&Arc<HullData>> {
        self.classes.get(class.0 as usize)?.as_ref()
    }

    /// Sets a class's collision data (tests; [`equip`] for the data's).
    pub fn set(&mut self, class: ClassId, data: HullData) {
        let i = class.0 as usize;
        if self.classes.len() <= i {
            self.classes.resize(i + 1, None);
        }
        self.classes[i] = Some(Arc::new(data));
    }
}

/// Gives every ship and submarine class in play the hull of its model (cached per model).
pub fn equip(vfs: &Vfs, state: &mut SimState) {
    state.collisions.factor = collision_factor(vfs);
    let ids: Vec<UnitId> = state.ids().collect();
    equip_units(vfs, state, &ids);
}

/// `Zones.cfg` `[Global Params]` `Collision Factor`, else [`super::COLLISION_FACTOR`] (no set
/// has the line; twoteam/behaviour_spec_two_team.md 6.18 (D)).
pub fn collision_factor(vfs: &Vfs) -> f64 {
    let bytes = vfs.read(crate::fire::data::ZONES_CFG).unwrap_or_default();
    opensh_formats::ini::Ini::parse(&bytes, opensh_formats::ini::Comments::Inline)
        .section("Global Params")
        .and_then(|g| g.get_f64("Collision Factor"))
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(super::COLLISION_FACTOR)
}

/// [`equip`] for the classes of some units (groups added later, a restore).
pub fn equip_units(vfs: &Vfs, state: &mut SimState, ids: &[UnitId]) {
    for &id in ids {
        let unit = &state.units[id.index()];
        if !matches!(unit.kind, UnitKind::Ship | UnitKind::Submarine) {
            continue;
        }
        let class = unit.class;
        let i = class.0 as usize;
        let hulls = &state.collisions.hulls;
        if hulls.classes.get(i).is_some_and(Option::is_some) {
            continue;
        }
        let class = &state.classes[i];
        let model = class.model.clone();
        let hull = match &class.params {
            ClassParams::Ship(p) => p.hull,
            ClassParams::Submarine(p) => p.ship.hull,
            _ => continue,
        };
        let hulls = &mut state.collisions.hulls;
        let data = hulls
            .models
            .entry(model.clone())
            .or_insert_with(|| {
                Arc::new(HullData::load(
                    vfs,
                    &model,
                    hull.length,
                    hull.beam,
                    hull.draught,
                ))
            })
            .clone();
        if hulls.classes.len() <= i {
            hulls.classes.resize(i + 1, None);
        }
        hulls.classes[i] = Some(data);
    }
}
