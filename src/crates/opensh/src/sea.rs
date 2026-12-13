//! The sea: the scenario's weather as a wave field (`opensh-ocean`, ADR 0015), evaluated
//! into grids for the renderer's ocean pass (`documentation/rendering/ocean.md`, "Ocean").
//!
//! The grids, the [`SeaWorker`] thread (window) and synchronous [`evaluate`] (headless,
//! deterministic) are shared with the viewer in `opensh_app::sea` and re-exported here;
//! this module adds the scenario weather; the mission weather → sea state mapping is the
//! simulation's (`opensh_sim::sea`), re-exported here.
//!
//! The grids are also sampled on the CPU to float the markers of submerged units on the
//! waves. Hull wave motion (heave, pitch, roll) comes from the simulation in the snapshot
//! poses; the simulation's sea is set from the same weather (`opensh_sim::sea`).

pub use opensh_app::sea::{SeaGrids, SeaUpload, SeaWorker, compass_xz, evaluate, field_threads};
use opensh_sim::mission::Weather;

/// Wind speed (m/s) for the built-in slice scenario, which sets no weather: the mission
/// editor's default (`notes/manual/mission-editor/mission-parameters.md`).
pub const SLICE_WIND_SPEED: f64 = 5.0;

pub use opensh_sim::sea::{sea_state, wind_direction};

/// The weather the game uses for a scenario: the mission's own, or for the built-in slice
/// scenario (no mission file) a [`SLICE_WIND_SPEED`] wind blowing south, until the slice
/// sets its own weather; `wind` (the `--wind` flag) overrides the speed.
pub fn scenario_weather(weather: Weather, is_mission: bool, wind: Option<f64>) -> Weather {
    let mut w = weather;
    if !is_mission {
        w.wind_speed = SLICE_WIND_SPEED;
        w.wind_heading_deg = 180.0;
    }
    if let Some(speed) = wind {
        w.wind_speed = speed;
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;

    #[test]
    fn wind_heading_is_the_direction_of_travel() {
        let east = wind_direction(90.0);
        assert!((east - DVec2::X).length() < 1e-12, "{east}");
        let north = wind_direction(0.0);
        assert!((north - DVec2::new(0.0, -1.0)).length() < 1e-12, "{north}");
        let s = sea_state(&Weather {
            wind_speed: 12.0,
            wind_heading_deg: 180.0,
            ..Weather::default()
        });
        assert_eq!(s.wind.speed, 12.0);
        assert!((s.wind.direction - DVec2::Y).length() < 1e-12);
        let bad = sea_state(&Weather {
            wind_speed: f64::NAN,
            wind_heading_deg: f64::INFINITY,
            ..Weather::default()
        });
        assert_eq!(bad.wind.speed, 0.0);
    }

    #[test]
    fn slice_gets_a_default_wind() {
        let w = Weather::default();
        assert_eq!(scenario_weather(w, true, None), w);
        assert_eq!(
            scenario_weather(w, false, None).wind_speed,
            SLICE_WIND_SPEED
        );
        assert_eq!(scenario_weather(w, true, Some(15.0)).wind_speed, 15.0);
    }
}
