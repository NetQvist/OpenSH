//! Real-data tests of the typed controller reader (`instructions/testing.md`):
//! decode every controller of every container file of the data sets named by `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`. Ignored by default; run with
//! `cargo test -p opensh-formats --release --test real_controllers -- --ignored --nocapture`.
//! Expected counts come from `notes/formats/controllers/overview.md` ("Verification").

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use opensh_formats::controllers::{self, ControllerBody, DiagnosticKind, MorphFrames, TrackKeys};
use opensh_formats::scene::Scene;
use opensh_testkit::data_sets;

const CONTAINER_EXTS: [&str; 7] = ["dat", "sim", "zon", "dsd", "val", "cam", "anm"];

/// Class name for reports: the zones class name starts with the game abbreviation, which
/// must not appear in output that may be pasted into tracked files.
fn label_class(class: &str) -> String {
    match class.strip_suffix("ZonesCtrl") {
        Some(p) if !p.is_empty() => "<abbrev>ZonesCtrl".into(),
        _ => class.to_owned(),
    }
}

/// Strict / total property trees per extension, and other counters.
#[derive(Default)]
struct Stats {
    trees: BTreeMap<&'static str, (usize, usize)>,
    counts: BTreeMap<String, usize>,
    /// Non-strict trees per class: (count, first diagnostics).
    loose: BTreeMap<String, (usize, Vec<String>)>,
    errors: Vec<String>,
}

impl Stats {
    fn count(&mut self, key: impl Into<String>, n: usize) {
        *self.counts.entry(key.into()).or_default() += n;
    }
}

#[test]
#[ignore]
fn real_controllers_decode_all() {
    for (label, vfs) in data_sets() {
        let mut st = Stats::default();
        let (mut t_parse, mut t_decode) = (Duration::ZERO, Duration::ZERO);
        for ext in CONTAINER_EXTS {
            for e in vfs.files_with_extension(ext) {
                let data = vfs.read(&e.path).unwrap();
                if data.is_empty() {
                    continue;
                }
                let t0 = Instant::now();
                let scene = Scene::parse(&data).unwrap();
                let t1 = Instant::now();
                let decoded: Vec<_> = scene.controllers.iter().map(controllers::decode).collect();
                t_decode += t1.elapsed();
                t_parse += t1 - t0;
                for (c, d) in scene.controllers.iter().zip(decoded) {
                    let class = label_class(&c.class);
                    match d {
                        Err(err) => st.errors.push(format!("{} {class}: {err}", e.path)),
                        Ok(ControllerBody::NoData) => st.count(format!("no data: {class}"), 1),
                        Ok(ControllerBody::Tree(t)) => {
                            if c.class.is_empty() {
                                st.count(
                                    format!(
                                        "trees under an empty class name: {}",
                                        label_class(&t.class)
                                    ),
                                    1,
                                );
                            }
                            let entry = st.trees.entry(ext).or_default();
                            entry.1 += 1;
                            if t.is_strict() {
                                entry.0 += 1;
                            } else {
                                let l = st.loose.entry(class.clone()).or_default();
                                l.0 += 1;
                                if l.1.len() < 3 {
                                    let d = &t.diagnostics[0];
                                    let kind = match &d.kind {
                                        DiagnosticKind::ClassMismatch { header } => {
                                            format!("ClassMismatch {}", label_class(header))
                                        }
                                        k => format!("{k:?}"),
                                    };
                                    l.1.push(format!(
                                        "{}: {} at {} ({kind}; {} diags)",
                                        e.path,
                                        d.path,
                                        d.offset,
                                        t.diagnostics.len()
                                    ));
                                }
                            }
                            count_empty_list_elements(&t, &mut st);
                        }
                        Ok(ControllerBody::LipSync(p)) => {
                            st.count("lip-sync phrases", p.len());
                            let ok = p.iter().all(|p| {
                                p.unknown0 == 0
                                    && p.keys.windows(2).all(|w| w[0].time <= w[1].time)
                                    && p.keys
                                        .iter()
                                        .all(|k| k.shape == -1 || (1..=8).contains(&k.shape))
                            });
                            if !ok {
                                st.count("lip-sync phrases off the note's ranges", 1);
                            }
                        }
                        Ok(ControllerBody::AnimationObject(a)) => {
                            st.count("animation objects", 1);
                            st.count("animation bindings", a.bindings.len());
                        }
                        Ok(ControllerBody::Track(t)) => {
                            let k = match &t.keys {
                                TrackKeys::Scalar(_) => "tracks: scalar",
                                TrackKeys::Position(_) => "tracks: position",
                                TrackKeys::Rotation(_) => "tracks: rotation",
                                TrackKeys::Transform(_) => "tracks: transform",
                                TrackKeys::Morph(m) => match m.frames {
                                    MorphFrames::Frames { .. } => "tracks: morph",
                                    MorphFrames::Raw(_) => "tracks: morph (raw frames)",
                                },
                            };
                            st.count(k, 1);
                            if !c.class.is_empty() {
                                st.count(format!("tracks with a class name: {class}"), 1);
                            }
                        }
                        Ok(ControllerBody::StateMachine(_)) => st.count("state machines", 1),
                        Ok(ControllerBody::Raw(b)) => {
                            st.count(format!("raw: {class} ({} B)", b.len()), 1)
                        }
                    }
                }
            }
        }
        println!(
            "[{label}] property trees strict/total per extension: {:?}",
            st.trees
        );
        let (s, n) = st
            .trees
            .values()
            .fold((0, 0), |(a, b), (s, n)| (a + s, b + n));
        println!("[{label}] property trees: {s}/{n} strict");
        println!("[{label}] non-strict by class:");
        for (class, (n, ex)) in &st.loose {
            println!("  {class}: {n}");
            for x in ex {
                println!("    {x}");
            }
        }
        println!("[{label}] other bodies: {:#?}", st.counts);
        println!("[{label}] {} errors", st.errors.len());
        for x in st.errors.iter().take(20) {
            println!("  {x}");
        }
        println!(
            "[{label}] timing: scene parse {:.2} s, controller decode {:.2} s",
            t_parse.as_secs_f64(),
            t_decode.as_secs_f64()
        );
        if label == "stock" {
            assert_eq!(s, n, "stock property trees must all parse strictly");
        }
    }
}

/// Every gun block (`wpn_Cannon`) of the aircraft `.sim` files decodes as a property tree.
/// A total that runs up to two bytes past its chunk is bounded by the chunk with one framing
/// diagnostic at offset 0: one OAE aircraft's gun block (its ventral turret), none in stock
/// or GWX.
#[test]
#[ignore]
fn real_controllers_aircraft_gun_blocks_decode() {
    for (label, vfs) in data_sets() {
        let (mut blocks, mut bounded) = (0, 0);
        for e in vfs.files_in("data/Air") {
            if e.extension() != "sim" {
                continue;
            }
            let scene = Scene::parse(&vfs.read(&e.path).unwrap()).unwrap();
            for c in scene.controllers.iter().filter(|c| c.class == "wpn_Cannon") {
                blocks += 1;
                let body = controllers::decode(c).unwrap();
                let t = body
                    .tree()
                    .unwrap_or_else(|| panic!("{label}: a gun block of {} kept raw", e.path));
                assert!(t.get("clip_size").is_some(), "{label}: {}", e.path);
                if t.diagnostics.iter().any(|d| {
                    d.offset == 0 && matches!(d.kind, DiagnosticKind::BadFraming { declared, actual } if declared > actual)
                }) {
                    bounded += 1;
                }
            }
        }
        println!("[{label}] {blocks} aircraft gun blocks, {bounded} bounded by their chunk");
        assert!(blocks > 0, "{label}");
        assert_eq!(bounded, usize::from(label == "oae"), "{label}");
    }
}

/// Counts empty elements of lists of strings (the note's one-byte `00` elements).
fn count_empty_list_elements(t: &controllers::PropertyTree, st: &mut Stats) {
    fn walk(v: &controllers::Value, st: &mut Stats) {
        use controllers::Value;
        match v {
            Value::Struct(ps) => ps.iter().for_each(|p| walk(&p.value, st)),
            Value::Array(es) => {
                if es.iter().all(|e| matches!(e, Value::Str(_))) {
                    let empty = es.iter().filter(|e| e.as_str() == Some("")).count();
                    if empty > 0 {
                        st.count("string lists with empty elements", 1);
                        let alternating = es.len() % 2 == 0
                            && es
                                .chunks(2)
                                .all(|p| p[0].as_str() != Some("") && p[1].as_str() == Some(""));
                        if alternating {
                            st.count("string lists alternating name, empty element", 1);
                        }
                    }
                }
                es.iter().for_each(|e| walk(e, st));
            }
            _ => {}
        }
    }
    t.properties.iter().for_each(|p| walk(&p.value, st));
}
