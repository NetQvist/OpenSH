//! Map redraw timings on the real data (`#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX`, relative roots resolved against `src/`): the navigation map at
//! 2560 × 1440 held still, dragged, zoomed and redrawn under time compression, each
//! redraw timed as the window does it (`MapState::draw` with the window's chart-loading
//! budget). The machine may be busy (parallel builds), so the checks compare: a drag
//! redraw against a redraw that rebuilds the whole chart (the camera moved without a drag,
//! what every drag redraw cost before the chart's layers were cached), with loose absolute
//! caps besides (`documentation/architecture.md`, "Map redraws").
//!
//! Run: `python tools/test.py area map --slow` or `cd src && OPENSH_DATA=../assets/stock
//! cargo test -p opensh --release --test stress_map -- --ignored --nocapture`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use glam::DVec2;
use opensh::map::{MapScreen, MapState};
use opensh::session::{Session, load_scenario, open_vfs};
use opensh_gamesound::messages::Messages;
use opensh_sim::{Snapshot, TICKS_PER_SECOND, step};
use winit::event::MouseButton;

/// The window's chart cell loading per redraw (`window.rs`).
const LOAD_BUDGET: Option<Duration> = Some(Duration::from_millis(12));
const SIZE: (u32, u32) = (2560, 1440);
/// Most a drag, a still and a time-compression redraw may cost as a share of a full chart
/// rebuild. Measured 2026-12-12: a drag 0.5–0.6 (it still tints the moved chart; a
/// rebuild also redraws the grid and stores the chart), still and compression about 0.1;
/// before the change a drag redraw was a full rebuild (1.0).
const PAN_SHARE: f64 = 0.8;
const STILL_SHARE: f64 = 0.3;
/// Absolute caps on the means (ms), far above the measured values (a drag redraw 11–18 ms,
/// a zoom step 37–55 ms, still 2–4 ms on a busy machine; before the change 110–150 and
/// 155–225 ms), so only a gross regression or an overloaded machine trips them.
const PAN_MS: f64 = 250.0;
const ZOOM_MS: f64 = 600.0;
const STILL_MS: f64 = 60.0;

fn root(var: &str) -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os(var)?);
    Some(if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    })
}

/// Redraw times of one scenario.
#[derive(Default)]
struct Times(Vec<Duration>);

impl Times {
    /// Draws the map once, timed; true if the chart is complete.
    fn draw(&mut self, map: &mut MapState, snap: &Snapshot, session: &Session) -> bool {
        let start = Instant::now();
        let (_, complete) = map
            .draw(snap, &session.info, SIZE.0, SIZE.1, LOAD_BUDGET)
            .expect("the map is open");
        self.0.push(start.elapsed());
        complete
    }

    fn ms(d: Duration) -> f64 {
        d.as_secs_f64() * 1e3
    }

    /// Prints a table row and returns the mean (ms).
    fn report(&self, set: &str, name: &str) -> f64 {
        let n = self.0.len().max(1) as f64;
        let mean = self.0.iter().map(|&d| Self::ms(d)).sum::<f64>() / n;
        let worst = self.0.iter().map(|&d| Self::ms(d)).fold(0.0, f64::max);
        println!(
            "| {set} | {name} | {} | {mean:.1} | {worst:.1} |",
            self.0.len()
        );
        mean
    }
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn stress_map_frame() {
    let sets = [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ];
    let mut any = false;
    println!("| set | scenario | redraws | mean ms | worst ms |");
    println!("|---|---|---|---|---|");
    for (set, var) in sets {
        let Some(root) = root(var) else {
            continue;
        };
        any = true;
        let vfs = open_vfs(&[root]).unwrap();
        let mut session = Session::new(load_scenario(&vfs, None, "slice", 1).unwrap()).unwrap();
        let mut map = MapState::new(&session.info, Some(&vfs), Messages::load(&vfs, "en"));
        let mut snap = Snapshot::capture(&session.state);
        map.update(&snap);
        map.open(MapScreen::Navigation);
        // Everything loaded at the starting zoom first, as after the loading screen.
        map.draw(&snap, &session.info, SIZE.0, SIZE.1, None);
        let centre = DVec2::new(f64::from(SIZE.0), f64::from(SIZE.1)) * 0.5;

        let mut still = Times::default();
        for _ in 0..10 {
            still.draw(&mut map, &snap, &session);
        }
        let still = still.report(set, "still");

        // A drag of 60 mouse moves, a redraw after each (as the window does).
        let mut pan = Times::default();
        map.mouse_down(MouseButton::Left, centre);
        for i in 1..=60 {
            map.mouse_move(centre + DVec2::new(6.0, 3.0) * f64::from(i));
            pan.draw(&mut map, &snap, &session);
        }
        map.mouse_up(MouseButton::Left, centre + DVec2::new(360.0, 180.0));
        let pan = pan.report(set, "pan (60 moves)");
        // The same steps without a drag: every redraw rebuilds the whole chart.
        let mut rebuild = Times::default();
        for _ in 0..20 {
            map.nav.drag(DVec2::new(6.0, 3.0));
            rebuild.draw(&mut map, &snap, &session);
        }
        let rebuild = rebuild.report(set, "camera moved, full rebuild (20)");
        let settled = map.draw(&snap, &session.info, SIZE.0, SIZE.1, None);
        assert!(
            settled.unwrap().1,
            "the chart is complete once the drag ends"
        );

        // Wheel steps in and out, each redrawn until the chart is complete.
        let mut zoom = Times::default();
        for lines in [1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0, -1.0, 1.0, 1.0] {
            map.wheel(lines);
            for _ in 0..50 {
                if zoom.draw(&mut map, &snap, &session) {
                    break;
                }
            }
        }
        let zoom = zoom.report(set, "zoom (10 steps)");

        // Time compression ×256: 26 s of simulation between the window's redraws.
        map.set_nav_zoom(map.settings().nav.initial_zoom);
        map.nav.centre = map.own_position().unwrap();
        map.draw(&snap, &session.info, SIZE.0, SIZE.1, None);
        let mut compression = Times::default();
        let mut events = Vec::new();
        for _ in 0..20 {
            for _ in 0..26 * u64::from(TICKS_PER_SECOND) {
                events.clear();
                step(&mut session.state, &[], &mut events);
            }
            snap = Snapshot::capture(&session.state);
            map.update(&snap);
            compression.draw(&mut map, &snap, &session);
        }
        let compression = compression.report(set, "compression x256");

        println!(
            "| {set} | drag / still / compression as a share of a rebuild | | {:.2} / {:.2} / {:.2} | |",
            pan / rebuild,
            still / rebuild,
            compression / rebuild
        );
        for (name, mean, share) in [
            ("pan", pan, PAN_SHARE),
            ("still", still, STILL_SHARE),
            ("compression", compression, STILL_SHARE),
        ] {
            assert!(
                mean <= share * rebuild,
                "{set} {name}: {mean:.1} ms a redraw, over {share} of a rebuild ({rebuild:.1} ms)"
            );
        }
        for (name, mean, cap) in [
            ("still", still, STILL_MS),
            ("pan", pan, PAN_MS),
            ("zoom", zoom, ZOOM_MS),
            ("compression", compression, STILL_MS),
        ] {
            assert!(
                mean <= cap,
                "{set} {name}: {mean:.1} ms a redraw, cap {cap} ms"
            );
        }
    }
    if !any {
        eprintln!("OPENSH_DATA not set; skipped");
    }
}
