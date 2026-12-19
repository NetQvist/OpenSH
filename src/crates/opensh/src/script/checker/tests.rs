use super::*;
use crate::script::check;

fn check_of(window: Option<f64>, text: &str, at: f64) -> Check {
    check::parse(Tick::from_seconds(at), window.map(Tick::from_seconds), text).unwrap()
}

#[test]
fn a_single_check_is_decided_by_its_sample() {
    assert_eq!(decide(When::At, true, true), Some(true));
    assert_eq!(decide(When::At, false, true), Some(false));
}

#[test]
fn a_window_that_must_hold_fails_at_once_and_passes_at_its_end() {
    assert_eq!(decide(When::Always, true, false), None);
    assert_eq!(decide(When::Always, false, false), Some(false));
    assert_eq!(decide(When::Always, true, true), Some(true));
}

#[test]
fn an_eventual_window_passes_at_once_and_fails_at_its_end() {
    assert_eq!(decide(When::Eventually, false, false), None);
    assert_eq!(decide(When::Eventually, true, false), Some(true));
    assert_eq!(decide(When::Eventually, false, true), Some(false));
}

#[test]
fn samples_fall_on_whole_seconds_and_the_ends() {
    let c = check_of(Some(10.5), "player depth > 0", 2.25);
    let t = |s: f64| Tick::from_seconds(s);
    assert!(!due(&c, t(2.0)), "before the window");
    assert!(due(&c, t(2.25)), "its first tick");
    assert!(!due(&c, t(2.5)), "between seconds");
    assert!(due(&c, t(3.0)), "a whole second");
    assert!(due(&c, t(10.5)), "its last tick");
    assert!(!due(&c, t(11.0)), "after the window");
    let at = check_of(None, "player depth > 0", 5.0);
    assert!(due(&at, t(5.0)) && !due(&at, t(6.0)));
}

#[test]
fn an_undecided_check_fails_when_the_run_ends() {
    let mut checker = Checker {
        checks: vec![Tracked {
            check: check_of(Some(100.0), "player depth > 0", 0.0),
            done: None,
            last: Some("3".into()),
        }],
        ..Checker::default()
    };
    let v = checker.finish(Tick::from_seconds(60.0));
    assert_eq!(v.len(), 1);
    assert!(!v[0].pass);
    assert!(v[0].got.contains("last value 3"));
}

#[test]
fn numbers_print_without_trailing_zeros() {
    assert_eq!(num_text(80.0), "80");
    assert_eq!(num_text(0.5), "0.5");
    assert_eq!(num_text(1.23456), "1.235");
}
