//! When the contact dialog opens and what its answers do (`documentation/game.md`,
//! "Contact dialog"; the dialog itself is `opensh_ui::hud::spotting`).
//!
//! The first time the player's boat gains sight of a hostile unit, the game asks what to
//! do — or, if the player ticked "Set as default action" for that kind before, does it
//! without asking. Opening the dialog drops time compression to ×1 (the dialog then
//! stays up while the game runs on behind it; observed by an agent playing the original
//! stock game, 2026-12-12). Engage goes to the attack station (the UZO surfaced, the
//! attack periscope submerged), maintain does nothing, dive orders periscope depth.

use std::collections::{HashSet, VecDeque};

use opensh_sim::snapshot::{Snapshot, UnitView};
use opensh_sim::state::ShipCategory;
use opensh_sim::{Side, SimEvent, SimEventKind, UnitId, UnitKind};
use opensh_ui::hud::{SpottedKind, SpottingChoice, Station};
use opensh_ui::settings::SpottingDefaults;

/// What to do about a new contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    /// Open the dialog.
    Ask(SpottedKind),
    /// The default answer for its kind.
    Act(SpottingChoice),
}

/// Contacts asked about and the answers to give without asking.
#[derive(Debug, Default)]
pub struct Spotting {
    asked: HashSet<UnitId>,
    /// Dialogs waiting while one is open.
    queue: VecDeque<SpottedKind>,
    defaults: SpottingDefaults,
    /// The defaults changed (the shell saves them).
    changed: bool,
}

/// The dialog's kind for a unit (`None`: torpedoes).
pub fn kind_of(u: &UnitView) -> Option<SpottedKind> {
    match u.kind {
        UnitKind::Aircraft => Some(SpottedKind::Aircraft),
        UnitKind::Submarine => Some(SpottedKind::Submarine),
        UnitKind::Ship => Some(match u.category {
            ShipCategory::Warship => SpottedKind::Warship,
            ShipCategory::Submarine => SpottedKind::Submarine,
            _ => SpottedKind::Merchant,
        }),
        UnitKind::Torpedo => None,
    }
}

/// The station "Engage target!" goes to.
pub fn engage_station(surfaced: bool) -> Station {
    if surfaced {
        Station::Uzo
    } else {
        Station::AttackPeriscope
    }
}

impl Spotting {
    /// With the saved defaults.
    pub fn new(defaults: SpottingDefaults) -> Self {
        Spotting {
            defaults,
            ..Spotting::default()
        }
    }

    /// The reactions to `events` of one publish: one per hostile unit the player's boat
    /// sees for the first time.
    pub fn on_events(&mut self, events: &[SimEvent], snap: &Snapshot) -> Vec<Reaction> {
        let Some(player) = snap.player.as_ref().map(|p| p.id) else {
            return Vec::new();
        };
        let Some(side) = snap.units.get(player.index()).map(|u| u.side) else {
            return Vec::new();
        };
        self.react(player, side, events, |id| {
            snap.units
                .get(id.index())
                .filter(|u| u.alive)
                .and_then(|u| Some((u.side, kind_of(u)?)))
        })
    }

    /// [`Self::on_events`] with the units looked up by `unit` (side and kind of a live,
    /// reportable unit).
    fn react(
        &mut self,
        player: UnitId,
        side: Side,
        events: &[SimEvent],
        unit: impl Fn(UnitId) -> Option<(Side, SpottedKind)>,
    ) -> Vec<Reaction> {
        let mut out = Vec::new();
        for e in events {
            let SimEventKind::ContactGained { observer, target } = e.kind else {
                continue;
            };
            if observer != player || self.asked.contains(&target) {
                continue;
            }
            let Some((s, kind)) = unit(target) else {
                continue;
            };
            if !opensh_sim::sensors::acoustic::hostile(side, s) {
                continue;
            }
            self.asked.insert(target);
            out.push(match self.defaults.get(kind) {
                Some(c) => Reaction::Act(c),
                None => Reaction::Ask(kind),
            });
        }
        out
    }

    /// Keeps a dialog to show once the open one is answered.
    pub fn defer(&mut self, kind: SpottedKind) {
        if !self.queue.contains(&kind) {
            self.queue.push_back(kind);
        }
    }

    /// The next waiting dialog (its default may have been set meanwhile).
    pub fn next_waiting(&mut self) -> Option<Reaction> {
        let kind = self.queue.pop_front()?;
        Some(match self.defaults.get(kind) {
            Some(c) => Reaction::Act(c),
            None => Reaction::Ask(kind),
        })
    }

    /// Records "Set as default action".
    pub fn set_default(&mut self, kind: SpottedKind, choice: SpottingChoice) {
        self.defaults.set(kind, Some(choice));
        self.changed = true;
    }

    /// The defaults, if they changed since the last call.
    pub fn take_changed(&mut self) -> Option<SpottingDefaults> {
        std::mem::take(&mut self.changed).then_some(self.defaults)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::Tick;

    /// Unit 0 the player (Axis); 1 an Allied merchant, 2 an Allied warship, 3 a neutral
    /// merchant, 4 an Allied aircraft.
    fn unit(id: UnitId) -> Option<(Side, SpottedKind)> {
        Some(match id.0 {
            1 => (Side::Allies, SpottedKind::Merchant),
            2 => (Side::Allies, SpottedKind::Warship),
            3 => (Side::Neutral, SpottedKind::Merchant),
            4 => (Side::Allies, SpottedKind::Aircraft),
            _ => return None,
        })
    }

    fn react(s: &mut Spotting, events: &[SimEvent]) -> Vec<Reaction> {
        s.react(UnitId(0), Side::Axis, events, unit)
    }

    fn gained(observer: u32, target: u32) -> SimEvent {
        SimEvent {
            tick: Tick(1),
            kind: SimEventKind::ContactGained {
                observer: UnitId(observer),
                target: UnitId(target),
            },
        }
    }

    #[test]
    fn asks_once_per_hostile_unit_seen_by_the_player() {
        let mut s = Spotting::default();
        let r = react(
            &mut s,
            &[
                gained(0, 1),
                gained(2, 0),
                gained(0, 3),
                gained(0, 1),
                gained(0, 4),
            ],
        );
        assert_eq!(
            r,
            vec![
                Reaction::Ask(SpottedKind::Merchant),
                Reaction::Ask(SpottedKind::Aircraft)
            ]
        );
        assert!(react(&mut s, &[gained(0, 1)]).is_empty(), "asked once");
        assert!(s.take_changed().is_none());
        s.set_default(SpottedKind::Warship, SpottingChoice::Dive);
        assert_eq!(
            react(&mut s, &[gained(0, 2)]),
            vec![Reaction::Act(SpottingChoice::Dive)]
        );
        let d = s.take_changed().expect("changed");
        assert_eq!(d.get(SpottedKind::Warship), Some(SpottingChoice::Dive));
        assert!(s.take_changed().is_none());
    }

    #[test]
    fn deferred_dialogs_follow_new_defaults() {
        let mut s = Spotting::default();
        s.defer(SpottedKind::Merchant);
        s.defer(SpottedKind::Merchant);
        s.defer(SpottedKind::Warship);
        s.set_default(SpottedKind::Warship, SpottingChoice::Maintain);
        assert_eq!(s.next_waiting(), Some(Reaction::Ask(SpottedKind::Merchant)));
        assert_eq!(
            s.next_waiting(),
            Some(Reaction::Act(SpottingChoice::Maintain))
        );
        assert_eq!(s.next_waiting(), None);
        assert_eq!(engage_station(true), Station::Uzo);
        assert_eq!(engage_station(false), Station::AttackPeriscope);
    }
}
