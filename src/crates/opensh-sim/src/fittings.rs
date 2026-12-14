//! The boat's fittings that the mod packs' keys work: the radio (D/F) aerial, the
//! interior hatches, the flag and the crew mustered on deck
//! (`documentation/simulation/fittings.md`).
//!
//! The data names the commands, keys and their meaning only (the packs' keyboard files,
//! OAE's comments "open hatches", "crew on deck", "raise flags"; the packs' help files:
//! GWX "Open interior hatches", "Fully Raise Rotating DF Antenna", OAE "Open/close command
//! room hatch"; OAE's layout buttons "DF Antenna Up", "Flag Up"); what they do here is
//! what their models do is in the packs' state graphs (`notes/formats/dat/unit-assembly.md`,
//! "Fittings"): each graph starts lowered (shut) and raises its part on its order; every
//! depth order (dive, crash dive, periscope or snorkel depth, a set depth) lowers the
//! aerial, the flag and the deck crew; the hatch graph opens and shuts on its own orders
//! only, at any depth. *Our choice* on top: the flag and the crew on deck need a surfaced
//! boat and are taken in when she leaves the surface. Nothing else depends on them (no
//! data ties the radio to the aerial). Each fitting keeps the tick it last changed, which
//! times the model's clips.

use opensh_save::persist::join;
use opensh_save::{DocSection, Persist, SaveError};

use crate::command::{Command, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::SubmarineParams;
use crate::state::{SimState, UnitClass, UnitId, UnitKind};
use crate::time::Tick;

/// A fitting the packs' keys raise and lower.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fitting {
    /// The radio (D/F) aerial (OAE and GWX Shift+V / Ctrl+V).
    Aerial,
    /// The interior hatches (OAE Shift+H / Ctrl+H "command room hatch", GWX the same keys
    /// "interior hatches": the packs' help files).
    Hatches,
    /// The flag (OAE and GWX Shift+F / Ctrl+F).
    Flag,
    /// Crew mustered on the deck (OAE and GWX Shift+D / Ctrl+D).
    CrewOnDeck,
}

impl Fitting {
    /// Every fitting, in [`Fitting::index`] order.
    pub const ALL: [Fitting; 4] = [
        Fitting::Aerial,
        Fitting::Hatches,
        Fitting::Flag,
        Fitting::CrewOnDeck,
    ];

    /// Only a surfaced boat can raise (muster) it: the flag and the crew on deck.
    pub fn needs_surface(self) -> bool {
        matches!(self, Fitting::Flag | Fitting::CrewOnDeck)
    }

    /// A depth order takes it in (the packs' aerial, flag and deck-crew graphs; not the
    /// hatches').
    pub fn lowered_by_depth_orders(self) -> bool {
        self != Fitting::Hatches
    }

    /// Position in [`Fitting::ALL`] and [`Fittings::changed`].
    pub fn index(self) -> usize {
        match self {
            Fitting::Aerial => 0,
            Fitting::Hatches => 1,
            Fitting::Flag => 2,
            Fitting::CrewOnDeck => 3,
        }
    }
}

/// One boat's fittings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fittings {
    /// The radio aerial is up.
    pub aerial_up: bool,
    /// The hatches are open.
    pub hatches_open: bool,
    /// The flag is raised.
    pub flag_up: bool,
    /// Crew are mustered on the deck.
    pub crew_on_deck: bool,
    /// The tick each fitting last changed ([`Fitting::index`] order); `None`: never (it
    /// rests as modelled).
    pub changed: [Option<Tick>; 4],
}

impl Default for Fittings {
    /// Everything lowered and shut, as the packs' graphs start.
    fn default() -> Self {
        Self {
            aerial_up: false,
            hatches_open: false,
            flag_up: false,
            crew_on_deck: false,
            changed: [None; 4],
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

    /// Simulation seconds since fitting `f` last changed at time `now` (s); infinite if it
    /// never did.
    pub fn since(&self, f: Fitting, now: f64) -> f64 {
        self.changed[f.index()].map_or(f64::INFINITY, |t| (now - t.seconds()).max(0.0))
    }

    /// Sets a fitting; a change is stamped with `tick`.
    fn set(&mut self, f: Fitting, up: bool, tick: Tick) {
        if self.is_up(f) == up {
            return;
        }
        match f {
            Fitting::Aerial => self.aerial_up = up,
            Fitting::Hatches => self.hatches_open = up,
            Fitting::Flag => self.flag_up = up,
            Fitting::CrewOnDeck => self.crew_on_deck = up,
        }
        self.changed[f.index()] = Some(tick);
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

/// Carries out a [`Command::Fitting`] order of a submarine; a depth order below the
/// surface ([`Command::Depth`], [`Command::CrashDive`]) takes in the aerial, the flag and the
/// crew on deck (silently: the dive is reported already).
pub fn apply_order(state: &mut SimState, order: Order, events: &mut Vec<SimEvent>) {
    let i = order.unit.index();
    let dives = match order.command {
        Command::CrashDive => true,
        Command::Depth(d) => d > crate::physics::model::SURFACED_TOLERANCE,
        _ => false,
    };
    if dives {
        let tick = state.tick;
        if let Some(row) = state.fittings.rows.get_mut(i) {
            for f in Fitting::ALL
                .into_iter()
                .filter(|f| f.lowered_by_depth_orders())
            {
                row.set(f, false, tick);
            }
        }
        return;
    }
    let Command::Fitting { fitting, up } = order.command else {
        return;
    };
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
    row.set(fitting, up, tick);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::FittingSet { unit, fitting, up },
    });
}

/// Takes in the flag and the crew on deck of boats that left the surface (silently: the
/// dive is reported already).
pub fn update(state: &mut SimState) {
    let tick = state.tick;
    for (i, row) in state.fittings.rows.iter_mut().enumerate() {
        if (row.flag_up || row.crew_on_deck)
            && !state.bodies.get(i).is_some_and(SubmarineParams::surfaced)
        {
            row.set(Fitting::Flag, false, tick);
            row.set(Fitting::CrewOnDeck, false, tick);
        }
    }
}

impl Persist for Fittings {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.aerial_up.save(s, &join(key, "aerial_up"));
        self.hatches_open.save(s, &join(key, "hatches_open"));
        self.flag_up.save(s, &join(key, "flag_up"));
        self.crew_on_deck.save(s, &join(key, "crew_on_deck"));
        self.changed.save(s, &join(key, "changed"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.aerial_up.load(s, &join(key, "aerial_up"))?;
        self.hatches_open.load(s, &join(key, "hatches_open"))?;
        self.flag_up.load(s, &join(key, "flag_up"))?;
        self.crew_on_deck.load(s, &join(key, "crew_on_deck"))?;
        // Saves without the change times: the fittings rest as they are.
        let changed = join(key, "changed");
        if (0..4).any(|i| s.get(&join(&changed, &i.to_string())).is_some()) {
            self.changed.load(s, &changed)?;
        }
        Ok(())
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
            aerial_up: true,
            hatches_open: true,
            flag_up: true,
            crew_on_deck: false,
            changed: [Some(Tick(40)), None, Some(Tick(7)), None],
        });
        let mut b = FittingsState::default();
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.rows, a.rows);
        assert!(b.get(UnitId(1)).aerial_up);
        assert!(!b.get(UnitId(7)).aerial_up);
    }

    #[test]
    fn the_aerial_and_the_interior_hatches_work_dived() {
        assert!(!Fitting::Aerial.needs_surface() && !Fitting::Hatches.needs_surface());
        for f in [Fitting::Flag, Fitting::CrewOnDeck] {
            assert!(f.needs_surface());
        }
        assert!(!Fitting::Hatches.lowered_by_depth_orders());
        let mut f = Fittings::default();
        assert!(!f.is_up(Fitting::Aerial));
        assert_eq!(f.since(Fitting::Flag, 10.0), f64::INFINITY);
        f.set(Fitting::Flag, true, Tick(20));
        assert!(f.is_up(Fitting::Flag));
        assert_eq!(f.since(Fitting::Flag, 3.0), 2.0);
        // Setting it again keeps the time of the change.
        f.set(Fitting::Flag, true, Tick(60));
        assert_eq!(f.changed[Fitting::Flag.index()], Some(Tick(20)));
        for (i, x) in Fitting::ALL.into_iter().enumerate() {
            assert_eq!(x.index(), i);
        }
    }
}
