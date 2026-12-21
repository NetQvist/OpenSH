//! Patrol-save of the sensor table (`crate::save`).
//!
//! Saved: the environment (daylight, visibility, sea state), the sky clock's changing part
//! and the light by place of its last update (`daylight/save.rs`), every observer's visual tracks and last positions, and the
//! hydrophone/sonar, periscope, radar, warning, decoy and radar-intercept tables (each in
//! its module), the enemy's detection rounds (`detect::Rounds`: each unit's next round
//! and its length), the watches' sweeping beams (re-made by a load, kept by a load in step,
//! `crate::save::restore_in_step`) and the gun flashes still fading (a game saved within
//! 10 s of a round loads with its light; older saves load with none).
//!
//! Left out: the visual constants (`visual`: read from the data) and the shared libraries
//! (`electronics`, `equipment`: `Arc` data tables).

use opensh_save::Value;
use opensh_save::json::load_into;
use serde::{Deserialize, Serialize};

use super::daylight::SavedSky;
use super::*;

/// The sensor table as saved. The tables below with unsaved parts (the sets, the masts'
/// figures, the families) load into the rebuilt ones in place.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSensors {
    environment: SensorEnvironment,
    sky: Option<SavedSky>,
    places: daylight::place::PlaceLights,
    tracks: Value,
    positions: Vec<DVec3>,
    acoustic: Value,
    periscopes: Value,
    radar: Value,
    warning: Value,
    decoys: Value,
    intercept: Value,
    round_next: Vec<Tick>,
    round_length: Vec<f64>,
    watch_beams: Vec<detect::Beam>,
    flashes: Vec<(UnitId, Tick)>,
}

impl opensh_save::Mirror for SensorState {
    type Saved = SavedSensors;

    fn to_saved(&self) -> SavedSensors {
        use opensh_save::to_value;
        SavedSensors {
            environment: self.environment,
            sky: self.sky.as_ref().map(daylight::SkyClock::saved),
            places: self.places.clone(),
            tracks: to_value(&self.tracks),
            positions: self.positions.clone(),
            acoustic: to_value(&self.acoustic),
            periscopes: to_value(&self.periscopes),
            radar: to_value(&self.radar),
            warning: to_value(&self.warning),
            decoys: to_value(&self.decoys),
            intercept: to_value(&self.intercept),
            round_next: self.rounds.next.clone(),
            round_length: self.rounds.length.clone(),
            watch_beams: self.watch_beams.clone(),
            flashes: self.flashes.clone(),
        }
    }

    fn load_saved(&mut self, s: SavedSensors) -> Result<(), String> {
        self.environment = s.environment;
        match (&mut self.sky, s.sky) {
            (sky, None) => *sky = None,
            (Some(sky), Some(saved)) => sky.load_saved(saved),
            (None, Some(_)) => return Err("the save has a sky clock, the scenario none".into()),
        }
        self.places = s.places;
        let table = |name: &str, e: opensh_save::JsonError| e.at_key(name).to_string();
        load_into(&mut self.tracks, &s.tracks).map_err(|e| table("tracks", e))?;
        self.positions = s.positions;
        load_into(&mut self.acoustic, &s.acoustic).map_err(|e| table("acoustic", e))?;
        load_into(&mut self.periscopes, &s.periscopes).map_err(|e| table("periscopes", e))?;
        load_into(&mut self.radar, &s.radar).map_err(|e| table("radar", e))?;
        load_into(&mut self.warning, &s.warning).map_err(|e| table("warning", e))?;
        load_into(&mut self.decoys, &s.decoys).map_err(|e| table("decoys", e))?;
        load_into(&mut self.intercept, &s.intercept).map_err(|e| table("intercept", e))?;
        self.rounds.next = s.round_next;
        self.rounds.length = s.round_length;
        // A save without them (older ones) keeps the rebuilt beams at their start.
        if s.watch_beams.len() == self.watch_beams.len() {
            self.watch_beams = s.watch_beams;
        }
        self.flashes = s.flashes;
        Ok(())
    }

    fn blank() -> SensorState {
        SensorState::default()
    }
}

opensh_save::mirror_serde!(SensorState);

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

    /// The gun flashes: a flash still fading comes back with its unit and tick, and lights
    /// its ship as before the save.
    #[test]
    fn gun_flashes_round_trip() {
        let mut a = SensorState::default();
        a.flashes = vec![(UnitId(3), Tick(120)), (UnitId(1), Tick(95))];
        let mut b = SensorState::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.flashes, a.flashes);
        assert_eq!(
            b.gun_flash(UnitId(3), Tick(150)),
            a.gun_flash(UnitId(3), Tick(150))
        );
        assert!(b.gun_flash(UnitId(3), Tick(150)) > 0.0);
    }
}
