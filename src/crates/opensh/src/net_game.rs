//! Multiplayer: co-operative wolfpack battles over direct TCP (ADR 0025;
//! `documentation/game/multiplayer.md`; the original's: `notes/observed/ui/multiplayer.md`).
//!
//! One machine hosts (`opensh_net::host`), the others join by address
//! (`opensh_net::client`); every machine runs the whole simulation in lockstep on the
//! players' orders, the host's simulation thread leading. The parts:
//!
//! | Module | Content |
//! |--------|---------|
//! | [`lobby`] | The hello's checks, the boats to pick, the settings between the pages and the session, the room's rows |
//! | [`battle`] | The data's multiplayer missions; building the battle (seats, realism, crews, start save) and rebuilding it on every machine |
//! | [`lockstep`] | Leading and following on the simulation thread (`crate::sim_thread`, `ReplayMode::Net`) |
//! | [`pump`] | The network during the battle: orders, compressions, resyncs, chat between the session and the thread |
//! | [`results`] | WOLFPACK RESULTS and RANKING from the state |
//! | [`headless`] | Battles without the window (`--host`, `--join`) and the tests' machines |
//! | [`controller`] | The window's session: the pages' actions, the lobby, the battle's start, chat, observers, results |

pub mod battle;
pub mod controller;
pub mod headless;
pub mod lobby;
pub mod lockstep;
pub mod pump;
pub mod results;

pub use controller::NetGame;
pub use lockstep::{Lockstep, NetControl, NetStatus};
