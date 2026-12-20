//! Real-data group `real_damage`: flooding and loss of the data's ship classes (the
//! review's sinking-time table, `documentation/simulation/physics-review-ships.md`, and the one-hit
//! aggregate of `notes/history/sinking.md`). `#[ignore]`; roots from `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative roots resolved against `src/`).

use std::time::Instant;

use glam::DVec3;
use opensh_sim::damage::LossMode;
use opensh_sim::data::UnitCatalog;
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Side, SimEvent, SimEventKind, SimState, UnitClass, UnitKind, step};
use opensh_testkit::{data_sets, par_map, par_sets};

/// Loss time (s after the first hit), mode, when the mast went under, and the strengths of
/// her own cargo or bunker blasts (`fire`, twoteam/behaviour_spec_two_team.md 6.8 (A)).
#[derive(Debug, Clone, Default)]
struct Outcome {
    lost: Option<f64>,
    mode: Option<LossMode>,
    under: Option<f64>,
    blasts: Vec<f64>,
}

/// Torpedo hits (stock charge 2000, 4 m down, starboard side) at `hits` metres from
/// midships; runs `seconds`.
fn attack(class: UnitClass, hits: &[f64], seconds: f64) -> Outcome {
    let mut state = SimState::new(5);
    let id = state.add_class(class);
    let ship = state.spawn(
        "target",
        UnitKind::Ship,
        Side::Allies,
        id,
        false,
        Body {
            heading: std::f64::consts::FRAC_PI_2,
            ..Body::default()
        },
    );
    let body = state.bodies[ship.index()];
    let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let beam = state.damage.hull(ship).map_or(10.0, |h| h.beam);
    let mut events = Vec::new();
    for &along in hits {
        let position = body.position
            + body.forward() * along
            + right * beam / 2.0
            + DVec3::new(0.0, -4.0, 0.0);
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::TorpedoHit {
                torpedo: ship,
                target: ship,
                position,
            },
        });
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::Explosion {
                position,
                strength: 2000.0,
            },
        });
    }
    let height = state.damage.hull(ship).map_or(0.0, |h| h.height);
    let mut under = None;
    for _ in 0..(seconds * 20.0) as u64 {
        step(&mut state, &[], &mut events);
        if under.is_none() && state.bodies[ship.index()].position.y + height < 0.0 {
            under = Some(state.tick.seconds());
        }
    }
    Outcome {
        lost: events.iter().find_map(|e| match e.kind {
            SimEventKind::Sunk { unit } if unit == ship => Some(e.tick.seconds()),
            _ => None,
        }),
        mode: state.damage.loss_mode(ship),
        under,
        blasts: events
            .iter()
            .filter_map(|e| match e.kind {
                SimEventKind::CargoExploded { unit, strength, .. } if unit == ship => {
                    Some(strength)
                }
                _ => None,
            })
            .collect(),
    }
}

fn minutes(t: Option<f64>) -> String {
    t.map_or("-".into(), |t| format!("{:.1} min", t / 60.0))
}

/// The review's sinking-time table on the stock classes.
#[test]
#[ignore]
fn real_damage_stock_sinking_times() {
    let Some((_, vfs)) = data_sets().into_iter().find(|(l, _)| *l == "stock") else {
        return;
    };
    let catalog = UnitCatalog::build(&vfs);
    let load = |name: &str| catalog.load(&vfs, name).expect(name);
    let start = Instant::now();
    let cases: [(&str, &[f64], f64); 11] = [
        ("KSS", &[0.0], 900.0),
        ("KLS", &[10.0], 3600.0),
        ("LL", &[0.0], 3600.0),
        ("OTMST2", &[0.0], 4.0 * 3600.0),
        ("PPL", &[0.0], 16.0 * 3600.0),
        ("PPL", &[60.0, 75.0], 4.0 * 3600.0),
        ("COFlower", &[0.0], 900.0),
        ("DDFletcher", &[0.0], 900.0),
        ("BBKingGeorgeV", &[-40.0, 0.0, 40.0], 3600.0),
        ("BBKingGeorgeV", &[-60.0, -20.0, 20.0, 60.0], 3600.0),
        // The slice merchant, two hits close together.
        ("KLS", &[10.0, 15.0], 900.0),
    ];
    let mut results: Vec<Outcome> = Vec::new();
    for (name, hits, seconds) in cases {
        let o = attack(load(name), hits, seconds);
        println!(
            "{name:14} {} hit(s): lost {:>9}, {:?}, under water {:>9}, own blasts {:?}",
            hits.len(),
            minutes(o.lost),
            o.mode,
            minutes(o.under),
            o.blasts.iter().map(|b| b.round()).collect::<Vec<_>>()
        );
        results.push(o);
    }
    println!("real_damage stock: {:.1} s", start.elapsed().as_secs_f64());
    // Dense cargo under within 3 min; general cargo survives at least 10 min; the tanker
    // floats for hours; the liner lasts hours on one hit and goes by the bow on two; small
    // escorts break and are gone within 5 min; the battleship capsizes in minutes.
    // A hit that sets off her own bunker or tanks breaks a merchant: the blast (6.8 (A):
    // half the volume of one data box, about one torpedo's effect for a merchant's bunker)
    // falls whole on her hull, which one torpedo has already taken to two thirds. Then she
    // is lost by the break within minutes (open, B 6.8).
    let afloat = |o: &Outcome, t: f64, what: &str| {
        if o.blasts.is_empty() {
            assert!(o.lost.is_none_or(|l| l > t), "{what}: {o:?}");
        } else {
            assert_eq!(o.mode, Some(LossMode::Break), "{what}: {o:?}");
        }
    };
    assert!(results[0].under.is_some_and(|t| t <= 180.0));
    afloat(&results[1], 600.0, "KLS");
    afloat(&results[2], 600.0, "LL");
    afloat(&results[3], f64::INFINITY, "T2");
    afloat(&results[4], 3600.0, "liner");
    assert_eq!(results[5].mode, Some(LossMode::PlungeBow));
    for o in &results[6..8] {
        assert_eq!(o.mode, Some(LossMode::Break));
        assert!(o.under.is_some_and(|t| t <= 300.0));
    }
    assert!(results[10].under.is_some_and(|t| t <= 900.0));
    // (A hit may roll the data's critical chance, 0.05, and break her instead.)
    for o in &results[8..10] {
        assert!(matches!(o.mode, Some(LossMode::Capsize | LossMode::Break)));
        assert!(o.under.is_some_and(|t| t <= 900.0));
    }
}

/// One torpedo amidships on every ship class of each data set: how many are lost within
/// 15 minutes, and how (history: about half the ships hit once sank, most within 15 min).
#[test]
#[ignore]
fn real_damage_slow_one_hit_survey() {
    let outs = par_sets(|label, vfs| {
        let start = Instant::now();
        let catalog = UnitCatalog::build(vfs);
        // Props (icebergs) and boats under 30 m are not targets.
        let classes: Vec<UnitClass> = catalog
            .entries()
            .iter()
            .filter_map(|e| catalog.load(vfs, &e.class_name).ok())
            .filter(|class| {
                matches!(&class.params, ClassParams::Ship(p)
                    if p.unit_type != 105 && p.hull.length >= 30.0)
            })
            .collect();
        // One independent simulation per class, merged in class order.
        let outcomes = par_map(&classes, |class| attack(class.clone(), &[0.0], 900.0));
        let ships = classes.len();
        let mut lost = 0;
        let mut modes = std::collections::BTreeMap::new();
        for o in outcomes {
            if let Some(mode) = o.mode {
                lost += 1;
                *modes.entry(format!("{mode:?}")).or_insert(0) += 1;
            }
        }
        let out = format!(
            "real_damage {label}: {ships} ship classes, {lost} lost within 15 min of one hit \
             amidships ({:.0} %), {modes:?}; {:.1} s\n",
            100.0 * lost as f64 / ships.max(1) as f64,
            start.elapsed().as_secs_f64()
        );
        assert!(ships > 0 && lost > 0 && lost < ships);
        out
    });
    for out in outs {
        print!("{out}");
    }
}

/// Real data: the effect scale (shells, mines and depth charges on the torpedo's scale) is
/// the set's own torpedo record (`Torpedo.zon`), not the stock constant: GWX's lighter
/// torpedoes (mostly 114..155, mean 134.8) make the same shell effect a larger charge than stock's (120..180).
/// The warhead's reach is the set's first record (stock 3 / 7 m, the default; OAE 4.3 / 5.2 m;
/// GWX 4.3 / 5.5 m).
#[test]
#[ignore]
fn real_damage_effect_scale_from_the_torpedo_record() {
    use opensh_sim::damage::{EffectScale, REFERENCE_CHARGE, flotation::Reach, keel::KeelTable};
    for (label, vfs) in data_sets() {
        let scale = EffectScale::load(&vfs);
        // GWX: most records 114..155, a few others; their mean.
        let expected = match label {
            "gwx" => 1483.0 / 11.0,
            _ => 0.5 * (120.0 + 180.0),
        };
        println!("{label}: torpedo effect {}", scale.torpedo_effect);
        assert!((scale.torpedo_effect - expected).abs() < 1e-3, "{label}");
        // One torpedo's effect is one reference charge, both ways.
        assert!((scale.charge(expected) - REFERENCE_CHARGE).abs() < 1e-6);
        assert!((scale.effect(REFERENCE_CHARGE) - expected).abs() < 1e-6);
        // The keel table carries the same scale (loaded with the zones).
        assert_eq!(KeelTable::load(&vfs).scale, scale, "{label}");
        // The warhead's reach is the set's first torpedo record; the default is stock's.
        let reach = |inner, outer| Reach {
            inner,
            outer,
            piercing: 100.0,
        };
        let want = match label {
            "oae" => reach(4.3, 5.2),
            "gwx" => reach(4.3, 5.5),
            _ => reach(3.0, 7.0),
        };
        let r = scale.torpedo_reach;
        println!("{label}: torpedo reach {r:?}");
        // The record holds single-precision values.
        assert!(
            (r.inner - want.inner).abs() < 1e-5
                && (r.outer - want.outer).abs() < 1e-5
                && r.piercing == want.piercing,
            "{label}: {r:?}"
        );
        assert_eq!(scale.torpedo_reach, Reach::load(&vfs), "{label}");
        match label {
            "gwx" => assert!(scale.charge(40.0) > EffectScale::default().charge(40.0)),
            "stock" => assert_eq!(scale, EffectScale::default(), "{label}"),
            _ => assert_eq!(
                scale.torpedo_effect,
                EffectScale::default().torpedo_effect,
                "{label}"
            ),
        }
    }
}
