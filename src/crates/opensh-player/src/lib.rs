//! The player's side of the game as plain data, below the game and its presentation crates:
//! the lines shown and their ids, what the player orders and the view modes. Knows no audio,
//! window or renderer, so the maps and the presentation crates can use it without pulling
//! the sound engine in.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`messages`] | The officers' message text and the contact range classes from the data (`Messages`) |
//! | [`text_ids`] | Ids of the lines the game and the maps show (the data's, else our own) |
//! | [`controls`] | Player actions → simulation commands, fire control, the F1 list |
//! | [`attack`] | The attack stations' actions (notepad, lock, TDC, recognition manual) |
//! | [`guns`] | The gun orders before they are resolved |
//! | [`view`] | Which camera is active (`ViewMode`) and where it listens from (`Vantage`) |
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod attack;
pub mod controls;
pub mod guns;
pub mod messages;
pub mod text_ids;
pub mod view;
