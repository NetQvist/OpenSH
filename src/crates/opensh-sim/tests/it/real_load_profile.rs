//! Timing and identity harness for mission loading (`documentation/simulation/performance.md`,
//! "Mission loading"): loads every mission (single, academy, multiplayer) of each set with
//! one catalogue and reports the total, mean and max per mission. `OPENSH_LOAD_FRESH=1`
//! loads each with a catalogue of its own under a shared-data hold, as the game's loading
//! screen does. With `OPENSH_LOAD_DUMP` set to a folder, writes one line per mission (the
//! hashes of its save text and of the scenario's `Debug` text; the `Debug` text holds hash
//! maps, so it differs from run to run unless its maps' entries are sorted first), and with
//! `OPENSH_LOAD_DUMP_FULL` also both texts per mission, to compare two builds.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::time::{Duration, Instant};

use opensh_save::SaveDoc;
use opensh_sim::{mission, save};
use opensh_testkit::data_sets;
use opensh_vfs::Vfs;

fn all_missions(vfs: &Vfs) -> Vec<String> {
    [
        "data/SingleMissions",
        "data/NavalAcademy",
        "data/MultiMissions",
    ]
    .iter()
    .flat_map(|root| vfs.files_in(root))
    .filter(|e| e.extension() == "mis")
    .map(|e| e.path.clone())
    .collect()
}

fn hash(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

#[test]
#[ignore]
fn real_load_slow_profile_all_missions() {
    let dump = std::env::var_os("OPENSH_LOAD_DUMP").map(std::path::PathBuf::from);
    let only: Option<usize> = std::env::var("OPENSH_LOAD_ONLY")
        .ok()
        .and_then(|v| v.parse().ok());
    for (label, vfs) in data_sets() {
        let t = Instant::now();
        let catalog = opensh_sim::data::UnitCatalog::build(&vfs);
        let cat = t.elapsed();
        let mut paths = all_missions(&vfs);
        if let Some(n) = only {
            paths.truncate(n);
        }
        let mut out = dump.as_ref().map(|d| {
            std::fs::create_dir_all(d).unwrap();
            std::fs::File::create(d.join(format!("{label}.txt"))).unwrap()
        });
        let (mut total, mut max, mut max_path) = (Duration::ZERO, Duration::ZERO, String::new());
        let mut units = 0;
        let fresh = std::env::var_os("OPENSH_LOAD_FRESH").is_some();
        for path in &paths {
            let t = Instant::now();
            let s = if fresh {
                let _hold = opensh_assets::shared::hold();
                let catalog = opensh_sim::data::UnitCatalog::build(&vfs);
                mission::load_mission_with(&vfs, &catalog, path, 1)
            } else {
                mission::load_mission_with(&vfs, &catalog, path, 1)
            }
            .unwrap_or_else(|e| panic!("{label} {path}: {e}"));
            let d = t.elapsed();
            total += d;
            units += s.state.units.len();
            if d > max {
                max = d;
                max_path.clone_from(path);
            }
            if let Some(f) = out.as_mut() {
                let mut doc = SaveDoc::new();
                save::save(&s.state, &mut doc);
                let text = doc.to_text();
                let dbg = format!("{s:?}");
                writeln!(
                    f,
                    "{path} units={} save={:016x}/{} debug={:016x}/{}",
                    s.state.units.len(),
                    hash(&text),
                    text.len(),
                    hash(&dbg),
                    dbg.len()
                )
                .unwrap();
                if std::env::var_os("OPENSH_LOAD_DUMP_FULL").is_some() {
                    let name = path.replace(['/', '\\'], "_");
                    std::fs::write(
                        dump.as_ref().unwrap().join(format!("{label}_{name}.save")),
                        &text,
                    )
                    .unwrap();
                    std::fs::write(
                        dump.as_ref().unwrap().join(format!("{label}_{name}.dbg")),
                        &dbg,
                    )
                    .unwrap();
                }
            }
        }
        let n = paths.len().max(1) as u32;
        println!(
            "LOADPROFILE {label}: catalogue {cat:.2?}; {} missions ({units} units) in {total:.2?}; mean {:.2?}, max {max:.2?} ({max_path})",
            paths.len(),
            total / n,
        );
    }
}
