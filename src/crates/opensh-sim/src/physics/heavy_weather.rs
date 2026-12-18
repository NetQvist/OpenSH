//! The wind's cut of the ordered speed (`documentation/simulation/sea.md`, "Heavy weather";
//! twoteam/behaviour_spec_two_team.md 1.12 (A; A? for sparing the player)).
//!
//! Stock and OAE have no such rule: a ship or boat keeps her ordered speed in any wind; only
//! her own motion in the waves and a screw out of the water cost way. GWX's patch cuts the
//! ordered speed of every computer-controlled ship and boat by the wind: to
//! [`CUT_STRONG`] of the order from a wind of [`WIND_STRONG`] m/s, to [`CUT_FRESH`] from
//! [`WIND_FRESH`] (the wind in whole metres a second), for orders ahead between
//! [`ORDER_MIN`] and [`ORDER_MAX`] m/s. It cuts the order, so the screws turn for the lower
//! speed and she settles there, at any heading and whatever her length. The player's boat
//! is spared (A?). The cut is reviewed each simulated second (`Row::storm_cap`, the factor)
//! and applied to the order for the engine's step; the order itself stands.

use super::{ClassParams, Row, SimState};
use crate::time::TICKS_PER_SECOND;

/// From this whole wind (m/s) the order is cut to [`CUT_FRESH`].
pub const WIND_FRESH: f64 = 10.0;
/// The share of the order kept from [`WIND_FRESH`].
pub const CUT_FRESH: f64 = 0.85;
/// From this whole wind (m/s) the order is cut to [`CUT_STRONG`].
pub const WIND_STRONG: f64 = 14.0;
/// The share of the order kept from [`WIND_STRONG`].
pub const CUT_STRONG: f64 = 0.70;
/// Orders ahead below this (m/s) keep their value.
pub const ORDER_MIN: f64 = 1.5;
/// Orders ahead above this (m/s) keep their value.
pub const ORDER_MAX: f64 = 40.0;

/// The share of an order kept in a wind of `wind` m/s (`None`: no cut), taken in whole
/// metres a second (13.9 counts as 13).
pub fn wind_cut(wind: f64) -> Option<f64> {
    let w = wind.floor();
    if !w.is_finite() || w < WIND_FRESH {
        None
    } else if w < WIND_STRONG {
        Some(CUT_FRESH)
    } else {
        Some(CUT_STRONG)
    }
}

/// Reviews every hull's sea scale (`Row::sea_scale`) and every computer-controlled ship's
/// and boat's cut, once per simulated second (start of `physics`); without the set's rule
/// (`Tuning::wind_cuts_orders`, GWX) nobody is cut.
pub(super) fn update(state: &mut SimState) {
    if !state.tick.0.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
        return;
    }
    let rule = state.tuning.wind_cuts_orders;
    for i in 0..state.units.len().min(state.physics.rows.len()) {
        let u = &state.units[i];
        let params = &state.classes[u.class.0 as usize].params;
        let hull = matches!(params, ClassParams::Ship(_) | ClassParams::Submarine(_));
        let cut = if rule && u.alive && hull && !u.player {
            crate::weather::wind_at(state, state.bodies[i].position).and_then(wind_cut)
        } else {
            None
        };
        let row = &mut state.physics.rows[i];
        // Aircraft too: the sea under them, for their lookouts' waves term (`sensors`).
        row.sea_scale = 1.0;
        row.storm_cap = cut;
    }
}

/// Cuts `row`'s ahead order (a speed, or the telegraph's step of `max_speed` m/s) by its
/// wind cut; returns the order to put back after the engine's step (`None`: not cut).
pub(super) fn limit_order(
    telegraph: &super::Telegraph,
    max_speed: f64,
    row: &mut Row,
) -> Option<(super::EngineOrder, Option<f64>)> {
    let cut = row.storm_cap?;
    let wanted = match row.helm.ordered_speed {
        Some(v) => v,
        None => telegraph.fraction(row.helm.telegraph) * max_speed,
    };
    (ORDER_MIN..=ORDER_MAX).contains(&wanted).then(|| {
        let held = (row.helm.telegraph, row.helm.ordered_speed);
        row.helm.ordered_speed = Some(wanted * cut);
        held
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cut_steps_at_whole_winds() {
        assert_eq!(wind_cut(9.99), None);
        assert_eq!(wind_cut(10.0), Some(CUT_FRESH));
        assert_eq!(wind_cut(13.9), Some(CUT_FRESH));
        assert_eq!(wind_cut(14.0), Some(CUT_STRONG));
        assert_eq!(wind_cut(15.0), Some(CUT_STRONG));
        assert_eq!(wind_cut(f64::NAN), None);
    }
}
