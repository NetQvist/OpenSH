//! The message set. Encoded by [`crate::codec`]; every variant's tag is fixed
//! once released (a new variant takes a new tag; [`PROTOCOL_VERSION`] rises when an
//! existing one changes).

/// The protocol's version: a hello with another is refused.
pub const PROTOCOL_VERSION: u32 = 2;

/// Default TCP port (*our choice*).
pub const DEFAULT_PORT: u16 = 47624;

/// Most players in one session.
pub const MAX_PLAYERS: u8 = 8;

/// Longest chat line in bytes of UTF-8 (*ours*: many times the pages' chat box, whose
/// `TextMaxLen` is 63 characters in every set). A longer line is cut ([`cut_chat`]) when it
/// is sent and when it is read, so no peer ever holds or relays more.
pub const MAX_CHAT_BYTES: usize = 1024;

/// `text` cut to at most [`MAX_CHAT_BYTES`] bytes, at a character boundary.
#[must_use]
pub fn cut_chat(text: &str) -> &str {
    if text.len() <= MAX_CHAT_BYTES {
        return text;
    }
    let mut end = MAX_CHAT_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// A player's number in the session: 0 is the host; others in join order, never reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlayerId(pub u8);

/// Difficulty the host sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Difficulty {
    /// Easy.
    Easy,
    /// Normal.
    #[default]
    Normal,
    /// Hard.
    Hard,
    /// Realistic.
    Realistic,
}

/// Where the battle comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameMode {
    /// A multiplayer mission: its folder name under the language folder.
    Mission(String),
    /// A generated battle with these choices.
    Generated(GeneratedChoices),
}

impl Default for GameMode {
    fn default() -> Self {
        Self::Generated(GeneratedChoices::default())
    }
}

/// A generated battle's choices (the Session Settings page). Plain numbers; the game turns
/// them into a mission (`opensh_campaign::generated`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GeneratedChoices {
    /// Start year and month (`YYYYMM`; the battle falls within six months of it).
    pub year_month: u32,
    /// Time of day: 0 = 05–09, 1 = 09–18, 2 = 18–22, 3 = 22–09 (the data's windows).
    pub time_of_day: u8,
    /// Sea state index (0 = calm …).
    pub sea_state: u8,
    /// Precipitation index (0 = none …).
    pub precipitation: u8,
    /// Target type index (0 = merchants …).
    pub target_type: u8,
    /// Target size index (0 = small …).
    pub target_size: u8,
    /// Escort size index (0 = none …).
    pub escort_size: u8,
    /// Escort experience index (0 = poor …).
    pub escort_experience: u8,
    /// Air cover index (0 = none …).
    pub air_cover: u8,
    /// Range to the enemy index (0 = close …).
    pub range: u8,
    /// Seed for everything random in the battle.
    pub seed: u64,
}

/// The outcome-changing settings besides the difficulty: the host's, which every machine
/// runs (`documentation/game/multiplayer.md`, "Game rules"). Plain words; the game reads
/// them as its fidelity setting and tunable overrides.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GameRules {
    /// The fidelity profile's name (`faithful`, `opensh+`; empty: the default).
    pub profile: String,
    /// The escort doctrine's name (`faithful`, `hard`; empty: the default).
    pub escorts: String,
    /// The switches set apart from the profile (extras and pack options): name, on.
    pub switches: Vec<(String, bool)>,
    /// The tunable overrides: key, value (empty in windowed games).
    pub tunables: Vec<(String, f64)>,
}

/// The host's session settings.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SessionSettings {
    /// Server name shown to joiners.
    pub name: String,
    /// Password; empty: none.
    pub password: String,
    /// Most players, 1 ..= [`MAX_PLAYERS`].
    pub max_players: u8,
    /// Difficulty.
    pub difficulty: Difficulty,
    /// The battle.
    pub mode: GameMode,
    /// In-game chat free (true) or restricted (false).
    pub free_chat: bool,
    /// Players may pick their boat's class.
    pub boat_choice: bool,
    /// Players may pick their crew's grade.
    pub crew_choice: bool,
    /// Unlimited torpedoes.
    pub unlimited_torpedoes: bool,
    /// The fidelity setting and the tunable overrides the battle runs with.
    pub rules: GameRules,
}

/// One player as the lobby shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerInfo {
    /// Number.
    pub id: PlayerId,
    /// Name.
    pub name: String,
    /// Pressed Ready.
    pub ready: bool,
    /// Boat class picked (a unit class name); empty: the seat's own.
    pub boat: String,
    /// Crew grade: 0 recruit, 1 regular, 2 veteran.
    pub crew: u8,
    /// Round trip in milliseconds (the host's measure; 0 for the host).
    pub ping_ms: u16,
}

/// What a joining client says first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    /// [`PROTOCOL_VERSION`].
    pub protocol: u32,
    /// The program's build (version and target); must equal the host's.
    pub build: String,
    /// Data profile id (stock, oae, gwx).
    pub profile: String,
    /// The mod layers, in order.
    pub layers: Vec<String>,
    /// The data fingerprint (`replay::data_fingerprint`).
    pub fingerprint: u64,
    /// Player name.
    pub name: String,
    /// Password given.
    pub password: String,
}

/// Why a hello was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Another protocol version.
    Protocol,
    /// Another build.
    Build,
    /// Another data profile, layers or files.
    Data,
    /// Wrong password.
    Password,
    /// No seat left.
    Full,
    /// The battle has started (the session is locked).
    Started,
}

/// A player's unit in the battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seat {
    /// The player.
    pub player: PlayerId,
    /// Their boat's unit id in the simulation (`UnitId.0`).
    pub unit: u32,
}

/// The battle's start, as the host built it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// The mission as `.mis` text (a multiplayer mission's file with the seats applied, or
    /// a generated one): what the start save is rebuilt from.
    pub mission: String,
    /// The first tick as a patrol save body (`saves::capture`, text).
    pub save: String,
    /// The tick the save is at.
    pub tick: u64,
    /// Every player's boat.
    pub seats: Vec<Seat>,
}

/// Orders applied at one tick, as order text (`opensh_sim::order_text`), in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickOrders {
    /// The tick.
    pub tick: u64,
    /// The orders.
    pub orders: Vec<String>,
}

/// The host's progress after a batch: clients may run up to `to` (inclusive of every tick
/// before it: ticks `from..to`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticks {
    /// First tick of the batch.
    pub from: u64,
    /// One past the last tick run.
    pub to: u64,
    /// Orders at ticks inside `from..to` (ticks without orders left out).
    pub orders: Vec<TickOrders>,
    /// State hashes (`replay::state_hash`) at ticks inside `from..to`.
    pub hashes: Vec<(u64, u32)>,
    /// Compression the host runs now (0 paused).
    pub compression: u32,
}

/// One captain's line of the results page.
#[derive(Debug, Clone, PartialEq)]
pub struct ResultLine {
    /// Player.
    pub player: PlayerId,
    /// Boat class.
    pub boat: String,
    /// Ships sunk.
    pub ships: u32,
    /// Merchant tonnage (GRT).
    pub merchant_tons: f64,
    /// Warship tonnage.
    pub warship_tons: f64,
    /// Renown.
    pub renown: f64,
    /// Seconds survived (game time).
    pub seconds: f64,
}

/// Messages from a client to the host.
#[derive(Debug, Clone, PartialEq)]
pub enum ToHost {
    /// First message.
    Hello(Hello),
    /// Chat line.
    Chat(String),
    /// Ready (true) or not.
    Ready(bool),
    /// Boat class picked (empty: the seat's own).
    Boat(String),
    /// Crew grade picked.
    Crew(u8),
    /// An order for the sender's boat (order text).
    Order(String),
    /// Compression the player asks for.
    Compression(u32),
    /// The client has run every tick before this one.
    Ack(u64),
    /// The client's hash differed; it wants a save to load.
    Resync,
    /// The player leaves.
    Leave,
    /// Keep-alive with a send time (ms), echoed back as [`ToClient::Pong`].
    Ping(u64),
}

/// Messages from the host to a client.
#[derive(Debug, Clone, PartialEq)]
pub enum ToClient {
    /// The hello was taken: the client's number and the settings.
    Welcome {
        /// The client's number.
        you: PlayerId,
        /// The settings.
        settings: SessionSettings,
    },
    /// The hello was refused; the host closes the connection.
    Refused(Refusal),
    /// The lobby as it is now (sent on every change).
    Lobby {
        /// Players, host first.
        players: Vec<PlayerInfo>,
        /// The settings.
        settings: SessionSettings,
    },
    /// A chat line.
    Chat {
        /// From.
        from: PlayerId,
        /// Text.
        text: String,
    },
    /// The client was kicked; the host closes the connection.
    Kicked,
    /// The host closed the session.
    Closed,
    /// The session locked; the battle starts in this many seconds.
    Locked(u8),
    /// The battle's start.
    Start(Start),
    /// The host's progress.
    Ticks(Ticks),
    /// A save to load (answer to [`ToHost::Resync`]).
    Resync {
        /// Save body text.
        save: String,
        /// Its tick.
        tick: u64,
    },
    /// A player's boat left the battle (lost, or the player left).
    Gone(PlayerId),
    /// The results.
    Results(Vec<ResultLine>),
    /// Answer to a ping.
    Pong(u64),
}
