use super::*;
use opensh_sim::Tick;

fn ship(alive: bool, integrity: f64, loss: Option<LossMode>) -> UnitView {
    UnitView {
        id: UnitId(0),
        kind: UnitKind::Ship,
        alive,
        integrity,
        loss,
        length: 140.0,
        beam: 19.0,
        ..UnitView::default()
    }
}

fn build(t: &SinkTracker, units: &[UnitView], time: f64) -> ShipsBuffers {
    build_from(t, units, time, DVec3::ZERO)
}

fn build_from(t: &SinkTracker, units: &[UnitView], time: f64, origin: DVec3) -> ShipsBuffers {
    let poses: Vec<UnitPose> = units.iter().map(UnitPose::of).collect();
    let model = |_: &UnitView| {
        Some((
            HullShape::from_half_extents(Vec3::new(9.5, 10.0, 70.0)),
            SinkModel {
                break_z: 1.0,
                has_halves: true,
            },
        ))
    };
    t.build(&ShipsInput {
        time,
        units,
        poses: &poses,
        origin,
        wind: Vec3::ZERO,
        model: &model,
    })
}

#[test]
fn damaged_ships_and_losses_are_timed() {
    let mut t = SinkTracker::default();
    let intact = [ship(true, 1.0, None)];
    assert!(build(&t, &intact, 0.0).ships.is_empty());
    t.on_events(&[SimEvent {
        tick: Tick(200),
        kind: SimEventKind::Damaged {
            unit: UnitId(0),
            integrity: 0.4,
        },
    }]);
    let hit = [ship(true, 0.4, None)];
    let b = build(&t, &hit, 30.0);
    assert_eq!(b.ships.len(), 1);
    assert!((b.ships[0].damaged_for - 20.0).abs() < 1e-3);
    assert_eq!(b.ships[0].loss, None);
    let snap = Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(1000),
        units: vec![ship(false, 0.0, Some(LossMode::Break))],
        player: None,
        contacts: Vec::new(),
        depth_charges: Vec::new(),
        weather: None,
        sea_scale: Default::default(),
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
    };
    t.observe(&snap);
    let b = build(&t, &snap.units, 80.0);
    assert_eq!(b.ships[0].loss, Some(ShipLoss::BreakInTwo));
    assert!((b.ships[0].since_loss - 30.0).abs() < 1e-3);
    assert!((b.ships[0].hull.freeboard - 8.4).abs() < 1e-3);
}

#[test]
fn deep_wrecks_stay_for_their_aftermath_then_are_dropped() {
    let mut t = SinkTracker::default();
    let mut wreck = ship(false, 0.0, Some(LossMode::Founder));
    wreck.position.y = -150.0;
    t.observe(&Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(0),
        units: vec![wreck.clone()],
        player: None,
        contacts: Vec::new(),
        depth_charges: Vec::new(),
        weather: None,
        sea_scale: Default::default(),
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
    });
    // Two minutes after the loss her debris and oil are still on the sea.
    let b = build(&t, std::slice::from_ref(&wreck), 120.0);
    assert_eq!(b.ships.len(), 1);
    assert!(!b.debris(12).is_empty());
    assert!(build(&t, &[wreck], AFTERMATH + 1.0).ships.is_empty());
}

#[test]
fn debris_stays_on_the_sea_whatever_the_camera_height() {
    let mut t = SinkTracker::default();
    let mut hit = ship(true, 0.4, Some(LossMode::Break));
    hit.position = DVec3::new(1000.0, 0.0, -500.0);
    t.on_events(&[SimEvent {
        tick: Tick(0),
        kind: SimEventKind::Damaged {
            unit: UnitId(0),
            integrity: 0.4,
        },
    }]);
    t.on_events(&[SimEvent {
        tick: Tick(100),
        kind: SimEventKind::Sunk { unit: UnitId(0) },
    }]);
    t.observe(&Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(100),
        units: vec![hit.clone()],
        player: None,
        contacts: Vec::new(),
        depth_charges: Vec::new(),
        weather: None,
        sea_scale: Default::default(),
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
    });
    let world = |time: f64, origin: DVec3| -> Vec<DVec3> {
        build_from(&t, std::slice::from_ref(&hit), time, origin)
            .debris(12)
            .iter()
            .map(|p| origin + p.transform.w_axis.truncate().as_dvec3())
            .collect()
    };
    // The camera moves (and climbs) between two frames: the debris stays put.
    let low = world(90.0, DVec3::new(900.0, 3.0, -450.0));
    let high = world(90.0, DVec3::new(1200.0, 450.0, -700.0));
    assert!(low.len() >= 6, "{}", low.len());
    assert_eq!(low.len(), high.len());
    for (a, b) in low.iter().zip(&high) {
        assert!((*a - *b).length() < 0.05, "{a} {b}");
    }
    // Landed: every piece floats low at sea level (world y 0), none at the camera's
    // height.
    for p in &high {
        let float = f64::from(opensh_render::sinking::DEBRIS_FLOAT);
        assert!(p.y > -float - 0.05 && p.y < 0.05, "{p}");
    }
    // Right after the hit: on ballistic arcs from the ship, within reach of a throw.
    for p in world(1.5, DVec3::new(0.0, 300.0, 0.0)) {
        assert!(p.y > -0.05 && p.y < 40.0, "{p}");
        let off = DVec3::new(p.x - 1000.0, 0.0, p.z + 500.0).length();
        assert!(off < 100.0, "{off}");
    }
}
