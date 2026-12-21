//! The buoyant body against the static flood model (`damage::ship::Flood::equilibrium`, the
//! static balance): settling, trim and list under the same water.

use super::*;
use crate::damage::ship::Flood;
use crate::damage::{HullProfile, LoadPoint};

/// A stock-like C2 freighter (140.5 × 19.5 m, 7.8 m, 14 225 t, GM 1.47 m).
fn c2() -> ShipModel {
    ShipModel::new(
        &HullProfile {
            length: 140.5,
            beam: 19.5,
            draft: 7.8,
            height: 30.0,
            displacement: 14_225.0,
        },
        102,
        Some(1.47),
    )
}

fn hull(m: &ShipModel) -> BuoyantHull {
    BuoyantHull::of_ship(m, 0.5, UD_FALLBACK)
}

/// The compartments' water as the body's load points (as `damage::loads` publishes them
/// for a ship without zones).
fn loads_of(f: &Flood, m: &ShipModel, water: &[f64]) -> Loads {
    let mut loads = Loads::NONE;
    for (_, t, along, across) in f.compartment_weights(m, water, &[]) {
        loads.push_merged(LoadPoint {
            mass: t * 1000.0,
            along,
            across,
        });
    }
    loads
}

/// The body under the static model's water: `(sinkage, trim, list)` of the body settled and
/// of the static balance.
fn against_static(f: &Flood, m: &ShipModel, water: &[f64]) -> ([f64; 3], [f64; 3]) {
    let (sinkage, trim, list, gm) = f.equilibrium(m, water);
    let forces = BodyForces {
        loads: loads_of(f, m, water),
        gm,
        heel_arm: 0.0,
    };
    let s = settle(&hull(m), &forces, BodyMotion::default(), 300.0);
    ([-s.heave, s.pitch, s.roll], [sinkage, trim, list])
}

/// Within `share` of the static value, or `floor` of it absolutely.
fn near(body: f64, statics: f64, share: f64, floor: f64) -> bool {
    (body - statics).abs() <= (share * statics.abs()).max(floor)
}

/// An intact hull rests exactly where she floats: no step moves her, to the bit.
#[test]
fn an_intact_hull_rests_where_she_floats() {
    let m = c2();
    let h = hull(&m);
    let mut s = BodyMotion::default();
    for _ in 0..200 {
        step(&h, &BodyForces::intact(m.gm), &mut s, crate::time::DT);
    }
    assert_eq!(s, BodyMotion::default());
}

/// The sections' moment of inertia is the waterplane's (`BML · V`), their shares the
/// whole, their reserve the model's up to the sheer.
#[test]
fn the_sections_carry_the_waterplane() {
    let m = c2();
    let h = hull(&m);
    assert_eq!(h.samples().len(), 6);
    assert!((h.samples().iter().map(|s| s.share).sum::<f64>() - 1.0).abs() < 1e-12);
    assert!(((h.long_inertia() - m.bml * m.volume) / (m.bml * m.volume)).abs() < 1e-9);
    assert!(h.samples().iter().all(|s| s.place.abs() <= 0.5 * m.length));
    assert!(
        h.reserve() >= m.reserve(),
        "{} {}",
        h.reserve(),
        m.reserve()
    );
}

/// One torpedo hole and two: the body settles where the static model's balance of the same
/// water puts her, within a tenth of the sinkage and the trim and two tenths of a degree of
/// list.
#[test]
fn one_and_two_hit_settling_matches_the_static_model() {
    let m = c2();
    for hits in [vec![20.0], vec![20.0, -35.0]] {
        let mut f = Flood::new(&m);
        let mut water = vec![0.0; m.compartments];
        for &along in &hits {
            f.breach(&m, along, 3.0, 1.0, 3.0, 1.0);
        }
        // A minute of the flows at the static balance (the static model run alone, the
        // body is tested against).
        for _ in 0..(20 * 60) {
            f.step(&m, &mut water);
            let (sinkage, trim, list, _) = f.equilibrium(&m, &water);
            (f.sinkage, f.trim, f.list) = (sinkage, trim, list);
        }
        let (body, statics) = against_static(&f, &m, &water);
        eprintln!(
            "{} hit(s): body sinkage {:.3} m trim {:.3}° list {:.3}°; static {:.3} m {:.3}° {:.3}°",
            hits.len(),
            body[0],
            body[1].to_degrees(),
            body[2].to_degrees(),
            statics[0],
            statics[1].to_degrees(),
            statics[2].to_degrees()
        );
        assert!(statics[0] > 0.1, "she took water: {statics:?}");
        assert!(
            near(body[0], statics[0], 0.1, 0.02),
            "sinkage {body:?} {statics:?}"
        );
        assert!(
            near(body[1], statics[1], 0.1, 0.002),
            "trim {body:?} {statics:?}"
        );
        assert!(
            near(body[2], statics[2], 0.1, 0.2f64.to_radians()),
            "list {body:?} {statics:?}"
        );
    }
}

/// Water in the bow trims her bow down, in the stern stern down; water to starboard lists
/// her to starboard.
#[test]
fn a_bow_flooded_ship_trims_bow_down() {
    let m = c2();
    let h = hull(&m);
    let pose = |along: f64, across: f64| {
        let mut loads = Loads::NONE;
        loads.push(LoadPoint {
            mass: 400.0e3,
            along,
            across,
        });
        let f = BodyForces {
            loads,
            gm: m.gm,
            heel_arm: 0.0,
        };
        settle(&h, &f, BodyMotion::default(), 200.0)
    };
    let bow = pose(55.0, 0.0);
    let stern = pose(-55.0, 0.0);
    let side = pose(0.0, 5.0);
    assert!(bow.pitch < -0.1f64.to_radians(), "{bow:?}");
    assert!(stern.pitch > 0.1f64.to_radians(), "{stern:?}");
    assert!(bow.heave < 0.0 && stern.heave < 0.0);
    assert!(
        side.roll > 0.1f64.to_radians() && side.pitch.abs() < 1e-6,
        "{side:?}"
    );
}

/// More water than her reserve holds: every section's deck goes under and she goes down
/// at a steady speed against her resistance.
#[test]
fn a_hull_heavier_than_her_reserve_goes_down() {
    let m = c2();
    let h = hull(&m);
    let mut loads = Loads::NONE;
    loads.push(LoadPoint {
        mass: 2.0 * h.reserve() * RHO,
        along: 0.0,
        across: 0.0,
    });
    let f = BodyForces {
        loads,
        gm: m.gm,
        heel_arm: 0.0,
    };
    let mut s = BodyMotion::default();
    let dt = crate::time::DT;
    for _ in 0..(20 * 120) {
        step(&h, &f, &mut s, dt);
    }
    let (_, _, under) = buoyancy_change(&h, &s);
    eprintln!(
        "after 120 s: {:.1} m, {:.2} m/s, under {under}",
        s.heave, s.heave_rate
    );
    assert!((under - 1.0).abs() < 1e-9, "{under}");
    assert!(s.heave < -50.0 && s.heave_rate < -0.5, "{s:?}");
    // Steady: a second on she goes down at the same speed.
    let before = s.heave_rate;
    for _ in 0..20 {
        step(&h, &f, &mut s, dt);
    }
    assert!(
        (s.heave_rate - before).abs() < 0.01 * before.abs(),
        "{before} {s:?}"
    );
}

/// The righting lever is the wall-sided one up to the static model's capsize angle (the
/// deck edge and [`VANISHING_MARGIN`]) and rolls her over beyond; a hull heeled far past it
/// by her water capsizes and lies keel up.
#[test]
fn past_the_deck_edge_she_capsizes() {
    let (gm, bm, f, b): (f64, f64, f64, f64) = (1.0, 4.0, 3.0, 20.0);
    let edge = (2.0 * f / b).atan();
    let small: f64 = 0.05;
    assert!(
        (righting_lever(gm, bm, f, b, small) - small.sin() * (gm + 0.5 * bm * small.tan().powi(2)))
            .abs()
            < 1e-12
    );
    assert_eq!(
        righting_lever(gm, bm, f, b, -small),
        -righting_lever(gm, bm, f, b, small)
    );
    let wall = |x: f64| x.sin() * (gm + 0.5 * bm * x.tan().powi(2));
    let vanish = edge + VANISHING_MARGIN;
    assert!((righting_lever(gm, bm, f, b, vanish) - wall(vanish)).abs() < 1e-12);
    assert!(righting_lever(gm, bm, f, b, vanish + 1e-6).abs() < 1e-5);
    assert!(righting_lever(gm, bm, f, b, edge + 2.0 * VANISHING_MARGIN) < 0.0);
    assert!(righting_lever(gm, bm, f, b, std::f64::consts::PI).abs() < 1e-9);
    // A small, tender hull with heavy water off to one side rolls over.
    let m = c2();
    let h = hull(&m);
    let mut loads = Loads::NONE;
    loads.push(LoadPoint {
        mass: 0.5 * h.reserve() * RHO,
        along: 0.0,
        across: 0.45 * m.beam,
    });
    let forces = BodyForces {
        loads,
        gm: 0.1,
        heel_arm: 0.0,
    };
    let s = settle(&h, &forces, BodyMotion::default(), 300.0);
    assert!(s.roll > 2.5, "keel up: {:.0}°", s.roll.to_degrees());
}

/// A piece of the hull floats on four samples at the eighths of its length, with its
/// length's share of her mass, volume and waterplane.
#[test]
fn a_piece_floats_on_four_samples() {
    let m = c2();
    let p = BuoyantHull::piece(&m, 35.125, 70.25, UD_FALLBACK);
    assert_eq!(p.samples().len(), 4);
    assert!((p.samples()[0].place + 0.375 * 70.25).abs() < 1e-12);
    assert!((p.samples()[3].place - 0.375 * 70.25).abs() < 1e-12);
    assert!((p.mass - 0.5 * m.displacement * 1000.0).abs() < 1.0);
    assert!((p.waterplane - 0.5 * m.waterplane).abs() < 1e-9);
    let mut s = BodyMotion::default();
    step(&p, &BodyForces::intact(m.gm), &mut s, crate::time::DT);
    assert_eq!(s, BodyMotion::default());
}

/// A turn's heeling lever is capped at her effective metacentric height: a flooded ship
/// with little GM left heels no further than 20° in her steady turn.
#[test]
fn a_flooded_ships_turn_heel_is_capped_at_her_effective_gm() {
    let hull = HullResponse {
        length: 140.0,
        beam: 19.5,
        periods: [8.0, 8.0, 14.0],
        gm: 1.5,
        kg: 8.0,
    };
    let body = crate::state::Body {
        speed: 8.0,
        turn_rate: -0.03,
        ..crate::state::Body::default()
    };
    let intact = heel_arm(&body, &hull, 7.8, -0.03, hull.gm);
    let flooded = heel_arm(&body, &hull, 7.8, -0.03, 0.1);
    let most = |gm: f64| gm * model::MAX_SHIP_HEEL.tan();
    assert!(intact.abs() <= most(1.5) + 1e-12);
    assert!((flooded.abs() - most(0.1)).abs() < 1e-12, "{flooded}");
    assert!(flooded.abs() < intact.abs());
    // Steady, tan φ = lever / GM: never past the cap's 20°.
    assert!((flooded.abs() / 0.1).atan() <= model::MAX_SHIP_HEEL + 1e-9);
}
