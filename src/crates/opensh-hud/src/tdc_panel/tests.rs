use super::*;
use glam::DVec2;
use opensh_render::overlay::OverlayCanvas;
use opensh_sim::tdc::Tdc;
use opensh_sim::weapons::TubeView;

fn snapshot(tdc: Option<TdcView>) -> Snapshot {
    Snapshot {
        player: Some(PlayerView {
            tdc,
            tubes: (0..5)
                .map(|i| TubeView {
                    index: i,
                    stern: i == 4,
                    loaded: Some("G7a".into()),
                    reload_seconds: 0.0,
                    ..TubeView::default()
                })
                .collect(),
            ..PlayerView::default()
        }),
        ..Snapshot::capture(&opensh_sim::SimState::new(0))
    }
}

fn view() -> TdcView {
    TdcView {
        tdc: Tdc::default(),
        aob: 0.0,
        solution: Some(Solution {
            course: 0.2,
            gyro: 0.2,
            run_distance: 1000.0,
            run_time: 50.0,
            hit: DVec2::ZERO,
            gyro_ok: true,
            range_ok: true,
        }),
        torpedo_speed: Some(20.0),
        salvo_presets: {
            use opensh_sim::weapons::SalvoPreset;
            let mut p = [SalvoPreset::default(); opensh_sim::tdc::SALVO_PRESETS];
            p[0] = SalvoPreset::new(&[0, 2, 1, 3]);
            p[1] = SalvoPreset::new(&[0, 3]);
            p
        },
    }
}

#[test]
fn the_salvo_knob_sets_a_preset_and_salvo_mode() {
    let snap = snapshot(Some(view()));
    let ctx = AttackContext {
        snap: &snap,
        view_bearing: 0.0,
        pick: TargetPick::Crosshair(None),
    };
    let mut fire = FireControl::default();
    let mut ui = AttackUi::default();
    // The switch: the simulation picks the first preset when no salvo tubes are set.
    let out = ui.apply(AttackAction::Salvo(true), &ctx, &mut fire);
    assert_eq!(out.commands, [Command::Tdc(TdcCommand::Salvo(true))]);
    // The knob's second position: tubes I and IV.
    let out = ui.apply(AttackAction::SalvoPreset(2), &ctx, &mut fire);
    assert_eq!(
        out.commands,
        [
            Command::Tdc(TdcCommand::SalvoTubes(0b1001)),
            Command::Tdc(TdcCommand::Salvo(true)),
        ]
    );
    // No preset there (or position 0): nothing.
    assert!(
        ui.apply(AttackAction::SalvoPreset(3), &ctx, &mut fire)
            .commands
            .is_empty()
    );
    assert!(
        ui.apply(AttackAction::SalvoPreset(0), &ctx, &mut fire)
            .commands
            .is_empty()
    );
    let mut v = view();
    v.tdc.salvo_tubes = 0b1001;
    assert_eq!(v.salvo_preset(), Some(2));
    v.tdc.salvo_tubes = 0b0110;
    assert_eq!(v.salvo_preset(), None);
}

#[test]
fn a_door_order_works_every_tube_of_the_salvo() {
    use opensh_sim::weapons::WeaponsCommand;
    let doors = |out: &AttackOutcome| -> Vec<(u8, bool)> {
        out.commands
            .iter()
            .filter_map(|c| match c {
                Command::Weapons(WeaponsCommand::TubeDoor { tube, open }) => Some((*tube, *open)),
                _ => None,
            })
            .collect()
    };
    let mut v = view();
    v.tdc.tube = 2;
    // One tube: the selected one.
    let snap = snapshot(Some(v));
    let ctx = AttackContext {
        snap: &snap,
        view_bearing: 0.0,
        pick: TargetPick::Crosshair(None),
    };
    let mut fire = FireControl::default();
    let out = ids_ui().apply(AttackAction::TubeDoor(true), &ctx, &mut fire);
    assert_eq!(doors(&out), [(2, true)]);
    assert_eq!(out.message.as_deref(), Some("WE: #4528"));
    // The 4-tube salvo I–IV: all four at once, a line each in tube order.
    v.tdc.salvo = true;
    v.tdc.salvo_tubes = 0b1111;
    let snap = snapshot(Some(v));
    let ctx = AttackContext { snap: &snap, ..ctx };
    let out = ids_ui().apply(AttackAction::TubeDoor(true), &ctx, &mut fire);
    assert_eq!(doors(&out), [(0, true), (1, true), (2, true), (3, true)]);
    assert_eq!(out.message.as_deref(), Some("WE: #4528"));
    assert_eq!(out.more, ["WE: #4528", "WE: #4528", "WE: #4528"]);
    let out = ids_ui().apply(AttackAction::TubeDoor(false), &ctx, &mut fire);
    assert_eq!(doors(&out).len(), 4);
    assert_eq!(out.message.as_deref(), Some("WE: #4529"));
    // Below the launch depth: the orders go (the simulation refuses and reports), no
    // "Opening" lines.
    let mut deep = snap.clone();
    let p = deep.player.as_mut().unwrap();
    p.depths.torpedo_launch = 20.0;
    p.keel_depth = 21.0;
    let ctx = AttackContext { snap: &deep, ..ctx };
    let out = ids_ui().apply(AttackAction::TubeDoor(true), &ctx, &mut fire);
    assert_eq!(doors(&out).len(), 4);
    assert!(out.message.is_none() && out.more.is_empty());
}

#[test]
fn only_a_loaded_tube_opens() {
    // The observer, 2026-12-13: an empty or reloading tube's door stays shut; the weapons
    // officer says why (the data's texts).
    let mut v = view();
    v.tdc.salvo = true;
    v.tdc.salvo_tubes = 0b0111;
    let mut snap = snapshot(Some(v));
    let tubes = &mut snap.player.as_mut().unwrap().tubes;
    tubes[0].loaded = None;
    tubes[1].loaded = None;
    tubes[1].reload_seconds = 80.0;
    let ctx = AttackContext {
        snap: &snap,
        view_bearing: 0.0,
        pick: TargetPick::Crosshair(None),
    };
    let mut fire = FireControl::default();
    let mut ui = AttackUi {
        messages: opensh_gamesound::messages::Messages::showing_ids(),
        ..AttackUi::default()
    };
    let out = ui.apply(AttackAction::TubeDoor(true), &ctx, &mut fire);
    let orders: Vec<_> = out
        .commands
        .iter()
        .filter(|c| matches!(c, Command::Weapons(_)))
        .collect();
    assert_eq!(orders.len(), 1, "only tube 3 is ordered open");
    assert_eq!(out.message.as_deref(), Some("WE: #648"));
    assert_eq!(out.more, ["WE: #649", "WE: #4528"]);
}

#[test]
fn send_puts_bearing_then_notepad_data() {
    let snap = snapshot(Some(view()));
    let mut ui = AttackUi::default();
    let mut fire = FireControl::default();
    let ctx = AttackContext {
        snap: &snap,
        view_bearing: 1.0,
        pick: TargetPick::Crosshair(None),
    };
    ui.apply(AttackAction::SetRange(1200.0), &ctx, &mut fire);
    ui.apply(AttackAction::SetAob(-0.5), &ctx, &mut fire);
    ui.apply(AttackAction::StepAob(0.1), &ctx, &mut fire);
    let out = ui.apply(AttackAction::Send, &ctx, &mut fire);
    assert_eq!(
        out.commands,
        vec![
            Command::Tdc(TdcCommand::Bearing(1.0)),
            Command::Tdc(TdcCommand::Range(1200.0)),
            Command::Tdc(TdcCommand::AngleOnBow(-0.6)),
        ]
    );
    let out = ui.apply(AttackAction::Lock, &ctx, &mut fire);
    assert!(
        out.commands.is_empty() && out.message.is_some(),
        "no contacts"
    );
    let out = ui.apply(AttackAction::Stadimeter(Some(0.01)), &ctx, &mut fire);
    assert!(out.message.unwrap().contains("Identify"));
    ui.apply(AttackAction::SetMast(20.0), &ctx, &mut fire);
    ui.apply(AttackAction::Stadimeter(Some(0.01)), &ctx, &mut fire);
    assert!((ui.notepad.range.unwrap() - 20.0 / 0.01f64.tan()).abs() < 1e-9);
}

#[test]
fn clock_derives_speed_and_course() {
    let fix = |time, east: f64| Sighting {
        time,
        bearing: std::f64::consts::FRAC_PI_2,
        range: east,
        own: DVec2::ZERO,
    };
    let (v, c) = notepad::track_from_fixes(&fix(0.0, 100.0), &fix(10.0, 40.0), 5.0).unwrap();
    assert!((v - 6.0).abs() < 1e-9);
    assert!((c.to_degrees() - 270.0).abs() < 1e-9);
}

#[test]
fn tube_rows_share_and_fan() {
    let mut t = view();
    let snap = snapshot(Some(t));
    let p = snap.player.as_ref().unwrap();
    let fire = FireControl::default();
    let rows = tube_rows(
        p,
        &t,
        &fire,
        &opensh_gamesound::messages::Messages::default(),
    );
    assert_eq!(rows.len(), 5);
    assert!(rows[0].2 && rows[1].2, "{rows:?}");
    assert!(rows[4].1.contains("select"), "stern tube: {}", rows[4].1);
    t.tdc.salvo = true;
    t.tdc.salvo_tubes = 0b11;
    t.tdc.spread = 0.1;
    let rows = tube_rows(
        p,
        &t,
        &fire,
        &opensh_gamesound::messages::Messages::default(),
    );
    assert!(rows[0].1.contains("+8.6"), "{}", rows[0].1);
    assert!(rows[1].1.contains("+14.3"), "{}", rows[1].1);
    let mut c = OverlayCanvas::new(600, 700);
    let ui = AttackUi::default();
    let buttons = draw_panel(
        &mut c,
        &PanelInput {
            snap: &snap,
            attack: &ui,
            fire: &fire,
        },
        600,
        0,
        1,
    );
    assert!(buttons.iter().any(|b| b.action == AttackAction::Fire));
    let fire_button = buttons
        .iter()
        .find(|b| b.action == AttackAction::Fire)
        .unwrap();
    assert_eq!(
        hit(
            &buttons,
            f64::from(fire_button.x + 2),
            f64::from(fire_button.y + 2)
        ),
        Some(AttackAction::Fire)
    );
}

/// The notepad with a running speed clock and the TDC panel's selection come back from a
/// save; a save from before them loads with the clock stopped and the panel as it was.
#[test]
fn notepad_clock_and_selection_round_trip() {
    use crate::controls::FireControl;
    let pad = Notepad {
        ship: Some(3),
        range: Some(1800.0),
        clock: Some(notepad::Fix {
            time: 125.5,
            bearing: 0.7,
            range: 1800.0,
            own: DVec2::new(10.0, -4.0),
        }),
        ..Notepad::default()
    };
    let fire = FireControl {
        tube: 2,
        depth: 4.5,
        speed: 1,
    };
    let mut s = opensh_save::DocSection::new(crate::saves::NOTEPAD_SECTION);
    crate::saves::save_notepad(&pad, &fire, &mut s);
    let (mut pad2, mut fire2) = (Notepad::default(), FireControl::default());
    crate::saves::load_notepad(&mut pad2, &mut fire2, &s).unwrap();
    assert_eq!(pad2, pad);
    assert!(pad2.clock_running());
    assert_eq!(fire2, fire);
    // An older save: only the figures.
    let mut old = opensh_save::DocSection::new(crate::saves::NOTEPAD_SECTION);
    opensh_save::Persist::save(&pad, &mut old, "notepad");
    let clock: Vec<String> = old
        .entries()
        .map(|(k, _)| k.to_string())
        .filter(|k| k.starts_with("notepad.clock"))
        .collect();
    assert!(!clock.is_empty());
    for k in clock {
        old.remove(&k);
    }
    let (mut pad3, mut fire3) = (Notepad::default(), fire);
    crate::saves::load_notepad(&mut pad3, &mut fire3, &old).unwrap();
    assert_eq!(pad3.range, pad.range);
    assert!(!pad3.clock_running());
    assert_eq!(fire3, fire);
}

#[test]
fn the_weapons_officer_identifies_the_locked_target() {
    use crate::recognition_ui::{RecognitionBook, ShipPage};
    use opensh_sim::snapshot::UnitView;
    let page = |class: &str, mast: f64| ShipPage {
        class: class.into(),
        merchant: true,
        length: 100.0,
        beam: 14.0,
        draught: 6.0,
        mast,
        mast_estimated: false,
        tonnage: 5000.0,
        max_speed: 5.0,
        silhouette: String::new(),
        source: String::new(),
    };
    let mut snap = snapshot(Some(view()));
    snap.units = vec![UnitView {
        id: UnitId(0),
        class: "NKSA".into(),
        ..UnitView::default()
    }];
    snap.contacts = vec![opensh_sim::sensors::ContactView {
        target: UnitId(0),
        bearing: 0.0,
        range: 2000.0,
    }];
    // The view looks away from it: nothing under the crosshair.
    let ctx = AttackContext {
        snap: &snap,
        view_bearing: 3.0,
        pick: TargetPick::Crosshair(Some(0.1)),
    };
    let mut fire = FireControl::default();
    let mut ui = AttackUi::new(
        RecognitionBook::from_pages(vec![page("NBB", 30.0), page("NKSA", 22.0)]),
        Default::default(),
    );
    let none = ui.apply(AttackAction::IdentifyTarget, &ctx, &mut fire);
    assert_eq!(none.message.as_deref(), Some("No target to identify"));
    ui.target = Some(UnitId(0));
    let out = ui.apply(AttackAction::IdentifyTarget, &ctx, &mut fire);
    assert!(out.message.unwrap().contains("NKSA"));
    assert!(ui.book.open && ui.book.page == 1);
    assert_eq!((ui.notepad.ship, ui.notepad.mast), (Some(1), Some(22.0)));
}

/// An attack UI whose message lines show their bare ids.
fn ids_ui() -> AttackUi {
    AttackUi {
        messages: opensh_gamesound::messages::Messages::showing_ids(),
        ..AttackUi::default()
    }
}

#[test]
fn the_lock_takes_a_ship_in_plain_sight_the_watch_has_not_reported() {
    use opensh_sim::sensors::ContactView;
    use opensh_sim::snapshot::UnitView;
    let mut snap = snapshot(Some(view()));
    snap.units = vec![UnitView::default()];
    // No contacts; the scope shows unit 0 at 8 km on bearing 0.5.
    let sighted = ContactView {
        target: UnitId(0),
        bearing: 0.5,
        range: 8000.0,
    };
    snap.player.as_mut().unwrap().sighted = vec![sighted];
    let ctx = AttackContext {
        snap: &snap,
        view_bearing: 0.51,
        pick: TargetPick::Crosshair(Some(0.1)),
    };
    let mut fire = FireControl::default();
    let mut ui = AttackUi::default();
    let out = ui.apply(AttackAction::Lock, &ctx, &mut fire);
    assert_eq!(
        out.commands,
        [Command::Tdc(TdcCommand::Lock(Some(UnitId(0))))]
    );
    assert_eq!(out.locked, Some(UnitId(0)));
    // Looking away: nothing under the crosshair.
    let away = AttackContext {
        view_bearing: 2.0,
        ..ctx
    };
    let out = AttackUi::default().apply(AttackAction::Lock, &away, &mut fire);
    assert!(out.commands.is_empty() && out.message.is_some());
}
