//! Generated battles for multiplayer (`documentation/campaign/generated.md`): a complete
//! mission file built from the host's choices on the Mission Settings page, the data's
//! roster, the campaign's layers and terrain, with one seat per player.
//!
//! Two compositions ([`Composition`]): the search (the default; `search`) finds the target
//! group in the campaign's layers within six months of the chosen start, on its route over
//! deep water, the seats a few kilometres ahead of it; the preset (`preset`, OpenSH's own
//! extra `generated_mission_preset`) draws a template's leg and a line of seats at the
//! chosen range.
//!
//! [`generate`] is a pure function of the choices (with their seed), the composition, the
//! seat count, the boat class and the data: the same arguments give the same text on every
//! machine.

mod compose;
mod floor;
mod preset;
mod search;
mod write;

use opensh_sim::fidelity::{Fidelity, Switch};
use opensh_vfs::Vfs;

use crate::air::AirCover;
use crate::campaign::{Campaign, CampaignError};
use crate::roster::RosterClass;

use compose::{Air, Draw, Kind, Target};
use floor::{SeaFloor, TerrainFloor};
use write::{GroupOut, Header, UnitOut};

/// First start year of the menu's year list (the list has [`OptionCounts::years`] years).
pub const FIRST_YEAR: u32 = 1939;
/// Most seats a battle has.
pub const MAX_SEATS: usize = 8;

/// How many values each choice has: the lists of the data's Mission Settings page
/// (`data/Menu/menu_1024_768.ini`, the page "Page Net Mission Settings": the number of
/// items of each list box).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionCounts {
    /// Start years, from [`FIRST_YEAR`].
    pub years: u8,
    /// Start months.
    pub months: u8,
    /// Time of day: 5am-9am, 9am-6pm, 6pm-10pm, 10pm-9am (local time).
    pub time_of_day: u8,
    /// Sea: calm, moderate, heavy.
    pub sea_state: u8,
    /// Precipitation: none, rain, heavy rain.
    pub precipitation: u8,
    /// Target type: convoy, task force, random.
    pub target_type: u8,
    /// Target size.
    pub target_size: u8,
    /// Escort size, the first value none.
    pub escort_size: u8,
    /// Escort experience: low, average, high.
    pub escort_experience: u8,
    /// Air cover: none or present.
    pub air_cover: u8,
    /// Range to the enemy: close, medium, long.
    pub range: u8,
}

/// The counts of the menu's lists.
pub const fn option_counts() -> OptionCounts {
    OptionCounts {
        years: 6,
        months: 12,
        time_of_day: 4,
        sea_state: 3,
        precipitation: 3,
        target_type: 3,
        target_size: 4,
        escort_size: 5,
        escort_experience: 3,
        air_cover: 2,
        range: 3,
    }
}

/// What the host picked. Every index counts from 0 in the order of the menu's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BattleChoices {
    /// Start of the six-month window, `YYYYMM` (year from [`FIRST_YEAR`]).
    pub year_month: u32,
    /// Local time window: 0: 05-09, 1: 09-18, 2: 18-22, 3: 22-09.
    pub time_of_day: u8,
    /// Sea: 0 calm, 1 moderate, 2 heavy.
    pub sea_state: u8,
    /// Precipitation: 0 none, 1 rain, 2 heavy rain.
    pub precipitation: u8,
    /// Target type: 0 convoy, 1 task force, 2 random (one of the two, by the seed).
    pub target_type: u8,
    /// Target size, 0 smallest.
    pub target_size: u8,
    /// Escort size, 0 none.
    pub escort_size: u8,
    /// Escort experience: 0 low, 1 average, 2 high.
    pub escort_experience: u8,
    /// Air cover: 0 none, 1 present.
    pub air_cover: u8,
    /// Range to the enemy: 0 close, 1 medium, 2 long.
    pub range: u8,
    /// Seed for every random draw.
    pub seed: u64,
}

impl Default for BattleChoices {
    fn default() -> Self {
        BattleChoices {
            year_month: 194_206,
            time_of_day: 1,
            sea_state: 1,
            precipitation: 0,
            target_type: 0,
            target_size: 1,
            escort_size: 2,
            escort_experience: 1,
            air_cover: 0,
            range: 1,
            seed: 0,
        }
    }
}

/// A generated battle.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedBattle {
    /// A complete mission file the sim's loader reads.
    pub mis_text: String,
    /// Mission title.
    pub title: String,
    /// Date of the battle, `YYYYMMDD`.
    pub date: u32,
    /// Start hour and minute (the mission's local clock).
    pub time: (u32, u32),
    /// Whether the target is a convoy (false: a task force).
    pub convoy: bool,
    /// AI ships in the target group, escorts included.
    pub target_units: usize,
    /// Escorts among them.
    pub escort_units: usize,
    /// Aircraft of the air cover.
    pub air_units: usize,
    /// Name of the air base the air cover flies from and returns to (`None`: no air cover,
    /// or no Allied base of the data in reach).
    pub air_base: Option<String>,
    /// Player seats written (`[Unit 1]`..).
    pub seats: usize,
}

/// Why a battle could not be generated.
#[derive(Debug, thiserror::Error)]
pub enum GeneratedError {
    /// The campaign data did not load.
    #[error("campaign data: {0}")]
    Campaign(#[from] CampaignError),
    /// A choice is outside its list.
    #[error("{what} is {value}; the menu list has {count} values")]
    OutOfRange {
        /// Which choice.
        what: &'static str,
        /// Its value.
        value: u32,
        /// Number of values of the list.
        count: u32,
    },
    /// The seat count is not 1..=[`MAX_SEATS`].
    #[error("{0} seats; a battle has 1 to {MAX_SEATS}")]
    Seats(usize),
    /// The boat class is not in the roster.
    #[error("boat class {0} is not in the roster")]
    UnknownBoat(String),
    /// No unit of the data fits the target at that date.
    #[error("no unit class of the data fits the target on {0}")]
    NoTargets(u32),
}

fn check(what: &'static str, value: u8, count: u8) -> Result<usize, GeneratedError> {
    if value < count {
        Ok(usize::from(value))
    } else {
        Err(GeneratedError::OutOfRange {
            what,
            value: u32::from(value),
            count: u32::from(count),
        })
    }
}

/// A label of the menu text (`data/Menu/en_menu.txt`, `<id>=<text>`), first letter in
/// capitals.
fn menu_label(vfs: &Vfs, id: u32) -> Option<String> {
    let bytes = vfs.read("data/Menu/en_menu.txt").ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let prefix = format!("{id}=");
    let line = text.lines().find_map(|l| l.trim().strip_prefix(&prefix))?;
    let line = line.trim();
    let mut chars = line.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

/// Text ids of the target-type labels in the menu text: convoy, task force.
const LABEL_IDS: [u32; 2] = [3210, 3211];
/// Wind speed by sea state, m/s (*our choice* inside the data's 0..15).
const WIND_SPEEDS: [f64; 3] = [2.0, 7.0, 13.0];
/// The time-of-day windows, `(first hour, hours)` (*data*: the menu's labels 5am-9am,
/// 9am-6pm, 6pm-10pm, 10pm-9am; the last wraps over midnight).
const TIME_WINDOWS: [(u32, u32); 4] = [(5, 4), (9, 9), (18, 4), (22, 11)];

/// How the battle is composed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Composition {
    /// The search of the campaign's layers (the default).
    #[default]
    Search,
    /// OpenSH's own composition: a template's leg drawn, the seats in a line abreast at the
    /// chosen range (the extra `generated_mission_preset`).
    Preset,
}

impl Composition {
    /// The composition a fidelity setting asks for: the preset when the extra
    /// `generated_mission_preset` is on.
    pub fn of(fidelity: &Fidelity) -> Self {
        if fidelity.on(Switch::GeneratedMissionPreset) {
            Composition::Preset
        } else {
            Composition::Search
        }
    }
}

/// Generates the battle by the search: loads the campaign data of `vfs` and calls
/// [`generate_by`].
pub fn generate(
    vfs: &Vfs,
    choices: &BattleChoices,
    seats: usize,
    boat_class: &str,
) -> Result<GeneratedBattle, GeneratedError> {
    let campaign = Campaign::load(vfs)?;
    generate_by(
        vfs,
        &campaign,
        Composition::Search,
        choices,
        seats,
        boat_class,
    )
}

/// [`generate`] with the campaign loaded by the caller (to generate several battles).
pub fn generate_with(
    vfs: &Vfs,
    campaign: &Campaign,
    choices: &BattleChoices,
    seats: usize,
    boat_class: &str,
) -> Result<GeneratedBattle, GeneratedError> {
    generate_by(
        vfs,
        campaign,
        Composition::Search,
        choices,
        seats,
        boat_class,
    )
}

/// [`generate_with`] by `composition`. The search reads the set's terrain (`data/Terrain`)
/// for the depth around the spot.
pub fn generate_by(
    vfs: &Vfs,
    campaign: &Campaign,
    composition: Composition,
    choices: &BattleChoices,
    seats: usize,
    boat_class: &str,
) -> Result<GeneratedBattle, GeneratedError> {
    let floor = match composition {
        Composition::Search => TerrainFloor::load(vfs),
        Composition::Preset => None,
    };
    let sources = Sources {
        cover: None,
        floor: floor.as_ref().map(|f| f as &dyn SeaFloor),
    };
    generate_core(
        vfs,
        campaign,
        &sources,
        composition,
        choices,
        seats,
        boat_class,
    )
}

/// The data a battle is generated from besides the campaign: the air cover (`AirCover::load`
/// when `None` and asked for) and the ground (none: deep water everywhere).
struct Sources<'a> {
    cover: Option<&'a AirCover>,
    floor: Option<&'a dyn SeaFloor>,
}

/// The choices checked against the menu's lists, as list indexes.
struct Checked<'a> {
    /// Start year and month.
    start: (u32, u32),
    time_of_day: usize,
    sea: usize,
    precip: usize,
    target_type: usize,
    size: usize,
    escort_size: usize,
    experience: usize,
    air: usize,
    range: usize,
    boat: &'a RosterClass,
}

fn checked<'a>(
    campaign: &'a Campaign,
    choices: &BattleChoices,
    seats: usize,
    boat_class: &str,
) -> Result<Checked<'a>, GeneratedError> {
    let n = option_counts();
    if !(1..=MAX_SEATS).contains(&seats) {
        return Err(GeneratedError::Seats(seats));
    }
    let (start_year, start_month) = (choices.year_month / 100, choices.year_month % 100);
    let year_index = start_year.wrapping_sub(FIRST_YEAR);
    if year_index >= u32::from(n.years) {
        return Err(GeneratedError::OutOfRange {
            what: "year",
            value: start_year,
            count: u32::from(n.years),
        });
    }
    if !(1..=u32::from(n.months)).contains(&start_month) {
        return Err(GeneratedError::OutOfRange {
            what: "month",
            value: start_month,
            count: u32::from(n.months),
        });
    }
    let roster = campaign.roster();
    Ok(Checked {
        start: (start_year, start_month),
        time_of_day: check("time of day", choices.time_of_day, n.time_of_day)?,
        sea: check("sea state", choices.sea_state, n.sea_state)?,
        precip: check("precipitation", choices.precipitation, n.precipitation)?,
        target_type: check("target type", choices.target_type, n.target_type)?,
        size: check("target size", choices.target_size, n.target_size)?,
        escort_size: check("escort size", choices.escort_size, n.escort_size)?,
        experience: check(
            "escort experience",
            choices.escort_experience,
            n.escort_experience,
        )?,
        air: check("air cover", choices.air_cover, n.air_cover)?,
        range: check("range", choices.range, n.range)?,
        boat: roster
            .class("German", boat_class)
            .or_else(|| roster.class("", boat_class))
            .ok_or_else(|| GeneratedError::UnknownBoat(boat_class.to_string()))?,
    })
}

/// The kind of target group of `target_type`: random is one of the two by a draw.
fn draw_kind(target_type: usize, d: &mut Draw) -> Kind {
    match target_type {
        0 => Kind::Convoy,
        1 => Kind::TaskForce,
        _ => {
            if d.below(2) == 0 {
                Kind::Convoy
            } else {
                Kind::TaskForce
            }
        }
    }
}

/// What a composition decided, before it is written.
struct Composed {
    kind: Kind,
    /// Name of the group's area (empty: the kind's label).
    area: String,
    /// `YYYYMMDD`.
    date: u32,
    /// Hour and minute of the mission's clock.
    time: (u32, u32),
    wind_heading_deg: f64,
    target: Target,
    /// The air cover, when asked for.
    air: Option<Air>,
    seats: Vec<UnitOut>,
}

/// [`generate_by`] with the data sources given.
fn generate_core(
    vfs: &Vfs,
    campaign: &Campaign,
    sources: &Sources<'_>,
    composition: Composition,
    choices: &BattleChoices,
    seats: usize,
    boat_class: &str,
) -> Result<GeneratedBattle, GeneratedError> {
    let ch = checked(campaign, choices, seats, boat_class)?;
    let loaded = (ch.air > 0 && sources.cover.is_none()).then(|| AirCover::load(vfs, campaign));
    let cover = sources.cover.or(loaded.as_ref());
    let composed = match composition {
        Composition::Preset => preset::battle(campaign, cover, &ch, choices.seed, seats)?,
        Composition::Search => {
            search::battle(campaign, cover, sources.floor, &ch, choices.seed, seats)?
        }
    };
    Ok(finish(vfs, composed, ch.sea, ch.precip))
}

/// Writes a composed battle: the target group, the air group and its base, the seats and
/// the header with the sea's and the precipitation's weather.
fn finish(vfs: &Vfs, c: Composed, sea: usize, precip: usize) -> GeneratedBattle {
    let (year, month, day) = (c.date / 10_000, c.date / 100 % 100, c.date % 100);
    let target_units = c.target.units.len();
    let escort_units = c.target.escorts;
    let kind_label = menu_label(vfs, LABEL_IDS[usize::from(c.kind == Kind::TaskForce)])
        .unwrap_or_else(|| match c.kind {
            Kind::Convoy => "Convoy".to_string(),
            Kind::TaskForce => "Task force".to_string(),
        });
    let group_name = if c.area.is_empty() {
        kind_label.clone()
    } else {
        c.area
    };
    let mut groups = vec![GroupOut {
        name: group_name,
        category: 0,
        leaves: true,
        units: c.target.units,
    }];
    let mut air_units = 0;
    let mut air_base = None;
    let mut base_units = Vec::new();
    if let Some(flight) = c.air {
        air_units = flight.units.len();
        if !flight.units.is_empty() {
            air_base = flight.base.as_ref().map(|b| b.name.clone());
            base_units.extend(flight.base);
            groups.push(GroupOut {
                name: "Air cover".to_string(),
                category: opensh_sim::mission::mis::AIR_CATEGORY,
                leaves: false,
                units: flight.units,
            });
        }
    }
    let title = format!("{kind_label} {year:04}-{month:02}-{day:02}");
    let (hour, minute) = c.time;
    let header = Header {
        title: title.clone(),
        year,
        month,
        day,
        hour,
        minute,
        clouds: sea.max(if precip > 0 { 2 } else { 0 }) as u8,
        precip: precip as u8,
        wind_heading_deg: c.wind_heading_deg,
        wind_speed: WIND_SPEEDS[sea],
    };
    GeneratedBattle {
        mis_text: write::render(&header, &groups, &c.seats, &base_units),
        title,
        date: c.date,
        time: c.time,
        convoy: c.kind == Kind::Convoy,
        target_units,
        escort_units,
        air_units,
        air_base,
        seats: c.seats.len(),
    }
}

#[cfg(test)]
mod tests;
