use super::*;
use opensh_sim::snapshot::PlayerView;
use opensh_sim::tdc::{Tdc, TdcView};
use opensh_sim::weapons::TubeView;
use opensh_sim::{Side, UnitKind};

/// Ship `id` of `side` at compass bearing `bearing` (degrees) and `range` (m) from the
/// boat, heading `heading` (degrees).
fn ship(
    id: u32,
    side: Side,
    category: ShipCategory,
    (bearing, range): (f64, f64),
    heading: f64,
) -> (UnitView, ContactView) {
    let b = bearing.to_radians();
    let unit = UnitView {
        id: UnitId(id),
        kind: UnitKind::Ship,
        side,
        category,
        alive: true,
        position: glam::DVec3::new(b.sin() * range, 0.0, -b.cos() * range),
        heading: heading.to_radians(),
        speed: 4.0,
        ..UnitView::default()
    };
    let contact = ContactView {
        target: UnitId(id),
        bearing: b,
        range,
    };
    (unit, contact)
}

/// The player's boat heading north, bow tube 0 or stern tube 1 chosen.
fn snapshot(ships: Vec<(UnitView, ContactView)>, tube: u8) -> Snapshot {
    let own = UnitView {
        id: UnitId(0),
        kind: UnitKind::Submarine,
        side: Side::Axis,
        alive: true,
        ..UnitView::default()
    };
    let (units, contacts): (Vec<_>, Vec<_>) = ships.into_iter().unzip();
    Snapshot {
        player: Some(PlayerView {
            id: UnitId(0),
            tdc: Some(TdcView {
                tdc: Tdc {
                    tube,
                    ..Tdc::default()
                },
                aob: 0.0,
                solution: None,
                torpedo_speed: None,
                salvo_presets: Default::default(),
            }),
            tubes: (0..2)
                .map(|i| TubeView {
                    index: i,
                    stern: i == 1,
                    ..TubeView::default()
                })
                .collect(),
            ..PlayerView::default()
        }),
        units: std::iter::once(own).chain(units).collect(),
        contacts,
        ..Snapshot::capture(&opensh_sim::SimState::new(0))
    }
}

#[test]
fn the_nearest_orders_take_the_enemy_of_the_kind_asked_for() {
    use ShipCategory::{Merchant, Submarine, Warship};
    use TargetOrder as O;
    let snap = snapshot(
        vec![
            ship(1, Side::Neutral, Merchant, (10.0, 800.0), 90.0),
            ship(2, Side::Allies, Submarine, (20.0, 900.0), 90.0),
            ship(3, Side::Allies, Warship, (30.0, 1500.0), 90.0),
            ship(4, Side::Allies, Merchant, (40.0, 3000.0), 90.0),
            ship(5, Side::Allies, Merchant, (50.0, 5000.0), 90.0),
        ],
        0,
    );
    let found = |o| torpedo_target(&snap, o, 2000.0);
    assert_eq!(found(O::NearestMerchant), Some(UnitId(4)));
    assert_eq!(found(O::NearestWarship), Some(UnitId(3)));
    assert_eq!(found(O::NearestShip), Some(UnitId(3)));
    assert_eq!(
        gun_target(&snap, O::NearestMerchant, 2000.0, &[]),
        Some(UnitId(4))
    );
    // Beyond 8 km there is none.
    let far = snapshot(
        vec![ship(1, Side::Allies, Merchant, (0.0, 8100.0), 90.0)],
        0,
    );
    assert_eq!(torpedo_target(&far, O::NearestShip, 2000.0), None);
}

#[test]
fn the_weapons_officer_recommends_the_smallest_gyro_angle() {
    use ShipCategory::Merchant;
    let ships = || {
        vec![
            ship(1, Side::Allies, Merchant, (60.0, 700.0), 60.0),
            ship(2, Side::Allies, Merchant, (5.0, 1800.0), 5.0),
            ship(3, Side::Allies, Merchant, (170.0, 1900.0), 170.0),
            ship(4, Side::Allies, Merchant, (0.0, 2500.0), 0.0),
        ]
    };
    let found =
        |tube, range| torpedo_target(&snapshot(ships(), tube), TargetOrder::Recommended, range);
    // Number 4 lies dead ahead, but beyond the data's range.
    assert_eq!(found(0, 2000.0), Some(UnitId(2)));
    assert_eq!(found(0, 5000.0), Some(UnitId(4)));
    // A stern tube takes the ship astern.
    assert_eq!(found(1, 2000.0), Some(UnitId(3)));
}

#[test]
fn the_watch_officer_recommends_the_ship_lying_beam_on_in_the_guns_arc() {
    use ShipCategory::Merchant;
    let snap = snapshot(
        vec![
            // Bows on; beam on; beam on but astern.
            ship(1, Side::Allies, Merchant, (10.0, 900.0), 190.0),
            ship(2, Side::Allies, Merchant, (40.0, 1700.0), 125.0),
            ship(3, Side::Allies, Merchant, (180.0, 1000.0), 90.0),
        ],
        0,
    );
    let mut deck = opensh_sim::guns::StationView {
        station: GunStation::Deck,
        guns: Vec::new(),
        manned: true,
        ready: true,
        mode: Default::default(),
        target: None,
        ammo: None,
        range: None,
        engage: None,
        aim: Default::default(),
        air: Default::default(),
        rounds: Vec::new(),
        firing: false,
        clip: 0,
        loaded: 1.0,
        mounts: vec![opensh_sim::guns::MountPose {
            train: 0.0,
            elevation: 0.0,
            traverse: (210.0, 150.0),
            limits: (-5.0, 30.0),
            hand: false,
        }],
    };
    let found = |s: &StationView| {
        gun_target(
            &snap,
            TargetOrder::Recommended,
            2000.0,
            std::slice::from_ref(s),
        )
    };
    assert_eq!(found(&deck), Some(UnitId(2)));
    deck.mounts.clear();
    assert_eq!(found(&deck), None, "no gun bears");
}

#[test]
fn the_menu_entries_name_their_orders() {
    use TargetOrder as O;
    for (entry, order) in [
        ("wp target nearest merchant", Some(O::NearestMerchant)),
        ("wa target nearest warship", Some(O::NearestWarship)),
        ("target nearest ship", Some(O::NearestShip)),
        ("wa target recommended", Some(O::Recommended)),
        ("wp solution to target", None),
    ] {
        assert_eq!(O::parse(entry), order, "{entry}");
    }
}
