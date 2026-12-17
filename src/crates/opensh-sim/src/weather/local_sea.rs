//! The sea by position (`documentation/simulation/sensors-light-weather.md`, "Weather").
//!
//! The simulation's [`crate::sea::Sea`] is one wave field, and with no fronts (the weather is
//! uniform everywhere, twoteam/behaviour_spec_two_team.md 5.3 (A)) it is the sea everywhere:
//! the height scale is 1 and the renderer's lattice block is uniform. The functions stay as
//! the one place the sensors and the snapshot read the sea at a unit or a position.

use glam::DVec3;
use opensh_core::sea_scale::SeaScale;

use crate::state::{SimState, UnitId};

/// The height scale of the sea at `p`: 1, one sea everywhere.
pub fn sea_scale_at(_state: &SimState, _p: DVec3) -> f64 {
    1.0
}

/// Significant wave height at `p` (m): the field's.
pub fn significant_height_at(state: &SimState, _p: DVec3) -> f64 {
    state.sea.significant_height()
}

/// Significant wave height where unit `id` is (m): the field's, as the sea is one
/// scale (1 everywhere: no fronts).
pub fn unit_significant_height(state: &SimState, _id: UnitId) -> f64 {
    state.sea.significant_height()
}

/// The WMO (Douglas) sea state where unit `id` is ([`unit_significant_height`]); `None`
/// without a modelled sea (the sensors keep `SensorEnvironment::sea_state` then).
pub fn unit_sea_state(state: &SimState, id: UnitId) -> Option<f64> {
    state
        .sea
        .is_modelled()
        .then(|| crate::sea::douglas_sea_state(unit_significant_height(state, id)))
}

/// The lattice block the snapshot hands the renderer: uniform (one sea everywhere).
pub fn sea_scale_grid(_state: &SimState) -> SeaScale {
    SeaScale::default()
}

/// [`sea_scale_grid`] round `viewer` (a multiplayer machine's own boat).
pub fn sea_scale_grid_for(_state: &SimState, _viewer: Option<UnitId>) -> SeaScale {
    SeaScale::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sea_is_one_everywhere() {
        let s = SimState::new(3);
        assert_eq!(sea_scale_at(&s, DVec3::new(9e4, 0.0, 0.0)), 1.0);
        assert!(sea_scale_grid(&s).is_uniform());
        assert_eq!(
            significant_height_at(&s, DVec3::new(9e4, 0.0, 0.0)),
            s.sea.significant_height()
        );
        assert_eq!(unit_sea_state(&s, UnitId(0)), None);
    }
}
