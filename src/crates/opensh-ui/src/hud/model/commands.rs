use super::*;

/// The pattern dials of a FaT or LuT torpedo (`Page TDC`, `FaT/LuT settings`; data dial
/// types 20–23 of `cfg/Dials.cfg`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PatternModel {
    /// Straight (first) run in metres (`None` = automatic: the dial shows `auto_run`).
    pub straight_run: Option<f32>,
    /// The automatic straight run (the solution's run distance), metres.
    pub auto_run: f32,
    /// Second gyro angle (degrees, −180..180; LuT).
    pub second_gyro: f32,
    /// Pattern leg (metres).
    pub leg: f32,
    /// Pattern angle (degrees, −180..180 on the dial; LuT).
    pub angle: f32,
}

/// TDC and attack-map data beyond [`TdcModel`] (that struct is filled by the game field by
/// field; new values go here).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AttackModel {
    /// Per tube (bow tubes first): the loaded torpedo runs a pattern (FaT or LuT): its
    /// green button shows above the tube lamp (manual p. 20).
    pub pattern_tubes: Vec<bool>,
    /// The pattern dials' values (for the selected tube's torpedo).
    pub pattern: PatternModel,
    /// The selected tube's solution is valid (gyro and range within limits); `None` = no
    /// solution.
    pub solution_valid: Option<bool>,
}

/// Orders of the TDC page's pattern dials and buttons, taken with
/// [`crate::hud::Hud::take_attack_commands`] (a third list, so the game's matches over
/// [`HudCommand`] and [`TdcSetting`] stay complete).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AttackCommand {
    /// Straight run (metres; the game sends `TdcCommand::StraightRun(Some(m))`).
    StraightRun(f32),
    /// Second gyro angle (degrees; `TdcCommand::SecondGyro`).
    SecondGyro(f32),
    /// Pattern leg (metres; `TdcCommand::PatternLeg(Some(m))`).
    PatternLeg(f32),
    /// Pattern angle (degrees as on the dial, −180..180; `TdcCommand::PatternAngle` takes
    /// its size, the side is Unknown).
    PatternAngle(f32),
}

/// The TDC's believed target on the attack map ([`HudModel::attack_target`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AttackTarget {
    /// Screen x (pixels).
    pub x: f32,
    /// Screen y (pixels, top-down).
    pub y: f32,
    /// Believed course (degrees clockwise from north): the symbol's 0 mark points along it.
    pub course: f32,
}

/// A TDC dial or switch the player set (values in the dial's units).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TdcSetting {
    /// Target bearing (degrees).
    Bearing(f32),
    /// Target range (metres).
    Range(f32),
    /// Angle on bow (degrees, positive = starboard).
    AngleOnBow(f32),
    /// Target speed (knots).
    TargetSpeed(f32),
    /// Torpedo running depth (metres).
    TorpedoDepth(f32),
    /// Torpedo speed setting (0..2).
    TorpedoSpeed(u8),
    /// Magnetic pistol (false = impact).
    Magnetic(bool),
    /// Salvo (false = single shot).
    Salvo(bool),
    /// The salvo knob: the boat's salvo preset at this position (1-based).
    SalvoPreset(u8),
    /// Tube for single shots (0-based).
    Tube(u8),
    /// Spread angle (degrees).
    Spread(f32),
    /// Dead-reckon the target data.
    AutoUpdate(bool),
}

/// What the player asked for through the HUD and the station pages.
#[derive(Debug, Clone, PartialEq)]
pub enum HudCommand {
    /// Set the engine telegraph.
    Telegraph(Telegraph),
    /// Hold an exact speed (knots).
    Speed(f32),
    /// Steer to a course (degrees).
    Course(f32),
    /// Hold the rudder (degrees, positive = starboard).
    Rudder(f32),
    /// Go to a keel depth (metres).
    Depth(f32),
    /// Surface.
    Surface,
    /// Periscope depth.
    PeriscopeDepth,
    /// Crash dive.
    CrashDive,
    /// Emergency surface (blow ballast).
    EmergencySurface,
    /// Rig for (true) or secure from silent running.
    SilentRunning(bool),
    /// Switch to a station.
    Station(Station),
    /// A stations-column button that is not a station (mods: raise/lower masts, flags).
    Shortcut(String),
    /// Time compression one step up (+1) or down (-1).
    TimeCompression(i32),
    /// Pause or resume.
    TogglePause,
    /// An officer order without its own command, by the layout's button name without
    /// `&` (e.g. `Rise snorkel`, `NO Plot course`, `WP Target nearest ship`).
    OfficerOrder {
        /// Who.
        officer: Officer,
        /// The order.
        order: String,
    },
    /// Open another page (officer menus: `Page torpedo`, `Page shell`).
    OpenPage(String),
    /// Select a torpedo tube (0-based).
    SelectTube(u8),
    /// Fire the selected tube (or the salvo) along the solution.
    Fire,
    /// Lock on the target in the view, or unlock.
    ToggleLock,
    /// Raise or lower the periscope.
    TogglePeriscope,
    /// The periscope lever: held up (`1`: raise while held), held down (`-1`: lower), or
    /// let go (`0`: the periscope stops where it is).
    PeriscopeLever(i8),
    /// Open or close the recognition manual.
    ToggleRecognitionManual,
    /// A TDC dial or switch changed.
    Tdc(TdcSetting),
    /// Notepad: accept the data (send to the TDC).
    NotepadAccept,
    /// Notepad: reject (clear) the data.
    NotepadReject,
    /// A map tool button (resolved from its layout name when the page binds).
    MapTool(super::super::MapTool),
    /// A map page button without a tool in OpenSH (layout name), for the log.
    UnknownMapButton(String),
}

/// Orders of the 2D pages that the game handles besides [`HudCommand`] (taken with
/// [`crate::hud::Hud::take_page_commands`]; a separate list so that the game's match
/// over `HudCommand` stays complete).
#[derive(Debug, Clone, PartialEq)]
pub enum PageCommand {
    /// Recognition manual: previous (-1) or next (+1) class.
    RecognitionPage(i32),
    /// Recognition manual: tick (or untick) the open class as the target's.
    RecognitionSelect,
    /// Notepad range sheet: start a stadimeter measurement (`Get angle`).
    Stadimeter,
    /// Notepad page: the expert / casual targeting button was clicked (switch it over).
    ExpertTargeting,
    /// Chronometer: a click on the face (first starts the stopwatch, second stops it, third
    /// resets it to 0; `documentation/game/periscope-and-tdc.md`).
    Chronometer,
    /// Chronometer: the launched-torpedo icon at this place (top first) was clicked; its
    /// time shows on the red needle.
    SelectTorpedo(usize),
    /// Captain's log: a new entry written by the player.
    LogEntry(String),
    /// Radio messages: send a status report.
    SendStatusReport,
    /// Radio messages: send a contact report.
    SendContactReport,
    /// Weapons screen: show the card of a torpedo type (`[TORPEDO_TYPEn]` index), or
    /// close it.
    TorpedoCard(Option<u8>),
    /// Weapons screen: the "Auto Loading" tick was clicked (switch it over).
    ToggleAutoLoading,
    /// Weapons screen: a torpedo dragged from one place and dropped on another
    /// (group, place in the group).
    MoveTorpedo {
        /// Place dragged from.
        from: (super::super::weapons::WeaponGroup, u8),
        /// Place dropped on.
        to: (super::super::weapons::WeaponGroup, u8),
    },
    /// Gun page: a shell of the sheet was clicked (0 AP, 1 HE, 2 AA, 3 SS); `flak` for a
    /// flak page.
    GunShell {
        /// A flak gun's page (else the deck gun's).
        flak: bool,
        /// The shell.
        shell: u8,
    },
    /// Gun page: the range dial was set (metres).
    GunRange {
        /// A flak gun's page (else the deck gun's).
        flak: bool,
        /// The range laid.
        range: f32,
    },
    /// Crew page: a man dragged from his compartment and dropped on another one's box.
    MoveCrewman {
        /// The man ([`CompartmentModel::members`]).
        member: u16,
        /// The compartment dropped on ([`CompartmentModel::name`]).
        to: String,
    },
    /// Crew page: a dead man was clicked: bury the dead ("Bury dead crew?", string 400).
    BuryDead,
    /// Hydrophone notepad: the next contact type (`Next type`).
    HydrophoneNextType,
    /// Hydrophone notepad: plot the bearing with its type on the map (`Accept`).
    HydrophoneAccept,
    /// Crew page: a compartment's title was double-clicked: man it from the quarters
    /// ([`CompartmentModel::name`]; the observer, 2026-12-13, screenshots).
    ManStation(String),
    /// Crew page: a man was double-clicked: he goes to a free slot of another room
    /// (`to`, [`CompartmentModel::name`]; the first one with a free place).
    FreeSlot {
        /// The man ([`CompartmentModel::members`]).
        member: u16,
        /// The room he goes to.
        to: String,
    },
    /// Crew page: a room's name was right-clicked: its men go to the quarters
    /// ([`CompartmentModel::name`]).
    CrewToQuarters(String),
    /// Crew page: a room was selected and another's name right-clicked: the other's men
    /// move to the selected one.
    CrewMoveRoom {
        /// The room the men leave.
        from: String,
        /// The selected room.
        to: String,
    },
    /// Crew page: an enabled arrangement square was clicked: the whole crew rearranges
    /// itself (the square's menu string, 423 Damage Control .. 428 Surface Anti-Air Cruise
    /// Mode).
    ArrangeCrew(u32),
}

/// The sound station's notepad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HydrophoneNotes {
    /// The dial's bearing, whole degrees relative to the bow.
    pub bearing_deg: i64,
    /// The contact type picked: a menu string id (820 Unknown .. 823 Submarine).
    pub type_string: u32,
}

/// The damage page (the crew screen's cutaway overlays, `data/Menu/cfg/game/damage_<n>.cfg`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DamageModel {
    /// The boat's type index (0 Type II, 1 VII, 2 IX, 3 XXI in stock; picks
    /// `damage_<n>.cfg` and the small repair silhouette).
    pub boat_type: usize,
    /// Per location (crew compartment ids: 0 bridge .. 10 flak).
    pub compartments: Vec<DamageCompartmentModel>,
    /// Damaged equipment (by `Basic.cfg` slot).
    pub systems: Vec<DamageSystemModel>,
    /// Where the damage-control team works (crew compartment id).
    pub team: Option<u8>,
    /// Where the player sent it (`None`: automatic).
    pub team_order: Option<u8>,
    /// The boat has a damage-control team (else the panel shows "No repair team
    /// available", string 504).
    pub team_available: bool,
    /// The team's working rate (its efficiency, 0..).
    pub team_power: f32,
    /// The repair estimates are whole hours, shown as `hh:mm` (the packs; stock shows
    /// the estimate as it is, `mm:ss`).
    pub estimate_hours: bool,
}

/// One location of the damage page.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DamageCompartmentModel {
    /// Crew compartment id (1 radio room .. 8 stern torpedo room for the hull).
    pub id: u8,
    /// Colour of the overlay: 0 none, 1 yellow, 2 orange, 3 red.
    pub level: u8,
    /// Water in it, 0..1 of its volume.
    pub flooding: f32,
    /// Seconds until its damage is down to nothing (`None`: no damage or nobody working),
    /// as the page shows it (the packs: rounded up to whole hours,
    /// `DamageModel::estimate_hours`). The compartment's info text.
    pub repair_time: Option<f32>,
    /// The room's repair clock (the "clock damage till 30 %" position, which is only a
    /// name): seconds until its damage is down to its `Critic Flotation`; `None` below it
    /// (twoteam/damage_control_spec_two_team.md 5.7 (A)).
    pub clock_time: Option<f32>,
    /// Seconds until it is full of water (the "clock floodingmax" position).
    pub flood_time: Option<f32>,
    /// Destroyed (red, not repairable).
    pub destroyed: bool,
    /// The damage level's index 0..5 (strings 550 Normal .. 555 Critical).
    pub state: u8,
    /// Seconds its crew needs to clear the water in it (the description's flooding
    /// recovery line); `None`: no time shown.
    pub recovery_time: Option<f32>,
}

/// One damaged piece of equipment.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DamageSystemModel {
    /// `Basic.cfg` slot (the `[SUBS<slot>]` sprite of the damage cfg; menu string
    /// 451 + slot names it).
    pub slot: u16,
    /// 0 functional, 1 damaged, 2 not working, 3 destroyed (strings 556..559).
    pub status: u8,
    /// Health 0..1.
    pub health: f32,
    /// The fitted set's menu string for a sensor slot (hydrophone, sonar, radar, decoy
    /// launcher): the page draws the cfg's variant (`Nb`) whose `NameIdx` it is, else the
    /// first; `None` for other items.
    pub fitted: Option<u32>,
    /// The crew compartment id it sits in (that location's description lists it).
    pub location: u8,
    /// Seconds to repair it at the team's rate (`None`: nobody can work on it).
    pub repair_time: Option<f32>,
}

/// Orders of the damage page, taken with [`crate::hud::Hud::take_damage_commands`] (a
/// separate list, so the game's matches over [`HudCommand`] stay complete).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageCommand {
    /// Send the damage-control team to a location (crew compartment id; `None` withdraws
    /// the order: the team stays idle, automatic only with the extra `auto_repair_team`).
    /// The game sends `Command::Crew(CrewCommand::Repair(..))`.
    AssignTeam(Option<u8>),
}

/// A countdown the damage page shows at a position of the damage cfg; the game draws the
/// text (the layout has no text items for them).
#[derive(Debug, Clone, PartialEq)]
pub struct DamageClock {
    /// Screen rectangle.
    pub rect: crate::tree::Rect,
    /// `mm:ss` (or `h:mm:ss`).
    pub text: String,
    /// A flooding clock (else a repair clock).
    pub flooding: bool,
}
