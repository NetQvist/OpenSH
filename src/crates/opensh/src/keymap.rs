//! Key bindings from the data: one table (command -> keys) read from the data set's keyboard
//! command file (`Cfg/Commands_<lang>.cfg`, `notes/content/rules/commands.md`), so each set's
//! and each pack's own keys apply.
//!
//! The game's key handler is written against the stock default keys. [`KeyMap::resolve`]
//! turns a pressed chord into what the handler expects: the chord of the command the set
//! (or the user's override file) bound the pressed key to. A command OpenSH does not
//! implement is ignored (its key passes through unchanged); a key the set has moved away
//! from an implemented command does nothing. A few pack commands with no stock key (radar
//! sweeps, snorkel up/down, the whole observation periscope, the TDC's auto update) resolve
//! to orders directly; the hydrophone operator's commands to [`KeyOp::Sonar`]. The packs'
//! officer keys reach OpenSH's own fitting commands (`Raise_radio_aerial`, `Open_hatches`,
//! `Raise_flag`, `Crew_on_deck` and their opposites) through the data profile's aliases.
//!
//! OpenSH's own commands (no set has a key for them): the chief engineer's supply reports
//! `Report_fuel_level` (Ctrl+Shift+F), `Report_co2_level` (Ctrl+Shift+O) and
//! `Report_compressed_air_level` (Ctrl+Shift+A), the questions of his report dials
//! ([`OWN_COMMANDS`]); their default chords are free in all three sets' files; and
//! `Toggle_minimum_compression`, the packs' time compression minimum.
//!
//! The packs' fixed keys (keys a pack's patched game handles outside its keyboard file):
//! the data profile's `[KEYS] Fixed=Command:Key, ...` puts them in the table as the
//! command's keys where the set's file gives the command none (OAE Shift+M
//! `Request_New_grid` and Shift+N `Toggle_minimum_compression`, GWX Shift+N), so the
//! controls page lists them and `keys.ini` moves them like any other.
//!
//! The file's language follows the settings' keyboard language (`[Languages] Keyboard`,
//! whose default is the data's own `Main.cfg [SETTINGS] KeybLanguage`, else its
//! `TextsLanguage`: [`data_language`]); a set without that language's file uses English.
//!
//! Keys with the data's mouse flags (`m`: only while the mouse is captured, `n`: only while
//! it is not) apply only in that state; OpenSH's mouse is captured while the left button
//! drags the view (ours). The free camera's movement (the data's `Move_*`, `Strafe_*`,
//! `Rot_*` commands) comes from the same table ([`KeyMap::free_move`]).
//!
//! Overrides: `keys.ini` in the folder of the settings file (`OPENSH_CONFIG`), one line
//! `Command=Key, Key, ...` (command names as in the data, any case; keys like `F5`,
//! `Shift+F9`, `Ctrl+PageUp`, `A`, `Numpad4`, `Mouse+Left` (only while the mouse is
//! captured), `NoMouse+Left` (only while it is not); an empty list unbinds the command). A
//! listed command's keys replace the set's. `;` starts a comment. The options' controls page
//! writes it ([`write_overrides`]).

use std::collections::HashMap;
use std::path::Path;

use winit::keyboard::KeyCode as K;

use crate::controls::Action;
use opensh_gamesound::events::SupplyReport;

/// A key with its modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chord {
    /// The key.
    pub code: K,
    /// Shift held.
    pub shift: bool,
    /// Ctrl held.
    pub ctrl: bool,
}

const fn chord(code: K, shift: bool, ctrl: bool) -> Chord {
    Chord { code, shift, ctrl }
}

/// A chord with the data's mouse condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Binding {
    /// The chord.
    pub chord: Chord,
    /// `Some(true)`: only while the mouse is captured (flag `m`); `Some(false)`: only
    /// while it is not (`n`); `None`: always.
    pub mouse: Option<bool>,
}

impl Binding {
    const fn always(chord: Chord) -> Self {
        Self { chord, mouse: None }
    }
}

/// One command of the table: its name (lower case), the data's string id of its text
/// (`Str`) and its keys.
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    /// The name, lower case.
    pub name: String,
    /// The data's name as written (for `keys.ini`).
    pub display: String,
    /// The menu string of the command's text, if the data gives one.
    pub text: Option<u32>,
    /// The keys.
    pub keys: Vec<Binding>,
}

/// A free-camera axis of the data's movement commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    Forward,
    Strafe,
    Rise,
    Turn,
    Tilt,
}

/// The free-camera movement of a command: axis, direction, fast (Shift's variants).
fn free_axis(name: &str) -> Option<(Axis, f64, bool)> {
    let (base, fast) = match name.strip_suffix("_fast") {
        Some(b) => (b, true),
        None => (name, false),
    };
    let (axis, sign) = match base {
        "move_forward" => (Axis::Forward, 1.0),
        "move_backward" => (Axis::Forward, -1.0),
        "strafe_right" => (Axis::Strafe, 1.0),
        "strafe_left" => (Axis::Strafe, -1.0),
        "strafe_up" => (Axis::Rise, 1.0),
        "strafe_down" => (Axis::Rise, -1.0),
        "rot_right" => (Axis::Turn, 1.0),
        "rot_left" => (Axis::Turn, -1.0),
        "rot_up" => (Axis::Tilt, 1.0),
        "rot_down" => (Axis::Tilt, -1.0),
        _ => return None,
    };
    Some((axis, sign, fast))
}

/// The optics' turn of a command (the data's `To_left`, `To_right`, `To_up`, `To_down`
/// and their `_fast` / `_slow` variants on the arrows, plain / Shift / Ctrl, repeat while
/// held; *our reading*: at an optic they turn the view): yaw, pitch (signs) and the speed
/// factor ([`OPTIC_FAST`], [`OPTIC_SLOW`]).
fn optic_axis(name: &str) -> Option<(f64, f64, f64)> {
    let (base, speed) = if let Some(b) = name.strip_suffix("_fast") {
        (b, OPTIC_FAST)
    } else if let Some(b) = name.strip_suffix("_slow") {
        (b, OPTIC_SLOW)
    } else {
        (name, 1.0)
    };
    let (yaw, pitch) = match base {
        "to_left" => (-1.0, 0.0),
        "to_right" => (1.0, 0.0),
        "to_up" => (0.0, 1.0),
        "to_down" => (0.0, -1.0),
        _ => return None,
    };
    Some((yaw, pitch, speed))
}

/// The optics' turn rate of the plain arrows (radians per second of the unmagnified field;
/// *ours*: the data has the commands only, no rates).
pub const OPTIC_TURN_RATE: f64 = 0.175;
/// Shift's turn (the `_fast` commands) as a multiple of the plain one (*ours*).
pub const OPTIC_FAST: f64 = 4.0;
/// Ctrl's turn (the `_slow` commands) as a share of the plain one (*ours*).
pub const OPTIC_SLOW: f64 = 0.2;

/// The key table's commands OpenSH leaves without a function, with the reason
/// (`documentation/game/controls.md`, "The rest of the key table"; every other command of
/// every set's keyboard files is [`implemented`] or reaches an implemented one through the
/// profile's aliases).
pub const UNHANDLED: [(&str, &str); 9] = [
    ("net_final_page", "a multiplayer page (out of scope)"),
    ("net_spectator_page", "a multiplayer page (out of scope)"),
    (
        "museum_camera",
        "the museum's own camera (context 5, Museum): the museum screen has it",
    ),
    (
        "replay_camera",
        "the replay context (9): the data has replay menus, not what a replay records",
    ),
    (
        "watch_view",
        "the data names a WATCH page (3725) and a camera dummy, nothing of what it shows",
    ),
    (
        "rise_obs_periscope",
        "Insert keeps OpenSH's torpedo speed (the observer's decision)",
    ),
    (
        "lower_obs_periscope",
        "Delete keeps OpenSH's periscope stop (the observer's decision)",
    ),
    (
        "fire_gun",
        "Space at a gun in the player's hand is OpenSH's Fire (`window/keys.rs`, the gun keys)",
    ),
    (
        "cam_wheel_zoom",
        "the wheel is OpenSH's zoom handling (`View::zoom_step`, `KeyMap::wheel_bound`)",
    ),
];

/// The commands of a keyboard command file's text (names lower case, comments cut), as
/// the table reads them.
pub fn file_commands(text: &str) -> Vec<Command> {
    parse_commands(text)
}

/// Whether OpenSH implements a command (the remapping page lists these).
pub fn implemented(name: &str) -> bool {
    canonical(name).is_some()
        || orders(name).is_some()
        || free_axis(name).is_some()
        || optic_axis(name).is_some()
        || op(name).is_some()
}

/// What command `name` (any case) does given without a key (a click on a room's object
/// that carries it, `crate::room_pick`): the handler's chord, orders or a game operation.
pub fn command_resolved(name: &str) -> Option<Resolved> {
    let name = name.trim().to_ascii_lowercase();
    Some(match (canonical(&name), orders(&name), op(&name)) {
        (Some(k), _, _) => Resolved::Key(k),
        (None, Some(o), _) => Resolved::Orders(o),
        (None, None, Some(o)) => Resolved::Op(o),
        _ => return None,
    })
}

/// What a chord does after the table.
#[derive(Debug, Clone, PartialEq)]
pub enum Resolved {
    /// Handle this chord instead (the handler's own key for the command).
    Key(Chord),
    /// Give these orders.
    Orders(Vec<Action>),
    /// Do nothing (the set moved this key's command elsewhere).
    Drop,
    /// A game operation.
    Op(KeyOp),
    /// Give these orders, then handle this chord.
    Then(Vec<Action>, Chord),
    /// A key the screens and dialogs also use (Enter, Space) whose command the set moved
    /// or replaced: an open screen (the stadimeter, the recognition manual, the crew
    /// screen, the contact dialog) takes the chord; otherwise this is done.
    Screen(Chord, Box<Resolved>),
}

/// Game operations the table's commands ask for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyOp {
    /// Ask the chief engineer for a supply report (OpenSH's own commands).
    Report(SupplyReport),
    /// The navigator reports the water under the keel (`Report_depth_under_keel`, GWX's
    /// `Get_depth_under_sub_keel`).
    DepthUnderKeel,
    /// The radio man sends a weather report (`Send_weather_report`).
    WeatherReport,
    /// The weapons officer's solution to the TDC (GWX's `WP_Solution_to_target`).
    OfficerSolution,
    /// Time compression back to ×1 (the packs' `Time_compr_normal`).
    CompressionNormal,
    /// An order to the sound man (`Hydrophone_normal_sweep`, `Follow_nearest_…`,
    /// `Report_nearest_…`, `Repeat_last_report`; `crate::sonar_watch`).
    Sonar(crate::sonar_watch::SonarOrder),
    /// Ask headquarters for a new patrol grid (GWX's `Request_New_grid`, no key in its
    /// file; OAE's fixed Shift+M, the profile's `[KEYS] Fixed`).
    NewGrid,
    /// Raise or lower the victory pennants in base (OpenSH's `Raise_pennants`: OAE's help
    /// file's "Raise pennants (only works in base)", whose Shift+K the pack's keyboard file
    /// gives the flak; the profile's `[KEYS] Fixed` puts it on Ctrl+Shift+K).
    Pennants,
    /// Toggle the player's time compression minimum (`Toggle_minimum_compression`, the
    /// packs' fixed Shift+N; `simulation/attention.md`).
    MinimumCompression,
    /// The radar page's next range scale, opening the page if closed (the data's
    /// `Radar_toggle_range`, the radio room's switch; Ctrl+R on the page).
    RadarRange,
    /// The sound station's dial turned this many degrees clockwise (the type 2 room's
    /// `Sonar_rotate_left` / `_right` buttons, GWX's `Sonar_rotate` object, the
    /// `Rotate_hydrophone` command; `crate::hydrophone`), or its volume knob by this much
    /// (`Change_hydrophone_volume`).
    Hydrophone(HydrophoneTurn),
    /// Go to a fixed eye point of the boat's rooms by its library camera (the data's
    /// `Interior_aft_camera`, `Conning_tower_camera`, `Conning_tower_periscope`,
    /// `Captains_bed_view` and the station views; no set binds a key to them, the remapping
    /// page can), as a click on the room's object that carries the command does.
    Camera(i32),
    /// One zoom step of the active camera in (+1) or out (−1) (the data's `Cam_zoom_in` /
    /// `Cam_zoom_out`; OAE Ctrl+= / Ctrl+-): its zoom levels from the camera library.
    Zoom(i8),
    /// Turn the view to look along the boat's heading (the data's `View_to_heading`, `-`).
    ViewToHeading,
    /// The navigator back on the plotted course (the data's `Return_to_course`).
    ReturnToCourse,
    /// An officer's order as his menu gives it (the officer, the menu entry's layout name):
    /// the data's commands for orders the menus have (`Send_contact_report`, ...).
    Officer(opensh_ui::hud::Officer, &'static str),
    /// The diesels on recharge (`true`) or standard propulsion (the data's
    /// `Propulsion_recharge` / `Propulsion_standard`; OAE Shift+E / Ctrl+E).
    Propulsion(bool),
    /// An officer reports the weather (the data's `Report_weather`; OAE Ctrl+W).
    ReportWeather,
    /// The watch officer reports the nearest visual contact (the data's
    /// `Report_nearest_visual_contact`; OAE Ctrl+Q).
    NearestVisual,
    /// The weapons officer identifies the target in the recognition manual (the data's
    /// `WP_Identify_target`; GWX Shift+L).
    IdentifyTarget,
    /// Back to the camera or station shown before (the data's `Go_back_to_prev_cam`; the
    /// packs' numpad 0).
    PreviousCamera,
    /// An officer's status report (the data's `WP_Report_tubes_status`, `WP_Report_damage`,
    /// `WA_Report_damage`; no key in any set).
    Status(opensh_gamesound::events::StatusReport),
    /// The weapons officer computes a solution for the target and sends it to the TDC,
    /// saying so (the data's `WP_Compute_solution`, string 1076; no key in any set).
    ComputeSolution,
    /// A gun command of the data's weapons officer section (no key in any set).
    Gun(GunKey),
    /// The sound station manned (`Some(true)`, the data's `Activate_hydrophone`), left
    /// (`Some(false)`, `Deactivate_hydrophone`) or either (`None`, `Toggle_hydrophone`): the
    /// player listening at the hydrophone (`crate::hydrophone`; no key in any set).
    HydrophoneStation(Option<bool>),
    /// The selected tube's outer door open or closed (the data's
    /// `Toggle_open_close_torpedo_tube`; no key in any set).
    SelectedTubeDoor,
    /// The sound man's range to the locked target by a ping: estimated or precise (the
    /// data's `Estimate_range_to_contact`, `Precise_range_to_contact`; his "Sonar" menu).
    SonarRange(bool),
    /// The event camera's window on the newest running torpedo, again the next older one
    /// (the data's `Activate_event_cam`; no key in any set).
    ActivateEventCam,
    /// The event camera's window closed (the data's `Deactivate_event_cam`,
    /// `Try_deactivate_event_cam`; no key in any set).
    DeactivateEventCam,
    /// The remote camera on the newest of the player's weapons in flight (the data's
    /// `Remote_camera`; no key in any set; `crate::remote_cam`).
    RemoteCamera,
    /// An officer's category row opened as a click on his portrait does (`Some`: the
    /// data's `Maneuver_officer`, `Navigation_officer`, `Weapons_officer`,
    /// `Watch_officer`, `Radio_operator`, `Sonar_operator`) or closed (`None`: their
    /// `_end` commands). No key in stock; the packs' keys on them go to the fittings
    /// (the profile's aliases), and on a chord another command of the set also has they
    /// yield to it (OAE's Shift+O, GWX's Shift+U).
    OfficerMenu(Option<opensh_ui::hud::Officer>),
    /// A typed value on the HUD dial whose data command (`Menu/cfg/Dials.cfg` `Cmd`) is
    /// this one (lower case): the dials' value commands `Set_course`, `Set_depth` (and
    /// `Depth_changing`), `Set_rudder`, `Set_speed`, `Set_telegraph_by_off` (and
    /// `Set_telegraph`, `Set_throttle`), `Set_tgt_sel_value` (no key in any set).
    DialEntry(&'static str),
    /// The radio man names the nearest radio contact heard (the data's
    /// `Report_nearest_radio_contact`, stock's "Report contacts"; no key in any set).
    NearestRadioContact,
    /// The ship camera on a unit: the TDC's locked target, else the external camera's
    /// unit, else the player's boat (the data's `Camera_on_unit`; no key in any set).
    CameraOnUnit,
    /// The ship camera between riding with its unit's heading and holding its compass
    /// bearing (the data's `Cam_tight_toggle`; no key in any set; *our reading*).
    TightCamera,
    /// The console page opened or closed (the data's `Console`, Scroll Lock).
    Console,
    /// The mission's debriefing page over the paused game (the data's `Final_page`, the
    /// layout's `Page final`; no key in any set).
    FinalPage,
    /// A room's free camera (the data's `Radio_room_free_camera`,
    /// `Conning_tower_free_camera`; no key in any set; Shift+F2's for the command room).
    RoomFreeCamera(opensh_assets::interior::Room),
}

impl KeyOp {
    /// The officer and the menu entry a keyed order stands for, where it is an officer's
    /// order (`crate::officer_gate` refuses it as the menu's; [`KeyOp::Officer`] goes
    /// through the menu's path itself).
    pub fn officer_order(&self) -> Option<(opensh_ui::hud::Officer, &'static str)> {
        use opensh_gamesound::events::StatusReport;
        use opensh_ui::hud::Officer as O;
        Some(match self {
            KeyOp::Report(_) => (O::ChiefEngineer, "Fuel level"),
            KeyOp::Propulsion(true) => (O::ChiefEngineer, "Recharge"),
            KeyOp::Propulsion(false) => (O::ChiefEngineer, "Standard"),
            KeyOp::DepthUnderKeel => (O::Navigator, "Depth under keel"),
            KeyOp::ReturnToCourse => (O::Navigator, "Return to course"),
            KeyOp::ReportWeather => (O::Navigator, "Weather"),
            KeyOp::WeatherReport => (O::Radio, "Send weather report"),
            KeyOp::NewGrid => (O::Radio, "Request new grid"),
            KeyOp::NearestRadioContact => (O::Radio, "Report contacts"),
            KeyOp::OfficerSolution | KeyOp::ComputeSolution => (O::Weapons, "Solution to target"),
            KeyOp::IdentifyTarget => (O::Weapons, "Identify target"),
            KeyOp::Status(StatusReport::Tubes | StatusReport::WeaponsDamage) => {
                (O::Weapons, "Report")
            }
            KeyOp::Status(StatusReport::Damage) | KeyOp::NearestVisual => {
                (O::Watch, "Nearest visual contact")
            }
            KeyOp::Sonar(_) => (O::Sonar, "Report"),
            KeyOp::SonarRange(_) => (O::Sonar, "Estimate range to contact"),
            _ => return None,
        })
    }
}

/// The data's gun commands `Activate_deckgun`, `Activate_flakgun`, `Activate_A01gun`,
/// `Activate_A02gun`, `Deactivate_gun`, `Gun_manual_mode` ([`KeyOp::Gun`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GunKey {
    /// Man a gun and take its station: the deck gun (`None`) or a flak seat.
    Activate(Option<crate::station_eye::FlakSeat>),
    /// Send the crew of the gun shown below (at no gun: every manned gun's).
    Deactivate,
    /// The gun shown between the crew's own fire (fire at will) and the player's (holding
    /// fire for his Space).
    ManualMode,
}

/// A turn of the sound station's controls ([`KeyOp::Hydrophone`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HydrophoneTurn {
    /// The dial, degrees clockwise.
    Bearing(f64),
    /// The volume knob, a share of its travel.
    Volume(f32),
}

/// OpenSH's own commands: name, what they do and their default chord (Ctrl+Shift with a
/// letter no set binds with both modifiers).
const OWN_COMMANDS: [(&str, SupplyReport, K); 3] = [
    ("report_fuel_level", SupplyReport::Fuel, K::KeyF),
    ("report_co2_level", SupplyReport::Oxygen, K::KeyO),
    (
        "report_compressed_air_level",
        SupplyReport::CompressedAir,
        K::KeyA,
    ),
];

/// The game operation of a command.
fn op(name: &str) -> Option<KeyOp> {
    use crate::sonar_watch::SonarOrder;
    use crate::station_eye::FlakSeat;
    use opensh_gamesound::events::StatusReport;
    use opensh_ui::hud::Officer;
    if let Some((_, r, _)) = OWN_COMMANDS.iter().find(|(n, _, _)| *n == name) {
        return Some(KeyOp::Report(*r));
    }
    Some(match name {
        "report_depth_under_keel" | "get_depth_under_sub_keel" => KeyOp::DepthUnderKeel,
        "send_weather_report" => KeyOp::WeatherReport,
        "wp_solution_to_target" => KeyOp::OfficerSolution,
        "time_compr_normal" => KeyOp::CompressionNormal,
        "hydrophone_normal_sweep" => KeyOp::Sonar(SonarOrder::Sweep),
        "follow_nearest_sound_contact" => KeyOp::Sonar(SonarOrder::Follow { warship: false }),
        "follow_nearest_warship_sound_contact" => {
            KeyOp::Sonar(SonarOrder::Follow { warship: true })
        }
        "report_nearest_sound_contact" => KeyOp::Sonar(SonarOrder::Report { warship: false }),
        "report_nearest_warship_sound_contact" => {
            KeyOp::Sonar(SonarOrder::Report { warship: true })
        }
        "repeat_last_report" => KeyOp::Sonar(SonarOrder::Repeat),
        "request_new_grid" => KeyOp::NewGrid,
        "toggle_minimum_compression" => KeyOp::MinimumCompression,
        "raise_pennants" => KeyOp::Pennants,
        "radar_toggle_range" => KeyOp::RadarRange,
        "cam_zoom_in" => KeyOp::Zoom(1),
        "cam_zoom_out" => KeyOp::Zoom(-1),
        "view_to_heading" => KeyOp::ViewToHeading,
        // The weapons officer's own target and solution, as his menu's entries.
        "wp_target_nearest_merchant"
        | "wp_target_nearest_warship"
        | "wp_target_nearest_ship"
        | "wp_target_recommended" => KeyOp::OfficerSolution,
        "send_contact_report" => KeyOp::Officer(Officer::Radio, "Send contact report"),
        "send_patrol_report" => KeyOp::Officer(Officer::Radio, "Send patrol report"),
        // The watch officer's targets, as his menu's entries.
        "wa_target_nearest_merchant" => KeyOp::Officer(Officer::Watch, "Target nearest merchant"),
        "wa_target_nearest_warship" => KeyOp::Officer(Officer::Watch, "Target nearest warship"),
        "wa_target_nearest_ship" => KeyOp::Officer(Officer::Watch, "Target nearest ship"),
        "wa_target_recommended" => KeyOp::Officer(Officer::Watch, "Target recommended"),
        "return_to_course" => KeyOp::ReturnToCourse,
        // The officers' menu entries with a command of their own in the data (no key in
        // any set; the remapping page binds them): the navigator, the gramophone, the
        // weapons officer's solution on the map.
        "plot_course" => KeyOp::Officer(Officer::Navigator, "Plot course"),
        "search_pattern_1" => KeyOp::Officer(Officer::Navigator, "Pattern 1"),
        "search_pattern_2" => KeyOp::Officer(Officer::Navigator, "Pattern 2"),
        "search_pattern_3" => KeyOp::Officer(Officer::Navigator, "Pattern 3"),
        "report_time_to_turn" => KeyOp::Officer(Officer::Navigator, "Time to turn"),
        "report_time_to_course_end" => KeyOp::Officer(Officer::Navigator, "Time to course end"),
        "report_range_to_course_end" => KeyOp::Officer(Officer::Navigator, "Range to course end"),
        "gramophone_play" | "gramophone_toggle" => KeyOp::Officer(Officer::Radio, "Play"),
        "gramophone_stop" => KeyOp::Officer(Officer::Radio, "Stop"),
        "gramophone_next" => KeyOp::Officer(Officer::Radio, "Next"),
        "gramophone_prev" => KeyOp::Officer(Officer::Radio, "Prev"),
        "wp_solution_on_map" => KeyOp::Officer(Officer::Weapons, "Solution on map"),
        "propulsion_recharge" => KeyOp::Propulsion(true),
        "propulsion_standard" => KeyOp::Propulsion(false),
        "report_weather" => KeyOp::ReportWeather,
        "report_nearest_visual_contact" => KeyOp::NearestVisual,
        "wp_identify_target" => KeyOp::IdentifyTarget,
        "go_back_to_prev_cam" => KeyOp::PreviousCamera,
        "wp_report_tubes_status" => KeyOp::Status(StatusReport::Tubes),
        "wp_report_damage" => KeyOp::Status(StatusReport::WeaponsDamage),
        "wa_report_damage" => KeyOp::Status(StatusReport::Damage),
        "wp_compute_solution" => KeyOp::ComputeSolution,
        "activate_deckgun" => KeyOp::Gun(GunKey::Activate(None)),
        "activate_flakgun" => KeyOp::Gun(GunKey::Activate(Some(FlakSeat::Main))),
        "activate_a01gun" => KeyOp::Gun(GunKey::Activate(Some(FlakSeat::A01))),
        "activate_a02gun" => KeyOp::Gun(GunKey::Activate(Some(FlakSeat::A02))),
        "deactivate_gun" => KeyOp::Gun(GunKey::Deactivate),
        "gun_manual_mode" => KeyOp::Gun(GunKey::ManualMode),
        "activate_hydrophone" => KeyOp::HydrophoneStation(Some(true)),
        "deactivate_hydrophone" => KeyOp::HydrophoneStation(Some(false)),
        "toggle_hydrophone" => KeyOp::HydrophoneStation(None),
        "toggle_open_close_torpedo_tube" => KeyOp::SelectedTubeDoor,
        "estimate_range_to_contact" => KeyOp::SonarRange(false),
        "precise_range_to_contact" => KeyOp::SonarRange(true),
        "activate_event_cam" => KeyOp::ActivateEventCam,
        "deactivate_event_cam" | "try_deactivate_event_cam" => KeyOp::DeactivateEventCam,
        "remote_camera" => KeyOp::RemoteCamera,
        // The officers' root menus and their `_end` commands.
        "maneuver_officer" => KeyOp::OfficerMenu(Some(Officer::ChiefEngineer)),
        "navigation_officer" => KeyOp::OfficerMenu(Some(Officer::Navigator)),
        "weapons_officer" => KeyOp::OfficerMenu(Some(Officer::Weapons)),
        "watch_officer" => KeyOp::OfficerMenu(Some(Officer::Watch)),
        "radio_operator" => KeyOp::OfficerMenu(Some(Officer::Radio)),
        "sonar_operator" => KeyOp::OfficerMenu(Some(Officer::Sonar)),
        "maneuver_officer_end"
        | "navigation_officer_end"
        | "weapons_officer_end"
        | "watch_officer_end"
        | "radio_operator_end"
        | "sonar_operator_end" => KeyOp::OfficerMenu(None),
        // The dials' value commands: a typed value on the dial that sends them.
        "set_course" => KeyOp::DialEntry("set_course"),
        "set_depth" | "depth_changing" => KeyOp::DialEntry("set_depth"),
        "set_rudder" => KeyOp::DialEntry("set_rudder"),
        "set_speed" => KeyOp::DialEntry("set_speed"),
        "set_telegraph" | "set_throttle" | "set_telegraph_by_off" => {
            KeyOp::DialEntry("set_telegraph_by_off")
        }
        "set_tgt_sel_value" => KeyOp::DialEntry("set_tgt_sel_value"),
        "report_nearest_radio_contact" => KeyOp::NearestRadioContact,
        "camera_on_unit" => KeyOp::CameraOnUnit,
        "cam_tight_toggle" => KeyOp::TightCamera,
        "console" => KeyOp::Console,
        "final_page" => KeyOp::FinalPage,
        "radio_room_free_camera" => KeyOp::RoomFreeCamera(opensh_assets::interior::Room::Radio),
        "conning_tower_free_camera" => {
            KeyOp::RoomFreeCamera(opensh_assets::interior::Room::ConningTower)
        }
        // The navigator's destination: the chart's course tool, as his "Plot course"
        // (*ours*: the data names the command only).
        "choose_destination_point" => KeyOp::Officer(Officer::Navigator, "Plot course"),
        "sonar_rotate_left" => {
            KeyOp::Hydrophone(HydrophoneTurn::Bearing(-crate::hydrophone::TURN_STEP_DEG))
        }
        "sonar_rotate_right" | "sonar_rotate" | "rotate_hydrophone" => {
            KeyOp::Hydrophone(HydrophoneTurn::Bearing(crate::hydrophone::TURN_STEP_DEG))
        }
        "change_hydrophone_volume" => {
            KeyOp::Hydrophone(HydrophoneTurn::Volume(crate::hydrophone::VOLUME_STEP))
        }
        _ => return crate::room_pick::eye_point_of_command(name).map(KeyOp::Camera),
    })
}

/// The handler's key (the stock default) of every command OpenSH implements.
fn canonical(name: &str) -> Option<Chord> {
    let (code, shift, ctrl) = match name {
        "help" => (K::F1, false, false),
        "pause_game" => (K::Backspace, false, false),
        "time_compr_reduce" => (K::NumpadSubtract, false, false),
        "time_compr_increase" => (K::NumpadAdd, false, false),
        "interior_fore_camera" => (K::F2, false, false),
        "command_room_free_camera" => (K::F2, true, false),
        "periscope_camera" => (K::F3, false, false),
        "conning_deck_camera" => (K::F4, false, false),
        "navigation_2d_map" => (K::F5, false, false),
        "attack_2d_map" => (K::F6, false, false),
        "crew_control" => (K::F7, false, false),
        "mission_order" => (K::F8, false, false),
        "interior_radio_camera" => (K::F9, false, false),
        "deckgun_camera" => (K::F10, false, false),
        "cycle_flak_cam" => (K::F11, false, false),
        "user_free_camera" => (K::F12, false, false),
        "uzo_camera" => (K::KeyU, false, false),
        "binocular_camera" => (K::KeyB, false, false),
        "obs_periscope_camera" => (K::KeyO, false, false),
        "flakgun_camera" => (K::KeyF, false, false),
        "a01gun_camera" => (K::KeyT, false, false),
        "a02gun_camera" => (K::KeyG, false, false),
        "toggle_radio_messages" => (K::KeyM, false, false),
        // The sound station (`crate::hydrophone`).
        "toggle_hydrophone_view" => (K::KeyH, false, false),
        "toggle_captain_log" => (K::KeyK, false, false),
        "recognition_manual" => (K::KeyN, false, false),
        "weapons_mng" => (K::KeyI, false, false),
        "toggle_lock_target" => (K::KeyL, false, false),
        "camera_on_prev_unit" => (K::Comma, false, false),
        "camera_on_next_unit" => (K::Period, false, false),
        "close_event_cam" => (K::Slash, false, false),
        // The event camera's window to the whole screen and back (the packs' documents:
        // "Maximise/minimise event camera view").
        "focus_on_event_cam" => (K::KeyV, false, false),
        "cam_zoom_cycle" => (K::Tab, false, false),
        // Commands with no key in any set that do what a stock key does (the remapping
        // page binds them).
        "maintain_current_depth" => (K::KeyA, false, false),
        "navigation_map" => (K::F5, false, false),
        "attack_map" => (K::F6, false, false),
        "captain_log" => (K::KeyK, false, false),
        "radio_messages" => (K::KeyM, false, false),
        "free_camera" => (K::F12, false, false),
        "open_torpedo_tube" => (K::KeyQ, false, false),
        "close_torpedo_tube" => (K::KeyW, false, false),
        "wp_fire_torpedo" => (K::Enter, false, false),
        "rise_periscope" => (K::PageUp, false, false),
        "lower_periscope" => (K::PageDown, false, false),
        "rise_whole_periscope" => (K::PageUp, false, true),
        "lower_whole_periscope" => (K::PageDown, false, true),
        "open_sel_torpedo_tube" => (K::KeyQ, false, false),
        "close_sel_torpedo_tube" => (K::KeyW, false, false),
        "cycle_torp_tube" | "select_torpedo_tube" | "select_single_tube_index" => {
            (K::KeyY, false, false)
        }
        "cycle_fore_torp_tube" => (K::KeyY, true, false),
        "cycle_aft_torp_tube" => (K::KeyY, false, true),
        "fire_torpedo" => (K::Enter, false, false),
        "all_stop" => (K::Backquote, false, false),
        "ahead_slow" => (K::Digit1, false, false),
        "ahead_one_third" => (K::Digit2, false, false),
        "ahead_standard" => (K::Digit3, false, false),
        "ahead_full" => (K::Digit4, false, false),
        "ahead_flank" => (K::Digit5, false, false),
        "back_slow" => (K::Digit6, false, false),
        "back_standard" => (K::Digit7, false, false),
        "back_full" => (K::Digit8, false, false),
        "back_emergency" => (K::Digit9, false, false),
        "rudder_hard_to_port" => (K::BracketLeft, false, false),
        "rudder_hard_to_starboard" => (K::BracketRight, false, false),
        "rudder_amidship" => (K::Quote, false, false),
        "dive" => (K::KeyD, false, false),
        "surface" => (K::KeyS, false, false),
        "periscope_depth" => (K::KeyP, false, false),
        "order_maintain_depth" => (K::KeyA, false, false),
        "crash_dive" => (K::KeyC, false, false),
        "emergency_surface" => (K::KeyE, false, false),
        "deploy_decoys" => (K::KeyJ, false, true),
        "toggle_silent_running" => (K::KeyZ, false, false),
        "toggle_snorkel" => (K::KeyX, false, false),
        "lock_guns_target" => (K::Space, false, false),
        // The radar page (stock's `Toggle_radar_view`, the packs' `Radar_view`).
        "toggle_radar_view" | "radar_view" => (K::KeyR, false, false),
        // GWX's UZO up / down: the UZO view, and back to the bridge (ours).
        "rise_uzo" => (K::KeyU, false, false),
        "lower_whole_uzo" => (K::F4, false, false),
        _ => return None,
    };
    Some(chord(code, shift, ctrl))
}

/// Pack commands with no handler key: the orders they give.
fn orders(name: &str) -> Option<Vec<Action>> {
    use crate::guns_ui::GunAction as G;
    use crate::tdc_panel::{AttackAction, NoteField};
    use opensh_sim::fittings::Fitting;
    use opensh_sim::guns::{FireMode, GunStation::Deck, GunStation::Flak};
    use opensh_sim::sensors::periscope::Scope;
    let gun = |list: Vec<G>| list.into_iter().map(Action::Gun).collect();
    Some(match name {
        "radar_turn_off" => vec![Action::Radar(Some(false))],
        "radar_one_sweep" => vec![Action::Radar(Some(true))],
        "radar_continuous_sweep" => vec![Action::Radar(Some(true)), Action::RadarFocus(false)],
        "rise_snorkel" => vec![Action::Snorkel(Some(true))],
        "lower_snorkel" => vec![Action::Snorkel(Some(false))],
        "dguns_fire_at_will" => gun(vec![G::Target(Deck), G::Mode(Deck, FireMode::FireAtWill)]),
        "dguns_hold_fire" => gun(vec![G::Mode(Deck, FireMode::Hold)]),
        "dguns_update_target" => gun(vec![G::Target(Deck)]),
        // The watch officer's "Watch crew" (his menu's entry): the bridge manned.
        "watch_crew" => vec![Action::Crew(opensh_sim::crew::CrewCommand::Station(
            opensh_sim::crew::Compartment::Bridge,
        ))],
        // The watch officer's "engage target": both guns on the locked contact (else the
        // one in view), firing at will (*ours*: the data has the command only).
        "wa_engage_target" => gun(vec![
            G::Target(Deck),
            G::Mode(Deck, FireMode::FireAtWill),
            G::Target(Flak),
            G::Mode(Flak, FireMode::FireAtWill),
        ]),
        "aaguns_fire_at_will" => gun(vec![G::Target(Flak), G::Mode(Flak, FireMode::FireAtWill)]),
        "aaguns_hold_fire" => gun(vec![G::Mode(Flak, FireMode::Hold)]),
        "aaguns_update_target" => gun(vec![G::Target(Flak)]),
        // The packs' Shift+O / Ctrl+O: the observation periscope all the way.
        "rise_whole_obs_periscope" => vec![Action::Periscope {
            scope: Scope::Observation,
            step: 1.0,
        }],
        "lower_whole_obs_periscope" => vec![Action::Periscope {
            scope: Scope::Observation,
            step: -1.0,
        }],
        "toggle_tdc_autoupdate" => vec![Action::TdcAutoUpdate(None)],
        // Stock's `;` (a crew order, string 1033 "Snorkel depth"): the snorkel raised,
        // the boat to its depth (`Command::Snorkel`).
        "snorkel_depth" => vec![Action::Snorkel(Some(true))],
        // Stock's `+` (the main block's `=` key).
        "heading_to_view" => vec![Action::CourseToView],
        // Commands with no key in any set (the remapping page binds them).
        "rig_for_silent_running" => vec![Action::SilentRunning(Some(true))],
        "secure_from_silent_running" => vec![Action::SilentRunning(Some(false))],
        "stop_periscope" => vec![Action::PeriscopeStop(Scope::Attack)],
        "stop_obs_periscope" => vec![Action::PeriscopeStop(Scope::Observation)],
        "activate_radar" => vec![Action::Radar(Some(true))],
        "deactivate_radar" => vec![Action::Radar(Some(false))],
        "man_the_deck_gun" => gun(vec![G::Man(Deck, Some(true))]),
        "man_the_flak_gun" => gun(vec![G::Man(Flak, Some(true))]),
        "man_the_deck_and_flak_guns" => {
            gun(vec![G::Man(Deck, Some(true)), G::Man(Flak, Some(true))])
        }
        "knuckle_port" | "double_knuckle_port" => {
            vec![Action::Rudder(-opensh_sim::orders::HARD_RUDDER_DEG)]
        }
        "knuckle_starboard" | "double_knuckle_starboard" => {
            vec![Action::Rudder(opensh_sim::orders::HARD_RUDDER_DEG)]
        }
        "lock_target" => vec![Action::Attack(AttackAction::Lock)],
        "unlock_target" => vec![Action::Attack(AttackAction::Unlock)],
        "select_tube_1" => vec![Action::Attack(AttackAction::Tube(0))],
        "select_tube_2" => vec![Action::Attack(AttackAction::Tube(1))],
        "select_tube_3" => vec![Action::Attack(AttackAction::Tube(2))],
        "select_tube_4" => vec![Action::Attack(AttackAction::Tube(3))],
        "select_tube_5" => vec![Action::Attack(AttackAction::Tube(4))],
        "select_tube_6" => vec![Action::Attack(AttackAction::Tube(5))],
        // The radio room's radar and sonar switches (no set binds a key to them).
        "radar_toggle_on_off" => vec![Action::Radar(None)],
        "radar_toggle_sweep_focus" => vec![Action::RadarFocusToggle],
        "radar_rotate_left" => vec![Action::RadarTurn(-crate::controls::RADAR_TURN_STEP)],
        "radar_rotate_right" => vec![Action::RadarTurn(crate::controls::RADAR_TURN_STEP)],
        // OAE's wheel on the radar page (`KeyMap::wheel_bound`); given alone, one turn.
        "radar_rotate" => vec![Action::RadarTurn(crate::controls::RADAR_TURN_STEP)],
        "sonar_ping" => vec![Action::SonarPing],
        // OpenSH's names for the packs' fitting keys, reached through the profile's
        // `[KEYS] Aliases` (OAE's file comments its officer keys "open hatches", "crew on
        // deck", "raise flags"; its layout's "DF Antenna Up").
        "raise_radio_aerial" => vec![Action::Fitting(Fitting::Aerial, true)],
        "lower_radio_aerial" => vec![Action::Fitting(Fitting::Aerial, false)],
        "open_hatches" => vec![Action::Fitting(Fitting::Hatches, true)],
        "close_hatches" => vec![Action::Fitting(Fitting::Hatches, false)],
        "raise_flag" => vec![Action::Fitting(Fitting::Flag, true)],
        "lower_flag" => vec![Action::Fitting(Fitting::Flag, false)],
        "crew_on_deck" => vec![Action::Fitting(Fitting::CrewOnDeck, true)],
        "crew_off_deck" => vec![Action::Fitting(Fitting::CrewOnDeck, false)],
        // The gun crews' range, aim and air-target orders (the watch officer's menus).
        _ if crate::guns_ui::crew_order(name).is_some() => {
            gun(crate::guns_ui::crew_order(name).into_iter().collect())
        }
        // The TDC and torpedo setters (no key in any set; the original's dials set them
        // with a value, a key has none): one step as the TDC page's buttons, the pistol
        // and salvo switched, the next salvo preset, the notepad's value to the TDC
        // (*ours*).
        "set_torpedo_depth" => vec![Action::Attack(AttackAction::StepDepth(1.0))],
        "set_torpedo_speed" => vec![Action::Attack(AttackAction::NextSpeedSetting)],
        "set_torpedo_pistol" => vec![Action::Attack(AttackAction::TogglePistol)],
        "set_torpedo_straight_run" => vec![Action::Attack(AttackAction::StepStraightRun(100.0))],
        "set_torpedo_leg_length" => vec![Action::Attack(AttackAction::StepLeg(100.0))],
        "set_torpedo_2nd_gyroangle" => {
            vec![Action::Attack(AttackAction::StepSecondGyro(
                5f64.to_radians(),
            ))]
        }
        "set_torpedo_pattern_angle" => {
            vec![Action::Attack(AttackAction::StepPatternAngle(
                5f64.to_radians(),
            ))]
        }
        "set_spread_angle" => vec![Action::Attack(AttackAction::StepSpread(1f64.to_radians()))],
        "set_salvo_mode" => vec![Action::Attack(AttackAction::ToggleSalvo)],
        "select_salvo_tube_index" => vec![Action::Attack(AttackAction::NextSalvoPreset)],
        "set_tdc_bearing" => vec![Action::Attack(AttackAction::SendNote(NoteField::Bearing))],
        "set_tdc_target_range" => vec![Action::Attack(AttackAction::SendNote(NoteField::Range))],
        "set_tdc_angle_on_bow" => {
            vec![Action::Attack(AttackAction::SendNote(
                NoteField::AngleOnBow,
            ))]
        }
        "set_tdc_target_speed" => vec![Action::Attack(AttackAction::SendNote(NoteField::Speed))],
        _ => return None,
    })
}

/// Keys that keep working when a set moves their command: they also serve screens and
/// dialogs.
const ALWAYS_PASS: [K; 2] = [K::Enter, K::Space];

/// The key table.
#[derive(Debug, Default, Clone)]
pub struct KeyMap {
    /// Chords that always apply.
    bound: HashMap<Chord, Resolved>,
    /// Chords with a mouse condition (`m`: `true`, `n`: `false`); checked first.
    mouse_bound: HashMap<(Chord, bool), Resolved>,
    /// The free camera's movement keys: axis, direction, fast, key.
    free: Vec<(Axis, f64, bool, Binding)>,
    /// The commands OpenSH implements with the set's keys (before the overrides).
    defaults: Vec<Command>,
    /// The same with the user's overrides.
    commands: Vec<Command>,
    /// The optics' turning keys: yaw, pitch, speed factor, key ([`optic_axis`]).
    optic: Vec<(f64, f64, f64, Binding)>,
    /// Commands on the mouse wheel (the data's key code `0x05`, "M.wheel"): name (lower
    /// case), Shift, Ctrl ([`KeyMap::wheel_bound`]).
    wheel: Vec<(String, bool, bool)>,
}

/// The windows virtual-key code of the data's files as a key.
fn vk_key(vk: u32) -> Option<K> {
    Some(match vk {
        0x08 => K::Backspace,
        0x09 => K::Tab,
        0x0D => K::Enter,
        0x20 => K::Space,
        0x21 => K::PageUp,
        0x22 => K::PageDown,
        0x23 => K::End,
        0x24 => K::Home,
        0x25 => K::ArrowLeft,
        0x26 => K::ArrowUp,
        0x27 => K::ArrowRight,
        0x28 => K::ArrowDown,
        0x2D => K::Insert,
        0x2E => K::Delete,
        0x30..=0x39 => DIGITS[(vk - 0x30) as usize],
        0x41..=0x5A => LETTERS[(vk - 0x41) as usize],
        0x60..=0x69 => NUMPAD[(vk - 0x60) as usize],
        0x6A => K::NumpadMultiply,
        0x6B => K::NumpadAdd,
        0x6D => K::NumpadSubtract,
        0x70..=0x7B => FKEYS[(vk - 0x70) as usize],
        0x91 => K::ScrollLock,
        0xBA => K::Semicolon,
        0xBB => K::Equal,
        0xBC => K::Comma,
        0xBD => K::Minus,
        0xBE => K::Period,
        0xBF => K::Slash,
        0xC0 => K::Backquote,
        0xDB => K::BracketLeft,
        0xDC => K::Backslash,
        0xDD => K::BracketRight,
        0xDE => K::Quote,
        _ => return None,
    })
}

const DIGITS: [K; 10] = [
    K::Digit0,
    K::Digit1,
    K::Digit2,
    K::Digit3,
    K::Digit4,
    K::Digit5,
    K::Digit6,
    K::Digit7,
    K::Digit8,
    K::Digit9,
];
const NUMPAD: [K; 10] = [
    K::Numpad0,
    K::Numpad1,
    K::Numpad2,
    K::Numpad3,
    K::Numpad4,
    K::Numpad5,
    K::Numpad6,
    K::Numpad7,
    K::Numpad8,
    K::Numpad9,
];
const FKEYS: [K; 12] = [
    K::F1,
    K::F2,
    K::F3,
    K::F4,
    K::F5,
    K::F6,
    K::F7,
    K::F8,
    K::F9,
    K::F10,
    K::F11,
    K::F12,
];
const LETTERS: [K; 26] = [
    K::KeyA,
    K::KeyB,
    K::KeyC,
    K::KeyD,
    K::KeyE,
    K::KeyF,
    K::KeyG,
    K::KeyH,
    K::KeyI,
    K::KeyJ,
    K::KeyK,
    K::KeyL,
    K::KeyM,
    K::KeyN,
    K::KeyO,
    K::KeyP,
    K::KeyQ,
    K::KeyR,
    K::KeyS,
    K::KeyT,
    K::KeyU,
    K::KeyV,
    K::KeyW,
    K::KeyX,
    K::KeyY,
    K::KeyZ,
];

/// A key's name in the overrides file (`F5`, `A`, `7`, `PageUp`, `Numpad4`, ...).
fn name_key(name: &str) -> Option<K> {
    let n = name.trim().to_ascii_lowercase();
    if let Some(i) = n.strip_prefix('f').and_then(|d| d.parse::<usize>().ok()) {
        return (1..=12).contains(&i).then(|| FKEYS[i - 1]);
    }
    if let Some(d) = n.strip_prefix("numpad") {
        return match d {
            "add" | "+" => Some(K::NumpadAdd),
            "subtract" | "-" => Some(K::NumpadSubtract),
            "multiply" | "*" => Some(K::NumpadMultiply),
            "enter" => Some(K::NumpadEnter),
            _ => d.parse::<usize>().ok().and_then(|i| NUMPAD.get(i)).copied(),
        };
    }
    let bytes = n.as_bytes();
    if bytes.len() == 1 {
        match bytes[0] {
            b'a'..=b'z' => return Some(LETTERS[(bytes[0] - b'a') as usize]),
            b'0'..=b'9' => return Some(DIGITS[(bytes[0] - b'0') as usize]),
            _ => {}
        }
    }
    Some(match n.as_str() {
        "enter" | "return" => K::Enter,
        "space" => K::Space,
        "tab" => K::Tab,
        "backspace" => K::Backspace,
        "insert" => K::Insert,
        "delete" => K::Delete,
        "home" => K::Home,
        "end" => K::End,
        "pageup" => K::PageUp,
        "pagedown" => K::PageDown,
        "up" => K::ArrowUp,
        "down" => K::ArrowDown,
        "left" => K::ArrowLeft,
        "right" => K::ArrowRight,
        "comma" | "," => K::Comma,
        "period" | "." => K::Period,
        "slash" | "/" => K::Slash,
        "semicolon" | ";" => K::Semicolon,
        "quote" | "'" => K::Quote,
        "bracketleft" | "[" => K::BracketLeft,
        "bracketright" | "]" => K::BracketRight,
        "backquote" | "`" => K::Backquote,
        "minus" | "-" => K::Minus,
        "equal" | "=" => K::Equal,
        "backslash" | "\\" => K::Backslash,
        "scrolllock" => K::ScrollLock,
        "printscreen" => K::PrintScreen,
        _ => return None,
    })
}

/// A key in the overrides file: `Ctrl+Shift+F5`, `Mouse+Left`, `NoMouse+Numpad4`.
pub fn parse_binding(text: &str) -> Option<Binding> {
    let (mut shift, mut ctrl, mut mouse) = (false, false, None);
    let mut rest = text.trim();
    loop {
        let lower = rest.to_ascii_lowercase();
        let (r, what) = if let Some(r) = lower.strip_prefix("shift+") {
            (r, 0)
        } else if let Some(r) = lower.strip_prefix("ctrl+") {
            (r, 1)
        } else if let Some(r) = lower.strip_prefix("mouse+") {
            (r, 2)
        } else if let Some(r) = lower.strip_prefix("nomouse+") {
            (r, 3)
        } else {
            break;
        };
        match what {
            0 => shift = true,
            1 => ctrl = true,
            2 => mouse = Some(true),
            _ => mouse = Some(false),
        }
        rest = &rest[rest.len() - r.len()..];
    }
    Some(Binding {
        chord: chord(name_key(rest)?, shift, ctrl),
        mouse,
    })
}

/// A key's name as the overrides file writes it (`F5`, `A`, `PageUp`, `Numpad4`, ...).
fn key_name(code: K) -> String {
    if let Some(i) = FKEYS.iter().position(|&k| k == code) {
        return format!("F{}", i + 1);
    }
    if let Some(i) = LETTERS.iter().position(|&k| k == code) {
        return char::from(b'A' + i as u8).to_string();
    }
    if let Some(i) = DIGITS.iter().position(|&k| k == code) {
        return i.to_string();
    }
    if let Some(i) = NUMPAD.iter().position(|&k| k == code) {
        return format!("Numpad{i}");
    }
    match code {
        K::NumpadAdd => "NumpadAdd",
        K::NumpadSubtract => "NumpadSubtract",
        K::NumpadMultiply => "NumpadMultiply",
        K::NumpadEnter => "NumpadEnter",
        K::Enter => "Enter",
        K::Space => "Space",
        K::Tab => "Tab",
        K::Backspace => "Backspace",
        K::Insert => "Insert",
        K::Delete => "Delete",
        K::Home => "Home",
        K::End => "End",
        K::PageUp => "PageUp",
        K::PageDown => "PageDown",
        K::ArrowUp => "Up",
        K::ArrowDown => "Down",
        K::ArrowLeft => "Left",
        K::ArrowRight => "Right",
        K::Comma => "Comma",
        K::Period => "Period",
        K::Slash => "Slash",
        K::Semicolon => "Semicolon",
        K::Quote => "Quote",
        K::BracketLeft => "BracketLeft",
        K::BracketRight => "BracketRight",
        K::Backquote => "Backquote",
        K::Minus => "Minus",
        K::Equal => "Equal",
        K::Backslash => "Backslash",
        K::ScrollLock => "ScrollLock",
        K::PrintScreen => "PrintScreen",
        _ => return format!("{code:?}"),
    }
    .to_string()
}

/// A binding as the overrides file writes it ([`parse_binding`] reads it back).
pub fn binding_name(b: Binding) -> String {
    let mut out = String::new();
    match b.mouse {
        Some(true) => out += "Mouse+",
        Some(false) => out += "NoMouse+",
        None => {}
    }
    if b.chord.ctrl {
        out += "Ctrl+";
    }
    if b.chord.shift {
        out += "Shift+";
    }
    out + &key_name(b.chord.code)
}

/// A pressed key as a binding (the controls page's capture), `None` for a key the
/// overrides file has no name for (modifiers alone, Escape, Print Screen).
pub fn pressed(code: K, shift: bool, ctrl: bool) -> Option<Binding> {
    if matches!(code, K::Escape | K::PrintScreen) {
        return None;
    }
    let b = Binding::always(chord(code, shift, ctrl));
    let name = key_name(code);
    name_key(&name).is_some().then_some(b)
}

/// The data file's commands: name, text and keys (keys the engine has no name for are
/// left out; the `m` / `n` mouse flags kept).
fn parse_commands(text: &str) -> Vec<Command> {
    let mut out: Vec<Command> = Vec::new();
    let mut in_cmd = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_cmd = line.to_ascii_lowercase().starts_with("[cmd");
            if in_cmd {
                out.push(Command {
                    name: String::new(),
                    display: String::new(),
                    text: None,
                    keys: Vec::new(),
                });
            }
            continue;
        }
        let (Some(cur), Some((k, v))) = (out.last_mut().filter(|_| in_cmd), line.split_once('='))
        else {
            continue;
        };
        let k = k.trim().to_ascii_lowercase();
        let value = v.split(';').next().unwrap_or("").trim();
        if k == "name" {
            cur.display = value.to_string();
            cur.name = value.to_ascii_lowercase();
        } else if k == "str" {
            cur.text = value.parse().ok();
        } else if k.starts_with("key") && k[3..].bytes().all(|b| b.is_ascii_digit()) {
            let mut parts = v.splitn(3, ',');
            let code = parts.next().unwrap_or("").trim();
            let flags = parts.next().unwrap_or("");
            let vk = code
                .strip_prefix("0x")
                .or_else(|| code.strip_prefix("0X"))
                .map_or_else(|| code.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
            if let Some(code) = vk.and_then(vk_key) {
                let mouse = if flags.contains('m') {
                    Some(true)
                } else if flags.contains('n') {
                    Some(false)
                } else {
                    None
                };
                cur.keys.push(Binding {
                    chord: chord(code, flags.contains('s'), flags.contains('c')),
                    mouse,
                });
            }
        }
    }
    out.retain(|c| !c.name.is_empty());
    out
}

/// The data file's commands on the mouse wheel (key code `0x05`, "M.wheel"): name (lower
/// case), Shift, Ctrl.
fn parse_wheel(text: &str) -> Vec<(String, bool, bool)> {
    let mut out = Vec::new();
    let mut name = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            name.clear();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim().to_ascii_lowercase();
        if k == "name" {
            name = v
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
        } else if k.starts_with("key") && !name.is_empty() {
            let mut parts = v.splitn(3, ',');
            let code = parts.next().unwrap_or("").trim().to_ascii_lowercase();
            let flags = parts.next().unwrap_or("");
            if code == "0x05" {
                out.push((name.clone(), flags.contains('s'), flags.contains('c')));
            }
        }
    }
    out
}

/// The override lines of a `keys.ini` text: `(lower-case name, name as written, keys)`.
fn parse_overrides(text: &str) -> Vec<(String, String, Vec<Binding>)> {
    text.lines()
        .filter_map(|line| {
            let line = line.split(';').next().unwrap_or("");
            let (name, keys) = line.split_once('=')?;
            let name = name.trim();
            (!name.is_empty()).then(|| {
                let keys = keys.split(',').filter_map(parse_binding).collect();
                (name.to_ascii_lowercase(), name.to_string(), keys)
            })
        })
        .collect()
}

/// The `keys.ini` text for `changed` commands (name as written, keys) over the `old`
/// file's text: changed commands replace their lines, `None` keys remove a line (back to
/// the set's keys); other lines and comments stay.
pub fn write_overrides(old: &str, changed: &[(String, Option<Vec<Binding>>)]) -> String {
    let mut out = String::new();
    let mut done = vec![false; changed.len()];
    for line in old.lines() {
        let key = line
            .split(';')
            .next()
            .and_then(|l| l.split_once('='))
            .map(|(n, _)| n.trim().to_ascii_lowercase());
        let hit = key.and_then(|k| changed.iter().position(|(n, _)| n.eq_ignore_ascii_case(&k)));
        match hit {
            Some(i) => {
                if !done[i]
                    && let Some(keys) = &changed[i].1
                {
                    out += &override_line(&changed[i].0, keys);
                }
                done[i] = true;
            }
            None => {
                out += line;
                out.push('\n');
            }
        }
    }
    if old.trim().is_empty() {
        out = String::from(
            "; OpenSH key overrides (Command=Key, Key; written by the controls page)\n",
        );
    }
    for (i, (name, keys)) in changed.iter().enumerate() {
        if !done[i]
            && let Some(keys) = keys
        {
            out += &override_line(name, keys);
        }
    }
    out
}

fn override_line(name: &str, keys: &[Binding]) -> String {
    let keys: Vec<String> = keys.iter().map(|&b| binding_name(b)).collect();
    format!("{name}={}\n", keys.join(", "))
}

/// The keyboard language the data is set to: `data/Cfg/Main.cfg [SETTINGS]`
/// `KeybLanguage`, else `TextsLanguage`, an index into the data's language order
/// (`Localization.cfg`: 0 English, 1 German, 2 French) as a settings code (`en`, `de`,
/// `fr`); `None` when the data says nothing.
pub fn data_language(vfs: &opensh_vfs::Vfs) -> Option<&'static str> {
    let bytes = vfs.read("data/Cfg/Main.cfg").ok()?;
    let ini = opensh_formats::ini::Ini::parse(&bytes, opensh_formats::ini::Comments::LineOnly);
    let index = ["KeybLanguage", "TextsLanguage"]
        .iter()
        .find_map(|k| ini.get("SETTINGS", k)?.trim().parse::<usize>().ok())?;
    opensh_ui::settings::LANGUAGE_CODES.get(index).copied()
}

/// The data profile's pack keys ([`aliases`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PackKeys {
    /// `[KEYS] Aliases=PackCommand:Command, ...`: a pack's command that does what a command
    /// OpenSH implements does, `(pack command, command)`.
    pub aliases: Vec<(String, String)>,
    /// `[KEYS] Fixed=Command:Key, ...`: the pack's fixed keys, `(command, key)`; a command
    /// may be listed more than once.
    pub fixed: Vec<(String, Binding)>,
}

/// The data profile's key aliases and fixed keys (`[KEYS]`).
pub fn aliases(profile: &opensh_app::profile::ProfileSettings) -> PackKeys {
    let pairs = |key: &str| -> Vec<(String, String)> {
        profile
            .get_list("KEYS", key)
            .map(|r| r.value)
            .unwrap_or_default()
            .iter()
            .filter_map(|a| {
                let (from, to) = a.split_once(':')?;
                Some((from.trim().to_string(), to.trim().to_string()))
            })
            .collect()
    };
    PackKeys {
        aliases: pairs("Aliases"),
        fixed: pairs("Fixed")
            .into_iter()
            .filter_map(|(name, key)| {
                let b = parse_binding(&key);
                if b.is_none() {
                    tracing::warn!("[KEYS] Fixed: unreadable key {key} for {name}");
                }
                Some((name, b?))
            })
            .collect(),
    }
}

/// The path of the overrides file beside the settings file.
pub fn overrides_path(settings_file: Option<&Path>) -> Option<std::path::PathBuf> {
    settings_file
        .and_then(Path::parent)
        .map(|d| d.join("keys.ini"))
}

impl KeyMap {
    /// The table of a command file's text and the override file's text (`None`: none).
    pub fn build(commands: &str, overrides: Option<&str>) -> Self {
        Self::build_with(commands, &PackKeys::default(), overrides)
    }

    /// [`Self::build`] with the data profile's pack keys ([`PackKeys`]: aliases, a pack's
    /// command that does what another command does; fixed keys).
    pub fn build_with(commands: &str, pack: &PackKeys, overrides: Option<&str>) -> Self {
        let aliases = &pack.aliases;
        let mut table = parse_commands(commands);
        // The pack's fixed keys, where the set's file gives the command none.
        for (name, key) in &pack.fixed {
            let lower = name.to_ascii_lowercase();
            match table.iter_mut().position(|c| c.name == lower) {
                Some(i) if table[i].keys.is_empty() => {
                    if !table[i].keys.contains(key) {
                        table[i].keys.push(*key);
                    }
                }
                Some(_) => {}
                None => table.push(Command {
                    name: lower,
                    display: name.clone(),
                    text: None,
                    keys: vec![*key],
                }),
            }
        }
        // OpenSH's own commands on their default chords unless a file binds them.
        for (name, _, key) in OWN_COMMANDS {
            if !table.iter().any(|c| c.name == name) {
                table.push(Command {
                    name: name.to_string(),
                    display: own_display(name),
                    text: None,
                    keys: vec![Binding::always(chord(key, true, true))],
                });
            }
        }
        let defaults: Vec<Command> = table
            .iter()
            .filter(|c| implemented(&c.name))
            .cloned()
            .collect();
        if let Some(text) = overrides {
            for (name, display, keys) in parse_overrides(text) {
                match table.iter_mut().find(|c| c.name == name) {
                    Some(c) => c.keys = keys,
                    None => table.push(Command {
                        name,
                        display,
                        text: None,
                        keys,
                    }),
                }
            }
        }
        let alias = |name: &str| {
            aliases
                .iter()
                .find(|(from, _)| from.eq_ignore_ascii_case(name))
                .map(|(_, to)| to.to_ascii_lowercase())
        };
        let mut map = Self {
            wheel: parse_wheel(commands),
            defaults,
            commands: table
                .iter()
                .filter(|c| implemented(&c.name))
                .cloned()
                .collect(),
            ..Self::default()
        };
        let mut moved: Vec<Chord> = Vec::new();
        for c in &table {
            let name = alias(&c.name).unwrap_or_else(|| c.name.clone());
            if let Some((axis, sign, fast)) = free_axis(&name) {
                map.free
                    .extend(c.keys.iter().map(|&b| (axis, sign, fast, b)));
                continue;
            }
            if let Some((yaw, pitch, speed)) = optic_axis(&name) {
                map.optic
                    .extend(c.keys.iter().map(|&b| (yaw, pitch, speed, b)));
                continue;
            }
            let Some(resolved) = command_resolved(&name) else {
                continue;
            };
            if let Resolved::Key(k) = resolved
                && !c.keys.iter().any(|b| b.chord == k && b.mouse.is_none())
            {
                moved.push(k);
            }
            for &b in &c.keys {
                // The set's own commands win over OpenSH's on the same chord, and over
                // the officers' root menus (the packs give them chords of other commands).
                let own = matches!(
                    resolved,
                    Resolved::Op(KeyOp::Report(_) | KeyOp::OfficerMenu(_))
                );
                match b.mouse {
                    Some(m) => {
                        let old = map.mouse_bound.get(&(b.chord, m));
                        if !(own && old.is_some()) {
                            let r = merge(old, &resolved);
                            map.mouse_bound.insert((b.chord, m), r);
                        }
                    }
                    None => {
                        let old = map.bound.get(&b.chord);
                        if !(own && old.is_some()) {
                            let r = merge(old, &resolved);
                            map.bound.insert(b.chord, r);
                        }
                    }
                }
            }
        }
        for c in moved {
            map.bound.entry(c).or_insert(Resolved::Drop);
        }
        // Enter and Space also serve the screens: a set that moved or replaced their
        // command leaves them to an open screen first.
        for code in ALWAYS_PASS {
            let c = chord(code, false, false);
            if let Some(r) = map.bound.get(&c).cloned()
                && r != Resolved::Key(c)
            {
                map.bound.insert(c, Resolved::Screen(c, Box::new(r)));
            }
        }
        map
    }

    /// The table of a data set's keyboard file (`lang`'s, else English), the data
    /// profile's aliases and the user's override file in the folder of the settings file.
    pub fn load(
        vfs: &opensh_vfs::Vfs,
        lang: &str,
        aliases: &PackKeys,
        settings_file: Option<&Path>,
    ) -> Self {
        let read = |l: &str| vfs.read(&format!("data/Cfg/Commands_{l}.cfg")).ok();
        let lang = lang.to_ascii_lowercase();
        let bytes = match read(&lang) {
            Some(b) => b,
            None => {
                if lang != "en" {
                    tracing::info!("no keyboard file for language {lang}; the English one");
                }
                match read("en") {
                    Some(b) => b,
                    None => {
                        tracing::warn!("no keyboard command file; the default keys");
                        return Self::default();
                    }
                }
            }
        };
        let text = opensh_formats::text::decode_cp1252(&bytes);
        let overrides = overrides_path(settings_file)
            .and_then(|p| std::fs::read(p).ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned());
        let map = Self::build_with(&text, aliases, overrides.as_deref());
        tracing::info!("key table: {} keys bound", map.bound.len());
        map
    }

    /// What a pressed chord does; `captured`: the mouse is captured (the data's `m` / `n`
    /// key flags).
    pub fn resolve(&self, code: K, shift: bool, ctrl: bool, captured: bool) -> Resolved {
        let c = chord(code, shift, ctrl);
        if let Some(r) = self.mouse_bound.get(&(c, captured)) {
            return r.clone();
        }
        match self.bound.get(&c) {
            Some(r) => r.clone(),
            None => Resolved::Key(c),
        }
    }

    /// Whether a key moves the free camera with these modifiers (the data's movement
    /// commands; without a table the stock defaults).
    pub fn free_camera_key(&self, code: K, shift: bool, ctrl: bool, captured: bool) -> bool {
        if self.free.is_empty() {
            return crate::game_hud::is_free_camera_key(code);
        }
        self.free.iter().any(|(_, _, _, b)| {
            b.chord == chord(code, shift, ctrl) && b.mouse.is_none_or(|m| m == captured)
        })
    }

    /// The free camera's movement from the keys held: each held key with the modifiers
    /// held matches the data's movement commands (`_fast` ones move five times as fast);
    /// without a table the stock defaults.
    pub fn free_move(
        &self,
        held: &std::collections::HashSet<K>,
        shift: bool,
        ctrl: bool,
        captured: bool,
    ) -> crate::view::FreeMove {
        if self.free.is_empty() {
            return crate::game_hud::free_camera_move(held, shift, ctrl);
        }
        let mut m = crate::view::FreeMove {
            forward: 0.0,
            strafe: 0.0,
            rise: 0.0,
            turn: 0.0,
            tilt: 0.0,
            speed: 1.0,
        };
        let mut seen: Vec<(Axis, f64)> = Vec::new();
        for &(axis, sign, fast, b) in &self.free {
            let on = held.contains(&b.chord.code)
                && b.chord.shift == shift
                && b.chord.ctrl == ctrl
                && b.mouse.is_none_or(|x| x == captured);
            if !on || seen.contains(&(axis, sign)) {
                continue;
            }
            seen.push((axis, sign));
            let v = match axis {
                Axis::Forward => &mut m.forward,
                Axis::Strafe => &mut m.strafe,
                Axis::Rise => &mut m.rise,
                Axis::Turn => &mut m.turn,
                Axis::Tilt => &mut m.tilt,
            };
            *v += sign;
            if fast {
                m.speed = 5.0;
            }
        }
        m
    }

    /// Whether a key turns the view at an optic with these modifiers (the data's `To_*`
    /// commands; without them in the table the arrows, plain, Shift and Ctrl).
    pub fn optic_key(&self, code: K, shift: bool, ctrl: bool) -> bool {
        if self.optic.is_empty() {
            return default_optic(code, shift, ctrl).is_some();
        }
        self.optic
            .iter()
            .any(|(_, _, _, b)| b.chord == chord(code, shift, ctrl) && b.mouse.is_none())
    }

    /// The optic's turn from the keys held with the modifiers held: yaw and pitch
    /// (+ right, + up) as multiples of [`OPTIC_TURN_RATE`].
    pub fn optic_turn(
        &self,
        held: &std::collections::HashSet<K>,
        shift: bool,
        ctrl: bool,
    ) -> (f64, f64) {
        let mut seen: Vec<(i8, i8)> = Vec::new();
        let (mut yaw, mut pitch) = (0.0, 0.0);
        let mut add = |y: f64, p: f64, speed: f64| {
            let key = (y as i8, p as i8);
            if !seen.contains(&key) {
                seen.push(key);
                yaw += y * speed;
                pitch += p * speed;
            }
        };
        if self.optic.is_empty() {
            for &code in held {
                if let Some((y, p, s)) = default_optic(code, shift, ctrl) {
                    add(y, p, s);
                }
            }
        } else {
            for &(y, p, s, b) in &self.optic {
                let on = held.contains(&b.chord.code)
                    && b.chord.shift == shift
                    && b.chord.ctrl == ctrl
                    && b.mouse.is_none();
                if on {
                    add(y, p, s);
                }
            }
        }
        (yaw, pitch)
    }

    /// The commands OpenSH implements with their keys now (overrides included).
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// The rows of the options' controls page: every command OpenSH implements, its keys
    /// now and the data set's.
    pub fn rows(&self) -> Vec<opensh_ui::screens::controls::KeyRow> {
        let names = |keys: &[Binding]| keys.iter().map(|&b| binding_name(b)).collect();
        self.commands
            .iter()
            .map(|c| opensh_ui::screens::controls::KeyRow {
                command: c.display.clone(),
                text: c.text,
                keys: names(&c.keys),
                defaults: self
                    .defaults
                    .iter()
                    .find(|d| d.name == c.name)
                    .map_or_else(Vec::new, |d| names(&d.keys)),
            })
            .collect()
    }

    /// The same commands with the data set's own keys.
    pub fn defaults(&self) -> &[Command] {
        &self.defaults
    }

    /// Whether the data binds command `name` (any case) to the mouse wheel with these
    /// modifiers (OAE's `Radar_rotate`, `Sonar_rotate`, `Cam_wheel_zoom`).
    pub fn wheel_bound(&self, name: &str, shift: bool, ctrl: bool) -> bool {
        self.wheel
            .iter()
            .any(|(n, s, c)| n.eq_ignore_ascii_case(name) && *s == shift && *c == ctrl)
    }

    /// Chords the table claims (for tests).
    pub fn len(&self) -> usize {
        self.bound.len() + self.mouse_bound.len()
    }

    /// Whether nothing is bound.
    pub fn is_empty(&self) -> bool {
        self.bound.is_empty() && self.mouse_bound.is_empty()
    }
}

/// The stock arrows' optic turn without a table (`To_*`: plain, Shift fast, Ctrl slow).
fn default_optic(code: K, shift: bool, ctrl: bool) -> Option<(f64, f64, f64)> {
    let (yaw, pitch) = match code {
        K::ArrowLeft => (-1.0, 0.0),
        K::ArrowRight => (1.0, 0.0),
        K::ArrowUp => (0.0, 1.0),
        K::ArrowDown => (0.0, -1.0),
        _ => return None,
    };
    let speed = match (shift, ctrl) {
        (false, false) => 1.0,
        (true, false) => OPTIC_FAST,
        (false, true) => OPTIC_SLOW,
        (true, true) => return None,
    };
    Some((yaw, pitch, speed))
}

/// A second command on a chord: a key and orders both happen (the packs' R opens the
/// radar page and starts a sweep); otherwise the later command wins.
fn merge(old: Option<&Resolved>, new: &Resolved) -> Resolved {
    match (old, new) {
        (Some(Resolved::Key(k)), Resolved::Orders(o))
        | (Some(Resolved::Orders(o)), Resolved::Key(k)) => Resolved::Then(o.clone(), *k),
        _ => new.clone(),
    }
}

/// The written name of one of OpenSH's own commands (`Report_fuel_level`).
fn own_display(name: &str) -> String {
    let mut out = name.to_string();
    if let Some(f) = out.get_mut(0..1) {
        f.make_ascii_uppercase();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SET: &str = "[Cmd1]\nName=Fire_torpedo\nKey0=0x0D,c,\"Ctl+Enter\"\n\
[Cmd2]\nName=Radar_turn_off\nKey0=0x52,Cc,\"x\"\n[Cmd3]\nName=Dive\nKey0=0x44,C,\"D\"\n\
[Cmd4]\nName=Surface\nKey0=0x44,C,\"D\"\n[Cmd5]\nName=Unknown_thing\nKey0=0x51,,\"Q\"\n";

    #[test]
    fn the_sets_keys_apply_and_overrides_win() {
        let m = KeyMap::build(SET, None);
        assert_eq!(
            m.resolve(K::Enter, false, true, false),
            Resolved::Key(chord(K::Enter, false, false))
        );
        // Enter stays usable for screens but no longer fires; Q (unknown command) passes.
        assert_eq!(
            m.resolve(K::Enter, false, false, false),
            Resolved::Screen(chord(K::Enter, false, false), Box::new(Resolved::Drop))
        );
        assert_eq!(
            m.resolve(K::KeyQ, false, false, false),
            Resolved::Key(chord(K::KeyQ, false, false))
        );
        assert_eq!(
            m.resolve(K::KeyR, false, true, false),
            Resolved::Orders(vec![Action::Radar(Some(false))])
        );
        let o = KeyMap::build(SET, Some("dive=Shift+F5, k ; remap\n"));
        assert_eq!(
            o.resolve(K::F5, true, false, false),
            Resolved::Key(chord(K::KeyD, false, false))
        );
        // The set's own Surface binding on D wins over the moved Dive.
        assert_eq!(
            o.resolve(K::KeyD, false, false, false),
            Resolved::Key(chord(K::KeyS, false, false))
        );
    }

    #[test]
    fn supply_report_keys_ask_the_chief() {
        let m = KeyMap::build(SET, None);
        assert_eq!(
            m.resolve(K::KeyF, true, true, false),
            Resolved::Op(KeyOp::Report(SupplyReport::Fuel))
        );
        assert_eq!(
            m.resolve(K::KeyO, true, true, false),
            Resolved::Op(KeyOp::Report(SupplyReport::Oxygen))
        );
        assert_eq!(
            m.resolve(K::KeyA, true, true, false),
            Resolved::Op(KeyOp::Report(SupplyReport::CompressedAir))
        );
        // Plain F stays the set's (or the handler's) key.
        assert_eq!(
            m.resolve(K::KeyF, false, false, false),
            Resolved::Key(chord(K::KeyF, false, false))
        );
        // The user's file moves one.
        let o = KeyMap::build(SET, Some("Report_fuel_level=F7\n"));
        assert_eq!(
            o.resolve(K::F7, false, false, false),
            Resolved::Op(KeyOp::Report(SupplyReport::Fuel))
        );
        assert_eq!(
            o.resolve(K::KeyF, true, true, false),
            Resolved::Key(chord(K::KeyF, true, true))
        );
    }

    const FREE: &str = "[Cmd96]\nName=Strafe_left\nKey0=0x25,Rc,\"\"\nKey1=0x25,Rm,\"\"\n\
[Cmd104]\nName=Rot_left\nKey0=0x25,Rn,\"\"\n[Cmd93]\nName=Move_forward_fast\nKey0=0x26,Rs,\"\"\n\
[Cmd5]\nName=Radar_view\nKey0=0x52,C,\"R\"\n[Cmd6]\nName=Radar_one_sweep\nKey0=0x52,C,\"R\"\n\
[Cmd7]\nName=Time_compr_normal\nKey0=0x0D,,\"Enter\"\n[Cmd8]\nName=Watch_officer\nKey0=0x55,sC,\"x\"\n";

    #[test]
    fn free_camera_and_mouse_flags_follow_the_table() {
        let m = KeyMap::build(FREE, None);
        let held: std::collections::HashSet<K> = [K::ArrowLeft].into();
        // Not captured: Left turns; captured: it strafes; Ctrl: strafes.
        assert_eq!(m.free_move(&held, false, false, false).turn, -1.0);
        let c = m.free_move(&held, false, false, true);
        assert_eq!((c.turn, c.strafe), (0.0, -1.0));
        assert_eq!(m.free_move(&held, false, true, false).strafe, -1.0);
        let up: std::collections::HashSet<K> = [K::ArrowUp].into();
        let f = m.free_move(&up, true, false, false);
        assert_eq!((f.forward, f.speed), (1.0, 5.0));
        assert!(m.free_camera_key(K::ArrowLeft, false, false, false));
        assert!(!m.free_camera_key(K::ArrowUp, false, false, false));
    }

    #[test]
    fn pack_keys_merge_and_alias() {
        let pack = PackKeys {
            aliases: vec![("Watch_officer".to_string(), "Rise_UZO".to_string())],
            fixed: vec![
                (
                    "Toggle_minimum_compression".to_string(),
                    parse_binding("Shift+N").unwrap(),
                ),
                (
                    "Request_New_grid".to_string(),
                    parse_binding("Shift+M").unwrap(),
                ),
            ],
        };
        let m = KeyMap::build_with(FREE, &pack, None);
        // The pack's fixed keys.
        assert_eq!(
            m.resolve(K::KeyN, true, false, false),
            Resolved::Op(KeyOp::MinimumCompression)
        );
        assert_eq!(
            m.resolve(K::KeyM, true, false, false),
            Resolved::Op(KeyOp::NewGrid)
        );
        assert!(
            m.rows()
                .iter()
                .any(|r| r.command == "Toggle_minimum_compression")
        );
        // R: the radar page and a sweep.
        assert_eq!(
            m.resolve(K::KeyR, false, false, false),
            Resolved::Then(
                vec![Action::Radar(Some(true))],
                chord(K::KeyR, false, false)
            )
        );
        // Enter: screens first, else time compression back to x1.
        assert_eq!(
            m.resolve(K::Enter, false, false, false),
            Resolved::Screen(
                chord(K::Enter, false, false),
                Box::new(Resolved::Op(KeyOp::CompressionNormal))
            )
        );
        assert_eq!(
            m.resolve(K::KeyU, true, false, false),
            Resolved::Key(chord(K::KeyU, false, false))
        );
    }

    #[test]
    fn overrides_round_trip() {
        for text in [
            "Ctrl+Shift+F5",
            "Mouse+Left",
            "NoMouse+Numpad4",
            "Comma",
            "A",
            "7",
        ] {
            let b = parse_binding(text).unwrap();
            assert_eq!(binding_name(b), text);
        }
        let old = "; mine\nDive=K\nSurface=F6\n";
        let k = vec![parse_binding("Shift+F5").unwrap()];
        let out = write_overrides(
            old,
            &[
                ("Dive".into(), Some(k)),
                ("Surface".into(), None),
                ("Crash_dive".into(), Some(vec![])),
            ],
        );
        assert_eq!(out, "; mine\nDive=Shift+F5\nCrash_dive=\n");
        let m = KeyMap::build(SET, Some(&out));
        assert_eq!(
            m.resolve(K::F5, true, false, false),
            Resolved::Key(chord(K::KeyD, false, false))
        );
    }

    #[test]
    fn the_arrows_turn_the_optics() {
        let set = "[Cmd80]\nName=To_left\nKey0=0x25,R,\"\"\n[Cmd81]\nName=To_left_fast\nKey0=0x25,Rs,\"\"\n\
[Cmd82]\nName=To_left_slow\nKey0=0x25,Rc,\"\"\n[Cmd86]\nName=To_up\nKey0=0x26,R,\"\"\n";
        let m = KeyMap::build(set, None);
        let held: std::collections::HashSet<K> = [K::ArrowLeft, K::ArrowUp].into();
        assert_eq!(m.optic_turn(&held, false, false), (-1.0, 1.0));
        assert_eq!(m.optic_turn(&held, true, false), (-OPTIC_FAST, 0.0));
        assert_eq!(m.optic_turn(&held, false, true), (-OPTIC_SLOW, 0.0));
        assert!(m.optic_key(K::ArrowLeft, false, true));
        assert!(!m.optic_key(K::ArrowRight, false, false));
        assert!(implemented("to_right_slow"));
        // Without a table: the stock arrows.
        let none = KeyMap::default();
        let right: std::collections::HashSet<K> = [K::ArrowRight].into();
        assert_eq!(none.optic_turn(&right, true, false), (OPTIC_FAST, 0.0));
    }

    #[test]
    fn the_wheel_and_the_new_commands() {
        let set = "[Cmd1]\nName=Radar_rotate\nKey0=0x05,R,\"M.wheel\"\n\
[Cmd2]\nName=Change_hydrophone_volume\nKey0=0x05,Rs,\"shift+M.wheel\"\n\
[Cmd3]\nName=Propulsion_recharge\nKey0=0x45,Cs,\"SHIFT+E\"\n\
[Cmd4]\nName=Go_back_to_prev_cam\nKey0=0x60,,\"NumPad 0\"\n";
        let m = KeyMap::build(set, None);
        assert!(m.wheel_bound("Radar_rotate", false, false));
        assert!(!m.wheel_bound("radar_rotate", true, false));
        assert!(m.wheel_bound("change_hydrophone_volume", true, false));
        assert_eq!(
            m.resolve(K::KeyE, true, false, false),
            Resolved::Op(KeyOp::Propulsion(true))
        );
        assert_eq!(
            m.resolve(K::Numpad0, false, false, false),
            Resolved::Op(KeyOp::PreviousCamera)
        );
        // Plain E stays the blow (its own command elsewhere in the file).
        assert_eq!(
            m.resolve(K::KeyE, false, false, false),
            Resolved::Key(chord(K::KeyE, false, false))
        );
        assert_eq!(
            command_resolved("Focus_on_event_cam"),
            Some(Resolved::Key(chord(K::KeyV, false, false)))
        );
        assert!(implemented("report_nearest_visual_contact") && implemented("wp_identify_target"));
    }

    #[test]
    fn the_event_and_remote_camera_commands_resolve() {
        assert_eq!(
            command_resolved("Activate_event_cam"),
            Some(Resolved::Op(KeyOp::ActivateEventCam))
        );
        for c in ["Deactivate_event_cam", "Try_deactivate_event_cam"] {
            assert_eq!(
                command_resolved(c),
                Some(Resolved::Op(KeyOp::DeactivateEventCam))
            );
        }
        assert_eq!(
            command_resolved("Remote_camera"),
            Some(Resolved::Op(KeyOp::RemoteCamera))
        );
    }

    #[test]
    fn the_room_objects_commands_resolve() {
        assert_eq!(
            command_resolved("Radar_toggle_range"),
            Some(Resolved::Op(KeyOp::RadarRange))
        );
        assert_eq!(
            command_resolved("Interior_aft_camera"),
            Some(Resolved::Op(KeyOp::Camera(4)))
        );
        assert_eq!(
            command_resolved("Hydrophone_view"),
            Some(Resolved::Op(KeyOp::Camera(22)))
        );
        // The packs' `Radar_view` key stays the radar page.
        assert_eq!(
            command_resolved("Radar_view"),
            Some(Resolved::Key(chord(K::KeyR, false, false)))
        );
        assert_eq!(
            command_resolved("Sonar_ping"),
            Some(Resolved::Orders(vec![Action::SonarPing]))
        );
        assert!(implemented("radar_toggle_sweep_focus"));
        assert_eq!(
            command_resolved("Sonar_rotate_left"),
            Some(Resolved::Op(KeyOp::Hydrophone(HydrophoneTurn::Bearing(
                -crate::hydrophone::TURN_STEP_DEG
            ))))
        );
        assert_eq!(
            command_resolved("Toggle_hydrophone_view"),
            Some(Resolved::Key(chord(K::KeyH, false, false)))
        );
    }
}
