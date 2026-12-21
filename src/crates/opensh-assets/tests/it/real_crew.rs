//! Real-data tests for crew figures (`instructions/testing.md`, group `real_crew`;
//! `notes/content/presentation/interior-and-crew.md`, "Crew stations"; `documentation/rendering/animation.md`,
//! "Crew figures"): every roster's men assemble, every crew socket of the rooms and the
//! playable boats maps to a station whose clips exist, the body morphs decode into
//! plausible bodies, the state graphs decode and drive the figures, the face morphs and
//! lip-sync tables load.
//! Run: `cargo test -p opensh-assets --release --test real_crew -- --ignored --nocapture`
//! with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set (relative to `src/`).

use std::collections::BTreeMap;

use opensh_assets::crew::{
    self, AttackOutcome, BoatState, CrewCues, CrewKit, CrewOrder, FaceState, Gear, MouthPose,
    Station, face, lips,
};
use opensh_assets::interior::{self, Interior};
use opensh_assets::{AssetCache, Model, Pose, UnitOptions, load_unit};
use opensh_formats::ini::{Comments, Ini};
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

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

/// Every roster's men assemble into figures with a body, a head and the gear asked for;
/// the skins resolve.
#[test]
#[ignore]
fn real_crew_rosters_assemble() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut kit = CrewKit::new();
        let parts = kit.parts(vfs).clone();
        println!(
            "{set}: bodies {}, heads {}/{}, helmets {:?}, headset {}",
            parts.bodies.len(),
            parts.heads[0].len(),
            parts.heads[1].len(),
            parts
                .helmets
                .iter()
                .map(Option::is_some)
                .collect::<Vec<_>>(),
            parts.headset.is_some()
        );
        let mut men = 0;
        let mut looks = std::collections::BTreeSet::new();
        for label in ["II", "VII", "IX", "XXI"] {
            for tier in 1..=3 {
                let roster = crew::read_roster(vfs, &crew::roster_path(label, tier));
                assert!(!roster.is_empty(), "{set}: {label} {tier} has no crew");
                men += roster.len();
                looks.extend(roster.iter().map(|m| m.look));
            }
        }
        for look in &looks {
            let f = kit
                .figure(vfs, &mut cache, *look, Gear::default())
                .unwrap_or_else(|e| panic!("{set}: {look:?}: {e}"));
            let m = &f.model;
            assert!(f.body.is_some(), "{set}: {look:?} has no body");
            for part in [f.body, f.head].into_iter().flatten() {
                assert!(
                    m.parts[part]
                        .mesh
                        .submeshes
                        .iter()
                        .any(|s| f.normal_maps[s.material].is_some()),
                    "{set}: {look:?} has no relief on part {part}"
                );
            }
            assert!(
                m.parts.len() >= 2 + usize::from(look.helmet),
                "{set}: {look:?}: {} parts",
                m.parts.len()
            );
            for p in &m.parts {
                for s in &p.mesh.submeshes {
                    let mat = &m.materials[s.material];
                    assert!(
                        mat.base_texture.is_some(),
                        "{set}: {look:?}: {} material {} untextured",
                        p.name,
                        mat.name
                    );
                    assert!(mat.light_map.is_none());
                }
            }
            assert!(
                parts.skin(vfs, look).is_some(),
                "{set}: no skin for {look:?}"
            );
        }
        // Gear: headset and binoculars mount.
        let look = *looks.iter().next().unwrap();
        let bare = kit.figure(vfs, &mut cache, look, Gear::default()).unwrap();
        let binoculars = kit
            .figure(
                vfs,
                &mut cache,
                look,
                Gear {
                    headset: false,
                    binoculars: true,
                    hanging_binoculars: true,
                },
            )
            .unwrap();
        assert!(
            // OAE has the held binoculars only, no hanging pair.
            binoculars.model.parts.len() > bare.model.parts.len(),
            "{set}: binoculars do not mount"
        );
        // The headset replaces the cap (part counts differ between the sets).
        let headset = kit
            .figure(
                vfs,
                &mut cache,
                look,
                Gear {
                    headset: true,
                    ..Gear::default()
                },
            )
            .unwrap();
        let names = |m: &opensh_assets::FigureModel| {
            m.model
                .parts
                .iter()
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
        };
        assert_ne!(
            names(&headset),
            names(&bare),
            "{set}: headset does not mount"
        );
        println!(
            "{set}: {men} men in 12 rosters, {} distinct looks assemble; kit {:.1} MB meshes",
            looks.len(),
            kit.bytes() as f64 / 1e6
        );
    });
}

/// Every submesh of every part names a material of the model (the importer indexes it).
fn assert_materials(set: &str, what: &str, m: &Model) {
    for p in &m.parts {
        for s in &p.mesh.submeshes {
            assert!(
                s.material < m.materials.len(),
                "{set} {what}: part {} submesh material {} of {}",
                p.name,
                s.material,
                m.materials.len()
            );
        }
    }
}

/// Socket table of a model: name, station, graph or clip, idle clips; checks that each
/// socket's clips exist and drive the figure.
fn check_sockets(
    set: &str,
    what: &str,
    vfs: &Vfs,
    cache: &mut AssetCache,
    kit: &mut CrewKit,
    model: &Model,
    counts: &mut BTreeMap<String, usize>,
) {
    assert_materials(set, what, model);
    let pose = Pose::new(model);
    for (i, s) in model.crew_sockets.iter().enumerate() {
        *counts.entry(format!("{:?}", s.station)).or_default() += 1;
        let names: Vec<String> = match (&s.clip, &s.graph) {
            (Some((c, _)), _) => vec![c.clone()],
            (None, Some(g)) => {
                let graph = kit
                    .graph(vfs, cache, g)
                    .unwrap_or_else(|| panic!("{set} {what}: graph {g} missing"));
                assert!(
                    graph.states.len() >= 2 && !graph.idle_clips().is_empty(),
                    "{set} {what}: graph {g} has {} states",
                    graph.states.len()
                );
                *counts.entry("graph states".into()).or_default() += graph.states.len();
                graph.reachable_clips()
            }
            _ => vec![],
        };
        let at = pose.world()[s.node].w_axis.truncate();
        println!(
            "  {set} {what}: {} {:?}{} graph {:?} clip {:?} clips {:?} at {:.2?}",
            s.name,
            s.station,
            if s.alternate { " (alt)" } else { "" },
            s.graph,
            s.clip.as_ref().map(|c| &c.0),
            names,
            at
        );
        // The bridge's storm set takes its post's man (`crew::assign`) and stands only in a
        // storm (`CrewSet::set_storm`): not placed alone here.
        if s.alternate {
            continue;
        }
        assert!(!names.is_empty(), "{set} {what}: {} has no clip", s.name);
        let look = crew::CrewLook::default_for(s.station.officer(), i as u32);
        let f = kit
            .place(vfs, cache, s, i, look)
            .unwrap_or_else(|e| panic!("{set} {what}: {}: {e}", s.name));
        assert_materials(set, &format!("{what} {}", s.name), &f.figure.model);
        // A graph may name a clip the data lacks (stock `CH_s1_id_c3`); the others play.
        assert!(
            !f.clips.is_empty(),
            "{set} {what}: {}: clips {names:?} missing",
            s.name
        );
        if f.clips.len() < names.len() {
            *counts.entry("missing clips".into()).or_default() += names.len() - f.clips.len();
        }
        for (k, (c, b)) in f.clips.iter().enumerate() {
            *counts.entry("figure clips".into()).or_default() += 1;
            // The walking clip is a body morph only (the head keeps its stored place).
            assert!(
                f.stride.clip == Some(k) || b.bound_count() >= 2,
                "{set} {what}: {} clip {} binds {} nodes",
                s.name,
                c.clip.name,
                b.bound_count()
            );
            assert!(
                !c.bodies.is_empty(),
                "{set}: clip {} has no body morph",
                c.clip.name
            );
        }
    }
}

/// Every crew socket of the rooms and of the playable boats (1941 equipment) maps to a
/// station whose idle or driver clips exist, bind to the figure and carry a body morph.
#[test]
#[ignore]
fn real_crew_sockets_have_clips() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut kit = CrewKit::new();
        let mut counts = BTreeMap::new();
        for boat in interior::boat_types(vfs) {
            for room in interior::rooms_of(vfs, &boat) {
                let r = Interior::load(vfs, &mut cache, &boat, room).expect("room loads");
                let what = format!("type {boat} {room:?}");
                check_sockets(set, &what, vfs, &mut cache, &mut kit, &r.model, &mut counts);
                // The camera files' hide lists name crew sockets.
                for (node, cams) in &r.hidden {
                    let s = r.model.crew_sockets.iter().find(|s| s.node == *node);
                    println!(
                        "  {what}: hides {} in cameras {cams:?}",
                        s.map_or(r.model.nodes[*node].name.as_str(), |s| s.name.as_str())
                    );
                }
            }
        }
        let options = UnitOptions {
            date: Some(19410601),
            ..UnitOptions::default()
        };
        for path in playable_boats(vfs) {
            let m = load_unit(vfs, &mut cache, &path, &options).expect("boat loads");
            check_sockets(set, &path, vfs, &mut cache, &mut kit, &m, &mut counts);
        }
        println!(
            "{set}: sockets by station {counts:?}; baked clips and meshes {:.1} MB",
            kit.bytes() as f64 / 1e6
        );
        for st in [
            Station::Chief,
            Station::Lookout,
            Station::WatchOfficer,
            Station::DeckGun,
        ] {
            assert!(counts.contains_key(&format!("{st:?}")), "{set}: no {st:?}");
        }
    });
}

/// Every clip the rooms' and the playable boats' crews can reach shows its body morph as
/// stored: baked at the morph's key times and blended between them, no vertex is 5 mm or
/// more off the morph sampled itself, every 0.01 s of every clip, however long. Prints the
/// baked bodies' memory and what 12 frames a second capped at 64 a clip would hold.
#[test]
#[ignore]
fn real_crew_bake_follows_the_morphs() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut kit = CrewKit::new();
        let mut hosts: Vec<(String, Model)> = Vec::new();
        for boat in interior::boat_types(vfs) {
            for room in interior::rooms_of(vfs, &boat) {
                let r = Interior::load(vfs, &mut cache, &boat, room).expect("room loads");
                hosts.push((format!("type {boat} {room:?}"), r.model));
            }
        }
        let options = UnitOptions {
            date: Some(19410601),
            ..UnitOptions::default()
        };
        for path in playable_boats(vfs) {
            let m = load_unit(vfs, &mut cache, &path, &options).expect("boat loads");
            hosts.push((path, m));
        }
        let mut clips: BTreeMap<String, std::sync::Arc<crew::BakedClip>> = BTreeMap::new();
        for (_, model) in &hosts {
            let crew = kit.crew_for(vfs, &mut cache, model, &[], |_| true);
            // The walking clip's upper body is grafted on (`walk::graft`): not the morph.
            for f in &crew.figures {
                for (k, (c, _)) in f.clips.iter().enumerate() {
                    if f.stride.clip != Some(k) {
                        clips
                            .entry(c.clip.name.to_ascii_lowercase())
                            .or_insert_with(|| c.clone());
                    }
                }
            }
        }
        let (mut worst, mut worst_clip) = (0.0f32, String::new());
        let (mut baked, mut capped, mut checked) = (0usize, 0usize, 0usize);
        for c in clips.values() {
            let (Some(rest), Some(morph)) = (c.rest.as_ref(), c.clip.morphs.first()) else {
                continue;
            };
            let m = face::clip_morph(vfs, &mut cache, &c.clip, &morph.node, &rest.raw.positions)
                .unwrap_or_else(|| panic!("{set}: {} has no morph", c.clip.name));
            let d = c.duration();
            for k in 0..=(d * 100.0).ceil() as usize {
                let t = (k as f64 / 100.0).min(d);
                let got = c.stored_at(t).expect("a body");
                for (a, b) in m.sample(t).into_iter().zip(got) {
                    let e = opensh_assets::frame::point(a).distance(b);
                    if e > worst {
                        worst = e;
                        worst_clip = format!("{} at {t:.2} s", c.clip.name);
                    }
                }
            }
            baked += c.bytes();
            let even = ((d * 12.0).ceil() as usize + 1).clamp(2, 64);
            capped += even * rest.count() * 6;
            checked += 1;
        }
        println!(
            "{set}: {checked} clips, worst {:.2} mm ({worst_clip}); bodies {:.1} MB at key \
             times, {:.1} MB at 12/s capped at 64; kit {:.1} MB",
            worst * 1000.0,
            baked as f64 / 1e6,
            capped as f64 / 1e6,
            kit.bytes() as f64 / 1e6
        );
        assert!(checked > 50, "{set}: only {checked} clips with a body");
        assert!(
            worst < 0.005,
            "{set}: {worst_clip} is {worst} m off its morph"
        );
    });
}

/// The decoded body morphs keep the body's shape: edge lengths of the mesh change by about
/// a tenth on average between rest and a pose (a wrong vertex order changes them many
/// times over), and the posed body is about a man's height.
#[test]
#[ignore]
fn real_crew_body_morphs_decode() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut kit = CrewKit::new();
        let mut checked = 0;
        for name in [
            "HA_idle1_s",
            "NA_idle1",
            "PosW_idle1",
            "UO_cs_bin180",
            "POS_88_vert",
        ] {
            let Some(c) = kit.clip(vfs, &mut cache, name) else {
                panic!("{set}: no clip {name}");
            };
            let rest = c.rest.as_ref().expect("clip has a body");
            for i in 0..c.bodies.len() {
                let body = c.body(i).expect("pose fits the body");
                assert_eq!(body.positions.len(), rest.mesh.positions.len());
                assert!(body.positions.iter().all(|p| p.is_finite()));
                let opensh_core::bounds::Aabb { min: lo, max: hi } = body.bounds;
                let size = hi - lo;
                assert!(
                    size.max_element() > 0.9 && size.max_element() < 2.2,
                    "{set} {name} frame {i}: size {size:?}"
                );
            }
            // Edges against the T-posed rest mesh of the body file.
            let scene = cache
                .scene(vfs, &kit.parts(vfs).bodies[0].clone())
                .expect("body");
            let mesh = scene.meshes.first().expect("body mesh");
            let posed = c.body(c.bodies.len() / 2).expect("pose");
            let rest = opensh_assets::model::build_mesh(mesh, &[0, 1, 2], 3, None);
            let mut err = 0.0;
            let mut n = 0;
            for t in rest.indices.chunks(3) {
                for k in 0..3 {
                    let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize);
                    let r = rest.positions[a].distance(rest.positions[b]);
                    if r > 1e-4 {
                        err += ((posed.positions[a].distance(posed.positions[b]) - r) / r).abs();
                        n += 1;
                    }
                }
            }
            let mean = err / n as f32;
            println!(
                "{set}: {name}: {} baked frames over {:.2} s, mean edge change {mean:.3}, size {:.2?}",
                c.bodies.len(),
                c.duration(),
                posed.bounds.max - posed.bounds.min
            );
            assert!(mean < 0.25, "{set} {name}: edges change by {mean}");
            checked += 1;
        }
        assert_eq!(checked, 5);
    });
}

/// The heads follow the morphed bodies: in every interior station of every command room,
/// over the idle loop, the head sits on the body's highest vertices (within 0.25 m; with the
/// T-pose socket instead of the clip's, a planesman's head floats 0.45 m above his neck).
#[test]
#[ignore]
fn real_crew_heads_follow_bodies() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut kit = CrewKit::new();
        let mut checked = 0;
        for boat in interior::boat_types(vfs) {
            let Ok(room) = Interior::load(vfs, &mut cache, &boat, interior::Room::Command) else {
                continue;
            };
            let mut crew =
                kit.crew_for(vfs, &mut cache, &room.model, &[], |s| s.station.interior());
            for t in [0.0, 0.9, 1.9] {
                crew.update(t, &CrewCues::default(), |_| None);
                for f in &crew.figures {
                    let (Some(body), Some(mesh)) = (f.figure.body, f.body_mesh()) else {
                        continue;
                    };
                    let parts: Vec<_> = f.part_transforms().collect();
                    // Up is −Z in socket space (the figure's root turns it upright).
                    let top = mesh
                        .positions
                        .iter()
                        .map(|p| parts[body].transform_point3(*p))
                        .min_by(|a, b| a.z.total_cmp(&b.z))
                        .unwrap();
                    let head = parts[f.figure.head.unwrap_or(body + 1)].w_axis.truncate();
                    let gap = head.distance(top);
                    assert!(
                        gap < 0.25,
                        "{set}: type {boat} {:?} at {t} s: head {gap:.2} m from the neck",
                        f.station
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > 0, "{set}: no figure checked");
        println!("{set}: {checked} figure poses have their heads on their necks");
    });
}

/// The command-room crews react: an alarm (the boat hunted), a depth-charge shake and an
/// order each start clips other than the calm idle loop, with a cross-fade; the clips have
/// bodies all the way.
#[test]
#[ignore]
fn real_crew_graphs_react() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut kit = CrewKit::new();
        let mut reacted = BTreeMap::<&str, usize>::new();
        let mut figures = 0;
        for boat in interior::boat_types(vfs) {
            let Ok(room) = Interior::load(vfs, &mut cache, &boat, interior::Room::Command) else {
                continue;
            };
            let mut crew =
                kit.crew_for(vfs, &mut cache, &room.model, &[], |s| s.station.interior());
            figures += crew.figures.len();
            let calm = CrewCues::default();
            let mut t = 0.0;
            let mut step = |crew: &mut crew::CrewSet, cues: &CrewCues, secs: f64| {
                let end = t + secs;
                while t < end {
                    t += 1.0 / 30.0;
                    crew.update(t, cues, |_| None);
                }
            };
            step(&mut crew, &calm, 5.0);
            let idle: Vec<Option<String>> = crew
                .figures
                .iter()
                .map(|f| f.playing().map(str::to_string))
                .collect();
            let cases = [
                (
                    "alarm",
                    CrewCues {
                        state: BoatState::Prey,
                        ..CrewCues::default()
                    },
                ),
                (
                    "shake",
                    CrewCues {
                        state: BoatState::ReadyForShake,
                        shock: Some(60.0),
                        ..CrewCues::default()
                    },
                ),
                (
                    "order",
                    CrewCues {
                        orders: vec![CrewOrder {
                            name: "Set_rudder".into(),
                            group: "AnyManeuver",
                            value: Some(15.0),
                        }],
                        ..CrewCues::default()
                    },
                ),
                (
                    "surface shake",
                    CrewCues {
                        state: BoatState::ReadyForShakeSurface,
                        shock: Some(60.0),
                        ..CrewCues::default()
                    },
                ),
                (
                    "hit",
                    CrewCues {
                        outcome: Some(AttackOutcome::Success),
                        ..CrewCues::default()
                    },
                ),
                (
                    "miss",
                    CrewCues {
                        outcome: Some(AttackOutcome::Failed),
                        ..CrewCues::default()
                    },
                ),
            ];
            for (name, cues) in &cases {
                let mut changed = false;
                for k in 0..90 {
                    // Events are one update long; states hold.
                    let event = !cues.orders.is_empty() || cues.outcome.is_some();
                    let c = if k == 0 || !event {
                        cues.clone()
                    } else {
                        CrewCues {
                            orders: vec![],
                            shock: None,
                            outcome: None,
                            ..cues.clone()
                        }
                    };
                    step(&mut crew, &c, 1.0 / 30.0);
                    for (f, before) in crew.figures.iter().zip(&idle) {
                        if f.playing().map(str::to_string) != *before {
                            changed = true;
                        }
                        if f.figure.body.is_some() && !f.clips.is_empty() {
                            assert!(
                                f.body_mesh().is_some(),
                                "{set}: {:?} has no body",
                                f.station
                            );
                        }
                    }
                }
                if changed {
                    *reacted.entry(name).or_default() += 1;
                }
                step(&mut crew, &calm, 10.0);
            }
        }
        println!(
            "{set}: {figures} command-room figures; boat types reacting {reacted:?}; kit {:.1} MB in {} clips",
            kit.bytes() as f64 / 1e6,
            kit.clip_count()
        );
        for name in ["alarm", "shake", "surface shake", "hit", "miss"] {
            assert!(reacted.contains_key(name), "{set}: nobody reacts to {name}");
        }
    });
}

/// Every head's face decodes: four expressions and four speech sets whose frames move the
/// face a little (millimetres to centimetres), blinking closes the eyes, a mouth shape
/// opens the mouth; the lip-sync tables of every voice load with plausible keys.
#[test]
#[ignore]
fn real_crew_faces_and_lips() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut kit = CrewKit::new();
        let parts = kit.parts(vfs).clone();
        let mut faces = face::FaceKit::default();
        let mut heads = 0;
        for head in parts.heads.iter().flatten() {
            let Some(rig) = faces.rig(vfs, &mut cache, head) else {
                panic!("{set}: {head}: no face rig");
            };
            assert_eq!(rig.counts(), (4, 4), "{set}: {head}");
            let rest = rig.rest().to_vec();
            let moved = |state: &FaceState| {
                rig.positions(state)
                    .iter()
                    .zip(&rest)
                    .map(|(a, b)| {
                        let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
                        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
                    })
                    .fold(0.0f32, f32::max)
            };
            let calm = FaceState {
                expression: "expressionnormal".into(),
                lips: "speechnormal".into(),
                closed: 0.0,
                mouth: MouthPose::REST,
            };
            assert!(moved(&calm) < 1e-4, "{set}: {head}: rest moves");
            let blink = moved(&FaceState {
                closed: 1.0,
                ..calm.clone()
            });
            let open = moved(&FaceState {
                mouth: MouthPose::from_level(1.0),
                ..calm.clone()
            });
            assert!(
                (0.0003..0.05).contains(&blink) && (0.002..0.08).contains(&open),
                "{set}: {head}: blink {blink} m, mouth {open} m"
            );
            // Low morale and fatigue show: the scared face, the hanging lids.
            let scared = moved(&FaceState {
                expression: face::mood_expression("expressionnormal", Some(0.1)).to_string(),
                ..calm.clone()
            });
            let tired = moved(&FaceState {
                closed: face::tired_lids(1.0),
                ..calm.clone()
            });
            assert!(
                scared > 1e-4 && tired > 1e-4 && tired < blink,
                "{set}: {head}: scared {scared} m, tired lids {tired} m"
            );
            heads += 1;
        }
        let mut tables = 0;
        let mut phrases = 0;
        for speech in ["Speech_En", "Speech"] {
            let Some(folder) = lips::lips_folder(vfs, speech) else {
                continue;
            };
            for voice in 1..=6 {
                let t = lips::LipTable::load(vfs, &lips::table_path(&folder, voice));
                if t.is_empty() {
                    continue;
                }
                tables += 1;
                phrases += t.len();
            }
        }
        assert!(tables >= 6, "{set}: {tables} lip-sync tables");
        // The voice lines the reports gained (equipment, rough sea) have lip-sync keys (the
        // weapons officer's flooding line has none in the tables: its loudness moves the
        // mouth).
        let folder = lips::lips_folder(vfs, "Speech_En")
            .or_else(|| lips::lips_folder(vfs, "Speech"))
            .expect("lip-sync folder");
        let table = lips::LipTable::load(vfs, &lips::table_path(&folder, 1));
        for stem in [
            "Hydrophones_destroyed",
            "Diesel_engines_ready",
            "Cannot_man_the_deck_gun_Sea_is_too_rough_sir",
        ] {
            assert!(
                table.iter().any(|(name, keys)| name
                    .to_ascii_lowercase()
                    .ends_with(&stem.to_ascii_lowercase())
                    && !keys.is_empty()),
                "{set}: no lip-sync keys for {stem}"
            );
        }
        println!(
            "{set}: {heads} faces decode ({:.1} MB); {tables} lip-sync tables with {phrases} phrases",
            faces.bytes() as f64 / 1e6
        );
    });
}

/// The walking clip ([`crew::WALK_CLIP`], the deck-gun crew's `POS_88_mers1`, with the
/// upper body of [`crew::WALK_UPPER_CLIP`]) is there in every set, carries a body morph and
/// walks in place (its centre stays within 0.1 m: the host moves the man); its arms hang
/// (under 0.8 m across, the clip's own T-pose arms 1.79 m) and the waist holds together (no
/// edge stretched 2.5 times its rest length, nor more than in the two clips); every command-room man walking has his head
/// on his neck (the clip has no node tracks: the head keeps its stored place on the
/// standing body).
#[test]
#[ignore]
fn real_crew_walking_clip() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut kit = CrewKit::new();
        let c = kit
            .walk_clip(vfs, &mut cache)
            .unwrap_or_else(|| panic!("{set}: no walking clip"));
        assert!(!c.bodies.is_empty(), "{set}: walking clip without a body");
        let rest = c.rest.as_ref().expect("rest body");
        let rest_pos: Vec<glam::Vec3> = rest
            .raw
            .positions
            .iter()
            .map(|p| opensh_assets::frame::point(*p))
            .collect();
        let rest_mesh = rest.mesh_for(&rest_pos).expect("rest mesh");
        // The most an edge stretches from its rest length over a clip's frames (the
        // arms coming down stretch the armpits in the data's own poses too).
        let stretch = |c: &opensh_assets::crew::BakedClip,
                       frames: &mut dyn Iterator<Item = usize>| {
            let mut worst = 0.0f32;
            for i in frames {
                let m = c.body(i).expect("pose");
                for t in m.indices.chunks(3) {
                    for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                        let (a, b) = (a as usize, b as usize);
                        let r = rest_mesh.positions[a].distance(rest_mesh.positions[b]);
                        if r > 1e-3 {
                            worst = worst.max(m.positions[a].distance(m.positions[b]) / r);
                        }
                    }
                }
            }
            worst
        };
        for i in 0..c.bodies.len() {
            let m = c.body(i).expect("pose");
            let across = m.bounds.max.z - m.bounds.min.z;
            assert!(
                across < 0.8,
                "{set}: walking frame {i} {across:.2} m across"
            );
        }
        let worst = stretch(&c, &mut (0..c.bodies.len()));
        let own = kit
            .clip(vfs, &mut cache, crew::WALK_CLIP)
            .map_or(0.0, |w| stretch(&w, &mut (0..w.bodies.len())));
        let standing = kit
            .clip(vfs, &mut cache, crew::WALK_UPPER_CLIP)
            .map_or(0.0, |u| stretch(&u, &mut std::iter::once(0)));
        println!("{set}: stretch walk {own:.2} standing {standing:.2} grafted {worst:.2}");
        assert!(
            worst < 2.5 && worst <= own.max(standing),
            "{set}: a walking edge stretches {worst:.2}x (the clips {own:.2}x, {standing:.2}x)"
        );
        let centres: Vec<_> = (0..c.bodies.len())
            .map(|i| {
                let opensh_core::bounds::Aabb { min: lo, max: hi } =
                    c.body(i).expect("pose").bounds;
                (lo + hi) * 0.5
            })
            .collect();
        let drift = centres
            .iter()
            .map(|p| p.distance(centres[0]))
            .fold(0.0, f32::max);
        println!(
            "{set}: walking clip {:.2} s, {} frames, drift {drift:.2} m, stretch {worst:.2}",
            c.duration(),
            c.bodies.len()
        );
        assert!(drift < 0.1, "{set}: the walking clip moves {drift} m");
        let mut walked = 0;
        for boat in interior::boat_types(vfs) {
            let Ok(room) = Interior::load(vfs, &mut cache, &boat, interior::Room::Command) else {
                continue;
            };
            let mut crew =
                kit.crew_for(vfs, &mut cache, &room.model, &[], |s| s.station.interior());
            crew.update(0.0, &CrewCues::default(), |_| None);
            for f in &mut crew.figures {
                f.walk = crew::Walk::Moving {
                    from: glam::Vec3::ZERO,
                    to: glam::Vec3::X * 5.0,
                    done: 0.0,
                    arrive: true,
                    hand_to: None,
                };
            }
            // Walking is crew life's (the OpenSH+ extra).
            let lively = CrewCues {
                life: true,
                ..CrewCues::default()
            };
            for t in [0.3, 0.6, 1.0, 1.7] {
                crew.update(t, &lively, |_| None);
                for f in &crew.figures {
                    assert_eq!(f.playing(), Some(crew::WALK_CLIP), "{set}: type {boat}");
                    let (Some(body), Some(mesh)) = (f.figure.body, f.body_mesh()) else {
                        continue;
                    };
                    let parts: Vec<_> = f.part_transforms().collect();
                    let top = mesh
                        .positions
                        .iter()
                        .map(|p| parts[body].transform_point3(*p))
                        .min_by(|a, b| a.z.total_cmp(&b.z))
                        .unwrap();
                    let head = parts[f.figure.head.unwrap_or(body + 1)].w_axis.truncate();
                    let gap = head.distance(top);
                    assert!(
                        gap < 0.25,
                        "{set}: type {boat} {:?} walking at {t} s: head {gap:.2} m from the neck",
                        f.station
                    );
                    walked += 1;
                }
            }
        }
        assert!(walked > 0, "{set}: no man walked");
    });
}

/// The bridge's storm watch wears the body its clips were made for: on every playable
/// boat's storm sockets the idle clips move the figure (head, headgear and the binoculars
/// he carries) and its body has the vertices and submeshes
/// the clip poses.
#[test]
#[ignore]
fn real_crew_storm_watch_wears_its_body() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut kit = CrewKit::new();
        let mut men = 0;
        for path in playable_boats(vfs) {
            let m = load_unit(vfs, &mut cache, &path, &UnitOptions::default()).expect("boat loads");
            for (i, s) in m.crew_sockets.iter().enumerate() {
                if !s.alternate || s.graph.is_none() {
                    continue;
                }
                let look = crew::CrewLook::default_for(s.station.officer(), i as u32);
                let what = format!("{set} {path}: {}", s.name);
                let f = kit
                    .place(vfs, &mut cache, s, i, look)
                    .unwrap_or_else(|e| panic!("{what}: {e}"));
                let graph = kit
                    .graph(vfs, &mut cache, s.graph.as_ref().expect("a graph"))
                    .expect("the graph loads");
                let names = graph.idle_clips();
                let idle: Vec<_> = f
                    .clips
                    .iter()
                    .filter(|(c, _)| names.iter().any(|n| c.clip.name.eq_ignore_ascii_case(n)))
                    .collect();
                assert!(!idle.is_empty(), "{what}: no idle clip binds");
                let body = f.figure.body.expect("a body part");
                let stored = f.figure.model.parts[body].mesh.positions.len();
                for (c, b) in idle {
                    let bound = b.targets.iter().flatten().count();
                    assert!(bound >= 3, "{what}: {} moves {bound} nodes", c.clip.name);
                    let rest = c.rest.as_ref().expect("a rest body");
                    assert_eq!(rest.mesh.positions.len(), stored, "{what}: {}", c.clip.name);
                    let split = |m: &opensh_assets::MeshAsset| -> Vec<u32> {
                        m.submeshes.iter().map(|s| s.index_count).collect()
                    };
                    assert_eq!(
                        split(&rest.mesh),
                        split(&f.figure.model.parts[body].mesh),
                        "{what}: the posed body and the model split differently"
                    );
                    assert!(!c.bodies.is_empty(), "{what}: {} is unposed", c.clip.name);
                }
                men += 1;
            }
        }
        assert!(men > 0, "{set}: no storm watch");
        println!("{set}: {men} storm watch places");
    });
}
