//! The time-compression ceilings the game holds from the simulation's state while a
//! situation lasts (`documentation/simulation/attention.md`, "Game-side triggers"): land
//! close to the player's boat (`Main.cfg [TIME COMPRESSION] LandProximity`), an enemy
//! hunting her (`HunterState`), a contact held on an enemy ship or submarine
//! (`EnemyDetected`) or aircraft (`AirEnemyDetected`), damage still going on
//! (`CriticalDamage`) and a station worn out (`CrewEfficiency`). While a situation lasts the
//! compression cannot be raised past its value; when it ends the player may raise it again
//! (nothing raises it by itself). ADR 0010: the simulation never reads the compression; this
//! watch only reads the state (the floor through the state's `SeabedSource`, the detection
//! through `opensh_sim::attention::player_detected`, the player's sensor tracks, damage and
//! crew) and never changes it, so a run's results are the same with or without it.
//!
//! Each situation is checked on its own interval (the land every [`LAND_CHECK_SECONDS`], the
//! hunt, contacts and damage every [`FAST_CHECK_SECONDS`], the crew every
//! [`CREW_CHECK_SECONDS`]); the ceiling in between is the last one found. Land and the hunt
//! hold with a hysteresis: land until none is within [`LAND_CLEAR_RANGE`], the hunt until no
//! enemy held the boat for [`HUNTED_CLEAR_SECONDS`]. The ceilings hold from the first check
//! after a start or a load: a patrol that starts in port is near land.

use glam::DVec2;
use opensh_sim::crew::{Compartment, EfficiencyLevel};
use opensh_sim::{Side, SimState, TICKS_PER_SECOND, Tick, UnitKind};

use crate::profile::CompressionLimits;

/// `LandProximity` when neither the data nor the profile gives it: stock's own settings
/// file (`[TIME COMPRESSION] LandProximity=4`; the packs ship 128).
pub const LAND_PROXIMITY: u32 = 4;
/// `HunterState` when neither the data nor the profile gives it (32 in all three sets).
pub const HUNTER_STATE: u32 = 32;
/// `CrewEfficiency` when neither the data nor the profile gives it (1 in all three sets).
pub const CREW_EFFICIENCY: u32 = 1;
/// `PrayState` when neither the data nor the profile gives it (8 in all three sets). Read,
/// not applied (`documentation/open-values.md`).
pub const PRAY_STATE: u32 = 8;

/// Land within this of the player's boat holds compression at `LandProximity`
/// (metres; *our choice*: the manual says "close proximity to ... land", no set's data
/// gives a distance; `documentation/open-values.md`).
pub const LAND_RANGE: f64 = 2000.0;
/// Land counts as cleared, ending the land ceiling, when none is within this (metres;
/// *our choice*, the hysteresis).
pub const LAND_CLEAR_RANGE: f64 = 3000.0;
/// Water shallower than this counts as land (metres; *our choice*: shoals and sandbanks
/// the boat cannot cross surfaced).
pub const SHALLOWS: f64 = 5.0;
/// Bearings sampled on each ring around the boat (every 30°).
const BEARINGS: usize = 12;
/// Rings sampled out to [`LAND_CLEAR_RANGE`] (metres).
const RINGS: [f64; 4] = [500.0, 1000.0, LAND_RANGE, LAND_CLEAR_RANGE];
/// Simulation seconds between land checks (at ×1024 a boat at 8 kn moves about 40 m).
pub const LAND_CHECK_SECONDS: u64 = 10;
/// Simulation seconds between checks of the hunt, the contacts and the damage.
pub const FAST_CHECK_SECONDS: u64 = 1;
/// Simulation seconds between checks of the crew (fatigue changes over minutes).
pub const CREW_CHECK_SECONDS: u64 = 10;
/// Seconds without an enemy holding the boat before the hunted ceiling ends (*our choice*).
pub const HUNTED_CLEAR_SECONDS: f64 = 120.0;

/// The nearest land or shallows within [`LAND_CLEAR_RANGE`] of the player's boat, by the
/// rings sampled (metres; `None`: none found, no boat or no floor known).
pub fn land_distance(state: &SimState) -> Option<f64> {
    let player = state.player()?;
    if !state.seabed.has_source() {
        return None;
    }
    let p = state.bodies[player.index()].position;
    let here = DVec2::new(p.x, p.z);
    let shallow = |q: DVec2| {
        state
            .seabed
            .depth_at(q.x, q.y)
            .is_some_and(|d| d < SHALLOWS)
    };
    if shallow(here) {
        return Some(0.0);
    }
    RINGS.into_iter().find(|&r| {
        (0..BEARINGS).any(|i| {
            let a = i as f64 * std::f64::consts::TAU / BEARINGS as f64;
            shallow(here + DVec2::new(a.sin(), a.cos()) * r)
        })
    })
}

/// The enemy contacts the player's boat holds on its sensor tracks: (a ship or submarine,
/// an aircraft). Live units of the other side only (neutrals do not hold compression).
pub fn player_contacts(state: &SimState) -> (bool, bool) {
    let Some(player) = state.player() else {
        return (false, false);
    };
    let side = state.units[player.index()].side;
    let (mut ship, mut air) = (false, false);
    for c in state.sensors.contacts_of(player) {
        let Some(u) = state.units.get(c.target.index()) else {
            continue;
        };
        if !u.alive || u.removed || u.side == side || u.side == Side::Neutral {
            continue;
        }
        match u.kind {
            UnitKind::Ship | UnitKind::Submarine => ship = true,
            UnitKind::Aircraft => air = true,
            UnitKind::Torpedo => {}
        }
    }
    (ship, air)
}

/// Damage still going on aboard the player's boat: a fire, or flooding not under control
/// (`DamageState::flooding_unchecked`: a leak or hole still being worked on, or water the
/// pumps cannot keep up with; *our reading* of `CriticalDamage` held: the damage the
/// attention event drops for, while it is not under control). A breach the pumps keep up
/// with does not hold it: breaches are only sealed in port.
pub fn critical_damage(state: &SimState) -> bool {
    let Some(player) = state.player() else {
        return false;
    };
    state.fire.burning(player) || state.damage.flooding_unchecked(player)
}

/// A station of the player's boat worn out: a compartment other than the quarters, with
/// living men in it, whose efficiency is down to none while the same men rested would
/// work it (*our reading* of `CrewEfficiency`: the efficiency lost through fatigue).
pub fn crew_exhausted(state: &SimState) -> bool {
    let Some(player) = state.player() else {
        return false;
    };
    let Some(crew) = state.crew.get(player) else {
        return false;
    };
    Compartment::ALL
        .into_iter()
        .filter(|c| !c.is_quarters() && crew.layout.has(*c))
        .filter(|&c| crew.status(c).level == EfficiencyLevel::None)
        .any(|c| {
            let mut living = false;
            let mut boost = 0.0f64;
            let rested: f64 = crew
                .members
                .iter()
                .filter(|m| m.compartment == Some(c) && m.alive())
                .map(|m| {
                    living = true;
                    boost = boost.max(m.compartment_boost);
                    let mut fresh = m.clone();
                    fresh.fatigue = crew.rules.rank(m.grade).fatigue_min;
                    crew.effect(&fresh, c)
                })
                .sum();
            living
                && opensh_sim::crew::model::level(rested * (1.0 + boost.max(0.0)), crew.row(c))
                    > EfficiencyLevel::None
        })
}

/// The situations that hold a ceiling and when each is next checked (the simulation
/// thread keeps one; the soak's pilot too).
#[derive(Debug, Clone, Default)]
pub struct CompressionWatch {
    /// Land within [`LAND_RANGE`], until none within [`LAND_CLEAR_RANGE`].
    land: bool,
    /// An enemy holds the boat, or did within [`HUNTED_CLEAR_SECONDS`].
    hunted: bool,
    /// When an enemy last held the boat (simulation seconds).
    last_hunted: Option<f64>,
    /// A contact held on an enemy ship or submarine.
    ship_contact: bool,
    /// A contact held on an enemy aircraft.
    air_contact: bool,
    /// Damage going on ([`critical_damage`]).
    damaged: bool,
    /// A station worn out ([`crew_exhausted`]).
    exhausted: bool,
    next_land: u64,
    next_fast: u64,
    next_crew: u64,
}

impl CompressionWatch {
    /// Forgets what was learnt (a new mission or a loaded save).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Checks the state after a tick for the situations due; the ceiling now (`None`:
    /// nothing holds the compression). Reads the state only.
    pub fn check(&mut self, state: &SimState, limits: &CompressionLimits) -> Option<u32> {
        let tick = state.tick.0;
        let every = |s: u64| tick + s * u64::from(TICKS_PER_SECOND);
        if tick >= self.next_land {
            self.next_land = every(LAND_CHECK_SECONDS);
            self.land(land_distance(state));
        }
        if tick >= self.next_fast {
            self.next_fast = every(FAST_CHECK_SECONDS);
            self.hunted(state.tick, opensh_sim::attention::player_detected(state));
            let (ship, air) = player_contacts(state);
            self.contacts(ship, air);
            self.damaged = critical_damage(state);
        }
        if tick >= self.next_crew {
            self.next_crew = every(CREW_CHECK_SECONDS);
            self.exhausted = crew_exhausted(state);
        }
        self.ceiling(limits)
    }

    /// The lowest ceiling of the situations that hold (`None`: none). A contact's is not
    /// below the player's minimum while it is switched on (the packs' Shift+N,
    /// [`CompressionLimits::minimum`]).
    pub fn ceiling(&self, limits: &CompressionLimits) -> Option<u32> {
        let minimum = limits.minimum.filter(|_| limits.minimum_on);
        let contact = |c: u32| minimum.map_or(c, |m| c.max(m));
        [
            self.land.then_some(limits.land_proximity),
            self.hunted.then_some(limits.hunter_state),
            self.ship_contact.then(|| contact(limits.enemy_detected)),
            self.air_contact.then(|| contact(limits.air_enemy_detected)),
            self.damaged.then_some(limits.critical_damage),
            self.exhausted.then_some(limits.crew_efficiency),
        ]
        .into_iter()
        .flatten()
        .min()
        .map(|c| c.max(1))
    }

    /// One land check: `distance` to the nearest land or shallows found (`None`: none
    /// within [`LAND_CLEAR_RANGE`]).
    pub fn land(&mut self, distance: Option<f64>) {
        if distance.is_some_and(|d| d <= LAND_RANGE) {
            self.land = true;
        } else if distance.is_none_or(|d| d > LAND_CLEAR_RANGE) {
            self.land = false;
        }
    }

    /// One hunted check at `tick`: `hunted` while an enemy holds the boat.
    pub fn hunted(&mut self, tick: Tick, hunted: bool) {
        let now = tick.seconds();
        if hunted {
            self.last_hunted = Some(now);
        }
        self.hunted = self
            .last_hunted
            .is_some_and(|t| now - t < HUNTED_CLEAR_SECONDS);
    }

    /// One contact check: an enemy ship or submarine held, an enemy aircraft held.
    pub fn contacts(&mut self, ship: bool, air: bool) {
        self.ship_contact = ship;
        self.air_contact = air;
    }

    /// Sets the damage and crew situations ([`Self::check`] reads them from the state).
    #[cfg(test)]
    fn set_damage_and_crew(&mut self, damaged: bool, exhausted: bool) {
        self.damaged = damaged;
        self.exhausted = exhausted;
    }
}

#[cfg(test)]
mod tests;
