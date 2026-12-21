use super::*;

/// A made-up world: the boat on a straight course, land near while the boat is within
/// `land_reach` of `land`, ships on straight courses, a flat sea.
struct TestWorld {
    boat: (DVec3, DVec3),
    land: DVec3,
    land_reach: f64,
    ships: Vec<(u64, DVec3, DVec3)>,
}

impl TestWorld {
    fn still() -> Self {
        Self {
            boat: (DVec3::ZERO, DVec3::ZERO),
            land: DVec3::new(50_000.0, 0.0, 0.0),
            land_reach: 1e9,
            ships: Vec::new(),
        }
    }
}

impl FlockWorld for TestWorld {
    fn boat(&self, t: f64) -> Option<DVec3> {
        Some(self.boat.0 + self.boat.1 * t)
    }
    fn units(&self, t: f64, out: &mut Vec<FlockUnit>) {
        out.clear();
        out.extend(self.ships.iter().map(|&(id, at, v)| FlockUnit {
            id,
            position: at + v * t,
            radius: 60.0,
            ship: true,
        }));
    }
    fn land_near(&mut self, at: DVec3) -> Option<DVec3> {
        (at.distance(self.land) < self.land_reach).then_some(self.land)
    }
    fn ground(&mut self, _x: f64, _z: f64) -> f64 {
        0.0
    }
}

fn unit(m: f64) -> f64 {
    m * SCENE_UNIT_M
}

#[test]
fn stepping_every_frame_or_catching_up_gives_the_same_flock() {
    let mut world = TestWorld::still();
    world.boat.1 = DVec3::new(3.0, 0.0, -2.0);
    world
        .ships
        .push((4, DVec3::new(400.0, 0.0, 0.0), DVec3::new(0.0, 0.0, 4.0)));
    let mut framed = Flock::new(99);
    let frames: [f64; 7] = [0.016, 0.033, 0.4, 1.7, 0.05, 7.3, 0.021];
    let mut t = 0.0;
    let mut i = 0;
    while t < 400.0 {
        t = (t + frames[i % frames.len()]).min(400.0);
        framed.advance(t, &mut world);
        i += 1;
    }
    let mut caught = Flock::new(99);
    caught.advance(400.0, &mut world);
    assert!(framed.is_out());
    assert_eq!(framed.time(), caught.time());
    assert_eq!(framed.goal(), caught.goal());
    assert_eq!(framed.birds(), caught.birds());
    // Another seed scatters the birds elsewhere.
    let mut other = Flock::new(100);
    other.advance(400.0, &mut world);
    assert_ne!(other.birds(), caught.birds());
}

#[test]
fn the_flock_comes_out_toward_the_land() {
    let mut world = TestWorld::still();
    let mut f = Flock::new(1);
    f.advance(0.95, &mut world);
    assert!(
        !f.is_out() && f.centre().is_none(),
        "the first look is at 1 s"
    );
    f.advance(1.0, &mut world);
    assert_eq!(f.birds().len(), BIRDS);
    let c = f.centre().unwrap();
    // 100 units east (toward the land) at 4 units up, slightly scattered.
    assert!(
        (c.x - unit(PLACE_TOWARD_LAND)).abs() < unit(PLACE_SCATTER),
        "{c}"
    );
    assert!((c.y - unit(PLACE_HEIGHT)).abs() < unit(1.0), "{c}");
    assert!(c.z.abs() < unit(PLACE_SCATTER), "{c}");
    assert_eq!(f.goal(), Goal::Hold);
    // They make for the boat.
    f.advance(60.0, &mut world);
    let c2 = f.centre().unwrap();
    assert!(horizontal(c2) < horizontal(c) - unit(20.0), "{c2}");
}

#[test]
fn circling_the_boat_takes_about_188_s() {
    let period = std::f64::consts::TAU * CIRCLE_TIME_S;
    assert!((187.0..189.0).contains(&period));
    let a = circle_offset(12.0);
    assert!((circle_offset(12.0 + period) - a).length() < 1e-6);
    assert!((a.x.hypot(a.z) - unit(CIRCLE_RADIUS)).abs() < 1e-6);
    assert!((0.0..=unit(2.0 * CIRCLE_RISE)).contains(&a.y));
    // No ship: the birds circle the boat, about one turn in the period.
    let mut world = TestWorld::still();
    let mut f = Flock::new(7);
    f.advance(600.0, &mut world);
    assert_eq!(f.goal(), Goal::Circle);
    let angle = |f: &Flock| {
        let c = f.centre().unwrap();
        c.x.atan2(c.z)
    };
    let (mut turned, mut last) = (0.0, angle(&f));
    let mut speeds = Vec::new();
    for s in 1..=188 {
        f.advance(600.0 + f64::from(s), &mut world);
        let now = angle(&f);
        let mut d = now - last;
        d = (d + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        turned += d;
        last = now;
        let c = f.centre().unwrap();
        assert!(horizontal(c) < unit(CIRCLE_RADIUS + 15.0), "{s} s: {c}");
        speeds.extend(f.birds().iter().map(Bird::speed));
    }
    assert!(
        (turned.abs() - std::f64::consts::TAU).abs() < 1.0,
        "turned {turned}"
    );
    let mean = speeds.iter().sum::<f64>() / speeds.len() as f64;
    assert!((6.0..=20.0).contains(&mean), "mean speed {mean} m/s");
    assert!(f.birds().iter().all(|b| b.bank.abs() <= BANK_MAX));
}

#[test]
fn with_the_land_gone_the_flock_leaves_and_hides() {
    let mut world = TestWorld::still();
    world.land = DVec3::new(-5_000.0, 0.0, 0.0);
    world.land_reach = 8_000.0;
    world.boat.1 = DVec3::new(10.0, 0.0, 0.0);
    let mut f = Flock::new(3);
    f.advance(290.0, &mut world);
    assert!(f.is_out());
    // The boat passes 3 km at 300 s: the land is gone, the birds head back to it.
    f.advance(305.0, &mut world);
    assert!(matches!(f.goal(), Goal::Leave { .. }), "{:?}", f.goal());
    f.advance(700.0, &mut world);
    assert!(!f.is_out() && f.centre().is_none());
}

#[test]
fn a_ship_close_by_is_followed_while_in_range() {
    let ship = |at: f64, v: f64| (7, DVec3::new(at, 0.0, 0.0), DVec3::new(v, 0.0, 0.0));
    // Within 80 units: followed after the 150 s hold, for at most 150 s.
    let mut world = TestWorld::still();
    world.ships.push(ship(500.0, 0.0));
    let mut f = Flock::new(5);
    f.advance(149.0, &mut world);
    assert_eq!(f.goal(), Goal::Hold);
    f.advance(152.0, &mut world);
    assert!(
        matches!(f.goal(), Goal::Follow { unit: 7, .. }),
        "{:?}",
        f.goal()
    );
    f.advance(302.0, &mut world);
    assert_eq!(f.goal(), Goal::Circle, "followed long enough");
    f.advance(453.0, &mut world);
    assert!(
        matches!(f.goal(), Goal::Follow { unit: 7, .. }),
        "looks again"
    );
    // Leaving beyond 160 units ends it.
    let mut world = TestWorld::still();
    world.ships.push(ship(-600.0, 8.0));
    let mut f = Flock::new(5);
    f.advance(270.0, &mut world);
    assert!(matches!(f.goal(), Goal::Follow { unit: 7, .. }));
    f.advance(278.0, &mut world);
    assert_eq!(f.goal(), Goal::Circle, "out of range");
    // Beyond 80 units at the look: circled instead.
    let mut world = TestWorld::still();
    world.ships.push(ship(900.0, 0.0));
    let mut f = Flock::new(5);
    f.advance(160.0, &mut world);
    assert_eq!(f.goal(), Goal::Circle);
}

#[test]
fn a_clock_going_back_or_jumping_starts_the_flock_afresh() {
    let mut world = TestWorld::still();
    let mut f = Flock::new(2);
    f.advance(20.0, &mut world);
    assert!(f.is_out());
    assert_eq!(f.advance(10.0, &mut world), 0);
    assert!(!f.is_out() && (f.time() - 10.0).abs() < 1e-9);
    f.advance(10.0 + MAX_CATCH_UP_S + 1.0, &mut world);
    assert!(!f.is_out());
}

#[test]
fn birds_are_drawn_smoothly_between_lattice_steps() {
    let mut world = TestWorld::still();
    let mut f = Flock::new(4);
    f.advance(30.0, &mut world);
    assert!(f.is_out());
    // Frames at 144 Hz across several steps: a drawn bird never jumps further than a
    // frame's flight at the fastest speed.
    let frame = 1.0 / 144.0;
    let most = SPEED_MAX * RATE * SCENE_UNIT_M * frame + 1e-9;
    let mut t = 30.0;
    let mut last = f.drawn_position(0, t).unwrap();
    for _ in 0..100 {
        t += frame;
        f.advance(t, &mut world);
        let now = f.drawn_position(0, t).unwrap();
        assert!(now.distance(last) <= most, "{}", now.distance(last));
        last = now;
    }
    // At a lattice time the bird is drawn where the step before left it.
    let at = f.time() + STEP_S;
    f.advance(at, &mut world);
    let was = f.birds()[0].position;
    f.advance(at + STEP_S, &mut world);
    let drawn = f.drawn_position(0, f.time()).unwrap();
    assert!(drawn.distance(was) < 1e-9, "{drawn} {was}");
    assert!(f.birds()[0].position.distance(was) > 0.0);
    assert!(f.drawn_position(BIRDS, at).is_none());
}
