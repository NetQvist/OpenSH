//! Periscope masts of every playable boat of the stock, OAE and GWX data (`#[ignore]`,
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`; each set skipped if unset): the
//! German boats' towers carry an attack and an observation mast, housed at rest (the head
//! no higher than the model's top), rising straight up; raised, the head stands the
//! simulation's travel higher. The list is printed (`world::masts`).

use std::path::PathBuf;

use opensh::world::masts::MastRig;
use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_sim::sensors::periscope::{Scope, TRAVEL};
use opensh_vfs::Vfs;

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

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE / OPENSH_DATA_GWX"]
fn real_periscope_masts_rise_from_the_housed_rest_pose() {
    let mut checked = 0;
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("{var} not set; skipped");
            continue;
        };
        let vfs = Vfs::new([root]).unwrap();
        let mut cache = AssetCache::new();
        let boats: Vec<String> = vfs
            .files_with_extension("dat")
            .into_iter()
            .map(|e| e.path.clone())
            .filter(|p| {
                let l = p.to_ascii_lowercase();
                l.starts_with("data/submarine/nss_uboat") && l.matches('/').count() == 3
            })
            .collect();
        for path in &boats {
            for date in [19390901, 19440601] {
                let options = UnitOptions {
                    date: Some(date),
                    ..UnitOptions::default()
                };
                let Ok(model) = load_unit(&vfs, &mut cache, path, &options) else {
                    continue;
                };
                // One scene instance per part is enough for the rigs' bookkeeping.
                let parts: Vec<_> = (0..model.parts.len()).map(|i| i..i + 1).collect();
                let rigs = MastRig::of(&model, &parts);
                let (_, top) = model.bounds().unwrap();
                for r in &rigs {
                    let raised = r.head_at(1.0);
                    println!(
                        "{var} {path} {date}: {:?} head {:.2} raised {:.2} (model top {:.2})",
                        r.scope, r.head, raised, top.y
                    );
                    assert!(r.axis.y > 0.99, "{path}: axis {}", r.axis);
                    assert!(r.head.y <= top.y + 1e-3, "{path}: head above the model");
                    assert!((raised.y - r.head.y - TRAVEL as f32).abs() < 1e-3);
                    assert_eq!(r.head_at(0.0), r.head, "housed = rest pose");
                }
                // Every type but the VIIF (one mast in the data) has both.
                if !path.to_ascii_lowercase().contains("uboat7f") {
                    for s in Scope::ALL {
                        assert!(
                            rigs.iter().any(|r| r.scope == s),
                            "{var} {path}: no {s:?} mast"
                        );
                    }
                }
                checked += rigs.len();
            }
        }
    }
    println!("{checked} masts checked");
}
