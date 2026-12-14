//! The single-mission list of the front end: one entry per mission folder under
//! `data/SingleMissions/<Language>/` (`notes/formats/mis/sections.md`), with the title, start date,
//! briefing and the player's boat read from the `[Mission]` header and the unit with
//! `Commander=1`. Only what the menus show is read here; loading a mission for play is the
//! simulation's job (`opensh_sim::mission`).
//!
//! The observed list shows the folder names (`notes/observed/ui/front-end-menus.md`, "Single
//! Missions screen"), sorted; the briefing sheet shows the `Briefing` text (`|` = line
//! break, `||` = blank line).

use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

/// The folder of the mission files.
pub const SINGLE_MISSIONS: &str = "data/SingleMissions";

/// One single mission.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MissionEntry {
    /// The folder name (the list label).
    pub name: String,
    /// Virtual path of the `.mis` file.
    pub path: String,
    /// `Title`.
    pub title: String,
    /// `Briefing` (`|` breaks lines).
    pub briefing: String,
    /// Start date (year, month, day).
    pub date: (i32, u32, u32),
    /// The player's unit class (`Class` of the unit with `Commander=1`).
    pub player_class: Option<String>,
    /// The year of that unit's `CfgDate` (its class version).
    pub player_year: Option<i32>,
}

/// One row of the single-missions page's boat list: a boat version of `Basic.cfg` in one
/// of the years it has a fit for. The list is every `[SUBMARINE_AMMOn]` section in file
/// order (`Type`, `Version` name the version, `[SUBMARINE<Type>]` `Name<k>` with
/// `Version<k>` its label), each with its `Year<y>` rows; the label is "`Name` (`year`)",
/// as observed ("VIIC (1941)"; `notes/observed/ui/front-end-menus.md`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BoatChoice {
    /// The version's name (`VIIC`, `VIIC/41`).
    pub name: String,
    /// `[SUBMARINE<t>]` type and version.
    pub boat: (usize, usize),
    /// The year of the fit.
    pub year: i32,
}

impl BoatChoice {
    /// The list label: `VIIC (1941)`.
    pub fn label(&self) -> String {
        format!("{} ({})", self.name, self.year)
    }
}

/// The boat list of the data set's `data/Cfg/Basic.cfg` ([`BoatChoice`]); empty without
/// the file.
pub fn list_boats(vfs: &Vfs) -> Vec<BoatChoice> {
    match vfs.read("data/Cfg/Basic.cfg") {
        Ok(bytes) => boats_of(&Ini::parse(&bytes, Comments::Inline)),
        Err(e) => {
            tracing::warn!(%e, "ui: no Basic.cfg; no boat list");
            Vec::new()
        }
    }
}

/// [`list_boats`] of a parsed `Basic.cfg`.
pub fn boats_of(basic: &Ini) -> Vec<BoatChoice> {
    let int = |s: &opensh_formats::ini::Section, k: &str| {
        s.get(k).and_then(|v| v.trim().parse::<i64>().ok())
    };
    let mut out = Vec::new();
    for s in &basic.sections {
        let Some(n) = s.name.trim().strip_prefix("SUBMARINE_AMMO") else {
            continue;
        };
        if n.parse::<u32>().is_err() {
            continue;
        }
        let (Some(t), Some(v)) = (int(s, "Type"), int(s, "Version")) else {
            continue;
        };
        let Some(boat) = basic.section(&format!("SUBMARINE{t}")) else {
            continue;
        };
        let Some(name) = (0..64)
            .take_while(|k| boat.get(&format!("Name{k}")).is_some())
            .find(|k| int(boat, &format!("Version{k}")).unwrap_or(*k as i64) == v)
            .and_then(|k| boat.get(&format!("Name{k}")))
            .map(|n| n.trim().to_string())
        else {
            continue;
        };
        let years = int(s, "NbYears").unwrap_or(0).clamp(0, 64);
        for y in 0..years {
            if let Some(year) = int(s, &format!("Year{y}")) {
                out.push(BoatChoice {
                    name: name.clone(),
                    boat: (t.max(0) as usize, v.max(0) as usize),
                    year: year as i32,
                });
            }
        }
    }
    out
}

/// The row of `boats` a mission starts with: the version the player's class name ends
/// with (`SSTypeVIIC` → `VIIC`, the longest such name; *ours*), in the mission year, else
/// that version's last year before it, else its first (observed: the Barham mission of
/// November 1941, whose boat's `CfgDate` is 1940, starts on "VIIC (1941)").
pub fn default_boat(boats: &[BoatChoice], player_class: &str, year: i32) -> Option<usize> {
    let class = player_class.trim().to_ascii_lowercase();
    let version = boats
        .iter()
        .filter(|b| !b.name.is_empty() && class.ends_with(&b.name.to_ascii_lowercase()))
        .max_by_key(|b| b.name.len())?
        .boat;
    let rows = || {
        boats
            .iter()
            .enumerate()
            .filter(move |(_, b)| b.boat == version)
    };
    rows()
        .filter(|(_, b)| b.year <= year)
        .max_by_key(|(_, b)| b.year)
        .or_else(|| rows().min_by_key(|(_, b)| b.year))
        .map(|(i, _)| i)
}

/// The mission folder name of a menu language code (`en`, `de`, `fr`).
pub fn language_folder(lang: &str) -> &'static str {
    match lang.to_ascii_lowercase().as_str() {
        "de" | "ge" => "German",
        "fr" => "French",
        _ => "English",
    }
}

/// Reads the menu facts of one mission file (`None` without a `[Mission]` section).
pub fn read_entry(name: &str, path: &str, bytes: &[u8]) -> Option<MissionEntry> {
    let ini = Ini::parse(bytes, Comments::LineOnly);
    let m = ini.section("Mission")?;
    let num = |k: &str| m.get_i64(k).unwrap_or(0);
    let player = ini.sections.iter().find(|s| {
        s.name.contains("Unit") && !s.name.contains("Waypoint") && s.get_i64("Commander") == Some(1)
    });
    Some(MissionEntry {
        name: name.to_string(),
        path: path.to_string(),
        title: m.get("Title").unwrap_or("").to_string(),
        briefing: m.get("Briefing").unwrap_or("").to_string(),
        date: (
            num("Year") as i32,
            num("Month").clamp(0, 12) as u32,
            num("Day").clamp(0, 31) as u32,
        ),
        player_class: player.and_then(|p| p.get("Class")).map(str::to_string),
        player_year: player
            .and_then(|p| p.get_i64("CfgDate"))
            .map(|d| (d / 10_000) as i32),
    })
}

/// The single missions of a language (falling back to English when the language has no
/// folder), sorted by name case-insensitively. A folder with several `.mis` files lists
/// the first; unreadable files are skipped (logged).
pub fn list_single_missions(vfs: &Vfs, lang: &str) -> Vec<MissionEntry> {
    let mut folders = [language_folder(lang), "English"].into_iter();
    let files = loop {
        let Some(folder) = folders.next() else {
            return Vec::new();
        };
        let files: Vec<_> = vfs
            .files_in(&format!("{SINGLE_MISSIONS}/{folder}"))
            .into_iter()
            .filter(|e| e.extension() == "mis")
            .collect();
        if !files.is_empty() {
            break files;
        }
    };
    let mut out: Vec<MissionEntry> = Vec::new();
    for e in files {
        // `data/SingleMissions/<Language>/<Mission>/<file>.mis`
        let parts: Vec<&str> = e.path.split('/').collect();
        if parts.len() != 5 {
            continue;
        }
        let name = parts[3];
        if out.iter().any(|m| m.name.eq_ignore_ascii_case(name)) {
            continue;
        }
        match vfs.read(&e.path) {
            Ok(bytes) => {
                if let Some(m) = read_entry(name, &e.path, &bytes) {
                    out.push(m);
                }
            }
            Err(err) => tracing::warn!(path = %e.path, %err, "ui: mission not read"),
        }
    }
    out.sort_by_key(|m| m.name.to_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_header_and_player() {
        let text = "\r\n[Mission]\r\nTitle=Test run\r\nYear=1941\r\nMonth=11\r\nDay=25\r\n\
            Briefing=Somewhere||BRIEFING|Sink it; quickly\r\n\r\n[Unit 1]\r\nClass=SSTypeVIIC\r\n\
            Commander=1\r\nCfgDate=19400701\r\n[Unit 1.Waypoint 1]\r\nCommander=1\r\n";
        let m = read_entry("Test", "data/x.mis", text.as_bytes()).unwrap();
        assert_eq!(m.title, "Test run");
        assert_eq!(m.date, (1941, 11, 25));
        assert_eq!(m.briefing, "Somewhere||BRIEFING|Sink it; quickly");
        assert_eq!(m.player_class.as_deref(), Some("SSTypeVIIC"));
        assert_eq!(m.player_year, Some(1940));
        assert!(read_entry("x", "y", b"[Other]\r\n").is_none());
        assert_eq!(language_folder("de"), "German");
    }

    #[test]
    fn boat_list_and_default() {
        let basic = "[SUBMARINE1]\r\nNbVersion=2\r\nVersion0=0 ; VIIB\r\nName0=VIIB\r\n\
            Version1=1\r\nName1=VIIC\r\nVersion2=2\r\nName2=VIIC/41\r\n\
            [SUBMARINE_AMMO2]; VIIB\r\nType=1\r\nVersion=0\r\nNbYears=1\r\nYear0=1939\r\n\
            [SUBMARINE_AMMO3]; VIIC\r\nType=1\r\nVersion=1\r\nNbYears=2\r\nYear0=1939\r\nYear1=1940\r\n\
            [SUBMARINE_AMMO4]\r\nType=1\r\nVersion=2\r\nNbYears=1\r\nYear0=1942\r\n";
        let boats = boats_of(&Ini::parse(basic.as_bytes(), Comments::Inline));
        let labels: Vec<String> = boats.iter().map(BoatChoice::label).collect();
        assert_eq!(
            labels,
            [
                "VIIB (1939)",
                "VIIC (1939)",
                "VIIC (1940)",
                "VIIC/41 (1942)"
            ]
        );
        assert_eq!(boats[3].boat, (1, 2));
        assert_eq!(default_boat(&boats, "SSTypeVIIC", 1941), Some(2));
        assert_eq!(default_boat(&boats, "SSTypeVIIC", 1930), Some(1));
        assert_eq!(default_boat(&boats, "SSTypeVIIB", 1944), Some(0));
        assert_eq!(default_boat(&boats, "SSTypeXXI", 1944), None);
    }
}
