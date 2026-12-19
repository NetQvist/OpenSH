//! World orders for scripted runs (`documentation/game/script.md`, "World orders"): set up
//! any situation in a running simulation from outside the units' own orders: spawn a
//! unit of any class, move it, steer an AI unit by hand, damage or remove it, give the
//! escorts an alarm, change the wind and the sea.
//!
//! Positions are given the way a navigator gives them, so no axis convention shows: a
//! reference unit, a compass bearing from it (degrees clockwise from north) and a range in
//! metres. The world frame is x east, north −z ([`opensh_core::angle::heading_vector`]);
//! units are named by the numeric id the state dump shows, or `player`.

use glam::DVec3;
use opensh_core::angle::heading_vector;
use opensh_core::units::KNOT;
use opensh_vfs::Vfs;

use crate::ai::manual::Manual;
use crate::data::UnitCatalog;
use crate::event::{SimEvent, SimEventKind};
use crate::mission::mis::{self, MisGroup, MisUnit};
use crate::state::{ClassParams, Side, SimState, UnitId, UnitKind};
use crate::weather::HeldWeather;

/// A unit named in a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitRef {
    /// The player's boat.
    Player,
    /// A unit by its id.
    Id(u32),
}

/// A place: a bearing and range from a reference unit's position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    /// The unit the bearing and range are from.
    pub from: UnitRef,
    /// Compass bearing in degrees (0 north, 90 east).
    pub bearing_deg: f64,
    /// Range in metres.
    pub range_m: f64,
}

/// What `spawn` makes.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnSpec {
    /// The unit class (class id or folder name, case-insensitive).
    pub class: String,
    /// Its side.
    pub side: Side,
    /// Where.
    pub at: Position,
    /// Compass heading in degrees (default: north).
    pub heading_deg: f64,
    /// Speed in knots (default 0).
    pub speed_kn: f64,
    /// Keel depth of a boat, metres.
    pub depth: Option<f64>,
    /// Height of an aircraft above the sea, metres.
    pub height: Option<f64>,
    /// Crew rating 0..4 (default: the data's default).
    pub crew: Option<i64>,
    /// Instance name (default: the class name).
    pub name: Option<String>,
}

/// One world order.
#[derive(Debug, Clone, PartialEq)]
pub enum WorldOrder {
    /// Adds a complete unit (guns, sensors, ASW fit, AI as the mission loader makes it).
    Spawn(SpawnSpec),
    /// Moves a unit; a heading or speed also gives an AI unit a plain route at them.
    Place {
        /// The unit.
        unit: UnitRef,
        /// Where.
        at: Position,
        /// Compass heading, degrees.
        heading_deg: Option<f64>,
        /// Speed, knots.
        speed_kn: Option<f64>,
        /// Keel depth of a boat, metres.
        depth: Option<f64>,
    },
    /// Steers an AI unit by hand until released.
    Steer {
        /// The unit.
        unit: UnitRef,
        /// Compass course, degrees.
        course_deg: f64,
        /// Speed, knots.
        speed_kn: f64,
        /// Keel depth of a boat, metres.
        depth: Option<f64>,
    },
    /// Gives an AI unit back to its own AI.
    Release(UnitRef),
    /// Raises a unit's structural damage to this share (0..1) of its hit points.
    Damage(UnitRef, f64),
    /// Breaks a unit's hull.
    Sink(UnitRef),
    /// Takes a unit out of the scenario.
    Remove(UnitRef),
    /// Tells escorts (one unit, or all with `None`) of a hostile boat at a datum.
    Alarm(Option<UnitRef>, Position),
    /// Holds the wind (m/s, and its heading if given).
    Wind(f64, Option<f64>),
    /// Holds the wind that raises this WMO (Douglas) sea state 0..9.
    SeaState(f64),
    /// Gives the weather back to its natural changes.
    WeatherRelease,
    /// A marker line in the event log.
    Note(String),
}

/// What a world order may need from the data.
#[derive(Debug, Clone, Copy)]
pub struct Data<'a> {
    /// The data set.
    pub vfs: &'a Vfs,
    /// Its unit index.
    pub catalog: &'a UnitCatalog,
    /// The date in play (`YYYYMMDD`), for the fits.
    pub date: u32,
}

/// The id a reference names, if that unit exists.
pub fn resolve(state: &SimState, r: UnitRef) -> Result<UnitId, String> {
    match r {
        UnitRef::Player => state
            .player()
            .ok_or_else(|| "there is no player boat".into()),
        UnitRef::Id(n) if (n as usize) < state.units.len() => Ok(UnitId(n)),
        UnitRef::Id(n) => Err(format!("no unit {n}")),
    }
}

/// Where `p` is in the world: the reference unit's position plus `range` along `bearing`
/// (height kept at the reference's).
pub fn locate(state: &SimState, p: &Position) -> Result<DVec3, String> {
    let from = resolve(state, p.from)?;
    let base = state.bodies[from.index()].position;
    let bearing = p.bearing_deg.to_radians();
    Ok(base + heading_vector(bearing) * p.range_m)
}

fn live(state: &SimState, r: UnitRef) -> Result<UnitId, String> {
    let id = resolve(state, r)?;
    if state.units[id.index()].alive {
        Ok(id)
    } else {
        Err(format!("unit {} is not alive", id.0))
    }
}

/// The wind (m/s, 0 to the debug limit) whose sea has WMO (Douglas) sea state `n`, by bisection
/// on the modelled spectrum; the strongest wind if the sea cannot get that high.
pub fn wind_for_sea_state(n: f64) -> f64 {
    use opensh_ocean::{DirectionalSpectrum, SeaState};
    let target = crate::sensors::detect::significant_height_of(n);
    let height = |wind: f64| {
        DirectionalSpectrum::new(&SeaState::observed(wind, glam::DVec2::new(0.0, -1.0)))
            .significant_height()
    };
    let (mut lo, mut hi) = (0.0, crate::weather::held::DEBUG_MAX_WIND);
    if height(hi) <= target {
        return hi;
    }
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if height(mid) < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Applies one world order. `Ok` is the line for the event log, `Err` why nothing (or not
/// all) was done. `events` takes what the order makes happen (`Damaged`, `Sunk`).
pub fn apply(
    state: &mut SimState,
    data: Option<Data<'_>>,
    order: &WorldOrder,
    events: &mut Vec<SimEvent>,
) -> Result<String, String> {
    match order {
        WorldOrder::Spawn(spec) => spawn(state, data, spec),
        WorldOrder::Place {
            unit,
            at,
            heading_deg,
            speed_kn,
            depth,
        } => place(state, *unit, at, *heading_deg, *speed_kn, *depth),
        WorldOrder::Steer {
            unit,
            course_deg,
            speed_kn,
            depth,
        } => {
            let id = live(state, *unit)?;
            if state.units[id.index()].player {
                return Err("the player's boat takes the boat orders".into());
            }
            if !matches!(
                state.class_of(id).params,
                ClassParams::Ship(_) | ClassParams::Submarine(_)
            ) {
                return Err(format!("unit {} cannot be steered", id.0));
            }
            let course = course_deg.to_radians().rem_euclid(std::f64::consts::TAU);
            state.ai.set_manual(
                id,
                Some(Manual {
                    course,
                    speed: speed_kn * KNOT,
                    depth: *depth,
                }),
            );
            Ok(format!(
                "unit {} steered by hand: course {course_deg:.0}, {speed_kn:.1} kn",
                id.0
            ))
        }
        WorldOrder::Release(unit) => {
            let id = resolve(state, *unit)?;
            state.ai.set_manual(id, None);
            Ok(format!("unit {} released to its own AI", id.0))
        }
        WorldOrder::Damage(unit, share) => {
            let id = live(state, *unit)?;
            if !state.damage.script_damage(id, *share) {
                return Err(format!("unit {} has no hull to damage", id.0));
            }
            events.push(SimEvent {
                tick: state.tick,
                kind: SimEventKind::Damaged {
                    unit: id,
                    integrity: state.damage.integrity(id),
                },
            });
            Ok(format!(
                "unit {} damaged to {:.0} %: integrity {:.2}",
                id.0,
                share * 100.0,
                state.damage.integrity(id)
            ))
        }
        WorldOrder::Sink(unit) => {
            let id = live(state, *unit)?;
            if !state.damage.script_damage(id, 1.0) {
                return Err(format!("unit {} has no hull to sink", id.0));
            }
            events.push(SimEvent {
                tick: state.tick,
                kind: SimEventKind::Damaged {
                    unit: id,
                    integrity: state.damage.integrity(id),
                },
            });
            Ok(format!("unit {} hull broken: it floods and sinks", id.0))
        }
        WorldOrder::Remove(unit) => {
            let id = resolve(state, *unit)?;
            if state.units[id.index()].player {
                return Err("the player's boat is not removed".into());
            }
            crate::mission::remove_units(state, &[id]);
            Ok(format!("unit {} removed", id.0))
        }
        WorldOrder::Alarm(who, at) => alarm(state, *who, at),
        WorldOrder::Wind(speed, heading) => hold_wind(state, *speed, *heading),
        WorldOrder::SeaState(n) => {
            let wind = wind_for_sea_state(*n);
            hold_wind(state, wind, None).map(|t| format!("sea state {n:.1}: {t}"))
        }
        WorldOrder::WeatherRelease => match state.weather.as_mut() {
            Some(w) => {
                w.hold(None);
                Ok("weather released to its natural changes".into())
            }
            None => Err("this scenario has no changing weather".into()),
        },
        WorldOrder::Note(text) => Ok(format!("note: {text}")),
    }
}

fn hold_wind(state: &mut SimState, speed: f64, heading: Option<f64>) -> Result<String, String> {
    let speed = speed.clamp(0.0, crate::weather::held::DEBUG_MAX_WIND);
    match state.weather.as_mut() {
        Some(w) => {
            let mut held = w
                .held()
                .unwrap_or_else(|| HeldWeather::of_conditions(&w.here(), w.precipitation()));
            held.wind_speed = speed;
            if let Some(h) = heading {
                held.wind_heading_deg = h;
            }
            w.hold(Some(held));
            Ok(format!(
                "wind held at {speed:.1} m/s (the sea follows within a second)"
            ))
        }
        None => {
            let weather = crate::mission::Weather {
                wind_speed: speed,
                wind_heading_deg: heading.unwrap_or(0.0),
                ..Default::default()
            };
            state.set_sea_state(crate::sea::sea_state(&weather));
            Ok(format!(
                "sea set for a {speed:.1} m/s wind (no weather model)"
            ))
        }
    }
}

fn alarm(state: &mut SimState, who: Option<UnitRef>, at: &Position) -> Result<String, String> {
    let datum = locate(state, at)?;
    let tick = state.tick;
    let targets: Vec<UnitId> = match who {
        Some(r) => vec![live(state, r)?],
        None => state
            .live_ids()
            .filter(|id| {
                let u = &state.units[id.index()];
                u.alive && !u.player && u.kind == UnitKind::Ship
            })
            .collect(),
    };
    let (mut escorts, mut others, mut skipped) = (0, 0, Vec::new());
    for id in targets {
        match crate::asw::tell_datum(state, id, datum) {
            Ok(()) => escorts += 1,
            Err("not an escort") if state.units[id.index()].kind == UnitKind::Ship => {
                state.ai.alert_at(id, tick, datum);
                others += 1;
            }
            Err(why) => skipped.push(format!("{}: {why}", id.0)),
        }
    }
    let mut line =
        format!("alarm: {escorts} escorts sent to the datum, {others} other ships alerted");
    if !skipped.is_empty() {
        line.push_str(&format!(" (skipped {})", skipped.join(", ")));
    }
    if escorts + others == 0 && who.is_some() {
        return Err(line);
    }
    Ok(line)
}

fn place(
    state: &mut SimState,
    unit: UnitRef,
    at: &Position,
    heading_deg: Option<f64>,
    speed_kn: Option<f64>,
    depth: Option<f64>,
) -> Result<String, String> {
    let id = resolve(state, unit)?;
    let target = locate(state, at)?;
    let i = id.index();
    let reference_depth = match (
        &state.classes[state.units[i].class.0 as usize].params,
        depth,
    ) {
        (ClassParams::Submarine(p), Some(d)) => Some(p.depths.reference_depth(d).max(0.0)),
        _ => None,
    };
    let body = &mut state.bodies[i];
    body.position.x = target.x;
    body.position.z = target.z;
    if let Some(d) = reference_depth {
        body.position.y = -d;
        body.vertical_speed = 0.0;
    }
    if let Some(h) = heading_deg {
        body.heading = h.to_radians().rem_euclid(std::f64::consts::TAU);
        body.turn_rate = 0.0;
    }
    if let Some(v) = speed_kn {
        body.speed = v * KNOT;
    }
    // An AI unit given a heading or speed holds them (its old route would turn it back).
    if (heading_deg.is_some() || speed_kn.is_some()) && state.ai.helmsman(id).is_some() {
        let speed = state.bodies[i].speed;
        let mut route = crate::ai::Route::new(Vec::new(), speed);
        route.depth = depth;
        state.ai.set_route(id, route);
    }
    state.bodies[i].roll = 0.0;
    Ok(format!(
        "unit {} placed at {:.0}, {:.0}",
        id.0, state.bodies[i].position.x, state.bodies[i].position.z
    ))
}

fn spawn(state: &mut SimState, data: Option<Data<'_>>, spec: &SpawnSpec) -> Result<String, String> {
    let data = data.ok_or("spawn needs the data set (none is attached to this run)")?;
    let entry = data
        .catalog
        .find(&spec.class)
        .ok_or_else(|| format!("no unit class `{}` in the data", spec.class))?;
    let (type_code, category) = match entry.kind {
        UnitKind::Ship => (0, 0),
        UnitKind::Submarine => (200, 0),
        UnitKind::Aircraft => (300, mis::AIR_CATEGORY),
        UnitKind::Torpedo => return Err("a torpedo is not spawned".into()),
    };
    let place = locate(state, &spec.at)?;
    let name = spec.name.clone().unwrap_or_default();
    let height = match entry.kind {
        UnitKind::Submarine => -spec.depth.unwrap_or(0.0),
        UnitKind::Aircraft => spec.height.unwrap_or(300.0),
        _ => 0.0,
    };
    let unit = MisUnit {
        section: "script".into(),
        name: name.clone(),
        class: entry.class_name.clone(),
        type_code,
        side: match spec.side {
            Side::Neutral => 0,
            Side::Allies => 1,
            Side::Axis => 2,
        },
        height,
        heading_deg: spec.heading_deg,
        speed_kn: spec.speed_kn,
        crew_rating: spec.crew.unwrap_or(mis::DEFAULT_CREW_RATING),
        ..Default::default()
    };
    let group = MisGroup {
        name: "script".into(),
        command_unit_name: name,
        category,
        units: vec![unit],
        ..Default::default()
    };
    let (ids, report) =
        crate::mission::spawn_group(state, data.vfs, data.catalog, &group, data.date);
    let Some(&id) = ids.first() else {
        return Err(format!(
            "`{}` was not spawned (missing classes: {:?})",
            spec.class, report.missing_classes
        ));
    };
    let body = &mut state.bodies[id.index()];
    body.position.x = place.x;
    body.position.z = place.z;
    let u = &state.units[id.index()];
    Ok(format!(
        "spawned unit {} {} ({:?}) at {:.0}, {:.0}",
        id.0, u.name, u.side, place.x, place.z
    ))
}

#[cfg(test)]
mod tests;
