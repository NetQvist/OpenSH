//! OpenSH core (layer 0): types shared by every higher layer.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`coords`] | World positions and coordinate frames (ADR 0013) |
//! | [`angle`] | Angle wrapping and differences, bearings, heading vectors, compass degrees, horizontal lengths |
//! | [`math`] | Small scalar helpers (smooth steps) |
//! | [`color`] | sRGB transfer curve, relative luminance |
//! | [`bounds`] | Axis-aligned bounding boxes |
//! | [`units`] | Unit conversions (knots, nautical miles) |
//! | [`rng`] | Deterministic random building blocks (SplitMix64, xorshift, 32-bit mixers) |
//! | [`calendar`] | Gregorian dates as day counts from 1970-01-01 |
//! | [`astro`] | Sun and moon positions from date, time and place |
//! | [`visibility`] | Visibility at sea level from the mission's fog, precipitation and wind |
//! | [`fog_patches`] | Fog patches: the fog's visibility by position, shared by sensors and picture |
//! | [`parallel`] | Work spread over the cores, results in a fixed order |
//! | [`sea_scale`] | The sea's height scale by position (weather fronts), on a world lattice |
//! | [`quiet`] | Quiet mode for automated runs (`OPENSH_QUIET`): no visible window, no sound |
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod angle;
pub mod astro;
pub mod bounds;
pub mod calendar;
pub mod color;
pub mod coords;
pub mod env;
pub mod fog_patches;
pub mod math;
pub mod parallel;
pub mod quiet;
pub mod rng;
pub mod sea_scale;
pub mod units;
pub mod visibility;
