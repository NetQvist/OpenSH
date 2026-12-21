//! The key table's tests.

use super::*;
use opensh_player::reports::SupplyReport;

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
    // The ship camera takes the turn keys only: forward stays the telegraph's.
    assert!(m.ship_camera_key(K::ArrowLeft, false, false, false));
    assert!(!m.ship_camera_key(K::ArrowLeft, false, false, true));
    assert!(!m.ship_camera_key(K::ArrowUp, true, false, false));
    let none = KeyMap::default();
    assert!(none.ship_camera_key(K::ArrowRight, false, false, false));
    assert!(!none.ship_camera_key(K::ArrowUp, false, false, false));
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
fn the_net_page_commands_are_handled() {
    assert_eq!(
        command_resolved("Net_Final_page"),
        Some(Resolved::Op(KeyOp::NetFinalPage))
    );
    assert_eq!(
        command_resolved("Net_Spectator_page"),
        Some(Resolved::Op(KeyOp::NetSpectatorPage))
    );
    for n in ["net_final_page", "net_spectator_page"] {
        assert!(implemented(n), "{n}");
        assert!(!UNHANDLED.iter().any(|(u, _)| *u == n), "{n}");
    }
}

#[test]
fn the_museum_camera_command_is_handled() {
    assert_eq!(
        command_resolved("Museum_camera"),
        Some(Resolved::Op(KeyOp::MuseumCamera))
    );
    assert!(implemented("museum_camera"));
    assert!(!UNHANDLED.iter().any(|(u, _)| *u == "museum_camera"));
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
            -opensh_player::controls::HYDROPHONE_TURN_STEP_DEG
        ))))
    );
    assert_eq!(
        command_resolved("Toggle_hydrophone_view"),
        Some(Resolved::Key(chord(K::KeyH, false, false)))
    );
}

#[test]
fn free_camera_keys_move_it() {
    let held: std::collections::HashSet<K> = [K::ArrowUp, K::ArrowLeft, K::End].into();
    let m = free_camera_move(&held, true, false);
    assert_eq!((m.forward, m.turn, m.rise, m.speed), (1.0, -1.0, -1.0, 5.0));
    let m = free_camera_move(&[K::ArrowUp, K::ArrowDown].into(), false, true);
    assert_eq!((m.forward, m.speed), (0.0, 0.2));
    assert!(is_free_camera_key(K::ArrowLeft) && is_free_camera_key(K::Home));
    assert!(!is_free_camera_key(K::F12) && !is_free_camera_key(K::Enter));
}

#[test]
fn a_commands_key_names_follow_the_table_and_overrides() {
    let set = "[Cmd1]\nName=Help\nCtxt=1,5\nKey0=0x70,,\"F1\"\n";
    let m = KeyMap::build(set, None);
    assert_eq!(m.key_names("Help"), vec!["F1".to_string()]);
    assert!(m.key_names("nothing").is_empty());
    let o = KeyMap::build(set, Some("help=F8\n"));
    assert_eq!(o.key_names("help"), vec!["F8".to_string()]);
}

const OBS: &str = "[Cmd1]\nName=Rise_obs_periscope\nKey0=0x2D,R,\"Insert\"\n\
[Cmd2]\nName=Lower_obs_periscope\nKey0=0x2E,R,\"Delete\"\n\
[Cmd3]\nName=Watch_view\nGoBack=Conning_deck_camera\n\
[Cmd4]\nName=Conning_deck_camera\nKey0=0x73,,\"F4\"\nGoBack=Conning_tower_camera\n";

#[test]
fn insert_and_delete_are_the_observation_periscope_when_the_data_says_so() {
    let m = KeyMap::build(OBS, None);
    assert_eq!(
        m.resolve(K::Insert, false, false, false),
        Resolved::Op(KeyOp::ObsPeriscope(true))
    );
    assert_eq!(
        m.resolve(K::Delete, false, false, false),
        Resolved::Op(KeyOp::ObsPeriscope(false))
    );
    // A set with no binding leaves the keys to OpenSH's own (the handler).
    let none = KeyMap::build("[Cmd1]\nName=Dive\nKey0=0x44,C,\"D\"\n", None);
    assert_eq!(
        none.resolve(K::Insert, false, false, false),
        Resolved::Key(chord(K::Insert, false, false))
    );
    assert!(!UNHANDLED.iter().any(|(u, _)| u.contains("obs_periscope")));
}

#[test]
fn watch_view_shows_the_conning_deck_page_and_go_back_comes_from_the_data() {
    assert_eq!(
        command_resolved("Watch_view"),
        command_resolved("Conning_deck_camera")
    );
    let m = KeyMap::build(OBS, None);
    assert_eq!(m.go_back("Watch_View"), Some("conning_deck_camera"));
    assert_eq!(
        m.go_back("conning_deck_camera"),
        Some("conning_tower_camera")
    );
    assert_eq!(m.go_back("nothing"), None);
}

#[test]
fn quick_save_and_quick_load_have_no_key_until_bound() {
    // Listed on the controls page without a key; no chord reaches them.
    let m = KeyMap::build(SET, None);
    for name in ["Quick_save", "Quick_load"] {
        let row = m.rows().into_iter().find(|r| r.command == name);
        let row = row.unwrap_or_else(|| panic!("{name} listed"));
        assert!(row.keys.is_empty() && row.defaults.is_empty(), "{name}");
        assert!(m.key_names(name).is_empty());
    }
    for (code, shift, ctrl) in [
        (K::F5, false, false),
        (K::F9, false, false),
        (K::KeyS, false, true),
    ] {
        let r = m.resolve(code, shift, ctrl, false);
        assert!(
            !matches!(r, Resolved::Op(KeyOp::QuickSave | KeyOp::QuickLoad)),
            "{code:?}"
        );
    }
    // keys.ini binds them like any other command.
    let o = KeyMap::build(SET, Some("Quick_save=F5\nQuick_load=Shift+F9\n"));
    assert_eq!(
        o.resolve(K::F5, false, false, false),
        Resolved::Op(KeyOp::QuickSave)
    );
    assert_eq!(
        o.resolve(K::F9, true, false, false),
        Resolved::Op(KeyOp::QuickLoad)
    );
    assert_eq!(o.key_names("quick_save"), vec!["F5".to_string()]);
    assert_eq!(
        command_resolved("Quick_load"),
        Some(Resolved::Op(KeyOp::QuickLoad))
    );
}
