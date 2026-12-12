//! The land in the game on the real data (`#[ignore]`, `OPENSH_DATA`; relative roots are
//! resolved against `src/`): terrain tiles stream in and harbour areas upload over frames
//! with the per-frame upload cap, starting in the stock Narvik single mission (the boat in
//! the fjord, the harbour within the load radius); and headless stills of a harbour start
//! from the bridge and outside, written to `tools/local/game/` for looking at.
//!
//! Run: `cd src && OPENSH_DATA=../assets/stock cargo test -p opensh --release --test
//! real_land -- --ignored --nocapture`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use clap::Parser;
use opensh::cli::Args;
use opensh::headless::snapshot_poses;
use opensh::land::{Land, LandData};
use opensh::session::{Session, load_scenario, open_vfs};
use opensh::view::View;
use opensh_app::coast::UploadCap;
use opensh_render::{RenderError, Renderer, RendererOptions};
use opensh_sim::Snapshot;

/// A stock single mission that starts a few kilometres from a harbour.
const HARBOUR_MISSION: &str = "data/SingleMissions/English/Narvik/narvik.mis";
/// Most frames the land may take to settle (about 60 frames per second).
const MAX_FRAMES: u32 = 600;

fn data_root() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("OPENSH_DATA")?);
    Some(if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    })
}

fn out_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tools/local/game")
}

fn renderer() -> Option<Renderer> {
    match Renderer::new(RendererOptions::default()) {
        Ok(r) => Some(r),
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("no GPU adapter ({why}); skipped");
            None
        }
        Err(e) => panic!("renderer setup failed: {e}"),
    }
}

#[test]
#[ignore]
fn real_land_tiles_resident_after_frames() {
    let Some(root) = data_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let Some(mut renderer) = renderer() else {
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let session =
        Session::new(load_scenario(&vfs, Some(HARBOUR_MISSION), "slice", 1).unwrap()).unwrap();
    let data = LandData::open(&vfs).expect("the stock data has a terrain database");
    let mut land = Land::new(&mut renderer, &vfs, data, &session.info).unwrap();
    let snap = Snapshot::capture(&session.state);
    let frame = View::default().frame(&snapshot_poses(&snap), snap.player.as_ref().map(|p| p.id));
    let start = Instant::now();
    let mut frames = 0;
    let mut worst = Duration::ZERO;
    let mut times = Vec::new();
    while frames < MAX_FRAMES && !land.ready() {
        let t = Instant::now();
        land.update(&mut renderer, &frame, UploadCap::FRAME)
            .unwrap();
        let dt = t.elapsed();
        worst = worst.max(dt);
        times.push((dt, frames, land.stats().areas_pending));
        frames += 1;
        std::thread::sleep(Duration::from_millis(16));
    }
    let stats = land.stats();
    println!(
        "settled after {frames} frames ({:.2?}); slowest update {worst:.2?}; {stats:?}",
        start.elapsed()
    );
    println!("{}", land.summary());
    times.sort_by_key(|t| std::cmp::Reverse(t.0));
    for (dt, frame, pending) in times.iter().take(5) {
        println!("  frame {frame}: {dt:.2?} ({pending} harbour areas pending)");
    }
    assert!(
        land.ready(),
        "the land did not settle in {MAX_FRAMES} frames"
    );
    assert!(stats.tiles_uploaded > 0, "no terrain tiles uploaded");
    assert_eq!(stats.tiles_pending, 0);
    assert!(stats.tiles_drawn > 0, "no terrain tiles drawn");
    assert_eq!(renderer.terrain_tile_count(), stats.tiles_uploaded);
    assert!(stats.areas >= 1, "the harbour near the start was not built");
    assert!(stats.harbour_instances > 1000);
    // The per-frame cap keeps the render thread's share small.
    assert!(
        worst < Duration::from_millis(250),
        "an update took {worst:?}"
    );
    land.release(&mut renderer);
    assert_eq!(renderer.terrain_tile_count(), 0);
}

#[test]
#[ignore]
fn real_land_harbour_start_stills() {
    let Some(root) = data_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let dir = out_dir();
    let root = root.to_string_lossy().into_owned();
    // A campaign start in the approach to a harbour (Lorient): the town and the quays
    // ahead to the north-east.
    for (name, view) in [
        (
            "land_harbour_bridge.jpg",
            vec!["--view", "bridge", "--look", "45"],
        ),
        (
            "land_harbour_external.jpg",
            vec!["--yaw", "-45", "--pitch", "8", "--distance", "250"],
        ),
    ] {
        let out = dir.join(name).to_string_lossy().into_owned();
        let mut argv = vec![
            "opensh",
            "--data",
            &root,
            "--campaign",
            "--at",
            "47.735N,3.355W",
            "--width",
            "1920",
            "--height",
            "1080",
            "--screenshot",
            &out,
            "--time-frames",
            "10",
        ];
        argv.extend(view);
        let args = Args::parse_from(argv);
        opensh::headless::run(&args, 0).unwrap();
        assert!(std::fs::metadata(&out).is_ok(), "{out} not written");
    }
}
