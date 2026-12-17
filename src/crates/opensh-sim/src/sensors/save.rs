//! Patrol-save of the sensor table (ADR 0021; `crate::save`).
//!
//! Saved: the environment (daylight, visibility, sea state), the sky clock's changing part
//! and the light by place of its last update (`daylight/save.rs`), every observer's visual tracks and last positions, and the
//! hydrophone/sonar, periscope, radar, warning, decoy and radar-intercept tables (each in
//! its module), and the enemy's detection rounds (`detect::Rounds`: each unit's next round
//! and its length).
//!
//! Left out: the visual constants (`visual`: read from the data) and the shared libraries
//! (`electronics`, `equipment`: `Arc` data tables).

use opensh_save::persist::join;
use opensh_save::{DocSection, Persist, SaveError, persist_struct};

use super::*;

persist_struct!(SensorEnvironment {
    daylight,
    visibility,
    sea_state
});
persist_struct!(Track {
    progress,
    held,
    last_seen,
    last_position,
    last_velocity,
    lost_at,
    in_view,
    eta,
});

impl Persist for SensorState {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.environment.save(s, &k("environment"));
        match &self.sky {
            None => {
                s.set(&k("sky"), "");
            }
            Some(sky) => {
                s.set(&k("sky"), "1");
                sky.save(s, &k("sky"));
            }
        }
        self.places.save(s, &k("places"));
        self.tracks.save(s, &k("tracks"));
        self.positions.save(s, &k("positions"));
        self.acoustic.save(s, &k("acoustic"));
        self.periscopes.save(s, &k("periscopes"));
        self.radar.save(s, &k("radar"));
        self.warning.save(s, &k("warning"));
        self.decoys.save(s, &k("decoys"));
        self.intercept.save(s, &k("intercept"));
        self.rounds.next.save(s, &k("round_next"));
        self.rounds.length.save(s, &k("round_length"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.environment.load(s, &k("environment"))?;
        let has_sky = !opensh_save::persist::raw(s, &k("sky"))?.is_empty();
        match (&mut self.sky, has_sky) {
            (sky, false) => *sky = None,
            (Some(sky), true) => sky.load(s, &k("sky"))?,
            (None, true) => {
                return Err(SaveError::Restore(format!(
                    "[{}] the save has a sky clock, the scenario none",
                    s.name
                )));
            }
        }
        // Saves from before the light by place lack it: none until the next light update
        // (a place's sky is then worked out afresh, `daylight::place::sky_at`).
        if s.get(&join(&k("places"), "bucket")).is_some() {
            self.places.load(s, &k("places"))?;
        } else {
            self.places = Default::default();
        }
        self.tracks.load(s, &k("tracks"))?;
        self.positions.load(s, &k("positions"))?;
        self.acoustic.load(s, &k("acoustic"))?;
        self.periscopes.load(s, &k("periscopes"))?;
        self.radar.load(s, &k("radar"))?;
        self.warning.load(s, &k("warning"))?;
        self.decoys.load(s, &k("decoys"))?;
        self.intercept.load(s, &k("intercept"))?;
        // Saves from before the detection rounds lack them: every enemy unit then has a
        // round at once.
        self.rounds.next.clear();
        self.rounds.length.clear();
        if s.get(&join(&k("round_next"), "n")).is_some() {
            self.rounds.next.load(s, &k("round_next"))?;
            self.rounds.length.load(s, &k("round_length"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::save::round_trip;

    #[test]
    fn tracks_and_environment_round_trip() {
        let mut a = SensorState::default();
        a.environment.daylight = 0.123456789;
        a.environment.sea_state = 4.5;
        let t = Track {
            progress: 0.3,
            held: true,
            last_seen: Tick(55),
            last_position: DVec3::new(1.5, -2.0, 3.25),
            last_velocity: DVec3::new(0.1, 0.0, -0.2),
            lost_at: Some(Tick(9)),
            in_view: true,
            eta: Some(12.5),
        };
        a.tracks = vec![vec![Track::default(), t], Vec::new()].into();
        a.positions = vec![DVec3::ONE, DVec3::new(7.0, 0.0, 1.0)];
        let mut b = SensorState::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }

    /// The detection rounds: the next rounds and their lengths come back; the last round
    /// (read within its tick only, not saved) does not count as a difference.
    #[test]
    fn detection_rounds_round_trip() {
        let mut a = SensorState::default();
        a.rounds.begin(7, UnitId(0), Tick(40), false);
        a.rounds.begin(7, UnitId(2), Tick(41), true);
        assert!(a.rounds.round(UnitId(2), Tick(41)).is_some());
        let mut b = SensorState::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.rounds, a.rounds);
        assert!(b.rounds.due(UnitId(1), Tick(41)));
    }
}
