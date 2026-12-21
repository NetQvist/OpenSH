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
//! - **Explosive objects** ([`explosives`]): an object of the scene whose model carries the
//!   data's `Explossive` record goes off once when a weapon strikes it or a hull touches it,
//!   damages in its radius by the mines' rule and is gone; an explosion never sets off
//!   another explosive ([`blast_triggers`]).
//! - **Survivors** ([`survivors`]): a ship that sinks puts out lifeboats and men in the
//!   water, if the data has their models; they drift and are gone after a while.
//!
//! The fields come from the mission file ([`add_mission_fields`]) or a campaign's layers
//! ([`add_fields`]); the mines are drawn from the scenario seed whenever needed, so only
//! the fields and the mines set off are state. The explosive objects are placed by the
//! scenario; only those gone are state.

mod config;
mod contact;
pub mod data;
pub mod explosives;
pub mod field;
mod save;
pub mod survivors;
mod tick;

pub use config::*;
use contact::*;
pub use explosives::{Explosive, ExplosiveBlast, ExplosiveRecord, explosive_record};
pub use tick::blast_triggers;
pub use tick::*;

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
    /// Mines and explosive objects set off this tick, for the damage model (not saved: used
    /// in the same tick).
    blasts: Vec<MineBlast>,
    /// Explosive objects standing, by key (not saved: the scenario's rebuild places them).
    explosives: Vec<Explosive>,
    /// Keys of the explosive objects that went off, sorted.
    explosives_gone: Vec<u64>,
    /// Explosive objects set off this tick (not saved: used in the same tick).
    explosive_blasts: Vec<ExplosiveBlast>,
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

/// A mine or explosive object set off this tick: where, its rolled effect and its damage
/// record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MineBlast {
    /// The mine's or object's centre (mission frame).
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

    /// The mines and explosive objects set off this tick (the damage model reads them).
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

/// Loads the data's sizes ([`HazardConfig::shared`]); part of every scenario's loading
/// (`mission::finish_scenario`).
pub fn equip(vfs: &Vfs, state: &mut SimState) {
    state.hazards.config = HazardConfig::clone(&HazardConfig::shared(vfs));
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

impl HazardView {
    /// The hazards of `state` the renderer needs, near the player's boat.
    pub fn capture(state: &SimState) -> Self {
        Self::capture_for(state, state.player())
    }

    /// [`HazardView::capture`] with the mines and nets near `viewer` (a multiplayer
    /// machine's own boat; `None`: none shown).
    pub fn capture_for(state: &SimState, viewer: Option<UnitId>) -> Self {
        let h = &state.hazards;
        let mut view = HazardView {
            survivors: h.survivors.iter().map(Survivor::view).collect(),
            ..HazardView::default()
        };
        let Some(player) = viewer else {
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
