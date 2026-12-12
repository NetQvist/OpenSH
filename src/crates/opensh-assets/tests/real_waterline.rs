//! Real-data test of the units' waterline (`notes/formats/dat.md`, "The waterline";
//! `opensh_assets::unit::waterline_lift`): every boat's and ship's model of the stock, OAE
//! and GWX data sits with its hull's wake node at or just below its reference point (the
//! model origin, at the waterline when surfaced), and a ship whose `.cfg` gives a `Draft`
//! reaches about that deep. Run: `cargo test -p opensh-assets --release --test
//! real_waterline -- --ignored --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX` set (relative to `src/`); each set is skipped if unset.

use std::path::PathBuf;

use opensh_assets::unit::waterline_lift;
use opensh_assets::{AssetCache, Model, UnitOptions, load_unit};
use opensh_formats::ini::{Comments, Ini};
use opensh_formats::scene::Scene;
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

/// Unit models: `data/{Sea,Submarine}/<Unit>/<Unit>.dat` with a `.cfg`.
fn unit_paths(vfs: &Vfs) -> Vec<String> {
    let mut out = Vec::new();
    for dir in ["data/Sea", "data/Submarine"] {
        for e in vfs.files_in(dir) {
            let parts: Vec<&str> = e.path.split('/').collect();
            if let [_, _, folder, file] = parts[..]
                && e.extension() == "dat"
                && file.to_lowercase() == format!("{}.dat", folder.to_lowercase())
                && vfs.exists(&format!("{}.cfg", &e.path[..e.path.len() - 4]))
            {
                out.push(e.path.clone());
            }
        }
    }
    out
}

/// Model-space height of the hull's wake node (a `…ShipWake…` child of a root).
fn wake_height(model: &Model) -> Option<f32> {
    let mut world: Vec<glam::Mat4> = Vec::with_capacity(model.nodes.len());
    for n in &model.nodes {
        let parent = n.parent.and_then(|p| world.get(p)).copied();
        world.push(parent.map_or(n.local, |p| p * n.local));
    }
    model.nodes.iter().enumerate().find_map(|(i, n)| {
        let on_root = n
            .parent
            .is_some_and(|p| model.nodes.get(p).is_some_and(|r| r.parent.is_none()));
        (on_root && n.name.to_ascii_lowercase().contains("shipwake")).then(|| world[i].w_axis.y)
    })
}

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE / OPENSH_DATA_GWX"]
fn real_waterline_hulls_sit_at_their_reference_point() {
    let mut checked = 0;
    let mut lifted = 0;
    let mut outliers = Vec::new();
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("{var} not set; skipped");
            continue;
        };
        let vfs = Vfs::new([root]).unwrap();
        let mut cache = AssetCache::new();
        for path in unit_paths(&vfs) {
            let Ok(Ok(scene)) = vfs.read(&path).map(|d| Scene::parse(&d)) else {
                continue;
            };
            let lift = waterline_lift(&scene);
            let options = UnitOptions {
                geometry_only: true,
                ..UnitOptions::default()
            };
            let Ok(model) = load_unit(&vfs, &mut cache, &path, &options) else {
                continue;
            };
            let Some((bottom, top)) = model.bounds() else {
                continue;
            };
            let cfg = Ini::parse(
                &vfs.read(&format!("{}.cfg", &path[..path.len() - 4]))
                    .unwrap_or_default(),
                Comments::Inline,
            );
            let draft = cfg
                .get("Unit", "Draft")
                .and_then(|s| opensh_formats::ini::parse_f64(s.split(';').next().unwrap_or(s)));
            let wake = wake_height(&model);
            let submarine = path.to_ascii_lowercase().starts_with("data/submarine/");
            if lift > 0.05 {
                lifted += 1;
                println!(
                    "{var} {path}: lowered {lift:.2} m; y {:.2}..{:.2}, draft {draft:?}",
                    bottom.y, top.y
                );
                // Lowered to its wake mark.
                assert!(wake.is_some_and(|w| w.abs() < 1e-3), "{path}: {wake:?}");
            }
            if let Some(w) = wake {
                assert!(w <= 1e-3, "{path}: wake {w:.2} above the reference point");
                // Boats: the wake mark at the waterline (the IX's 0.5 m under it).
                if submarine {
                    assert!(w > -0.6, "{var} {path}: wake {w:.2}");
                }
            }
            // A ship reaching less than half or more than twice its draft, or more than
            // 3 m off, is listed (models also carry rudders, screws and sonar domes).
            if let Some(d) = draft.filter(|&d| d > 0.5) {
                let reach = -f64::from(bottom.y);
                if reach < d * 0.5 || reach > d * 2.0 || (reach - d).abs() > 3.0 {
                    outliers.push(format!(
                        "{var} {path}: reaches {reach:.2} m, draft {d} m (lift {lift:.2})"
                    ));
                }
                // A model lowered by metres reaches its draft.
                if lift > 1.0 {
                    assert!((reach - d).abs() < 1.5, "{path}: {reach:.2} vs draft {d}");
                }
            }
            // Every boat's keel under the water, its tower above it.
            if submarine && top.y - bottom.y > 5.0 {
                assert!(
                    bottom.y < -2.5 && top.y > 3.0,
                    "{var} {path}: {bottom} {top}"
                );
            }
            checked += 1;
        }
    }
    println!("outliers against the cfg draft ({}):", outliers.len());
    for o in &outliers {
        println!("  {o}");
    }
    println!("{checked} units checked, {lifted} lowered");
}
