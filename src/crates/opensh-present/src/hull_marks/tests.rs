use super::*;
use opensh_sim::Tick;

fn stock() -> VisualDamage {
    VisualDamage {
        min_damage: 10.0,
        max_damage: 90.0,
        min_range: 0.3,
        max_range: 1.0,
        min_alpha: 0.5,
        mask: "Expl_mask01_a.tga".into(),
        dirt: "Damage_metal_a.tga".into(),
        dirt_tile: 1.0,
        dirt_angle: 45.0,
    }
}

fn merchant(heading: f64, speed: f64) -> UnitView {
    UnitView {
        id: UnitId(0),
        kind: UnitKind::Ship,
        alive: true,
        integrity: 1.0,
        position: DVec3::new(1000.0, 0.0, -2000.0),
        heading,
        speed,
        length: 120.0,
        beam: 16.0,
        model: "data/Sea/M/M.dat".into(),
        ..UnitView::default()
    }
}

fn snapshot(tick: u64, units: Vec<UnitView>) -> Snapshot {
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

fn hit_events(tick: u64, at: DVec3, integrity: f64, torpedo: bool) -> Vec<SimEvent> {
    let kind = if torpedo {
        SimEventKind::TorpedoHit {
            torpedo: UnitId(5),
            target: UnitId(0),
            position: at,
        }
    } else {
        SimEventKind::ShellHit {
            shooter: UnitId(1),
            target: UnitId(0),
            position: at,
        }
    };
    vec![
        SimEvent {
            tick: Tick(tick),
            kind,
        },
        SimEvent {
            tick: Tick(tick),
            kind: SimEventKind::Damaged {
                unit: UnitId(0),
                integrity,
            },
        },
    ]
}

#[test]
fn hits_are_placed_on_the_hull_where_they_struck() {
    // Heading east (90°): the bow towards +x, starboard towards +z (south).
    let ship = merchant(90f64.to_radians(), 5.0);
    let mut t = MarkTracker::default();
    // A torpedo 20 m ahead of amidships on the starboard side, 4 m down, half a second
    // before the snapshot (the ship has since moved on 2.5 m).
    let at = DVec3::new(1000.0 + 20.0, -4.0, -2000.0 + 8.0);
    let snap = snapshot(10, vec![ship.clone()]);
    let events = hit_events(0, at, 0.55, true);
    t.on_events(&events, &snap);
    let h = t.hits(UnitId(0));
    assert_eq!(h.len(), 1);
    // Model: bow −z, starboard +x; the ship was 2.5 m further back at the hit; the
    // torpedo's mark is raised to the waterline.
    assert!(
        (h[0].at - Vec3::new(8.0, 0.0, -22.5)).length() < 0.05,
        "{:?}",
        h[0]
    );
    assert_eq!(h[0].side, 1);
    assert!((h[0].damage - 45.0).abs() < 1e-3);
    // A shell on the port side measured from the last snapshot's integrity.
    t.observe(&snapshot(
        10,
        vec![UnitView {
            integrity: 0.5,
            ..ship.clone()
        }],
    ));
    let shell = DVec3::new(1000.0 - 30.0, 6.0, -2000.0 - 8.0);
    t.on_events(
        &hit_events(10, shell, 0.47, false),
        &snapshot(10, vec![ship]),
    );
    let h = t.hits(UnitId(0));
    assert_eq!(h[1].side, -1);
    assert!(
        (h[1].at - Vec3::new(-8.0, 6.0, 30.0)).length() < 0.05,
        "{:?}",
        h[1]
    );
    assert!((h[1].damage - 3.0).abs() < 1e-3, "{}", h[1].damage);
}

#[test]
fn marks_grow_as_hits_land_beside_them() {
    let look = stock();
    let hit = |z: f32, damage: f32| HullHit {
        at: Vec3::new(8.0, 2.0, z),
        side: 1,
        damage,
        kind: HitKind::Shell,
    };
    // One shell below `MinDamage`: no mark; at it: the least mark (3 m, half opaque).
    assert!(spots(&[hit(0.0, 4.0)], &look).is_empty());
    let one = spots(&[hit(0.0, 10.0)], &look);
    assert_eq!(one.len(), 1);
    assert_eq!(look.look(one[0].damage).radius, 3.0);
    // Shells beside it add to it: it grows and darkens; one 20 m away is a mark of
    // its own; one on the other side too.
    let mut hits = vec![
        hit(0.0, 4.0),
        hit(2.0, 10.0),
        hit(1.0, 16.0),
        hit(20.0, 12.0),
    ];
    hits.push(HullHit {
        side: -1,
        ..hit(0.0, 12.0)
    });
    let marks = spots(&hits, &look);
    assert_eq!(marks.len(), 3);
    assert!((marks[0].damage - 30.0).abs() < 1e-4);
    let grown = look.look(marks[0].damage);
    assert!(grown.radius > 4.5 && grown.alpha > 0.6, "{grown:?}");
    // A full record passes further hits to the nearest.
    let mut t = MarkTracker::default();
    for k in 0..MAX_HITS + 3 {
        t.add(UnitId(2), hit(k as f32 * 30.0, 1.0));
    }
    assert_eq!(t.hits(UnitId(2)).len(), MAX_HITS);
    let total: f32 = t.hits(UnitId(2)).iter().map(|h| h.damage).sum();
    assert!((total - (MAX_HITS + 3) as f32).abs() < 1e-4);
}

#[test]
fn hits_survive_a_save_round_trip() {
    let mut t = MarkTracker::default();
    t.add(
        UnitId(3),
        HullHit {
            at: Vec3::new(7.25, -3.5, -21.125),
            side: 1,
            damage: 45.5,
            kind: HitKind::Torpedo,
        },
    );
    t.add(
        UnitId(3),
        HullHit {
            at: Vec3::new(0.0, -9.0, 4.0),
            side: 0,
            damage: 0.0,
            kind: HitKind::FromAbove,
        },
    );
    t.add(
        UnitId(7),
        HullHit {
            at: Vec3::new(-2.0, 1.0, 3.0),
            side: -1,
            damage: 2.75,
            kind: HitKind::Shell,
        },
    );
    let mut s = DocSection::new("game marks");
    t.save(&mut s);
    let mut back = MarkTracker::default();
    back.load(&s).unwrap();
    assert_eq!(back.hits, t.hits);
    let look = stock();
    assert_eq!(
        spots(back.hits(UnitId(3)), &look),
        spots(t.hits(UnitId(3)), &look)
    );
    let mut bad = DocSection::new("game marks");
    bad.set("unit.3", "1 2 x 1 0");
    assert!(MarkTracker::default().load(&bad).is_err());
    // An older save's hits (no kind) are shells'.
    let mut old = DocSection::new("game marks");
    old.set("unit.3", "1 2 3 1 4");
    let mut back = MarkTracker::default();
    back.load(&old).unwrap();
    assert_eq!(back.hits(UnitId(3))[0].kind, HitKind::Shell);
    // An older save's stain lines are ignored.
    let mut old = DocSection::new("game marks");
    old.set("unit.3", "1 2 3 1 4 0");
    old.set("stain.3", "4 1.5 6 -12 5.5 312.25");
    let mut back = MarkTracker::default();
    back.load(&old).unwrap();
    assert_eq!(back.hits(UnitId(3)).len(), 1);
}

fn shell(at: Vec3, side: i8, damage: f32) -> HullHit {
    HullHit {
        at,
        side,
        damage,
        kind: HitKind::Shell,
    }
}

#[test]
fn bursts_on_the_deck_leave_deck_marks_but_no_holes() {
    let look = stock();
    let deck = 7.0;
    let hits = [
        // A shell low on the starboard side: a side scorch.
        shell(Vec3::new(8.0, 2.0, 0.0), 1, 12.0),
        // A shell above the deck line: its side scorch and a blast mark on the deck.
        shell(Vec3::new(3.0, 9.0, 30.0), -1, 12.0),
        // A bomb: a deck mark at the deck's height.
        HullHit {
            at: Vec3::new(1.0, 0.4, -20.0),
            side: 0,
            damage: 20.0,
            kind: HitKind::FromAbove,
        },
        // A torpedo under the keel: a scorch from below.
        HullHit {
            at: Vec3::new(0.0, -8.0, 10.0),
            side: 0,
            damage: 40.0,
            kind: HitKind::Torpedo,
        },
        // A shell that took less than `MinDamage`: no mark at all.
        shell(Vec3::new(-8.0, 2.0, -60.0), -1, 2.0),
    ];
    assert_eq!(spots(&hits, &look).len(), 3, "the bomb is not a side mark");
    let decks = deck_spots(&hits, &look, deck);
    assert_eq!(decks.len(), 2);
    assert_eq!(decks[0].at, Vec3::new(3.0, 9.0, 30.0));
    assert_eq!(decks[1].at, Vec3::new(1.0, deck, -20.0));
    let marks = marks_of(UnitId(1), &hits, &look, deck);
    let of = |k: MarkKind| marks.iter().filter(|m| m.kind == k).count();
    assert_eq!(
        (
            of(MarkKind::Scorch),
            of(MarkKind::Deck),
            of(MarkKind::Hole),
            of(MarkKind::Stain)
        ),
        (3, 2, 0, 0)
    );
}
