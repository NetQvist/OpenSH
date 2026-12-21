//! The game operations the table's commands ask for ([`KeyOp`]).

use opensh_player::reports::SupplyReport;

/// Game operations the table's commands ask for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyOp {
    /// The observation periscope up (`true`) or down while the key is held (the data's
    /// `Rise_obs_periscope` / `Lower_obs_periscope`, repeat flag `R`; stock Insert / Delete).
    ObsPeriscope(bool),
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
    /// `Report_nearest_…`, `Repeat_last_report`; `opensh::sonar_watch`).
    Sonar(opensh_player::reports::SonarOrder),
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
    /// `Rotate_hydrophone` command; `opensh::hydrophone`), or its volume knob by this much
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
    Status(opensh_player::reports::StatusReport),
    /// The weapons officer computes a solution for the target and sends it to the TDC,
    /// saying so (the data's `WP_Compute_solution`, string 1076; no key in any set).
    ComputeSolution,
    /// A gun command of the data's weapons officer section (no key in any set).
    Gun(GunKey),
    /// The sound station manned (`Some(true)`, the data's `Activate_hydrophone`), left
    /// (`Some(false)`, `Deactivate_hydrophone`) or either (`None`, `Toggle_hydrophone`): the
    /// player listening at the hydrophone (`opensh::hydrophone`; no key in any set).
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
    /// `Remote_camera`; no key in any set; `opensh::remote_cam`).
    RemoteCamera,
    /// In a replay played back (the data's `Replay_camera`, the `Replay` key context only;
    /// no key in any set): the ship camera on the next ship or boat in the water, the
    /// player's first (`opensh::replay::next_watched`). Nothing outside a playback.
    ReplayCamera,
    /// On the museum page (the data's `Museum_camera`, the `Museum` key context only; no key
    /// in any set): the museum's camera back to its framed three-quarter view with the
    /// turntable running (`opensh::modes::MuseumView::reset_camera`; *ours*: the data names
    /// the command only). Nothing elsewhere.
    MuseumCamera,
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
    /// The ship camera's horizon between level and rolling and pitching with the ridden ship
    /// (the data's `Cam_tight_toggle`; no key in any set).
    TightCamera,
    /// The console page opened or closed (the data's `Console`, Scroll Lock).
    Console,
    /// The mission's debriefing page over the paused game (the data's `Final_page`, the
    /// layout's `Page final`; no key in any set).
    FinalPage,
    /// A multiplayer battle's final page: Continue as an observer or Return to base (the
    /// data's `Net_Final_page`, the layout's `Page Net Final`; no key in any set; outside
    /// a battle nothing).
    NetFinalPage,
    /// A multiplayer battle's spectator page (the data's `Net_Spectator_page`; no key in
    /// any set). The layout's page has no items: the observer uses the ordinary views, so
    /// the command has nothing to open and does nothing.
    NetSpectatorPage,
    /// A room's free camera (the data's `Radio_room_free_camera`,
    /// `Conning_tower_free_camera`; no key in any set; Shift+F2's for the command room).
    RoomFreeCamera(opensh_assets::interior::Room),
    /// Save the running game to the quick save (OpenSH's `Quick_save`; no key until the
    /// player binds one: no set has a save key).
    QuickSave,
    /// Load the quick save (OpenSH's `Quick_load`; no key until the player binds one).
    QuickLoad,
}

impl KeyOp {
    /// The officer and the menu entry a keyed order stands for, where it is an officer's
    /// order (`opensh::officer_gate` refuses it as the menu's; [`KeyOp::Officer`] goes
    /// through the menu's path itself).
    pub fn officer_order(&self) -> Option<(opensh_ui::hud::Officer, &'static str)> {
        use opensh_player::reports::StatusReport;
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
