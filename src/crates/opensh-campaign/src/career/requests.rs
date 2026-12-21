//! The captain's requests to headquarters and the ends a career can take at sea: asking for
//! a new patrol grid, abandoning (scuttling) the boat (`documentation/campaign/careers/requests-at-sea.md`,
//! "Requests and outcomes at sea"). Surrender is no request: it is how leaving a mission at
//! sea ends while the enemy has the boat detected (`documentation/game/patrols.md`,
//! "Leaving a mission").
//!
//! One mechanism for all sets, switched per set by [`CareerSwitches`]. The packs' the patch settings file
//! (`Val1`..`Val24`, `notes/formats/patch-settings.md`) holds no switch for these (searched), so
//! the switch is the data's own text: a set offers a request or an outcome when its menu
//! strings carry the lines for it (*data*: the grid-change answers 2920–2925 and the
//! abandon lines 2905, 4809 are in OAE and GWX, not stock).
//!
//! A new grid ([`GridChange`]) is taken at a depth-gauge reading of 10 m or less; its
//! checks, its 1-in-4 refusal and the answer at the second full hour are [`GridRules`]
//! (*reference*); the new grid comes from the profile's table ([`GridAreas`]) or the
//! flotilla's patrol pool, and a grant resets both patrol objectives to it
//! ([`reset_objectives`]). Abandoning ship ([`Abandon`]) starts at the next patrol report,
//! the charges go off 10 minutes later and a uniform share of the living crew is lost
//! ([`AbandonRules`], [`men_lost`]; *reference*); the rescue rule is *ours*.

use opensh_sim::crew::Health;

use super::PatrolTracker;
use crate::grid::GridSquare;
use crate::rng::{Purpose, Roll};
use crate::time::CampaignTime;
use crate::world::WorldTexts;

/// Ids of the data's strings for the requests (`data/Menu/<lang>_menu.txt`, *data*).
pub mod text_ids {
    /// Packs: "Request new Orders" (OAE) / "Request new patrol orders" (GWX).
    pub const REQUEST_GRID: u32 = 2919;
    /// Packs: refused, the first grid not patrolled yet.
    pub const GRID_FIRST: u32 = 2920;
    /// Packs: refused, asked already.
    pub const GRID_AGAIN: u32 = 2921;
    /// Packs: refused, stay in the grid.
    pub const GRID_STAY: u32 = 2922;
    /// Packs: a new patrol grid given (the grid as `XXXX`).
    pub const GRID_NEW: u32 = 2923;
    /// Packs: refused, not enough fuel.
    pub const GRID_FUEL: u32 = 2924;
    /// Packs: the request acknowledged, wait.
    pub const GRID_WAIT: u32 = 2925;
    /// Packs: the abandon-boat order (OAE and GWX word it differently); stock: the report-contacts entry.
    pub const ABANDON: u32 = 2905;
    /// Packs: the warning before abandoning; stock: a radio-direction line.
    pub const PREPARE_ABANDON: u32 = 4809;
    /// Packs: the scuttling charges set with ten minutes to leave; stock: the
    /// surrender warning (on leaving a mission detected).
    pub const SCUTTLE: u32 = 566;
    /// Packs: the order to go home.
    pub const RETURN_HOME: u32 = 4837;
    /// OpenSH's own: a grid request needs the boat at the surface (deeper than
    /// [`super::GridRules::max_gauge_m`]).
    pub const OWN_SURFACE_TO_SEND: u32 = 90207;
    /// OpenSH's own: the new grid's objective (the grid).
    pub const OWN_NEW_GRID: u32 = 90208;
}

/// Which requests and outcomes a set offers (from its menu strings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CareerSwitches {
    /// Asking headquarters for a new patrol grid.
    pub grid_change: bool,
    /// Abandoning (scuttling) the boat.
    pub abandon_ship: bool,
    /// Headquarters' replies to sinkings graded by tonnage (`super::hq`).
    pub hq_replies: bool,
}

impl CareerSwitches {
    /// The switches of the set whose strings are `texts`.
    pub fn from_texts(texts: &WorldTexts) -> Self {
        let says = |id: u32, word: &str| {
            texts
                .get(id)
                .is_some_and(|s| s.to_ascii_lowercase().contains(word))
        };
        CareerSwitches {
            grid_change: (text_ids::GRID_FIRST..=text_ids::GRID_WAIT).all(|i| texts.has(i)),
            abandon_ship: says(text_ids::ABANDON, "abandon")
                && says(text_ids::PREPARE_ABANDON, "abandon"),
            hq_replies: texts.has(super::hq::TONNAGE_LINES.start),
        }
    }
}

/// Deepest depth-gauge reading (keel depth, m) at which a grid request is taken
/// (*reference*).
pub const GRID_REQUEST_MAX_GAUGE_M: f64 = 10.0;
/// A grid request needs more than this share of the fuel (*reference*).
pub const GRID_REQUEST_MIN_FUEL: f64 = 0.5;
/// One request in this many that passes the checks is refused (*reference*: 1 in 4).
pub const GRID_REFUSE_ONE_IN: u64 = 4;
/// Headquarters answers when the hour counter reaches the request's hour plus this many
/// hours (*reference*): 61 to 120 minutes after the request.
pub const GRID_REPLY_HOURS: i64 = 2;

/// The new-grid table of a data profile (`[GRID CHANGE] Areas`): rows of grids, the row
/// chosen by the letters of the grid the boat is ordered to.
///
/// The value is rows separated by `|`, each `<keys>: <grids>` with the keys and the grids
/// separated by spaces. A key is the leading letters of a grid name (`AN`, or `A` for every
/// grid starting with A); the longest key that starts the current grid's name chooses the
/// row; `*` is the row of every grid no other key takes. Names are read in capitals (a
/// lower-case entry is the same grid). Rows without keys or grids are left out (logged).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GridAreas {
    rows: Vec<GridArea>,
}

/// One row of [`GridAreas`].
#[derive(Debug, Clone, PartialEq)]
struct GridArea {
    keys: Vec<String>,
    grids: Vec<String>,
}

impl GridAreas {
    /// Parses a profile value (see [`GridAreas`]).
    pub fn parse(text: &str) -> GridAreas {
        let mut rows = Vec::new();
        for (n, row) in text.split('|').enumerate() {
            if row.trim().is_empty() {
                continue;
            }
            let Some((keys, grids)) = row.split_once(':') else {
                tracing::warn!("grid areas: row {n} has no ':' ({row:?}); left out");
                continue;
            };
            let upper = |s: &str| -> Vec<String> {
                s.split_whitespace().map(str::to_ascii_uppercase).collect()
            };
            let (keys, grids) = (upper(keys), upper(grids));
            if keys.is_empty() || grids.is_empty() {
                tracing::warn!("grid areas: row {n} has no keys or no grids ({row:?}); left out");
                continue;
            }
            rows.push(GridArea { keys, grids });
        }
        GridAreas { rows }
    }

    /// No row.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The row of grids for a boat ordered to `current`: the row whose key is the longest
    /// that starts the name, else the `*` row.
    pub fn row(&self, current: &str) -> Option<&[String]> {
        let name = current.trim().to_ascii_uppercase();
        let keyed = self
            .rows
            .iter()
            .flat_map(|r| r.keys.iter().map(move |k| (k, r)))
            .filter(|(k, _)| k.as_str() != "*" && name.starts_with(k.as_str()))
            .max_by_key(|(k, _)| k.len())
            .map(|(_, r)| r);
        keyed
            .or_else(|| self.rows.iter().find(|r| r.keys.iter().any(|k| k == "*")))
            .map(|r| r.grids.as_slice())
    }

    /// The new grid for a boat ordered to `current`, `draw` a random word: the row's entry
    /// at a random start, stepping on while it is the current grid. The entry after the
    /// current one is so twice as likely as each other (*reference*, kept as the design).
    /// `None` without a row or when every entry is the current grid.
    pub fn pick(&self, current: &str, draw: u64) -> Option<String> {
        let row = self.row(current)?;
        let n = row.len() as u64;
        let start = draw % n;
        (0..n)
            .map(|k| &row[((start + k) % n) as usize])
            .find(|g| !g.eq_ignore_ascii_case(current.trim()))
            .cloned()
    }
}

/// The grid-change rules (*reference*; the table from the data profile).
#[derive(Debug, Clone, PartialEq)]
pub struct GridRules {
    /// Deepest depth-gauge reading (m) at which a request is taken.
    pub max_gauge_m: f64,
    /// A request needs more than this share of the fuel.
    pub min_fuel: f64,
    /// One request in this many that passes the checks is refused (0: never).
    pub refuse_one_in: u64,
    /// The answer comes when the hour counter reaches the request's hour plus this.
    pub reply_hours: i64,
    /// The profile's new-grid table (empty: the flotilla's patrol pool alone).
    pub areas: GridAreas,
}

impl Default for GridRules {
    fn default() -> Self {
        GridRules {
            max_gauge_m: GRID_REQUEST_MAX_GAUGE_M,
            min_fuel: GRID_REQUEST_MIN_FUEL,
            refuse_one_in: GRID_REFUSE_ONE_IN,
            reply_hours: GRID_REPLY_HOURS,
            areas: GridAreas::default(),
        }
    }
}

impl GridRules {
    /// When the answer to a request made at `asked` is due: the start of the hour
    /// [`Self::reply_hours`] after the request's hour.
    pub fn answer_due(&self, asked: CampaignTime) -> CampaignTime {
        CampaignTime((asked.0.div_euclid(60) + self.reply_hours) * 60)
    }

    /// The new grid for a boat ordered to `current` (`draw` a random word): from the
    /// profile's table where it has a row, else from `pool` (the flotilla's patrol pool,
    /// given the word).
    pub fn new_grid(
        &self,
        current: &str,
        draw: u64,
        pool: impl FnOnce(u64) -> Option<String>,
    ) -> Option<String> {
        self.areas.pick(current, draw).or_else(|| pool(draw))
    }
}

/// What headquarters answers a grid request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GridReply {
    /// The patrol's request was spent already (2921).
    Again,
    /// The first grid is not patrolled yet (2920).
    FirstGrid,
    /// Not enough fuel (2924).
    Fuel,
    /// Refused: stay in the grid (2922).
    Stay,
    /// A new grid (2923; 2922 when none can be drawn).
    Grant,
}

/// An answer to a grid request still to come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GridAnswer {
    /// When it was asked.
    pub asked: CampaignTime,
    /// When the answer is due ([`GridRules::answer_due`]).
    pub due: CampaignTime,
    /// The answer.
    pub reply: GridReply,
}

/// The answers [`GridChange::update`] gave.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GridNews {
    /// The answer lines, in the order asked.
    pub lines: Vec<String>,
    /// The grid granted by one of them.
    pub granted: Option<String>,
}

/// The grid requests of a patrol: once a patrol a request passes the checks (and is spent,
/// refused or not); every answer comes late ([`GridRules::answer_due`]).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct GridChange {
    /// The patrol's request passed the checks.
    pub spent: bool,
    /// Answers still to come, in the order asked.
    pub pending: Vec<GridAnswer>,
    /// The new grid, when granted.
    pub granted: Option<String>,
}

impl GridChange {
    /// Asks at `t` with the depth gauge at `gauge_m`, `station_done` (the first grid's day
    /// on station) and the fuel share; `seed` rolls the refusal. Deeper than
    /// [`GridRules::max_gauge_m`] (or no reading) nothing is asked and the line is OpenSH's
    /// own [`text_ids::OWN_SURFACE_TO_SEND`]; else the checks run in order (spent already,
    /// the first grid, the fuel), a request that passes them is spent and refused 1 in
    /// [`GridRules::refuse_one_in`], and the line is the acknowledgement (2925): the
    /// answer comes when due ([`Self::update`]).
    #[allow(clippy::too_many_arguments)]
    pub fn request(
        &mut self,
        rules: &GridRules,
        t: CampaignTime,
        gauge_m: f64,
        station_done: bool,
        fuel: f64,
        seed: u64,
        texts: &WorldTexts,
    ) -> String {
        // A NaN reading is no reading: not taken.
        if gauge_m.is_nan() || gauge_m > rules.max_gauge_m {
            return texts.text(text_ids::OWN_SURFACE_TO_SEND);
        }
        let reply = if self.spent {
            GridReply::Again
        } else if !station_done {
            GridReply::FirstGrid
        } else if fuel <= rules.min_fuel {
            GridReply::Fuel
        } else {
            self.spent = true;
            let roll = Roll::new(seed, Purpose::GridRequest, &[t.0 as u64]);
            if rules.refuse_one_in > 0 && roll.u64(0).is_multiple_of(rules.refuse_one_in) {
                GridReply::Stay
            } else {
                GridReply::Grant
            }
        };
        self.pending.push(GridAnswer {
            asked: t,
            due: rules.answer_due(t),
            reply,
        });
        texts.text(text_ids::GRID_WAIT)
    }

    /// The answers due at `t` (any time at or after their hour, so none is lost to a long
    /// step): a grant draws the new grid for a boat ordered to `current`
    /// ([`GridRules::new_grid`], `pool` the flotilla's patrol pool; none drawn: refused).
    pub fn update(
        &mut self,
        rules: &GridRules,
        t: CampaignTime,
        current: &str,
        seed: u64,
        mut pool: impl FnMut(u64) -> Option<String>,
        texts: &WorldTexts,
    ) -> GridNews {
        let mut news = GridNews::default();
        let (due, later): (Vec<GridAnswer>, Vec<GridAnswer>) =
            self.pending.iter().partition(|a| t.0 >= a.due.0);
        self.pending = later;
        for a in due {
            let line = match a.reply {
                GridReply::Again => texts.text(text_ids::GRID_AGAIN),
                GridReply::FirstGrid => texts.text(text_ids::GRID_FIRST),
                GridReply::Fuel => texts.text(text_ids::GRID_FUEL),
                GridReply::Stay => texts.text(text_ids::GRID_STAY),
                GridReply::Grant => {
                    let draw = Roll::new(seed, Purpose::GridRequest, &[a.asked.0 as u64]).u64(1);
                    match rules.new_grid(current, draw, &mut pool) {
                        Some(g) => {
                            let line = texts.text(text_ids::GRID_NEW).replace("XXXX", &g);
                            self.granted = Some(g.clone());
                            news.granted = Some(g);
                            line
                        }
                        None => texts.text(text_ids::GRID_STAY),
                    }
                }
            };
            news.lines.push(line);
        }
        news
    }

    /// No objective of its own: a granted grid becomes the patrol's two objectives
    /// ([`reset_objectives`]), so this is always `None`.
    pub fn objective(&self, _texts: &WorldTexts) -> Option<(String, bool)> {
        None
    }
}

/// Orders the patrol of `tracker` to `grid`: the grid and its square change and both
/// objectives start again (the new grid must be reached and patrolled; the boat is
/// outbound until it is). A patrol back in base is left alone.
pub fn reset_objectives(tracker: &mut PatrolTracker, grid: &str) {
    if tracker.phase == super::PatrolPhase::InBase {
        return;
    }
    tracker.orders.grid = grid.to_string();
    tracker.square = GridSquare::parse(grid);
    tracker.reached = None;
    tracker.station_minutes = 0;
    tracker.station_done = None;
    tracker.phase = super::PatrolPhase::Outbound;
}

/// Puts the granted `grid` back on a tracker made anew from the career (a loaded patrol
/// save holds the progress, not the grid): its grid and square change, the progress stays,
/// except a reach recorded at `t` itself, which the check just made against the old square
/// and is undone. True when the tracker had another grid.
pub fn restore_granted(tracker: &mut PatrolTracker, grid: &str, t: CampaignTime) -> bool {
    if tracker.orders.grid.eq_ignore_ascii_case(grid) || tracker.phase == super::PatrolPhase::InBase
    {
        return false;
    }
    tracker.orders.grid = grid.to_string();
    tracker.square = GridSquare::parse(grid);
    if tracker.reached == Some(t) {
        tracker.reached = None;
        tracker.station_minutes = 0;
        if tracker.phase == super::PatrolPhase::OnStation {
            tracker.phase = super::PatrolPhase::Outbound;
        }
    }
    true
}

/// Minutes between two patrol reports, the first one this long after the departure
/// (*reference* for the gap; the reports' phase from the departure is *ours*).
pub const PATROL_REPORT_GAP_MIN: i64 = 120;
/// Minutes from setting the scuttling charges to the end of the boat (*reference*).
pub const SCUTTLE_MIN: i64 = 10;
/// The lost share of the crew is a whole draw `u` in 0..this over this (*reference*).
pub const CREW_SHARE_STEPS: u64 = 256;

/// The abandon-ship rules (*reference*).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AbandonRules {
    /// Minutes between two patrol reports, counted from the departure.
    pub report_gap_min: i64,
    /// Minutes from setting the charges to the end of the boat.
    pub scuttle_min: i64,
}

impl Default for AbandonRules {
    fn default() -> Self {
        AbandonRules {
            report_gap_min: PATROL_REPORT_GAP_MIN,
            scuttle_min: SCUTTLE_MIN,
        }
    }
}

impl AbandonRules {
    /// The first patrol report at or after `t` of a patrol that left at `departure`.
    pub fn next_report(&self, departure: CampaignTime, t: CampaignTime) -> CampaignTime {
        let gap = self.report_gap_min.max(1);
        let k = (t.0 - departure.0).max(0).div_euclid(gap);
        let slot = departure.0 + k * gap;
        CampaignTime(if slot < t.0 { slot + gap } else { slot })
    }
}

/// What became of an abandoned boat's crew.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AbandonFate {
    /// Picked up by another U-boat; `lost` share of the living men died.
    RescuedByUboat {
        /// Share of the living crew lost.
        lost: f64,
    },
    /// Picked up by the enemy: the career ends; `lost` share of the living men died.
    Captured {
        /// Share of the living crew lost.
        lost: f64,
    },
}

impl AbandonFate {
    /// The share of the living crew lost.
    pub fn lost(self) -> f64 {
        match self {
            AbandonFate::RescuedByUboat { lost } | AbandonFate::Captured { lost } => lost,
        }
    }
}

/// Abandoning the boat during a patrol.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Abandon {
    /// When the order was given (irreversible).
    pub ordered: Option<CampaignTime>,
    /// When the charges were set (the patrol report), and the hull integrity then.
    pub charges: Option<(CampaignTime, f64)>,
    /// The boat is gone.
    pub done: bool,
}

impl Abandon {
    /// Orders the boat abandoned at `t`; the abandon line (empty if the set has none).
    pub fn order(&mut self, t: CampaignTime, texts: &WorldTexts) -> Option<String> {
        if self.ordered.is_some() {
            return None;
        }
        self.ordered = Some(t);
        Some(texts.text(text_ids::ABANDON))
    }

    /// Advances at `t` (the patrol left at `departure`, the hull integrity `hull`): at the
    /// first patrol report at or after the order the charges are set (lines); when they go
    /// off, the crew's fate (rolled from `seed`): the lost share `u / 256` of the living
    /// men, `u` uniform in 0..=255 (*reference*), and a U-boat picks the rest up with a
    /// chance equal to the hull integrity when the charges were set (*ours*), else the
    /// enemy does.
    pub fn update(
        &mut self,
        rules: &AbandonRules,
        t: CampaignTime,
        departure: CampaignTime,
        hull: f64,
        seed: u64,
        texts: &WorldTexts,
    ) -> (Vec<String>, Option<AbandonFate>) {
        let mut lines = Vec::new();
        let Some(ordered) = self.ordered else {
            return (lines, None);
        };
        if self.done {
            return (lines, None);
        }
        let Some((set, hull_then)) = self.charges else {
            let report = rules.next_report(departure, ordered);
            if t.0 >= report.0 {
                self.charges = Some((report, hull.clamp(0.0, 1.0)));
                lines.push(texts.text(text_ids::PREPARE_ABANDON));
                lines.push(texts.text(text_ids::SCUTTLE));
            }
            return (lines, None);
        };
        if t.minutes_since(set) < rules.scuttle_min {
            return (lines, None);
        }
        self.done = true;
        let roll = Roll::new(seed, Purpose::Abandon, &[set.0 as u64]);
        let u = roll.u64(1) % CREW_SHARE_STEPS;
        let lost = u as f64 / CREW_SHARE_STEPS as f64;
        // The better the hull when the charges were set, the likelier a U-boat comes
        // (*ours*: the straight proportion).
        let fate = if roll.unit(0) < hull_then {
            AbandonFate::RescuedByUboat { lost }
        } else {
            AbandonFate::Captured { lost }
        };
        (lines, Some(fate))
    }
}

/// Which of the men (`health`: career id and health) are lost when `share` of the crew
/// dies: the living men only (the dead are never counted), round(living × `share`) of
/// them, chosen with `seed`.
pub fn men_lost(health: &[(u32, Health)], share: f64, seed: u64) -> Vec<u32> {
    let mut left: Vec<u32> = health
        .iter()
        .filter(|(_, h)| *h != Health::Dead)
        .map(|(id, _)| *id)
        .collect();
    let n = ((left.len() as f64) * share.clamp(0.0, 1.0)).round() as usize;
    let roll = Roll::new(seed, Purpose::Abandon, &[u64::MAX]);
    (0..n.min(left.len()))
        .map(|k| left.remove((roll.u64(k as u64) % left.len() as u64) as usize))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::menu::StringTable;

    fn pack() -> WorldTexts {
        WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n2920=First.\r\n2921=Again.\r\n2922=Stay.\r\n\
              2923=Go to grid XXXX.\r\n2924=Fuel.\r\n2925=Wait...\r\n\
              2905=Abandon U-boat!\r\n4809=Prepare to abandon U-boat!\r\n566=Charges set.\r\n",
        ))
    }

    fn at(text: &str) -> CampaignTime {
        CampaignTime::parse(text).unwrap()
    }

    fn never_refused() -> GridRules {
        GridRules {
            refuse_one_in: 0,
            ..GridRules::default()
        }
    }

    #[test]
    fn the_switches_follow_the_strings() {
        let s = CareerSwitches::from_texts(&pack());
        assert!(s.grid_change && s.abandon_ship);
        assert!(!CareerSwitches::from_texts(&WorldTexts::default()).grid_change);
    }

    #[test]
    fn a_request_is_taken_at_ten_metres_on_the_gauge_and_not_deeper() {
        let (texts, r, t) = (pack(), GridRules::default(), at("1942-06-01T12:00"));
        let mut g = GridChange::default();
        assert_eq!(
            g.request(&r, t, 12.0, true, 0.9, 1, &texts),
            "Surface first to send."
        );
        assert_eq!(
            g.request(&r, t, f64::NAN, true, 0.9, 1, &texts),
            "Surface first to send."
        );
        assert!(g.pending.is_empty() && !g.spent, "deeper: nothing asked");
        assert_eq!(g.request(&r, t, 10.0, true, 0.9, 1, &texts), "Wait...");
        assert!(g.spent && g.pending.len() == 1);
    }

    #[test]
    fn the_checks_run_in_order_and_only_a_passing_request_is_spent() {
        let (texts, r, t) = (pack(), never_refused(), at("1942-06-01T12:00"));
        let late = t.plus_minutes(180.0);
        let pool = |_| Some("BE12".to_string());
        let answer = |station: bool, fuel: f64, g: &mut GridChange| {
            assert_eq!(g.request(&r, t, 0.0, station, fuel, 1, &texts), "Wait...");
            g.update(&r, late, "AN47", 1, pool, &texts).lines
        };
        let mut g = GridChange::default();
        // The first grid comes before the fuel; neither spends the request.
        assert_eq!(answer(false, 0.1, &mut g), ["First."]);
        assert_eq!(answer(true, 0.5, &mut g), ["Fuel."]);
        assert!(!g.spent);
        assert_eq!(answer(true, 0.9, &mut g), ["Go to grid BE12."]);
        assert_eq!(g.granted.as_deref(), Some("BE12"));
        // Spent comes first of all.
        assert_eq!(answer(false, 0.1, &mut g), ["Again."]);
    }

    #[test]
    fn a_quarter_is_refused_and_a_refusal_spends_the_request() {
        let (texts, r, t) = (pack(), GridRules::default(), at("1942-06-01T12:00"));
        let mut refused = 0;
        for seed in 0..4000 {
            let mut g = GridChange::default();
            g.request(&r, t, 0.0, true, 0.9, seed, &texts);
            assert!(g.spent);
            if g.pending[0].reply == GridReply::Stay {
                refused += 1;
                let lines = g.update(&r, t.plus_minutes(120.0), "AN47", seed, |_| None, &texts);
                assert_eq!(lines.lines, ["Stay."]);
                g.request(&r, t, 0.0, true, 0.9, seed, &texts);
                assert_eq!(g.pending[0].reply, GridReply::Again);
            }
        }
        assert!((900..1100).contains(&refused), "{refused} of 4000");
    }

    #[test]
    fn every_answer_comes_at_the_second_full_hour_and_is_never_lost() {
        let (texts, r) = (pack(), never_refused());
        for (asked, wait) in [("12:00", 120), ("12:01", 119), ("12:59", 61)] {
            let t = at(&format!("1942-06-01T{asked}"));
            let mut g = GridChange::default();
            g.request(&r, t, 0.0, false, 0.9, 1, &texts);
            assert_eq!(g.pending[0].due.minutes_since(t), wait, "{asked}");
            let early = g.update(
                &r,
                t.plus_minutes(wait as f64 - 1.0),
                "AN47",
                1,
                |_| None,
                &texts,
            );
            assert!(early.lines.is_empty(), "{asked}");
            assert_eq!(
                g.update(&r, t.plus_minutes(wait as f64), "AN47", 1, |_| None, &texts)
                    .lines,
                ["First."]
            );
        }
        // At x1024 a check can land long after the hour, across a month's end: answered then.
        let t = at("1942-06-30T23:30");
        let mut g = GridChange::default();
        g.request(&r, t, 0.0, true, 0.9, 1, &texts);
        assert_eq!(g.pending[0].due, at("1942-07-01T01:00"));
        let jump = at("1942-07-01T01:00").plus_minutes(1024.0 / 60.0 * 7.0);
        let news = g.update(&r, jump, "AN47", 1, |_| Some("CA53".into()), &texts);
        assert_eq!(news.lines, ["Go to grid CA53."]);
        assert_eq!(news.granted.as_deref(), Some("CA53"));
        assert!(g.pending.is_empty());
    }

    #[test]
    fn a_granted_grid_is_saved_and_restored() {
        let (texts, r, t) = (pack(), never_refused(), at("1942-06-01T12:00"));
        let mut g = GridChange::default();
        g.request(&r, t, 0.0, true, 0.9, 1, &texts);
        let saved = opensh_save::to_value(&g);
        let mut back: GridChange = opensh_save::from_value(&saved).unwrap();
        assert_eq!(back, g, "a pending answer survives a load");
        back.update(
            &r,
            t.plus_minutes(120.0),
            "AN47",
            1,
            |_| Some("BE12".into()),
            &texts,
        );
        let again: GridChange = opensh_save::from_value(&opensh_save::to_value(&back)).unwrap();
        assert_eq!(again.granted.as_deref(), Some("BE12"));
        assert!(again.spent, "once a patrol, after a load too");
    }

    const AREAS: &str = "AN AO: AN11 AN22 an33 AN44 | A: AL11 AL22 AL33 AL44 | \
                         *: XX11 XX22 XX33 XX44 | : bad | BB";

    #[test]
    fn the_table_rows_follow_the_grid_letters() {
        let a = GridAreas::parse(AREAS);
        assert_eq!(
            a.row("AN47").unwrap()[2],
            "AN33",
            "a lower-case entry read in capitals"
        );
        assert_eq!(a.row("ao12").unwrap()[0], "AN11");
        assert_eq!(
            a.row("AL50").unwrap()[0],
            "AL11",
            "one letter when no pair matches"
        );
        assert_eq!(a.row("CA53").unwrap()[0], "XX11", "the rest: the * row");
        assert!(GridAreas::parse("AN: AN11").row("CA53").is_none());
        assert!(GridAreas::parse("").is_empty());
        // Without a row, the pool.
        let r = GridRules::default();
        assert_eq!(
            r.new_grid("CA53", 0, |_| Some("BF".into())).as_deref(),
            Some("BF")
        );
        let r = GridRules {
            areas: GridAreas::parse(AREAS),
            ..GridRules::default()
        };
        assert_eq!(r.new_grid("CA53", 0, |_| None).as_deref(), Some("XX11"));
    }

    #[test]
    fn the_pick_favours_the_entry_after_the_current_grid() {
        let a = GridAreas::parse(AREAS);
        let mut counts = std::collections::BTreeMap::new();
        for seed in 0..8000u64 {
            let draw = Roll::new(seed, Purpose::GridRequest, &[7]).u64(1);
            let g = a.pick("AN22", draw).unwrap();
            *counts.entry(g).or_insert(0) += 1;
        }
        assert!(!counts.contains_key("AN22"), "never the current grid");
        let next = counts["AN33"];
        for other in ["AN11", "AN44"] {
            let ratio = f64::from(next) / f64::from(counts[other]);
            assert!((1.8..2.2).contains(&ratio), "{counts:?}");
        }
        assert!(GridAreas::parse("A: AN47 AN47").pick("AN47", 3).is_none());
    }

    #[test]
    fn abandon_starts_at_the_next_report_and_ends_ten_minutes_later_over_midnight() {
        let texts = pack();
        let rules = AbandonRules::default();
        let departure = at("1942-06-01T01:55");
        let mut a = Abandon::default();
        assert!(a.order(at("1942-06-03T22:30"), &texts).is_some());
        assert!(
            a.order(at("1942-06-03T22:31"), &texts).is_none(),
            "irreversible, once"
        );
        // The reports fall at 01:55 + k × 2 h: 21:55, 23:55.
        assert_eq!(
            rules.next_report(departure, at("1942-06-03T22:30")),
            at("1942-06-03T23:55")
        );
        assert_eq!(
            rules.next_report(departure, at("1942-06-03T23:55")),
            at("1942-06-03T23:55")
        );
        let (l, f) = a.update(&rules, at("1942-06-03T23:54"), departure, 0.8, 1, &texts);
        assert!(l.is_empty() && f.is_none(), "not before the report");
        let (l, f) = a.update(&rules, at("1942-06-03T23:55"), departure, 0.8, 1, &texts);
        assert_eq!(l, ["Prepare to abandon U-boat!", "Charges set."]);
        assert!(f.is_none());
        let (_, f) = a.update(&rules, at("1942-06-04T00:04"), departure, 0.8, 1, &texts);
        assert!(f.is_none(), "nine minutes");
        let (_, f) = a.update(&rules, at("1942-06-04T00:05"), departure, 0.8, 1, &texts);
        assert!(f.is_some(), "ten minutes, past midnight");
        assert!(a.done);
        let (l, f) = a.update(&rules, at("1942-06-04T00:06"), departure, 0.8, 1, &texts);
        assert!(l.is_empty() && f.is_none(), "once");
    }

    #[test]
    fn the_lost_share_is_uniform_and_the_rescue_follows_the_hull() {
        let texts = pack();
        let rules = AbandonRules::default();
        let t = at("1942-06-01T00:00");
        let (mut sum, mut low, mut high, mut rescued) = (0.0, 0, 0, 0);
        let n = 4000;
        for seed in 0..n {
            let mut a = Abandon::default();
            a.order(t, &texts);
            a.update(&rules, t, t, 0.25, seed, &texts);
            let (_, f) = a.update(&rules, t.plus_minutes(10.0), t, 1.0, seed, &texts);
            let f = f.unwrap();
            let lost = f.lost();
            assert!((0.0..1.0).contains(&lost) && (lost * 256.0).fract() == 0.0);
            sum += lost;
            low += usize::from(lost < 0.25);
            high += usize::from(lost >= 0.75);
            rescued += usize::from(matches!(f, AbandonFate::RescuedByUboat { .. }));
        }
        let mean = sum / f64::from(n as u32);
        assert!((0.48..0.52).contains(&mean), "{mean}");
        assert!(
            (900..1100).contains(&low) && (900..1100).contains(&high),
            "{low} {high}"
        );
        assert!(
            (900..1100).contains(&rescued),
            "the hull at the charges: {rescued}"
        );
    }

    #[test]
    fn only_living_men_are_lost() {
        let crew: Vec<(u32, Health)> = (0..12)
            .map(|i| (i, if i < 4 { Health::Dead } else { Health::Healthy }))
            .collect();
        // 8 living men × 0.5 = 4, none of them already dead.
        let lost = men_lost(&crew, 0.5, 9);
        assert_eq!(lost.len(), 4);
        assert!(lost.iter().all(|id| *id >= 4));
        assert_eq!(men_lost(&crew, 1.0, 9).len(), 8);
        assert!(men_lost(&crew, 0.0, 9).is_empty());
        // round(8 × 3/256) = 0, round(8 × 16/256) = 1 (0.5 rounds up).
        assert_eq!(men_lost(&crew, 3.0 / 256.0, 9).len(), 0);
        assert_eq!(men_lost(&crew, 16.0 / 256.0, 9).len(), 1);
    }
}
