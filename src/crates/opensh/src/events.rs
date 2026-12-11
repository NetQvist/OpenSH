//! The event log: what the officers report, as short lines `ROLE: text` (the HUD adds the
//! game clock). Simulation events become reports (sightings, torpedoes, damage); changes of
//! the player's ordered course, depth and telegraph seen in snapshots become the officers'
//! order echoes, and reaching an ordered depth becomes "Current depth". The wording comes
//! from the data ([`crate::messages`]); where the data has no string a fallback is used
//! and marked `fallback` below.

use std::collections::VecDeque;

use opensh_sim::snapshot::UnitView;
use opensh_sim::{
    EngineOrder, SimEvent, SimEventKind, Snapshot, TICKS_PER_SECOND, Tick, UnitId, UnitKind,
};

use crate::messages::{Messages, id};
use crate::session::periscope_depth;

/// Lines kept.
const CAPACITY: usize = 64;
/// An identical line is not repeated within this many seconds.
const REPEAT_SECONDS: u64 = 10;
/// An ordered depth counts as reached within this many metres.
const DEPTH_TOLERANCE: f64 = 1.5;
/// Ordered changes smaller than this (metres or radians-as-degrees) are not new orders.
const ORDER_EPSILON: f64 = 0.5;

const CE: &str = "CE";
const WO: &str = "WO";
const WE: &str = "WE";

/// The player's orders as last seen.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    telegraph: EngineOrder,
    course: Option<f64>,
    depth: f64,
}

/// Recent event lines, oldest first.
#[derive(Debug, Default, Clone)]
pub struct EventLog {
    lines: VecDeque<(Tick, String)>,
    messages: Messages,
    seen: Option<Seen>,
    /// Ordered depth being approached (keel depth, metres).
    pending_depth: Option<f64>,
}

fn is_player(snapshot: &Snapshot, id: UnitId) -> bool {
    snapshot.player.as_ref().is_some_and(|p| p.id == id)
}

fn unit(snapshot: &Snapshot, id: UnitId) -> Option<&UnitView> {
    snapshot.units.get(id.index()).filter(|u| u.id == id)
}

fn degrees(radians: f64) -> f64 {
    radians.to_degrees().rem_euclid(360.0)
}

/// A three-digit compass bearing (360 reads as 000).
fn bearing_text(radians: f64) -> String {
    format!("{:03}", degrees(radians).round() as u32 % 360)
}

fn say(role: &str, text: &str) -> String {
    format!("{role}: {text}")
}

impl EventLog {
    /// A log with the data's message text.
    pub fn new(messages: Messages) -> Self {
        Self {
            messages,
            ..Self::default()
        }
    }

    /// Adds a line (the text should already carry its `ROLE: ` prefix, if any).
    pub fn push(&mut self, tick: Tick, text: String) {
        if self.lines.len() == CAPACITY {
            self.lines.pop_front();
        }
        self.lines.push_back((tick, text));
    }

    /// Adds a report unless the same text was just said.
    fn report(&mut self, tick: Tick, text: String) {
        let window = REPEAT_SECONDS * u64::from(TICKS_PER_SECOND);
        if self
            .lines
            .iter()
            .rev()
            .take_while(|(t, _)| tick.0.saturating_sub(t.0) < window)
            .any(|(_, l)| *l == text)
        {
            return;
        }
        self.push(tick, text);
    }

    /// The text for an event, or `None` for events the player is not told about.
    pub fn describe(&self, event: &SimEvent, snapshot: &Snapshot) -> Option<String> {
        let m = &self.messages;
        Some(match &event.kind {
            SimEventKind::TorpedoFired { tube, shooter, .. } if is_player(snapshot, *shooter) => {
                say(
                    WE,
                    &m.line(
                        id::FIRING_TUBE,
                        "Firing tube %d, sir!",
                        &[&(tube + 1).to_string()],
                    ),
                )
            }
            SimEventKind::TorpedoHit { .. } => {
                say(WE, m.text(id::TORPEDO_IMPACT, "Torpedo Impact!"))
            }
            SimEventKind::TorpedoDud { .. } => {
                say(WE, m.text(id::TORPEDO_DUD, "Torpedo is a dud, sir!"))
            }
            SimEventKind::TorpedoRanOut { .. } => {
                say(WE, m.text(id::TORPEDO_MISSED, "Torpedo missed, sir!"))
            }
            SimEventKind::Damaged { unit, .. } if is_player(snapshot, *unit) => {
                say(CE, m.text(id::HULL_DAMAGED, "Hull damaged, sir!"))
            }
            SimEventKind::Sunk { unit } if is_player(snapshot, *unit) => {
                m.text(id::BOAT_DESTROYED, "U-Boat destroyed.").to_string()
            }
            // fallback: the data has no "target sunk" report.
            SimEventKind::Sunk { .. } => say(WO, "Target sunk, sir!"),
            SimEventKind::ContactGained { observer, target } if is_player(snapshot, *observer) => {
                self.sighting(snapshot, *target)?
            }
            _ => return None,
        })
    }

    /// The watch officer's report of a newly gained contact (ships and submarines).
    fn sighting(&self, snapshot: &Snapshot, target: UnitId) -> Option<String> {
        let (template, fallback) = match unit(snapshot, target)?.kind {
            UnitKind::Ship => (
                id::SHIP_SPOTTED,
                "Ship spotted, sir! Bearing %03d! %s range!",
            ),
            UnitKind::Submarine => (
                id::SUBMARINE_SPOTTED,
                "Submarine spotted, sir! Bearing %03d! %s range!",
            ),
            UnitKind::Torpedo => return None,
        };
        let c = snapshot.contacts.iter().find(|c| c.target == target)?;
        let range = self.messages.range_word(c.range);
        Some(say(
            WO,
            &self
                .messages
                .line(template, fallback, &[&bearing_text(c.bearing), range]),
        ))
    }

    /// Adds the lines for `events` (names and contacts from `snapshot`).
    pub fn extend(&mut self, events: &[SimEvent], snapshot: Option<&Snapshot>) {
        let Some(snapshot) = snapshot else {
            return;
        };
        for e in events {
            if let Some(text) = self.describe(e, snapshot) {
                self.report(e.tick, text);
            }
        }
    }

    /// No orders seen yet (the first [`observe`](Self::observe) only sets the baseline).
    pub fn needs_baseline(&self) -> bool {
        self.seen.is_none()
    }

    /// Compares the player's orders in `snapshot` with the last seen: new orders are echoed
    /// by the chief engineer, and an ordered depth reached is reported. Call it with every
    /// snapshot (or at least once per second and right after orders).
    pub fn observe(&mut self, snapshot: &Snapshot) {
        let Some(p) = snapshot.player.as_ref() else {
            return;
        };
        let now = Seen {
            telegraph: p.telegraph,
            course: p.ordered_course,
            depth: p.ordered_depth,
        };
        let keel = p.keel_depth;
        let periscope = periscope_depth(p);
        let Some(before) = self.seen.replace(now) else {
            return;
        };
        let tick = snapshot.tick;
        // An ordered depth where the boat already is (the sim's initial "hold") is no order.
        let depth_changed = (now.depth - before.depth).abs() > ORDER_EPSILON
            && (keel - now.depth).abs() > DEPTH_TOLERANCE;
        let telegraph_changed = now.telegraph != before.telegraph;
        let crash = depth_changed
            && telegraph_changed
            && now.telegraph == EngineOrder::Flank
            && now.depth > periscope + ORDER_EPSILON;
        if crash {
            let t = self.messages.text(id::CRASH_DIVE, "Crash dive").to_string();
            self.report(tick, say(CE, &t));
        } else if telegraph_changed {
            let t = self.telegraph_text(now.telegraph);
            self.report(tick, say(CE, &t));
        }
        if let Some(c) = now.course
            && before.course.is_none_or(|b| {
                let d = (degrees(c) - degrees(b) + 540.0).rem_euclid(360.0) - 180.0;
                d.abs() > ORDER_EPSILON
            })
        {
            // fallback: the data has no "new course" string.
            let text = format!("New course {} degrees!", bearing_text(c));
            self.report(tick, say(CE, &text));
        }
        if depth_changed {
            if !crash {
                let text = self.depth_text(now.depth, periscope);
                self.report(tick, say(CE, &text));
            }
            self.pending_depth = (now.depth > ORDER_EPSILON).then_some(now.depth);
        }
        if let Some(d) = self.pending_depth
            && (keel - d).abs() <= DEPTH_TOLERANCE
        {
            self.pending_depth = None;
            let text = self.messages.line(
                id::CURRENT_DEPTH,
                "Current depth %.0f meters",
                &[&format!("{keel:.0}")],
            );
            self.report(tick, say(CE, &text));
        }
    }

    fn telegraph_text(&self, t: EngineOrder) -> String {
        let (id, fallback) = match t {
            EngineOrder::Stop => (id::ALL_STOP, "All stop"),
            EngineOrder::Slow => (id::ALL_STOP + 1, "Ahead slow"),
            EngineOrder::OneThird => (id::ALL_STOP + 2, "Ahead one third"),
            EngineOrder::Standard => (id::ALL_STOP + 3, "Ahead standard"),
            EngineOrder::Full => (id::ALL_STOP + 4, "Ahead full"),
            EngineOrder::Flank => (id::ALL_STOP + 5, "Ahead flank"),
            EngineOrder::SlowAstern => (id::BACK_SLOW, "Back slow"),
            EngineOrder::HalfAstern => (id::BACK_SLOW + 1, "Back standard"),
            EngineOrder::FullAstern => (id::BACK_SLOW + 2, "Back full"),
        };
        self.messages.text(id, fallback).to_string()
    }

    fn depth_text(&self, ordered: f64, periscope_depth: f64) -> String {
        if ordered <= ORDER_EPSILON {
            self.messages.text(id::SURFACE, "Surface the boat").into()
        } else if (ordered - periscope_depth).abs() <= ORDER_EPSILON {
            self.messages
                .text(id::PERISCOPE_DEPTH, "Periscope depth")
                .into()
        } else {
            // fallback: the data has no "new depth" string.
            format!("New depth {ordered:.0} meters!")
        }
    }

    /// The newest `n` lines, oldest first.
    pub fn recent(&self, n: usize) -> impl Iterator<Item = &(Tick, String)> {
        self.lines.iter().skip(self.lines.len().saturating_sub(n))
    }

    /// Number of lines.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// No lines yet.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::sensors::ContactView;
    use opensh_sim::snapshot::PlayerView;

    fn snap(tick: u64, mut p: PlayerView, depth: f64, contacts: Vec<ContactView>) -> Snapshot {
        p.keel_depth = depth;
        let mut units = vec![UnitView {
            id: UnitId(0),
            kind: UnitKind::Submarine,
            side: opensh_sim::Side::Axis,
            name: "boat".into(),
            class: "c".into(),
            model: String::new(),
            position: glam::DVec3::new(0.0, -depth, 0.0),
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
            speed: 0.0,
            alive: true,
            integrity: 1.0,
        }];
        units.push(UnitView {
            id: UnitId(1),
            kind: UnitKind::Ship,
            name: "ship".into(),
            ..units[0].clone()
        });
        Snapshot {
            tick: Tick(tick),
            units,
            player: Some(p),
            contacts,
            depth_charges: Vec::new(),
        }
    }

    fn player(telegraph: EngineOrder, course: Option<f64>, depth: f64) -> PlayerView {
        PlayerView {
            id: UnitId(0),
            telegraph,
            ordered_course: course,
            ordered_depth: depth,
            rudder: 0.0,
            tubes: Vec::new(),
            ..PlayerView::default()
        }
    }

    #[test]
    fn keeps_the_newest_lines() {
        let mut log = EventLog::default();
        for i in 0..(CAPACITY + 5) {
            log.push(Tick(i as u64), format!("{i}"));
        }
        assert_eq!(log.len(), CAPACITY);
        let last: Vec<_> = log.recent(2).map(|(_, s)| s.as_str()).collect();
        assert_eq!(last, ["67", "68"]);
    }

    #[test]
    fn echoes_orders_and_reports_depth() {
        let mut log = EventLog::default();
        log.observe(&snap(0, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]));
        assert!(log.is_empty());
        let p = player(EngineOrder::Full, Some(90f64.to_radians()), 11.0);
        log.observe(&snap(1, p.clone(), 0.0, vec![]));
        let lines: Vec<_> = log.recent(9).map(|(_, s)| s.as_str()).collect();
        assert_eq!(
            lines,
            [
                "CE: Ahead full",
                "CE: New course 090 degrees!",
                "CE: Periscope depth"
            ]
        );
        // Arrived.
        log.observe(&snap(2000, p.clone(), 10.2, vec![]));
        let last = log.recent(1).next().unwrap();
        assert_eq!(last.1, "CE: Current depth 10 meters");
        log.observe(&snap(2001, p.clone(), 10.4, vec![]));
        assert_eq!(log.len(), 4);
    }

    #[test]
    fn sighting_uses_bearing_and_range_class() {
        let mut log = EventLog::default();
        let c = ContactView {
            target: UnitId(1),
            bearing: 5.0f64.to_radians(),
            range: 2500.0,
        };
        let s = snap(0, player(EngineOrder::Stop, None, 0.0), 0.0, vec![c]);
        let e = SimEvent {
            tick: Tick(0),
            kind: SimEventKind::ContactGained {
                observer: UnitId(0),
                target: UnitId(1),
            },
        };
        log.extend(&[e], Some(&s));
        assert_eq!(
            log.recent(1).next().unwrap().1,
            "WO: Ship spotted, sir! Bearing 005! Medium range!"
        );
    }
}
