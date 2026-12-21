//! Torpedo launches as the effects keep them (`documentation/game/rendering-effects.md`, "Effects"):
//! [`record`] keeps each `TorpedoFired` event of the last [`LAUNCH_LIFE`] seconds (the
//! effects tracker calls it, so the window and the headless run see the same launches). What
//! is drawn from them is the game's (`opensh::launch`).

use opensh_render::launch::LAUNCH_LIFE;
use opensh_sim::{SimEvent, SimEventKind, UnitId};

/// One torpedo fired.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Launch {
    /// The boat that fired.
    pub shooter: UnitId,
    /// The torpedo.
    pub torpedo: UnitId,
    /// The tube.
    pub tube: u8,
    /// Simulation time of the shot (s).
    pub time: f64,
}

/// Keeps the launches of `events` in `launches` and drops those older than
/// [`LAUNCH_LIFE`] seconds.
pub fn record(launches: &mut Vec<Launch>, events: &[SimEvent]) {
    for e in events {
        if let SimEventKind::TorpedoFired {
            shooter,
            torpedo,
            tube,
            ..
        } = e.kind
        {
            launches.push(Launch {
                shooter,
                torpedo,
                tube,
                time: e.tick.seconds(),
            });
        }
    }
    if let Some(now) = events.last().map(|e| e.tick.seconds()) {
        launches.retain(|l| now - l.time < f64::from(LAUNCH_LIFE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::Tick;

    #[test]
    fn launches_are_kept_for_their_life() {
        let fired = |tick: u64, torpedo: u32| SimEvent {
            tick: Tick(tick),
            kind: SimEventKind::TorpedoFired {
                shooter: UnitId(0),
                torpedo: UnitId(torpedo),
                tube: 1,
                aimed: None,
            },
        };
        let mut l = Vec::new();
        record(&mut l, &[fired(10, 5)]);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].tube, 1);
        assert_eq!(l[0].time, Tick(10).seconds());
        // Much later: the old one is dropped, the new one kept.
        let later =
            10 + (f64::from(LAUNCH_LIFE + 1.0) * f64::from(opensh_sim::TICKS_PER_SECOND)) as u64;
        record(&mut l, &[fired(later, 6)]);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].torpedo, UnitId(6));
    }
}
