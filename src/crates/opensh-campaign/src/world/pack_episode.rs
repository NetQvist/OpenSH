//! The wolfpack episode (OAE and GWX; twoteam/behaviour_spec_two_team.md 4.14 (A)): the
//! player's contact reports of one convoy are a shadowing episode that either forms a pack
//! whole or fails whole. There is no roll per boat and no boat lost on the way.
//!
//! - The report that opens an episode (none running, or more than a day since the previous
//!   report) rolls the opening chance ([`pack_gate::opens`]: 80 % / 40 % by sea area, halved in
//!   the window's early and late parts). A failed roll is answered with an "attack alone" line
//!   and starts the three-day wait; the never-rules ([`pack_gate::refused`]: the estimated
//!   speed over 13 kt, a storm, the wait) start nothing and no wait.
//! - A success draws how many reports the episode takes (2 to 24, the first included) and
//!   whether it will fail to gather at the end (by the date, [`pack_gate::will_fail_chance`]).
//! - Every later report counts one; each may call the pack off ([`pack_gate::call_off_chance`]:
//!   the wind and the gap since the previous report) with a "low on fuel" or weather line.
//! - When the number is reached a pack marked to fail ends with one of the "disbanded" lines;
//!   else, below a storm, the waiting boats are placed at once and headquarters says the pack
//!   has assembled; in a storm the episode goes on, report by report. With no waiting boat to
//!   place the answer is a call-off line.
//! - Every end of an episode starts the three-day wait ([`WorldOrders::episode_end`]).
//!
//! Which waiting boats there are is our reading: the friendly boats within
//! [`JOIN_RANGE_M`] of the contact (`open-values`).

use opensh_core::coords::{GeoPos, WorldPos};

use super::orders::{JOIN_RANGE_M, OrderEvent, Pack, PackBoat, WorldOrders, line};
use super::pack_gate::{self, PackConditions};
use super::reports::{ContactReport, FriendlyBoat};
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
    /// may call off or place the pack. Headquarters' answer is queued
    /// ([`OrderEvent::Answered`]); empty when the report starts nothing (the game then
    /// acknowledges it, 4196).
    pub(super) fn pack_report(
        &mut self,
        r: &ContactReport,
        boat: GeoPos,
        friends: &[FriendlyBoat],
        texts: &WorldTexts,
    ) -> Vec<OrderEvent> {
        let t = r.at;
        let running = self.episode.take().filter(|e| {
            (t.minutes_since(e.last_report) as f64) <= pack_gate::NEW_EPISODE_AFTER_MIN
        });
        let answer = match running {
            Some(e) => self.continue_episode(e, r, boat, friends, texts),
            None => self.open_episode(r, texts),
        };
        match answer {
            Some(text) => {
                self.radio(t, text);
                let mut out = vec![OrderEvent::Answered];
                out.extend(self.due(t));
                out
            }
            None => Vec::new(),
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
        let now = PackConditions {
            at: self.conditions.at,
            ..self.conditions
        };
        if pack_gate::refused(t, self.episode_end, now, self.rules.storm_wind, r.speed_kn) {
            return None;
        }
        let n = self.episodes;
        self.episodes += 1;
        let site_open = self.sea.is_open(r.position, self.rules.open_sea_m);
        if !(site_open && pack_gate::opens(self.seed, n, t, now.at)) {
            self.end_episode(t);
            return Some(line(texts, text_ids::ATTACK_ALONE, self.seed, n * 4));
        }
        let draw = Roll::new(self.seed, Purpose::PackEpisode, &[n]);
        let (lo, hi) = pack_gate::REPORTS;
        self.episode = Some(Episode {
            last_report: t,
            reports: 1,
            needed: lo + (draw.u64(0) % u64::from(hi - lo + 1)) as u32,
            will_fail: draw.unit(1) < pack_gate::will_fail_chance(t),
        });
        Some(line(texts, text_ids::FIRST_REPORT, self.seed, n * 4 + 1))
    }

    /// A report in a running episode `e`.
    fn continue_episode(
        &mut self,
        mut e: Episode,
        r: &ContactReport,
        boat: GeoPos,
        friends: &[FriendlyBoat],
        texts: &WorldTexts,
    ) -> Option<String> {
        let t = r.at;
        let n = self.episodes;
        e.reports += 1;
        let gap = t.minutes_since(e.last_report) as f64;
        e.last_report = t;
        let call_off = pack_gate::call_off_chance(self.conditions.wind, gap);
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
        if self.conditions.wind >= self.rules.storm_wind {
            // Too rough: the episode goes on, report by report.
            self.episode = Some(e);
            return Some(hold);
        }
        let placed = self.place_pack(r, boat, friends);
        self.end_episode(t);
        if placed == 0 {
            return Some(call(self, text_ids::PACK_CALL_OFF));
        }
        Some(line(texts, text_ids::PACK_ASSEMBLED, self.seed, n * 64 + 2))
    }

    /// Sets the waiting boats (the friendly boats near the contact, up to four) straight to
    /// their places 25 km from the player's boat on the open order of the reported group;
    /// returns how many were placed.
    fn place_pack(&mut self, r: &ContactReport, boat: GeoPos, friends: &[FriendlyBoat]) -> usize {
        let Some(order) = self
            .orders
            .iter_mut()
            .find(|o| o.open() && o.group == r.group)
        else {
            return 0;
        };
        let mut waiting: Vec<&FriendlyBoat> = friends
            .iter()
            .filter(|f| f.position.horizontal_distance(r.position) <= JOIN_RANGE_M)
            .collect();
        waiting.sort_by(|a, b| {
            let da = a.position.horizontal_distance(r.position);
            let db = b.position.horizontal_distance(r.position);
            da.total_cmp(&db).then_with(|| a.name.cmp(&b.name))
        });
        waiting.truncate(pack_gate::MAX_BOATS);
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
