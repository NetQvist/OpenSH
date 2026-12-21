use super::*;

/// What [`BoardReader::sync`] found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoardSync {
    /// Something changed (redraw the HUD).
    pub changed: bool,
    /// Radio messages new since the last sync (for the message log): the plain text and
    /// the data's own log line for it, if it has one (a headquarters message that is not a
    /// contact report, "Radio Message Received").
    pub new_radio: Vec<(String, Option<String>)>,
    /// Entries of the captain's log new since the last sync, as its page shows them.
    pub new_log: Vec<String>,
    /// The patrol ended (reported once).
    pub ended: Option<PatrolEnd>,
}

/// Reads a [`PatrolBoard`] for the HUD: the orders page and the radio messages page.
#[derive(Debug)]
pub struct BoardReader {
    pub(super) board: SharedBoard,
    pub(super) revision: u64,
    pub(super) radio_seen: usize,
    pub(super) log_seen: usize,
    pub(super) end_seen: bool,
    /// The port the dock prompt was last shown for.
    pub(super) port_seen: Option<String>,
    /// The radio plot revision the window has taken ([`Self::take_radio_plot`]).
    pub(super) radio_plot_seen: u64,
    /// Where requests go ([`Self::send_requests_to`]).
    pub(super) requests: Option<std::sync::mpsc::Sender<crate::sim_thread::SimControl>>,
}

impl BoardReader {
    /// A reader of `board`.
    pub fn new(board: SharedBoard) -> Self {
        BoardReader {
            board,
            revision: u64::MAX,
            radio_seen: 0,
            log_seen: 0,
            end_seen: false,
            port_seen: None,
            radio_plot_seen: u64::MAX,
            requests: None,
        }
    }

    /// The orders page of the patrol now: the orders line and the objectives with their
    /// states (`Complete`, `Incomplete`).
    pub fn orders(&self) -> opensh_ui::hud::OrdersModel {
        let Ok(b) = self.board.lock() else {
            return opensh_ui::hud::OrdersModel::default();
        };
        orders_of(&b)
    }

    /// Counts the board's radio messages and log entries as shown already (a loaded save
    /// restored the radio page, the message log and the captain's log with them).
    pub fn mark_seen(&mut self) {
        if let Ok(b) = self.board.lock() {
            self.radio_seen = b.radio.len();
            self.log_seen = b.sea_log.len();
        }
    }

    /// The captain writes `text` into his log at `t`: the next sync shows it (paused or
    /// not), and it is kept with the patrol's own entries.
    pub fn note(&self, t: CampaignTime, text: String) {
        if let Ok(mut b) = self.board.lock() {
            b.sea_log.push(SeaEntry::dated(t, text));
            b.revision += 1;
        }
    }

    /// Sends the requests to the simulation thread (`crate::sim_thread::SimThread::sender`).
    pub fn send_requests_to(&mut self, to: std::sync::mpsc::Sender<crate::sim_thread::SimControl>) {
        self.requests = Some(to);
    }

    /// Posts a request to the patrol (radio room, dock prompt): it goes to the simulation
    /// thread with the orders and is carried out after the next tick (ignored before
    /// [`Self::send_requests_to`]).
    pub fn request(&self, req: PatrolRequest) {
        match &self.requests {
            Some(tx) => {
                let _ = tx.send(crate::sim_thread::SimControl::Patrol(req));
            }
            None => tracing::warn!(?req, "career request without a simulation"),
        }
    }

    /// Whether the patrol is still going (it has not ended, in base or away).
    pub fn ongoing(&self) -> bool {
        self.board.lock().is_ok_and(|b| b.ended.is_none())
    }

    /// Waits up to `limit` for the patrol to end (the simulation thread carries a request
    /// out after its next tick); true when it has.
    pub fn wait_ended(&self, limit: std::time::Duration) -> bool {
        let until = std::time::Instant::now() + limit;
        while self.ongoing() {
            if std::time::Instant::now() >= until {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        true
    }

    /// The port the boat is docked at, where the patrol may end.
    pub fn port(&self) -> Option<String> {
        self.board.lock().ok().and_then(|b| b.port.clone())
    }

    /// Docked at a port: `Some(true)` a foreign one, `Some(false)` a home base; `None` at
    /// sea (or beside a tanker or supply ship).
    pub fn docked(&self) -> Option<bool> {
        let b = self.board.lock().ok()?;
        b.port.is_some().then_some(b.port_foreign)
    }

    /// The patrol's kills as victory pennants (kind, tonnage).
    pub fn pennants(&self) -> Vec<(PennantKind, f64)> {
        self.board
            .lock()
            .map(|b| b.pennants.clone())
            .unwrap_or_default()
    }

    /// The port to show the dock prompt for: once each time the boat docks at a port where
    /// the patrol may end.
    pub fn take_dock_prompt(&mut self) -> Option<String> {
        let port = self.port();
        if port == self.port_seen {
            return None;
        }
        self.port_seen = port.clone();
        port
    }

    /// The requests and outcomes this data set offers.
    pub fn switches(&self) -> CareerSwitches {
        self.board.lock().map(|b| b.switches).unwrap_or_default()
    }

    /// The radio contact plot when it changed since the last call (the navigation map's
    /// radio contacts, `MapState::set_radio_reports`).
    pub fn take_radio_plot(&mut self) -> Option<Arc<[opensh_map::contacts::RadioReport]>> {
        let b = self.board.lock().ok()?;
        if b.radio_plot_revision == self.radio_plot_seen {
            return None;
        }
        self.radio_plot_seen = b.radio_plot_revision;
        Some(Arc::clone(&b.radio_plot))
    }

    /// The patrol grid square (marked on the navigation map).
    pub fn goal(&self) -> Option<GridSquare> {
        self.board.lock().ok().and_then(|b| b.goal.clone())
    }

    /// Updates `orders` and appends new radio messages to `radio` when the board changed;
    /// `words` are the set's texts (the dates over the log's entries).
    pub fn sync(
        &mut self,
        words: sea_log::Words<'_>,
        orders: &mut Option<opensh_ui::hud::OrdersModel>,
        radio: &mut opensh_ui::hud::SharedList<opensh_ui::hud::LogLine>,
    ) -> BoardSync {
        let mut out = BoardSync::default();
        let Ok(b) = self.board.lock() else {
            return out;
        };
        if b.revision == self.revision {
            return out;
        }
        self.revision = b.revision;
        out.changed = true;
        *orders = Some(orders_of(&b));
        for (t, raw) in b.radio.iter().skip(self.radio_seen) {
            let (_, _, _, h, m) = t.ymd_hm();
            let (category, text) = radio_category(raw);
            // Headquarters' messages: the data's layout, headed by their kind.
            let e = b.radio_format.entry(text);
            radio.push(opensh_ui::hud::LogLine {
                time: (h as u8, m as u8),
                role: e.heading,
                text: e.text.clone(),
                category,
            });
            out.new_radio
                .push((opensh_campaign::world::plain(text).to_string(), e.log_line));
        }
        self.radio_seen = b.radio.len();
        let new = b.sea_log.iter().skip(self.log_seen);
        out.new_log.extend(new.map(|e| e.page(words)));
        self.log_seen = b.sea_log.len();
        if !self.end_seen && b.ended.is_some() {
            self.end_seen = true;
            out.ended = b.ended.clone();
        }
        out
    }
}

/// A headquarters radio line: the sender's name (the set's line) before `line`.
pub(crate) fn hq_line(texts: &WorldTexts, line: &str) -> String {
    texts.hq_line(line)
}

/// Marks a patrol radio line as the player's own (a status or weather report sent, or not
/// sent): an invisible character in front, read by [`radio_category`]. Lines without it
/// (headquarters, the living world, and every line of a save written before the mark)
/// are received.
const SENT_MARK: char = '\u{2064}';

/// A patrol radio line the player sent ([`SENT_MARK`]): the radio messages page's lower
/// list.
pub(crate) fn sent_line(line: String) -> String {
    format!("{SENT_MARK}{line}")
}

/// The radio page's list of a patrol radio line and the line without the mark.
pub(crate) fn radio_category(raw: &str) -> (opensh_ui::hud::model::RadioCategory, &str) {
    use opensh_ui::hud::model::RadioCategory;
    match raw.strip_prefix(SENT_MARK) {
        Some(line) => (RadioCategory::Sent, line),
        None => (RadioCategory::Received, raw),
    }
}

/// The orders page of a board.
pub fn orders_of(b: &PatrolBoard) -> opensh_ui::hud::OrdersModel {
    let grid = b.goal.as_ref().map_or("-", |g| g.name.as_str());
    let [heading, done, open] = &b.words;
    opensh_ui::hud::OrdersModel {
        briefing: fill(heading.trim_start_matches('|'), &[grid.to_string()]),
        objectives: b.objectives.iter().map(|(t, _)| t.clone()).collect(),
        states: b
            .objectives
            .iter()
            .map(|(_, d)| if *d { done } else { open }.clone())
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_ui::hud::model::RadioCategory;

    #[test]
    fn the_players_reports_go_to_the_sent_list_and_the_rest_are_received() {
        let board = Arc::new(Mutex::new(PatrolBoard {
            radio: Arc::from(vec![
                (CampaignTime(0), "Proceed to your grid.".to_string()),
                (CampaignTime(60), sent_line("Report sent.".to_string())),
            ]),
            ..PatrolBoard::default()
        }));
        let mut reader = BoardReader::new(board);
        let mut orders = None;
        let mut radio = opensh_ui::hud::SharedList::default();
        let s = reader.sync(&|_| String::new(), &mut orders, &mut radio);
        let got: Vec<(RadioCategory, &str)> = radio
            .iter()
            .map(|l| (l.category, l.text.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![
                (RadioCategory::Received, "Proceed to your grid."),
                (RadioCategory::Sent, "Report sent."),
            ]
        );
        // The message log gets the line without the mark.
        assert_eq!(s.new_radio[1].0, "Report sent.");
        // A line of an older save (no mark) is received.
        assert_eq!(
            radio_category("Report sent."),
            (RadioCategory::Received, "Report sent.")
        );
    }

    /// The patrol's own entries and the captain's come once each, in order; a loaded save
    /// brings none of them again.
    #[test]
    fn the_captains_log_shows_each_entry_once() {
        let words = |id: u32| if id == 691 { "January" } else { "" }.to_string();
        let start = SeaEntry::plain(CampaignTime(0), "Patrol 1".to_string());
        let board = Arc::new(Mutex::new(PatrolBoard {
            sea_log: vec![start],
            ..PatrolBoard::default()
        }));
        let mut reader = BoardReader::new(Arc::clone(&board));
        let mut orders = None;
        let mut radio = opensh_ui::hud::SharedList::default();
        let mut sync = |r: &mut BoardReader| r.sync(&words, &mut orders, &mut radio).new_log;
        assert_eq!(sync(&mut reader), ["Patrol 1"]);
        let t = CampaignTime::from_ymd_hm(1940, 1, 2, 3, 4).unwrap();
        reader.note(t, "Fog.".to_string());
        assert_eq!(sync(&mut reader), ["January 2, 1940, 03:04|Fog."]);
        assert!(sync(&mut reader).is_empty());
        let mut loaded = BoardReader::new(board);
        loaded.mark_seen();
        assert!(sync(&mut loaded).is_empty());
    }
}
