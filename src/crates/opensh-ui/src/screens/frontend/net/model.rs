//! The models of the multiplayer pages ([`super::NetData`]): plain values the game fills.

use super::*;

/// What the multiplayer pages show: one model per page, set by the game
/// (`FrontEndData::net`); call [`refresh`] after a change.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NetData {
    /// The name page.
    pub name: NetNameModel,
    /// The join page.
    pub join: NetJoinModel,
    /// The host's settings pages.
    pub settings: SessionSettingsModel,
    /// The session room.
    pub room: SessionRoomModel,
    /// The battle results.
    pub results: ResultsModel,
    /// The ranking.
    pub ranking: RankingModel,
    /// The in-battle chat.
    pub chat: NetChatModel,
    /// The status overlay's message (`Group Net Status`; `None`: empty).
    pub status: Option<NetNotice>,
}

/// The name page: the name the box starts with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NetNameModel {
    /// The player's name (the game's last one, else the profile's).
    pub name: String,
    /// The shortest name taken (at least 1; the box's `TextMaxLen` is the longest).
    pub min_len: usize,
}

/// The join page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NetJoinModel {
    /// The address in the box when the page opens (the last one joined).
    pub address: String,
    /// Addresses joined before, newest first (the list; a row fills the box).
    pub recent: Vec<String>,
    /// What the status line says (a refusal, "connecting"); `None`: the hint.
    pub notice: Option<NetNotice>,
}

/// A message of the multiplayer pages: the data's string where it has one
/// ([`NetNotice::text`]).
#[derive(Debug, Clone, PartialEq)]
pub enum NetNotice {
    /// Connecting to this address (ours).
    Connecting(String),
    /// The text typed is no address (ours).
    BadAddress(String),
    /// The name is shorter than this many characters.
    InvalidName {
        /// The name typed.
        name: String,
        /// The shortest name taken.
        min: usize,
    },
    /// Server closed.
    ServerClosed,
    /// You were kicked.
    Kicked,
    /// The session is locked (started).
    SessionLocked,
    /// Wrong password.
    WrongPassword,
    /// Maximum number of players reached.
    Full,
    /// Too many players: the server takes this many.
    TooMany(u32),
    /// Wrong game version (another build or other data: ADR 0025, "Joining").
    WrongVersion,
    /// Cannot join to session.
    CannotJoin,
    /// The server is blocked.
    Blocked,
    /// Not allowed.
    NotAllowed,
    /// Disconnected.
    Disconnected,
    /// Connection with server lost.
    ConnectionLost,
    /// The server has quit.
    ServerQuit,
    /// The game has ended.
    GameEnded,
    /// A player left the game (the name).
    Left(String),
    /// Please wait for all players ready.
    WaitForReady,
    /// Cannot send messages while underwater.
    Underwater,
    /// Leaving Server ...
    Leaving,
    /// Synchronizing.
    Synchronizing,
    /// Changing Files.
    ChangingFiles,
    /// The mission is being generated.
    Generating,
    /// Any other text, shown as given.
    Other(String),
}

impl NetNotice {
    /// The text (the data's string with its fields filled).
    pub fn text(&self, ui: &Ui) -> String {
        let s = |id| ui.menu_string(id);
        let with = |id, args: &[Arg<'_>]| format(&ui.menu_string(id), args);
        match self {
            NetNotice::Connecting(a) => with(own::CONNECTING, &[Arg::Str(a)]),
            NetNotice::BadAddress(a) => with(own::BAD_ADDRESS, &[Arg::Str(a)]),
            NetNotice::InvalidName { name, min } => with(
                strings::INVALID_NAME,
                &[Arg::Str(name), Arg::Int(*min as i64)],
            ),
            NetNotice::ServerClosed => s(strings::SERVER_CLOSED),
            NetNotice::Kicked => s(strings::KICKED),
            NetNotice::SessionLocked => s(strings::LOCKED),
            NetNotice::WrongPassword => s(strings::WRONG_PASSWORD),
            NetNotice::Full => s(strings::FULL),
            NetNotice::TooMany(n) => with(strings::TOO_MANY, &[Arg::from(*n)]),
            NetNotice::WrongVersion => s(strings::WRONG_VERSION),
            NetNotice::CannotJoin => s(strings::CANNOT_JOIN),
            NetNotice::Blocked => s(strings::BLOCKED),
            NetNotice::NotAllowed => s(strings::NOT_ALLOWED),
            NetNotice::Disconnected => s(strings::DISCONNECTED),
            NetNotice::ConnectionLost => s(strings::CONNECTION_LOST),
            NetNotice::ServerQuit => s(strings::SERVER_QUIT),
            NetNotice::GameEnded => s(strings::GAME_ENDED),
            NetNotice::Left(name) => with(strings::LEFT, &[Arg::Str(name)]),
            NetNotice::WaitForReady => s(strings::WAIT_READY),
            NetNotice::Underwater => s(strings::UNDERWATER),
            NetNotice::Leaving => s(strings::LEAVING),
            NetNotice::Synchronizing => s(strings::SYNCHRONIZING),
            NetNotice::ChangingFiles => s(strings::CHANGING_FILES),
            NetNotice::Generating => s(strings::GENERATING),
            NetNotice::Other(t) => t.clone(),
        }
    }
}

/// The battle the host offers: Normal is a multiplayer mission of the list, Generated a
/// battle built from [`GeneratedChoices`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GameMode {
    /// A multiplayer mission ([`SessionSettings::mission`]).
    #[default]
    Normal,
    /// A generated battle.
    Generated,
}

/// Who may chat in battle (the observer's account: "Restricted or Free"; what Restricted
/// limits is the game's rule).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChatRule {
    /// Restricted.
    #[default]
    Restricted,
    /// Free.
    Free,
}

/// A crew grade (the session room's selector).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CrewGrade {
    /// recruit.
    Recruit,
    /// regular.
    #[default]
    Regular,
    /// veteran.
    Veteran,
}

impl CrewGrade {
    /// The grades, in the selector's order.
    pub const ALL: [CrewGrade; 3] = [CrewGrade::Recruit, CrewGrade::Regular, CrewGrade::Veteran];

    /// The data's string of the grade.
    pub fn string(self) -> u32 {
        strings::CREW[self as usize]
    }

    /// The grade a string names.
    pub fn from_string(id: u32) -> Option<CrewGrade> {
        Self::ALL.into_iter().find(|g| g.string() == id)
    }
}

/// The difficulty a string names (the selector's EASY … REALISTIC).
pub fn difficulty_of(id: u32) -> Option<Preset> {
    const ALL: [Preset; 4] = [
        Preset::Easy,
        Preset::Normal,
        Preset::Hard,
        Preset::Realistic,
    ];
    let i = strings::DIFFICULTIES.iter().position(|&s| s == id)?;
    Some(ALL[i])
}

/// The data's string of a difficulty.
pub fn difficulty_string(p: Preset) -> u32 {
    strings::DIFFICULTIES[p as usize]
}

/// A setting of a generated battle: the selectors of `Page Net Mission Settings`, by the
/// item names they bind to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratedField {
    /// Starting year (the battle falls within six months of year and month).
    Year,
    /// Starting month.
    Month,
    /// Time of day.
    TimeOfDay,
    /// Sea state.
    Sea,
    /// Precipitation.
    Precipitation,
    /// Target type.
    TargetType,
    /// Target size.
    TargetSize,
    /// Escort size.
    EscortSize,
    /// Escort experience.
    EscortExperience,
    /// Air cover (No / Yes).
    AirCover,
    /// Range to the enemy.
    Range,
}

impl GeneratedField {
    /// Every field, in [`GeneratedChoices`] order.
    pub const ALL: [GeneratedField; 11] = [
        GeneratedField::Year,
        GeneratedField::Month,
        GeneratedField::TimeOfDay,
        GeneratedField::Sea,
        GeneratedField::Precipitation,
        GeneratedField::TargetType,
        GeneratedField::TargetSize,
        GeneratedField::EscortSize,
        GeneratedField::EscortExperience,
        GeneratedField::AirCover,
        GeneratedField::Range,
    ];

    /// The selector's item name in the layout.
    pub fn layout_name(self) -> &'static str {
        match self {
            GeneratedField::Year => "Starting Year",
            GeneratedField::Month => "Starting Month",
            GeneratedField::TimeOfDay => "Time of Day",
            GeneratedField::Sea => "Sea",
            GeneratedField::Precipitation => "Precipitations",
            GeneratedField::TargetType => "Type of Enemy",
            GeneratedField::TargetSize => "Size of Enemy",
            GeneratedField::EscortSize => "Size of Escort",
            GeneratedField::EscortExperience => "Escort Experience",
            GeneratedField::AirCover => "Air Cover",
            GeneratedField::Range => "Range to Enemy",
        }
    }
}

/// The choices of a generated battle: per [`GeneratedField`], the row of its selector
/// (the values and their number are the data's: `TextID<n>` of each selector) and that
/// row's text (filled when the host applies; "1941", "June", "convoy", ...).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GeneratedChoices {
    /// The chosen row per field ([`GeneratedField::ALL`] order).
    pub picks: [usize; 11],
    /// The chosen row's text per field.
    pub labels: [String; 11],
}

impl GeneratedChoices {
    /// The chosen row of a field.
    pub fn pick(&self, f: GeneratedField) -> usize {
        self.picks[f as usize]
    }

    /// The chosen value's text of a field.
    pub fn label(&self, f: GeneratedField) -> &str {
        &self.labels[f as usize]
    }

    /// The starting year (the year selector's text as a number).
    pub fn year(&self) -> Option<i32> {
        self.label(GeneratedField::Year).trim().parse().ok()
    }
}

/// A session's settings (the host's Session Settings page and the battle's choice).
#[derive(Debug, Clone, PartialEq)]
pub struct SessionSettings {
    /// Server name.
    pub server_name: String,
    /// Password (empty: none).
    pub password: String,
    /// Number of players (1 to [`SessionSettingsModel::max_players`]).
    pub players: u32,
    /// Difficulty (the realism preset).
    pub difficulty: Preset,
    /// Game mode.
    pub mode: GameMode,
    /// In-game chat.
    pub chat: ChatRule,
    /// Each player may change the class of their seat's boat.
    pub allow_boat_choice: bool,
    /// Each player may choose the crew grade.
    pub allow_crew_choice: bool,
    /// Unlimited torpedoes.
    pub unlimited_torpedoes: bool,
    /// The multiplayer mission (row of [`SessionSettingsModel::missions`]; Normal mode).
    pub mission: Option<usize>,
    /// The generated battle's choices (Generated mode).
    pub generated: GeneratedChoices,
}

impl Default for SessionSettings {
    fn default() -> Self {
        SessionSettings {
            server_name: String::new(),
            password: String::new(),
            players: 1,
            difficulty: Preset::Normal,
            mode: GameMode::Normal,
            chat: ChatRule::Restricted,
            allow_boat_choice: false,
            allow_crew_choice: false,
            unlimited_torpedoes: false,
            mission: None,
            generated: GeneratedChoices::default(),
        }
    }
}

/// A multiplayer mission of the Normal mode's list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NetMission {
    /// Title (the list row).
    pub name: String,
    /// Description (`|` breaks lines).
    pub description: String,
}

/// The host's settings pages.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionSettingsModel {
    /// The settings being edited (the pages change it as the host clicks; Create game
    /// starts from it).
    pub draft: SessionSettings,
    /// What Default restores.
    pub defaults: SessionSettings,
    /// The multiplayer missions of the language (`data/MultiMissions/<language>/`).
    pub missions: Vec<NetMission>,
    /// The most players a session takes (0: no limit but 1).
    pub max_players: u32,
}

/// A player of the session room.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RoomPlayer {
    /// Name.
    pub name: String,
    /// Pressed Ready.
    pub ready: bool,
    /// The boat (its list text).
    pub boat: String,
    /// The crew grade.
    pub crew: CrewGrade,
    /// Round trip in milliseconds (`None`: unknown, the host's own row).
    pub ping_ms: Option<u32>,
    /// The host.
    pub host: bool,
}

/// The session room.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionRoomModel {
    /// The players, host first.
    pub players: Vec<RoomPlayer>,
    /// This machine's row of [`Self::players`].
    pub me: usize,
    /// This machine hosts (Start and Kick instead of Ready).
    pub is_host: bool,
    /// The boats a player may pick (the U-boat list).
    pub boats: Vec<String>,
    /// This player's boat (row of [`Self::boats`]).
    pub boat: Option<usize>,
    /// This player's crew grade.
    pub crew: CrewGrade,
    /// This player pressed Ready.
    pub ready: bool,
    /// Chat lines, oldest first.
    pub chat: Vec<String>,
    /// The session's settings (the rules panel).
    pub settings: SessionSettings,
    /// The mission's title (Normal mode).
    pub mission: String,
    /// More lines for the rules panel.
    pub rules: Vec<String>,
    /// What the status line says instead of the waiting hint.
    pub notice: Option<NetNotice>,
}

/// A row of the battle results: one per sinking, or one with no ship for a captain without
/// a kill.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResultRow {
    /// Captain.
    pub captain: String,
    /// The captain's boat.
    pub boat: String,
    /// The ship sunk (`None`: "No sinking").
    pub ship: Option<String>,
    /// The ship's type.
    pub ship_type: String,
    /// Tonnage (GRT).
    pub tonnage: u32,
    /// Renown.
    pub renown: i32,
    /// The ship's allegiance.
    pub allegiance: String,
    /// When (game time as the game words it).
    pub time: String,
}

/// The battle results ("WOLFPACK RESULTS").
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResultsModel {
    /// The rows.
    pub rows: Vec<ResultRow>,
}

/// A captain's totals.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RankRow {
    /// Captain.
    pub captain: String,
    /// The captain's boat.
    pub boat: String,
    /// Total merchant tonnage.
    pub merchant_tons: u32,
    /// Total warship tonnage.
    pub warship_tons: u32,
    /// Total renown.
    pub renown: i32,
}

/// The ranking.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RankingModel {
    /// One row per captain.
    pub rows: Vec<RankRow>,
}

/// The in-battle chat.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NetChatModel {
    /// Lines, oldest first.
    pub lines: Vec<String>,
    /// Sending is blocked (the boat is submerged): the page says so instead.
    pub blocked: bool,
}
