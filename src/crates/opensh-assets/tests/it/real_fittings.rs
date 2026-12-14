//! The fittings' moving parts (`#[ignore]`; group `real_fittings`;
//! `notes/formats/dat/unit-assembly.md`, "Fittings"): on every playable boat of the packs
//! the radio aerial, the flag and the deck crew resolve to model nodes whose clips move
//! them; the rooms' hatches likewise; stock has none. OAE's boats carry the twelve pennant
//! points and its flag library a pennant for every kill type (`real_fittings_pennants`).
//!
//! Run: `cargo test -p opensh-assets --release --test it real_fittings -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use opensh_assets::fittings::{FittingPart, FittingRig, fitting_rigs};
use opensh_assets::interior::{self, Interior, Room};
use opensh_assets::pennants::{self, PennantKind};
use opensh_assets::{AssetCache, Model, UnitOptions, load_unit};
use opensh_formats::ini::{Comments, Ini};
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

/// The dates each boat is assembled at (its towers change with them).
const DATES: [u32; 2] = [19_400_601, 19_440_601];

/// The playable boats' unit models: submarine folders whose `.cfg` says
/// `HumanPlayable=YES`.
fn playable_boats(vfs: &Vfs) -> Vec<String> {
    vfs.files_in("data/Submarine")
        .into_iter()
        .filter(|e| {
            let parts: Vec<&str> = e.path.split('/').collect();
            e.extension() == "dat"
                && parts.len() == 4
                && parts[3].to_lowercase() == format!("{}.dat", parts[2].to_lowercase())
        })
        .map(|e| e.path.clone())
        .filter(|p| {
            let cfg = format!("{}.cfg", p.rsplit_once('.').map_or(p.as_str(), |(s, _)| s));
            vfs.read(&cfg).is_ok_and(|b| {
                Ini::parse(&b, Comments::Inline).sections.iter().any(|s| {
                    s.get("HumanPlayable")
                        .is_some_and(|v| v.trim().eq_ignore_ascii_case("YES"))
                })
            })
        })
        .collect()
}

/// How far the rig moves its subtree when settled up (m, the largest node move).
fn travel(model: &Model, rig: &FittingRig) -> f32 {
    let worlds: Vec<glam::Mat4> = {
        let mut out: Vec<glam::Mat4> = Vec::with_capacity(model.nodes.len());
        for n in &model.nodes {
            let parent = n.parent.and_then(|p| out.get(p)).copied();
            out.push(parent.map_or(n.local, |p| p * n.local));
        }
        out
    };
    let settled = rig.up_seconds() + 0.5;
    rig.motions(model, &worlds, true, settled)
        .iter()
        .map(|(n, m)| {
            let p = worlds[*n].w_axis.truncate();
            (m.transform_point3(p) - p).length()
                + (m.transform_vector3(glam::Vec3::Y) - glam::Vec3::Y).length()
        })
        .fold(0.0, f32::max)
}

#[test]
#[ignore]
fn real_fittings_every_playable_boat() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let options = |date| UnitOptions {
            date: Some(date),
            geometry_only: true,
            ..UnitOptions::default()
        };
        let mut lines = Vec::new();
        let mut missing = Vec::new();
        for path in playable_boats(vfs) {
            let folder = path.split('/').nth(2).unwrap_or_default().to_string();
            for date in DATES {
                let model = load_unit(vfs, &mut cache, &path, &options(date)).expect("model");
                let rigs = fitting_rigs(vfs, &mut cache, &model);
                let mut parts: Vec<String> = Vec::new();
                for rig in &rigs {
                    let moved = travel(&model, rig);
                    let meshes = model
                        .parts
                        .iter()
                        .filter(|p| model.is_descendant(p.node, rig.node))
                        .count();
                    if meshes == 0 {
                        missing.push(format!("{folder} {date} {:?} (no mesh)", rig.part));
                    }
                    let (lo, hi) = model.subtree_bounds(rig.node).unwrap_or_default();
                    parts.push(format!(
                        "{:?} {} on {} ({meshes} meshes, y {:.1}..{:.1}) up {:.1}s hold {:.1}s down {:.1}s moves {moved:.2}",
                        rig.part,
                        rig.graph,
                        model.nodes[rig.node].name,
                        lo.y,
                        hi.y,
                        rig.up_seconds(),
                        rig.hold_seconds(),
                        rig.down_seconds(),
                    ));
                    assert!(
                        moved > 0.01,
                        "{set} {folder} {date}: {:?} does not move",
                        rig.part
                    );
                    assert!(
                        rig.locals(false, 1e9).is_empty(),
                        "{set} {folder}: lowered is the rest pose"
                    );
                }
                for part in [
                    FittingPart::Aerial,
                    FittingPart::Flag,
                    FittingPart::DeckCrew,
                ] {
                    let found = rigs.iter().filter(|r| r.part == part).count();
                    if set == "stock" {
                        assert_eq!(found, 0, "{set} {folder}: {part:?}");
                    } else if found == 0 {
                        missing.push(format!("{folder} {date} {part:?}"));
                    }
                }
                lines.push(format!("{set} {folder} {date}: {}", parts.join("; ")));
            }
        }
        for l in &lines {
            println!("{l}");
        }
        println!("{set}: missing {missing:?}");
        // The rooms' hatches.
        let mut hatches = Vec::new();
        for boat in interior::boat_types(vfs) {
            for room in interior::rooms_of(vfs, &boat) {
                let Ok(inside) = Interior::load(vfs, &mut cache, &boat, room) else {
                    continue;
                };
                let n = inside
                    .fittings
                    .iter()
                    .filter(|r| r.part == FittingPart::Hatch)
                    .count();
                if n > 0 {
                    hatches.push(format!("{boat} {room:?} {n}"));
                }
            }
        }
        println!("{set}: room hatches {hatches:?}");
        if set == "stock" {
            assert!(hatches.is_empty());
        } else {
            assert!(
                hatches
                    .iter()
                    .any(|h| h.contains(&format!("{:?}", Room::Command))),
                "{set}: {hatches:?}"
            );
        }
        (set, missing)
    });
}

/// OAE's playable boats have the twelve pennant points (the Type XXI none) and its flag
/// library a pennant model for every kill type; stock and GWX have no pennant models.
#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_fittings_pennants() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let names = pennants::pennant_names(vfs, &mut cache);
        println!("{set}: {} pennant models", names.len());
        if set != "oae" {
            assert!(names.is_empty(), "{set}: {names:?}");
            return (set, ());
        }
        for kind in [
            PennantKind::Cargo,
            PennantKind::Tanker,
            PennantKind::Troop,
            PennantKind::War,
            PennantKind::Plane,
        ] {
            let name = pennants::choose(&names, kind, 5000.0).expect("a pennant of each kind");
            let model = pennants::pennant_model(vfs, &mut cache, name).expect("pennant model");
            assert!(!model.parts.is_empty(), "{name}: no mesh");
        }
        let mut points = Vec::new();
        for path in playable_boats(vfs) {
            let folder = path.split('/').nth(2).unwrap_or_default().to_string();
            let options = UnitOptions {
                date: Some(DATES[0]),
                geometry_only: true,
                ..UnitOptions::default()
            };
            let model = load_unit(vfs, &mut cache, &path, &options).expect("model");
            let at = pennants::pennant_points(&model);
            let n = at.len();
            points.push(format!("{folder} {n}"));
            assert!(n == 12 || n == 0, "{folder}: {n} pennant points");
            // The points hang under the pennant line, whose clip raises them.
            if n > 0 {
                let rigs = fitting_rigs(vfs, &mut cache, &model);
                let lines: Vec<&FittingRig> = rigs
                    .iter()
                    .filter(|r| r.part == FittingPart::Pennants)
                    .collect();
                for (node, _) in &at {
                    assert!(
                        lines.iter().any(|l| model.is_descendant(*node, l.node)),
                        "{folder}: point {} off the pennant lines",
                        model.nodes[*node].name
                    );
                }
                for line in &lines {
                    assert!(
                        travel(&model, line) > 0.5,
                        "{folder}: a pennant line does not rise"
                    );
                    println!(
                        "{folder}: pennant line {} on {}, up {:.1}s down {:.1}s",
                        line.graph,
                        model.nodes[line.node].name,
                        line.up_seconds(),
                        line.down_seconds()
                    );
                }
            }
        }
        println!("{set}: pennant points {points:?}");
        (set, ())
    });
}
