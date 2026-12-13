//! The boat's deck fittings that the mod packs' keys work: the radio (D/F) aerial, the
//! hatches, the flag and the crew mustered on deck (`documentation/simulation/fittings.md`).
//!
//! The data names the commands and keys only (the packs' keyboard files, OAE's comments
//! "open hatches", "crew on deck", "raise flags"; OAE's layout buttons "DF Antenna Up",
//! "Flag Up"); what they do here is *our choice*: the aerial must be up for the radio to
//! receive or send; the hatches, the flag and the crew on deck need a surfaced boat and
//! are taken in when she leaves the surface. Every boat starts with the aerial up and
//! the rest in.

use opensh_save::persist::join;
use opensh_save::{DocSection, Persist, SaveError};

use crate::command::{Command, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::SubmarineParams;
use crate::state::{SimState, UnitClass, UnitId, UnitKind};

/// A fitting the packs' keys raise and lower.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fitting {
    /// The radio (D/F) aerial (OAE and GWX Shift+V / Ctrl+V).
    Aerial,
    /// The hatches (OAE Shift+H / Ctrl+H, GWX the same keys by our reading).
    Hatches,
    /// The flag (OAE and GWX Shift+F / Ctrl+F).
    Flag,
    /// Crew mustered on the deck (OAE and GWX Shift+D / Ctrl+D).
    CrewOnDeck,
}

impl Fitting {
    /// Only a surfaced boat can raise (open, muster) it.
    pub fn needs_surface(self) -> bool {
        self != Fitting::Aerial
    }
}

/// One boat's fittings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fittings {
    /// The radio aerial is up (the radio can receive and send).
    pub aerial_up: bool,
    /// The hatches are open.
    pub hatches_open: bool,
    /// The flag is raised.
    pub flag_up: bool,
    /// Crew are mustered on the deck.
    pub crew_on_deck: bool,
}

impl Default for Fittings {
    fn default() -> Self {
        Self {
            aerial_up: true,
            hatches_open: false,
            flag_up: false,
            crew_on_deck: false,
        }
    }
}

impl Fittings {
    /// Whether a fitting is up (open, mustered).
    pub fn is_up(&self, f: Fitting) -> bool {
        match f {
            Fitting::Aerial => self.aerial_up,
            Fitting::Hatches => self.hatches_open,
            Fitting::Flag => self.flag_up,
            Fitting::CrewOnDeck => self.crew_on_deck,
        }
    }

    fn set(&mut self, f: Fitting, up: bool) {
        match f {
            Fitting::Aerial => self.aerial_up = up,
            Fitting::Hatches => self.hatches_open = up,
            Fitting::Flag => self.flag_up = up,
            Fitting::CrewOnDeck => self.crew_on_deck = up,
        }
    }
}

/// The fittings of every unit (`SimState::fittings`).
#[derive(Debug, Clone, Default)]
pub struct FittingsState {
    rows: Vec<Fittings>,
}

impl FittingsState {
    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, _id: UnitId, _class: &UnitClass) {
        self.rows.push(Fittings::default());
    }

    /// The unit's fittings (the defaults for an unknown unit).
    pub fn get(&self, unit: UnitId) -> Fittings {
        self.rows.get(unit.index()).copied().unwrap_or_default()
    }
}

/// Whether the unit's radio aerial is up (a unit without a row: yes).
pub fn aerial_up(state: &SimState, unit: UnitId) -> bool {
    state.fittings.get(unit).aerial_up
}

/// Carries out a [`Command::Fitting`] order of a submarine.
pub fn apply_order(state: &mut SimState, order: Order, events: &mut Vec<SimEvent>) {
    let Command::Fitting { fitting, up } = order.command else {
        return;
    };
    let i = order.unit.index();
    if state
        .units
        .get(i)
        .is_none_or(|u| u.kind != UnitKind::Submarine)
    {
        return;
    }
    let surfaced = SubmarineParams::surfaced(&state.bodies[i]);
    let tick = state.tick;
    let unit = order.unit;
    if up && fitting.needs_surface() && !surfaced {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::FittingRefused { unit, fitting },
        });
        return;
    }
    let Some(row) = state.fittings.rows.get_mut(i) else {
        return;
    };
    row.set(fitting, up);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::FittingSet { unit, fitting, up },
    });
}

/// Takes in the hatches, the flag and the crew on deck of boats that left the surface
/// (silently: the dive is reported already).
pub fn update(state: &mut SimState) {
    for (i, row) in state.fittings.rows.iter_mut().enumerate() {
        if (row.hatches_open || row.flag_up || row.crew_on_deck)
            && !state.bodies.get(i).is_some_and(SubmarineParams::surfaced)
        {
            row.hatches_open = false;
            row.flag_up = false;
            row.crew_on_deck = false;
        }
    }
}

impl Persist for Fittings {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.aerial_up.save(s, &join(key, "aerial_up"));
        self.hatches_open.save(s, &join(key, "hatches_open"));
        self.flag_up.save(s, &join(key, "flag_up"));
        self.crew_on_deck.save(s, &join(key, "crew_on_deck"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.aerial_up.load(s, &join(key, "aerial_up"))?;
        self.hatches_open.load(s, &join(key, "hatches_open"))?;
        self.flag_up.load(s, &join(key, "flag_up"))?;
        self.crew_on_deck.load(s, &join(key, "crew_on_deck"))
    }
}

/// Save of the fittings (`[sim fittings]`): per unit the four switches. Nothing is left
/// out.
impl Persist for FittingsState {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.rows.save(s, &join(key, "rows"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.rows.load(s, &join(key, "rows"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fittings_round_trip() {
        let mut a = FittingsState::default();
        a.rows.push(Fittings::default());
        a.rows.push(Fittings {
            aerial_up: false,
            hatches_open: true,
            flag_up: true,
            crew_on_deck: false,
        });
        let mut b = FittingsState::default();
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.rows, a.rows);
        assert!(!b.get(UnitId(1)).aerial_up);
        assert!(b.get(UnitId(7)).aerial_up);
    }

    #[test]
    fn only_the_aerial_works_dived() {
        assert!(!Fitting::Aerial.needs_surface());
        for f in [Fitting::Hatches, Fitting::Flag, Fitting::CrewOnDeck] {
            assert!(f.needs_surface());
        }
        let mut f = Fittings::default();
        f.set(Fitting::Flag, true);
        assert!(f.is_up(Fitting::Flag) && f.is_up(Fitting::Aerial));
    }
}
