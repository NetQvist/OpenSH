//! The fittings' moving parts (`#[ignore]`; group `real_fittings`;
//! `notes/formats/dat/unit-assembly.md`, "Fittings"): on every playable boat of the packs
//! the radio aerial, the flag and the deck crew resolve to model nodes whose clips move
//! them; the rooms' hatches likewise; stock has none. OAE's boats carry the twelve pennant
//! points and its flag library a waving pennant for every kill type
//! (`real_fittings_pennants`). The packs' towers' own gun crews play their gun's crew clip
//! (`real_fittings_tower_crews`). Every other state-graph node of the rooms and boats that
//! is not a crew station or crew figure is a prop with its clips bound; the packs' command
//! rooms carry the telegraph handles, the gramophone, the sound man's periscope well and
//! (OAE) the trim handle (`real_fittings_props`).
//!
//! Run: `cargo test -p opensh-assets --release --test it real_fittings -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use opensh_assets::fittings::{FittingPart, FittingRig, PropRig, fitting_rigs, prop_rigs};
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

/// Rest model-space transforms of the model's nodes.
fn rest_worlds(model: &Model) -> Vec<glam::Mat4> {
    let mut out: Vec<glam::Mat4> = Vec::with_capacity(model.nodes.len());
    for n in &model.nodes {
        let parent = n.parent.and_then(|p| out.get(p)).copied();
        out.push(parent.map_or(n.local, |p| p * n.local));
    }
    out
}

/// How far the rig moves its subtree when settled up (m, the largest node move).
fn travel(model: &Model, rig: &FittingRig) -> f32 {
    let worlds = rest_worlds(model);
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

/// The stowed pose (the down clip's end) against the stored pose: the lowest and highest
/// vertical node move (m).
fn stowed_drop(model: &Model, rig: &FittingRig) -> (f32, f32) {
    let worlds = rest_worlds(model);
    rig.motions(model, &worlds, false, f64::INFINITY)
        .iter()
        .map(|(n, m)| {
            let p = worlds[*n].w_axis.truncate();
            m.transform_point3(p).y - p.y
        })
        .fold((0.0, 0.0), |(lo, hi), d| (f32::min(lo, d), f32::max(hi, d)))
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
                    let (drop, rise) = stowed_drop(&model, rig);
                    let meshes = model
                        .parts
                        .iter()
                        .filter(|p| model.is_descendant(p.node, rig.node))
                        .count();
                    if meshes == 0 {
                        missing.push(format!("{folder} {date} {:?} (no mesh)", rig.part));
                    }
                    let opensh_core::bounds::Aabb { min: lo, max: hi } =
                        model.subtree_bounds(rig.node).unwrap_or_default();
                    parts.push(format!(
                        "{:?} {} on {} ({meshes} meshes, y {:.1}..{:.1}) up {:.1}s hold {:.1}s down {:.1}s moves {moved:.2} stowed {drop:+.2}/{rise:+.2}",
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
                    // Stowed (the down clip's end, with the up clip's correction) never
                    // above the stored pose; the crew on deck and the aerial stow at it in
                    // both packs, OAE's flag too (GWX's 5.79 m under it, the pennant line
                    // 3-4 m).
                    assert!(
                        rise < 0.01,
                        "{set} {folder} {date}: {:?} stows {rise:+.2} m above its stored pose",
                        rig.part
                    );
                    let at_stored = matches!(rig.part, FittingPart::DeckCrew | FittingPart::Aerial)
                        || (set == "oae" && rig.part == FittingPart::Flag);
                    if at_stored {
                        assert!(
                            drop > -0.01,
                            "{set} {folder} {date}: {:?} stows {drop:+.2} m off its stored pose",
                            rig.part
                        );
                    }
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
                // Shut, a hatch stows at its stored pose.
                for rig in &inside.fittings {
                    let (drop, rise) = stowed_drop(&inside.model, rig);
                    assert!(
                        drop > -0.01 && rise < 0.01,
                        "{set} {boat} {room:?}: {:?} stows {drop:+.2}/{rise:+.2} m off",
                        rig.part
                    );
                }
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

/// The packs' flag waves: on every playable boat the flag rig's hold loop (`FLG_Play`)
/// decodes as a vertex morph of the flag mesh (OAE 100 frames, GWX 419, kept 210), a waving frame
/// differs from the stored flag by centimetres to decimetres, and it waves only once raised.
#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_fittings_flag_waves() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let options = UnitOptions {
            date: Some(DATES[1]),
            geometry_only: true,
            ..UnitOptions::default()
        };
        let mut frames = std::collections::BTreeSet::new();
        let mut boats = 0;
        for path in playable_boats(vfs) {
            let model = load_unit(vfs, &mut cache, &path, &options).expect("model");
            let rigs = fitting_rigs(vfs, &mut cache, &model);
            let Some(flag) = rigs.iter().find(|r| r.part == FittingPart::Flag) else {
                continue;
            };
            assert_eq!(flag.waves.len(), 1, "{set} {path}: one waving flag mesh");
            let wave = &flag.waves[0];
            let morph = &wave.morph;
            frames.insert((morph.data.stored_frames, morph.frame_count()));
            assert!(morph.duration() > 1.0, "{set} {path}");
            let (rest, _) = morph.sample(morph.rest());
            let (posed, normals) = morph.sample(morph.looped(1.3));
            let moved = rest
                .iter()
                .zip(&posed)
                .map(|(a, b)| a.distance(*b))
                .fold(0.0, f32::max);
            assert!(
                (0.02..2.0).contains(&moved),
                "{set} {path}: the waving flag moves {moved} m"
            );
            assert!(normals.iter().all(|n| (n.length() - 1.0).abs() < 1e-3));
            let opensh_core::bounds::Aabb { min: lo, max: hi } = morph.bounds();
            assert!((hi - lo).max_element() < 3.0, "{set} {path}: flag-sized");
            assert_eq!(
                wave.morph.remap.len(),
                model.morphs[wave.part].mesh.positions.len()
            );
            assert!(flag.wave_time(false, 100.0).is_none());
            assert!(flag.wave_time(true, 0.0).is_none());
            assert!(flag.wave_time(true, flag.up_seconds() + 1.0).is_some());
            boats += 1;
        }
        println!("{set}: {boats} boats with a waving flag, frame counts {frames:?}");
        match set {
            "stock" => assert_eq!(boats, 0),
            // (stored, kept at most 30 a second): OAE 16 a second, GWX 50 a second.
            "oae" => assert!(
                boats > 0 && frames.iter().eq([(100, 100)].iter()),
                "{frames:?}"
            ),
            _ => assert!(
                boats > 0 && frames.iter().eq([(419, 210)].iter()),
                "{frames:?}"
            ),
        }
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
            // It waves by its own morph track (the game plays it in a loop).
            let own = model
                .morphs
                .iter()
                .find_map(|m| m.own.clone())
                .unwrap_or_else(|| panic!("{name}: no own morph"));
            assert!(own.duration() > 0.5, "{name}: {} s", own.duration());
            let (a, _) = own.sample(own.looped(0.0));
            let (b, _) = own.sample(own.looped(own.duration() * 0.5));
            assert!(
                a.iter().zip(&b).any(|(p, q)| p.distance(*q) > 0.005),
                "{name}: the pennant does not move"
            );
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

/// The towers' own gun crews (`opensh_assets::tower_crew`): every tower figure
/// `P_<gun>_CT<n>` of the packs' boats (the AI boats' loadouts "Crew on Deck", "Uflak", …
/// link those towers) plays its gun's crew clip from the crew library, a lay clip whose
/// frames fit the figure (the clip's frame at the gun's rest elevation lies near the
/// figure's stored shape) and move with the elevation when the boat's gun names the clip;
/// stock has none.
#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_fittings_tower_crews() {
    let results = par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut figures = 0;
        let mut boats = Vec::new();
        let models: Vec<String> = vfs
            .files_in("data/Submarine")
            .into_iter()
            .filter(|e| {
                let parts: Vec<&str> = e.path.split('/').collect();
                e.extension() == "dat"
                    && parts.len() == 4
                    && parts[3].to_lowercase() == format!("{}.dat", parts[2].to_lowercase())
            })
            .map(|e| e.path.clone())
            .collect();
        for path in models {
            let folder = path.split('/').nth(2).unwrap_or_default().to_string();
            let eqp = format!(
                "{}.eqp",
                path.rsplit_once('.').map_or(path.as_str(), |(s, _)| s)
            );
            let mut loadouts: Vec<Option<String>> = vec![None];
            if let Ok(b) = vfs.read(&eqp) {
                for sec in Ini::parse(&b, Comments::Inline).sections {
                    if let Some(l) = sec.get("Loadout").map(|l| l.trim().to_string())
                        && !loadouts.contains(&Some(l.clone()))
                    {
                        loadouts.push(Some(l));
                    }
                }
            }
            for loadout in loadouts {
                let options = UnitOptions {
                    date: Some(DATES[0]),
                    geometry_only: true,
                    loadout: loadout.clone(),
                    ..UnitOptions::default()
                };
                let Ok(model) = load_unit(vfs, &mut cache, &path, &options) else {
                    continue;
                };
                let named = model
                    .morphs
                    .iter()
                    .filter(|m| {
                        opensh_assets::tower_crew::gun_of(&model.nodes[m.node].name).is_some()
                    })
                    .count();
                let crews = opensh_assets::tower_crew::tower_crews(vfs, &mut cache, &model);
                let at = format!("{set} {folder} {loadout:?}");
                assert_eq!(crews.len(), named, "{at}: every figure plays");
                let off = |a: &[glam::Vec3], b: &[glam::Vec3]| {
                    a.iter()
                        .zip(b)
                        .map(|(p, q)| p.distance(*q))
                        .fold(0.0f32, f32::max)
                };
                for c in &crews {
                    let name = &model.nodes[model.morphs[c.part].node].name;
                    let m = &c.morph;
                    assert!(m.duration() > 1.0, "{at} {name}");
                    let (rest, _) = m.sample(m.rest());
                    let (zero, _) = m.sample(m.pose_at(c.time_at(0.0)));
                    let (high, _) = m.sample(m.pose_at(m.duration() * 0.8));
                    let d = off(&rest, &zero);
                    assert!(d < 0.5, "{at} {name}: {d} m off its stored shape");
                    assert!(
                        off(&zero, &high) > 0.02,
                        "{at} {name}: the clip does not move"
                    );
                }
                if !crews.is_empty() {
                    let driven = crews.iter().filter(|c| c.driver.is_some()).count();
                    boats.push(format!(
                        "{folder} {loadout:?}: {} ({driven} driven)",
                        crews.len()
                    ));
                }
                figures += crews.len();
            }
        }
        if set == "stock" {
            assert_eq!(figures, 0, "{set}");
        } else {
            assert!(figures > 0, "{set}: no tower gun crews");
        }
        (set, figures, boats)
    });
    for (set, n, boats) in results {
        println!("{set}: {n} tower gun crew figures {boats:?}");
    }
}

/// The state-graph nodes of `model` that are no crew station, crew figure, fitting or prop
/// of `props` (graph names): what no runner plays.
fn unrun(vfs: &Vfs, cache: &mut AssetCache, model: &Model, props: &[PropRig]) -> Vec<String> {
    model
        .graphs
        .iter()
        .filter(|(node, name)| {
            let station = model.crew_sockets.iter().any(|s| s.node == *node);
            let figure = name
                .to_ascii_lowercase()
                .starts_with(opensh_assets::deck_crew::DECK_FIGURE_GRAPH_PREFIX)
                || cache.state_graph(vfs, name).is_some_and(|g| {
                    g.clips().iter().any(|c| {
                        cache
                            .anm_clip(vfs, c)
                            .is_some_and(|clip| !clip.morphs.is_empty())
                    })
                });
            !station
                && !figure
                && FittingPart::of_graph(name).is_none()
                && !props.iter().any(|p| p.node == *node)
        })
        .map(|(_, name)| name.clone())
        .collect()
}

/// The props (`opensh_assets::fittings::PropRig`): in every room and on every playable
/// boat each state-graph node that is no crew station, crew figure or fitting has a runner
/// with its clips bound, or names no clip that moves a node below it (listed). The packs'
/// command rooms carry the telegraph handles with all nine handle clips, moving no dial
/// (`EOT_5` .. `EOT_1` ahead, `EOT_B1` .. `EOT_B4` astern), the gramophone
/// (`rotate_record`) and the sound man's periscope well (`Peri_Up`, `Peri_Down`); OAE's
/// the trim handle (`TRG_Up`, `TRG_Dn`). Stock's rooms have none, and the fittings stay as they are (the hatches are
/// fittings, not props).
#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_fittings_props() {
    let results = par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        // Graph name (lower case) -> clip names bound (lower case).
        let mut found: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
            Default::default();
        let mut lines = Vec::new();
        let mut room_unrun = Vec::new();
        for boat in interior::boat_types(vfs) {
            for room in interior::rooms_of(vfs, &boat) {
                let Ok(inside) = Interior::load(vfs, &mut cache, &boat, room) else {
                    continue;
                };
                for p in &inside.props {
                    assert!(
                        inside.fittings.iter().all(|f| f.node != p.node),
                        "{set} {boat} {room:?}: {} is a fitting and a prop",
                        p.graph_name()
                    );
                    // The props' clips move nodes of their own: no dial's (the
                    // telegraphs' pointers are dials set from the boat's state).
                    for n in p.nodes() {
                        assert!(
                            inside.dials.iter().all(|d| d.node != n),
                            "{set} {boat} {room:?}: {} moves dial {}",
                            p.graph_name(),
                            inside.model.nodes[n].name
                        );
                    }
                    assert!(!p.nodes().is_empty());
                    found
                        .entry(p.graph_name().to_ascii_lowercase())
                        .or_default()
                        .extend(p.clip_names().map(str::to_ascii_lowercase));
                }
                let left = unrun(vfs, &mut cache, &inside.model, &inside.props);
                if !inside.props.is_empty() || !left.is_empty() {
                    lines.push(format!(
                        "{boat} {room:?}: props {:?}; not run {left:?}",
                        inside
                            .props
                            .iter()
                            .map(|p| format!(
                                "{} [{}]",
                                p.graph_name(),
                                p.clip_names().collect::<Vec<_>>().join(" ")
                            ))
                            .collect::<Vec<_>>()
                    ));
                }
                room_unrun.extend(left.into_iter().map(|g| format!("{boat} {room:?} {g}")));
            }
        }
        let mut boats = Vec::new();
        for path in playable_boats(vfs) {
            let folder = path.split('/').nth(2).unwrap_or_default().to_string();
            let options = UnitOptions {
                date: Some(DATES[1]),
                geometry_only: true,
                ..UnitOptions::default()
            };
            let model = load_unit(vfs, &mut cache, &path, &options).expect("model");
            let props = prop_rigs(vfs, &mut cache, &model);
            let left = unrun(vfs, &mut cache, &model, &props);
            boats.push(format!(
                "{folder}: props {:?}; not run {left:?}",
                props.iter().map(PropRig::graph_name).collect::<Vec<_>>()
            ));
        }
        for l in lines.iter().chain(&boats) {
            println!("{set} {l}");
        }
        let has = |graph: &str, clips: &[&str]| {
            found.get(graph).is_some_and(|bound| {
                clips
                    .iter()
                    .all(|c| bound.contains(&c.to_ascii_lowercase()))
            })
        };
        match set {
            "stock" => assert!(found.is_empty(), "{set}: {found:?}"),
            _ => {
                let eot = [
                    "EOT_5", "EOT_4", "EOT_3", "EOT_2", "EOT_1", "EOT_B1", "EOT_B2", "EOT_B3",
                    "EOT_B4",
                ];
                assert!(has("dd_eot", &eot), "{set}: telegraph handles {found:?}");
                assert!(
                    has("dd_gramm", &["rotate_record"]),
                    "{set}: gramophone {found:?}"
                );
                assert!(
                    has("dd_periscope", &["Peri_Up", "Peri_Down"]),
                    "{set}: periscope well {found:?}"
                );
                if set == "oae" {
                    assert!(
                        has("ucs_trg", &["TRG_Up", "TRG_Dn"]),
                        "{set}: trim handle {found:?}"
                    );
                }
                assert!(!found.contains_key("dd_hatch"), "the hatches are fittings");
            }
        }
        assert!(room_unrun.is_empty(), "{set}: not run {room_unrun:?}");
        (set, found.keys().cloned().collect::<Vec<_>>())
    });
    for (set, graphs) in results {
        println!("{set}: prop graphs {graphs:?}");
    }
}
