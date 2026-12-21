//! The player boats' hydrophone block (the packs' rule, `Tuning::hydrophone_block_depth`):
//! her hydrophone hears nothing while her keel is shallower than her type's depth or the
//! diesels drive her, and for [`BLOCK_LINGER`] game seconds after; AI boats are never
//! blocked.

use super::AcousticState;
use crate::state::{ClassParams, SimState, UnitId};
use crate::time::Tick;

impl AcousticState {
    /// Notes this tick's cause of player boat `boat`'s hydrophone block
    /// ([`hydrophone_block_cause`]): `cause` true restarts the linger; a linger that ran out
    /// is forgotten.
    pub(crate) fn note_block(&mut self, boat: UnitId, tick: Tick, cause: bool) {
        if cause {
            self.blocks.insert(boat.0, tick);
        } else if !self.hydrophone_blocked(boat, tick) {
            self.blocks.remove(&boat.0);
        }
    }

    /// True while player boat `boat`'s hydrophone is blocked at `tick`: its cause held at a
    /// tick less than [`BLOCK_LINGER`] game seconds before ([`hydrophone_block_cause`]).
    pub fn hydrophone_blocked(&self, boat: UnitId, tick: Tick) -> bool {
        self.blocks
            .get(&boat.0)
            .is_some_and(|last| tick.0.saturating_sub(last.0) < block_linger_ticks())
    }
}

/// The packs' hydrophone block ([`hydrophone_block_cause`]): the diesels drive the boat
/// while her telegraph stands above this share of flank, ahead or astern. *Reference.*
pub const BLOCK_THROTTLE: f64 = 0.01;

/// How long the hydrophone block outlasts its cause (game seconds: counted in simulation
/// ticks, so as fast as the time compression runs and not at all while paused).
/// *Reference.*
pub const BLOCK_LINGER: f64 = 10.0;

/// The block's depths by boat type (m, keel; II, VII, IX, XXI) that the profile's older
/// on/off key `[SENSORS] HydrophoneDeafOnSnorkel=true` turns on (the packs' profile gives the
/// same values in `HydrophoneBlockDepth`). *Reference.*
pub const BLOCK_DEPTHS: [f64; 4] = [7.7, 9.0, 9.5, 8.5];

/// [`BLOCK_LINGER`] in ticks.
fn block_linger_ticks() -> u64 {
    (BLOCK_LINGER * f64::from(crate::time::TICKS_PER_SECOND)).round() as u64
}

/// The block's cause for a boat whose keel is `keel` m deep with her type's block depth
/// `depth` (m), her diesels running (`diesels`) with the telegraph at `throttle` (signed
/// share of flank): shallower than the depth, or the diesels driving her. Charging on the
/// snorkel at All Stop is no cause.
pub fn blocks_hydrophone(keel: f64, depth: f64, diesels: bool, throttle: f64) -> bool {
    keel < depth || (diesels && throttle.abs() > BLOCK_THROTTLE)
}

/// Whether the hydrophone block's cause holds for unit `id` now: only a player boat, only
/// with the data set's block depths (`Tuning::hydrophone_block_depth`, by the crew layout's
/// boat type, any other the VII's), by [`blocks_hydrophone`] on her keel depth (the depth
/// gauge's), her diesels and her telegraph's share of flank (the order rung, not the
/// throttle winding down to it: the linger counts from All Stop). AI boats are never
/// blocked.
pub fn hydrophone_block_cause(state: &SimState, id: UnitId) -> bool {
    let Some(depths) = state.tuning.hydrophone_block_depth else {
        return false;
    };
    let Some(unit) = state.units.get(id.index()) else {
        return false;
    };
    if !unit.player || !unit.alive || unit.removed {
        return false;
    }
    let ClassParams::Submarine(p) = &state.class_of(id).params else {
        return false;
    };
    let kind = crate::supplies::boat_type(state, id);
    let depth = depths[if kind < depths.len() { kind } else { 1 }];
    let keel = p.keel_depth(&state.bodies[id.index()]);
    blocks_hydrophone(
        keel,
        depth,
        state.physics.diesels_running(id),
        p.ship
            .telegraph
            .fraction(state.physics.answered(id).telegraph),
    )
}

/// Notes this tick's hydrophone block cause of every player boat
/// ([`hydrophone_block_cause`], [`AcousticState::note_block`]).
pub(crate) fn note_blocks(state: &mut SimState) {
    if state.tuning.hydrophone_block_depth.is_none() && state.sensors.acoustic.blocks.is_empty() {
        return;
    }
    let tick = state.tick;
    let causes: Vec<(UnitId, bool)> = state
        .players()
        .map(|id| (id, hydrophone_block_cause(state, id)))
        .collect();
    for (id, cause) in causes {
        state.sensors.acoustic.note_block(id, tick, cause);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Body, Side, UnitClass, UnitKind};
    use glam::DVec3;

    #[test]
    fn the_hydrophone_block_rule() {
        // A VII's block depth 9 m (keel). On the snorkel (keel 11 m) at All Stop, charging:
        // she hears.
        assert!(!blocks_hydrophone(11.0, 9.0, true, 0.0));
        // At Ahead Slow on the diesels: blocked; ahead or astern alike.
        assert!(blocks_hydrophone(11.0, 9.0, true, 0.25));
        assert!(blocks_hydrophone(11.0, 9.0, true, -0.25));
        // At the threshold itself not yet; on the motors at any speed never.
        assert!(!blocks_hydrophone(11.0, 9.0, true, BLOCK_THROTTLE));
        assert!(!blocks_hydrophone(11.0, 9.0, false, 1.0));
        // At 8 m on a VIIC: blocked, motors or not; at the depth itself she hears.
        assert!(blocks_hydrophone(8.0, 9.0, false, 0.0));
        assert!(!blocks_hydrophone(9.0, 9.0, false, 0.0));
    }

    #[test]
    fn the_block_lingers_ten_game_seconds() {
        // The cause last held at tick 100. The linger is counted in simulation ticks, the
        // game's own time: at any time compression the same ticks pass for the same game
        // seconds, and while paused none pass.
        let boat = UnitId(0);
        let mut a = AcousticState::default();
        assert!(!a.hydrophone_blocked(boat, Tick(0)));
        for k in 0..=100 {
            a.note_block(boat, Tick(k), true);
        }
        let per_second = u64::from(crate::time::TICKS_PER_SECOND);
        let mut blocked_at = Vec::new();
        for k in 101..=100 + 12 * per_second {
            a.note_block(boat, Tick(k), false);
            blocked_at.push((k, a.hydrophone_blocked(boat, Tick(k))));
        }
        let at = |s: u64| blocked_at[(s * per_second - 1) as usize];
        assert_eq!(at(9), (100 + 9 * per_second, true), "still deaf 9 s after");
        assert_eq!(at(10), (100 + 10 * per_second, false), "hearing at 10 s");
        assert!(
            blocked_at
                .iter()
                .all(|&(k, b)| b == (k < 100 + 10 * per_second))
        );
        // The spent linger is forgotten; a new cause starts it again.
        assert!(a.blocks.is_empty());
        a.note_block(boat, Tick(1000), true);
        assert!(a.hydrophone_blocked(boat, Tick(1000 + 10 * per_second - 1)));
    }

    #[test]
    fn only_player_boats_with_the_data_sets_depths_are_blocked() {
        use crate::physics::SubmarineParams;
        let mut state = SimState::new(1);
        let class = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let spawn = |state: &mut SimState, player: bool, keel: f64| {
            let ClassParams::Submarine(p) = &state.classes[class.0 as usize].params else {
                unreachable!()
            };
            let reference = p.depths.reference_depth(keel);
            state.spawn(
                "boat",
                UnitKind::Submarine,
                Side::Axis,
                class,
                player,
                Body {
                    position: DVec3::new(0.0, -reference, 0.0),
                    ..Body::default()
                },
            )
        };
        let shallow = spawn(&mut state, true, 8.0);
        let ai = spawn(&mut state, false, 8.0);
        // Stock and GWX: no depths, no block.
        assert!(!hydrophone_block_cause(&state, shallow));
        // OAE: at 8 m keel the player's boat (no crew layout: a VII's 9 m) is blocked, an
        // AI boat at the same depth never.
        state.tuning.hydrophone_block_depth = Some(BLOCK_DEPTHS);
        assert!(hydrophone_block_cause(&state, shallow));
        assert!(!hydrophone_block_cause(&state, ai));
        // Deeper than her type's depth, on the motors: she hears.
        let ClassParams::Submarine(p) = &state.classes[class.0 as usize].params else {
            unreachable!()
        };
        let deep = -p.depths.reference_depth(12.0);
        state.bodies[shallow.index()].position.y = deep;
        assert!(!hydrophone_block_cause(&state, shallow));
        // The cause noted each tick: only the player's boat carries a block.
        state.bodies[shallow.index()].position.y = 0.0;
        note_blocks(&mut state);
        let tick = state.tick;
        assert!(state.sensors.acoustic.hydrophone_blocked(shallow, tick));
        assert!(!state.sensors.acoustic.hydrophone_blocked(ai, tick));
    }
}
