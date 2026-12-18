//! Headquarters' replies to the patrol's sinkings, graded by tonnage (the packs' "BdU
//! messages", *data*: `data/Menu/<lang>_menu.txt` 4835–4850, whose comments give the
//! grades: a new tonnage category of the patrol at 20 000, 40 000, 60 000, 80 000 and
//! 100 000 t; a single sinking over 15 000, 10 000 or 2 000 t; a neutral or friendly ship
//! sunk). Stock has none of these lines and gets no replies ([`super::requests::CareerSwitches`]).
//! When they come is ours: as the sinking is counted, the category line first. A status
//! report is answered by the patrol's whole tonnage ([`status_reply`]).

use std::ops::Range;

use crate::time::CampaignTime;
use crate::world::{WorldTexts, roll_line};

/// The tonnage-category lines (4838 for 20 000 t … 4842 for 100 000 t).
pub const TONNAGE_LINES: Range<u32> = 4838..4843;
/// The patrol tonnage at which each category line is due (*data*: the lines' comments).
pub const CATEGORIES_T: [f64; 5] = [20_000.0, 40_000.0, 60_000.0, 80_000.0, 100_000.0];
/// Lines for one sinking, by the ship's tonnage (more than; *data*: the comments).
const SINKING_LINES: [(f64, std::ops::RangeInclusive<u32>); 3] = [
    (15_000.0, 4843..=4844),
    (10_000.0, 4845..=4846),
    (2_000.0, 4847..=4850),
];
/// The reprimand for a neutral or friendly ship sunk.
pub const WRONG_SHIP: u32 = 4835;

/// The categories reached by a patrol tonnage.
pub fn category(tonnage: f64) -> usize {
    CATEGORIES_T.iter().filter(|c| tonnage >= **c).count()
}

/// Headquarters' replies to one sinking of `tons` that brings the patrol from `before` to
/// `after` tonnage (`wrong`: a neutral or friendly ship); `n` numbers the reply for the
/// line roll.
pub fn replies(
    texts: &WorldTexts,
    seed: u64,
    n: u64,
    tons: f64,
    before: f64,
    after: f64,
    wrong: bool,
) -> Vec<String> {
    if wrong {
        return texts
            .get(WRONG_SHIP)
            .map(|l| texts.hq_line(&l))
            .into_iter()
            .collect();
    }
    let mut out = Vec::new();
    let (from, to) = (category(before), category(after));
    if to > from {
        let id = TONNAGE_LINES.start + to as u32 - 1;
        out.extend(texts.get(id));
    } else if let Some((_, ids)) = SINKING_LINES.iter().find(|(t, _)| tons > *t) {
        let l = roll_line(texts, ids.clone(), seed, n);
        if !l.is_empty() {
            out.push(l);
        }
    }
    out.into_iter().map(|l| texts.hq_line(&l)).collect()
}

/// The packs' "occasional communications" (4851–4858): headquarters' plain
/// acknowledgements (*data*: the block's comment).
pub const ACKNOWLEDGEMENTS: std::ops::RangeInclusive<u32> = 4851..=4858;

/// Headquarters' acknowledgement of a weather report, with the next news in 24 h (both packs;
/// stock has no such line): the acknowledgement that names the weather news.
pub const WEATHER_ACK: u32 = 4853;

/// Headquarters' reply to a weather report (*our choice*: the acknowledgement line that
/// names weather news, [`WEATHER_ACK`]); `None` where the set lacks it (stock). The report
/// changes nothing else.
pub fn weather_reply(texts: &WorldTexts) -> Option<String> {
    // A plain log entry: no sender, no radio heading (twoteam/crew_reports_spec_two_team.md
    // 8.3 (A)).
    texts.get(WEATHER_ACK)
}

/// Headquarters' reply to a status report of a patrol that has sunk `tonnage` so far (the
/// register's OAE description: graded by the tonnage of the whole patrol): the line of the
/// patrol's tonnage category (4838–4842), below the first category a rolled
/// acknowledgement (4851–4858; which lines answer a small tonnage is *ours*). `None`
/// where the set has none of the lines (stock).
pub fn status_reply(texts: &WorldTexts, seed: u64, n: u64, tonnage: f64) -> Option<String> {
    let cat = category(tonnage);
    let line = if cat > 0 {
        texts.get(TONNAGE_LINES.start + cat as u32 - 1)
    } else {
        Some(roll_line(texts, ACKNOWLEDGEMENTS, seed, n)).filter(|l| !l.is_empty())
    }?;
    Some(texts.hq_line(&line))
}

/// The status report's reply for a patrol without tonnage ("Be more aggressive!", string
/// 4197 in every set; the packs word it their own way).
pub const STATUS_NO_TONNAGE: u32 = 4197;
/// The status report's reply for a patrol with tonnage ("Keep up the good work!", 4198).
pub const STATUS_WITH_TONNAGE: u32 = 4198;
/// At most one status report is answered per this many minutes
/// (twoteam/behaviour_spec_two_team.md 4.15 (A)).
pub const STATUS_INTERVAL_MIN: i64 = 120;
/// The reply comes this many minutes after the report (lowest, highest; the same spec
/// item, A).
pub const STATUS_DELAY_MIN: (f64, f64) = (10.0, 60.0);

/// Headquarters' reply to the player's contact report is checked this often (seconds of game
/// time at every time compression: a raised compression brings the reply sooner in real
/// time only; twoteam/behaviour_spec_two_team.md 4.15 (A), rounds 7 and 9).
pub const CONTACT_REPLY_CHECK_S: f64 = 91.0;
/// The first check that can answer is the first at 11 whole minutes or more after the
/// latest contact report; nothing else lets a reply through sooner (minutes; 4.15 (A),
/// round 9).
pub const CONTACT_REPLY_FIRST_MIN: f64 = 11.0;
/// Each check from then on answers with this chance (4.15 (A): 3 in 100).
pub const CONTACT_REPLY_CHANCE: f64 = 0.03;
/// From this long after the report the next check always answers, with the plain
/// acknowledgement (minutes; 4.15 (A): six hours).
pub const CONTACT_REPLY_FORCED_MIN: f64 = 360.0;

/// When headquarters answers a contact report sent at `t` (`seed` varies the draw): the
/// minutes after the report and whether it is the forced reply of the six-hour limit, which is
/// always the plain acknowledgement (twoteam/behaviour_spec_two_team.md 4.15 (A), round 7).
/// The checks fall every [`CONTACT_REPLY_CHECK_S`] after the report (the check's phase against
/// the report is ours); from [`CONTACT_REPLY_FIRST_MIN`] on each answers with
/// [`CONTACT_REPLY_CHANCE`]; the first such check at about 12 minutes, the median about 46
/// minutes, the mean about 52.
pub fn contact_reply_delay(seed: u64, t: CampaignTime) -> (f64, bool) {
    let step = CONTACT_REPLY_CHECK_S / 60.0;
    let first = (CONTACT_REPLY_FIRST_MIN / step).ceil();
    let forced = (CONTACT_REPLY_FORCED_MIN / step).ceil();
    let mut x =
        (seed ^ (t.0 as u64).rotate_left(17) ^ 0xC0A7_AC7E).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 29;
    // A share in (0, 1]: the checks that fail before one answers, geometrically.
    let u = ((x >> 11) as f64 + 1.0) / (1u64 << 53) as f64;
    let misses = (u.ln() / (1.0 - CONTACT_REPLY_CHANCE).ln()).floor();
    let k = first + misses;
    if k >= forced {
        (forced * step, true)
    } else {
        (k * step, false)
    }
}

/// Headquarters' delayed answers to status reports: one per two hours, 10 to 60 minutes
/// after the report, by whether the patrol has sunk anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct StatusReplies {
    /// When the last answered report was sent.
    pub last: Option<CampaignTime>,
    /// When the reply to it is due.
    pub due: Option<CampaignTime>,
}

impl StatusReplies {
    /// A status report is sent at `t` (`seed` varies the delay): schedules its reply unless
    /// one is waiting or the last answered report is less than two hours old. Returns
    /// whether a reply will follow.
    pub fn sent(&mut self, t: CampaignTime, seed: u64) -> bool {
        if self.due.is_some() || self.last.is_some_and(|l| t.0 - l.0 < STATUS_INTERVAL_MIN) {
            return false;
        }
        let mut x = (seed ^ t.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        x ^= x >> 29;
        let share = (x.wrapping_mul(0xBF58_476D_1CE4_E5B9) >> 40) as f64 / (1u64 << 24) as f64;
        let (lo, hi) = STATUS_DELAY_MIN;
        self.last = Some(t);
        self.due = Some(t.plus_minutes(lo + (hi - lo) * share));
        true
    }

    /// The reply, once due at `t`: the line for a patrol with (`tonnage`) or without
    /// tonnage, `None` before it is due or where the set lacks the line.
    pub fn due(&mut self, t: CampaignTime, tonnage: bool, texts: &WorldTexts) -> Option<String> {
        if self.due.is_none_or(|d| t.0 < d.0) {
            return None;
        }
        self.due = None;
        let id = if tonnage {
            STATUS_WITH_TONNAGE
        } else {
            STATUS_NO_TONNAGE
        };
        texts.get(id).map(|l| texts.hq_line(&l))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::menu::StringTable;

    #[test]
    fn status_reply_grades_the_patrol() {
        let t = WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n4193=BdU\r\n4838=Results noted (a).\t; 20000- 40000t\r\n4840=Results noted (b).\r\n\
              4851=Noted.\r\n",
        ));
        assert_eq!(
            status_reply(&t, 1, 0, 25_000.0).as_deref(),
            Some("BdU: Results noted (a).")
        );
        assert_eq!(
            status_reply(&t, 1, 0, 65_000.0).as_deref(),
            Some("BdU: Results noted (b).")
        );
        assert_eq!(status_reply(&t, 1, 0, 0.0).as_deref(), Some("BdU: Noted."));
        assert!(status_reply(&WorldTexts::default(), 1, 0, 50_000.0).is_none());
    }

    #[test]
    fn weather_reply_only_where_the_set_has_the_line() {
        let t = WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n4193=BdU\r\n4853=Weather noted.\r\n",
        ));
        // A plain log entry, no sender (twoteam/crew_reports_spec_two_team.md 8.3 (A)).
        assert_eq!(weather_reply(&t).as_deref(), Some("Weather noted."));
        assert!(weather_reply(&WorldTexts::default()).is_none());
    }

    #[test]
    fn replies_follow_the_grades() {
        let t = WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n4193=BdU\r\n4835=Enemies only.\r\n4838=Results noted (c).\t; 20000- 40000t\r\n\
              4843=Results noted (d).\r\n4844=Results noted (e).\r\n",
        ));
        assert_eq!(
            replies(&t, 1, 0, 9000.0, 15_000.0, 24_000.0, false),
            vec!["BdU: Results noted (c).".to_string()]
        );
        assert_eq!(replies(&t, 1, 0, 16_000.0, 0.0, 16_000.0, false).len(), 1);
        assert!(replies(&t, 1, 0, 1_000.0, 0.0, 1_000.0, false).is_empty());
        assert_eq!(
            replies(&t, 1, 0, 1.0, 0.0, 1.0, true),
            vec!["BdU: Enemies only.".to_string()]
        );
        assert!(replies(&WorldTexts::default(), 1, 0, 30_000.0, 0.0, 30_000.0, false).is_empty());
    }

    #[test]
    fn contact_replies_come_from_eleven_minutes_and_by_six_hours() {
        let t0 = CampaignTime(10_000);
        let d: Vec<(f64, bool)> = (0..4000u64).map(|s| contact_reply_delay(s, t0)).collect();
        assert!(d.iter().all(|&(m, _)| (11.0..=361.0).contains(&m)));
        let mut m: Vec<f64> = d.iter().map(|x| x.0).collect();
        m.sort_by(f64::total_cmp);
        // Half within about 35 minutes past the first check; the mean about 52.
        let median = m[m.len() / 2];
        let mean = m.iter().sum::<f64>() / m.len() as f64;
        assert!((40.0..52.0).contains(&median), "{median}");
        assert!((50.0..62.0).contains(&mean), "{mean}");
        // The forced reply is rare (about 1 in 1000) and always at the six-hour limit.
        let forced = d.iter().filter(|x| x.1).count();
        assert!(forced < 20, "{forced}");
        assert!(d.iter().filter(|x| x.1).all(|x| x.0 >= 360.0));
        assert_eq!(contact_reply_delay(3, t0), contact_reply_delay(3, t0));
    }

    #[test]
    fn status_replies_come_late_and_once_per_two_hours() {
        let t = WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n4193=BdU\r\n4197=More!\r\n4198=Well done.\r\n",
        ));
        let mut s = StatusReplies::default();
        let t0 = CampaignTime(10_000);
        assert!(s.sent(t0, 7));
        let due = s.due.unwrap();
        assert!((10..=60).contains(&(due.0 - t0.0)));
        assert!(!s.sent(t0.plus_minutes(5.0), 7), "one reply waits");
        assert_eq!(s.due(t0.plus_minutes(5.0), false, &t), None);
        assert_eq!(s.due(due, false, &t).as_deref(), Some("BdU: More!"));
        // Within two hours of the last report: no new reply.
        assert!(!s.sent(t0.plus_minutes(119.0), 7));
        assert!(s.sent(t0.plus_minutes(120.0), 7));
        let due = s.due.unwrap();
        assert_eq!(s.due(due, true, &t).as_deref(), Some("BdU: Well done."));
    }
}
