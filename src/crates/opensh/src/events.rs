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

use crate::messages::{FloodLevel, Messages, id};
use crate::session::periscope_depth;
use crate::voice::Report;

/// Lines kept.
const CAPACITY: usize = 64;
/// Spoken reports kept until taken ([`EventLog::take_spoken`]).
const SPOKEN_CAPACITY: usize = 16;
/// An identical line is not repeated within this many seconds.
const REPEAT_SECONDS: u64 = 10;
/// An ordered depth counts as reached within this many metres.
const DEPTH_TOLERANCE: f64 = 1.5;
/// Ordered changes smaller than this (metres or radians-as-degrees) are not new orders.
const ORDER_EPSILON: f64 = 0.5;

const CE: &str = "CE";
const WO: &str = "WO";
const WE: &str = "WE";
const SO: &str = "SO";
/// Share of the crush depth at which the chief engineer warns (our guess).
const CRITICAL_DEPTH_SHARE: f64 = 0.9;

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
    /// Per tube: reloading when last seen.
    reloading: Vec<bool>,
    /// Silent running when last seen.
    silent: Option<bool>,
    /// Worst compartment flooding reported.
    flooding: FloodLevel,
    /// The critical-depth warning was given (reset when shallower again).
    deep_warned: bool,
    /// The crew order refusal last seen.
    refusal: Option<opensh_sim::crew::CrewRefusal>,
    /// Reports added since the last [`EventLog::take_spoken`] that have a voice form.
    spoken: VecDeque<(Tick, Report)>,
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

/// The voice form of a depth order (see `EventLog::depth_text`).
fn depth_report(ordered: f64, periscope_depth: f64) -> Report {
    if ordered <= ORDER_EPSILON {
        Report::Surface
    } else if (ordered - periscope_depth).abs() <= ORDER_EPSILON {
        Report::PeriscopeDepth
    } else {
        Report::NewDepth(ordered.round() as u32)
    }
}

/// The name of a boat damage zone by index (`damage::BOAT_COMPARTMENTS`).
fn zone_name(m: &Messages, index: u8) -> String {
    opensh_sim::damage::BOAT_COMPARTMENTS
        .get(usize::from(index))
        .map_or_else(|| format!("compartment {index}"), |z| m.zone(z.name))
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

    /// The message text in use.
    pub fn messages(&self) -> &Messages {
        &self.messages
    }

    /// Adds a line (the text should already carry its `ROLE: ` prefix, if any).
    pub fn push(&mut self, tick: Tick, text: String) {
        if self.lines.len() == CAPACITY {
            self.lines.pop_front();
        }
        self.lines.push_back((tick, text));
    }

    /// Adds a report unless the same text was just said; a report with a voice form is
    /// also queued for [`EventLog::take_spoken`].
    fn report(&mut self, tick: Tick, text: String, voice: Option<Report>) {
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
        if let Some(r) = voice {
            if self.spoken.len() == SPOKEN_CAPACITY {
                self.spoken.pop_front();
            }
            self.spoken.push_back((tick, r));
        }
    }

    /// The reports with a voice form added since the last call, oldest first (the sound
    /// plays them as officers' voice lines, [`crate::voice`]).
    pub fn take_spoken(&mut self) -> Vec<(Tick, Report)> {
        self.spoken.drain(..).collect()
    }

    /// The voice form of an event's report (see [`EventLog::describe`]).
    pub fn voice_of(&self, event: &SimEvent, snapshot: &Snapshot) -> Option<Report> {
        let whole = |r: f64| degrees(r).round() as u32 % 360;
        Some(match &event.kind {
            SimEventKind::TorpedoFired { tube, shooter, .. } if is_player(snapshot, *shooter) => {
                Report::FiringTube(*tube)
            }
            SimEventKind::TorpedoHit { .. } => Report::TorpedoImpact,
            SimEventKind::TorpedoDud { .. } => Report::TorpedoDud,
            SimEventKind::TorpedoRanOut { .. } => Report::TorpedoMissed,
            SimEventKind::Damaged { unit, .. } if is_player(snapshot, *unit) => Report::HullDamaged,
            SimEventKind::Sunk { unit } if !is_player(snapshot, *unit) => Report::ShipSinking,
            SimEventKind::ContactGained { observer, target } if is_player(snapshot, *observer) => {
                if unit(snapshot, *target)?.kind != UnitKind::Ship {
                    return None;
                }
                let c = snapshot.contacts.iter().find(|c| c.target == *target)?;
                Report::ShipSpotted {
                    bearing: whole(c.bearing),
                    range: self.messages.range_class(c.range),
                }
            }
            SimEventKind::SoundContact { observer, contact } if is_player(snapshot, *observer) => {
                Report::SoundContact {
                    class: contact.class,
                    closing: contact.closing,
                    bearing: whole(contact.bearing),
                    range: contact.range,
                }
            }
            SimEventKind::Pinged { target, .. } if is_player(snapshot, *target) => Report::Pinging,
            SimEventKind::DepthChargesInWater { .. } if snapshot.player.is_some() => {
                Report::DepthCharges
            }
            SimEventKind::SystemDamaged {
                unit,
                system,
                health,
            } if is_player(snapshot, *unit) => Report::System {
                system: *system,
                destroyed: *health <= 0.0,
            },
            SimEventKind::CrushDepth { unit, .. } if is_player(snapshot, *unit) => {
                Report::TakingDamage
            }
            _ => return None,
        })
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
            SimEventKind::SoundContact { observer, contact } if is_player(snapshot, *observer) => {
                say(SO, &m.sound_contact(contact))
            }
            SimEventKind::Pinged { target, .. } if is_player(snapshot, *target) => {
                say(SO, m.text(id::PINGING, "Enemy is pinging us, sir!"))
            }
            SimEventKind::DepthChargesInWater { .. } if snapshot.player.is_some() => say(
                SO,
                m.text(id::DEPTH_CHARGES, "Depth charges in the water, sir!"),
            ),
            // fallback: the data has no sonar echo report.
            SimEventKind::SonarEcho {
                observer,
                bearing,
                range,
                ..
            } if is_player(snapshot, *observer) => say(
                SO,
                &format!(
                    "Sonar echo! Bearing {}, range {:.0} meters!",
                    bearing_text(*bearing),
                    range
                ),
            ),
            SimEventKind::Leak { unit, compartment } if is_player(snapshot, *unit) => say(
                CE,
                &m.line(
                    id::FLOODING_IN,
                    "Flooding in %s, sir!",
                    &[&zone_name(m, *compartment)],
                ),
            ),
            SimEventKind::CompartmentDestroyed { unit, compartment }
                if is_player(snapshot, *unit) =>
            {
                say(
                    CE,
                    &m.line(
                        id::NAMED_DESTROYED,
                        "%s destroyed, sir!",
                        &[&zone_name(m, *compartment)],
                    ),
                )
            }
            SimEventKind::SystemDamaged {
                unit,
                system,
                health,
            } if is_player(snapshot, *unit) => {
                let (template, fallback) = if *health <= 0.0 {
                    (id::NAMED_DESTROYED, "%s destroyed, sir!")
                } else {
                    (id::NAMED_DAMAGED, "%s damaged, sir!")
                };
                say(CE, &m.line(template, fallback, &[m.system(*system)]))
            }
            SimEventKind::CrushDepth { unit, .. } if is_player(snapshot, *unit) => {
                say(CE, m.text(id::TAKING_DAMAGE, "We're taking damage, sir!"))
            }
            SimEventKind::AircraftAttacking { target, .. } if is_player(snapshot, *target) => say(
                WO,
                m.text(id::AIRCRAFT_ATTACKING, "Enemy aircraft engaging us, sir!"),
            ),
            // fallback: the data has no report for clearing the deck before a dive.
            SimEventKind::DeckClearing { unit, seconds } if is_player(snapshot, *unit) => say(
                WO,
                &format!("Clear the deck! Gun crews below, diving in {seconds:.0} seconds!"),
            ),
            // fallback: the data has no report for an aircraft shot down.
            SimEventKind::AircraftDestroyed { by, .. }
                if by.is_some_and(|b| is_player(snapshot, b)) =>
            {
                say(WO, "Aircraft shot down, sir!")
            }
            SimEventKind::StoreHit { target, .. } if is_player(snapshot, *target) => {
                say(CE, m.text(id::TAKING_DAMAGE, "We're taking damage, sir!"))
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
            // Menu text id 811 (the data's aircraft-sighted report; no constant yet).
            UnitKind::Aircraft => (811, "Aircraft spotted, sir! Bearing %03d! %s range!"),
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
                let voice = self.voice_of(e, snapshot);
                self.report(e.tick, text, voice);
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
            self.report(tick, say(CE, &t), Some(Report::CrashDive));
        } else if telegraph_changed {
            let t = self.telegraph_text(now.telegraph);
            self.report(tick, say(CE, &t), Some(Report::Telegraph(now.telegraph)));
        }
        if let Some(c) = now.course
            && before.course.is_none_or(|b| {
                let d = (degrees(c) - degrees(b) + 540.0).rem_euclid(360.0) - 180.0;
                d.abs() > ORDER_EPSILON
            })
        {
            let text = self.messages.line(
                id::NEW_COURSE,
                "New course %03.0f degrees!",
                &[&bearing_text(c)],
            );
            let voice = Report::NewCourse(degrees(c).round() as u32 % 360);
            self.report(tick, say(CE, &text), Some(voice));
        }
        if depth_changed {
            if !crash {
                let text = self.depth_text(now.depth, periscope);
                let voice = depth_report(now.depth, periscope);
                self.report(tick, say(CE, &text), Some(voice));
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
            let voice = Report::CurrentDepth(keel.max(0.0).round() as u32);
            self.report(tick, say(CE, &text), Some(voice));
        }
        self.observe_status(snapshot);
    }

    /// Reports from the boat's state rather than from events: tubes reloaded, silent
    /// running rigged or secured, the worst flooding, nearing crush depth, a refused crew
    /// order.
    fn observe_status(&mut self, snapshot: &Snapshot) {
        let Some(p) = snapshot.player.as_ref() else {
            return;
        };
        let tick = snapshot.tick;
        let m = &self.messages;
        let mut lines = Vec::new();
        let reloading: Vec<bool> = p.tubes.iter().map(|t| t.reload_seconds > 0.0).collect();
        for (t, now) in p.tubes.iter().zip(&reloading) {
            let before = self.reloading.get(usize::from(t.index)).copied();
            if before == Some(true) && !now && t.loaded.is_some() {
                let n = (u32::from(t.index) + 1).to_string();
                lines.push((
                    say(WE, &m.line(id::TUBE_READY, "Tube %d ready, sir!", &[&n])),
                    Some(Report::TubeReady(t.index)),
                ));
            }
        }
        self.reloading = reloading;
        if let Some(before) = self.silent.replace(p.silent_running)
            && before != p.silent_running
        {
            let (text, voice) = if p.silent_running {
                (
                    m.text(id::RIG_SILENT, "Rig for silent running"),
                    Some(Report::RigSilent),
                )
            } else {
                (
                    m.text(id::SECURE_SILENT, "Secure from silent running"),
                    None,
                )
            };
            lines.push((say(CE, text), voice));
        }
        let worst = p
            .compartments
            .iter()
            .map(|c| FloodLevel::of(c.flooding, c.leaking))
            .max()
            .unwrap_or(FloodLevel::None);
        if worst > self.flooding && worst >= FloodLevel::Light {
            let slot = match worst {
                FloodLevel::Critical => 2,
                FloodLevel::Serious => 1,
                _ => 0,
            };
            let fallback = [
                "We have flooding, sir!",
                "We have heavy flooding, sir!",
                "We have critical flooding, sir!",
            ][slot];
            lines.push((
                say(CE, m.text(id::FLOODING + slot as u32, fallback)),
                Some(Report::Flooding(slot as u8)),
            ));
        }
        self.flooding = worst;
        if let Some(crush) = p.crush_depth.filter(|c| *c > 0.0) {
            let deep = p.keel_depth >= crush * CRITICAL_DEPTH_SHARE;
            if deep && !self.deep_warned {
                lines.push((
                    say(
                        CE,
                        m.text(id::CRITICAL_DEPTH, "We are closing to critical depth, sir!"),
                    ),
                    Some(Report::CriticalDepth),
                ));
            }
            // Hysteresis: warn again only after coming 10 % shallower.
            if deep {
                self.deep_warned = true;
            } else if p.keel_depth < crush * (CRITICAL_DEPTH_SHARE - 0.1) {
                self.deep_warned = false;
            }
        }
        let refusal = p.crew.as_ref().and_then(|c| c.refusal);
        if refusal != self.refusal
            && let Some(r) = refusal
        {
            lines.push((m.refusal(r).to_string(), None));
        }
        self.refusal = refusal;
        for (text, voice) in lines {
            self.report(tick, text, voice);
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
        // Keep in step with `depth_report`.
        if ordered <= ORDER_EPSILON {
            self.messages.text(id::SURFACE, "Surface the boat").into()
        } else if (ordered - periscope_depth).abs() <= ORDER_EPSILON {
            self.messages
                .text(id::PERISCOPE_DEPTH, "Periscope depth")
                .into()
        } else {
            self.messages.line(
                id::NEW_DEPTH,
                "New depth %.0f meters!",
                &[&format!("{ordered:.0}")],
            )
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
            ..UnitView::default()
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
        let spoken: Vec<_> = log.take_spoken().into_iter().map(|(_, r)| r).collect();
        assert_eq!(
            spoken,
            [
                Report::Telegraph(EngineOrder::Full),
                Report::NewCourse(90),
                Report::PeriscopeDepth,
                Report::CurrentDepth(10)
            ]
        );
        assert!(log.take_spoken().is_empty());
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
        assert_eq!(
            log.take_spoken()[0].1,
            Report::ShipSpotted {
                bearing: 5,
                range: opensh_sim::sensors::acoustic::RangeClass::Medium
            }
        );
    }
}
