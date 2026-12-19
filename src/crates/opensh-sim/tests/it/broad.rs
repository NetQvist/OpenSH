//! The spatial broad phase of the pairwise queries (sensors, collisions, avoidance) against
//! a test of every pair (`SimState::set_brute_force_pairs`) on a large synthetic scenario:
//! the same events in the same order every tick and the same state at the end.

use glam::DVec3;
use opensh_sim::physics::{HullDims, ShipParams};
use opensh_sim::sensors::SensorEnvironment;
use opensh_sim::sensors::acoustic::AcousticSet;
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Side, SimEvent, SimState, UnitClass, UnitKind, step};

use crate::common::boat_class;

/// A small deterministic generator (the scenario's layout only).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// 270 units over 30 × 30 km (enough for the visual passes' threads): merchants and pinging escorts of both sides, boats on the
/// surface and at depth, a few hulls touching; dusk with fog.
fn scenario(seed: u64) -> SimState {
    let mut state = SimState::new(seed);
    let ship = state.add_class(UnitClass {
        name: "merchant".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 120.0,
                beam: 16.0,
                draught: 7.0,
            },
            mass: 8.0e6,
            ..ShipParams::default()
        }),
    });
    let sub = state.add_class(boat_class());
    let mut r = Lcg(seed);
    for k in 0..UNITS {
        let (x, z) = (r.next() * 30_000.0, r.next() * 30_000.0);
        let body = Body {
            position: DVec3::new(x, 0.0, z),
            heading: r.next() * std::f64::consts::TAU,
            speed: r.next() * 6.0,
            ..Body::default()
        };
        // Every fifth unit lies still (moored: physics skips her while at rest).
        let body = if k % 5 == 1 {
            Body { speed: 0.0, ..body }
        } else {
            body
        };
        let side = if k % 3 == 0 { Side::Axis } else { Side::Allies };
        let id = if k % 10 == 9 {
            let mut b = body;
            b.position.y = -[0.0, 12.0, 40.0][k % 3];
            state.spawn(
                format!("boat {k}"),
                UnitKind::Submarine,
                side,
                sub,
                false,
                b,
            )
        } else {
            state.spawn(format!("ship {k}"), UnitKind::Ship, side, ship, false, body)
        };
        if k % 4 == 0 {
            let s = &mut state.sensors.acoustic;
            s.set_sets(
                id,
                Some(AcousticSet::ai_hydrophone()),
                Some(AcousticSet::ai_sonar()),
            );
            s.set_sonar_active(id, k % 8 == 0);
        }
        // Every 25th unit right beside the previous one: collisions.
        if k % 25 == 24 {
            let prev = state.bodies[id.index() - 1].position;
            state.bodies[id.index()].position = prev + DVec3::new(30.0, 0.0, 5.0);
        }
    }
    state.sensors.environment = SensorEnvironment {
        daylight: 0.35,
        visibility: 6000.0,
        sea_state: 3.0,
    };
    state
}

/// Units in the scenario.
const UNITS: usize = 270;

fn tick(state: &mut SimState) -> Vec<SimEvent> {
    let mut events = Vec::new();
    step(state, &[], &mut events);
    events
}

#[test]
#[ignore = "slow: 270 units against brute force for 400 ticks"]
fn stress_broad_phase_matches_every_pair() {
    let mut brute = scenario(31);
    brute.set_brute_force_pairs(true);
    let mut broad = scenario(31);
    let (mut gained, mut collisions) = (0, 0);
    for k in 0..400 {
        // Halfway: night falls and a few units jump far off and back (contacts lost and
        // found again, tracks left busy far out of reach).
        if k == 200 {
            for s in [&mut brute, &mut broad] {
                s.sensors.environment.daylight = 0.0;
                for i in (0..UNITS).step_by(7) {
                    s.bodies[i].position.x += 60_000.0;
                }
            }
        }
        if k == 300 {
            for s in [&mut brute, &mut broad] {
                for i in (0..UNITS).step_by(14) {
                    s.bodies[i].position.x -= 60_000.0;
                }
            }
        }
        let (a, b) = (tick(&mut brute), tick(&mut broad));
        assert_eq!(
            format!("{a:?}"),
            format!("{b:?}"),
            "events differ at tick {k}"
        );
        for e in &a {
            match e.kind {
                opensh_sim::SimEventKind::ContactGained { .. } => gained += 1,
                opensh_sim::SimEventKind::Collision { .. } => collisions += 1,
                _ => {}
            }
        }
    }
    assert!(gained > 100 && collisions > 0, "{gained} {collisions}");
    assert_eq!(
        opensh_sim::save::differences(&brute, &broad),
        Vec::<String>::new()
    );
}

/// The scenario with the player's boat in the middle of it: most units out of play
/// (`detail`), a few in play round her, so collisions look only round those few.
#[test]
#[ignore = "slow: 270 units against brute force for 600 ticks"]
fn stress_broad_with_few_in_play_matches_every_pair() {
    let with_player = || {
        let mut state = scenario(17);
        // One side round her: only her reach keeps them in play.
        for u in &mut state.units {
            u.side = Side::Allies;
        }
        // Spread eight times wider, the touching pairs kept: a handful near her.
        for i in 0..UNITS {
            state.bodies[i].position *= 8.0;
            if i % 25 == 24 {
                state.bodies[i].position =
                    state.bodies[i - 1].position + DVec3::new(30.0, 0.0, 5.0);
            }
        }
        let boat = state.add_class(boat_class());
        // Beside unit 0, so she touches it.
        let at = state.bodies[0].position + DVec3::new(-60.0, 0.0, 0.0);
        state.spawn(
            "player",
            UnitKind::Submarine,
            Side::Axis,
            boat,
            true,
            Body {
                position: at,
                ..Body::default()
            },
        );
        state
    };
    let mut brute = with_player();
    brute.set_brute_force_pairs(true);
    let mut broad = with_player();
    let mut collisions = 0;
    for k in 0..600 {
        let (a, b) = (tick(&mut brute), tick(&mut broad));
        assert_eq!(
            format!("{a:?}"),
            format!("{b:?}"),
            "events differ at tick {k}"
        );
        collisions += a
            .iter()
            .filter(|e| matches!(e.kind, opensh_sim::SimEventKind::Collision { .. }))
            .count();
    }
    let (full, kinematic, _) = opensh_sim::detail::DetailState::counts(&broad);
    assert!(
        full <= UNITS / 20 && kinematic > UNITS / 2,
        "{full} in play, {kinematic} out"
    );
    // Each one in play for one of the detail rules (`opensh_sim::detail`): within her
    // hydrophone's reach (the boat's set hears to 20 km) and the leaving margin, or engaged
    // (hunting or investigating, holed by a touching neighbour).
    let player = broad.player().unwrap();
    let reach = AcousticSet::boat_hydrophone().max_range + broad.detail.config.leave_margin;
    for id in broad.ids() {
        if id == player || !opensh_sim::detail::managed(&broad, id) || !broad.detail.full(id) {
            continue;
        }
        let d = broad.bodies[id.index()].position - broad.bodies[player.index()].position;
        let near = d.x.hypot(d.z) <= reach;
        let engaged = broad.damage.integrity(id) < 1.0
            || broad
                .asw
                .escort(id)
                .is_some_and(|e| e.mode != opensh_sim::asw::EscortMode::Patrol);
        assert!(
            near || engaged,
            "{id:?} in play {:.0} m off",
            d.x.hypot(d.z)
        );
    }
    assert!(collisions > 0);
    assert_eq!(
        opensh_sim::save::differences(&brute, &broad),
        Vec::<String>::new()
    );
}
