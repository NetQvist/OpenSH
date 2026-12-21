//! When the contact dialog opens and what its answers do (`documentation/game/hud.md`,
//! "Contact dialog"; the dialog itself is `opensh_ui::hud::spotting`).
//!
//! The rules are the observer's (2026-12-12): the box asks whether to fight a new contact on
//! the surface. It opens for a ship or a submarine only when the boat has a deck gun that
//! is not wrecked, for an aircraft only when at least one flak gun is fitted and working;
//! not when that gun's crew is already at it, not when the sea is too rough to man the
//! guns (the boat's storm limit, `opensh_sim::guns::manning`), never for ground units.
//! One box per kind in sight: while the lookouts hold a hostile unit of a kind, another of
//! that kind opens none, and of several seen together the nearest is asked about; a second
//! kind waits until the open box is answered (*reference*). A Naval Academy course has no
//! box (*reference*). A contact that slips out of sight before the answer closes its box
//! quietly. "Engage target!" sends the gun crew up to fight that contact, "Maintain
//! current orders!" changes nothing, "Dive to periscope depth!" orders periscope depth.
//! The box asks again each time the boat sights a kind anew, answered before or not, and
//! "Set as default action" does not stop it (observed with the night escorts: "WARSHIP
//! SPOTTED!" came back after it was answered, the tick did not stop it): the ticked answer
//! is kept per kind and given at once on each new sighting, and the box still opens, its
//! tick shown ticked (*our reading* of what the tick does); unticked, answering clears
//! the kind's saved answer. Opening the box drops time compression to ×1 (observed by an
//! agent playing the original stock game, 2026-12-12; the game runs on behind it).

use opensh_sim::damage::{EquipmentView, SystemStatus};
use opensh_sim::guns::{FireMode, GunCommand, GunStation};
use opensh_sim::snapshot::{Snapshot, UnitView};
use opensh_sim::state::ShipCategory;
use opensh_sim::{Side, SimEvent, SimEventKind, UnitId, UnitKind};
use opensh_ui::hud::{SpottedKind, SpottingAnswer, SpottingChoice};
use opensh_ui::settings::SpottingDefaults;

use crate::combat::CombatView;

/// What to do about a new contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    /// Open the dialog for `unit`.
    Ask {
        /// The contact.
        unit: UnitId,
        /// Its kind (the title).
        kind: SpottedKind,
        /// The kind has a saved answer (given at once, [`Reaction::Act`]): the tick box
        /// opens ticked.
        ticked: bool,
    },
    /// Give the kind's saved answer about `unit` at once (the box still asks).
    Act {
        /// The contact.
        unit: UnitId,
        /// Its kind.
        kind: SpottedKind,
        /// The answer.
        choice: SpottingChoice,
    },
    /// The open dialog's contact is out of sight (or gone): close it, do nothing.
    Close,
}

/// Which gun stations could fight a new contact now ([`GunGate::of`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GunGate {
    /// A deck gun fitted and not wrecked, its crew below, the sea not too rough.
    pub deck: bool,
    /// A flak gun fitted and working, its crew below, the sea not too rough.
    pub flak: bool,
}

/// The gun station that fights a kind (`None`: ground units, never asked about).
pub fn station_for(kind: SpottedKind) -> Option<GunStation> {
    match kind {
        SpottedKind::Warship | SpottedKind::Merchant | SpottedKind::Submarine => {
            Some(GunStation::Deck)
        }
        SpottedKind::Aircraft => Some(GunStation::Flak),
        SpottedKind::GroundUnit => None,
    }
}

impl GunGate {
    /// From the player's gun stations, the damage page's equipment and the storm limit;
    /// none while the boat is dived (`game_hud::bridge_above_water`).
    pub fn of(snap: &Snapshot, combat: &CombatView) -> Self {
        let surfaced = snap
            .player
            .as_ref()
            .is_none_or(opensh_hud::game_hud::bridge_above_water);
        let equipment = snap
            .player
            .as_ref()
            .and_then(|p| p.damage.as_ref())
            .map_or(&[][..], |d| &d.equipment[..]);
        let open = |station: GunStation, prefix: &str| {
            combat
                .stations
                .iter()
                .find(|v| v.station == station)
                .is_some_and(|v| {
                    surfaced
                        && !v.manned
                        && !combat.guns_too_rough
                        && working(equipment, prefix, v.guns.len())
                })
        };
        GunGate {
            deck: open(GunStation::Deck, "deckgun"),
            flak: open(GunStation::Flak, "flakgun"),
        }
    }

    /// Whether the box may open for `kind`.
    pub fn allows(self, kind: SpottedKind) -> bool {
        match station_for(kind) {
            Some(GunStation::Deck) => self.deck,
            Some(GunStation::Flak) => self.flak,
            None => false,
        }
    }
}

/// Whether one of a station's `mounts` guns works, by the damage page's items named
/// `prefix…` (`DeckGun`, `FlakGun1..3`; the first `mounts` of them in name order are read
/// as the fitted ones, *ours*). No such item (a boat without the damage model): working.
/// Damaged guns work; not working and destroyed ones do not.
fn working(equipment: &[EquipmentView], prefix: &str, mounts: usize) -> bool {
    let mut items: Vec<&EquipmentView> = equipment
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().starts_with(prefix))
        .collect();
    if items.is_empty() {
        return true;
    }
    items.sort_by(|a, b| a.name.cmp(&b.name));
    items
        .iter()
        .take(mounts.max(1))
        .any(|e| matches!(e.status, SystemStatus::Functional | SystemStatus::Damaged))
}

/// The gun orders of "Engage target!": man the kind's station, lay it on `unit`, fire at
/// will (empty for ground units).
pub fn engage_commands(kind: SpottedKind, unit: UnitId) -> Vec<GunCommand> {
    let Some(station) = station_for(kind) else {
        return Vec::new();
    };
    vec![
        GunCommand::Man {
            station,
            manned: true,
        },
        GunCommand::Target {
            station,
            target: Some(unit),
        },
        GunCommand::Mode {
            station,
            mode: FireMode::FireAtWill,
        },
    ]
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

/// Parses a contact kind (`warship`, `merchant`, `submarine`, `aircraft`).
pub fn parse_kind(s: &str) -> Option<SpottedKind> {
    match s.trim().to_ascii_lowercase().as_str() {
        "warship" => Some(SpottedKind::Warship),
        "merchant" => Some(SpottedKind::Merchant),
        "submarine" => Some(SpottedKind::Submarine),
        "aircraft" => Some(SpottedKind::Aircraft),
        _ => None,
    }
}

/// The kinds the box asks about, in the order they are asked.
const ASKED: [SpottedKind; 4] = [
    SpottedKind::Warship,
    SpottedKind::Merchant,
    SpottedKind::Submarine,
    SpottedKind::Aircraft,
];

/// A unit as the box's rules see it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    side: Side,
    kind: SpottedKind,
    /// From the player's boat (m).
    distance: f64,
}

/// The open dialog and the answers given at once on a sighting.
#[derive(Debug, Default)]
pub struct Spotting {
    /// The contact the open dialog is about.
    open: Option<(UnitId, SpottedKind)>,
    /// Per kind of [`ASKED`]: the contact to ask about once no box is open.
    waiting: [Option<UnitId>; ASKED.len()],
    /// Never asks ([`Spotting::silent`]).
    silent: bool,
    defaults: SpottingDefaults,
    /// The defaults changed (the shell saves them).
    changed: bool,
    /// Game time (s) of the first dialog under a data set's dialog rule.
    first_dialog: Option<f64>,
}

impl Spotting {
    /// With the saved defaults.
    pub fn new(defaults: SpottingDefaults) -> Self {
        Spotting {
            defaults,
            ..Spotting::default()
        }
    }

    /// Without the box: a Naval Academy course never asks (*reference*).
    pub fn silent(mut self) -> Self {
        self.silent = true;
        self
    }

    /// The reactions to `events` of one publish. A hostile unit the lookouts newly see is
    /// asked about only while they hold no other hostile unit of its kind; of several of a
    /// kind seen together only the nearest is. A kind that comes up while a box is open
    /// waits for the answer. For the unit asked about, if its guns could fight it
    /// ([`GunGate`]): the kind's saved answer and the box; [`Reaction::Close`] when the
    /// open dialog's contact is lost.
    pub fn on_events(
        &mut self,
        events: &[SimEvent],
        snap: &Snapshot,
        gate: GunGate,
    ) -> Vec<Reaction> {
        let Some(player) = snap.player.as_ref().map(|p| p.id) else {
            return Vec::new();
        };
        let Some(own) = snap.unit(player) else {
            return Vec::new();
        };
        let (side, at) = (own.side, own.position);
        let held: Vec<UnitId> = snap.contacts.iter().map(|c| c.target).collect();
        self.react(player, side, events, gate, &held, |id| {
            snap.unit(id).filter(|u| u.alive).and_then(|u| {
                Some(Seen {
                    side: u.side,
                    kind: kind_of(u)?,
                    distance: u.position.distance(at),
                })
            })
        })
    }

    /// [`Self::on_events`] with the units the lookouts `held` after the events and a live,
    /// reportable unit looked up by `unit`.
    fn react(
        &mut self,
        player: UnitId,
        side: Side,
        events: &[SimEvent],
        gate: GunGate,
        held: &[UnitId],
        unit: impl Fn(UnitId) -> Option<Seen>,
    ) -> Vec<Reaction> {
        if self.silent {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut gained: Vec<UnitId> = Vec::new();
        for e in events {
            match e.kind {
                SimEventKind::ContactLost { observer, target } if observer == player => {
                    gained.retain(|&u| u != target);
                    for w in &mut self.waiting {
                        *w = w.filter(|&u| u != target);
                    }
                    if self.open.is_some_and(|(u, _)| u == target) {
                        self.open = None;
                        out.push(Reaction::Close);
                    }
                }
                SimEventKind::ContactGained { observer, target } if observer == player => {
                    gained.push(target);
                }
                _ => {}
            }
        }
        // Sunk or gone before the answer: closed as if lost.
        if let Some((u, _)) = self.open
            && unit(u).is_none()
        {
            self.open = None;
            out.push(Reaction::Close);
        }
        let hostile =
            |id: UnitId| unit(id).filter(|u| opensh_sim::sensors::acoustic::hostile(side, u.side));
        for (kind, waiting) in ASKED.into_iter().zip(&mut self.waiting) {
            let of_kind = |id: &UnitId| hostile(*id).filter(|u| u.kind == kind);
            // One of the kind is in sight already: another is no news.
            if held
                .iter()
                .any(|id| !gained.contains(id) && of_kind(id).is_some())
            {
                continue;
            }
            let nearest = gained
                .iter()
                .filter_map(|id| Some((*id, of_kind(id)?.distance)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((id, _)) = nearest {
                *waiting = Some(id);
            }
        }
        for (kind, waiting) in ASKED.into_iter().zip(&mut self.waiting) {
            if self.open.is_some() {
                break;
            }
            let Some(target) = waiting.take() else {
                continue;
            };
            if hostile(target).is_none() || !gate.allows(kind) {
                continue;
            }
            let saved = self.defaults.get(kind);
            if let Some(choice) = saved {
                out.push(Reaction::Act {
                    unit: target,
                    kind,
                    choice,
                });
            }
            self.open = Some((target, kind));
            out.push(Reaction::Ask {
                unit: target,
                kind,
                ticked: saved.is_some(),
            });
        }
        out
    }

    /// The compression cap of opening the dialog for `kind` at game time `now` (s): ×1
    /// without a data set's `rule` (stock) and, under it, for the first dialog and every
    /// aircraft dialog; a later one within the rule's reset time is capped at its
    /// `later_cap` only (the situation's own cap already applies).
    pub fn dialog_cap(
        &mut self,
        kind: SpottedKind,
        now: f64,
        rule: Option<crate::profile::DialogRule>,
    ) -> u32 {
        let Some(rule) = rule else {
            return 1;
        };
        if kind == SpottedKind::Aircraft {
            return 1;
        }
        match self.first_dialog {
            Some(t) if now - t < f64::from(rule.reset_seconds) => rule.later_cap.max(1),
            _ => {
                self.first_dialog = Some(now);
                1
            }
        }
    }

    /// The contact the open dialog is about.
    pub fn open(&self) -> Option<(UnitId, SpottedKind)> {
        self.open
    }

    /// The dialog could not open (the layout lacks it): forget it.
    pub fn dismiss(&mut self) {
        self.open = None;
    }

    /// The player answered: records or clears the kind's default ("Set as default
    /// action" ticked or not) and returns the contact the answer is about.
    pub fn answer(&mut self, a: &SpottingAnswer) -> Option<UnitId> {
        let (unit, _) = self.open.take()?;
        let new = a.set_default.then_some(a.choice);
        if self.defaults.get(a.kind) != new {
            self.defaults.set(a.kind, new);
            self.changed = true;
        }
        Some(unit)
    }

    /// Replaces the defaults (the options' "Reset default action"); not reported back.
    pub fn set_defaults(&mut self, defaults: SpottingDefaults) {
        self.defaults = defaults;
    }

    /// The defaults, if they changed since the last call.
    pub fn take_changed(&mut self) -> Option<SpottingDefaults> {
        std::mem::take(&mut self.changed).then_some(self.defaults)
    }
}

#[cfg(test)]
mod tests;
