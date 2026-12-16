//! Hazards and aftermath (owner: damage; design in `documentation/simulation/hazards.md`, "Hazards
//! and aftermath"): the data's minefields and anti-submarine nets acting on boats, and the
//! lifeboats and men in the water a sinking ship leaves.
//!
//! - **Mines** ([`field`]): a boat or ship whose hull touches a mine of a field that
//!   threatens its side sets it off: a `MineDetonated` event and an `Explosion` at the
//!   mine whose damage comes from the mine's own record ([`HazardConfig::mine_damage`],
//!   `Explossive` in `NavalMine.zon`), applied by the damage model in the same tick as a
//!   depth charge's (its full-damage and outer radii; a ship takes the ship rule). Moored
//!   contact mines only, in every set (the observer, 2026-12-13). The mines' size comes from
//!   the data's mine model. A ship is threatened only by a field of a known, other side
//!   ([`FieldOwner::threatens_ship`], *guess*).
//! - **Nets**: a net hangs from its `Height` as deep as the data's net model; a submerged
//!   boat, or a ship whose keel reaches the net's top (its `Draft`, the net's `Height`,
//!   *data*), that meets it is held there (pushed back to the side it came from, its way
//!   stopped) and, past a touch, damaged by the impact (`NetContact` once per contact). A
//!   surfaced boat passes over (the observer, 2026-12-13).
//! - **Dates**: a field carries the window it is in place ([`Field::from`],
//!   [`Field::until`], simulation seconds): a campaign patrol adds every field of its
//!   layers that is in place at some time after its start, and a field acts, and is drawn,
//!   only inside its window.
//! - **Survivors** ([`survivors`]): a ship that sinks puts out lifeboats and men in the
//!   water, if the data has their models; they drift and are gone after a while.
//!
//! The fields come from the mission file ([`add_mission_fields`]) or a campaign's layers
//! ([`add_fields`]); the mines are drawn from the scenario seed whenever needed, so only
//! the fields and the mines set off are state.

pub mod data;
pub mod field;
mod save;
pub mod survivors;

use glam::{DVec2, DVec3};
use opensh_core::angle::heading_vector;
use opensh_vfs::Vfs;

use crate::event::{SimEvent, SimEventKind};
use crate::guns::data::AmmoDamage;
use crate::state::{ClassParams, Side, SimState, UnitId, UnitKind};

pub use field::{Field, FieldKind, FieldOwner, FieldPoint, Mine, Ordnance};
pub use survivors::{Survivor, SurvivorKind, SurvivorTally};

/// The mine model's file and node (`data/Library`; all three data sets).
pub const MINE_MODEL: (&str, &str) = ("data/Library/NavalMine.dat", "NavalMine");
/// The net model's file and root node.
pub const NET_MODEL: (&str, &str) = ("data/Library/AntiSubNet.dat", "Col_AntiSubNet");
/// The lifeboat-and-debris library of the mod packs and its lifeboat node (stock has
/// none: no survivors there).
pub const LIFEBOAT_MODEL: (&str, &str) = ("data/Library/LifeBoat&Debris.dat", "LifeBoat1_01");
/// The mine's damage record: the `Explossive` controller of this file (`AmmoDamageInfo`).
pub const MINE_DAMAGE_FILE: &str = "data/Library/NavalMine.zon";
/// The minefield object: its `StaticObject` `SquareLength` is the side of a field's square.
pub const MINEFIELD_OBJECT: &str = "data/Library/MineFieldDummy.dat";
/// The stock mine's damage record (`NavalMine.zon`; the fallback without the file).
pub const STOCK_MINE_DAMAGE: AmmoDamage = AmmoDamage {
    min_effect: 200.0,
    max_effect: 320.0,
    penetration: 0.0,
    min_radius: 2.0,
    max_radius: 40.0,
};
/// Share of the impact energy a net does as damage. *Guess*: a net gives, a hull does
/// not (the collision model's energy per charge unit is for hull on hull).
pub const NET_DAMAGE_SHARE: f64 = 0.1;
/// Mines are drawn for the snapshot within this range of the player's boat (metres;
/// they are seen under water only, a few tens of metres).
pub const MINE_VIEW_RANGE: f64 = 400.0;
/// Net panels are listed for the snapshot within this range of the player's boat (m).
pub const NET_VIEW_RANGE: f64 = 3000.0;

/// Sizes taken from the data's models (defaults: the stock models' values).
#[derive(Debug, Clone, PartialEq)]
pub struct HazardConfig {
    /// Radius of a mine's body with its horns (m), across: a hull this close beside it
    /// sets it off (the swept width is the beam and the mine; the mine's depth must lie
    /// within the hull's height).
    pub mine_radius: f64,
    /// A mine's damage record (effect and radii; [`MINE_DAMAGE_FILE`]).
    pub mine_damage: AmmoDamage,
    /// Side of a minefield's square (m; [`MINEFIELD_OBJECT`]).
    pub mine_square: f64,
    /// Length of one net panel along the line (m).
    pub net_stride: f64,
    /// Where a panel's net begins, along the line from its model's origin (m).
    pub net_start: f64,
    /// Top of the net above the model's origin (m).
    pub net_top: f64,
    /// How far the net hangs below the model's origin (m).
    pub net_drop: f64,
    /// The data has lifeboat models: sinking ships put out survivors.
    pub survivors: bool,
    /// Lifeboats per ship model (`(model path in lower case, boats)`, sorted;
    /// [`data::lifeboats_by_model`]): only these ships launch lifeboats.
    pub lifeboats: Vec<(String, u32)>,
    /// The lifeboats' drift (variants 0 to 2, [`data::RAFTS`]; [`data::raft_drifts`]).
    pub raft_drift: [data::RaftDrift; 3],
}

impl Default for HazardConfig {
    fn default() -> Self {
        Self {
            mine_radius: 1.9,
            mine_damage: STOCK_MINE_DAMAGE,
            mine_square: field::SQUARE,
            net_stride: 87.4,
            net_start: 1.1,
            net_top: 0.69,
            net_drop: 37.15,
            survivors: false,
            lifeboats: Vec::new(),
            raft_drift: [data::RaftDrift::default(); 3],
        }
    }
}

/// Bounds of model `path` and the model-space origin of its node `node` (geometry only);
/// `None` if the file or node is missing or has no geometry.
fn model_bounds(vfs: &Vfs, path: &str, node: &str) -> Option<(glam::Vec3, glam::Vec3, glam::Vec3)> {
    let mut cache = opensh_assets::AssetCache::default();
    let mut b = opensh_assets::ModelBuilder::new(vfs, &mut cache);
    b.set_geometry_only(true);
    b.add_file(path, glam::Mat4::IDENTITY).ok()?;
    let model = b.finish();
    let i = model
        .nodes
        .iter()
        .position(|n| n.name.eq_ignore_ascii_case(node))?;
    let bounds = model.subtree_bounds(i)?;
    // A root's local transform is its model-space one; a child's needs its parents'.
    let mut m = model.nodes[i].local;
    let mut at = model.nodes[i].parent;
    while let Some(p) = at {
        m = model.nodes[p].local * m;
        at = model.nodes[p].parent.filter(|&q| q < p);
    }
    Some((bounds.0, bounds.1, m.w_axis.truncate()))
}

impl HazardConfig {
    /// Reads the sizes from the data's mine, net and lifeboat models; a model that does
    /// not load keeps its default (logged).
    pub fn load(vfs: &Vfs) -> Self {
        let mut c = Self::default();
        match model_bounds(vfs, MINE_MODEL.0, MINE_MODEL.1) {
            Some((lo, hi, o)) => {
                let r = [lo.x - o.x, hi.x - o.x, lo.z - o.z, hi.z - o.z]
                    .into_iter()
                    .map(f32::abs)
                    .fold(0.0, f32::max);
                if r > 0.1 {
                    c.mine_radius = f64::from(r);
                }
            }
            None => tracing::warn!("hazards: no mine model; default mine size"),
        }
        match model_bounds(vfs, NET_MODEL.0, NET_MODEL.1) {
            Some((lo, hi, o)) if hi.x - lo.x > 1.0 && hi.y - lo.y > 1.0 => {
                c.net_stride = f64::from(hi.x - lo.x);
                c.net_start = f64::from(o.x - lo.x);
                c.net_top = f64::from(hi.y - o.y);
                c.net_drop = f64::from(o.y - lo.y);
            }
            _ => tracing::warn!("hazards: no net model; default net size"),
        }
        match mine_damage(vfs) {
            Some(d) => c.mine_damage = d,
            None => tracing::warn!("hazards: no mine damage record; the stock one"),
        }
        if let Some(q) = controller_value(vfs, MINEFIELD_OBJECT, "StaticObject", "SquareLength")
            .filter(|q| *q > 0.0)
        {
            c.mine_square = q;
        }
        c.survivors = model_bounds(vfs, LIFEBOAT_MODEL.0, LIFEBOAT_MODEL.1).is_some();
        if c.survivors {
            c.lifeboats = data::lifeboats_by_model(vfs);
            c.raft_drift = data::raft_drifts(vfs);
            // A boat without a mover drifts like the first raft.
            for i in 1..c.raft_drift.len() {
                if c.raft_drift[i].time <= 0.0 {
                    c.raft_drift[i] = c.raft_drift[0];
                }
            }
        }
        c
    }

    /// Lifeboats the ship with model `model` launches (0: none).
    pub fn lifeboats_of(&self, model: &str) -> u32 {
        let key = model.to_ascii_lowercase();
        self.lifeboats
            .binary_search_by(|(m, _)| m.as_str().cmp(&key))
            .map_or(0, |i| self.lifeboats[i].1)
    }

    /// How the fields' mines are laid out.
    pub fn mine_layout(&self) -> field::MineLayout {
        field::MineLayout {
            square: self.mine_square,
            body_radius: self.mine_radius,
        }
    }
}

/// The first `class` controller of `path` (read and parsed once) for which `pick` gives a
/// value; controllers are decoded only until one does.
fn first_controller<T>(
    vfs: &Vfs,
    path: &str,
    class: &str,
    pick: impl Fn(&opensh_formats::controllers::PropertyTree) -> Option<T>,
) -> Option<T> {
    let scene = opensh_assets::shared::scene(vfs, path).ok()?;
    scene
        .controllers
        .iter()
        .filter(|c| c.class == class)
        .find_map(|c| pick(&crate::guns::data::tree(c)?))
}

/// A number of the first `class` controller of `path` that has `key`.
fn controller_value(vfs: &Vfs, path: &str, class: &str, key: &str) -> Option<f64> {
    first_controller(vfs, path, class, |t| t.number(key))
}

/// The mine's damage record (`Explossive` `AmmoDamageInfo` in [`MINE_DAMAGE_FILE`]).
pub fn mine_damage(vfs: &Vfs) -> Option<AmmoDamage> {
    first_controller(vfs, MINE_DAMAGE_FILE, "Explossive", |t| {
        Some(crate::guns::data::ammo_damage(t, "AmmoDamageInfo.")).filter(|d| d.max_effect > 0.0)
    })
}

/// The `VisibleUnderWater` flag (`Under`) of node `node` in `path` or the nearest of its
/// descendants that has one (`None` without one): whether the model is drawn when it is
/// under water (the observer, 2026-12-13: the mine is seen under water by this flag).
pub fn visible_under_water(vfs: &Vfs, path: &str, node: &str) -> Option<bool> {
    let scene = opensh_assets::shared::scene(vfs, path).ok()?;
    let root = scene.nodes.iter().find(|n| {
        scene
            .name(n.id)
            .is_some_and(|m| m.eq_ignore_ascii_case(node))
    })?;
    // Breadth first from the node.
    let mut level = vec![root.id];
    while !level.is_empty() {
        for id in &level {
            let flag = scene
                .controllers
                .iter()
                .filter(|c| c.target == *id && c.class == "VisibleUnderWater")
                .find_map(|c| crate::guns::data::tree(c)?.get("Under")?.as_bool());
            if flag.is_some() {
                return flag;
            }
        }
        level = scene
            .nodes
            .iter()
            .filter(|n| level.contains(&n.parent))
            .map(|n| n.id)
            .collect();
    }
    None
}

/// Hazards state: the fields, the mines set off, the boats held by nets, the survivors.
#[derive(Debug, Clone, Default)]
pub struct HazardState {
    /// Sizes from the data (set by [`equip`]; not saved: the rebuild sets it).
    pub config: HazardConfig,
    /// Minefields and nets.
    fields: Vec<Field>,
    /// Mines set off: (field, mine key), sorted.
    detonated: Vec<(u32, u64)>,
    /// Boats touching a net: (boat id, field), from last tick.
    net_contacts: Vec<(u32, u32)>,
    /// Mines set off this tick, for the damage model (not saved: used in the same tick).
    blasts: Vec<MineBlast>,
    /// Lifeboats and men in the water.
    survivors: Vec<Survivor>,
    /// Ships whose survivors were put out (unit ids, sorted).
    launched: Vec<u32>,
    /// Each sunk ship's lifeboats counted (sorted by ship).
    tally: Vec<SurvivorTally>,
    /// Units that came into play (`detail`) inside a minefield that threatens them, having
    /// sailed into it out of play where no field is looked at: they pass its mines until
    /// they are clear of every such field (unit ids, sorted).
    passing: Vec<u32>,
    /// The fields' bounds and an index of them (derived, not saved).
    cache: FieldCache,
}

/// A mine set off this tick: where, its rolled effect and its damage record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MineBlast {
    /// The mine's centre (mission frame).
    pub position: DVec3,
    /// Effect rolled within the record's `MinEF`..`MaxEF`.
    pub effect: f64,
    /// The record.
    pub damage: AmmoDamage,
}

/// A mine for the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MineView {
    /// Centre of its body (mission frame).
    pub position: DVec3,
}

/// One panel of a net for the renderer: its model placed at `position` (the model's
/// origin, mission frame) with the model's +X along the line's compass `heading`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NetPanelView {
    /// The model's origin (mission frame).
    pub position: DVec3,
    /// Compass heading of the line (radians).
    pub heading: f64,
}

/// A lifeboat or a man in the water for the renderer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurvivorView {
    /// What.
    pub kind: SurvivorKind,
    /// Position at sea level (mission frame).
    pub position: DVec3,
    /// Compass heading (radians).
    pub heading: f64,
    /// Which of the data's models (0 or 1).
    pub variant: u8,
    /// Stable key (its ship and number), for the sound of a lifeboat.
    pub key: u64,
}

/// What the renderer draws of the hazards (in the snapshot).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HazardView {
    /// Mines near the player's boat ([`MINE_VIEW_RANGE`]).
    pub mines: Vec<MineView>,
    /// Net panels near the player's boat ([`NET_VIEW_RANGE`]).
    pub nets: Vec<NetPanelView>,
    /// Every lifeboat and man in the water.
    pub survivors: Vec<SurvivorView>,
}

impl HazardState {
    /// Adds a field; returns its index.
    pub fn add_field(&mut self, field: Field) -> u32 {
        self.fields.push(field);
        self.fields.len() as u32 - 1
    }

    /// The fields.
    pub fn fields(&self) -> &[Field] {
        &self.fields
    }

    /// True when `c` (mission frame x, z) lies within `reach` metres of the bounds of a
    /// field in place at `seconds` (`detail`).
    pub fn near_field(&self, c: DVec2, seconds: f64, reach: f64) -> bool {
        self.fields.iter().any(|f| {
            f.active_at(seconds) && !f.points.is_empty() && bounds_near(Some(f.bounds()), c, reach)
        })
    }

    /// The lifeboats and men in the water.
    pub fn survivors(&self) -> &[Survivor] {
        &self.survivors
    }

    /// Each sunk ship's lifeboats: put out, taken aboard, gone (sorted by ship).
    pub fn survivor_tally(&self) -> &[SurvivorTally] {
        &self.tally
    }

    /// The tally of the lifeboats of sunk ship `ship`, if it put any out.
    pub fn tally_of(&self, ship: UnitId) -> Option<SurvivorTally> {
        self.tally
            .binary_search_by_key(&ship.0, |t| t.ship.0)
            .ok()
            .map(|at| self.tally[at])
    }

    /// True if mine `key` of field `field` was set off.
    pub fn detonated(&self, field: u32, key: u64) -> bool {
        self.detonated.binary_search(&(field, key)).is_ok()
    }

    /// Mines set off so far.
    pub fn detonations(&self) -> usize {
        self.detonated.len()
    }

    /// The mines set off this tick (the damage model reads them).
    pub fn blasts(&self) -> &[MineBlast] {
        &self.blasts
    }

    /// True if `unit` is touching a net.
    pub fn in_net(&self, unit: UnitId) -> bool {
        self.net_contacts.iter().any(|c| c.0 == unit.0)
    }
}

/// The mines (not yet set off) within `radius` of horizontal point `c` (mission frame),
/// with their field's index.
pub fn mines_near(state: &SimState, c: DVec2, radius: f64) -> Vec<(u32, Mine)> {
    let mut out = Vec::new();
    let mut buf = Vec::new();
    let now = state.tick.seconds();
    for (i, f) in state.hazards.fields.iter().enumerate() {
        if f.active_at(now) {
            field_mines_near(state, i as u32, (c, radius), &mut buf, &mut out);
        }
    }
    out
}

/// Appends to `out` the mines of field `i` (not yet set off) within `radius` of `c`, with
/// the field's index (`buf`: a working list).
fn field_mines_near(
    state: &SimState,
    i: u32,
    (c, radius): (DVec2, f64),
    buf: &mut Vec<Mine>,
    out: &mut Vec<(u32, Mine)>,
) {
    let h = &state.hazards;
    let floor = |x: f64, z: f64| state.seabed.depth_at(x, z);
    buf.clear();
    field::mines_near(
        &h.fields[i as usize],
        i,
        state.seed,
        (c, radius),
        h.config.mine_layout(),
        &floor,
        buf,
    );
    out.extend(
        buf.iter()
            .filter(|m| !h.detonated(i, m.key))
            .map(|m| (i, *m)),
    );
}

/// Loads the data's sizes ([`HazardConfig::load`]); part of every scenario's loading
/// (`mission::finish_scenario`).
pub fn equip(vfs: &Vfs, state: &mut SimState) {
    state.hazards.config = HazardConfig::load(vfs);
}

/// Adds the fields of `ordnance` in service on `date` (`YYYYMMDD`) in the state's mission
/// frame; `side_of_origin` names a country's side where the `Side` code does not. Returns
/// how many were added.
pub fn add_fields(
    state: &mut SimState,
    ordnance: &[Ordnance],
    date: i64,
    side_of_origin: impl Fn(&str) -> Option<Side>,
) -> usize {
    let Some(origin) = state.mission_origin else {
        return 0;
    };
    let mut n = 0;
    for o in ordnance.iter().filter(|o| o.active_on(date)) {
        if let Some(f) = Field::from_ordnance(o, origin, &side_of_origin) {
            state.hazards.add_field(f);
            n += 1;
        }
    }
    n
}

/// Adds the field of `o` in the state's mission frame, in place over the simulation-time
/// window `from` .. `until` (s; `None`: open) whatever its own dates (the caller has turned
/// them into the window, a campaign patrol's layers). Returns false if it has no usable
/// shape (or the state no mission frame).
pub fn add_field_window(
    state: &mut SimState,
    o: &Ordnance,
    (from, until): (Option<f64>, Option<f64>),
    side_of_origin: impl Fn(&str) -> Option<Side>,
) -> bool {
    let Some(origin) = state.mission_origin else {
        return false;
    };
    let Some(mut f) = Field::from_ordnance(o, origin, side_of_origin) else {
        return false;
    };
    f.from = from;
    f.until = until;
    state.hazards.add_field(f);
    true
}

/// Adds the minefields and nets of a mission file's bytes (`[OrdnanceUnit N]`) in service
/// on the mission's `date`.
pub fn add_mission_fields(state: &mut SimState, bytes: &[u8], date: i64) -> usize {
    let ordnance = field::parse_ordnance(bytes);
    let n = add_fields(state, &ordnance, date, |_| None);
    if n > 0 {
        tracing::info!(fields = n, "mission minefields and nets");
    }
    n
}

/// A boat's or ship's hull box: centre (horizontal), forward and right unit vectors, half
/// length and beam, keel and top heights (mission frame).
#[derive(Debug, Clone, Copy)]
struct Hull {
    centre: DVec2,
    forward: DVec2,
    right: DVec2,
    half: DVec2,
    bottom: f64,
    top: f64,
    mass: f64,
    /// A surfaced boat: passes over the nets.
    surfaced: bool,
    /// A surface ship: the ship rule for the fields' owners
    /// ([`FieldOwner::threatens_ship`]).
    ship: bool,
}

/// The hull box of a live submarine or surface ship (`None` for other units and hulls
/// without dimensions).
fn unit_hull(state: &SimState, id: UnitId) -> Option<Hull> {
    let info = &state.units[id.index()];
    if !info.alive || info.removed {
        return None;
    }
    let body = &state.bodies[id.index()];
    // Keel below and top above the body's reference point, mass.
    let (hull, bottom, top, mass, surfaced, ship) = match &state.class_of(id).params {
        ClassParams::Submarine(p) if info.kind == UnitKind::Submarine => (
            p.ship.hull,
            p.depths.datum(),
            p.tower_height(),
            p.submerged_mass.max(p.ship.mass),
            crate::physics::SubmarineParams::surfaced(body),
            false,
        ),
        ClassParams::Ship(p) if info.kind == UnitKind::Ship => {
            let top = crate::damage::HullProfile::for_class(state.class_of(id))
                .map_or(p.hull.draught, |d| d.height);
            (p.hull, p.hull.draught, top, p.mass, false, true)
        }
        _ => return None,
    };
    if hull.length <= 0.0 || hull.beam <= 0.0 {
        return None;
    }
    let f = body.forward();
    let forward = DVec2::new(f.x, f.z).normalize_or_zero();
    Some(Hull {
        centre: DVec2::new(body.position.x, body.position.z),
        forward,
        right: forward.perp(),
        half: DVec2::new(hull.length / 2.0, hull.beam / 2.0),
        bottom: body.position.y - bottom,
        top: body.position.y + top,
        mass,
        surfaced,
        ship,
    })
}

impl Hull {
    /// True if a field of `owner` acts on this hull of `side`.
    fn threatened(&self, owner: FieldOwner, side: Side) -> bool {
        if self.ship {
            owner.threatens_ship(side)
        } else {
            owner.threatens(side)
        }
    }

    /// True if a mine at `p` with a body `radius` across touches the hull: its depth within
    /// the hull's height (keel to top) and its body within `radius` of the hull's outline
    /// across (the observer's reading, 2026-12-14: the swept width is the beam and the
    /// mine, and a mine counts only if its depth lies within the hull).
    fn touches(&self, p: DVec3, radius: f64) -> bool {
        if p.y < self.bottom || p.y > self.top {
            return false;
        }
        let rel = DVec2::new(p.x, p.z) - self.centre;
        let (a, c) = (rel.dot(self.forward), rel.dot(self.right));
        let da = (a.abs() - self.half.x).max(0.0);
        let dc = (c.abs() - self.half.y).max(0.0);
        da.hypot(dc) <= radius
    }
}

/// The hazards' per-tick buffers ([`update`]; `crate::scratch`): the hulls, each field's
/// bounds and which hull lies near which field.
#[derive(Debug, Default)]
pub(crate) struct HazardScratch {
    /// The hulls of the tick, in id order.
    hulls: Vec<(UnitId, Hull)>,
    /// Each field's bounds ([`Field::bounds`]) where a hull is paired with it (the field is
    /// in place); `None` elsewhere.
    bounds: Vec<Option<(DVec2, DVec2)>>,
    /// (place in `hulls`, field) of every hull within reach of a field's bounds, and
    /// perhaps a few more; sorted.
    near: Vec<(u32, u32)>,
    /// Mines found near a hull: a working list.
    mines: Vec<Mine>,
}

/// Mines and nets of this tick (after collisions, before damage), then the survivors.
///
/// Each field's bounds and the circle round them are kept with the fields (they never
/// change once added, [`FieldCache`]), and each hull looks up the fields whose circle it
/// may reach in an index of the circles' centres, so a hull is tested against the fields
/// near it rather than every field of the campaign (hundreds in the mod packs) and no
/// tick walks every field; the exact tests are those of a test of every field.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    state.hazards.blasts.clear();
    state.hazards.refresh_cache();
    // Without a field in place no hull is paired: the same as no fields.
    if !state.hazards.fields.is_empty() {
        let mut s = std::mem::take(&mut state.scratch.hazards);
        pair_fields(state, &mut s);
        let mut contacts = Vec::new();
        let mut at = 0;
        for (k, &(id, hull)) in s.hulls.iter().enumerate() {
            let end = at + s.near[at..].partition_point(|p| p.0 == k as u32);
            let near = &s.near[at..end];
            mines(state, id, &hull, near, &s.bounds, &mut s.mines, events);
            nets(state, id, hull, near, &mut contacts, events);
            at = end;
        }
        state.hazards.net_contacts = contacts;
        state.scratch.hazards = s;
    } else {
        state.hazards.net_contacts.clear();
    }
    survivors::update(state, events);
}

/// A unit comes into play (`detail`): inside a minefield that threatens it (it sailed in
/// out of play, where no field is looked at) it passes the field's mines until it is clear
/// of every such field (`HazardState::passing`).
pub(crate) fn enter_play(state: &mut SimState, id: UnitId) {
    if state.hazards.fields.is_empty() {
        return;
    }
    let Some(hull) = unit_hull(state, id) else {
        return;
    };
    let side = state.units[id.index()].side;
    let reach = hull.half.length() + state.hazards.config.mine_radius;
    let now = state.tick.seconds();
    let inside = state.hazards.fields.iter().any(|f| {
        f.kind == FieldKind::Mines
            && f.active_at(now)
            && hull.threatened(f.owner, side)
            && f.near(hull.centre, reach)
    });
    if let (true, Err(at)) = (inside, state.hazards.passing.binary_search(&id.0)) {
        state.hazards.passing.insert(at, id.0);
    }
}

/// Each field's bounds and the circle round them, and an index of the circles' centres:
/// derived from the fields (which never change once added; rebuilt when one is added or
/// the fields are loaded), not saved.
#[derive(Clone, Default)]
pub(crate) struct FieldCache {
    /// The number of fields it covers.
    fields: usize,
    /// Each field's bounds ([`Field::bounds`]; `None` without points).
    bounds: Vec<Option<(DVec2, DVec2)>>,
    /// Each field's circle round its bounds' centre through their corners (centre,
    /// radius).
    circles: Vec<(DVec2, f64)>,
    /// The circles' centres (id: the field), fields with points only.
    index: crate::broad::SweepIndex,
    /// The largest circle's radius.
    widest: f64,
}

/// Derived from the fields: left out of the state's text, so a state and its loaded save
/// (with the cache still to build) compare equal (`save::differences`).
impl std::fmt::Debug for FieldCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FieldCache")
    }
}

impl HazardState {
    /// The fields whose bounds come within `reach` of `c` (exactly [`Field::near`]), in
    /// field order, into `out`; from the cache (`refresh_cache` first).
    pub(crate) fn near_fields(&self, c: DVec2, reach: f64, out: &mut Vec<usize>) {
        out.clear();
        let cache = &self.cache;
        // A bounds box within `reach` of `c` has its centre within its circle's radius plus
        // `reach` × √2 of `c`.
        let radius = cache.widest + reach * std::f64::consts::SQRT_2 + 1.0;
        cache.index.query(c.x, c.y, radius, |fi| {
            let f = fi as usize;
            if bounds_near(cache.bounds[f], c, reach) {
                out.push(f);
            }
        });
        out.sort_unstable();
        out.dedup();
    }

    /// Brings [`FieldCache`] up to the fields.
    pub(crate) fn refresh_cache(&mut self) {
        if self.cache.fields == self.fields.len() {
            return;
        }
        let bounds: Vec<Option<(DVec2, DVec2)>> = self
            .fields
            .iter()
            .map(|f| (!f.points.is_empty()).then(|| f.bounds()))
            .collect();
        let circles: Vec<(DVec2, f64)> = bounds
            .iter()
            .map(|b| {
                b.map_or((DVec2::ZERO, 0.0), |(lo, hi)| {
                    ((lo + hi) / 2.0, (hi - lo).length() / 2.0)
                })
            })
            .collect();
        let c = &mut self.cache;
        c.index.rebuild(
            bounds
                .iter()
                .zip(&circles)
                .enumerate()
                .filter(|(_, (b, _))| b.is_some())
                .map(|(fi, (_, (centre, _)))| (fi as u32, centre.x, centre.y)),
        );
        c.widest = bounds
            .iter()
            .zip(&circles)
            .filter(|(b, _)| b.is_some())
            .map(|(_, (_, r))| *r)
            .fold(0.0, f64::max);
        c.bounds = bounds;
        c.circles = circles;
        c.fields = self.fields.len();
    }
}

/// Fills `s` with the tick's hulls, the fields' bounds and the (hull, field) pairs within
/// reach: a hull's centre within the largest reach of any hull (half its length plus the
/// mine radius) of the circle round a field's bounds (which holds every point within the
/// reach of the bounds), for every field in place; every hull with every field in place
/// with `SimState::set_brute_force_pairs`. Only the bounds of the paired fields are set
/// (the only ones read).
fn pair_fields(state: &SimState, s: &mut HazardScratch) {
    s.hulls.clear();
    s.hulls.extend(
        state
            .live_ids()
            // Out of play (`detail`) a ship is stopped or clear of every field.
            .filter(|&id| state.detail.full(id))
            .filter_map(|id| unit_hull(state, id).map(|h| (id, h))),
    );
    let reach = s
        .hulls
        .iter()
        .map(|(_, h)| h.half.length())
        .fold(0.0, f64::max)
        + state.hazards.config.mine_radius.max(0.0);
    let now = state.tick.seconds();
    let fields = &state.hazards.fields;
    let cache = &state.hazards.cache;
    s.bounds.clear();
    s.bounds.resize(fields.len(), None);
    s.near.clear();
    if state.scratch.brute_force {
        for (fi, f) in fields.iter().enumerate() {
            let bounds = cache.bounds[fi].filter(|_| f.active_at(now));
            s.bounds[fi] = bounds;
            if bounds.is_some() {
                s.near
                    .extend((0..s.hulls.len() as u32).map(|k| (k, fi as u32)));
            }
        }
    } else {
        let HazardScratch {
            hulls,
            bounds,
            near,
            ..
        } = s;
        for (k, (_, h)) in hulls.iter().enumerate() {
            let p = h.centre;
            cache.index.query(p.x, p.y, cache.widest + reach, |fi| {
                let f = fi as usize;
                let (centre, r) = cache.circles[f];
                // Not "within": a centre or a circle that is not finite pairs.
                let d = (p - centre).length();
                let within = d.partial_cmp(&(r + reach)) != Some(std::cmp::Ordering::Greater);
                if fields[f].active_at(now) && within {
                    near.push((k as u32, fi));
                    bounds[f] = cache.bounds[f];
                }
            });
        }
    }
    s.near.sort_unstable();
}

/// [`Field::near`] from the field's bounds of the tick (`None`: never near).
fn bounds_near(bounds: Option<(DVec2, DVec2)>, c: DVec2, reach: f64) -> bool {
    bounds.is_some_and(|(lo, hi)| {
        c.x >= lo.x - reach && c.x <= hi.x + reach && c.y >= lo.y - reach && c.y <= hi.y + reach
    })
}

/// Sets off the mines the hull touches; `near`: the fields that may be in reach of it
/// ([`pair_fields`]), `bounds` every field's bounds.
fn mines(
    state: &mut SimState,
    id: UnitId,
    hull: &Hull,
    near: &[(u32, u32)],
    bounds: &[Option<(DVec2, DVec2)>],
    buf: &mut Vec<Mine>,
    events: &mut Vec<SimEvent>,
) {
    let side = state.units[id.index()].side;
    let r = state.hazards.config.mine_radius;
    let reach = hull.half.length() + r;
    // Quick out: no threatening minefield near the hull.
    let threat = |f: u32| {
        let field = &state.hazards.fields[f as usize];
        field.kind == FieldKind::Mines && hull.threatened(field.owner, side)
    };
    let inside = near
        .iter()
        .any(|&(_, f)| threat(f) && bounds_near(bounds[f as usize], hull.centre, reach));
    // Came into play inside a field (`enter_play`): no mines until clear of every one.
    if let Ok(at) = state.hazards.passing.binary_search(&id.0) {
        if !inside {
            state.hazards.passing.remove(at);
        }
        return;
    }
    if !inside {
        return;
    }
    let mut found = Vec::new();
    for &(_, f) in near {
        if threat(f) {
            field_mines_near(state, f, (hull.centre, reach), buf, &mut found);
        }
    }
    let mut hits = Vec::new();
    for (f, mine) in found {
        if hull.touches(mine.position, r) {
            hits.push((f, mine));
        }
    }
    for (f, mine) in hits {
        let k = (f, mine.key);
        if let Err(at) = state.hazards.detonated.binary_search(&k) {
            state.hazards.detonated.insert(at, k);
        }
        let tick = state.tick;
        let damage = state.hazards.config.mine_damage;
        let roll = crate::rng::unit_random(
            state.seed ^ mine.key,
            tick,
            id,
            crate::rng::Stream::MineContact.salt(),
        );
        let effect = damage.min_effect + (damage.max_effect - damage.min_effect) * roll;
        state.hazards.blasts.push(MineBlast {
            position: mine.position,
            effect,
            damage,
        });
        events.push(SimEvent {
            tick,
            kind: SimEventKind::MineDetonated {
                unit: id,
                position: mine.position,
            },
        });
        events.push(SimEvent {
            tick,
            kind: SimEventKind::Explosion {
                position: mine.position,
                // On the torpedo scale, as a depth charge's (the damage comes from the
                // blast above).
                strength: state.damage.scale.charge(effect),
            },
        });
        tracing::debug!(unit = id.0, field = f, "mine set off");
    }
}

/// Holds a submerged boat (or a ship whose keel reaches the net) that meets a net; damage
/// and `NetContact` on a new contact. `near`: the fields that may be in reach of the hull
/// where it was at the start of the tick ([`pair_fields`]); once a net has pushed it, every
/// later field is tested.
fn nets(
    state: &mut SimState,
    id: UnitId,
    mut hull: Hull,
    near: &[(u32, u32)],
    contacts: &mut Vec<(u32, u32)>,
    events: &mut Vec<SimEvent>,
) {
    // A surfaced boat passes over the nets (the observer, 2026-12-13).
    if hull.surfaced {
        return;
    }
    let side = state.units[id.index()].side;
    let (net_top, net_drop) = (state.hazards.config.net_top, state.hazards.config.net_drop);
    let reach = hull.half.length();
    let now = state.tick.seconds();
    let n = state.hazards.fields.len();
    // The next field to test, the next pair of `near`, and whether a net moved the hull.
    let (mut next, mut k, mut moved) = (0, 0, false);
    loop {
        let fi = if moved {
            next
        } else {
            while near.get(k).is_some_and(|p| (p.1 as usize) < next) {
                k += 1;
            }
            match near.get(k) {
                Some(p) => p.1 as usize,
                None => break,
            }
        };
        if fi >= n {
            break;
        }
        next = fi + 1;
        let field = &state.hazards.fields[fi];
        if field.kind != FieldKind::Net
            || !field.active_at(now)
            || !hull.threatened(field.owner, side)
            || !field.near(hull.centre, reach)
        {
            continue;
        }
        let top = (field.height + net_top).min(0.0);
        let mut held: Option<(DVec3, f64)> = None;
        let segments: Vec<(FieldPoint, FieldPoint)> =
            field.segments().map(|(_, a, b)| (a, b)).collect();
        for (a, b) in segments {
            let p0 = DVec2::new(a.position.x, a.position.z);
            let p1 = DVec2::new(b.position.x, b.position.z);
            let len = p0.distance(p1);
            if len <= 1e-6 {
                continue;
            }
            let dir = (p1 - p0) / len;
            let n = dir.perp();
            // The net's bottom: its drop, or the sea floor where that is shallower.
            let mid = (p0 + p1) / 2.0;
            let floor = state
                .seabed
                .depth_at(mid.x, mid.y)
                .filter(|f| f.is_finite() && *f > 0.0)
                .map_or(f64::NEG_INFINITY, |f| -f);
            let bottom = (field.height - net_drop).max(floor);
            if hull.top.min(top) - hull.bottom.max(bottom) <= 0.0 {
                continue;
            }
            // The hull's extent across the net and along it.
            let across = |s: f64| hull.half.x * s * hull.forward.dot(n);
            let half_across =
                hull.half.x * hull.forward.dot(n).abs() + hull.half.y * hull.right.dot(n).abs();
            let half_along =
                hull.half.x * hull.forward.dot(dir).abs() + hull.half.y * hull.right.dot(dir).abs();
            let rel = hull.centre - p0;
            let (dc, ac) = (rel.dot(n), rel.dot(dir));
            if ac + half_along < 0.0 || ac - half_along > len || dc.abs() >= half_across {
                continue;
            }
            // The boat belongs to the side its centre is on (it cannot have passed half
            // way through a net that holds it); push it back clear.
            let s = if dc != 0.0 {
                dc.signum()
            } else {
                -across(1.0).signum()
            };
            let push = half_across - dc * s;
            let n3 = DVec3::new(n.x, 0.0, n.y) * s;
            let body = &mut state.bodies[id.index()];
            body.position += n3 * push;
            hull.centre += n * (s * push);
            let fwd = body.forward();
            let closing = -(fwd * body.speed).dot(n3);
            if closing > 0.0 {
                body.speed = 0.0;
            }
            let point = DVec3::new(
                (p0 + dir * ac.clamp(0.0, len)).x,
                (hull.top.min(top) + hull.bottom.max(bottom)) / 2.0,
                (p0 + dir * ac.clamp(0.0, len)).y,
            );
            held = Some((point, closing.max(0.0)));
        }
        let Some((point, closing)) = held else {
            continue;
        };
        moved = true;
        let key = (id.0, fi as u32);
        contacts.push(key);
        if state.hazards.net_contacts.contains(&key) {
            continue;
        }
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::NetContact {
                unit: id,
                position: point,
                speed: closing,
            },
        });
        let energy = 0.5 * hull.mass * closing * closing;
        if energy >= crate::collision::MIN_ENERGY {
            let charge = energy / crate::collision::ENERGY_PER_CHARGE * NET_DAMAGE_SHARE;
            crate::damage::collision_hit(
                state,
                id,
                point,
                charge,
                crate::rng::Stream::NetHit.salt() + fi as u64,
                events,
            );
        }
    }
}

impl HazardView {
    /// The hazards of `state` the renderer needs.
    pub fn capture(state: &SimState) -> Self {
        let h = &state.hazards;
        let mut view = HazardView {
            survivors: h.survivors.iter().map(Survivor::view).collect(),
            ..HazardView::default()
        };
        let Some(player) = state.player() else {
            return view;
        };
        if h.fields.is_empty() {
            return view;
        }
        let p = state.bodies[player.index()].position;
        let c = DVec2::new(p.x, p.z);
        view.mines = mines_near(state, c, MINE_VIEW_RANGE)
            .into_iter()
            .map(|(_, m)| MineView {
                position: m.position,
            })
            .collect();
        let cfg = &h.config;
        let now = state.tick.seconds();
        for f in h.fields.iter().filter(|f| f.active_at(now)) {
            for (start, heading) in field::net_panels(f, cfg.net_stride, c, NET_VIEW_RANGE) {
                // The panel's model origin: the net begins `net_start` after it.
                let dir = heading_vector(heading);
                view.nets.push(NetPanelView {
                    position: start + dir * cfg.net_start + DVec3::Y * f.height,
                    heading,
                });
            }
        }
        view
    }
}

#[cfg(test)]
mod tests;
