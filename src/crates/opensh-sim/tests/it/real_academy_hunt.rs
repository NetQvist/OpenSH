//! Real-data group `real_academy` (stock), the hunting escort's speeds: a convoy escort of the
//! academy's convoy course that leaves the screen to hunt runs to the datum and searches it
//! by its escort doctrine (Faithful: both at 15 kn with the sonar looking; Hard: the run at flank
//! speed, the search at its sonar's listening speed with stops to listen), hunts until
//! satisfied and goes back to its station. The observer's report (2026-12-13): destroyers did
//! not speed up to hunt.

use opensh_sim::asw::EscortMode;
use opensh_sim::asw::escort::{
    LISTEN_CYCLE, SEARCH_LIMIT, SEARCH_SLOW, SEARCH_SPEED, SEARCH_START,
};
use opensh_sim::fidelity::EscortDoctrine;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Command, EngineOrder, Order, SimEvent, SimEventKind, SimState, UnitId, UnitKind, step,
};

use super::real_academy::{CONVOY_COURSE, stock};

const KNOT: f64 = 1852.0 / 3600.0;
/// The boat's distance from the destroyer at the start, away from the convoy (m). The
/// alarm's datum is the escort commander's rough fix, drawn 1.5–2.5 km from the victim
/// (`asw::escort::FIX_DISTANCE`), not the boat's place.
const BOAT_RANGE: f64 = 4000.0;

fn range(state: &SimState, a: UnitId, b: glam::DVec3) -> f64 {
    let d = state.bodies[a.index()].position - b;
    d.x.hypot(d.z)
}

fn mode(state: &SimState, id: UnitId) -> EscortMode {
    state.asw.escort(id).map_or(EscortMode::Patrol, |v| v.mode)
}

/// The course's destroyer (the escort carrying charges) and its rated top speed (m/s).
fn destroyer(state: &SimState) -> (UnitId, f64) {
    state
        .ids()
        .filter(|&id| state.units[id.index()].kind == UnitKind::Ship && state.asw.ammo(id) > 0)
        .find_map(|id| match &state.class_of(id).params {
            ClassParams::Ship(p) => Some((id, p.max_speed())),
            _ => None,
        })
        .expect("a destroyer with charges")
}

/// One second of the hunt.
#[derive(Debug, Clone, Copy)]
struct Sample {
    t: f64,
    mode: EscortMode,
    ordered: f64,
    speed: f64,
    accel: f64,
    /// She carries a sonar set; an enemy's looks in every mode.
    sonar: bool,
    /// The player boat hears her pinging (`sensors::acoustic::ping_sounds`: only while her
    /// sonar holds the boat or heard her above S, so none for a silent boat at 60 m far
    /// from the datum).
    pinging: bool,
    datum: f64,
    station: f64,
}

/// How the hunt starts.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Start {
    /// A merchant of the convoy reported torpedoed by the boat [`BOAT_RANGE`] off the
    /// destroyer, away from the convoy (inside the 5 km alarm range); the boat dived to
    /// 60 m there at slow, silent or not.
    Alarm { silent: bool },
    /// The boat surfaced and stopped there by day; once the destroyer hunts it dives to
    /// 60 m at slow.
    Sighted,
}

/// A hunt's record: the destroyer's samples (one a second), its top speed and its sonar's
/// listening speed (m/s), when it took its station again after the hunt (s) and how far off
/// its station an escort steers straight for it (m; closer it weaves).
struct Hunt {
    samples: Vec<Sample>,
    top: f64,
    listen: f64,
    back: Option<f64>,
    weave: f64,
}

/// The destroyer of the academy's convoy course hunts the boat (`start`) for `minutes` under
/// the escort `doctrine`; prints its log every 15 s.
fn hunt(minutes: u32, start: Start, doctrine: EscortDoctrine) -> Option<Hunt> {
    let vfs = stock()?;
    let mut state = opensh_sim::mission::load_mission(&vfs, CONVOY_COURSE, 1)
        .expect("course loads")
        .state;
    state.fidelity.escorts = doctrine;
    let boat = state.player().expect("boat");
    let (dd, top) = destroyer(&state);
    let merchants: Vec<UnitId> = state
        .ids()
        .filter(|&id| {
            id != dd
                && state.units[id.index()].kind == UnitKind::Ship
                && state.convoy.convoy_of(id).is_some()
                && state.asw.ammo(id) == 0
        })
        .collect();
    let centre = merchants
        .iter()
        .map(|m| state.bodies[m.index()].position)
        .sum::<glam::DVec3>()
        / merchants.len() as f64;
    let from = state.bodies[dd.index()].position;
    let out = glam::DVec3::new(from.x - centre.x, 0.0, from.z - centre.z).normalize();
    let spot = glam::DVec3::new(from.x, 0.0, from.z) + out * BOAT_RANGE;
    let surfaced = start == Start::Sighted;
    {
        let b = &mut state.bodies[boat.index()];
        b.position = glam::DVec3::new(spot.x, if surfaced { 0.0 } else { -60.0 }, spot.z);
        b.speed = 0.0;
        b.vertical_speed = 0.0;
    }
    state.sensors.sky = None;
    state.sensors.environment.daylight = 1.0;
    state.sensors.environment.visibility = 20_000.0;
    state.sensors.environment.sea_state = 1.0;
    let mut events = Vec::new();
    let dive = |silent: bool| {
        [
            Order {
                unit: boat,
                command: Command::Depth(60.0),
            },
            Order {
                unit: boat,
                command: Command::Telegraph(EngineOrder::Slow),
            },
            Order {
                unit: boat,
                command: Command::SilentRunning(silent),
            },
        ]
    };
    match start {
        Start::Alarm { silent } => {
            events.push(SimEvent {
                tick: state.tick,
                kind: SimEventKind::TorpedoHit {
                    torpedo: boat,
                    target: merchants[0],
                    position: spot,
                },
            });
            step(&mut state, &dive(silent), &mut events);
        }
        Start::Sighted => step(
            &mut state,
            &[Order {
                unit: boat,
                command: Command::Telegraph(EngineOrder::Stop),
            }],
            &mut events,
        ),
    }
    let mut dived = !surfaced;
    let mut samples = Vec::new();
    let mut last_speed = state.bodies[dd.index()].speed;
    let mut on_station = None;
    let mut hunted = false;
    for k in 0..(minutes * 60) {
        for _ in 0..20 {
            step(&mut state, &[], &mut events);
        }
        events.clear();
        let t = state.tick.seconds();
        let body = state.bodies[dd.index()];
        let view = state.asw.escort(dd);
        let datum = view.map_or(f64::NAN, |v| range(&state, dd, v.datum));
        let station = state
            .convoy
            .station_position(dd)
            .map_or(f64::NAN, |p| range(&state, dd, p));
        let s = Sample {
            t,
            mode: mode(&state, dd),
            ordered: state.physics.helm(dd).ordered_speed.unwrap_or(f64::NAN),
            speed: body.speed,
            accel: body.speed - last_speed,
            sonar: state.sensors.acoustic.sonar_set(dd).is_some(),
            pinging: state.sensors.acoustic.sonar_active(dd),
            datum,
            station,
        };
        last_speed = body.speed;
        hunted |= s.mode != EscortMode::Patrol;
        if hunted && !dived {
            dived = true;
            step(&mut state, &dive(false), &mut events);
        }
        if hunted && on_station.is_none() && s.mode == EscortMode::Patrol && station < 300.0 {
            on_station = Some(t);
        }
        if k % 15 == 0 {
            println!(
                "{:6.0} s {:11} ordered {:5.1} kn speed {:5.1} kn accel {:+.3} m/s² pinging {} datum {:6.0} m station {:6.0} m",
                s.t,
                format!("{:?}", s.mode),
                s.ordered / KNOT,
                s.speed / KNOT,
                s.accel,
                s.pinging,
                s.datum,
                s.station,
            );
        }
        samples.push(s);
    }
    let listen = opensh_sim::asw::sonar_listening_speed(
        &state.sensors.acoustic.config,
        state.asw.config.listening_reach,
    );
    Some(Hunt {
        samples,
        top,
        listen,
        back: on_station,
        weave: state.convoy.config.weave_distance,
    })
}

/// The first time (s) a sample satisfies `f`.
fn first(samples: &[Sample], f: impl Fn(&Sample) -> bool) -> Option<f64> {
    samples.iter().find(|s| f(s)).map(|s| s.t)
}

/// What the hunt of [`hunt`] gives, read off its samples.
struct Read {
    /// The first Investigate sample (s).
    investigate_from: Option<f64>,
    /// The Search samples.
    searching: Vec<Sample>,
    /// The Search samples from 30 s into the search on.
    settled: Vec<Sample>,
    /// When it went back to Patrol after searching (s).
    gave_up: Option<f64>,
    /// When it went back to Patrol before searching (s).
    early_patrol: Option<f64>,
    /// Its fastest speed after giving up (m/s).
    rejoin: f64,
    /// Its farthest distance from its station after giving up (m).
    station_after: f64,
}

fn read(h: &Hunt) -> Read {
    let searching: Vec<Sample> = h
        .samples
        .iter()
        .filter(|s| s.mode == EscortMode::Search)
        .copied()
        .collect();
    let search_from = searching.first().map(|s| s.t);
    let settled = searching
        .iter()
        .filter(|s| search_from.is_some_and(|t| s.t >= t + 30.0))
        .copied()
        .collect();
    let gave_up = first(&h.samples, |s| {
        s.mode == EscortMode::Patrol && search_from.is_some_and(|t| s.t > t)
    });
    let early_patrol = first(&h.samples, |s| {
        s.mode == EscortMode::Patrol && search_from.is_none_or(|t| s.t < t)
    });
    let rejoin = h
        .samples
        .iter()
        .filter(|s| gave_up.is_some_and(|t| s.t >= t))
        .map(|s| s.speed)
        .fold(0.0, f64::max);
    let station_after = h
        .samples
        .iter()
        .filter(|s| gave_up.is_some_and(|t| s.t >= t))
        .map(|s| s.station)
        .fold(0.0, f64::max);
    Read {
        station_after,
        investigate_from: first(&h.samples, |s| s.mode == EscortMode::Investigate),
        searching,
        settled,
        gave_up,
        early_patrol,
        rejoin,
    }
}

/// The checks of either doctrine: it hunts until it has searched the datum, searches with
/// a sonar (it looks in every mode; it pings only where the pinging rule says), goes back
/// at speed when its station lay farther off after the hunt than it weaves (`convoys.md`,
/// Station keeping) and is on station within 10 minutes of giving up.
fn check_common(h: &Hunt, r: &Read) {
    println!(
        "station up to {:.0} m off after giving up (weaves within {:.0} m)",
        r.station_after, h.weave
    );
    assert!(
        r.early_patrol.is_none(),
        "hunts until it has searched the datum"
    );
    assert!(!r.searching.is_empty(), "searches at the datum");
    assert!(!r.settled.is_empty(), "searches for more than 30 s");
    assert!(r.settled.iter().all(|s| s.sonar), "searches with the sonar");
    if r.station_after > h.weave + 100.0 {
        assert!(r.rejoin >= 0.8 * h.top, "goes back at speed");
    }
    assert!(
        h.back.zip(r.gave_up).is_some_and(|(b, g)| b - g <= 600.0),
        "back on station within 10 min of giving up"
    );
}

/// Faithful escorts (the default): a convoy escort detached by a torpedo hit runs to the
/// alarm's datum at 15 kn (or her top speed, if slower) and spirals there at it with the
/// sonar looking and no stops to listen (twoteam/ai_escorts_spec_two_team.md 3.5 (A)), keeps
/// hunting while it runs (no leash, no clock on the way), gives up within the search's
/// 20 minutes counted from the alarm, and goes back to its station at speed.
#[test]
#[ignore]
fn real_academy_hunt_runs_listens_and_rejoins() {
    let Some(h) = hunt(40, Start::Alarm { silent: true }, EscortDoctrine::Faithful) else {
        return;
    };
    let r = read(&h);
    let kn = |v: f64| v / KNOT;
    let search = SEARCH_SPEED.min(h.top);
    let investigating: Vec<&Sample> = h
        .samples
        .iter()
        .filter(|s| s.mode == EscortMode::Investigate)
        .collect();
    println!(
        "faithful: top {:.1} kn; investigate from {:?} s ({} samples, datum {:.0} m at first); \
         search from {:?} s, gave up {:?} s, rejoin {:.1} kn, on station {:?} s",
        kn(h.top),
        r.investigate_from,
        investigating.len(),
        investigating.first().map_or(f64::NAN, |s| s.datum),
        r.searching.first().map(|s| s.t),
        r.gave_up,
        kn(r.rejoin),
        h.back
    );
    assert!(!investigating.is_empty(), "runs to the datum");
    assert!(
        investigating
            .iter()
            .all(|s| (s.ordered - search).abs() < 0.1 * KNOT),
        "runs to the datum at 15 kn"
    );
    assert!(
        r.settled
            .iter()
            .all(|s| (s.ordered - search).abs() < 0.1 * KNOT),
        "searches at 15 kn with no stops to listen"
    );
    assert!(
        r.investigate_from
            .zip(r.gave_up)
            .is_some_and(|(i, g)| g - i <= SEARCH_LIMIT + 2.0),
        "gives up within the search's limit"
    );
    check_common(&h, &r);
}

/// Hard escorts: the detached escort runs to the alarm's datum at flank speed while it lies
/// farther than [`SEARCH_START`] + [`SEARCH_SLOW`], then at her sonar's listening speed (no
/// faster than 15 kn), and spirals there at that speed, stopping to listen for
/// `LISTEN_STOP` of every [`LISTEN_CYCLE`] (*ours*: the user's rule that destroyers are
/// aggressive and slow so that their sonar works), then goes back to its station at speed.
#[test]
#[ignore]
fn real_academy_hunt_hard_runs_at_flank_and_listens() {
    let Some(h) = hunt(40, Start::Alarm { silent: true }, EscortDoctrine::Hard) else {
        return;
    };
    let r = read(&h);
    let kn = |v: f64| v / KNOT;
    let search = SEARCH_SPEED.min(h.listen).min(h.top);
    let slow_from = SEARCH_START + SEARCH_SLOW;
    let investigating: Vec<&Sample> = h
        .samples
        .iter()
        .filter(|s| s.mode == EscortMode::Investigate)
        .collect();
    // Clear of the switch-over (the escort moves about 15 m in a second at flank).
    let far: Vec<&&Sample> = investigating
        .iter()
        .filter(|s| s.datum > slow_from + 50.0)
        .collect();
    let near: Vec<&&Sample> = investigating
        .iter()
        .filter(|s| s.datum < slow_from - 50.0)
        .collect();
    let stops = r.settled.iter().filter(|s| s.ordered == 0.0).count();
    println!(
        "hard: top {:.1} kn, listening {:.1} kn; investigate from {:?} s (datum {:.0} m at \
         first; {} samples beyond {slow_from:.0} m, {} inside); search from {:?} s ({} \
         stopped of {} settled), gave up {:?} s, rejoin {:.1} kn, on station {:?} s",
        kn(h.top),
        kn(h.listen),
        r.investigate_from,
        investigating.first().map_or(f64::NAN, |s| s.datum),
        far.len(),
        near.len(),
        r.searching.first().map(|s| s.t),
        stops,
        r.settled.len(),
        r.gave_up,
        kn(r.rejoin),
        h.back
    );
    assert!(
        !far.is_empty(),
        "the datum lies beyond the slow-down distance"
    );
    assert!(
        far.iter().all(|s| (s.ordered - h.top).abs() < 0.1 * KNOT),
        "runs to the datum at flank speed"
    );
    assert!(
        near.iter().all(|s| (s.ordered - search).abs() < 0.1 * KNOT),
        "slows to the listening speed for the last kilometre"
    );
    assert!(
        r.settled.iter().all(|s| s.ordered <= search + 1e-6),
        "searches at the listening speed"
    );
    if r.settled.len() as f64 > LISTEN_CYCLE {
        assert!(stops > 0, "stops to listen while it searches");
    }
    check_common(&h, &r);
}

/// A surfaced boat sighted 4 km off dives when the destroyer turns on it: the destroyer
/// comes in at full speed while the point is beyond 2 km and, inside it without a run
/// committed, slows to her sonar's listening speed (flank again on a committed run or over
/// the boat; twoteam/ai_escorts_spec_two_team.md 4.3 (A), *ours*: the user's rule of flank
/// runs).
#[test]
#[ignore]
fn real_academy_hunt_attack_run() {
    let Some(h) = hunt(12, Start::Sighted, EscortDoctrine::Faithful) else {
        return;
    };
    let attack: Vec<&Sample> = h
        .samples
        .iter()
        .filter(|s| s.mode == EscortMode::Attack)
        .collect();
    let run = attack
        .iter()
        .filter(|s| s.datum > 2000.0)
        .map(|s| s.speed)
        .fold(0.0, f64::max);
    let close = attack
        .iter()
        .filter(|s| (300.0..1500.0).contains(&s.datum) && s.ordered > 0.0)
        .map(|s| s.ordered)
        .fold(f64::INFINITY, f64::min);
    println!(
        "attack: run {:.1} kn of {:.1}, slowest ordered 300 m-1.5 km {:.1} kn",
        run / KNOT,
        h.top / KNOT,
        close / KNOT
    );
    assert!(run >= 0.9 * h.top, "runs in near top speed");
    if close.is_finite() {
        assert!(
            close >= h.listen.min(h.top) - 0.1 * KNOT && close < run,
            "listens inside 2 km at the sonar's listening speed"
        );
    } else {
        // By the detection rule (twoteam/ai_escorts_spec_two_team.md 2.3-2.5 (A)) the
        // dived boat creeping away is neither heard nor pinged from 2 km, so the attack
        // ends there and the escort investigates the datum at 15 kn instead (was: it held
        // the boat on the hydrophone and listened its way in).
        let investigate = h
            .samples
            .iter()
            .find(|s| s.mode == EscortMode::Investigate && s.datum < 2000.0);
        println!(
            "no attack inside 2 km; investigates: {:?}",
            investigate.map(|s| s.t)
        );
        assert!(
            investigate.is_some_and(|s| {
                let search = opensh_sim::asw::escort::SEARCH_SPEED
                    .min(h.listen)
                    .min(h.top);
                (s.ordered - search).abs() < 0.1 * KNOT
            }),
            "loses the dived boat and investigates the datum at the listening speed"
        );
    }
}
