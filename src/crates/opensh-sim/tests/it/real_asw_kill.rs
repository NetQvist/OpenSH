//! Real-data group `real_asw_kill`: a dived Type VIIC (the slice scenario's boat) lies
//! still or runs straight ahead at a set depth, and one destroyer of the data that knows
//! where she is (told the datum, sonar on) hunts her by day in a calm sea, with the realism
//! switches for vulnerability and repair time on. Under either escort doctrine the
//! destroyer is never hurt by her own charges. Hard escorts: the extra
//! `realistic_damage_factors` is on too, so the vulnerability switch multiplies the damage
//! to the boat (`damage::vulnerability`), and every case must end with the boat lost to the
//! destroyer's depth charges (a boat does not escape a destroyer that knows where she is
//! just by running ahead). Faithful escorts run pure Faithful (no extra on, so the realism
//! switches only count toward the percentage): over many seeds a boat that only runs ahead
//! is lost at least at [`FAITHFUL_KILL_FLOOR`]'s rate.
//! Run: `OPENSH_DATA=../assets/stock
//! OPENSH_DATA_OAE=../assets/oae OPENSH_DATA_GWX=../assets/gwx cargo test -p opensh-sim
//! --profile realtest --test it real_asw_kill -- --ignored --nocapture` (or
//! `python tools/test.py area asw_kill`).

use std::sync::Arc;

use glam::DVec3;
use opensh_sim::asw::{self, AswLibrary, LauncherKind, escort};
use opensh_sim::data::UnitCatalog;
use opensh_sim::fidelity::{EscortDoctrine, Switch};
use opensh_sim::physics::KNOT;
use opensh_sim::sensors::SensorEnvironment;
use opensh_sim::state::{ClassParams, UnitClass};
use opensh_sim::{Body, Command, Order, Side, SimEventKind, UnitKind, step};
use opensh_vfs::Vfs;

/// Simulated time a case may take at most (s).
const LIMIT: f64 = 90.0 * 60.0;
/// The destroyer's start, this far north of the boat (m).
const START_RANGE: f64 = 2000.0;
/// The boat's heading and course when running (east).
const HEADING: f64 = std::f64::consts::FRAC_PI_2;
/// Ticks a second.
const HZ: u64 = 20;
/// The scenario's seed of the Hard cases (every case the same).
const SEED: u64 = 7;
/// The least share of faithful hunts in which a boat that only runs ahead is lost (*our fit*,
/// listed in `documentation/open-values/weapons.md`): measured 12 of 128 (9.4 %; 2 kn 4 of
/// 32, 4 kn 1, 6 kn 2, top dived speed 5; stock 1942, the DDCClass with K-guns only, the
/// destroyer unhurt in all 128), the floor about 1.5 standard deviations (2.6 points)
/// under it.
const FAITHFUL_KILL_FLOOR: f64 = 0.055;
/// Seeds per faithful case (1, 2, ...).
const FAITHFUL_SEEDS: u64 = 32;

/// The boat's speed in a case.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Speed {
    /// Knots (0: stopped).
    Knots(f64),
    /// The class's maximum submerged speed (its data).
    Max,
}

/// One case: the data set, the date, the boat's keel depth (m) and speed, the escort
/// doctrine and the scenario's seed.
#[derive(Debug, Clone, Copy)]
struct Case {
    set: &'static str,
    date: u32,
    depth: f64,
    speed: Speed,
    doctrine: EscortDoctrine,
    seed: u64,
}

impl Case {
    /// A Hard escorts case on [`SEED`].
    fn hard(set: &'static str, date: u32, depth: f64, speed: Speed) -> Self {
        Case {
            set,
            date,
            depth,
            speed,
            doctrine: EscortDoctrine::Hard,
            seed: SEED,
        }
    }

    fn name(&self) -> String {
        let speed = match self.speed {
            Speed::Knots(k) => format!("{k} kn"),
            Speed::Max => "max submerged".to_owned(),
        };
        format!(
            "{} {} at {} m, {speed}, {} escorts, seed {}",
            self.set, self.date, self.depth, self.doctrine, self.seed
        )
    }
}

/// The destroyer of a set and date: its class and a line describing its fit.
#[derive(Clone)]
struct Destroyer {
    class: UnitClass,
    fit: String,
}

/// What one case came to.
#[derive(Debug, Default)]
struct Outcome {
    /// Skipped, with the reason.
    skipped: Option<String>,
    /// The boat's ordered speed (kn).
    knots: f64,
    /// Seconds to the boat's loss.
    killed: Option<f64>,
    /// The destroyer's first contact by any sensor, its first sonar fix (s).
    contact: Option<f64>,
    sonar: Option<f64>,
    /// Share of the run the sonar held the boat.
    sonar_share: f64,
    /// Runs started (`EscortView::attacks`), `DepthChargesInWater` reports, charges launched.
    attacks: u32,
    runs: u32,
    launched: u32,
    detonated: u32,
    /// The first charge's launch (s).
    first_charge: Option<f64>,
    /// The charges' depth settings (m): least, most, and the mean distance from the boat's
    /// keel depth when launched.
    settings: (f64, f64, f64),
    /// The closest blast to the boat's reference point (m) and its depth offset (blast below
    /// the boat positive).
    closest: f64,
    closest_dy: f64,
    /// The first blast damage to the boat (s), and whether it followed a detonation.
    first_damage: Option<f64>,
    blast_damage: bool,
    /// A crush-depth report before the first blast damage.
    crushed_first: bool,
    /// The boat's keel depth at the first charge (m) and its greatest drift from the
    /// ordered depth before the first damage.
    depth_at_charge: Option<f64>,
    drift: f64,
    /// The destroyer's charge depth limit (m).
    limit: f64,
    /// Integrity samples (min, integrity).
    integrity: Vec<(f64, f64)>,
    /// The destroyer's mode at the end.
    mode: String,
    /// Charges left on the destroyer at the end.
    ammo_left: u32,
    /// The destroyer at the end: afloat, and its integrity.
    dd_alive: bool,
    dd_integrity: f64,
}

/// The first destroyer class (`UnitType` 4) of the catalogue whose fit on `date` carries
/// depth-charge launchers (racks or throwers) and an active sonar.
fn pick_destroyer(vfs: &Vfs, label: &str, date: u32) -> Option<Destroyer> {
    let catalog = opensh_testkit::shared(&format!("catalog/{label}"), || UnitCatalog::build(vfs));
    let lib = AswLibrary::shared(vfs);
    for entry in catalog.entries() {
        if entry.kind != UnitKind::Ship {
            continue;
        }
        let Ok(class) = catalog.load(vfs, &entry.class_name) else {
            continue;
        };
        if !matches!(&class.params, ClassParams::Ship(p) if p.unit_type == 4) {
            continue;
        }
        let fit = lib.fit(vfs, &class, date);
        let charges = fit
            .launchers
            .iter()
            .any(|l| matches!(l.kind, LauncherKind::Rack | LauncherKind::Thrower));
        let Some(sonar) = fit.sonar.as_ref().filter(|_| charges) else {
            continue;
        };
        let launchers: Vec<String> = fit
            .launchers
            .iter()
            .map(|l| format!("{} {:?} x{}", l.name, l.kind, l.ammo))
            .collect();
        let ammo: u32 = fit.launchers.iter().map(|l| l.ammo).sum();
        let line = format!(
            "{} ({}): launchers [{}], {ammo} charges, sonar {} ({:.0} m), hydrophone {:?}, radar {}",
            class.name,
            entry.class_name,
            launchers.join(", "),
            sonar.name,
            sonar.max_range,
            fit.hydrophone.as_ref().map(|h| h.name.clone()),
            fit.radar.is_some()
        );
        return Some(Destroyer { class, fit: line });
    }
    None
}

/// Runs one case.
fn run_case(vfs: &Vfs, destroyer: &Destroyer, case: Case) -> Outcome {
    let mut out = Outcome {
        closest: f64::INFINITY,
        ..Outcome::default()
    };
    let mut state = opensh_sim::mission::slice_scenario(vfs, case.seed)
        .expect("slice scenario")
        .state;
    state.fidelity.escorts = case.doctrine;
    let boat = state.player().expect("boat");
    for id in state.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
        state.bodies[id.index()].position = DVec3::new(0.0, 0.0, 80_000.0);
    }
    let ClassParams::Submarine(p) = state.class_of(boat).params.clone() else {
        panic!("{}: the slice boat is a submarine", case.name());
    };
    let speed = match case.speed {
        Speed::Knots(k) => k * KNOT,
        Speed::Max => p.electric.max_speed,
    };
    out.knots = speed / KNOT;
    {
        let b = &mut state.bodies[boat.index()];
        b.position = DVec3::new(0.0, -p.depths.reference_depth(case.depth), 0.0);
        b.heading = HEADING;
        b.speed = speed;
        b.vertical_speed = 0.0;
    }
    // The case's date, for the fits and the charges' depth limit (no mission clock).
    state.sensors.sky = None;
    state.asw.date = case.date;
    state.weapons.config.date = Some(case.date);
    // The realism switches "Realistic vulnerability" and "Realistic repair time" on (the
    // rest stay at the Normal preset). Under Hard escorts the extra
    // `realistic_damage_factors` makes the vulnerability switch multiply the boat's damage,
    // as the Hard matrix was fitted with; the Faithful cases keep every extra off.
    state.realism.realistic_vulnerability = true;
    state.realism.realistic_repair_time = true;
    if case.doctrine == EscortDoctrine::Hard {
        state.fidelity.set(Switch::RealisticDamageFactors, true);
    }
    state.sensors.environment = SensorEnvironment {
        daylight: 1.0,
        visibility: 20_000.0,
        sea_state: 0.0,
    };
    let c = state.add_class(destroyer.class.clone());
    let dd = state.spawn(
        "destroyer",
        UnitKind::Ship,
        Side::Allies,
        c,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, -START_RANGE),
            heading: std::f64::consts::PI,
            ..Body::default()
        },
    );
    opensh_sim::guns::equip_units(vfs, &mut state, case.date, &[dd]);
    asw::equip_units(vfs, &mut state, case.date, &[dd]);
    out.limit = escort::charge_depth_limit(&state, dd);
    // A boat below every setting the charges of the year can take (their deepest setting
    // plus the spread round the contact's depth) is out of "normal conditions".
    if case.depth > out.limit + escort::DEPTH_SPREAD {
        out.skipped = Some(format!(
            "deeper than the year's charges reach ({} m setting + {} m spread)",
            out.limit,
            escort::DEPTH_SPREAD
        ));
        return out;
    }
    let datum = state.bodies[boat.index()].position;
    asw::tell_datum(&mut state, dd, datum).expect("the destroyer takes the datum");
    state.sensors.acoustic.set_sonar_active(dd, true);

    let mut events = Vec::new();
    let mut orders = vec![
        Order {
            unit: boat,
            command: Command::Depth(case.depth),
        },
        Order {
            unit: boat,
            command: Command::Speed(speed),
        },
    ];
    if speed > 0.0 {
        orders.push(Order {
            unit: boat,
            command: Command::Course(HEADING),
        });
    }
    step(&mut state, &orders, &mut events);
    events.clear();

    let (mut set_min, mut set_max, mut set_off) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
    let mut first_detonation = None;
    let mut sonar_ticks = 0u64;
    let total = (LIMIT * HZ as f64) as u64;
    let mut ticks = 0u64;
    for k in 0..total {
        step(&mut state, &[], &mut events);
        ticks += 1;
        let t = state.tick.seconds();
        let body = state.bodies[boat.index()];
        let keel = p.depths.keel_depth(-body.position.y);
        if out.first_damage.is_none() {
            out.drift = out.drift.max((keel - case.depth).abs());
        }
        if out.contact.is_none() && state.sensors.holds(dd, boat) {
            out.contact = Some(t);
        }
        if state.sensors.acoustic.sonar_fix(dd, boat).is_some() {
            sonar_ticks += 1;
            out.sonar.get_or_insert(t);
        }
        for e in &events {
            match e.kind {
                SimEventKind::DepthChargesInWater { escort, .. } if escort == dd => out.runs += 1,
                SimEventKind::DepthChargeLaunched { escort, depth, .. } if escort == dd => {
                    out.launched += 1;
                    out.first_charge.get_or_insert(t);
                    out.depth_at_charge.get_or_insert(keel);
                    set_min = f64::min(set_min, depth);
                    set_max = f64::max(set_max, depth);
                    set_off += (depth - keel).abs();
                }
                SimEventKind::DepthChargeDetonated { position, .. } => {
                    out.detonated += 1;
                    first_detonation.get_or_insert(t);
                    let d = position.distance(body.position);
                    if d < out.closest {
                        out.closest = d;
                        out.closest_dy = body.position.y - position.y;
                    }
                }
                SimEventKind::Damaged { unit, .. }
                    if unit == boat && out.first_damage.is_none() =>
                {
                    out.first_damage = Some(t);
                    out.blast_damage = first_detonation.is_some_and(|d| d <= t);
                }
                SimEventKind::CrushDepth { unit, .. }
                    if unit == boat && out.first_damage.is_none() =>
                {
                    out.crushed_first = true;
                }
                _ => {}
            }
        }
        events.clear();
        if k % (600 * HZ) == 0 {
            out.integrity.push((t / 60.0, state.damage.integrity(boat)));
        }
        if !state.units[boat.index()].alive {
            out.killed = Some(t);
            break;
        }
    }
    out.integrity
        .push((state.tick.seconds() / 60.0, state.damage.integrity(boat)));
    out.sonar_share = sonar_ticks as f64 / ticks.max(1) as f64;
    if out.launched > 0 {
        out.settings = (set_min, set_max, set_off / f64::from(out.launched));
    }
    let view = state.asw.escort(dd);
    out.attacks = view.map_or(0, |v| v.attacks);
    out.mode = view.map_or_else(|| "-".to_owned(), |v| format!("{:?}", v.mode));
    out.ammo_left = state.asw.ammo(dd);
    out.dd_alive = state.units[dd.index()].alive;
    out.dd_integrity = state.damage.integrity(dd);
    out
}

/// How the cases are judged.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Judge {
    /// Every case ends with the boat lost to the depth charges (Hard escorts).
    EveryCase,
    /// At least [`FAITHFUL_KILL_FLOOR`] of the cases do (faithful escorts).
    Rate,
}

/// Whether a case's destroyer was hurt: sunk, or her hull no longer whole (her own charges
/// are the only weapon in the water).
fn destroyer_hurt(o: &Outcome) -> bool {
    !o.dd_alive || o.dd_integrity < 1.0
}

/// Runs the cases in parallel (one shared data load per set), prints a line per case and
/// fails naming every case whose destroyer was hurt and, as `judge` says, every case whose
/// boat was not lost to the depth charges or a kill rate under the floor.
fn run_cases(cases: &[Case], judge: Judge) {
    let sets = opensh_testkit::data_sets();
    let cases: Vec<Case> = cases
        .iter()
        .copied()
        .filter(|c| sets.iter().any(|(l, _)| *l == c.set))
        .collect();
    if cases.is_empty() {
        return;
    }
    // One destroyer per set and date, picked once.
    let mut keys: Vec<(&'static str, u32)> = cases.iter().map(|c| (c.set, c.date)).collect();
    keys.sort_unstable();
    keys.dedup();
    let picks = opensh_testkit::par_map(&keys, |&(label, date)| {
        let vfs = &sets.iter().find(|(l, _)| *l == label).expect("set").1;
        pick_destroyer(vfs, label, date)
    });
    for (&(label, date), pick) in keys.iter().zip(&picks) {
        match pick {
            Some(d) => println!("{label} {date}: destroyer {}", d.fit),
            None => println!("{label} {date}: no destroyer with depth charges and sonar"),
        }
    }
    let items: Vec<(Case, Arc<Vfs>, Option<Destroyer>)> = cases
        .iter()
        .map(|&c| {
            let vfs = sets
                .iter()
                .find(|(l, _)| *l == c.set)
                .expect("set")
                .1
                .clone();
            let i = keys
                .iter()
                .position(|&k| k == (c.set, c.date))
                .expect("key");
            (c, vfs, picks[i].clone())
        })
        .collect();
    let outcomes = opensh_testkit::par_map(&items, |(case, vfs, destroyer)| {
        destroyer.as_ref().map(|d| run_case(vfs, d, *case))
    });
    let mut failures = Vec::new();
    let mut skipped = Vec::new();
    let (mut judged, mut kills) = (0usize, 0usize);
    for ((case, _, destroyer), out) in items.iter().zip(&outcomes) {
        let name = case.name();
        let (Some(d), Some(o)) = (destroyer, out) else {
            failures.push(format!("{name}: no destroyer with depth charges and sonar"));
            continue;
        };
        if let Some(why) = &o.skipped {
            println!("{name}: skipped: {why}");
            skipped.push(name);
            continue;
        }
        let integrity: Vec<String> = o
            .integrity
            .iter()
            .map(|(m, i)| format!("{m:.0}:{i:.2}"))
            .collect();
        println!(
            "{name} ({:.1} kn) vs {}: lost {:?} s; contact {:?} s, sonar {:?} s (held {:.0}%); \
             attacks {}, runs {}, {} charges launched ({} left), {} went off, first charge {:?} \
             s at boat depth {:?} m; settings {:.0}..{:.0} m (mean {:.1} m off the keel; limit \
             {} m); closest blast {:.1} m ({:+.1} m below); first damage {:?} s; depth drift \
             {:.1} m; mode {}; destroyer afloat {} ({:.2}); integrity {}",
            o.knots,
            d.class.name,
            o.killed,
            o.contact,
            o.sonar,
            100.0 * o.sonar_share,
            o.attacks,
            o.runs,
            o.launched,
            o.ammo_left,
            o.detonated,
            o.first_charge,
            o.depth_at_charge.map(|x| (x * 10.0).round() / 10.0),
            o.settings.0,
            o.settings.1,
            o.settings.2,
            o.limit,
            o.closest,
            o.closest_dy,
            o.first_damage,
            o.drift,
            o.mode,
            o.dd_alive,
            o.dd_integrity,
            integrity.join(" ")
        );
        let mut why = Vec::new();
        if destroyer_hurt(o) {
            why.push(format!(
                "the destroyer was hurt (afloat {}, integrity {:.2})",
                o.dd_alive, o.dd_integrity
            ));
        }
        let mut missed = Vec::new();
        if o.killed.is_none() {
            missed.push("boat not lost within 90 min".to_owned());
        }
        if o.launched == 0 {
            missed.push("no depth charges launched".to_owned());
        }
        if !o.blast_damage {
            missed.push("no blast damage to the boat".to_owned());
        }
        if o.crushed_first {
            missed.push("crush depth before any blast damage".to_owned());
        }
        judged += 1;
        if missed.is_empty() {
            kills += 1;
        } else if judge == Judge::EveryCase {
            why.extend(missed);
        }
        if !why.is_empty() {
            failures.push(format!("{name}: {}", why.join("; ")));
        }
    }
    if !skipped.is_empty() {
        println!("skipped {} cases: {}", skipped.len(), skipped.join(", "));
    }
    let rate = kills as f64 / judged.max(1) as f64;
    println!(
        "{kills} of {judged} cases killed by depth charges ({:.0} %)",
        100.0 * rate
    );
    if judge == Judge::Rate && judged > 0 && rate < FAITHFUL_KILL_FLOOR {
        failures.push(format!(
            "kill rate {:.0} % under the floor of {:.0} %",
            100.0 * rate,
            100.0 * FAITHFUL_KILL_FLOOR
        ));
    }
    assert!(
        failures.is_empty(),
        "{} failures over {judged} cases:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
#[ignore]
fn real_asw_kill_still_boat_by_depth() {
    let cases: Vec<Case> = [30.0, 60.0, 90.0, 150.0]
        .into_iter()
        .map(|depth| Case::hard("stock", 19420615, depth, Speed::Knots(0.0)))
        .collect();
    run_cases(&cases, Judge::EveryCase);
}

#[test]
#[ignore]
fn real_asw_kill_moving_boat_by_speed() {
    let cases: Vec<Case> = [
        Speed::Knots(2.0),
        Speed::Knots(4.0),
        Speed::Knots(6.0),
        Speed::Max,
    ]
    .into_iter()
    .map(|speed| Case::hard("stock", 19420615, 60.0, speed))
    .collect();
    run_cases(&cases, Judge::EveryCase);
}

#[test]
#[ignore]
fn real_asw_kill_by_year() {
    let mut cases = Vec::new();
    for year in 1940..=1945u32 {
        for knots in [0.0, 4.0] {
            cases.push(Case::hard(
                "stock",
                year * 10_000 + 615,
                60.0,
                Speed::Knots(knots),
            ));
        }
    }
    run_cases(&cases, Judge::EveryCase);
}

#[test]
#[ignore]
fn real_asw_kill_slow_matrix() {
    let mut cases = Vec::new();
    for set in ["stock", "oae", "gwx"] {
        for year in [1940u32, 1942, 1944] {
            for depth in [30.0, 60.0, 90.0, 150.0] {
                for knots in [0.0, 2.0, 4.0, 6.0] {
                    cases.push(Case::hard(
                        set,
                        year * 10_000 + 615,
                        depth,
                        Speed::Knots(knots),
                    ));
                }
            }
        }
    }
    run_cases(&cases, Judge::EveryCase);
}

/// Faithful escorts: a boat that only runs ahead at 60 m (2, 4 and 6 kn and her top dived
/// speed, stock, 1942) is lost at least at [`FAITHFUL_KILL_FLOOR`]'s rate over
/// [`FAITHFUL_SEEDS`] seeds a case, and no destroyer is ever hurt by her own charges.
#[test]
#[ignore]
fn real_asw_kill_faithful_running_ahead_rate() {
    let mut cases = Vec::new();
    for speed in [
        Speed::Knots(2.0),
        Speed::Knots(4.0),
        Speed::Knots(6.0),
        Speed::Max,
    ] {
        for seed in 1..=FAITHFUL_SEEDS {
            cases.push(Case {
                set: "stock",
                date: 19420615,
                depth: 60.0,
                speed,
                doctrine: EscortDoctrine::Faithful,
                seed,
            });
        }
    }
    run_cases(&cases, Judge::Rate);
}
