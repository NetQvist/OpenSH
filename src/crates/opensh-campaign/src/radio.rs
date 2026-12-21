//! Headquarters radio messages of the campaign (`notes/formats/txt.md`, "Campaign radio
//! messages"): `data/Campaigns/Campaign/messages_<lang>.txt`, a tab-separated table of
//! begin date and time, end date and time, message type (0 send once, 1 repeat until
//! received), probability %, retransmission interval (minutes) and the text. The text has an
//! optional `@sender@`, `^` and `|` line breaks and `""` for a quote character. The files are
//! Latin-1.
//!
//! [`RadioSchedule`] decides which messages a patrol receives: a message is sent at its
//! begin time if its probability roll (seeded per message) succeeds; a boat receives it
//! when it can listen (surfaced or at periscope depth, *ours*) between the begin and end
//! times, at the first moment it can listen. Every message held while the boat could not
//! listen is received together at that moment, never one per step. Messages already
//! running when the patrol starts are received at the first chance.

use opensh_vfs::Vfs;

use crate::rng::{Purpose, Roll};
use crate::time::CampaignTime;

/// Folder of the message tables.
pub const MESSAGES_DIR: &str = "data/Campaigns/Campaign";

/// One row of the table.
#[derive(Debug, Clone, PartialEq)]
pub struct RadioMessage {
    /// Begin of transmission.
    pub begin: CampaignTime,
    /// End of transmission.
    pub end: CampaignTime,
    /// Repeated until received (type 1) rather than sent once (type 0).
    pub repeat: bool,
    /// Probability that the message is sent at all, %.
    pub probability: i64,
    /// Minutes between retransmissions.
    pub interval: i64,
    /// Sender (`@sender@`), if given.
    pub sender: Option<String>,
    /// The text, lines separated by `\n`.
    pub text: String,
}

/// The sender and text of a message cell.
fn split_text(cell: &str) -> (Option<String>, String) {
    let cell = cell.trim().replace("\"\"", "\"");
    let (sender, rest) = match cell.strip_prefix('@').and_then(|r| r.split_once('@')) {
        Some((s, rest)) => (Some(s.trim().to_string()).filter(|s| !s.is_empty()), rest),
        None => (None, cell.as_str()),
    };
    let lines: Vec<&str> = rest
        .split(['^', '|'])
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "...")
        .collect();
    (sender, lines.join("\n"))
}

/// Parses a message table (rows that do not parse are skipped).
pub fn parse_messages(bytes: &[u8]) -> Vec<RadioMessage> {
    let text = opensh_formats::text::decode_cp1252(bytes);
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            if c.len() < 8 {
                return None;
            }
            let int = |i: usize| c[i].trim().parse::<i64>().ok();
            let begin = CampaignTime::from_codes(int(0)?, int(1)?)?;
            let end = CampaignTime::from_codes(int(2)?, int(3)?)?;
            let (sender, text) = split_text(&c[7..].join(" "));
            Some(RadioMessage {
                begin,
                end: end.max(begin),
                repeat: int(4)? != 0,
                probability: int(5)?.clamp(0, 100),
                interval: int(6)?.max(1),
                sender,
                text,
            })
        })
        .collect()
}

/// Loads the table of language `lang` (`en`, `de`, ...), else the English one, else
/// none.
pub fn load_messages(vfs: &Vfs, lang: &str) -> Vec<RadioMessage> {
    for l in [lang, "en"] {
        let path = format!("{MESSAGES_DIR}/messages_{l}.txt");
        if let Ok(b) = vfs.read(&path) {
            let m = parse_messages(&b);
            tracing::info!("radio: {} messages from {path}", m.len());
            return m;
        }
    }
    Vec::new()
}

/// Which messages a patrol receives, and when.
#[derive(Debug, Clone, Default)]
pub struct RadioSchedule {
    /// Messages still to come (sorted by begin), with their index in the table.
    pending: Vec<(usize, RadioMessage)>,
}

impl RadioSchedule {
    /// The messages of `table` that are sent (probability roll with `seed`) and still
    /// running at or after `start`.
    pub fn new(table: &[RadioMessage], start: CampaignTime, seed: u64) -> Self {
        let mut pending: Vec<(usize, RadioMessage)> = table
            .iter()
            .enumerate()
            .filter(|(_, m)| m.end >= start)
            .filter(|(i, m)| Roll::new(seed, Purpose::Radio, &[*i as u64]).chance(m.probability, 0))
            .map(|(i, m)| (i, m.clone()))
            .collect();
        pending.sort_by_key(|(i, m)| (m.begin, *i));
        RadioSchedule { pending }
    }

    /// Messages not received yet.
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// The table indices of the messages not received yet (a patrol save keeps these).
    pub fn pending_indices(&self) -> Vec<usize> {
        self.pending.iter().map(|(i, _)| *i).collect()
    }

    /// Keeps only the messages whose table index is in `indices` (a patrol save's
    /// [`Self::pending_indices`] over the schedule rebuilt from the same table and seed).
    pub fn keep_indices(&mut self, indices: &[usize]) {
        self.pending.retain(|(i, _)| indices.contains(i));
    }

    /// The messages received at `now` when the boat `can_listen`: every one whose
    /// transmission has begun and not ended, all in one call (begin order), so messages
    /// held while she could not listen arrive together. A message sent once (type 0) is
    /// lost when the boat cannot listen at its begin time (within one retransmission
    /// interval); a message that ended unreceived is dropped.
    pub fn receive(&mut self, now: CampaignTime, can_listen: bool) -> Vec<RadioMessage> {
        let mut got = Vec::new();
        self.pending.retain(|(_, m)| {
            if m.begin > now {
                return true;
            }
            let once_missed = !m.repeat && now.minutes_since(m.begin) > m.interval;
            if now > m.end || once_missed {
                return false;
            }
            if can_listen {
                got.push(m.clone());
                return false;
            }
            true
        });
        got
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &[u8] = b"#Date\tTime\tDate\tTime\tType\tProb\tInterval\tText\r\n\
        19390903\t1330\t19390903\t2005\t1\t100\t20\t@High Command@^To all^Begin \"\"now\"\"||Sig\r\n\
        19390910\t1200\t19390911\t1200\t0\t100\t60\t^...^Once only\r\n\
        19390920\t1200\t19390921\t1200\t1\t0\t60\tNever sent\r\n\
        bad row\r\n\
        19390801\t0100\t19390801\t0859\t1\t100\t60\t@X@|1939/08/01|Before the patrol\r\n";

    #[test]
    fn rows_parse() {
        let m = parse_messages(TABLE);
        assert_eq!(m.len(), 4);
        assert_eq!(m[0].sender.as_deref(), Some("High Command"));
        assert_eq!(m[0].text, "To all\nBegin \"now\"\nSig");
        assert_eq!(
            m[0].begin,
            CampaignTime::from_codes(19390903, 1330).unwrap()
        );
        assert!(m[0].repeat && !m[1].repeat);
        assert_eq!(
            (m[1].sender.as_ref(), m[1].text.as_str()),
            (None, "Once only")
        );
        assert_eq!(m[3].text, "1939/08/01\nBefore the patrol");
        // Latin-1.
        let l = parse_messages(b"19390903\t1330\t19390903\t2005\t1\t100\t20\tK\xf6nig\r\n");
        assert_eq!(l[0].text, "K\u{f6}nig");
    }

    #[test]
    fn reception_follows_the_windows() {
        let table = parse_messages(TABLE);
        let start = CampaignTime::parse("1939-09-01T08:00").unwrap();
        let mut s = RadioSchedule::new(&table, start, 1);
        assert_eq!(
            s.pending(),
            2,
            "the 0 % row is never sent, the old one is over"
        );
        let t = |s: &str| CampaignTime::parse(s).unwrap();
        assert!(s.receive(t("1939-09-03T13:00"), true).is_empty());
        // Submerged at the begin: the repeated message waits.
        assert!(s.receive(t("1939-09-03T13:40"), false).is_empty());
        let got = s.receive(t("1939-09-03T14:00"), true);
        assert_eq!(got.len(), 1);
        // The once-only message is missed when submerged past its interval.
        assert!(s.receive(t("1939-09-10T12:30"), false).is_empty());
        assert!(s.receive(t("1939-09-10T13:30"), true).is_empty());
        assert_eq!(s.pending(), 0);
    }

    /// Three repeated messages sent while the boat is deep all arrive at the first moment
    /// she can listen, in begin order; none is left for a later step.
    #[test]
    fn held_messages_arrive_together_when_the_boat_can_listen() {
        let table = parse_messages(
            b"19390903\t1200\t19390904\t1200\t1\t100\t30\tFirst\r\n\
              19390903\t1215\t19390904\t1200\t1\t100\t60\tSecond\r\n\
              19390903\t1300\t19390904\t1200\t1\t100\t20\tThird\r\n",
        );
        let t = |s: &str| CampaignTime::parse(s).unwrap();
        let mut s = RadioSchedule::new(&table, t("1939-09-03T08:00"), 1);
        assert_eq!(s.pending(), 3);
        let mut now = t("1939-09-03T12:00");
        while now < t("1939-09-03T16:00") {
            assert!(s.receive(now, false).is_empty(), "deep at {now:?}");
            now = now.plus_minutes(1.0);
        }
        let got = s.receive(now, true);
        let texts: Vec<&str> = got.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, vec!["First", "Second", "Third"]);
        assert_eq!(s.pending(), 0);
        assert!(s.receive(now.plus_minutes(1.0), true).is_empty());
    }
}
