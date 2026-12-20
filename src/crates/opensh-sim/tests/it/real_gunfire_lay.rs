//! Real-data group `real_gunfire` (the lay): escorts' guns laid on a surfaced boat.
//! Per set the first destroyer class (cfg `UnitType` 4) with a surface gun is held stopped
//! [`DISTANCE`] north of a stopped, surfaced Type VIIC, broadside with the boat to
//! starboard and to port, for [`SECONDS`] on each of [`SEEDS`]. Its surface guns' rounds
//! must leave along their barrels (a shot the mount's limits hold is never lobbed from
//! barrels raised high, `documentation/simulation/guns-limits.md`), cross the boat's plane
//! in the median no more than [`MEDIAN_SLACK`] over the casing's top, pass over her no
//! more than [`OVER_MARGIN`] more often than short, and hit at least [`HIT_FLOOR`] of the
//! time (`documentation/simulation/guns.md`, "AI gunnery"). The armed trawler, the boat
//! over her bow, lays flat ([`real_gunfire_trawler_lays_flat_over_the_bow`]). `#[ignore]`;
//! roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`.

use glam::DVec3;
use opensh_sim::data::UnitCatalog;
use opensh_sim::guns::{Flight, GunRole};
use opensh_sim::state::{ClassParams, UnitClass};
use opensh_sim::time::DT;
use opensh_sim::{Body, Command, Order, Side, SimEventKind, UnitKind, step};
use opensh_testkit::{par_map, par_sets};
use opensh_vfs::Vfs;

const DATE: u32 = 19420601;
/// The destroyer's distance from the boat (m).
const DISTANCE: f64 = 2000.0;
/// Seconds of fire per run.
const SECONDS: f64 = 150.0;
/// Seeds per side.
const SEEDS: [u64; 3] = [1, 2, 3];
/// The most a round may leave off its barrels' elevation (degrees): the laying error (the
/// data's `Max error angle` at most) and the firing tolerance, far below a lob's 80 or so.
const ALONG_THE_BARREL_DEG: f64 = 8.0;

/// One run's surface rounds: their heights where they cross the boat's plane (free flight,
/// m above the sea), the hits, the largest angle (degrees) a round left off its barrels and
/// the highest a surface mount was laid (degrees) while on the boat.
#[derive(Default)]
struct Lay {
    crossings: Vec<f64>,
    hits: usize,
    off_barrel: f64,
    highest_lay: f64,
}

/// Height (m) at which a round flying from `f` (drag and gravity, as a round at a ship
/// flies) crosses the vertical plane through `target` square to its line of fire; below the
/// sea when it falls short of her.
fn crossing(f: Flight, target: DVec3) -> f64 {
    let flat = |v: DVec3| DVec3::new(v.x, 0.0, v.z);
    let line = flat(target - f.at);
    let range = line.length();
    let dir = line / range.max(1e-9);
    let (mut p, mut v) = (f.at, f.velocity);
    let h = DT / 5.0;
    for _ in 0..1_000_000 {
        let a = p;
        v += (-f.drag * v.length() * v - DVec3::Y * opensh_sim::guns::ballistics::G) * h;
        p += v * h;
        let (da, db) = (flat(a - f.at).dot(dir), flat(p - f.at).dot(dir));
        if db >= range {
            let u = (range - da) / (db - da).max(1e-12);
            return a.y + (p.y - a.y) * u;
        }
    }
    f64::NEG_INFINITY
}

/// The first destroyer class of the set with a gun of the surface role that fires.
fn destroyer(vfs: &Vfs) -> Option<UnitClass> {
    let catalog = UnitCatalog::build(vfs);
    let (lib, _) = catalog.combat_libraries(vfs);
    catalog
        .entries()
        .iter()
        .filter(|e| e.kind == UnitKind::Ship)
        .filter_map(|e| catalog.load(vfs, &e.class_name).ok())
        .find(|c| {
            matches!(&c.params, ClassParams::Ship(p) if p.unit_type == 4)
                && lib
                    .unit_guns(vfs, &c.model, DATE, None)
                    .iter()
                    .any(|g| g.role == GunRole::Surface && g.fires())
        })
}

/// `class` held stopped [`DISTANCE`] north of the stopped boat, heading east (`port`
/// false: the boat to starboard) or west, for [`SECONDS`].
fn run(vfs: &Vfs, class: &UnitClass, port: bool, seed: u64) -> Lay {
    let heading = if port { 1.5 } else { 0.5 } * std::f64::consts::PI;
    run_at(
        vfs,
        class,
        DVec3::new(0.0, 0.0, -DISTANCE),
        heading,
        seed,
        SECONDS,
        true,
    )
}

/// `class` held stopped at `at` heading `heading` (rad) near the stopped boat (at the
/// origin, heading east) for `seconds`; the rounds of its surface guns (`surface_only`) or
/// of all its guns.
fn run_at(
    vfs: &Vfs,
    class: &UnitClass,
    at: DVec3,
    heading: f64,
    seed: u64,
    seconds: f64,
    surface_only: bool,
) -> Lay {
    let mut state = opensh_sim::mission::slice_scenario(vfs, seed)
        .expect("slice scenario")
        .state;
    let boat = state.player().expect("boat");
    for id in state.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
        state.bodies[id.index()].position = DVec3::new(0.0, 0.0, 80_000.0);
    }
    state.bodies[boat.index()].position = DVec3::ZERO;
    state.bodies[boat.index()].heading = std::f64::consts::FRAC_PI_2;
    state.bodies[boat.index()].speed = 0.0;
    let c = state.add_class(class.clone());
    let ship = state.spawn(
        "escort",
        UnitKind::Ship,
        Side::Allies,
        c,
        false,
        Body {
            position: at,
            heading,
            ..Body::default()
        },
    );
    state
        .ai
        .set_route(ship, opensh_sim::ai::Route::new(Vec::new(), 0.0));
    opensh_sim::guns::equip_units(vfs, &mut state, DATE, &[ship]);
    opensh_sim::asw::equip_units(vfs, &mut state, DATE, &[ship]);
    state.sensors.sky = None;
    state.sensors.environment = opensh_sim::sensors::SensorEnvironment {
        daylight: 1.0,
        visibility: 20_000.0,
        sea_state: 0.0,
    };
    let surface: Vec<bool> = state
        .guns
        .mounts(ship)
        .iter()
        .map(|m| !surface_only || m.gun.role == GunRole::Surface)
        .collect();
    let mut events = Vec::new();
    let orders = [
        Order {
            unit: ship,
            command: Command::Speed(0.0),
        },
        Order {
            unit: boat,
            command: Command::Speed(0.0),
        },
    ];
    step(&mut state, &orders, &mut events);
    let mut lay = Lay::default();
    for _ in 0..(seconds / DT) as u64 {
        events.clear();
        state.bodies[ship.index()].position = at;
        state.bodies[ship.index()].heading = heading;
        state.bodies[ship.index()].speed = 0.0;
        let tick = state.tick;
        step(&mut state, &[], &mut events);
        if !state.units[boat.index()].alive {
            break;
        }
        let target = state.bodies[boat.index()].position;
        for (m, _) in state
            .guns
            .mounts(ship)
            .iter()
            .zip(&surface)
            .filter(|(m, s)| **s && m.target() == Some(boat))
        {
            lay.highest_lay = lay.highest_lay.max(m.laid_elevation().to_degrees());
        }
        for s in state
            .guns
            .shells
            .iter()
            .filter(|s| s.shooter == ship && s.fired == tick && surface[usize::from(s.mount)])
        {
            let Some(f) = s.flight else { continue };
            lay.crossings.push(crossing(f, target));
            let leaves = f.velocity.y.atan2(f.velocity.x.hypot(f.velocity.z));
            let barrel = state.guns.mounts(ship)[usize::from(s.mount)].laid_elevation();
            lay.off_barrel = lay.off_barrel.max((leaves - barrel).abs().to_degrees());
        }
        lay.hits += events
            .iter()
            .filter(|e| {
                matches!(e.kind, SimEventKind::ShellHit { shooter, mount, target, .. }
                    if shooter == ship && target == boat && surface[usize::from(mount)])
            })
            .count();
    }
    lay
}

/// The guard on the lay (see the module): a gun never fires off its barrels; the rounds'
/// median crossing height at most the casing's top ([`opensh_sim::guns::BOAT_DECK`] plus
/// [`MEDIAN_SLACK`]); over the boat at most [`OVER_MARGIN`] more often than short; hits at
/// least [`HIT_FLOOR`] of the rounds.
#[test]
#[ignore]
fn real_gunfire_destroyer_lays_on_a_surfaced_boat() {
    let outs = par_sets(|label, vfs| {
        let class = destroyer(vfs).expect("a destroyer with a surface gun");
        let jobs: Vec<(bool, u64)> = [false, true]
            .into_iter()
            .flat_map(|port| SEEDS.map(|s| (port, s)))
            .collect();
        let runs = par_map(&jobs, |&(port, seed)| run(vfs, &class, port, seed));
        let mut all = Lay::default();
        for r in runs {
            all.crossings.extend(r.crossings);
            all.hits += r.hits;
            all.off_barrel = all.off_barrel.max(r.off_barrel);
        }
        (label, class.name, all)
    });
    let mut failures = Vec::new();
    for (label, name, mut lay) in outs {
        let n = lay.crossings.len();
        lay.crossings.sort_by(f64::total_cmp);
        let median = lay.crossings.get(n / 2).copied().unwrap_or(f64::NAN);
        let above = lay.crossings.iter().filter(|&&h| h > 0.0).count() as f64 / n.max(1) as f64;
        let hit = lay.hits as f64 / n.max(1) as f64;
        println!(
            "{label} {name} at {DISTANCE:.0} m: {n} rounds, {} hits ({:.1} %), median crossing \
             {median:.2} m, {:.0} % above the sea, at most {:.2} deg off the barrels",
            lay.hits,
            100.0 * hit,
            100.0 * above,
            lay.off_barrel
        );
        let mut check = |ok: bool, what: String| {
            if !ok {
                failures.push(format!("{label} {name}: {what}"));
            }
        };
        check(n >= 100, format!("{n} rounds"));
        check(
            lay.off_barrel <= ALONG_THE_BARREL_DEG,
            format!("a round left {:.1} deg off its barrels", lay.off_barrel),
        );
        check(
            median <= opensh_sim::guns::BOAT_DECK + MEDIAN_SLACK,
            format!("median crossing {median:.2} m"),
        );
        check(
            above <= 0.5 + OVER_MARGIN,
            format!("{:.0} % cross above the sea", 100.0 * above),
        );
        check(hit >= HIT_FLOOR, format!("{:.1} % hits", 100.0 * hit));
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// How far above the casing's top the rounds' median crossing may lie (m): the aim points
/// run up to the tower's top, so the median sits near the casing (measured 1.2–2.8 m above
/// the sea on the three sets, *our fit*).
const MEDIAN_SLACK: f64 = 2.5;
/// How much more than half the rounds may cross above the sea (measured 0.53–0.55,
/// *our fit*).
const OVER_MARGIN: f64 = 0.1;
/// The least share of rounds that hit (measured 2.6–3.6 %, *our fit*).
const HIT_FLOOR: f64 = 0.01;

/// The armed trawler (`ClassName`; stock and GWX, OAE has none).
const TRAWLER: &str = "PCTrawler";
/// Bearings of the boat from the trawler's bow (degrees).
const BOW_BEARINGS: [f64; 4] = [0.0, WINDOW_BEARING, 20.0, -20.0];
/// The bearing (degrees to starboard) where the bow gun's data window closes fire below
/// 18°: the shot is held there, never lobbed.
const WINDOW_BEARING: f64 = 4.0;
/// The boat's ranges from the trawler (m).
const BOW_RANGES: [f64; 2] = [600.0, 1500.0];
/// Seconds of fire per run at the trawler.
const BOW_SECONDS: f64 = 60.0;
/// The highest a gun may be laid on a surfaced boat within [`BOW_RANGES`] (degrees): the
/// range table's lay there is a degree or so; a lob is 80 or more.
const FLAT_LAY_DEG: f64 = 10.0;

/// Real-data group `real_gunfire` (the lay over the bow): the armed trawler, her bow gun
/// on its raised bandstand, held stopped with the stopped boat dead ahead, just off the
/// bow and 20° either side ([`BOW_BEARINGS`], [`BOW_RANGES`]). Her guns fire at the boat on
/// every bearing but [`WINDOW_BEARING`], are never laid above [`FLAT_LAY_DEG`] (a shot the
/// mount's limits do not allow is held, never lobbed:
/// `documentation/simulation/guns-limits.md`) and every round leaves along its barrels.
/// Sets without the class skip.
#[test]
#[ignore]
fn real_gunfire_trawler_lays_flat_over_the_bow() {
    let outs = par_sets(|label, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let class = catalog
            .entries()
            .iter()
            .find(|e| e.class_name == TRAWLER)
            .and_then(|e| catalog.load(vfs, &e.class_name).ok())?;
        let jobs: Vec<(f64, f64)> = BOW_BEARINGS
            .iter()
            .flat_map(|&b| BOW_RANGES.map(|r| (b, r)))
            .collect();
        let runs = par_map(&jobs, |&(b, r)| {
            let a = b.to_radians();
            let at = -DVec3::new(a.sin(), 0.0, -a.cos()) * r;
            run_at(vfs, &class, at, 0.0, 1, BOW_SECONDS, false)
        });
        Some((label, jobs.into_iter().zip(runs).collect::<Vec<_>>()))
    });
    let mut failures = Vec::new();
    for (label, runs) in outs.into_iter().flatten() {
        for ((bearing, range), lay) in runs {
            println!(
                "{label} {TRAWLER}, boat {bearing:.0} deg off the bow at {range:.0} m: {} rounds, \
                 {} hits, laid at most {:.2} deg, at most {:.2} deg off the barrels",
                lay.crossings.len(),
                lay.hits,
                lay.highest_lay,
                lay.off_barrel
            );
            let at = format!("{label} {bearing:.0} deg {range:.0} m");
            if lay.crossings.is_empty() && bearing != WINDOW_BEARING {
                failures.push(format!("{at}: no rounds"));
            }
            if lay.highest_lay > FLAT_LAY_DEG {
                failures.push(format!("{at}: laid at {:.1} deg", lay.highest_lay));
            }
            if lay.off_barrel > ALONG_THE_BARREL_DEG {
                failures.push(format!("{at}: {:.1} deg off the barrels", lay.off_barrel));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
