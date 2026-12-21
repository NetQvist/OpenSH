//! Unit conversions repeated across the crates (one definition each).

/// Metres per nautical mile.
pub const NAUTICAL_MILE: f64 = 1852.0;
/// Metres per second per knot (`1852 / 3600`).
pub const KNOT: f64 = 1852.0 / 3600.0;
/// Metres per second per knot for movement by the mission and campaign layers, the units
/// they move off the physics (a campaign route walked to a time, a mission's head start):
/// 0.51499933, about 0.1 % above [`KNOT`] (*reference*). The mission layer's movement
/// convention; physics-driven units, air launches and every display keep [`KNOT`].
pub const MISSION_KNOT: f64 = 0.514_999_33;
/// Metres per second per knot in `f32` (`1852 / 3600` rounded once to `f32`).
pub const KNOT_F32: f32 = 1852.0 / 3600.0;
/// Knots per metre per second (`3600 / 1852`).
pub const MS_TO_KNOTS: f64 = 3600.0 / 1852.0;

/// Metres (and metres a second) in one unit of the wake strips' and spray generators'
/// widths, heights and speeds (`ShipWake`, `FastGenSpeedControl`, `FastGenHeightControl`):
/// our reading, Likely (`notes/formats/val.md`, "Units"): a merchant's strip starts ±2.8
/// across, as wide as its band of foam observed (±28 m), the boat's turns full white at
/// 0.5 (about 10 kn, as observed), a torpedo's height band 0 … 10 spans its running depths.
pub const WAKE_DATA_UNIT: f64 = 10.0;
/// [`WAKE_DATA_UNIT`] as `f32`.
pub const WAKE_DATA_UNIT_F32: f32 = 10.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knots() {
        assert!((10.0 * KNOT * MS_TO_KNOTS - 10.0).abs() < 1e-12);
        assert!((f64::from(KNOT_F32) - KNOT).abs() < 1e-7);
        assert_eq!(NAUTICAL_MILE / 3600.0, KNOT);
    }

    #[test]
    fn the_mission_layer_knot_is_a_tenth_of_a_percent_long() {
        let ratio = MISSION_KNOT / KNOT;
        assert!((1.0010..1.0012).contains(&ratio), "{ratio}");
        // A day at 8 knots: about 384 m more on the mission layer.
        let more = 8.0 * (MISSION_KNOT - KNOT) * 86_400.0;
        assert!((more - 383.5).abs() < 1.0, "{more}");
    }
}
