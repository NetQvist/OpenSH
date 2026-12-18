//! Fires: ignition by damage share, damage control of boat fires, cargo explosions and
//! burning oil (synthetic classes with the fallback burn zones).

use crate::common::target_scenario as scenario;
use glam::DVec3;
use opensh_sim::fire::FireKind;
use opensh_sim::physics::{HullDims, ShipParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{SimEvent, SimEventKind, SimState, Snapshot, UnitClass, UnitId, step};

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
fn a_hit_lights_a_zone_by_its_damage_share_without_a_roll() {
    // A freighter's deck cargo zone (fallback: 20 hit points, a small fire from 40 %): the
    // same burst lights the same fire on every seed, sized by how far past 40 % it is.
    let mut seen = Vec::new();
    for seed in 1..=5 {
        let (mut state, t) = scenario(seed, ship_class("freighter", 120.0, 17.0, 7.5, 9000.0, 102));
        let zone = state
            .fire
            .zones(t)
            .iter()
            .position(|z| z.fire.is_some())
            .unwrap();
        let centre = state.fire.zones(t)[zone].centre;
        let at = opensh_sim::fire::world_position(&state.bodies[t.index()], centre);
        let ev = explosion(&state, at, 300.0, None);
        let ev = run(&mut state, 5.0, ev);
        assert!(count(&ev, |k| matches!(k, SimEventKind::FireStarted { .. })) >= 1);
        let spot = state
            .fire
            .spots(t)
            .into_iter()
            .find(|f| f.zone as usize == zone);
        seen.push(spot.expect("the zone burns").intensity);
        // No growth on a clock: a minute later the fire is the same size.
        run(&mut state, 60.0, Vec::new());
        let later = state
            .fire
            .spots(t)
            .into_iter()
            .find(|f| f.zone as usize == zone);
        assert_eq!(later.map(|f| f.intensity), Some(seen[seen.len() - 1]));
    }
    assert!(seen.windows(2).all(|w| w[0] == w[1]), "{seen:?}");
}

#[test]
fn a_tanker_without_fire_lines_does_not_catch_fire_by_chance() {
    for seed in 1..=5 {
        let (mut state, t) = scenario(seed, tanker());
        let at = state.bodies[t.index()].position + DVec3::new(0.0, -4.0, 0.0);
        let ev = explosion(&state, at, 2000.0, Some(t));
        let ev = run(&mut state, 30.0, ev);
        assert_eq!(
            count(&ev, |k| matches!(k, SimEventKind::FireStarted { .. })),
            0
        );
    }
}

/// The player's boat never burns (twoteam/damage_control_spec_two_team.md 2.1 (A)): her
/// compartments take no fire, from a script or from a hit.
#[test]
fn a_boat_never_burns() {
    let (mut state, _) = scenario(5, tanker());
    let boat = UnitId(0);
    assert_eq!(state.fire.zones(boat).len(), 8);
    assert!(!state.fire.ignite(boat, 2, FireKind::Small));
    let ev = run(&mut state, 60.0, Vec::new());
    assert_eq!(
        count(
            &ev,
            |k| matches!(k, SimEventKind::FireStarted { unit, .. } if *unit == boat)
        ),
        0
    );
    assert!(!state.fire.burning(boat));
}

/// A stand-in hull (no `.zon` boxes of her own: the fallback zones) has nothing to explode:
/// her magazine zone taken to its whole hit points sets off no blast
/// (twoteam/behaviour_spec_two_team.md 6.8 (A), round 4). The data's own boxes explode:
/// `real_damage`, `real_breakup`.
#[test]
fn a_stand_in_hull_has_nothing_to_explode() {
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
        0
    );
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
fn a_surfaced_boat_in_burning_oil_takes_no_harm() {
    // Burning oil is a sight only (twoteam/damage_control_spec_two_team.md 2.3 (A)).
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
    assert!((burnt - clear).abs() < 1e-9, "{burnt} vs {clear}");
}

#[test]
fn burning_oil_lasts_the_handed_over_life() {
    // A set whose particle library gives burning oil 50 s (the stock 110 s): full for
    // 50 − OIL_FADE s, then dying down, gone at 50 s.
    let (mut state, target) = scenario(3, tanker());
    state.fire.set_oil_life(50.0);
    let tick = state.tick;
    let far = DVec3::new(5000.0, 0.0, 5000.0);
    state.fire.add_burning_oil(target, far, 40.0, tick);
    let burn = 50.0 - opensh_sim::fire::OIL_FADE;
    assert_eq!(state.fire.oil()[0].burn, burn);
    run(&mut state, burn - 1.0, Vec::new());
    assert_eq!(state.fire.oil()[0].intensity, 1.0);
    run(&mut state, 11.0, Vec::new());
    assert!(state.fire.oil()[0].intensity < 1.0);
    run(&mut state, 50.0 - burn, Vec::new());
    assert!(state.fire.oil().is_empty(), "out after the life");
}

#[test]
fn a_burning_ship_is_seen_farther_at_night_where_her_fire_carries_a_light() {
    // Farthest range (km) at which the surfaced boat gains the ship in 3 min at night. A fire
    // lights only where its effect carries a light in the data (answers_round9_sensors
    // gfxflood r7 AI 2.4 (A): OAE's big fire, 2.7 m above the effect; stock's and GWX's
    // fires none).
    let oae = opensh_sim::sensors::firelight::FireLights {
        big: Some(opensh_sim::sensors::firelight::FireLight {
            height: 2.7,
            range: Some(300.0),
        }),
        ..Default::default()
    };
    let seen_with = |lights: opensh_sim::sensors::firelight::FireLights, lit: bool| {
        (1..=20)
            .rev()
            .find(|km| {
                let (mut state, target) = scenario(4, tanker());
                state.sensors.fire_lights = lights;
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
    let (dark, lit) = (seen_with(oae, false), seen_with(oae, true));
    println!("night: tanker seen from {dark} km dark, {lit} km burning");
    assert!(lit > dark, "{lit} vs {dark}");
    // No light in the data: the fire lights nothing.
    let none = opensh_sim::sensors::firelight::FireLights::default();
    assert_eq!(seen_with(none, true), seen_with(none, false));
}

#[test]
fn a_sunk_ships_fires_and_burning_oil_end() {
    // A burning tanker broken by a hit: her hull fires go out as she goes under, and
    // nothing burns on the sea (no fires, no burning oil in the snapshot) the data's
    // burning-oil life (110 s) after her last hull fire went out (spills come only from
    // burning zones, so no patch is younger).
    assert_eq!(opensh_sim::fire::OIL_LIFE, 110.0);
    // A small tanker (one torpedo breaks a hull this small, `damage` tests).
    let small = ship_class("small tanker", 70.0, 10.0, 4.5, 2300.0, 101);
    let (mut state, t) = scenario(2, small);
    let at = state.bodies[t.index()].position + DVec3::new(0.0, -3.0, 0.0);
    let hit = explosion(&state, at, 2000.0, Some(t));
    let mut ev = run(&mut state, 1.0, hit);
    // Her fuel zones (fallback: holds and bunker) burn as oil, the rest big.
    let zones = state.fire.zones(t).len();
    for k in (2..5).chain(0..zones) {
        let kind = if (2..5).contains(&k) {
            FireKind::Oil
        } else {
            FireKind::Big
        };
        let _ = state.fire.ignite(t, k.min(zones - 1), kind);
    }
    let on_surface = |state: &SimState| {
        let snap = Snapshot::capture(state);
        let u = snap.unit(t).unwrap();
        (u.fires.len(), u.burning_oil.len())
    };
    let (mut sunk, mut hull_out, mut clear) = (None, None, None);
    for s in 1..=900 {
        ev = run(&mut state, 1.0, ev);
        ev.clear();
        let (fires, oil) = on_surface(&state);
        if sunk.is_none() && !state.units[t.index()].alive {
            sunk = Some(s);
        }
        if sunk.is_some() && hull_out.is_none() && fires == 0 {
            hull_out = Some(s);
        }
        if hull_out.is_some() && clear.is_none() && fires + oil == 0 {
            clear = Some(s);
        }
        if clear.is_some() {
            assert_eq!((fires, oil), (0, 0), "nothing burns again at {s} s");
        }
    }
    let sunk = sunk.expect("the tanker is lost");
    let hull_out = hull_out.expect("her hull fires go out");
    let clear = clear.expect("the sea is clear");
    eprintln!("lost at {sunk} s, hull fires out at {hull_out} s, nothing burning from {clear} s");
    assert!(
        hull_out - sunk <= 90,
        "hull fires out within 90 s of the loss"
    );
    assert!(
        f64::from(clear - hull_out) <= opensh_sim::fire::OIL_LIFE + 1.0,
        "burning oil out within its data life"
    );
    assert_eq!(state.fire.glow(t), 0.0);
}
