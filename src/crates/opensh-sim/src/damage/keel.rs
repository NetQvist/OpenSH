//! The keel and the break sections of a ship, from the data (owner: damage).
//!
//! - `data/Zones.cfg` (`notes/content/rules/damage-zones.md`): the zones whose `Category` is
//!   `Keel` (the merchants', escorts', small merchants' keel zones), with their `HitPoints`,
//!   `Multiplier` and `Critical Chance`.
//! - The unit's `.zon` (`notes/formats/zon.md`): the `…ZonesCtrl` boxes of those zones,
//!   placed in model space (engine frame, metres: +X starboard, +Y up, −Z bow) through the
//!   paired `.dat`'s node chain.
//! - The `.dat`'s hidden hull halves `<hull>_F` and `<hull>_B` (`notes/formats/dat/unit-assembly.md`,
//!   "Hidden hull halves"): the sections a broken hull falls into; the keel boxes hang
//!   under them.
//!
//! The break rule ([`KeelState::load`], `documentation/simulation/damage.md`, "Damage"): a
//! hit's effect on a keel box (the damage model's falloff from the box: full within the
//! contact radius; converted to the data's effect units, one torpedo = 150), times the
//! zone's `Multiplier`, against the zone's `HitPoints`; the hits on a box add up (the hit
//! points are a pool). Contact hits, under-keel detonations and cargo explosions inside
//! the ship load the keel.

use std::collections::HashMap;
use std::sync::Arc;

use glam::{DVec3, Mat4, Vec3};
use opensh_formats::ini::{Comments, Ini};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::guns::data::tree;
use crate::state::{SimState, UnitId, UnitKind};
use crate::time::Tick;
pub mod halves;
mod save;

pub use halves::{Half, Halves};

/// The zones file.
pub const ZONES_CFG: &str = "data/Zones.cfg";

/// The 2D compartment category of keel zones (`Zones.cfg` `Category`).
pub const KEEL_CATEGORY: &str = "Keel";

/// One keel zone of `Zones.cfg`.
#[derive(Debug, Clone, PartialEq)]
pub struct KeelZone {
    /// Section name.
    pub name: String,
    /// `HitPoints` (effect units).
    pub hit_points: f64,
    /// `Multiplier` on hits to the zone.
    pub multiplier: f64,
    /// `Critical Chance` (0 when the zone is not `Critical`).
    pub critical_chance: f64,
}

/// The keel zones of a `Zones.cfg`, by zone id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeelTable {
    /// Keel zones by id (`[Zones List]` index).
    pub zones: HashMap<u32, KeelZone>,
    /// The set's effect scale (the torpedo's record; [`Self::load`] reads it).
    pub scale: super::EffectScale,
    /// The armour rule of `[Global Params]` (the ships' hull armour bar, [`equip_units`]).
    pub penetration: super::equipment::Penetration,
}

impl KeelTable {
    /// Parses a `Zones.cfg` (never fails; no keel zones on bad input).
    pub fn parse(bytes: &[u8]) -> Self {
        let ini = Ini::parse(bytes, Comments::Inline);
        let mut table = Self {
            penetration: super::equipment::Penetration::from_ini(&ini),
            ..Self::default()
        };
        let Some(list) = ini.section("Zones List") else {
            return table;
        };
        for (key, name) in list.pairs() {
            let Ok(id) = key.trim().parse::<u32>() else {
                continue;
            };
            let Some(s) = ini.section(name.trim()) else {
                continue;
            };
            let keel = s
                .get("Category")
                .is_some_and(|c| c.trim().eq_ignore_ascii_case(KEEL_CATEGORY));
            if !keel {
                continue;
            }
            let yes = |k: &str| {
                s.get(k)
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case("Yes"))
            };
            let chance = s
                .get_f64("Critical Chance")
                .filter(|v| v.is_finite())
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            table.zones.insert(
                id,
                KeelZone {
                    name: s.name.clone(),
                    hit_points: s
                        .get_f64("HitPoints")
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .unwrap_or(1.0),
                    multiplier: s
                        .get_f64("Multiplier")
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .unwrap_or(1.0),
                    critical_chance: if yes("Critical") { chance } else { 0.0 },
                },
            );
        }
        table
    }

    /// Reads `data/Zones.cfg`; missing: no keel zones (no ship breaks by the keel rule).
    /// Also reads the set's effect scale ([`super::EffectScale::load`]).
    pub fn load(vfs: &Vfs) -> Self {
        let mut table = match vfs.read(ZONES_CFG) {
            Ok(bytes) => Self::parse(&bytes),
            Err(e) => {
                tracing::debug!(error = %e, "zones file not read; no keel zones");
                Self::default()
            }
        };
        table.scale = super::EffectScale::load(vfs);
        table
    }
}

/// A section of a hull: the hidden halves of the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    /// The whole hull (the root mesh).
    Whole,
    /// The fore half (`<hull>_F`).
    Fore,
    /// The aft half (`<hull>_B`).
    Aft,
}

/// A keel box in model space (engine frame, metres).
#[derive(Debug, Clone, PartialEq)]
pub struct KeelBox {
    /// Zone id (`Zones.cfg`).
    pub zone: u32,
    /// The section whose node carries the box.
    pub section: Section,
    /// Box centre.
    pub centre: DVec3,
    /// Half extents.
    pub half: DVec3,
}

impl KeelBox {
    /// Distance from a model-space point to the box (0 inside).
    pub fn distance(&self, p: DVec3) -> f64 {
        ((p - self.centre).abs() - self.half)
            .max(DVec3::ZERO)
            .length()
    }
}

/// A hull section's extent along the model's z axis (metres, −Z bow).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectionSpan {
    /// The section.
    pub section: Section,
    /// Forward end (smaller z).
    pub z_fore: f64,
    /// Aft end.
    pub z_aft: f64,
}

/// What a class's data says about its keel and how its hull breaks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeelData {
    /// The keel boxes with their zones.
    pub boxes: Vec<KeelBox>,
    /// Their zones' values by id.
    pub zones: HashMap<u32, KeelZone>,
    /// The hull halves' extents (empty without both halves).
    pub sections: Vec<SectionSpan>,
    /// Model z where the halves meet (`None` without both).
    pub break_z: Option<f64>,
    /// The set's effect scale: charges to the zones' effect units.
    pub scale: super::EffectScale,
    /// The hull's `ArmorLevel` (the `.zon`'s hull `ColisionableObject`, *data*: stock
    /// `NKC3` 15, a battleship 90; [`super::equipment::HullArmour::load`]), `None` without.
    pub armour: Option<f64>,
}

impl KeelData {
    /// True if the class has keel boxes.
    pub fn has_keel(&self) -> bool {
        !self.boxes.is_empty()
    }

    /// Whether an explosion of `charge` (damage-model units) at model-space `point` breaks
    /// the keel: the most stressed keel box's effect × multiplier reaches its hit points.
    /// Returns that box's index and the ratio (effect × multiplier / hit points).
    pub fn strain(&self, point: DVec3, charge: f64) -> Option<(usize, f64)> {
        self.boxes
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                let z = self.zones.get(&b.zone)?;
                let e = self
                    .scale
                    .effect(super::explosion_effect(charge, b.distance(point)));
                Some((i, e * z.multiplier / z.hit_points))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// True if an explosion of `charge` at model-space `point` breaks the keel.
    pub fn breaks(&self, point: DVec3, charge: f64) -> bool {
        self.strain(point, charge).is_some_and(|(_, r)| r >= 1.0)
    }

    /// The section a model-space z falls in (`Whole` without halves).
    pub fn section_at(&self, z: f64) -> Section {
        match self.break_z {
            Some(b) if z < b => Section::Fore,
            Some(_) => Section::Aft,
            None => Section::Whole,
        }
    }
}

/// Seconds from the hit that breaks a keel to the loss of the ship: a C2 hit amidships by
/// one torpedo breaks in two, "Enemy Unit Destroyed", within about 2 s of the impact (tuned).
pub const BREAK_LOSS_DELAY: f64 = 2.0;

/// Time constant (s) in which the halves of a broken hull lose their way (*guess*;
/// the observed C2, under way at 7 kn when she broke, left her overturned part beside the
/// oil burning where she broke; a whole hulk loses hers by her own resistance).
pub const SECTIONS_SPEED_DECAY: f64 = 6.0;

/// Burn zones within this distance of the hit that breaks a keel catch fire at once as big
/// fires (m; *guess* fitted to the observation of 2026-12-12: fire and smoke on the break
/// within 2 s, three burning pieces by 10 s).
pub const BREAK_FIRE_REACH: f64 = 15.0;
/// Their intensity (0..1; *guess*, the same observation: big flames at once).
pub const BREAK_FIRE_INTENSITY: f64 = 0.8;

/// Keel data per unit (owner: damage; loaded by [`equip`]).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct KeelState {
    /// `Zones.cfg`'s keel zones (set by [`equip`]).
    #[serde(skip)]
    pub table: Option<Arc<KeelTable>>,
    #[serde(skip)]
    classes: HashMap<String, Arc<KeelData>>,
    #[serde(skip)]
    units: Vec<Option<Arc<KeelData>>>,
    loss_at: Vec<Option<Tick>>,
    /// Strain taken so far per keel box of each unit (the zone's hit points are a pool).
    taken: Vec<Vec<f64>>,
    /// The zones' flotation values and the warhead's reach (set by [`equip`]).
    #[serde(skip)]
    float_table: Option<Arc<(super::flotation::FloatTable, super::flotation::Reach)>>,
    /// Flotation plans per model (`None`: the model has none).
    #[serde(skip)]
    plan_classes: HashMap<String, Option<Arc<super::flotation::FloatPlan>>>,
    /// Each unit's flotation plan ([`super::flotation`]; `None`: she floods by her holes).
    #[serde(skip)]
    plans: Vec<Option<Arc<super::flotation::FloatPlan>>>,
    /// The two halves of each ship broken in two, while either is still in the water
    /// ([`halves`]).
    halves: Vec<Option<Halves>>,
}

impl KeelState {
    /// Adds the row of a new unit (no keel data until [`equip`]).
    pub fn on_spawn(&mut self) {
        self.units.push(None);
        self.loss_at.push(None);
        self.taken.push(Vec::new());
        self.plans.push(None);
        self.halves.push(None);
    }

    /// The keel data of a unit.
    pub fn of(&self, id: UnitId) -> Option<&KeelData> {
        self.units.get(id.index())?.as_deref()
    }

    /// The flotation plan of a unit (`None`: she floods by her holes).
    pub fn plan(&self, id: UnitId) -> Option<Arc<super::flotation::FloatPlan>> {
        self.plans.get(id.index())?.clone()
    }

    /// [`Self::plan`] borrowed.
    pub fn plan_ref(&self, id: UnitId) -> Option<&super::flotation::FloatPlan> {
        self.plans.get(id.index())?.as_deref()
    }

    /// The halves of a ship broken in two, while either is in the water.
    pub fn halves(&self, id: UnitId) -> Option<&Halves> {
        self.halves.get(id.index())?.as_ref()
    }

    /// [`Self::halves`], to step them.
    pub(crate) fn halves_mut(&mut self, id: UnitId) -> Option<&mut Option<Halves>> {
        self.halves.get_mut(id.index())
    }

    /// Splits a ship into her two halves ([`Halves::split`]).
    pub(crate) fn split(&mut self, id: UnitId, halves: Halves) {
        if let Some(slot) = self.halves.get_mut(id.index()) {
            *slot = Some(halves);
        }
    }

    /// Sets a unit's keel data (tests and scripts; [`equip`] for the data's).
    pub fn set(&mut self, id: UnitId, data: KeelData) {
        if let Some(slot) = self.units.get_mut(id.index()) {
            *slot = Some(Arc::new(data));
        }
        if let Some(t) = self.taken.get_mut(id.index()) {
            t.clear();
        }
    }

    /// Sets a unit's flotation plan (tests and scripts; [`equip`] for the data's). The
    /// ship's zone state is set with it ([`super::DamageState::fit_flotation`]).
    pub(crate) fn set_plan(&mut self, id: UnitId, plan: Option<Arc<super::flotation::FloatPlan>>) {
        if let Some(slot) = self.plans.get_mut(id.index()) {
            *slot = plan;
        }
    }

    /// Frees the keel strain of a unit taken out of the scenario for good (its keel data
    /// is the class's, shared).
    pub(crate) fn release(&mut self, id: UnitId) {
        if let Some(t) = self.taken.get_mut(id.index()) {
            *t = Vec::new();
        }
        if let Some(h) = self.halves.get_mut(id.index()) {
            *h = None;
        }
    }

    /// Loads a unit's keel with an explosion of `charge` at model-space `point`: every box
    /// adds its strain ([`KeelData`]'s effect × multiplier / hit points) to what it has
    /// taken (the zone's `HitPoints` are a pool that hits use up, *data reading, Likely*).
    /// Returns the most loaded box's total (≥ 1: the keel breaks), `None` without keel
    /// data.
    pub fn load(&mut self, id: UnitId, point: DVec3, charge: f64) -> Option<f64> {
        let data = self.units.get(id.index())?.clone()?;
        let taken = self.taken.get_mut(id.index())?;
        taken.resize(data.boxes.len(), 0.0);
        let mut most = 0.0f64;
        for (b, t) in data.boxes.iter().zip(taken.iter_mut()) {
            let Some(z) = data.zones.get(&b.zone) else {
                continue;
            };
            let e = data
                .scale
                .effect(super::explosion_effect(charge, b.distance(point)));
            *t += e * z.multiplier / z.hit_points;
            most = most.max(*t);
        }
        Some(most)
    }

    /// Loads a unit's keel with a blow whose effect at each box (effect units, the data's
    /// scale) `effect(zone id, distance from model-space point to the box)` gives: every box
    /// adds effect / hit points to what it has taken, with no `Multiplier` (a collision's
    /// figure is taken off the zone's `HitPoints` as it stands,
    /// twoteam/behaviour_spec_two_team.md 6.18 (A), round 9). Used by a collision's small
    /// blast (`damage::keel_collision`). Returns the most loaded box's total, `None` without
    /// keel data.
    pub fn load_with(
        &mut self,
        id: UnitId,
        point: DVec3,
        effect: impl Fn(u32, f64) -> f64,
    ) -> Option<f64> {
        let data = self.units.get(id.index())?.clone()?;
        let taken = self.taken.get_mut(id.index())?;
        taken.resize(data.boxes.len(), 0.0);
        let mut most = 0.0f64;
        for (b, t) in data.boxes.iter().zip(taken.iter_mut()) {
            let Some(z) = data.zones.get(&b.zone) else {
                continue;
            };
            let e = effect(b.zone, b.distance(point)).max(0.0);
            *t += e / z.hit_points;
            most = most.max(*t);
        }
        Some(most)
    }

    /// The most loaded keel box's strain so far (0 without keel data or hits).
    pub fn taken(&self, id: UnitId) -> f64 {
        self.taken
            .get(id.index())
            .map_or(0.0, |t| t.iter().copied().fold(0.0, f64::max))
    }

    /// True if a unit's model has hull halves (it breaks into sections).
    pub fn has_sections(&self, id: UnitId) -> bool {
        self.of(id).is_some_and(|k| k.break_z.is_some())
    }

    /// Marks a unit's keel broken at `tick`: it is lost [`BREAK_LOSS_DELAY`] later (the
    /// first break counts).
    pub(crate) fn broke(&mut self, id: UnitId, tick: Tick) {
        if let Some(slot) = self.loss_at.get_mut(id.index())
            && slot.is_none()
        {
            *slot = Some(Tick::from_seconds(tick.seconds() + BREAK_LOSS_DELAY));
        }
    }

    /// True once a unit's keel has broken.
    pub fn is_broken(&self, id: UnitId) -> bool {
        self.loss_at.get(id.index()).copied().flatten().is_some()
    }

    /// True once a broken keel's loss is due.
    pub fn loss_due(&self, id: UnitId, now: Tick) -> bool {
        self.loss_at
            .get(id.index())
            .copied()
            .flatten()
            .is_some_and(|t| now >= t)
    }
}

/// Loads the keel zones once and gives every ship the keel data of its class (cached per
/// model).
pub fn equip(vfs: &Vfs, state: &mut SimState) {
    let ids: Vec<UnitId> = state.ids().collect();
    equip_units(vfs, state, &ids);
}

/// [`equip`] for some units (groups added later).
pub fn equip_units(vfs: &Vfs, state: &mut SimState, ids: &[UnitId]) {
    let table = state
        .damage
        .keel
        .table
        .get_or_insert_with(|| Arc::new(KeelTable::load(vfs)))
        .clone();
    state.damage.scale = table.scale;
    let floats = state
        .damage
        .keel
        .float_table
        .get_or_insert_with(|| {
            Arc::new((
                super::flotation::FloatTable::load(vfs),
                super::flotation::Reach::load(vfs),
            ))
        })
        .clone();
    for &id in ids {
        if state.units[id.index()].kind != UnitKind::Ship {
            continue;
        }
        let model = state.class_of(id).model.clone();
        let keel = &mut state.damage.keel;
        let data = keel
            .classes
            .entry(model.clone())
            .or_insert_with(|| {
                let mut data = keel_of(vfs, &table, &model);
                data.armour = super::equipment::HullArmour::load(vfs, &model).map(|a| a.level);
                Arc::new(data)
            })
            .clone();
        if let Some(slot) = keel.units.get_mut(id.index()) {
            *slot = data.has_keel().then(|| data.clone());
        }
        // The hull's zones, where the data marks out her buoyant spaces: she then floods by
        // them ([`super::flotation`]).
        let plan = keel
            .plan_classes
            .entry(model.clone())
            .or_insert_with(|| {
                super::flotation::plan_of(vfs, &floats.0, &model, floats.1, data.break_z)
                    .map(Arc::new)
            })
            .clone();
        keel.set_plan(id, plan.clone());
        state.damage.fit_flotation(id, plan.as_deref());
        // Ships have a hull armour level as boats do (twoteam/behaviour_spec_two_team.md 6.8
        // (A), round 5): the cargo blasts' bar ([`super::explode`]).
        if let Some(level) = data.armour {
            state.damage.set_ship_armour(id, level, table.penetration);
        }
    }
}

/// The keel data of a model (`data/…/<unit>.dat`); empty without a `.zon` or keel zones.
pub fn keel_of(vfs: &Vfs, table: &KeelTable, model: &str) -> KeelData {
    let mut out = KeelData {
        scale: table.scale,
        ..KeelData::default()
    };
    let Some(zon_path) = opensh_vfs::sibling_of(model, "dat", "zon") else {
        return out;
    };
    // Shared with the unit's other readers during a load (`opensh_assets::shared::unit_scene`).
    let Ok(dat) = opensh_assets::shared::unit_scene(vfs, model) else {
        return out;
    };
    let halves = halves(&dat);
    out.sections = halves.0;
    out.break_z = halves.1;
    let Ok(zon) = opensh_assets::shared::unit_scene(vfs, &zon_path) else {
        return out;
    };
    for c in zon
        .controllers
        .iter()
        .filter(|c| c.class.ends_with("ZonesCtrl"))
    {
        let Some(t) = tree(c) else { continue };
        let Some(boxes) = t.get("Boxes").and_then(|v| v.as_array()) else {
            continue;
        };
        let Some(place) = node_transform(&dat, c.target) else {
            continue;
        };
        let section = section_of(&dat, c.target);
        for b in boxes {
            let (Some(min), Some(max), Some(ty)) = (
                b.get("Min").and_then(|v| v.as_vec3()),
                b.get("Max").and_then(|v| v.as_vec3()),
                b.get("Type").and_then(|v| v.as_i32()),
            ) else {
                continue;
            };
            let Ok(id) = u32::try_from(ty) else { continue };
            let Some(zone) = table.zones.get(&id) else {
                continue;
            };
            let (lo, hi) = placed_box(place, min, max);
            out.zones.entry(id).or_insert_with(|| zone.clone());
            out.boxes.push(KeelBox {
                zone: id,
                section,
                centre: (lo + hi) / 2.0,
                half: (hi - lo) / 2.0,
            });
        }
    }
    out
}

/// Whether a node's name marks a hull half of its parent (`<parent>_F` / `<parent>_B`).
fn half_of_name(name: &str, parent: &str) -> Option<Section> {
    let lower = name.to_ascii_lowercase();
    let stem = lower.get(..lower.len().checked_sub(2)?)?;
    if stem != parent.to_ascii_lowercase() {
        return None;
    }
    if lower.ends_with("_f") {
        Some(Section::Fore)
    } else if lower.ends_with("_b") {
        Some(Section::Aft)
    } else {
        None
    }
}

/// The section a node belongs to: the half it is or hangs under, else the whole hull.
fn section_of(scene: &Scene, id: opensh_formats::container::ObjectId) -> Section {
    let mut node = scene.node(id);
    for _ in 0..64 {
        let Some(n) = node else { break };
        let parent = scene.node(n.parent);
        if let (Some(name), Some(p)) = (scene.name(n.id), parent)
            && let Some(pname) = scene.name(p.id)
            && let Some(s) = half_of_name(name, pname)
        {
            return s;
        }
        node = parent;
    }
    Section::Whole
}

/// The hull halves' z extents (from their meshes) and where they meet.
fn halves(scene: &Scene) -> (Vec<SectionSpan>, Option<f64>) {
    let mut spans = Vec::new();
    for n in &scene.nodes {
        let (Some(name), Some(p)) = (scene.name(n.id), scene.node(n.parent)) else {
            continue;
        };
        let Some(pname) = scene.name(p.id) else {
            continue;
        };
        let Some(section) = half_of_name(name, pname) else {
            continue;
        };
        let Some(mesh) = scene.meshes.iter().find(|m| m.id == n.mesh) else {
            continue;
        };
        let Some(place) = node_transform(scene, n.id) else {
            continue;
        };
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for &v in &mesh.positions {
            let z = f64::from(place.transform_point3(opensh_assets::frame::point(v)).z);
            lo = lo.min(z);
            hi = hi.max(z);
        }
        if lo < hi {
            spans.push(SectionSpan {
                section,
                z_fore: lo,
                z_aft: hi,
            });
        }
    }
    let fore = spans.iter().find(|s| s.section == Section::Fore);
    let aft = spans.iter().find(|s| s.section == Section::Aft);
    let break_z = match (fore, aft) {
        (Some(f), Some(a)) => Some(0.5 * (f.z_aft + a.z_fore)),
        _ => None,
    };
    if break_z.is_none() {
        spans.clear();
    }
    (spans, break_z)
}

/// Engine-frame model transform of a node: its local transforms up the parent chain.
pub(super) fn node_transform(
    scene: &Scene,
    id: opensh_formats::container::ObjectId,
) -> Option<Mat4> {
    let mut node = scene.node(id)?;
    let mut m = opensh_assets::frame::local_transform(node.translation, node.rotation);
    for _ in 0..64 {
        let Some(parent) = scene.node(node.parent) else {
            return Some(m);
        };
        m = opensh_assets::frame::local_transform(parent.translation, parent.rotation) * m;
        node = parent;
    }
    Some(m)
}

/// A node-space box (original units, corners in any order) as a model-space AABB.
pub(super) fn placed_box(m: Mat4, a: [f32; 3], b: [f32; 3]) -> (DVec3, DVec3) {
    let mut lo = DVec3::splat(f64::MAX);
    let mut hi = DVec3::splat(f64::MIN);
    for k in 0..8 {
        let c = [
            if k & 1 == 0 { a[0] } else { b[0] },
            if k & 2 == 0 { a[1] } else { b[1] },
            if k & 4 == 0 { a[2] } else { b[2] },
        ];
        let p: Vec3 = m.transform_point3(opensh_assets::frame::point(c));
        let p = p.as_dvec3();
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "[Zones List]\r\n0=NKeel\r\n1=NFlot\r\n2=EKeel\r\n\r\n\
        [NKeel]\r\nHitPoints=120\r\nMultiplier=5\r\nCritical=Yes\r\nCritical Chance=0.05\r\nCategory=Keel\r\n\r\n\
        [NFlot]\r\nHitPoints=100\r\nMultiplier=1\r\n\r\n\
        [EKeel]\r\nHitPoints=200\r\nMultiplier=5\r\nCritical=No\r\nCategory= keel \r\n";

    #[test]
    fn parses_keel_zones() {
        let t = KeelTable::parse(CFG.as_bytes());
        assert_eq!(t.zones.len(), 2);
        assert_eq!(t.zones[&0].hit_points, 120.0);
        assert_eq!(t.zones[&0].multiplier, 5.0);
        assert_eq!(t.zones[&0].critical_chance, 0.05);
        assert_eq!(t.zones[&2].critical_chance, 0.0);
        assert!(KeelTable::parse(b"\xff\x00junk").zones.is_empty());
    }

    #[test]
    fn padded_flags_read_as_written() {
        // The packs pad their values with tabs and spaces before an inline comment.
        let cfg = "[Zones List]\r\n0=NKeel\r\n1=EKeel\r\n\
            [NKeel]                 \r\nCategory=Keel\t\t;keel\r\nHitPoints=200\t\t\t    \r\n\
            Multiplier=1.0          \r\nCritical=Yes\t\t\t;roll\r\nCritical Chance=0.02     \r\n\
            [EKeel]\r\nCategory=  Keel  \r\nHitPoints=100\r\nCritical=No\t\t;x\r\n\
            Critical Chance=0.5\r\n";
        let t = KeelTable::parse(cfg.as_bytes());
        assert_eq!(t.zones.len(), 2);
        assert_eq!(t.zones[&0].hit_points, 200.0);
        assert_eq!(t.zones[&0].multiplier, 1.0);
        assert_eq!(t.zones[&0].critical_chance, 0.02);
        assert_eq!(t.zones[&1].critical_chance, 0.0);
    }

    #[test]
    fn half_names() {
        assert_eq!(half_of_name("Hull_F", "hull"), Some(Section::Fore));
        assert_eq!(half_of_name("HULL_b", "Hull"), Some(Section::Aft));
        assert_eq!(half_of_name("Other_F", "Hull"), None);
        assert_eq!(half_of_name("F", "Hull"), None);
    }

    #[test]
    fn strain_is_local() {
        let t = KeelTable::parse(CFG.as_bytes());
        let data = KeelData {
            boxes: vec![KeelBox {
                zone: 0,
                section: Section::Fore,
                centre: DVec3::new(0.0, -6.0, -10.0),
                half: DVec3::new(1.0, 1.0, 20.0),
            }],
            zones: t.zones,
            sections: Vec::new(),
            break_z: Some(0.0),
            scale: Default::default(),
            armour: None,
        };
        // A torpedo 4 m down at the side over the box: 150 × 5 / 120 ≫ 1.
        assert!(data.breaks(DVec3::new(9.0, -4.0, -10.0), 2000.0));
        // Far aft of the box (60 m): nothing.
        assert!(!data.breaks(DVec3::new(9.0, -4.0, 70.0), 2000.0));
        assert_eq!(data.section_at(-5.0), Section::Fore);
        assert_eq!(data.section_at(5.0), Section::Aft);
    }

    #[test]
    fn hits_on_a_keel_add_up() {
        // A pack-like keel: 200 hit points × 1; one torpedo at full effect loads 0.75.
        let cfg = "[Zones List]\r\n0=NKeel\r\n[NKeel]\r\nHitPoints=200\r\nMultiplier=1\r\nCategory=Keel\r\n";
        let t = KeelTable::parse(cfg.as_bytes());
        let data = KeelData {
            boxes: vec![KeelBox {
                zone: 0,
                section: Section::Whole,
                centre: DVec3::new(0.0, -6.0, 0.0),
                half: DVec3::new(1.0, 1.0, 30.0),
            }],
            zones: t.zones,
            sections: Vec::new(),
            break_z: None,
            scale: Default::default(),
            armour: None,
        };
        let mut k = KeelState::default();
        k.on_spawn();
        let id = UnitId(0);
        assert_eq!(k.load(id, DVec3::ZERO, 2000.0), None);
        k.set(id, data);
        let under = DVec3::new(0.0, -8.0, 0.0);
        let first = k.load(id, under, 2000.0).expect("keel data");
        assert!((first - 0.75).abs() < 1e-9, "{first}");
        let second = k.load(id, under, 2000.0).expect("keel data");
        assert!((second - 1.5).abs() < 1e-9 && k.taken(id) >= 1.0);
        // Three times the charge (an under-keel detonation) breaks it at once.
        k.set(id, k.of(id).cloned().expect("data"));
        assert!(k.load(id, under, 6000.0).is_some_and(|s| s >= 1.0));
    }
}
