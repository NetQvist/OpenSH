//! Evaluates the `expect` entries of a script during a headless run
//! (`documentation/game/script.md`, "Checks"). The session calls [`Checker::observe`] after
//! every tick; a check is evaluated at its tick, or at every whole second of its window (and
//! at the window's ends), and decided as soon as the window allows.

use std::cell::OnceCell;

use opensh_core::angle::compass_degrees;
use opensh_gamesound::events::EventLog;
use opensh_sim::inspect::{self, Report, UnitReport};
use opensh_sim::scenario_ops::{UnitRef, resolve};
use opensh_sim::{SimEvent, SimState, Snapshot, TICKS_PER_SECOND, Tick, UnitId};

use super::check::{Check, Cond, Op, PlayerNum, Sensor, UnitNum, UnitText, When};
use super::{ScriptAction, ScriptEntry};
use crate::session::MS_TO_KNOTS;

/// How a check came out.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    /// Held.
    pub pass: bool,
    /// `t=<s>[..<s>] [eventually ]<condition>`.
    pub label: String,
    /// What was found (the value that decided it).
    pub got: String,
    /// The simulation second it was decided at.
    pub decided_at: f64,
}

impl Verdict {
    /// `expect PASS|FAIL t=… <condition> (got <value>)`.
    pub fn line(&self) -> String {
        format!(
            "expect {} {} (got {})",
            if self.pass { "PASS" } else { "FAIL" },
            self.label,
            self.got
        )
    }

    /// The verdict as a JSON object.
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({ "expect": {
            "result": if self.pass { "PASS" } else { "FAIL" },
            "check": self.label,
            "got": self.got,
            "decided_at": self.decided_at,
        } })
    }
}

/// A check and where it stands.
#[derive(Debug)]
struct Tracked {
    check: Check,
    /// Decided, with the value that decided it.
    done: Option<Verdict>,
    /// The latest value seen.
    last: Option<String>,
}

/// The run's checks.
#[derive(Debug, Default)]
pub struct Checker {
    checks: Vec<Tracked>,
    /// The simulation's events so far, as text, for `event ~…` (kept only if a check asks).
    events: Vec<(Tick, String)>,
    /// How many of the session's events are in `events`.
    seen: usize,
    wants_events: bool,
}

impl Checker {
    /// The checks of a script; `None` when it has none.
    pub fn from_script(script: &[ScriptEntry]) -> Option<Self> {
        let checks: Vec<Tracked> = script
            .iter()
            .filter_map(|e| match &e.action {
                ScriptAction::Expect(c) => Some(Tracked {
                    check: c.clone(),
                    done: None,
                    last: None,
                }),
                _ => None,
            })
            .collect();
        if checks.is_empty() {
            return None;
        }
        let wants_events = checks
            .iter()
            .any(|t| matches!(t.check.cond, Cond::Event(_)));
        Some(Self {
            checks,
            events: Vec::new(),
            seen: 0,
            wants_events,
        })
    }

    /// Looks at the state after a tick (or before the first): decides the checks that are due.
    /// `events` is every event of the run so far.
    pub fn observe(&mut self, state: &SimState, log: &EventLog, events: &[SimEvent]) {
        if self.wants_events {
            for e in &events[self.seen.min(events.len())..] {
                self.events.push((e.tick, format!("{:?}", e.kind)));
            }
        }
        self.seen = events.len();
        let now = state.tick;
        if !self
            .checks
            .iter()
            .any(|t| t.done.is_none() && due(&t.check, now))
        {
            return;
        }
        let snap = Snapshot::capture(state);
        let mut lines: Vec<(Tick, String)> = self.events.clone();
        if self.wants_events {
            lines.extend(log.recent(usize::MAX).cloned());
        }
        for t in &mut self.checks {
            if t.done.is_some() || !due(&t.check, now) {
                continue;
            }
            let ctx = Ctx {
                state,
                snap: &snap,
                report: OnceCell::new(),
                lines: &lines,
                since: if t.check.when == When::Eventually {
                    t.check.from
                } else {
                    Tick(0)
                },
                now,
            };
            let (pass, got) = ctx.eval(&t.check.cond);
            t.last = Some(got.clone());
            if let Some(pass) = decide(t.check.when, pass, now >= t.check.to) {
                t.done = Some(Verdict {
                    pass,
                    label: t.check.label(),
                    got,
                    decided_at: now.seconds(),
                });
                eprintln!("{}", t.done.as_ref().map_or(String::new(), Verdict::line));
            }
        }
    }

    /// Ends the run at `now`: the checks not yet decided fail (their time never came).
    pub fn finish(&mut self, now: Tick) -> Vec<Verdict> {
        let mut out = Vec::new();
        for t in &mut self.checks {
            let v = t.done.take().unwrap_or_else(|| {
                let v = Verdict {
                    pass: false,
                    label: t.check.label(),
                    got: format!(
                        "the run ended at t={} before it was decided; last value {}",
                        now.seconds(),
                        t.last.as_deref().unwrap_or("none")
                    ),
                    decided_at: now.seconds(),
                };
                eprintln!("{}", v.line());
                v
            });
            out.push(v);
        }
        out
    }
}

/// Whether the check is evaluated at tick `now`.
fn due(c: &Check, now: Tick) -> bool {
    match c.when {
        When::At => now == c.from,
        When::Always | When::Eventually => {
            now >= c.from
                && now <= c.to
                && (now.0.is_multiple_of(u64::from(TICKS_PER_SECOND))
                    || now == c.from
                    || now == c.to)
        }
    }
}

/// The verdict a sample decides, if it does: a single check always; a window that must hold
/// at the first failure or at the window's end; one that must happen at the first success or
/// at the window's end (`last`: the sample is the window's last).
fn decide(when: When, pass: bool, last: bool) -> Option<bool> {
    match when {
        When::At => Some(pass),
        When::Always => (!pass || last).then_some(pass),
        When::Eventually => (pass || last).then_some(pass),
    }
}

/// What the conditions read.
struct Ctx<'a> {
    state: &'a SimState,
    snap: &'a Snapshot,
    report: OnceCell<Report>,
    /// Event lines, from the simulation's events and the event log.
    lines: &'a [(Tick, String)],
    /// Event lines older than this do not count.
    since: Tick,
    now: Tick,
}

fn num_text(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn compare(v: f64, op: Op, rhs: f64) -> (bool, String) {
    (op.holds(v, rhs), num_text(v))
}

impl Ctx<'_> {
    fn report(&self) -> &Report {
        self.report.get_or_init(|| inspect::report(self.state))
    }

    fn unit(&self, r: UnitRef) -> Result<UnitId, String> {
        resolve(self.state, r)
    }

    fn unit_report(&self, id: UnitId) -> Option<&UnitReport> {
        self.report().units.iter().find(|u| u.id == id.0)
    }

    fn eval(&self, cond: &Cond) -> (bool, String) {
        match cond {
            Cond::Alive(u) | Cond::Sunk(u) => {
                let Ok(id) = self.unit(*u) else {
                    return (false, "no such unit".into());
                };
                let Some(v) = self.snap.unit(id) else {
                    return (false, "no such unit".into());
                };
                let want = matches!(cond, Cond::Alive(_));
                (
                    v.alive == want,
                    if v.alive { "alive" } else { "sunk" }.into(),
                )
            }
            Cond::Num(u, field, op, rhs) => self.eval_num(*u, *field, *op, *rhs),
            Cond::Text(u, field, equal, words) => self.eval_text(*u, *field, *equal, words),
            Cond::Label(u, text) => {
                let found = self
                    .unit(*u)
                    .ok()
                    .and_then(|id| self.unit_report(id))
                    .map(|r| r.label.clone());
                match found {
                    Some(label) => (
                        label.to_lowercase().contains(&text.to_lowercase()),
                        format!("\"{label}\""),
                    ),
                    None => (false, "no such unit".into()),
                }
            }
            Cond::Player(field, op, rhs) => self.eval_player(*field, *op, *rhs),
            Cond::Held(target, by, sensor) => self.eval_held(*target, *by, *sensor),
            Cond::Event(text) => {
                let text = text.to_lowercase();
                let hit = self.lines.iter().find(|(t, l)| {
                    *t >= self.since && *t <= self.now && l.to_lowercase().contains(&text)
                });
                match hit {
                    Some((t, l)) => (true, format!("t={:.2}: {l}", t.seconds())),
                    None => (false, "no such event".into()),
                }
            }
            Cond::GunFired(u, op, rhs) => {
                match self.unit(*u).ok().and_then(|id| self.unit_report(id)) {
                    Some(r) => compare(
                        f64::from(r.guns.iter().map(|g| g.fired).sum::<u32>()),
                        *op,
                        *rhs,
                    ),
                    None => (false, "no such unit".into()),
                }
            }
            Cond::Torpedoes(op, rhs) => compare(self.report().torpedoes.len() as f64, *op, *rhs),
        }
    }

    fn eval_num(&self, u: UnitRef, field: UnitNum, op: Op, rhs: f64) -> (bool, String) {
        let none = (false, "no such unit".to_string());
        let Ok(id) = self.unit(u) else { return none };
        let Some(v) = self.snap.unit(id) else {
            return none;
        };
        let value = match field {
            UnitNum::Integrity => v.integrity,
            UnitNum::Depth => -v.position.y,
            UnitNum::Speed => v.speed * MS_TO_KNOTS,
            UnitNum::Heading => compass_degrees(v.heading),
            UnitNum::Flooding | UnitNum::Fires => {
                let Some(r) = self.unit_report(id) else {
                    return none;
                };
                if field == UnitNum::Flooding {
                    r.flooding
                } else {
                    r.fires as f64
                }
            }
            UnitNum::RangeTo(other) => {
                let Some(o) = self.unit(other).ok().and_then(|o| self.snap.unit(o)) else {
                    return (false, "no such unit".into());
                };
                (v.position.x - o.position.x).hypot(v.position.z - o.position.z)
            }
        };
        compare(value, op, rhs)
    }

    fn eval_text(
        &self,
        u: UnitRef,
        field: UnitText,
        equal: bool,
        words: &[String],
    ) -> (bool, String) {
        let Some(r) = self.unit(u).ok().and_then(|id| self.unit_report(id)) else {
            return (false, "no such unit".into());
        };
        let switch = |on: bool| if on { "on" } else { "off" }.to_string();
        let value = match field {
            UnitText::Mode => r
                .escort
                .as_ref()
                .map_or("--".into(), |e| e.mode.to_string()),
            UnitText::Sonar => r.escort.as_ref().map_or("--".into(), |e| switch(e.sonar)),
            UnitText::Alarm => switch(r.alarm),
            UnitText::Target => r.target.map_or("none".into(), |t| t.to_string()),
        };
        let matches = words.iter().any(|w| w.eq_ignore_ascii_case(&value));
        (matches == equal, value)
    }

    fn eval_player(&self, field: PlayerNum, op: Op, rhs: f64) -> (bool, String) {
        let Some(p) = self.snap.player.as_ref() else {
            return (false, "no player boat".into());
        };
        let unit = self.snap.unit(p.id);
        let value = match field {
            PlayerNum::Depth => Some(p.keel_depth),
            PlayerNum::Speed => unit.map(|u| u.speed * MS_TO_KNOTS),
            PlayerNum::Integrity => unit.map(|u| u.integrity),
            PlayerNum::Heading => unit.map(|u| compass_degrees(u.heading)),
            PlayerNum::Oxygen => p.supplies.map(|s| s.oxygen_reserve * 100.0),
        };
        match value {
            Some(v) => compare(v, op, rhs),
            None => (false, "n/a".into()),
        }
    }

    fn eval_held(&self, target: UnitRef, by: UnitRef, sensor: Option<Sensor>) -> (bool, String) {
        let (Ok(target), Ok(by)) = (self.unit(target), self.unit(by)) else {
            return (false, "no such unit".into());
        };
        let held = self
            .report()
            .contacts
            .iter()
            .filter(|c| c.unit == by.0)
            .flat_map(|c| c.held.iter())
            .find(|h| h.target == target.0);
        let Some(h) = held else {
            return (false, "not held".into());
        };
        let mut by_sensor = Vec::new();
        for (s, on) in [
            (Sensor::Eye, h.eye.is_some()),
            (Sensor::Hydro, h.hydrophone.is_some()),
            (Sensor::Sonar, h.sonar.is_some()),
            (Sensor::Radar, h.radar),
        ] {
            if on {
                by_sensor.push((s, format!("{s:?}").to_lowercase()));
            }
        }
        let names = by_sensor
            .iter()
            .map(|(_, n)| n.as_str())
            .collect::<Vec<_>>()
            .join(",");
        let ok = sensor.is_none_or(|want| by_sensor.iter().any(|(s, _)| *s == want));
        (
            ok,
            if names.is_empty() {
                "held".into()
            } else {
                format!("held by {names}")
            },
        )
    }
}

#[cfg(test)]
mod tests;
