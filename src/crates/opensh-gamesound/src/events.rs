//! The event log: what the officers report, as short lines `ROLE: text` (the HUD adds the
//! game clock). Simulation events become reports (sightings, torpedoes, damage); the crew's
//! acknowledgements of the player's orders (`SimEventKind::OrderAcknowledged`) become the
//! officers' order echoes, and reaching an ordered depth becomes "Current depth". Without
//! acknowledgement events (crew orders off in the simulation) the echoes come from changes
//! of the ordered telegraph, course and depth seen in snapshots. Each line is a
//! [`Report`] ([`crate::speech`]): its text comes from the data's strings, and reports with
//! a voice form are queued for the sound ([`EventLog::take_spoken`]).

use opensh_sim::sensors::decoy::DecoyRefusal;
use opensh_sim::sensors::warning::SignalTrend;
use std::collections::VecDeque;

use opensh_sim::command::Command;
use opensh_sim::damage::SystemStatus;
use opensh_sim::snapshot::UnitView;
use opensh_sim::supplies::{AirModel, SuppliesView};
use opensh_sim::{
    EngineOrder, Side, SimEvent, SimEventKind, Snapshot, TICKS_PER_SECOND, Tick, UnitId, UnitKind,
};

use crate::messages::{FloodLevel, Messages, id};
use crate::speech::{Allegiance, DeckWork, Report, Sighting, depth_order, whole_degrees};

mod observe;
mod reports;
mod status;

pub use status::{StatusReport, status_reports};

/// Lines kept.
const CAPACITY: usize = 64;
/// Spoken reports kept until taken ([`EventLog::take_spoken`]).
const SPOKEN_CAPACITY: usize = 16;
/// An ordered depth counts as reached within this many metres.
const DEPTH_TOLERANCE: f64 = 1.5;
/// Ordered changes smaller than this (metres or radians-as-degrees) are not new orders.
const ORDER_EPSILON: f64 = 0.5;
/// Share of the crush depth at which the chief engineer warns (our guess).
const CRITICAL_DEPTH_SHARE: f64 = 0.9;
/// Battery charge shares (percent) the chief engineer reports when passed downwards (our
/// choice; the data has the "Battery down to %d%%" string but no thresholds).
const BATTERY_STEPS: [u32; 3] = [30, 20, 10];
/// Fuel, compressed-air and breathing-air shares (percent) the chief engineer reports when
/// passed downwards (our choice; the data has the "... down to %d%%" strings but no
/// thresholds; mod-pack documentation, clean-room rewrite, `oae/oae-edition-manual`: the
/// engineer reports half fuel and critical fuel).
const SUPPLY_STEPS: [u32; 3] = [50, 25, 10];
/// Seconds of game time between two looks for smoke on the horizon (*our choice*).
const SMOKE_CHECK_SECONDS: f64 = 30.0;

/// The officers' report rules a data set brings (the profile's `[REPORTS]`,
/// [`set_report_rules`]); `Default` is stock: ranges as measured, no smoke report.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReportRules {
    /// Ranges reported in metres are rounded to the step of the first row whose bound
    /// (m) they do not exceed; beyond the last bound to [`Self::range_step_beyond`].
    /// Empty: rounded to the metre (stock).
    pub range_steps: Vec<(f64, f64)>,
    /// The step beyond the last bound.
    pub range_step_beyond: f64,
    /// The watch officer reports a group's smoke before its ships are in sight (`None`:
    /// never, stock).
    pub smoke: Option<SmokeRule>,
    /// The packs' visibility report in the noise meter's place: hidden while the keel is
    /// deeper than this (m; GWX about periscope depth). `None`: never hidden.
    pub visibility_hidden_below: Option<f64>,
    /// The packs' visibility report: reads "no fog" while the keel is deeper than this
    /// (m; OAE's weather meter). `None`: always the weather.
    pub visibility_clear_below: Option<f64>,
}

/// The "smoke on the horizon" report: a group of at least [`SmokeRule::group`] non-Axis
/// ships within [`CONVOY_RADIUS`] of each other, one of them within
/// [`SmokeRule::range`] of the surfaced boat but none of them a contact yet, in good
/// visibility ([`SMOKE_VISIBILITY`]); once per group.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmokeRule {
    /// How far the smoke is seen (m; *our choice*, the packs give no distance).
    pub range: f64,
    /// Ships that make a group (the packs: two).
    pub group: usize,
}

impl ReportRules {
    /// A range in metres as an officer reports it.
    pub fn round_range(&self, metres: f64) -> u32 {
        let m = metres.max(0.0);
        let step = self
            .range_steps
            .iter()
            .find(|(bound, _)| m <= *bound)
            .map_or(self.range_step_beyond, |(_, step)| *step);
        if step > 0.0 && !self.range_steps.is_empty() {
            ((m / step).round() * step) as u32
        } else {
            m.round() as u32
        }
    }
}

/// The report rules every new [`EventLog`] takes (the data set's, once
/// [`set_report_rules`] ran; stock before).
static REPORT_RULES: std::sync::RwLock<Option<ReportRules>> = std::sync::RwLock::new(None);

/// Uses `rules` for every event log made from now on (once per data set opened).
pub fn set_report_rules(rules: ReportRules) {
    if let Ok(mut r) = REPORT_RULES.write() {
        *r = Some(rules);
    }
}

fn report_rules() -> ReportRules {
    REPORT_RULES
        .read()
        .ok()
        .and_then(|r| r.clone())
        .unwrap_or_default()
}

/// A supply the captain asks the chief engineer about ([`EventLog::engineer_report`]; the
/// data's chief menu "Fuel Level", "CO2 Level" (OAE "Use of breathing cartridges"),
/// "Compressed Air Level", strings 2819, 2821, 2822).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupplyReport {
    /// Fuel left and the range at the current speed.
    Fuel,
    /// The breathing air left.
    Oxygen,
    /// The HP air left.
    CompressedAir,
}
/// m/s to knots.
const KNOTS_PER_MS: f64 = 1.943_844;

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
    /// Changes with every line added ([`EventLog::revision`]).
    revision: u64,
    messages: Messages,
    seen: Option<Seen>,
    /// Ordered depth being approached (keel depth, metres).
    pending_depth: Option<f64>,
    /// Keel depth at the last [`observe`](EventLog::observe) (metres; for the depth called
    /// every 10 m on the way).
    last_keel: Option<f64>,
    /// Per tube: reloading when last seen.
    reloading: Vec<bool>,
    /// The deck transfer was running, and the crew securing the deck, when last seen.
    deck_work: (bool, bool),
    /// Silent running when last seen.
    silent: Option<bool>,
    /// Worst compartment flooding reported.
    flooding: FloodLevel,
    /// The critical-depth warning was given (reset when shallower again).
    deep_warned: bool,
    /// The too-deep warning was given (reset when above crush depth again).
    too_deep_warned: bool,
    /// Little water under the submerged boat was reported (reset with more water).
    keel_warned: bool,
    /// Per equipment slot of the boat, the worst state reported (1 damaged, 2 destroyed;
    /// the simulation reports every further loss of health).
    equipment: std::collections::HashMap<u16, u8>,
    /// Lowest battery step reported (percent; reset when charged above it again).
    battery_warned: Option<u32>,
    /// Lowest fuel, HP-air and breathing-air steps reported ([`SUPPLY_STEPS`]).
    fuel_warned: Option<u32>,
    air_warned: Option<u32>,
    oxygen_warned: Option<u32>,
    /// The packs' oxygen model: the oxygen content (whole percent) last reported or seen
    /// ([`Report::OxygenPercent`]); `None` before the first look.
    oxygen_percent: Option<u32>,
    /// Meteorological visibility (m), `None` when unknown (counts as good).
    visibility: Option<f64>,
    /// The crew order refusal last seen.
    refusal: Option<opensh_sim::crew::CrewRefusal>,
    /// Reports added since the last [`EventLog::take_spoken`] that have a voice form.
    spoken: VecDeque<(Tick, Report)>,
    /// The data set's report rules.
    rules: ReportRules,
    /// Ships whose group's smoke was reported.
    smoke_seen: std::collections::HashSet<UnitId>,
    /// Game time (s) of the next look for smoke.
    smoke_next: f64,
    /// Night (the sun below the game's night elevation): no smoke is seen.
    night: bool,
    /// The player mans the hydrophone: the sound man's automatic contact reports pause
    /// ([`EventLog::set_player_listening`]).
    player_listening: bool,
}

/// The next [`EventLog::revision`] (process-wide, so a new log never repeats an old one's).
fn next_revision() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn is_player(snapshot: &Snapshot, id: UnitId) -> bool {
    snapshot.player.as_ref().is_some_and(|p| p.id == id)
}

fn unit(snapshot: &Snapshot, id: UnitId) -> Option<&UnitView> {
    snapshot.units.get(id.index()).filter(|u| u.id == id)
}

/// True if `id` is a unit on another side than the player's (not neutral).
/// Whose a unit is, seen from the player's side (a friend without a player).
fn allegiance(snapshot: &Snapshot, id: UnitId) -> Allegiance {
    let player = snapshot.player.as_ref().and_then(|p| unit(snapshot, p.id));
    match (unit(snapshot, id), player) {
        (Some(u), _) if u.side == Side::Neutral => Allegiance::Neutral,
        (Some(u), Some(p)) if u.side != p.side => Allegiance::Enemy,
        _ => Allegiance::Friendly,
    }
}

fn is_enemy(snapshot: &Snapshot, id: UnitId) -> bool {
    let Some(player) = snapshot.player.as_ref().and_then(|p| unit(snapshot, p.id)) else {
        return false;
    };
    unit(snapshot, id).is_some_and(|u| u.side != player.side && u.side != Side::Neutral)
}

/// Water under a submerged boat's keel below which the navigator reports it (m). *Our
/// choice.*
const KEEL_WARNING: f64 = 20.0;

/// Range out to which a star shell is seen from the bridge or the periscope (m). *Guess*:
/// a flare hundreds of metres up, at night, carries far; the watch's visual range at night
/// is shorter (our choice).
const STAR_SHELL_SEEN: f64 = 12_000.0;
/// Range within which a hedgehog salvo's splashes are heard or seen (m). *Guess.*
const HEDGEHOG_HEARD: f64 = 3_000.0;

/// An enemy torpedo is reported as incoming if it runs within this angle of the bearing to
/// the boat (radians; *our choice*, 15 degrees) ...
const INCOMING_ANGLE: f64 = 0.262;
/// ... and starts within this range (m; *guess*: what the hydrophone hears of a torpedo).
const INCOMING_HEARD: f64 = 6_000.0;
/// Visibility (m) from which a far convoy shows as smoke on the horizon (*our choice*).
const SMOKE_VISIBILITY: f64 = 10_000.0;
/// Ships within this range of each other make a group for the smoke report (m; *our
/// choice*).
const CONVOY_RADIUS: f64 = 4_000.0;

/// True if `torpedo` starts within [`INCOMING_HEARD`] of the player's boat, heading for it.
fn torpedo_incoming(snapshot: &Snapshot, torpedo: UnitId) -> bool {
    let (Some(t), Some(p)) = (
        unit(snapshot, torpedo),
        snapshot.player.as_ref().and_then(|p| unit(snapshot, p.id)),
    ) else {
        return false;
    };
    let (dx, dz) = (p.position.x - t.position.x, p.position.z - t.position.z);
    if dx.hypot(dz) > INCOMING_HEARD {
        return false;
    }
    // Engine frame: north = -Z, east = +X.
    let bearing = dx.atan2(-dz);
    let off = (bearing - t.heading + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
        - std::f64::consts::PI;
    off.abs() <= INCOMING_ANGLE
}

/// True if `torpedo` was launched by the player's boat.
fn own_torpedo(snapshot: &Snapshot, torpedo: UnitId) -> bool {
    let launcher = unit(snapshot, torpedo).and_then(|u| u.launcher);
    launcher.is_some_and(|l| is_player(snapshot, l))
}

/// Horizontal distance from the player's boat to `position` (m).
fn player_distance(snapshot: &Snapshot, position: glam::DVec3) -> Option<f64> {
    let p = snapshot.player.as_ref()?;
    let here = unit(snapshot, p.id)?.position;
    Some((position.x - here.x).hypot(position.z - here.z))
}

/// Within `range` of the player's boat.
fn near(snapshot: &Snapshot, position: glam::DVec3, range: f64) -> bool {
    player_distance(snapshot, position).is_some_and(|d| d <= range)
}

/// Within `range` and the boat can look: surfaced or at periscope depth.
fn in_sight(snapshot: &Snapshot, position: glam::DVec3, range: f64) -> bool {
    let Some(p) = snapshot.player.as_ref() else {
        return false;
    };
    let looking = p.surfaced || p.keel_depth <= opensh_sim::orders::periscope_depth(p) + 1.0;
    looking && near(snapshot, position, range)
}

/// The step of `steps` (percent, falling) that `share` has newly passed downwards, with
/// the share in percent; step 0 is empty. `warned` keeps the lowest step reported; a step
/// is armed again 5 points above it.
fn passed_step(warned: &mut Option<u32>, share: f64, steps: &[u32]) -> Option<(u32, u32)> {
    let percent = (share.clamp(0.0, 1.0) * 100.0).round() as u32;
    if let Some(w) = *warned
        && percent >= w + 5
    {
        *warned = steps.iter().copied().find(|s| percent < s + 5);
    }
    let reached = if percent == 0 {
        Some(0)
    } else {
        steps.iter().copied().rev().find(|s| percent <= *s)
    };
    let step = reached.filter(|step| warned.is_none_or(|w| *step < w))?;
    *warned = Some(step);
    Some((step, percent))
}

impl EventLog {
    /// A log with the data's message text.
    pub fn new(messages: Messages) -> Self {
        Self {
            messages,
            rules: report_rules(),
            ..Self::default()
        }
    }

    /// Replaces the report rules (tests; the game sets them with [`set_report_rules`]).
    pub fn set_rules(&mut self, rules: ReportRules) {
        self.rules = rules;
    }

    /// The data set's report rules in use.
    pub fn rules(&self) -> &ReportRules {
        &self.rules
    }

    /// Sets the visibility the watch officer sees by (m; fog and rain reduce it).
    pub fn set_visibility(&mut self, metres: f64) {
        self.visibility = Some(metres);
    }

    /// Sets whether it is night (the game's sun clock): the smoke report is by day only.
    pub fn set_night(&mut self, night: bool) {
        self.night = night;
    }

    /// The player mans the hydrophone station (`true`) or has left it: while he listens
    /// himself, the sound man makes no automatic sound-contact reports (new contacts and
    /// changed ones; *our choice*, the original's way is not observed); his alarms
    /// (pinging, depth charges, torpedoes) go on. Nothing is made up when the player leaves:
    /// the contacts gained meanwhile are reported again only when their description
    /// changes, as any held contact's.
    pub fn set_player_listening(&mut self, listening: bool) {
        self.player_listening = listening;
    }

    /// Whether the player mans the hydrophone ([`EventLog::set_player_listening`]).
    pub fn player_listening(&self) -> bool {
        self.player_listening
    }

    /// The visibility the watch officer sees by (m), if set: the mission's sea-level
    /// visibility (`opensh::sky::sensor_visibility`), also the HUD's visibility report.
    pub fn visibility(&self) -> Option<f64> {
        self.visibility
    }

    /// The message text in use.
    pub fn messages(&self) -> &Messages {
        &self.messages
    }

    /// Adds a line (the text should already carry its `ROLE: ` prefix, if any); an empty
    /// line (a line the set does not have) is dropped.
    pub fn push(&mut self, tick: Tick, text: String) {
        if text.is_empty() {
            return;
        }
        if self.lines.len() == CAPACITY {
            self.lines.pop_front();
        }
        self.lines.push_back((tick, text));
        self.revision = next_revision();
    }

    /// A number that changes whenever a line is added; two logs share it only when one is
    /// a copy of the other (the HUD lays the lines out again only on a new revision).
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Adds a report unless the same text was said within its repeat time; a report with
    /// a voice form is also queued for [`EventLog::take_spoken`].
    pub fn report(&mut self, tick: Tick, report: Report) {
        let text = report.text(&self.messages);
        let window = report.repeat_seconds() * u64::from(TICKS_PER_SECOND);
        if self
            .lines
            .iter()
            .rev()
            .take_while(|(t, _)| tick.0.saturating_sub(t.0) < window)
            .any(|(_, l)| *l == text)
        {
            return;
        }
        self.say(tick, report, text);
    }

    /// Adds a report the captain asked for, even if the same text was said just now.
    pub fn report_asked(&mut self, tick: Tick, report: Report) {
        let text = report.text(&self.messages);
        self.say(tick, report, text);
    }

    /// Logs `text` and queues the report's voice form, if it has one.
    fn say(&mut self, tick: Tick, report: Report, text: String) {
        // A line the set does not have: nothing is shown or said.
        if text.is_empty() {
            return;
        }
        self.push(tick, text);
        if report.utterance().is_some() {
            if self.spoken.len() == SPOKEN_CAPACITY {
                self.spoken.pop_front();
            }
            self.spoken.push_back((tick, report));
        }
    }

    /// The reports with a voice form added since the last call, oldest first (the sound
    /// plays them as officers' voice lines, [`crate::speech`]).
    pub fn take_spoken(&mut self) -> Vec<(Tick, Report)> {
        self.spoken.drain(..).collect()
    }

    /// Adds the lines for `events` (names and contacts from `snapshot`).
    pub fn extend(&mut self, events: &[SimEvent], snapshot: Option<&Snapshot>) {
        let Some(snapshot) = snapshot else {
            return;
        };
        for e in events {
            match e.kind {
                SimEventKind::EquipmentDamaged {
                    unit, slot, status, ..
                } if is_player(snapshot, unit) => {
                    let level = match status {
                        SystemStatus::Functional => 0,
                        SystemStatus::Damaged | SystemStatus::NotWorking => 1,
                        SystemStatus::Destroyed => 2,
                    };
                    let reported = self.equipment.entry(slot).or_insert(0);
                    if level <= *reported {
                        continue;
                    }
                    *reported = level;
                }
                SimEventKind::EquipmentRepaired { unit, slot } if is_player(snapshot, unit) => {
                    self.equipment.remove(&slot);
                }
                _ => {}
            }
            for r in self.reports_of(e, snapshot) {
                self.report(e.tick, r);
            }
            for line in self.mission_lines(e) {
                self.push(e.tick, line);
            }
        }
    }

    /// The text of an event's first report (see [`EventLog::reports_of`]).
    pub fn describe(&self, event: &SimEvent, snapshot: &Snapshot) -> Option<String> {
        self.reports_of(event, snapshot)
            .first()
            .map(|r| r.text(&self.messages))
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
mod tests;
