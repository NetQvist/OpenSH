//! The event log: simulation events as short player-facing text lines.

use std::collections::VecDeque;

use opensh_sim::{SimEvent, SimEventKind, Snapshot, Tick, UnitId};

/// Lines kept.
const CAPACITY: usize = 64;

/// Recent event lines, oldest first.
#[derive(Debug, Default, Clone)]
pub struct EventLog {
    lines: VecDeque<(Tick, String)>,
}

fn name(snapshot: Option<&Snapshot>, id: UnitId) -> String {
    snapshot
        .and_then(|s| s.units.get(id.index()))
        .filter(|u| u.id == id)
        .map_or_else(|| format!("unit {}", id.0), |u| u.name.clone())
}

fn is_player(snapshot: Option<&Snapshot>, id: UnitId) -> bool {
    snapshot
        .and_then(|s| s.player.as_ref())
        .is_some_and(|p| p.id == id)
}

/// The text for an event, or `None` for events the player is not told about.
pub fn describe(event: &SimEvent, snapshot: Option<&Snapshot>) -> Option<String> {
    Some(match &event.kind {
        SimEventKind::TorpedoFired { tube, shooter, .. } => {
            if is_player(snapshot, *shooter) {
                format!("Torpedo fired from tube {}", tube + 1)
            } else {
                format!("{} fired a torpedo", name(snapshot, *shooter))
            }
        }
        SimEventKind::TorpedoHit { target, .. } => format!("Hit! ({})", name(snapshot, *target)),
        SimEventKind::TorpedoDud { target, .. } => format!("Dud ({})", name(snapshot, *target)),
        SimEventKind::TorpedoRanOut { .. } => "Torpedo missed (end of run)".to_string(),
        SimEventKind::Explosion { .. } => return None,
        SimEventKind::Damaged { unit, integrity } => format!(
            "{} damaged, hull {:.0} %",
            name(snapshot, *unit),
            integrity * 100.0
        ),
        SimEventKind::Sunk { unit } => {
            if is_player(snapshot, *unit) {
                "We are sinking!".to_string()
            } else {
                format!("Target sunk: {}", name(snapshot, *unit))
            }
        }
        SimEventKind::ContactGained { observer, target } if is_player(snapshot, *observer) => {
            format!("New contact: {}", name(snapshot, *target))
        }
        SimEventKind::ContactLost { observer, target } if is_player(snapshot, *observer) => {
            format!("Contact lost: {}", name(snapshot, *target))
        }
        SimEventKind::ContactGained { .. } | SimEventKind::ContactLost { .. } => return None,
    })
}

impl EventLog {
    /// Adds a line.
    pub fn push(&mut self, tick: Tick, text: String) {
        if self.lines.len() == CAPACITY {
            self.lines.pop_front();
        }
        self.lines.push_back((tick, text));
    }

    /// Adds the lines for `events` (names from `snapshot`).
    pub fn extend(&mut self, events: &[SimEvent], snapshot: Option<&Snapshot>) {
        for e in events {
            if let Some(text) = describe(e, snapshot) {
                self.push(e.tick, text);
            }
        }
    }

    /// The newest `n` lines, oldest first.
    pub fn recent(&self, n: usize) -> impl Iterator<Item = &(Tick, String)> {
        self.lines.iter().skip(self.lines.len().saturating_sub(n))
    }

    /// Number of lines.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// No lines yet.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_lines() {
        let mut log = EventLog::default();
        for i in 0..(CAPACITY + 5) {
            log.push(Tick(i as u64), format!("{i}"));
        }
        assert_eq!(log.len(), CAPACITY);
        let last: Vec<_> = log.recent(2).map(|(_, s)| s.as_str()).collect();
        assert_eq!(last, ["67", "68"]);
        let e = SimEvent {
            tick: Tick(1),
            kind: SimEventKind::TorpedoRanOut { torpedo: UnitId(3) },
        };
        assert!(describe(&e, None).unwrap().contains("missed"));
    }
}
