//! Writing the generated battle as mission-file text, with the keys of the data's
//! multiplayer missions (`[Mission]`, `[Group N]`, `[Group N.Unit M]`, `[Unit N]`,
//! waypoints).

use std::fmt::Write;

/// First day of a unit's service window the file carries (the layers' default entry).
const ENTRY_DATE: u32 = 19_380_101;
/// Last day of the window (the data's multiplayer files end theirs at the war's end).
const EXIT_DATE: u32 = 19_451_231;

/// The `[Mission]` header.
pub(super) struct Header {
    pub title: String,
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub clouds: u8,
    pub precip: u8,
    pub wind_heading_deg: f64,
    pub wind_speed: f64,
}

/// One waypoint.
pub(super) struct Wp {
    pub speed_kn: f64,
    pub long: f64,
    pub lat: f64,
    pub height: f64,
}

/// One unit.
pub(super) struct UnitOut {
    pub name: String,
    pub class: String,
    pub type_code: i64,
    pub origin: String,
    pub side: i64,
    pub commander: bool,
    pub cargo_ext: i64,
    pub cargo_int: i64,
    pub cfg_date: u32,
    pub long: f64,
    pub lat: f64,
    pub height: f64,
    pub heading_deg: f64,
    pub speed_kn: f64,
    pub crew_rating: i64,
    pub waypoints: Vec<Wp>,
}

/// One `[Group N]` with its units; the first unit is the command unit.
pub(super) struct GroupOut {
    pub name: String,
    pub category: i64,
    /// `DeleteOnLastWaypoint`: ships leave the battle at the end of their route; aircraft
    /// keep searching and fly home on fuel (`documentation/simulation/aircraft.md`).
    pub leaves: bool,
    pub units: Vec<UnitOut>,
}

/// A text value safe for the `key=value` lines: no line breaks, no leading or trailing
/// blanks.
fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

fn unit(out: &mut String, section: &str, u: &UnitOut, leaves: bool) {
    let _ = write!(
        out,
        "[{section}]\nName={}\nClass={}\nType={}\nOrigin={}\nSide={}\nCommander={}\n\
         CargoExt={}\nCargoInt={}\nCfgDate={}\nDeleteOnLastWaypoint={leaves}\n\
         GameEntryDate={ENTRY_DATE}\nGameEntryTime=0\nGameExitDate={EXIT_DATE}\n\
         GameExitTime=0\nEvolveFromEntryDate=false\nLong={:.6}\nLat={:.6}\nHeight={:.6}\n\
         Heading={:.6}\nSpeed={:.6}\nCrewRating={}\nDelayMin=0\nReportPosMin=-1\n\
         ReportPosProbability=100\nRandStartRadius=0.000000\nNextWP=0\n\n",
        clean(&u.name),
        clean(&u.class),
        u.type_code,
        clean(&u.origin),
        u.side,
        i32::from(u.commander),
        u.cargo_ext,
        u.cargo_int,
        u.cfg_date,
        u.long,
        u.lat,
        u.height,
        u.heading_deg,
        u.speed_kn,
        u.crew_rating,
    );
    for (k, w) in u.waypoints.iter().enumerate() {
        let _ = write!(
            out,
            "[{section}.Waypoint {}]\nSpeed={:.6}\nRadius=0.000000\nLoop=-1\n\
             LoopProbability=100\nLong={:.6}\nLat={:.6}\nHeight={:.6}\n\n",
            k + 1,
            w.speed_kn,
            w.long,
            w.lat,
            w.height,
        );
    }
}

/// The whole mission file: the header, the AI groups, then the player seats as
/// `[Unit 1]`..`[Unit n]` in order, then `extra` (the air base) as the units after them.
pub(super) fn render(
    h: &Header,
    groups: &[GroupOut],
    seats: &[UnitOut],
    extra: &[UnitOut],
) -> String {
    let mut out = String::new();
    let _ = write!(
        out,
        "[Mission]\nTitle={}\nMissionType=1\nMissionDataType=0\nYear={}\nMonth={}\nDay={}\n\
         Hour={}\nMinute={}\nFog=0\nFogRand=0\nClouds={}\nCloudsRand=0\nPrecip={}\n\
         PrecipRand=0\nWindHeading={:.0}\nWindSpeed={:.6}\nWindRand=0\nWeatherRndInterval=5\n\
         SeaType=0\nBriefing={}\n\n",
        clean(&h.title),
        h.year,
        h.month,
        h.day,
        h.hour,
        h.minute,
        h.clouds,
        h.precip,
        h.wind_heading_deg,
        h.wind_speed,
        clean(&h.title),
    );
    for (g, group) in groups.iter().enumerate() {
        let command = group
            .units
            .first()
            .map(|u| clean(&u.name))
            .unwrap_or_default();
        let _ = write!(
            out,
            "[Group {}]\nGroupName={}\nCommandUnitName={command}\nCategory={}\n\
             RandStartRadius=0.000000\nDeleteOnLastWaypoint={}\nEvolveFromEntryDate=false\n\n",
            g + 1,
            clean(&group.name),
            group.category,
            group.leaves,
        );
        for (u, un) in group.units.iter().enumerate() {
            unit(
                &mut out,
                &format!("Group {}.Unit {}", g + 1, u + 1),
                un,
                group.leaves,
            );
        }
    }
    for (n, s) in seats.iter().chain(extra).enumerate() {
        unit(&mut out, &format!("Unit {}", n + 1), s, false);
    }
    out
}
