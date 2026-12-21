//! A patrol: its orders, kills, phases, the tracker that follows it, its record and the
//! renown account; and the mid-patrol save of the tracker.

use opensh_core::coords::{GeoPos, WorldPos};

use super::*;
use crate::flotilla::{Base, year_month_of};
use crate::grid::GridSquare;
use crate::radio::{RadioMessage, RadioSchedule};
use crate::time::CampaignTime;
use crate::world::{WorldTexts, fill};

/// Ids of the data's strings for a patrol's orders (`data/Menu/<lang>_menu.txt`, *data*).
pub mod patrol_ids {
    /// "Reach grid %s": the first objective.
    pub const REACH_GRID: u32 = 4212;
    /// "Patrol grid %s for %d hours": the second objective.
    pub const PATROL_GRID: u32 = 4213;
    /// The orders page's heading (the grid; a leading `|` line break).
    pub const ORDERS: u32 = 4155;
    /// An objective done.
    pub const COMPLETE: u32 = 4221;
    /// An objective not done yet.
    pub const INCOMPLETE: u32 = 4220;
    /// Headquarters' order home once the time on station is done.
    pub const PATROL_DONE: u32 = 4199;
}

/// The orders of a patrol.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PatrolOrders {
    /// Patrol number (1 = the first).
    pub number: u32,
    /// Departure time.
    pub start: CampaignTime,
    /// The patrol grid (`AN47`).
    #[serde(default)]
    pub grid: String,
    /// Menu string of the base.
    #[serde(default)]
    pub base_string: u32,
    /// The base name of the file.
    #[serde(default)]
    pub base_name: String,
    /// Departure point in mission metres (longitude, latitude axes).
    #[serde(default)]
    pub departure: (f64, f64),
    /// Departure heading (degrees).
    #[serde(default)]
    pub heading: f64,
    /// Boat type and version.
    pub boat: (usize, usize),
    /// The boat's version name.
    pub boat_name: String,
    /// Hours to patrol the grid.
    #[serde(default)]
    pub station_hours: u32,
}

impl PatrolOrders {
    /// The departure point.
    pub fn departure_geo(&self) -> GeoPos {
        WorldPos::from_mission(self.departure.0, self.departure.1, 0.0).to_geo()
    }

    /// The boat's unit class.
    pub fn class(&self) -> String {
        class_of(&self.boat_name)
    }

    /// The grid square (`None` for a grid the table cannot place).
    pub fn square(&self) -> Option<GridSquare> {
        GridSquare::parse(&self.grid)
    }
}

/// What a ship sunk counts as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KillKind {
    /// Merchant.
    #[default]
    Merchant,
    /// Warship.
    Warship,
    /// Submarine.
    Submarine,
    /// Anything else.
    Other,
}

/// The side of a kill, as the renown multipliers use it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KillSide {
    /// Neutral.
    Neutral,
    /// The enemy ("allied").
    #[default]
    Allied,
    /// Own side.
    Axis,
}

/// A ship sunk on a patrol.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Kill {
    /// Class name.
    pub class: String,
    /// Ship name.
    pub name: String,
    /// What it was.
    pub kind: KillKind,
    /// Side.
    pub side: KillSide,
    /// Tonnage (the unit cfg's `Displacement`).
    pub tonnage: f64,
    /// The unit cfg's `RenownAwarded`.
    pub renown_awarded: f64,
    /// When.
    pub time: CampaignTime,
    /// The class's `UnitType` (the unit cfg's `[Unit]`; warships 0..13), when it was known as
    /// the kill was booked: the history's warship classes count by it
    /// ([`PatrolRecord::warship_types`]). An imported kill has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_type: Option<i32>,
}

/// The `UnitType`s of the warship classes in the order of the patrol history's "Warship Types
/// Sunk" rows (the menu template 141: battleship, battlecruiser, fleet carrier, escort
/// carrier, heavy cruiser, light cruiser, auxiliary cruiser, destroyer, destroyer escort,
/// frigate, minelayer, minesweeper, corvette, patrol craft; *ours*: matched by the rows'
/// names against the roster's `[ClassNames] Type<n>` names, the same order in every set).
pub const WARSHIP_TYPE_ROWS: [i32; 14] = [11, 10, 9, 8, 7, 6, 13, 4, 3, 2, 12, 5, 1, 0];

/// An aircraft the player's boat shot down: it is paid like a ship, its own `RenownAwarded`
/// times its side's `[RENOWN]` factor (twoteam/behaviour_spec_two_team.md 4.22 (A for the rule,
/// D for the values)); it adds no tonnage and is not listed among the ships.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AircraftKill {
    /// Side.
    pub side: KillSide,
    /// The unit cfg's `RenownAwarded`.
    pub renown_awarded: f64,
}

impl AircraftKill {
    /// Renown for the kill: `RenownAwarded` x the side multiplier.
    pub fn renown(&self, rules: &CareerRules) -> f64 {
        let i = match self.side {
            KillSide::Neutral => 0,
            KillSide::Allied => 1,
            KillSide::Axis => 2,
        };
        self.renown_awarded * rules.side_multiplier[i]
    }
}

/// Share of the displacement that bounds a merchant's extra logged tonnage (twoteam/
/// behaviour_spec_two_team.md 4.8 (A)).
pub const LOGGED_TONNAGE_RANGE: f64 = 0.05;
/// Share of the range added to the name's character sum before it is folded (4.8 (A)).
pub const LOGGED_TONNAGE_OFFSET: f64 = 0.71;

/// The tonnage the log books for the sinking of the ship `ship` (its mission name) of
/// `displacement` tons: a warship exactly its displacement; a merchant (`UnitType` 100 to
/// 104) the displacement in whole tons plus a share worked out from its name, the same
/// name always giving the same tonnage (twoteam/behaviour_spec_two_team.md 4.8 (A)): the
/// range is 5 % of the displacement rounded down to whole tons (a 5 000 t class has 250 steps,
/// 0 to 249 t; under 20 t there is no share); every character of the name counts by its
/// character code (digits, spaces and punctuation too, case matters; a character of the
/// upper half of the 8-bit set counts negative, its code less 256, A?); 71 % of the range
/// (rounded down) is added and the share is the remainder of the total divided by the
/// range.
pub fn logged_tonnage(ship: &str, displacement: f64, merchant: bool) -> f64 {
    if !merchant {
        return displacement;
    }
    let tons = displacement.round();
    let range = (tons * LOGGED_TONNAGE_RANGE).floor() as i64;
    if range <= 0 {
        return tons;
    }
    let code = |c: char| -> i64 {
        let c = c as u32;
        match c {
            0..=127 => i64::from(c),
            128..=255 => i64::from(c) - 256,
            _ => i64::from((c & 0xFF) as u8 as i8),
        }
    };
    let sum: i64 = ship.chars().map(code).sum();
    let offset = (range as f64 * LOGGED_TONNAGE_OFFSET).floor() as i64;
    tons + (sum + offset).rem_euclid(range) as f64
}

impl Kill {
    /// Renown for the kill: `RenownAwarded` × the side multiplier (the own side's is
    /// negative). `WrongShipSunk` has no effect (twoteam/behaviour_spec_two_team.md 4.2
    /// (D/A)).
    pub fn renown(&self, rules: &CareerRules) -> f64 {
        let i = match self.side {
            KillSide::Neutral => 0,
            KillSide::Allied => 1,
            KillSide::Axis => 2,
        };
        self.renown_awarded * rules.side_multiplier[i]
    }

    /// A ship the captain should not have sunk: one of his own side.
    pub fn wrong(&self) -> bool {
        self.side == KillSide::Axis
    }

    /// The kill counts as a ship sunk and in the logged tonnage: a merchant or a warship. A
    /// submarine or any other kill pays its renown but stays out of the ship counts, the
    /// tonnage (so out of crew experience and the tonnage awards) and the completed-patrol
    /// test.
    pub fn counted(&self) -> bool {
        matches!(self.kind, KillKind::Merchant | KillKind::Warship)
    }
}

/// Phase of a patrol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum PatrolPhase {
    /// On the way to the grid.
    #[default]
    Outbound,
    /// Arrived; time on station runs while in the grid.
    OnStation,
    /// Ordered home.
    Returning,
    /// Back in base: the patrol is over.
    InBase,
}

/// Something that happened on a patrol.
#[derive(Debug, Clone, PartialEq)]
pub enum PatrolEvent {
    /// Arrived in the patrol grid.
    ReachedGrid(String),
    /// The time on station is done (the grid); headquarters orders the boat home (the
    /// game logs [`patrol_ids::PATROL_DONE`]).
    StationComplete(String),
    /// A headquarters radio message.
    Radio(RadioMessage),
    /// Entered the base: the patrol is over.
    EnteredBase,
    /// The flotilla moved while the boat was at sea: the orders name its new base (no
    /// message to the boat: the campaign's own radio messages announce the move).
    SentHome(String),
}

/// A patrol in progress: the orders, the objectives and their progress, the ships sunk.
#[derive(Debug, Clone)]
pub struct PatrolTracker {
    /// The orders.
    pub orders: PatrolOrders,
    /// The grid square, if it can be placed.
    pub square: Option<GridSquare>,
    /// Phase.
    pub phase: PatrolPhase,
    /// When the grid was reached.
    pub reached: Option<CampaignTime>,
    /// Minutes spent in the grid so far.
    pub station_minutes: i64,
    /// When the time on station was done.
    pub station_done: Option<CampaignTime>,
    /// The boat has been away from the base.
    pub left_base: bool,
    /// Ships sunk.
    pub kills: Vec<Kill>,
    /// Aircraft shot down (they count for `CompletedPatrol`, crew experience and, by
    /// [`PatrolTracker::aircraft_awards`], renown).
    pub aircraft_kills: u32,
    /// The aircraft shot down with what each pays (4.22; a patrol saved before the key
    /// existed has none, its aircraft pay nothing).
    pub aircraft_awards: Vec<AircraftKill>,
    /// Radio messages received (time, sender, text), including headquarters' orders.
    pub radio_log: Vec<(CampaignTime, String)>,
    /// When the patrol ended.
    pub ended: Option<CampaignTime>,
    /// The flotilla's bases by date ([`PatrolTracker::with_bases`]): a boat at sea when its
    /// flotilla moves is sent home to the new base. Empty: the orders' base.
    pub bases: Vec<Base>,
    /// The patrol ends by itself when the boat comes surfaced within [`BASE_RADIUS_M`] of
    /// its base's departure point after being twice as far away (*ours*). Off by default:
    /// ending is the player's choice on the return-to-base page, offered with any friendly
    /// base within 25 km (twoteam/behaviour_spec_two_team.md 4.4 (A); the game's docking
    /// prompt, `PatrolRequest::EndAtPort`).
    pub arrival_ends: bool,
    /// The orders' base before the flotilla moved (its departure point): coming home there
    /// ends the patrol too (the observer, 2026-12-14: the player may return to the old or
    /// the new base).
    pub old_base: Option<(f64, f64)>,
    /// The boat's equipment still damaged at the end (the data slot names of its
    /// `[SUBMARINE<n>]` table, `DeckGun`, `Radar`, ...): each adds its yard days to the stay
    /// in base (`CareerData::equipment_yard_days`). The game sets it as the patrol ends.
    pub damaged: Vec<String>,
    last: Option<CampaignTime>,
    was_inside: bool,
    radio: RadioSchedule,
}

impl PatrolTracker {
    /// A patrol under `orders`, receiving the messages of `radio`.
    pub fn new(orders: PatrolOrders, radio: RadioSchedule) -> Self {
        PatrolTracker {
            square: orders.square(),
            orders,
            phase: PatrolPhase::Outbound,
            reached: None,
            station_minutes: 0,
            station_done: None,
            left_base: false,
            kills: Vec::new(),
            aircraft_kills: 0,
            aircraft_awards: Vec::new(),
            radio_log: Vec::new(),
            ended: None,
            bases: Vec::new(),
            arrival_ends: false,
            old_base: None,
            damaged: Vec::new(),
            last: None,
            was_inside: false,
            radio,
        }
    }

    /// The flotilla's bases by date, for the way home.
    pub fn with_bases(mut self, bases: Vec<Base>) -> Self {
        self.bases = bases;
        self
    }

    /// Sends the boat home to the flotilla's base at `now` when it is another one than the
    /// orders' base (the flotilla moved while the boat was at sea): the orders' base and
    /// departure point change; the old base still ends the patrol. No message of our own:
    /// the campaign's radio messages announce new bases (the observer, 2026-12-14: no personal
    /// "flotilla moved" message; the player may return to the old or the new base).
    fn follow_base(&mut self, now: CampaignTime, out: &mut Vec<PatrolEvent>) {
        let ym = year_month_of(now);
        let Some(b) = self.bases.iter().find(|b| b.from <= ym && ym <= b.to) else {
            return;
        };
        if b.name == self.orders.base_name {
            return;
        }
        let o = &mut self.orders;
        self.old_base.get_or_insert(o.departure);
        o.base_name = b.name.clone();
        o.base_string = b.string;
        o.departure = b.departure;
        o.heading = b.heading;
        out.push(PatrolEvent::SentHome(b.name.clone()));
    }

    /// The objective lines and whether each is done: reach the grid, patrol it (the
    /// set's lines [`patrol_ids::REACH_GRID`] and [`patrol_ids::PATROL_GRID`]).
    pub fn objectives(&self, texts: &WorldTexts) -> [(String, bool); 2] {
        let grid = self.orders.grid.clone();
        [
            (
                fill(
                    &texts.text(patrol_ids::REACH_GRID),
                    std::slice::from_ref(&grid),
                ),
                self.reached.is_some(),
            ),
            (
                fill(
                    &texts.text(patrol_ids::PATROL_GRID),
                    &[grid, self.orders.station_hours.to_string()],
                ),
                self.station_done.is_some(),
            ),
        ]
    }

    /// Advances the patrol to `now` with the boat at `pos` (`surfaced`; `can_listen` for
    /// the radio: surfaced or at periscope depth).
    pub fn update(
        &mut self,
        now: CampaignTime,
        pos: GeoPos,
        surfaced: bool,
        can_listen: bool,
    ) -> Vec<PatrolEvent> {
        let mut out = Vec::new();
        if self.phase == PatrolPhase::InBase {
            return out;
        }
        let dt = self.last.map_or(0, |l| now.minutes_since(l).max(0));
        self.last = Some(now);
        let inside = self.square.as_ref().is_some_and(|s| s.contains(pos));
        if inside && self.reached.is_none() {
            self.reached = Some(now);
            self.phase = PatrolPhase::OnStation;
            out.push(PatrolEvent::ReachedGrid(self.orders.grid.clone()));
        }
        if inside && self.was_inside && self.station_done.is_none() {
            self.station_minutes += dt;
            if self.station_minutes >= i64::from(self.orders.station_hours) * 60 {
                self.station_done = Some(now);
                self.phase = PatrolPhase::Returning;
                out.push(PatrolEvent::StationComplete(self.orders.grid.clone()));
            }
        }
        self.was_inside = inside;
        for m in self.radio.receive(now, can_listen) {
            let line = match &m.sender {
                Some(s) => format!("{s}: {}", m.text.replace('\n', " / ")),
                None => m.text.replace('\n', " / "),
            };
            self.radio_log.push((now, line));
            out.push(PatrolEvent::Radio(m));
        }
        if self.left_base {
            self.follow_base(now, &mut out);
        }
        let base = WorldPos::from_geo(self.orders.departure_geo());
        let here = WorldPos::from_geo(pos);
        let d = here.horizontal_distance(base);
        if d > 2.0 * BASE_RADIUS_M {
            self.left_base = true;
        }
        let at_old = self.old_base.is_some_and(|(x, y)| {
            here.horizontal_distance(WorldPos::from_mission(x, y, 0.0)) <= BASE_RADIUS_M
        });
        if self.arrival_ends && self.left_base && surfaced && (d <= BASE_RADIUS_M || at_old) {
            self.phase = PatrolPhase::InBase;
            self.ended = Some(now);
            out.push(PatrolEvent::EnteredBase);
        }
        out
    }

    /// Records a ship sunk.
    pub fn add_kill(&mut self, kill: Kill) {
        self.kills.push(kill);
    }

    /// Records an aircraft shot down (4.22).
    pub fn add_aircraft(&mut self, kill: AircraftKill) {
        self.aircraft_kills += 1;
        self.aircraft_awards.push(kill);
    }
}

/// One patrol of the history.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PatrolRecord {
    /// Patrol number.
    pub number: u32,
    /// Departure.
    pub start: CampaignTime,
    /// Return.
    pub end: CampaignTime,
    /// The patrol grid.
    pub grid: String,
    /// Base name.
    pub base: String,
    /// The boat's version name.
    pub boat: String,
    /// Grid reached, grid patrolled.
    pub objectives: (bool, bool),
    /// Ships sunk.
    pub kills: Vec<Kill>,
    /// Renown earned.
    pub renown: f64,
    /// Hull integrity at the end, 0..1.
    pub hull: f64,
    /// Men killed on the patrol (officers, petty officers and seamen; the wounded are not
    /// counted): the further awards' "no man lost" (`awards`).
    pub deaths: u32,
    /// The patrol counted as completed: ended normally, the boat afloat, with a friendly
    /// base within about 25 km (the end page offers "Dock at"); tonnage, hull and losses
    /// play no part, and a patrol that loses the boat or ends the career is never completed
    /// (twoteam/behaviour_spec_two_team.md 4.10 (A)).
    pub completed: bool,
}

/// The renown of a patrol, item by item (the observer, 2026-12-13: sunk tonnage, warship
/// bonuses, orders carried out, losses with their deductions, from the data's rules).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RenownAccount {
    /// Merchants sunk: count, tonnage, renown (`RenownAwarded` × `ALLIED`/`NEUTRAL`).
    pub merchants: (usize, f64, f64),
    /// Warships sunk: count, tonnage, renown (their larger `RenownAwarded` is the data's
    /// warship bonus).
    pub warships: (usize, f64, f64),
    /// Submarines sunk: count and renown; no tonnage, no ship count ([`Kill::counted`]).
    pub submarines: (usize, f64),
    /// Anything else sunk: count and renown; no tonnage, no ship count.
    pub other: (usize, f64),
    /// Own-side ships sunk: count and the deduction (the `AXIS` multiplier), already in the
    /// lines above.
    pub wrong: (usize, f64),
    /// Aircraft shot down: count and renown (4.22: paid like a ship, by its own
    /// `RenownAwarded` and the side's factor; see [`RenownAccount::with_aircraft`]).
    pub aircraft: (usize, f64),
    /// Orders carried out: `RenownReachGridObjCompleted` + `RenownPatrolGridObjCompleted`.
    pub orders: f64,
    /// `CompletedPatrol`: only for a boat docked at the end with at least one merchant,
    /// warship or aircraft sunk (twoteam/behaviour_spec_two_team.md 4.3 (D/A)); a submarine
    /// or another kill alone does not qualify.
    pub completed: f64,
    /// The sum.
    pub total: f64,
    /// The sum of the positive items only (a kill of an own-side ship, a negative item,
    /// does not lower it): the captain's decorations count it (4.10 (A)).
    pub positive: f64,
}

impl RenownAccount {
    /// The account with every line paid at `scale` of its value (the realism share,
    /// [`CareerRules::realism_scale`]).
    pub fn scaled(mut self, scale: f64) -> Self {
        for line in [&mut self.merchants, &mut self.warships] {
            line.2 *= scale;
        }
        for line in [&mut self.submarines, &mut self.other, &mut self.aircraft] {
            line.1 *= scale;
        }
        self.wrong.1 *= scale;
        self.orders *= scale;
        self.completed *= scale;
        self.total *= scale;
        self.positive *= scale;
        self
    }

    /// The account of a patrol with these kills (and `aircraft` aircraft shot down) and
    /// objectives (`lost`: the boat did not come home, so was not docked at the end).
    pub fn of(
        rules: &CareerRules,
        kills: &[Kill],
        aircraft: u32,
        objectives: (bool, bool),
        lost: bool,
    ) -> Self {
        let mut a = RenownAccount::default();
        for k in kills {
            let r = k.renown(rules);
            // Merchants and warships count with their tonnage; the rest pay renown only.
            let (ship, uncounted) = match k.kind {
                KillKind::Merchant => (Some(&mut a.merchants), None),
                KillKind::Warship => (Some(&mut a.warships), None),
                KillKind::Submarine => (None, Some(&mut a.submarines)),
                KillKind::Other => (None, Some(&mut a.other)),
            };
            if let Some(line) = ship {
                *line = (line.0 + 1, line.1 + k.tonnage, line.2 + r);
            }
            if let Some(line) = uncounted {
                *line = (line.0 + 1, line.1 + r);
            }
            a.positive += r.max(0.0);
            if k.wrong() {
                a.wrong.0 += 1;
                a.wrong.1 += r;
            }
        }
        if objectives.0 {
            a.orders += rules.reach_grid;
        }
        if objectives.1 {
            a.orders += rules.patrol_grid;
        }
        if !lost && (a.merchants.0 + a.warships.0 > 0 || aircraft > 0) {
            a.completed = rules.completed_patrol;
        }
        a.positive += (a.orders + a.completed).max(0.0);
        a.total =
            a.merchants.2 + a.warships.2 + a.submarines.1 + a.other.1 + a.orders + a.completed;
        a
    }

    /// The account with the aircraft shot down paid in (twoteam/behaviour_spec_two_team.md
    /// 4.22): each its `RenownAwarded` times the side's factor; a positive payment counts
    /// towards the positive items (the decorations' score, 4.10) like a ship's.
    pub fn with_aircraft(mut self, rules: &CareerRules, aircraft: &[AircraftKill]) -> Self {
        for k in aircraft {
            let r = k.renown(rules);
            self.aircraft.0 += 1;
            self.aircraft.1 += r;
            self.positive += r.max(0.0);
        }
        self.total += self.aircraft.1;
        self
    }
}

impl PatrolRecord {
    /// Merchants sunk and their tonnage.
    pub fn merchants(&self) -> (usize, f64) {
        self.sum(|k| k.kind == KillKind::Merchant)
    }

    /// Warships sunk and their tonnage (submarines are not among them, [`Kill::counted`]).
    pub fn warships(&self) -> (usize, f64) {
        self.sum(|k| k.kind == KillKind::Warship)
    }

    /// Ships sunk and their logged tonnage: merchants and warships ([`Kill::counted`]).
    pub fn counted(&self) -> (usize, f64) {
        self.sum(Kill::counted)
    }

    /// The warships sunk by class, in the history's row order ([`WARSHIP_TYPE_ROWS`]): each
    /// kill counts in the row of its class's `UnitType`; a kill without one (imported) counts
    /// in none.
    pub fn warship_types(&self) -> [u32; 14] {
        let mut rows = [0u32; 14];
        for t in self.kills.iter().filter_map(|k| k.unit_type) {
            if let Some(i) = WARSHIP_TYPE_ROWS.iter().position(|&r| r == t) {
                rows[i] += 1;
            }
        }
        rows
    }

    fn sum(&self, pick: impl Fn(&Kill) -> bool) -> (usize, f64) {
        self.kills
            .iter()
            .filter(|k| pick(k))
            .fold((0, 0.0), |(n, t), k| (n + 1, t + k.tonnage))
    }

    /// The report text (one item per line).
    pub fn report(&self) -> String {
        let (mn, mt) = self.merchants();
        let (wn, wt) = self.warships();
        let mark = |b: bool| if b { "Complete" } else { "Incomplete" };
        let mut s = format!(
            "Patrol {}\nDeparture: {}\nReturn: {}\nBase: {}\nSubmarine: {}\n\
             Reach grid {}: {}\nPatrol grid {}: {}\n\
             Merchants sunk: {mn} ({mt:.0} t)\nWarships sunk: {wn} ({wt:.0} t)\n",
            self.number,
            self.start,
            self.end,
            self.base,
            self.boat,
            self.grid,
            mark(self.objectives.0),
            self.grid,
            mark(self.objectives.1),
        );
        for k in &self.kills {
            s.push_str(&format!("  {} ({}), {:.0} t\n", k.name, k.class, k.tonnage));
        }
        s.push_str(&format!(
            "Hull integrity: {:.0} %\nRenown (per patrol): {:.2}",
            self.hull * 100.0,
            self.renown
        ));
        s
    }
}

/// A running patrol in a mid-patrol save (`documentation/saves.md`, "Patrol saves"): the
/// progress, the kills, the radio log and the messages still to come (by table index), and
/// the orders' base where the flotilla moved. The orders, the grid, the flotilla's bases
/// and the radio table are rebuilt from the career.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SavedPatrol {
    phase: PatrolPhase,
    reached: Option<CampaignTime>,
    station_minutes: i64,
    station_done: Option<CampaignTime>,
    left_base: bool,
    kills: Vec<Kill>,
    aircraft_kills: u32,
    aircraft_awards: Vec<AircraftKill>,
    radio_log: Vec<(CampaignTime, String)>,
    ended: Option<CampaignTime>,
    last: Option<CampaignTime>,
    was_inside: bool,
    old_base: Option<(f64, f64)>,
    base_name: String,
    base_string: u32,
    base_departure: (f64, f64),
    base_heading: f64,
    radio_pending: Vec<usize>,
}

impl PatrolTracker {
    /// The running patrol's part of a patrol save.
    pub fn saved(&self) -> SavedPatrol {
        let o = &self.orders;
        SavedPatrol {
            phase: self.phase,
            reached: self.reached,
            station_minutes: self.station_minutes,
            station_done: self.station_done,
            left_base: self.left_base,
            kills: self.kills.clone(),
            aircraft_kills: self.aircraft_kills,
            aircraft_awards: self.aircraft_awards.clone(),
            radio_log: self.radio_log.clone(),
            ended: self.ended,
            last: self.last,
            was_inside: self.was_inside,
            old_base: self.old_base,
            base_name: o.base_name.clone(),
            base_string: o.base_string,
            base_departure: o.departure,
            base_heading: o.heading,
            radio_pending: self.radio.pending_indices(),
        }
    }

    /// Writes a saved patrol into the tracker rebuilt from the career.
    pub fn load_saved(&mut self, s: SavedPatrol) {
        self.phase = s.phase;
        self.reached = s.reached;
        self.station_minutes = s.station_minutes;
        self.station_done = s.station_done;
        self.left_base = s.left_base;
        self.kills = s.kills;
        self.aircraft_kills = s.aircraft_kills;
        self.aircraft_awards = s.aircraft_awards;
        self.radio_log = s.radio_log;
        self.ended = s.ended;
        self.last = s.last;
        self.was_inside = s.was_inside;
        self.old_base = s.old_base;
        let o = &mut self.orders;
        o.base_name = s.base_name;
        o.base_string = s.base_string;
        o.departure = s.base_departure;
        o.heading = s.base_heading;
        self.radio.keep_indices(&s.radio_pending);
    }
}
