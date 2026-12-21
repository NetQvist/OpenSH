use super::*;

// ---------------------------------------------------------------------------------------
// Saved careers and the office.

/// The saved careers in the careers folder, newest first (read by the game's
/// [`CareerDesk`](super::super::career_desk::CareerDesk); none without a folder or a desk).
pub fn saved_careers(data: &FrontEndData) -> Vec<SavedCareer> {
    data.careers_dir
        .clone()
        .zip(career_desk(data))
        .map(|(dir, desk)| desk.saved_careers(&dir))
        .unwrap_or_default()
}

/// The career saved at `path`, read by the game's desk.
pub fn read_saved(data: &FrontEndData, path: &Path) -> Option<SavedCareer> {
    career_desk(data)?.saved_career(path)
}

/// Menu strings of the office and the history pages.
pub mod office_strings {
    /// January (the other months follow).
    pub const JANUARY: u32 = 691;
    /// Sunday (the other days follow).
    pub const SUNDAY: u32 = 1400;
    /// Player ranks by level, `from;to` pairs (the first alternative is the rank).
    pub const RANKS: u32 = 170;
    /// Patrol %3d.
    pub const PATROL_ROW: u32 = 95;
    /// Patrol number, dates, locations, submarine, flotilla, emblem.
    pub const PATROL_HEAD: u32 = 140;
    /// Merchants and warships sunk.
    pub const PATROL_SUNK: u32 = 141;
    /// Crew experience, hull integrity, renown per patrol.
    pub const PATROL_TAIL: u32 = 143;
    /// Load Save.
    pub const LOAD: u32 = 1716;
    /// Delete Save.
    pub const DELETE: u32 = 1715;
    /// Are you sure?
    pub const SURE: u32 = 59;
}

/// A patrol of a saved career (display fields).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SavedPatrol {
    /// Number.
    pub number: u32,
    /// Departure (year, month, day).
    pub start: (i32, u32, u32),
    /// Return.
    pub end: (i32, u32, u32),
    /// Patrol grid.
    pub grid: String,
    /// Base.
    pub base: String,
    /// Boat.
    pub boat: String,
    /// Merchants sunk and tonnage.
    pub merchants: (u32, f64),
    /// Warships sunk and tonnage.
    pub warships: (u32, f64),
    /// Warships sunk by class, in the order of the history's "Warship Types Sunk" rows
    /// (`opensh_campaign::career::WARSHIP_TYPE_ROWS`).
    pub warship_types: [u32; 14],
    /// Hull integrity 0..1.
    pub hull: f64,
    /// Renown of the patrol.
    pub renown: f64,
    /// Grid reached, grid patrolled.
    pub objectives: (bool, bool),
}

/// A saved career as the screens show it (read from the save's `[career]`, `[orders]` and
/// `[patrol <n>]` sections).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SavedCareer {
    /// The save file.
    pub path: PathBuf,
    /// Captain.
    pub captain: String,
    /// Player rank level (0 = the first).
    pub rank: usize,
    /// Renown.
    pub renown: f64,
    /// Boat version name.
    pub boat: String,
    /// Menu string of the flotilla.
    pub flotilla_string: u32,
    /// Current date (year, month, day).
    pub date: (i32, u32, u32),
    /// Patrols done.
    pub patrols: Vec<SavedPatrol>,
    /// The next patrol's orders (`None`: the career is over).
    pub next: Option<CareerStart>,
    /// Why the career ended, if it did.
    pub ended: String,
}

impl SavedCareer {
    /// A new career at `start` that is not saved yet (no path): the office shows it, its
    /// wall map opens the first orders, and the game saves it when the patrol starts.
    pub fn new_career(start: CareerStart, captain: String) -> SavedCareer {
        SavedCareer {
            path: PathBuf::new(),
            captain,
            rank: 0,
            renown: start.renown,
            boat: start.boat.clone(),
            flotilla_string: start.flotilla_string,
            date: (start.year, start.month, 1),
            patrols: Vec::new(),
            next: Some(start),
            ended: String::new(),
        }
    }

    /// The save file, if the career has been saved.
    pub fn saved_path(&self) -> Option<&Path> {
        (!self.path.as_os_str().is_empty()).then_some(self.path.as_path())
    }

    /// One line for the list.
    pub fn line(&self, cx: &ScreenCtx<'_>) -> String {
        let (y, m, d) = self.date;
        let mut s = format!(
            "{} - {} - {} - {d:02}/{m:02}/{y} - {:.0}",
            self.captain,
            cx.string(self.flotilla_string),
            self.boat,
            self.renown
        );
        if !self.ended.is_empty() {
            s.push_str(&format!(" ({})", self.ended));
        }
        s
    }
}

/// Day of the week, 0 = Sunday.
pub(super) fn weekday(y: i32, m: u32, d: u32) -> u32 {
    // Sakamoto's method.
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    ((y + y / 4 - y / 100 + y / 400 + T[(m as usize).clamp(1, 12) - 1] + d as i32).rem_euclid(7))
        as u32
}

/// The rank name of a level (menu strings 170.. first alternative).
pub(in crate::screens) fn rank_name(cx: &ScreenCtx<'_>, level: usize) -> String {
    cx.string(office_strings::RANKS + level.min(4) as u32)
}
