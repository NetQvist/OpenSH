//! The weather's tick and what the rest of the simulation reads of it by position.

use super::*;

/// One tick of the weather: forced and scheduled changes, then (once per simulated second)
/// the conditions and what follows them (sensors' visibility, the sky's cover, the sea).
/// Runs first in the tick (`step`). Without weather ([`SimState::weather`] `None`) it does
/// nothing.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let seed = state.seed;
    let limit = state.tuning.bad_weather;
    let random_start = state.tuning.random_start_weather;
    let here = state.player().map_or(DVec2::ZERO, |p| {
        let b = &state.bodies[p.index()];
        DVec2::new(b.position.x, b.position.z)
    });
    let Some(w) = state.weather.as_mut() else {
        return;
    };
    w.field.seed = seed;
    w.field.at = here;
    w.field.anchor_at(here);
    let interval = Tick::from_seconds(w.rules.interval_s.max(1.0)).0.max(1);
    if w.next_change.is_none() && w.rules.drift == Drift::Patrol && random_start && w.changes == 0 {
        // OAE: a patrol starts in a random weather of its region (`start`).
        let c = climate(w.sea_type, w.month);
        w.restart(start::random_start(seed, c));
    }
    if w.next_change.is_none() && w.rules.changes() {
        // The packs' weather timer starts at a random point of the first interval
        // (documentation, *Likely*); stock waits a whole interval.
        let first = match limit {
            Some(_) => 1 + (roll(seed, 0, 99) * interval as f64) as u64,
            None => interval,
        };
        w.next_change = Some(Tick(tick.0 + first));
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
        w.fog_run = u32::from(levels.fog > 0);
        w.storm_run = u32::from(is_storm(&levels));
        w.retarget(levels, tick, events);
    }
    if let Some(next) = w.next_change
        && tick >= next
    {
        w.changes += 1;
        let (levels, fog_run, storm_run) = w.draw(seed, w.changes, limit);
        w.fog_run = fog_run;
        w.storm_run = storm_run;
        w.retarget(levels, tick, events);
        w.next_change = Some(Tick(next.0 + interval));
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
            w.now.advance(&target, dt);
        }
    }
    let now = w.now;
    w.field.drift(&now, dt);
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

/// The weather's conditions at world position `p` (`None` without a dynamic weather).
pub fn conditions_at(state: &SimState, p: glam::DVec3) -> Option<Conditions> {
    state.weather.as_ref().map(|w| w.conditions_at(p.x, p.z))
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
    let field = state
        .weather
        .as_ref()
        .filter(|w| w.varies_by_position())
        .map(|w| (w, w.visibility_m()))
        .filter(|&(_, here)| here > 0.0);
    move |p: glam::DVec3| match field {
        Some((w, here)) => env * w.visibility_at(p.x, p.z) / here,
        None => env,
    }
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

/// The world `(x, z)` direction a heading in degrees blows towards (`sea::wind_direction`).
pub fn wind_vector(c: &Conditions) -> DVec2 {
    sea::wind_direction(c.wind_heading_deg) * c.wind_speed
}
