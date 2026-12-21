//! Career patrol soak (`#[ignore]`; `documentation/game/tests.md`, "Soak"; driven by
//! `tools/soak.py`, `tools/README.md`).
//!
//! One run per process: a new career of one data set at a start year, headless, from the
//! berth through the patrol grid and back to the base, then the career pages and the next
//! patrol's load. A scripted captain (`Pilot`) gives the orders the headless scripts support
//! (`--script`: telegraph, course, depth, crash, surface, `fire <tube> bearing=`): it sails
//! round the land by sounding ahead, attacks the hostile ships it sees with torpedoes, dives
//! from aircraft, evades escorts (down, away from them and slow at depth),
//! blows the tanks when crippled under water and lies beside a U-tanker it meets; it sends
//! the radio reports the set offers. Checked and summed up: no panic, no stuck state (the clock advances, orders are
//! carried out, the patrol ends), save → load → continue gives the same state at several
//! points, the heap does not grow with the hours, every `warn!` and `error!` (classified),
//! and the wall time per simulated hour.
//!
//! A separate binary: it installs the tracking allocator (`opensh_memtrack`) and sets the
//! data set's process-wide rules (profile, world rules, careers folder), so each run needs a
//! process of its own.
//!
//! Environment: `OPENSH_SOAK_RUN` = `<set>:<year>:<seed>` (default `stock:1940:1`; the set's
//! root from `OPENSH_DATA`, `OPENSH_DATA_OAE` or `OPENSH_DATA_GWX`); optional
//! `OPENSH_SOAK_MAX_DAYS` (simulated days before the run counts as stuck, default 40),
//! `OPENSH_SOAK_STATION_HOURS` (the orders' hours on station, default the data's),
//! `OPENSH_SOAK_OUT` (a folder for the summary file, else none), `OPENSH_SOAK_DUMP` (a file
//! for the state's hash every simulated hour and the end state's save text, to compare
//! two builds), `OPENSH_SOAK_DAYS` (a long patrol: the boat stays on station until that many
//! simulated days have passed, then goes home; the fuel unlimited; the run may last
//! `OPENSH_SOAK_DAYS` + 30 days unless `OPENSH_SOAK_MAX_DAYS` says otherwise),
//! `OPENSH_SOAK_HEAP_BOUND` (the heap's slope bound, MB per simulated day, default
//! [`HEAP_SLOPE_BOUND_MB`]). Each simulated day a `soak-day` line goes to stderr and, with
//! `OPENSH_SOAK_OUT`, the hours so far to `<run>.progress.txt`, so a run cut short still
//! leaves its measurements. The last stdout line starting
//! `SOAK ` is the machine-readable summary.
#![allow(clippy::float_cmp, clippy::unwrap_used)]

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use clap::Parser as _;
use opensh::campaign::career::{BoardReader, PatrolBoard, SharedBoard};
use opensh::menu::{FrontEnd, Launch, parse_script, realism_model, run_script};
use opensh::saves::{self, Source};
use opensh::session::{Loaded, MissionInfo, Session};
use opensh_campaign::career::{CareerData, PatrolPhase};
use opensh_core::angle::compass_degrees;
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_gamesound::events::EventLog;
use opensh_gamesound::messages::Messages;
use opensh_hud::game_hud::PatrolRequest;
use opensh_hud::recognition_ui::RecognitionBook;
use opensh_memtrack::{Tracking, mb, report};
use opensh_sim::{Side, SimState, Snapshot, TICKS_PER_SECOND, UnitKind};
use opensh_ui::screens::career::{CareerLaunch, CareerStart};
use opensh_vfs::Vfs;

#[global_allocator]
static ALLOC: Tracking = Tracking;

/// Simulated seconds between two decisions of the pilot.
const STEP_S: u64 = 10;
/// Simulated seconds both runs go on after a save is loaded before they are compared.
const CHECK_S: u64 = 600;
/// The boat sails on the surface at this telegraph between the base and the grid.
const TRANSIT: &str = "full";
/// Land within this of the boat on the way to the goal (m) makes the pilot plan a route.
const ROUTE_M: f64 = 40_000.0;
/// The route planner's reach round the boat (m) and its cell (m).
const PLAN_M: f64 = 250_000.0;
const PLAN_CELL_M: f64 = 800.0;
/// Least water (m) the pilot steers over at sea, and in the harbour near the base.
const SEA_DEPTH_M: f64 = 15.0;
const HARBOUR_DEPTH_M: f64 = 7.0;
/// A line is searched for quay walls in pieces this long (m), and walls count that reach
/// this far under the waterline (m).
const WALL_PROBE_M: f64 = 1000.0;
const WALL_DRAUGHT_M: f64 = 2.0;
/// A hull slower than this (m/s) lies still; in the harbour one counts as ahead only within
/// this distance (m).
const STILL_MS: f64 = 0.3;
const HARBOUR_STILL_M: f64 = 300.0;
/// How far ahead the pilot sounds (m) at sea, and near the base.
const LOOKAHEAD_M: f64 = 6000.0;
const HARBOUR_LOOKAHEAD_M: f64 = 1200.0;
/// Hostile ships within this range are attacked (m).
const ENGAGE_M: f64 = 12_000.0;
/// Torpedoes are fired inside this range (m).
const FIRE_M: f64 = 2500.0;
/// Most targets per patrol, and torpedoes per target.
const MAX_TARGETS: usize = 3;
const SHOTS_PER_TARGET: u32 = 3;
/// An attack is given up after this long (s).
const ATTACK_LIMIT_S: f64 = 2.0 * 3600.0;
/// Hostile aircraft within this range send the boat down (m), for this long (s).
const AIR_DIVE_M: f64 = 7000.0;
const DIVE_S: f64 = 20.0 * 60.0;
/// An escort within this range sends the boat down (m).
const ESCORT_DIVE_M: f64 = 3000.0;
/// Water ahead the boat checks when turning away from an escort (m).
const EVADE_M: f64 = 2000.0;
/// The evasion course follows the escort only when it has moved this far round (degrees).
const EVADE_TURN: f64 = 45.0;
/// Keel this far below her surfaced keel depth or less: afloat (m).
const AFLOAT_M: f64 = 3.0;
/// Flooded share of the reserve buoyancy, and battery charge, below which the dived boat
/// is crippled: she blows her tanks and comes up.
const CRIPPLED_FLOODING: f64 = 0.3;
const FLAT_BATTERY: f64 = 0.03;
/// The boat goes to periscope depth inside this range of her target (m).
const SUBMERGE_M: f64 = 5000.0;
/// A U-tanker within this range is visited once (m).
const TANKER_M: f64 = 40_000.0;
/// The working rooms whose tired watch the pilot relieves (script names), ...
const WATCH_ROOMS: [(&str, opensh_sim::crew::Compartment); 4] = [
    ("diesel", opensh_sim::crew::Compartment::DieselEngines),
    ("electric", opensh_sim::crew::Compartment::ElectricEngines),
    ("command", opensh_sim::crew::Compartment::CommandRoom),
    ("bridge", opensh_sim::crew::Compartment::Bridge),
];
/// The torpedo rooms: sent to the quarters on the way (the rested men the watches are
/// relieved from; with every man at a station the quarters stand empty and a relief brings
/// back the same tired men), the bow room manned for an attack.
const TORPEDO_ROOMS: [(&str, opensh_sim::crew::Compartment); 2] = [
    ("bow-torpedo", opensh_sim::crew::Compartment::BowTorpedo),
    ("stern-torpedo", opensh_sim::crew::Compartment::SternTorpedo),
];
/// ... at this mean fatigue (share of the men's maximum), at most once in this long (s).
const RELIEVE_FATIGUE: f64 = 0.6;
/// A blow that has not brought her up in this long (s) is given up for the transit's orders,
/// and not tried again for this long (s).
const BLOW_GIVE_UP_S: f64 = 3600.0;
const BLOW_AGAIN_S: f64 = 6.0 * 3600.0;
const RELIEVE_EVERY_S: f64 = 3600.0;
/// Damage water (share of the reserve buoyancy) at which the damage-control team is called.
const TEAM_FLOODING: f64 = 0.005;
/// Progress window for the stuck check (s), and the least distance made good in it (m).
const STUCK_WINDOW_S: f64 = 3.0 * 3600.0;
const STUCK_MIN_M: f64 = 1500.0;

/// The heap's slope is fitted from this simulated day on: the first days hold the harbour,
/// the first traffic and the caches filling (*ours*).
const SLOPE_FROM_DAY: f64 = 10.0;
/// The least span of hourly samples past [`SLOPE_FROM_DAY`] for the slope check (days;
/// *ours*): shorter runs report the slope without checking it.
const SLOPE_MIN_DAYS: f64 = 5.0;
/// The written bound on the heap's slope over a long patrol (MB per simulated day; *ours*,
/// an open point: a patrol of any length must not run out of memory, and 1 MB a day is 60
/// MB over a 60-day patrol, under a tenth of the headless patrol's heap budget).
const HEAP_SLOPE_BOUND_MB: f64 = 1.0;
/// Simulated days a long patrol (`OPENSH_SOAK_DAYS`) may take past its goal to get home
/// before the run counts as stuck (*ours*).
const LONG_RETURN_DAYS: f64 = 30.0;

// ---------------------------------------------------------------------------------------
// Warnings: every `warn!`/`error!` of the run, caught by a tracing layer.

/// Simulated seconds now (for the warnings' time stamps).
static SIM_SECONDS: AtomicU64 = AtomicU64::new(0);
/// Wall time the scripted captain has taken so far (ns): not the game's.
static PILOT_NS: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
struct Caught {
    level: tracing::Level,
    target: String,
    text: String,
    at_s: u64,
}

static CAUGHT: Mutex<Vec<Caught>> = Mutex::new(Vec::new());

struct Catch;

struct Fields(String);

impl tracing::field::Visit for Fields {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(self.0, "{value:?}");
        } else {
            let _ = write!(self.0, " {}={value:?}", field.name());
        }
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Catch {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let level = *event.metadata().level();
        if level > tracing::Level::WARN {
            return;
        }
        let mut f = Fields(String::new());
        event.record(&mut f);
        if let Ok(mut c) = CAUGHT.lock() {
            c.push(Caught {
                level,
                target: event.metadata().target().to_string(),
                text: f.0,
                at_s: SIM_SECONDS.load(Ordering::Relaxed),
            });
        }
    }
}

fn install_catch() {
    use tracing_subscriber::layer::SubscriberExt as _;
    use tracing_subscriber::util::SubscriberInitExt as _;
    let fmt = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_filter(tracing_subscriber::filter::LevelFilter::INFO);
    let _ = tracing_subscriber::registry()
        .with(Catch)
        .with(fmt)
        .try_init();
}

use tracing_subscriber::Layer as _;

/// A warning's text with its numbers and quoted names folded, for grouping.
fn shape(text: &str) -> String {
    let mut out = String::new();
    let mut quoted = None;
    let mut digits = false;
    for c in text.chars() {
        if let Some(q) = quoted {
            if c == q {
                quoted = None;
                out.push(c);
            }
            continue;
        }
        if c == '`' || c == '"' {
            quoted = Some(c);
            out.push(c);
            out.push('…');
            continue;
        }
        if c.is_ascii_digit() {
            if !digits {
                out.push('#');
            }
            digits = true;
            continue;
        }
        digits = false;
        out.push(c);
    }
    out
}

/// The class of a warning: missing text, missing data, failed load, or other.
fn class_of(c: &Caught) -> &'static str {
    let t = c.text.to_ascii_lowercase();
    if c.level == tracing::Level::ERROR {
        "error"
    } else if t.contains("string")
        || t.contains("message id")
        || t.contains("no text")
        || t.contains("text id")
        || t.contains("resolves to nothing")
    {
        "missing-text"
    } else if t.contains("fail") || t.contains("cannot") || t.contains("could not") {
        "failed-load"
    } else if t.contains("missing")
        || t.contains("not found")
        || t.contains("no ")
        || t.contains("unknown")
    {
        "missing-data"
    } else {
        "other"
    }
}

// ---------------------------------------------------------------------------------------
// The run's settings.

#[derive(Debug, Clone)]
struct RunSpec {
    set: String,
    year: i32,
    seed: u64,
    max_days: f64,
    station_hours: Option<u32>,
    /// A long patrol: on station until this many simulated days have passed.
    goal_days: Option<f64>,
    /// The heap's slope bound (MB per simulated day).
    heap_bound: f64,
}

fn spec() -> RunSpec {
    let run = std::env::var("OPENSH_SOAK_RUN").unwrap_or_else(|_| "stock:1940:1".into());
    let parts: Vec<&str> = run.split(':').collect();
    let num = |k: &str| {
        std::env::var(k)
            .ok()
            .and_then(|v| v.trim().parse::<f64>().ok())
    };
    let goal_days = num("OPENSH_SOAK_DAYS").filter(|d| *d > 0.0);
    RunSpec {
        set: parts.first().copied().unwrap_or("stock").to_string(),
        year: parts.get(1).and_then(|y| y.parse().ok()).unwrap_or(1940),
        seed: parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(1),
        max_days: max_days(goal_days, num("OPENSH_SOAK_MAX_DAYS")),
        station_hours: num("OPENSH_SOAK_STATION_HOURS").map(|h| h as u32),
        goal_days,
        heap_bound: num("OPENSH_SOAK_HEAP_BOUND").unwrap_or(HEAP_SLOPE_BOUND_MB),
    }
}

/// Simulated days before the run counts as stuck: as asked, else 40, or a long patrol's
/// goal and [`LONG_RETURN_DAYS`] to get home.
fn max_days(goal_days: Option<f64>, asked: Option<f64>) -> f64 {
    asked.unwrap_or_else(|| goal_days.map_or(40.0, |g| g + LONG_RETURN_DAYS))
}

fn root_of(set: &str) -> Option<PathBuf> {
    let var = match set {
        "stock" => "OPENSH_DATA",
        "oae" => "OPENSH_DATA_OAE",
        "gwx" => "OPENSH_DATA_GWX",
        _ => return None,
    };
    opensh_testkit::data_root(var)
}

/// The first flotilla entry where a career can start in `year` (else the latest before it).
fn career_start(data: &CareerData, year: i32) -> Option<CareerStart> {
    let mut best: Option<(i32, usize, usize)> = None;
    let pickable = match data.flotillas.starting {
        0 => data.flotillas.flotillas.len(),
        n => n,
    };
    for (f, fl) in data.flotillas.flotillas.iter().enumerate().take(pickable) {
        for (i, e) in fl.entries.iter().enumerate() {
            if !e.starting {
                continue;
            }
            let y = e.from.div_euclid(12);
            let rank = if y == year {
                0
            } else if y < year {
                year - y
            } else {
                100 + y - year
            };
            if best.is_none_or(|(r, ..)| rank < r) {
                best = Some((rank, f, i));
            }
        }
    }
    let (_, f, i) = best?;
    let fl = &data.flotillas.flotillas[f];
    let e = &fl.entries[i];
    let base = fl.base_at(e.from)?;
    Some(CareerStart {
        flotilla: f,
        flotilla_string: fl.string,
        entry: i,
        year: e.from.div_euclid(12),
        month: e.from.rem_euclid(12) as u32 + 1,
        boat: data.rules.boat_name(e.boat),
        class: String::new(),
        base_string: base.string,
        base_name: base.name.clone(),
        departure: base.departure,
        heading: base.heading,
        grid: None,
        pool: Vec::new(),
        renown: e.renown,
        ironman: false,
    })
}

// ---------------------------------------------------------------------------------------
// Positions.

/// Mission-frame (x, z) of a geographic position.
fn frame_of(state: &SimState, g: GeoPos) -> (f64, f64) {
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    let d = origin.delta_to(WorldPos::from_geo(g));
    (d.x, d.z)
}

fn geo_of(state: &SimState, x: f64, z: f64) -> GeoPos {
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    origin
        .offset(glam::DVec3::new(x, 0.0, z))
        .wrapped()
        .to_geo()
}

/// Compass course (degrees) from (x, z) to (tx, tz): north is −z.
fn course_to((x, z): (f64, f64), (tx, tz): (f64, f64)) -> f64 {
    compass_degrees((tx - x).atan2(-(tz - z)))
}

fn step_along((x, z): (f64, f64), course_deg: f64, d: f64) -> (f64, f64) {
    let h = course_deg.to_radians();
    (x + h.sin() * d, z - h.cos() * d)
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn angle_diff(a: f64, b: f64) -> f64 {
    (a - b + 540.0).rem_euclid(360.0) - 180.0
}

/// The water along a course is at least `least` deep for `range` metres, and no quay or
/// pier wall stands across it.
fn clear(state: &SimState, from: (f64, f64), course: f64, range: f64, least: f64) -> bool {
    let step = (range / 12.0).max(100.0);
    let mut d = step;
    while d <= range + 1.0 {
        let p = step_along(from, course, d);
        if state.seabed.depth_at(p.0, p.1).is_some_and(|w| w < least) {
            return false;
        }
        d += step;
    }
    !walled(state, from, step_along(from, course, range))
}

/// A quay or pier wall reaching under the waterline stands across the line `a`-`b`
/// (the seabed shows water under the harbours' platforms; only the walls know them).
fn walled(state: &SimState, a: (f64, f64), b: (f64, f64)) -> bool {
    let Some(src) = state.collisions.statics.as_ref() else {
        return false;
    };
    let len = dist(a, b);
    let pieces = (len / WALL_PROBE_M).ceil().max(1.0);
    let mut walls = Vec::new();
    for k in 0..pieces as usize {
        let t = (k as f64 + 0.5) / pieces;
        let c = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        src.walls_near(c.0, c.1, len / pieces / 2.0 + 1.0, &mut walls);
    }
    let cross = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    walls.iter().any(|w| {
        let (c, d) = ((w.a.x, w.a.y), (w.b.x, w.b.y));
        w.top > 0.0
            && w.bottom < -WALL_DRAUGHT_M
            && (cross(a, b, c) > 0.0) != (cross(a, b, d) > 0.0)
            && (cross(c, d, a) > 0.0) != (cross(c, d, b) > 0.0)
    })
}

// ---------------------------------------------------------------------------------------
// The scripted captain.

#[derive(Debug, Clone, PartialEq)]
enum Mode {
    Transit,
    Attack {
        target: u32,
        since: f64,
    },
    Dived {
        until: f64,
    },
    Tanker {
        unit: u32,
        since: f64,
    },
    /// Aground: astern until then.
    Backing {
        until: f64,
    },
    /// Crippled under water: ballast blown, coming up.
    Blowing {
        since: f64,
    },
}

#[derive(Debug, Clone, Default)]
struct Counts {
    attacks: usize,
    torpedoes: usize,
    dives: usize,
    evasions: usize,
    tanker_visits: usize,
    tows: usize,
    groundings: usize,
    blows: usize,
    reliefs: usize,
    reports_sent: usize,
    orders_late: Vec<String>,
}

#[derive(Debug, Clone)]
struct Pilot {
    mode: Mode,
    counts: Counts,
    shots: BTreeMap<u32, u32>,
    last_shot: f64,
    tankers_seen: Vec<u32>,
    /// (time, position) samples for the stuck check.
    track: Vec<(f64, (f64, f64))>,
    /// Ordered course and when (for the order check).
    course: Option<(f64, f64)>,
    telegraph: String,
    depth_order: Option<(f64, f64)>,
    next_report: f64,
    /// When each working room's watch was last relieved (s; [`WATCH_ROOMS`]).
    relieved: [f64; WATCH_ROOMS.len()],
    /// When each torpedo room was last sent below or manned (s; [`TORPEDO_ROOMS`]).
    torpedo_rooms: [f64; TORPEDO_ROOMS.len()],
    /// When the damage-control team was last called (s).
    team_at: f64,
    /// No new blow before this (s): the last one did not bring her up.
    blow_again: f64,
    loiter: usize,
    /// Out of the harbour (past the base's departure point).
    left: bool,
    /// The planned route round the land (frame points), its goal and when it was made.
    route: Vec<(f64, f64)>,
    route_goal: (f64, f64),
    route_at: f64,
    /// The last point steered for (trace).
    target: (f64, f64),
}

impl Pilot {
    fn new() -> Self {
        Pilot {
            mode: Mode::Transit,
            counts: Counts::default(),
            shots: BTreeMap::new(),
            last_shot: -1e9,
            tankers_seen: Vec::new(),
            track: Vec::new(),
            course: None,
            telegraph: String::new(),
            depth_order: None,
            next_report: 6.0 * 3600.0,
            relieved: [-1e9; WATCH_ROOMS.len()],
            torpedo_rooms: [-1e9; TORPEDO_ROOMS.len()],
            team_at: -1e9,
            blow_again: 0.0,
            loiter: 0,
            left: false,
            route: Vec::new(),
            route_goal: (0.0, 0.0),
            route_at: -1e9,
            target: (0.0, 0.0),
        }
    }

    /// The orders for now (script text) and the requests for the board.
    fn decide(
        &mut self,
        state: &SimState,
        board: &PatrolBoard,
        home: GeoPos,
        start_at: (f64, f64),
    ) -> (String, Vec<PatrolRequest>, Option<(f64, f64)>) {
        let now = state.tick.seconds();
        let mut orders: Vec<String> = Vec::new();
        let mut requests = Vec::new();
        let mut tow = None;
        let Some(boat) = state.player().filter(|p| state.units[p.index()].alive) else {
            return (String::new(), requests, None);
        };
        let body = &state.bodies[boat.index()];
        let here = (body.position.x, body.position.z);
        let heading = compass_degrees(body.heading);
        let snap = Snapshot::capture(state);
        let player = snap.player.as_ref();
        let keel = player.map_or(0.0, |p| p.keel_depth);
        let surfaced = opensh_sim::physics::SubmarineParams::surfaced(body);
        let flooding = state.damage.flooding(boat);
        let battery = state.physics.battery(boat);
        // Up: surfaced, or afloat with the tower out (riding low on her damage water).
        let up = surfaced || player.is_some_and(|p| keel < p.depths.surface + AFLOAT_M);
        if std::env::var_os("OPENSH_SOAK_TRACE").is_some()
            && !surfaced
            && (now as u64) % 60 < STEP_S
        {
            eprintln!(
                "TRACE {now:.0} keel {keel:.2} y {:.2} pitch {:.2} vs {:.4} u {:.2} floor {:?} under {:?} contact {} exempt {} flood {:.2} air {:.2} batt {:.2} dmg {:.2} sinking {} detail {} mode {:?} order {:?}",
                body.position.y,
                body.pitch.to_degrees(),
                body.vertical_speed,
                body.speed,
                player.and_then(|p| p.seabed_depth),
                player.and_then(|p| p.depth_under_keel),
                state.seabed.in_contact(boat),
                state.seabed.exempt(boat),
                state.physics.main_flooded(boat),
                state.physics.air(boat),
                state.physics.battery(boat),
                state.damage.flooding(boat),
                state.damage.is_sinking(boat),
                state.detail.full(boat),
                self.mode,
                self.depth_order,
            );
        }

        // Order checks: a course ordered 10 minutes ago is steered (unless dived slow or the
        // rudder is wrecked); a crash dive gets below 15 m in 4 minutes; a surface order
        // surfaces in 15 minutes.
        if let Some((c, at)) = self.course
            && now - at > 600.0
            && now - at < 600.0 + STEP_S as f64
            && angle_diff(heading, c).abs() > 15.0
            && body.speed.abs() > 1.0
        {
            self.counts.orders_late.push(format!(
                "{:.0}s course {c:.0} ordered at {at:.0}s, heading {heading:.0}",
                now
            ));
        }
        if let Some((d, at)) = self.depth_order {
            let late = if d > 0.0 { 240.0 } else { 900.0 };
            if now - at > late && now - at < late + STEP_S as f64 {
                let ok = if d > 0.0 { keel > d * 0.7 } else { up };
                if !ok {
                    self.counts.orders_late.push(format!(
                        "{now:.0}s depth {d:.0} ordered at {at:.0}s, keel {keel:.1}"
                    ));
                }
            }
        }

        // The watches: a working room whose men tire to a low level is relieved by rested
        // men from the quarters, whatever she is doing (an engine room at None stops its
        // drive, twoteam/crew_spec_two_team.md 7.2 (A); OAE's diesel watch gets there in
        // about a day on the surface).
        self.relieve(&mut orders, &snap, now);
        // Water coming in (a hole from a collision or a hit): the damage-control team to
        // help the rooms' own men clear it (the extra `auto_repair_team`, on in the soak,
        // sends it to the room; a room's men alone may not keep up, an empty room repairs
        // nothing).
        if flooding > TEAM_FLOODING && now - self.team_at > RELIEVE_EVERY_S {
            orders.push("crew man damage-control".into());
            self.team_at = now;
        }

        // Crippled under water (heavy with damage water, or the battery flat): blow the
        // tanks and come up, whatever is near; no other depth order until she is up.
        if !up
            && !matches!(self.mode, Mode::Blowing { .. })
            && now >= self.blow_again
            && (flooding > CRIPPLED_FLOODING || battery < FLAT_BATTERY)
        {
            orders.push("blow".into());
            self.depth_order = Some((0.0, now));
            self.mode = Mode::Blowing { since: now };
            self.counts.blows += 1;
        }
        if let Mode::Blowing { since } = self.mode {
            // Up, or not up in an hour (on the floor, too heavy to rise): back to the
            // transit, whose surface orders and stuck check go on.
            if up || now - since > BLOW_GIVE_UP_S {
                if !up {
                    self.blow_again = now + BLOW_AGAIN_S;
                }
                self.mode = Mode::Transit;
            } else {
                self.set_telegraph(&mut orders, "slow");
                return (orders.join("; "), requests, None);
            }
        }

        // Aground: astern, then on by the soundings.
        // Dived onto the floor: up 10 m and on.
        if state.seabed.in_contact(boat) && !surfaced && keel > 15.0 {
            let d = (keel - 10.0).max(12.0);
            if self.depth_order.is_none_or(|(o, _)| (o - d).abs() > 3.0) {
                self.counts.groundings += 1;
                orders.push(format!("depth {d:.0}"));
                self.depth_order = Some((d, now));
            }
        } else if state.seabed.in_contact(boat) && !matches!(self.mode, Mode::Backing { .. }) {
            self.counts.groundings += 1;
            self.mode = Mode::Backing { until: now + 120.0 };
        }
        if let Mode::Backing { until } = self.mode {
            if now < until {
                self.set_telegraph(&mut orders, "full-astern");
                return (orders.join("; "), requests, None);
            }
            self.mode = Mode::Transit;
        }

        // Hostile aircraft near: down.
        let air_near = snap.contacts.iter().any(|c| {
            c.range < AIR_DIVE_M
                && snap.unit(c.target).is_some_and(|u| {
                    u.kind == UnitKind::Aircraft && u.side == Side::Allies && u.alive
                })
        });
        // Crippled (heavy with damage water) she stays up: diving again would lose her.
        let crippled = flooding > CRIPPLED_FLOODING;
        if air_near && surfaced && !crippled && !matches!(self.mode, Mode::Dived { .. }) {
            self.mode = Mode::Dived {
                until: now + DIVE_S,
            };
            self.counts.dives += 1;
            // A crash dive over deep water; over the shelf to 20 m above the floor.
            let floor = state.seabed.depth_at(here.0, here.1).unwrap_or(1000.0);
            if floor > 150.0 {
                orders.push("crash".into());
                self.depth_order = Some((40.0, now));
            } else {
                let d = (floor - 20.0).clamp(12.0, 60.0);
                orders.push(format!("depth {d:.0}"));
                self.depth_order = Some((d, now));
            }
        }
        // An escort close: down to 50 m (less over a shallow floor) for a while. During an
        // attack (at periscope depth) only one about to pass over the boat.
        let class_of = |id: opensh_sim::UnitId| state.class_of(id).category();
        let escort_range = if matches!(self.mode, Mode::Attack { .. }) {
            1200.0
        } else {
            ESCORT_DIVE_M
        };
        let escort = snap
            .contacts
            .iter()
            .filter(|c| {
                c.range < escort_range
                    && snap.unit(c.target).is_some_and(|u| {
                        u.side == Side::Allies
                            && u.alive
                            && class_of(c.target) == opensh_sim::state::ShipCategory::Warship
                    })
            })
            .min_by(|a, b| a.range.total_cmp(&b.range))
            .map(|c| {
                let b = &state.bodies[c.target.index()];
                (b.position.x, b.position.z)
            });
        let escort_near = escort.is_some();
        if escort_near && !crippled && !matches!(self.mode, Mode::Dived { .. }) {
            self.mode = Mode::Dived {
                until: now + DIVE_S,
            };
            self.counts.evasions += 1;
            let floor = state.seabed.depth_at(here.0, here.1).unwrap_or(1000.0);
            let d = (floor - 20.0).clamp(15.0, 50.0);
            orders.push(format!("depth {d:.0}"));
            self.depth_order = Some((d, now));
        }
        if let Mode::Dived { until } = self.mode {
            if now >= until && !air_near && !escort_near {
                self.mode = Mode::Transit;
                orders.push("surface".into());
                self.depth_order = Some((0.0, now));
            } else {
                if air_near || escort_near {
                    self.mode = Mode::Dived {
                        until: now + DIVE_S,
                    };
                }
                // Evading an escort: away from it (a new course only when it has moved well
                // round), over water deep enough for the boat.
                if let Some(e) = escort {
                    let away = course_to(e, here);
                    let least = keel + 8.0;
                    let course = [0.0, 30.0, -30.0, 60.0, -60.0, 90.0, -90.0]
                        .iter()
                        .map(|o| (away + o).rem_euclid(360.0))
                        .find(|c| clear(state, here, *c, EVADE_M, least))
                        .unwrap_or(away);
                    if self
                        .course
                        .is_none_or(|(c, _)| angle_diff(c, course).abs() > EVADE_TURN)
                    {
                        self.steer(&mut orders, now, course);
                    }
                }
                // Standard to get down, slow at depth (quieter, and the battery lasts).
                let down = self
                    .depth_order
                    .is_some_and(|(d, _)| d > 0.0 && keel > d - 5.0);
                self.set_telegraph(&mut orders, if down { "slow" } else { "standard" });
                return (orders.join("; "), requests, None);
            }
        }

        // Radio reports (the set's offers), every 12 hours surfaced.
        if surfaced && now >= self.next_report {
            self.next_report = now + 12.0 * 3600.0;
            requests.push(PatrolRequest::StatusReport);
            requests.push(PatrolRequest::WeatherReport);
            requests.push(PatrolRequest::NearestContact);
            self.counts.reports_sent += 3;
        }

        // A U-tanker near: lie beside it once.
        if self.mode == Mode::Transit
            && let Some((id, _)) = state
                .units
                .iter()
                .enumerate()
                .filter(|(i, u)| {
                    u.alive
                        && !u.removed
                        && !u.player
                        && u.kind == UnitKind::Submarine
                        && u.side == Side::Axis
                        && opensh_campaign::world::is_tanker(
                            &state.classes[u.class.0 as usize].name,
                        )
                        && !self.tankers_seen.contains(&(*i as u32))
                })
                .map(|(i, _)| {
                    let b = &state.bodies[i];
                    (i as u32, dist(here, (b.position.x, b.position.z)))
                })
                .filter(|(_, d)| *d < TANKER_M)
                .min_by(|a, b| a.1.total_cmp(&b.1))
        {
            self.tankers_seen.push(id);
            self.counts.tanker_visits += 1;
            self.mode = Mode::Tanker {
                unit: id,
                since: now,
            };
        }
        if let Mode::Tanker { unit, since } = self.mode.clone() {
            let u = &state.units[unit as usize];
            let b = &state.bodies[unit as usize];
            let there = (b.position.x, b.position.z);
            let d = dist(here, there);
            if !u.alive || u.removed || now - since > 4.0 * 3600.0 {
                self.mode = Mode::Transit;
            } else if d > 250.0 {
                let c = course_to(here, there);
                self.steer(&mut orders, now, c);
                self.set_telegraph(&mut orders, if d > 3000.0 { TRANSIT } else { "slow" });
                return (orders.join("; "), requests, None);
            } else {
                self.set_telegraph(&mut orders, "stop");
                if now - since > 3.0 * 3600.0 {
                    self.mode = Mode::Transit;
                }
                return (orders.join("; "), requests, None);
            }
        }

        // Hostile ships: attack (a few per patrol).
        if self.mode == Mode::Transit && self.shots.len() < MAX_TARGETS {
            let target = snap
                .contacts
                .iter()
                .filter(|c| c.range < ENGAGE_M)
                .filter(|c| {
                    snap.unit(c.target).is_some_and(|u| {
                        u.kind == UnitKind::Ship && u.side == Side::Allies && u.alive
                    }) && class_of(c.target) == opensh_sim::state::ShipCategory::Merchant
                })
                .filter(|c| !self.shots.contains_key(&c.target.0))
                .min_by(|a, b| a.range.total_cmp(&b.range));
            if let Some(c) = target {
                self.shots.insert(c.target.0, 0);
                self.counts.attacks += 1;
                self.mode = Mode::Attack {
                    target: c.target.0,
                    since: now,
                };
                requests.push(PatrolRequest::ContactReport);
            }
        }
        if let Mode::Attack { target, since } = self.mode.clone() {
            let u = &state.units[target as usize];
            let shots = self.shots.get(&target).copied().unwrap_or(0);
            let in_contact = snap.contacts.iter().any(|c| c.target.0 == target);
            if !u.alive
                || u.removed
                || shots >= SHOTS_PER_TARGET
                || now - since > ATTACK_LIMIT_S
                || (!in_contact && now - since > 600.0)
            {
                self.mode = Mode::Transit;
            } else {
                let b = &state.bodies[target as usize];
                let there = (b.position.x, b.position.z);
                let v = (b.heading.sin() * b.speed, -b.heading.cos() * b.speed);
                let range = dist(here, there);
                let tube = player.and_then(|p| {
                    p.tubes
                        .iter()
                        .find(|t| t.loaded.is_some() && !t.stern && t.reload_seconds <= 0.0)
                });
                if range < FIRE_M && now - self.last_shot > 90.0 {
                    if let Some(t) = tube {
                        let speed = t.torpedo_speed.unwrap_or(15.0).max(5.0);
                        let aim = lead(here, there, v, speed);
                        orders.push(format!("fire {} bearing={aim:.1} depth=3", t.index));
                        self.last_shot = now;
                        self.counts.torpedoes += 1;
                        *self.shots.entry(target).or_default() += 1;
                    } else if player.is_some_and(|p| {
                        p.tubes
                            .iter()
                            .all(|t| t.loaded.is_none() && t.reload_seconds <= 0.0)
                    }) {
                        // Out of torpedoes.
                        self.shots.insert(target, SHOTS_PER_TARGET);
                    }
                    self.set_telegraph(&mut orders, "slow");
                    let c = course_to(here, there);
                    self.steer(&mut orders, now, c);
                } else if range < SUBMERGE_M {
                    // Close in at periscope depth.
                    if surfaced && self.depth_order.is_none_or(|(d, _)| d <= 0.0) {
                        orders.push("periscope".into());
                        self.depth_order = Some((11.0, now));
                    }
                    let aim = lead(here, there, v, 3.5);
                    self.steer(&mut orders, now, aim);
                    self.set_telegraph(&mut orders, "standard");
                } else {
                    // Run to where the target will be.
                    let aim = lead(here, there, v, 8.0);
                    self.steer(&mut orders, now, aim);
                    self.set_telegraph(&mut orders, "flank");
                }
                return (orders.join("; "), requests, None);
            }
        }

        // Transit: out of the harbour by the base's departure point, the grid while
        // outbound and on station, the base when ordered home.
        let exit = frame_of(state, home);
        if !self.left && (dist(here, exit) < 1500.0 || dist(here, start_at) > 25_000.0) {
            self.left = true;
        }
        let near_home = dist(here, start_at) < 15_000.0 || dist(here, exit) < 10_000.0;
        let goal = if !self.left {
            exit
        } else {
            match board.phase {
                PatrolPhase::Outbound | PatrolPhase::OnStation => match &board.goal {
                    Some(sq) => {
                        // Deep points of the square, nearest the centre first: the way in
                        // goes to the first, the patrol moves on to the next every 3 hours.
                        let points = deep_points(state, sq);
                        if points.is_empty() {
                            frame_of(state, sq.centre())
                        } else if board.phase == PatrolPhase::OnStation {
                            let k = ((now / (3.0 * 3600.0)) as usize + self.loiter)
                                % points.len().min(4);
                            points[k]
                        } else {
                            points[0]
                        }
                    }
                    None => here,
                },
                PatrolPhase::Returning | PatrolPhase::InBase => exit,
            }
        };
        let want = course_to(here, goal);
        let (least, ahead) = if near_home {
            (HARBOUR_DEPTH_M, HARBOUR_LOOKAHEAD_M)
        } else {
            (SEA_DEPTH_M, LOOKAHEAD_M)
        };
        // In shallow water already: what is under the boat (less a margin) will do.
        let least = match state.seabed.depth_at(here.0, here.1) {
            Some(w) => least.min(w * 0.9).max(4.0),
            None => least,
        };
        // Land between here and the goal: round it by a planned route.
        let target = if clear(state, here, want, ROUTE_M.min(dist(here, goal)), least) {
            self.route.clear();
            goal
        } else {
            self.waypoint(state, here, goal, least, now)
        };
        self.target = target;
        let towards = course_to(here, target);
        let course = [
            0.0, 20.0, -20.0, 40.0, -40.0, 60.0, -60.0, 90.0, -90.0, 120.0, -120.0, 150.0, -150.0,
            180.0,
        ]
        .iter()
        .map(|o| (towards + o).rem_euclid(360.0))
        .find(|c| clear(state, here, *c, ahead.min(dist(here, target)), least))
        .unwrap_or(towards);
        // A hull close ahead (harbour traffic, a convoy): in the harbour a stop for one under
        // way, else a turn away from it. In the harbour "ahead" is on the course she is to
        // steer, not her heading (stopped beside the U-tanker with her bow on it, a hull
        // ahead of her heading would hold her there for good), and a hull lying still
        // (moored, the tanker) counts only within [`HARBOUR_STILL_M`] and is passed: a stop
        // for it would last for ever.
        let reach = if near_home { 900.0 } else { 500.0 };
        let along = if near_home { course } else { heading };
        let ahead_hull = state
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| {
                u.alive
                    && !u.removed
                    && !u.player
                    && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine)
            })
            .map(|(i, _)| {
                let b = &state.bodies[i];
                let p = (b.position.x, b.position.z);
                (dist(here, p), course_to(here, p), b.speed.abs() > STILL_MS)
            })
            .filter(|(d, c, moving)| {
                *d < reach
                    && angle_diff(*c, along).abs() < 60.0
                    && (!near_home || *moving || *d < HARBOUR_STILL_M)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let course = match ahead_hull {
            Some((_, c, _)) if !near_home => {
                let away = if angle_diff(c, heading) > 0.0 {
                    -70.0
                } else {
                    70.0
                };
                (heading + away).rem_euclid(360.0)
            }
            // Past a still hull in the harbour on the side of the course away from it.
            Some((_, c, false)) => {
                let away = if angle_diff(c, course) > 0.0 {
                    -70.0
                } else {
                    70.0
                };
                (c + away).rem_euclid(360.0)
            }
            _ => course,
        };
        self.steer(&mut orders, now, course);
        // Slow near the land: the way ahead shoals within 2 km, or the harbour.
        let shoal = !clear(state, here, heading, 2000.0, least);
        let slow = near_home || shoal;
        let telegraph = if near_home && ahead_hull.is_some_and(|(_, _, moving)| moving) {
            "stop"
        } else if slow {
            "standard"
        } else {
            TRANSIT
        };
        self.set_telegraph(&mut orders, telegraph);
        if !surfaced && keel > 5.0 && self.depth_order.is_none_or(|(d, _)| d != 0.0) {
            orders.push("surface".into());
            self.depth_order = Some((0.0, now));
        }

        // Stuck: too little made good in the window (aground in a bay, or circling): a tow
        // along the wanted course to deep water.
        self.track.push((now, here));
        self.track.retain(|(t, _)| now - t <= STUCK_WINDOW_S);
        if let Some((t0, p0)) = self.track.first()
            && now - t0 >= STUCK_WINDOW_S - STEP_S as f64
            && dist(*p0, here) < STUCK_MIN_M
        {
            let mut d = 2000.0;
            while d < 60_000.0 {
                let p = step_along(here, want, d);
                if state.seabed.depth_at(p.0, p.1).is_none_or(|w| w > 25.0) {
                    tow = Some(p);
                    break;
                }
                d += 2000.0;
            }
            self.track.clear();
            self.counts.tows += 1;
            self.loiter += 1;
        }
        (orders.join("; "), requests, tow)
    }

    /// The point of the planned route to steer for: replanned every 20 minutes, for a new
    /// goal, or when the boat is off it; the farthest route point within sight over water.
    fn waypoint(
        &mut self,
        state: &SimState,
        here: (f64, f64),
        goal: (f64, f64),
        least: f64,
        now: f64,
    ) -> (f64, f64) {
        let near = |r: &[(f64, f64)]| {
            r.iter()
                .enumerate()
                .min_by(|a, b| dist(*a.1, here).total_cmp(&dist(*b.1, here)))
                .map(|(i, p)| (i, dist(*p, here)))
        };
        let stale = now - self.route_at > 1200.0
            || dist(goal, self.route_goal) > 1000.0
            || near(&self.route).is_none_or(|(_, d)| d > 4000.0);
        if stale {
            self.route = plan(state, here, goal, least);
            self.route_goal = goal;
            self.route_at = now;
        }
        let Some((i, _)) = near(&self.route) else {
            return goal;
        };
        // At least two cells on (the route's cells are checked at their centres only).
        let mut best = self.route[(i + 2).min(self.route.len() - 1)];
        for p in self.route.iter().skip(i + 3).take(30) {
            let c = course_to(here, *p);
            if clear(state, here, c, dist(here, *p), least * 0.5) {
                best = *p;
            } else {
                break;
            }
        }
        best
    }

    /// Relieves a tired watch: the room's men to the quarters, rested men in their place
    /// (`crew rest <room>; crew man <room>`; an empty room is manned), at most once an
    /// hour per room.
    fn relieve(&mut self, orders: &mut Vec<String>, snap: &Snapshot, now: f64) {
        let Some(crew) = snap.player.as_ref().and_then(|p| p.crew.as_ref()) else {
            return;
        };
        for (k, (name, room)) in WATCH_ROOMS.iter().enumerate() {
            let Some(c) = crew.compartments.iter().find(|c| c.compartment == *room) else {
                continue;
            };
            let tired =
                c.fatigue >= RELIEVE_FATIGUE || c.level == opensh_sim::crew::EfficiencyLevel::None;
            if !tired || now - self.relieved[k] < RELIEVE_EVERY_S {
                continue;
            }
            // An empty room (its men lost or moved) is only manned.
            if !c.crew.is_empty() {
                orders.push(format!("crew rest {name}"));
            }
            orders.push(format!("crew man {name}"));
            self.relieved[k] = now;
            self.counts.reliefs += 1;
        }
        let attacking = matches!(self.mode, Mode::Attack { .. });
        for (k, (name, room)) in TORPEDO_ROOMS.iter().enumerate() {
            let Some(c) = crew.compartments.iter().find(|c| c.compartment == *room) else {
                continue;
            };
            if now - self.torpedo_rooms[k] < RELIEVE_EVERY_S {
                continue;
            }
            let order = if attacking && k == 0 && c.crew.is_empty() {
                "man"
            } else if self.mode == Mode::Transit && !c.crew.is_empty() {
                "rest"
            } else {
                continue;
            };
            orders.push(format!("crew {order} {name}"));
            self.torpedo_rooms[k] = now;
        }
    }

    fn steer(&mut self, orders: &mut Vec<String>, now: f64, course: f64) {
        let changed = self
            .course
            .is_none_or(|(c, _)| angle_diff(c, course).abs() > 2.0);
        if changed {
            orders.push(format!("course {course:.1}"));
            self.course = Some((course, now));
        }
    }

    fn set_telegraph(&mut self, orders: &mut Vec<String>, t: &str) {
        if self.telegraph != t {
            orders.push(format!("telegraph {t}"));
            self.telegraph = t.to_string();
        }
    }
}

/// Points of a 7 × 7 net over the square with more than 40 m of water, nearest the centre
/// first (frame coordinates).
fn deep_points(state: &SimState, sq: &opensh_campaign::grid::GridSquare) -> Vec<(f64, f64)> {
    let (w, h) = (sq.east - sq.west, sq.north - sq.south);
    let c = frame_of(state, sq.centre());
    let mut out: Vec<(f64, f64)> = (0..49)
        .map(|k| {
            let g = GeoPos::new(
                sq.west + w * (0.5 + f64::from(k % 7)) / 7.0,
                sq.north - h * (0.5 + f64::from(k / 7)) / 7.0,
                0.0,
            );
            frame_of(state, g)
        })
        .filter(|p| state.seabed.depth_at(p.0, p.1).is_none_or(|d| d > 40.0))
        .collect();
    out.sort_by(|a, b| dist(*a, c).total_cmp(&dist(*b, c)));
    out
}

/// A route from `here` towards `goal` over water at least `least` deep: A* on a grid of
/// [`PLAN_CELL_M`] cells within [`PLAN_M`] of the boat, ending at the goal or at the
/// border cell that leaves the least way to it. Unknown depths count as water. Empty when
/// there is none.
fn plan(state: &SimState, here: (f64, f64), goal: (f64, f64), least: f64) -> Vec<(f64, f64)> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let cell = PLAN_CELL_M;
    let n = (PLAN_M / cell) as i64;
    let side = (2 * n + 1) as usize;
    let at = |i: i64, j: i64| (here.0 + i as f64 * cell, here.1 + j as f64 * cell);
    let index = |i: i64, j: i64| ((j + n) as usize) * side + (i + n) as usize;
    let mut water: Vec<Option<bool>> = vec![None; side * side];
    let mut is_water = |i: i64, j: i64| -> bool {
        let k = index(i, j);
        *water[k].get_or_insert_with(|| {
            let p = at(i, j);
            state.seabed.depth_at(p.0, p.1).is_none_or(|w| w >= least)
        })
    };
    let goal_in = (goal.0 - here.0).abs() <= PLAN_M && (goal.1 - here.1).abs() <= PLAN_M;
    let gi = (((goal.0 - here.0) / cell).round() as i64).clamp(-n, n);
    let gj = (((goal.1 - here.1) / cell).round() as i64).clamp(-n, n);
    let h = |i: i64, j: i64| dist(at(i, j), goal);
    let mut cost = vec![f64::INFINITY; side * side];
    let mut from = vec![usize::MAX; side * side];
    let mut open = BinaryHeap::new();
    cost[index(0, 0)] = 0.0;
    open.push((Reverse((h(0, 0) * 10.0) as i64), 0i64, 0i64));
    let mut end = None;
    while let Some((_, i, j)) = open.pop() {
        let k = index(i, j);
        let border = i.abs() == n || j.abs() == n;
        if (goal_in && i == gi && j == gj) || (!goal_in && border) {
            end = Some(k);
            break;
        }
        for (di, dj) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ] {
            let (a, b) = (i + di, j + dj);
            // The cells round the boat count as water (a narrow harbour at this scale).
            let close = a.abs() <= 2 && b.abs() <= 2;
            if a.abs() > n || b.abs() > n || !(close || is_water(a, b)) {
                continue;
            }
            let step = if di != 0 && dj != 0 {
                cell * std::f64::consts::SQRT_2
            } else {
                cell
            };
            let c = cost[k] + step;
            let kb = index(a, b);
            if c < cost[kb] {
                cost[kb] = c;
                from[kb] = k;
                open.push((Reverse(((c + h(a, b)) * 10.0) as i64), a, b));
            }
        }
    }
    let Some(mut k) = end else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while k != usize::MAX {
        let (i, j) = ((k % side) as i64 - n, (k / side) as i64 - n);
        out.push(at(i, j));
        k = from[k];
    }
    out.reverse();
    out
}

/// The compass course (degrees) to meet a target at `there` moving with `v` (m/s) from
/// `here` at `speed` (else straight at it).
fn lead(here: (f64, f64), there: (f64, f64), v: (f64, f64), speed: f64) -> f64 {
    let r = (there.0 - here.0, there.1 - here.1);
    let a = v.0 * v.0 + v.1 * v.1 - speed * speed;
    let b = 2.0 * (r.0 * v.0 + r.1 * v.1);
    let c = r.0 * r.0 + r.1 * r.1;
    let disc = b * b - 4.0 * a * c;
    let t = if a.abs() < 1e-9 {
        -c / b
    } else if disc >= 0.0 {
        let s = disc.sqrt();
        let (t1, t2) = ((-b - s) / (2.0 * a), (-b + s) / (2.0 * a));
        [t1, t2]
            .into_iter()
            .filter(|t| *t > 0.0)
            .fold(f64::NAN, f64::min)
    } else {
        f64::NAN
    };
    let p = if t.is_finite() && t > 0.0 {
        (there.0 + v.0 * t, there.1 + v.1 * t)
    } else {
        there
    };
    course_to(here, p)
}

// ---------------------------------------------------------------------------------------
// Loading as the game does.

/// The scenario made ready to run as the headless runs and the window do: weather, sea,
/// visibility, sea floor, the data set's tuning, the torpedo date; then the session with the
/// message log and the recognition manual.
fn session_of(
    vfs: &Vfs,
    profile: &opensh::profile::GameProfile,
    land: Option<&std::sync::Arc<opensh::land::LandData>>,
    loaded: Loaded,
) -> Session {
    let (mut scenario, own_weather) = (loaded.scenario, loaded.own_weather);
    let weather = opensh::sea::scenario_weather(scenario.weather, own_weather, None);
    let info = MissionInfo::of(&scenario).unwrap();
    let sea_type = opensh::sky::sea_type(vfs, &info);
    opensh::sky::start_weather(&mut scenario.state, weather, &info, sea_type);
    let visibility = opensh::sky::sensor_visibility(&weather, &info, sea_type);
    if !opensh::sky::is_restored(&scenario.state) {
        scenario.state.sensors.environment.visibility = visibility;
    }
    scenario.state.sea.prepare();
    opensh::seabed::install(&mut scenario.state, land);
    let limits = opensh::profile::CompressionLimits::load(vfs, &profile.settings);
    scenario.state.set_tuning(opensh::profile::load_tuning(
        vfs,
        &profile.settings,
        &limits,
    ));
    // The bot mans the damage-control team when water comes in but cannot tell which room
    // floods: the extra sends the manned team where it is needed most (without it the
    // team stays idle until sent, `documentation/simulation/damage-control.md`).
    scenario
        .state
        .fidelity
        .set(opensh_sim::fidelity::Switch::AutoRepairTeam, true);
    let mut session = Session::new(scenario).unwrap();
    session.state.weapons.config.date = Some(session.info.date_yyyymmdd());
    session.patrol = loaded.patrol;
    session.log = EventLog::new(
        Messages::load(vfs, "en"),
        opensh::profile::report_rules(vfs, &profile.settings),
    );
    session.log.set_visibility(visibility);
    session.attack.book = RecognitionBook::load(vfs, "en");
    session.attack.messages = session.log.messages().clone();
    session
}

fn board_of(session: &Session) -> SharedBoard {
    session
        .patrol
        .as_ref()
        .and_then(|p| p.board())
        .expect("a career patrol has a board")
}

/// One pilot step: decide, post the requests, tow if stuck, run [`STEP_S`].
fn step(session: &mut Session, pilot: &mut Pilot, home: GeoPos, start_at: (f64, f64)) {
    let shared = board_of(session);
    let board = shared.lock().unwrap().clone();
    let t0 = Instant::now();
    let (text, requests, tow) = pilot.decide(&session.state, &board, home, start_at);
    PILOT_NS.fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
    if std::env::var_os("OPENSH_SOAK_TRACE").is_some()
        && let Some(p) = session.state.player()
    {
        let b = &session.state.bodies[p.index()];
        let g = geo_of(&session.state, b.position.x, b.position.z);
        println!(
            "trace {:.0}s {:.4}N {:.4}E {:.1}km hdg {:.0} {:.1}kn depth {:.1} {:?} {:?} route {} end {:?} target {:.1}km at {:.0} | {text}",
            session.state.tick.seconds(),
            g.lat,
            g.lon,
            dist((b.position.x, b.position.z), start_at) / 1000.0,
            compass_degrees(b.heading),
            b.speed * 1.943_844,
            b.depth(),
            pilot.mode,
            board.phase,
            pilot.route.len(),
            pilot.route.last().map(|p| {
                let g = geo_of(&session.state, p.0, p.1);
                (g.lat as f32, g.lon as f32)
            }),
            dist((b.position.x, b.position.z), pilot.target) / 1000.0,
            course_to((b.position.x, b.position.z), pilot.target),
        );
    }
    if !requests.is_empty() {
        let reader = BoardReader::new(shared);
        for r in requests {
            reader.request(r);
        }
    }
    if let Some((x, z)) = tow
        && let Some(p) = session.state.player()
    {
        let b = &mut session.state.bodies[p.index()];
        b.position.x = x;
        b.position.z = z;
    }
    let mut script = if text.is_empty() {
        Vec::new()
    } else {
        opensh::script::parse(&text).unwrap_or_else(|e| panic!("pilot script `{text}`: {e}"))
    };
    for e in &mut script {
        e.at = session.state.tick;
    }
    session.run(&script, STEP_S * u64::from(TICKS_PER_SECOND), |_| 0.0);
    SIM_SECONDS.store(session.state.tick.seconds() as u64, Ordering::Relaxed);
}

// ---------------------------------------------------------------------------------------
// Save → load → continue.

/// Saves the running patrol, loads it into a second session, runs both [`CHECK_S`] with the
/// same pilot, and returns the differences (empty: the same).
fn round_trip(
    vfs: &Vfs,
    profile: &opensh::profile::GameProfile,
    land: Option<&std::sync::Arc<opensh::land::LandData>>,
    session: &mut Session,
    pilot: &mut Pilot,
    home: GeoPos,
    start_at: (f64, f64),
) -> Result<Vec<String>, String> {
    let rules = opensh::profile::SetRules::of(vfs, profile);
    let save_profile = opensh::campaign::career::save_profile(vfs, rules.profile);
    let careers = session
        .patrol
        .as_ref()
        .and_then(|p| p.career())
        .and_then(|r| r.save_path())
        .and_then(Path::parent)
        .map(Path::to_path_buf);
    let body = saves::capture(&session.state, session.patrol.as_ref())
        .map_err(|e| format!("capture: {e}"))?;
    let text = saves::compose(&Source::Career, "soak", &body, &save_profile);
    let file = saves::parse(&text, &save_profile).map_err(|e| format!("parse: {e}"))?;
    let loaded = saves::rebuild(vfs, &rules, careers.as_deref(), &file)
        .map_err(|e| format!("rebuild: {e:#}"))?;
    let mut other = session_of(vfs, profile, land, loaded);
    // The restored game goes on from the save: the weather and the sea as saved.
    let mut copy = pilot.clone();
    // The patrol that goes on meets what a load re-makes on purpose (the beams, the crush
    // spread: `SimState::apply_load_resets`, `documentation/saves.md`).
    session.state.apply_load_resets();
    // Caches the simulation fills again as it runs (the sea floor samples, the air bases
    // of the next streaming step) may differ right after loading; what counts is the state
    // after running on. The first differences are kept for the report.
    let first = opensh_sim::save::differences(&session.state, &other.state);
    let end = session.state.tick.0 + CHECK_S * u64::from(TICKS_PER_SECOND);
    while session.state.tick.0 < end {
        step(session, pilot, home, start_at);
        step(&mut other, &mut copy, home, start_at);
    }
    let mut diff = opensh_sim::save::differences(&session.state, &other.state);
    let (na, nb) = (session.state.units.len(), other.state.units.len());
    if na != nb {
        let (long, short) = if na > nb {
            (&session.state, &other.state)
        } else {
            (&other.state, &session.state)
        };
        let extra: Vec<String> = long.units[short.units.len()..]
            .iter()
            .map(|u| {
                format!(
                    "{} ({:?} {})",
                    u.name, u.kind, long.classes[u.class.0 as usize].name
                )
            })
            .collect();
        diff.insert(
            0,
            format!(
                "units {na} (saved run) vs {nb} (loaded run); only in the {} run: {}",
                if na > nb { "saved" } else { "loaded" },
                extra.join(", ")
            ),
        );
    }
    let (a, b) = (
        format!("{:?}", Snapshot::capture(&session.state)),
        format!("{:?}", Snapshot::capture(&other.state)),
    );
    if diff.is_empty() && a != b {
        let at = a
            .bytes()
            .zip(b.bytes())
            .position(|(x, y)| x != y)
            .unwrap_or(0);
        diff.push(format!(
            "snapshots differ at byte {at}: …{}… vs …{}…",
            &a[at.saturating_sub(80)..(at + 80).min(a.len())],
            &b[at.saturating_sub(80)..(at + 80).min(b.len())]
        ));
    }
    let (pa, pb) = (
        session.patrol.as_ref().map(|p| p.stats()),
        other.patrol.as_ref().map(|p| p.stats()),
    );
    if pa != pb {
        diff.push(format!("streaming: {pa:?} vs {pb:?}"));
    }
    let (ba, bb) = (
        board_of(session).lock().unwrap().phase,
        board_of(&other).lock().unwrap().phase,
    );
    if ba != bb {
        diff.push(format!("patrol phase: {ba:?} vs {bb:?}"));
    }
    if !diff.is_empty() {
        diff.insert(0, format!("after {CHECK_S} s:"));
        if !first.is_empty() {
            diff.push("right after loading:".into());
            diff.extend(first.into_iter().take(4));
        }
    }
    Ok(diff)
}

// ---------------------------------------------------------------------------------------
// The run.

/// A save → load check: its point, the simulated time (s), the differences or the error.
type Check = (&'static str, f64, Result<Vec<String>, String>);

#[derive(Debug, Default)]
struct Hour {
    /// Wall time of the game (the captain's own time taken out).
    wall_s: f64,
    /// The captain's wall time.
    pilot_s: f64,
    units: usize,
    /// Units in the state, the removed ones too.
    rows: usize,
    heap: usize,
    /// The hour's ticks (µs): median, 99th percentile, mean, worst.
    tick: [f32; 4],
    /// The hour's slowest systems (ms per tick).
    systems: Vec<(&'static str, f64)>,
}

/// The heap at the end of hour `i` (index) as (simulated day, MB) samples.
fn heap_samples(hours: &[Hour]) -> Vec<(f64, f64)> {
    hours
        .iter()
        .enumerate()
        .map(|(i, h)| ((i + 1) as f64 / 24.0, mb(h.heap)))
        .collect()
}

/// The heap's least-squares slope over a window of hourly samples.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Slope {
    mb_per_day: f64,
    /// The window's first and last sample (simulated days).
    from: f64,
    to: f64,
    samples: usize,
}

impl Slope {
    fn text(&self) -> String {
        format!(
            "{:+.2} MB/day over days {:.1}-{:.1} ({} samples)",
            self.mb_per_day, self.from, self.to, self.samples
        )
    }
}

/// The least-squares slope of (day, MB) samples from day `from` on (`None` with fewer than
/// two samples or no spread in time). A straight fit, so a busy last hour weighs no more
/// than a quiet one.
fn heap_slope(samples: &[(f64, f64)], from: f64) -> Option<Slope> {
    let w: Vec<(f64, f64)> = samples.iter().copied().filter(|p| p.0 >= from).collect();
    if w.len() < 2 {
        return None;
    }
    let n = w.len() as f64;
    let mx = w.iter().map(|p| p.0).sum::<f64>() / n;
    let my = w.iter().map(|p| p.1).sum::<f64>() / n;
    let sxx: f64 = w.iter().map(|p| (p.0 - mx).powi(2)).sum();
    if sxx <= 0.0 {
        return None;
    }
    let sxy: f64 = w.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    Some(Slope {
        mb_per_day: sxy / sxx,
        from: w[0].0,
        to: w[w.len() - 1].0,
        samples: w.len(),
    })
}

/// The heap at the end of a simulated day: in all, by the allocator's tags, and the
/// simulation's tables (bytes).
#[derive(Debug, Clone)]
struct DayMark {
    day: usize,
    heap: usize,
    by_tag: Vec<(&'static str, usize)>,
    tables: Vec<(&'static str, usize)>,
}

/// The heap's mark now (`heap`: the run's heap above its base).
fn day_mark(day: usize, heap: usize, state: &SimState, log: &EventLog) -> DayMark {
    DayMark {
        day,
        heap,
        by_tag: report()
            .by_tag
            .iter()
            .map(|(t, b)| (t.name(), *b))
            .collect(),
        tables: state_tables(state, log),
    }
}

/// A mark's heap, its largest tags and tables (MB).
fn mark_line(when: &str, m: &DayMark) -> String {
    let top = |v: &[(&'static str, usize)]| {
        let mut v: Vec<(&'static str, usize)> = v.to_vec();
        v.sort_by_key(|p| std::cmp::Reverse(p.1));
        v.iter()
            .filter(|(_, b)| *b >= 50_000)
            .take(10)
            .map(|(n, b)| format!("{n} {:.1}", *b as f64 / 1e6))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "heap {when}: {:.1} MB; by tag (MB, the process): {}; tables (MB, clones): {}",
        mb(m.heap),
        top(&m.by_tag),
        top(&m.tables)
    )
}

/// The heap a clone of `v` takes (bytes). The counter is process-wide: what another thread
/// allocates meanwhile (the streaming's worker) counts too, so read it as an estimate.
fn clone_bytes<T: Clone>(v: &T) -> usize {
    let before = report().total;
    let copy = std::hint::black_box(v.clone());
    let after = report().total;
    drop(copy);
    after.saturating_sub(before)
}

/// The heap the simulation's tables and the message log take (their clones, bytes).
fn state_tables(state: &SimState, log: &EventLog) -> Vec<(&'static str, usize)> {
    let s = state;
    vec![
        ("units", clone_bytes(&s.units)),
        ("bodies", clone_bytes(&s.bodies)),
        ("classes", clone_bytes(&s.classes)),
        ("physics", clone_bytes(&s.physics)),
        ("weapons", clone_bytes(&s.weapons)),
        ("tdc", clone_bytes(&s.tdc)),
        ("damage", clone_bytes(&s.damage)),
        ("sensors", clone_bytes(&s.sensors)),
        ("ai", clone_bytes(&s.ai)),
        ("asw", clone_bytes(&s.asw)),
        ("sea", clone_bytes(&s.sea)),
        ("crew", clone_bytes(&s.crew)),
        ("avoid", clone_bytes(&s.avoid)),
        ("collisions", clone_bytes(&s.collisions)),
        ("air", clone_bytes(&s.air)),
        ("guns", clone_bytes(&s.guns)),
        ("land", clone_bytes(&s.land)),
        ("searchlights", clone_bytes(&s.searchlights)),
        ("fittings", clone_bytes(&s.fittings)),
        ("fire", clone_bytes(&s.fire)),
        ("convoy", clone_bytes(&s.convoy)),
        ("seabed", clone_bytes(&s.seabed)),
        ("mission", clone_bytes(&s.mission)),
        ("supplies", clone_bytes(&s.supplies)),
        ("hazards", clone_bytes(&s.hazards)),
        ("detail", clone_bytes(&s.detail)),
        ("state in all", clone_bytes(s)),
        ("message log", clone_bytes(log)),
    ]
}

/// The heap's growth from day mark `a` to `b`: in all, the tags and the tables that grew
/// most, and what the tables do not hold (the patrol's campaign and world, the caches).
fn growth_lines(a: &DayMark, b: &DayMark) -> Vec<String> {
    let days = (b.day - a.day) as f64;
    let delta = |x: &[(&'static str, usize)], y: &[(&'static str, usize)]| {
        let mut out: Vec<(&'static str, f64)> = y
            .iter()
            .map(|(name, after)| {
                let before = x.iter().find(|(n, _)| n == name).map_or(0, |p| p.1);
                (*name, (*after as f64 - before as f64) / 1e6)
            })
            .filter(|(_, d)| d.abs() >= 0.005)
            .collect();
        out.sort_by(|p, q| q.1.abs().total_cmp(&p.1.abs()));
        out
    };
    let list = |v: &[(&'static str, f64)]| {
        v.iter()
            .take(10)
            .map(|(n, d)| format!("{n} {d:+.2}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let heap = (b.heap as f64 - a.heap as f64) / 1e6;
    let tables = delta(&a.tables, &b.tables);
    let state = tables
        .iter()
        .find(|(n, _)| *n == "state in all")
        .map_or(0.0, |p| p.1);
    let log = tables
        .iter()
        .find(|(n, _)| *n == "message log")
        .map_or(0.0, |p| p.1);
    vec![
        format!(
            "heap growth days {}-{}: {heap:+.1} MB ({:+.2} MB/day); the state {state:+.2}, the message log {log:+.2}, the rest (patrol, caches) {:+.2} MB",
            a.day,
            b.day,
            heap / days,
            heap - state - log
        ),
        format!(
            "heap growth by tag (MB): {}",
            list(&delta(&a.by_tag, &b.by_tag))
        ),
        format!(
            "heap growth by table (MB, clones): {}",
            list(
                &tables
                    .iter()
                    .copied()
                    .filter(|(n, _)| *n != "state in all")
                    .collect::<Vec<_>>()
            )
        ),
    ]
}

/// Tick times (µs) in buckets 5 % apart: quantiles without keeping every tick.
#[derive(Debug, Clone)]
struct TickHist {
    buckets: Vec<u64>,
    count: u64,
    sum: f64,
    max: f32,
}

impl TickHist {
    const STEP: f32 = 1.05;

    fn new() -> Self {
        Self {
            buckets: vec![0; 400],
            count: 0,
            sum: 0.0,
            max: 0.0,
        }
    }

    fn add(&mut self, us: f32) {
        let i = (us.max(1.0).ln() / Self::STEP.ln()) as usize;
        let last = self.buckets.len() - 1;
        self.buckets[i.min(last)] += 1;
        self.count += 1;
        self.sum += f64::from(us);
        self.max = self.max.max(us);
    }

    fn merge(&mut self, o: &TickHist) {
        for (a, b) in self.buckets.iter_mut().zip(&o.buckets) {
            *a += b;
        }
        self.count += o.count;
        self.sum += o.sum;
        self.max = self.max.max(o.max);
    }

    /// The `q` quantile (the bucket's middle).
    fn quantile(&self, q: f64) -> f32 {
        let want = (q * self.count as f64).ceil() as u64;
        let mut seen = 0;
        for (i, n) in self.buckets.iter().enumerate() {
            seen += n;
            if seen >= want.max(1) {
                return Self::STEP.powf(i as f32 + 0.5);
            }
        }
        self.max
    }

    fn mean(&self) -> f32 {
        (self.sum / self.count.max(1) as f64) as f32
    }

    fn summary(&self) -> [f32; 4] {
        [
            self.quantile(0.5),
            self.quantile(0.99),
            self.mean(),
            self.max,
        ]
    }
}

/// The game's compression when the player keeps asking for the data set's maximum: the
/// simulation's attention events and the game's held ceilings (land, hunted, contacts,
/// damage, crew) drop it as the simulation thread does; the player raises it again after
/// [`RAISE_S`] without a drop, never above the ceiling held then. What is reached is the
/// lower of that and what the tick cost allows (`documentation/game/threads.md`).
struct Compression {
    limits: opensh::profile::CompressionLimits,
    watch: opensh::compression_watch::CompressionWatch,
    asked: u32,
    quiet_s: f64,
    drops: u32,
    /// Simulated seconds and wall seconds the game would take for them.
    sim_s: f64,
    wall_s: f64,
    /// Simulated seconds at each asked compression.
    at: BTreeMap<u32, f64>,
}

/// Simulated seconds without a drop before the player raises the compression again.
const RAISE_S: f64 = 60.0;

impl Compression {
    /// One pilot step of `dt` simulated seconds with these events and a mean tick of
    /// `tick_us`.
    fn step(&mut self, state: &SimState, events: &[opensh_sim::SimEvent], dt: f64, tick_us: f64) {
        let ceiling = self.watch.check(state, &self.limits);
        let cap = self
            .limits
            .limit(events, state, self.asked)
            .into_iter()
            .chain(ceiling)
            .min();
        match cap {
            Some(c) if c < self.asked => {
                self.asked = c.max(1);
                self.drops += 1;
                self.quiet_s = 0.0;
            }
            _ => {
                self.quiet_s += dt;
                if self.quiet_s >= RAISE_S {
                    let top = self.limits.maximum;
                    self.asked = ceiling.map_or(top, |c| c.min(top)).max(1);
                }
            }
        }
        let capacity = 1e6 / (f64::from(TICKS_PER_SECOND) * tick_us.max(1e-3));
        let reached = f64::from(self.asked).min(capacity);
        self.sim_s += dt;
        self.wall_s += dt / reached;
        *self.at.entry(self.asked).or_default() += dt;
    }
}

#[test]
#[ignore = "needs a data set; tools/soak.py runs the matrix"]
fn stress_soak_career_patrol() {
    install_catch();
    let spec = spec();
    let Some(root) = root_of(&spec.set) else {
        eprintln!("skipped: no data root for `{}`", spec.set);
        return;
    };
    let label = format!("{}:{}:{}", spec.set, spec.year, spec.seed);
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| soak(&spec, &root)));
    let summary = match &outcome {
        Ok(s) => s.clone(),
        Err(p) => {
            let msg = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            let mut s = Summary::default();
            s.problems.push(format!("PANIC: {msg}"));
            s
        }
    };
    let text = summary.render(&label);
    println!("{text}");
    if let Some(dir) = std::env::var_os("OPENSH_SOAK_OUT") {
        let dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        let name = label.replace(':', "-");
        let _ = std::fs::write(dir.join(format!("{name}.txt")), &text);
    }
    if let Err(p) = outcome {
        std::panic::resume_unwind(p);
    }
    assert!(
        summary.problems.is_empty(),
        "{label}: {} problems",
        summary.problems.len()
    );
}

#[derive(Debug, Default, Clone)]
struct Summary {
    lines: Vec<String>,
    problems: Vec<String>,
    warnings: Vec<String>,
    key: BTreeMap<&'static str, String>,
}

impl Summary {
    fn render(&self, label: &str) -> String {
        let mut out = format!("== soak {label}\n");
        for l in &self.lines {
            let _ = writeln!(out, "  {l}");
        }
        let _ = writeln!(out, "  warnings ({}):", self.warnings.len());
        for w in &self.warnings {
            let _ = writeln!(out, "    {w}");
        }
        let _ = writeln!(out, "  problems ({}):", self.problems.len());
        for p in &self.problems {
            let _ = writeln!(out, "    {p}");
        }
        let kv: Vec<String> = self.key.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let _ = writeln!(
            out,
            "SOAK {label} problems={} warnings={} {}",
            self.problems.len(),
            self.warnings.len(),
            kv.join(" ")
        );
        out
    }
}

fn soak(spec: &RunSpec, root: &Path) -> Summary {
    let mut sum = Summary::default();
    let wall = Instant::now();
    let tmp = std::env::temp_dir().join(format!(
        "opensh-soak-{}-{}-{}-{}",
        spec.set,
        spec.year,
        spec.seed,
        std::process::id()
    ));
    let _ = std::fs::create_dir_all(&tmp);
    let careers = tmp.join("careers");
    let _ = std::fs::create_dir_all(&careers);
    // The game's data opening (profile, world rules, optics), with a settings file of its
    // own (none: the defaults), never the user's.
    let args = opensh::cli::Args::try_parse_from([
        "opensh".into(),
        "--data".into(),
        root.as_os_str().to_owned(),
        "--config".into(),
        tmp.join("settings.ini").into_os_string(),
    ])
    .unwrap();
    let (vfs, profile) = opensh::session::open_data(&args).unwrap();
    let rules = opensh::profile::SetRules::of(&vfs, &profile);
    let heap_base = report().total;

    // A new career at the year's first flotilla entry, launched as the menus launch it.
    let data = CareerData::load(&vfs);
    let start = career_start(&data, spec.year).expect("a career start for the year");
    sum.lines.push(format!(
        "career: flotilla {} entry {} ({}-{:02}), {} from {}",
        start.flotilla, start.entry, start.year, start.month, start.boat, start.base_name
    ));
    let model = realism_model(&vfs);
    let mut realism = opensh::config::defaults(&model).realism;
    if spec.goal_days.is_some() {
        // A long patrol outlasts the tanks at the transit's speed: the player's realism
        // switch for limited fuel is off, as a player sets it for a long patrol.
        if let Some(i) = opensh_sim::realism::KEYS
            .iter()
            .position(|k| *k == "LimitedFuel")
        {
            realism[i] = false;
        }
    }
    let launch = Launch::Career(CareerLaunch {
        start,
        realism,
        career: None,
        captain: format!("Soak {}", spec.seed),
        language: "en".into(),
    });
    let t_load = Instant::now();
    let mut loaded = launch
        .load(&vfs, &rules, Some(&careers), spec.seed)
        .expect("the career patrol loads");
    let land = opensh::land::LandData::open(&vfs);
    let run = loaded
        .patrol
        .as_mut()
        .and_then(|p| p.career_mut())
        .expect("career run");
    // A long patrol stays on station until its goal day; the run then sends her home.
    let long_hours = spec.goal_days.map(|g| (g * 24.0).ceil() as u32);
    if let Some(h) = spec.station_hours.or(long_hours) {
        run.tracker.orders.station_hours = h;
    }
    let orders = run.tracker.orders.clone();
    let save_file = run.save_path().map(Path::to_path_buf);
    let home = orders.departure_geo();
    let mut session = session_of(&vfs, &profile, land.as_ref(), loaded);
    let load_s = t_load.elapsed().as_secs_f64();
    let start_at = {
        let p = session.state.player().expect("player");
        let b = &session.state.bodies[p.index()];
        (b.position.x, b.position.z)
    };
    let grid_d = board_of(&session)
        .lock()
        .unwrap()
        .goal
        .as_ref()
        .map_or(0.0, |g| {
            dist(start_at, frame_of(&session.state, g.centre()))
        });
    sum.lines.push(format!(
        "patrol {}: {} to grid {} ({:.0} km) from {}, leaving {}; loaded in {load_s:.1} s",
        orders.number,
        orders.boat_name,
        orders.grid,
        grid_d / 1000.0,
        orders.base_name,
        orders.start
    ));
    let exit = frame_of(&session.state, home);
    sum.lines.push(format!(
        "berth {:?}; departure point {:.1} km at {:.0}°",
        session.patrol.as_ref().map(|p| p.start().at),
        dist(start_at, exit) / 1000.0,
        course_to(start_at, exit)
    ));
    sum.key.insert("grid", orders.grid);

    if std::env::var_os("OPENSH_SOAK_MAP").is_some() {
        print_map(&session.state, start_at, frame_of(&session.state, home));
        let goal = board_of(&session)
            .lock()
            .unwrap()
            .goal
            .as_ref()
            .map(|g| frame_of(&session.state, g.centre()))
            .unwrap();
        let route = plan(&session.state, start_at, goal, HARBOUR_DEPTH_M);
        println!(
            "goal {:?} course {:.0}; route {} cells, end {:?}",
            goal,
            course_to(start_at, goal),
            route.len(),
            route.last().map(|p| geo_of(&session.state, p.0, p.1))
        );
        for row in (-60i64..=60).step_by(2) {
            let mut line = String::new();
            for col in (-60i64..=60).step_by(1) {
                let p = (
                    start_at.0 + col as f64 * 2000.0,
                    start_at.1 + row as f64 * 2000.0,
                );
                let on = route.iter().any(|q| dist(*q, p) < 1200.0);
                line.push(if on {
                    '*'
                } else {
                    match session.state.seabed.depth_at(p.0, p.1) {
                        None => '?',
                        Some(w) if w < 7.0 => '#',
                        Some(_) => ' ',
                    }
                });
            }
            println!("P{line}|");
        }
    }
    session.timing = Some(Default::default());
    let limits = opensh::profile::CompressionLimits::load(&vfs, &profile.settings);
    let mut compression = Compression {
        asked: limits.maximum,
        limits,
        watch: Default::default(),
        quiet_s: 0.0,
        drops: 0,
        sim_s: 0.0,
        wall_s: 0.0,
        at: BTreeMap::new(),
    };
    let mut hour_ticks = TickHist::new();
    let mut all_ticks = TickHist::new();
    let mut hour_systems: Vec<(&'static str, f64)> = Vec::new();
    let mut all_systems: Vec<(&'static str, f64)> = Vec::new();
    let mut events_seen = 0usize;
    // Ticks over 1 ms by their slowest system: count, their time, the system's time (µs).
    let mut slow_by: BTreeMap<&'static str, (u64, f64, f64)> = BTreeMap::new();
    let dump = std::env::var_os("OPENSH_SOAK_DUMP").map(PathBuf::from);
    // `OPENSH_SOAK_SAVE_AT=<hour>` with `OPENSH_SOAK_SAVE_FILE`: the save at that hour, for
    // `stress_soak_save_profile`.
    let save_at = std::env::var("OPENSH_SOAK_SAVE_AT")
        .ok()
        .and_then(|h| h.trim().parse::<usize>().ok())
        .zip(std::env::var_os("OPENSH_SOAK_SAVE_FILE").map(PathBuf::from));
    let mut hashes: Vec<u64> = Vec::new();
    let mut pilot = Pilot::new();
    let mut hours: Vec<Hour> = Vec::new();
    // (hour, the systems' costs, the ships at each detail level)
    type Profile = (f64, Vec<(&'static str, f64)>, (usize, usize, usize));
    let mut profiles: Vec<Profile> = Vec::new();
    let mut hour_wall = Instant::now();
    let mut checks: Vec<Check> = Vec::new();
    let mut checked: Vec<&'static str> = Vec::new();
    let mut phases: Vec<(PatrolPhase, f64)> = vec![(PatrolPhase::Outbound, 0.0)];
    let mut last_tick = session.state.tick;
    let max_s = spec.max_days * 86_400.0;
    let mut max_integrity_loss: f64 = 0.0;
    let mut track_km: Vec<f64> = Vec::new();
    // What happened to each ship last (events naming it), for the sinkings' causes.
    let mut seen_events = session.events.len();
    let mut history: HashMap<u32, Vec<String>> = HashMap::new();
    let mut sinkings: Vec<String> = Vec::new();
    // The boat's last events other than its damage reports, for the cause of a loss.
    let mut boat_events: Vec<String> = Vec::new();
    let mut last_shooter: Option<String> = None;
    // The boat's last damage and what happened in its tick (the cause of a loss).
    let mut last_hit: Option<String> = None;
    // The boat's last damage that came with enemy action: (time s, the enemy events of its tick).
    let mut last_combat: Option<(f64, String)> = None;
    let mut tick_events: (u64, Vec<String>) = (u64::MAX, Vec::new());
    // Other hulls' contacts with a quay or pier wall: (contacts, with damage), the hulls.
    let mut ai_walls = (0usize, 0usize);
    let mut ai_wall_hulls: BTreeMap<String, usize> = BTreeMap::new();
    // A long patrol: sent home once its goal day has passed.
    let mut sent_home = false;
    // The heap by tag and the simulation's tables at the end of each simulated day.
    let mut day_marks: Vec<DayMark> = Vec::new();
    let progress = std::env::var_os("OPENSH_SOAK_OUT").map(|d| {
        PathBuf::from(d).join(format!(
            "{}-{}-{}.progress.txt",
            spec.set, spec.year, spec.seed
        ))
    });
    loop {
        let sim_before = session.state.tick.seconds();
        step(&mut session, &mut pilot, home, start_at);
        if let Some(t) = session.timing.as_mut() {
            let n = t.ticks.len();
            let mean = t.ticks.iter().map(|u| f64::from(u.0)).sum::<f64>() / n.max(1) as f64;
            for &(us, system, sys_us) in &t.ticks {
                hour_ticks.add(us);
                // Slow ticks (over 1 ms) by their slowest system.
                if us > 1000.0 {
                    let e = slow_by.entry(system).or_insert((0, 0.0, 0.0));
                    e.0 += 1;
                    e.1 += f64::from(us);
                    e.2 += f64::from(sys_us);
                }
            }
            t.ticks.clear();
            for (name, s) in t.systems.drain(..) {
                for list in [&mut hour_systems, &mut all_systems] {
                    match list.iter_mut().find(|(n, _)| *n == name) {
                        Some((_, v)) => *v += s,
                        None => list.push((name, s)),
                    }
                }
            }
            let from = seen_events.min(session.events.len());
            compression.step(
                &session.state,
                &session.events[from..],
                session.state.tick.seconds() - sim_before,
                mean,
            );
        }
        for e in &session.events[seen_events.min(session.events.len())..] {
            use opensh_sim::SimEventKind as K;
            if matches!(
                e.kind,
                K::ContactGained { .. }
                    | K::ContactLost { .. }
                    | K::Pinged { .. }
                    | K::SoundContact { .. }
                    | K::SonarEcho { .. }
                    | K::RadarContact { .. }
                    | K::RadarSignal { .. }
                    | K::Attention { .. }
            ) {
                continue;
            }
            let text = format!("{:.0}s {:?}", e.tick.seconds(), e.kind);
            // What damaged the boat: the other events of the tick of its last damage.
            let name = format!("{:?}", e.kind)
                .split([' ', '{', '('])
                .next()
                .unwrap_or_default()
                .to_string();
            if tick_events.0 != e.tick.0 {
                tick_events = (e.tick.0, Vec::new());
            }
            // Enemy action on the boat: a ramming by a hostile hull counts too.
            let rammed = match e.kind {
                K::Collision { a, b, .. } => {
                    let boat = session.state.player();
                    let other = if boat == Some(a) {
                        Some(b)
                    } else if boat == Some(b) {
                        Some(a)
                    } else {
                        None
                    };
                    other.is_some_and(|o| {
                        let (o, me) = (
                            &session.state.units[o.index()],
                            &session.state.units[boat.unwrap().index()],
                        );
                        o.side != Side::Neutral && o.side != me.side
                    })
                }
                _ => false,
            };
            if rammed || COMBAT_EVENTS.contains(&name.as_str()) {
                let tag = if rammed {
                    "RammedByEnemy"
                } else {
                    name.as_str()
                };
                if !tick_events.1.iter().any(|n| n == tag) {
                    tick_events.1.push(tag.to_string());
                }
            }
            if let K::Damaged { unit, integrity } = e.kind
                && session.state.player() == Some(unit)
            {
                last_hit = Some(format!(
                    "{:.0}s integrity {:.0} % after {}",
                    e.tick.seconds(),
                    integrity * 100.0,
                    tick_events.1.join(", ")
                ));
                let enemy: Vec<&str> = tick_events
                    .1
                    .iter()
                    .map(String::as_str)
                    .filter(|n| COMBAT_EVENTS.contains(n) || *n == "RammedByEnemy")
                    .collect();
                if !enemy.is_empty() {
                    last_combat = Some((e.tick.seconds(), enemy.join(", ")));
                }
            } else if !tick_events.1.contains(&name) {
                tick_events.1.push(name);
            }
            if let K::SeabedContact { unit, damaged, .. } = e.kind
                && session.state.player() != Some(unit)
                && session.state.collisions.walls.touching(unit)
            {
                ai_walls.0 += 1;
                ai_walls.1 += usize::from(damaged);
                *ai_wall_hulls
                    .entry(session.state.units[unit.index()].name.clone())
                    .or_default() += 1;
            }
            if let K::Sunk { unit } = e.kind {
                let u = &session.state.units[unit.index()];
                if !u.player && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine) {
                    let h = history.remove(&unit.0).unwrap_or_default();
                    sinkings.push(format!(
                        "{} ({}) at {text}; before: {}",
                        u.name,
                        session.state.classes[u.class.0 as usize].name,
                        h.join(" / ")
                    ));
                }
                continue;
            }
            let boat = session.state.player().map(|p| p.0);
            let ids = unit_ids(&text);
            if boat.is_some_and(|b| ids.contains(&b))
                && !matches!(
                    e.kind,
                    K::Damaged { .. }
                        | K::CompartmentDamaged { .. }
                        | K::CompartmentDestroyed { .. }
                        | K::CompartmentRepaired { .. }
                        | K::SystemDamaged { .. }
                        | K::FloodingChanged { .. }
                        | K::FireStarted { .. }
                        | K::FireOut { .. }
                        | K::OrderAcknowledged { .. }
                )
            {
                boat_events.push(text.chars().take(200).collect());
                // Who shoots at the boat: the other unit named, with its group's name.
                if let Some(&who) = ids.iter().find(|&&i| Some(i) != boat)
                    && matches!(e.kind, K::ShellHit { .. })
                    && let Some(u) = session.state.units.get(who as usize)
                {
                    let (bx, bz) = (
                        session.state.bodies[boat.unwrap_or(0) as usize].position,
                        session.state.bodies[who as usize].position,
                    );
                    last_shooter = Some(format!(
                        "unit {who} `{}` class {} kind {:?} side {:?} {:.1} km from the boat",
                        u.name,
                        session.state.classes[u.class.0 as usize].name,
                        u.kind,
                        u.side,
                        ((bx.x - bz.x).powi(2) + (bx.z - bz.z).powi(2)).sqrt() / 1000.0
                    ));
                }
                if boat_events.len() > 10 {
                    boat_events.remove(0);
                }
            }
            for id in ids {
                let h = history.entry(id).or_default();
                h.push(text.chars().take(160).collect());
                if h.len() > 4 {
                    h.remove(0);
                }
            }
        }
        // The game keeps no list of every event; neither does the run (not the game's heap).
        events_seen += session.events.len() - seen_events.min(session.events.len());
        session.events.clear();
        seen_events = 0;
        let now = session.state.tick.seconds();
        assert!(
            session.state.tick > last_tick,
            "the clock stopped at {now} s"
        );
        last_tick = session.state.tick;
        let board = board_of(&session).lock().unwrap().clone();
        if phases.last().is_some_and(|(p, _)| *p != board.phase) {
            phases.push((board.phase, now));
        }
        if let Some(goal) = spec.goal_days
            && !sent_home
            && now >= goal * 86_400.0
        {
            // The goal day has passed: the station is done at the next update inside the
            // grid (at once when she is there), and she goes home.
            if let Some(run) = session.patrol.as_mut().and_then(|p| p.career_mut()) {
                run.tracker.orders.station_hours = 0;
            }
            sent_home = true;
        }
        if let Some(p) = session.state.player() {
            max_integrity_loss = max_integrity_loss.max(1.0 - session.state.damage.integrity(p));
        }
        // An hour of simulated time: wall time, units, heap.
        if now as u64 / 3600 > hours.len() as u64 {
            let d = session.state.player().map_or(0.0, |p| {
                let b = &session.state.bodies[p.index()];
                dist((b.position.x, b.position.z), start_at)
            });
            track_km.push(d / 1000.0);
            let pilot_s = PILOT_NS.swap(0, Ordering::Relaxed) as f64 * 1e-9;
            let ticks = hour_ticks.count.max(1) as f64;
            let mut systems: Vec<(&'static str, f64)> = hour_systems
                .drain(..)
                .map(|(n, s)| (n, s * 1000.0 / ticks))
                .collect();
            systems.sort_by(|a, b| b.1.total_cmp(&a.1));
            systems.truncate(8);
            all_ticks.merge(&hour_ticks);
            let tick = hour_ticks.summary();
            if hours.len().is_multiple_of(6) {
                println!(
                    "soak-hour {}: tick median {:.0} 99th {:.0} mean {:.0} worst {:.0} µs; {} units in play, {} in the state; heap {:.1} MB; {}",
                    hours.len(),
                    tick[0],
                    tick[1],
                    tick[2],
                    tick[3],
                    session.state.units.iter().filter(|u| !u.removed).count(),
                    session.state.units.len(),
                    mb(report().total.saturating_sub(heap_base)),
                    systems
                        .iter()
                        .take(5)
                        .map(|(n, ms)| format!("{n} {ms:.3}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            hour_ticks = TickHist::new();
            hours.push(Hour {
                tick,
                systems,
                wall_s: (hour_wall.elapsed().as_secs_f64() - pilot_s).max(0.0),
                pilot_s,
                units: session.state.units.iter().filter(|u| !u.removed).count(),
                rows: session.state.units.len(),
                heap: report().total.saturating_sub(heap_base),
            });
            // What the heap holds once the harbour is loaded: its tags and the tables.
            if hours.len() == 1 {
                let mark = day_mark(0, hours[0].heap, &session.state, &session.log);
                sum.lines.push(mark_line("after the first hour", &mark));
            }
            // A simulated day: the heap's tags and the tables, a progress line, and the hours
            // so far in the progress file (a run cut short keeps its measurements).
            if hours.len().is_multiple_of(24) {
                let day = hours.len() / 24;
                day_marks.push(day_mark(
                    day,
                    hours[hours.len() - 1].heap,
                    &session.state,
                    &session.log,
                ));
                let samples = heap_samples(&hours);
                let slope = heap_slope(&samples, SLOPE_FROM_DAY)
                    .or_else(|| heap_slope(&samples, 1.0))
                    .map_or("-".to_string(), |s| s.text());
                let last = &hours[hours.len() - 1];
                let line = format!(
                    "soak-day {day}: heap {:.1} MB, {} units in play, {} in the state; slope {slope}",
                    mb(last.heap),
                    last.units,
                    last.rows
                );
                eprintln!("{line}");
                if let Some(path) = &progress {
                    let mut text = format!("{line}\nhour heap_mb units rows wall_s\n");
                    for (i, h) in hours.iter().enumerate() {
                        let _ = writeln!(
                            text,
                            "{} {:.2} {} {} {:.2}",
                            i + 1,
                            mb(h.heap),
                            h.units,
                            h.rows,
                            h.wall_s
                        );
                    }
                    let _ = std::fs::write(path, text);
                }
            }
            // Where a tick's time goes, every 12 hours (on a copy; not in the hour's time).
            if hours.len() % 12 == 2 {
                profiles.push((
                    now / 3600.0,
                    profile_systems(&session.state),
                    opensh_sim::detail::DetailState::counts(&session.state),
                ));
            }
            if let Some((_, path)) = save_at.as_ref().filter(|(h, _)| *h == hours.len()) {
                let rules = opensh::profile::SetRules::of(&vfs, &profile);
                let save_profile = opensh::campaign::career::save_profile(&vfs, rules.profile);
                if let Ok(body) = saves::capture(&session.state, session.patrol.as_ref()) {
                    let text = saves::compose(&Source::Career, "soak", &body, &save_profile);
                    let _ = std::fs::write(path, text);
                }
            }
            // The state's hash every hour (`OPENSH_SOAK_DUMP`: builds compared).
            if dump.is_some() {
                hashes.push(opensh::replay::full_hash(
                    &session.state,
                    session.patrol.as_ref(),
                ));
            }
            hour_wall = Instant::now();
        }
        if board.ended.is_some() {
            break;
        }
        if now > max_s {
            sum.problems.push(format!(
                "STUCK: the patrol did not end in {:.0} days (phase {:?}, objectives {:?})",
                spec.max_days, board.phase, board.objectives
            ));
            break;
        }
        // Save → load → continue at the points of the patrol.
        let here = session
            .state
            .player()
            .map(|p| {
                let b = &session.state.bodies[p.index()];
                (b.position.x, b.position.z)
            })
            .unwrap_or(start_at);
        let point = if !checked.contains(&"left harbour") && dist(here, start_at) > 20_000.0 {
            Some("left harbour")
        } else if !checked.contains(&"on station") && board.phase == PatrolPhase::OnStation {
            Some("on station")
        } else if !checked.contains(&"attacking") && matches!(pilot.mode, Mode::Attack { .. }) {
            Some("attacking")
        } else if !checked.contains(&"dived") && matches!(pilot.mode, Mode::Dived { .. }) {
            Some("dived")
        } else if !checked.contains(&"long patrol")
            && spec.goal_days.is_some_and(|g| now >= g * 0.5 * 86_400.0)
        {
            Some("long patrol")
        } else if !checked.contains(&"returning")
            && board.phase == PatrolPhase::Returning
            && now - phases.last().map_or(0.0, |p| p.1) > 3600.0
        {
            Some("returning")
        } else {
            None
        };
        if let Some(point) = point {
            checked.push(point);
            let r = round_trip(
                &vfs,
                &profile,
                land.as_ref(),
                &mut session,
                &mut pilot,
                home,
                start_at,
            );
            checks.push((point, now, r));
            // The check's own time is not the run's.
            hour_wall = Instant::now();
            PILOT_NS.store(0, Ordering::Relaxed);
        }
    }
    let sim_s = session.state.tick.seconds();
    // The hourly hashes and the end state's save text, to compare two builds' runs.
    if let Some(path) = &dump {
        let mut text = String::new();
        for (h, x) in hashes.iter().enumerate() {
            let _ = writeln!(text, "hour {} {x:016x}", h + 1);
        }
        if let Ok(doc) = saves::capture(&session.state, session.patrol.as_ref()) {
            text.push_str(&doc.to_text());
        }
        let _ = std::fs::write(path, text);
    }
    let board = board_of(&session).lock().unwrap().clone();

    // The patrol.
    let phase_text: Vec<String> = phases
        .iter()
        .map(|(p, t)| format!("{p:?}@{:.1}h", t / 3600.0))
        .collect();
    sum.lines.push(format!(
        "simulated {:.1} days in {:.0} s wall; phases {}",
        sim_s / 86_400.0,
        wall.elapsed().as_secs_f64(),
        phase_text.join(" ")
    ));
    sum.key.insert("days", format!("{:.2}", sim_s / 86_400.0));
    let step = (track_km.len() / 24).max(1);
    let track: Vec<String> = track_km
        .iter()
        .step_by(step)
        .map(|d| format!("{d:.0}"))
        .collect();
    sum.lines.push(format!(
        "km from the berth every {step} h: {}",
        track.join(" ")
    ));
    sum.lines.push(format!(
        "other hulls at quay walls: {} contacts, {} with damage, by {} hulls {:?}",
        ai_walls.0,
        ai_walls.1,
        ai_wall_hulls.len(),
        ai_wall_hulls.iter().take(8).collect::<Vec<_>>()
    ));
    sum.key.insert("ai_wall_hits", ai_walls.0.to_string());
    let c = &pilot.counts;
    let world = session.patrol.as_ref().map(|p| p.world().stats);
    let stream = session.patrol.as_ref().map(|p| p.stats());
    sum.lines.push(format!(
        "pilot: {} attacks, {} torpedoes, {} dives from aircraft, {} from escorts, {} tanker visits, {} groundings, {} blows when crippled, {} tows, {} watches relieved, {} reports asked; worst hull loss {:.0} %",
        c.attacks,
        c.torpedoes,
        c.dives,
        c.evasions,
        c.tanker_visits,
        c.groundings,
        c.blows,
        c.tows,
        c.reliefs,
        c.reports_sent,
        max_integrity_loss * 100.0
    ));
    sum.key.insert("attacks", c.attacks.to_string());
    sum.key.insert("torpedoes", c.torpedoes.to_string());
    sum.key.insert("dives", c.dives.to_string());
    sum.key.insert("evasions", c.evasions.to_string());
    sum.key.insert("tows", c.tows.to_string());
    sum.key.insert("reliefs", c.reliefs.to_string());
    sum.key.insert("groundings", c.groundings.to_string());
    sum.key.insert("blows", c.blows.to_string());
    if let Some(w) = world {
        sum.lines.push(format!(
            "world: {} aircraft launched, {} land sites, {} reports, {} orders, {} supplies",
            w.aircraft, w.land_sites, w.reports, w.orders, w.supplies
        ));
        sum.key.insert("aircraft", w.aircraft.to_string());
        sum.key.insert("supplies", w.supplies.to_string());
    }
    if let Some(s) = stream {
        sum.lines.push(format!(
            "streaming: {} updates, {} groups in / {} out, {} units spawned / {} removed, {} units in the state",
            s.updates,
            s.groups_entered,
            s.groups_left,
            s.units_spawned,
            s.units_removed,
            session.state.units.len()
        ));
    }
    sum.lines.push(format!(
        "radio: {} messages; objectives {:?}",
        board.radio.len(),
        board.objectives
    ));
    for l in &c.orders_late {
        sum.problems.push(format!("ORDER LATE: {l}"));
    }
    let kills = board.ended.as_ref().map_or(0, |e| e.record.kills.len());
    for k in &sinkings {
        sum.lines.push(format!("sunk: {k}"));
    }
    sum.key.insert("kills", kills.to_string());

    // Determinism.
    let mut same = 0;
    for (point, at, r) in &checks {
        match r {
            Ok(d) if d.is_empty() => same += 1,
            Ok(d) => sum.problems.push(format!(
                "DETERMINISM at {point} ({:.1} h): {}",
                at / 3600.0,
                d.iter().take(12).cloned().collect::<Vec<_>>().join(" | ")
            )),
            Err(e) => sum
                .problems
                .push(format!("SAVE at {point} ({:.1} h): {e}", at / 3600.0)),
        }
    }
    let names: Vec<&str> = checks.iter().map(|c| c.0).collect();
    sum.lines.push(format!(
        "save/load: {same} of {} round trips identical ({})",
        checks.len(),
        names.join(", ")
    ));
    sum.key
        .insert("roundtrips", format!("{same}/{}", checks.len()));

    // Time per simulated hour.
    if hours.len() >= 4 {
        let per_unit: Vec<f64> = hours.iter().map(|h| h.wall_s).collect();
        let n = per_unit.len();
        let q = n / 4;
        let mean = |s: &[f64]| s.iter().sum::<f64>() / s.len().max(1) as f64;
        let (first, last) = (
            mean(&per_unit[1..q.max(2)]),
            mean(&per_unit[n - q.max(1)..]),
        );
        let mut sorted = per_unit;
        sorted.sort_by(f64::total_cmp);
        let median = sorted[n / 2];
        let worst = sorted[n - 1];
        let units_first = hours[1..q.max(2)].iter().map(|h| h.units).sum::<usize>() as f64
            / (q.max(2) - 1) as f64;
        let units_last =
            hours[n - q.max(1)..].iter().map(|h| h.units).sum::<usize>() as f64 / q.max(1) as f64;
        for (at, p, (full, kinematic, group)) in
            [profiles.first(), profiles.last()].into_iter().flatten()
        {
            let total: f64 = p.iter().map(|(_, ms)| ms).sum();
            let top: Vec<String> = p
                .iter()
                .take(6)
                .map(|(name, ms)| format!("{name} {ms:.2}"))
                .collect();
            sum.lines.push(format!(
                "a tick at {at:.0} h: {total:.2} ms; {}; detail {full} full, {kinematic} kinematic, {group} in groups",
                top.join(", ")
            ));
        }
        let pilot = hours.iter().map(|h| h.pilot_s).sum::<f64>() / n as f64;
        let (rows_first, rows_last) = (hours[1].rows, hours[n - 1].rows);
        sum.lines.push(format!(
            "time per simulated hour (the game; the captain {pilot:.2} s more): median {median:.2} s, worst {worst:.2} s, first quarter {first:.2} s ({units_first:.0} units in play, {rows_first} in the state), last quarter {last:.2} s ({units_last:.0} units in play, {rows_last} in the state)"
        ));
        sum.key.insert("s_per_hour", format!("{median:.2}"));
        // Flat: the last quarter not more than twice the first for a similar traffic.
        let per_unit_first = first / units_first.max(1.0);
        let per_unit_last = last / units_last.max(1.0);
        if last > 2.0 * first.max(0.05) && per_unit_last > 2.0 * per_unit_first {
            sum.problems.push(format!(
                "SLOWER: {first:.2} → {last:.2} s per simulated hour ({units_first:.0} → {units_last:.0} units)"
            ));
        }
        // Memory: the heap's growth over the second half (MB per simulated day).
        let half = &hours[n / 2..];
        let (h0, h1) = (half[0].heap, half[half.len() - 1].heap);
        let days = half.len() as f64 / 24.0;
        let growth = (mb(h1) - mb(h0)) / days.max(1e-9);
        let peak = hours.iter().map(|h| h.heap).max().unwrap_or(0);
        sum.lines.push(format!(
            "heap: {:.1} MB after the first hour, {:.1} MB at the end, peak {:.1} MB; second half {growth:+.1} MB/day; private {:.1} MB",
            mb(hours[0].heap),
            mb(hours[n - 1].heap),
            mb(peak),
            opensh_memtrack::private_bytes().map_or(0.0, mb)
        ));
        sum.key
            .insert("heap_mb", format!("{:.0}", mb(hours[n - 1].heap)));
        sum.key.insert("heap_mb_per_day", format!("{growth:+.1}"));
        // Growth beyond the traffic: the heap per unit in play (plus a fixed share for
        // the rest), first quarter against the last, over runs of two days or more.
        let per = |hs: &[Hour]| {
            hs.iter()
                .map(|h| h.heap as f64 / (h.units as f64 + 50.0))
                .sum::<f64>()
                / hs.len().max(1) as f64
        };
        let (pf, pl) = (per(&hours[1..q.max(2)]), per(&hours[n - q.max(1)..]));
        sum.lines.push(format!(
            "heap per unit in play (+50): first quarter {:.2} MB, last quarter {:.2} MB",
            mb(pf as usize),
            mb(pl as usize)
        ));
        if n >= 48 && pl > 1.5 * pf && mb(hours[n - 1].heap) - mb(hours[1].heap) > 20.0 {
            sum.problems.push(format!(
                "MEMORY: the heap grows beyond the traffic ({growth:+.1} MB per simulated day in the second half)"
            ));
        }
        // The heap's slope from day [`SLOPE_FROM_DAY`] on, against the written bound; a
        // shorter run reports its slope from the second day on, unchecked.
        let samples = heap_samples(&hours);
        match heap_slope(&samples, SLOPE_FROM_DAY) {
            Some(s) if s.to - s.from >= SLOPE_MIN_DAYS => {
                sum.lines.push(format!(
                    "heap slope {} (bound {:.1} MB/day)",
                    s.text(),
                    spec.heap_bound
                ));
                sum.key
                    .insert("heap_slope", format!("{:+.2}", s.mb_per_day));
                if s.mb_per_day > spec.heap_bound {
                    sum.problems.push(format!(
                        "HEAP SLOPE: {} above the bound of {:.1} MB per simulated day",
                        s.text(),
                        spec.heap_bound
                    ));
                }
            }
            _ => {
                if let Some(s) = heap_slope(&samples, 1.0) {
                    sum.lines.push(format!(
                        "heap slope {} (unchecked: under {SLOPE_MIN_DAYS:.0} days past day {SLOPE_FROM_DAY:.0})",
                        s.text()
                    ));
                    sum.key
                        .insert("heap_slope_short", format!("{:+.2}", s.mb_per_day));
                }
            }
        }
        // Where the heap went over the slope's window (or the second half of a shorter
        // run): the allocator's tags and the simulation's tables, first day mark → last.
        let from_day = if hours.len() as f64 / 24.0 >= SLOPE_FROM_DAY + SLOPE_MIN_DAYS {
            SLOPE_FROM_DAY as usize
        } else {
            hours.len() / 48
        };
        let first = day_marks.iter().find(|m| m.day >= from_day.max(1));
        if let (Some(a), Some(b)) = (first, day_marks.last())
            && b.day > a.day
        {
            for line in growth_lines(a, b) {
                sum.lines.push(line);
            }
        }
        let log = session.log.len();
        sum.lines
            .push(format!("session: {events_seen} events, {log} log lines"));
        // Tick cost: the whole run, the busiest hour, the systems.
        let [p50, p99, mean, worst] = all_ticks.summary();
        sum.lines.push(format!(
            "tick (step and streaming, µs): median {p50:.0}, 99th {p99:.0}, mean {mean:.0}, worst {worst:.0} over {} ticks",
            all_ticks.count
        ));
        sum.key.insert("tick_p50_us", format!("{p50:.0}"));
        sum.key.insert("tick_p99_us", format!("{p99:.0}"));
        sum.key.insert("tick_mean_us", format!("{mean:.0}"));
        if let Some((i, h)) = hours
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.tick[2].total_cmp(&b.1.tick[2]))
        {
            let top: Vec<String> = h
                .systems
                .iter()
                .map(|(n, ms)| format!("{n} {ms:.3}"))
                .collect();
            sum.lines.push(format!(
                "busiest hour {i}: median {:.0}, 99th {:.0}, mean {:.0} µs, {} units in play; {}",
                h.tick[0],
                h.tick[1],
                h.tick[2],
                h.units,
                top.join(", ")
            ));
        }
        let ticks = all_ticks.count.max(1) as f64;
        all_systems.sort_by(|a, b| b.1.total_cmp(&a.1));
        let top: Vec<String> = all_systems
            .iter()
            .take(10)
            .map(|(n, s)| format!("{n} {:.3}", s * 1000.0 / ticks))
            .collect();
        sum.lines.push(format!(
            "systems (ms per tick, the whole run): {}",
            top.join(", ")
        ));
        let mut slow: Vec<_> = slow_by.iter().collect();
        slow.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
        let slow: Vec<String> = slow
            .iter()
            .map(|(name, (n, us, sys))| {
                format!(
                    "{name} {n}× ({:.0} ms, of it {:.0} ms in {name})",
                    us / 1e3,
                    sys / 1e3
                )
            })
            .collect();
        sum.lines.push(format!(
            "ticks over 1 ms by their slowest system: {}",
            slow.join(", ")
        ));
        let per_hour: Vec<String> = hours
            .iter()
            .step_by((n / 24).max(1))
            .map(|h| format!("{:.0}/{:.0}", h.tick[0], h.tick[1]))
            .collect();
        sum.lines.push(format!(
            "tick median/99th by hour (µs): {}",
            per_hour.join(" ")
        ));
        let c = &compression;
        let reached = c.sim_s / c.wall_s.max(1e-9);
        let at: Vec<String> =
            c.at.iter()
                .map(|(k, s)| format!("x{k} {:.0} %", 100.0 * s / c.sim_s.max(1e-9)))
                .collect();
        sum.lines.push(format!(
            "compression asking for x{}: reached x{reached:.0} on average; {} drops; asked {}",
            c.limits.maximum,
            c.drops,
            at.join(", ")
        ));
        sum.key.insert("reached_x", format!("{reached:.0}"));
        sum.key.insert("drops", c.drops.to_string());
    }

    // A long patrol's goal: met, or the patrol ended before it (a combat loss is valid).
    if let Some(goal) = spec.goal_days {
        let met = sim_s >= goal * 86_400.0;
        sum.lines.push(format!(
            "long patrol: goal {goal:.0} days {}; simulated {:.1} days",
            if met { "met" } else { "not reached" },
            sim_s / 86_400.0
        ));
        sum.key
            .insert("goal", if met { "met" } else { "short" }.into());
    }

    // The end, the career pages and the next patrol.
    match &board.ended {
        Some(end) => {
            sum.lines.push(format!(
                "report: {}",
                end.record.report().replace('\n', " / ")
            ));
            let lost = end.career_over.is_some() || end.record.hull <= 0.0;
            // A loss within two hours of damage that came with enemy action is a combat loss.
            let combat = last_combat
                .as_ref()
                .filter(|(t, _)| lost && sim_s - t <= 2.0 * 3600.0);
            let how = match (lost, combat) {
                (false, _) => "home",
                (true, Some(_)) => "lost_in_combat",
                (true, None) => "lost",
            };
            sum.key.insert("ended", how.into());
            if lost {
                let p = session
                    .state
                    .player()
                    .map(|p| session.state.bodies[p.index()].position);
                let at = p.map(|p| geo_of(&session.state, p.x, p.z));
                let mode = session
                    .state
                    .player()
                    .and_then(|p| session.state.damage.loss_mode(p));
                let cause = combat.map_or(
                    "no enemy action in the last two hours".to_string(),
                    |(t, c)| format!("enemy action at {t:.0}s: {c}"),
                );
                let text = format!(
                    "LOST at {:.1} h at {at:?} ({mode:?}; {cause}; last damage {}); last log lines: {}",
                    sim_s / 3600.0,
                    last_hit.as_deref().unwrap_or("none"),
                    session
                        .log
                        .recent(25)
                        .map(|(t, l)| format!("{:.0}s {l}", t.seconds()))
                        .collect::<Vec<_>>()
                        .join(" | ")
                );
                if combat.is_some() {
                    sum.lines.push(text);
                } else {
                    sum.problems.push(text);
                }
                sum.lines
                    .push(format!("boat's last events: {}", boat_events.join(" / ")));
                if let Some(w) = &last_shooter {
                    sum.lines.push(format!("last shooter: {w}"));
                }
            }
            if let Some(save) = &save_file
                && end.career_over.is_none()
                && how == "home"
            {
                pages(&mut sum, root, save, &vfs, spec.seed);
            }
        }
        None => {
            sum.key.insert("ended", "no".into());
        }
    }

    // Warnings, grouped by shape.
    let caught = CAUGHT.lock().unwrap().clone();
    let mut groups: BTreeMap<(String, &'static str, String), (usize, Caught)> = BTreeMap::new();
    for c in &caught {
        let k = (c.target.clone(), class_of(c), shape(&c.text));
        groups.entry(k).or_insert((0, c.clone())).0 += 1;
    }
    let mut by_class: HashMap<&'static str, usize> = HashMap::new();
    for ((target, class, _), (n, first)) in &groups {
        *by_class.entry(class).or_default() += n;
        sum.warnings.push(format!(
            "[{class}] {n}× {target}: {} (first at {:.1} h)",
            first.text,
            first.at_s as f64 / 3600.0
        ));
    }
    let mut classes: Vec<String> = by_class.iter().map(|(k, v)| format!("{k}:{v}")).collect();
    classes.sort();
    sum.key.insert("warn_classes", classes.join(","));
    let _ = std::fs::remove_dir_all(&tmp);
    sum
}

/// Event kinds that are enemy action against a boat (a ramming is told apart by the sides).
const COMBAT_EVENTS: [&str; 9] = [
    "TorpedoHit",
    "HomingTorpedoHit",
    "AirTorpedoHit",
    "DepthChargeDetonated",
    "StoreHit",
    "ShellHit",
    "LandShellHit",
    "LandSiteHit",
    "MineDetonated",
];

/// The simulation's systems' wall time per tick (ms), slowest first: 200 ticks of a copy
/// of `state` without orders.
fn profile_systems(state: &SimState) -> Vec<(&'static str, f64)> {
    struct Probe {
        at: Instant,
        times: Vec<(&'static str, f64)>,
    }
    impl opensh_sim::StepProbe for Probe {
        fn after(&mut self, system: &'static str) {
            let ms = self.at.elapsed().as_secs_f64() * 1000.0;
            match self.times.iter_mut().find(|(n, _)| *n == system) {
                Some((_, t)) => *t += ms,
                None => self.times.push((system, ms)),
            }
            self.at = Instant::now();
        }
    }
    const TICKS: u32 = 200;
    let mut copy = state.clone();
    let mut events = Vec::new();
    let mut probe = Probe {
        at: Instant::now(),
        times: Vec::new(),
    };
    for _ in 0..TICKS {
        events.clear();
        probe.at = Instant::now();
        opensh_sim::step_probed(&mut copy, &[], &mut events, &mut probe);
    }
    let mut out: Vec<(&'static str, f64)> = probe
        .times
        .into_iter()
        .map(|(n, t)| (n, t / f64::from(TICKS)))
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

/// The unit ids named in an event's debug text (`UnitId(7)`).
fn unit_ids(text: &str) -> Vec<u32> {
    text.match_indices("UnitId(")
        .filter_map(|(i, m)| {
            let rest = &text[i + m.len()..];
            rest[..rest.find(')')?].parse().ok()
        })
        .collect()
}

/// The career pages after the patrol (the history, the office), drawn, and the next
/// patrol started from the office and loaded.
fn pages(sum: &mut Summary, root: &Path, save: &Path, vfs: &Vfs, seed: u64) {
    const SIZE: (u32, u32) = (1600, 900);
    let model = realism_model(vfs);
    let mut fe = match FrontEnd::open(
        &[root.to_path_buf()],
        opensh::config::defaults(&model),
        model,
        false,
        opensh::profile::SetRules::detect(vfs).profile,
    ) {
        Ok(f) => f,
        Err(e) => {
            sum.problems.push(format!("PAGES: the front end: {e:#}"));
            return;
        }
    };
    let careers = save.parent().map(Path::to_path_buf);
    fe.stack.data.careers_dir.clone_from(&careers);
    fe.after_patrol(Some(save));
    let first = fe.stack.current().to_string();
    let _ = fe.draw(SIZE.0, SIZE.1);
    let out = run_script(
        &mut fe,
        &parse_script("key:escape; click:Mission; click:4010").unwrap(),
        SIZE,
        |_, _| Ok(()),
    );
    let _ = fe.draw(SIZE.0, SIZE.1);
    match out {
        Ok(out) => match out.launch {
            Some(l @ Launch::Career(_)) => {
                match l.load(
                    vfs,
                    &opensh::profile::SetRules::detect(vfs),
                    careers.as_deref(),
                    seed,
                ) {
                    Ok(next) => {
                        let n = next
                            .patrol
                            .as_ref()
                            .and_then(|p| p.career())
                            .map(|r| (r.tracker.orders.number, r.tracker.orders.grid.clone()));
                        sum.lines
                            .push(format!("pages: {first} → office → next patrol {n:?} loads"));
                    }
                    Err(e) => sum.problems.push(format!("PAGES: the next patrol: {e:#}")),
                }
            }
            other => sum.problems.push(format!(
                "PAGES: from {first} no next patrol ({:?}; actions {:?})",
                other.map(|l| l.describe()),
                out.actions
            )),
        },
        Err(e) => sum.problems.push(format!("PAGES: {e:#}")),
    }
}

/// A chart of the water round the base (`OPENSH_SOAK_MAP`): 30 km each way in 500 m
/// cells, `#` land, `:` under 7 m, `.` under 15 m, ` ` deeper, `B` the berth, `D` the
/// departure point.
fn print_map(state: &SimState, start: (f64, f64), exit: (f64, f64)) {
    let cell = 500.0;
    let n = 60;
    for row in 0..=2 * n {
        let mut line = String::new();
        for col in 0..=2 * n {
            let x = start.0 + f64::from(col - n) * cell;
            let z = start.1 + f64::from(row - n) * cell;
            let c = if dist((x, z), start) < cell * 0.75 {
                'B'
            } else if dist((x, z), exit) < cell * 0.75 {
                'D'
            } else {
                match state.seabed.depth_at(x, z) {
                    None => '?',
                    Some(w) if w <= 0.0 => '#',
                    Some(w) if w < 7.0 => ':',
                    Some(w) if w < 15.0 => '.',
                    Some(_) => ' ',
                }
            };
            line.push(c);
        }
        println!("|{line}|");
    }
}

/// The harbour at the start of a career patrol (`OPENSH_SOAK_RUN`, as the soak): the
/// simulation's systems per tick and the units in the state by kind, detail level and
/// motion, after a simulated minute alongside.
/// Where a tick's time goes in a saved soak state (`OPENSH_SOAK_SAVE_FILE`, written by a
/// soak run with `OPENSH_SOAK_SAVE_AT=<hour>`): the live units by kind, detail level and
/// motion, then three rounds of the systems' times.
#[test]
#[ignore = "needs a data set and a soak save"]
fn stress_soak_save_profile() {
    let spec = spec();
    let (Some(root), Some(file)) = (
        root_of(&spec.set),
        std::env::var_os("OPENSH_SOAK_SAVE_FILE").map(PathBuf::from),
    ) else {
        eprintln!("skipped: no data root for `{}` or no save file", spec.set);
        return;
    };
    let tmp = std::env::temp_dir().join(format!("opensh-saveprof-{}", std::process::id()));
    let args = opensh::cli::Args::try_parse_from([
        "opensh".into(),
        "--data".into(),
        root.as_os_str().to_owned(),
        "--config".into(),
        tmp.join("settings.ini").into_os_string(),
    ])
    .unwrap();
    let (vfs, profile) = opensh::session::open_data(&args).unwrap();
    let rules = opensh::profile::SetRules::of(&vfs, &profile);
    let save_profile = opensh::campaign::career::save_profile(&vfs, rules.profile);
    let text = std::fs::read_to_string(&file).unwrap();
    let parsed = saves::parse(&text, &save_profile).unwrap();
    let loaded = saves::rebuild(&vfs, &rules, None, &parsed).unwrap();
    let land = opensh::land::LandData::open(&vfs);
    let mut session = session_of(&vfs, &profile, land.as_ref(), loaded);
    let mut events = Vec::new();
    for _ in 0..200 * TICKS_PER_SECOND {
        events.clear();
        opensh_sim::step(&mut session.state, &[], &mut events);
    }
    print_profile(&spec.set, &session.state);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// The live units by kind, detail level and motion, then three rounds of the systems'
/// times per tick.
fn print_profile(set: &str, state: &SimState) {
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for id in state.live_ids() {
        let u = &state.units[id.index()];
        let b = &state.bodies[id.index()];
        let key = format!(
            "{:?} {:?} {}",
            u.kind,
            state.detail.level(id),
            if b.speed.abs() > 0.25 {
                "moving"
            } else {
                "still"
            }
        );
        *kinds.entry(key).or_default() += 1;
    }
    println!("{set}: {} rows; live units: {kinds:?}", state.units.len());
    for round in 0..3 {
        let systems = profile_systems(state);
        let total: f64 = systems.iter().map(|(_, t)| t).sum();
        let top: Vec<String> = systems
            .iter()
            .filter(|(_, t)| *t >= 0.0005)
            .map(|(n, t)| format!("{n} {:.1}", t * 1000.0))
            .collect();
        println!(
            "round {round}: {:.1} µs per tick; {}",
            total * 1000.0,
            top.join(", ")
        );
    }
}

#[test]
#[ignore = "needs a data set; a profile, no checks"]
fn stress_soak_harbour_profile() {
    let spec = spec();
    let Some(root) = root_of(&spec.set) else {
        eprintln!("skipped: no data root for `{}`", spec.set);
        return;
    };
    let tmp = std::env::temp_dir().join(format!("opensh-harbour-{}", std::process::id()));
    let careers = tmp.join("careers");
    let _ = std::fs::create_dir_all(&careers);
    let args = opensh::cli::Args::try_parse_from([
        "opensh".into(),
        "--data".into(),
        root.as_os_str().to_owned(),
        "--config".into(),
        tmp.join("settings.ini").into_os_string(),
    ])
    .unwrap();
    let (vfs, profile) = opensh::session::open_data(&args).unwrap();
    let rules = opensh::profile::SetRules::of(&vfs, &profile);
    let data = CareerData::load(&vfs);
    let start = career_start(&data, spec.year).expect("a career start for the year");
    let model = realism_model(&vfs);
    let launch = Launch::Career(CareerLaunch {
        start,
        realism: opensh::config::defaults(&model).realism,
        career: None,
        captain: format!("Harbour {}", spec.seed),
        language: "en".into(),
    });
    let loaded = launch
        .load(&vfs, &rules, Some(&careers), spec.seed)
        .expect("the career patrol loads");
    let land = opensh::land::LandData::open(&vfs);
    let mut session = session_of(&vfs, &profile, land.as_ref(), loaded);
    let mut events = Vec::new();
    for _ in 0..60 * TICKS_PER_SECOND {
        events.clear();
        opensh_sim::step(&mut session.state, &[], &mut events);
    }
    let state = &session.state;
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for id in state.live_ids() {
        let u = &state.units[id.index()];
        let b = &state.bodies[id.index()];
        let key = format!(
            "{:?} {:?} {}",
            u.kind,
            state.detail.level(id),
            if b.speed.abs() > 0.25 {
                "moving"
            } else {
                "still"
            }
        );
        *kinds.entry(key).or_default() += 1;
    }
    println!(
        "{}: {} rows; live units: {kinds:?}",
        spec.set,
        state.units.len()
    );
    for round in 0..3 {
        let systems = profile_systems(state);
        let total: f64 = systems.iter().map(|(_, t)| t).sum();
        let top: Vec<String> = systems
            .iter()
            .filter(|(_, t)| *t >= 0.0005)
            .map(|(n, t)| format!("{n} {:.1}", t * 1000.0))
            .collect();
        println!(
            "round {round}: {:.1} µs per tick; {}",
            total * 1000.0,
            top.join(", ")
        );
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn heap_slope_fits_a_line_from_the_window_day_on() {
    // 2 MB/day after a jump in the first days: the jump stays out of the window.
    let samples: Vec<(f64, f64)> = (1..=24 * 20)
        .map(|h| {
            let d = f64::from(h) / 24.0;
            (d, if d < 10.0 { 10.0 * d } else { 50.0 + 2.0 * d })
        })
        .collect();
    let s = heap_slope(&samples, 10.0).unwrap();
    assert!((s.mb_per_day - 2.0).abs() < 1e-9, "{s:?}");
    assert_eq!(s.samples, 24 * 10 + 1);
    assert!((s.from - 10.0).abs() < 1e-9 && (s.to - 20.0).abs() < 1e-9);
    // Flat with hourly noise: no slope.
    let flat: Vec<(f64, f64)> = (1..=24 * 30)
        .map(|h| {
            (
                f64::from(h) / 24.0,
                70.0 + if h % 2 == 0 { 0.5 } else { -0.5 },
            )
        })
        .collect();
    assert!(heap_slope(&flat, 10.0).unwrap().mb_per_day.abs() < 0.01);
}

#[test]
fn heap_slope_needs_two_samples_spread_in_time() {
    assert!(heap_slope(&[], 0.0).is_none());
    assert!(heap_slope(&[(11.0, 5.0)], 10.0).is_none());
    assert!(heap_slope(&[(1.0, 5.0), (2.0, 6.0)], 10.0).is_none());
    assert!(heap_slope(&[(12.0, 5.0), (12.0, 6.0)], 10.0).is_none());
}

#[test]
fn heap_growth_is_split_into_the_state_the_log_and_the_rest() {
    let mark = |day, heap, state, log| DayMark {
        day,
        heap,
        by_tag: vec![("other", heap)],
        tables: vec![
            ("sensors", state / 2),
            ("state in all", state),
            ("message log", log),
        ],
    };
    let lines = growth_lines(
        &mark(10, 60_000_000, 4_000_000, 1_000_000),
        &mark(20, 70_000_000, 6_000_000, 1_000_000),
    );
    assert!(lines[0].contains("+10.0 MB (+1.00 MB/day)"), "{}", lines[0]);
    assert!(lines[0].contains("the state +2.00"), "{}", lines[0]);
    assert!(
        lines[0].contains("the rest (patrol, caches) +8.00"),
        "{}",
        lines[0]
    );
    assert!(lines[2].contains("sensors +1.00"), "{}", lines[2]);
    assert!(!lines[2].contains("message log"), "{}", lines[2]);
}

#[test]
fn a_long_patrol_runs_past_its_goal_before_counting_as_stuck() {
    assert_eq!(max_days(None, None), 40.0);
    assert_eq!(max_days(Some(60.0), None), 90.0);
    assert_eq!(max_days(Some(60.0), Some(70.0)), 70.0);
}
