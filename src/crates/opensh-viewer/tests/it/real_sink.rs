//! Real-data survey for the sinking and burning effects (`documentation/rendering/sinking.md`,
//! "Sinking ships"): the particle library's fire, smoke, oil, foam and bubble generators,
//! the textures their materials name, and the debris library's roots. Prints what the
//! viewer's `--sink` look takes from the data. `#[ignore]`; reads `OPENSH_DATA`.

use std::path::{Path, PathBuf};

use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, Value};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

fn data_sets() -> Vec<(&'static str, Vfs)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = std::env::var_os(var) {
            let mut root = PathBuf::from(root);
            if root.is_relative() {
                root = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root);
            }
            out.push((label, Vfs::new([root]).expect("data root readable")));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

/// Effect roots of the particle library the sinking look uses.
const EFFECTS: [&str; 16] = [
    "#Fire_big",
    "#Smoke_big",
    "#Fire_small",
    "#Smoke_small",
    "#Burnning_oil",
    "#Burnning_oil_smoke",
    "#Burnning_oil_fire",
    "#Oil_spot",
    "#Oil_Floating_Spot",
    "#Oil_trace",
    "#sink_bubbles",
    "$Sinking_foam",
    "$Splash_Sinking_foam",
    "#funnel_smoke",
    "#Smoke_big_scalable",
    "#dc_bubbles",
];

fn short(v: &Value) -> String {
    match v {
        Value::Struct(props) => {
            let inner: Vec<String> = props
                .iter()
                .map(|p| format!("{}={}", p.name, short(&p.value)))
                .collect();
            format!("{{{}}}", inner.join(" "))
        }
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(short).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Tuple(items) => {
            let inner: Vec<String> = items.iter().map(short).collect();
            format!("({})", inner.join(" "))
        }
        Value::Float(f) => format!("{f}"),
        Value::Floats(f) => format!("{f:?}"),
        Value::Int(i) => format!("{i}"),
        Value::Bool(b) => format!("{b}"),
        Value::Str(s) => format!("{s:?}"),
        Value::Id(id) => format!("id:{:016X}", id.0),
        Value::Rgba(c) => format!("#{:08x}", c.0),
        other => format!("{other:?}"),
    }
}

/// Every material in the library files, by id: (file, name, texture).
fn material_index(vfs: &Vfs) -> Vec<(ObjectId, String, String, String)> {
    let mut out = Vec::new();
    for e in vfs.files_in("data/Library") {
        if !e.path.to_lowercase().ends_with(".dat") {
            continue;
        }
        let Ok(bytes) = vfs.read(&e.path) else {
            continue;
        };
        let Ok(scene) = Scene::parse(&bytes) else {
            continue;
        };
        for m in &scene.materials {
            let name = scene.name(m.id).unwrap_or("").to_string();
            let tex = m
                .texture
                .as_ref()
                .map(|t| t.name.clone())
                .unwrap_or_default();
            out.push((m.id, e.path.clone(), name, tex));
        }
    }
    out
}

#[test]
#[ignore]
fn real_sink_particle_survey() {
    for (label, vfs) in data_sets() {
        let bytes = vfs
            .read("data/Library/particles.dat")
            .expect("particle library");
        let scene = Scene::parse(&bytes).expect("parses");
        let materials = material_index(&vfs);
        println!("== {label}: {} library materials", materials.len());
        for name in EFFECTS {
            let Some(node) = scene.node_by_name(name) else {
                println!("{name}: missing");
                continue;
            };
            for c in scene.controllers_of(node.id) {
                if !c.class.contains("Particle") {
                    continue;
                }
                let Ok(body) = controllers::decode(c) else {
                    continue;
                };
                let Some(tree) = body.tree() else { continue };
                println!("-- {name} {}", c.class);
                for p in &tree.properties {
                    if p.name == "BitmapParticles" || p.name == "ObjectParticles" {
                        for (i, item) in p.value.as_array().unwrap_or(&[]).iter().enumerate() {
                            println!("   {}[{i}]: {}", p.name, short(item));
                            if let Some(id) = item.get("Material").and_then(Value::as_id) {
                                for (mid, file, mname, tex) in &materials {
                                    if *mid == id {
                                        println!("      material {mname:?} in {file}: {tex:?}");
                                    }
                                }
                            }
                        }
                    } else {
                        println!("   {} = {}", p.name, short(&p.value));
                    }
                }
            }
        }
        if let Ok(bytes) = vfs.read("data/Library/debris.dat")
            && let Ok(debris) = Scene::parse(&bytes)
        {
            let roots: Vec<&str> = debris
                .roots()
                .map(|n| debris.name(n.id).unwrap_or(""))
                .collect();
            println!("debris roots: {roots:?}");
        }
    }
}
