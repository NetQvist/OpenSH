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
                sinking_entry: true,
                debris_box: None,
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
    wreck.position.y = -DROP_DEPTH - 100.0;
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
    // Two minutes after the loss her oil is still on the sea (seen deep and level at first:
    // no debris was let go).
    let b = build(&t, std::slice::from_ref(&wreck), 120.0);
    assert_eq!(b.ships.len(), 1);
    assert!(b.debris(12).is_empty());
    assert!(build(&t, &[wreck], AFTERMATH + 1.0).ships.is_empty());
}

fn snap(tick: u64, units: Vec<UnitView>) -> Snapshot {
    Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(tick),
        units,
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
fn debris_is_let_go_only_where_the_waterline_crosses_the_deck() {
    let build_with = |t: &SinkTracker, u: &UnitView, entry: bool| {
        let poses = [UnitPose::of(u)];
        let model = |_: &UnitView| {
            Some((
                HullShape::from_half_extents(Vec3::new(9.5, 10.0, 70.0)),
                SinkModel {
                    break_z: 1.0,
                    has_halves: false,
                    sinking_entry: entry,
                    debris_box: None,
                },
            ))
        };
        t.build(&ShipsInput {
            time: 100.0,
            units: std::slice::from_ref(u),
            poses: &poses,
            origin: DVec3::ZERO,
            wind: Vec3::ZERO,
            model: &model,
        })
    };
    let hurt = |pitch: f64, y: f64| UnitView {
        pitch,
        position: DVec3::new(1000.0, y, -500.0),
        ..ship(true, 0.4, None)
    };
    // Going down by the bow: the deck line crosses the water, pieces are let go for
    // the deck points that went under (about one per 4 m of deck).
    let mut t = SinkTracker::default();
    t.observe(&snap(0, vec![hurt(0.0, 0.0)]));
    t.observe(&snap(100, vec![hurt(0.2, 0.0)]));
    t.observe(&snap(200, vec![hurt(-0.2, 0.0)]));
    let b = build_with(&t, &hurt(-0.2, 0.0), true);
    let n = b.debris(12).len();
    assert!(n > 5 && n < 35, "{n}");
    // The pieces float on the sea where the ship was, not high up.
    for p in b.debris(12) {
        assert!(p.transform.w_axis.y < 0.05, "{:?}", p.transform.w_axis);
    }
    // A class without a sinking entry sheds none.
    assert!(
        build_with(&t, &hurt(-0.2, 0.0), false)
            .debris(12)
            .is_empty()
    );
    // A ship that sinks level: the whole deck line goes under at once; none.
    let mut t = SinkTracker::default();
    t.observe(&snap(0, vec![hurt(0.0, 0.0)]));
    t.observe(&snap(100, vec![hurt(0.0, -20.0)]));
    assert!(
        build_with(&t, &hurt(0.0, -20.0), true)
            .debris(12)
            .is_empty()
    );
}

#[test]
fn the_debris_spacing_is_the_length_of_the_piece_with_the_sinking_entry() {
    let hurt = |pitch: f64| UnitView {
        pitch,
        position: DVec3::new(1000.0, 0.0, -500.0),
        ..ship(true, 0.4, None)
    };
    let mut t = SinkTracker::default();
    t.observe(&snap(0, vec![hurt(0.0)]));
    t.observe(&snap(100, vec![hurt(0.2)]));
    t.observe(&snap(200, vec![hurt(-0.2)]));
    let count = |piece: Option<HullBox>| {
        let u = hurt(-0.2);
        let poses = [UnitPose::of(&u)];
        let model = |_: &UnitView| {
            Some((
                HullShape::from_half_extents(Vec3::new(9.5, 10.0, 70.0)),
                SinkModel {
                    break_z: 1.0,
                    has_halves: false,
                    sinking_entry: true,
                    debris_box: piece,
                },
            ))
        };
        let b = t.build(&ShipsInput {
            time: 100.0,
            units: std::slice::from_ref(&u),
            poses: &poses,
            origin: DVec3::ZERO,
            wind: Vec3::ZERO,
            model: &model,
        });
        b.ships[0].releases.len()
    };
    // A 140 m box has 14 slots, a 30 m piece 3; the pieces start inside that box.
    let short = debris_box(Vec3::new(-5.0, -3.0, -15.0), Vec3::new(5.0, 7.0, 15.0));
    assert_eq!((short.length, short.beam), (30.0, 10.0));
    assert_eq!((short.draught, short.freeboard), (3.0, 7.0));
    assert!(count(Some(short)) <= 3);
    assert!(count(None) > count(Some(short)));
}
