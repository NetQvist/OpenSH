//! Data roots, scenario loading and the scripted tick loop shared by headless runs and
//! tests.

use std::fmt::Write as _;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use opensh_core::astro::{JulianDay, UtcDateTime};
use opensh_sim::mission::{self, Scenario};
use opensh_sim::state::ClassParams;
use opensh_sim::{Order, SimEvent, SimState, Snapshot, TICKS_PER_SECOND, Tick, UnitKind, step};
use opensh_vfs::Vfs;

use crate::controls::{FireControl, Instruments, PERISCOPE_DEPTH, to_command};
use crate::events::EventLog;
use crate::script::ScriptEntry;

/// What the game needs to know about the mission besides the simulation state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MissionInfo {
    /// Mission start (UTC).
    pub start: UtcDateTime,
    /// Latitude and longitude (degrees) of the mission frame's origin.
    pub origin_lat_lon: (f64, f64),
    /// The player's boat class data.
    pub boat: BoatData,
}

/// Static data of the player's boat class, read once at load (snapshots carry no class
/// parameters).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoatData {
    /// Keel depth when surfaced, metres: the reference point (body position) is at sea level
    /// then, so keel depth = reference depth + this.
    pub surface_keel: f64,
    /// Periscope depth (keel depth, metres).
    pub periscope_depth: f64,
}

impl Default for BoatData {
    fn default() -> Self {
        Self {
            surface_keel: 0.0,
            periscope_depth: PERISCOPE_DEPTH,
        }
    }
}

/// Height of the periscope head above the water at periscope depth (our estimate, metres).
const PERISCOPE_HEAD_ABOVE_WATER: f64 = 1.0;

impl BoatData {
    /// For the player's boat of `state` (defaults when there is none or it is not a
    /// submarine).
    pub fn of(state: &SimState) -> Self {
        match state.player().map(|p| &state.class_of(p).params) {
            Some(ClassParams::Submarine(p)) => Self {
                surface_keel: p.depths.surface,
                periscope_depth: p.depths.periscope,
            },
            _ => Self::default(),
        }
    }

    /// Keel depth (what the depth gauge shows) for a reference-point depth.
    pub fn keel_depth(&self, reference_depth: f64) -> f64 {
        reference_depth + self.surface_keel
    }

    /// Height of the periscope head above the reference point: about 1 m above the water
    /// at periscope depth.
    pub fn periscope_height(&self) -> f64 {
        self.periscope_depth - self.surface_keel + PERISCOPE_HEAD_ABOVE_WATER
    }
}

impl MissionInfo {
    /// From a loaded scenario.
    pub fn of(scenario: &Scenario) -> Result<Self> {
        let (y, mo, d, h, mi, s) = scenario.start_utc;
        let narrow = |v: u32| u8::try_from(v).unwrap_or(u8::MAX);
        let start = UtcDateTime::new(y, narrow(mo), narrow(d), narrow(h), narrow(mi), s as f64)
            .ok_or_else(|| anyhow!("invalid mission start {:?}", scenario.start_utc))?;
        Ok(Self {
            start,
            origin_lat_lon: scenario.origin_lat_lon,
            boat: BoatData::of(&scenario.state),
        })
    }

    /// The UTC time `seconds` after the start.
    pub fn time_at(&self, seconds: f64) -> UtcDateTime {
        self.julian_at(seconds).to_utc()
    }

    /// The Julian Day `seconds` after the start.
    pub fn julian_at(&self, seconds: f64) -> JulianDay {
        self.start.julian_day().add_seconds(seconds.floor() as i64)
    }

    /// The start date as `YYYYMMDD` (for unit equipment dates).
    pub fn date_yyyymmdd(&self) -> u32 {
        let s = self.start;
        (s.year.max(0) as u32) * 10_000 + u32::from(s.month) * 100 + u32::from(s.day)
    }
}

/// Opens the data roots: `--data` values (later overlay earlier), else `OPENSH_DATA`.
pub fn open_vfs(roots: &[PathBuf]) -> Result<Vfs> {
    let mut roots = roots.to_vec();
    if roots.is_empty() {
        match std::env::var_os("OPENSH_DATA") {
            Some(r) => roots.push(PathBuf::from(r)),
            None => bail!("no data root: pass --data <dir> or set OPENSH_DATA"),
        }
    }
    Vfs::new(roots).context("opening data roots")
}

/// Loads a mission by virtual path, or the built-in slice scenario.
pub fn load_scenario(vfs: &Vfs, mission: Option<&str>, seed: u64) -> Result<Scenario> {
    let scenario = match mission {
        Some(path) => mission::load_mission(vfs, path, seed),
        None => mission::slice_scenario(vfs, seed),
    };
    let scenario = scenario.with_context(|| match mission {
        Some(p) => format!("loading mission {p}"),
        None => "building the slice scenario".to_string(),
    })?;
    tracing::info!(
        "scenario `{}`: {} units, {:?}",
        scenario.title,
        scenario.state.units.len(),
        scenario.report
    );
    if scenario.state.player().is_none() {
        tracing::warn!("the scenario has no player boat");
    }
    Ok(scenario)
}

/// A running simulation with its mission info, fire control and event log, stepped
/// directly (headless runs and tests; window mode uses [`crate::sim_thread`]).
#[derive(Debug)]
pub struct Session {
    /// The simulation.
    pub state: SimState,
    /// Mission info.
    pub info: MissionInfo,
    /// Torpedo settings for scripted fire orders.
    pub fire: FireControl,
    /// What happened.
    pub log: EventLog,
    /// Every event so far.
    pub events: Vec<SimEvent>,
}

impl Session {
    /// A session from a scenario.
    pub fn new(scenario: Scenario) -> Result<Self> {
        let info = MissionInfo::of(&scenario)?;
        Ok(Self {
            state: scenario.state,
            info,
            fire: FireControl::default(),
            log: EventLog::default(),
            events: Vec::new(),
        })
    }

    /// Runs `ticks` ticks, giving the scripted orders at their ticks (entries before the
    /// current tick are given at once). `view_bearing` gives the default torpedo course
    /// (compass radians) for fire orders without one, from the snapshot at that moment.
    pub fn run(
        &mut self,
        script: &[ScriptEntry],
        ticks: u64,
        view_bearing: impl Fn(&Snapshot) -> f64,
    ) {
        let end = self.state.tick.0 + ticks;
        let mut next = script.partition_point(|e| e.at < self.state.tick);
        // Entries already due (e.g. a script for a session that ran before) go first.
        let mut due: Vec<ScriptEntry> = script[..next].to_vec();
        let mut tick_events = Vec::new();
        while self.state.tick.0 < end {
            while next < script.len() && script[next].at <= self.state.tick {
                due.push(script[next]);
                next += 1;
            }
            let orders = if due.is_empty() {
                Vec::new()
            } else {
                self.orders(&due, &view_bearing)
            };
            due.clear();
            tick_events.clear();
            step(&mut self.state, &orders, &mut tick_events);
            if !tick_events.is_empty() {
                let snap = Snapshot::capture(&self.state);
                self.log.extend(&tick_events, Some(&snap));
                self.events.append(&mut tick_events);
            }
        }
    }

    /// The orders for scripted actions given now.
    fn orders(
        &mut self,
        due: &[ScriptEntry],
        view_bearing: &impl Fn(&Snapshot) -> f64,
    ) -> Vec<Order> {
        let snap = Snapshot::capture(&self.state);
        let view_bearing = view_bearing(&snap);
        let Some(player) = snap.player.as_ref() else {
            tracing::warn!("scripted orders ignored: no player boat");
            return Vec::new();
        };
        let body = &self.state.bodies[player.id.index()];
        let at = Instruments {
            player,
            heading: body.heading,
            depth: self.info.boat.keel_depth(body.depth()),
            periscope_depth: self.info.boat.periscope_depth,
            view_bearing,
        };
        due.iter()
            .filter_map(|e| {
                let command = to_command(e.action, &at, &self.fire);
                if command.is_none() {
                    tracing::warn!("scripted order {:?} has no effect", e.action);
                }
                command.map(|command| Order {
                    unit: player.id,
                    command,
                })
            })
            .collect()
    }

    /// A text dump of the current state (for tests and comparisons).
    pub fn dump(&self) -> String {
        dump(&Snapshot::capture(&self.state), &self.info, &self.log)
    }
}

/// Formats a UTC time as `YYYY-MM-DD HH:MM:SS`.
pub fn format_utc(t: &UtcDateTime) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.year,
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second.floor() as u32
    )
}

/// Formats seconds as `H:MM:SS`.
pub fn format_elapsed(seconds: f64) -> String {
    let s = seconds.max(0.0).floor() as u64;
    format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

/// A text dump of a snapshot: time, every unit, the player's instruments, contacts and the
/// event log. One item per line, stable formatting.
pub fn dump(snap: &Snapshot, info: &MissionInfo, log: &EventLog) -> String {
    let seconds = snap.tick.seconds();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "tick {} ({} s), {} UTC",
        snap.tick.0,
        seconds,
        format_utc(&info.time_at(seconds))
    );
    for u in &snap.units {
        let kind = match u.kind {
            UnitKind::Submarine => "submarine",
            UnitKind::Ship => "ship",
            UnitKind::Torpedo => "torpedo",
        };
        let _ = writeln!(
            out,
            "unit {} {kind} {:?} \"{}\" ({}) alive={} pos=({:.1}, {:.1}, {:.1}) heading={:.1} speed={:.2}kn depth={:.1} integrity={:.2}",
            u.id.0,
            u.side,
            u.name,
            u.class,
            u.alive,
            u.position.x,
            u.position.y,
            u.position.z,
            u.heading.to_degrees().rem_euclid(360.0),
            u.speed * MS_TO_KNOTS,
            -u.position.y,
            u.integrity
        );
    }
    if let Some(p) = &snap.player {
        let _ = writeln!(
            out,
            "player unit {} telegraph={:?} course={} keel_depth={:.1} depth_ordered={:.1} rudder={:.1}",
            p.id.0,
            p.telegraph,
            p.ordered_course
                .map_or("none".into(), |c| format!("{:.1}", c.to_degrees())),
            snap.units
                .get(p.id.index())
                .map_or(0.0, |u| info.boat.keel_depth(-u.position.y)),
            p.ordered_depth,
            p.rudder.to_degrees()
        );
        for t in &p.tubes {
            let _ = writeln!(
                out,
                "tube {} loaded={} reload={:.0}s",
                t.index,
                t.loaded.as_deref().unwrap_or("-"),
                t.reload_seconds
            );
        }
    }
    for c in &snap.contacts {
        let _ = writeln!(
            out,
            "contact unit {} bearing={:.1} range={:.0}m",
            c.target.0,
            c.bearing.to_degrees().rem_euclid(360.0),
            c.range
        );
    }
    for (tick, line) in log.recent(usize::MAX) {
        let _ = writeln!(out, "event {:.1}s {line}", tick.seconds());
    }
    out
}

/// Metres per second to knots.
pub const MS_TO_KNOTS: f64 = 3600.0 / 1852.0;

/// Seconds for `ticks` ticks.
pub fn ticks_to_seconds(ticks: u64) -> f64 {
    Tick(ticks).seconds()
}

/// Ticks for `seconds` (rounded down).
pub fn seconds_to_ticks(seconds: f64) -> u64 {
    (seconds.max(0.0) * f64::from(TICKS_PER_SECOND)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_formatting() {
        let info = MissionInfo {
            start: UtcDateTime::new(1941, 6, 1, 23, 59, 0.0).unwrap(),
            origin_lat_lon: (50.0, -20.0),
            boat: BoatData::default(),
        };
        assert_eq!(format_utc(&info.time_at(90.0)), "1941-06-02 00:00:30");
        assert_eq!(format_elapsed(3725.9), "1:02:05");
        assert_eq!(info.date_yyyymmdd(), 19410601);
    }
}
