//! A career (`documentation/campaign/careers.md`, "Career patrols"): the state between patrols
//! (date, flotilla, boat, crew, renown, patrol history, the next orders), the patrol cycle
//! (orders to a grid, arrival, time on station, the order to return, entering the base)
//! and what happens in base (report, renown, refit and re-arm, the next orders).
//!
//! Rules come from the data where it has them: `Flotilla.cfg` (bases, boats by date,
//! patrol pools, torpedo supply; [`crate::flotilla`]) and `Basic.cfg` (`[RENOWN]` rewards
//! and side multipliers, `[PLAYER_RENOWN]` rank levels, `[TIME]` days in base,
//! `[SUBMARINE<n>]` boat names, crew complement and days in base, `[SUBMARINE_AMMO<n>]` the
//! default torpedo load by year; `notes/content/rules/career.md`, `notes/content/rules/boats.md`).
//! Observed: the objectives "Reach grid" and "Patrol grid for 24 hours"
//! (`notes/observed/ui/stations.md`); the patrol starts in harbour, at a quay of the base
//! (`notes/observed/career/career.md`: [`Berth`], the land layer's naval base unit). *Ours*: how close to the base ends a patrol, that time
//! on station adds up while inside the grid, the hour of departure.

pub mod hq;
pub mod requests;

use opensh_core::coords::{GeoPos, WorldPos};
use opensh_formats::ini::{Comments, Ini, Section};
use opensh_vfs::Vfs;

use crate::awards::{Aces, Decoration, medal_scores};
use crate::barracks::{Barracks, BarracksRules, Rosters};
use crate::flotilla::{Base, Flotilla, FlotillaTable, year_month, year_month_of};
use crate::grid::GridSquare;
use crate::radio::{RadioMessage, RadioSchedule};
use crate::refit::{BoatFit, Catalogue, departure_after_refits};
use crate::time::{CampaignTime, MINUTES_PER_DAY};

/// Virtual path of the career rules.
pub const BASIC_CFG: &str = "data/Cfg/Basic.cfg";
/// Hours on station of the patrol objective (observed "Patrol grid AN47 for 24 hours").
pub const STATION_HOURS: u32 = 24;
/// A patrol ends when the boat comes within this distance of its base's departure point,
/// surfaced, after it has been farther than twice the distance (map metres; *ours*).
pub const BASE_RADIUS_M: f64 = 8_000.0;
/// The minute of the day (0..1440) patrol `number` leaves the base: a seeded dice roll of
/// hour and minute, any time of day or night (the owner, 2026-12-12, from play; no other
/// rule). Deterministic in the career seed and the patrol number.
pub fn departure_minute(seed: u64, number: u32) -> i64 {
    let mut z = seed ^ u64::from(number).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z % MINUTES_PER_DAY as u64) as i64
}
/// The war ends in May 1945 whatever the start (`notes/manual/career.md`).
pub const WAR_END: (i32, u32, u32) = (1945, 5, 8);
/// Torpedo designations by `[TORPEDO_TYPE<n>]` index (the file's section comments).
pub const TORPEDO_NAMES: [&str; 11] = [
    "T I (G7a)",
    "T I FaT I",
    "T II (G7e)",
    "T III (G7e)",
    "T III FaT II",
    "T IV (G7es)",
    "T V (G7es)",
    "T I LuT I",
    "T III LuT II",
    "T XI (G7es)",
    "type 10",
];

/// The torpedo name of a type index.
pub fn torpedo_name(t: usize) -> String {
    TORPEDO_NAMES
        .get(t)
        .map_or_else(|| format!("type {t}"), |s| (*s).to_string())
}

/// Crew counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CrewCount {
    /// Officers.
    pub officers: u32,
    /// Petty officers.
    pub petty: u32,
    /// Seamen.
    pub seamen: u32,
}

/// A boat type of `Basic.cfg` `[SUBMARINE<n>]`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoatType {
    /// Version names (`IIA`, `IID`).
    pub versions: Vec<String>,
    /// Maximum crew.
    pub crew_max: CrewCount,
    /// Days in base between patrols.
    pub days_in_base: Option<u32>,
}

/// The default torpedo load of one boat version by year (`[SUBMARINE_AMMO<n>]`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DefaultLoad {
    /// Boat type and version.
    pub boat: (usize, usize),
    /// (year, torpedo type index of every tube and internal reload).
    pub years: Vec<(i32, Vec<usize>)>,
}

/// The career rules of `Basic.cfg`.
#[derive(Debug, Clone, PartialEq)]
pub struct CareerRules {
    /// `[RENOWN] RenownReachGridObjCompleted`.
    pub reach_grid: f64,
    /// `[RENOWN] RenownPatrolGridObjCompleted`.
    pub patrol_grid: f64,
    /// `[RENOWN] CompletedPatrol`.
    pub completed_patrol: f64,
    /// Kill multipliers by side: neutral, allied (the enemy), axis (own side).
    pub side_multiplier: [f64; 3],
    /// `[RENOWN] WrongShipSunk`: flat deduction per own-side ship sunk (*ours*: the
    /// trigger; the data names no case).
    pub wrong_ship: f64,
    /// `[RENOWN] EndCampaign`: the career ends at or below this renown.
    pub end_campaign: f64,
    /// `[TIME] NbDaysInBase`.
    pub days_in_base: u32,
    /// `[TIME] NbPatrolsInFlotilla`: patrols before a transfer is approved.
    pub patrols_in_flotilla: u32,
    /// `[TIME] NbMonthsInFlotilla`: months before a transfer is approved.
    pub months_in_flotilla: u32,
    /// `[PLAYER_RENOWN] RankLevel0..`: renown earned for each rank level.
    pub rank_levels: Vec<f64>,
    /// Boat types.
    pub boats: Vec<BoatType>,
    /// Default torpedo loads.
    pub loads: Vec<DefaultLoad>,
}

impl Default for CareerRules {
    /// The stock values (`notes/content/rules/career.md`) for data without `Basic.cfg`.
    fn default() -> Self {
        CareerRules {
            reach_grid: 500.0,
            patrol_grid: 200.0,
            completed_patrol: 100.0,
            side_multiplier: [-1.0, 1.0, -10.0],
            wrong_ship: -5000.0,
            end_campaign: -5000.0,
            days_in_base: 28,
            patrols_in_flotilla: 3,
            months_in_flotilla: 6,
            rank_levels: vec![0.0, 5000.0, 15000.0, 25000.0],
            boats: Vec::new(),
            loads: Vec::new(),
        }
    }
}

fn first_value<'a>(s: &'a Section, key: &str) -> Option<&'a str> {
    s.get(key)
        .map(|v| v.split(';').next().unwrap_or(v).trim())
        .filter(|v| !v.is_empty())
}

fn f(s: &Section, key: &str) -> Option<f64> {
    first_value(s, key)?.parse().ok()
}

impl CareerRules {
    /// Reads `Basic.cfg` (stock defaults for what is missing).
    pub fn load(vfs: &Vfs) -> CareerRules {
        match vfs.read(BASIC_CFG) {
            Ok(b) => CareerRules::parse(&Ini::parse(&b, Comments::Inline)),
            Err(e) => {
                tracing::warn!(path = BASIC_CFG, %e, "career rules not read; stock values");
                CareerRules::default()
            }
        }
    }

    /// From the parsed `Basic.cfg`.
    pub fn parse(basic: &Ini) -> CareerRules {
        let mut r = CareerRules::default();
        if let Some(s) = basic.section("RENOWN") {
            r.reach_grid = f(s, "RenownReachGridObjCompleted").unwrap_or(r.reach_grid);
            r.patrol_grid = f(s, "RenownPatrolGridObjCompleted").unwrap_or(r.patrol_grid);
            r.completed_patrol = f(s, "CompletedPatrol").unwrap_or(r.completed_patrol);
            r.end_campaign = f(s, "EndCampaign").unwrap_or(r.end_campaign);
            r.wrong_ship = f(s, "WrongShipSunk").unwrap_or(r.wrong_ship);
            for (i, k) in ["NEUTRAL", "ALLIED", "AXIS"].iter().enumerate() {
                r.side_multiplier[i] = f(s, k).unwrap_or(r.side_multiplier[i]);
            }
        }
        if let Some(s) = basic.section("PLAYER_RENOWN") {
            let levels: Vec<f64> = (0..16)
                .map_while(|k| f(s, &format!("RankLevel{k}")))
                .collect();
            if !levels.is_empty() {
                r.rank_levels = levels;
            }
        }
        if let Some(s) = basic.section("TIME") {
            if let Some(n) = f(s, "NbPatrolsInFlotilla") {
                r.patrols_in_flotilla = n.max(0.0) as u32;
            }
            if let Some(n) = f(s, "NbMonthsInFlotilla") {
                r.months_in_flotilla = n.max(0.0) as u32;
            }
        }
        if let Some(d) = basic
            .section("TIME")
            .and_then(|s| f(s, "NbDaysInBase"))
            .filter(|d| *d > 0.0)
        {
            r.days_in_base = d as u32;
        }
        r.boats = (0..16)
            .map_while(|t| basic.section(&format!("SUBMARINE{t}")))
            .map(|s| BoatType {
                versions: (0..16)
                    .map_while(|v| first_value(s, &format!("Name{v}")).map(str::to_string))
                    .collect(),
                crew_max: CrewCount {
                    officers: f(s, "NrMaxOff").unwrap_or(0.0) as u32,
                    petty: f(s, "NrMaxPO").unwrap_or(0.0) as u32,
                    seamen: f(s, "NrMaxSeamen").unwrap_or(0.0) as u32,
                },
                days_in_base: f(s, "DaysSpentInBase")
                    .filter(|d| *d > 0.0)
                    .map(|d| d as u32),
            })
            .collect();
        r.loads = (0..32)
            .map_while(|n| basic.section(&format!("SUBMARINE_AMMO{n}")))
            .map(default_load)
            .collect();
        r
    }

    /// The version name of a boat (`VIIC`), `?` when unknown.
    pub fn boat_name(&self, boat: (usize, usize)) -> String {
        self.boats
            .get(boat.0)
            .and_then(|b| b.versions.get(boat.1))
            .cloned()
            .unwrap_or_else(|| "?".into())
    }

    /// Days in base between patrols for a boat: the boat's `DaysSpentInBase`, else
    /// `[TIME] NbDaysInBase`.
    pub fn base_days(&self, boat: (usize, usize)) -> u32 {
        self.boats
            .get(boat.0)
            .and_then(|b| b.days_in_base)
            .unwrap_or(self.days_in_base)
    }

    /// The rank level (0 = the first) for renown earned over the career.
    pub fn rank_level(&self, earned: f64) -> usize {
        self.rank_levels
            .iter()
            .rposition(|&l| earned >= l)
            .unwrap_or(0)
    }

    /// The default torpedo load of a boat in `year` (the latest year row at or before it,
    /// else the first): torpedo type index → count.
    pub fn default_load(&self, boat: (usize, usize), year: i32) -> Vec<(usize, u32)> {
        let Some(load) = self.loads.iter().find(|l| l.boat == boat) else {
            return Vec::new();
        };
        let row = load
            .years
            .iter()
            .filter(|(y, _)| *y <= year)
            .max_by_key(|(y, _)| *y)
            .or_else(|| load.years.first());
        let mut counts: Vec<(usize, u32)> = Vec::new();
        for &t in row.map(|(_, t)| t.as_slice()).unwrap_or(&[]) {
            match counts.iter_mut().find(|(k, _)| *k == t) {
                Some((_, n)) => *n += 1,
                None => counts.push((t, 1)),
            }
        }
        counts.sort_unstable();
        counts
    }
}

fn default_load(s: &Section) -> DefaultLoad {
    let boat = (
        f(s, "Type").unwrap_or(0.0) as usize,
        f(s, "Version").unwrap_or(0.0) as usize,
    );
    let years = (0..16)
        .filter_map(|y| {
            let year = f(s, &format!("Year{y}"))? as i32;
            let mut types = Vec::new();
            for key in ["ForeTube", "AftTube", "ForeResIntern", "AftResIntern"] {
                for i in 0..32 {
                    match f(s, &format!("{key}{y}{i}")) {
                        Some(t) if t >= 0.0 => types.push(t as usize),
                        Some(_) => {}
                        None => break,
                    }
                }
            }
            Some((year, types))
        })
        .collect();
    DefaultLoad { boat, years }
}

/// The unit class of a version name: `VIIC/41` → `SSTypeVIIC`.
pub fn class_of(version: &str) -> String {
    format!(
        "SSType{}",
        version.split('/').next().unwrap_or(version).trim()
    )
}

/// The orders of a patrol.
#[derive(Debug, Clone, PartialEq)]
pub struct PatrolOrders {
    /// Patrol number (1 = the first).
    pub number: u32,
    /// Departure time.
    pub start: CampaignTime,
    /// The patrol grid (`AN47`).
    pub grid: String,
    /// Menu string of the base.
    pub base_string: u32,
    /// The base name of the file.
    pub base_name: String,
    /// Departure point in mission metres (longitude, latitude axes).
    pub departure: (f64, f64),
    /// Departure heading (degrees).
    pub heading: f64,
    /// Boat type and version.
    pub boat: (usize, usize),
    /// The boat's version name.
    pub boat_name: String,
    /// Hours to patrol the grid.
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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
#[derive(Debug, Clone, PartialEq, Default)]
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
}

impl Kill {
    /// Renown for the kill: `RenownAwarded` × the side multiplier, and for a ship of the
    /// own side (`Axis`) also the `WrongShipSunk` deduction (*ours*).
    pub fn renown(&self, rules: &CareerRules) -> f64 {
        let i = match self.side {
            KillSide::Neutral => 0,
            KillSide::Allied => 1,
            KillSide::Axis => 2,
        };
        let wrong = if self.wrong() { rules.wrong_ship } else { 0.0 };
        self.renown_awarded * rules.side_multiplier[i] + wrong
    }

    /// A ship the captain should not have sunk: one of his own side.
    pub fn wrong(&self) -> bool {
        self.side == KillSide::Axis
    }
}

/// Phase of a patrol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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
    /// The time on station is done; headquarters orders the boat home.
    StationComplete(String),
    /// A headquarters radio message.
    Radio(RadioMessage),
    /// Entered the base: the patrol is over.
    EnteredBase,
    /// The flotilla moved while the boat was at sea: headquarters names the new base.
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
    /// Radio messages received (time, sender, text), including headquarters' orders.
    pub radio_log: Vec<(CampaignTime, String)>,
    /// When the patrol ended.
    pub ended: Option<CampaignTime>,
    /// The flotilla's bases by date ([`PatrolTracker::with_bases`]): a boat at sea when its
    /// flotilla moves is sent home to the new base. Empty: the orders' base.
    pub bases: Vec<Base>,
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
            radio_log: Vec::new(),
            ended: None,
            bases: Vec::new(),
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
    /// departure point change, and headquarters says so. The owner (2026-12-13): getting
    /// home includes being sent to another base.
    fn follow_base(&mut self, now: CampaignTime, out: &mut Vec<PatrolEvent>) {
        let ym = year_month_of(now);
        let Some(b) = self.bases.iter().find(|b| b.from <= ym && ym <= b.to) else {
            return;
        };
        if b.name == self.orders.base_name {
            return;
        }
        let o = &mut self.orders;
        o.base_name = b.name.clone();
        o.base_string = b.string;
        o.departure = b.departure;
        o.heading = b.heading;
        let text = format!("The flotilla has moved. Return to {}.", b.name);
        self.radio_log.push((now, text.clone()));
        out.push(PatrolEvent::SentHome(text));
    }

    /// The objective lines and whether each is done: reach the grid, patrol it.
    pub fn objectives(&self) -> [(String, bool); 2] {
        [
            (
                format!("Reach grid {}", self.orders.grid),
                self.reached.is_some(),
            ),
            (
                format!(
                    "Patrol grid {} for {} hours",
                    self.orders.grid, self.orders.station_hours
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
                let text = format!(
                    "Patrol of grid {} complete. Return to {}.",
                    self.orders.grid, self.orders.base_name
                );
                self.radio_log.push((now, text.clone()));
                out.push(PatrolEvent::StationComplete(text));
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
        let d = WorldPos::from_geo(pos).horizontal_distance(base);
        if d > 2.0 * BASE_RADIUS_M {
            self.left_base = true;
        }
        if self.left_base && surfaced && d <= BASE_RADIUS_M {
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
}

/// One patrol of the history.
#[derive(Debug, Clone, PartialEq, Default)]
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
}

/// The renown of a patrol, item by item (the owner, 2026-12-13: sunk tonnage, warship
/// bonuses, orders carried out, losses with their deductions, from the data's rules).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RenownAccount {
    /// Merchants sunk: count, tonnage, renown (`RenownAwarded` × `ALLIED`/`NEUTRAL`).
    pub merchants: (usize, f64, f64),
    /// Warships and submarines sunk: count, tonnage, renown (their larger `RenownAwarded`
    /// is the data's warship bonus).
    pub warships: (usize, f64, f64),
    /// Anything else sunk: count, tonnage, renown.
    pub other: (usize, f64, f64),
    /// Own-side ships sunk: count and the deduction (`AXIS` multiplier and
    /// `WrongShipSunk`), already in the two lines above.
    pub wrong: (usize, f64),
    /// Orders carried out: `RenownReachGridObjCompleted` + `RenownPatrolGridObjCompleted`.
    pub orders: f64,
    /// `CompletedPatrol` (not for a boat lost).
    pub completed: f64,
    /// The sum.
    pub total: f64,
}

impl RenownAccount {
    /// The account of a patrol with these kills and objectives (`lost`: the boat did not
    /// come home).
    pub fn of(rules: &CareerRules, kills: &[Kill], objectives: (bool, bool), lost: bool) -> Self {
        let mut a = RenownAccount::default();
        for k in kills {
            let r = k.renown(rules);
            let line = match k.kind {
                KillKind::Merchant => &mut a.merchants,
                KillKind::Warship | KillKind::Submarine => &mut a.warships,
                KillKind::Other => &mut a.other,
            };
            line.0 += 1;
            line.1 += k.tonnage;
            line.2 += r;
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
        if !lost {
            a.completed = rules.completed_patrol;
        }
        a.total = a.merchants.2 + a.warships.2 + a.other.2 + a.orders + a.completed;
        a
    }
}

impl PatrolRecord {
    /// Merchants sunk and their tonnage.
    pub fn merchants(&self) -> (usize, f64) {
        self.sum(|k| k.kind == KillKind::Merchant)
    }

    /// Warships (submarines included) sunk and their tonnage.
    pub fn warships(&self) -> (usize, f64) {
        self.sum(|k| matches!(k.kind, KillKind::Warship | KillKind::Submarine))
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

/// Why a career is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CareerEnd {
    /// The war is over (May 1945).
    WarOver,
    /// Renown fell to `[RENOWN] EndCampaign`.
    Dismissed,
    /// The boat was lost.
    BoatLost,
    /// The captain surrendered the boat (`requests`).
    Surrendered,
    /// The crew of the abandoned boat was taken prisoner (`requests`).
    Captured,
}

/// The career state.
#[derive(Debug, Clone, PartialEq)]
pub struct Career {
    /// Captain's name.
    pub captain: String,
    /// Flotilla index.
    pub flotilla: usize,
    /// Menu string of the flotilla name.
    pub flotilla_string: u32,
    /// When the career started.
    pub started: CampaignTime,
    /// The current date (in base: the next departure).
    pub date: CampaignTime,
    /// Boat type and version.
    pub boat: (usize, usize),
    /// The boat's version name.
    pub boat_name: String,
    /// Current renown.
    pub renown: f64,
    /// Renown earned over the career (the rank "score").
    pub renown_earned: f64,
    /// Player rank level (0 = the first; `[PLAYER_RENOWN] RankLevel<n>`).
    pub rank: usize,
    /// Crew.
    pub crew: CrewCount,
    /// Patrols done.
    pub patrols: Vec<PatrolRecord>,
    /// The next patrol's orders (`None` once the career is over).
    pub orders: Option<PatrolOrders>,
    /// Torpedo load for the next patrol: (type index, count).
    pub torpedoes: Vec<(usize, u32)>,
    /// Torpedo supply in base: (type index, min, max).
    pub supply: Vec<(usize, u32, u32)>,
    /// Realism switches.
    pub realism: Vec<bool>,
    /// Seed of the career's random draws.
    pub seed: u64,
    /// Set when the career is over.
    pub ended: Option<CareerEnd>,
    /// The boat's fit (tower, guns, equipment; `refit`), what the next patrol sails with.
    pub fit: BoatFit,
    /// Days in the yard of this stay's refits (`refit`).
    pub refit_days: u32,
    /// When the boat came into base (a new career: its start).
    pub arrived: CampaignTime,
    /// Since when the captain serves in his flotilla.
    pub flotilla_since: CampaignTime,
    /// The departure planned before this stay's refits.
    pub planned: CampaignTime,
    /// The crew by name, the men in base, promotions and medals to hand out (`barracks`).
    pub barracks: Barracks,
    /// The captain's decorations (`awards`).
    pub decorations: Vec<Decoration>,
    /// The captain's log: what happened, when.
    pub log: Vec<LogEntry>,
}

/// An entry of the captain's log.
#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    /// When.
    pub at: CampaignTime,
    /// What.
    pub event: LogEvent,
}

/// What the captain's log records.
#[derive(Debug, Clone, PartialEq)]
pub enum LogEvent {
    /// The career started.
    Started,
    /// A patrol ended with this renown.
    PatrolEnded {
        /// Patrol number.
        number: u32,
        /// Renown of the patrol.
        renown: f64,
    },
    /// The captain reached a rank level.
    Rank {
        /// The level.
        level: usize,
    },
    /// The captain was decorated (`awards::DECORATION_STRINGS` index).
    Decorated {
        /// Index.
        index: u8,
    },
    /// Something bought at the yard (`refit::describe`).
    Bought {
        /// The item.
        item: String,
        /// Its price.
        price: f64,
    },
    /// A man enlisted.
    Enlisted {
        /// Name.
        name: String,
        /// Price.
        price: f64,
    },
    /// A man dismissed.
    Dismissed {
        /// Name.
        name: String,
    },
    /// A man qualified.
    Qualified {
        /// Name.
        name: String,
        /// Qualification id.
        qualification: u8,
    },
    /// A man promoted.
    Promoted {
        /// Name.
        name: String,
        /// New grade.
        grade: u8,
    },
    /// A man decorated (`barracks::Medal` code).
    Medal {
        /// Name.
        name: String,
        /// Medal code.
        medal: u8,
    },
    /// A man lost on patrol.
    Lost {
        /// Name.
        name: String,
    },
    /// The crew earned promotions and medals.
    CrewEarned {
        /// Promotions.
        promotions: u32,
        /// Medals.
        medals: u32,
    },
    /// The captain moved to another flotilla (its menu string).
    Transferred {
        /// Flotilla name string.
        flotilla: u32,
    },
    /// The flotilla gave the captain a new boat.
    NewBoat {
        /// Its version name.
        name: String,
    },
}

/// Virtual path of the campaign's land layer (its naval bases give the berths).
pub const LAND_LAYER: &str = "data/Campaigns/Campaign/Campaign_LND.mis";
/// Unit type of a naval base (`notes/content/rules/overview.md`).
pub const NAVAL_BASE_TYPE: i64 = 407;

/// Where the player's boat lies in a base when a patrol starts: the land layer's naval
/// base unit of that name (a 1 × 1 m `NavalBase` marker, `Type` 407; observed: the first
/// patrol starts at a quay in the base, `notes/observed/career/career.md`).
#[derive(Debug, Clone, PartialEq)]
pub struct Berth {
    /// The unit's name (the base's).
    pub name: String,
    /// The side's nation (`German` ...).
    pub origin: String,
    /// Position in mission metres (longitude, latitude axes).
    pub position: (f64, f64),
    /// Heading (degrees).
    pub heading: f64,
}

impl Berth {
    /// The position.
    pub fn geo(&self) -> GeoPos {
        WorldPos::from_mission(self.position.0, self.position.1, 0.0).to_geo()
    }
}

/// A base name for matching: lower-case letters and digits only (`St. Nazaire` and
/// `St Nazaire` match).
fn base_key(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The naval bases of the land layer (empty, logged, when it is missing).
pub fn load_berths(vfs: &Vfs) -> Vec<Berth> {
    let file = match vfs
        .read(LAND_LAYER)
        .map_err(|e| e.to_string())
        .and_then(|b| opensh_sim::mission::mis::parse(&b).map_err(|e| e.to_string()))
    {
        Ok(f) => f,
        Err(e) => {
            tracing::warn!(path = LAND_LAYER, "career: no naval bases ({e})");
            return Vec::new();
        }
    };
    file.all_units()
        .filter(|u| u.type_code == NAVAL_BASE_TYPE)
        .map(|u| Berth {
            name: u.name.trim().to_string(),
            origin: u.origin.clone(),
            position: (u.long, u.lat),
            heading: u.heading_deg,
        })
        .collect()
}

/// The data a career needs: flotillas, rules, the bases' berths, the dockyard, the crew
/// rosters and rules, decorations and aces.
#[derive(Debug, Clone, Default)]
pub struct CareerData {
    /// `Flotilla.cfg`.
    pub flotillas: FlotillaTable,
    /// `Basic.cfg`.
    pub rules: CareerRules,
    /// The naval bases of the land layer.
    pub berths: Vec<Berth>,
    /// The parsed `Basic.cfg` (default fits by year).
    pub basic: Ini,
    /// The dockyard (`refit`).
    pub catalogue: Catalogue,
    /// Crew rules (`barracks`).
    pub crew: BarracksRules,
    /// The crew rosters.
    pub rosters: Rosters,
    /// `[PLAYER_RENOWN] MedalScore<n>`.
    pub medal_scores: Vec<f64>,
    /// The aces (`UboatAces.cfg`).
    pub aces: Aces,
}

impl CareerData {
    /// Reads the files.
    pub fn load(vfs: &Vfs) -> CareerData {
        let basic = match vfs.read(BASIC_CFG) {
            Ok(b) => Ini::parse(&b, Comments::Inline),
            Err(e) => {
                tracing::warn!(path = BASIC_CFG, %e, "career rules not read; stock values");
                Ini::default()
            }
        };
        let crew = BarracksRules::parse(&basic);
        CareerData {
            flotillas: FlotillaTable::load(vfs),
            rules: CareerRules::parse(&basic),
            berths: load_berths(vfs),
            catalogue: Catalogue::parse(&basic),
            rosters: Rosters::load(vfs, &crew.crew),
            crew,
            medal_scores: medal_scores(&basic),
            aces: Aces::load(vfs),
            basic,
        }
    }

    /// The default fit of a boat in a year (`[SUBMARINE_AMMO<n>]`), empty when unknown.
    pub fn year_fit(&self, boat: (usize, usize), year: i32) -> BoatFit {
        BoatFit::year_default(&self.basic, boat, year).unwrap_or_default()
    }

    /// Fills what a career read from an older save lacks: the year's default fit when it
    /// has none, the starting crew and the recruits when it has no men.
    pub fn complete(&self, career: &mut Career) {
        let (year, ..) = career.date.ymd_hm();
        if career.fit == BoatFit::default() {
            career.fit = self.year_fit(career.boat, year);
        }
        if career.barracks.men.is_empty() {
            career.barracks = Barracks::new_crew(&self.rosters, &self.crew, career.boat.0, 1);
            if !career.barracks.men.is_empty() {
                career.sync_crew_count();
            }
        }
        if career.barracks.recruits.is_empty() {
            career.barracks.refresh_recruits(
                &self.rosters,
                career.boat.0,
                career.seed ^ career.patrols.len() as u64,
            );
        }
    }

    /// The berth of a base by its name in `Flotilla.cfg`: the German naval base of that
    /// name, else any of that name; `None` when the land layer has none (the patrol then
    /// starts at the departure point).
    pub fn berth(&self, base_name: &str) -> Option<&Berth> {
        let key = base_key(base_name);
        if key.is_empty() {
            return None;
        }
        let named = || self.berths.iter().filter(|b| base_key(&b.name) == key);
        named()
            .find(|b| b.origin.eq_ignore_ascii_case("German"))
            .or_else(|| named().next())
    }

    fn flotilla(&self, f: usize) -> Option<&Flotilla> {
        self.flotillas.get(f)
    }

    /// The orders of patrol `number` for flotilla `f` leaving at `start` in `boat`;
    /// `None` when the flotilla has no base or no patrol grid that can be placed.
    pub fn orders(
        &self,
        f: usize,
        number: u32,
        start: CampaignTime,
        boat: (usize, usize),
        seed: u64,
    ) -> Option<PatrolOrders> {
        let fl = self.flotilla(f)?;
        let base = fl.base_at(year_month_of(start))?;
        let grid = fl.patrol_grid(start, number.saturating_sub(1), seed)?;
        Some(PatrolOrders {
            number,
            start,
            grid,
            base_string: base.string,
            base_name: base.name.clone(),
            departure: base.departure,
            heading: base.heading,
            boat,
            boat_name: self.rules.boat_name(boat),
            station_hours: STATION_HOURS,
        })
    }

    /// The first departure of a career starting at the flotilla's dated entry `entry`.
    fn departure(year: i32, month: u32, seed: u64) -> CampaignTime {
        let day = CampaignTime::from_ymd_hm(year, month, 1, 0, 0).unwrap_or_default();
        CampaignTime(day.0 + departure_minute(seed, 1))
    }

    /// A new career at flotilla `f`'s dated entry `entry`.
    pub fn new_career(
        &self,
        captain: &str,
        f: usize,
        entry: usize,
        realism: Vec<bool>,
        seed: u64,
    ) -> Option<Career> {
        let fl = self.flotilla(f)?;
        let e = fl.entries.get(entry)?;
        let ym = e.from;
        let (year, month) = (ym.div_euclid(12), ym.rem_euclid(12) as u32 + 1);
        let start = Self::departure(year, month, seed);
        let orders = self.orders(f, 1, start, e.boat, seed)?;
        let crew = self
            .rules
            .boats
            .get(e.boat.0)
            .map(|b| b.crew_max)
            .unwrap_or_default();
        let mut c = Career {
            captain: captain.to_string(),
            flotilla: f,
            flotilla_string: fl.string,
            started: start,
            date: start,
            boat: e.boat,
            boat_name: self.rules.boat_name(e.boat),
            renown: e.renown,
            renown_earned: 0.0,
            rank: self.rules.rank_level(0.0),
            crew,
            patrols: Vec::new(),
            torpedoes: self.rules.default_load(e.boat, year),
            supply: e.torpedoes.clone(),
            orders: Some(orders),
            realism,
            seed,
            ended: None,
            fit: self.year_fit(e.boat, year),
            refit_days: 0,
            arrived: start,
            flotilla_since: start,
            planned: start,
            barracks: Barracks::default(),
            decorations: Vec::new(),
            log: Vec::new(),
        };
        c.log(LogEvent::Started);
        self.complete(&mut c);
        Some(c)
    }

    /// Ends a patrol: the report and its renown, then the time in base (crew rest, refit
    /// and re-arm), the flotilla's boat and base for the new date, and the next orders.
    /// `hull` is the hull integrity at the end (0..1); `lost` ends the career.
    pub fn finish_patrol(
        &self,
        career: &mut Career,
        tracker: &PatrolTracker,
        end: CampaignTime,
        hull: f64,
        lost: bool,
    ) -> PatrolRecord {
        let r = &self.rules;
        let done = (tracker.reached.is_some(), tracker.station_done.is_some());
        let renown = RenownAccount::of(r, &tracker.kills, done, lost).total;
        let record = PatrolRecord {
            number: tracker.orders.number,
            start: tracker.orders.start,
            end,
            grid: tracker.orders.grid.clone(),
            base: tracker.orders.base_name.clone(),
            boat: tracker.orders.boat_name.clone(),
            objectives: done,
            kills: tracker.kills.clone(),
            renown,
            hull: hull.clamp(0.0, 1.0),
        };
        career.renown += renown;
        career.renown_earned += renown.max(0.0);
        let rank = r.rank_level(career.renown_earned);
        career.patrols.push(record.clone());
        career.log_at(
            end,
            LogEvent::PatrolEnded {
                number: record.number,
                renown,
            },
        );
        if rank > career.rank {
            career.log_at(end, LogEvent::Rank { level: rank });
        }
        career.rank = rank;
        career.decorate(&self.medal_scores, end);
        if !lost {
            let tonnage: f64 = record.kills.iter().map(|k| k.tonnage).sum();
            career.crew_after_patrol(&self.crew, renown, tonnage);
        }
        if lost {
            career.ended = Some(CareerEnd::BoatLost);
            career.orders = None;
            return record;
        }
        if career.renown <= r.end_campaign {
            career.ended = Some(CareerEnd::Dismissed);
            career.orders = None;
            return record;
        }
        // Time in base: the boat's days (the refit), from the day after the return.
        let days = i64::from(r.base_days(career.boat).max(1));
        let day0 = end.0.div_euclid(MINUTES_PER_DAY) + days;
        let number = career.patrols.len() as u32 + 1;
        let next = CampaignTime(day0 * MINUTES_PER_DAY + departure_minute(career.seed, number));
        career.date = next;
        let (y, m, d, ..) = next.ymd_hm();
        if (y, m, d) > WAR_END {
            career.ended = Some(CareerEnd::WarOver);
            career.orders = None;
            return record;
        }
        // The flotilla's boat for the new date (a newer type or version replaces the
        // boat; minimal re-equipment, no purchase).
        if let Some(e) = self
            .flotilla(career.flotilla)
            .and_then(|f| f.entry_at(year_month(y, m)))
        {
            if e.boat > career.boat {
                tracing::info!(
                    "career: the flotilla re-equips with {}",
                    r.boat_name(e.boat)
                );
                career.boat = e.boat;
                career.boat_name = r.boat_name(e.boat);
                career.fit = self.year_fit(e.boat, y);
                if career.barracks.men.is_empty()
                    && let Some(b) = r.boats.get(e.boat.0)
                {
                    career.crew = b.crew_max;
                }
                career.log_at(
                    end,
                    LogEvent::NewBoat {
                        name: career.boat_name.clone(),
                    },
                );
            }
            career.supply = e.torpedoes.clone();
        }
        // The yard fits the year's standard kit where the boat has nothing (*ours*).
        let standard = self.year_fit(career.boat, y);
        for (slot, item) in standard.equipment {
            career.fit.equipment.entry(slot).or_insert(item);
        }
        if career.fit.tower.is_none() {
            career.fit.tower = standard.tower;
            career.fit.guns = standard.guns;
        }
        career.torpedoes = r.default_load(career.boat, y);
        career.refit_days = 0;
        career.arrived = end;
        career.planned = next;
        career.barracks.refresh_recruits(
            &self.rosters,
            career.boat.0,
            career.seed ^ u64::from(number),
        );
        career.orders = self.orders(career.flotilla, number, next, career.boat, career.seed);
        // A disbanded flotilla sends the captain to another one (string 57).
        if let Some(to) = self.disbanded_to(career) {
            self.move_to(career, to);
        }
        record
    }
}

impl Career {
    /// Adds a log entry at the career's date.
    pub fn log(&mut self, event: LogEvent) {
        let at = self.date;
        self.log_at(at, event);
    }

    /// Adds a log entry.
    pub fn log_at(&mut self, at: CampaignTime, event: LogEvent) {
        self.log.push(LogEntry { at, event });
    }

    /// Moves the next departure after this stay's refits ([`departure_after_refits`]):
    /// the orders' start and the career date.
    pub fn reschedule_departure(&mut self) {
        let next = departure_after_refits(self.planned, self.arrived, self.refit_days);
        if let Some(o) = self.orders.as_mut() {
            o.start = next;
        }
        self.date = next;
    }

    /// The rank level of the captain.
    pub fn rank_level(&self, rules: &CareerRules) -> usize {
        rules.rank_level(self.renown_earned)
    }

    /// Totals over the career: patrols, ships sunk, tonnage.
    pub fn totals(&self) -> (usize, usize, f64) {
        let ships = self.patrols.iter().map(|p| p.kills.len()).sum();
        let tons = self
            .patrols
            .iter()
            .flat_map(|p| p.kills.iter().map(|k| k.tonnage))
            .sum();
        (self.patrols.len(), ships, tons)
    }
}

opensh_save::persist_enum!(PatrolPhase {
    Outbound,
    OnStation,
    Returning,
    InBase
});
opensh_save::persist_enum!(KillKind {
    Merchant,
    Warship,
    Submarine,
    Other
});
opensh_save::persist_enum!(KillSide {
    Neutral,
    Allied,
    Axis
});
opensh_save::persist_struct!(Kill {
    class,
    name,
    kind,
    side,
    tonnage,
    renown_awarded,
    time
});

/// A running patrol in a mid-patrol save (`documentation/saves.md`, "Patrol saves"): the
/// progress, the kills, the radio log and the messages still to come (by table index), and
/// the orders' base where the flotilla moved. The orders, the grid, the flotilla's bases
/// and the radio table are rebuilt from the career.
impl opensh_save::Persist for PatrolTracker {
    fn save(&self, s: &mut opensh_save::DocSection, key: &str) {
        use opensh_save::persist::join;
        let k = |f: &str| join(key, f);
        self.phase.save(s, &k("phase"));
        self.reached.save(s, &k("reached"));
        self.station_minutes.save(s, &k("station_minutes"));
        self.station_done.save(s, &k("station_done"));
        self.left_base.save(s, &k("left_base"));
        self.kills.save(s, &k("kills"));
        self.radio_log.save(s, &k("radio_log"));
        self.ended.save(s, &k("ended"));
        self.last.save(s, &k("last"));
        self.was_inside.save(s, &k("was_inside"));
        let o = &self.orders;
        o.base_name.save(s, &k("base.name"));
        o.base_string.save(s, &k("base.string"));
        o.departure.save(s, &k("base.departure"));
        o.heading.save(s, &k("base.heading"));
        self.radio.pending_indices().save(s, &k("radio_pending"));
    }

    fn load(
        &mut self,
        s: &opensh_save::DocSection,
        key: &str,
    ) -> Result<(), opensh_save::SaveError> {
        use opensh_save::persist::join;
        let k = |f: &str| join(key, f);
        self.phase.load(s, &k("phase"))?;
        self.reached.load(s, &k("reached"))?;
        self.station_minutes.load(s, &k("station_minutes"))?;
        self.station_done.load(s, &k("station_done"))?;
        self.left_base.load(s, &k("left_base"))?;
        self.kills.load(s, &k("kills"))?;
        self.radio_log.load(s, &k("radio_log"))?;
        self.ended.load(s, &k("ended"))?;
        self.last.load(s, &k("last"))?;
        self.was_inside.load(s, &k("was_inside"))?;
        let o = &mut self.orders;
        o.base_name.load(s, &k("base.name"))?;
        o.base_string.load(s, &k("base.string"))?;
        o.departure.load(s, &k("base.departure"))?;
        o.heading.load(s, &k("base.heading"))?;
        let mut pending: Vec<usize> = Vec::new();
        pending.load(s, &k("radio_pending"))?;
        self.radio.keep_indices(&pending);
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::flotilla::tests::table;
    use crate::radio::parse_messages;

    pub(crate) const BASIC: &str = "[RENOWN]\r\nRenownReachGridObjCompleted=500\r\n\
        RenownPatrolGridObjCompleted=200\r\nCompletedPatrol=100\r\nNEUTRAL=-1\r\nALLIED=1\r\n\
        AXIS=-10\r\nEndCampaign=-5000\r\n[PLAYER_RENOWN]\r\nRankLevel0=0\r\nRankLevel1=5000\r\n\
        [TIME]\r\nNbDaysInBase=28\r\n[SUBMARINE0]\r\nName0=IIA\r\nName1=IID\r\nNrMaxOff=4\r\n\
        NrMaxPO=9\r\nNrMaxSeamen=14\r\nDaysSpentInBase=28\r\n[SUBMARINE1]\r\nName0=VIIB\r\n\
        Name1=VIIC\r\nNrMaxOff=5\r\nNrMaxPO=16\r\nNrMaxSeamen=30\r\n[SUBMARINE_AMMO0]; IIA\r\n\
        Type=0\r\nVersion=0\r\nYear0=1939\r\nForeTube00=0;T1\r\nForeTube01=0\r\nForeTube02=0\r\n\
        ForeResIntern00=0\r\nForeResIntern01=0\r\nYear1=1940\r\nForeTube10=2\r\nForeTube11=2\r\n\
        ForeTube12=0\r\nForeResIntern10=2\r\nForeResIntern11=-1\r\n";

    pub(crate) fn data() -> CareerData {
        CareerData {
            flotillas: table(),
            rules: CareerRules::parse(&Ini::parse(BASIC.as_bytes(), Comments::Inline)),
            berths: vec![
                Berth {
                    name: "Home".into(),
                    origin: "British".into(),
                    position: (1.0, 2.0),
                    heading: 10.0,
                },
                Berth {
                    name: "home".into(),
                    origin: "German".into(),
                    position: (979_000.0, 6_420_000.0),
                    heading: 160.0,
                },
            ],
            ..CareerData::default()
        }
    }

    #[test]
    fn rules_parse() {
        let r = data().rules;
        assert_eq!(
            (r.reach_grid, r.patrol_grid, r.completed_patrol),
            (500.0, 200.0, 100.0)
        );
        assert_eq!(r.side_multiplier, [-1.0, 1.0, -10.0]);
        assert_eq!(r.rank_levels, vec![0.0, 5000.0]);
        assert_eq!(r.boat_name((1, 1)), "VIIC");
        assert_eq!(r.base_days((0, 0)), 28);
        assert_eq!(
            r.boats[0].crew_max,
            CrewCount {
                officers: 4,
                petty: 9,
                seamen: 14
            }
        );
        assert_eq!(r.default_load((0, 0), 1939), vec![(0, 5)]);
        assert_eq!(r.default_load((0, 0), 1942), vec![(0, 1), (2, 3)]);
        assert_eq!(r.rank_level(4999.0), 0);
        assert_eq!(r.rank_level(5000.0), 1);
        assert_eq!(class_of("VIIC/41"), "SSTypeVIIC");
    }

    #[test]
    fn a_patrol_cycle() {
        let d = data();
        let mut c = d.new_career("Kapitan", 0, 0, vec![true; 3], 5).unwrap();
        let o = c.orders.clone().unwrap();
        assert_eq!((o.number, o.base_name.as_str()), (1, "Home"));
        assert!(["AN47", "AN56"].contains(&o.grid.as_str()), "{}", o.grid);
        let grid = o.grid.clone();
        let (y, mo, dd, h, mi) = o.start.ymd_hm();
        assert_eq!((y, mo, dd), (1939, 9, 1));
        assert_eq!(i64::from(h * 60 + mi), departure_minute(5, 1));
        // Deterministic per seed; the seeds spread over the day and night.
        let minutes: Vec<i64> = (0..64).map(|s| departure_minute(s, 1)).collect();
        assert_eq!(minutes[5], departure_minute(5, 1));
        assert!(minutes.iter().all(|m| (0..MINUTES_PER_DAY).contains(m)));
        assert!(minutes.iter().any(|m| *m < 5 * 60) && minutes.iter().any(|m| *m > 12 * 60));
        assert_eq!((c.renown, c.boat_name.as_str()), (500.0, "IIA"));
        let radio =
            parse_messages(b"19390901\t1200\t19390905\t1200\t1\t100\t20\t@HQ@^...^Hello\r\n");
        let mut t = PatrolTracker::new(o.clone(), RadioSchedule::new(&radio, o.start, c.seed));
        let base = o.departure_geo();
        let sq = o.square().unwrap();
        let mut now = o.start;
        // At the base at the start: nothing ends.
        assert!(t.update(now, base, true, true).is_empty());
        now = now.plus_minutes(26.0 * 60.0);
        let ev = t.update(now, sq.centre(), true, true);
        assert!(ev.contains(&PatrolEvent::ReachedGrid(grid.clone())));
        assert!(ev.iter().any(|e| matches!(e, PatrolEvent::Radio(_))));
        for _ in 0..24 {
            now = now.plus_minutes(60.0);
            t.update(now, sq.centre(), false, false);
        }
        assert_eq!(t.phase, PatrolPhase::Returning);
        assert!(t.objectives().iter().all(|(_, d)| *d));
        t.add_kill(Kill {
            class: "NKLC".into(),
            name: "SS Test".into(),
            tonnage: 5000.0,
            renown_awarded: 300.0,
            ..Kill::default()
        });
        // A mid-patrol save brings the tracker back into one rebuilt from the orders.
        {
            use opensh_save::Persist;
            let mut s = opensh_save::DocSection::new("game career");
            t.save(&mut s, "tracker");
            let mut back =
                PatrolTracker::new(o.clone(), RadioSchedule::new(&radio, o.start, c.seed));
            back.load(&s, "tracker").unwrap();
            assert_eq!(format!("{back:?}"), format!("{t:?}"));
        }
        // Submerged at the base does not end the patrol; surfaced does.
        now = now.plus_minutes(30.0 * 60.0);
        assert!(t.update(now, base, false, true).is_empty());
        assert_eq!(
            t.update(now, base, true, true),
            vec![PatrolEvent::EnteredBase]
        );
        let rec = d.finish_patrol(&mut c, &t, now, 0.9, false);
        assert_eq!(rec.renown, 500.0 + 200.0 + 100.0 + 300.0);
        assert_eq!(c.renown, 1600.0);
        assert_eq!(rec.merchants(), (1, 5000.0));
        assert!(
            rec.report()
                .contains(&format!("Reach grid {grid}: Complete"))
        );
        // 28 days in base; then the second patrol's orders.
        let next = c.orders.clone().unwrap();
        assert_eq!(next.number, 2);
        assert_eq!(
            next.start.0.div_euclid(MINUTES_PER_DAY) - now.0.div_euclid(MINUTES_PER_DAY),
            28
        );
        assert_eq!(c.totals(), (1, 1, 5000.0));
    }

    #[test]
    fn berths_by_base_name() {
        let d = data();
        let b = d.berth("HOME").unwrap();
        assert_eq!((b.origin.as_str(), b.heading), ("German", 160.0));
        assert!(d.berth("Away").is_none());
        assert!(d.berth("").is_none());
        assert_eq!(base_key("St. Nazaire"), base_key("St Nazaire"));
    }

    #[test]
    fn neutral_and_own_kills_cost_renown_and_end_careers() {
        let d = data();
        let mut c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
        let o = c.orders.clone().unwrap();
        let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default());
        t.add_kill(Kill {
            side: KillSide::Axis,
            renown_awarded: 600.0,
            ..Kill::default()
        });
        let rec = d.finish_patrol(&mut c, &t, o.start.plus_minutes(600.0), 1.0, false);
        // AXIS × 600, the WrongShipSunk deduction (stock -5000), CompletedPatrol.
        assert_eq!(rec.renown, -6000.0 - 5000.0 + 100.0);
        assert_eq!(c.ended, Some(CareerEnd::Dismissed));
        assert!(c.orders.is_none());
    }

    fn kill(kind: KillKind, side: KillSide, tonnage: f64, renown: f64) -> Kill {
        Kill {
            kind,
            side,
            tonnage,
            renown_awarded: renown,
            ..Kill::default()
        }
    }

    /// The renown account of a patrol (the owner, 2026-12-13): sunk ships by kind with the
    /// data's side multipliers, the wrong-ship deduction, the orders carried out and the
    /// completed patrol; a lost boat gets no `CompletedPatrol`.
    #[test]
    fn the_renown_account() {
        let basic = BASIC.replace("EndCampaign", "WrongShipSunk=-100\r\nEndCampaign");
        let r = CareerRules::parse(&Ini::parse(basic.as_bytes(), Comments::Inline));
        assert_eq!(r.wrong_ship, -100.0);
        let kills = [
            kill(KillKind::Merchant, KillSide::Allied, 5000.0, 300.0),
            kill(KillKind::Merchant, KillSide::Neutral, 2000.0, 150.0),
            kill(KillKind::Warship, KillSide::Allied, 1300.0, 600.0),
            kill(KillKind::Submarine, KillSide::Axis, 700.0, 50.0),
        ];
        let a = RenownAccount::of(&r, &kills, (true, false), false);
        assert_eq!(a.merchants, (2, 7000.0, 300.0 - 150.0));
        assert_eq!(a.warships, (2, 2000.0, 600.0 - 500.0 - 100.0));
        assert_eq!(a.wrong, (1, -600.0));
        assert_eq!((a.orders, a.completed), (500.0, 100.0));
        assert_eq!(a.total, 150.0 + 0.0 + 500.0 + 100.0);
        let lost = RenownAccount::of(&r, &kills, (true, true), true);
        assert_eq!((lost.orders, lost.completed), (700.0, 0.0));
        assert_eq!(lost.total, 150.0 + 700.0);
        // A patrol that never reached its grid earns only the completed patrol.
        assert_eq!(
            RenownAccount::of(&r, &[], (false, false), false).total,
            100.0
        );
    }

    /// Getting home (the owner, 2026-12-13): the orders' grid reached or not feeds the
    /// renown, and a flotilla that moves while the boat is at sea sends it to the new base.
    #[test]
    fn a_moved_flotilla_sends_the_boat_to_its_new_base() {
        let d = data();
        let start = CampaignTime::parse("1940-07-10T08:00").unwrap();
        let o = d.orders(0, 2, start, (0, 0), 3).unwrap();
        assert_eq!(o.base_name, "Home");
        let bases = d.flotillas.get(0).unwrap().bases.clone();
        let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default()).with_bases(bases);
        let home = o.departure_geo();
        let away_at = |t: &PatrolTracker| t.orders.departure_geo();
        let sea = GeoPos::new(home.lon - 3.0, home.lat, 0.0);
        assert!(t.update(start, home, true, true).is_empty());
        let mut now = start.plus_minutes(60.0 * 24.0);
        t.update(now, sea, true, true);
        assert!(t.left_base);
        assert_eq!(t.orders.base_name, "Home");
        // August: the flotilla is at Away; Home no longer ends the patrol.
        now = CampaignTime::parse("1940-08-03T08:00").unwrap();
        let ev = t.update(now, sea, true, true);
        assert!(
            ev.iter()
                .any(|e| matches!(e, PatrolEvent::SentHome(m) if m.contains("Away"))),
            "{ev:?}"
        );
        assert_eq!(t.orders.base_name, "Away");
        assert_ne!(away_at(&t), home);
        let ev = t.update(now.plus_minutes(60.0), home, true, true);
        assert!(!ev.contains(&PatrolEvent::EnteredBase), "{ev:?}");
        let ev = t.update(now.plus_minutes(120.0), away_at(&t), true, true);
        assert!(ev.contains(&PatrolEvent::EnteredBase), "{ev:?}");
        let mut c = d.new_career("K", 0, 0, Vec::new(), 3).unwrap();
        let rec = d.finish_patrol(&mut c, &t, now.plus_minutes(120.0), 1.0, false);
        assert_eq!(rec.base, "Away");
        assert_eq!(rec.objectives, (false, false));
        assert_eq!(rec.renown, 100.0);
    }

    #[test]
    fn the_flotilla_re_equips_by_date() {
        let d = data();
        let mut c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
        let o = c.orders.clone().unwrap();
        let t = PatrolTracker::new(o, RadioSchedule::default());
        // A return in early 1941: the 1941-03 entry (VIIC) applies after 28 days.
        let end = CampaignTime::parse("1941-02-20T12:00").unwrap();
        d.finish_patrol(&mut c, &t, end, 1.0, false);
        assert_eq!((c.boat, c.boat_name.as_str()), ((1, 1), "VIIC"));
        let o = c.orders.unwrap();
        assert_eq!((o.base_name.as_str(), o.grid.as_str()), ("Away", "BE55"));
        assert_eq!(c.crew.seamen, 30);
    }
}
