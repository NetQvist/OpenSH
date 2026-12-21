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
use opensh_sim::state::ShipCategory;
use opensh_sim::supplies::{AirModel, SuppliesView};
use opensh_sim::{
    EngineOrder, Side, SimEvent, SimEventKind, Snapshot, TICKS_PER_SECOND, Tick, UnitId, UnitKind,
};

use crate::messages::{Messages, id};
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

/// The officers' report rules a data set brings (the profile's `[REPORTS]`,
/// given to [`EventLog::new`]); `Default` is stock: ranges as measured, no smoke report.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReportRules {
    /// Ranges reported in metres are rounded to the step of the first row whose bound
    /// (m) they do not exceed; beyond the last bound to [`Self::range_step_beyond`].
    /// Empty: rounded to the metre (stock).
    pub range_steps: Vec<(f64, f64)>,
    /// The step beyond the last bound.
    pub range_step_beyond: f64,
    /// The watch officer reports smoke on the horizon in place of a first sighting
    /// (`None`: never, stock).
    pub smoke: Option<SmokeRule>,
    /// The packs' incoming-torpedo warning: an aircraft's homing torpedo dropped at the
    /// boat is "Incoming torpedo" (twoteam/crew_reports_spec_two_team.md 10.2 (A));
    /// `false` (stock): the drop's own line. Ship-launched torpedoes give no warning.
    pub incoming_torpedo: bool,
    /// The packs' visibility report in the noise meter's place: hidden while the keel is
    /// deeper than this (m; GWX about periscope depth). `None`: never hidden.
    pub visibility_hidden_below: Option<f64>,
    /// The packs' visibility report: reads "no fog" while the keel is deeper than this
    /// (m; OAE's weather meter). `None`: always the weather.
    pub visibility_clear_below: Option<f64>,
}

/// The packs' "smoke on the horizon" report (twoteam/crew_reports_spec_two_team.md 10.1
/// (A)): a new contact that would be "Ship spotted" is reported as smoke instead, by day,
/// with the boat surfaced, in clear weather or light fog, when the ship sails in a group of
/// at least [`SmokeRule::group`] enemy ships within `CONVOY_RADIUS` of her, and not within
/// [`SmokeRule::interval`] of the last smoke report. No range limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmokeRule {
    /// Ships that make a group (the packs' documents: two or more).
    pub group: usize,
    /// Least game seconds between two smoke reports (the profile's `SmokeInterval` hours;
    /// twoteam/crew_reports_spec_two_team.md 10.1 (A): 12 h).
    pub interval: f64,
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

pub use opensh_player::reports::SupplyReport;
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
    /// Torpedoes in the deck containers when last seen (a transfer that ends with none
    /// brought down was dropped by a dive, not finished).
    deck_torpedoes: usize,
    /// Silent running when last seen.
    silent: Option<bool>,
    /// The sea held the tube work when last seen (`StoresView::reload_held_by_sea`).
    reload_held: Option<bool>,
    /// Each compartment's flooding calls made, one bit per band (`observe::flooding_line`):
    /// entering a band clears the bands below it, an empty room all three.
    flooding: Vec<u8>,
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
    /// Men of the crew wounded or dead at the last look (`None` before the first).
    casualties: Option<usize>,
    /// Reports added since the last [`EventLog::take_spoken`] that have a voice form.
    spoken: VecDeque<(Tick, Report)>,
    /// The data set's report rules.
    rules: ReportRules,
    /// Game time (s) of the last smoke report.
    smoke_last: Option<f64>,
    /// The units the boat's senses (lookouts, radar, hydrophone) held at the last
    /// [`observe`](EventLog::observe) and at the one before: a contact is reported only
    /// when it is new to all of them (twoteam/crew_reports_spec_two_team.md 2.1 (A)).
    held: std::collections::HashSet<UnitId>,
    held_before: std::collections::HashSet<UnitId>,
    /// Night (the sun below the game's night elevation): no smoke is seen.
    night: bool,
    /// The sizes of the enemy groups known only by radio, which count in the plot as the
    /// others do ([`EventLog::set_radio_groups`]).
    radio_groups: Vec<usize>,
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
    snapshot.unit(id)
}

/// A player's sense gaining a contact: the target and the sense's rank in the order the
/// first report is taken (lookouts 0, radar 1, hydrophone 3;
/// twoteam/crew_reports_spec_two_team.md 2.3 (A)).
fn contact_gain(event: &SimEvent, snapshot: &Snapshot) -> Option<(UnitId, u8)> {
    match &event.kind {
        SimEventKind::ContactGained { observer, target } if is_player(snapshot, *observer) => {
            Some((*target, 0))
        }
        SimEventKind::RadarContact { observer, contact } if is_player(snapshot, *observer) => {
            Some((contact.target, 1))
        }
        SimEventKind::SoundContact { observer, contact } if is_player(snapshot, *observer) => {
            Some((contact.target, 3))
        }
        _ => None,
    }
}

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

/// The highest mission fog level (0 none, 1 light) in which smoke on the horizon is seen
/// (twoteam/crew_reports_spec_two_team.md 10.1 (A): "the two lowest steps").
const SMOKE_FOG_LEVEL: i64 = 1;
/// Without a weather model: the visibility (m) from which smoke is seen (*our choice*).
const SMOKE_VISIBILITY: f64 = 10_000.0;
/// Ships within this range of each other make a group for the smoke report (m; *our
/// choice*).
const CONVOY_RADIUS: f64 = 4_000.0;

/// The number of `ships` in the group of `of`: those joined to it by chains of ships within
/// [`CONVOY_RADIUS`] of each other.
fn group_size(ships: &[&UnitView], of: &UnitView) -> usize {
    let near = |a: &UnitView, b: &UnitView| {
        (a.position.x - b.position.x).hypot(a.position.z - b.position.z) <= CONVOY_RADIUS
    };
    let mut seen = vec![false; ships.len()];
    let mut stack: Vec<&UnitView> = vec![of];
    let mut count = 0;
    if let Some(i) = ships.iter().position(|u| u.id == of.id) {
        seen[i] = true;
        count = 1;
    }
    while let Some(a) = stack.pop() {
        for (i, b) in ships.iter().enumerate() {
            if !seen[i] && near(a, b) {
                seen[i] = true;
                count += 1;
                stack.push(b);
            }
        }
    }
    count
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
    /// A log with the data's message text and the data set's report rules (the profile's
    /// `[REPORTS]`; `ReportRules::default()` is stock's).
    pub fn new(messages: Messages, rules: ReportRules) -> Self {
        Self {
            messages,
            rules,
            ..Self::default()
        }
    }

    /// Replaces the report rules.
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

    /// The sizes (ships) of the enemy warship and merchant groups the radio reports hold
    /// in the contact plot: for the smoke report a group known by radio counts as a sighted
    /// one (twoteam/crew_reports_spec_two_team.md 10.1 (A)).
    pub fn set_radio_groups(&mut self, sizes: Vec<usize>) {
        self.radio_groups = sizes;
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
        // Per target newly held in this batch: the first sense in the order lookouts,
        // radar, hydrophone (and the earliest event of it).
        let mut first: std::collections::HashMap<UnitId, (u8, usize)> = Default::default();
        for (k, e) in events.iter().enumerate() {
            if let Some((target, rank)) = contact_gain(e, snapshot) {
                let best = first.entry(target).or_insert((rank, k));
                if rank < best.0 {
                    *best = (rank, k);
                }
            }
        }
        for (k, e) in events.iter().enumerate() {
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
            // One report per new contact, by the first sense that holds it
            // (twoteam/crew_reports_spec_two_team.md 2.1, 2.3 (A)).
            if let Some((target, rank)) = contact_gain(e, snapshot)
                && (self.held_before.contains(&target)
                    || first
                        .get(&target)
                        .is_some_and(|&(r, i)| (r, i) != (rank, k)))
            {
                continue;
            }
            for r in self.reports_of(e, snapshot) {
                let r = match (r, contact_gain(e, snapshot)) {
                    (
                        Report::Spotted {
                            kind: Sighting::Ship,
                            ..
                        },
                        Some((target, 0)),
                    ) if self.smoke_due(snapshot, target) => {
                        self.smoke_last = Some(snapshot.tick.seconds());
                        Report::SmokeOnHorizon
                    }
                    (r, _) => r,
                };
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
