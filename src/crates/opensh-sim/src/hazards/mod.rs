//! Hazards and aftermath (owner: damage; design in `documentation/simulation/hazards.md`, "Hazards
//! and aftermath"): the data's minefields and anti-submarine nets acting on boats, and the
//! lifeboats and men in the water a sinking ship leaves.
//!
//! - **Mines** ([`field`]): a boat or ship whose hull touches a mine of a field that
//!   threatens its side sets it off: a `MineDetonated` event and an `Explosion` at the
//!   mine whose damage comes from the mine's own record ([`HazardConfig::mine_damage`],
//!   `Explossive` in `NavalMine.zon`), applied by the damage model in the same tick as a
//!   depth charge's (its full-damage and outer radii; a ship takes the ship rule). Moored
//!   contact mines only, in every set (the owner, 2026-12-13). The mines' size comes from
//!   the data's mine model. A ship is threatened only by a field of a known, other side
//!   ([`FieldOwner::threatens_ship`], *guess*).
//! - **Nets**: a net hangs from its `Height` as deep as the data's net model; a submerged
//!   boat, or a ship whose keel reaches the net's top (its `Draft`, the net's `Height`,
//!   *data*), that meets it is held there (pushed back to the side it came from, its way
//!   stopped) and, past a touch, damaged by the impact (`NetContact` once per contact). A
//!   surfaced boat passes over (the owner, 2026-12-13).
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
pub use survivors::{Survivor, SurvivorKind};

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
    /// Radius of a mine's body with its horns (m): a hull this close sets it off.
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
    /// The lifeboats' drift (variants 0 to 2, [`data::RAFTS`]; [`data::raft_drift`]).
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
            for (i, raft) in data::RAFTS.iter().enumerate() {
                c.raft_drift[i] = data::raft_drift(vfs, raft).unwrap_or_default();
            }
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

/// The decoded controllers of class `class` in `path` with their target's name.
fn controllers(
    vfs: &Vfs,
    path: &str,
    class: &str,
) -> Vec<(Option<String>, opensh_formats::controllers::PropertyTree)> {
    let Ok(bytes) = vfs.read(path) else {
        return Vec::new();
    };
    let Ok(scene) = opensh_formats::scene::Scene::parse(&bytes) else {
        return Vec::new();
    };
    scene
        .controllers
        .iter()
        .filter(|c| c.class == class)
        .filter_map(|c| {
            let t = crate::guns::data::tree(c)?;
            Some((scene.name(c.target).map(str::to_string), t))
        })
        .collect()
}

/// A number of the first `class` controller of `path`.
fn controller_value(vfs: &Vfs, path: &str, class: &str, key: &str) -> Option<f64> {
    controllers(vfs, path, class)
        .iter()
        .find_map(|(_, t)| crate::guns::data::f(t, key))
}

/// The mine's damage record (`Explossive` `AmmoDamageInfo` in [`MINE_DAMAGE_FILE`]).
pub fn mine_damage(vfs: &Vfs) -> Option<AmmoDamage> {
    controllers(vfs, MINE_DAMAGE_FILE, "Explossive")
        .iter()
        .map(|(_, t)| crate::guns::data::ammo_damage(t, "AmmoDamageInfo."))
        .find(|d| d.max_effect > 0.0)
}

/// The `VisibleUnderWater` flag (`Under`) of node `node` in `path` or the nearest of its
/// descendants that has one (`None` without one): whether the model is drawn when it is
/// under water (the owner, 2026-12-13: the mine is seen under water by this flag).
pub fn visible_under_water(vfs: &Vfs, path: &str, node: &str) -> Option<bool> {
    let scene = opensh_formats::scene::Scene::parse(&vfs.read(path).ok()?).ok()?;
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

    /// The lifeboats and men in the water.
    pub fn survivors(&self) -> &[Survivor] {
        &self.survivors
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
    let h = &state.hazards;
    let floor = |x: f64, z: f64| state.seabed.depth_at(x, z);
    let mut out = Vec::new();
    let mut buf = Vec::new();
    let now = state.tick.seconds();
    for (i, f) in h.fields.iter().enumerate() {
        if !f.active_at(now) {
            continue;
        }
        buf.clear();
        field::mines_near(
            f,
            i as u32,
            state.seed,
            (c, radius),
            h.config.mine_layout(),
            &floor,
            &mut buf,
        );
        out.extend(
            buf.iter()
                .filter(|m| !h.detonated(i as u32, m.key))
                .map(|m| (i as u32, *m)),
        );
    }
    out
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

    /// Distance from `p` to the box (0 inside).
    fn distance(&self, p: DVec3) -> f64 {
        let rel = DVec2::new(p.x, p.z) - self.centre;
        let (a, c) = (rel.dot(self.forward), rel.dot(self.right));
        let da = (a.abs() - self.half.x).max(0.0);
        let dc = (c.abs() - self.half.y).max(0.0);
        let dy = (self.bottom - p.y).max(p.y - self.top).max(0.0);
        DVec3::new(da, dy, dc).length()
    }
}

/// Mines and nets of this tick (after collisions, before damage), then the survivors.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    state.hazards.blasts.clear();
    let now = state.tick.seconds();
    if state.hazards.fields.iter().any(|f| f.active_at(now)) {
        let hulls: Vec<(UnitId, Hull)> = state
            .ids()
            .filter_map(|id| unit_hull(state, id).map(|h| (id, h)))
            .collect();
        let mut contacts = Vec::new();
        for (id, hull) in hulls {
            mines(state, id, &hull, events);
            nets(state, id, hull, &mut contacts, events);
        }
        state.hazards.net_contacts = contacts;
    } else {
        state.hazards.net_contacts.clear();
    }
    survivors::update(state, events);
}

/// Sets off the mines the hull touches.
fn mines(state: &mut SimState, id: UnitId, hull: &Hull, events: &mut Vec<SimEvent>) {
    let side = state.units[id.index()].side;
    let r = state.hazards.config.mine_radius;
    let reach = hull.half.length() + r;
    // Quick out: no threatening minefield near the hull.
    let now = state.tick.seconds();
    if !state.hazards.fields.iter().any(|f| {
        f.kind == FieldKind::Mines
            && f.active_at(now)
            && hull.threatened(f.owner, side)
            && f.near(hull.centre, reach)
    }) {
        return;
    }
    let mut hits = Vec::new();
    for (f, mine) in mines_near(state, hull.centre, reach) {
        if !hull.threatened(state.hazards.fields[f as usize].owner, side) {
            continue;
        }
        if hull.distance(mine.position) <= r {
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
                strength: effect * crate::damage::REFERENCE_CHARGE
                    / crate::guns::data::TORPEDO_EFFECT,
            },
        });
        tracing::debug!(unit = id.0, field = f, "mine set off");
    }
}

/// Holds a submerged boat (or a ship whose keel reaches the net) that meets a net; damage
/// and `NetContact` on a new contact.
fn nets(
    state: &mut SimState,
    id: UnitId,
    mut hull: Hull,
    contacts: &mut Vec<(u32, u32)>,
    events: &mut Vec<SimEvent>,
) {
    // A surfaced boat passes over the nets (the owner, 2026-12-13).
    if hull.surfaced {
        return;
    }
    let side = state.units[id.index()].side;
    let (net_top, net_drop) = (state.hazards.config.net_top, state.hazards.config.net_drop);
    let reach = hull.half.length();
    let now = state.tick.seconds();
    for fi in 0..state.hazards.fields.len() {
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
