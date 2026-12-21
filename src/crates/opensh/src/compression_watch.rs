//! The time-compression ceilings the game holds from the simulation's state while a
//! situation lasts (`documentation/simulation/attention.md`, "Game-side triggers"): land
//! close to the player's boat (`Main.cfg [TIME COMPRESSION] LandProximity`), an enemy
//! holding her (`HunterState`), an escort hunting her, depth charges falling or the boat
//! hunted (`PrayState`; `opensh_sim::attention::player_hunted`), damage still going on
//! (`CriticalDamage`) and a station worn out (`CrewEfficiency`). While a situation lasts
//! the compression cannot be raised past its value; when it ends the player may raise it
//! again (nothing raises it by itself). A new contact (`EnemyDetected`, `AirEnemyDetected`,
//! any side) or a radio report that creates a new entry of the contact plot within
//! [`RADIO_REPORT_RANGE_M`] of the boat (`RadioReport`; a report that only refreshes an
//! entry still standing, a stale one too, cuts nothing) holds nothing: it cuts the
//! compression once, at that moment, and the player may raise it again at once
//! (twoteam/behaviour_spec_two_team.md 1.6 (A), twoteam/crew_reports_spec_two_team.md 2.6
//! (A); those cuts are the attention events, `CompressionLimits::limit`, and
//! `crate::sim_thread` for the reports). The simulation never reads the compression; this
//! watch only reads the state (the floor through the state's `SeabedSource`, the detection
//! through `opensh_sim::attention::player_detected`, the player's sensor tracks, damage and
//! crew) and never changes it, so a run's results are the same with or without it.
//!
//! Each situation is checked on its own interval (the land and the hunt and damage
//! every second, the crew every [`CREW_CHECK_SECONDS`]); the ceiling in between is the last
//! one found. Each ceiling lasts only while its cause lasts (no hold time; land is looked
//! for ahead on the course, [`land_ahead`], so turning away clears it). The ceilings hold
//! from the first check after a start or a load: a patrol that starts in port is near land.
//!
//! The transit levels above the data's `Maximum` (the `transit_compression` switch,
//! [`CompressionLimits::transit`]) are free only while nothing calls for attention: no
//! situation above holds and the boat's sensors hold no contact ([`contact_held`]). Otherwise
//! [`CompressionWatch::transit_ceiling`] holds them at the data's `Maximum`; every situation
//! and every one-off cut still brings the compression down to its own level, as it does from
//! the data's levels.

use glam::DVec2;
use opensh_sim::crew::{Compartment, EfficiencyLevel};
use opensh_sim::state::ClassParams;
use opensh_sim::{Side, SimState, TICKS_PER_SECOND, UnitId};

use crate::profile::CompressionLimits;

/// `LandProximity` when neither the data nor the profile gives it: stock's own settings
/// file (`[TIME COMPRESSION] LandProximity=4`; the packs ship 128).
pub const LAND_PROXIMITY: u32 = 4;
/// `HunterState` when neither the data nor the profile gives it (32 in all three sets).
pub const HUNTER_STATE: u32 = 32;
/// `CrewEfficiency` when neither the data nor the profile gives it (1 in all three sets).
pub const CREW_EFFICIENCY: u32 = 1;
/// `PrayState` when neither the data nor the profile gives it (8 in all three sets). Held
/// while the boat is hunted by an escort or depth-charged ([`prayed_on`]) and while she is
/// hunted (`opensh_sim::attention::player_hunted`: submerged with a known hostile in sight,
/// held within 1 km or selected, or after damage any hostile within 4.5 km; *reference*).
pub const PRAY_STATE: u32 = 8;

/// A radio contact report brings `RadioReport` only when what it names (the reported ship's
/// own place, a group's leader's) is within this of the player's boat, metres, and only when
/// it creates a new entry of the contact plot (twoteam/behaviour_spec_two_team.md 1.6 (A):
/// "about 100 km", measured from the boat, twoteam/crew_reports_spec_two_team.md 2.6 (A);
/// no data key carries it). The campaign applies it to the reports it hands out.
pub const RADIO_REPORT_RANGE_M: f64 = 100_000.0;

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
/// Simulation seconds between checks of the hunt and the damage.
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

/// The player's boat holds a contact on another unit, of any side: on her eyes, hydrophone,
/// sonar or radar (the transit levels' contact rule; a new contact also cuts the
/// compression once through its attention event). False with no boat.
pub fn contact_held(state: &SimState) -> bool {
    let Some(player) = state.player() else {
        return false;
    };
    let sensors = &state.sensors;
    state.units.iter().enumerate().any(|(i, u)| {
        let id = UnitId(i as u32);
        u.alive
            && !u.removed
            && id != player
            && (sensors.holds(player, id)
                || sensors.acoustic.hydrophone_fix(player, id).is_some()
                || sensors.acoustic.sonar_fix(player, id).is_some()
                || sensors.radar.holds(player, id))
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
            let rested: f64 = crew
                .members
                .iter()
                .filter(|m| m.compartment == Some(c) && m.alive())
                .map(|m| {
                    living = true;
                    let mut fresh = m.clone();
                    fresh.fatigue = crew.rules.rank(m.grade).fatigue_min;
                    crew.effect(&fresh, c)
                })
                .sum();
            living && opensh_sim::crew::model::level(rested, crew.row(c)) > EfficiencyLevel::None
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
    /// The boat is hunted (`opensh_sim::attention::player_hunted`; the `PrayState`
    /// ceiling, as [`Self::pray`]).
    player_hunted: bool,
    /// Damage going on ([`critical_damage`]).
    damaged: bool,
    /// A station worn out ([`crew_exhausted`]).
    exhausted: bool,
    /// The boat holds a contact ([`contact_held`]; looked for only with the transit levels
    /// on).
    contact: bool,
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
            self.player_hunted(opensh_sim::attention::player_hunted(state));
            self.damaged = critical_damage(state);
            self.contact = limits.transit && contact_held(state);
        }
        if tick >= self.next_crew {
            self.next_crew = every(CREW_CHECK_SECONDS);
            self.exhausted = crew_exhausted(state);
        }
        self.ceiling(limits)
    }

    /// The lowest ceiling of the situations that hold (`None`: none). Contacts hold none.
    pub fn ceiling(&self, limits: &CompressionLimits) -> Option<u32> {
        [
            self.land.then_some(limits.land_proximity),
            self.hunted.then_some(limits.hunter_state),
            (self.pray || self.player_hunted).then_some(limits.pray_state),
            self.damaged.then_some(limits.critical_damage),
            self.exhausted.then_some(limits.crew_efficiency),
        ]
        .into_iter()
        .flatten()
        .min()
        .map(|c| c.max(1))
    }

    /// The ceiling on the transit levels (`None`: they are free): the data's `Maximum` unless
    /// the transit levels are on ([`CompressionLimits::transit`]) and nothing calls for
    /// attention (no situation holds, no contact is held).
    pub fn transit_ceiling(&self, limits: &CompressionLimits) -> Option<u32> {
        let quiet = !self.contact && self.ceiling(limits).is_none();
        (!(limits.transit && quiet)).then_some(limits.maximum.max(1))
    }

    /// The ceiling the compression is held at now: the lowest of [`Self::ceiling`] and
    /// [`Self::transit_ceiling`] (`None`: nothing holds it).
    pub fn held(&self, limits: &CompressionLimits) -> Option<u32> {
        self.ceiling(limits)
            .into_iter()
            .chain(self.transit_ceiling(limits))
            .min()
    }

    /// One contact check: the boat holds a contact ([`contact_held`]; no hold time).
    pub fn contact(&mut self, held: bool) {
        self.contact = held;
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

    /// One check of the hunted state (`opensh_sim::attention::player_hunted`): held at
    /// `PrayState` with the pray check, no hold time.
    pub fn player_hunted(&mut self, hunted: bool) {
        self.player_hunted = hunted;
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
