//! What the simulation thread does about replays and multiplayer battles.

/// What the simulation thread does about replays (`crate::replay`).
#[derive(Debug, Default)]
pub enum ReplayMode {
    /// Neither records nor plays.
    #[default]
    Off,
    /// Records the game from its first tick; written when the thread stops.
    Record(Box<crate::replay::RecordSpec>),
    /// Plays a replay back: its orders and requests at their ticks, none of the game's;
    /// holds still at its end.
    Play(Box<crate::replay::Playback>),
    /// A multiplayer battle in lockstep, leading (the host) or following (a client;
    /// `crate::net_game::lockstep`): neither records nor plays.
    Net(Box<crate::net_game::Lockstep>),
}

impl ReplayMode {
    /// A playback.
    pub fn is_play(&self) -> bool {
        matches!(self, ReplayMode::Play(_))
    }

    /// The start is a save to run on as it is (its weather kept): a playback or a
    /// multiplayer battle.
    pub fn keeps_start(&self) -> bool {
        matches!(self, ReplayMode::Play(_) | ReplayMode::Net(_))
    }
}
