//! Multiplayer networking (ADR 0025): host-led lockstep over direct TCP.
//!
//! Layer 0, `std` only. The crate knows no simulation: orders travel as order text, the
//! battle's start as save text. The game (`opensh::net_game`) runs the lockstep.
//!
//! - [`msg`]: the message set, the session settings, the lobby's players.
//! - [`codec`]: length-prefixed binary frames, the messages' encoding; never panics on
//!   bad bytes.
//! - [`host`]: [`host::Host`], a session another machine joins: listens, takes hellos,
//!   keeps the lobby, broadcasts; events to the game through a channel.
//! - [`client`]: [`client::Client`], a connection to a host; events through a channel.

pub mod client;
pub mod codec;
pub mod host;
pub mod msg;

pub use msg::*;
