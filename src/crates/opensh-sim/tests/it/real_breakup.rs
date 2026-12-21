//! Real-data tests for hull break-up: the keel zones (`Zones.cfg` `Category=Keel`),
//! their `.zon` boxes and the hidden hull halves of every merchant class, and whether one
//! torpedo breaks the keel amidships and at the stern. Ignored by default; run from `src/`
//! with `cargo test -p opensh-sim --release --test real_breakup -- --ignored --nocapture`.

use glam::DVec3;
use opensh_sim::ai::{Route, Waypoint};
use opensh_sim::damage::LossMode;
use opensh_sim::damage::flotation::{self, Blast, FloatPlan, FloatTable, Reach, Strain, ZoneWater};
use opensh_sim::damage::keel::{self, KeelTable, Section};
use opensh_sim::data::UnitCatalog;
use opensh_sim::state::ClassParams;
use opensh_sim::weapons::WeaponsCommand;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, UnitId, UnitKind, step,
};
use opensh_testkit::data_sets;
use opensh_vfs::Vfs;

/// The stock torpedo warhead (damage-model units).
const TORPEDO: f64 = 2000.0;

#[test]
#[ignore]
fn real_breakup_merchant_sections() {
    for (label, vfs) in data_sets() {
        let table = KeelTable::load(&vfs);
        let mut names: Vec<_> = table
            .zones
            .iter()
            .map(|(id, z)| {
                format!(
                    "{id} {} hp {} x{} crit {}",
                    z.name, z.hit_points, z.multiplier, z.critical_chance
                )
            })
            .collect();
        names.sort();
        println!(
            "{label}: {} keel zones: {}",
            table.zones.len(),
            names.join("; ")
        );
        assert!(!table.zones.is_empty(), "{label}: no keel zones");
        let catalog = UnitCatalog::build(&vfs);
        let (mut merchants, mut halves, mut keeled, mut mid_breaks, mut stern_breaks) =
            (0, 0, 0, 0, 0);
        for e in catalog
            .entries()
            .iter()
            .filter(|e| e.kind == UnitKind::Ship)
        {
            let Ok(class) = catalog.load(&vfs, &e.class_name) else {
                continue;
            };
            let ClassParams::Ship(p) = &class.params else {
                continue;
            };
            if p.is_warship() {
                continue;
            }
            merchants += 1;
            let k = keel::keel_of(&vfs, &table, &class.model);
            let l = p.hull.length;
            let (b, t) = (p.hull.beam, p.hull.draught);
            if k.break_z.is_some() {
                halves += 1;
            }
            if k.has_keel() {
                keeled += 1;
            }
            // A torpedo 4 m under the waterline at the starboard side, amidships and at
            // 0.4 L aft (model space: −Z bow, the waterline at y = 0).
            let mid = DVec3::new(0.5 * b, -4.0f64.min(t), 0.0);
            let stern = DVec3::new(0.5 * b, -4.0f64.min(t), 0.4 * l);
            let s_mid = k.strain(mid, TORPEDO).map_or(0.0, |(_, r)| r);
            let s_stern = k.strain(stern, TORPEDO).map_or(0.0, |(_, r)| r);
            mid_breaks += usize::from(s_mid >= 1.0);
            stern_breaks += usize::from(s_stern >= 1.0);
            let span = |s: Section| {
                let bx: Vec<_> = k.boxes.iter().filter(|x| x.section == s).collect();
                if bx.is_empty() {
                    return "-".to_string();
                }
                let lo = bx
                    .iter()
                    .map(|x| x.centre.z - x.half.z)
                    .fold(f64::MAX, f64::min);
                let hi = bx
                    .iter()
                    .map(|x| x.centre.z + x.half.z)
                    .fold(f64::MIN, f64::max);
                format!("{} boxes z {lo:.0}..{hi:.0}", bx.len())
            };
            let sections: Vec<String> = k
                .sections
                .iter()
                .map(|s| format!("{:?} {:.0}..{:.0}", s.section, s.z_fore, s.z_aft))
                .collect();
            println!(
                "  {:<14} L {:>5.1} m {:>6.0} t: halves [{}] break z {}; keel fore {}, aft {}, whole {}; torpedo strain amidships {:.2}, stern {:.2}",
                e.class_name,
                l,
                p.mass / 1000.0,
                sections.join(", "),
                k.break_z.map_or("-".into(), |z| format!("{z:.1}")),
                span(Section::Fore),
                span(Section::Aft),
                span(Section::Whole),
                s_mid,
                s_stern,
            );
        }
        println!(
            "{label}: {merchants} merchant classes, {halves} with hull halves, {keeled} with keel boxes; one torpedo breaks {mid_breaks} amidships, {stern_breaks} at 0.4 L aft"
        );
        assert!(merchants > 0 && halves > 0 && keeled > 0, "{label}");
    }
}

/// The attack: the boat stopped heading north, a stock C2 crossing from
/// west to east at 7 kn about 500 m ahead, one torpedo from tube 1 straight ahead.
/// The merchant starts at `start_x` metres east of the torpedo's track once the boat has
/// opened tube 1's door (`Q`, [`opensh_sim::weapons::DOOR_SECONDS`]), so the shot leaves on the fire order.
/// Returns the state, the boat and the merchant.
fn observed_attack(vfs: &Vfs, start_x: f64) -> (opensh_sim::SimState, UnitId, UnitId) {
    let mut state = opensh_sim::mission::slice_scenario(vfs, 1)
        .expect("slice scenario")
        .state;
    let boat = state
        .ids()
        .find(|&id| state.units[id.index()].kind == UnitKind::Submarine);
    let ship = state
        .ids()
        .find(|&id| state.units[id.index()].kind == UnitKind::Ship);
    let (boat, ship) = (boat.expect("boat"), ship.expect("merchant"));
    let mut events = Vec::new();
    step(
        &mut state,
        &[Order {
            unit: boat,
            command: Command::Weapons(WeaponsCommand::TubeDoor {
                tube: 0,
                open: true,
            }),
        }],
        &mut events,
    );
    while state.weapons.tubes(boat)[0].door < 1.0 {
        step(&mut state, &[], &mut events);
    }
    let speed = 7.0 * KNOT;
    let start = DVec3::new(start_x, 0.0, -RANGE);
    let b = &mut state.bodies[ship.index()];
    b.position = start;
    b.heading = std::f64::consts::FRAC_PI_2;
    b.speed = speed;
    let far = start + DVec3::new(60_000.0, 0.0, 0.0);
    state
        .ai
        .set_route(ship, Route::new(vec![Waypoint::new(far, speed)], speed));
    (state, boat, ship)
}

const KNOT: f64 = 1852.0 / 3600.0;
/// Range of the merchant's track ahead of the boat (m).
const RANGE: f64 = 500.0;

fn fire(boat: UnitId) -> Order {
    Order {
        unit: boat,
        command: Command::Fire {
            tube: 0,
            course: 0.0,
            depth: 3.0,
            speed_setting: 0,
        },
    }
}

/// The observed attack on a stock C2: one contact torpedo amidships. The aim is checked
/// (the hit within 10 m of midships); the outcome is the flotation zones' rule, where a
/// contact hit at the seam breaks her only now and then (a seeded roll, about 9 % for the
/// C2; `real_breakup_contact_against_magnetic`). Unbroken, she floods slowly and is still
/// afloat 180 s after the shot (as in `real_breakup_flotation_survey`); broken, she is lost
/// within 4 s of the hit, the wreck lies level 40 s later and goes under 80-120 s after the
/// shot (observed: nearly gone 80 s after the shot). Measured: hit 31.9 s after the shot,
/// 0.7 m from midships, break odds 0.09 against the draw 0.10, so unbroken.
#[test]
#[ignore]
fn real_breakup_one_torpedo_amidships_on_a_c2() {
    let Some((_, vfs)) = data_sets().into_iter().find(|(l, _)| *l == "stock") else {
        return;
    };
    // Run 1: the torpedo's time to the merchant's track (the merchant far away).
    let (mut state, boat, ship) = observed_attack(&vfs, -1.0e6);
    let mut events = Vec::new();
    let shot = state.tick.seconds();
    step(&mut state, &[fire(boat)], &mut events);
    let torpedo = events
        .iter()
        .find_map(|e| match e.kind {
            SimEventKind::TorpedoFired { torpedo, .. } => Some(torpedo),
            _ => None,
        })
        .expect("torpedo fired");
    let mut lead = None;
    for _ in 0..20 * 120 {
        step(&mut state, &[], &mut events);
        // The near side of the merchant's hull (half its beam short of the track).
        if state.bodies[torpedo.index()].position.z <= -RANGE + 10.0 {
            lead = Some(state.tick.seconds() - shot);
            break;
        }
    }
    let lead = lead.expect("torpedo reached the track");
    assert!(state.units[ship.index()].alive);
    // Run 2: the merchant's midships aimed at the torpedo's track at 7 kn; the alarmed
    // merchant speeds up, so run 3 corrects its start by run 2's miss along the hull.
    let first = attack(&vfs, -7.0 * KNOT * lead);
    let along = first.hit.map_or(0.0, |(_, a)| a);
    let o = attack(&vfs, -7.0 * KNOT * lead + along);
    let (t_hit, along) = o.hit.expect("the torpedo hit the merchant");
    println!(
        "torpedo {lead:.1} s to the track; hit {t_hit:.1} s after the shot, {along:+.1} m from midships, merchant at {:.1} kn; lost {:?} s after the shot ({:?}); at loss + 40 s y, pitch, roll {:?}; deck under {:?} s, mast under {:?} s after the shot",
        o.speed_kn, o.lost, o.mode, o.level_at_40, o.deck_under, o.mast_under,
    );
    assert!(along.abs() < 10.0, "hit {along} m from midships");
    if o.mode != Some(LossMode::Break) {
        assert!(o.lost.is_none(), "lost unbroken: {:?} {:?}", o.lost, o.mode);
        return;
    }
    let t_lost = o.lost.expect("the merchant was lost");
    assert!(
        t_lost - t_hit <= 4.0,
        "lost {} s after the hit",
        t_lost - t_hit
    );
    // The sections roll over and go under on their own (drawn); the wreck's reference
    // stays level at the surface meanwhile, then goes down.
    let (y40, p40, r40) = o.level_at_40.expect("ran 40 s past the loss");
    assert!(
        y40.abs() < 1.0 && p40.abs() < 2.0 && r40.abs() < 2.0,
        "{:?}",
        o.level_at_40
    );
    let under = o.deck_under.expect("the wreck went under");
    assert!(
        (80.0..=120.0).contains(&under),
        "deck under {under} s after the shot"
    );
}

/// What became of the merchant in [`attack`] (seconds after the shot).
#[derive(Debug, Default)]
struct Outcome {
    hit: Option<(f64, f64)>,
    speed_kn: f64,
    lost: Option<f64>,
    mode: Option<LossMode>,
    level_at_40: Option<(f64, f64, f64)>,
    deck_under: Option<f64>,
    mast_under: Option<f64>,
}

/// The observed attack with the merchant starting at `start_x`; 180 s from the shot.
fn attack(vfs: &Vfs, start_x: f64) -> Outcome {
    let (mut state, boat, ship) = observed_attack(vfs, start_x);
    let mut events = Vec::new();
    let shot = state.tick.seconds();
    step(&mut state, &[fire(boat)], &mut events);
    let dims = state.damage.hull(ship).expect("hull");
    let mut o = Outcome::default();
    for _ in 0..20 * 180 {
        let n = events.len();
        step(&mut state, &[], &mut events);
        let now = state.tick.seconds() - shot;
        let b = state.bodies[ship.index()];
        for e in &events[n..] {
            match e.kind {
                SimEventKind::TorpedoHit {
                    target, position, ..
                } if target == ship && o.hit.is_none() => {
                    o.hit = Some((now, (position - b.position).dot(b.forward())));
                    o.speed_kn = b.speed / KNOT;
                }
                SimEventKind::Sunk { unit } if unit == ship => {
                    o.lost.get_or_insert(now);
                }
                _ => {}
            }
        }
        let Some(lost) = o.lost else { continue };
        if o.level_at_40.is_none() && now >= lost + 40.0 {
            o.level_at_40 = Some((b.position.y, b.pitch.to_degrees(), b.roll.to_degrees()));
        }
        if o.deck_under.is_none() && b.position.y + dims.freeboard() < 0.0 {
            o.deck_under = Some(now);
        }
        if o.mast_under.is_none() && b.position.y + dims.height < 0.0 {
            o.mast_under = Some(now);
        }
    }
    o.mode = state.damage.loss_mode(ship);
    o
}

/// The chance that one warhead of the set's mean effect at model-space `at` breaks a whole
/// ship of `plan` in two, `length` m long: the plain blast, and the square hit on the
/// critical zone it lands in at that zone's chance (armour bars left out: the warhead
/// pierces the merchants' zones).
fn break_chance(plan: &FloatPlan, at: DVec3, effect: f64, length: f64) -> f64 {
    let Some(seam) = plan.seam else {
        return 0.0;
    };
    let odds = |multiplier: f64, stretch: f64| {
        let mut zones = vec![ZoneWater::default(); plan.boxes.len()];
        let blast = Blast {
            at,
            effect: effect * multiplier,
            reach: plan.reach,
            stretch,
        };
        let load = flotation::strike(plan, &mut zones, blast, |q| q.y < 0.0, |_| 0.0);
        let past = (blast.effect - plan.hull_points).max(0.0);
        let strain = Strain {
            at,
            effect: blast.effect,
            load: load + past,
            spent: past / plan.hull_points,
            settled: 0.0,
        };
        flotation::break_odds(&strain, seam, length)
    };
    let plain = odds(1.0, 1.0);
    match plan.struck_zone(at) {
        Some((_, z)) if z.critical_chance > 0.0 => {
            let c = z.critical_chance;
            (1.0 - c) * plain + c * odds(z.multiplier, 10.0 * z.multiplier)
        }
        _ => plain,
    }
}

/// Break statistics per data set by the flotation zones' rule: one warhead on contact
/// amidships (4 m down at the side) against one fired under the keel amidships (it goes
/// off where the hull's lowest zone lies above it), on every merchant class whose hull
/// halves and zones the data has. The rule's outcome: a contact hit amidships breaks a
/// merchant only now and then; the shot under the keel lands on the keel and breaks the
/// classes whose keel is critical often (the packs' small merchants nearly always); stock's
/// keels are critical at 5 % with five times the blast.
#[test]
#[ignore]
fn real_breakup_contact_against_magnetic() {
    for (label, vfs) in data_sets() {
        let table = KeelTable::load(&vfs);
        let floats = FloatTable::load(&vfs);
        let reach = Reach::load(&vfs);
        let effect = table.scale.torpedo_effect;
        let catalog = UnitCatalog::build(&vfs);
        let (mut halved, mut contact, mut magnetic) = (0usize, 0.0, 0.0);
        let (mut small, mut small_magnetic) = (0usize, 0.0);
        for e in catalog
            .entries()
            .iter()
            .filter(|e| e.kind == UnitKind::Ship)
        {
            let Ok(class) = catalog.load(&vfs, &e.class_name) else {
                continue;
            };
            let ClassParams::Ship(p) = &class.params else {
                continue;
            };
            if p.is_warship() {
                continue;
            }
            let k = keel::keel_of(&vfs, &table, &class.model);
            let Some(plan) = flotation::plan_of(&vfs, &floats, &class.model, reach, k.break_z)
            else {
                continue;
            };
            let Some(seam) = plan.seam else { continue };
            halved += 1;
            let (b, t, l) = (p.hull.beam, p.hull.draught, p.hull.length);
            let side = DVec3::new(0.5 * b, -4.0f64.min(t), seam);
            let under = plan.bottom_above(DVec3::new(0.0, -t - 1.5, seam), t);
            let c = break_chance(&plan, side, effect, l);
            let m = break_chance(&plan, under, effect, l);
            contact += c;
            magnetic += m;
            // Small merchants: under 4000 t (*our band*).
            if p.mass < 4.0e6 {
                small += 1;
                small_magnetic += m;
            }
        }
        let mean = |s: f64, n: usize| s / n.max(1) as f64;
        println!(
            "{label}: {halved} merchant classes with halves and zones; one torpedo at the seam breaks them at {:.1} % on contact, {:.1} % under the keel; small (under 4000 t): {:.1} % under the keel over {small}",
            100.0 * mean(contact, halved),
            100.0 * mean(magnetic, halved),
            100.0 * mean(small_magnetic, small),
        );
        assert!(halved > 0, "{label}");
        assert!(mean(contact, halved) <= 0.15, "{label}: contact breaks");
        assert!(
            mean(magnetic, halved) >= mean(contact, halved),
            "{label}: under the keel"
        );
    }
}

/// What became of a C2 after one hit (seconds after the hit).
#[derive(Debug, Default)]
struct HitOutcome {
    lost: Option<f64>,
    mode: Option<LossMode>,
    /// Sinkage (m) and list (degrees) at 1, 5, 10, 20, 30, 45 and 60 min.
    timeline: Vec<(f64, f64, f64)>,
    max_list: f64,
    cargo_exploded: bool,
    /// Share of the reserve buoyancy her flooded zones hold at the end (0..1).
    held: f64,
}

/// A stopped C2 of the data set (`KLS`, the observed merchant) with the data's keel and
/// burn zones, hit once amidships on her starboard side: a contact torpedo 4 m down, or
/// (`magnetic`) one detonating 1.5 m under her keel. `cargo` is the mission's `CargoInt`
/// (0 freight, 1 ammunition). Runs `seconds`.
fn hit_c2(vfs: &Vfs, magnetic: bool, cargo: i64, seed: u64, seconds: f64) -> HitOutcome {
    hit_ship(vfs, "KLS", &[(0.0, magnetic)], cargo, seed, seconds)
}

/// A stopped ship of class `name` with the data's keel, flotation and burn zones, hit at
/// once by torpedoes at `hits` (metres forward of midships; `true`: under her keel, 1.5 m
/// below it, else on contact 4 m down on her starboard side). `cargo` is the mission's
/// `CargoInt` (0 freight, 1 ammunition). Runs `seconds`.
fn hit_ship(
    vfs: &Vfs,
    name: &str,
    hits: &[(f64, bool)],
    cargo: i64,
    seed: u64,
    seconds: f64,
) -> HitOutcome {
    let catalog = UnitCatalog::build(vfs);
    let class = catalog.load(vfs, name).expect("ship class");
    let mut state = SimState::new(seed);
    let cid = state.add_class(class);
    let ship = state.spawn(
        name,
        UnitKind::Ship,
        Side::Allies,
        cid,
        false,
        Body {
            heading: std::f64::consts::FRAC_PI_2,
            ..Body::default()
        },
    );
    state.units[ship.index()].cargo = Some(cargo);
    keel::equip(vfs, &mut state);
    opensh_sim::fire::equip(vfs, &mut state);
    let body = state.bodies[ship.index()];
    let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let hull = state.damage.hull(ship).expect("hull");
    let mut events = Vec::new();
    for &(along, magnetic) in hits {
        let ahead = body.position + body.forward() * along;
        let position = if magnetic {
            ahead - DVec3::Y * (hull.draft + 1.5)
        } else {
            ahead + right * hull.beam / 2.0 - DVec3::Y * 4.0
        };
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
                strength: TORPEDO,
            },
        });
        if magnetic {
            events.push(SimEvent {
                tick: state.tick,
                kind: SimEventKind::TorpedoUnderKeel {
                    torpedo: ship,
                    target: ship,
                },
            });
        }
    }
    let mut o = HitOutcome::default();
    let marks = [60.0, 300.0, 600.0, 1200.0, 1800.0, 2700.0, 3600.0];
    let start = state.tick.seconds();
    for _ in 0..(seconds * 20.0) as u64 {
        let n = events.len();
        step(&mut state, &[], &mut events);
        let now = state.tick.seconds() - start;
        for e in &events[n..] {
            match e.kind {
                SimEventKind::Sunk { unit } if unit == ship => {
                    o.lost.get_or_insert(now);
                }
                SimEventKind::CargoExploded { unit, .. } if unit == ship => {
                    o.cargo_exploded = true;
                }
                _ => {}
            }
        }
        if let Some(p) = state.damage.posture(ship)
            && o.lost.is_none()
        {
            o.max_list = o.max_list.max(p.list.to_degrees().abs());
            if marks.get(o.timeline.len()).is_some_and(|&m| now >= m) {
                o.timeline
                    .push((now / 60.0, p.sinkage, p.list.to_degrees()));
            }
        }
        if o.lost.is_some_and(|t| now > t + 5.0) {
            break;
        }
    }
    o.mode = state.damage.loss_mode(ship);
    o.held = state.damage.keel.plan(ship).map_or(0.0, |p| {
        flotation::held(&p, state.damage.flotation_zones(ship))
    });
    o
}

/// The flotation zones' outcome per data set for merchants of three sizes and two escorts:
/// one contact hit amidships, one under the keel, two and three contact hits (printed:
/// when she was lost and how, the share of her reserve her zones hold after 30 min). The
/// rule's outcome: one contact hit on a medium merchant leaves her afloat, holding about a
/// fifth of her reserve; three spend her hit points and she fills everywhere.
#[test]
#[ignore]
fn real_breakup_flotation_survey() {
    let cases: [(&str, &[(f64, bool)]); 4] = [
        ("one contact", &[(0.0, false)]),
        ("under the keel", &[(0.0, true)]),
        ("two contact", &[(0.0, false), (-20.0, false)]),
        (
            "three contact",
            &[(-20.0, false), (0.0, false), (20.0, false)],
        ),
    ];
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        for name in ["KSS", "KLS", "LL", "COFlower", "COFlowerV2", "DDFletcher"] {
            if catalog.load(&vfs, name).is_err() {
                continue;
            }
            let row: Vec<String> = cases
                .iter()
                .map(|(what, hits)| {
                    let o = hit_ship(&vfs, name, hits, 0, 11, 1800.0);
                    format!(
                        "{what}: {} {:?} held {:.0} %",
                        o.lost
                            .map_or("afloat".into(), |t| format!("lost {:.1} min", t / 60.0)),
                        o.mode,
                        100.0 * o.held
                    )
                })
                .collect();
            println!("{label} {name}: {}", row.join("; "));
        }
        let one = hit_c2(&vfs, false, 0, 11, 1800.0);
        assert!(one.lost.is_none(), "{label}: {one:?}");
        if label != "stock" {
            assert!(one.held > 0.1, "{label}: {one:?}");
        }
        let three = hit_ship(
            &vfs,
            "KLS",
            &[(-20.0, false), (0.0, false), (20.0, false)],
            0,
            11,
            1800.0,
        );
        assert!(three.lost.is_some(), "{label}: {three:?}");
    }
}

/// The C2 through the whole damage path, per data set: contact amidships with freight and
/// with ammunition aboard, and under the keel (a few seeds each, 120 s; a run ends 5 s
/// after she is lost, so a broken hull's zones have little time to fill).
#[test]
#[ignore]
fn real_breakup_c2_contact_cargo_magnetic() {
    for (label, vfs) in data_sets() {
        let runs = 6;
        let mut row = Vec::new();
        for (name, magnetic, cargo) in [
            ("contact, freight", false, 0),
            ("contact, ammunition", false, 1),
            ("under the keel", true, 0),
        ] {
            let (mut broken, mut cooked, mut held) = (0, 0, 0.0);
            for seed in 0..runs {
                let o = hit_c2(&vfs, magnetic, cargo, 40 + seed, 120.0);
                broken += usize::from(o.mode == Some(LossMode::Break));
                cooked += usize::from(o.cargo_exploded);
                held += o.held / runs as f64;
            }
            println!(
                "{label} C2 {name}: broken {broken} of {runs}, cargo exploded {cooked} of {runs}, zones hold {:.0} % of her reserve",
                100.0 * held
            );
            row.push((broken, cooked, held));
        }
        // Contact with freight breaks her only now and then, in every set; the shot under
        // the keel holes more zones (both sides' bottoms and the keel) than a contact hit.
        assert!(row[0].0 <= 2, "{label}: contact with freight");
        assert!(row[2].2 > row[0].2, "{label}: under the keel");
        // With ammunition the hold cooks off; OAE's then breaks the keel.
        assert!(row[1].1 > 0, "{label}: ammunition cooks off");
        if label == "oae" {
            assert!(row[1].0 >= runs as usize - 1, "{label}: ammunition breaks");
        }
    }
}

/// A pack C2 hit once amidships on contact (freight): she lists and settles over many
/// minutes (observer input, 2026-12-12, from play: lists, settles, goes down slowly, often
/// over many minutes, sometimes needing a second torpedo). The timeline is printed.
#[test]
#[ignore]
fn real_breakup_pack_c2_settles_slowly() {
    for (label, vfs) in data_sets().into_iter().filter(|(l, _)| *l != "stock") {
        let o = hit_c2(&vfs, false, 0, 7, 3600.0);
        let marks: Vec<String> = o
            .timeline
            .iter()
            .map(|(m, s, l)| format!("{m:.0} min: sinkage {s:.2} m, list {l:+.1}°"))
            .collect();
        println!(
            "{label} C2, one contact hit amidships: {}; largest list {:.1}°; lost {:?} ({:?})",
            marks.join("; "),
            o.max_list,
            o.lost.map(|t| format!("{:.1} min", t / 60.0)),
            o.mode,
        );
        assert_ne!(o.mode, Some(LossMode::Break), "{label}: broke");
        assert!(o.lost.is_none_or(|t| t >= 600.0), "{label}: lost too soon");
        assert!(o.max_list >= 2.0, "{label}: no list");
        let sink = |k: usize| o.timeline.get(k).map_or(f64::MAX, |x| x.1);
        assert!(sink(1) > sink(0), "{label}: not settling");
    }
}
