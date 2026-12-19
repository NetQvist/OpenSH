//! The headless run's inspection dump: the AI's inner state (`opensh_sim::inspect`) as text lines
//! after the plain state dump (`session::dump`), or as one JSON object per sample (JSON Lines),
//! and the sampler that takes it every N simulated seconds (`documentation/game/running.md`).

use std::fmt::Write as _;

use opensh_core::angle::compass_degrees;
use opensh_gamesound::events::EventLog;
use opensh_sim::inspect::{self, Report};
use opensh_sim::{SimState, Snapshot, UnitKind};

use crate::session::{MS_TO_KNOTS, MissionInfo};

/// The dump's format (`--dump-format`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum Format {
    /// The plain dump followed by the inspector's lines.
    #[default]
    Text,
    /// One JSON object per sample, one per line.
    Json,
}

fn opt<T: std::fmt::Display>(v: Option<T>, unit: &str) -> String {
    v.map_or("--".into(), |v| format!("{v}{unit}"))
}

fn secs(v: Option<f64>) -> String {
    v.map_or("--".into(), |v| format!("{v:.0}s"))
}

fn pos(p: [f64; 3]) -> String {
    format!("({:.1}, {:.1}, {:.1})", p[0], p[1], p[2])
}

/// The inspector's report as lines, one item per line, in a stable format.
pub fn text(report: &Report) -> String {
    let mut out = String::new();
    for u in &report.units {
        let _ = write!(out, "ai {} {}", u.id, u.role);
        if !u.alive {
            let _ = writeln!(out, " sunk");
            continue;
        }
        if let Some(e) = &u.escort {
            let reading = e
                .sonar_reading
                .map_or("--".into(), |(s, t)| format!("{s:.3}/{t:.3}"));
            let _ = write!(
                out,
                " mode={} target={} datum_err={} plan_age={:.0}s fix_age={} sonar={} sonar_reading={reading} hydro_fix_age={} attacks={} run={}",
                e.mode,
                opt(e.target, ""),
                opt(e.datum_err.map(|d| format!("{d:.0}")), "m"),
                e.plan_age,
                secs(e.fix_age),
                if e.sonar { "on" } else { "off" },
                secs(e.hydro_fix_age),
                e.attacks,
                e.run.unwrap_or("--"),
            );
        } else {
            let _ = write!(out, " target={}", opt(u.target, ""));
        }
        if let Some(b) = &u.boat {
            let _ = write!(out, " boat={b}");
        }
        if let Some(a) = &u.air {
            let _ = write!(
                out,
                " air={}/stores={}/fuel={:.2}",
                a.mode, a.stores, a.fuel
            );
        }
        let _ = write!(
            out,
            " goal={} alerted={} alarm={} zigzag={} integrity={:.2} flooding={:.2} fires={} launchers={} charges={} label=\"{}\"",
            u.goal.map_or("--".into(), pos),
            secs(u.alerted_for),
            u.alarm,
            u.zigzag,
            u.integrity,
            u.flooding,
            u.fires,
            u.launchers,
            u.charges,
            u.label
        );
        out.push('\n');
        for g in &u.guns {
            let state = if g.rounds == 0 {
                "empty"
            } else if g.ready {
                "ready"
            } else {
                "reloading"
            };
            let _ = writeln!(
                out,
                "gun {} m{} {} target={} fired={} rounds={} {state} out_of_action={}",
                u.id,
                g.mount,
                g.name,
                opt(g.target, ""),
                g.fired,
                g.rounds,
                g.out_of_action
            );
        }
    }
    for c in &report.contacts {
        let held: Vec<String> = c
            .held
            .iter()
            .map(|h| {
                let mut s = Vec::new();
                if let Some(a) = h.eye {
                    s.push(format!("eye({a:.0}s)"));
                }
                if let Some(a) = h.hydrophone {
                    s.push(format!("hydro({a:.0}s)"));
                }
                if let Some(a) = h.sonar {
                    s.push(format!("sonar({a:.0}s)"));
                }
                if h.radar {
                    s.push("radar".into());
                }
                format!("{}:{}", h.target, s.join(","))
            })
            .collect();
        let _ = writeln!(out, "contacts {} {}", c.unit, held.join(" "));
    }
    for t in &report.torpedoes {
        let _ = writeln!(
            out,
            "torpedo {} owner={} pos={} hdg={:.1} spd={:.1}m/s run={}",
            t.id,
            opt(t.owner, ""),
            pos(t.pos),
            t.heading,
            t.speed,
            opt(t.travelled.map(|d| format!("{d:.0}")), "m"),
        );
    }
    for s in &report.shells {
        let _ = writeln!(out, "shells {} in_flight={}", s.shooter, s.count);
    }
    for c in &report.depth_charges {
        let _ = writeln!(
            out,
            "depth_charge escort={} pos={} fuse_depth={:.0}m",
            c.escort,
            pos(c.pos),
            c.detonation_depth
        );
    }
    out
}

/// The plain dump's fields (units, player, contacts, events) and the report as one JSON object.
pub fn json(
    snap: &Snapshot,
    info: &MissionInfo,
    log: &EventLog,
    report: &Report,
) -> serde_json::Value {
    let units: Vec<_> = snap
        .units
        .iter()
        .map(|u| {
            let kind = match u.kind {
                UnitKind::Submarine => "submarine",
                UnitKind::Ship => "ship",
                UnitKind::Torpedo => "torpedo",
                UnitKind::Aircraft => "aircraft",
            };
            serde_json::json!({
                "id": u.id.0, "kind": kind, "side": format!("{:?}", u.side),
                "name": &*u.name, "class": &*u.class, "alive": u.alive,
                "pos": [u.position.x, u.position.y, u.position.z],
                "heading": compass_degrees(u.heading), "speed_kn": u.speed * MS_TO_KNOTS,
                "depth": -u.position.y, "pitch": u.pitch.to_degrees(),
                "integrity": u.integrity,
            })
        })
        .collect();
    let player = snap.player.as_ref().map(|p| {
        serde_json::json!({
            "id": p.id.0, "telegraph": format!("{:?}", p.telegraph),
            "course": p.ordered_course.map(f64::to_degrees),
            "keel_depth": p.keel_depth, "depth_ordered": p.ordered_depth,
            "rudder": p.rudder.to_degrees(),
            "tubes": p.tubes.iter().map(|t| serde_json::json!({
                "index": t.index, "loaded": t.loaded.as_deref(), "reload_s": t.reload_seconds,
            })).collect::<Vec<_>>(),
        })
    });
    let contacts: Vec<_> = snap
        .contacts
        .iter()
        .map(|c| {
            serde_json::json!({
                "target": c.target.0, "bearing": compass_degrees(c.bearing), "range": c.range,
            })
        })
        .collect();
    let events: Vec<_> = log
        .recent(usize::MAX)
        .map(|(tick, line)| serde_json::json!({ "t": tick.seconds(), "text": line }))
        .collect();
    serde_json::json!({
        "tick": snap.tick.0,
        "seconds": snap.tick.seconds(),
        "clock": info.clock_label(),
        "units": units,
        "player": player,
        "contacts": contacts,
        "events": events,
        "inspect": report,
    })
}

/// One sample in `format`: the text dump with the inspector's lines, or one JSON line.
pub fn sample(format: Format, state: &SimState, info: &MissionInfo, log: &EventLog) -> String {
    let snap = Snapshot::capture(state);
    let report = inspect::report(state);
    match format {
        Format::Text => {
            let mut s = crate::session::dump(&snap, info, log);
            s.push_str(&text(&report));
            s
        }
        Format::Json => format!("{}\n", json(&snap, info, log, &report)),
    }
}

/// Takes a sample every `every` ticks of a run (`Session::sampler`).
#[derive(Debug)]
pub struct Sampler {
    /// The format of each sample.
    pub format: Format,
    every: u64,
    /// The tick of the last sample taken.
    last: Option<u64>,
    /// The samples so far, in order.
    pub samples: Vec<String>,
}

impl Sampler {
    /// A sampler writing `format` every `every_ticks` ticks (0: only [`Sampler::finish`]).
    pub fn new(format: Format, every_ticks: u64) -> Self {
        Self {
            format,
            every: every_ticks,
            last: None,
            samples: Vec::new(),
        }
    }

    /// Called after a tick: samples when a multiple of the interval has been reached.
    pub fn after_tick(&mut self, state: &SimState, info: &MissionInfo, log: &EventLog) {
        let t = state.tick.0;
        if self.every > 0 && t > 0 && t.is_multiple_of(self.every) {
            self.samples.push(sample(self.format, state, info, log));
            self.last = Some(t);
        }
    }

    /// Takes the final sample unless the last tick has one already; returns the whole output
    /// (text samples are separated by a blank line).
    pub fn finish(&mut self, state: &SimState, info: &MissionInfo, log: &EventLog) -> String {
        if self.last != Some(state.tick.0) {
            self.samples.push(sample(self.format, state, info, log));
        }
        let sep = match self.format {
            Format::Text => "\n",
            Format::Json => "",
        };
        self.samples.join(sep)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::inspect::{EscortReport, GunReport, UnitReport};

    fn unit() -> UnitReport {
        UnitReport {
            id: 1,
            role: "Escort".into(),
            alive: true,
            label: "investigating : aware".into(),
            activity: "investigating",
            target: Some(9),
            goal: None,
            alerted_for: Some(12.0),
            alarm: false,
            integrity: 1.0,
            flooding: 0.0,
            fires: 0,
            escort: Some(EscortReport {
                mode: "Investigate".into(),
                target: Some(9),
                datum: [0.0; 3],
                datum_err: Some(812.4),
                plan_age: 30.0,
                fix_age: None,
                sonar: true,
                sonar_range: None,
                sonar_reading: Some((0.031, 0.04)),
                hydro_fix_age: None,
                attacks: 0,
                run: None,
            }),
            boat: None,
            zigzag: false,
            air: None,
            launchers: 2,
            charges: 20,
            guns: vec![GunReport {
                mount: 0,
                name: "Gun".into(),
                target: Some(0),
                fired: 12,
                rounds: 5,
                ready: false,
                reloading: true,
                health: 1.0,
                out_of_action: false,
            }],
        }
    }

    #[test]
    fn report_lines_are_stable() {
        let report = Report {
            tick: 0,
            seconds: 0.0,
            units: vec![unit()],
            contacts: vec![],
            torpedoes: vec![],
            shells: vec![],
            depth_charges: vec![],
        };
        let t = text(&report);
        let mut lines = t.lines();
        let ai = lines.next().unwrap();
        assert!(ai.starts_with(
            "ai 1 Escort mode=Investigate target=9 datum_err=812m plan_age=30s fix_age=-- sonar=on sonar_reading=0.031/0.040 hydro_fix_age=--"
        ));
        assert!(ai.ends_with("label=\"investigating : aware\""));
        assert_eq!(
            lines.next().unwrap(),
            "gun 1 m0 Gun target=0 fired=12 rounds=5 reloading out_of_action=false"
        );
    }
}
