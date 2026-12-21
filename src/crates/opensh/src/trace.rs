//! `--trace <file>`: a typed trace of a headless run as JSON Lines
//! (`documentation/game/running.md`, "Trace").
//!
//! One JSON object per line, its `type` a `header` (engine, schema, scenario, data set,
//! seed, tick length and the settings the run used), a `sample` per unit every trace
//! interval (position, heading, speed, depth, attitude, hull, flooding, helm, battery,
//! air; fields a unit lacks are left out) and an `event` per simulation event and event-log
//! line, each with `t` (game seconds from the start of the run) and `unit` (the mission's
//! unit name). The trace is built from snapshots and events only, so writing it changes
//! nothing in the run.

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use glam::DVec3;
use opensh_core::astro::UtcDateTime;
use opensh_gamesound::events::EventLog;
use opensh_sim::mission::Weather;
use opensh_sim::{SimEvent, SimEventKind, SimState, Snapshot, Tick, UnitId, UnitKind};
use serde_json::{Map, Value, json};

mod debug_text;
pub use debug_text::{debug_record, snake_case};

/// The trace format's version (the header's `schema`).
pub const SCHEMA: u32 = 1;

/// Charges launched and not yet matched to a burst that are kept (oldest dropped first).
const PENDING_CHARGES: usize = 512;

/// The `unit` of an event no unit acts in (a weather change, an event-log line without a
/// player's boat).
pub const WORLD: &str = "world";

/// What the header says of the run besides the state's settings.
#[derive(Debug, Clone, Copy)]
pub struct RunInfo<'a> {
    /// The scenario's name (the scenario file, mission or built-in scenario).
    pub scenario: &'a str,
    /// The data set's profile id (`stock`, `oae`, `gwx`, `unknown`).
    pub data_set: &'a str,
    /// The run's seed.
    pub seed: u64,
    /// The weather the run started with.
    pub weather: &'a Weather,
    /// The mission clock at the start.
    pub start: &'a UtcDateTime,
    /// The sample interval in game seconds.
    pub every: f64,
    /// The run has no sea floor (`--no-land`).
    pub no_land: bool,
}

/// The header's `settings`: the realism switches by the data's keys, the fidelity profile,
/// the escort doctrine (`escort_profile`), every switch's state and the overrides, the
/// tunable overrides, the start weather, hour and wind, whether the run has a sea floor and
/// the sample interval.
pub fn settings(state: &SimState, run: &RunInfo) -> Value {
    let fidelity = &state.fidelity;
    let switches: Map<String, Value> = fidelity
        .switches()
        .map(|(s, on)| (s.name().to_string(), Value::Bool(on)))
        .collect();
    let overrides: Map<String, Value> = fidelity
        .overrides
        .iter()
        .map(|(s, on)| (s.name().to_string(), Value::Bool(*on)))
        .collect();
    let tunables: Map<String, Value> = state
        .tunables
        .overrides()
        .map(|(t, v)| (t.def().key.to_string(), json!(v)))
        .collect();
    let realism: Map<String, Value> = opensh_sim::realism::KEYS
        .iter()
        .zip(state.effective_realism().flags())
        .map(|(k, on)| ((*k).to_string(), Value::Bool(on)))
        .collect();
    let w = run.weather;
    let s = run.start;
    json!({
        "realism": realism,
        "fidelity": fidelity.profile.name(),
        "escort_profile": fidelity.escorts.name(),
        "switches": switches,
        "switch_overrides": overrides,
        "tunables": tunables,
        "weather": {
            "fog": w.fog,
            "clouds": w.clouds,
            "precip": w.precip,
            "wind_speed": w.wind_speed,
            "wind_heading_deg": w.wind_heading_deg,
        },
        "start_hour": s.hour,
        "start_utc": format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}",
            s.year, s.month, s.day, s.hour, s.minute
        ),
        "wind": { "speed_ms": w.wind_speed, "heading_deg": w.wind_heading_deg },
        "no_land": run.no_land,
        "trace_every": run.every,
    })
}

/// The trace writer: the header, then samples and events as the run goes.
#[derive(Debug)]
pub struct Tracer<W: Write> {
    out: W,
    /// Ticks between samples (at least 1).
    every: u64,
    /// Each unit's hull as last seen (the `damage` events' `amount`).
    hull: HashMap<UnitId, f64>,
    /// What last struck each unit and who sent it (the `unit_sunk` event's `weapon` and
    /// `source`).
    struck: HashMap<UnitId, (&'static str, Option<UnitId>)>,
    /// Charges in the water: who launched them, where, set to what depth.
    charges: Vec<(UnitId, DVec3, f64)>,
    /// The launcher and set depth of the charge of the burst being written.
    burst: Option<(UnitId, f64)>,
    /// The event log's revision when last read, the tick of its newest line then and how
    /// many lines of that tick were written.
    log_seen: (u64, Tick, usize),
    /// The first write error; the rest of the trace is dropped.
    error: Option<std::io::Error>,
}

impl Tracer<std::io::BufWriter<std::fs::File>> {
    /// A trace into the file at `path` (created or replaced), sampled every `every`
    /// seconds of game time.
    pub fn create(path: &Path, every: f64) -> Result<Self> {
        let file = std::fs::File::create(path)
            .with_context(|| format!("--trace: creating {}", path.display()))?;
        Ok(Tracer::new(std::io::BufWriter::new(file), every))
    }
}

impl<W: Write> Tracer<W> {
    /// A trace into `out`, sampled every `every` seconds of game time.
    pub fn new(out: W, every: f64) -> Self {
        let ticks = (every.max(0.0) * f64::from(opensh_sim::TICKS_PER_SECOND)).round() as u64;
        Tracer {
            out,
            every: ticks.max(1),
            hull: HashMap::new(),
            struck: HashMap::new(),
            charges: Vec::new(),
            burst: None,
            log_seen: (0, Tick(0), 0),
            error: None,
        }
    }

    fn line(&mut self, value: &Value) {
        if self.error.is_some() {
            return;
        }
        let r = serde_json::to_writer(&mut self.out, value)
            .map_err(std::io::Error::from)
            .and_then(|()| self.out.write_all(b"\n"));
        if let Err(e) = r {
            self.error = Some(e);
        }
    }

    /// Writes the header line.
    pub fn header(&mut self, state: &SimState, run: &RunInfo) {
        let header = json!({
            "type": "header",
            "engine": "opensh",
            "schema": SCHEMA,
            "scenario": run.scenario,
            "data_set": run.data_set,
            "seed": run.seed,
            "tick_s": opensh_sim::DT,
            "settings": settings(state, run),
        });
        self.line(&header);
    }

    /// After a tick: its events, the event log's new lines, and the units' samples when the
    /// tick is on the sample interval.
    pub fn observe(&mut self, snap: &Snapshot, events: &[SimEvent], log: &EventLog) {
        self.events(snap, events);
        self.log_lines(snap, log);
        if snap.tick.0.is_multiple_of(self.every) {
            self.sample(snap);
        }
    }

    /// One sample line per unit.
    pub fn sample(&mut self, snap: &Snapshot) {
        for u in &snap.units {
            self.hull.entry(u.id).or_insert(u.integrity);
            let line = unit_sample(snap, u);
            self.line(&line);
        }
    }

    /// One event line per simulation event.
    pub fn events(&mut self, snap: &Snapshot, events: &[SimEvent]) {
        for e in events {
            self.note(snap, e);
            let line = self.event_record(snap, e);
            self.line(&line);
        }
    }

    /// The event log's lines added since the last call, as `crew_message` events.
    pub fn log_lines(&mut self, snap: &Snapshot, log: &EventLog) {
        let (revision, last, written) = self.log_seen;
        if log.revision() == revision {
            return;
        }
        let player = snap
            .player
            .as_ref()
            .and_then(|p| snap.unit(p.id))
            .map_or_else(|| Value::from(WORLD), |u| Value::from(&*u.name));
        let mut lines = Vec::new();
        // Lines come in time order: those of the newest tick written before are skipped by
        // their count.
        let (mut at_last, mut newest) = (0, (last, written));
        for (t, text) in log.recent(log.len()) {
            if *t < last {
                continue;
            }
            if *t == last {
                at_last += 1;
                if at_last <= written {
                    continue;
                }
            }
            lines.push(json!({
                "type": "event",
                "t": game_seconds(*t),
                "kind": "crew_message",
                "unit": player,
                "text": text,
            }));
            newest = if *t == newest.0 {
                (*t, newest.1 + 1)
            } else {
                (*t, 1)
            };
        }
        self.log_seen = (log.revision(), newest.0, newest.1);
        for l in &lines {
            self.line(l);
        }
    }

    /// Ends the trace: flushes it and gives the first write error.
    pub fn finish(mut self) -> std::io::Result<W> {
        if let Some(e) = self.error.take() {
            return Err(e);
        }
        self.out.flush()?;
        Ok(self.out)
    }

    /// Remembers what an event tells later events: what struck whom and who sent it, the
    /// charges launched, the launcher of a burst.
    fn note(&mut self, snap: &Snapshot, e: &SimEvent) {
        use SimEventKind as K;
        self.burst = None;
        let launcher = |torpedo: UnitId| snap.unit(torpedo).and_then(|t| t.launcher);
        let mut hit = |unit: UnitId, weapon: &'static str, source: Option<UnitId>| {
            self.struck.insert(unit, (weapon, source));
        };
        match &e.kind {
            K::TorpedoHit {
                torpedo, target, ..
            } => hit(*target, "torpedo", launcher(*torpedo)),
            K::AirTorpedoHit {
                aircraft, target, ..
            } => hit(*target, "air_torpedo", Some(*aircraft)),
            K::HomingTorpedoHit { target, .. } => hit(*target, "air_torpedo", None),
            K::ShellHit {
                shooter, target, ..
            } => hit(*target, "gunfire", Some(*shooter)),
            K::LandShellHit { target, .. } => hit(*target, "coastal_gunfire", None),
            K::StoreHit {
                aircraft, target, ..
            } => hit(*target, "air_attack", Some(*aircraft)),
            K::MineDetonated { unit, .. } => hit(*unit, "mine", None),
            K::Collision { a, b, .. } => {
                hit(*a, "collision", Some(*b));
                hit(*b, "collision", Some(*a));
            }
            K::CrushDepth { unit, .. } => hit(*unit, "crush_depth", None),
            K::SeabedContact {
                unit,
                damaged: true,
                ..
            } => hit(*unit, "grounding", None),
            K::CargoExploded { unit, .. } => hit(*unit, "cargo_explosion", None),
            K::FireStarted { unit, .. } => {
                self.struck.entry(*unit).or_insert(("fire", None));
            }
            K::DepthChargeDetonated {
                position, range, ..
            } => {
                self.burst = self.charge_owner(*position);
                let owner = self.burst.map(|(o, _)| o);
                for u in snap.units.iter().filter(|u| u.alive) {
                    if u.position.distance(*position) <= *range {
                        self.struck.insert(u.id, ("depth_charge", owner));
                    }
                }
            }
            K::DepthChargeLaunched {
                escort,
                position,
                depth,
            } => {
                if self.charges.len() == PENDING_CHARGES {
                    self.charges.remove(0);
                }
                self.charges.push((*escort, *position, *depth));
            }
            _ => {}
        }
    }

    /// The launcher and set depth of the charge that burst at `position`: the pending charge
    /// nearest across the sea and in set depth (charges sink about where they enter), taken
    /// off the list.
    fn charge_owner(&mut self, position: DVec3) -> Option<(UnitId, f64)> {
        let misfit = |&(_, p, depth): &(UnitId, DVec3, f64)| {
            (p.x - position.x).hypot(p.z - position.z) + (depth + position.y).abs()
        };
        let (i, _) = self
            .charges
            .iter()
            .enumerate()
            .min_by(|a, b| misfit(a.1).total_cmp(&misfit(b.1)))?;
        let (owner, _, depth) = self.charges.remove(i);
        Some((owner, depth))
    }

    /// The event's line. Every event has a `unit`: the unit that acts, for hits, damage and
    /// sinking the unit hit (`source` then the shooter), [`WORLD`] where no unit acts.
    fn event_record(&mut self, snap: &Snapshot, e: &SimEvent) -> Value {
        use SimEventKind as K;
        let name = |id: UnitId| unit_name(snap, id);
        let torpedo_type = |id: UnitId| {
            snap.unit(id)
                .map_or_else(|| name(id), |t| Value::from(&*t.class))
        };
        let mut rec = Map::new();
        rec.insert("type".into(), "event".into());
        rec.insert("t".into(), json!(game_seconds(e.tick)));
        rec.insert("unit".into(), WORLD.into());
        let mut put = |k: &str, v: Value| {
            rec.insert(k.into(), v);
        };
        match &e.kind {
            K::ContactGained { observer, target } | K::ContactLost { observer, target } => {
                let gained = matches!(e.kind, K::ContactGained { .. });
                put(
                    "kind",
                    (if gained {
                        "contact_gained"
                    } else {
                        "contact_lost"
                    })
                    .into(),
                );
                put("unit", name(*observer));
                put("target", name(*target));
                if let (Some(a), Some(b)) = (snap.unit(*observer), snap.unit(*target)) {
                    put(
                        "range_m",
                        json!(round(a.position.distance(b.position), 1e3)),
                    );
                }
            }
            K::DepthChargeLaunched {
                escort,
                position,
                depth,
            } => {
                put("kind", "charge_launched".into());
                put("unit", name(*escort));
                put_position(&mut put, *position);
                put("set_depth_m", json!(depth));
            }
            K::DepthChargeDetonated {
                position,
                strength,
                range,
            } => {
                put("kind", "charge_detonated".into());
                if let Some((owner, set_depth)) = self.burst {
                    put("unit", name(owner));
                    put("set_depth_m", json!(set_depth));
                }
                put_position(&mut put, *position);
                put("depth_m", json!(round(-position.y, 1e3)));
                if let Some(p) = snap.player.as_ref().and_then(|p| snap.unit(p.id)) {
                    put(
                        "distance_m",
                        json!(round(p.position.distance(*position), 1e3)),
                    );
                    put("target", Value::from(&*p.name));
                }
                put("strength", json!(strength));
                put("range_m", json!(range));
            }
            K::TorpedoFired {
                shooter,
                torpedo,
                tube,
                ..
            } => {
                put("kind", "torpedo_fired".into());
                put("unit", name(*shooter));
                put("torpedo", torpedo_type(*torpedo));
                put("tube", json!(tube));
            }
            K::TorpedoHit {
                torpedo, target, ..
            }
            | K::TorpedoDud { torpedo, target } => {
                let hit = matches!(e.kind, K::TorpedoHit { .. });
                put(
                    "kind",
                    (if hit { "torpedo_hit" } else { "torpedo_dud" }).into(),
                );
                put("unit", name(*target));
                if let Some(launcher) = snap.unit(*torpedo).and_then(|t| t.launcher) {
                    put("source", name(launcher));
                }
                put("torpedo", torpedo_type(*torpedo));
                if let K::TorpedoHit { position, .. } = &e.kind {
                    put_position(&mut put, *position);
                }
            }
            K::ShellHit {
                shooter,
                target,
                position,
                ..
            } => {
                put("kind", "shell_hit".into());
                put("unit", name(*target));
                put("source", name(*shooter));
                put_position(&mut put, *position);
            }
            K::Damaged { unit, integrity } => {
                let before = self.hull.insert(*unit, *integrity).unwrap_or(1.0);
                put("kind", "damage".into());
                put("unit", name(*unit));
                put("zone_or_room", "hull".into());
                put("amount", json!((before - integrity).max(0.0)));
                put("hull", json!(integrity));
            }
            K::CompartmentDamaged { unit, compartment } => {
                put("kind", "damage".into());
                put("unit", name(*unit));
                let room = snap
                    .player
                    .as_ref()
                    .filter(|p| p.id == *unit)
                    .and_then(|p| p.compartments.get(usize::from(*compartment)));
                match room {
                    Some(c) => {
                        put("zone_or_room", c.name.into());
                        put("amount", json!(c.damage));
                    }
                    None => put("zone_or_room", format!("compartment {compartment}").into()),
                }
            }
            K::SystemDamaged {
                unit,
                system,
                health,
            } => {
                put("kind", "damage".into());
                put("unit", name(*unit));
                put("zone_or_room", snake_case(&format!("{system:?}")).into());
                put("amount", json!(1.0 - health));
            }
            K::EquipmentDamaged {
                unit,
                slot,
                status,
                health,
            } => {
                put("kind", "damage".into());
                put("unit", name(*unit));
                put("zone_or_room", format!("equipment {slot}").into());
                put("amount", json!(1.0 - health));
                put("status", snake_case(&format!("{status:?}")).into());
            }
            K::Sunk { unit } => {
                put("kind", "unit_sunk".into());
                put("unit", name(*unit));
                let loss = snap.unit(*unit).and_then(|u| u.loss);
                let struck = self.struck.get(unit).copied();
                put("cause", sink_cause(loss, struck.map(|(w, _)| w)).into());
                if let Some((weapon, source)) = struck {
                    put("weapon", weapon.into());
                    if let Some(source) = source {
                        put("source", name(source));
                    }
                }
                if let Some(loss) = loss {
                    put("loss", snake_case(&format!("{loss:?}")).into());
                }
            }
            K::Attention {
                boat,
                reason,
                max_compression,
            } => {
                put("kind", "compression_drop".into());
                put("unit", name(*boat));
                put("to", json!(max_compression));
                let (reason, detail) = debug_record(&format!("{reason:?}"), &|n| name(UnitId(n)));
                put("reason", reason.into());
                if !detail.is_empty() {
                    put("detail", Value::Object(detail));
                }
            }
            other => {
                let (kind, fields) = debug_record(&format!("{other:?}"), &|n| name(UnitId(n)));
                put("kind", kind.into());
                let who = [
                    "unit", "observer", "escort", "shooter", "aircraft", "boat", "by",
                ]
                .iter()
                .find_map(|k| fields.get(*k).cloned());
                if let Some(who) = who {
                    put("unit", who);
                }
                for (k, v) in fields {
                    if k != "type" && k != "t" && k != "kind" {
                        put(&k, v);
                    }
                }
            }
        }
        Value::Object(rec)
    }
}

/// The `unit_sunk` event's `cause`: how the unit went down (`break` for a broken hull,
/// `flooding` for a ship that foundered, plunged or capsized, `explosion` after a cargo
/// explosion, `fire` after a fire with nothing striking it later, else `unknown`).
fn sink_cause(loss: Option<opensh_sim::damage::LossMode>, weapon: Option<&str>) -> &'static str {
    use opensh_sim::damage::LossMode as L;
    match (loss, weapon) {
        (Some(L::Break), _) => "break",
        (Some(_), _) => "flooding",
        (None, Some("cargo_explosion")) => "explosion",
        (None, Some("fire")) => "fire",
        _ => "unknown",
    }
}

/// A mission-frame point in the trace's frame: `x` east, `y` north, `z` up (metres; the
/// mission frame's `-z` is north and its `y` up).
pub fn trace_frame(p: DVec3) -> [f64; 3] {
    [p.x, -p.z, p.y]
}

/// A tick as game seconds from the start (the tick over the tick rate: 0.05 s steps
/// written as such, `4.8` rather than `4.800000000000001`).
fn game_seconds(tick: Tick) -> f64 {
    tick.0 as f64 / f64::from(opensh_sim::TICKS_PER_SECOND)
}

/// A unit's mission name (`unit <n>` for a unit the snapshot does not hold).
fn unit_name(snap: &Snapshot, id: UnitId) -> Value {
    snap.unit(id).map_or_else(
        || format!("unit {}", id.0).into(),
        |u| Value::from(&*u.name),
    )
}

/// `value` rounded to `1 / scale` (millimetres, thousandths of a degree).
fn round(value: f64, scale: f64) -> f64 {
    (value * scale).round() / scale
}

/// A mission-frame point as the record's `x`, `y`, `z` in the trace's frame.
fn put_position(put: &mut impl FnMut(&str, Value), p: DVec3) {
    let [x, y, z] = trace_frame(p);
    put("x", json!(round(x, 1e3)));
    put("y", json!(round(y, 1e3)));
    put("z", json!(round(z, 1e3)));
}

/// A unit's sample line.
fn unit_sample(snap: &Snapshot, u: &opensh_sim::snapshot::UnitView) -> Value {
    let deg = |r: f64| round(r.to_degrees(), 1e3);
    let mut s = Map::new();
    s.insert("type".into(), "sample".into());
    s.insert("t".into(), json!(game_seconds(snap.tick)));
    s.insert("unit".into(), Value::from(&*u.name));
    let [x, y, z] = trace_frame(u.position);
    s.insert("x".into(), json!(round(x, 1e3)));
    s.insert("y".into(), json!(round(y, 1e3)));
    s.insert("z".into(), json!(round(z, 1e3)));
    s.insert(
        "heading_deg".into(),
        json!(round(u.heading.to_degrees().rem_euclid(360.0), 1e3)),
    );
    s.insert(
        "speed_kn".into(),
        json!(round(u.speed / opensh_core::units::KNOT, 1e3)),
    );
    let hulled = matches!(u.kind, UnitKind::Ship | UnitKind::Submarine);
    let player = snap.player.as_ref().filter(|p| p.id == u.id);
    if let Some(p) = player {
        s.insert("depth_m".into(), json!(round(p.keel_depth, 1e3)));
    } else if matches!(u.kind, UnitKind::Submarine | UnitKind::Torpedo) {
        s.insert("depth_m".into(), json!(round(-u.position.y, 1e3)));
    }
    s.insert("pitch_deg".into(), json!(deg(u.pitch)));
    s.insert("roll_deg".into(), json!(deg(u.roll)));
    if hulled {
        s.insert("hull".into(), json!(u.integrity));
        s.insert("rudder_deg".into(), json!(deg(u.rudder)));
    }
    if u.kind == UnitKind::Submarine {
        s.insert("planes_deg".into(), json!(deg(u.planes[1])));
        s.insert("bow_planes_deg".into(), json!(deg(u.planes[0])));
    }
    s.insert("alive".into(), Value::Bool(u.alive));
    if let Some(p) = player {
        let flood: Map<String, Value> = p
            .compartments
            .iter()
            .map(|c| (c.name.to_string(), json!(c.flooding)))
            .collect();
        if !flood.is_empty() {
            s.insert("flood".into(), Value::Object(flood));
        }
        s.insert(
            "telegraph".into(),
            snake_case(&format!("{:?}", p.telegraph)).into(),
        );
        s.insert("battery".into(), json!(p.battery));
        if let Some(sup) = &p.supplies {
            s.insert("air".into(), json!(sup.oxygen_reserve));
        }
    }
    Value::Object(s)
}

#[cfg(test)]
mod tests;
