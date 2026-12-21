//! The air strike settings (`AirStrike.cfg`), the air groups and the air bases.

use super::*;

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
    /// Seconds of running session clock between sessions (`Logic Steps Between Air
    /// Sessions` × [`LOGIC_STEP_SECONDS`], 91 s).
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

/// OpenSH's opt-in switches for the air sessions, beside the rules the data and the
/// reference give; each off by default. Not saved: the embedding game sets
/// [`AirPatrols::options`] before each update from its fidelity setting (the weather term,
/// the take-off delay and direction finding follow its extras; contact-report strikes have
/// no switch and stay off).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AirSessionOptions {
    /// The wind, rain and cloud deck at the boat lower every chance ([`AirWeather::factor`]),
    /// on top of the clock's stop in bad weather ([`AIR_WEATHER_GATE`]), which always holds.
    pub weather: bool,
    /// The aircraft appear 15–45 minutes after their session ([`TAKEOFF_DELAY_MIN`]), not at
    /// once.
    pub takeoff_delay: bool,
    /// The enemy searches for the boat where her last radio message was sent while its
    /// raise lasts ([`AirPatrols::radio_fix`]).
    pub direction_finding: bool,
    /// While a contact report's raise lasts, the sessions also strike the reported ships
    /// where the report placed them, however far from the boat, with the class's anti-ship
    /// loadout ([`AirPatrols::friendly_target`]).
    pub report_strikes: bool,
}

/// One `[Loadout N]` of an aircraft cfg: its name and its `Type`, the kind of loadout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadoutEntry {
    /// `Name` (the mission's `Loadout`).
    pub name: String,
    /// `Type` (0 when missing).
    pub kind: i64,
}

/// The loadout kind (`[Loadout N] Type`) against submarines: every depth-charge loadout of
/// the three sets has it, and nothing else (*data*: stock 3 of 25 aircraft loadouts, OAE 4,
/// GWX 16).
pub const LOADOUT_ANTI_SUBMARINE: i64 = 5;
/// The loadout kind against large warships, [`HEAVY_TARGET_TYPES`]: the 500 kg bomb loads
/// (*ours*: our reading of the data's names; stock 9 of 25).
pub const LOADOUT_HEAVY: i64 = 3;
/// The general loadout kind: the lighter bomb loads (*ours*: our reading of the names;
/// stock 13 of 25).
pub const LOADOUT_GENERAL: i64 = 2;
/// Ship `UnitType`s a strike takes the [`LOADOUT_HEAVY`] kind against (*reference*:
/// 6 light cruiser .. 11 battleship, the roster's type names).
pub const HEAVY_TARGET_TYPES: std::ops::RangeInclusive<i32> = 6..=11;

/// Parses the `[Loadout N]` sections of an aircraft cfg, in file order (entries without a
/// name are left out).
pub fn parse_loadouts(bytes: &[u8]) -> Vec<LoadoutEntry> {
    let ini = Ini::parse(bytes, Comments::Inline);
    ini.sections
        .iter()
        .filter(|s| s.name.to_ascii_lowercase().starts_with("loadout"))
        .filter_map(|s| {
            let name = s.get("Name")?.trim().to_string();
            (!name.is_empty()).then(|| LoadoutEntry {
                name,
                kind: s.get_i64("Type").unwrap_or(0),
            })
        })
        .collect()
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
