//! Fires: ignition by hits, spread, burning out, damage control, cargo explosions and
//! burning oil (synthetic classes with the fallback burn zones).

use glam::DVec3;
use opensh_sim::fire::FireKind;
use opensh_sim::physics::{HullDims, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Side, SimEvent, SimEventKind, SimState, Snapshot, UnitClass, UnitId, UnitKind, step,
};

fn ship_class(name: &str, length: f64, beam: f64, draught: f64, tonnes: f64, ut: i32) -> UnitClass {
    UnitClass {
        name: name.into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length,
                beam,
                draught,
            },
            mass: tonnes * 1000.0,
            unit_type: ut,
            ..ShipParams::default()
        }),
    }
}

/// A T2-like tanker: 160 × 21 m, 9.2 m, 21 900 t, `UnitType` 101.
fn tanker() -> UnitClass {
    ship_class("tanker", 160.0, 21.0, 9.2, 21_900.0, 101)
}

fn scenario(seed: u64, class: UnitClass) -> (SimState, UnitId) {
    let mut state = SimState::new(seed);
    let sub = state.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    let ship = state.add_class(class);
    state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        sub,
        true,
        Body {
            position: DVec3::new(0.0, 0.0, 3000.0),
            ..Body::default()
        },
    );
    let target = state.spawn(
        "target",
        UnitKind::Ship,
        Side::Allies,
        ship,
        false,
        Body {
            heading: std::f64::consts::FRAC_PI_2,
            ..Body::default()
        },
    );
    (state, target)
}

fn explosion(
    state: &SimState,
    at: DVec3,
    strength: f64,
    torpedo_on: Option<UnitId>,
) -> Vec<SimEvent> {
    let mut v = vec![SimEvent {
        tick: state.tick,
        kind: SimEventKind::Explosion {
            position: at,
            strength,
        },
    }];
    if let Some(t) = torpedo_on {
        v.insert(
            0,
            SimEvent {
                tick: state.tick,
                kind: SimEventKind::TorpedoHit {
                    torpedo: t,
                    target: t,
                    position: at,
                },
            },
        );
    }
    v
}

fn run(state: &mut SimState, seconds: f64, mut events: Vec<SimEvent>) -> Vec<SimEvent> {
    for _ in 0..(seconds * 20.0).round() as u64 {
        step(state, &[], &mut events);
    }
    events
}

fn count(events: &[SimEvent], f: impl Fn(&SimEventKind) -> bool) -> usize {
    events.iter().filter(|e| f(&e.kind)).count()
}

#[test]
fn a_torpedoed_tanker_often_burns_and_spills_burning_oil() {
    let (mut burned, mut spilled, mut still) = (0, 0, 0);
    for seed in 1..=20 {
        let (mut state, t) = scenario(seed, tanker());
        let at = state.bodies[t.index()].position + DVec3::new(0.0, -4.0, 0.0);
        let ev = explosion(&state, at, 2000.0, Some(t));
        let ev = run(&mut state, 120.0, ev);
        let oil = count(&ev, |k| {
            matches!(
                k,
                SimEventKind::FireStarted {
                    kind: FireKind::Oil,
                    ..
                }
            )
        });
        burned += usize::from(oil > 0);
        spilled += usize::from(!state.fire.oil_of(t).is_empty());
        let snap = Snapshot::capture(&state);
        let v = &snap.units[t.index()];
        assert_eq!(v.fires, state.fire.spots(t), "the snapshot shows the fires");
        assert!(v.fires.iter().all(|f| f.intensity > 0.0 && f.size >= 1.0));
        still += usize::from(!v.fires.is_empty());
    }
    eprintln!(
        "tanker, one torpedo amidships: caught fire {burned}/20, burning oil {spilled}/20, still burning after 2 min {still}/20"
    );
    assert!((5..20).contains(&burned), "{burned}");
    assert!(spilled > 0 && spilled <= burned);
}

#[test]
fn deck_cargo_catches_fire_from_a_shell_burst_and_burns_out() {
    let (mut state, t) = scenario(3, ship_class("freighter", 120.0, 17.0, 7.5, 9000.0, 102));
    // A burst on deck amidships (a hold's deck cargo zone at 1.5 m).
    let zone = state
        .fire
        .zones(t)
        .iter()
        .position(|z| z.fire.is_some())
        .unwrap();
    let centre = state.fire.zones(t)[zone].centre;
    let at = opensh_sim::fire::world_position(&state.bodies[t.index()], centre);
    let ev = explosion(&state, at, 300.0, None);
    let ev = run(&mut state, 10.0, ev);
    assert!(count(&ev, |k| matches!(k, SimEventKind::FireStarted { .. })) >= 1);
    assert!(state.fire.burning(t));
    let integrity = state.damage.integrity(t);
    // Unfought, the fires grow, spread to the holds and burn down over hours.
    let ev = run(&mut state, 600.0, Vec::new());
    let started = count(&ev, |k| matches!(k, SimEventKind::FireStarted { .. }));
    let peak = state
        .fire
        .spots(t)
        .iter()
        .map(|f| f.intensity)
        .fold(0.0, f64::max);
    eprintln!(
        "freighter after 10 min: {started} more fires, {} burning, peak {peak:.2}",
        state.fire.spots(t).len()
    );
    assert!(peak > 0.5);
    assert!(
        state.damage.integrity(t) < integrity,
        "fire weakens the hull"
    );
    let ev = run(&mut state, 6.0 * 3600.0, Vec::new());
    assert!(count(&ev, |k| matches!(k, SimEventKind::FireOut { .. })) >= 1);
}

#[test]
fn damage_control_puts_out_a_boat_fire() {
    let (mut state, _) = scenario(5, tanker());
    let boat = UnitId(0);
    assert_eq!(state.fire.zones(boat).len(), 8);
    assert!(state.fire.ignite(boat, 2, FireKind::Small));
    let ev = run(&mut state, 600.0, Vec::new());
    let out = ev
        .iter()
        .find(|e| matches!(e.kind, SimEventKind::FireOut { unit, .. } if unit == boat))
        .map(|e| e.tick.seconds());
    eprintln!("boat diesel-room fire out after {out:?} s");
    assert!(out.is_some_and(|s| s < 600.0));
    assert!(state.units[boat.index()].alive);
}

#[test]
fn an_ammunition_bunker_explodes() {
    let (mut state, t) = scenario(7, ship_class("destroyer", 110.0, 11.0, 4.0, 2100.0, 4));
    let zone = state
        .fire
        .zones(t)
        .iter()
        .position(|z| z.cargo == opensh_sim::fire::ZoneCargo::Ammo)
        .unwrap();
    let centre = state.fire.zones(t)[zone].centre;
    let at = opensh_sim::fire::world_position(&state.bodies[t.index()], centre);
    let ev = explosion(&state, at, 800.0, None);
    let ev = run(&mut state, 5.0, ev);
    assert_eq!(
        count(&ev, |k| matches!(k, SimEventKind::CargoExploded { .. })),
        1
    );
    // 50 hit points × 4 (stock `AmmoForceMultiplyer`) = 200 effect: a magazine blast that
    // breaks a destroyer's back.
    assert!(state.damage.posture(t).is_some_and(|p| p.broken));
}

#[test]
fn deterministic() {
    let go = || {
        let (mut state, t) = scenario(11, tanker());
        let at = state.bodies[t.index()].position + DVec3::new(20.0, -4.0, 0.0);
        let ev = explosion(&state, at, 2000.0, Some(t));
        let ev = run(&mut state, 300.0, ev);
        (ev, state.fire.spots(t), state.fire.oil().to_vec())
    };
    assert_eq!(go(), go());
}

#[test]
fn a_surfaced_boat_in_burning_oil_is_damaged() {
    let run_with = |oil: bool| {
        let (mut state, target) = scenario(3, tanker());
        let boat = state.player().unwrap();
        if oil {
            let at = state.bodies[boat.index()].position;
            let tick = state.tick;
            state.fire.add_burning_oil(target, at, 40.0, tick);
        }
        run(&mut state, 120.0, Vec::new());
        state.damage.integrity(boat)
    };
    let (clear, burnt) = (run_with(false), run_with(true));
    println!("boat integrity after 2 min: clear {clear:.3}, in burning oil {burnt:.3}");
    assert!(burnt < clear - 0.05, "{burnt} vs {clear}");
}

#[test]
fn a_burning_ship_is_seen_farther_at_night() {
    // Farthest range (km) at which the surfaced boat gains the ship in 3 min at night.
    let seen_from = |lit: bool| {
        (1..=20)
            .rev()
            .find(|km| {
                let (mut state, target) = scenario(4, tanker());
                state.sensors.environment.daylight = 0.0;
                let boat = state.player().unwrap();
                state.bodies[boat.index()].position = DVec3::new(0.0, 0.0, f64::from(*km) * 1000.0);
                if lit {
                    assert!(state.fire.ignite(target, 0, FireKind::Big));
                }
                let ev = run(&mut state, 180.0, Vec::new());
                count(&ev, |k| {
                    matches!(k, SimEventKind::ContactGained { observer, target: t } if *observer == boat && *t == target)
                }) > 0
            })
            .unwrap_or(0)
    };
    let (dark, lit) = (seen_from(false), seen_from(true));
    println!("night: tanker seen from {dark} km dark, {lit} km burning");
    assert!(lit > dark, "{lit} vs {dark}");
}

#[test]
fn a_sunk_ships_fires_and_burning_oil_end() {
    // A tanker broken by a hit: her fires go out as she goes under, the oil burning
    // on the sea is out within its stated time after the last spill.
    // A small tanker (one torpedo breaks a hull this small, `damage` tests).
    let small = ship_class("small tanker", 70.0, 10.0, 4.5, 2300.0, 101);
    let (mut state, t) = scenario(2, small);
    let at = state.bodies[t.index()].position + DVec3::new(0.0, -3.0, 0.0);
    let hit = explosion(&state, at, 2000.0, Some(t));
    let mut ev = run(&mut state, 1.0, hit);
    for k in 0..3 {
        let fuel = state.fire.zones(t).len().min(3 + k);
        let _ = state.fire.ignite(t, fuel - 1, FireKind::Oil);
    }
    let lost = |ev: &[SimEvent]| {
        count(
            ev,
            |k| matches!(k, SimEventKind::Sunk { unit } if *unit == t),
        )
    };
    let mut under = None;
    let mut last_spill = 0.0;
    let mut patches = 0;
    for s in 1..=1200 {
        ev = run(&mut state, 1.0, ev);
        let n = state.fire.oil_of(t).len();
        if n > patches {
            last_spill = f64::from(s);
        }
        patches = n;
        if under.is_none() && state.bodies[t.index()].position.y < -30.0 {
            under = Some(s);
        }
        if let Some(u) = under
            && s == u + 1
        {
            assert!(!state.fire.burning(t), "fires out once the hull is under");
        }
    }
    assert_eq!(lost(&ev), 1, "the tanker is lost");
    let under = under.expect("the tanker went under within 20 min");
    assert!(state.fire.spots(t).is_empty());
    assert!(
        state.fire.oil_of(t).len() <= 1,
        "one fire on the water per wreck: {}",
        state.fire.oil_of(t).len()
    );
    let end = last_spill + opensh_sim::fire::OIL_BURN + opensh_sim::fire::OIL_FADE + 1.0;
    eprintln!("under at {under} s, last spill {last_spill} s, oil out by {end} s");
    assert!(end < 1200.0, "{end}");
    assert!(state.fire.oil().is_empty(), "{:?}", state.fire.oil());
    assert_eq!(state.fire.glow(t), 0.0);
}
