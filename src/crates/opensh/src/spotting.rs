//! When the contact dialog opens and what its answers do (`documentation/game/hud.md`,
//! "Contact dialog"; the dialog itself is `opensh_ui::hud::spotting`).
//!
//! The rules are the observer's (2026-12-12): the box asks whether to fight a new contact on
//! the surface. It opens for a ship or a submarine only when the boat has a deck gun that
//! is not wrecked, for an aircraft only when at least one flak gun is fitted and working;
//! not when that gun's crew is already at it, not when the sea is too rough to man the
//! guns (the boat's storm limit, `opensh_sim::guns::manning`), never for ground units.
//! One box at a time; a contact that slips out of sight before the answer closes its box
//! quietly. "Engage target!" sends the gun crew up to fight that contact, "Maintain
//! current orders!" changes nothing, "Dive to periscope depth!" orders periscope depth.
//! The box asks again each time the boat sights a unit anew, answered before or not, and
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
            .is_none_or(crate::game_hud::bridge_above_water);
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

/// The open dialog and the answers given at once on a sighting.
#[derive(Debug, Default)]
pub struct Spotting {
    /// The contact the open dialog is about.
    open: Option<(UnitId, SpottedKind)>,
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

    /// The reactions to `events` of one publish: for each hostile unit the player's boat
    /// newly sees (again or for the first time) that its guns could fight ([`GunGate`])
    /// the kind's saved answer and the box, and [`Reaction::Close`] when the open
    /// dialog's contact is lost.
    pub fn on_events(
        &mut self,
        events: &[SimEvent],
        snap: &Snapshot,
        gate: GunGate,
    ) -> Vec<Reaction> {
        let Some(player) = snap.player.as_ref().map(|p| p.id) else {
            return Vec::new();
        };
        let Some(side) = snap.units.get(player.index()).map(|u| u.side) else {
            return Vec::new();
        };
        self.react(player, side, events, gate, |id| {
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
        gate: GunGate,
        unit: impl Fn(UnitId) -> Option<(Side, SpottedKind)>,
    ) -> Vec<Reaction> {
        let mut out = Vec::new();
        for e in events {
            match e.kind {
                SimEventKind::ContactLost { observer, target }
                    if observer == player && self.open.is_some_and(|(u, _)| u == target) =>
                {
                    self.open = None;
                    out.push(Reaction::Close);
                }
                SimEventKind::ContactGained { observer, target } if observer == player => {
                    let Some((s, kind)) = unit(target) else {
                        continue;
                    };
                    if !opensh_sim::sensors::acoustic::hostile(side, s) || !gate.allows(kind) {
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
                    // One box at a time: a contact seen meanwhile is not asked about (it
                    // may be on its next sighting).
                    if self.open.is_none() {
                        self.open = Some((target, kind));
                        out.push(Reaction::Ask {
                            unit: target,
                            kind,
                            ticked: saved.is_some(),
                        });
                    }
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
mod tests {
    use super::*;
    use opensh_sim::Tick;

    #[test]
    fn later_dialogs_keep_compression_under_the_rule() {
        let rule = Some(crate::profile::DialogRule {
            later_cap: 128,
            reset_seconds: 6 * 3600,
        });
        let mut s = Spotting::default();
        assert_eq!(s.dialog_cap(SpottedKind::Merchant, 0.0, None), 1);
        assert_eq!(s.dialog_cap(SpottedKind::Merchant, 0.0, rule), 1);
        assert_eq!(s.dialog_cap(SpottedKind::Warship, 600.0, rule), 128);
        assert_eq!(s.dialog_cap(SpottedKind::Aircraft, 700.0, rule), 1);
        assert_eq!(s.dialog_cap(SpottedKind::Warship, 7.0 * 3600.0, rule), 1);
    }

    /// Unit 0 the player (Axis); 1 an Allied merchant, 2 an Allied warship, 3 a neutral
    /// merchant, 4 an Allied aircraft, 5 an Allied ground unit, 6 another Allied merchant.
    fn unit(id: UnitId) -> Option<(Side, SpottedKind)> {
        Some(match id.0 {
            1 | 6 => (Side::Allies, SpottedKind::Merchant),
            2 => (Side::Allies, SpottedKind::Warship),
            3 => (Side::Neutral, SpottedKind::Merchant),
            4 => (Side::Allies, SpottedKind::Aircraft),
            5 => (Side::Allies, SpottedKind::GroundUnit),
            _ => return None,
        })
    }

    const BOTH: GunGate = GunGate {
        deck: true,
        flak: true,
    };

    fn react(s: &mut Spotting, gate: GunGate, events: &[SimEvent]) -> Vec<Reaction> {
        s.react(UnitId(0), Side::Axis, events, gate, unit)
    }

    fn ev(kind: SimEventKind) -> SimEvent {
        SimEvent {
            tick: Tick(1),
            kind,
        }
    }

    fn gained(observer: u32, target: u32) -> SimEvent {
        ev(SimEventKind::ContactGained {
            observer: UnitId(observer),
            target: UnitId(target),
        })
    }

    fn lost(observer: u32, target: u32) -> SimEvent {
        ev(SimEventKind::ContactLost {
            observer: UnitId(observer),
            target: UnitId(target),
        })
    }

    fn ask(unit: u32, kind: SpottedKind) -> Reaction {
        Reaction::Ask {
            unit: UnitId(unit),
            kind,
            ticked: false,
        }
    }

    fn ask_ticked(unit: u32, kind: SpottedKind) -> Reaction {
        Reaction::Ask {
            unit: UnitId(unit),
            kind,
            ticked: true,
        }
    }

    fn act(unit: u32, kind: SpottedKind, choice: SpottingChoice) -> Reaction {
        Reaction::Act {
            unit: UnitId(unit),
            kind,
            choice,
        }
    }

    fn answer(kind: SpottedKind, choice: SpottingChoice, set_default: bool) -> SpottingAnswer {
        SpottingAnswer {
            kind,
            choice,
            set_default,
        }
    }

    #[test]
    fn one_box_at_a_time_for_hostiles_seen_by_the_player() {
        let mut s = Spotting::default();
        let r = react(
            &mut s,
            BOTH,
            &[
                gained(2, 0),
                gained(0, 3),
                gained(0, 5),
                gained(0, 1),
                gained(0, 4),
            ],
        );
        assert_eq!(
            r,
            vec![ask(1, SpottedKind::Merchant)],
            "one box; no neutral or ground"
        );
        assert_eq!(s.open(), Some((UnitId(1), SpottedKind::Merchant)));
        let a = answer(SpottedKind::Merchant, SpottingChoice::Maintain, false);
        assert_eq!(s.answer(&a), Some(UnitId(1)));
        assert!(s.take_changed().is_none(), "nothing saved");
        // Sighted anew after the answer: asked again (observed: the box came back).
        assert_eq!(
            react(&mut s, BOTH, &[lost(0, 1), gained(0, 1)]),
            vec![ask(1, SpottedKind::Merchant)],
        );
        s.answer(&a);
        // The aircraft seen while the box was open asks when seen again.
        assert_eq!(
            react(&mut s, BOTH, &[gained(0, 4)]),
            vec![ask(4, SpottedKind::Aircraft)]
        );
    }

    #[test]
    fn no_box_without_a_gun_that_could_fight() {
        let mut s = Spotting::default();
        let deck = GunGate {
            deck: true,
            flak: false,
        };
        assert!(react(&mut s, deck, &[gained(0, 4)]).is_empty(), "no flak");
        let flak = GunGate {
            deck: false,
            flak: true,
        };
        assert!(react(&mut s, flak, &[gained(0, 1), gained(0, 2)]).is_empty());
        // Not marked asked: once the gun can fight, the next sighting asks.
        assert_eq!(
            react(&mut s, BOTH, &[gained(0, 2)]),
            vec![ask(2, SpottedKind::Warship)]
        );
        assert!(!BOTH.allows(SpottedKind::GroundUnit));
    }

    #[test]
    fn lost_contact_closes_the_box_quietly() {
        let mut s = Spotting::default();
        react(&mut s, BOTH, &[gained(0, 1)]);
        assert!(react(&mut s, BOTH, &[lost(0, 2), lost(2, 1)]).is_empty());
        assert_eq!(react(&mut s, BOTH, &[lost(0, 1)]), vec![Reaction::Close]);
        assert_eq!(s.open(), None);
        assert_eq!(
            s.answer(&answer(SpottedKind::Merchant, SpottingChoice::Dive, true)),
            None
        );
        assert!(s.take_changed().is_none());
        // A contact gone from the snapshot (sunk) closes too.
        react(&mut s, BOTH, &[gained(0, 6)]);
        let r = s.react(UnitId(0), Side::Axis, &[], BOTH, |id| {
            (id.0 != 6).then(|| unit(id)).flatten()
        });
        assert_eq!(r, vec![Reaction::Close]);
    }

    #[test]
    fn defaults_per_kind_set_cleared_and_reset() {
        let mut s = Spotting::default();
        react(&mut s, BOTH, &[gained(0, 2)]);
        let a = answer(SpottedKind::Warship, SpottingChoice::Dive, true);
        assert_eq!(s.answer(&a), Some(UnitId(2)));
        let d = s.take_changed().expect("saved");
        assert_eq!(d.get(SpottedKind::Warship), Some(SpottingChoice::Dive));
        assert_eq!(d.get(SpottedKind::Merchant), None, "per kind");
        // The tick does not stop the box (observed): the saved answer is given at once and
        // the box still asks, ticked.
        assert_eq!(
            react(&mut s, BOTH, &[gained(0, 2)]),
            vec![
                act(2, SpottedKind::Warship, SpottingChoice::Dive),
                ask_ticked(2, SpottedKind::Warship)
            ]
        );
        let mut s2 = Spotting::new(d);
        // While a box is open the saved answer is still given, without a second box.
        assert_eq!(
            react(&mut s2, BOTH, &[gained(0, 1), gained(0, 2)]),
            vec![
                ask(1, SpottedKind::Merchant),
                act(2, SpottedKind::Warship, SpottingChoice::Dive),
            ]
        );
        // Answering unticked clears the kind's saved answer (here: none was saved).
        s2.answer(&answer(
            SpottedKind::Merchant,
            SpottingChoice::Engage,
            false,
        ));
        assert!(s2.take_changed().is_none());
        // Ticked with Maintain: saved, the box still comes back.
        let mut s3 = Spotting::new(d);
        react(&mut s3, BOTH, &[gained(0, 1)]);
        s3.answer(&answer(
            SpottedKind::Merchant,
            SpottingChoice::Maintain,
            true,
        ));
        let d3 = s3.take_changed().expect("saved");
        assert_eq!(
            d3.get(SpottedKind::Merchant),
            Some(SpottingChoice::Maintain)
        );
        assert_eq!(
            react(&mut s3, BOTH, &[gained(0, 6)]),
            vec![
                act(6, SpottedKind::Merchant, SpottingChoice::Maintain),
                ask_ticked(6, SpottedKind::Merchant)
            ]
        );
        // Unticked on a kind with a saved answer clears it.
        let mut s4 = Spotting::new(d3);
        s4.set_defaults(d3);
        s4.open = Some((UnitId(6), SpottedKind::Merchant));
        s4.answer(&answer(SpottedKind::Merchant, SpottingChoice::Dive, false));
        let d4 = s4.take_changed().expect("cleared");
        assert_eq!(d4.get(SpottedKind::Merchant), None);
        assert_eq!(d4.get(SpottedKind::Warship), Some(SpottingChoice::Dive));
        // Reset: every kind asks again.
        s4.set_defaults(SpottingDefaults::default());
        assert!(s4.take_changed().is_none());
        assert_eq!(
            react(&mut s4, BOTH, &[gained(0, 2)]),
            vec![ask(2, SpottedKind::Warship)]
        );
    }

    #[test]
    fn engage_mans_the_kinds_gun_on_the_contact() {
        let c = engage_commands(SpottedKind::Aircraft, UnitId(4));
        assert_eq!(
            c[0],
            GunCommand::Man {
                station: GunStation::Flak,
                manned: true
            }
        );
        assert_eq!(
            c[1],
            GunCommand::Target {
                station: GunStation::Flak,
                target: Some(UnitId(4))
            }
        );
        assert!(matches!(
            engage_commands(SpottedKind::Merchant, UnitId(1))[2],
            GunCommand::Mode {
                station: GunStation::Deck,
                mode: FireMode::FireAtWill
            }
        ));
        assert!(engage_commands(SpottedKind::GroundUnit, UnitId(5)).is_empty());
    }

    fn item(name: &str, status: SystemStatus) -> EquipmentView {
        EquipmentView {
            slot: 0,
            name: name.into(),
            name_string: 0,
            location: opensh_sim::crew::Compartment::DeckGun,
            health: 1.0,
            status,
            system: None,
            repair_time: None,
        }
    }

    #[test]
    fn no_gun_prompt_while_dived() {
        use opensh_sim::guns::StationView;
        use opensh_sim::physics::Depths;
        use opensh_sim::snapshot::PlayerView;
        let station = |station| StationView {
            station,
            guns: vec!["gun".into()],
            manned: false,
            ready: false,
            mode: FireMode::Hold,
            target: None,
            ammo: None,
            range: None,
            engage: None,
            aim: Default::default(),
            air: Default::default(),
            rounds: Vec::new(),
            firing: false,
            clip: 0,
            loaded: 0.0,
            mounts: Vec::new(),
        };
        let combat = CombatView {
            stations: vec![station(GunStation::Deck), station(GunStation::Flak)],
            ..CombatView::default()
        };
        let depths = Depths::default();
        let at = |keel: f64| Snapshot {
            tick: Tick(0),
            units: Vec::new(),
            player: Some(PlayerView {
                keel_depth: keel,
                depths,
                ..PlayerView::default()
            }),
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            sea_scale: Default::default(),
            hazards: Default::default(),
            land: Vec::new(),
            clock_shift_s: 0,
        };
        assert_eq!(GunGate::of(&at(depths.keel), &combat), BOTH);
        assert_eq!(
            GunGate::of(&at(depths.periscope), &combat),
            GunGate::default()
        );
    }

    #[test]
    fn wrecked_guns_do_not_count() {
        use SystemStatus::*;
        assert!(working(&[], "deckgun", 1), "no damage model");
        assert!(working(&[item("DeckGun", Damaged)], "deckgun", 1));
        assert!(!working(&[item("DeckGun", Destroyed)], "deckgun", 1));
        assert!(!working(&[item("DeckGun", NotWorking)], "deckgun", 1));
        let flak = [
            item("FlakGun1", Destroyed),
            item("FlakGun2", Functional),
            item("FlakGun3", Functional),
        ];
        assert!(!working(&flak, "flakgun", 1), "the one fitted is wrecked");
        assert!(working(&flak, "flakgun", 2), "one of two still works");
    }
}
