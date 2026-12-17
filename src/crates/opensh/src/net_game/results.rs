//! The battle's results (ADR 0025, "Results"; `notes/observed/ui/multiplayer.md`,
//! "Results"): every machine builds them from its own simulation (the same state): per
//! seated boat, the ships it sank with their type, tonnage and renown, from the kills the
//! simulation credits to it (`opensh_sim::credit`, `Debriefing::of_boat`). The pages are
//! the data's "WOLFPACK RESULTS" and RANKING (`opensh_ui::screens::frontend::net`).

use crate::session::MissionInfo;
use opensh_net::{PlayerId, Seat};
use opensh_sim::mission::debrief::Debriefing;
use opensh_sim::state::ShipCategory;
use opensh_sim::{Side, SimState, Tick, UnitId};
use opensh_ui::screens::frontend::net::{RankRow, RankingModel, ResultRow, ResultsModel};

/// Menu strings of the results' words (the stock string table; the packs keep them).
pub mod strings {
    /// Warship (a ship type).
    pub const WARSHIP: u32 = 821;
    /// Merchant (a ship type).
    pub const MERCHANT: u32 = 822;
    /// Neutral (an allegiance).
    pub const NEUTRAL: u32 = 4250;
    /// Friendly (an allegiance).
    pub const FRIENDLY: u32 = 4251;
    /// Enemy (an allegiance).
    pub const ENEMY: u32 = 4252;
}

/// One ship a boat sank.
#[derive(Debug, Clone, PartialEq)]
pub struct KillLine {
    /// The ship's name.
    pub name: String,
    /// Its class.
    pub class: String,
    /// Merchant, warship, ...
    pub category: ShipCategory,
    /// Its side.
    pub side: Side,
    /// Tons.
    pub tonnage: f64,
    /// The renown its class awards.
    pub renown: f64,
    /// When it sank.
    pub tick: Tick,
}

/// One seated boat's results.
#[derive(Debug, Clone, PartialEq)]
pub struct SeatResult {
    /// The player.
    pub player: PlayerId,
    /// The boat.
    pub unit: UnitId,
    /// The boat's class.
    pub boat: String,
    /// Still afloat.
    pub alive: bool,
    /// The ships it sank, in order.
    pub kills: Vec<KillLine>,
}

impl SeatResult {
    /// Total tons of the merchants (and anything not a warship) sunk.
    pub fn merchant_tons(&self) -> f64 {
        self.kills
            .iter()
            .filter(|k| k.category != ShipCategory::Warship)
            .map(|k| k.tonnage)
            .sum()
    }

    /// Total tons of the warships sunk.
    pub fn warship_tons(&self) -> f64 {
        self.kills
            .iter()
            .filter(|k| k.category == ShipCategory::Warship)
            .map(|k| k.tonnage)
            .sum()
    }

    /// Total renown of the kills.
    pub fn renown(&self) -> f64 {
        self.kills.iter().map(|k| k.renown).sum()
    }
}

/// Every seat's results in `state` (seat order).
pub fn of_state(state: &SimState, seats: &[Seat]) -> Vec<SeatResult> {
    seats
        .iter()
        .map(|s| {
            let unit = UnitId(s.unit);
            let kills = Debriefing::of_boat(state, None, unit)
                .map(|d| {
                    d.kills
                        .iter()
                        .zip(d.kill_awards.iter().chain(std::iter::repeat(&0.0)))
                        .filter(|(k, _)| k.kind != opensh_sim::UnitKind::Aircraft)
                        .map(|(k, &renown)| KillLine {
                            name: k.name.clone(),
                            class: k.class.clone(),
                            category: k.category,
                            side: k.side,
                            tonnage: k.tonnage,
                            renown,
                            tick: k.tick,
                        })
                        .collect()
                })
                .unwrap_or_default();
            SeatResult {
                player: s.player,
                unit,
                boat: state
                    .units
                    .get(unit.index())
                    .map(|_| state.class_of(unit).name.clone())
                    .unwrap_or_default(),
                alive: state.units.get(unit.index()).is_some_and(|u| u.alive),
                kills,
            }
        })
        .collect()
}

/// The mission clock at `tick` as the message log words it (`HH:MM`: the battle's start
/// date and time plus the elapsed time, [`MissionInfo::time_at`]).
pub fn clock_text(clock: &MissionInfo, tick: Tick) -> String {
    let t = clock.time_at(tick.seconds());
    format!("{:02}:{:02}", t.hour, t.minute)
}

/// What the pages' words come from: the data's menu strings, the captains' names, the
/// game's time of a tick.
pub struct Words<'a> {
    /// A menu string by id.
    pub string: &'a dyn Fn(u32) -> String,
    /// A player's name.
    pub captain: &'a dyn Fn(PlayerId) -> String,
    /// The mission clock's time of a tick, as the game words it ([`clock_text`]).
    pub time: &'a dyn Fn(Tick) -> String,
}

impl std::fmt::Debug for Words<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Words").finish_non_exhaustive()
    }
}

/// The results page's rows: one per ship sunk; a captain without a kill has one row
/// without a ship ("No sinking").
pub fn results_model(results: &[SeatResult], words: &Words<'_>) -> ResultsModel {
    let mut rows = Vec::new();
    for r in results {
        let captain = (words.captain)(r.player);
        if r.kills.is_empty() {
            rows.push(ResultRow {
                captain,
                boat: r.boat.clone(),
                ..ResultRow::default()
            });
            continue;
        }
        for k in &r.kills {
            let ship_type = match k.category {
                ShipCategory::Merchant => (words.string)(strings::MERCHANT),
                ShipCategory::Warship => (words.string)(strings::WARSHIP),
                _ => k.class.clone(),
            };
            let allegiance = (words.string)(match k.side {
                Side::Axis => strings::FRIENDLY,
                Side::Allies => strings::ENEMY,
                Side::Neutral => strings::NEUTRAL,
            });
            rows.push(ResultRow {
                captain: captain.clone(),
                boat: r.boat.clone(),
                ship: Some(k.name.clone()),
                ship_type,
                tonnage: k.tonnage.round().max(0.0) as u32,
                renown: k.renown.round() as i32,
                allegiance,
                time: (words.time)(k.tick),
            });
        }
    }
    ResultsModel { rows }
}

/// The ranking: per captain, the totals, the most renown first.
pub fn ranking_model(results: &[SeatResult], words: &Words<'_>) -> RankingModel {
    let mut rows: Vec<RankRow> = results
        .iter()
        .map(|r| RankRow {
            captain: (words.captain)(r.player),
            boat: r.boat.clone(),
            merchant_tons: r.merchant_tons().round().max(0.0) as u32,
            warship_tons: r.warship_tons().round().max(0.0) as u32,
            renown: r.renown().round() as i32,
        })
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.renown));
    RankingModel { rows }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kill(category: ShipCategory, side: Side, tonnage: f64, renown: f64) -> KillLine {
        KillLine {
            name: "Ship".into(),
            class: "Class".into(),
            category,
            side,
            tonnage,
            renown,
            tick: Tick(1200),
        }
    }

    #[test]
    fn the_kill_time_is_the_mission_clock_not_the_elapsed_time() {
        use opensh_core::astro::UtcDateTime;
        let clock = MissionInfo {
            start: UtcDateTime::new(1941, 6, 2, 23, 30, 0.0).unwrap(),
            origin_lat_lon: (0.0, 0.0),
            clock_offset_h: 0,
        };
        // 20 ticks a second: the start, then an hour later (past midnight).
        assert_eq!(clock_text(&clock, Tick(0)), "23:30");
        assert_eq!(clock_text(&clock, Tick(20 * 3600)), "00:30");
        assert_eq!(clock_text(&clock, Tick(20 * 60 * 5)), "23:35");
    }

    #[test]
    fn rows_per_sinking_and_totals_per_captain() {
        let results = vec![
            SeatResult {
                player: PlayerId(0),
                unit: UnitId(3),
                boat: "SSTypeVIIC".into(),
                alive: true,
                kills: vec![
                    kill(ShipCategory::Merchant, Side::Allies, 5000.4, 50.0),
                    kill(ShipCategory::Warship, Side::Allies, 1200.0, 120.0),
                ],
            },
            SeatResult {
                player: PlayerId(1),
                unit: UnitId(4),
                boat: "SSTypeIXB".into(),
                alive: false,
                kills: vec![],
            },
        ];
        let string = |id: u32| format!("s{id}");
        let captain = |p: PlayerId| format!("captain {}", p.0);
        let time = |t: Tick| format!("{}", t.0);
        let words = Words {
            string: &string,
            captain: &captain,
            time: &time,
        };
        let page = results_model(&results, &words);
        assert_eq!(page.rows.len(), 3);
        assert_eq!(page.rows[0].ship_type, "s822");
        assert_eq!(page.rows[0].allegiance, "s4252");
        assert_eq!(page.rows[0].tonnage, 5000);
        assert_eq!(page.rows[1].ship_type, "s821");
        assert_eq!(page.rows[2].ship, None);
        assert_eq!(page.rows[2].captain, "captain 1");
        assert_eq!(page.rows[0].time, "1200");
        let rank = ranking_model(&results, &words);
        assert_eq!(rank.rows[0].captain, "captain 0");
        assert_eq!(rank.rows[0].merchant_tons, 5000);
        assert_eq!(rank.rows[0].warship_tons, 1200);
        assert_eq!(rank.rows[0].renown, 170);
        assert_eq!(rank.rows[1].renown, 0);
    }
}
