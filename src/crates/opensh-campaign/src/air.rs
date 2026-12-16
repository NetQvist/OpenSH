//! Campaign air cover (`documentation/campaign/air-patrols.md`, "Air patrols"): the air bases of the
//! campaign layers, their dated squadrons, and the air sessions of `AirStrike.cfg` that
//! launch patrol aircraft at the player's area.
//!
//! Data:
//! - Air bases: layer units of `Type` 406 (land layer; `notes/formats/mis/README.md`) with their
//!   `CrewRating` (the base rating, Poor..Elite: `notes/content/rules/overview.md`) and entry
//!   and exit dates.
//! - Their classes' unit cfg (`data/Land/<folder>/<folder>.cfg`, `[AirGroup N]`
//!   `StartDate`, `EndDate`, `Squadron<k>Class`, `Squadron<k>No`; `notes/content/units/README.md`).
//! - `data/Cfg/AirStrike.cfg` `[AirStrikeSettings]` (`notes/content/rules/sim.md`): the
//!   session interval (`Logic Steps Between Air Sessions` × 90 s), the default strike
//!   probability, the night and base-rating modifiers, the maximum range, the increases on
//!   radio messages and detection and their attenuation. The file's own comment gives the
//!   session algorithm: bases in range by their aircraft's range; per base a coverage factor
//!   from the range of each aircraft type and the 10 km detection area around the boat,
//!   multiplied by the current probability against that side, the night factor, the base's
//!   competence and a close-to-base factor; then the roll.
//! - The aircraft classes (`opensh_sim::data::UnitCatalog`): radius of action, type,
//!   anti-submarine loadout.
//!
//! The exact coverage and close-to-base formulas are not in the data; OpenSH's are marked
//! *guess* below.

pub mod large_target;

use std::collections::BTreeMap;

use opensh_core::astro::{DayPhase, Observer, Refraction, UtcDateTime, sky_state};
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_formats::ini::{Comments, Ini};
use opensh_sim::data::UnitCatalog;
use opensh_sim::mission::mis::{MisGroup, MisUnit, MisWaypoint};
use opensh_sim::state::ClassParams;
use opensh_vfs::Vfs;

use crate::campaign::Campaign;
use crate::layers::Window;
use crate::rng::{Purpose, Roll};
use crate::time::CampaignTime;
use crate::world::reports::{ContactSizes, RadioContacts};

/// Mission `Type` of an air base (`opensh_sim::mission::AIR_BASE_TYPE`).
pub const AIR_BASE_TYPE: i64 = opensh_sim::mission::AIR_BASE_TYPE;
/// Radius of the detection area around the boat in which a launched aircraft searches (m;
/// *data*: the `AirStrike.cfg` comment's 10 km).
pub const DETECTION_RADIUS: f64 = 10_000.0;
/// Height at which launched patrols fly (m). *Guess* within the data's random air groups'
/// 100..1500 m (`notes/formats/mis/README.md`); the sim's default patrol height.
pub const PATROL_HEIGHT: f64 = 300.0;
/// Seconds of one logic step (*data*: the `AirStrike.cfg` comment, "Logic Interval(90sec)").
pub const LOGIC_STEP_SECONDS: f64 = 90.0;
/// Most sessions run in one update after a long jump in time (older ones are skipped).
pub const MAX_SESSIONS_PER_UPDATE: i64 = 200;
/// The coverage term is the share of the best striker's radius left over the target to
/// this power. *Ours*, fitted to the observer's estimates from play (2026-12-14, stock: the
/// Bay of Biscay 0–2 aircraft a day in 1939–41, about 3–6 in 1943; the mid-Atlantic
/// almost none in 1940–42; the Channel, the approaches to Britain and Gibraltar busy from
/// the start): `tests/it/real_campaign.rs`, `real_campaign_air_by_place_and_year`.
pub const COVERAGE_POWER: i32 = 2;
/// Minutes from an air session's launch decision to the aircraft leaving its base, least
/// and most (rolled). *Ours*, fitted to the observer's estimate from play (2026-12-14, stock):
/// aircraft arrive about 20–60 minutes after a trigger plus their flight time.
pub const TAKEOFF_DELAY_MIN: (f64, f64) = (15.0, 45.0);

/// `AirStrike.cfg` `[AirStrikeSettings]`.
#[derive(Debug, Clone, PartialEq)]
pub struct AirStrikeSettings {
    /// `Maximum Aircraft Range` (m).
    pub max_range_m: f64,
    /// Base rating modifiers Poor, Novice, Competent, Veteran, Elite.
    pub rating_modifiers: [f64; 5],
    /// `Night Modifier`.
    pub night: f64,
    /// `Default Air Strike Probability` (percent per session and base).
    pub default_percent: f64,
    /// `Enemy Air Strike Probability Increase on Radio Messages Sent` (percent points).
    pub radio_increase: f64,
    /// `Friendly Air Strike Probability Increase on Contact Report Sent`.
    pub contact_increase: f64,
    /// `Enemy Air Strike Probability Increase on Player Detection`.
    pub detection_increase: f64,
    /// `Atenuation Factor`: percent points an increase falls back per session.
    pub attenuation: f64,
    /// Seconds between sessions (`Logic Steps Between Air Sessions` × 90 s).
    pub session_seconds: f64,
}

impl Default for AirStrikeSettings {
    /// The stock values.
    fn default() -> Self {
        Self {
            max_range_m: 2_500_000.0,
            rating_modifiers: [0.2, 0.35, 0.5, 0.7, 1.0],
            night: 0.5,
            default_percent: 10.0,
            radio_increase: 30.0,
            contact_increase: 50.0,
            detection_increase: 50.0,
            attenuation: 10.0,
            session_seconds: 10.0 * LOGIC_STEP_SECONDS,
        }
    }
}

impl AirStrikeSettings {
    /// The settings file.
    pub const PATH: &'static str = "data/Cfg/AirStrike.cfg";

    /// Parses the file (missing keys keep the stock values).
    pub fn parse(bytes: &[u8]) -> Self {
        let ini = Ini::parse(bytes, Comments::Inline);
        let mut s = Self::default();
        let Some(sec) = ini.section("AirStrikeSettings") else {
            return s;
        };
        let num = |k: &str| sec.get_f64(k).filter(|v| v.is_finite() && *v >= 0.0);
        if let Some(v) = num("Maximum Aircraft Range") {
            s.max_range_m = v * 1000.0;
        }
        for (i, k) in ["Poor", "Novice", "Competent", "Veteran", "Elite"]
            .iter()
            .enumerate()
        {
            if let Some(v) = num(&format!("{k} Airbase Modifier")) {
                s.rating_modifiers[i] = v;
            }
        }
        if let Some(v) = num("Night Modifier") {
            s.night = v;
        }
        if let Some(v) = num("Default Air Strike Probability") {
            s.default_percent = v;
        }
        if let Some(v) = num("Enemy Air Strike Probability Increase on Radio Messages Sent") {
            s.radio_increase = v;
        }
        if let Some(v) = num("Friendly Air Strike Probability Increase on Contact Report Sent") {
            s.contact_increase = v;
        }
        if let Some(v) = num("Enemy Air Strike Probability Increase on Player Detection") {
            s.detection_increase = v;
        }
        if let Some(v) = num("Atenuation Factor") {
            s.attenuation = v;
        }
        if let Some(v) = num("Logic Steps Between Air Sessions").filter(|v| *v > 0.0) {
            s.session_seconds = v * LOGIC_STEP_SECONDS;
        }
        s
    }

    /// Reads the file; missing: the stock values.
    pub fn load(vfs: &Vfs) -> Self {
        vfs.read(Self::PATH)
            .map(|b| Self::parse(&b))
            .unwrap_or_default()
    }

    /// The modifier of a base rating (`CrewRating` 0..4, clamped).
    pub fn rating_modifier(&self, rating: i64) -> f64 {
        self.rating_modifiers[rating.clamp(0, 4) as usize]
    }
}

/// A squadron of a base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Squadron {
    /// Aircraft class.
    pub class: String,
    /// Aircraft.
    pub count: u32,
}

/// One dated `[AirGroup N]` of a base class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AirGroupList {
    /// `StartDate` `YYYYMMDD` (inclusive).
    pub start: u32,
    /// `EndDate` (inclusive).
    pub end: u32,
    /// Squadrons.
    pub squadrons: Vec<Squadron>,
}

/// Parses the `[AirGroup N]` sections of a unit cfg.
pub fn parse_air_groups(bytes: &[u8]) -> Vec<AirGroupList> {
    let ini = Ini::parse(bytes, Comments::Inline);
    ini.sections
        .iter()
        .filter(|s| s.name.to_ascii_lowercase().starts_with("airgroup"))
        .map(|s| {
            let date = |k: &str| s.get_i64(k).and_then(|d| u32::try_from(d).ok());
            let squadrons = (1..=16)
                .filter_map(|k| {
                    let class = s.get(&format!("Squadron{k}Class"))?.trim().to_string();
                    let count = s.get_i64(&format!("Squadron{k}No"))?;
                    (!class.is_empty() && count > 0).then_some(Squadron {
                        class,
                        count: u32::try_from(count).unwrap_or(0),
                    })
                })
                .collect();
            AirGroupList {
                start: date("StartDate").unwrap_or(0),
                end: date("EndDate").unwrap_or(u32::MAX),
                squadrons,
            }
        })
        .collect()
}

/// An air base of the campaign.
#[derive(Debug, Clone, PartialEq)]
pub struct AirBase {
    /// Unit name.
    pub name: String,
    /// Class (`LargeAirBaseGB` ...).
    pub class: String,
    /// Country folder.
    pub origin: String,
    /// `Side` as written.
    pub file_side: i64,
    /// Position (map metres).
    pub position: WorldPos,
    /// `CrewRating` (base rating 0..4).
    pub rating: i64,
    /// When it exists.
    pub window: Window,
    /// Its class's dated squadron lists.
    pub groups: Vec<AirGroupList>,
}

impl AirBase {
    /// The squadrons on `date` (`YYYYMMDD`): the first list whose dates hold it.
    pub fn squadrons_on(&self, date: u32) -> &[Squadron] {
        self.groups
            .iter()
            .find(|g| g.start <= date && date <= g.end)
            .map_or(&[], |g| g.squadrons.as_slice())
    }
}

/// What a launch needs of an aircraft class.
#[derive(Debug, Clone, PartialEq)]
pub struct AirType {
    /// Class name.
    pub class: String,
    /// Cfg `UnitType` (300..306).
    pub unit_type: i32,
    /// Radius of action (m).
    pub radius_m: f64,
    /// Carries depth charges or bombs (has an anti-submarine loadout with stores).
    pub anti_submarine: bool,
    /// The loadout it takes against ships (the one with the most bombs,
    /// `AircraftParams::anti_ship_loadout`), if any carries bombs.
    pub anti_ship_loadout: Option<String>,
}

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
    sides: Option<crate::roster::Roster>,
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
fn enemy_of(side: i64) -> i64 {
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

/// What a session sends aircraft at: a place and how many ships are there.
#[derive(Debug, Clone, Copy)]
struct Target {
    at: WorldPos,
    ships: usize,
}

/// A patrol aircraft sent by an air session.
#[derive(Debug, Clone, PartialEq)]
pub struct AirLaunch {
    /// Identity (session number and base index), unique for the campaign.
    pub key: (i64, u32),
    /// When it took off.
    pub at: CampaignTime,
    /// The base.
    pub base: AirBase,
    /// Side of the base at launch.
    pub side: i64,
    /// Aircraft class and type code.
    pub class: String,
    /// Cfg `UnitType`.
    pub unit_type: i32,
    /// Where it searches: a point in the detection area around the target.
    pub search_at: WorldPos,
    /// Chance the session rolled against.
    pub chance: f64,
    /// The carrier it flies from (the simulation's unit number), if a carrier's: it lands
    /// on her again (`opensh_sim::air::AirState::set_carrier`).
    pub carrier: Option<u32>,
    /// The loadout it carries (the mission's `Loadout`): the anti-ship one for friendly
    /// aircraft sent at reported ships; `None`, the class's anti-submarine loadout.
    pub loadout: Option<String>,
    /// Aircraft in the flight (at least 1): more for a large target ([`large_target`]).
    pub count: u32,
}

impl AirLaunch {
    /// The launch as a mission group for `opensh_sim::mission::spawn_group`: the aircraft
    /// at its base, [`PATROL_HEIGHT`], heading for the search point (its one waypoint; it
    /// searches there and flies home when its fuel runs low), and the base itself
    /// (`Type` 406: not spawned, registered as the aircraft's home, `air.bases`). A
    /// carrier's aircraft comes without the base: its home is the carrier, set after the
    /// spawn.
    pub fn to_mis_group(&self) -> MisGroup {
        let [blong, blat, _] = self.base.position.to_mission();
        let [slong, slat, _] = self.search_at.to_mission();
        let heading = self.base.position.bearing_to(self.search_at).to_degrees();
        let name = format!("{} patrol {}.{}", self.base.name, self.key.0, self.key.1);
        let aircraft = MisUnit {
            section: format!("Campaign air {}.{}", self.key.0, self.key.1),
            name: name.clone(),
            class: self.class.clone(),
            type_code: i64::from(self.unit_type).clamp(300, 305),
            origin: self.base.origin.clone(),
            side: self.side,
            long: blong,
            lat: blat,
            height: PATROL_HEIGHT,
            heading_deg: heading.rem_euclid(360.0),
            crew_rating: self.base.rating,
            loadout: self.loadout.clone(),
            waypoints: vec![MisWaypoint {
                long: slong,
                lat: slat,
                height: PATROL_HEIGHT,
                ..MisWaypoint::default()
            }],
            ..MisUnit::default()
        };
        let aircraft_name = aircraft.name.clone();
        let base = MisUnit {
            section: format!("Campaign air base {}", self.base.name),
            name: self.base.name.clone(),
            class: self.base.class.clone(),
            type_code: AIR_BASE_TYPE,
            origin: self.base.origin.clone(),
            side: self.side,
            long: blong,
            lat: blat,
            crew_rating: self.base.rating,
            ..MisUnit::default()
        };
        let mut units = vec![aircraft];
        units.extend(large_target::wingmen(self, &units[0]));
        if self.carrier.is_none() {
            units.push(base);
        }
        MisGroup {
            name,
            command_unit_name: aircraft_name,
            units,
            start_radius_km: 0.0,
            category: opensh_sim::mission::mis::AIR_CATEGORY,
        }
    }
}

/// Wind (m/s) up to which the weather keeps no aircraft down, and the wind that keeps them
/// all down. *Guesses* (`documentation/open-values.md`): a fresh breeze is no bar to
/// flying; a gale grounds flying boats and makes take-off and the search impossible. The
/// data's weather tops out at 15 m/s, where a third of the sessions still launch.
pub const AIR_WIND: (f64, f64) = (10.0, 18.0);
/// Share of the sessions the heaviest rain or snow at the boat keeps down. *Guess.*
pub const AIR_RAIN_LOSS: f64 = 0.5;
/// Share of the sessions that launch under the cloud deck at the boat: broken cloud,
/// overcast, the low storm deck (`opensh_sim::weather::Conditions::deck` 0..2, linear
/// between). *Guesses*: a low ceiling hampers the search more than any cloud.
pub const AIR_DECK: [f64; 3] = [1.0, 0.85, 0.5];

/// The weather at the boat the enemy's aircraft would fly into (the game sets it before
/// each update from the weather there; not saved). The default is calm and clear.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AirWeather {
    /// Wind (m/s).
    pub wind: f64,
    /// Rain or snow, intensity 0..1.
    pub precip: f64,
    /// The cloud deck 0 (broken) .. 2 (storm deck).
    pub deck: f64,
}

impl AirWeather {
    /// The share 0..1 of the sessions' chance this weather leaves: the wind's
    /// ([`AIR_WIND`], linear), the rain's ([`AIR_RAIN_LOSS`]) and the deck's ([`AIR_DECK`])
    /// together. Our rule: no set's data ties the air sessions to the weather (only GWX's
    /// fog, [`AirPatrols::grounding_fog_level`]).
    pub fn factor(&self) -> f64 {
        let (lo, hi) = AIR_WIND;
        let wind = (1.0 - (self.wind - lo) / (hi - lo)).clamp(0.0, 1.0);
        let rain = 1.0 - AIR_RAIN_LOSS * self.precip.clamp(0.0, 1.0);
        let d = self.deck.clamp(0.0, 2.0);
        let k = (d.floor() as usize).min(1);
        let deck = AIR_DECK[k] + (AIR_DECK[k + 1] - AIR_DECK[k]) * (d - k as f64);
        let f = wind * rain * deck;
        if f.is_nan() { 1.0 } else { f }
    }
}

/// The air sessions of a patrol: call [`AirPatrols::update`] as campaign time passes; it
/// runs every session since the last call and returns the aircraft launched at the player.
#[derive(Debug, Clone, PartialEq)]
pub struct AirPatrols {
    seed: u64,
    /// Last session run (number of session intervals since the campaign epoch).
    last: Option<i64>,
    /// Current increases of the strike probability (percent points) by base side
    /// (index 0 neutral, 1 Allies, 2 Axis).
    increase: [f64; 3],
    /// The mission fog level at the boat (0..3; the game sets it before each update, not
    /// saved).
    pub fog_level: i64,
    /// From this fog level the sessions launch nothing (not saved: the profile's
    /// `[CAMPAIGN WORLD] GroundingFogLevel`; GWX 2, from its manual, mod-pack
    /// documentation, clean-room rewrite, `gwx/kc-manual`: "aircraft do not fly from
    /// airbases in medium fog"; `None` in stock and OAE: the data has no fog term and the
    /// observer (2026-12-14) knows none: in fog aircraft fly but often do not find the boat).
    pub grounding_fog_level: Option<i64>,
    /// The weather at the boat (wind, rain, the cloud deck; the game sets it before each
    /// update, not saved): it lowers every base's chance ([`AirWeather::factor`]).
    pub weather: AirWeather,
    /// Where the player's last contact report placed the enemy: the friendly bases' sessions
    /// search there while the friendly side's increase lasts (saved; older saves load
    /// without it).
    pub friendly_target: Option<WorldPos>,
    /// Ships the player's last contact report counted at [`Self::friendly_target`]: the
    /// friendly flights grow with them ([`large_target`]; saved; older saves: 1).
    pub friendly_target_ships: usize,
    /// The enemy's direction-finding fix of the player's last radio message: where it was
    /// sent. The enemy's sessions search there, not at the boat, for [`Self::radio_fix_sessions`]
    /// more sessions (the stock readme, §5.6: the Allies' long-range direction finding sends
    /// air patrols to "the suspected area of the message source"), until the enemy detects
    /// the boat (saved; older saves load without it).
    pub radio_fix: Option<WorldPos>,
    /// Sessions the fix still stands: the radio message's increase over the attenuation
    /// (*our reading*: the fix lasts as long as the raise it brought; stock 30 / 10, three
    /// sessions).
    pub radio_fix_sessions: u32,
    /// Launches decided, waiting for their take-off ([`TAKEOFF_DELAY_MIN`]; saved, so a
    /// loaded patrol launches them as the saved one would).
    pub pending: Vec<AirLaunch>,
}

opensh_save::persist_struct!(AirPatrols {
    seed,
    last,
    increase,
    pending [if_saved "n"],
    friendly_target [if_saved],
    friendly_target_ships [if_saved],
    radio_fix [if_saved],
    radio_fix_sessions [if_saved],
} [skip: fog_level, grounding_fog_level, weather]);

/// A launch waiting for its take-off as saved: what [`AirLaunch::to_mis_group`] and the
/// game use. The base keeps its name, class, origin, side, place and rating; its window
/// and squadron lists, which the launch no longer needs, load empty.
impl opensh_save::Persist for AirLaunch {
    fn save(&self, s: &mut opensh_save::DocSection, key: &str) {
        use opensh_save::persist::join;
        self.key.save(s, &join(key, "key"));
        self.at.0.save(s, &join(key, "at"));
        self.base.name.save(s, &join(key, "base_name"));
        self.base.class.save(s, &join(key, "base_class"));
        self.base.origin.save(s, &join(key, "base_origin"));
        self.base.file_side.save(s, &join(key, "base_side"));
        self.base.position.0.save(s, &join(key, "base_position"));
        self.base.rating.save(s, &join(key, "base_rating"));
        self.side.save(s, &join(key, "side"));
        self.class.save(s, &join(key, "class"));
        self.unit_type.save(s, &join(key, "unit_type"));
        self.search_at.0.save(s, &join(key, "search_at"));
        self.chance.save(s, &join(key, "chance"));
        self.carrier.save(s, &join(key, "carrier"));
        self.loadout.save(s, &join(key, "loadout"));
        self.count.save(s, &join(key, "count"));
    }

    fn load(
        &mut self,
        s: &opensh_save::DocSection,
        key: &str,
    ) -> Result<(), opensh_save::SaveError> {
        use opensh_save::persist::join;
        self.key.load(s, &join(key, "key"))?;
        self.at.0.load(s, &join(key, "at"))?;
        self.base.name.load(s, &join(key, "base_name"))?;
        self.base.class.load(s, &join(key, "base_class"))?;
        self.base.origin.load(s, &join(key, "base_origin"))?;
        self.base.file_side.load(s, &join(key, "base_side"))?;
        self.base.position.0.load(s, &join(key, "base_position"))?;
        self.base.rating.load(s, &join(key, "base_rating"))?;
        self.side.load(s, &join(key, "side"))?;
        self.class.load(s, &join(key, "class"))?;
        self.unit_type.load(s, &join(key, "unit_type"))?;
        self.search_at.0.load(s, &join(key, "search_at"))?;
        self.chance.load(s, &join(key, "chance"))?;
        self.carrier.load(s, &join(key, "carrier"))?;
        self.loadout.load(s, &join(key, "loadout"))?;
        // Saves from before the flights: one aircraft.
        self.count = 1;
        if s.get(&join(key, "count")).is_some() {
            self.count.load(s, &join(key, "count"))?;
        }
        Ok(())
    }
}

impl Default for AirLaunch {
    fn default() -> Self {
        Self {
            key: (0, 0),
            at: CampaignTime(0),
            base: AirBase {
                name: String::new(),
                class: String::new(),
                origin: String::new(),
                file_side: 0,
                position: WorldPos(glam::DVec3::ZERO),
                rating: 0,
                window: Window {
                    entry: CampaignTime(0),
                    exit: CampaignTime(0),
                },
                groups: Vec::new(),
            },
            side: 0,
            class: String::new(),
            unit_type: 0,
            search_at: WorldPos(glam::DVec3::ZERO),
            chance: 0.0,
            carrier: None,
            loadout: None,
            count: 1,
        }
    }
}

impl Default for AirPatrols {
    fn default() -> Self {
        Self::new(0)
    }
}

impl AirPatrols {
    /// A new session clock with a seed.
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            last: None,
            increase: [0.0; 3],
            fog_level: 0,
            grounding_fog_level: None,
            weather: AirWeather::default(),
            friendly_target: None,
            friendly_target_ships: 1,
            radio_fix: None,
            radio_fix_sessions: 0,
            pending: Vec::new(),
        }
    }

    /// The player sent a radio message: the enemy's strike probability rises.
    pub fn radio_message_sent(&mut self, cover: &AirCover, player_side: i64) {
        self.raise_enemies(player_side, cover.settings.radio_increase);
    }

    /// The player sent a radio message from `at` (map position): the enemy's strike
    /// probability rises, and his direction finding fixes the message's source: his
    /// sessions search there while the raise lasts ([`Self::radio_fix`]).
    pub fn radio_message_sent_at(&mut self, cover: &AirCover, player_side: i64, at: WorldPos) {
        self.radio_message_sent(cover, player_side);
        let s = &cover.settings;
        self.radio_fix = Some(at);
        self.radio_fix_sessions = if s.attenuation > 0.0 {
            (s.radio_increase / s.attenuation).ceil().clamp(1.0, 1000.0) as u32
        } else {
            1
        };
    }

    /// The enemy detected the player: its strike probability rises, and its sessions search
    /// at the boat again (a radio fix gives way to the detection).
    pub fn player_detected(&mut self, cover: &AirCover, player_side: i64) {
        self.raise_enemies(player_side, cover.settings.detection_increase);
        self.radio_fix = None;
        self.radio_fix_sessions = 0;
    }

    /// The player sent a contact report of ships at `at`: the friendly side's strike
    /// probability rises, and while it stands the friendly bases' sessions send aircraft
    /// there (the observer, 2026-12-14: a contact report brings friendly aircraft; their
    /// attack on ships is the simulation's, which has none yet). `ships`: how many the
    /// report counts (a large target draws more aircraft, [`large_target`]).
    pub fn contact_report_sent(
        &mut self,
        cover: &AirCover,
        player_side: i64,
        at: WorldPos,
        ships: usize,
    ) {
        if let Some(v) = self.increase.get_mut(player_side.clamp(0, 2) as usize) {
            *v += cover.settings.contact_increase;
        }
        self.friendly_target = Some(at);
        self.friendly_target_ships = ships.max(1);
    }

    /// True when fog at the boat keeps the bases' aircraft down ([`Self::grounding_fog_level`]).
    pub fn grounded(&self) -> bool {
        self.grounding_fog_level
            .is_some_and(|level| self.fog_level >= level)
    }

    fn raise_enemies(&mut self, player_side: i64, by: f64) {
        for side in 1..=2 {
            if side != player_side {
                self.increase[side as usize] += by;
            }
        }
    }

    /// Strike probability (percent) of bases of `side`.
    pub fn percent(&self, cover: &AirCover, side: i64) -> f64 {
        cover.settings.default_percent + self.increase[side.clamp(0, 2) as usize]
    }

    /// Runs the sessions due up to `t` against the player at `target` (map position; the
    /// enemy's radio fix instead while it stands, [`Self::radio_fix`]) of `player_side`
    /// (1 Allies, 2 Axis); returns the launches in session and base order.
    /// The first call only starts the clock.
    pub fn update(
        &mut self,
        cover: &AirCover,
        t: CampaignTime,
        target: WorldPos,
        player_side: i64,
    ) -> Vec<AirLaunch> {
        self.update_with_carriers(cover, t, target, player_side, &[])
    }

    /// [`Self::update`] with the carriers at sea in the bubble as more air bases: each
    /// session rolls for them as for a land base (the same chance, from their present
    /// place), and their launches carry [`AirLaunch::carrier`].
    pub fn update_with_carriers(
        &mut self,
        cover: &AirCover,
        t: CampaignTime,
        target: WorldPos,
        player_side: i64,
        carriers: &[CarrierAtSea],
    ) -> Vec<AirLaunch> {
        let at_sea: Vec<(u32, AirBase)> = carriers
            .iter()
            .filter_map(|c| Some((c.unit, cover.carrier_base(c)?)))
            .collect();
        let every = (cover.settings.session_seconds / 60.0).max(1.0);
        let now = (t.0 as f64 / every).floor() as i64;
        let Some(last) = self.last else {
            self.last = Some(now);
            return Vec::new();
        };
        self.last = Some(now);
        let first = (last + 1).max(now - MAX_SESSIONS_PER_UPDATE + 1);
        for session in first..=now {
            let ts = CampaignTime((session as f64 * every).round() as i64);
            // The enemy searches at his fix of the last radio message while it stands.
            let search = match self.radio_fix {
                Some(fix) if self.radio_fix_sessions > 0 => fix,
                _ => target,
            };
            // The boat alone is a single target.
            let target = Target {
                at: search,
                ships: 1,
            };
            let mut new = self.session(cover, session, ts, target, player_side, &at_sea);
            self.radio_fix_sessions = self.radio_fix_sessions.saturating_sub(1);
            if self.radio_fix_sessions == 0 {
                self.radio_fix = None;
            }
            if self.increase[player_side.clamp(0, 2) as usize] > 0.0
                && let Some(at) = self.friendly_target
            {
                // Sent at reported ships: bombs, not depth charges (the class's anti-ship
                // loadout, *our choice*; `opensh_sim::air` keeps depth charges for boats).
                let target = Target {
                    at,
                    ships: self.friendly_target_ships,
                };
                let friendly = self
                    .session(cover, session, ts, target, enemy_of(player_side), &[])
                    .into_iter()
                    .map(|mut l| {
                        l.loadout = cover
                            .types
                            .get(&l.class.to_ascii_lowercase())
                            .and_then(|ty| ty.anti_ship_loadout.clone());
                        l
                    });
                new.extend(friendly);
            }
            self.pending.extend(new);
            for v in &mut self.increase {
                *v = (*v - cover.settings.attenuation).max(0.0);
            }
        }
        let (due, wait): (Vec<AirLaunch>, Vec<AirLaunch>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|l| l.at <= t);
        self.pending = wait;
        due
    }

    fn session(
        &self,
        cover: &AirCover,
        session: i64,
        t: CampaignTime,
        target: Target,
        player_side: i64,
        carriers: &[(u32, AirBase)],
    ) -> Vec<AirLaunch> {
        let Target { at: target, ships } = target;
        let date = t.date_code();
        let night = is_night(t, target.to_geo());
        let mut out = Vec::new();
        let weather = self.weather.factor();
        if self.grounded() || weather <= 0.0 {
            return out;
        }
        let land = cover
            .bases
            .iter()
            .enumerate()
            .map(|(i, b)| (i as u32, None, b));
        let sea = carriers
            .iter()
            .map(|(unit, b)| (CARRIER_KEY + unit, Some(*unit), b));
        for (i, carrier, base) in land.chain(sea) {
            if !base.window.contains(t) {
                continue;
            }
            let side = cover.side_of(base, date);
            if side == 0 || side == player_side {
                continue;
            }
            let d = base.position.horizontal_distance(target);
            let chance =
                cover.launch_chance(base, date, d, self.percent(cover, side), night) * weather;
            if chance <= 0.0 {
                continue;
            }
            let roll = Roll::new(self.seed, Purpose::AirSession, &[session as u64, i as u64]);
            if roll.unit(0) >= chance {
                continue;
            }
            let strikers = cover.strikers(base, date, d);
            let total: u32 = strikers.iter().map(|(_, n)| n).sum();
            let pick = Roll::new(self.seed, Purpose::AirLaunch, &[session as u64, i as u64]);
            let mut k = (pick.unit(2) * f64::from(total.max(1))) as u32;
            let Some((ty, available)) = strikers.iter().find(|(_, n)| {
                if k < *n {
                    true
                } else {
                    k -= n;
                    false
                }
            }) else {
                continue;
            };
            let (de, dn) = pick.in_disc(DETECTION_RADIUS);
            let [e, n, _] = target.to_mission();
            let (lo, hi) = TAKEOFF_DELAY_MIN;
            let delay = lo + pick.unit(4) * (hi - lo);
            out.push(AirLaunch {
                key: (session, i),
                at: t.plus_minutes(delay),
                base: base.clone(),
                side,
                class: ty.class.clone(),
                unit_type: ty.unit_type,
                search_at: WorldPos::from_mission(e + de, n + dn, 0.0),
                chance,
                carrier,
                loadout: None,
                count: large_target::flight_size(
                    self.seed,
                    session,
                    i,
                    &cover.contact_sizes,
                    ships,
                    chance,
                    *available,
                ),
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_launches_round_trip() {
        use opensh_save::Persist;
        let mut a = AirPatrols::new(7);
        let mut l = AirLaunch {
            key: (12, 3),
            at: CampaignTime(1_000_000),
            side: 1,
            class: "Hudson".into(),
            unit_type: 301,
            search_at: WorldPos(glam::DVec3::new(5.0, 0.0, -9.5)),
            chance: 0.25,
            carrier: Some(40),
            loadout: Some("4x500Kg Bombs".into()),
            ..AirLaunch::default()
        };
        l.base.name = "Base".into();
        l.base.position = WorldPos(glam::DVec3::new(-1.0, 0.0, 2.0));
        l.base.rating = 2;
        a.pending.push(l);
        let mut doc = opensh_save::SaveDoc::default();
        a.save(doc.section_mut("w"), "air");
        let mut b = AirPatrols::new(0);
        b.load(doc.section("w").unwrap(), "air").unwrap();
        assert_eq!(b.pending, a.pending);
        assert_eq!(b.seed, 7);
    }

    #[test]
    fn friendly_target_round_trips_and_old_saves_load() {
        use opensh_save::Persist;
        let mut a = AirPatrols::new(3);
        a.friendly_target = Some(WorldPos(glam::DVec3::new(1250.5, 0.0, -48_000.25)));
        let mut doc = opensh_save::SaveDoc::default();
        a.save(doc.section_mut("w"), "air");
        let mut b = AirPatrols::new(0);
        b.load(doc.section("w").unwrap(), "air").unwrap();
        assert_eq!(b.friendly_target, a.friendly_target);
        // None round-trips as none.
        let mut doc = opensh_save::SaveDoc::default();
        AirPatrols::new(3).save(doc.section_mut("w"), "air");
        b.load(doc.section("w").unwrap(), "air").unwrap();
        assert_eq!(b.friendly_target, None);
        // A save made before the target was saved loads with none.
        let mut old = opensh_save::SaveDoc::default();
        let s = old.section_mut("w");
        for (k, v) in doc.section("w").unwrap().entries() {
            if k != "air.friendly_target" {
                s.set(k, v);
            }
        }
        let mut c = AirPatrols::new(0);
        c.friendly_target = Some(WorldPos::ORIGIN);
        c.load(old.section("w").unwrap(), "air").unwrap();
        assert_eq!(
            c.friendly_target,
            Some(WorldPos::ORIGIN),
            "kept when not saved"
        );
    }

    const CFG: &str = "[AirStrikeSettings]\r\n; comment\r\nMaximum Aircraft Range=1500\t;[>0] km\r\n\
        Poor Airbase Modifier=0.1\r\nElite Airbase Modifier=3\r\nNight Modifier=0.3\r\n\
        Default Air Strike Probability=30\r\nLogic Steps Between Air Sessions=20 ; steps\r\n";

    #[test]
    fn parses_settings() {
        let s = AirStrikeSettings::parse(CFG.as_bytes());
        assert_eq!(s.max_range_m, 1_500_000.0);
        assert_eq!(s.rating_modifiers, [0.1, 0.35, 0.5, 0.7, 3.0]);
        assert_eq!(s.night, 0.3);
        assert_eq!(s.default_percent, 30.0);
        assert_eq!(s.session_seconds, 1800.0);
        assert_eq!(
            AirStrikeSettings::parse(b"\xff\x00"),
            AirStrikeSettings::default()
        );
    }

    #[test]
    fn parses_air_groups() {
        let g = parse_air_groups(
            b"[Unit]\r\nClassName=Base\r\n[AirGroup 1]\r\nStartDate=19380101\r\nEndDate=19401225\r\n\
              Squadron1Class=Fighter\r\nSquadron1No=12\r\nSquadron2Class=Patrol\r\nSquadron2No=6\r\n\
              [AirGroup 2]\r\nStartDate=19401226\r\nEndDate=19451231\r\nSquadron1Class=Patrol\r\nSquadron1No=0\r\n",
        );
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].squadrons.len(), 2);
        assert_eq!(g[0].squadrons[1].class, "Patrol");
        assert!(g[1].squadrons.is_empty());
    }

    fn cover() -> AirCover {
        let base = AirBase {
            name: "Base".into(),
            class: "Base".into(),
            origin: "GB".into(),
            file_side: 1,
            position: WorldPos::from_geo(GeoPos::new(-5.0, 50.0, 0.0)),
            rating: 4,
            window: Window {
                entry: CampaignTime(0),
                exit: CampaignTime(i64::MAX / 2),
            },
            groups: vec![AirGroupList {
                start: 0,
                end: u32::MAX,
                squadrons: vec![Squadron {
                    class: "Patrol".into(),
                    count: 10,
                }],
            }],
        };
        let mut types = BTreeMap::new();
        types.insert(
            "patrol".into(),
            AirType {
                class: "Patrol".into(),
                unit_type: 304,
                radius_m: 1_700_000.0,
                anti_submarine: true,
                anti_ship_loadout: Some("8x250Kg Bombs".into()),
            },
        );
        AirCover {
            bases: vec![base],
            carriers: BTreeMap::new(),
            types,
            settings: AirStrikeSettings::default(),
            contact_sizes: ContactSizes::default(),
            sides: None,
        }
    }

    #[test]
    fn chance_falls_with_distance_night_and_rating() {
        let c = cover();
        let b = &c.bases[0];
        let near = c.launch_chance(b, 19430601, 100_000.0, 10.0, false);
        let far = c.launch_chance(b, 19430601, 1_000_000.0, 10.0, false);
        let night = c.launch_chance(b, 19430601, 100_000.0, 10.0, true);
        assert!(near > far && far > 0.0);
        assert!((night - 0.5 * near).abs() < 1e-12);
        assert_eq!(c.launch_chance(b, 19430601, 1_800_000.0, 10.0, false), 0.0);
        // Elite base, 100 km: 0.94² × 0.1 × 1 × 0.96 ≈ 0.085 per session.
        assert!((near - 0.0848).abs() < 0.001, "{near}");
    }

    #[test]
    fn sessions_launch_deterministically_and_raise_on_detection() {
        let c = cover();
        let target = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
        let run = |detect: bool| {
            let mut p = AirPatrols::new(3);
            let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 0, 0).unwrap();
            p.update(&c, t0, target, 2);
            if detect {
                p.player_detected(&c, 2);
            }
            let mut all = Vec::new();
            for h in 1..=24 {
                all.extend(p.update(&c, t0.plus_minutes(60.0 * f64::from(h)), target, 2));
            }
            all
        };
        let a = run(false);
        assert_eq!(a, run(false));
        assert!(!a.is_empty() && a.len() < 96, "{}", a.len());
        assert!(run(true).len() >= a.len());
        let g = a[0].to_mis_group();
        assert_eq!(g.units.len(), 2);
        assert_eq!(g.units[0].type_code, 304);
        assert_eq!(g.units[1].type_code, AIR_BASE_TYPE);
        let search = a[0].search_at;
        assert!(search.horizontal_distance(target) <= DETECTION_RADIUS + 1.0);
    }

    #[test]
    fn a_carrier_at_sea_launches_and_is_the_aircraft_home() {
        let mut c = cover();
        c.bases.clear();
        c.carriers.insert(
            "cvebogue".into(),
            vec![AirGroupList {
                start: 0,
                end: u32::MAX,
                squadrons: vec![Squadron {
                    class: "Patrol".into(),
                    count: 18,
                }],
            }],
        );
        let target = WorldPos::from_geo(GeoPos::new(-30.0, 50.0, 0.0));
        let carrier = CarrierAtSea {
            unit: 12,
            name: "Bogue".into(),
            class: "CVEBogue".into(),
            origin: "US".into(),
            side: 1,
            position: WorldPos::from_geo(GeoPos::new(-30.2, 50.1, 0.0)),
            rating: 3,
        };
        assert!(c.is_carrier("CVEBogue") && !c.is_carrier("Base"));
        let mut p = AirPatrols::new(5);
        let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 0, 0).unwrap();
        p.update_with_carriers(&c, t0, target, 2, std::slice::from_ref(&carrier));
        let mut all = Vec::new();
        for h in 1..=24 {
            let t = t0.plus_minutes(60.0 * f64::from(h));
            all.extend(p.update_with_carriers(&c, t, target, 2, std::slice::from_ref(&carrier)));
        }
        assert!(!all.is_empty());
        assert!(
            all.iter()
                .all(|l| l.carrier == Some(12) && l.key.1 == CARRIER_KEY + 12)
        );
        let g = all[0].to_mis_group();
        assert_eq!(g.units.len(), 1, "no land base for a carrier's aircraft");
        // A friendly carrier never launches at the player; without carriers nothing.
        let mut q = AirPatrols::new(5);
        q.update_with_carriers(&c, t0, target, 1, std::slice::from_ref(&carrier));
        let t = t0.plus_minutes(60.0 * 24.0);
        assert!(
            q.update_with_carriers(&c, t, target, 1, std::slice::from_ref(&carrier))
                .is_empty()
        );
        assert!(AirPatrols::new(5).update(&c, t, target, 2).is_empty());
    }

    #[test]
    fn fog_grounds_the_bases_only_where_the_profile_says() {
        let c = cover();
        let target = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
        let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 0, 0).unwrap();
        let run = |fog: i64, grounding: Option<i64>| {
            let mut p = AirPatrols::new(5);
            p.fog_level = fog;
            p.grounding_fog_level = grounding;
            p.update(&c, t0, target, 2);
            (1..=48)
                .flat_map(|h| p.update(&c, t0.plus_minutes(60.0 * f64::from(h)), target, 2))
                .count()
        };
        // Stock and OAE: no fog term.
        assert_eq!(run(3, None), run(0, None));
        // GWX: from medium fog nothing.
        assert!(run(1, Some(2)) > 0);
        assert_eq!(run(2, Some(2)), 0);
    }

    #[test]
    fn wind_rain_and_a_low_deck_keep_aircraft_down() {
        let calm = AirWeather::default();
        assert_eq!(calm.factor(), 1.0);
        let breeze = AirWeather { wind: 9.0, ..calm };
        assert_eq!(breeze.factor(), 1.0);
        let storm = AirWeather {
            wind: 15.0,
            precip: 1.0,
            deck: 2.0,
        };
        assert!(
            storm.factor() < 0.1 && storm.factor() > 0.0,
            "{}",
            storm.factor()
        );
        let gale = AirWeather { wind: 20.0, ..calm };
        assert_eq!(gale.factor(), 0.0);
        let overcast = AirWeather { deck: 1.0, ..calm };
        assert!((overcast.factor() - AIR_DECK[1]).abs() < 1e-12);
        // Fewer launches over two days in a storm at the boat, none in a gale.
        let c = cover();
        let target = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
        let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 0, 0).unwrap();
        let run = |w: AirWeather| {
            let mut p = AirPatrols::new(5);
            p.weather = w;
            p.update(&c, t0, target, 2);
            (1..=48)
                .flat_map(|h| p.update(&c, t0.plus_minutes(60.0 * f64::from(h)), target, 2))
                .count()
        };
        let (fair, stormy) = (run(calm), run(storm));
        assert!(fair > 0 && stormy < fair, "{fair} {stormy}");
        assert_eq!(run(gale), 0);
    }

    #[test]
    fn aircraft_take_off_a_while_after_the_session() {
        let c = cover();
        let target = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
        let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 0, 0).unwrap();
        let mut p = AirPatrols::new(3);
        p.update(&c, t0, target, 2);
        let mut all = Vec::new();
        for m in (15..=48 * 60).step_by(15) {
            let t = t0.plus_minutes(f64::from(m));
            let got = p.update(&c, t, target, 2);
            assert!(got.iter().all(|l| l.at <= t));
            all.extend(got);
        }
        assert!(!all.is_empty());
        let every = c.settings.session_seconds / 60.0;
        for l in &all {
            let session = CampaignTime((l.key.0 as f64 * every).round() as i64);
            let wait = l.at.minutes_since(session) as f64;
            assert!(
                (TAKEOFF_DELAY_MIN.0 - 1.0..=TAKEOFF_DELAY_MIN.1).contains(&wait),
                "{wait}"
            );
        }
    }

    #[test]
    fn a_radio_message_sends_the_enemys_aircraft_to_where_it_was_sent() {
        let mut c = cover();
        // Every session launches (a sure chance), so each session's search point shows.
        c.settings.default_percent = 2000.0;
        let sent_from = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
        let boat = WorldPos::from_geo(GeoPos::new(-7.0, 48.0, 0.0));
        let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 10, 0).unwrap();
        let every = c.settings.session_seconds / 60.0;
        let run = |detect_after: Option<u32>| {
            let mut p = AirPatrols::new(11);
            p.update(&c, t0, boat, 2);
            p.radio_message_sent_at(&c, 2, sent_from);
            // Stock's 30 over 10: three sessions.
            assert_eq!(p.radio_fix_sessions, 3);
            let mut all = Vec::new();
            for q in 1..=12u32 {
                if detect_after == Some(q) {
                    p.player_detected(&c, 2);
                }
                all.extend(p.update(&c, t0.plus_minutes(every * f64::from(q)), boat, 2));
            }
            let first = all.iter().map(|l| l.key.0).min().unwrap();
            assert_eq!(p.radio_fix, None, "the fix gives way");
            all.into_iter()
                .map(|l| {
                    let at_fix =
                        l.search_at.horizontal_distance(sent_from) <= DETECTION_RADIUS + 1.0;
                    let at_boat = l.search_at.horizontal_distance(boat) <= DETECTION_RADIUS + 1.0;
                    assert!(at_fix != at_boat);
                    (l.key.0 - first, at_fix)
                })
                .collect::<Vec<_>>()
        };
        let a = run(None);
        assert_eq!(a, run(None), "deterministic");
        assert!(a.iter().any(|&(s, _)| s >= 3));
        // The three sessions after the message search where it was sent, the rest at the boat.
        for &(s, at_fix) in &a {
            assert_eq!(at_fix, s < 3, "session {s}");
        }
        // Detected after the first session: the enemy searches at the boat again.
        for (s, at_fix) in run(Some(2)) {
            assert_eq!(at_fix, s < 1, "session {s}");
        }
        // The fix comes back from a save.
        use opensh_save::Persist;
        let mut p = AirPatrols::new(1);
        p.radio_message_sent_at(&c, 2, sent_from);
        let mut doc = opensh_save::SaveDoc::default();
        p.save(doc.section_mut("w"), "air");
        let mut q = AirPatrols::new(0);
        q.load(doc.section("w").unwrap(), "air").unwrap();
        assert_eq!((q.radio_fix, q.radio_fix_sessions), (Some(sent_from), 3));
    }

    #[test]
    fn a_contact_report_brings_friendly_aircraft_to_the_contact() {
        let mut c = cover();
        // A German base 300 km from the reported ships.
        c.bases[0].origin = "German".into();
        c.bases[0].file_side = 2;
        let ships = WorldPos::from_geo(GeoPos::new(-5.0, 47.3, 0.0));
        let boat = WorldPos::from_geo(GeoPos::new(-5.0, 47.2, 0.0));
        let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 10, 0).unwrap();
        let run = |report: bool| {
            let mut p = AirPatrols::new(7);
            p.update(&c, t0, boat, 2);
            if report {
                p.contact_report_sent(&c, 2, ships, 1);
            }
            (1..=48)
                .flat_map(|q| p.update(&c, t0.plus_minutes(15.0 * f64::from(q)), boat, 2))
                .collect::<Vec<_>>()
        };
        assert!(run(false).is_empty(), "no friendly aircraft unasked");
        let sent = run(true);
        assert!(!sent.is_empty());
        assert!(sent.iter().all(
            |l| l.side == 2 && l.search_at.horizontal_distance(ships) <= DETECTION_RADIUS + 1.0
        ));
        // Sent at ships: bombs, which the mission group hands to the simulation.
        assert!(
            sent.iter()
                .all(|l| l.loadout.as_deref() == Some("8x250Kg Bombs"))
        );
        let group = sent[0].to_mis_group();
        assert_eq!(group.units[0].loadout.as_deref(), Some("8x250Kg Bombs"));
    }

    #[test]
    fn a_large_reported_convoy_draws_flights_of_several_aircraft() {
        let mut c = cover();
        c.bases[0].origin = "German".into();
        c.bases[0].file_side = 2;
        let ships = WorldPos::from_geo(GeoPos::new(-5.0, 47.3, 0.0));
        let boat = WorldPos::from_geo(GeoPos::new(-5.0, 47.2, 0.0));
        let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 10, 0).unwrap();
        let run = |count: usize| {
            let mut p = AirPatrols::new(7);
            p.update(&c, t0, boat, 2);
            p.contact_report_sent(&c, 2, ships, count);
            (1..=48)
                .flat_map(|q| p.update(&c, t0.plus_minutes(15.0 * f64::from(q)), boat, 2))
                .collect::<Vec<_>>()
        };
        assert!(
            run(1).iter().all(|l| l.count == 1),
            "a single ship: one aircraft"
        );
        let large = run(c.contact_sizes.large + 10);
        assert!(large.iter().all(|l| (1..=4).contains(&l.count)));
        let flight = large.iter().find(|l| l.count > 1).expect("a flight");
        let group = flight.to_mis_group();
        // The flight's aircraft, then the base.
        assert_eq!(group.units.len(), flight.count as usize + 1);
        assert!(
            group.units[1].waypoints.is_empty(),
            "wingmen fly the leader's route"
        );
    }

    #[test]
    fn aircraft_sent_at_the_boat_carry_the_anti_submarine_loadout() {
        let c = cover();
        let target = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
        let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 0, 0).unwrap();
        let mut p = AirPatrols::new(3);
        p.update(&c, t0, target, 2);
        let all: Vec<AirLaunch> = (1..=192)
            .flat_map(|q| p.update(&c, t0.plus_minutes(15.0 * f64::from(q)), target, 2))
            .collect();
        assert!(!all.is_empty());
        assert!(all.iter().all(|l| l.loadout.is_none()));
    }
}
