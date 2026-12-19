//! Real-data tests of the attack workflow (ADR 0004): a manual-targeting attack on the
//! slice scenario's merchant with stadimeter ranges from the data's mast height, two timed
//! fixes and an estimated angle on bow, alone and over an error band; and the dated
//! torpedo failure rates by period and impact angle with the data's torpedo classes,
//! against the failure model (`weapons::reliability`). Ignored by default; run from `src/` with
//! `cargo test -p opensh-sim --release --test real_tdc -- --ignored --nocapture`.

use std::f64::consts::PI;
use std::time::Instant;

use glam::{DVec2, DVec3};
use opensh_sim::mission;
use opensh_sim::physics::{HullDims, ShipParams, SubmarineParams};
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::state::ClassParams;
use opensh_sim::tdc::notepad::{self, Fix, reticle};
use opensh_sim::tdc::{Pistol, TdcCommand, solve};
use opensh_sim::weapons::{KNOT, SubmarineFit, WeaponsCommand, load_torpedo_classes};
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, UnitClass, UnitId, UnitKind, step,
};
use opensh_testkit::{data_sets, par_map, par_sets};

/// A uniform number in [0, 1) (splitmix64), for the error band.
fn uniform(seed: u64, k: u64) -> f64 {
    let mut x = seed
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(k.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

fn tdc(unit: UnitId, c: TdcCommand) -> Order {
    Order {
        unit,
        command: Command::Tdc(c),
    }
}

fn raise_scope(unit: UnitId, up: bool) -> Order {
    Order {
        unit,
        command: Command::Periscope {
            scope: Scope::Attack,
            extension: if up { 1.0 } else { 0.0 },
        },
    }
}

fn run_for(state: &mut SimState, seconds: f64, events: &mut Vec<SimEvent>) {
    for _ in 0..(seconds * 20.0).round() as usize {
        step(state, &[], events);
    }
}

/// What the observer at the periscope measures: the true bearing (the optic) and the
/// stadimeter range from the class's mast height, the masthead angle read to a tenth of the
/// 6× reticle's small mark (0.025°).
fn sight(state: &SimState, boat: UnitId, target: UnitId, mast: f64, time: f64) -> Fix {
    let own = solve::plane(state.bodies[boat.index()].position);
    let rel = solve::plane(state.bodies[target.index()].position) - own;
    let alpha = notepad::masthead_angle(mast, rel.length());
    let read = notepad::read_reticle(alpha, reticle::PERISCOPE_HIGH.0, 0.1);
    Fix {
        time,
        bearing: solve::compass(rel),
        range: notepad::stadimeter_range(mast, read).expect("a mast and an angle"),
        own,
    }
}

/// Errors added to the measured data (range factor, AOB radians, speed m/s).
#[derive(Debug, Clone, Copy, Default)]
struct Errors {
    range: f64,
    aob: f64,
    speed: f64,
}

/// Outcome of one attack: (hit, measured (range, AOB°, speed kn), the truth at the send).
struct Attack {
    hit: bool,
    sent: (f64, f64, f64),
    truth: (f64, f64, f64),
}

/// The manual attack on the slice merchant: lock (bearing only), stadimeter fixes at 60 s
/// and 120 s (the periscope raised only for each fix), speed and course from the fixes, AOB
/// from the course rounded to 5° (the notepad's estimate), speed rounded to 0.5 kn; send
/// with `errors` added; fire tube 0 at 4 m, impact pistol, at 130 s; run until the torpedo
/// ends.
fn manual_attack(base: &SimState, seed: u64, errors: Errors) -> Attack {
    let mut state = base.clone();
    state.seed = seed;
    state.realism.dud_torpedoes = false;
    state.tdc.config.manual_targeting = true;
    let boat = state.player().expect("player");
    let merchant = state
        .ids()
        .find(|&u| state.units[u.index()].kind == UnitKind::Ship)
        .expect("merchant");
    let mast = match &state.class_of(merchant).params {
        ClassParams::Ship(p) => p.mast.unwrap_or(0.15 * p.hull.length + 8.0),
        _ => panic!("merchant is a ship"),
    };
    // The attack starts submerged at periscope depth: the scenario puts the boat on the
    // surface, 2.3 km from the merchant, and the mods' armed merchants rightly sound the
    // alarm and run at full speed at the sight of a surfaced boat within their guns' reach
    // (the OAE merchant then accelerates from 8 to 16 kn, spoiling the two-fix speed). A
    // careful captain approaches submerged and keeps the periscope up only briefly: it is
    // raised for each stadimeter fix and lowered between them.
    let (periscope, scope_body) = match &state.class_of(boat).params {
        ClassParams::Submarine(p) => (
            p.depths.periscope,
            p.depths.reference_depth(p.depths.periscope),
        ),
        _ => (11.0, 1.8),
    };
    state.bodies[boat.index()].position.y = -scope_body;
    let mut events = Vec::new();
    step(
        &mut state,
        &[Order {
            unit: boat,
            command: Command::Depth(periscope),
        }],
        &mut events,
    );
    run_for(&mut state, 20.0, &mut events);
    // Up periscope 40 s before the first fix: 6 s to raise, then the watch needs about half
    // a minute to sight her at 2.3 km from a 1 m eye (the first, longer look).
    step(&mut state, &[raise_scope(boat, true)], &mut events);
    run_for(&mut state, 40.0, &mut events);
    assert!(
        state.sensors.holds(boat, merchant),
        "the merchant is in sight through the raised periscope"
    );
    // Lock for the optic's bearing; without the lock the TDC dead-reckons it.
    step(
        &mut state,
        &[
            tdc(boat, TdcCommand::Lock(Some(merchant))),
            tdc(boat, TdcCommand::OpticInput(false)),
            raise_scope(boat, false),
        ],
        &mut events,
    );
    let a = sight(&state, boat, merchant, mast, 60.0);
    run_for(&mut state, 50.0, &mut events);
    step(&mut state, &[raise_scope(boat, true)], &mut events);
    run_for(&mut state, 10.0, &mut events);
    let b = sight(&state, boat, merchant, mast, 120.0);
    step(&mut state, &[raise_scope(boat, false)], &mut events);
    assert!(
        !state.sensors.holds(merchant, boat),
        "the merchant has not sighted the briefly raised periscope"
    );
    let (speed, course) = notepad::track_from_fixes(&a, &b, 5.0).expect("fixes");
    let aob = (notepad::aob(b.bearing, course).to_degrees() / 5.0).round() * 5.0;
    let kn = (speed / KNOT * 2.0).round() / 2.0;
    let range = b.range * (1.0 + errors.range);
    let aob_sent = aob.to_radians() + errors.aob;
    let speed_sent = (kn * KNOT + errors.speed).max(0.0);
    let t = state.bodies[merchant.index()];
    let own = state.bodies[boat.index()];
    let rel = solve::plane(t.position) - solve::plane(own.position);
    let truth = (
        rel.length(),
        notepad::aob(solve::compass(rel), t.heading).to_degrees(),
        t.speed / KNOT,
    );
    step(
        &mut state,
        &[
            tdc(boat, TdcCommand::Bearing(b.bearing)),
            tdc(boat, TdcCommand::Range(range)),
            tdc(boat, TdcCommand::AngleOnBow(aob_sent)),
            tdc(boat, TdcCommand::TargetSpeed(speed_sent)),
            tdc(boat, TdcCommand::Depth(4.0)),
            tdc(boat, TdcCommand::Pistol(Pistol::Impact)),
            tdc(boat, TdcCommand::Tube(0)),
            // Open the tube's door while the data goes in (`Q`), so the shot leaves on the
            // fire order with the solution of that moment.
            Order {
                unit: boat,
                command: Command::Weapons(WeaponsCommand::TubeDoor {
                    tube: 0,
                    open: true,
                }),
            },
        ],
        &mut events,
    );
    run_for(&mut state, 9.0, &mut events);
    assert!(
        state.weapons.tubes(boat)[0].door >= 1.0,
        "tube 0's door is open before the shot"
    );
    let from = events.len();
    step(&mut state, &[tdc(boat, TdcCommand::Fire)], &mut events);
    let fired = events[from..]
        .iter()
        .find_map(|e| match e.kind {
            SimEventKind::TorpedoFired { torpedo, .. } => Some(torpedo),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "tube 0 fired: tdc {:?}, events {:?}, alive {}, keel {:.1} m",
                state.tdc.get(boat),
                events
                    .iter()
                    .filter(|e| !matches!(e.kind, SimEventKind::OrderAcknowledged { .. }))
                    .take(12)
                    .collect::<Vec<_>>(),
                state.units[boat.index()].alive,
                state.bodies[boat.index()].depth()
            )
        });
    let mut hit = false;
    for _ in 0..20 * 900 {
        let n = events.len();
        step(&mut state, &[], &mut events);
        let end = events[n..].iter().find_map(|e| match e.kind {
            SimEventKind::TorpedoHit {
                torpedo, target, ..
            } if torpedo == fired => Some(target == merchant),
            SimEventKind::TorpedoRanOut { torpedo } | SimEventKind::TorpedoDud { torpedo, .. }
                if torpedo == fired =>
            {
                Some(false)
            }
            _ => None,
        });
        if let Some(h) = end {
            hit = h;
            break;
        }
    }
    Attack {
        hit,
        sent: (range, aob_sent.to_degrees(), speed_sent / KNOT),
        truth,
    }
}

/// Error band of the manual attack (our choice; the history notes give no figure for
/// attack data errors): range ±10 %, AOB ±10° (the manual: visual AOB estimates are "quite
/// inaccurate"), speed ±1 kn.
const BAND: Errors = Errors {
    range: 0.10,
    aob: 10.0 * PI / 180.0,
    speed: 1.0 * KNOT,
};

#[test]
#[ignore]
fn real_tdc_slice_manual_attack_hits_within_the_error_band() {
    let outs = par_sets(|label, vfs| {
        let t0 = Instant::now();
        let base = mission::slice_scenario(vfs, 7)
            .expect("slice scenario")
            .state;
        // Attack 0: the measured data alone; then corners and random points of the band.
        let n = 40u64;
        let ks: Vec<u64> = (0..=n).collect();
        let mut attacks = par_map(&ks, |&k| {
            let e = if k == 0 {
                Errors::default()
            } else {
                let k = k - 1;
                Errors {
                    range: BAND.range * (2.0 * uniform(k, 1) - 1.0),
                    aob: BAND.aob * (2.0 * uniform(k, 2) - 1.0),
                    speed: BAND.speed * (2.0 * uniform(k, 3) - 1.0),
                }
            };
            manual_attack(&base, 7, e)
        })
        .into_iter();
        let a = attacks.next().expect("the measured attack");
        let mut out = format!(
            "{label}: measured range {:.0} m, AOB {:.0}°, speed {:.1} kn; truth {:.0} m, {:.0}°, {:.1} kn; hit {}\n",
            a.sent.0, a.sent.1, a.sent.2, a.truth.0, a.truth.1, a.truth.2, a.hit
        );
        assert!(a.hit, "{label}: the measured attack hits");
        let hits = attacks.filter(|a| a.hit).count();
        let rate = hits as f64 / n as f64;
        out.push_str(&format!(
            "{label}: {hits}/{n} single shots hit with errors within range ±10 %, AOB ±10°, speed ±1 kn ({:.1} s)\n",
            t0.elapsed().as_secs_f64()
        ));
        assert!(rate >= 0.5, "{label}: hit rate {rate:.2} within the band");
        out
    });
    for out in outs {
        print!("{out}");
    }
}

/// A light scenario with the data's torpedo class `class`: the boat at the origin heading
/// north, a stopped 120 m merchant 800 m ahead, her hull `off_square` radians off a square
/// (broadside) hit.
fn shooting_range(class: UnitClass, off_square: f64) -> (SimState, UnitId) {
    let mut state = SimState::new(1);
    let mut sub = SubmarineParams::default();
    sub.ship.hull = HullDims {
        length: 67.0,
        beam: 6.0,
        draught: 4.8,
    };
    let boat_class = state.add_class(UnitClass {
        name: "Boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(sub),
    });
    state.weapons.register_fit(
        "Boat",
        SubmarineFit {
            unit: "boat".into(),
            class_name: "Boat".into(),
            fore_tubes: 1,
            aft_tubes: 0,
            kinds: vec![class],
            tubes: vec![Some(0)],
            fore_reserve: vec![],
            aft_reserve: vec![],
            fore_external: vec![],
            aft_external: vec![],
            fore_reload_seconds: 600.0,
            aft_reload_seconds: 600.0,
            transfer_seconds: 600.0,
            eject_seconds: opensh_sim::weapons::EJECT_SECONDS,
            salvos: Vec::new(),
            slots: Default::default(),
        },
    );
    let ship_class = state.add_class(UnitClass {
        name: "Merchant".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 120.0,
                beam: 16.0,
                draught: 7.0,
            },
            ..ShipParams::default()
        }),
    });
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        boat_class,
        true,
        Body::default(),
    );
    state.spawn(
        "merchant",
        UnitKind::Ship,
        Side::Allies,
        ship_class,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, -800.0),
            heading: PI / 2.0 - off_square,
            ..Body::default()
        },
    );
    (state, boat)
}

/// Failed torpedoes among `n` shots (duds + prematures + misses) on `date`, with the
/// realism switch `DudTorpedoes` as `duds`.
fn failures(
    base: &SimState,
    boat: UnitId,
    date: u32,
    (pistol, depth): (Pistol, f64),
    duds: bool,
    n: u64,
) -> u32 {
    let mut failed = 0;
    for i in 0..n {
        let mut state = base.clone();
        state.seed = 0xC0FFEE ^ (i * 7919) ^ u64::from(date);
        state.realism.dud_torpedoes = duds;
        state.weapons.config.date = Some(date);
        let mut events = Vec::new();
        step(
            &mut state,
            &[
                tdc(boat, TdcCommand::Pistol(pistol)),
                Order {
                    unit: boat,
                    command: Command::Fire {
                        tube: 0,
                        course: 0.0,
                        depth,
                        speed_setting: 0,
                    },
                },
            ],
            &mut events,
        );
        let mut hit = false;
        for _ in 0..20 * 200 {
            let n = events.len();
            step(&mut state, &[], &mut events);
            if events[n..]
                .iter()
                .any(|e| matches!(e.kind, SimEventKind::TorpedoHit { .. }))
            {
                hit = true;
                break;
            }
            if events[n..].iter().any(|e| {
                matches!(
                    e.kind,
                    SimEventKind::TorpedoDud { .. }
                        | SimEventKind::TorpedoRanOut { .. }
                        | SimEventKind::TorpedoPremature { .. }
                )
            }) {
                break;
            }
        }
        if !hit {
            failed += 1;
        }
    }
    failed
}

/// The dated failure model (`weapons::reliability`; twoteam/behaviour_spec_two_team.md 2.6,
/// 2.7 (A)): the impact pistol fails 1/100 within 40° of square to the face it strikes,
/// 1/3 (the early group: the T I family before 1 July 1943, the T II always) or 1/20 (the
/// T I family from then on) between 40° and 69°, always beyond; the angle is taken to the
/// face of the target's collision shape it strikes (2.20 (A); here the stand-in's hull box,
/// its side). Cases: (date, degrees off square, `DudTorpedoes`, lowest and highest share
/// failing over 200 shots for the G7a (T I) and for the G7e (T II), binomial spread
/// included).
#[allow(clippy::type_complexity)]
const CASES: [(u32, f64, bool, [(f64, f64); 2]); 7] = [
    (19410615, 0.0, true, [(0.0, 0.06); 2]),
    (19410615, 55.0, true, [(0.22, 0.45); 2]),
    (19410615, 80.0, true, [(0.98, 1.0); 2]),
    (19430915, 0.0, true, [(0.0, 0.06); 2]),
    // From July 1943 the T I family is in the middle group; the T II stays early.
    (19430915, 55.0, true, [(0.01, 0.12), (0.22, 0.45)]),
    (19430915, 80.0, true, [(0.98, 1.0); 2]),
    // The switch off: a quarter of the rates (1/12 early in the middle band).
    (19410615, 55.0, false, [(0.03, 0.16); 2]),
];

/// One independent batch of shots of the dud-rate test.
#[derive(Clone, Copy)]
enum Job {
    /// Impact pistol at 4 m, case `CASES[i]`, torpedo class `k`.
    Impact(usize, usize),
    /// Magnetic pistol at 8.5 m in a calm sea, `[19410615, 19430915][i]`, torpedo class `k`.
    Magnetic(usize, usize),
}

#[test]
#[ignore]
fn real_tdc_slow_dud_rates_by_period_and_angle() {
    const NAMES: [&str; 2] = ["G7a_TI", "G7e_TII"];
    const MAGNETIC_DATES: [u32; 2] = [19410615, 19430915];
    let outs = par_sets(|label, vfs| {
        let t0 = Instant::now();
        let classes = load_torpedo_classes(vfs).expect("torpedo classes");
        let class_of = |k: usize| {
            classes
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(NAMES[k]))
                .unwrap_or_else(|| panic!("{label}: {}", NAMES[k]))
                .clone()
        };
        let n = 200;
        let mut jobs = Vec::new();
        for k in 0..NAMES.len() {
            jobs.extend((0..CASES.len()).map(|i| Job::Impact(k, i)));
            jobs.extend((0..MAGNETIC_DATES.len()).map(|i| Job::Magnetic(k, i)));
        }
        // The failed shots of every batch, in job order.
        let failed = par_map(&jobs, |&job| match job {
            Job::Impact(k, i) => {
                let (date, off, duds, _) = CASES[i];
                let (base, boat) = shooting_range(class_of(k), off.to_radians());
                failures(&base, boat, date, (Pistol::Impact, 4.0), duds, n)
            }
            Job::Magnetic(k, i) => {
                let (base, boat) = shooting_range(class_of(k), 0.0);
                failures(
                    &base,
                    boat,
                    MAGNETIC_DATES[i],
                    (Pistol::Magnetic, 8.5),
                    true,
                    n,
                )
            }
        });
        let mut failed = failed.into_iter();
        let mut out = String::new();
        for (k, name) in NAMES.into_iter().enumerate() {
            let mut line = format!("{label} {name} impact @4 m:");
            for (date, off, duds, bounds) in CASES {
                let (lo, hi) = bounds[k];
                let failed = failed.next().expect("a batch per case");
                let rate = f64::from(failed) / n as f64;
                line.push_str(&format!(
                    " {date} {off:.0}°{}: {:.1} %",
                    if duds { "" } else { " (off)" },
                    rate * 100.0
                ));
                assert!(
                    (lo..=hi).contains(&rate),
                    "{label} {name} {date} {off}° duds {duds}: {rate:.3} outside {lo}..{hi}"
                );
            }
            out.push_str(&format!("{line}\n"));
            // The magnetic pistol under the keel in a calm sea (premature 2 % / 1 %, fails to
            // sense 10 % / 5 %): printed, not bounded.
            let mut line = format!("{label} {name} magnetic @8.5 m, calm:");
            for date in MAGNETIC_DATES {
                let failed = failed.next().expect("a batch per date");
                line.push_str(&format!(
                    " {date}: {:.1} %",
                    f64::from(failed) / n as f64 * 100.0
                ));
            }
            out.push_str(&format!("{line}\n"));
        }
        out.push_str(&format!("{label}: {:.1} s\n", t0.elapsed().as_secs_f64()));
        out
    });
    for out in outs {
        print!("{out}");
    }
}

#[test]
#[ignore]
fn real_tdc_notepad_ranges_from_the_data_masts() {
    for (label, vfs) in data_sets() {
        let base = mission::slice_scenario(&vfs, 1).expect("slice").state;
        let merchant = base
            .ids()
            .find(|&u| base.units[u.index()].kind == UnitKind::Ship)
            .unwrap();
        let ClassParams::Ship(p) = &base.class_of(merchant).params else {
            panic!("ship");
        };
        let mast = p.mast.expect("the slice merchant's cfg has a mast");
        let range =
            DVec2::new(0.0, 0.0).distance(solve::plane(base.bodies[merchant.index()].position));
        let alpha = notepad::masthead_angle(mast, range);
        let marks = alpha / reticle::PERISCOPE_HIGH.0;
        println!(
            "{label}: slice merchant mast {mast} m at {range:.0} m: {:.3}° = {marks:.2} small marks at 6×",
            alpha.to_degrees()
        );
        assert!(mast > 5.0 && marks > 0.5);
    }
}
