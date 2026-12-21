//! The weather's tick and what the rest of the simulation reads of it by position.

use super::*;
use crate::fidelity::Switch;
use crate::tunables::Tunable;

/// One tick of the weather: forced and scheduled changes, then (once per simulated second)
/// the conditions and what follows them (sensors' visibility, the sky's cover, the sea).
/// Runs first in the tick (`step`). Without weather ([`SimState::weather`] `None`) it does
/// nothing. The interval is re-read every second from the date and the latitude
/// ([`season_place`]; `documentation/simulation/sensors-light-weather.md`) and counts from the last
/// change. With `WeatherRule::change_at_start` (OAE) the first change comes at the first
/// update, before the first interval; none while the weather is held or a forced change is
/// due then.
///
/// With the extra `mission_weather_as_written` (read from `state.fidelity` at every check,
/// so a resumed save draws the same sequence) a single mission changes at its file's own
/// interval instead (0: never by itself; forced changes and the debug hold still work) and
/// every change is held within its drift limits ([`Variation`]).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let seed = state.seed;
    let rule = state.tuning.weather;
    let random_start = state.tuning.random_start_weather;
    let polar_wind_floor = state.tuning.polar_wind_floor;
    let as_written = state.fidelity.on(Switch::MissionWeatherAsWritten);
    let wind_step = state.tunables.get(Tunable::WeatherWindRandStep);
    let second = tick.0.is_multiple_of(u64::from(TICKS_PER_SECOND));
    let place = match state.weather.as_ref() {
        // A mission that never changes by itself has nothing to schedule.
        Some(w) if w.rules.as_written(as_written).is_some_and(Variation::still) => None,
        Some(w) if second || w.next_change.is_none() => Some(season_place(state, w.month)),
        Some(_) => None,
        None => return,
    };
    let look = state
        .weather
        .as_ref()
        .is_some_and(|w| w.port_near.is_none())
        || tick
            .0
            .is_multiple_of(PORT_CHECK_S * u64::from(TICKS_PER_SECOND));
    let port = look.then(|| port_near_boat(state));
    let Some(w) = state.weather.as_mut() else {
        return;
    };
    let written = w.rules.as_written(as_written).copied();
    if written.is_some_and(|v| v.still()) {
        w.next_change = None;
    }
    let bound = written.map(|v| (v, wind_step));
    let forced_now = w.forced.first().is_some_and(|&(at, _)| at <= tick);
    if w.next_change.is_none()
        && w.rules.drift == Drift::Patrol
        && random_start
        && w.changes == 0
        && w.held.is_none()
        && !forced_now
    {
        // OAE: a patrol starts in a random weather of its region (`start`), unless the
        // weather is held or a change is forced for the start.
        let c = climate(w.sea_type, w.month);
        w.restart(start::random_start(seed, c));
    }
    if let Some((day, lat)) = place
        && w.rules.changes()
    {
        let hours = match (written, rule.fixed_interval_h) {
            // The mission's own interval (`mission_weather_as_written`).
            (Some(v), _) => v.interval_h(),
            // OAE: as soon as the clock is more than that many whole hours past the change.
            (None, Some(h)) => h.max(0.0).floor() + 1.0,
            (None, None) => interval_hours(day, lat),
        };
        let interval = Tick::from_seconds(hours * 3600.0).0.max(1);
        if w.last_change.is_none() {
            // OAE: the first change at the start, a walk from the starting weather, unless
            // the weather is held or a forced change is due then.
            if rule.change_at_start && w.changes == 0 && w.held.is_none() && !forced_now {
                let floor = wind_floor(lat, w.sea_type, polar_wind_floor, rule.least_wind);
                change_now(w, seed, &rule, floor, tick, bound, events);
            }
            // OAE and GWX start the first interval's clock at a random point of it; stock
            // at its beginning. It counts from the start (and its change).
            w.walk.first_cut = if rule.random_first {
                (roll(seed, 0, 99) * interval as f64) as u64
            } else {
                0
            };
            w.last_change = Some(tick);
        }
        let last = w.last_change.unwrap_or(tick);
        let left = interval.saturating_sub(w.walk.first_cut).max(1);
        w.next_change = Some(Tick(last.0 + left));
    }
    // Natural changes go on under held weather, unreported (`held`).
    let mut unheard = Vec::new();
    let events = if w.held.is_some() {
        &mut unheard
    } else {
        events
    };
    while let Some(&(at, levels)) = w.forced.first() {
        if at > tick {
            break;
        }
        w.forced.remove(0);
        w.retarget(levels, tick, events);
        w.forced_target = true;
    }
    if let Some(next) = w.next_change
        && tick >= next
    {
        let lat = place.and_then(|p| p.1);
        let floor = wind_floor(lat, w.sea_type, polar_wind_floor, rule.least_wind);
        change_now(w, seed, &rule, floor, tick, bound, events);
        w.walk.first_cut = 0;
        w.last_change = Some(tick);
        w.next_change = None;
    }
    if let Some(near) = port {
        w.port_near = Some(near);
    }
    // Near a port the wind aimed at is held, and stays there until the next change.
    if w.port_near == Some(true) && w.rules.changes() && !w.forced_target {
        w.target.wind_speed = w.target.wind_speed.min(PORT_WIND);
    }
    if !second {
        return;
    }
    if !tick.0.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
        return;
    }
    let dt = w.last_update.map_or(0.0, |last| {
        (tick.0.saturating_sub(last.0)) as f64 / f64::from(TICKS_PER_SECOND)
    });
    w.last_update = Some(tick);
    match w.held {
        Some(h) => w.now = h.conditions(),
        None => {
            let target = w.target_conditions();
            w.now.advance(&target, dt, &rule.rates);
        }
    }
    let here = w.here();
    let visibility = w.visibility_of(&here);
    let cover = here.cloud_cover;
    let applied = w.applied;
    w.applied = (visibility, cover);
    let (sea_wind, sea_heading) = (here.sea_wind_speed, here.sea_wind_heading_deg);
    let rebuild = !((sea_wind - w.sea_built.0).abs() < SEA_STEP
        && signed_angle(w.sea_built.1, sea_heading).abs() < SEA_HEADING_STEP);
    let sea_state = rebuild.then(|| {
        w.sea_built = (sea_step(w.sea_built.0, sea_wind), sea_heading);
        sea::sea_state(&Levels {
            wind_speed: w.sea_built.0,
            wind_heading_deg: sea_heading,
            ..Levels::default()
        })
    });
    // Write only what moved, so a fixed weather never overrides a caller's values.
    if applied.0.is_nan() || (visibility - applied.0).abs() > 1e-6 * applied.0.abs() {
        state.sensors.environment.visibility = visibility;
    }
    if (applied.1.is_nan() || (cover - applied.1).abs() > 1e-9)
        && let Some(sky) = state.sensors.sky.as_mut()
    {
        sky.cloud_cover = cover.clamp(0.0, 1.0);
    }
    if let Some(sea_state) = sea_state
        && state.sea.is_modelled()
    {
        state.sea = sea::Sea::new(sea_state, seed, state.sea.config());
    }
}

/// One weather change at `tick`: the next change's walk ([`DynamicWeather::draw`]) under
/// `rule` with the place's least wind `floor`, held within a mission's own drift limits
/// (`bound`: the variation and the wind's m/s a step, [`Variation::bound`]), taken as the
/// new target.
fn change_now(
    w: &mut DynamicWeather,
    seed: u64,
    rule: &WeatherRule,
    floor: f64,
    tick: Tick,
    bound: Option<(Variation, f64)>,
    events: &mut Vec<SimEvent>,
) {
    w.changes += 1;
    let (mut levels, walk) = w.draw(seed, w.changes, rule, floor, tick);
    if let Some((v, wind_step)) = bound {
        levels = v.bound(levels, wind_step);
    }
    w.walk = walk;
    w.retarget(levels, tick, events);
    w.forced_target = false;
}

/// True if a port or settlement stands near the player's boat
/// (`crate::seabed::SeabedSource::port_near`).
fn port_near_boat(state: &SimState) -> bool {
    state.player().is_some_and(|p| {
        let at = state.bodies[p.index()].position;
        state.seabed.port_near(at.x, at.z)
    })
}

/// The day of the year (as [`season_share`] counts it) and the latitude (degrees, + north)
/// the weather's interval is read at: the mission's sky clock now, at the player's boat,
/// re-read at every update (`documentation/simulation/sensors-light-weather.md`; in a career
/// and in single missions; computer-controlled units are never used). Without a player's
/// boat, no latitude. Without a sky clock: the middle of the region's `month` (unknown:
/// April), no latitude.
pub fn season_place(state: &SimState, month: Option<u32>) -> (f64, Option<f64>) {
    let Some(clock) = state.sensors.sky else {
        return (season_day(month.unwrap_or(4), 15, 0.0), None);
    };
    let seconds = state.tick.0 / u64::from(TICKS_PER_SECOND);
    let u = clock.time_at(seconds).to_utc();
    // Whole calendar days: the hour of the day does not move the season.
    let day = season_day(u32::from(u.month), u32::from(u.day), 0.0);
    let at = state.player().map(|p| state.bodies[p.index()].position);
    // Map metres north of the equator (the world position's z points south).
    let lat = at.map(|p| -clock.origin.offset(p).0.z / opensh_core::coords::METRES_PER_DEGREE);
    (day, lat)
}

/// The weather's conditions at world position `p` (`None` without a dynamic weather).
pub fn conditions_at(state: &SimState, p: glam::DVec3) -> Option<Conditions> {
    state.weather.as_ref().map(|w| w.conditions_at(p.x, p.z))
}

/// The mission fog level (0..3) at world position `p` now: the level of the weather's
/// conditions there as they are (eased through a change, held while the weather is held;
/// [`super::levels_of`]), without a dynamic weather the level nearest the sensors'
/// visibility. The one level every wolfpack rule reads: the pack's eyes, the pack's
/// placement and the U-tanker's refusal in fog.
pub fn fog_level_at(state: &SimState, p: glam::DVec3) -> i64 {
    conditions_at(state, p).map_or_else(
        || opensh_core::visibility::nearest_fog_level(state.sensors.environment.visibility) as i64,
        |c| super::levels_of(&c).fog,
    )
}

/// Sea-level visibility (m) at `p`: the weather's there, scaled from the environment's
/// own value so a hand-set visibility still holds where the weather is "here". Without a
/// dynamic weather, the environment's visibility.
pub fn visibility_at(state: &SimState, p: glam::DVec3) -> f64 {
    visibility_field(state)(p)
}

/// [`visibility_at`] for many positions: the weather "here" worked out once.
pub fn visibility_field(state: &SimState) -> impl Fn(glam::DVec3) -> f64 + '_ {
    let env = state.sensors.environment.visibility;
    // One weather everywhere: the environment's visibility at every place.
    move |_: glam::DVec3| env
}

/// The wind (m/s) at `p`: the weather's there, else the modelled sea's, else `None`.
pub fn wind_at(state: &SimState, p: glam::DVec3) -> Option<f64> {
    conditions_at(state, p)
        .map(|c| c.wind_speed)
        .or_else(|| state.sea.sea_state().map(|s| s.wind.speed))
}

/// The wind over the sea now (m/s): the weather's own wind, else the modelled sea's, else
/// `None`, here (at the player). Deck work is gated on the wind at the boat
/// (`guns::manning`, [`wind_at`]; `StormConditions`, the observer, 2026-12-13).
pub fn wind_speed(state: &SimState) -> Option<f64> {
    state
        .weather
        .as_ref()
        .map(|w| w.here().wind_speed)
        .or_else(|| state.sea.sea_state().map(|s| s.wind.speed))
}

/// The wind as a world `(x, z)` vector (m/s), the way it blows (`sea::wind_direction`).
pub fn wind_vector(c: &Conditions) -> DVec2 {
    sea::wind_direction(c.wind_heading_deg) * c.wind_speed
}
