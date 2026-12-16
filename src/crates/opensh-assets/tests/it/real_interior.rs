//! Real-data tests for interiors (`instructions/testing.md`, group `real_interior`;
//! `notes/content/presentation/interior-and-crew.md`, `documentation/rendering/interiors.md` "Interiors").
//! Run: `cargo test -p opensh-assets --release --test real_interior -- --ignored --nocapture`
//! with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set (relative to `src/`).

use opensh_formats::controllers::{self, Value};
use opensh_formats::scene::{NodeKind, Scene};
use opensh_testkit::{data_sets, par_sets};
use opensh_vfs::Vfs;

fn show(v: &Value) -> String {
    match v {
        Value::Struct(props) => {
            let inner: Vec<String> = props
                .iter()
                .map(|p| format!("{}={}", p.name, show(&p.value)))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(show).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Rgba(c) => format!("#{:08x}", c.0),
        Value::Id(id) => format!("id:{id:?}"),
        other => format!("{other:?}"),
    }
}

fn dump(vfs: &Vfs, path: &str, classes: &[&str]) {
    let Ok(bytes) = vfs.read(path) else {
        eprintln!("  {path}: missing");
        return;
    };
    let Ok(scene) = Scene::parse(&bytes) else {
        eprintln!("  {path}: unparsable");
        return;
    };
    eprintln!("== {path}");
    let dat = path.rsplit_once('.').map(|(stem, _)| format!("{stem}.dat"));
    let names = dat
        .and_then(|d| vfs.read(&d).ok())
        .and_then(|b| Scene::parse(&b).ok());
    let name_of = |id| {
        scene
            .name(id)
            .or_else(|| names.as_ref().and_then(|n| n.name(id)))
            .unwrap_or("?")
    };
    for n in &scene.nodes {
        if let NodeKind::Light(l) = &n.kind {
            eprintln!(
                "  light {:?} {:?} t={:?} r={:?}",
                scene.name(n.id),
                l,
                n.translation,
                n.rotation
            );
        }
        let name = scene.name(n.id).unwrap_or("");
        let lower = name.to_lowercase();
        if lower.contains("cam") || lower.starts_with("dmy_soclu") {
            eprintln!(
                "  node {name:?} parent {:?} t={:?} r={:?}",
                scene.name(n.parent),
                n.translation,
                n.rotation
            );
        }
    }
    for c in &scene.controllers {
        if !classes.is_empty() && !classes.contains(&c.class.as_str()) {
            continue;
        }
        let target = name_of(c.target);
        let body = controllers::decode(c);
        let text = match body.as_ref().ok().and_then(|b| b.tree()) {
            Some(t) => t
                .properties
                .iter()
                .map(|p| format!("{}={}", p.name, show(&p.value)))
                .collect::<Vec<_>>()
                .join(", "),
            None => "(no tree)".into(),
        };
        eprintln!("  {} -> {target}: {text}", c.class);
        if c.class == "Dial" || c.class == "obj_Pendulum" {
            needle(names.as_ref().unwrap_or(&scene), c.target);
        }
    }
}

/// Local mesh extents and mean face normal of a node (original frame).
fn needle(scene: &Scene, id: opensh_formats::container::ObjectId) {
    let Some(node) = scene.node(id) else { return };
    let Some(mesh) = scene.mesh(node.mesh) else {
        eprintln!(
            "      (no mesh) t={:?} r={:?}",
            node.translation, node.rotation
        );
        return;
    };
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for p in &mesh.positions {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let mut n = [0.0f32; 3];
    for f in &mesh.faces {
        let [a, b, c] = f.positions.map(|i| mesh.positions[i as usize]);
        let u = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let v = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let x = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        for k in 0..3 {
            n[k] += x[k];
        }
    }
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
    eprintln!(
        "      lo={lo:.4?} hi={hi:.4?} n=[{:.2}, {:.2}, {:.2}] t={:.4?} r={:.3?}",
        n[0] / len,
        n[1] / len,
        n[2] / len,
        node.translation,
        node.rotation
    );
}

#[test]
#[ignore]
fn real_interior_survey() {
    for (set, vfs) in data_sets() {
        eprintln!("##### {set}");
        let filter = std::env::var("OPENSH_SURVEY").unwrap_or_default();
        for f in filter.split(',').filter(|s| !s.is_empty()) {
            let (path, classes) = f.split_once(':').unwrap_or((f, ""));
            let classes: Vec<&str> = classes.split('+').filter(|s| !s.is_empty()).collect();
            dump(&vfs, path, &classes);
        }
    }
}

#[test]
#[ignore]
fn real_interior_slow_rooms() {
    use opensh_assets::interior::{self, Interior};
    use opensh_assets::{AssetCache, DialRole};
    par_sets(|set, vfs| {
        let t0 = std::time::Instant::now();
        let mut cache = AssetCache::new();
        let boats = interior::boat_types(vfs);
        assert_eq!(boats, ["2", "7", "9", "21"], "{set}: boat folders");
        let mut rooms = 0;
        let mut glows = 0;
        for boat in &boats {
            for room in interior::rooms_of(vfs, boat) {
                let t = std::time::Instant::now();
                let i = Interior::load(vfs, &mut cache, boat, room).expect("room loads");
                rooms += 1;
                let other = i
                    .dials
                    .iter()
                    .filter(|d| matches!(d.role, DialRole::Other(_)))
                    .count();
                let blend = i
                    .model
                    .materials
                    .iter()
                    .filter(|m| m.alpha == opensh_assets::AlphaMode::Blend)
                    .count();
                eprintln!(
                    "{set} {boat} {room:?}: {} parts, {} tris, {} materials ({blend} blend), {} eyes [{}], {} dials ({other} other), {} pendulums, {} lamps, {} billboards, light day {:.2?} night {:.2?} x{}, fog {:?}, {} flicker patterns, {} hidden; {:.0} ms",
                    i.model.parts.len(),
                    i.model.triangle_count(),
                    i.model.materials.len(),
                    i.eyes.len(),
                    i.eyes
                        .iter()
                        .map(|e| format!("{}:{}", e.camera, e.name))
                        .collect::<Vec<_>>()
                        .join(" "),
                    i.dials.len(),
                    i.pendulums.len(),
                    i.lamps.len(),
                    i.billboards.len(),
                    i.light.day,
                    i.light.night,
                    i.light.intensity,
                    i.fog.map(|f| (f.near_m, f.far_m)),
                    i.flicker.len(),
                    i.hidden.len(),
                    t.elapsed().as_secs_f64() * 1e3
                );
                assert!(!i.model.parts.is_empty());
                assert!(!i.eyes.is_empty(), "{set} {boat} {room:?}: no eyes");
                // The lamps' glow from their `Halo_*` generators: textured, a few centimetres
                // to a couple of metres wide, largest first.
                glows += i.lamps.iter().filter(|l| !l.glow.is_empty()).count();
                for l in &i.lamps {
                    for g in &l.glow {
                        assert!(
                            g.texture.is_some() && (0.01..3.0).contains(&g.size_m),
                            "{set} {boat} {room:?} lamp {}: {g:?}",
                            l.node
                        );
                        assert!(g.colour.is_finite() && g.colour.max_element() > 0.0);
                    }
                    assert!(l.glow.windows(2).all(|w| w[0].size_m >= w[1].size_m));
                }
                for e in &i.eyes {
                    let p = e.position();
                    let opensh_core::bounds::Aabb { min: lo, max: hi } =
                        i.model.bounds().expect("parts");
                    assert!(
                        p.is_finite()
                            && (set != "stock"
                                || (p.cmpge(lo - 1.0).all() && p.cmple(hi + 1.0).all())),
                        "{set} {boat} {room:?} eye {} at {p} outside {lo} .. {hi}",
                        e.name
                    );
                }
            }
        }
        eprintln!(
            "{set}: {rooms} rooms, {glows} lamps with a data glow, in {:.1} s",
            t0.elapsed().as_secs_f64()
        );
        assert!(glows > 0, "{set}: no lamp glow read");
    });
}

/// Every light-mapped submesh has light-map UVs: meshes without the map's UV channel (the
/// mods' added hanging food, a few gauge parts) draw with the material's mean baked level
/// instead of the atlas smeared over the base UVs (`notes/formats/interior.md`, "Materials").
#[test]
#[ignore]
fn real_interior_light_map_uvs() {
    use opensh_assets::AssetCache;
    use opensh_assets::interior::{self, Interior};
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        for boat in interior::boat_types(vfs) {
            for room in interior::rooms_of(vfs, &boat) {
                let i = Interior::load(vfs, &mut cache, &boat, room).expect("room loads");
                let mut mapped = 0;
                let mut level_lit = 0;
                for part in &i.model.parts {
                    for s in &part.mesh.submeshes {
                        let m = &i.model.materials[s.material];
                        if m.light_map.is_some() {
                            mapped += 1;
                            assert!(
                                part.mesh.uv1.is_some(),
                                "{set} {boat} {room:?} {}: light map {:?} without light-map UVs",
                                part.name,
                                m.name
                            );
                        } else if m.base_texture.is_some()
                            && m.base_color.truncate().max_element() < 1.0
                        {
                            // A light-mapped material's variant at its mean level.
                            level_lit += 1;
                        }
                    }
                }
                eprintln!(
                    "{set} {boat} {room:?}: {mapped} light-mapped submeshes, {level_lit} at the mean level"
                );
            }
        }
    });
}

/// The type VII command room's air dial shows full air at the top of its own `RealVal`
/// range (GWX 205, the others 200), and the free cameras are found by name (stock indices
/// 0, 20, 19).
#[test]
#[ignore]
fn real_interior_air_dial_and_free_cameras() {
    use opensh_assets::interior::{self, Interior, InteriorState};
    use opensh_assets::{AssetCache, DialRole};
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut tops = Vec::new();
        for room in interior::rooms_of(vfs, "7") {
            let i = Interior::load(vfs, &mut cache, "7", room).expect("room loads");
            if let Some(f) = &i.free_camera {
                println!("{set} {room:?}: free camera {}", f.camera);
                if set == "stock" {
                    assert_eq!(f.camera, room.free_camera_index(), "{set} {room:?}");
                }
            }
            let full = InteriorState {
                compressed_air: 1.0,
                ..InteriorState::default()
            };
            for d in i.dials.iter().filter(|d| d.role == DialRole::CompressedAir) {
                let top = d.real.x.max(d.real.y);
                assert_eq!(full.value(d), Some(top), "{set}");
                tops.push(top);
            }
        }
        println!("{set}: air dial tops {tops:?}");
        // GWX's dial reads to 205: full air shows there, not at stock's 200.
        let want = if set == "gwx" { 205.0 } else { 200.0 };
        assert!(
            !tops.is_empty() && tops.iter().all(|t| *t == want),
            "{set}: {tops:?}"
        );
    });
}
