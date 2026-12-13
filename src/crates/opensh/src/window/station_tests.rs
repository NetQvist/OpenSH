//! First and later opens of every station after a mission has loaded
//! (`documentation/ui/gpu-backend.md`, "Preloading"): the loading screen preloads what the stations
//! show, so the first switch to a station costs about what a later one does.
//!
//! `real_stations_preloaded` checks that a switch loads nothing after the mission has
//! loaded; `stress_stations_first_open` prints the frame times per station and data set:
//! `cd src && OPENSH_DATA=… OPENSH_DATA_OAE=… OPENSH_DATA_GWX=… cargo test -p opensh
//! --release _stations_ -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use opensh_ui::hud::Station;

use super::tests::mission_reset_tests::{shell, start};
use super::*;

/// Frames drawn at each station (the map's chart cells load over a few frames).
const FRAMES: usize = 4;
/// The screen of the timing test (a common desktop size: the pages' and charts' cost
/// grows with it).
const SCREEN: (u32, u32) = (1920, 1080);

/// The data sets configured for real-data tests: `(label, root)`. Logs the preload's
/// stages (`RUST_LOG=opensh=info`).
fn roots() -> Vec<(&'static str, String)> {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_test_writer()
        .try_init();
    [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ]
    .into_iter()
    .filter_map(|(label, var)| {
        opensh_testkit::data_root(var).map(|r| (label, r.to_string_lossy().into_owned()))
    })
    .collect()
}

/// Shows `station` and draws `frames` frames offscreen: the first frame's time and the
/// slowest of the others.
fn visit(shell: &mut Shell, station: Station, frames: usize) -> (Duration, Duration) {
    let Shell {
        game,
        renderer,
        vfs,
        ..
    } = shell;
    let g = game.as_mut().expect("a game runs");
    g.set_station(station);
    let mut times = Vec::with_capacity(frames);
    for _ in 0..frames {
        let t = Instant::now();
        g.redraw(renderer, vfs, None, None).expect("a frame draws");
        times.push(t.elapsed());
    }
    let rest = times.iter().skip(1).copied().max().unwrap_or_default();
    (times[0], rest)
}

/// A shell for `root` drawing at `size`, with mission `slice` loaded; the load time.
fn loaded(root: &str, size: (u32, u32)) -> Option<(Shell, Duration)> {
    let mut shell = shell(root)?;
    shell.size = PhysicalSize::new(size.0, size.1);
    let t = Instant::now();
    start(&mut shell, "slice");
    Some((shell, t.elapsed()))
}

/// What the station caches hold: (HUD textures, all on the GPU, interior rooms).
fn caches(shell: &Shell) -> (usize, bool, usize) {
    let g = shell.game.as_ref().expect("a game runs");
    let hud = g.hud.ghud.as_ref().expect("the original HUD");
    (
        hud.ui.textures.len(),
        hud.all_uploaded(),
        g.scene.interiors.loaded_rooms().len(),
    )
}

/// After the mission has loaded, the station caches hold everything: switching to each
/// of the boat's stations loads no texture and no room, and uploads nothing.
#[test]
#[ignore]
fn real_stations_preloaded() {
    let sets = roots();
    if sets.is_empty() {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    }
    for (label, root) in sets {
        let Some((mut shell, load)) = loaded(&root, (640, 360)) else {
            return;
        };
        let before = caches(&shell);
        assert!(
            before.1,
            "{label}: every HUD texture on the GPU after loading"
        );
        assert!(before.2 > 0, "{label}: the boat's rooms loaded");
        let stations = {
            let g = shell.game.as_ref().expect("a game runs");
            crate::preload::boat_stations(&g.scene.combat_view.stations)
        };
        for &s in &stations {
            let _ = visit(&mut shell, s, 1);
            assert_eq!(caches(&shell), before, "{label}: {s:?} loaded something");
        }
        println!(
            "{label}: mission loaded in {:.0} ms; {} stations, {} HUD textures, {} rooms preloaded",
            ms(load),
            stations.len(),
            before.0,
            before.2
        );
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// Loads mission `slice` on every data set, then visits every station twice: prints the
/// first frame at each station on the first and on the second visit and the slowest of
/// the next frames there (and the load time).
#[test]
#[ignore]
fn stress_stations_first_open() {
    let sets = roots();
    if sets.is_empty() {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    }
    for (label, root) in sets {
        let Some((mut shell, load)) = loaded(&root, SCREEN) else {
            return;
        };
        // A few frames at the start camera first (the sea, the first HUD draw).
        let start = visit(&mut shell, Station::FreeCamera, FRAMES);
        let first: Vec<_> = Station::ALL
            .iter()
            .map(|&s| visit(&mut shell, s, FRAMES))
            .collect();
        let second: Vec<_> = Station::ALL
            .iter()
            .map(|&s| visit(&mut shell, s, FRAMES))
            .collect();
        println!(
            "{label}: mission loaded in {:.0} ms; first frame {:.1} ms at {}x{}",
            ms(load),
            ms(start.0),
            SCREEN.0,
            SCREEN.1
        );
        println!(
            "{label}: {:<16} {:>9} {:>9} {:>9} {:>9}",
            "station", "1st", "1st rest", "2nd", "2nd rest"
        );
        for (i, s) in Station::ALL.iter().enumerate() {
            println!(
                "{label}: {:<16} {:>9.1} {:>9.1} {:>9.1} {:>9.1}",
                format!("{s:?}"),
                ms(first[i].0),
                ms(first[i].1),
                ms(second[i].0),
                ms(second[i].1)
            );
        }
    }
}
