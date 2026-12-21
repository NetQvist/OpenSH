//! Headquarters' radio answers to the player's reports
//! (`documentation/campaign/careers/requests-at-sea.md`, "Status report").
//!
//! - A status report gets exactly one answer, and it comes late ([`StatusReplies`]): from 10
//!   minutes after the report a check every 91 s of game time answers with 6 in 100, the
//!   check at 60 minutes always (*reference*; [`status_reply_delay`]). Stock answers with
//!   "Be more aggressive!" (4197) or "Keep up the good work!" (4198) by whether the patrol
//!   has sunk enemy tonnage ([`stock_status_answer`]). The packs (their menu strings carry
//!   the graded lines 4835–4862) choose the line by one seeded decision on the patrol's
//!   tonnage, the hull and the fuel ([`status_answer_kind`], [`status_answer`]).
//! - The contact report's answer timing ([`contact_reply_delay`]).
//! - OpenSH's own extra `hq_sinking_replies` (off in Faithful): a line as each sinking is
//!   counted ([`replies`]); without it nothing is sent on a sinking.

use std::ops::{Range, RangeInclusive};

use opensh_sim::tunables::{Tunable, Tunables};

use super::KillSide;
use crate::rng::{Purpose, Roll};
use crate::time::CampaignTime;
use crate::world::{WorldTexts, roll_line};

/// The tonnage-category lines (4838 for 20 000 t … 4842 for 100 000 t).
pub const TONNAGE_LINES: Range<u32> = 4838..4843;
/// The patrol tonnage at which each category line is due (*data*: the lines' comments).
pub const CATEGORIES_T: [f64; 5] = [20_000.0, 40_000.0, 60_000.0, 80_000.0, 100_000.0];
/// Lines for one sinking, by the ship's tonnage (more than; *data*: the comments).
const SINKING_LINES: [(f64, RangeInclusive<u32>); 3] = [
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

/// OpenSH's own extra `hq_sinking_replies` (off in Faithful): headquarters' replies to one
/// sinking of `tons` that brings the patrol from `before` to `after` tonnage (`wrong`: a
/// neutral or friendly ship); `n` numbers the reply for the line roll. The packs' lines
/// (*data*: `data/Menu/<lang>_menu.txt` 4835–4850, whose comments give the grades: a new
/// tonnage category of the patrol at 20 000 … 100 000 t; a single sinking over 15 000,
/// 10 000 or 2 000 t; a neutral or friendly ship sunk); when they come is ours. Stock has
/// none of the lines and gets none.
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
pub const ACKNOWLEDGEMENTS: RangeInclusive<u32> = 4851..=4858;

/// Headquarters' acknowledgement of a weather report, with the next news in 24 h (both packs;
/// stock has no such line): the acknowledgement that names the weather news.
pub const WEATHER_ACK: u32 = 4853;

/// Headquarters' reply to a weather report (*our choice*: the acknowledgement line that
/// names weather news, [`WEATHER_ACK`]); `None` where the set lacks it (stock). The report
/// changes nothing else.
pub fn weather_reply(texts: &WorldTexts) -> Option<String> {
    // A plain log entry: no sender, no radio heading.
    texts.get(WEATHER_ACK)
}

/// The status report's answer for a patrol without tonnage ("Be more aggressive!", string
/// 4197 in every set; the packs word it their own way).
pub const STATUS_NO_TONNAGE: u32 = 4197;
/// The status report's answer for a patrol with tonnage ("Keep up the good work!", 4198).
pub const STATUS_WITH_TONNAGE: u32 = 4198;
/// The status report's answer for a boat without torpedoes ("Return to base!", 4199),
/// whatever she has sunk.
pub const STATUS_NO_TORPEDOES: u32 = 4199;
/// At most one status report is answered per this many minutes
/// (`documentation/open-values/career.md`).
pub const STATUS_INTERVAL_MIN: i64 = 120;
/// The status answer is checked this often (seconds of game time, *reference*).
pub const STATUS_REPLY_CHECK_S: f64 = 91.0;
/// The first check that can answer is the first at this many minutes or more after the
/// report (*reference*).
pub const STATUS_REPLY_FIRST_MIN: f64 = 10.0;
/// Each check from then on answers with this chance (*reference*: 6 in 100).
pub const STATUS_REPLY_CHANCE: f64 = 0.06;
/// The first check at this many minutes or more after the report always answers
/// (*reference*).
pub const STATUS_REPLY_FORCED_MIN: f64 = 60.0;

/// The packs' status answer: 1 in this many is "Error in transmission!" (4836, *reference*).
pub const TRANSMISSION_ERROR_ONE_IN: u32 = 16;
/// The packs' "transmission error" line.
pub const TRANSMISSION_ERROR: u32 = 4836;
/// The packs' hull line; neither pack's strings have it, so [`FUEL_TROUBLE_LINE`] stands in.
pub const HULL_TROUBLE_LINE: u32 = 4834;
/// The packs' fuel line ("Start return!"), also the hull line's stand-in.
pub const FUEL_TROUBLE_LINE: u32 = 4837;
/// The tonnage step of the status answer's classes (t, *reference*).
pub const CLASS_STEP_T: f64 = 20_000.0;
/// Below this patrol tonnage the class is 0 (t, *reference*).
pub const CLASS_FLOOR_T: f64 = 1_000.0;
/// The highest class (*reference*).
pub const CLASS_MAX: u32 = 6;
/// The graded lines by patrol tonnage under the first class line (at least; *reference*).
const GRADES: [(f64, RangeInclusive<u32>); 3] = [
    (15_000.0, 4843..=4844),
    (10_000.0, 4845..=4846),
    (5_000.0, 4847..=4850),
];
/// Under this patrol tonnage the answer is an acknowledgement (t, *reference*); from it up
/// to the lowest grade the smallest grade's lines come with [`HqReplyRules::small_band_share`].
pub const SMALL_BAND_T: f64 = 2_000.0;
/// The packs' encouragement lines ("results must improve", 4859–4862).
pub const ENCOURAGEMENTS: RangeInclusive<u32> = 4859..=4862;

/// The packs' status-answer rules the data cannot express (the profile's `[HQ REPLIES]`,
/// read by the game, `opensh::profile::world_rules`). The defaults are OAE's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HqReplyRules {
    /// With tonnage under the first class line, 1 in this many answers is a plain
    /// acknowledgement (`AcknowledgementOneIn`; *reference*: OAE 8, GWX 4).
    pub acknowledgement_one_in: u32,
    /// From 2 000 t to the lowest grade the grade's lines come with this chance, else an
    /// acknowledgement (`SmallBandShare`; *reference*: OAE 3/4, GWX 1/2).
    pub small_band_share: f64,
    /// The hull integrity below which the boat is in trouble (`HullTrouble`); `None`: the
    /// tunable `hq.hull_trouble`.
    pub hull_trouble: Option<f64>,
    /// The fuel share below which the boat is in trouble (`FuelTrouble`); `None`: the
    /// tunable `hq.fuel_trouble`.
    pub fuel_trouble: Option<f64>,
}

impl Default for HqReplyRules {
    fn default() -> Self {
        HqReplyRules {
            acknowledgement_one_in: 8,
            small_band_share: 0.75,
            hull_trouble: None,
            fuel_trouble: None,
        }
    }
}

impl HqReplyRules {
    /// The hull and fuel limits of "in trouble": a run's override of the tunables
    /// `hq.hull_trouble` / `hq.fuel_trouble` first, then the profile's keys, then the
    /// tunables' defaults (*guess*).
    pub fn trouble_limits(&self, tunables: &Tunables) -> (f64, f64) {
        let pick = |id: Tunable, profile: Option<f64>| {
            tunables
                .overrides()
                .find(|(t, _)| *t == id)
                .map(|(_, v)| v)
                .or(profile)
                .unwrap_or(id.def().default)
        };
        (
            pick(Tunable::HqHullTrouble, self.hull_trouble),
            pick(Tunable::HqFuelTrouble, self.fuel_trouble),
        )
    }
}

/// Where the patrol stands when headquarters answers a status report.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PatrolStanding {
    /// The patrol's tonnage ([`patrol_tonnage`]): enemy ships add, others take off.
    pub tonnage: f64,
    /// The hull integrity (0..1).
    pub hull: f64,
    /// The fuel left (0..1).
    pub fuel: f64,
}

/// The patrol's tonnage for the status answer from its kills (side, tons): enemy ships
/// add their tonnage, neutral and own-side ships take theirs off (*ours*: which sinkings
/// take tonnage off), so a patrol of wrong sinkings stands below zero.
pub fn patrol_tonnage(kills: impl IntoIterator<Item = (KillSide, f64)>) -> f64 {
    kills
        .into_iter()
        .map(|(side, t)| if side == KillSide::Allied { t } else { -t })
        .sum()
}

/// The status answer's tonnage class: 0 under [`CLASS_FLOOR_T`], else one more than the
/// whole steps of [`CLASS_STEP_T`], at most [`CLASS_MAX`] (*reference*).
pub fn tonnage_class(tonnage: f64) -> u32 {
    if tonnage < CLASS_FLOOR_T {
        0
    } else {
        ((tonnage / CLASS_STEP_T).floor() as u32 + 1).min(CLASS_MAX)
    }
}

/// Which line the packs' status answer takes ([`status_answer_kind`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusAnswer {
    /// "Error in transmission!" (4836).
    TransmissionError,
    /// The hull line (4834, which neither pack has: 4837 stands in).
    HullTrouble,
    /// The fuel line (4837).
    FuelTrouble,
    /// The class line of the patrol's tonnage class (2 and up: 4838 + class − 2, at most 4842).
    Class(u32),
    /// The graded lines from 15 000 t (4843–4844).
    Grade15k,
    /// The graded lines from 10 000 t (4845–4846).
    Grade10k,
    /// The graded lines from 5 000 t, and the small band's (4847–4850).
    Grade5k,
    /// A plain acknowledgement (4851–4858).
    Acknowledgement,
    /// "Engage hostile shipping only" (4835): a patrol below zero.
    Reprimand,
    /// "Results must improve" (4859–4862).
    Encouragement,
}

impl StatusAnswer {
    /// The answer's lines (one is rolled among those the set has).
    pub fn ids(self) -> RangeInclusive<u32> {
        match self {
            StatusAnswer::TransmissionError => TRANSMISSION_ERROR..=TRANSMISSION_ERROR,
            StatusAnswer::HullTrouble => HULL_TROUBLE_LINE..=HULL_TROUBLE_LINE,
            StatusAnswer::FuelTrouble => FUEL_TROUBLE_LINE..=FUEL_TROUBLE_LINE,
            StatusAnswer::Class(c) => {
                let id = (TONNAGE_LINES.start + c.max(2) - 2).min(TONNAGE_LINES.end - 1);
                id..=id
            }
            StatusAnswer::Grade15k => GRADES[0].1.clone(),
            StatusAnswer::Grade10k => GRADES[1].1.clone(),
            StatusAnswer::Grade5k => GRADES[2].1.clone(),
            StatusAnswer::Acknowledgement => ACKNOWLEDGEMENTS,
            StatusAnswer::Reprimand => WRONG_SHIP..=WRONG_SHIP,
            StatusAnswer::Encouragement => ENCOURAGEMENTS,
        }
    }
}

/// Identity word of the status answer's draws.
const STATUS_ANSWER_SALT: u64 = 0x57A7_0503;

/// The packs' status answer for a patrol standing at `standing`, with `limits` (hull,
/// fuel; [`HqReplyRules::trouble_limits`]); `seed` and `n` (the answer's identity) make
/// the draws (*reference*, the odds per pack from [`HqReplyRules`]):
/// 1. 1 in 16 "Error in transmission!".
/// 2. In trouble (hull or fuel below its limit): half the time the trouble line, the hull's
///    before the fuel's.
/// 3. Tonnage above zero: from class 2 (20 000 t) the class line; else 1 in
///    [`HqReplyRules::acknowledgement_one_in`] an acknowledgement; else from 15 000 t,
///    10 000 t, 5 000 t the grade's lines; under 2 000 t an acknowledgement; between, the
///    5 000 t grade's lines with [`HqReplyRules::small_band_share`], else an acknowledgement.
/// 4. Below zero: the reprimand (4835).
/// 5. No tonnage: in trouble an acknowledgement; else the encouragement with 1 in
///    2^(class + 1), else an acknowledgement.
///
/// Nothing is remembered from one answer to the next: the tonnage is always the patrol's.
pub fn status_answer_kind(
    rules: &HqReplyRules,
    limits: (f64, f64),
    standing: PatrolStanding,
    seed: u64,
    n: u64,
) -> StatusAnswer {
    let roll = Roll::new(seed, Purpose::Line, &[STATUS_ANSWER_SALT, n]);
    let one_in = |k: u32, draw: u64| roll.unit(draw) * f64::from(k.max(1)) < 1.0;
    if one_in(TRANSMISSION_ERROR_ONE_IN, 0) {
        return StatusAnswer::TransmissionError;
    }
    let hull_trouble = standing.hull < limits.0;
    let fuel_trouble = standing.fuel < limits.1;
    let trouble = hull_trouble || fuel_trouble;
    if trouble && roll.unit(1) < 0.5 {
        return if hull_trouble {
            StatusAnswer::HullTrouble
        } else {
            StatusAnswer::FuelTrouble
        };
    }
    let t = standing.tonnage;
    let class = tonnage_class(t);
    if t > 0.0 {
        if class >= 2 {
            return StatusAnswer::Class(class);
        }
        if one_in(rules.acknowledgement_one_in, 2) {
            return StatusAnswer::Acknowledgement;
        }
        if t >= GRADES[0].0 {
            return StatusAnswer::Grade15k;
        }
        if t >= GRADES[1].0 {
            return StatusAnswer::Grade10k;
        }
        if t >= GRADES[2].0 {
            return StatusAnswer::Grade5k;
        }
        if t < SMALL_BAND_T {
            return StatusAnswer::Acknowledgement;
        }
        return if roll.unit(3) < rules.small_band_share {
            StatusAnswer::Grade5k
        } else {
            StatusAnswer::Acknowledgement
        };
    }
    if t < 0.0 {
        return StatusAnswer::Reprimand;
    }
    if trouble {
        return StatusAnswer::Acknowledgement;
    }
    if roll.unit(4) * f64::from(1u32 << (class + 1).min(31)) < 1.0 {
        StatusAnswer::Encouragement
    } else {
        StatusAnswer::Acknowledgement
    }
}

/// The packs' status answer as a headquarters line ([`status_answer_kind`]): one of the
/// answer's lines the set has, rolled; the hull line falls back to the fuel line (neither
/// pack has 4834); a line the set lacks altogether falls back to stock's answer
/// ([`stock_status_answer`], *ours*).
pub fn status_answer(
    texts: &WorldTexts,
    rules: &HqReplyRules,
    limits: (f64, f64),
    standing: PatrolStanding,
    seed: u64,
    n: u64,
) -> Option<String> {
    let kind = status_answer_kind(rules, limits, standing, seed, n);
    let line = Some(roll_line(texts, kind.ids(), seed ^ STATUS_ANSWER_SALT, n))
        .filter(|l| !l.is_empty())
        .or_else(|| {
            (kind == StatusAnswer::HullTrouble)
                .then(|| texts.get(FUEL_TROUBLE_LINE))
                .flatten()
        });
    match line {
        Some(l) => Some(texts.hq_line(&l)),
        None => stock_status_answer(texts, StockAnswer::by_tonnage(standing.tonnage > 0.0)),
    }
}

/// What stock's headquarters answer a status report with: fixed by how the patrol stands
/// when the report is sent, said when the answer comes (*reference*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StockAnswer {
    /// Nothing sunk: [`STATUS_NO_TONNAGE`].
    #[default]
    NoTonnage,
    /// Enemy tonnage sunk: [`STATUS_WITH_TONNAGE`].
    Tonnage,
    /// No torpedo left aboard, whatever was sunk: [`STATUS_NO_TORPEDOES`].
    NoTorpedoes,
}

impl StockAnswer {
    /// The answer for a patrol with `torpedoes` aboard, enemy tonnage sunk or not.
    pub fn of(torpedoes: usize, tonnage: bool) -> Self {
        if torpedoes == 0 {
            Self::NoTorpedoes
        } else {
            Self::by_tonnage(tonnage)
        }
    }

    /// The answer by the tonnage alone.
    pub fn by_tonnage(tonnage: bool) -> Self {
        if tonnage {
            Self::Tonnage
        } else {
            Self::NoTonnage
        }
    }
}

/// Stock's status answer in the set's words; `None` where the set lacks the line.
pub fn stock_status_answer(texts: &WorldTexts, answer: StockAnswer) -> Option<String> {
    let id = match answer {
        StockAnswer::NoTonnage => STATUS_NO_TONNAGE,
        StockAnswer::Tonnage => STATUS_WITH_TONNAGE,
        StockAnswer::NoTorpedoes => STATUS_NO_TORPEDOES,
    };
    texts.get(id).map(|l| texts.hq_line(&l))
}

/// Headquarters' reply to the player's contact report is checked this often (seconds of game
/// time at every time compression: a raised compression brings the reply sooner in real time only).
pub const CONTACT_REPLY_CHECK_S: f64 = 91.0;
/// The first check that can answer is the first at 11 whole minutes or more after the
/// latest contact report; nothing else lets a reply through sooner (minutes).
pub const CONTACT_REPLY_FIRST_MIN: f64 = 11.0;
/// Each check from then on answers with this chance (3 in 100).
pub const CONTACT_REPLY_CHANCE: f64 = 0.03;
/// From this long after the report the next check always answers, with the plain
/// acknowledgement (minutes; six hours).
pub const CONTACT_REPLY_FORCED_MIN: f64 = 360.0;

/// A seeded 64-bit draw for a radio answer to a report sent at `t`.
fn answer_draw(seed: u64, t: CampaignTime, rotate: u32, salt: u64) -> u64 {
    let mut x =
        (seed ^ (t.0 as u64).rotate_left(rotate) ^ salt).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 29;
    x
}

/// The minutes after a report at which a radio answer comes, and whether it is the forced
/// one: checks every `check_s` seconds from the report, the first that may answer the first
/// at `first_min` or more, each answering with `chance`, the first at `forced_min` or more
/// always (`x` the seeded draw; the misses are drawn at once, geometrically).
fn answer_after_checks(
    x: u64,
    check_s: f64,
    first_min: f64,
    chance: f64,
    forced_min: f64,
) -> (f64, bool) {
    let step = check_s / 60.0;
    let first = (first_min / step).ceil();
    let forced = (forced_min / step).ceil();
    // A share in (0, 1]: the checks that fail before one answers, geometrically.
    let u = ((x >> 11) as f64 + 1.0) / (1u64 << 53) as f64;
    let misses = (u.ln() / (1.0 - chance).ln()).floor();
    let k = first + misses;
    if k >= forced {
        (forced * step, true)
    } else {
        (k * step, false)
    }
}

/// When headquarters answers a contact report sent at `t` (`seed` varies the draw): the
/// minutes after the report and whether it is the forced reply of the six-hour limit, which is
/// always the plain acknowledgement (`documentation/campaign/living-world.md`).
/// The checks fall every [`CONTACT_REPLY_CHECK_S`] after the report (the check's phase against
/// the report is ours); from [`CONTACT_REPLY_FIRST_MIN`] on each answers with
/// [`CONTACT_REPLY_CHANCE`]; the first such check at about 12 minutes, the median about 46
/// minutes, the mean about 52.
pub fn contact_reply_delay(seed: u64, t: CampaignTime) -> (f64, bool) {
    answer_after_checks(
        answer_draw(seed, t, 17, 0xC0A7_AC7E),
        CONTACT_REPLY_CHECK_S,
        CONTACT_REPLY_FIRST_MIN,
        CONTACT_REPLY_CHANCE,
        CONTACT_REPLY_FORCED_MIN,
    )
}

/// When headquarters answers a status report sent at `t` (`seed` varies the draw): the
/// minutes after the report and whether it is the forced answer of the hour. Checks every
/// [`STATUS_REPLY_CHECK_S`] after the report (the check's phase against the report is
/// ours); from [`STATUS_REPLY_FIRST_MIN`] on each answers with [`STATUS_REPLY_CHANCE`],
/// from [`STATUS_REPLY_FORCED_MIN`] the next always: the first possible answer at about
/// 10.6 minutes, the median about 27 minutes, about 1 in 8 forced at about 61 minutes.
pub fn status_reply_delay(seed: u64, t: CampaignTime) -> (f64, bool) {
    answer_after_checks(
        answer_draw(seed, t, 23, 0x57A7_0517),
        STATUS_REPLY_CHECK_S,
        STATUS_REPLY_FIRST_MIN,
        STATUS_REPLY_CHANCE,
        STATUS_REPLY_FORCED_MIN,
    )
}

/// Headquarters' delayed answers to status reports: one answer per report, at most one
/// report answered per two hours ([`status_reply_delay`]).
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct StatusReplies {
    /// When the last answered report was sent.
    pub last: Option<CampaignTime>,
    /// When the answer to it is due.
    pub due: Option<CampaignTime>,
    /// Stock's answer to it, chosen as it was sent.
    pub stock: StockAnswer,
    /// The packs' answer rules (not saved: set by the game from the data profile).
    #[serde(skip)]
    pub rules: HqReplyRules,
}

impl StatusReplies {
    /// A status report is sent at `t` (`seed` varies the delay; `stock` stock's answer to
    /// it): schedules its answer unless one is waiting or the last answered report is less than two hours old. Returns
    /// whether an answer will follow.
    pub fn sent(&mut self, t: CampaignTime, seed: u64, stock: StockAnswer) -> bool {
        if self.due.is_some() || self.last.is_some_and(|l| t.0 - l.0 < STATUS_INTERVAL_MIN) {
            return false;
        }
        let (delay, _) = status_reply_delay(seed, t);
        self.last = Some(t);
        self.due = Some(t.plus_minutes(delay));
        self.stock = stock;
        true
    }

    /// Whether the answer is due at `t`: true once, then it is spent. The caller chooses
    /// the line ([`status_answer`], [`stock_status_answer`]).
    pub fn take_due(&mut self, t: CampaignTime) -> bool {
        if self.due.is_none_or(|d| t.0 < d.0) {
            return false;
        }
        self.due = None;
        true
    }
}

#[cfg(test)]
mod tests;
