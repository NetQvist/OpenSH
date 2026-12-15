//! A boat's repairable equipment (design: `documentation/simulation/damage.md`, "Damage control";
//! data: `notes/content/rules/boats.md`, `[SUBMARINEn]` equipment tables, and
//! `notes/content/rules/damage-zones.md`).
//!
//! Each `[SUBMARINEn]` section of `Basic.cfg` lists its compartments (`Comp<k>=<id>`, the
//! crew compartment ids) with their equipment slots (`Subs<kj>=<name>`, `<name>=<slot>`,
//! `TimeRecovery<kj>` 1..3) and ends with `<zone id>=<slot>` lines tying the slots to the
//! `Zones.cfg` zones, which carry `HitPoints` and `Destructible`. The menu string of a slot
//! is `451 + slot` (`Attack Periscope` .. `Hydrophones Receivers`, 44 of 44).

use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use super::{BOAT_COMPARTMENTS, BoatSystem, CompartmentZone, OUTER_ZONES, OuterZone};
use crate::crew::{BoatLayout, Compartment};
use crate::data::DataError;

/// `Zones.cfg` (zone hit points and `Destructible`).
pub const ZONES_CFG: &str = "data/Zones.cfg";
/// Menu string of equipment slot 0 (`Attack Periscope`); slot `n` is `451 + n`.
pub const SLOT_NAME_STRING: u32 = 451;
/// Hit points of a slot whose zone the data does not give (the common equipment value of
/// `Zones.cfg`, 100). *Guess.*
const DEFAULT_HIT_POINTS: f64 = 100.0;

/// One repairable piece of equipment of a boat.
#[derive(Debug, Clone, PartialEq)]
pub struct EquipmentDef {
    /// Slot index of `[SUBMARINEn]` (0..43 in stock; the menu string is `451 + slot`).
    pub slot: u16,
    /// Slot name as in the data (`AttackPeriscope`, `StarboardDieselEngine`, ...).
    pub name: String,
    /// The location it is in (the crew compartment ids of the data).
    pub location: Compartment,
    /// `Zones.cfg` zone id (`<zone>=<slot>` lines), if mapped.
    pub zone: Option<u32>,
    /// The zone's `HitPoints` (*data*).
    pub hit_points: f64,
    /// The zone's `Destructible`: at zero health the item is destroyed and cannot be
    /// repaired at sea (*data*; manual: destroyed systems are replaced in base).
    pub destructible: bool,
    /// The zone's `Armor Level` (*data*; `None` for -1 or a zone the data does not give):
    /// a shell is held off by it ([`Penetration`]). OAE thins it (stock / OAE:
    /// periscopes 25 / 5, motors 25 / 10, bow tubes 20 / 5, hydrophone 15 / 5).
    pub armour: Option<f64>,
    /// `TimeRecovery` 1..3 (*data*; Likely its repair effort class: the time it takes is
    /// [`super::repair`]'s).
    pub recovery: u8,
    /// The aggregate system the simulation's consumers read (`DamageState::system_health`).
    pub system: Option<BoatSystem>,
}

impl EquipmentDef {
    /// The menu string id of its name (`451 + slot`; *data*).
    pub fn name_string(&self) -> u32 {
        SLOT_NAME_STRING + u32::from(self.slot)
    }
}

/// The equipment of one boat type.
#[derive(Debug, Clone, PartialEq)]
pub struct BoatEquipment {
    /// The `[SUBMARINEn]` index (0 II, 1 VII, 2 IX, 3 XXI).
    pub type_index: usize,
    /// Items in data order.
    pub items: Vec<EquipmentDef>,
    /// The pressure-hull compartments, stern first, with the set's `Zones.cfg` values
    /// ([`compartment_zones`]).
    pub compartments: [CompartmentZone; 8],
    /// Which of those the boat type has (*data*: the hull compartments its `[SUBMARINEn]`
    /// lists as `Comp<k>`; the Type II and XXI have no stern torpedo room); all when the
    /// section lists none.
    pub hull_present: [bool; 8],
    /// The armour rule of `Zones.cfg` `[Global Params]`.
    pub penetration: Penetration,
    /// The zones outside the pressure hull (tower, deck casing, flak; [`OUTER_ZONES`]
    /// order) with the set's `Zones.cfg` values ([`outer_zones`]).
    pub outer: [OuterZone; 3],
    /// Which of those the boat type has (*data*: its `[SUBMARINEn]` lists the location as
    /// `Comp<k>`: the Type II and XXI list no deck casing); all when the section lists none.
    pub outer_present: [bool; 3],
}

/// The armour rule of `Zones.cfg` `[Global Params]` (*data*: `Armor Level Factor` 4 and
/// `Penetration Threshold` 0.2 in all three sets).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Penetration {
    /// `Armor Level Factor`: a round's damage effect is held against armour level × this.
    pub factor: f64,
    /// `Penetration Threshold`.
    pub threshold: f64,
}

impl Default for Penetration {
    fn default() -> Self {
        Self {
            factor: 4.0,
            threshold: 0.2,
        }
    }
}

impl Penetration {
    /// Reads `[Global Params]` (a missing value keeps the default).
    pub fn from_ini(zones: &Ini) -> Self {
        let d = Self::default();
        let Some(s) = zones.section("Global Params") else {
            return d;
        };
        let positive = |k: &str| s.get_f64(k).filter(|v| v.is_finite() && *v > 0.0);
        Self {
            factor: positive("Armor Level Factor").unwrap_or(d.factor),
            threshold: positive("Penetration Threshold").unwrap_or(d.threshold),
        }
    }

    /// Share of a round's damage that gets through `armour` (an `Armor Level`; `None`:
    /// all of it) for a round of damage `effect`: all of it when the effect reaches
    /// armour × factor (the observer, 2026-12-12); below that, a glancing share
    /// effect / (armour × factor) while it is at least the `Penetration Threshold`, and
    /// nothing under it (*our reading* of the threshold: "mostly glance off", the observer,
    /// 2026-12-13).
    pub fn share(&self, armour: Option<f64>, effect: f64) -> f64 {
        let Some(level) = armour.filter(|a| *a > 0.0) else {
            return 1.0;
        };
        let ratio = effect.max(0.0) / (level * self.factor);
        if ratio >= 1.0 {
            1.0
        } else if ratio >= self.threshold {
            ratio
        } else {
            0.0
        }
    }
}

/// A boat hull's armour and strength (*data*): the `ArmorLevel` and `Hit_Points` of the
/// `ColisionableObject` on the root node of the class's `.zon` (Type VIIC: stock 25 and
/// 250, OAE and GWX 10 and 500) and `[Global Params] Armor Level Factor` of `Zones.cfg`
/// (4 in all three sets).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullArmour {
    /// `ArmorLevel`.
    pub level: f64,
    /// `Armor Level Factor`.
    pub factor: f64,
    /// `Hit_Points` (the hull on the data's damage scale).
    pub hit_points: f64,
}

impl HullArmour {
    /// The armour a round's penetration (`AP`) is held against: level × factor (stock
    /// VIIC 25 × 4 = 100, the packs' 10 × 4 = 40), with the share rule of
    /// [`Penetration::share`]. Before 2026-12-13 the round's damage effect was held against
    /// it, which kept every stock round but the 14- and 15-inch off the hull (the observer:
    /// stock shore batteries hurt it).
    pub fn threshold(&self) -> f64 {
        (self.level * self.factor).max(0.0)
    }

    /// Reads the class model's `ColisionableObject` (`model` = the class's `.dat` path; the
    /// `.zon` beside it) and the factor from `Zones.cfg`; `None` if the `.zon` has none.
    pub fn load(vfs: &Vfs, model: &str) -> Option<Self> {
        let tree = colisionable_object(vfs, model)?;
        let get = |k: &str| tree.number(k);
        let factor = vfs
            .read(ZONES_CFG)
            .ok()
            .and_then(|b| {
                Ini::parse(&b, Comments::Inline)
                    .section("Global Params")?
                    .get_f64("Armor Level Factor")
            })
            .unwrap_or(4.0);
        Some(Self {
            level: get("ArmorLevel")?,
            factor,
            hit_points: get("Hit_Points").filter(|h| *h > 0.0)?,
        })
    }
}

/// The property tree of a class model's hull `ColisionableObject` (`notes/formats/zon.md`):
/// the one on the `.dat`'s root node (named as the model), else the `.zon`'s first; `model`
/// is the class's `.dat` path, the `.zon` beside it. `None` without one. Shared by the hull
/// armour and the collision hulls (`collision::hull`).
pub fn colisionable_object(
    vfs: &Vfs,
    model: &str,
) -> Option<opensh_formats::controllers::PropertyTree> {
    use opensh_formats::controllers;
    let stem = model.rsplit_once('.').map_or(model, |(s, _)| s);
    // Shared with the unit's other readers during a load (`opensh_assets::shared::unit_scene`).
    let zon = opensh_assets::shared::unit_scene(vfs, &format!("{stem}.zon")).ok()?;
    let dat = opensh_assets::shared::unit_scene(vfs, model).ok();
    let root = stem.rsplit('/').next().unwrap_or(stem);
    let objects: Vec<_> = zon
        .controllers
        .iter()
        .filter(|c| c.class == "ColisionableObject")
        .collect();
    let object = objects
        .iter()
        .find(|c| {
            dat.as_ref()
                .and_then(|d| d.name(c.target))
                .is_some_and(|n| n.eq_ignore_ascii_case(root))
        })
        .or(objects.first())?;
    let body = controllers::decode(object).ok()?;
    body.tree().cloned()
}

/// The boat compartments ([`BOAT_COMPARTMENTS`] by name) with the `HitPoints`,
/// `Flotability`, `FloodingTime` and `Critic Flotation` of their `Zones.cfg` sections (*data*; stock 200 hit
/// points each, OAE and GWX 400–450); a value the file lacks (or gives as zero or less;
/// `Flotability` may be zero) keeps the stock one. The compartments' `Armor Level` is -1
/// (none) in all three sets, so no armour is read.
pub fn compartment_zones(zones: &Ini) -> [CompartmentZone; 8] {
    BOAT_COMPARTMENTS.map(|stock| {
        let Some(s) = zones.section(stock.name) else {
            return stock;
        };
        let positive = |key: &str| s.get_f64(key).filter(|v| v.is_finite() && *v > 0.0);
        CompartmentZone {
            hit_points: positive("HitPoints").unwrap_or(stock.hit_points),
            flotability: s
                .get_f64("Flotability")
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(stock.flotability),
            flooding_time: positive("FloodingTime").unwrap_or(stock.flooding_time),
            critic_flotation: s
                .get_f64("Critic Flotation")
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(stock.critic_flotation),
            ..stock
        }
    })
}

/// The zones outside the pressure hull ([`OUTER_ZONES`] by name) with the `HitPoints` and
/// `Armor Level` of their `Zones.cfg` sections (*data*: stock 200 each, armour 15 / 1 / 1;
/// OAE and GWX the tower 330, the casing 195, the flak 160); a value the file lacks (or
/// gives as zero or less; an `Armor Level` of -1 is none) keeps the stock one.
pub fn outer_zones(zones: &Ini) -> [OuterZone; 3] {
    OUTER_ZONES.map(|stock| {
        let Some(s) = zones.section(stock.name) else {
            return stock;
        };
        OuterZone {
            hit_points: s
                .get_f64("HitPoints")
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(stock.hit_points),
            armour: match s.get_f64("Armor Level").filter(|v| v.is_finite()) {
                Some(a) if a > 0.0 => Some(a),
                Some(_) => None,
                None => stock.armour,
            },
            ..stock
        }
    })
}

/// The `Father` of a zone (its parent zone id), if it has one.
fn zone_father(zones: &Ini, zone: u32) -> Option<u32> {
    let name = zones.section("Zones List")?.get(&zone.to_string())?;
    let father = zones.section(name.trim())?.get_i64("Father")?;
    u32::try_from(father).ok()
}

/// The zones outside the pressure hull of a boat with `items`: [`outer_zones`], except
/// where every item of a place (whose parent is not a pressure-hull compartment) has one
/// other parent zone (`Father`, *data*): the Type
/// XXI's flak guns are children of `FlakXXI` (116; 200 hit points, no armour, all three
/// sets), not of `Flak` (44).
fn outer_zones_of(zones: &Ini, items: &[EquipmentDef]) -> [OuterZone; 3] {
    let mut outer = outer_zones(zones);
    for z in &mut outer {
        let parents: Vec<u32> = items
            .iter()
            .filter(|i| i.location == z.location)
            .filter_map(|i| zone_father(zones, i.zone?))
            // A pressure-hull compartment is no parent of gear outside it: the XXI's
            // `FlakGun2` slot maps to `FuelTanksII` (123), a child of the control room
            // (a data slip like the stock flak's zone 65 without a section).
            .filter(|&p| !BOAT_COMPARTMENTS.iter().any(|c| u32::from(c.zone) == p))
            .collect();
        let Some(&p) = parents.first() else {
            continue;
        };
        if p == u32::from(z.zone) || parents.iter().any(|&q| q != p) {
            continue;
        }
        if let (Ok(id), Some((hp, _, armour))) = (u16::try_from(p), zone_values(zones, p)) {
            z.zone = id;
            z.hit_points = hp;
            z.armour = armour.filter(|a| *a > 0.0);
        }
    }
    outer
}

/// Where the zones outside the pressure hull lie along a boat's hull, metres forward of
/// midships (`[aft, fore]`, [`OUTER_ZONES`] order), from the boxes of their zone ids
/// (`outer`, the boat's) in her class's `.zon` (*data*; `model` = the class's `.dat`
/// path); `None` without a box
/// (read 2026-12-15: in all three sets only the VII and IX carry a `DeckGun` box, over the
/// forward deck; no class but GWX's XXI has a `TowerWatch` box and none a `Flak` box).
pub fn outer_spans(vfs: &Vfs, model: &str, outer: &[OuterZone; 3]) -> [Option<[f64; 2]>; 3] {
    let boxes = crate::fire::data::placed_boxes(vfs, model);
    std::array::from_fn(|k| {
        let zone = i32::from(outer[k].zone);
        boxes
            .iter()
            .filter(|b| b.zone == zone)
            .map(|b| [-b.hi.z.max(b.lo.z), -b.lo.z.min(b.hi.z)])
            .reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
    })
}

/// Where a boat's compartments lie along her hull, metres forward of midships
/// (`[aft, fore]`, [`BOAT_COMPARTMENTS`] order; `None` for one she lacks), from the
/// compartment boxes of her class's `.zon` (*data*: the zones-controller boxes whose type is a
/// compartment zone, `notes/content/rules/damage-zones.md`; `model` = the class's `.dat`
/// path): a compartment is hers if `present` (her `[SUBMARINEn]`,
/// [`BoatEquipment::hull_present`]) lists it and the `.zon` has a box of its zone. Without
/// a box for every listed compartment the `.zon` is not used: equal lengths of `length` m
/// for the listed ones ([`super::equal_spans`]).
pub fn compartment_spans(
    vfs: &Vfs,
    model: &str,
    present: &[bool; 8],
    length: f64,
) -> [Option<[f64; 2]>; 8] {
    let boxes = crate::fire::data::placed_boxes(vfs, model);
    let spans: [Option<[f64; 2]>; 8] = std::array::from_fn(|c| {
        let zone = i32::from(BOAT_COMPARTMENTS[c].zone);
        boxes
            .iter()
            .filter(|b| b.zone == zone)
            .map(|b| [-b.hi.z.max(b.lo.z), -b.lo.z.min(b.hi.z)])
            .reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
    });
    let complete = (0..8).all(|c| !present[c] || spans[c].is_some());
    if !complete {
        if !boxes.is_empty() {
            tracing::debug!(model, "class .zon lacks a compartment box: equal lengths");
        }
        return super::equal_spans(length.max(1.0), present);
    }
    std::array::from_fn(|c| spans[c].filter(|_| present[c]))
}

/// The aggregate system of a data slot name (`None`: the item has its own health only).
pub fn system_of(name: &str) -> Option<BoatSystem> {
    let n = name.to_ascii_lowercase();
    Some(
        if n == "hydrophone" || n.starts_with("hydrophones_receivers") {
            BoatSystem::Hydrophone
        } else if n == "sonar" || n == "activesonar" {
            BoatSystem::Sonar
        } else if n.ends_with("dieselengine") {
            BoatSystem::Diesels
        } else if n.ends_with("electricengine") && !n.contains("creep") {
            BoatSystem::ElectricMotors
        } else if n.ends_with("batteries") {
            BoatSystem::Batteries
        } else if n == "mainpump" {
            BoatSystem::Pumps
        } else if n == "bowdiveplanes" {
            BoatSystem::BowPlanes
        } else if n == "sterndiveplanes" {
            BoatSystem::SternPlanes
        } else if n.starts_with("rudder") {
            BoatSystem::Rudder
        } else if n.starts_with("propeller") {
            BoatSystem::Propellers
        } else if n.starts_with("bowtorpedotubes") {
            BoatSystem::BowTubes
        } else if n.starts_with("sterntorpedotubes") {
            BoatSystem::SternTubes
        } else {
            return None;
        },
    )
}

/// The boat-fit slot (`crate::fit`) whose fitted set a data equipment slot is: the
/// hydrophone and its receivers (`Hydrophones_Receivers`, the same set), the sonar, radar,
/// radar warning receiver, decoy launcher and snorkel (*data*: the damage cfgs draw these
/// sensors per set, `[SUBS<slot>]` `Nb` variants named by the set's menu string,
/// `notes/content/rules/damage-page.md`). `None` for every other item.
pub fn fit_slot(name: &str) -> Option<crate::fit::Slot> {
    use crate::fit::Slot;
    if name
        .to_ascii_lowercase()
        .starts_with("hydrophones_receivers")
    {
        return Some(Slot::Hydrophone);
    }
    Slot::from_key(name).filter(|s| {
        matches!(
            s,
            Slot::Hydrophone
                | Slot::Sonar
                | Slot::Radar
                | Slot::RadarWarningReceiver
                | Slot::DecoyLauncher
                | Slot::Snorkel
        )
    })
}

/// Zone values the equipment needs: hit points, `Destructible` and `Armor Level` (none
/// for -1) by zone id.
fn zone_values(zones: &Ini, zone: u32) -> Option<(f64, bool, Option<f64>)> {
    let list = zones.section("Zones List")?;
    let name = list.get(&zone.to_string())?;
    let s = zones.section(name.trim())?;
    let hp = s
        .get_f64("HitPoints")
        .filter(|v| v.is_finite() && *v > 0.0)?;
    let destructible = s.get_bool("Destructible").unwrap_or(false);
    let armour = s
        .get_f64("Armor Level")
        .filter(|v| v.is_finite() && *v >= 0.0);
    Some((hp, destructible, armour))
}

impl BoatEquipment {
    /// Reads the equipment table of section `[SUBMARINE<type_index>]` of `Basic.cfg` with
    /// the zone values of `Zones.cfg`. Entries are read in order: a `Subs` line names a
    /// slot, the following `<name>=<slot>` and `TimeRecovery` lines belong to it (the
    /// stock flak lines repeat the key `TimeRecovery90`; reading in order takes them as
    /// written). Slots of a compartment id outside 0..10 are skipped.
    pub fn from_ini(basic: &Ini, zones: &Ini, type_index: usize) -> Self {
        let mut items: Vec<EquipmentDef> = Vec::new();
        let Some(section) = basic.section(&format!("SUBMARINE{type_index}")) else {
            return Self {
                type_index,
                items,
                compartments: compartment_zones(zones),
                hull_present: [true; 8],
                penetration: Penetration::from_ini(zones),
                outer: outer_zones(zones),
                outer_present: [true; 3],
            };
        };
        let mut location: Option<Compartment> = None;
        let mut pending: Option<String> = None;
        let mut zone_of_slot: Vec<(u16, u32)> = Vec::new();
        let mut listed: Vec<Compartment> = Vec::new();
        let is = |key: &str, prefix: &str| {
            key.len() > prefix.len()
                && key[..prefix.len()].eq_ignore_ascii_case(prefix)
                && key[prefix.len()..].bytes().all(|b| b.is_ascii_digit())
        };
        for e in &section.entries {
            let key = e.key.trim();
            let value = e.value.trim().trim_end_matches([';', ',']).trim();
            if let Ok(zone) = key.parse::<u32>() {
                if let Ok(slot) = value.parse::<u16>() {
                    zone_of_slot.push((slot, zone));
                }
            } else if is(key, "Comp") {
                location = value
                    .parse::<i64>()
                    .ok()
                    .and_then(Compartment::from_id)
                    .filter(|c| *c != Compartment::DamageControl);
                listed.extend(location);
                pending = None;
            } else if is(key, "Subs") {
                pending = Some(value.to_string());
            } else if is(key, "TimeRecovery") {
                if let Some(last) = items.last_mut()
                    && last.recovery == 0
                {
                    last.recovery = value.parse::<f64>().map_or(2, |v| v.clamp(1.0, 9.0) as u8);
                }
            } else if let (Some(name), Some(loc)) = (pending.as_ref(), location)
                && key.eq_ignore_ascii_case(name)
                && let Ok(slot) = value.parse::<u16>()
            {
                items.push(EquipmentDef {
                    slot,
                    name: name.clone(),
                    location: loc,
                    zone: None,
                    hit_points: DEFAULT_HIT_POINTS,
                    destructible: false,
                    armour: None,
                    recovery: 0,
                    system: system_of(name),
                });
                pending = None;
            }
        }
        for item in &mut items {
            if item.recovery == 0 {
                item.recovery = 2;
            }
            item.zone = zone_of_slot
                .iter()
                .find(|(s, _)| *s == item.slot)
                .map(|(_, z)| *z);
            if let Some((hp, destructible, armour)) = item.zone.and_then(|z| zone_values(zones, z))
            {
                item.hit_points = hp;
                item.destructible = destructible;
                item.armour = armour;
            }
        }
        let hull: Vec<usize> = listed.iter().filter_map(|&c| hull_index(c)).collect();
        let outer = outer_zones_of(zones, &items);
        Self {
            type_index,
            items,
            compartments: compartment_zones(zones),
            hull_present: std::array::from_fn(|c| hull.is_empty() || hull.contains(&c)),
            penetration: Penetration::from_ini(zones),
            outer,
            outer_present: std::array::from_fn(|k| {
                listed.is_empty() || listed.contains(&OUTER_ZONES[k].location)
            }),
        }
    }

    /// The equipment of a submarine class: the `[SUBMARINEn]` section chosen as for the
    /// crew (`BoatLayout::for_class`), with `Zones.cfg`.
    pub fn load(vfs: &Vfs, class_name: &str) -> Result<Self, DataError> {
        let read = |path: &str| {
            vfs.read(path)
                .map(|b| Ini::parse(&b, Comments::Inline))
                .map_err(|e| DataError::NotFound(format!("{path}: {e}")))
        };
        let basic = read(crate::crew::data::BASIC_CFG)?;
        let zones = read(ZONES_CFG)?;
        let type_index = BoatLayout::for_class(&basic, class_name).type_index;
        let eq = Self::from_ini(&basic, &zones, type_index);
        if eq.items.is_empty() {
            return Err(DataError::Invalid {
                path: crate::crew::data::BASIC_CFG.into(),
                message: format!("no equipment in [SUBMARINE{type_index}]"),
            });
        }
        Ok(eq)
    }

    /// The stock Type VII table (`[SUBMARINE1]` of stock `Basic.cfg` with the stock zone
    /// values; *data*), for boats whose data is not loaded.
    pub fn type_vii() -> Self {
        use Compartment as C;
        // (slot, name, location, zone, hit points, destructible, TimeRecovery)
        const TABLE: [(u16, &str, Compartment, u32, f64, bool, u8); 37] = [
            (0, "AttackPeriscope", C::Bridge, 26, 40.0, false, 1),
            (1, "ObservationPeriscope", C::Bridge, 27, 40.0, false, 1),
            (2, "RadioAntenna", C::Bridge, 4, 60.0, false, 1),
            (3, "RadarAntenna", C::Bridge, 3, 60.0, false, 1),
            (40, "RadarWarningReceiver", C::Bridge, 140, 200.0, false, 1),
            (4, "Hydrophone", C::RadioRoom, 49, 200.0, false, 1),
            (5, "Radio", C::RadioRoom, 50, 150.0, false, 1),
            (6, "Radar", C::RadioRoom, 52, 200.0, false, 1),
            (41, "Sonar", C::RadioRoom, 51, 100.0, false, 1),
            (7, "MainPump", C::CommandRoom, 53, 300.0, false, 1),
            (8, "FuelTank", C::CommandRoom, 54, 200.0, false, 3),
            (
                9,
                "StarboardDieselEngine",
                C::DieselEngines,
                21,
                100.0,
                false,
                3,
            ),
            (
                10,
                "PortDieselEngine",
                C::DieselEngines,
                55,
                100.0,
                false,
                3,
            ),
            (
                11,
                "StarboardElectricEngine",
                C::ElectricEngines,
                22,
                100.0,
                false,
                3,
            ),
            (
                12,
                "PortElectricEngine",
                C::ElectricEngines,
                56,
                100.0,
                false,
                3,
            ),
            (13, "Compressor", C::ElectricEngines, 57, 150.0, false, 3),
            (15, "BowDivePlanes", C::BowTorpedo, 33, 100.0, false, 3),
            (14, "BowTorpedoTubes", C::BowTorpedo, 58, 200.0, true, 2),
            (35, "BowTorpedoTubes2", C::BowTorpedo, 131, 200.0, true, 2),
            (36, "BowTorpedoTubes3", C::BowTorpedo, 132, 200.0, true, 2),
            (37, "BowTorpedoTubes4", C::BowTorpedo, 133, 200.0, true, 2),
            (
                43,
                "Hydrophones_Receivers",
                C::BowTorpedo,
                139,
                100.0,
                false,
                1,
            ),
            (16, "ForwardBatteries", C::BowQuarters, 23, 150.0, false, 3),
            (17, "AftBatteries", C::SternQuarters, 59, 150.0, false, 3),
            (19, "SternDivePlanes", C::SternTorpedo, 60, 100.0, false, 3),
            (20, "RudderFort", C::SternTorpedo, 73, 150.0, true, 3),
            (21, "RudderStarboard", C::SternTorpedo, 67, 150.0, true, 3),
            (22, "PropellerFort", C::SternTorpedo, 72, 200.0, false, 3),
            (
                23,
                "PropellerStarboard",
                C::SternTorpedo,
                68,
                200.0,
                false,
                3,
            ),
            (18, "SternTorpedoTubes", C::SternTorpedo, 61, 200.0, true, 2),
            (42, "Decoy_Launcher", C::SternTorpedo, 138, 150.0, false, 1),
            (24, "DeckGun", C::DeckGun, 62, 50.0, true, 2),
            (25, "Snorkel", C::DeckGun, 28, 60.0, false, 3),
            (26, "FlakGun1", C::Flak, 64, 100.0, false, 2),
            // Slot 27 maps to zone 65, which has no section (data slip): the default.
            (27, "FlakGun2", C::Flak, 65, DEFAULT_HIT_POINTS, false, 2),
            (28, "FlakGun3", C::Flak, 66, 100.0, false, 2),
            (29, "ActiveSonar", C::RadioRoom, 141, 100.0, false, 1),
        ];
        Self {
            type_index: 1,
            compartments: BOAT_COMPARTMENTS,
            hull_present: [true; 8],
            penetration: Penetration::default(),
            outer: OUTER_ZONES,
            outer_present: [true; 3],
            items: TABLE
                .iter()
                // The active sonar slot is mapped by a zone line but listed in no
                // compartment of the Type VII table: not part of the boat.
                .filter(|t| t.0 != 29)
                .map(
                    |&(slot, name, location, zone, hp, destructible, recovery)| EquipmentDef {
                        slot,
                        name: name.to_string(),
                        location,
                        zone: Some(zone),
                        hit_points: hp,
                        destructible,
                        // The stand-in table carries no armour.
                        armour: None,
                        recovery,
                        system: system_of(name),
                    },
                )
                .collect(),
        }
    }

    /// The locations that hold equipment, in id order.
    pub fn locations(&self) -> Vec<Compartment> {
        let mut v: Vec<Compartment> = self.items.iter().map(|i| i.location).collect();
        v.sort();
        v.dedup();
        v
    }
}

/// The boat compartment (index into `damage::BOAT_COMPARTMENTS`, stern first) of a crew
/// compartment inside the pressure hull; `None` for the bridge, the guns and the team.
pub fn hull_index(c: Compartment) -> Option<usize> {
    Some(match c {
        Compartment::SternTorpedo => 0,
        Compartment::ElectricEngines => 1,
        Compartment::DieselEngines => 2,
        Compartment::SternQuarters => 3,
        Compartment::CommandRoom => 4,
        Compartment::RadioRoom => 5,
        Compartment::BowQuarters => 6,
        Compartment::BowTorpedo => 7,
        Compartment::Bridge | Compartment::DeckGun | Compartment::Flak => return None,
        Compartment::DamageControl => return None,
    })
}

/// The crew compartment of a boat compartment index (stern first).
pub fn location_of_hull(index: usize) -> Option<Compartment> {
    Compartment::ALL
        .into_iter()
        .find(|c| hull_index(*c) == Some(index))
}

/// The boat compartment under a location, which takes its share of a hit: the hull
/// compartments themselves; the bridge (tower) and the flak over the control room, the deck
/// gun over the forward quarters (*history*: Type VII/IX layout,
/// `notes/history/uboat-performance.md`; *guess* for the flak).
pub fn host_index(c: Compartment) -> Option<usize> {
    hull_index(c).or(match c {
        Compartment::Bridge | Compartment::Flak => Some(4),
        Compartment::DeckGun => Some(6),
        _ => None,
    })
}

/// The zone outside the pressure hull of a location ([`OUTER_ZONES`] order: 0 the tower
/// (bridge), 1 the deck casing (deck gun), 2 the flak); `None` for the others.
pub fn outer_index(c: Compartment) -> Option<usize> {
    OUTER_ZONES.iter().position(|z| z.location == c)
}

/// Number of damage locations: the eight pressure-hull compartments, then the three zones
/// outside it ([`location_index`]).
pub const LOCATIONS: usize = 11;

/// The damage location index of a crew compartment: the boat compartment (0..7, stern
/// first, [`hull_index`]) or 8 + its outer zone ([`outer_index`]: 8 tower, 9 deck casing,
/// 10 flak). The numbering of `CompartmentDamaged` and `CompartmentRepaired`.
pub fn location_index(c: Compartment) -> Option<usize> {
    hull_index(c).or_else(|| outer_index(c).map(|k| BOAT_COMPARTMENTS.len() + k))
}

/// The crew compartment of a damage location index ([`location_index`]).
pub fn location_of_index(index: usize) -> Option<Compartment> {
    location_of_hull(index).or_else(|| {
        OUTER_ZONES
            .get(index.checked_sub(BOAT_COMPARTMENTS.len())?)
            .map(|z| z.location)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASIC: &str = "[SUBMARINE1]\nName0=VIIB\nNbComp=3\nComp0=0;\t\tTower\nNb0=1\n\
        Subs00=AttackPeriscope\nAttackPeriscope=0;\tE_AttackPeriscope\nTimeRecovery00=1\n\
        Comp1=8; Stern\nNb1=2\nSubs10=RudderFort\nRudderFort=20; E_RudderFort,\n\
        TimeRecovery10=3\nSubs11=FlakGun1\nFlakGun1=26; E\nTimeRecovery90=2\n\
        26=0\n73=20\n";
    const ZONES: &str = "[Zones List]\n0=Keel\n26=PeriscopeAttack\n73=URudders2\n\
        [PeriscopeAttack]\nHitPoints=40\nDestructible=No\n[URudders2]\nHitPoints=150\n\
        Destructible=Yes\n";

    #[test]
    fn equipment_armour_and_the_penetration_rule_come_from_the_zones() {
        let zones = Ini::parse_str(
            "[Global Params]\nPenetration Threshold=0.25\nArmor Level Factor=5\n\
             [Zones List]\n26=PeriscopeAttack\n73=URudders2\n\
             [PeriscopeAttack]\nHitPoints=40\nArmor Level=5\n\
             [URudders2]\nHitPoints=150\nArmor Level=-1\n",
            Comments::Inline,
        );
        let basic = Ini::parse_str(BASIC, Comments::Inline);
        let eq = BoatEquipment::from_ini(&basic, &zones, 1);
        let p = eq.penetration;
        assert_eq!((p.factor, p.threshold), (5.0, 0.25));
        let armour = |slot| eq.items.iter().find(|i| i.slot == slot).unwrap().armour;
        assert_eq!(armour(0), Some(5.0));
        assert_eq!(armour(20), None);
        // Armour 5 × factor 5 = 25: a round of 25 gets through, 10 glances (0.4), 5 is
        // under the threshold (0.2 < 0.25); no armour lets everything through.
        assert_eq!(p.share(Some(5.0), 25.0), 1.0);
        assert!((p.share(Some(5.0), 10.0) - 0.4).abs() < 1e-12);
        assert_eq!(p.share(Some(5.0), 5.0), 0.0);
        assert_eq!(p.share(None, 1.0), 1.0);
        // Without `[Global Params]`: the data's values of all three sets.
        let bare = Penetration::from_ini(&Ini::parse_str(ZONES, Comments::Inline));
        assert_eq!((bare.factor, bare.threshold), (4.0, 0.2));
    }

    #[test]
    fn reads_slots_in_order() {
        let basic = Ini::parse_str(BASIC, Comments::Inline);
        let zones = Ini::parse_str(ZONES, Comments::Inline);
        let eq = BoatEquipment::from_ini(&basic, &zones, 1);
        assert_eq!(eq.items.len(), 3);
        let p = &eq.items[0];
        assert_eq!(
            (p.slot, p.location, p.zone, p.hit_points, p.recovery),
            (0, Compartment::Bridge, Some(26), 40.0, 1)
        );
        assert_eq!(p.name_string(), 451);
        let r = &eq.items[1];
        assert_eq!(r.location, Compartment::SternTorpedo);
        assert!(r.destructible);
        assert_eq!((r.recovery, r.system), (3, Some(BoatSystem::Rudder)));
        // The repeated `TimeRecovery90` key belongs to the slot it follows.
        assert_eq!(eq.items[2].recovery, 2);
        assert_eq!(eq.items[2].hit_points, DEFAULT_HIT_POINTS);
    }

    #[test]
    fn compartments_take_the_sets_zone_values() {
        let zones = Ini::parse_str(
            "[CommandRoom]\nFlotability=25\nHitPoints=400\nFloodingTime=90\n\
             [quarters1]\nHitPoints=-1\nFlotability=0\n",
            Comments::Inline,
        );
        let c = compartment_zones(&zones);
        let command = c.iter().find(|z| z.name == "CommandRoom").unwrap();
        assert_eq!(
            (
                command.hit_points,
                command.flotability,
                command.flooding_time
            ),
            (400.0, 25.0, 90.0)
        );
        // Section names match case-insensitively; a bad value keeps the stock one.
        let q = c.iter().find(|z| z.name == "Quarters1").unwrap();
        assert_eq!((q.hit_points, q.flotability), (200.0, 0.0));
        let stern = c.iter().find(|z| z.name == "TorpedoRoomStern").unwrap();
        assert_eq!(*stern, BOAT_COMPARTMENTS[0]);
    }

    #[test]
    fn built_in_table_covers_every_system() {
        let eq = BoatEquipment::type_vii();
        assert_eq!(eq.items.len(), 36);
        for s in super::super::BoatSystem::ALL {
            assert!(eq.items.iter().any(|i| i.system == Some(s)), "{s:?}");
        }
        for i in &eq.items {
            assert!(host_index(i.location).is_some(), "{}", i.name);
        }
    }

    #[test]
    fn sensors_name_their_fit_slot() {
        use crate::fit::Slot;
        assert_eq!(fit_slot("Hydrophone"), Some(Slot::Hydrophone));
        assert_eq!(fit_slot("Hydrophones_Receivers"), Some(Slot::Hydrophone));
        assert_eq!(fit_slot("Sonar"), Some(Slot::Sonar));
        assert_eq!(fit_slot("Radar"), Some(Slot::Radar));
        assert_eq!(fit_slot("Decoy_Launcher"), Some(Slot::DecoyLauncher));
        assert_eq!(fit_slot("MainPump"), None);
        assert_eq!(fit_slot("Batteries"), None);
    }

    #[test]
    fn hull_indices_round_trip() {
        for k in 0..8 {
            assert_eq!(hull_index(location_of_hull(k).unwrap()), Some(k));
        }
        for k in 0..LOCATIONS {
            assert_eq!(location_index(location_of_index(k).unwrap()), Some(k));
        }
        assert_eq!(location_of_index(8), Some(Compartment::Bridge));
        assert_eq!(location_of_index(9), Some(Compartment::DeckGun));
        assert_eq!(location_of_index(10), Some(Compartment::Flak));
        assert_eq!(location_of_index(11), None);
        assert_eq!(location_index(Compartment::DamageControl), None);
    }

    #[test]
    fn outer_zones_take_the_sets_values_and_the_listed_locations() {
        let zones = Ini::parse_str(
            "[TowerWatch]\nHitPoints=330\nArmor Level=15\n[DeckGun]\nHitPoints=195\n\
             Armor Level=-1\n[Flak]\nHitPoints=0\n",
            Comments::Inline,
        );
        let z = outer_zones(&zones);
        assert_eq!((z[0].hit_points, z[0].armour), (330.0, Some(15.0)));
        assert_eq!((z[1].hit_points, z[1].armour), (195.0, None));
        // A bad value keeps the stock one.
        assert_eq!((z[2].hit_points, z[2].armour), (200.0, Some(1.0)));
        // The section's `Comp<k>` list: a boat without the deck casing (`Comp=9`).
        let basic = Ini::parse_str(
            "[SUBMARINE0]\nComp0=0\nNb0=0\nComp1=10\nNb1=0\nComp2=5\nNb2=0\n",
            Comments::Inline,
        );
        let eq = BoatEquipment::from_ini(&basic, &zones, 0);
        assert_eq!(eq.outer_present, [true, false, true]);
        assert_eq!(eq.outer[0].hit_points, 330.0);
        // Flak guns that are children of another zone (the XXI's `FlakXXI`) take it.
        let zones = Ini::parse_str(
            "[Zones List]\n44=Flak\n116=FlakXXI\n120=FlakGunXXI\n[Flak]\nHitPoints=160\n\
             [FlakXXI]\nHitPoints=200\nArmor Level=-1\n[FlakGunXXI]\nHitPoints=30\nFather=116\n",
            Comments::Inline,
        );
        let basic = Ini::parse_str(
            "[SUBMARINE3]\nComp0=10\nNb0=1\nSubs00=FlakGun1\nFlakGun1=26\n120=26\n",
            Comments::Inline,
        );
        let eq = BoatEquipment::from_ini(&basic, &zones, 3);
        assert_eq!(eq.items[0].zone, Some(120));
        let flak = eq.outer[2];
        assert_eq!(
            (flak.zone, flak.hit_points, flak.armour),
            (116, 200.0, None)
        );
    }
}
