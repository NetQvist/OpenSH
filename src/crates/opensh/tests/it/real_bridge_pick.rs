//! The bridge's clickable UZO on the boats of the stock, OAE and GWX data (`#[ignore]`,
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`; each set skipped if unset).
//!
//! Every German boat's model at three dates: a model with a drawn UZO node (a node named
//! `…uzo…`, not its `SHD_` shadow or `Reflect_` helper) has a click box switching to the
//! UZO station (`bridge_pick::click_boxes`, from the tower's `.cam` `Focusable3DObj` with
//! the command `UZO camera`) on a node named `…uzo…`, else (no such object in the data) the
//! UZO's own bounds; small, on the tower (top 2–9 m up) and within 1.5 m of a UZO node. The clicked node's name per boat and date is printed.

use std::path::PathBuf;

use opensh::bridge_pick::{click_boxes, station_of_command};
use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_ui::hud::Station;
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
fn real_every_tower_uzo_is_clickable() {
    let mut checked = 0;
    let mut fallback = 0;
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
        assert!(!boats.is_empty(), "{var}: no boats");
        let mut with_uzo = 0;
        for path in &boats {
            for date in [19390901, 19420601, 19440601] {
                let options = UnitOptions {
                    date: Some(date),
                    geometry_only: true,
                    ..UnitOptions::default()
                };
                let Ok(model) = load_unit(&vfs, &mut cache, path, &options) else {
                    continue;
                };
                let uzo: Vec<usize> = (0..model.nodes.len())
                    .filter(|&i| {
                        let n = model.nodes[i].name.to_ascii_lowercase();
                        n.contains("uzo") && !n.starts_with("shd_") && !n.starts_with("reflect_")
                    })
                    .filter(|&i| model.subtree_bounds(i).is_some())
                    .collect();
                let clicked: Vec<&str> = model
                    .focusables
                    .iter()
                    .filter(|f| station_of_command(&f.command) == Some(Station::Uzo))
                    .map(|f| model.nodes[f.node].name.as_str())
                    .collect();
                let boxes = click_boxes(&model);
                println!("{var} {path} {date}: UZO nodes {uzo:?}, clicked {clicked:?}");
                if uzo.is_empty() {
                    continue;
                }
                let b = boxes
                    .iter()
                    .find(|b| b.station == Station::Uzo)
                    .unwrap_or_else(|| panic!("{var} {path} {date}: a UZO but no click box"));
                // The object clicked is a UZO node, its box on the tower, small, at one of
                // the model's UZO nodes (the mods split the UZO into mount, pillar and head).
                // Without the data's object (no `.cam`, or its target not in the tower
                // file): the UZO's own bounds (`world::uzo_bounds`).
                assert!(
                    clicked.is_empty()
                        || clicked
                            .iter()
                            .any(|n| n.to_ascii_lowercase().contains("uzo")),
                    "{var} {path} {date}: clicked {clicked:?}"
                );
                if clicked.is_empty() {
                    println!("{var} {path} {date}: no clickable UZO in the data, its bounds");
                    fallback += 1;
                }
                let c = b.bounds.center();
                let near = uzo.iter().any(|&i| {
                    let (lo, hi) = model.subtree_bounds(i).unwrap();
                    ((lo + hi) * 0.5).distance(c) < 1.5
                });
                assert!(near, "{var} {path} {date}: box {:?} off the UZO", b.bounds);
                assert!(
                    b.bounds.max.y > 2.0 && b.bounds.max.y < 9.0,
                    "{var} {path} {date}: {:?}",
                    b.bounds
                );
                assert!((b.bounds.max - b.bounds.min).max_element() < 2.0);
                with_uzo += 1;
            }
        }
        assert!(with_uzo > 0, "{var}: no boat with a UZO");
        checked += with_uzo;
    }
    println!("{checked} boat models with a clickable UZO, {fallback} by its bounds");
}
