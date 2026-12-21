//! What can burn on a unit, from the data (owner: fire).
//!
//! - `data/Zones.cfg` (`notes/content/rules/damage-zones.md`): per zone id (`[Zones List]`
//!   index) its `HitPoints`, `Multiplier`, `CargoType` (`None`, `Ammo`, `Fuel`, `Custom`)
//!   and the fire effects it starts (`Effect<n>=#Fire_small, 40`: a small fire from 40 %
//!   damage; `#Fire_big`: a big one); `[Global Params]` `CargoExplosionRange` and the
//!   cargo blasts' strength multipliers `AmmoForceMultiplyer` / `FuelForceMultiplyer`.
//! - The unit's `.zon` (`notes/formats/zon.md`): the `…ZonesCtrl` boxes (`Boxes[].Min/Max`
//!   in the target node's space, original units; `Type` = zone id), placed in model space
//!   (engine frame, metres: +X starboard, +Y up, −Z bow) through the node chain of the
//!   paired `.dat` (`opensh_assets::frame`).
//!
//! A box becomes a [`BurnZone`] when its zone has a fire effect or holds fuel,
//! ammunition or custom cargo. Boxes of one zone type that touch are merged, except
//! boxes that carry cargo: each of those is a zone of its own.
//! Classes without such boxes get zones from their hull and cargo kind
//! ([`fallback_zones`], *guesses*).

use std::collections::BTreeMap;

use glam::{DVec3, Mat4, Vec3};
use opensh_formats::ini::{Comments, Ini};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::damage::CargoKind;
use crate::guns::data::tree;
use crate::state::{ClassParams, UnitClass};

/// The zones file.
pub const ZONES_CFG: &str = "data/Zones.cfg";

/// What a zone holds (`CargoType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ZoneCargo {
    /// Nothing that burns or explodes by itself.
    #[default]
    None,
    /// Ammunition: explodes when destroyed.
    Ammo,
    /// Fuel oil: ignites, explodes weakly when destroyed.
    Fuel,
    /// The unit's hold cargo, from the mission's `CargoInt`.
    Custom,
}

/// Size class of a fire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FireSize {
    /// `#Fire_small`.
    #[default]
    Small,
    /// `#Fire_big`.
    Big,
}

/// One `Effect<n>=#<name>, <percent>` line of a zone: the named particle effect the zone
/// plays from `start` of its damage on (`Zones.cfg` header: "the amount of the damage (in
/// percents) the effect starts from").
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneEffect {
    /// The effect name as written (`#Small_splinter_explosion`, `#dc_bubbles`, ...).
    pub name: String,
    /// The damage share (0..1) at which it starts.
    pub start: f64,
}

impl ZoneEffect {
    /// Whether this is one of the fire links (`#Fire_small`, `#Fire_big`), which the fire
    /// model plays itself ([`ZoneDef::fire`]).
    pub fn is_fire(&self) -> bool {
        fire_size(&self.name).is_some()
    }
}

/// One zone of `Zones.cfg`.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneDef {
    /// Section name.
    pub name: String,
    /// `HitPoints` (effect units: one torpedo = 150).
    pub hit_points: f64,
    /// `Multiplier` on hits to the zone.
    pub multiplier: f64,
    /// `Flotability` (0 when the zone has none): what a box of this type adds to a ship's
    /// drop-out sum while it holds water (`asw::dropped_out`).
    pub flotability: f64,
    /// `CargoType`.
    pub cargo: ZoneCargo,
    /// The first fire effect and the damage share (0..1) at which it starts.
    pub fire: Option<(FireSize, f64)>,
    /// Every fire effect line, by rising start share (the highest line reached takes over).
    pub fire_lines: Vec<(FireSize, f64)>,
    /// `Armor Level` (`None`: -1 or absent, no armour).
    pub armour: Option<f64>,
    /// Every `Effect<n>` line in file order, fire links included.
    pub effects: Vec<ZoneEffect>,
    /// `Critical Chance` when `Critical=Yes` (0 when the zone is not critical or the file
    /// gives no chance): the chance that a contact hit on the zone breaks the hull
    /// (`damage::critical_chance`).
    pub critical_chance: f64,
}

impl ZoneDef {
    /// Whether the zone can burn or explode.
    pub fn burnable(&self) -> bool {
        self.fire.is_some() || self.cargo != ZoneCargo::None
    }

    /// Whether the unit tracks the zone at all: it can burn or explode, plays a named
    /// effect other than a fire, or can break the hull (`Critical`).
    pub fn tracked(&self) -> bool {
        self.burnable() || self.critical_chance > 0.0 || self.effects.iter().any(|e| !e.is_fire())
    }
}

/// `Zones.cfg`: the zones by id and the cargo explosion constants.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneTable {
    /// Zones by id.
    pub zones: BTreeMap<u32, ZoneDef>,
    /// `CargoExplosionRange` (m; stock 25, mods 15).
    pub cargo_explosion_range: f64,
    /// `AmmoExplosion`: the effect an ammunition explosion plays (`None`: the line is
    /// absent or commented out, no effect).
    pub ammo_explosion: Option<String>,
    /// `FuelExplosion`: the effect a fuel explosion plays (`None` as above: GWX's line is
    /// commented out, so its fuel blasts have no fireball).
    pub fuel_explosion: Option<String>,
    /// `AmmoForceMultiplyer`: the strength multiplier of an ammunition blast (*data*: stock
    /// 4.0, OAE and GWX 1.5; [`AMMO_FORCE`] where the line is absent).
    pub ammo_force: f64,
    /// `FuelForceMultiplyer`: the strength multiplier of a fuel or other cargo blast
    /// (*data*: 0.5 in all three sets; [`FUEL_FORCE`] where the line is absent).
    pub fuel_force: f64,
}

/// Ammunition blast multiplier of a set whose `Zones.cfg` has no `AmmoForceMultiplyer`
/// (*guess*).
pub const AMMO_FORCE: f64 = 2.0;
/// Fuel and other cargo blast multiplier of a set whose `Zones.cfg` has no
/// `FuelForceMultiplyer` (*guess*).
pub const FUEL_FORCE: f64 = 1.0;

impl Default for ZoneTable {
    /// The stock explosion range, the fallback cargo multipliers ([`AMMO_FORCE`],
    /// [`FUEL_FORCE`]) and no zones.
    fn default() -> Self {
        Self {
            zones: BTreeMap::new(),
            cargo_explosion_range: 25.0,
            ammo_explosion: None,
            fuel_explosion: None,
            ammo_force: AMMO_FORCE,
            fuel_force: FUEL_FORCE,
        }
    }
}

impl ZoneTable {
    /// Parses a `Zones.cfg` (never fails; unknown values keep defaults).
    pub fn parse(bytes: &[u8]) -> Self {
        let ini = Ini::parse(bytes, Comments::Inline);
        let mut table = Self::default();
        if let Some(g) = ini.section("Global Params") {
            let num = |k: &str| g.get_f64(k).filter(|v| v.is_finite() && *v > 0.0);
            if let Some(v) = num("CargoExplosionRange") {
                table.cargo_explosion_range = v;
            }
            // A multiplier of 0 is a set's own choice (no blast strength), so it is kept.
            let force = |k: &str| g.get_f64(k).filter(|v| v.is_finite() && *v >= 0.0);
            if let Some(v) = force("AmmoForceMultiplyer") {
                table.ammo_force = v;
            }
            if let Some(v) = force("FuelForceMultiplyer") {
                table.fuel_force = v;
            }
            let name = |k: &str| {
                g.get(k)
                    .map(|v| v.trim().to_string())
                    .filter(|v| v.starts_with('#') && v.len() > 1)
            };
            table.ammo_explosion = name("AmmoExplosion");
            table.fuel_explosion = name("FuelExplosion");
        }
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
            let cargo = match s.get("CargoType").map(str::trim) {
                Some(c) if c.eq_ignore_ascii_case("Ammo") => ZoneCargo::Ammo,
                Some(c) if c.eq_ignore_ascii_case("Fuel") => ZoneCargo::Fuel,
                Some(c) if c.eq_ignore_ascii_case("Custom") => ZoneCargo::Custom,
                _ => ZoneCargo::None,
            };
            let effects: Vec<ZoneEffect> = s
                .entries
                .iter()
                .filter(|e| e.key.trim().to_ascii_lowercase().starts_with("effect"))
                .filter_map(|e| zone_effect(&s.name, &e.value))
                .collect();
            let mut fire_lines: Vec<(FireSize, f64)> = effects
                .iter()
                .filter_map(|e| Some((fire_size(&e.name)?, e.start)))
                .collect();
            fire_lines.sort_by(|a, b| a.1.total_cmp(&b.1));
            let fire = effects
                .iter()
                .find_map(|e| Some((fire_size(&e.name)?, e.start)));
            let critical = s
                .get("Critical")
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("Yes"));
            let critical_chance = if critical {
                s.get_f64("Critical Chance")
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0)
            } else {
                0.0
            };
            table.zones.insert(
                id,
                ZoneDef {
                    name: s.name.clone(),
                    hit_points: s.get_f64("HitPoints").filter(|v| *v > 0.0).unwrap_or(1.0),
                    multiplier: s.get_f64("Multiplier").filter(|v| *v > 0.0).unwrap_or(1.0),
                    flotability: s
                        .get_f64("Flotability")
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .unwrap_or(0.0),
                    cargo,
                    fire,
                    fire_lines,
                    armour: s
                        .get_f64("Armor Level")
                        .filter(|a| a.is_finite() && *a > 0.0),
                    effects,
                    critical_chance,
                },
            );
        }
        table
    }

    /// Reads `data/Zones.cfg`; missing: no zones (every class takes the fallback zones).
    pub fn load(vfs: &Vfs) -> Self {
        match vfs.read(ZONES_CFG) {
            Ok(bytes) => Self::parse(&bytes),
            Err(e) => {
                tracing::debug!(error = %e, "zones file not read; fire zones from the hull");
                Self::default()
            }
        }
    }
}

/// The fire size a `#Fire_small` / `#Fire_big` effect name stands for.
fn fire_size(name: &str) -> Option<FireSize> {
    if name.eq_ignore_ascii_case("#Fire_big") {
        Some(FireSize::Big)
    } else if name.eq_ignore_ascii_case("#Fire_small") {
        Some(FireSize::Small)
    } else {
        None
    }
}

/// `#Fire_small, 40` → (`#Fire_small`, 0.40). Tolerates a repeated `Effect1=` inside the
/// value (an OAE line) and blanks; a line without a `#name` is logged once (per zone and
/// text) and skipped; a missing or unreadable percent is 100.
fn zone_effect(zone: &str, value: &str) -> Option<ZoneEffect> {
    let v = value.rsplit('=').next()?;
    let (name, percent) = match v.split_once(',') {
        Some((n, p)) => (n.trim(), p.trim().parse::<f64>().ok()),
        None => (v.trim(), None),
    };
    if !name.starts_with('#') || name.len() < 2 {
        warn_once(&format!(
            "zone {zone}: effect line {value:?} has no #name; skipped"
        ));
        return None;
    }
    let percent = percent.filter(|p| p.is_finite()).unwrap_or(100.0);
    Some(ZoneEffect {
        name: name.to_string(),
        start: (percent / 100.0).clamp(0.0, 1.0),
    })
}

/// Logs `message` as a warning the first time only.
pub(crate) fn warn_once(message: &str) {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let seen = SEEN.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut seen) = seen.lock()
        && seen.insert(message.to_string())
    {
        tracing::warn!("{message}");
    }
}

/// A part of a unit that can burn or explode (model space, engine frame, metres).
#[derive(Debug, Clone, PartialEq)]
pub struct BurnZone {
    /// Zone id (`Zones.cfg`), `None` for fallback zones.
    pub zone: Option<u32>,
    /// Box centre.
    pub centre: DVec3,
    /// Box half extents.
    pub half: DVec3,
    /// Hit points (effect units).
    pub hit_points: f64,
    /// Damage multiplier.
    pub multiplier: f64,
    /// What it holds.
    pub cargo: ZoneCargo,
    /// Fire effect and its start share.
    pub fire: Option<(FireSize, f64)>,
    /// Every fire line by rising start share (the highest reached takes over; empty for
    /// boat compartments, which never burn).
    pub fire_lines: Vec<(FireSize, f64)>,
    /// Index of the boat compartment (`damage::BOAT_COMPARTMENTS`) for submarines.
    pub compartment: Option<usize>,
    /// The zone's named effects other than fires ([`ZoneDef::effects`]).
    pub effects: Vec<ZoneEffect>,
    /// `Critical Chance` of a `Critical` zone ([`ZoneDef::critical_chance`]).
    pub critical_chance: f64,
    /// Volume (m³) of the box a cargo explosion of this zone sets off: its own `.zon` box
    /// (cargo boxes are never merged: each box of the data is a zone of its own,
    /// twoteam/answers_round3_detect.md AI 8.2 (A); the blast is sized by its own box,
    /// behaviour_spec_two_team.md 6.8 (A)); 0 for a fallback zone, which never explodes
    /// ([`fallback_zones`]).
    pub blast_volume: f64,
}

impl BurnZone {
    /// Whether the zone can burn or explode ([`ZoneDef::burnable`]); a tracked zone that
    /// does not only plays its effects or counts for the critical roll.
    pub fn burns(&self) -> bool {
        self.fire.is_some() || self.cargo != ZoneCargo::None
    }

    /// Size of the box (m): the cube root of its volume. The size of a cargo explosion
    /// (twoteam/behaviour_spec_two_team.md 6.8 (A): set by the zone's box size).
    pub fn box_size(&self) -> f64 {
        (8.0 * self.half.x * self.half.y * self.half.z)
            .max(0.0)
            .cbrt()
    }

    /// Distance from a model-space point to the box (0 inside).
    pub fn distance(&self, p: DVec3) -> f64 {
        let d = ((p - self.centre).abs() - self.half).max(DVec3::ZERO);
        d.length()
    }

    /// Distance between two boxes (0 if they overlap).
    pub fn gap(&self, other: &BurnZone) -> f64 {
        let d = ((self.centre - other.centre).abs() - self.half - other.half).max(DVec3::ZERO);
        d.length()
    }
}

/// Boxes of one zone type closer than this are merged into one burn zone (m). *Guess*
/// (the data splits a hold or deck into many small boxes).
pub const MERGE_GAP: f64 = 2.0;

/// The burn zones of a class from its `.zon` boxes; empty if it has none.
pub fn zones_of(vfs: &Vfs, table: &ZoneTable, model: &str) -> Vec<BurnZone> {
    boxes_of(vfs, table, model, ZoneDef::tracked)
}

/// Every damage zone of a class's `.zon` boxes whose type is in the table, burnable or not
/// (merged as [`zones_of`]); empty if it has none.
pub fn all_zones_of(vfs: &Vfs, table: &ZoneTable, model: &str) -> Vec<BurnZone> {
    boxes_of(vfs, table, model, |_| true)
}

/// The `.zon` boxes of `model` whose zone `keep` accepts.
fn boxes_of(
    vfs: &Vfs,
    table: &ZoneTable,
    model: &str,
    keep: impl Fn(&ZoneDef) -> bool,
) -> Vec<BurnZone> {
    let mut raw: Vec<BurnZone> = Vec::new();
    for b in placed_boxes(vfs, model) {
        let Ok(id) = u32::try_from(b.zone) else {
            continue;
        };
        let Some(def) = table.zones.get(&id).filter(|d| keep(d)) else {
            continue;
        };
        raw.push(BurnZone {
            zone: Some(id),
            centre: (b.lo + b.hi) / 2.0,
            half: (b.hi - b.lo) / 2.0,
            hit_points: def.hit_points,
            multiplier: def.multiplier,
            cargo: def.cargo,
            fire: def.fire,
            fire_lines: def.fire_lines.clone(),
            compartment: None,
            effects: def
                .effects
                .iter()
                .filter(|e| !e.is_fire())
                .cloned()
                .collect(),
            critical_chance: def.critical_chance,
            blast_volume: box_volume(b.lo, b.hi),
        });
    }
    merge(raw)
}

/// One `…ZonesCtrl` box of a model as the data places it (model space, engine frame,
/// metres), whatever its zone type.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedBox {
    /// `Boxes[].Type` (a `[Zones List]` id; −1 or ids outside the list in the packs).
    pub zone: i32,
    /// Lower corner.
    pub lo: DVec3,
    /// Upper corner.
    pub hi: DVec3,
}

/// Every `…ZonesCtrl` box of `model`'s `.zon` (the `.dat` path; the `.zon` beside it),
/// placed in model space through the paired `.dat`'s node chain (the `.zon`'s own nodes
/// when the target is not in the `.dat`), in file order; empty without a `.zon`. Shared by
/// the fire zones and the collision hulls (`collision::hull`).
pub fn placed_boxes(vfs: &Vfs, model: &str) -> Vec<PlacedBox> {
    let Some(zon_path) = opensh_vfs::sibling_of(model, "dat", "zon") else {
        return Vec::new();
    };
    // Shared with the unit's other readers during a load (`opensh_assets::shared::unit_scene`).
    let Ok(zon) = opensh_assets::shared::unit_scene(vfs, &zon_path) else {
        return Vec::new();
    };
    let dat = opensh_assets::shared::unit_scene(vfs, model).ok();
    let mut out = Vec::new();
    for c in zon
        .controllers
        .iter()
        .filter(|c| c.class.ends_with("ZonesCtrl"))
    {
        let Some(t) = tree(c) else { continue };
        let Some(boxes) = t.get("Boxes").and_then(|v| v.as_array()) else {
            continue;
        };
        let place = dat
            .as_ref()
            .and_then(|d| node_transform(d, c.target))
            .or_else(|| node_transform(&zon, c.target));
        let Some(place) = place else { continue };
        for b in boxes {
            let (Some(min), Some(max), Some(zone)) = (
                b.get("Min").and_then(|v| v.as_vec3()),
                b.get("Max").and_then(|v| v.as_vec3()),
                b.get("Type").and_then(|v| v.as_i32()),
            ) else {
                continue;
            };
            let (lo, hi) = placed_box(place, min, max);
            out.push(PlacedBox { zone, lo, hi });
        }
    }
    out
}

/// Engine-frame model transform of a node: its local transforms up the parent chain.
pub(crate) fn node_transform(
    scene: &Scene,
    id: opensh_formats::container::ObjectId,
) -> Option<Mat4> {
    let mut node = scene.node(id)?;
    let mut m = opensh_assets::frame::local_transform(node.translation, node.rotation);
    for _ in 0..64 {
        if node.parent.is_none() {
            return Some(m);
        }
        let Some(parent) = scene.node(node.parent) else {
            return Some(m);
        };
        m = opensh_assets::frame::local_transform(parent.translation, parent.rotation) * m;
        node = parent;
    }
    Some(m)
}

/// A node-space box (original units, corners in any order) as a model-space AABB.
fn placed_box(m: Mat4, a: [f32; 3], b: [f32; 3]) -> (DVec3, DVec3) {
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

/// Volume (m³) of the box between two corners.
fn box_volume(lo: DVec3, hi: DVec3) -> f64 {
    let s = (hi - lo).abs();
    s.x * s.y * s.z
}

/// Merges boxes of one zone type that touch (within [`MERGE_GAP`]); order is kept by the
/// first box of each group (deterministic). Boxes that carry cargo are never merged: each
/// takes its own damage and explodes on its own, sized by itself
/// (twoteam/behaviour_spec_two_team.md 6.8 (A), round 4: no merged hold).
fn merge(mut zones: Vec<BurnZone>) -> Vec<BurnZone> {
    let mut out: Vec<BurnZone> = Vec::new();
    for z in zones.drain(..) {
        if z.cargo != ZoneCargo::None {
            out.push(z);
            continue;
        }
        match out
            .iter_mut()
            .find(|o| o.zone == z.zone && o.gap(&z) <= MERGE_GAP)
        {
            Some(o) => {
                let lo = (o.centre - o.half).min(z.centre - z.half);
                let hi = (o.centre + o.half).max(z.centre + z.half);
                o.centre = (lo + hi) / 2.0;
                o.half = (hi - lo) / 2.0;
                o.blast_volume = o.blast_volume.max(z.blast_volume);
            }
            None => out.push(z),
        }
    }
    out
}

/// A boat's compartment zones: one per compartment she has (`spans`: metres forward of
/// midships, `damage::BOAT_COMPARTMENTS` order, [`crate::damage::equipment::compartment_spans`]),
/// low in the hull, with the compartment's stock hit points; empty for classes that are not
/// submarines. They never burn (twoteam/damage_control_spec_two_team.md 2.1 (A)): only their
/// named effects play (set by `fire::set_boat_compartments`).
pub fn boat_zones(class: &UnitClass, spans: &[Option<[f64; 2]>]) -> Vec<BurnZone> {
    let ClassParams::Submarine(p) = &class.params else {
        return Vec::new();
    };
    let (b, t) = (p.ship.hull.beam.max(2.0), p.ship.hull.draught.max(1.0));
    spans
        .iter()
        .zip(crate::damage::BOAT_COMPARTMENTS.iter())
        .enumerate()
        .filter_map(|(i, (span, c))| {
            let [lo, hi] = (*span)?;
            Some(BurnZone {
                zone: None,
                centre: DVec3::new(0.0, -0.3 * t, -(lo + hi) / 2.0),
                half: DVec3::new(0.4 * b, 0.4 * t, (hi - lo) / 2.0),
                hit_points: c.hit_points,
                multiplier: 1.0,
                cargo: ZoneCargo::None,
                fire: None,
                fire_lines: Vec::new(),
                compartment: Some(i),
                effects: Vec::new(),
                critical_chance: 0.0,
                blast_volume: 0.0,
            })
        })
        .collect()
}

/// Fallback zones for a class without burnable `.zon` boxes, from its hull and cargo kind
/// (*guesses* in the data's values: holds and tanks are `Custom` cargo zones of 100 hit
/// points along the middle 70 % of the hull, deck cargo the stock `Load` zone (20 hit
/// points, small fire from 40 %), a fuel bunker of 100 hit points (multiplier 5) at the
/// machinery space, warships ammunition bunkers of 50 hit points fore and aft).
/// Submarines get their eight compartments (no fire, see `fire`); aircraft and torpedoes
/// nothing. A fallback zone never explodes: a ship without boxes of her own (a stand-in
/// hull) has nothing to explode (twoteam/behaviour_spec_two_team.md 6.8 (A), round 4); its
/// cargo kind only says what burns and spills at a break (`ignite::break_fires`).
pub fn fallback_zones(class: &UnitClass) -> Vec<BurnZone> {
    let (p, submarine) = match &class.params {
        ClassParams::Ship(p) => (p, false),
        ClassParams::Submarine(p) => (&p.ship, true),
        _ => return Vec::new(),
    };
    let (l, b, t) = (
        p.hull.length.max(5.0),
        p.hull.beam.max(2.0),
        p.hull.draught.max(1.0),
    );
    let zone = |along: f64, len: f64, y: f64, h: f64, cargo, fire, hp: f64, mult: f64| BurnZone {
        zone: None,
        centre: DVec3::new(0.0, y, -along),
        half: DVec3::new(0.4 * b, h, len / 2.0),
        hit_points: hp,
        multiplier: mult,
        cargo,
        fire,
        fire_lines: fire.into_iter().collect(),
        compartment: None,
        effects: Vec::new(),
        critical_chance: 0.0,
        blast_volume: 0.0,
    };
    if submarine {
        let spans = crate::damage::equal_spans(l, &[true; 8]);
        return boat_zones(class, &spans);
    }
    let kind = CargoKind::of(p.unit_type, l);
    let warship = p.is_warship();
    let mut out = Vec::new();
    let holds = ((0.7 * l / 20.0).round() as usize).clamp(1, 8);
    let hold = 0.7 * l / holds as f64;
    for i in 0..holds {
        let along = -0.35 * l + (i as f64 + 0.5) * hold;
        if !warship {
            out.push(zone(
                along,
                hold,
                -0.3 * t,
                0.5 * t,
                ZoneCargo::Custom,
                None,
                100.0,
                1.0,
            ));
        }
        if kind != CargoKind::Tanker && !warship {
            out.push(zone(
                along,
                hold * 0.6,
                1.5,
                1.0,
                ZoneCargo::None,
                Some((FireSize::Small, 0.4)),
                20.0,
                1.0,
            ));
        }
    }
    let machinery = if kind == CargoKind::Tanker {
        -0.4 * l
    } else {
        -0.1 * l
    };
    out.push(zone(
        machinery,
        0.1 * l,
        -0.4 * t,
        0.4 * t,
        ZoneCargo::Fuel,
        None,
        100.0,
        5.0,
    ));
    if warship {
        for along in [0.3 * l, -0.3 * l] {
            out.push(zone(
                along,
                0.06 * l,
                -0.4 * t,
                0.3 * t,
                ZoneCargo::Ammo,
                None,
                50.0,
                5.0,
            ));
        }
        out.push(zone(
            0.0,
            0.2 * l,
            2.0,
            1.5,
            ZoneCargo::None,
            Some((FireSize::Small, 0.5)),
            20.0,
            1.0,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "[Zones List]\r\n0=Keel\r\n1=Load\r\n2=Bunker\r\n3=Hold\r\n4=Big\r\n\r\n\
        [Keel]\r\nHitPoints=120\r\nMultiplier=5\r\nCargoType=None\r\n\r\n\
        [Load]\r\nHitPoints=20\r\nCargoType=None\r\nEffect1=#Fire_small, 40\r\nEffect2=#Small_splinter_explosion, 100\r\n\r\n\
        [Bunker]\r\nHitPoints=100\r\nMultiplier=5\r\nCargoType=Fuel\r\n\r\n\
        [Hold]\r\nHitPoints=100\r\nCargoType=Custom\r\n\r\n\
        [Big]\r\nHitPoints=50\r\nEffect1=Effect1=#Fire_big, 20\r\n\r\n\
        [Global Params]\r\nCargoExplosionRange=15.0;  range\r\nAmmoExplosion=#Splinter_explosion\r\nAmmoForceMultiplyer=1.5\r\n;FuelExplosion=#oil_explosion\r\nFuelForceMultiplyer=0.5\r\n";

    #[test]
    fn parses_zones_and_globals() {
        let t = ZoneTable::parse(CFG.as_bytes());
        assert_eq!(t.cargo_explosion_range, 15.0);
        assert_eq!((t.ammo_force, t.fuel_force), (1.5, 0.5));
        // A commented-out line is no effect.
        assert_eq!(t.ammo_explosion.as_deref(), Some("#Splinter_explosion"));
        assert_eq!(t.fuel_explosion, None);
        assert!(!t.zones[&0].burnable());
        assert_eq!(t.zones[&1].fire, Some((FireSize::Small, 0.4)));
        assert_eq!(t.zones[&2].cargo, ZoneCargo::Fuel);
        assert_eq!(t.zones[&2].multiplier, 5.0);
        assert_eq!(t.zones[&3].cargo, ZoneCargo::Custom);
        assert_eq!(t.zones[&4].fire, Some((FireSize::Big, 0.2)));
        assert!(ZoneTable::parse(b"garbage\x00\xff").zones.is_empty());
    }

    #[test]
    fn reads_the_cargo_force_multipliers_or_keeps_the_fallbacks() {
        // The stock lines, with their trailing comments.
        let stock = "[Global Params]\r\nCargoExplosionRange=25.0;  range\r\n\
            AmmoForceMultiplyer=4.0;  multiplied by this factor\r\n\
            FuelForceMultiplyer=0.5;  multiplied by this factor\r\n";
        let t = ZoneTable::parse(stock.as_bytes());
        assert_eq!((t.ammo_force, t.fuel_force), (4.0, 0.5));
        // A set without the lines (or with commented-out or unreadable ones) keeps 2 / 1.
        let none = "[Global Params]\nCargoExplosionRange=15.0\n;AmmoForceMultiplyer=3\n\
            FuelForceMultiplyer=abc\n";
        let t = ZoneTable::parse(none.as_bytes());
        assert_eq!((t.ammo_force, t.fuel_force), (AMMO_FORCE, FUEL_FORCE));
        assert_eq!((AMMO_FORCE, FUEL_FORCE), (2.0, 1.0));
    }

    #[test]
    fn reads_every_effect_line_and_the_critical_keys() {
        let cfg = "[Zones List]\n0=Load\n1=Fuel\n2=F_PlaneEngine\n3=Odd\n4=Plain\n\n\
            [Load]\nHitPoints=20\nEffect1=#Fire_small, 40\nEffect2=#Small_splinter_explosion, 100\n\n\
            [Fuel]\nHitPoints=90\nCargoType=Fuel\nCritical=Yes\nCritical Chance=0.05\n\n\
            [F_PlaneEngine]\nHitPoints=10\nEffect1=#plane_damaged, 20\nEffect2=#plane_on_fire, 60\nCritical=NO\nCritical Chance=0.5\n\n\
            [Odd]\nEffect1=no name here, 5\nEffect2=#dc_bubbles\nCritical=Yes\nCritical Chance=\n\n\
            [Plain]\nHitPoints=5\n";
        let t = ZoneTable::parse(cfg.as_bytes());
        let load = &t.zones[&0];
        assert_eq!(load.effects.len(), 2);
        assert_eq!(load.effects[1].name, "#Small_splinter_explosion");
        assert_eq!(load.effects[1].start, 1.0);
        assert_eq!(load.fire, Some((FireSize::Small, 0.4)));
        assert!(load.tracked() && load.critical_chance == 0.0);
        // Critical zones are tracked and carry their chance.
        assert_eq!(t.zones[&1].critical_chance, 0.05);
        assert!(t.zones[&1].tracked());
        // Aircraft zones parse; their `#plane_*` links are kept by name.
        let plane = &t.zones[&2];
        assert_eq!(plane.effects[0].name, "#plane_damaged");
        assert_eq!(plane.effects[1].start, 0.6);
        assert!(!plane.burnable() && plane.tracked());
        // Not `Critical=Yes`: the chance is ignored. A line without a name is skipped, a
        // missing percent is 100, a blank chance is 0.
        assert_eq!(plane.critical_chance, 0.0);
        let odd = &t.zones[&3];
        assert_eq!(odd.effects.len(), 1);
        assert_eq!(odd.effects[0].start, 1.0);
        assert_eq!(odd.critical_chance, 0.0);
        assert!(!t.zones[&4].tracked());
    }

    #[test]
    fn merges_touching_boxes_of_one_type() {
        let z = |zone, x: f64| BurnZone {
            zone: Some(zone),
            centre: DVec3::new(x, 0.0, 0.0),
            half: DVec3::ONE,
            hit_points: 10.0,
            multiplier: 1.0,
            cargo: ZoneCargo::None,
            fire: None,
            fire_lines: Vec::new(),
            compartment: None,
            effects: Vec::new(),
            critical_chance: 0.0,
            blast_volume: 8.0,
        };
        let m = merge(vec![z(1, 0.0), z(1, 3.0), z(2, 3.0), z(1, 20.0)]);
        assert_eq!(m.len(), 3);
        assert_eq!(m[0].centre.x, 1.5);
        assert_eq!(m[0].half.x, 2.5);
        // The merged zone's blast keeps one box, not the merged volume.
        assert_eq!(m[0].blast_volume, 8.0);
    }
}
