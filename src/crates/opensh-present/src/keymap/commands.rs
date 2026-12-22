//! What each command of the data does: the handler's key (the stock default), the orders
//! it gives or the game operation it asks for.

use winit::keyboard::KeyCode as K;

use super::movement::{free_axis, optic_axis};
use super::ops::{GunKey, HydrophoneTurn, KeyOp};
use super::{Chord, Resolved, chord};
use opensh_player::controls::Action;
use opensh_player::reports::SupplyReport;

/// The key table's commands OpenSH leaves without a function, with the reason
/// (`documentation/game/controls.md`, "The rest of the key table"; every other command of
/// every set's keyboard files is [`implemented`] or reaches an implemented one through the
/// profile's aliases).
pub const UNHANDLED: [(&str, &str); 2] = [
    (
        "fire_gun",
        "Space at a gun in the player's hand is OpenSH's Fire (`window/keys.rs`, the gun keys)",
    ),
    (
        "cam_wheel_zoom",
        "the wheel is OpenSH's zoom handling (`View::zoom_step`, `KeyMap::wheel_bound`)",
    ),
];

/// Whether OpenSH implements a command (the remapping page lists these).
pub fn implemented(name: &str) -> bool {
    canonical(name).is_some()
        || orders(name).is_some()
        || free_axis(name).is_some()
        || optic_axis(name).is_some()
        || op(name).is_some()
}

/// What command `name` (any case) does given without a key (a click on a room's object
/// that carries it, `opensh::room_pick`): the handler's chord, orders or a game operation.
pub fn command_resolved(name: &str) -> Option<Resolved> {
    let name = name.trim().to_ascii_lowercase();
    Some(match (canonical(&name), orders(&name), op(&name)) {
        (Some(k), _, _) => Resolved::Key(k),
        (None, Some(o), _) => Resolved::Orders(o),
        (None, None, Some(o)) => Resolved::Op(o),
        _ => return None,
    })
}

/// OpenSH's own commands: name, what they do and their default chord (Ctrl+Shift with a
/// letter no set binds with both modifiers).
pub(super) const OWN_COMMANDS: [(&str, SupplyReport, K); 3] = [
    ("report_fuel_level", SupplyReport::Fuel, K::KeyF),
    ("report_co2_level", SupplyReport::Oxygen, K::KeyO),
    (
        "report_compressed_air_level",
        SupplyReport::CompressedAir,
        K::KeyA,
    ),
];

/// OpenSH's own commands with no key until the player binds one (the controls page,
/// `keys.ini`): name and what they do. No set has a key, or a command, for saving.
pub(super) const UNBOUND_COMMANDS: [(&str, KeyOp); 2] = [
    ("quick_save", KeyOp::QuickSave),
    ("quick_load", KeyOp::QuickLoad),
];

/// The game operation of a command.
fn op(name: &str) -> Option<KeyOp> {
    use crate::station_eye::FlakSeat;
    use opensh_player::reports::SonarOrder;
    use opensh_player::reports::StatusReport;
    use opensh_ui::hud::Officer;
    if let Some((_, r, _)) = OWN_COMMANDS.iter().find(|(n, _, _)| *n == name) {
        return Some(KeyOp::Report(*r));
    }
    if let Some((_, o)) = UNBOUND_COMMANDS.iter().find(|(n, _)| *n == name) {
        return Some(*o);
    }
    Some(match name {
        // The observation periscope's own keys (stock Insert / Delete, flag `R`: held).
        "rise_obs_periscope" => KeyOp::ObsPeriscope(true),
        "lower_obs_periscope" => KeyOp::ObsPeriscope(false),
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
        "wp_target_nearest_merchant" => KeyOp::Officer(Officer::Weapons, "Target nearest merchant"),
        "wp_target_nearest_warship" => KeyOp::Officer(Officer::Weapons, "Target nearest warship"),
        "wp_target_nearest_ship" => KeyOp::Officer(Officer::Weapons, "Target nearest ship"),
        "wp_target_recommended" => KeyOp::Officer(Officer::Weapons, "Target recommended"),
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
        "replay_camera" => KeyOp::ReplayCamera,
        "museum_camera" => KeyOp::MuseumCamera,
        _ => return menu_op(name),
    })
}

/// The game operation of a command: the officers' menus, the dials' values, the cameras
/// and the hydrophone.
fn menu_op(name: &str) -> Option<KeyOp> {
    use opensh_ui::hud::Officer;
    Some(match name {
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
        // The multiplayer pages (no key in any set; outside a battle they do nothing).
        "net_final_page" => KeyOp::NetFinalPage,
        "net_spectator_page" => KeyOp::NetSpectatorPage,
        "radio_room_free_camera" => KeyOp::RoomFreeCamera(opensh_assets::interior::Room::Radio),
        "conning_tower_free_camera" => {
            KeyOp::RoomFreeCamera(opensh_assets::interior::Room::ConningTower)
        }
        // The navigator's destination: the chart's course tool, as his "Plot course"
        // (*ours*: the data names the command only).
        "choose_destination_point" => KeyOp::Officer(Officer::Navigator, "Plot course"),
        "sonar_rotate_left" => KeyOp::Hydrophone(HydrophoneTurn::Bearing(
            -opensh_player::controls::HYDROPHONE_TURN_STEP_DEG,
        )),
        "sonar_rotate_right" | "sonar_rotate" | "rotate_hydrophone" => KeyOp::Hydrophone(
            HydrophoneTurn::Bearing(opensh_player::controls::HYDROPHONE_TURN_STEP_DEG),
        ),
        "change_hydrophone_volume" => KeyOp::Hydrophone(HydrophoneTurn::Volume(
            opensh_player::controls::HYDROPHONE_VOLUME_STEP,
        )),
        _ => return opensh_player::view::eye_point_of_command(name).map(KeyOp::Camera),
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
        // `Watch_view` has no key; its page id (`0x34000000`) is the conning deck's, so it
        // shows the bridge (its own title 3725 and camera dummy are not read).
        "watch_view" => (K::F4, false, false),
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
        // The sound station (`opensh::hydrophone`).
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
    use opensh_player::attack::AttackAction;
    use opensh_player::guns::GunAction as G;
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
        "radar_rotate_left" => vec![Action::RadarTurn(-opensh_player::controls::RADAR_TURN_STEP)],
        "radar_rotate_right" => vec![Action::RadarTurn(opensh_player::controls::RADAR_TURN_STEP)],
        // OAE's wheel on the radar page (`KeyMap::wheel_bound`); given alone, one turn.
        "radar_rotate" => vec![Action::RadarTurn(opensh_player::controls::RADAR_TURN_STEP)],
        "sonar_ping" => vec![Action::SonarPing],
        _ => return fitting_and_attack_orders(name),
    })
}

/// Pack commands with no handler key: the fittings, the gun crews' orders and the TDC
/// and torpedo setters.
fn fitting_and_attack_orders(name: &str) -> Option<Vec<Action>> {
    use opensh_player::attack::{AttackAction, NoteField};
    use opensh_player::guns::GunAction as G;
    use opensh_sim::fittings::Fitting;
    let gun = |list: Vec<G>| list.into_iter().map(Action::Gun).collect();
    Some(match name {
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
        _ if opensh_player::guns::crew_order(name).is_some() => {
            gun(opensh_player::guns::crew_order(name).into_iter().collect())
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
