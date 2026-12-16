//! The multiplayer pages (`documentation/ui/multiplayer-pages.md`;
//! `notes/observed/ui/multiplayer.md`, ADR 0025): the data's `Net …` pages driven with plain
//! models, knowing nothing of the network or the simulation.
//!
//! The game keeps what the pages show in `FrontEndData::net` ([`NetData`]: one model per
//! page), calls [`refresh`] after changing it and [`open`] to bring up a page the network
//! decides on (the session room after a join, the password question, the results, the
//! in-battle chat); every choice comes back as [`Action::Net`] with a [`NetAction`].
//!
//! The flow: MULTIPLAYER → [`NetName`] (`Page Net Main`: the name box first, then the
//! local game button; the online service's button hidden) → [`NetJoin`] (`Page Net Lobby`
//! made a join-by-address page: no discovery, the host's address is typed) → Create game:
//! [`NetSessionSettings`] (`Page Net SessionSettings`) → [`NetMissions`]
//! (`Page Net GameSettings`, Normal) or [`NetGenerated`] (`Page Net Mission Settings`) →
//! [`NetSession`] (`Page Net Session`, the session room); after the battle [`NetResults`]
//! (`Page Net Results`) and [`NetRanking`] (`Page Net Clasament`). In battle: [`NetChat`]
//! (`Page Net Chat`), [`NetFinal`] (`Page Net Final`: observer or return to base) and
//! [`NetStatus`] (`Group Net Status`: Synchronizing, Changing Files, ...). The texts are
//! the data's strings; OpenSH's own lines ([`own`]) only for what the data lacks (the
//! address).

use opensh_formats::menu::{ItemId, ItemKind};

use super::super::{Action, Dialog, Nav, Screen, ScreenCtx, ScreenStack};
use super::{profile_line, text_of};
use crate::Ui;
use crate::format::{Arg, format};
use crate::settings::Preset;
use crate::state::UiEvent;

mod battle;
mod join;
mod layout;
mod model;
mod name;
mod results;
mod room;
mod session;

pub use battle::*;
pub use join::*;
pub use model::*;
pub use name::*;
pub use results::*;
pub use room::*;
pub use session::*;

use layout::*;

/// Menu string ids of the multiplayer pages (the stock string table; the mods keep them).
pub mod strings {
    /// LAN GAME (the local game button of `Page Net Main`).
    pub const LAN_GAME: u32 = 3001;
    /// The online service's button (hidden: the service is gone).
    pub const ONLINE: u32 = 3003;
    /// Create game.
    pub const CREATE: u32 = 3011;
    /// Join game.
    pub const JOIN: u32 = 3012;
    /// `<Game>: %s has left the game.`
    pub const LEFT: u32 = 3020;
    /// Connection with server lost.
    pub const CONNECTION_LOST: u32 = 3021;
    /// Please wait for all players ready!
    pub const WAIT_READY: u32 = 3040;
    /// Ready.
    pub const READY: u32 = 3041;
    /// Game Difficulty.
    pub const DIFFICULTY: u32 = 3048;
    /// Game Mode.
    pub const GAME_MODE: u32 = 3050;
    /// Players.
    pub const PLAYERS: u32 = 3054;
    /// You are hosting this server. Cancel server?
    pub const CANCEL_SERVER: u32 = 3055;
    /// Leaving Server ...
    pub const LEAVING: u32 = 3056;
    /// Allow U-Boat Selection.
    pub const ALLOW_BOAT: u32 = 3058;
    /// Allow Crew Selection.
    pub const ALLOW_CREW: u32 = 3059;
    /// Unlimited torpedoes.
    pub const UNLIMITED: u32 = 3060;
    /// Normal (game mode).
    pub const MODE_NORMAL: u32 = 360;
    /// Generated (game mode).
    pub const GENERATED: u32 = 3062;
    /// Free (in-game chat).
    pub const FREE: u32 = 3063;
    /// Restricted (in-game chat).
    pub const RESTRICTED: u32 = 3064;
    /// Default (the settings pages' button).
    pub const DEFAULT: u32 = 3065;
    /// In Game Chat.
    pub const IN_GAME_CHAT: u32 = 3066;
    /// Ping.
    pub const PING: u32 = 3067;
    /// No sinking (a captain's results row without a kill).
    pub const NO_SINKING: u32 = 3072;
    /// The generated battle's settings (year, month, time, sea, precipitation, enemy type
    /// and size, escort size and experience, air cover).
    pub const GENERATED_SUMMARY: u32 = 3073;
    /// Invalid player name '%s'! The name must have at least %d characters.
    pub const INVALID_NAME: u32 = 3076;
    /// The server is blocked!
    pub const BLOCKED: u32 = 3077;
    /// Too many players! Server supports only %d players.
    pub const TOO_MANY: u32 = 3078;
    /// Kick player.
    pub const KICK: u32 = 3079;
    /// Disconnected.
    pub const DISCONNECTED: u32 = 3081;
    /// Sesion locked (sic).
    pub const LOCKED: u32 = 3082;
    /// Not allowed.
    pub const NOT_ALLOWED: u32 = 3083;
    /// You were kicked.
    pub const KICKED: u32 = 3084;
    /// Server closed.
    pub const SERVER_CLOSED: u32 = 3085;
    /// Maximum number of players reached.
    pub const FULL: u32 = 3086;
    /// Wrong password.
    pub const WRONG_PASSWORD: u32 = 3087;
    /// Wrong game version.
    pub const WRONG_VERSION: u32 = 3088;
    /// The game has ended.
    pub const GAME_ENDED: u32 = 3089;
    /// Cannot join to session!
    pub const CANNOT_JOIN: u32 = 3091;
    /// The server has quit. Game over!
    pub const SERVER_QUIT: u32 = 3094;
    /// `<Game>: Cannot send messages while underwater!`
    pub const UNDERWATER: u32 = 3095;
    /// Continue as an observer.
    pub const OBSERVER: u32 = 3101;
    /// Return to base.
    pub const RETURN_TO_BASE: u32 = 3102;
    /// Range to Enemy.
    pub const RANGE: u32 = 3226;
    /// Wait for the players to be ready and press Start.
    pub const HOST_STATUS: u32 = 3231;
    /// Select your U-boat and press ready button.
    pub const CLIENT_STATUS: u32 = 3246;
    /// Synchronizing.
    pub const SYNCHRONIZING: u32 = 3247;
    /// Changing Files.
    pub const CHANGING_FILES: u32 = 3248;
    /// Please wait while the mission is generated.
    pub const GENERATING: u32 = 3249;
    /// The crew grades recruit, regular, veteran (the session room's selector).
    pub const CREW: [u32; 3] = [3243, 3244, 3245];
    /// EASY, NORMAL, HARD, REALISTIC (the difficulty selector).
    pub const DIFFICULTIES: [u32; 4] = [2302, 2303, 2304, 2305];
    /// CAPTAIN (a table heading).
    pub const CAPTAIN: u32 = 3405;
    /// U-BOAT (a table heading).
    pub const BOAT: u32 = 3406;
    /// CREW (the session room's crew label; a table heading).
    pub const CREW_HEADING: u32 = 52;
    /// The results page's headings after U-BOAT: SHIPS SUNK, SHIP TYPE, TONNAGE, RENOWN,
    /// ALLEGIANCE, TIME (the page shows RENOWN with string 49).
    pub const RESULT_HEADINGS: [u32; 6] = [3407, 3408, 3409, 49, 3411, 3412];
    /// The ranking page's headings after U-BOAT: total merchant tonnage, total warship
    /// tonnage, total renown.
    pub const RANK_HEADINGS: [u32; 3] = [3422, 3423, 3424];
    /// DETAILED RESULTS (the ranking page's button to the results).
    pub const TO_RESULTS: u32 = 3414;
    /// RANKING (the results page's button to the ranking).
    pub const TO_RANKING: u32 = 3421;
    /// Start (the host's button).
    pub const START: u32 = 4010;
    /// Yes.
    pub const YES: u32 = 10;
    /// No.
    pub const NO: u32 = 11;
    /// OK.
    pub const OK: u32 = 12;
    /// Cancel.
    pub const CANCEL: u32 = 88;
}

/// OpenSH's own lines of the multiplayer pages (`opensh-formats/strings/en_opensh.txt`,
/// 90500–90519): what no set's string table words.
pub mod own {
    /// The join page's address label.
    pub const ADDRESS: u32 = 90500;
    /// The join page's list heading (the addresses joined before).
    pub const RECENT: u32 = 90501;
    /// Connecting to (the address).
    pub const CONNECTING: u32 = 90502;
    /// Not an address (the text typed).
    pub const BAD_ADDRESS: u32 = 90503;
    /// No multiplayer missions in the data set.
    pub const NO_MISSIONS: u32 = 90504;
    /// How to join (the join page's status line before anything happened).
    pub const JOIN_HINT: u32 = 90505;
}

/// What a multiplayer page asks the game to do ([`Action::Net`]).
#[derive(Debug, Clone, PartialEq)]
pub enum NetAction {
    /// The player's name was accepted.
    SetName(String),
    /// Create game was chosen (the settings pages open; the game may fill
    /// [`SessionSettingsModel`] and [`refresh`]).
    Create,
    /// Join the host at this address (as typed: IP or name, optional `:port`).
    Join {
        /// The address.
        address: String,
        /// The password asked for after a refusal ([`NetPage::Password`]).
        password: Option<String>,
    },
    /// Host a session with these settings (the last settings page's OK; the session room
    /// opens).
    ApplySettings(Box<SessionSettings>),
    /// Ready pressed (true) or released.
    Ready(bool),
    /// The host's Start.
    Start,
    /// The host kicks this player (row of [`SessionRoomModel::players`]).
    Kick(usize),
    /// This player's boat (row of [`SessionRoomModel::boats`]).
    PickBoat(usize),
    /// This player's crew grade.
    PickCrew(CrewGrade),
    /// Send a chat line.
    Chat(String),
    /// A joined player left the session room.
    Leave,
    /// The host left the session room and confirmed cancelling the server.
    ConfirmCancelServer,
    /// The results were closed.
    ResultsDone,
    /// After the boat's loss: watch on.
    ContinueAsObserver,
    /// After the boat's loss: leave the battle.
    ReturnToBase,
    /// The in-battle chat was closed.
    ChatClosed,
}

/// A page the game opens ([`open`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetPage {
    /// The name page.
    Name,
    /// The join page: the net pages above it close (a refusal, "Server closed").
    Join,
    /// The password question (a session refused the join for its password).
    Password,
    /// The session room (the join was taken): over the join page.
    Room,
    /// The battle results.
    Results,
    /// The ranking.
    Ranking,
    /// The in-battle chat.
    Chat,
    /// After the boat's loss: observer or return to base.
    Final,
    /// The status overlay ([`NetData::status`]).
    Status,
}

/// Screen names start with this.
const PREFIX: &str = "net ";

fn is_net(name: &str) -> bool {
    name.starts_with(PREFIX)
}

fn screen(page: NetPage) -> Box<dyn Screen> {
    match page {
        NetPage::Name => Box::new(NetName::default()),
        NetPage::Join => Box::new(NetJoin),
        NetPage::Password => Box::new(NetPassword),
        NetPage::Room => Box::new(NetSession::default()),
        NetPage::Results => Box::new(NetResults::default()),
        NetPage::Ranking => Box::new(NetRanking::default()),
        NetPage::Chat => Box::new(NetChat),
        NetPage::Final => Box::new(NetFinal),
        NetPage::Status => Box::new(NetStatus),
    }
}

/// Opens a page: the join page and the session room close the net pages above the join
/// page first; the others open over the current screen. Returns the actions (the
/// screen's [`Action::Entered`]).
pub fn open(stack: &mut ScreenStack, ui: &mut Ui, page: NetPage) -> Vec<Action> {
    let mut actions = Vec::new();
    if matches!(page, NetPage::Join | NetPage::Room) {
        let join = NetJoin;
        while stack.stack.len() > 1 && is_net(stack.current()) && stack.current() != join.name() {
            stack.apply(ui, Nav::Pop, &mut actions);
        }
        if page == NetPage::Join {
            if stack.current() == join.name() {
                stack.enter_top(ui, true, &mut actions);
            } else {
                stack.apply(ui, Nav::Push(Box::new(join)), &mut actions);
            }
            return actions;
        }
    }
    stack.apply(ui, Nav::Push(screen(page)), &mut actions);
    actions
}

/// Shows `FrontEndData::net` again on the multiplayer page on top (after the game
/// changed it); nothing when another screen is on top.
pub fn refresh(stack: &mut ScreenStack, ui: &mut Ui) -> Vec<Action> {
    let mut actions = Vec::new();
    if is_net(stack.current()) {
        stack.enter_top(ui, true, &mut actions);
    }
    actions
}

/// Closes the multiplayer page on top (the chat, the status overlay); nothing when another
/// screen is on top.
pub fn close(stack: &mut ScreenStack, ui: &mut Ui) -> Vec<Action> {
    let mut actions = Vec::new();
    if is_net(stack.current()) {
        stack.apply(ui, Nav::Pop, &mut actions);
    }
    actions
}

fn emit(cx: &mut ScreenCtx<'_>, a: NetAction) {
    cx.emit(Action::Net(a));
}

fn net<'a>(cx: &'a ScreenCtx<'_>) -> &'a NetData {
    &cx.data.net
}

#[cfg(test)]
mod tests;
