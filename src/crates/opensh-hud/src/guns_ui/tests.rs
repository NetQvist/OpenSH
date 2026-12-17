use super::*;
use opensh_sim::Tick;

fn station(manned: bool, mode: FireMode) -> StationView {
    StationView {
        station: GunStation::Deck,
        guns: vec!["88mm".into()],
        manned,
        ready: manned,
        mode,
        target: None,
        ammo: None,
        range: None,
        engage: None,
        aim: Default::default(),
        air: Default::default(),
        rounds: vec![
            (AmmoKind::ArmourPiercing, 120),
            (AmmoKind::HighExplosive, 0),
            (AmmoKind::AntiAircraft, 40),
        ],
        firing: false,
        clip: 1,
        loaded: 1.0,
        mounts: Vec::new(),
    }
}

#[test]
fn gun_page_shells_and_counts() {
    let mut s = station(true, FireMode::Hold);
    let view = crate::camera::TestView {
        mode: crate::camera::ViewMode::DeckGun,
        ..crate::camera::TestView::default()
    };
    let p = panel(Some(&s), &view);
    // AP chosen by default, AA aboard, HE and SS not.
    assert_eq!(p.shells, [2, 0, 1, 0]);
    assert_eq!((p.ready, p.stock), (1, 120));
    assert!(p.aim_mark && !p.sight);
    s.ammo = Some(AmmoKind::AntiAircraft);
    let p = panel(Some(&s), &view);
    assert_eq!(p.shells, [1, 0, 2, 0]);
    assert_eq!(p.stock, 40);
    assert_eq!(panel(None, &view).shells, [0; 4]);
    // An ordered kind with none aboard is not shown chosen.
    s.ammo = Some(AmmoKind::HighExplosive);
    assert_eq!(panel(Some(&s), &view).shells, [2, 0, 1, 0]);
    // The text line leaves the empty kind out.
    let line = station_line(&s, &Messages::default());
    assert!(
        line.contains("AP 120 / AA 40") && !line.contains("HE 0"),
        "{line}"
    );
}

fn snap() -> Snapshot {
    Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(0),
        units: Vec::new(),
        player: None,
        contacts: Vec::new(),
        depth_charges: Vec::new(),
        weather: None,
        sea_scale: Default::default(),
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
    }
}

#[test]
fn orders_toggle_and_cycle() {
    let s = [station(false, FireMode::Hold)];
    assert_eq!(
        command(GunAction::Man(GunStation::Deck, None), &s, &snap(), 0.0),
        Some(Command::Guns(GunCommand::Man {
            station: GunStation::Deck,
            manned: true
        }))
    );
    assert_eq!(
        command(GunAction::ToggleMode(GunStation::Deck), &s, &snap(), 0.0),
        Some(Command::Guns(GunCommand::Mode {
            station: GunStation::Deck,
            mode: FireMode::FireAtWill
        }))
    );
    assert_eq!(
        command(GunAction::NextAmmo(GunStation::Deck), &s, &snap(), 0.0),
        Some(Command::Guns(GunCommand::Ammo {
            station: GunStation::Deck,
            ammo: AmmoKind::ArmourPiercing
        }))
    );
    // No flak station, no target: nothing.
    assert_eq!(
        command(GunAction::ToggleMode(GunStation::Flak), &s, &snap(), 0.0),
        None
    );
    assert_eq!(
        command(GunAction::Target(GunStation::Deck), &s, &snap(), 0.0),
        None
    );
}

#[test]
fn officer_orders() {
    assert_eq!(
        officer_order("&Man the Deck Gun"),
        vec![GunAction::Man(GunStation::Deck, Some(true))]
    );
    assert_eq!(officer_order("Hold fire").len(), 2);
    assert!(officer_order("Crash dive").is_empty());
    assert_eq!(parse_ammo("HE"), Some(AmmoKind::HighExplosive));
    assert_eq!(parse_station("flak"), Some(GunStation::Flak));
    // The menus' prefixes pick the station.
    assert_eq!(
        officer_order("DGuns Fire at will"),
        vec![GunAction::Mode(GunStation::Deck, FireMode::FireAtWill)]
    );
    assert_eq!(
        officer_order("AAGuns Hold fire"),
        vec![GunAction::Mode(GunStation::Flak, FireMode::Hold)]
    );
}

#[test]
fn crew_orders_and_replies() {
    use opensh_gamesound::speech::{GunOrderLine, Report};
    assert_eq!(
        officer_order("&DGuns Medium range"),
        vec![GunAction::Engage(GunStation::Deck, Some(3000.0))]
    );
    assert_eq!(
        officer_order("AAGuns Short range"),
        vec![GunAction::Engage(GunStation::Flak, Some(500.0))]
    );
    assert_eq!(
        officer_order("DGuns Aim cmd deck"),
        vec![GunAction::Aim(GunStation::Deck, AimPoint::CommandDeck)]
    );
    assert_eq!(
        crew_order("aaguns_aim_bombers"),
        Some(GunAction::AirTargets(AirPriority::Bombers))
    );
    assert_eq!(
        officer_order("AAGuns Engage all aircrafts"),
        vec![GunAction::AirTargets(AirPriority::Any)]
    );
    assert_eq!(
        officer_order("AAGuns Closing targets"),
        vec![GunAction::AirTargets(AirPriority::Closing)]
    );
    let s = [station(true, FireMode::Hold)];
    let cmd = command(
        GunAction::Engage(GunStation::Deck, Some(8000.0)),
        &s,
        &snap(),
        0.0,
    )
    .expect("engage order");
    assert_eq!(
        reply(&cmd, &s),
        Some(Report::GunOrder(GunOrderLine::Range {
            deck: true,
            step: 2
        }))
    );
    assert_eq!(
        GunOrderLine::Range {
            deck: false,
            step: 0
        }
        .text(),
        1065
    );
    let aim = Command::Guns(GunCommand::Aim {
        station: GunStation::Deck,
        aim: AimPoint::Waterline,
    });
    assert_eq!(
        reply(&aim, &s),
        Some(Report::GunOrder(GunOrderLine::Aim(3)))
    );
    assert_eq!(GunOrderLine::Aim(3).text(), 1062);
}
