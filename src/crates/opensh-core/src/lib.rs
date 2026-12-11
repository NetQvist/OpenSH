//! OpenSH core (layer 0): types shared by every higher layer.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`coords`] | World positions and coordinate frames (ADR 0013) |
//! | [`astro`] | Sun and moon positions from date, time and place |

pub mod astro;
pub mod coords;
