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
use opensh_sim::supplies::SuppliesView;
use opensh_sim::{
    EngineOrder, Side, SimEvent, SimEventKind, Snapshot, TICKS_PER_SECOND, Tick, UnitId, UnitKind,
};

use crate::messages::{FloodLevel, Messages, id};
use crate::speech::{Allegiance, DeckWork, Report, Sighting, depth_order, whole_degrees};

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
/// Metres per nautical mile.
const METRES_PER_NM: f64 = 1852.0;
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
    messages: Messages,
    seen: Option<Seen>,
    /// Ordered depth being approached (keel depth, metres).
    pending_depth: Option<f64>,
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
    let looking = p.surfaced || p.keel_depth <= crate::session::periscope_depth(p) + 1.0;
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

    /// Sets the visibility the watch officer sees by (m; fog and rain reduce it).
    pub fn set_visibility(&mut self, metres: f64) {
        self.visibility = Some(metres);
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

    /// Adds a line (the text should already carry its `ROLE: ` prefix, if any).
    pub fn push(&mut self, tick: Tick, text: String) {
        if self.lines.len() == CAPACITY {
            self.lines.pop_front();
        }
        self.lines.push_back((tick, text));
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

    /// The reports of an event, in order (empty for events the player is not told about).
    pub fn reports_of(&self, event: &SimEvent, snapshot: &Snapshot) -> Vec<Report> {
        let player = |id: UnitId| is_player(snapshot, id);
        let one = |r: Report| vec![r];
        match &event.kind {
            SimEventKind::TorpedoFired { tube, shooter, .. } if player(*shooter) => {
                vec![Report::FiringTube(*tube), Report::TorpedoRunning]
            }
            SimEventKind::TorpedoHit { .. } => one(Report::TorpedoImpact),
            SimEventKind::TorpedoDud { .. } => one(Report::TorpedoDud),
            SimEventKind::TorpedoRanOut { .. } => one(Report::TorpedoMissed),
            // Our own torpedoes' failures (the launcher is the boat).
            SimEventKind::TorpedoPremature { torpedo, .. } if own_torpedo(snapshot, *torpedo) => {
                one(Report::TorpedoPremature)
            }
            SimEventKind::TorpedoUnderKeel { torpedo, .. } if own_torpedo(snapshot, *torpedo) => {
                one(Report::TorpedoUnderKeel)
            }
            SimEventKind::TorpedoCircling { torpedo } if own_torpedo(snapshot, *torpedo) => {
                one(Report::TorpedoCircling)
            }
            SimEventKind::Damaged { unit, .. } if player(*unit) => one(Report::HullDamaged),
            SimEventKind::Sunk { unit } if player(*unit) => one(Report::BoatDestroyed),
            SimEventKind::Sunk { unit } => one(Report::UnitDestroyed(allegiance(snapshot, *unit))),
            SimEventKind::ContactGained { observer, target } if player(*observer) => {
                self.sighting(snapshot, *target).into_iter().collect()
            }
            SimEventKind::TorpedoFired {
                shooter, torpedo, ..
            } if !player(*shooter)
                && is_enemy(snapshot, *shooter)
                && torpedo_incoming(snapshot, *torpedo) =>
            {
                one(Report::IncomingTorpedo)
            }
            SimEventKind::ContactGained { observer, target }
                if player(*target) && is_enemy(snapshot, *observer) =>
            {
                one(Report::SpottedUs)
            }
            SimEventKind::SoundContact { observer, contact } if player(*observer) => {
                one(Report::SoundContact(*contact))
            }
            SimEventKind::Pinged { target, .. } if player(*target) => one(Report::Pinging),
            SimEventKind::RadarContact { observer, contact } if player(*observer) => {
                one(Report::RadarContact {
                    bearing: whole_degrees(contact.bearing),
                    range: self.messages.range_class(contact.range),
                })
            }
            SimEventKind::RadarSignal { observer, signal } if player(*observer) => {
                one(Report::RadarSignals {
                    stronger: signal.trend == SignalTrend::Stronger,
                })
            }
            SimEventKind::DecoyLaunched { unit, .. } if player(*unit) => {
                one(Report::DeployingDecoys)
            }
            // An order the crew cannot carry out (`opensh_sim::crew::posts`).
            SimEventKind::OrderRefused { unit, reason } if player(*unit) => {
                one(Report::Refusal(*reason))
            }
            SimEventKind::DecoyRefused { unit, reason } if player(*unit) => match reason {
                DecoyRefusal::NotFitted | DecoyRefusal::NoneLeft | DecoyRefusal::Damaged => {
                    one(Report::DecoysNotAvailable)
                }
                // Surfaced or reloading: the order is not taken, nothing said.
                DecoyRefusal::Surfaced | DecoyRefusal::Reloading => Vec::new(),
            },
            SimEventKind::DepthChargesInWater { .. } if snapshot.player.is_some() => {
                one(Report::DepthCharges)
            }
            SimEventKind::SonarEcho {
                observer,
                bearing,
                range,
                ..
            } if player(*observer) => one(Report::SonarEcho {
                bearing: whole_degrees(*bearing),
                range: self.rules.round_range(*range),
            }),
            SimEventKind::Leak { unit, compartment } if player(*unit) => {
                one(Report::FloodingIn(*compartment))
            }
            // A compartment's flooding rose: the same line as its leak (said once).
            SimEventKind::FloodingChanged {
                unit, compartment, ..
            } if player(*unit) => one(Report::FloodingIn(*compartment)),
            // The boat touched the sea floor (`crate::seabed`).
            SimEventKind::SeabedContact { unit, .. } if player(*unit) => one(Report::ShallowWaters),
            SimEventKind::MineDetonated { unit, .. } if player(*unit) => one(Report::MineHit),
            SimEventKind::NetContact { unit, .. } if player(*unit) => one(Report::NetCaught),
            SimEventKind::SurvivorsLaunched { seen: true, .. } if snapshot.player.is_some() => {
                one(Report::Survivors)
            }
            SimEventKind::WeatherChanged { worse, levels } if snapshot.player.is_some() => {
                let lv = |v: i64| v.clamp(0, 3) as u8;
                vec![
                    Report::WeatherChange { worse: *worse },
                    Report::WeatherSummary {
                        fog: lv(levels.fog),
                        clouds: lv(levels.clouds),
                        precip: lv(levels.precip),
                        wind: levels.wind_speed.max(0.0).round() as u32,
                        heading: levels.wind_heading_deg.rem_euclid(360.0).round() as u32 % 360,
                    },
                ]
            }
            SimEventKind::FloodingUncontrolled { unit } if player(*unit) => {
                one(Report::FloodingUncontrolled)
            }
            SimEventKind::EquipmentDamaged {
                unit, slot, status, ..
            } if player(*unit) && *status != SystemStatus::Functional => one(Report::Equipment {
                slot: *slot,
                destroyed: *status == SystemStatus::Destroyed,
            }),
            SimEventKind::EquipmentRepaired { unit, slot } if player(*unit) => {
                one(Report::EquipmentRepaired(*slot))
            }
            // What the boat can see or hear of the escorts' work.
            SimEventKind::StarShell { position, .. }
                if in_sight(snapshot, *position, STAR_SHELL_SEEN) =>
            {
                one(Report::StarShell)
            }
            SimEventKind::HedgehogFired { position, .. }
                if near(snapshot, *position, HEDGEHOG_HEARD) =>
            {
                one(Report::Hedgehog)
            }
            // The escorts' and convoys' own decisions: nobody aboard knows them.
            SimEventKind::EscortCalled { .. }
            | SimEventKind::EscortGaveUp { .. }
            | SimEventKind::ConvoyEmergencyTurn { .. }
            | SimEventKind::ConvoyScattered { .. }
            | SimEventKind::ConvoyStraggler { .. } => {
                tracing::debug!(kind = ?event.kind, "escort or convoy event");
                Vec::new()
            }
            SimEventKind::CompartmentDestroyed { unit, compartment } if player(*unit) => {
                one(Report::CompartmentDestroyed(*compartment))
            }
            SimEventKind::SystemDamaged {
                unit,
                system,
                health,
            } if player(*unit) => one(Report::System {
                system: *system,
                destroyed: *health <= 0.0,
            }),
            SimEventKind::CrushDepth { unit, .. } if player(*unit) => one(Report::TakingDamage),
            SimEventKind::AircraftAttacking { target, .. } if player(*target) => {
                one(Report::AircraftAttacking)
            }
            SimEventKind::DeckClearing { unit, seconds } if player(*unit) => {
                one(Report::DeckClearing(seconds.max(0.0).round() as u32))
            }
            SimEventKind::DiveRefused {
                unit,
                seconds,
                crash,
            } if player(*unit) => one(Report::DiveWait {
                minutes: (seconds.max(0.0) / 60.0).ceil() as u32,
                alarm: *crash,
            }),
            // A drop on a loaded tube just springs back (observed by an agent playing the
            // original stock game, 2026-12-12); other refusals: "Transfer not possible!".
            SimEventKind::TorpedoMoveRefused { unit, reason }
                if player(*unit) && *reason != opensh_sim::weapons::TransferRefusal::Occupied =>
            {
                if *reason == opensh_sim::weapons::TransferRefusal::RoughSea
                    && self.messages.has(id::DECK_BAD_WEATHER)
                {
                    one(Report::DeckWork(DeckWork::BadWeather))
                } else {
                    one(Report::TransferNotPossible)
                }
            }
            SimEventKind::HomingTorpedoDropped { target, .. } if player(*target) => {
                one(Report::HomingTorpedoDropped)
            }
            SimEventKind::PeriscopeStopped {
                unit,
                scope,
                reason,
                refused,
            } if player(*unit) => one(Report::PeriscopeStopped {
                scope: *scope,
                reason: *reason,
                refused: *refused,
            }),
            SimEventKind::AircraftDestroyed { by, .. } if by.is_some_and(player) => {
                one(Report::AircraftShotDown)
            }
            SimEventKind::StoreHit { target, .. } if player(*target) => one(Report::TakingDamage),
            SimEventKind::ShellHit { target, .. } if player(*target) => one(Report::UnderAttack),
            SimEventKind::GunFired {
                unit: shooter,
                target: Some(target),
                ..
            } if player(*target)
                && unit(snapshot, *shooter).is_some_and(|u| u.kind == UnitKind::Ship) =>
            {
                one(Report::EnemyEngaging)
            }
            SimEventKind::Collision { a, b, .. } if player(*a) || player(*b) => {
                let other = if player(*a) { *b } else { *a };
                if unit(snapshot, other).is_some_and(|u| u.kind == UnitKind::Ship)
                    && is_enemy(snapshot, other)
                {
                    one(Report::Ramming)
                } else {
                    Vec::new()
                }
            }
            SimEventKind::OrderAcknowledged { unit, command } if player(*unit) => {
                self.order_report(command, snapshot).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    /// The crew's echo of an acknowledged order.
    fn order_report(&self, command: &Command, snapshot: &Snapshot) -> Option<Report> {
        Some(match *command {
            Command::Telegraph(t) => Report::Telegraph(t),
            Command::Speed(v) => Report::SetSpeed((v.abs() * KNOTS_PER_MS).round() as u32),
            Command::Course(c) => Report::NewCourse(whole_degrees(c)),
            Command::Rudder(r) => Report::Rudder(r.to_degrees().round() as i32),
            Command::Depth(d) => depth_order(d, snapshot.player.as_ref()?),
            Command::CrashDive => Report::CrashDive,
            Command::BlowBallast => Report::BlowBallast,
            Command::Snorkel(up) => Report::Snorkel(up),
            _ => return None,
        })
    }

    /// The text of an event's first report (see [`EventLog::reports_of`]).
    pub fn describe(&self, event: &SimEvent, snapshot: &Snapshot) -> Option<String> {
        self.reports_of(event, snapshot)
            .first()
            .map(|r| r.text(&self.messages))
    }

    /// The smoke of a group of ships beyond sight ([`SmokeRule`]): reported once per
    /// group, looked for every [`SMOKE_CHECK_SECONDS`].
    fn observe_smoke(&mut self, snapshot: &Snapshot) {
        let Some(rule) = self.rules.smoke else {
            return;
        };
        let now = snapshot.tick.seconds();
        if now < self.smoke_next {
            return;
        }
        self.smoke_next = now + SMOKE_CHECK_SECONDS;
        let Some(p) = snapshot.player.as_ref() else {
            return;
        };
        if !p.surfaced || self.visibility.is_some_and(|v| v < SMOKE_VISIBILITY) {
            return;
        }
        let ships: Vec<&UnitView> = snapshot
            .units
            .iter()
            .filter(|u| u.alive && !u.removed && u.kind == UnitKind::Ship && u.side != Side::Axis)
            .collect();
        let seen = |u: &UnitView| snapshot.contacts.iter().any(|c| c.target == u.id);
        for t in &ships {
            if self.smoke_seen.contains(&t.id)
                || player_distance(snapshot, t.position).is_none_or(|d| d > rule.range)
            {
                continue;
            }
            let group: Vec<&&UnitView> = ships
                .iter()
                .filter(|u| {
                    (u.position.x - t.position.x).hypot(u.position.z - t.position.z)
                        <= CONVOY_RADIUS
                })
                .collect();
            if group.len() < rule.group.max(1) || group.iter().any(|u| seen(u)) {
                continue;
            }
            self.smoke_seen.extend(group.iter().map(|u| u.id));
            self.report(snapshot.tick, Report::SmokeOnHorizon);
            return;
        }
    }

    /// The watch officer's report of a newly gained contact.
    fn sighting(&self, snapshot: &Snapshot, target: UnitId) -> Option<Report> {
        let kind = match unit(snapshot, target)?.kind {
            UnitKind::Ship => Sighting::Ship,
            UnitKind::Submarine => Sighting::Submarine,
            UnitKind::Aircraft => Sighting::Aircraft,
            UnitKind::Torpedo => return None,
        };
        let c = snapshot.contacts.iter().find(|c| c.target == target)?;
        Some(Report::Spotted {
            kind,
            bearing: whole_degrees(c.bearing),
            range: self.messages.range_class(c.range),
        })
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

    /// The log lines of a mission script's event (`documentation/game/patrols.md`, "Debriefing"):
    /// a mission message is the radio man's "Radio Message Received" (string 4191, the
    /// observed line) followed by its text, also from the radio man (*ours*); an objective
    /// shown is "Mission objectives: <name>" (2719), one completed or failed
    /// "<name> - Complete|Failed" (580, 581, as the debriefing lists it); the mission
    /// accomplished is "Primary Objectives Completed" (4215), failed "Mission failed" (no
    /// data string). Objective and status lines carry no officer.
    pub fn mission_lines(&self, event: &SimEvent) -> Vec<String> {
        use opensh_sim::mission::script::{MissionStatus, ObjectiveStatus};
        let m = &self.messages;
        match &event.kind {
            SimEventKind::MissionMessage { text, .. } => vec![
                format!(
                    "RA: {}",
                    m.text(id::RADIO_MESSAGE_RECEIVED, "Radio Message Received")
                ),
                format!("RA: {}", text.trim()),
            ],
            SimEventKind::ObjectiveChanged {
                name,
                status,
                shown: true,
                ..
            } => {
                let state = |i: u32, fallback: &'static str| {
                    m.text(id::OBJECTIVE_STATES + i, fallback)
                        .trim()
                        .to_string()
                };
                vec![match status {
                    ObjectiveStatus::Incomplete => format!(
                        "{}: {name}",
                        m.text(id::MISSION_OBJECTIVES, "Mission objectives").trim()
                    ),
                    ObjectiveStatus::Complete => format!("{name} - {}", state(1, "Complete")),
                    ObjectiveStatus::Failed => format!("{name} - {}", state(2, "Failed")),
                }]
            }
            SimEventKind::MissionStatusChanged { status } => match status {
                MissionStatus::Accomplished => vec![
                    m.text(id::PRIMARY_COMPLETED, "Primary Objectives Completed")
                        .trim()
                        .to_string(),
                ],
                MissionStatus::Failed => vec!["Mission failed".to_string()],
                MissionStatus::InProgress | MissionStatus::BoatLost => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// No orders seen yet (the first [`observe`](Self::observe) only sets the baseline).
    pub fn needs_baseline(&self) -> bool {
        self.seen.is_none()
    }

    /// Compares the player's orders in `snapshot` with the last seen: an ordered depth
    /// reached is reported. The crew's echo of an order comes only from the simulation's
    /// `OrderAcknowledged` (the snapshot shows an order at once, the crew answers seconds
    /// later; echoing both said the first order twice). Call it with every snapshot (or at
    /// least once per second and right after orders).
    pub fn observe(&mut self, snapshot: &Snapshot) {
        // The visibility of the simulation's weather now (the HUD's visibility report).
        if let Some(w) = &snapshot.weather {
            self.visibility = Some(w.visibility_m);
        }
        self.observe_smoke(snapshot);
        let Some(p) = snapshot.player.as_ref() else {
            return;
        };
        let now = Seen {
            telegraph: p.telegraph,
            course: p.ordered_course,
            depth: p.ordered_depth,
        };
        let keel = p.keel_depth;
        let Some(before) = self.seen.replace(now) else {
            return;
        };
        let tick = snapshot.tick;
        // An ordered depth where the boat already is (the sim's initial "hold") is no order.
        let depth_changed = (now.depth - before.depth).abs() > ORDER_EPSILON
            && (keel - now.depth).abs() > DEPTH_TOLERANCE;
        if depth_changed {
            self.pending_depth = (now.depth > ORDER_EPSILON).then_some(now.depth);
        }
        if let Some(d) = self.pending_depth
            && (keel - d).abs() <= DEPTH_TOLERANCE
        {
            self.pending_depth = None;
            self.report(tick, Report::CurrentDepth(keel.max(0.0).round() as u32));
        }
        self.observe_status(snapshot);
    }

    /// Reports from the boat's state rather than from events: tubes reloaded, silent
    /// running rigged or secured, the worst flooding, nearing and passing crush depth, the
    /// battery running down, a refused crew order.
    fn observe_status(&mut self, snapshot: &Snapshot) {
        let Some(p) = snapshot.player.as_ref() else {
            return;
        };
        let tick = snapshot.tick;
        let mut reports = Vec::new();
        let reloading: Vec<bool> = p.tubes.iter().map(|t| t.reload_seconds > 0.0).collect();
        for (t, now) in p.tubes.iter().zip(&reloading) {
            let before = self.reloading.get(usize::from(t.index)).copied();
            if before == Some(true) && !now && t.loaded.is_some() {
                reports.push(Report::TubeReady(t.index));
            }
        }
        self.reloading = reloading;
        // The packs' deck-reload lines, only where the data set has the strings.
        let deck = (p.stores.transfer.is_some(), p.stores.securing > 0.0);
        let before = std::mem::replace(&mut self.deck_work, deck);
        if self.messages.has(id::DECK_RELOADING) {
            if !before.0 && deck.0 {
                reports.push(Report::DeckWork(DeckWork::Reloading));
            } else if before.0 && !deck.0 && !deck.1 && !before.1 {
                reports.push(Report::DeckWork(DeckWork::Reloaded));
            }
            if before.1 && !deck.1 {
                reports.push(Report::DeckWork(DeckWork::CanDive));
            }
        }
        if let Some(before) = self.silent.replace(p.silent_running)
            && before != p.silent_running
        {
            reports.push(if p.silent_running {
                Report::RigSilent
            } else {
                Report::SecureSilent
            });
        }
        let worst = p
            .compartments
            .iter()
            .map(|c| FloodLevel::of(c.flooding, c.leaking))
            .max()
            .unwrap_or(FloodLevel::None);
        if worst > self.flooding && worst >= FloodLevel::Light {
            reports.push(Report::Flooding(match worst {
                FloodLevel::Critical => 2,
                FloodLevel::Serious => 1,
                _ => 0,
            }));
        }
        self.flooding = worst;
        if let Some(crush) = p.crush_depth.filter(|c| *c > 0.0) {
            let deep = p.keel_depth >= crush * CRITICAL_DEPTH_SHARE;
            if deep && !self.deep_warned {
                reports.push(Report::CriticalDepth);
            }
            // Hysteresis: warn again only after coming 10 % shallower.
            if deep {
                self.deep_warned = true;
            } else if p.keel_depth < crush * (CRITICAL_DEPTH_SHARE - 0.1) {
                self.deep_warned = false;
            }
            let too_deep = p.keel_depth >= crush;
            if too_deep && !self.too_deep_warned {
                reports.push(Report::TooDeep);
            }
            if too_deep {
                self.too_deep_warned = true;
            } else if p.keel_depth < crush * 0.95 {
                self.too_deep_warned = false;
            }
        }
        // Little water under a submerged boat: the navigator says how much (once until
        // there is more again).
        if let Some(d) = p.depth_under_keel.filter(|_| !p.surfaced) {
            if d < KEEL_WARNING && !self.keel_warned {
                reports.push(Report::DepthUnderKeel(d.max(0.0).round() as u32));
                self.keel_warned = true;
            } else if d > KEEL_WARNING * 1.5 {
                self.keel_warned = false;
            }
        }
        self.observe_battery(p.battery, &mut reports);
        if let Some(s) = p.supplies {
            self.observe_supplies(&s, &mut reports);
        }
        let refusal = p.crew.as_ref().and_then(|c| c.refusal);
        if refusal != self.refusal
            && let Some(r) = refusal
        {
            reports.push(Report::Refusal(r));
        }
        self.refusal = refusal;
        for r in reports {
            self.report(tick, r);
        }
    }

    /// Battery steps passed downwards (and empty).
    fn observe_battery(&mut self, charge: f64, reports: &mut Vec<Report>) {
        if let Some((step, percent)) = passed_step(&mut self.battery_warned, charge, &BATTERY_STEPS)
        {
            reports.push(if step == 0 {
                Report::BatteryEmpty
            } else {
                Report::BatteryLow(percent)
            });
        }
    }

    /// Fuel, HP-air and breathing-air steps passed downwards (and empty).
    fn observe_supplies(&mut self, s: &SuppliesView, reports: &mut Vec<Report>) {
        if let Some((step, percent)) = passed_step(&mut self.fuel_warned, s.fuel, &SUPPLY_STEPS) {
            reports.push(if step == 0 {
                Report::FuelEmpty
            } else {
                Report::Fuel {
                    percent,
                    range_nm: None,
                }
            });
        }
        if let Some((step, percent)) =
            passed_step(&mut self.air_warned, s.compressed_air, &SUPPLY_STEPS)
        {
            reports.push(if step == 0 {
                Report::AirEmpty
            } else {
                Report::AirLow(percent)
            });
        }
        if let Some((step, percent)) =
            passed_step(&mut self.oxygen_warned, s.oxygen_reserve, &SUPPLY_STEPS)
        {
            reports.push(if step == 0 {
                Report::OxygenOut
            } else {
                Report::OxygenLow(percent)
            });
        }
    }

    /// The chief engineer's answer when the captain asks about a supply (the chief's
    /// "Reports" menu): fuel with the range at the current speed, the breathing air or the
    /// HP air. Nothing without a player boat or supplies.
    pub fn engineer_report(&mut self, snapshot: &Snapshot, ask: SupplyReport) {
        let Some(s) = snapshot.player.as_ref().and_then(|p| p.supplies) else {
            return;
        };
        let percent = |share: f64| (share.clamp(0.0, 1.0) * 100.0).round() as u32;
        let report = match ask {
            SupplyReport::Fuel if s.fuel <= 0.0 => Report::FuelEmpty,
            SupplyReport::Fuel => Report::Fuel {
                percent: percent(s.fuel),
                range_nm: s.range.map(|r| (r / METRES_PER_NM).round() as u32),
            },
            SupplyReport::Oxygen => Report::OxygenReserve(percent(s.oxygen_reserve)),
            SupplyReport::CompressedAir => Report::AirReserve(percent(s.compressed_air)),
        };
        self.report(snapshot.tick, report);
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
            side: opensh_sim::Side::Allies,
            name: "ship".into(),
            ..units[0].clone()
        });
        Snapshot {
            tick: Tick(tick),
            units,
            player: Some(p),
            contacts,
            depth_charges: Vec::new(),
            weather: None,
            hazards: Default::default(),
            land: Vec::new(),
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
            battery: 1.0,
            ..PlayerView::default()
        }
    }

    fn event(tick: u64, kind: SimEventKind) -> SimEvent {
        SimEvent {
            tick: Tick(tick),
            kind,
        }
    }

    fn texts(log: &EventLog, n: usize) -> Vec<&str> {
        log.recent(n).map(|(_, s)| s.as_str()).collect()
    }

    #[test]
    fn mission_events_become_log_lines() {
        use opensh_sim::mission::script::{MissionStatus, ObjectiveStatus};
        let mut log = EventLog::default();
        let s = snap(1, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]);
        let objective = |status, shown| {
            event(
                1,
                SimEventKind::ObjectiveChanged {
                    objective: 0,
                    name: "Sink the battleship".into(),
                    status,
                    shown,
                },
            )
        };
        log.extend(
            &[
                event(
                    1,
                    SimEventKind::MissionMessage {
                        text: "Head home!".into(),
                        critical: false,
                    },
                ),
                objective(ObjectiveStatus::Incomplete, true),
                objective(ObjectiveStatus::Complete, false),
                objective(ObjectiveStatus::Complete, true),
                event(
                    1,
                    SimEventKind::MissionStatusChanged {
                        status: MissionStatus::Accomplished,
                    },
                ),
            ],
            Some(&s),
        );
        assert_eq!(
            texts(&log, 10),
            vec![
                "RA: Radio Message Received",
                "RA: Head home!",
                "Mission objectives: Sink the battleship",
                "Sink the battleship - Complete",
                "Primary Objectives Completed",
            ]
        );
    }

    #[test]
    fn mod_added_lines_have_their_situations() {
        let log = EventLog::default();
        let mut s = snap(1, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]);
        // An enemy torpedo 3 km north running south, at the boat; another running away.
        let torpedo = |id: u32, heading: f64| UnitView {
            id: UnitId(id),
            kind: UnitKind::Torpedo,
            side: opensh_sim::Side::Allies,
            position: glam::DVec3::new(0.0, 0.0, -3000.0),
            heading,
            alive: true,
            ..UnitView::default()
        };
        s.units.push(torpedo(2, std::f64::consts::PI));
        s.units.push(torpedo(3, 0.0));
        let fired = |t: u32| {
            event(
                1,
                SimEventKind::TorpedoFired {
                    shooter: UnitId(1),
                    torpedo: UnitId(t),
                    tube: 0,
                },
            )
        };
        assert_eq!(log.reports_of(&fired(2), &s), vec![Report::IncomingTorpedo]);
        assert!(log.reports_of(&fired(3), &s).is_empty());
        // Smoke (the packs' rule): a group of ships beyond sight is reported once; a lone
        // ship or a hazy day gives none; stock reports none.
        let mut far = snap(2, player(EngineOrder::Stop, None, 0.0), 0.0, Vec::new());
        if let Some(p) = far.player.as_mut() {
            p.surfaced = true;
        }
        far.units[1].position = glam::DVec3::new(0.0, 0.0, -20_000.0);
        let rules = ReportRules {
            smoke: Some(SmokeRule {
                range: 25_000.0,
                group: 2,
            }),
            ..ReportRules::default()
        };
        let smoke = |log: &mut EventLog, s: &Snapshot| {
            log.smoke_next = 0.0;
            log.observe(s);
            log.take_spoken()
                .iter()
                .filter(|(_, r)| *r == Report::SmokeOnHorizon)
                .count()
        };
        let mut packs = log.clone();
        packs.set_rules(rules);
        assert_eq!(smoke(&mut packs, &far), 0);
        far.units.push(UnitView {
            id: UnitId(5),
            position: glam::DVec3::new(1_000.0, 0.0, -20_000.0),
            ..far.units[1].clone()
        });
        let mut hazy = packs.clone();
        hazy.set_visibility(3_000.0);
        far.weather = None;
        assert_eq!(smoke(&mut hazy, &far), 0);
        assert_eq!(smoke(&mut log.clone(), &far), 0);
        assert_eq!(smoke(&mut packs, &far), 1);
        assert_eq!(smoke(&mut packs, &far), 0);
        assert_eq!(rules_rounding().round_range(1_234.0), 1_200);
    }

    fn rules_rounding() -> ReportRules {
        ReportRules {
            range_steps: vec![(1_000.0, 50.0), (2_000.0, 100.0)],
            range_step_beyond: 2_000.0,
            smoke: None,
        }
    }

    #[test]
    fn keeps_the_newest_lines() {
        let mut log = EventLog::default();
        for i in 0..(CAPACITY + 5) {
            log.push(Tick(i as u64), format!("{i}"));
        }
        assert_eq!(log.len(), CAPACITY);
        assert_eq!(texts(&log, 2), ["67", "68"]);
    }

    #[test]
    fn echoes_orders_and_reports_depth() {
        let mut log = EventLog::default();
        log.observe(&snap(0, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]));
        assert!(log.is_empty());
        let p = player(EngineOrder::Full, Some(90f64.to_radians()), 11.0);
        // The snapshot shows the orders at once: no echo before the crew answers.
        log.observe(&snap(1, p.clone(), 0.0, vec![]));
        assert!(log.is_empty());
        let s = snap(55, p.clone(), 0.0, vec![]);
        let ack = |command| {
            event(
                55,
                SimEventKind::OrderAcknowledged {
                    unit: UnitId(0),
                    command,
                },
            )
        };
        log.extend(
            &[
                ack(Command::Telegraph(EngineOrder::Full)),
                ack(Command::Course(90f64.to_radians())),
                ack(Command::Depth(11.0)),
            ],
            Some(&s),
        );
        log.observe(&s);
        assert_eq!(
            texts(&log, 9),
            [
                "CE: Ahead full",
                "CE: New course 090 degrees!",
                "CE: Periscope depth"
            ]
        );
        // Arrived.
        log.observe(&snap(2000, p.clone(), 10.2, vec![]));
        assert_eq!(
            log.recent(1).next().unwrap().1,
            "CE: Current depth 10 meters"
        );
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
    fn acknowledged_orders_replace_snapshot_echoes() {
        let mut log = EventLog::default();
        log.observe(&snap(0, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]));
        let s = snap(1, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]);
        let ack = |command| {
            event(
                1,
                SimEventKind::OrderAcknowledged {
                    unit: UnitId(0),
                    command,
                },
            )
        };
        log.extend(
            &[
                ack(Command::Rudder(-15f64.to_radians())),
                ack(Command::Speed(4.0)),
                ack(Command::Depth(30.0)),
                ack(Command::CrashDive),
            ],
            Some(&s),
        );
        assert_eq!(
            texts(&log, 9),
            [
                "CE: Rudder 15 degrees to port!",
                "CE: Set speed 8 knots!",
                "CE: New depth 30 meters!",
                "CE: Crash dive"
            ]
        );
        // The snapshot shows the new orders now: no second echo.
        let p = player(EngineOrder::Flank, Some(1.0), 120.0);
        log.observe(&snap(2, p, 0.0, vec![]));
        assert_eq!(log.len(), 4);
        assert_eq!(log.take_spoken().len(), 4);
    }

    #[test]
    fn periscope_depth_echo_only_for_the_exact_order() {
        let mut log = EventLog::default();
        let mut p = player(EngineOrder::Stop, None, 0.0);
        p.depths.periscope = 12.0;
        log.observe(&snap(0, p.clone(), 0.0, vec![]));
        let s = snap(1, p, 0.0, vec![]);
        let ack = |command| {
            event(
                1,
                SimEventKind::OrderAcknowledged {
                    unit: UnitId(0),
                    command,
                },
            )
        };
        // The key orders the data's depth; dial clicks beside it are depths in metres (12.4 m
        // reads "12 meters", not "Periscope depth").
        log.extend(
            &[
                ack(Command::Depth(12.0)),
                ack(Command::Depth(11.0)),
                ack(Command::Depth(12.4)),
            ],
            Some(&s),
        );
        assert_eq!(
            texts(&log, 9),
            [
                "CE: Periscope depth",
                "CE: New depth 11 meters!",
                "CE: New depth 12 meters!"
            ]
        );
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
        let gained = |observer, target| event(0, SimEventKind::ContactGained { observer, target });
        log.extend(&[gained(UnitId(0), UnitId(1))], Some(&s));
        assert_eq!(
            log.recent(1).next().unwrap().1,
            "WO: Ship spotted, sir! Bearing 005! Medium range!"
        );
        assert_eq!(
            log.take_spoken()[0].1,
            Report::Spotted {
                kind: Sighting::Ship,
                bearing: 5,
                range: opensh_sim::sensors::acoustic::RangeClass::Medium
            }
        );
        // The enemy sees us.
        log.extend(&[gained(UnitId(1), UnitId(0))], Some(&s));
        assert_eq!(
            log.recent(1).next().unwrap().1,
            "WE: We've been spotted, sir!"
        );
    }

    #[test]
    fn torpedo_fired_then_running_and_battery_steps() {
        let mut log = EventLog::default();
        let s = snap(0, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]);
        let fired = event(
            0,
            SimEventKind::TorpedoFired {
                shooter: UnitId(0),
                torpedo: UnitId(5),
                tube: 1,
            },
        );
        log.extend(&[fired], Some(&s));
        assert_eq!(
            texts(&log, 2),
            ["WE: Firing tube 2, sir!", "WE: Torpedo in the water"]
        );
        let mut log = EventLog::default();
        for (i, charge) in [0.5, 0.31, 0.29, 0.25, 0.19, 0.4, 0.28, 0.0]
            .iter()
            .enumerate()
        {
            let mut p = player(EngineOrder::Stop, None, 0.0);
            p.battery = *charge;
            log.observe(&snap(i as u64 * 1000, p, 0.0, vec![]));
        }
        assert_eq!(
            texts(&log, 9),
            [
                "CE: Battery down to 29%, sir!",
                "CE: Battery down to 19%, sir!",
                "CE: Battery down to 28%, sir!",
                "CE: Batteries empty, sir!"
            ]
        );
        assert!(
            log.take_spoken().is_empty(),
            "no voice lines for the battery"
        );
    }
}
