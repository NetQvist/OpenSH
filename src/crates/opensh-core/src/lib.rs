//! OpenSH core (layer 0): types shared by every higher layer.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`coords`] | World positions and coordinate frames (ADR 0013) |
//! | [`astro`] | Sun and moon positions from date, time and place |
//! | [`visibility`] | Visibility at sea level from the mission's fog, precipitation and wind |

pub mod astro;
pub mod coords;
pub mod visibility;
