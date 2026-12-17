//! The time-compression ceilings the game holds from the simulation's state while a
//! situation lasts (`documentation/simulation/attention.md`, "Game-side triggers"): land
//! close to the player's boat (`Main.cfg [TIME COMPRESSION] LandProximity`), an enemy
//! hunting her (`HunterState`), a contact held on an enemy ship or submarine
//! (`EnemyDetected`) or aircraft (`AirEnemyDetected`), an escort hunting her or depth
//! charges falling (`PrayState`), damage still going on
//! (`CriticalDamage`) and a station worn out (`CrewEfficiency`). While a situation lasts the
//! compression cannot be raised past its value; when it ends the player may raise it again
//! (nothing raises it by itself). ADR 0010: the simulation never reads the compression; this
//! watch only reads the state (the floor through the state's `SeabedSource`, the detection
//! through `opensh_sim::attention::player_detected`, the player's sensor tracks, damage and
//! crew) and never changes it, so a run's results are the same with or without it.
//!
//! Each situation is checked on its own interval (the land and the hunt, contacts and damage
//! every second, the crew every [`CREW_CHECK_SECONDS`]); the ceiling in between is the last
//! one found. Each ceiling lasts only while its cause lasts (no hold time; land is looked
//! for ahead on the course, [`land_ahead`], so turning away clears it). The ceilings hold
//! from the first check after a start or a load: a patrol that starts in port is near land.

use glam::DVec2;
use opensh_sim::crew::{Compartment, EfficiencyLevel};
use opensh_sim::state::ClassParams;
use opensh_sim::{Side, SimState, TICKS_PER_SECOND, UnitId, UnitKind};

use crate::profile::CompressionLimits;

/// `LandProximity` when neither the data nor the profile gives it: stock's own settings
/// file (`[TIME COMPRESSION] LandProximity=4`; the packs ship 128).
pub const LAND_PROXIMITY: u32 = 4;
/// `HunterState` when neither the data nor the profile gives it (32 in all three sets).
pub const HUNTER_STATE: u32 = 32;
/// `CrewEfficiency` when neither the data nor the profile gives it (1 in all three sets).
pub const CREW_EFFICIENCY: u32 = 1;
/// `PrayState` when neither the data nor the profile gives it (8 in all three sets). Held
/// while the boat is hunted by an escort or depth-charged ([`prayed_on`]).
pub const PRAY_STATE: u32 = 8;

/// The look-ahead along the course, metres (twoteam/behaviour_spec_two_team.md 1.6 (A):
/// "about 200 m"; no data key carries it; `documentation/open-values/sensors.md`).
pub const LOOK_AHEAD_METRES: f64 = 200.0;
/// The look-ahead in seconds of travel at the present speed (twoteam/behaviour_spec_two_team.md
/// 1.6 (A): "about 200 s").
pub const LOOK_AHEAD_SECONDS: f64 = 200.0;
/// The sea floor ahead within this of the keel counts as land, metres
/// (twoteam/behaviour_spec_two_team.md 1.6 (A): "about 5 m of keel depth").
pub const KEEL_CLEARANCE: f64 = 5.0;
/// Spacing of the floor samples along the look-ahead (metres; *our choice*).
const SAMPLE_STEP: f64 = 100.0;
/// Simulation seconds between land checks (turning away clears it at once, so every second).
pub const LAND_CHECK_SECONDS: u64 = 1;
/// Simulation seconds between checks of the hunt, the contacts and the damage.
pub const FAST_CHECK_SECONDS: u64 = 1;
/// Simulation seconds between checks of the crew (fatigue changes over minutes).
pub const CREW_CHECK_SECONDS: u64 = 10;
/// Depth charges within this of the player's boat count as falling on her (metres; *our
/// choice*, the attention range of explosions, `opensh_sim::attention::EXPLOSION_RANGE`).
pub const CHARGE_RANGE: f64 = opensh_sim::attention::EXPLOSION_RANGE;

/// Whether the sea floor along the player's course ahead comes within [`KEEL_CLEARANCE`] of
/// her keel: the floor sampled from the boat out to [`LOOK_AHEAD_METRES`] plus
/// [`LOOK_AHEAD_SECONDS`] of travel at her speed, in the direction she moves (land is a
/// floor above the sea). False with no boat or no floor known.
pub fn land_ahead(state: &SimState) -> bool {
    let Some(player) = state.player() else {
        return false;
    };
    if !state.seabed.has_source() {
        return false;
    }
    let body = &state.bodies[player.index()];
    let keel = match &state.class_of(player).params {
        ClassParams::Submarine(p) => p.keel_depth(body),
        _ => body.depth(),
    };
    let here = DVec2::new(body.position.x, body.position.z);
    let f = body.forward();
    let dir = DVec2::new(f.x, f.z) * body.speed.signum();
    let reach = LOOK_AHEAD_METRES + LOOK_AHEAD_SECONDS * body.speed.abs();
    let steps = (reach / SAMPLE_STEP).ceil() as usize;
    (0..=steps).any(|i| {
        let d = (i as f64 * SAMPLE_STEP).min(reach);
        let q = here + dir * d;
        state
            .seabed
            .depth_at(q.x, q.y)
            .is_some_and(|floor| floor - keel < KEEL_CLEARANCE)
    })
}

/// An enemy escort hunts the player's boat or depth charges are in the water near her
/// (`PrayState`; twoteam/behaviour_spec_two_team.md 1.6 (A): "hunted or depth-charged").
pub fn prayed_on(state: &SimState) -> bool {
    let Some(player) = state.player() else {
        return false;
    };
    let side = state.units[player.index()].side;
    let p = state.bodies[player.index()].position;
    let hunting = state.units.iter().enumerate().any(|(i, u)| {
        u.alive
            && !u.removed
            && u.side != side
            && u.side != Side::Neutral
            && state.asw.escort(UnitId(i as u32)).is_some_and(|e| {
                e.target == Some(player) && e.mode != opensh_sim::asw::EscortMode::Patrol
            })
    });
    hunting
        || state.asw.charges().iter().any(|c| {
            state
                .units
                .get(c.escort.index())
                .is_some_and(|u| u.side != side)
                && (c.position.x - p.x).hypot(c.position.z - p.z) <= CHARGE_RANGE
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
    /// Land ahead on the course ([`land_ahead`]).
    land: bool,
    /// An enemy holds the boat.
    hunted: bool,
    /// An escort hunts the boat or depth charges fall ([`prayed_on`]).
    pray: bool,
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
            self.land(land_ahead(state));
        }
        if tick >= self.next_fast {
            self.next_fast = every(FAST_CHECK_SECONDS);
            self.hunted(opensh_sim::attention::player_detected(state));
            self.prayed(prayed_on(state));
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
            self.pray.then_some(limits.pray_state),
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

    /// One land check: land `ahead` on the course (no hold: turning away clears it).
    pub fn land(&mut self, ahead: bool) {
        self.land = ahead;
    }

    /// One hunted check: an enemy holds the boat (no hold time).
    pub fn hunted(&mut self, hunted: bool) {
        self.hunted = hunted;
    }

    /// One pray check: an escort hunts the boat or depth charges fall.
    pub fn prayed(&mut self, pray: bool) {
        self.pray = pray;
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
