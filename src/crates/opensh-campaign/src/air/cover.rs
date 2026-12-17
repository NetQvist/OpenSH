//! Air cover: the carriers at sea, the bases' strikers and the chance of a launch.

use super::*;

/// Ship types that are carriers: the cfg `UnitType` of escort carriers (8) and carriers
/// (9) (*data*: the roster's type names; the carriers' cfgs carry `[AirGroup N]` lists).
pub const CARRIER_TYPES: [i32; 2] = [8, 9];
/// Session keys of carriers start here (land bases count from 0), so a carrier's launch
/// key and rolls never meet a land base's.
pub const CARRIER_KEY: u32 = 1 << 24;

/// A carrier at sea in the tactical bubble, as an air base for the sessions
/// ([`AirPatrols::update_with_carriers`]).
#[derive(Debug, Clone, PartialEq)]
pub struct CarrierAtSea {
    /// The simulation's unit number (`UnitId.0`): the aircraft's home to recover on.
    pub unit: u32,
    /// Unit name.
    pub name: String,
    /// Class (`ClassName`).
    pub class: String,
    /// Country folder.
    pub origin: String,
    /// Side code (1 Allies, 2 Axis, 0 neutral).
    pub side: i64,
    /// Where it is now (map metres).
    pub position: WorldPos,
    /// Crew rating 0..4 (the base rating).
    pub rating: i64,
}

/// The air cover of a campaign: bases, aircraft types and the strike settings.
#[derive(Debug, Clone, Default)]
pub struct AirCover {
    /// Air bases (layer order).
    pub bases: Vec<AirBase>,
    /// Carriers' dated squadron lists by lower-case class name (`data/Sea/*/*.cfg` of
    /// [`CARRIER_TYPES`] with `[AirGroup N]` lists, *data*).
    pub carriers: BTreeMap<String, Vec<AirGroupList>>,
    /// Aircraft types by lower-case class name.
    pub types: BTreeMap<String, AirType>,
    /// `AirStrike.cfg`.
    pub settings: AirStrikeSettings,
    /// The data's contact sizes (`Contacts.cfg`): how large a target is ([`large_target`]).
    pub contact_sizes: ContactSizes,
    /// The naval bases (`Type` 407) of the layers: a raid near an enemy's is big.
    pub naval_bases: Vec<AirBase>,
    /// Cruise speed (m/s) of each aircraft class by lower-case name.
    pub cruise: BTreeMap<String, f64>,
    pub(super) sides: Option<crate::roster::Roster>,
}

impl AirCover {
    /// Reads the bases of the campaign's layers, their classes' squadron lists
    /// (`data/Land/*/*.cfg`), the aircraft classes they name and `AirStrike.cfg`.
    pub fn load(vfs: &Vfs, campaign: &Campaign) -> Self {
        let mut lists: BTreeMap<String, Vec<AirGroupList>> = BTreeMap::new();
        for e in vfs.files_in("data/Land") {
            if e.extension() != "cfg" {
                continue;
            }
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            let ini = Ini::parse(&bytes, Comments::Inline);
            let Some(class) = ini.get("Unit", "ClassName") else {
                continue;
            };
            let groups = parse_air_groups(&bytes);
            if !groups.is_empty() {
                lists.insert(class.trim().to_ascii_lowercase(), groups);
            }
        }
        let mut carriers: BTreeMap<String, Vec<AirGroupList>> = BTreeMap::new();
        for e in vfs.files_in("data/Sea") {
            if e.extension() != "cfg" || e.path.split('/').count() != 4 {
                continue;
            }
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            let ini = Ini::parse(&bytes, Comments::Inline);
            let (Some(class), Some(kind)) = (
                ini.get("Unit", "ClassName"),
                ini.section("Unit").and_then(|s| s.get_f64("UnitType")),
            ) else {
                continue;
            };
            if !CARRIER_TYPES.contains(&(kind as i32)) {
                continue;
            }
            let groups = parse_air_groups(&bytes);
            if !groups.is_empty() {
                carriers.insert(class.trim().to_ascii_lowercase(), groups);
            }
        }
        let mut bases = Vec::new();
        for g in campaign.land_groups().chain(campaign.scripted_groups()) {
            for su in &g.units {
                let u = &su.unit;
                if u.type_code != AIR_BASE_TYPE {
                    continue;
                }
                bases.push(AirBase {
                    name: u.name.clone(),
                    class: u.class.clone(),
                    origin: u.origin.clone(),
                    file_side: u.side,
                    position: WorldPos::from_mission(u.long, u.lat, 0.0),
                    rating: u.crew_rating,
                    window: su.extras.window,
                    groups: lists
                        .get(&u.class.trim().to_ascii_lowercase())
                        .cloned()
                        .unwrap_or_default(),
                });
            }
        }
        let naval_bases: Vec<AirBase> = campaign
            .land_groups()
            .chain(campaign.scripted_groups())
            .flat_map(|g| g.units.iter())
            .filter(|su| su.unit.type_code == crate::career::NAVAL_BASE_TYPE)
            .map(|su| AirBase {
                name: su.unit.name.clone(),
                class: su.unit.class.clone(),
                origin: su.unit.origin.clone(),
                file_side: su.unit.side,
                position: WorldPos::from_mission(su.unit.long, su.unit.lat, 0.0),
                rating: su.unit.crew_rating,
                window: su.extras.window,
                groups: Vec::new(),
            })
            .collect();
        let mut cruise = BTreeMap::new();
        let catalog = UnitCatalog::build(vfs);
        let mut types = BTreeMap::new();
        let all_groups = bases
            .iter()
            .flat_map(|b| b.groups.iter())
            .chain(carriers.values().flatten());
        {
            for g in all_groups {
                for s in &g.squadrons {
                    let key = s.class.to_ascii_lowercase();
                    if types.contains_key(&key) {
                        continue;
                    }
                    let Ok(c) = catalog.load(vfs, &s.class) else {
                        tracing::debug!(class = %s.class, "squadron class not loaded");
                        continue;
                    };
                    if let ClassParams::Aircraft(p) = &c.params {
                        cruise.insert(key.clone(), p.cruise_speed);
                        types.insert(
                            key,
                            AirType {
                                class: s.class.clone(),
                                unit_type: p.unit_type,
                                radius_m: p.radius,
                                anti_submarine: p
                                    .asw_loadout()
                                    .is_some_and(|l| !l.stores.is_empty()),
                                anti_ship_loadout: p.anti_ship_loadout().map(|l| l.name.clone()),
                            },
                        );
                    }
                }
            }
        }
        tracing::info!(
            bases = bases.len(),
            carriers = carriers.len(),
            types = types.len(),
            "air cover loaded"
        );
        Self {
            bases,
            carriers,
            types,
            settings: AirStrikeSettings::load(vfs),
            contact_sizes: RadioContacts::load(vfs).sizes,
            naval_bases,
            cruise,
            sides: Some(campaign.roster().clone()),
        }
    }

    /// True if ships of class `class` are carriers with squadrons.
    pub fn is_carrier(&self, class: &str) -> bool {
        self.carriers
            .contains_key(&class.trim().to_ascii_lowercase())
    }

    /// A carrier at sea as an air base: its class's squadron lists, always in being, at
    /// its present place (`None` for a class that is no carrier).
    pub fn carrier_base(&self, c: &CarrierAtSea) -> Option<AirBase> {
        let groups = self.carriers.get(&c.class.trim().to_ascii_lowercase())?;
        Some(AirBase {
            name: c.name.clone(),
            class: c.class.clone(),
            origin: c.origin.clone(),
            file_side: c.side,
            position: c.position,
            rating: c.rating,
            window: Window {
                entry: CampaignTime(i64::MIN),
                exit: CampaignTime(i64::MAX),
            },
            groups: groups.clone(),
        })
    }

    /// Cruise speed (m/s) of aircraft class `class`; 0 if unknown.
    pub fn cruise_ms(&self, class: &str) -> f64 {
        self.cruise
            .get(&class.to_ascii_lowercase())
            .copied()
            .unwrap_or(0.0)
    }

    /// True if `target` lies within [`NAVAL_RAID_RADIUS_M`] of a naval base in place at
    /// `t` whose side on `date` is a side other than the aircraft's `side` (and not
    /// neutral): a raid there is big (twoteam/behaviour_spec_two_team.md 4.7 (A)).
    pub fn near_enemy_naval_base(
        &self,
        target: WorldPos,
        side: i64,
        date: u32,
        t: CampaignTime,
    ) -> bool {
        self.naval_bases.iter().any(|b| {
            let s = self.side_of(b, date);
            s != 0
                && s != side
                && b.window.contains(t)
                && b.position.horizontal_distance(target) <= NAVAL_RAID_RADIUS_M
        })
    }

    /// The side of a base on `date` (`DefSide.cfg`, else the file's).
    pub fn side_of(&self, base: &AirBase, date: u32) -> i64 {
        self.sides
            .as_ref()
            .and_then(|r| r.side_of(&base.origin, date))
            .unwrap_or(base.file_side)
    }

    /// The anti-submarine aircraft of a base that reach `distance_m` on `date`, with their
    /// counts.
    pub fn strikers(&self, base: &AirBase, date: u32, distance_m: f64) -> Vec<(&AirType, u32)> {
        base.squadrons_on(date)
            .iter()
            .filter_map(|s| {
                let t = self.types.get(&s.class.to_ascii_lowercase())?;
                (t.anti_submarine && t.radius_m >= distance_m).then_some((t, s.count))
            })
            .collect()
    }

    /// The chance (0..1) that `base` launches at a target `distance_m` away in one
    /// session, with the strike probability `percent` against the target's side, at
    /// night or not: coverage × probability × night × rating × close-to-base.
    /// Coverage = the best striker's `1 − d / radius` (*guess*: the share of its radius
    /// left over the target); close-to-base = `1 − d / Maximum Aircraft Range` (*guess*).
    pub fn launch_chance(
        &self,
        base: &AirBase,
        date: u32,
        distance_m: f64,
        percent: f64,
        night: bool,
    ) -> f64 {
        if distance_m > self.settings.max_range_m {
            return 0.0;
        }
        let coverage = self
            .strikers(base, date, distance_m)
            .iter()
            .map(|(t, _)| (1.0 - distance_m / t.radius_m.max(1.0)).powi(COVERAGE_POWER))
            .fold(0.0, f64::max);
        let close = 1.0 - distance_m / self.settings.max_range_m.max(1.0);
        let night = if night { self.settings.night } else { 1.0 };
        (coverage * (percent / 100.0) * night * self.settings.rating_modifier(base.rating) * close)
            .clamp(0.0, 1.0)
    }
}

/// The other side of a war side (1 Allies, 2 Axis); 0 stays 0.
pub(super) fn enemy_of(side: i64) -> i64 {
    match side {
        1 => 2,
        2 => 1,
        _ => 0,
    }
}

/// Whether it is night at a place and time (sun more than 6° below the horizon: nautical
/// twilight and darker, when aircraft could not see a boat by eye; OpenSH choice).
pub fn is_night(t: CampaignTime, at: GeoPos) -> bool {
    let (y, mo, d, h, mi) = t.ymd_hm();
    let Some(utc) = UtcDateTime::new(y, mo as u8, d as u8, h as u8, mi as u8, 0.0) else {
        return false;
    };
    let sky = sky_state(
        utc.julian_day(),
        &Observer::sea_level(at.lat, at.lon),
        Refraction::Standard,
    );
    matches!(
        sky.day_phase,
        DayPhase::Night | DayPhase::AstronomicalTwilight | DayPhase::NauticalTwilight
    )
}
