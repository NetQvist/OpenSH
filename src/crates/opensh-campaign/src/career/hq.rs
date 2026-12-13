//! Headquarters' replies to the patrol's sinkings, graded by tonnage (the packs' "BdU
//! messages", *data*: `data/Menu/<lang>_menu.txt` 4835–4850, whose comments give the
//! grades: a new tonnage category of the patrol at 20 000, 40 000, 60 000, 80 000 and
//! 100 000 t; a single sinking over 15 000, 10 000 or 2 000 t; a neutral or friendly ship
//! sunk). Stock has none of these lines and gets no replies ([`super::requests::CareerSwitches`]).
//! When they come is ours: as the sinking is counted, the category line first. A status
//! report is answered by the patrol's whole tonnage ([`status_reply`]).

use std::ops::Range;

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
/// "Only sink hostile ships!" (a neutral or friendly ship sunk).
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
            .map(|l| format!("BdU: {l}"))
            .into_iter()
            .collect();
    }
    let mut out = Vec::new();
    let (from, to) = (category(before), category(after));
    if to > from {
        let id = TONNAGE_LINES.start + to as u32 - 1;
        out.extend(texts.get(id));
    } else if let Some((_, ids)) = SINKING_LINES.iter().find(|(t, _)| tons > *t) {
        let l = roll_line(texts, ids.clone(), seed, n, "");
        if !l.is_empty() {
            out.push(l);
        }
    }
    out.into_iter().map(|l| format!("BdU: {l}")).collect()
}

/// The packs' "occasional communications" (4851–4858): headquarters' plain
/// acknowledgements (*data*: the block's comment).
pub const ACKNOWLEDGEMENTS: std::ops::RangeInclusive<u32> = 4851..=4858;

/// "Short-signal received. Expect next status- and weather- news in 24h." (both packs;
/// stock has no such line): the acknowledgement that names the weather news.
pub const WEATHER_ACK: u32 = 4853;

/// Headquarters' reply to a weather report (*our choice*: the acknowledgement line that
/// names weather news, [`WEATHER_ACK`]); `None` where the set lacks it (stock). The report
/// changes nothing else.
pub fn weather_reply(texts: &WorldTexts) -> Option<String> {
    texts.get(WEATHER_ACK).map(|l| format!("BdU: {l}"))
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
        Some(roll_line(texts, ACKNOWLEDGEMENTS, seed, n, "")).filter(|l| !l.is_empty())
    }?;
    Some(format!("BdU: {line}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::menu::StringTable;

    #[test]
    fn status_reply_grades_the_patrol() {
        let t = WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n4838=Good results.\t; 20000- 40000t\r\n4840=Distinction.\r\n\
              4851=Message received.\r\n",
        ));
        assert_eq!(
            status_reply(&t, 1, 0, 25_000.0).as_deref(),
            Some("BdU: Good results.")
        );
        assert_eq!(
            status_reply(&t, 1, 0, 65_000.0).as_deref(),
            Some("BdU: Distinction.")
        );
        assert_eq!(
            status_reply(&t, 1, 0, 0.0).as_deref(),
            Some("BdU: Message received.")
        );
        assert!(status_reply(&WorldTexts::default(), 1, 0, 50_000.0).is_none());
    }

    #[test]
    fn weather_reply_only_where_the_set_has_the_line() {
        let t = WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n4853=Short-signal received.\r\n",
        ));
        assert_eq!(
            weather_reply(&t).as_deref(),
            Some("BdU: Short-signal received.")
        );
        assert!(weather_reply(&WorldTexts::default()).is_none());
    }

    #[test]
    fn replies_follow_the_grades() {
        let t = WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n4835=Only hostile!\r\n4838=Very good results!\t; 20000- 40000t\r\n\
              4843=Great work!\r\n4844=Bravo!\r\n",
        ));
        assert_eq!(
            replies(&t, 1, 0, 9000.0, 15_000.0, 24_000.0, false),
            vec!["BdU: Very good results!".to_string()]
        );
        assert_eq!(replies(&t, 1, 0, 16_000.0, 0.0, 16_000.0, false).len(), 1);
        assert!(replies(&t, 1, 0, 1_000.0, 0.0, 1_000.0, false).is_empty());
        assert_eq!(
            replies(&t, 1, 0, 1.0, 0.0, 1.0, true),
            vec!["BdU: Only hostile!".to_string()]
        );
        assert!(replies(&WorldTexts::default(), 1, 0, 30_000.0, 0.0, 30_000.0, false).is_empty());
    }
}
