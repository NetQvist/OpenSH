//! Real-data tests for hull break-up (ADR 0004): the keel zones (`Zones.cfg` `Category=Keel`),
//! their `.zon` boxes and the hidden hull halves of every merchant class, and whether one
//! torpedo breaks the keel amidships and at the stern. Ignored by default; run from `src/`
//! with `cargo test -p opensh-sim --release --test real_breakup -- --ignored --nocapture`.

use std::path::{Path, PathBuf};

use glam::DVec3;
use opensh_sim::ai::{Route, Waypoint};
use opensh_sim::damage::LossMode;
use opensh_sim::damage::keel::{self, KeelTable, Section};
use opensh_sim::data::UnitCatalog;
use opensh_sim::state::ClassParams;
use opensh_sim::weapons::reliability::UNDER_KEEL_FACTOR;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, UnitId, UnitKind, step,
};
use opensh_vfs::Vfs;

fn data_sets() -> Vec<(&'static str, Vfs)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = std::env::var_os(var) {
            let mut root = PathBuf::from(root);
            if root.is_relative() {
                root = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root);
            }
            out.push((label, Vfs::new([root]).expect("data root readable")));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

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

/// The observed attack (by an agent playing the original stock game, 2026-12-12,
/// `notes/observed/combat/sinking.md`): the boat stopped heading north, a stock C2 crossing from
/// west to east at 7 kn about 500 m ahead, one torpedo from tube 1 straight ahead.
/// The merchant starts at `start_x` metres east of the torpedo's track. Returns the state,
/// the boat and the merchant.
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

#[test]
#[ignore]
fn real_breakup_one_torpedo_breaks_a_c2() {
    let Some((_, vfs)) = data_sets().into_iter().find(|(l, _)| *l == "stock") else {
        return;
    };
    // Run 1: the torpedo's time to the merchant's track (the merchant far away).
    let (mut state, boat, ship) = observed_attack(&vfs, -1.0e6);
    let mut events = Vec::new();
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
            lead = Some(state.tick.seconds());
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
    let t_lost = o.lost.expect("the merchant was lost");
    println!(
        "torpedo {lead:.1} s to the track; hit {t_hit:.1} s after the shot, {along:+.1} m from midships, merchant at {:.1} kn; lost {:.1} s after the hit ({:?}); at loss + 40 s y, pitch, roll {:?}; deck under {:?} s, mast under {:?} s after the shot",
        o.speed_kn,
        t_lost - t_hit,
        o.mode,
        o.level_at_40,
        o.deck_under,
        o.mast_under,
    );
    assert!(along.abs() < 10.0, "hit {along} m from midships");
    assert_eq!(o.mode, Some(LossMode::Break));
    assert!(
        t_lost - t_hit <= 4.0,
        "lost {} s after the hit",
        t_lost - t_hit
    );
    // The sections roll over and go under on their own (drawn); the wreck's reference
    // stays level at the surface meanwhile, then goes down: under within 80–120 s of the
    // shot (observed: nearly gone 80 s after the shot).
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
    step(&mut state, &[fire(boat)], &mut events);
    let dims = state.damage.hull(ship).expect("hull");
    let mut o = Outcome::default();
    for _ in 0..20 * 180 {
        let n = events.len();
        step(&mut state, &[], &mut events);
        let now = state.tick.seconds();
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

/// The magnetic pistol's under-keel blast ([`UNDER_KEEL_FACTOR`] × the warhead).
const UNDER_KEEL: f64 = TORPEDO * UNDER_KEEL_FACTOR;

/// Break statistics per data set: one torpedo on contact amidships (4 m down at the side)
/// against one detonating 1.5 m under the keel amidships (the magnetic pistol), on every
/// merchant class with keel boxes. Owner input (the owner, 2026-12-12, from play): in the
/// mod packs one contact hit amidships rarely breaks a medium merchant; breaking her back
/// mostly comes from a magnetic shot under the keel or a cargo explosion; stock breaks
/// far more often.
#[test]
#[ignore]
fn real_breakup_contact_against_magnetic() {
    for (label, vfs) in data_sets() {
        let table = KeelTable::load(&vfs);
        let catalog = UnitCatalog::build(&vfs);
        let (mut keeled, mut contact, mut magnetic) = (0usize, 0usize, 0usize);
        let (mut medium, mut medium_contact) = (0usize, 0usize);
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
            if !k.has_keel() {
                continue;
            }
            keeled += 1;
            let (b, t) = (p.hull.beam, p.hull.draught);
            let side = DVec3::new(0.5 * b, -4.0f64.min(t), 0.0);
            let keel_bottom = k
                .boxes
                .iter()
                .map(|x| x.centre.y - x.half.y)
                .fold(f64::MAX, f64::min);
            let under = DVec3::new(0.0, keel_bottom - 1.5, 0.0);
            let s_contact = k.strain(side, TORPEDO).map_or(0.0, |(_, r)| r);
            let s_magnetic = k.strain(under, UNDER_KEEL).map_or(0.0, |(_, r)| r);
            contact += usize::from(s_contact >= 1.0);
            magnetic += usize::from(s_magnetic >= 1.0);
            // Medium merchants: 4000-12 000 t (*our band*).
            if (4.0e6..=12.0e6).contains(&p.mass) {
                medium += 1;
                medium_contact += usize::from(s_contact >= 1.0);
            }
        }
        let share = |n: usize, of: usize| n as f64 / of.max(1) as f64;
        println!(
            "{label}: {keeled} merchant classes with keel boxes; one torpedo breaks {contact} ({:.0} %) on contact amidships, {magnetic} ({:.0} %) under the keel; medium (4000-12 000 t): {medium_contact} of {medium} on contact",
            100.0 * share(contact, keeled),
            100.0 * share(magnetic, keeled),
        );
        assert!(keeled > 0, "{label}");
        assert!(share(magnetic, keeled) >= 0.9, "{label}: under-keel breaks");
        if label == "stock" {
            assert!(share(contact, keeled) >= 0.6, "{label}: contact breaks");
        } else {
            assert!(share(contact, keeled) <= 0.35, "{label}: contact breaks");
            assert!(
                share(medium_contact, medium) <= 0.2,
                "{label}: medium merchants"
            );
        }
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
}

/// A stopped C2 of the data set (`KLS`, the observed merchant) with the data's keel and
/// burn zones, hit once amidships on her starboard side: a contact torpedo 4 m down, or
/// (`magnetic`) one detonating 1.5 m under her keel. `cargo` is the mission's `CargoInt`
/// (0 freight, 1 ammunition). Runs `seconds`.
fn hit_c2(vfs: &Vfs, magnetic: bool, cargo: i64, seed: u64, seconds: f64) -> HitOutcome {
    let catalog = UnitCatalog::build(vfs);
    let class = catalog.load(vfs, "KLS").expect("C2 class");
    let mut state = SimState::new(seed);
    let cid = state.add_class(class);
    let ship = state.spawn(
        "C2",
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
    let (position, strength) = if magnetic {
        (body.position - DVec3::Y * (hull.draft + 1.5), UNDER_KEEL)
    } else {
        (
            body.position + right * hull.beam / 2.0 - DVec3::Y * 4.0,
            TORPEDO,
        )
    };
    let mut events = vec![
        SimEvent {
            tick: state.tick,
            kind: SimEventKind::TorpedoHit {
                torpedo: ship,
                target: ship,
                position,
            },
        },
        SimEvent {
            tick: state.tick,
            kind: SimEventKind::Explosion { position, strength },
        },
    ];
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
    o
}

/// The C2 through the whole damage path, per data set: contact amidships with freight and
/// with ammunition aboard, and under the keel (a few seeds each, 120 s).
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
            let (mut broken, mut cooked) = (0, 0);
            for seed in 0..runs {
                let o = hit_c2(&vfs, magnetic, cargo, 40 + seed, 120.0);
                broken += usize::from(o.mode == Some(LossMode::Break));
                cooked += usize::from(o.cargo_exploded);
            }
            println!(
                "{label} C2 {name}: broken {broken} of {runs}, cargo exploded {cooked} of {runs}"
            );
            row.push((broken, cooked));
        }
        // Under the keel she always breaks; stock breaks on contact as observed.
        assert_eq!(row[2].0, runs as usize, "{label}: under the keel");
        if label == "stock" {
            assert_eq!(row[0].0, runs as usize, "{label}: contact");
        } else {
            // The packs: contact with freight rarely (the critical roll only); with
            // ammunition the hold cooks off; OAE's then breaks the keel, GWX's does not.
            assert!(row[0].0 <= 1, "{label}: contact with freight");
            assert!(row[1].1 > 0, "{label}: ammunition cooks off");
            if label == "oae" {
                assert!(row[1].0 >= runs as usize - 1, "{label}: ammunition breaks");
            }
        }
    }
}

/// A pack C2 hit once amidships on contact (freight): she lists and settles over many
/// minutes (owner input, 2026-12-12, from play: lists, settles, goes down slowly, often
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
