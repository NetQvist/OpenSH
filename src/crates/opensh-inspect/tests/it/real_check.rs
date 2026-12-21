//! Real-data tests of the data checker (`real_check` group) over the data sets named by
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative roots resolve against
//! `src/`). Ignored by default; run with
//! `cargo test --release -p opensh-inspect --test it real_check -- --ignored --nocapture`.
//!
//! Each set is checked by the command itself (`opensh-inspect check --json`), as a user runs
//! it. The sets as shipped carry no error; the warning and info counts per rule are printed
//! as the baseline (`documentation/game/data-checker.md`, "The shipped sets").

use std::process::Command;

use opensh_testkit::set_roots;
use serde_json::Value;

/// Runs the checker on `root` and returns its exit code and JSON report.
fn check(root: &std::path::Path) -> (i32, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_opensh-inspect"))
        .arg("--data")
        .arg(root)
        .args(["check", "--json"])
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    (out.status.code().unwrap(), report)
}

#[test]
#[ignore]
fn real_check_shipped_sets_have_no_errors() {
    for (label, root) in set_roots() {
        let (code, report) = check(&root);
        let findings = report["findings"].as_array().unwrap();
        let errors: Vec<&Value> = findings.iter().filter(|f| f["level"] == "error").collect();
        println!("{label}: exit {code}, {} findings", findings.len());
        for (rule, n) in report["counts"].as_object().unwrap() {
            println!("  {rule:<26} {n}");
        }
        assert!(errors.is_empty(), "{label}: {errors:#?}");
        assert!(code <= 1, "{label}: exit {code}");
        assert_eq!(report["exit"], code);
    }
}

#[test]
#[ignore]
fn real_check_strict_turns_the_warnings_into_errors() {
    let Some((label, root)) = set_roots().into_iter().next() else {
        return;
    };
    let (code, report) = check(&root);
    let warned = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["level"] == "warning");
    let strict = Command::new(env!("CARGO_BIN_EXE_opensh-inspect"))
        .arg("--data")
        .arg(&root)
        .args(["check", "--strict"])
        .output()
        .unwrap()
        .status
        .code()
        .unwrap();
    assert_eq!(strict, if warned { 2 } else { code }, "{label}");
}
