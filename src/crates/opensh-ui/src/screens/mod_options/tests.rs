use super::order::{clean_set_name, installed_choice};
use super::worker::{Done, Job, Worker, coalesce};
use super::*;

fn row(name: &str, group: Option<&str>, installed: bool) -> ModOptionRow {
    ModOptionRow {
        name: name.into(),
        description: String::new(),
        group: group.map(String::from),
        after: Vec::new(),
        installed,
    }
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_group_keeps_one_and_order_follows_the_layers() {
    let opts = [
        row("A", None, true),
        row("Medals", Some("badges"), true),
        row("Medals and ranks", Some("badges"), true),
        row("Missing", None, false),
    ];
    let (on, off) = toggle(&opts, &[], "medals and ranks");
    assert_eq!(on, ["Medals and ranks"]);
    assert!(off.is_empty());
    let (on, off) = toggle(&opts, &on, "Medals");
    assert_eq!(on, ["Medals"]);
    assert_eq!(off, ["Medals and ranks"]);
    let (on, _) = toggle(&opts, &on, "A");
    assert_eq!(on, ["A", "Medals"]);
    let (on2, _) = toggle(&opts, &on, "Missing");
    assert_eq!(on2, on, "an option not installed stays off");
    let (on, _) = toggle(&opts, &on, "A");
    assert_eq!(on, ["Medals"]);
}

/// Catalogue: Base, Patch (after Base), Medals / Ranks (one group), Extra.
fn catalogue() -> Vec<ModOptionRow> {
    let mut patch = row("Patch", None, true);
    patch.after = names(&["base"]);
    vec![
        row("Base", None, true),
        patch,
        row("Medals", Some("badges"), true),
        row("Ranks", Some("badges"), true),
        row("Extra", None, true),
    ]
}

#[test]
fn the_order_keeps_the_saved_names_and_the_rules() {
    let opts = catalogue();
    assert_eq!(
        layer_order(&opts, &[]),
        names(&["Base", "Patch", "Medals", "Ranks", "Extra"])
    );
    // Saved names first in their order (any case, once; unknown dropped), the rest
    // in catalogue order.
    let saved = names(&["extra", "Unknown", "Ranks", "EXTRA"]);
    assert_eq!(
        layer_order(&opts, &saved),
        names(&["Extra", "Ranks", "Base", "Patch", "Medals"])
    );
    // A hand-edited order with Patch below Base: Patch moves just above Base.
    let saved = names(&["Patch", "Extra", "Base", "Medals"]);
    assert_eq!(
        layer_order(&opts, &saved),
        names(&["Extra", "Base", "Patch", "Medals", "Ranks"])
    );
    // A circle of rules is left as it stands (no endless loop).
    let mut circle = catalogue();
    circle[0].after = names(&["Patch"]);
    assert_eq!(layer_order(&circle, &[]).len(), 5);
}

#[test]
fn moves_respect_the_required_order_and_the_groups() {
    let opts = catalogue();
    let order = layer_order(&opts, &[]);
    // Patch cannot go below Base, nor Base above Patch.
    assert_eq!(
        step(&opts, &order, "patch", false),
        Err(Blocked::Requires {
            later: "Patch".into(),
            earlier: "Base".into()
        })
    );
    assert_eq!(
        step(&opts, &order, "Base", true),
        Err(Blocked::Requires {
            later: "Patch".into(),
            earlier: "Base".into()
        })
    );
    assert_eq!(step(&opts, &order, "Base", false), Err(Blocked::Edge));
    assert_eq!(step(&opts, &order, "Extra", true), Err(Blocked::Edge));
    assert_eq!(step(&opts, &order, "Nothing", true), Err(Blocked::Edge));
    // Other moves swap neighbours.
    let order = step(&opts, &order, "Ranks", false).unwrap();
    assert_eq!(order, names(&["Base", "Patch", "Ranks", "Medals", "Extra"]));
    let order = step(&opts, &order, "Patch", true).unwrap();
    assert_eq!(order, names(&["Base", "Ranks", "Patch", "Medals", "Extra"]));
    // Moves change no choice: one of a group stays one, now in the new order.
    let (on, _) = toggle(&opts, &[], "Medals");
    let (on, off) = toggle(&opts, &on, "Ranks");
    assert_eq!(
        (on.as_slice(), off.as_slice()),
        (&names(&["Ranks"])[..], &names(&["Medals"])[..])
    );
    let (on, _) = toggle(&opts, &on, "Extra");
    let (on, _) = toggle(&opts, &on, "Base");
    assert_eq!(layered(&order, &on), names(&["Base", "Ranks", "Extra"]));
    let mut order = order;
    for _ in 0..3 {
        order = step(&opts, &order, "Extra", false).unwrap();
    }
    assert_eq!(order, names(&["Base", "Extra", "Ranks", "Patch", "Medals"]));
    assert_eq!(layered(&order, &on), names(&["Base", "Extra", "Ranks"]));
}

#[test]
fn a_set_loads_what_is_installed_one_per_group() {
    let mut opts = catalogue();
    opts[4].installed = false;
    let (on, missing) =
        installed_choice(&opts, &names(&["ranks", "Medals", "Extra", "Gone", "Base"]));
    assert_eq!(on, names(&["Ranks", "Base"]));
    assert_eq!(missing, 2);
}

#[test]
fn set_names_lose_the_separators() {
    assert_eq!(clean_set_name("  Night [run]; a=b|c "), "Night run abc");
    assert_eq!(clean_set_name(" = ; "), "");
}

#[test]
fn the_worker_keeps_the_last_current_job_and_each_set() {
    let a = Job::Current(names(&["A"]));
    let b = Job::Current(names(&["B"]));
    let s1 = Job::Set("One".into(), names(&["A"]));
    let s1b = Job::Set("One".into(), names(&["B"]));
    let s2 = Job::Set("Two".into(), Vec::new());
    let out = coalesce(vec![a, s1, b.clone(), s2.clone(), s1b.clone()]);
    assert_eq!(out, [b, s2, s1b]);
}

/// Reports the layers' names as replacing one file each, a conflict when two or more.
#[derive(Debug)]
struct Fake;

impl LayerInspector for Fake {
    fn inspect(&self, layers: &[String]) -> Result<LayerReport, String> {
        if layers.iter().any(|l| l == "Broken") {
            return Err("unreadable".into());
        }
        let conflicts = match layers {
            [lower @ .., top] if !lower.is_empty() => vec![LayerConflict {
                path: "data/a.cfg".into(),
                winner: top.clone(),
                hidden: lower.to_vec(),
            }],
            _ => Vec::new(),
        };
        Ok(LayerReport {
            overrides: layers.iter().map(|l| (l.clone(), 1)).collect(),
            conflicts,
            fingerprint: layers.len() as u64,
        })
    }
}

#[test]
fn the_worker_answers_off_the_calling_thread() {
    let w = Worker::start(InspectorRef(Arc::new(Fake))).unwrap();
    w.ask(Job::Current(names(&["A", "B"])));
    w.ask(Job::Set("Bad".into(), names(&["Broken"])));
    let mut got: Vec<Done> = Vec::new();
    let started = std::time::Instant::now();
    while got.len() < 2 && started.elapsed() < std::time::Duration::from_secs(10) {
        got.extend(w.finished());
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(got.len(), 2);
    let current = got
        .iter()
        .find(|(j, _)| matches!(j, Job::Current(_)))
        .unwrap();
    let r = current.1.as_ref().unwrap();
    assert_eq!(r.fingerprint, 2);
    assert_eq!(r.conflicts[0].winner, "B");
    assert_eq!(r.conflicts[0].hidden, ["A"]);
    let set = got.iter().find(|(j, _)| matches!(j, Job::Set(..))).unwrap();
    assert_eq!(set.1, Err("unreadable".to_string()));
    assert_eq!(fingerprint_text(0xAB), "00000000000000AB");
}
