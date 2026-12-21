//! The message log as the HUD shows it ([`LogLines`]): the newest lines of the
//! [`EventLog`] with their clock time and role, made again only when the log changed, and
//! handed to each frame's model as a [`SharedList`] (a pointer copy).

use opensh_ui::hud::{LogLine, SharedList};

use super::{LOG_LINES, split_role};
use opensh_gamesound::events::EventLog;
use opensh_sim::mission_info::MissionInfo;

/// The HUD's message log lines, kept between frames.
#[derive(Debug, Default)]
pub struct LogLines {
    /// The [`EventLog::revision`] the lines were made from.
    revision: Option<u64>,
    lines: SharedList<LogLine>,
}

impl LogLines {
    /// The newest lines of `log` (clock times from `info`), made again only when the log
    /// has a new revision.
    pub fn of(&mut self, log: &EventLog, info: &MissionInfo) -> &SharedList<LogLine> {
        if self.revision != Some(log.revision()) {
            self.revision = Some(log.revision());
            self.lines = lines(log, info);
        }
        &self.lines
    }
}

/// The newest [`LOG_LINES`] lines of `log`, oldest first.
pub fn lines(log: &EventLog, info: &MissionInfo) -> SharedList<LogLine> {
    log.recent(LOG_LINES)
        .map(|(tick, text)| {
            let t = info.time_at(tick.seconds());
            let (role, text) = split_role(text);
            LogLine {
                time: (t.hour, t.minute),
                role: role.to_string(),
                text: text.to_string(),
                ..LogLine::default()
            }
        })
        .collect()
}
