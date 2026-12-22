//! Unit and effect data turned into renderer inputs (layer 5, beside the
//! application shell `opensh-app`): what the game (`opensh-present`) and the viewer read
//! from a unit's `.dat`/`.val` and the particle library at load, in the renderer's types.
//!
//! - [`wake_strip`]: a unit's wake strip (`ShipWake`) for the wake foam band and trail.
//! - [`ship_spray`]: a ship's spray generators, the bow spray and the hull spray book.
//! - [`hull_bubbles`]: the boats' hull bubbles under water, as hull sprays.
//! - [`data_effects`]: the weapons' particle effects (charges, shells, torpedoes, aircraft).
//! - [`charge_bursts`]: what a depth charge going off shows over time.
//! - [`torpedo_bubbles`]: the torpedoes' bubbles under water.
//! - [`air_effects`]: the aircraft's damage trails, splinter bursts and crash.
//! - [`prop_wash`]: the propeller wash under water.
//! - [`funnel_smoke`]: the look of funnel smoke.
//! - [`sinking`]: hull halves, debris models and particle sprites for sinking ships.
//! - [`combat_sprites`]: the data textures for the gunfire spray and glow sprites.
//! - [`visual_damage`]: a unit's hull damage marks.
//! - [`hull`]: a unit model's hull extent and funnel smoke outlets.
//! - [`surface_mark`]: the mark on the sea over a dived boat.
//! - [`textures`]: a TGA from the data as a renderer texture.
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod air_effects;
pub mod charge_bursts;
pub mod combat_sprites;
pub mod data_effects;
pub mod funnel_smoke;
pub mod hull;
pub mod hull_bubbles;
pub mod prop_wash;
pub mod ship_spray;
pub mod sinking;
pub mod surface_mark;
pub mod textures;
pub mod torpedo_bubbles;
pub mod visual_damage;
pub mod wake_strip;
