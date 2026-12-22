//! Flotation zones: how a ship whose data marks out her buoyant spaces takes water (owner:
//! damage).
//!
//! - `data/Zones.cfg`: each zone's `Flotability` (the share, in percent, of the ship's
//!   reserve buoyancy the zone holds), `FloodingTime` (seconds for a holed zone to fill),
//!   `Critic Flotation` (the least underwater damage that lets the sea in), `HitPoints`,
//!   `Armor Level`, `Multiplier`, `Critical Chance`, `Crash Depth` and `Category` (values
//!   trimmed: a padded `Critical=Yes` before a comment is yes).
//! - The unit's `.zon`: the `…ZonesCtrl` on the hull's own node (the node that carries the
//!   hull's `ColisionableObject`); its boxes are the zones that hold her buoyancy. The
//!   zones of her parts (hull halves, rudder, propellers, boats) take blasts too and strain
//!   the hull, but hold none of it. All placed in model space (engine frame, metres: +X
//!   starboard, +Y up, −Z bow, the waterline at y = 0).
//! - `data/Library/Torpedo.zon`: a torpedo warhead's reach (`MinRadius`, `MaxRadius`) and
//!   its armour piercing (`AP`). A depth charge, mine or bomb reaches by its own damage
//!   record ([`Burst`]).
//!
//! The rule ([`strike`], [`fill`]): a blast gives every zone within its reach its effect
//! (whole within the inner radius, falling off to a sixteenth at the outer one, as
//! [`super::blast_fall`]) over the zone's hit points, unless the zone's armour stops it.
//! That share wrecks the zone; where the zone lies under the sea at the blast it also holes
//! it. The share takes a moment to get there, longer the farther the zone ([`arrival`]).
//! A zone holed at least to its `Critic Flotation` (a wrecked zone counts as fully
//! holed) fills while its lowest point is under the sea, at its hole share over its
//! `FloodingTime` per second. A full zone holds its `Flotability` percent of the reserve
//! buoyancy; the ship founders when the filled shares reach a hundred. A blast that finds a
//! zone already wrecked, or wrecks it past whole, strains the hull by the rest; enough
//! strain near the seam of the hull halves can break her in two while she still floats
//! ([`break_odds`]). An explosive hit (a warhead, charge, mine or shell) inside a zone hits
//! it squarely when the shooter aimed at that zone type, or when the zone is critical, its
//! `Critical Chance` comes up and the hit pierces the box's armour: the blast then counts
//! `Multiplier` times and both its radii stretch by it. When the hull's own hit points
//! (`.zon` `Hit_Points`) are spent every zone is wrecked: she fills everywhere at once. A
//! zone with a `Crash Depth` fails past its share of it as the ship settles
//! ([`super::zone_crush`]).
//!
//! A ship's machinery ([`machinery()`]): the zone types name her engine rooms, screws and
//! rudder; each screw's revolutions fall with its engine room's wreck, and any wreck of them
//! marks her damaged.

use std::collections::HashMap;

use glam::DVec3;
use opensh_formats::ini::{Comments, Ini};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::guns::data::{AmmoDamage, tree};

/// Seconds a blast takes to reach a zone at its very edge, and more per metre of distance
/// to the zone's box: a zone 5 m away takes its share 8.2 s after the burst.
pub const ARRIVAL_AT_EDGE: f64 = 0.2;
/// See [`ARRIVAL_AT_EDGE`] (s/m).
pub const ARRIVAL_PER_METRE: f64 = 1.6;

/// A hull settled deeper than this (m below her floating line) no longer breaks in two:
/// she is going down already.
pub const BREAK_DEPTH_LIMIT: f64 = 1.0;

/// When a blast's share reaches a zone `distance` m from the burst (seconds after it).
pub fn arrival(distance: f64) -> f64 {
    ARRIVAL_AT_EDGE + ARRIVAL_PER_METRE * distance.max(0.0)
}

/// One zone of `Zones.cfg` as flotation sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct FloatZone {
    /// Section name.
    pub name: String,
    /// `Flotability`: the percent of the reserve buoyancy a full zone holds (0: none).
    pub flotability: f64,
    /// Fill rate of a fully holed zone (share per second: 1 / `FloodingTime`; 0 never).
    pub fill_rate: f64,
    /// `Critic Flotation`: the least hole share that lets the sea in.
    pub threshold: f64,
    /// `HitPoints` (effect units).
    pub hit_points: f64,
    /// `Armor Level` (`None`: -1 or absent).
    pub armour: Option<f64>,
    /// `Multiplier` of a square hit.
    pub multiplier: f64,
    /// `Critical Chance` when `Critical=Yes`, else 0.
    pub critical_chance: f64,
    /// `Crash Depth` (m; 0: none): the depth the zone fails at with the hull whole
    /// ([`super::zone_crush`]).
    pub crash_depth: f64,
    /// `Category` (trimmed; empty without one): the kind of room the zone is, as
    /// `Engines Room`.
    pub category: String,
}

/// The zones of a `Zones.cfg` by id, with the set's armour rule.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FloatTable {
    /// Zones by `[Zones List]` id.
    pub zones: HashMap<u32, FloatZone>,
    /// The armour rule of `[Global Params]`.
    pub penetration: super::equipment::Penetration,
}

impl FloatTable {
    /// Parses a `Zones.cfg` (never fails; no zones on bad input).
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
            let num = |k: &str| s.get_f64(k).filter(|v| v.is_finite());
            let critical = s
                .get("Critical")
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("Yes"));
            let time = num("FloodingTime").filter(|t| *t > 0.0);
            table.zones.insert(
                id,
                FloatZone {
                    name: s.name.clone(),
                    flotability: num("Flotability").unwrap_or(0.0).max(0.0),
                    fill_rate: time.map_or(0.0, |t| 1.0 / t),
                    threshold: num("Critic Flotation").unwrap_or(0.0).max(0.0),
                    hit_points: num("HitPoints").filter(|h| *h > 0.0).unwrap_or(1.0),
                    armour: num("Armor Level").filter(|a| *a >= 0.0),
                    multiplier: num("Multiplier").filter(|m| *m > 0.0).unwrap_or(1.0),
                    critical_chance: if critical {
                        num("Critical Chance").unwrap_or(0.0).clamp(0.0, 1.0)
                    } else {
                        0.0
                    },
                    crash_depth: num("Crash Depth").unwrap_or(0.0).max(0.0),
                    category: s.get("Category").unwrap_or("").trim().to_string(),
                },
            );
        }
        table
    }

    /// Reads `data/Zones.cfg`; missing: no zones (no ship floods by zones).
    pub fn load(vfs: &Vfs) -> Self {
        match vfs.read(super::keel::ZONES_CFG) {
            Ok(bytes) => Self::parse(&bytes),
            Err(e) => {
                tracing::debug!(error = %e, "zones file not read; no flotation zones");
                Self::default()
            }
        }
    }
}

/// How far a blast reaches the zones and how well it pierces them: the torpedo's damage
/// record (*data*, `Torpedo.zon` `AmmoDamageInfo`: stock 3 / 7 m, OAE 4.3 / 5.2 m, GWX
/// 4.3 / 5.5 m, `AP` 100).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    /// Radius of the whole effect (m).
    pub inner: f64,
    /// Radius beyond which nothing arrives (m).
    pub outer: f64,
    /// Armour piercing (`AP`).
    pub piercing: f64,
}

impl Default for Reach {
    /// The stock torpedo record (*data*: `MinRadius` 3, `MaxRadius` 7, `AP` 100 in every
    /// record of stock's `Torpedo.zon`).
    fn default() -> Self {
        Self {
            inner: 3.0,
            outer: 7.0,
            piercing: 100.0,
        }
    }
}

impl Reach {
    /// The reach of a damage record (`None`: it reaches nowhere).
    pub fn of(record: &AmmoDamage) -> Option<Self> {
        (record.max_radius > 0.0 && record.max_radius.is_finite()).then(|| Self {
            inner: record.min_radius.clamp(0.0, record.max_radius),
            outer: record.max_radius,
            piercing: record.penetration.max(0.0),
        })
    }

    /// The first torpedo record of the set that reaches anywhere; the stock one without.
    pub fn load(vfs: &Vfs) -> Self {
        vfs.read(crate::guns::data::TORPEDO_ZON)
            .ok()
            .and_then(|b| Scene::parse(&b).ok())
            .and_then(|zon| {
                zon.controllers
                    .iter()
                    .filter(|c| c.class == "AmmoDamageInfo")
                    .filter_map(|c| tree(c).map(|t| crate::guns::data::ammo_damage(&t, "")))
                    .filter(|d| d.max_effect > 0.0)
                    .find_map(|d| Self::of(&d))
            })
            .unwrap_or_default()
    }
}

/// A blast whose own damage record is known (a depth charge, mine or bomb): the record's
/// reach and the effect it carries at the burst, before any fall-off (data scale). A
/// torpedo's warhead has none: it reaches as the set's torpedo record ([`FloatPlan::reach`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Burst {
    /// The record's reach and piercing.
    pub reach: Reach,
    /// Effect at the burst point (data scale).
    pub effect: f64,
}

/// One zone box of a ship (model space).
#[derive(Debug, Clone, PartialEq)]
pub struct FloatBox {
    /// Zone id.
    pub zone: u32,
    /// Box centre.
    pub centre: DVec3,
    /// Half extents.
    pub half: DVec3,
    /// The box's own armour (`ArmorLevel` of the box, `None`: the zone's).
    pub armour: Option<f64>,
    /// A zone of the hull itself, which holds her buoyancy; the zones of her parts (the
    /// hull halves, rudder, propellers, boats) only take blasts and strain the hull.
    pub afloat: bool,
}

impl FloatBox {
    /// Distance from a model-space point to the box (0 inside or on it).
    pub fn distance(&self, p: DVec3) -> f64 {
        ((p - self.centre).abs() - self.half)
            .max(DVec3::ZERO)
            .length()
    }

    /// The point of the box nearest `p`.
    pub fn nearest(&self, p: DVec3) -> DVec3 {
        p.clamp(self.centre - self.half, self.centre + self.half)
    }

    /// Lowest height of the box.
    pub fn bottom(&self) -> f64 {
        self.centre.y - self.half.y
    }
}

/// A ship class's zones as flotation uses them.
#[derive(Debug, Clone, PartialEq)]
pub struct FloatPlan {
    /// The boxes of the hull's own zones in file order, then those of her parts.
    pub boxes: Vec<FloatBox>,
    /// Their zones' values by id.
    pub zones: HashMap<u32, FloatZone>,
    /// The hull's `Hit_Points` (effect units).
    pub hull_points: f64,
    /// The set's torpedo record's reach (for a blast without a record of its own).
    pub reach: Reach,
    /// The armour rule.
    pub penetration: super::equipment::Penetration,
    /// Model z where the hull halves meet (`None`: she does not break in two).
    pub seam: Option<f64>,
}

impl FloatPlan {
    /// The zone of box `i`.
    pub fn zone(&self, i: usize) -> Option<&FloatZone> {
        self.zones.get(&self.boxes.get(i)?.zone)
    }

    /// The share of the reserve buoyancy box `i` holds (0..1; 0 for a part's zone).
    pub fn holds(&self, i: usize) -> f64 {
        match (self.boxes.get(i), self.zone(i)) {
            (Some(b), Some(z)) if b.afloat => z.flotability / 100.0,
            _ => 0.0,
        }
    }

    /// True if any box holds reserve buoyancy (only then does the ship flood by zones).
    pub fn floats(&self) -> bool {
        (0..self.boxes.len()).any(|i| self.holds(i) > 0.0)
    }

    /// The first of the hull's own boxes (file order) that holds `p`, with its zone: the
    /// zone a blast at `p` strikes squarely.
    pub fn struck_zone(&self, p: DVec3) -> Option<(usize, &FloatZone)> {
        self.boxes
            .iter()
            .enumerate()
            .find(|(_, b)| b.afloat && b.distance(p) <= 0.0)
            .and_then(|(i, _)| Some((i, self.zone(i)?)))
    }

    /// Where an under-keel blast meets the hull above the model-space point `p`: the
    /// lowest bottom of the hull's own boxes over it (the keel where the data has one),
    /// else the hull bottom at `draft`.
    pub fn bottom_above(&self, p: DVec3, draft: f64) -> DVec3 {
        let over = |b: &&FloatBox| {
            b.afloat && (p.x - b.centre.x).abs() <= b.half.x && (p.z - b.centre.z).abs() <= b.half.z
        };
        let y = self
            .boxes
            .iter()
            .filter(over)
            .map(FloatBox::bottom)
            .fold(f64::MAX, f64::min);
        let y = if y < f64::MAX { y } else { -draft };
        DVec3::new(p.x, y.max(p.y), p.z)
    }

    /// The multiplier of an explosive hit (a warhead, charge, mine or shell) at `at` hitting
    /// its zone squarely, if it does (*reference*): the first of the hull's boxes holding
    /// `at` is of the zone type the shooter `aimed` at; or it belongs to a critical zone,
    /// `roll` (0..1) falls under the zone's chance, and the hit's `piercing`, spread across
    /// the penetration threshold by `spread` (0..1, ½ the piercing itself), reaches the
    /// box's armour.
    pub fn square_hit(
        &self,
        at: DVec3,
        aimed: Option<u32>,
        piercing: f64,
        roll: f64,
        spread: f64,
    ) -> Option<f64> {
        let (k, zone) = self.struck_zone(at)?;
        if aimed == Some(self.boxes[k].zone) {
            return Some(zone.multiplier);
        }
        if zone.critical_chance <= 0.0 || roll >= zone.critical_chance {
            return None;
        }
        let swing = 1.0 + self.penetration.threshold * (2.0 * spread.clamp(0.0, 1.0) - 1.0);
        let armour = self.boxes[k].armour.or(zone.armour).unwrap_or(0.0);
        (piercing * swing >= armour).then_some(zone.multiplier)
    }
}

/// One zone's state on a ship (saved with the ship's flooding).
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ZoneWater {
    /// How wrecked the zone is (0..1; 1: gone).
    pub wreck: f64,
    /// How holed it is under the sea (0..1).
    pub hole: f64,
    /// How full of water it is (0..1).
    pub fill: f64,
    /// Wreck a blast has dealt that has not reached the zone yet ([`arrival`]).
    pub wreck_coming: f64,
    /// Hole a blast has dealt that has not reached the zone yet.
    pub hole_coming: f64,
    /// Seconds until what is coming reaches the zone.
    pub coming_in: f64,
}

impl ZoneWater {
    /// The hole share that lets water in: whole once wrecked.
    pub fn opening(&self) -> f64 {
        if self.wreck >= 1.0 { 1.0 } else { self.hole }
    }

    /// True while a blast's share is on its way.
    pub fn awaits(&self) -> bool {
        self.wreck_coming > 0.0 || self.hole_coming > 0.0
    }
}

/// A blast's effect at the zones: `effect` (effect units, a square hit's multiplier
/// included) at model-space `at`, reaching `reach` × `stretch`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blast {
    /// Model-space point.
    pub at: DVec3,
    /// Effect (effect units).
    pub effect: f64,
    /// How far it reaches and how well it pierces (the torpedo's, or the blast's own record).
    pub reach: Reach,
    /// Reach scale of both radii (1, or a square hit's multiplier).
    pub stretch: f64,
}

/// Strikes the zones of `plan` with `blast`: each zone's share will wreck it, and hole it
/// where `under(point)` (the zone's point nearest the blast lies under the sea), once the
/// blast reaches it ([`arrival`], [`land`]). `bar(armour)` is the armour bar of a zone (effect
/// units; a blow below it does nothing). A blast with no reach (outer radius 0: a direct
/// hit) strikes only the box it bursts in (the first of the hull's boxes holding it, else
/// the nearest box) with its whole effect, and adds nothing to its hole. Returns the strain
/// on the hull at once: the hit points of each zone times the share it takes past whole,
/// counting what is still on its way to it.
pub fn strike(
    plan: &FloatPlan,
    zones: &mut [ZoneWater],
    blast: Blast,
    under: impl Fn(DVec3) -> bool,
    bar: impl Fn(f64) -> f64,
) -> f64 {
    let inner = blast.reach.inner * blast.stretch;
    let outer = blast.reach.outer * blast.stretch;
    let direct = blast.reach.outer <= 0.0;
    let struck = if direct {
        plan.struck_zone(blast.at).map(|(k, _)| k).or_else(|| {
            (0..plan.boxes.len())
                .filter(|k| plan.zone(*k).is_some())
                .min_by(|a, b| {
                    let (a, b) = (&plan.boxes[*a], &plan.boxes[*b]);
                    a.distance(blast.at).total_cmp(&b.distance(blast.at))
                })
        })
    } else {
        None
    };
    let mut strain = 0.0;
    for (i, (b, w)) in plan.boxes.iter().zip(zones.iter_mut()).enumerate() {
        let Some(z) = plan.zone(i) else { continue };
        if direct && struck != Some(i) {
            continue;
        }
        let gap = b.distance(blast.at);
        let blow = if direct {
            blast.effect
        } else {
            blast.effect * super::blast_fall(inner, outer, gap)
        };
        if blow <= 0.0 {
            continue;
        }
        if let Some(a) = b.armour.or(z.armour)
            && blow < bar(a)
        {
            continue;
        }
        let share = blow / z.hit_points;
        let dealt = (w.wreck + w.wreck_coming).min(1.0);
        strain += z.hit_points * (dealt + share - 1.0).max(0.0);
        let soon = if w.awaits() {
            w.coming_in.min(arrival(gap))
        } else {
            arrival(gap)
        };
        w.wreck_coming = (dealt + share).min(1.0) - w.wreck;
        if !direct && under(b.nearest(blast.at)) {
            w.hole_coming = (w.hole + w.hole_coming + share).min(1.0) - w.hole;
        }
        w.coming_in = soon;
    }
    strain
}

/// Lets `dt` seconds pass for the blasts on their way: what reaches a zone wrecks and holes
/// it.
pub fn land(zones: &mut [ZoneWater], dt: f64) {
    for w in zones.iter_mut().filter(|w| w.awaits()) {
        w.coming_in -= dt;
        if w.coming_in <= 0.0 {
            w.wreck = (w.wreck + w.wreck_coming).min(1.0);
            w.hole = (w.hole + w.hole_coming).min(1.0);
            w.wreck_coming = 0.0;
            w.hole_coming = 0.0;
            w.coming_in = 0.0;
        }
    }
}

/// The window about the seam of a hull without bounds (no length known) within which a
/// blast can break her in two (m; *reference*).
pub const SEAM_WINDOW_UNBOUNDED: f64 = 0.3;

/// What a blast left on a hull, for the test whether she breaks in two ([`break_odds`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strain {
    /// Model-space burst point.
    pub at: DVec3,
    /// The blast's effect (a square hit's multiplier included).
    pub effect: f64,
    /// The strain on the hull ([`strike`], plus how far her hit points are spent).
    pub load: f64,
    /// How far past her hit points the hull is (share of them; 0 while she has some left).
    pub spent: f64,
    /// How deep the hull has settled below her floating line (m).
    pub settled: f64,
}

/// The chance (0..1) that `s` breaks a hull of `length` m whose halves meet at `seam` in
/// two (*reference*). Only a load of 10 or more, from a burst below the waterline within a
/// tenth of the length of the seam ([`SEAM_WINDOW_UNBOUNDED`] where the length is unknown),
/// on a hull not yet settled past [`BREAK_DEPTH_LIMIT`], can break her; the chance is a
/// tenth of the load per unit of effect, raised by the spent share and falling to nothing
/// at the window's edge.
pub fn break_odds(s: &Strain, seam: f64, length: f64) -> f64 {
    let reachable =
        s.load >= 10.0 && s.at.y <= 0.0 && s.settled <= BREAK_DEPTH_LIMIT && s.effect > 0.0;
    let window = if length > 0.0 {
        0.1 * length
    } else {
        SEAM_WINDOW_UNBOUNDED
    };
    let off = 0.1 * (s.at.z - seam).abs() / window;
    if !reachable || off > 0.1 {
        return 0.0;
    }
    let chance = 0.1 * s.load / s.effect * (1.0 + s.spent.max(0.0));
    ((1.0 - 10.0 * off) * chance).clamp(0.0, 1.0)
}

/// Zone water added this tick: for each box that fills, the share of the ship's reserve it
/// took in (`Flotability` / 100 × the fill gained). `wet(box)` says whether the box's lowest
/// point is under the sea; `pace` slows the filling (the realism switch).
pub fn fill(
    plan: &FloatPlan,
    zones: &mut [ZoneWater],
    wet: impl Fn(&FloatBox) -> bool,
    dt: f64,
    pace: f64,
) -> Vec<(usize, f64)> {
    let mut out = Vec::new();
    for (i, (b, w)) in plan.boxes.iter().zip(zones.iter_mut()).enumerate() {
        // The box's own state first: nearly every box is whole.
        let open = w.opening();
        if open <= 0.0 || w.fill >= 1.0 {
            continue;
        }
        let Some(z) = plan.zone(i) else { continue };
        let holds = plan.holds(i);
        if holds <= 0.0 || open < z.threshold || !wet(b) {
            continue;
        }
        let before = w.fill;
        w.fill = (w.fill + z.fill_rate * open * dt * pace).min(1.0);
        let gained = w.fill - before;
        if gained > 0.0 {
            out.push((i, gained * holds));
        }
    }
    out
}

/// The share of the reserve the zones hold now (1: she founders).
pub fn held(plan: &FloatPlan, zones: &[ZoneWater]) -> f64 {
    zones
        .iter()
        .enumerate()
        .filter(|(_, w)| w.fill != 0.0)
        .map(|(i, w)| w.fill * plan.holds(i))
        .sum()
}

/// True once the zones hold all her reserve between them: she can no longer float, whatever
/// room her compartments have left.
pub fn swamped(plan: &FloatPlan, zones: &[ZoneWater]) -> bool {
    held(plan, zones) >= 1.0
}

/// Wrecks every zone of the hull itself: her hit points are spent.
pub fn wreck_hull(plan: &FloatPlan, zones: &mut [ZoneWater]) {
    for (b, w) in plan.boxes.iter().zip(zones.iter_mut()) {
        if b.afloat {
            w.wreck = 1.0;
        }
    }
}

/// The flotation plan of a model (`data/…/<unit>.dat`): the boxes of the `…ZonesCtrl` on
/// the node that carries the hull's `ColisionableObject` (named as the model, else the
/// `.zon`'s first such object); `None` without a `.zon`, without the hull's zones, or when
/// none of them holds reserve buoyancy.
pub fn plan_of(
    vfs: &Vfs,
    table: &FloatTable,
    model: &str,
    reach: Reach,
    seam: Option<f64>,
) -> Option<FloatPlan> {
    let stem = opensh_vfs::without_extension(model);
    let zon = opensh_assets::shared::unit_scene(vfs, &format!("{stem}.zon")).ok()?;
    let dat = opensh_assets::shared::unit_scene(vfs, model).ok();
    let root = stem.rsplit('/').next().unwrap_or(stem);
    let named = |id| {
        dat.as_ref()
            .and_then(|d| d.name(id))
            .is_some_and(|n| n.eq_ignore_ascii_case(root))
    };
    let objects: Vec<_> = zon
        .controllers
        .iter()
        .filter(|c| c.class == "ColisionableObject")
        .collect();
    let hull = objects
        .iter()
        .find(|c| named(c.target))
        .or(objects.first())?;
    let hull_points = tree(hull)
        .and_then(|t| t.number("Hit_Points"))
        .filter(|h| h.is_finite() && *h > 0.0)?;
    let mut plan = FloatPlan {
        boxes: Vec::new(),
        zones: HashMap::new(),
        hull_points,
        reach,
        penetration: table.penetration,
        seam,
    };
    // The hull's own zones first (in file order), then those of her parts.
    let mut ctrls: Vec<_> = zon
        .controllers
        .iter()
        .filter(|c| c.class.ends_with("ZonesCtrl"))
        .collect();
    ctrls.sort_by_key(|c| c.target != hull.target);
    for ctrl in ctrls {
        let afloat = ctrl.target == hull.target;
        let Some(t) = tree(ctrl) else { continue };
        let Some(list) = t.get("Boxes").and_then(|v| v.as_array()) else {
            continue;
        };
        let place = dat
            .as_ref()
            .and_then(|d| super::keel::node_transform(d, ctrl.target))
            .or_else(|| super::keel::node_transform(&zon, ctrl.target));
        let Some(place) = place else { continue };
        for b in list {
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
            let (lo, hi) = super::keel::placed_box(place, min, max);
            plan.zones.entry(id).or_insert_with(|| zone.clone());
            plan.boxes.push(FloatBox {
                zone: id,
                centre: (lo + hi) / 2.0,
                half: (hi - lo) / 2.0,
                armour: b
                    .get("ArmorLevel")
                    .and_then(|v| v.as_f32())
                    .map(f64::from)
                    .filter(|a| a.is_finite() && *a >= 0.0),
                afloat,
            });
        }
    }
    plan.floats().then_some(plan)
}

mod machinery;
pub use machinery::*;

#[cfg(test)]
mod in_play;

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "[Global Params]\r\nPenetration Threshold=0.2\r\nArmor Level Factor=4\r\n\
        [Zones List]\r\n0=Keel\r\n1=Main\r\n2=Upper\r\n\r\n\
        [Keel]\r\nMultiplier=1\r\nFlotability=15\r\nFloodingTime=1300\r\nCritic Flotation=0.05\r\n\
        HitPoints=200\r\nArmor Level=20\r\nCritical=Yes\r\nCritical Chance=0.02\r\n\r\n\
        [Main]\r\nMultiplier=1\r\nFlotability=22\r\nFloodingTime=950\r\nCritic Flotation=0.42\r\n\
        HitPoints=120\r\nArmor Level=9\r\nCritical=No\r\nCritical Chance=0.5\r\n\r\n\
        [Upper]\r\nFlotability=25\r\nFloodingTime=45\r\nCritic Flotation=0.25\r\nHitPoints=25\r\nArmor Level=-1\r\n";

    /// A merchant-like plan: a keel along the bottom, a main zone on each side amidships,
    /// an upper zone above the water.
    fn plan() -> FloatPlan {
        let t = FloatTable::parse(CFG.as_bytes());
        let b = |zone, centre: [f64; 3], half: [f64; 3]| FloatBox {
            zone,
            centre: DVec3::from(centre),
            half: DVec3::from(half),
            armour: None,
            afloat: true,
        };
        FloatPlan {
            boxes: vec![
                b(0, [0.0, -6.9, 0.0], [1.0, 1.0, 40.0]),
                b(1, [5.0, 0.0, 0.0], [5.0, 6.5, 8.0]),
                b(1, [-5.0, 0.0, 0.0], [5.0, 6.5, 8.0]),
                b(2, [0.0, 6.5, 0.0], [9.0, 2.0, 14.0]),
            ],
            zones: t.zones,
            hull_points: 400.0,
            reach: Reach::default(),
            penetration: t.penetration,
            seam: Some(0.0),
        }
    }

    /// A torpedo-like blast of `effect` at `at`.
    fn blast(at: DVec3, effect: f64, stretch: f64) -> Blast {
        Blast {
            at,
            effect,
            reach: Reach::default(),
            stretch,
        }
    }

    /// Fresh zones for `p`.
    fn dry(p: &FloatPlan) -> Vec<ZoneWater> {
        vec![ZoneWater::default(); p.boxes.len()]
    }

    /// A blast on the starboard main zone's side, 3 m down.
    const SIDE: DVec3 = DVec3::new(9.25, -3.0, 0.0);

    #[test]
    fn parses_flotation_values() {
        let t = FloatTable::parse(CFG.as_bytes());
        let main = &t.zones[&1];
        assert_eq!(main.flotability, 22.0);
        assert!((main.fill_rate - 1.0 / 950.0).abs() < 1e-12);
        assert_eq!(main.threshold, 0.42);
        assert_eq!(main.armour, Some(9.0));
        // Not critical: the chance is ignored.
        assert_eq!(main.critical_chance, 0.0);
        assert_eq!(t.zones[&0].critical_chance, 0.02);
        assert_eq!(t.zones[&2].armour, None);
        assert!(FloatTable::parse(b"\xff\x00junk").zones.is_empty());
    }

    #[test]
    fn a_side_hit_holes_one_zone_and_it_fills_over_its_time() {
        let p = plan();
        let mut zones = dry(&p);
        let strain = strike(
            &p,
            &mut zones,
            blast(SIDE, 150.0, 1.0),
            |q| q.y < 0.0,
            |_| 0.0,
        );
        // The struck side's main zone only: wrecked past whole by a quarter, the strain
        // counted at once (the zone's 120 hit points × the quarter).
        assert!((strain - 30.0).abs() < 1e-9, "{strain}");
        assert_eq!(zones[2], ZoneWater::default());
        assert_eq!(zones[0], ZoneWater::default());
        // The share reaches the zone it lies in 0.2 s after the burst.
        assert_eq!((zones[1].wreck_coming, zones[1].hole_coming), (1.0, 1.0));
        assert!((zones[1].coming_in - 0.2).abs() < 1e-12);
        assert!(fill(&p, &mut zones, |_| true, 1.0, 1.0).is_empty());
        land(&mut zones, 0.15);
        assert_eq!(zones[1].wreck, 0.0);
        land(&mut zones, 0.1);
        assert_eq!((zones[1].wreck, zones[1].hole), (1.0, 1.0));
        assert!(!zones[1].awaits());
        let mut taken = 0.0;
        for _ in 0..950 {
            taken += fill(&p, &mut zones, |_| true, 1.0, 1.0)
                .iter()
                .map(|x| x.1)
                .sum::<f64>();
        }
        assert!((zones[1].fill - 1.0).abs() < 1e-9);
        assert!((taken - 0.22).abs() < 1e-9 && (held(&p, &zones) - 0.22).abs() < 1e-9);
    }

    #[test]
    fn under_the_threshold_or_above_the_sea_no_water() {
        let p = plan();
        let mut zones = dry(&p);
        // A weak blow: a third of the main zone, under its threshold of 0.42.
        let strain = strike(
            &p,
            &mut zones,
            blast(SIDE, 40.0, 1.0),
            |q| q.y < 0.0,
            |_| 0.0,
        );
        land(&mut zones, 1.0);
        assert_eq!(strain, 0.0);
        assert!((zones[1].hole - 1.0 / 3.0).abs() < 1e-12);
        assert!(fill(&p, &mut zones, |_| true, 1.0, 1.0).is_empty());
        // A second as weak one takes it past the threshold: it fills at its hole share.
        strike(
            &p,
            &mut zones,
            blast(SIDE, 40.0, 1.0),
            |q| q.y < 0.0,
            |_| 0.0,
        );
        land(&mut zones, 1.0);
        let gains = fill(&p, &mut zones, |_| true, 1.0, 1.0);
        assert_eq!(gains.len(), 1);
        assert!((gains[0].1 - 0.22 * (2.0 / 3.0) / 950.0).abs() < 1e-12);
        // Above the sea the blast wrecks without holing.
        let mut zones = dry(&p);
        strike(&p, &mut zones, blast(SIDE, 150.0, 1.0), |_| false, |_| 0.0);
        land(&mut zones, 1.0);
        assert_eq!((zones[1].wreck, zones[1].hole), (1.0, 0.0));
        // The upper zone wrecked above the sea fills only while it is wet.
        let mut zones = vec![ZoneWater::default(); p.boxes.len()];
        zones[3].wreck = 1.0;
        assert!(fill(&p, &mut zones, |_| false, 1.0, 1.0).is_empty());
        assert_eq!(fill(&p, &mut zones, |_| true, 1.0, 1.0).len(), 1);
    }

    #[test]
    fn armour_stops_a_weak_blow() {
        let p = plan();
        let mut zones = dry(&p);
        let strain = strike(
            &p,
            &mut zones,
            blast(SIDE, 150.0, 1.0),
            |_| true,
            |_| 1000.0,
        );
        assert_eq!(strain, 0.0);
        assert!(zones.iter().all(|w| *w == ZoneWater::default()));
        // The bar is asked with the box's own armour before the zone's.
        let mut p = plan();
        p.boxes[1].armour = Some(3.0);
        let mut zones = dry(&p);
        strike(
            &p,
            &mut zones,
            blast(SIDE, 150.0, 1.0),
            |_| true,
            |a| {
                if a == 3.0 { 0.0 } else { 1000.0 }
            },
        );
        assert_eq!(zones[1].wreck_coming, 1.0);
        // A zone without armour (`Armor Level` -1) meets no bar.
        let mut zones = dry(&p);
        let high = DVec3::new(0.0, 6.5, 0.0);
        strike(
            &p,
            &mut zones,
            blast(high, 150.0, 1.0),
            |_| false,
            |_| 1000.0,
        );
        assert_eq!(zones[3].wreck_coming, 1.0);
    }

    #[test]
    fn a_square_hit_stretches_both_radii_by_the_multiplier() {
        let p = plan();
        let keel = DVec3::new(0.0, -7.9, 0.0);
        // The upper zone's box lies 12.4 m above the keel's bottom: out of a torpedo's
        // 7 m, within it × 3 (21 m).
        let mut zones = dry(&p);
        strike(
            &p,
            &mut zones,
            blast(keel, 150.0, 1.0),
            |q| q.y < 0.0,
            |_| 0.0,
        );
        assert_eq!(zones[3].wreck_coming, 0.0);
        let mut zones = dry(&p);
        strike(
            &p,
            &mut zones,
            blast(keel, 150.0, 3.0),
            |q| q.y < 0.0,
            |_| 0.0,
        );
        let gap = p.boxes[3].distance(keel);
        let r = Reach::default();
        let want = 150.0 * crate::damage::blast_fall(r.inner * 3.0, r.outer * 3.0, gap) / 25.0;
        assert!(
            (zones[3].wreck_coming - want.min(1.0)).abs() < 1e-9,
            "{zones:?}"
        );
        assert!(zones[3].wreck_coming > 0.0);
    }

    #[test]
    fn a_square_hit_needs_a_critical_zone_the_roll_and_the_piercing() {
        let p = plan();
        let keel = DVec3::new(0.0, -7.9, 0.0);
        // The keel: critical at 2 %, armour 20.
        assert_eq!(p.square_hit(keel, None, 100.0, 0.01, 0.5), Some(1.0));
        assert_eq!(p.square_hit(keel, None, 100.0, 0.02, 0.5), None);
        // The piercing swings ±20 % (the penetration threshold): 18 reaches 20 only at the top.
        assert_eq!(p.square_hit(keel, None, 18.0, 0.0, 0.5), None);
        assert_eq!(p.square_hit(keel, None, 18.0, 0.0, 1.0), Some(1.0));
        // The main zone is not critical; outside every box there is no square hit.
        assert_eq!(p.square_hit(SIDE, None, 100.0, 0.0, 0.5), None);
        assert_eq!(
            p.square_hit(DVec3::new(30.0, -3.0, 0.0), None, 100.0, 0.0, 0.5),
            None
        );
        // A critical zone with its own multiplier gives it.
        let mut p = plan();
        p.zones.get_mut(&0).unwrap().multiplier = 5.0;
        assert_eq!(p.square_hit(keel, None, 100.0, 0.0, 0.5), Some(5.0));
    }

    #[test]
    fn an_aimed_zone_is_hit_squarely_without_the_roll_or_the_piercing() {
        let mut p = plan();
        p.zones.get_mut(&1).unwrap().multiplier = 3.0;
        // The main zone (id 1) is not critical: aimed at, a round inside it multiplies
        // whatever the roll and its piercing; aimed elsewhere, nothing.
        assert_eq!(p.square_hit(SIDE, Some(1), 0.0, 0.99, 0.0), Some(3.0));
        assert_eq!(p.square_hit(SIDE, Some(0), 100.0, 0.0, 0.5), None);
        // Aimed at the keel, a round outside its box goes by the struck zone's own rule.
        let keel = DVec3::new(0.0, -7.9, 0.0);
        assert_eq!(p.square_hit(keel, Some(2), 100.0, 0.5, 0.5), None);
        assert_eq!(p.square_hit(keel, Some(0), 1.0, 0.5, 0.0), Some(1.0));
    }

    #[test]
    fn padded_flags_and_categories_read_as_written() {
        // Tab- and space-padded values before an inline comment, as the packs write them.
        let cfg = "[Zones List]\r\n0=Keel\r\n1=Engines\r\n2=Hold\r\n\
            [Keel]\r\nHitPoints=120\r\nMultiplier=5\r\nCritical=Yes\t\t\t;keel\r\n\
            Critical Chance=0.02\r\nCrash Depth=18\t;m\r\nFlotability=10\r\n\
            [Engines]\r\nHitPoints=200\r\nCategory=Engines Room   \r\nCritical=No\t\t\t\t\r\n\
            Critical Chance=0.5\r\n\
            [Hold]\r\nHitPoints=100\r\nCategory=\tEngines Room\t\t;fix\r\nCritical=  yes  ;x\r\n\
            Critical Chance=0.1\r\n";
        let t = FloatTable::parse(cfg.as_bytes());
        assert_eq!(t.zones[&0].critical_chance, 0.02);
        assert_eq!(t.zones[&0].crash_depth, 18.0);
        assert_eq!(t.zones[&1].critical_chance, 0.0);
        assert_eq!(t.zones[&1].category, "Engines Room");
        assert_eq!(t.zones[&2].category, "Engines Room");
        assert_eq!(t.zones[&2].critical_chance, 0.1);
        assert_eq!(t.zones[&1].crash_depth, 0.0);
    }

    #[test]
    fn a_far_zone_takes_its_share_later() {
        assert!((arrival(0.0) - 0.2).abs() < 1e-12);
        assert!((arrival(5.0) - 8.2).abs() < 1e-12);
        assert_eq!(arrival(-1.0), arrival(0.0));
        let p = plan();
        let mut zones = dry(&p);
        // A burst on the bottom of the starboard main zone, the keel 4 m off; a wide reach.
        let at = DVec3::new(5.0, -6.5, 0.0);
        let mut wide = blast(at, 150.0, 1.0);
        wide.reach = Reach {
            inner: 10.0,
            outer: 12.0,
            piercing: 100.0,
        };
        strike(&p, &mut zones, wide, |q| q.y < 0.0, |_| 0.0);
        let keel_gap = p.boxes[0].distance(at);
        assert!((zones[0].coming_in - arrival(keel_gap)).abs() < 1e-12);
        land(&mut zones, 0.5);
        assert_eq!(zones[1].wreck, 1.0);
        assert_eq!(zones[0].wreck, 0.0);
        land(&mut zones, arrival(keel_gap));
        assert!((zones[0].wreck - 0.75).abs() < 1e-12);
        // A second blast while one is on its way: the earlier arrival holds, the shares add.
        let mut zones = dry(&p);
        strike(
            &p,
            &mut zones,
            blast(SIDE, 40.0, 1.0),
            |q| q.y < 0.0,
            |_| 0.0,
        );
        zones[1].coming_in = 0.1;
        strike(
            &p,
            &mut zones,
            blast(SIDE, 40.0, 1.0),
            |q| q.y < 0.0,
            |_| 0.0,
        );
        assert!((zones[1].coming_in - 0.1).abs() < 1e-12);
        assert!((zones[1].wreck_coming - 2.0 / 3.0).abs() < 1e-12);
        // Shares on the way count for the strain: a third more past whole.
        let strain = strike(
            &p,
            &mut zones,
            blast(SIDE, 80.0, 1.0),
            |q| q.y < 0.0,
            |_| 0.0,
        );
        assert!((strain - 40.0).abs() < 1e-9, "{strain}");
    }

    #[test]
    fn a_record_gives_its_reach() {
        let record = AmmoDamage {
            min_effect: 100.0,
            max_effect: 200.0,
            penetration: 15.0,
            min_radius: 1.0,
            max_radius: 25.0,
        };
        assert_eq!(
            Reach::of(&record),
            Some(Reach {
                inner: 1.0,
                outer: 25.0,
                piercing: 15.0
            })
        );
        // An inner radius past the outer is held to it; no outer radius reaches nowhere.
        let odd = AmmoDamage {
            min_radius: 30.0,
            ..record
        };
        assert_eq!(Reach::of(&odd).map(|r| r.inner), Some(25.0));
        let none = AmmoDamage {
            max_radius: 0.0,
            ..record
        };
        assert_eq!(Reach::of(&none), None);
        // A depth charge's reach takes zones a torpedo's never would.
        let p = plan();
        let mut zones = dry(&p);
        let off = DVec3::new(20.0, -3.0, 0.0);
        let mut charge = blast(off, 150.0, 1.0);
        assert_eq!(strike(&p, &mut zones, charge, |_| true, |_| 0.0), 0.0);
        assert!(zones.iter().all(|w| !w.awaits()));
        charge.reach = Reach::of(&record).unwrap();
        strike(&p, &mut zones, charge, |_| true, |_| 0.0);
        assert!(zones[1].awaits());
    }

    #[test]
    fn the_zones_swamp_her_at_her_whole_reserve() {
        let p = plan();
        let mut zones = dry(&p);
        // 15 + 22 + 22 + 25 = 84 % in this plan: never swamped, even all full.
        for w in &mut zones {
            w.fill = 1.0;
        }
        assert!((held(&p, &zones) - 0.84).abs() < 1e-12);
        assert!(!swamped(&p, &zones));
        // With a bigger upper zone the shares pass a hundred (104 %).
        let mut p = plan();
        p.zones.get_mut(&2).unwrap().flotability = 45.0;
        assert!(swamped(&p, &zones));
        // 99.5 %: not yet.
        zones[3].fill = 0.9;
        assert!(!swamped(&p, &zones));
    }

    #[test]
    fn under_keel_blasts_land_on_the_keel() {
        let p = plan();
        let at = p.bottom_above(DVec3::new(0.3, -9.5, 2.0), 8.0);
        assert!((at.y + 7.9).abs() < 1e-9, "{at}");
        assert_eq!(p.struck_zone(at).map(|(i, _)| i), Some(0));
        // Off the keel's breadth: the lowest box above (a main zone).
        let off = p.bottom_above(DVec3::new(4.0, -9.5, 2.0), 8.0);
        assert!((off.y + 6.5).abs() < 1e-9, "{off}");
        // Beyond every box (aft of the keel's 40 m): the hull bottom at her draught.
        let aft = p.bottom_above(DVec3::new(0.0, -9.5, 45.0), 8.0);
        assert_eq!(aft, DVec3::new(0.0, -8.0, 45.0));
        assert_eq!(p.struck_zone(aft), None);
        // A point already above the bottom stays where it is.
        let inside = DVec3::new(0.0, -7.0, 2.0);
        assert_eq!(p.bottom_above(inside, 8.0), inside);
        // A part's box is never the bottom.
        let mut p = plan();
        p.boxes.push(FloatBox {
            zone: 1,
            centre: DVec3::new(0.0, -9.0, 0.0),
            half: DVec3::new(1.0, 0.5, 5.0),
            armour: None,
            afloat: false,
        });
        assert!((p.bottom_above(DVec3::new(0.3, -12.0, 0.0), 8.0).y + 7.9).abs() < 1e-9);
    }

    #[test]
    fn a_part_takes_the_blast_but_holds_no_buoyancy() {
        let mut p = plan();
        // A hull half's box over the starboard side, after the hull's own boxes.
        p.boxes.push(FloatBox {
            zone: 1,
            centre: DVec3::new(5.0, 0.0, 0.0),
            half: DVec3::new(5.0, 6.5, 8.0),
            armour: None,
            afloat: false,
        });
        assert_eq!(p.struck_zone(SIDE).map(|(i, _)| i), Some(1));
        let mut zones = dry(&p);
        let strain = strike(
            &p,
            &mut zones,
            blast(SIDE, 150.0, 1.0),
            |q| q.y < 0.0,
            |_| 0.0,
        );
        // Both strain the hull; only the hull's own zone fills.
        assert!((strain - 60.0).abs() < 1e-9, "{strain}");
        land(&mut zones, 1.0);
        let gains = fill(&p, &mut zones, |_| true, 1.0, 1.0);
        assert_eq!(gains.iter().map(|x| x.0).collect::<Vec<_>>(), vec![1]);
        assert_eq!(p.holds(4), 0.0);
        // Spent hit points wreck the hull's own zones at once, not the part's.
        let mut zones = dry(&p);
        wreck_hull(&p, &mut zones);
        let wrecked: Vec<f64> = zones.iter().map(|w| w.wreck).collect();
        assert_eq!(wrecked, vec![1.0, 1.0, 1.0, 1.0, 0.0]);
        // The three reaching under the sea fill, the keel slowest; the upper one stays dry.
        let gains = fill(&p, &mut zones, |b| b.bottom() < 0.0, 1.0, 1.0);
        assert_eq!(gains.iter().map(|x| x.0).collect::<Vec<_>>(), vec![0, 1, 2]);
        assert!((gains[0].1 - 0.15 / 1300.0).abs() < 1e-15);
        assert!((held(&p, &zones) - (0.15 / 1300.0 + 2.0 * 0.22 / 950.0)).abs() < 1e-15);
    }

    /// A strain of `load` from a burst at `at` on a hull afloat with hit points left.
    fn strain(at: DVec3, load: f64) -> Strain {
        Strain {
            at,
            effect: 150.0,
            load,
            spent: 0.0,
            settled: 0.0,
        }
    }

    #[test]
    fn breaks_only_near_the_seam() {
        let low = DVec3::new(9.0, -3.0, 0.0);
        // A load under 10 never breaks her.
        assert_eq!(break_odds(&strain(low, 9.9), 0.0, 140.0), 0.0);
        // At the seam a tenth of the load per unit of effect: 30 / 150 / 10.
        let near = break_odds(&strain(low, 30.0), 0.0, 140.0);
        assert!((near - 0.02).abs() < 1e-12, "{near}");
        // Half way to a tenth of the length off the seam: half of it.
        let off = break_odds(&strain(DVec3::new(9.0, -3.0, 7.0), 30.0), 0.0, 140.0);
        assert!((off - 0.01).abs() < 1e-12, "{off}");
        // Past a tenth of the length: nothing.
        let far = strain(DVec3::new(9.0, -3.0, 15.0), 30.0);
        assert_eq!(break_odds(&far, 0.0, 140.0), 0.0);
        // A burst above the waterline: nothing.
        assert_eq!(
            break_odds(&strain(DVec3::new(9.0, 1.0, 0.0), 30.0), 0.0, 140.0),
            0.0
        );
        // A hull past her hit points breaks more readily.
        let spent = Strain {
            spent: 0.5,
            ..strain(low, 30.0)
        };
        assert!((break_odds(&spent, 0.0, 140.0) - 0.03).abs() < 1e-12);
        // A hull settled a metre deep still breaks; deeper, no more.
        let settled = |m: f64| Strain {
            settled: m,
            ..strain(low, 30.0)
        };
        assert!((break_odds(&settled(1.0), 0.0, 140.0) - 0.02).abs() < 1e-12);
        assert_eq!(break_odds(&settled(1.01), 0.0, 140.0), 0.0);
        // The chance holds at 1 for a great load.
        assert_eq!(break_odds(&strain(low, 1e6), 0.0, 140.0), 1.0);
        // Without bounds the window is 0.3 m about the seam.
        let at = |z: f64| break_odds(&strain(DVec3::new(0.0, -3.0, z), 1e6), 0.0, 0.0);
        assert_eq!(at(0.2), 1.0);
        assert_eq!(at(0.31), 0.0);
    }
}
