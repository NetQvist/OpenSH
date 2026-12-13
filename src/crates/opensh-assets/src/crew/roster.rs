//! Crew looks and rosters: the figure sets, a member's look, the roster files.

use super::*;

/// The figure sets of the data (`OFF` and `POS` folders).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FigureSet {
    /// `OFF`: officers (roster `Type` 2).
    Officer,
    /// `POS`: petty officers and sailors (`Type` 0 and 1). *Likely*: the folder prefixes
    /// and the rank list; the data never pairs a `Type` with a folder.
    Sailor,
}

impl FigureSet {
    /// Folder name of the set.
    pub fn folder(self) -> &'static str {
        match self {
            FigureSet::Officer => "OFF",
            FigureSet::Sailor => "POS",
        }
    }
}

/// How a crew member looks (roster indices; resolved against the parts with wrap-around,
/// because some rosters index past the parts the data ships).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CrewLook {
    /// Officer or sailor parts.
    pub set: FigureSet,
    /// `HeadIdx`.
    pub head: u32,
    /// `BodyIdx`.
    pub body: u32,
    /// `BodyTgaIdx`: the body's skin.
    pub skin: u32,
    /// `HasHelmet`: wears the set's headgear.
    pub helmet: bool,
    /// `Grad`: rank grade 0..8 (sailors 0–2, petty officers 3–5, officers 6–8; the rank
    /// patch's cell, `Ranks.ini`).
    pub grade: u8,
    /// `Qualification0` when `NrQual` > 0 (the qualification patch's cell), else `None`.
    pub qualification: Option<u8>,
}

impl CrewLook {
    /// A default look for an empty station: officers with their cap, sailors bare-headed,
    /// the head chosen by `n` (*our choice*, so neighbouring figures differ).
    pub fn default_for(officer: bool, n: u32) -> Self {
        CrewLook {
            set: if officer {
                FigureSet::Officer
            } else {
                FigureSet::Sailor
            },
            head: n,
            body: 0,
            skin: 0,
            helmet: officer,
            grade: if officer { 6 } else { 0 },
            qualification: None,
        }
    }

    /// The default look of an empty station in a crew whose men are `roster`: the look of
    /// the `n`-th man of the same kind (officer or not, wrapping), so the data set's
    /// headgear and skins show; [`CrewLook::default_for`] when the roster has none.
    pub fn default_from(roster: &[RosterMan], officer: bool, n: u32) -> Self {
        let same: Vec<&RosterMan> = roster
            .iter()
            .filter(|m| (m.crew_type == 2) == officer)
            .collect();
        match same.get(n as usize % same.len().max(1)) {
            Some(m) => CrewLook {
                head: n,
                // Not the man's own rank and qualification.
                grade: CrewLook::default_for(officer, n).grade,
                qualification: None,
                ..m.look
            },
            None => CrewLook::default_for(officer, n),
        }
    }

    /// The look of a roster section (`[CREW_MEMBER_n]`).
    pub fn from_section(s: &Section) -> Self {
        let int = |k: &str| s.get_i64(k).unwrap_or(0).clamp(0, 255) as u32;
        CrewLook {
            set: if s.get_i64("Type") == Some(2) {
                FigureSet::Officer
            } else {
                FigureSet::Sailor
            },
            head: int("HeadIdx"),
            body: int("BodyIdx"),
            skin: int("BodyTgaIdx"),
            helmet: s.get_bool("HasHelmet").unwrap_or(false),
            // Missing: the lowest grade of the man's kind.
            grade: s.get_i64("Grad").map_or(
                match s.get_i64("Type") {
                    Some(2) => 6,
                    Some(1) => 3,
                    _ => 0,
                },
                |g| g.clamp(0, 8) as u8,
            ),
            qualification: (s.get_i64("NrQual").unwrap_or(0) > 0)
                .then(|| s.get_i64("Qualification0"))
                .flatten()
                .filter(|q| (0..=8).contains(q))
                .map(|q| q as u8),
        }
    }
}

/// A man of a roster as far as his figure goes.
#[derive(Debug, Clone, PartialEq)]
pub struct RosterMan {
    /// `[CREW_MEMBER_n]`.
    pub slot: u32,
    /// `Type`: 0 sailor, 1 petty officer, 2 officer.
    pub crew_type: u8,
    /// `Index`: the officer's post (5 bridge; 3, 13, 8 command room).
    pub post: i64,
    /// `NrComp`: compartment id (`notes/content/rules/crew.md`), -1 = not aboard.
    pub compartment: i64,
    /// His look.
    pub look: CrewLook,
}

/// The named members of a roster in slot order.
pub fn roster(ini: &Ini) -> Vec<RosterMan> {
    let mut out: Vec<RosterMan> = ini
        .sections
        .iter()
        .filter(|s| !s.get("Name").unwrap_or("").trim().is_empty())
        .filter_map(|s| {
            let slot = s.name.strip_prefix("CREW_MEMBER_")?.parse().ok()?;
            Some(RosterMan {
                slot,
                crew_type: s.get_i64("Type").unwrap_or(0).clamp(0, 2) as u8,
                post: s.get_i64("Index").unwrap_or(0),
                compartment: s.get_i64("NrComp").unwrap_or(-1),
                look: CrewLook::from_section(s),
            })
        })
        .collect();
    out.sort_by_key(|m| m.slot);
    out
}

/// Roster label of an interior boat type folder (`2` → `II`, …), as the roster files name
/// it (`crew_config_<label>_<tier>.cfg`).
pub fn roster_label(boat_type: &str) -> Option<&'static str> {
    Some(match boat_type {
        "2" => "II",
        "7" => "VII",
        "9" => "IX",
        "21" => "XXI",
        _ => return None,
    })
}

/// The roster label of a boat model path (`…/NSS_Uboat7c/…` → `VII`): the type number at
/// the start of the boat folder's name after `NSS_Uboat`. *Our reading* of the folder names;
/// `None` for other units.
pub fn roster_label_of_model(path: &str) -> Option<&'static str> {
    let folder = path.split(['/', '\\']).find_map(|p| {
        p.to_ascii_lowercase()
            .strip_prefix("nss_uboat")
            .map(str::to_owned)
    })?;
    let digits: String = folder.chars().take_while(char::is_ascii_digit).collect();
    roster_label(&digits)
}

/// Path of a roster.
pub fn roster_path(label: &str, tier: u8) -> String {
    format!("data/Cfg/crew_config_{label}_{tier}.cfg")
}

/// Reads a roster through `vfs` (empty when it is missing).
pub fn read_roster(vfs: &Vfs, path: &str) -> Vec<RosterMan> {
    match vfs.read(path) {
        Ok(bytes) => roster(&Ini::parse(&bytes, opensh_formats::ini::Comments::Inline)),
        Err(e) => {
            tracing::debug!("{path}: {e}");
            Vec::new()
        }
    }
}
