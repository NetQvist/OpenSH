//! Ships slowing in heavy weather (`documentation/simulation/sea.md`, "Heavy weather"): a
//! rule of our own. No data set has one and it was not observed
//! (`documentation/open-values.md`); every constant here is a *guess*.
//!
//! Besides the speed the waves take from every hull ([`super::model::wave_speed_factor`],
//! involuntary), the master of an AI surface ship eases her down in a heavy sea to spare
//! hull and cargo: once the significant wave height where she is passes [`FREE_HS`], her
//! speed is limited to a share of her flank speed that falls with the height over it and
//! rises with the square root of her length (a long hull bridges the waves), more for a
//! merchant (laden, low freeboard) than for a warship. The limit is reviewed each simulated
//! second in steps of [`STEP`] with a dead band, saved with the physics, and applied to the
//! ordered speed (the order itself stands, as the snorkel's wind limit); the waves' own
//! loss comes on top. Convoys keep station at their slowest merchant's speed in the sea
//! (`convoy::drive::storm_limit`).

use glam::DVec2;

use super::{ClassParams, Row, SimState};
use crate::time::TICKS_PER_SECOND;
use crate::weather::local_sea::LocalSea;

/// Significant wave height (m) up to which nobody slows (the top of sea state 4, "moderate").
pub const FREE_HS: f64 = 2.5;
/// Share of the flank speed given up per metre of wave height over [`FREE_HS`] per
/// 1/√(length in m): merchants.
pub const MERCHANT_SLOWING: f64 = 1.2;
/// The same for warships (built and manned to be driven harder).
pub const WARSHIP_SLOWING: f64 = 0.9;
/// The limit never goes below this share of the flank speed (steerage way and headway
/// into the sea).
pub const MIN_SHARE: f64 = 0.3;
/// The limit moves in steps of this share, and only once the rule is more than a step
/// away from it (no hunting about a step).
pub const STEP: f64 = 0.05;

/// Share of the flank speed a master keeps in a sea of significant height `hs` (m), for a
/// hull of `length` (m): `1 − k·(H_s − FREE_HS)/√L`, at least [`MIN_SHARE`].
pub fn storm_share(hs: f64, length: f64, merchant: bool) -> f64 {
    let over = (hs - FREE_HS).max(0.0);
    if over == 0.0 || !over.is_finite() {
        return 1.0;
    }
    let k = if merchant {
        MERCHANT_SLOWING
    } else {
        WARSHIP_SLOWING
    };
    (1.0 - k * over / length.max(1.0).sqrt()).clamp(MIN_SHARE, 1.0)
}

/// The next limit from the current one and the rule's share now (dead band [`STEP`]).
pub fn next_cap(current: Option<f64>, share: f64) -> Option<f64> {
    let now = current.unwrap_or(1.0);
    if (share - now).abs() <= STEP {
        return current;
    }
    // Whole steps as a quotient, so a step reads exactly (0.7, not 14 × 0.05).
    let stepped = ((share / STEP).round() / (1.0 / STEP).round()).clamp(MIN_SHARE, 1.0);
    (stepped < 1.0).then_some(stepped)
}

/// Reviews every hull's sea scale (`Row::sea_scale`) and every AI surface ship's limit,
/// once per simulated second (start of `physics`).
pub(super) fn update(state: &mut SimState) {
    if !state.tick.0.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
        return;
    }
    let field_hs = state.sea.significant_height();
    let local = LocalSea::of(state);
    for i in 0..state.units.len().min(state.physics.rows.len()) {
        let u = &state.units[i];
        let row = &mut state.physics.rows[i];
        let params = &state.classes[u.class.0 as usize].params;
        if !u.alive || matches!(params, ClassParams::Torpedo(_)) {
            row.storm_cap = None;
            continue;
        }
        // Aircraft too: the sea under them, for their lookouts' waves term (`sensors`).
        let at = state.bodies[i].position;
        row.sea_scale = local.map_or(1.0, |l| l.scale_at(DVec2::new(at.x, at.z)));
        row.storm_cap = match params {
            ClassParams::Ship(p) if !u.player => {
                let hs = field_hs * row.sea_scale;
                next_cap(
                    row.storm_cap,
                    storm_share(hs, p.hull.length, p.is_merchant()),
                )
            }
            _ => None,
        };
    }
}

/// Limits `row`'s ahead order to its storm cap of `max_speed` (m/s); returns the order to
/// put back after the engine's step (`None`: not limited).
pub(super) fn limit_order(
    telegraph: &super::Telegraph,
    max_speed: f64,
    row: &mut Row,
) -> Option<(super::EngineOrder, Option<f64>)> {
    let cap = row.storm_cap? * max_speed;
    let wanted = match row.helm.ordered_speed {
        Some(v) => v,
        None => telegraph.fraction(row.helm.telegraph) * max_speed,
    };
    (wanted > cap + 1e-9).then(|| {
        let held = (row.helm.telegraph, row.helm.ordered_speed);
        row.helm.ordered_speed = Some(cap);
        held
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_hulls_and_merchants_slow_first_and_calm_seas_slow_nobody() {
        assert_eq!(storm_share(2.0, 30.0, true), 1.0);
        let trawler = storm_share(5.0, 30.0, true);
        let freighter = storm_share(5.0, 140.0, true);
        let destroyer = storm_share(5.0, 100.0, false);
        assert!(
            trawler < freighter && freighter < 1.0,
            "{trawler} {freighter}"
        );
        assert!(destroyer > storm_share(5.0, 100.0, true));
        assert!(storm_share(20.0, 10.0, true) >= MIN_SHARE);
        // Rougher: slower.
        assert!(storm_share(7.0, 140.0, true) < freighter);
    }

    #[test]
    fn the_cap_moves_in_steps_with_a_dead_band() {
        assert_eq!(next_cap(None, 0.98), None);
        assert_eq!(next_cap(None, 0.8), Some(0.8));
        // Within a step: kept.
        assert_eq!(next_cap(Some(0.8), 0.84), Some(0.8));
        assert_eq!(next_cap(Some(0.8), 0.7), Some(0.7));
        // Back to calm: lifted.
        assert_eq!(next_cap(Some(0.7), 1.0), None);
    }
}
