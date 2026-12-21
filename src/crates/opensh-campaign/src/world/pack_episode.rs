//! The wolfpack episode (OAE and GWX; twoteam/behaviour_spec_two_team.md 4.14 (A)): the
//! player's contact reports of one convoy are a shadowing episode that either forms a pack
//! whole or fails whole. There is no roll per boat and no boat lost on the way.
//!
//! - The report that opens an episode (none running, or more than a day since the previous
//!   report) rolls the opening chance ([`pack_gate::opens`]: 80 % / 40 % by sea area, halved in
//!   the window's early and late parts). A failed roll is answered with an "attack alone" line
//!   and starts the three-day wait; the never-rules ([`pack_gate::refused`]: the estimated
//!   speed over 13 kt, the wait) start nothing and no wait. The wind refuses nothing.
//! - A success draws how many reports the episode takes ([`super::PackRules::reports`]: 2 to
//!   24, 2 to 12 with the packs' fewer-reports option; the first included) and whether it will
//!   fail to gather at the end (by the date, [`pack_gate::will_fail_chance`]).
//! - Every report, the opening one included, may call the pack off
//!   ([`pack_gate::call_off_chance`]: the wind and the gap since the episode's previous report;
//!   the opening report has none, so it takes the wind's points only) with a "low on fuel" or
//!   weather line. Every later report counts one.
//! - When the number is reached a pack marked to fail ends with one of the "disbanded" lines;
//!   else, at night outside the heaviest fog ([`pack_gate::may_place`]), the waiting boats are
//!   placed at once and headquarters says the pack has assembled; by day or in the heaviest
//!   fog the episode goes on, report by report, until a report may place it or the
//!   [`pack_gate::FORCED_LAUNCH_REPORTS`]th report places it whatever the light and the fog.
//!   With no waiting boat to place the answer is a call-off line.
//! - Every end of an episode starts the three-day wait ([`WorldOrders::episode_end`]).
//!
//! The waiting boats are the reserve list ([`WorldOrders::reserve`]: the data's units parked
//! at one spot off the map, listed when the world is built); each pack takes up to four, the
//! last listed first, and distance to the contact plays no part. With none left the opening
//! roll answers "attack alone" (twoteam/answers_round5_misc.md B 4.14 (A); that a new
//! patrol's list is made again on loading is A?).

use opensh_core::coords::{GeoPos, WorldPos};

use super::orders::{OrderEvent, Pack, PackBoat, WorldOrders, line};
use super::pack_gate;
use super::reports::ContactReport;
use super::{WorldTexts, text_ids};
use crate::rng::{Purpose, Roll};
use crate::time::CampaignTime;

/// A running shadowing episode (saved with the orders).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Episode {
    /// The time of the previous report.
    pub last_report: CampaignTime,
    /// Reports so far, the opening one included.
    pub reports: u32,
    /// Reports the episode takes before the pack is placed.
    pub needed: u32,
    /// The pack will fail to gather when the number is reached.
    pub will_fail: bool,
}

impl WorldOrders {
    /// The player's contact report `r` in the pack episode: opens one, or counts one more and
    /// may call off or place the pack. The decision is taken now (the boats are placed at
    /// once); headquarters' answer is handed back ([`OrderEvent::Reply`]) for the game to hold
    /// until headquarters replies to the report (twoteam/behaviour_spec_two_team.md 4.14,
    /// 4.15 (A), round 7); empty when the report starts nothing (the game then acknowledges
    /// it, 4196).
    pub(super) fn pack_report(
        &mut self,
        r: &ContactReport,
        boat: GeoPos,
        texts: &WorldTexts,
    ) -> Vec<OrderEvent> {
        let t = r.at;
        let running = self.episode.take().filter(|e| {
            (t.minutes_since(e.last_report) as f64) <= pack_gate::NEW_EPISODE_AFTER_MIN
        });
        let answer = match running {
            Some(e) => self.continue_episode(e, r, boat, texts),
            None => self.open_episode(r, texts),
        };
        match answer {
            Some(text) if !text.is_empty() => vec![OrderEvent::Reply(text)],
            _ => Vec::new(),
        }
    }

    /// The episode ends at `t` (the wait starts).
    fn end_episode(&mut self, t: CampaignTime) {
        self.episode = None;
        self.episode_end = Some(t);
    }

    /// A report with no episode running: the opening roll.
    fn open_episode(&mut self, r: &ContactReport, texts: &WorldTexts) -> Option<String> {
        let t = r.at;
        let now = self.conditions;
        if pack_gate::refused(t, self.episode_end, r.speed_kn) {
            return None;
        }
        let n = self.episodes;
        self.episodes += 1;
        let site_open = self.sea.is_open(r.position, self.rules.open_sea_m);
        if !(site_open && !self.reserve.is_empty() && pack_gate::opens(self.seed, n, t, now.at)) {
            self.end_episode(t);
            return Some(line(texts, text_ids::ATTACK_ALONE, self.seed, n * 4));
        }
        let draw = Roll::new(self.seed, Purpose::PackEpisode, &[n]);
        let e = Episode {
            last_report: t,
            reports: 1,
            needed: pack_gate::draw_reports(self.rules.reports, draw.u64(0)),
            will_fail: draw.unit(1) < pack_gate::will_fail_chance(t),
        };
        // The opening report's call-off: the wind's points only, no gap (it has no previous
        // report in the episode).
        let call_off = pack_gate::call_off_chance(now.wind, None);
        let roll = Roll::new(self.seed, Purpose::PackCallOff, &[n, u64::from(e.reports)]);
        if roll.unit(0) < call_off {
            self.end_episode(t);
            return Some(line(texts, text_ids::PACK_CALL_OFF, self.seed, n * 64 + 3));
        }
        self.episode = Some(e);
        Some(line(texts, text_ids::FIRST_REPORT, self.seed, n * 4 + 1))
    }

    /// A report in a running episode `e`.
    fn continue_episode(
        &mut self,
        mut e: Episode,
        r: &ContactReport,
        boat: GeoPos,
        texts: &WorldTexts,
    ) -> Option<String> {
        let t = r.at;
        let n = self.episodes;
        e.reports += 1;
        let gap = t.minutes_since(e.last_report) as f64;
        e.last_report = t;
        let call_off = pack_gate::call_off_chance(self.conditions.wind, Some(gap));
        let draw = Roll::new(self.seed, Purpose::PackCallOff, &[n, u64::from(e.reports)]);
        let call = |this: &WorldOrders, ids| line(texts, ids, this.seed, n * 64 + 3);
        if draw.unit(0) < call_off {
            self.end_episode(t);
            return Some(call(self, text_ids::PACK_CALL_OFF));
        }
        let hold = line(
            texts,
            text_ids::HOLD_CONTACT,
            self.seed,
            n * 64 + u64::from(e.reports),
        );
        if e.reports < e.needed {
            self.episode = Some(e);
            return Some(hold);
        }
        if e.will_fail {
            self.end_episode(t);
            return Some(call(self, text_ids::PACK_FAILS));
        }
        let forced = e.reports >= pack_gate::FORCED_LAUNCH_REPORTS;
        if !forced && !pack_gate::may_place(t, self.conditions) {
            // By day or in the heaviest fog: the episode goes on, report by report.
            self.episode = Some(e);
            return Some(hold);
        }
        let placed = self.place_pack(r, boat);
        self.end_episode(t);
        if placed == 0 {
            return Some(call(self, text_ids::PACK_CALL_OFF));
        }
        Some(line(texts, text_ids::PACK_ASSEMBLED, self.seed, n * 64 + 2))
    }

    /// Sets the waiting boats (up to four of the reserve list, the last listed first) straight
    /// to their places 25 km from the player's boat on the open order of the reported group;
    /// returns how many were placed.
    fn place_pack(&mut self, r: &ContactReport, boat: GeoPos) -> usize {
        let Some(order) = self
            .orders
            .iter_mut()
            .find(|o| o.open() && o.group == r.group)
        else {
            return 0;
        };
        let take = self.reserve.len().min(pack_gate::MAX_BOATS);
        let waiting: Vec<_> = self.reserve.split_off(self.reserve.len() - take);
        let waiting: Vec<_> = waiting.into_iter().rev().collect();
        if waiting.is_empty() {
            return 0;
        }
        let places = pack_gate::places(WorldPos::from_geo(boat), r.course_deg);
        order.pack = Pack {
            boats: waiting
                .iter()
                .enumerate()
                .map(|(i, f)| PackBoat {
                    name: f.name.clone(),
                    // No travel: the boat stands at its place at once.
                    arrives: r.at,
                    place: places[i % places.len()].0,
                })
                .collect(),
            assembled: true,
            failed: false,
        };
        order.pack.boats.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::orders::ReserveBoat;
    use crate::world::{ContactKind, ContactSize, Reporter};
    use opensh_formats::menu::StringTable;

    /// The player's boat (a convoy report 10 km east of it gives the order).
    fn boat() -> GeoPos {
        GeoPos::new(0.0, 50.0, 0.0)
    }

    /// Orders in the open North Atlantic (the sea area the gate reads: 80 %), six boats
    /// waiting, calm and clear.
    fn orders(seed: u64) -> WorldOrders {
        let mut o = WorldOrders::new(seed);
        o.conditions.at = GeoPos::new(-30.0, 50.0, 0.0);
        o.reserve = (1..=6)
            .map(|k| ReserveBoat {
                name: format!("Wolf{k}"),
                class: "SSTypeVIIF".into(),
            })
            .collect();
        o
    }

    /// The pack lines in our own words (the packs' ids).
    fn texts() -> WorldTexts {
        WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\n4863=Alone.\n4867=Hold on.\n4871=Keep sending.\n4881=Gathered.\n4885=No fuel.\n4889=Disbanded.\n",
        ))
    }

    fn report(at: CampaignTime) -> ContactReport {
        ContactReport {
            group: 42,
            at,
            position: WorldPos::from_geo(boat()).offset(glam::DVec3::new(10_000.0, 0.0, 0.0)),
            grid: "AN 1234".into(),
            course_deg: 90.0,
            speed_kn: 8.0,
            kind: ContactKind::Convoy,
            ships: 12,
            size: ContactSize::Medium,
            reporter: Reporter::Headquarters,
            warship: false,
        }
    }

    /// The answer to the player's report at `at`.
    fn send(o: &mut WorldOrders, at: CampaignTime) -> String {
        let ev = o.on_player_report(&report(at), boat(), &texts());
        ev.iter()
            .find_map(|e| match e {
                OrderEvent::Reply(s) => Some(s.clone()),
                _ => None,
            })
            .unwrap_or_default()
    }

    /// 1 December 1942 (the window's full chance) at `h:m` UTC; 30 W keeps about two hours
    /// behind, so 14:00 is noon there and 23:00 night.
    fn utc(h: u32, m: u32) -> CampaignTime {
        CampaignTime::from_ymd_hm(1942, 12, 1, h, m).unwrap()
    }

    /// Orders with the convoy's intercept order open and an episode that has had `reports`
    /// reports, the last 55 minutes before `next`, and takes `needed`.
    fn running(seed: u64, reports: u32, needed: u32, next: CampaignTime) -> WorldOrders {
        let mut o = orders(seed);
        o.on_report(&report(utc(0, 0)), boat(), &texts());
        assert!(o.open().is_some());
        o.episode = Some(Episode {
            last_report: next.plus_minutes(-55.0),
            reports,
            needed,
            will_fail: false,
        });
        o
    }

    fn placed(o: &WorldOrders) -> usize {
        o.orders[0].pack.boats.len()
    }

    #[test]
    fn the_report_count_is_drawn_from_the_profiles_range() {
        for range in [(2, 12), pack_gate::DEFAULT_REPORTS] {
            let mut drawn = Vec::new();
            for seed in 0..400 {
                let mut o = orders(seed);
                o.rules.reports = range;
                send(&mut o, utc(14, 0));
                if let Some(e) = &o.episode {
                    assert_eq!(e.reports, 1, "the opening report is the first");
                    drawn.push(e.needed);
                }
            }
            assert!(drawn.len() > 250, "{}", drawn.len());
            assert_eq!(drawn.iter().min(), Some(&range.0), "{range:?}");
            assert_eq!(drawn.iter().max(), Some(&range.1), "{range:?}");
        }
    }

    #[test]
    fn the_wind_refuses_no_report() {
        let mut opened = 0;
        for seed in 0..40 {
            let mut o = orders(seed);
            o.conditions.wind = 15.0;
            let line = send(&mut o, utc(14, 0));
            assert!(!line.is_empty(), "seed {seed}: the report is answered");
            assert!(o.episode.is_some() || o.episode_end.is_some());
            opened += usize::from(o.episode.is_some());
        }
        assert!(opened > 20, "{opened}");
    }

    #[test]
    fn the_pack_is_placed_only_at_night_outside_the_heaviest_fog() {
        let mut whole = 0;
        for seed in 0..40 {
            // The number reached by day: the episode goes on.
            let mut o = running(seed, 1, 2, utc(14, 0));
            let line = send(&mut o, utc(14, 0));
            if o.episode.is_none() {
                continue; // called off (2 %)
            }
            assert_eq!(line, "Keep sending.");
            assert_eq!(placed(&o), 0, "by day");
            assert_eq!(o.episode.as_ref().map(|e| e.reports), Some(2));
            // At night in the heaviest fog: still not.
            o.episode.as_mut().unwrap().last_report = utc(22, 5);
            o.conditions.fog = pack_gate::PLACE_FOG_LEVEL;
            send(&mut o, utc(23, 0));
            if o.episode.is_none() {
                continue;
            }
            assert_eq!(placed(&o), 0, "in the heaviest fog");
            // The fog lifts: the next report at night places the pack.
            o.conditions.fog = 1;
            let line = send(&mut o, utc(23, 55));
            if line == "No fuel." {
                continue;
            }
            assert_eq!(line, "Gathered.");
            assert_eq!(placed(&o), 4);
            assert!(o.episode.is_none() && o.episode_end == Some(utc(23, 55)));
            whole += 1;
        }
        assert!(whole > 30, "{whole}");
    }

    #[test]
    fn the_fiftieth_report_places_the_pack_by_day() {
        let mut forced = 0;
        for seed in 0..40 {
            let mut o = running(seed, 48, 2, utc(13, 0));
            let line = send(&mut o, utc(13, 0));
            if o.episode.is_none() {
                continue;
            }
            assert_eq!(line, "Keep sending.", "the 49th waits");
            o.episode.as_mut().unwrap().last_report = utc(13, 5);
            o.conditions.fog = pack_gate::PLACE_FOG_LEVEL;
            let line = send(&mut o, utc(14, 0));
            if line == "No fuel." {
                continue;
            }
            assert_eq!(line, "Gathered.", "seed {seed}");
            assert_eq!(placed(&o), 4);
            forced += 1;
        }
        assert!(forced > 30, "{forced}");
    }

    #[test]
    fn an_episodes_first_report_a_day_after_the_last_takes_no_gap_penalty() {
        let (mut opened, mut called) = (0, 0);
        for seed in 0..400 {
            // The last episode's last report was 25 hours ago: this report opens a new one.
            let mut o = running(seed, 5, 20, utc(14, 0));
            o.episode.as_mut().unwrap().last_report = utc(14, 0).plus_minutes(-25.0 * 60.0);
            match send(&mut o, utc(14, 0)).as_str() {
                "Hold on." => {
                    opened += 1;
                    assert_eq!(o.episode.as_ref().map(|e| e.reports), Some(1));
                }
                "No fuel." => called += 1,
                _ => {}
            }
        }
        // 2 % (calm): about 6 of some 320 openings, never most of them.
        let share = f64::from(called) / f64::from(opened + called);
        assert!(share < 0.06, "{called} of {}", opened + called);
    }
}
