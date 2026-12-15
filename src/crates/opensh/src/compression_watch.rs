//! Time-compression drops the game decides from the simulation's state, not from its events
//! (`documentation/simulation/attention.md`, "Game-side triggers"): land close to the
//! player's boat (`Main.cfg [TIME COMPRESSION] LandProximity`) and an enemy hunting her
//! (`HunterState`). ADR 0010: the simulation never reads the compression; this watch only
//! reads the state (the floor through the state's `SeabedSource`, the detection through
//! `opensh_sim::attention::player_detected`) and never changes it, so a run's results are
//! the same with or without it.
//!
//! Each trigger drops compression once at its onset (as the attention events do); the
//! player may raise it again. A hysteresis re-arms it only after the situation has cleared:
//! land farther than [`LAND_CLEAR_RANGE`], no enemy holding the boat for
//! [`HUNTED_CLEAR_SECONDS`]. The first check after a start or a load only learns the
//! situation (a patrol that starts in port does not drop at once).

use glam::DVec2;
use opensh_sim::{SimState, TICKS_PER_SECOND, Tick};

use crate::profile::CompressionLimits;

/// `LandProximity` when neither the data nor the profile gives it: stock's own settings
/// file (`[TIME COMPRESSION] LandProximity=4`; the packs ship 128).
pub const LAND_PROXIMITY: u32 = 4;
/// `HunterState` when neither the data nor the profile gives it (32 in all three sets).
pub const HUNTER_STATE: u32 = 32;

/// Land within this of the player's boat drops compression to `LandProximity`
/// (metres; *our choice*: the manual says "close proximity to ... land", no set's data
/// gives a distance; `documentation/open-values.md`).
pub const LAND_RANGE: f64 = 2000.0;
/// Land counts as cleared, re-arming the land drop, when none is within this (metres;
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
/// Simulation seconds between checks of the boat being hunted.
pub const HUNTED_CHECK_SECONDS: u64 = 1;
/// Seconds without an enemy holding the boat before the hunted drop re-arms (*our choice*).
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

/// What the watch has learnt of one trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Armed {
    /// Not checked yet (start or load): the first check only learns.
    #[default]
    Unknown,
    /// The situation holds; no new drop until it clears.
    Holding,
    /// Clear: the next onset drops.
    Ready,
}

/// The game-side compression triggers (the simulation thread keeps one).
#[derive(Debug, Clone, Default)]
pub struct CompressionWatch {
    land: Armed,
    hunted: Armed,
    /// When an enemy last held the boat (simulation seconds).
    last_hunted: Option<f64>,
    next_land: u64,
    next_hunted: u64,
}

impl CompressionWatch {
    /// Forgets what was learnt (a new mission or a loaded save).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Checks the state after a tick when a check is due; the compression to drop to at an
    /// onset (`None`: nothing new). Reads the state only.
    pub fn check(&mut self, state: &SimState, limits: &CompressionLimits) -> Option<u32> {
        let tick = state.tick.0;
        let mut cap = None;
        if tick >= self.next_land {
            self.next_land = tick + LAND_CHECK_SECONDS * u64::from(TICKS_PER_SECOND);
            cap = min(cap, self.land(land_distance(state), limits));
        }
        if tick >= self.next_hunted {
            self.next_hunted = tick + HUNTED_CHECK_SECONDS * u64::from(TICKS_PER_SECOND);
            let hunted = opensh_sim::attention::player_detected(state);
            cap = min(cap, self.hunted(state.tick, hunted, limits));
        }
        cap
    }

    /// One land check: `distance` to the nearest land or shallows found (`None`: none
    /// within [`LAND_CLEAR_RANGE`]).
    pub fn land(&mut self, distance: Option<f64>, limits: &CompressionLimits) -> Option<u32> {
        let near = distance.is_some_and(|d| d <= LAND_RANGE);
        let clear = distance.is_none_or(|d| d > LAND_CLEAR_RANGE);
        let (next, fire) = step(self.land, near, clear);
        self.land = next;
        fire.then_some(limits.land_proximity)
    }

    /// One hunted check at `tick`: `hunted` while an enemy holds the boat.
    pub fn hunted(&mut self, tick: Tick, hunted: bool, limits: &CompressionLimits) -> Option<u32> {
        let now = tick.seconds();
        if hunted {
            self.last_hunted = Some(now);
        }
        let clear = self
            .last_hunted
            .is_none_or(|t| now - t >= HUNTED_CLEAR_SECONDS);
        let (next, fire) = step(self.hunted, hunted, clear);
        self.hunted = next;
        fire.then_some(limits.hunter_state)
    }
}

/// The next state of a trigger and whether it drops compression now.
fn step(armed: Armed, on: bool, clear: bool) -> (Armed, bool) {
    match armed {
        Armed::Unknown if on => (Armed::Holding, false),
        Armed::Unknown => (Armed::Ready, false),
        Armed::Ready if on => (Armed::Holding, true),
        Armed::Holding if clear => (Armed::Ready, false),
        a => (a, false),
    }
}

fn min(a: Option<u32>, b: Option<u32>) -> Option<u32> {
    a.into_iter().chain(b).min()
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::physics::ShipParams;
    use opensh_sim::seabed::SeabedSource;
    use opensh_sim::state::ClassParams;
    use opensh_sim::{Body, Command, Order, Side, UnitClass, UnitKind, step as sim_step};
    use std::sync::Arc;

    /// Land east of `x = coast`, deep water west of it.
    #[derive(Debug)]
    struct Coast(f64);

    impl SeabedSource for Coast {
        fn depth_at(&self, x: f64, _z: f64) -> Option<f64> {
            Some(if x >= self.0 { -10.0 } else { 100.0 })
        }
    }

    fn limits() -> CompressionLimits {
        CompressionLimits {
            land_proximity: 4,
            hunter_state: 32,
            ..CompressionLimits::default()
        }
    }

    fn boat_at(x: f64, coast: Option<f64>) -> SimState {
        let mut state = SimState::new(5);
        let class = state.add_class(UnitClass {
            name: "Boat".into(),
            model: "boat.dat".into(),
            params: ClassParams::Ship(ShipParams::default()),
        });
        let mut body = Body::default();
        body.position.x = x;
        state.spawn("boat", UnitKind::Ship, Side::Axis, class, true, body);
        if let Some(c) = coast {
            state.set_seabed(Some(Arc::new(Coast(c))));
        }
        state
    }

    #[test]
    fn land_distance_finds_the_nearest_ring() {
        assert_eq!(land_distance(&boat_at(0.0, Some(1500.0))), Some(LAND_RANGE));
        assert_eq!(land_distance(&boat_at(0.0, Some(800.0))), Some(1000.0));
        assert_eq!(land_distance(&boat_at(0.0, Some(0.0))), Some(0.0));
        assert_eq!(land_distance(&boat_at(0.0, Some(5000.0))), None);
        assert_eq!(land_distance(&boat_at(0.0, None)), None);
    }

    #[test]
    fn approaching_land_drops_once_at_the_threshold() {
        let l = limits();
        let mut w = CompressionWatch::default();
        assert_eq!(w.land(None, &l), None, "the first check only learns");
        assert_eq!(
            w.land(Some(LAND_CLEAR_RANGE), &l),
            None,
            "beyond the range: not yet"
        );
        assert_eq!(w.land(Some(1000.0), &l), Some(4), "inside: drops");
        assert_eq!(w.land(Some(500.0), &l), None, "still near: no new drop");
        assert_eq!(w.land(Some(2500.0), &l), None, "between: holds");
        assert_eq!(
            w.land(Some(1000.0), &l),
            None,
            "back in without clearing: none"
        );
        assert_eq!(w.land(None, &l), None, "cleared");
        assert_eq!(
            w.land(Some(1000.0), &l),
            Some(4),
            "a new approach drops again"
        );
    }

    #[test]
    fn starting_near_land_does_not_drop() {
        let l = limits();
        let mut w = CompressionWatch::default();
        assert_eq!(w.land(Some(0.0), &l), None);
        assert_eq!(w.land(Some(0.0), &l), None);
        w.reset();
        assert_eq!(w.land(Some(0.0), &l), None, "a load learns again");
    }

    #[test]
    fn being_hunted_drops_once_and_rearms_after_a_quiet_spell() {
        let l = limits();
        let mut w = CompressionWatch::default();
        let t = |s: u64| Tick(s * u64::from(TICKS_PER_SECOND));
        assert_eq!(w.hunted(t(0), false, &l), None);
        assert_eq!(w.hunted(t(10), true, &l), Some(32));
        assert_eq!(w.hunted(t(11), true, &l), None, "still hunted");
        assert_eq!(w.hunted(t(20), false, &l), None, "lost briefly");
        assert_eq!(
            w.hunted(t(30), true, &l),
            None,
            "regained within the quiet spell"
        );
        assert_eq!(
            w.hunted(t(200), false, &l),
            None,
            "quiet for long enough: re-armed"
        );
        assert_eq!(
            w.hunted(t(210), true, &l),
            Some(32),
            "a new hunt drops again"
        );
    }

    #[test]
    fn the_check_reads_the_state_on_its_interval() {
        let l = limits();
        let mut state = boat_at(0.0, Some(3500.0));
        let mut w = CompressionWatch::default();
        assert_eq!(w.check(&state, &l), None, "learns: clear");
        // Land moves in (a new floor), the next land check is 10 s later.
        state.set_seabed(Some(Arc::new(Coast(1500.0))));
        let mut events = Vec::new();
        let mut dropped = None;
        for _ in 0..LAND_CHECK_SECONDS * u64::from(TICKS_PER_SECOND) {
            sim_step(&mut state, &[], &mut events);
            dropped = dropped.or(w.check(&state, &l));
        }
        assert_eq!(dropped, Some(4));
    }

    #[test]
    fn the_watch_does_not_change_the_run() {
        let l = limits();
        let run = |watch: bool| {
            let mut state = boat_at(0.0, Some(1200.0));
            let boat = state.player().unwrap();
            let mut w = CompressionWatch::default();
            let mut events = Vec::new();
            let orders = [Order {
                unit: boat,
                command: Command::Speed(5.0),
            }];
            for i in 0..2000 {
                let o: &[Order] = if i == 0 { &orders } else { &[] };
                sim_step(&mut state, o, &mut events);
                if watch {
                    w.check(&state, &l);
                }
            }
            (state.bodies[boat.index()], events.len())
        };
        let (a, b) = (run(false), run(true));
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
    }
}
