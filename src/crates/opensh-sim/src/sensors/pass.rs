//! The sensors' tick: the per-unit visual terms, the observers' passes, then the other sets.

use super::*;

/// Runs detection.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let n = state.units.len();
    let first_event = events.len();
    let mut scratch = std::mem::take(&mut state.scratch.visual);
    let brute = state.scratch.brute_force;
    let terms = visual_terms(state, events, &mut scratch, tick, n);
    // The hulls that hide others from the player's sensors, for every pass of this tick.
    scratch.screens.note(state, &scratch.play);
    // The player boats' tracks as they stand before the passes, for the terrain filter.
    let mut terrain = std::mem::take(&mut scratch.terrain);
    terrain.note_eyes(state);
    visual_passes(state, events, &mut scratch, tick, n, brute, terms);
    state.scratch.visual = scratch;
    // Decoys move before the acoustic sets listen and ping (they may take them for the
    // boat); radars sweep before the receivers listen for them.
    decoy::update(state, events);
    terrain.note_ears(state);
    acoustic::update(state, events);
    radar::update(state, events);
    warning::update(state, events);
    intercept::update(state, events);
    // The enemy contact's 3 s grace: a round's catch drops the other sensors' older ones.
    grace::update(state, events);
    // Terrain hides the player boats' contacts of every sensor (the enemy's: never).
    terrain_mask::update(state, events, &terrain, first_event);
    state.scratch.visual.terrain = terrain;
    // The pings the player hears follow every sensor's look this tick (whether another
    // sensor has her decides how long a lost sonar contact still pings).
    acoustic::ping_sounds(state, events);
}

/// What the per-unit visual terms ([`visual_terms`]) hand the observers' passes.
struct VisualTerms {
    cfg: VisualConfig,
    widest_top_root: f64,
    realistic: bool,
    night_visibility: f64,
    night_fog: f64,
}

/// Starts the enemy units' detection rounds due this tick, before anything that acts "after a
/// round" (the sensors, the contact sharing, the torpedo checks, the guns' and lights' targets): a
/// unit with no hostile unit within the band of any of its sensors goes on in slow rounds.
pub fn begin_rounds(state: &mut SimState) {
    let tick = state.tick;
    let n = state.units.len();
    state.sensors.rounds.widen(n);
    let mut due = std::mem::take(&mut state.scratch.visual.due);
    crate::scratch::refill(
        &mut due,
        state.live_ids().filter(|&id| {
            let u = &state.units[id.index()];
            u.alive
                && !u.player
                && u.kind != UnitKind::Torpedo
                && state.sensors.rounds.due(id, tick)
        }),
    );
    for &id in &due {
        let slow = !hostile_in_band(state, id);
        state.sensors.rounds.begin(state.seed, id, tick, slow);
    }
    state.scratch.visual.due = due;
}

/// Whether a live unit hostile to `id` (`asw::hostile_units`: for a neutral, a boat that
/// attacked neutrals) lies within the widest band of its sensors: its eyes, hydrophone,
/// sonar and radar.
fn hostile_in_band(state: &SimState, id: UnitId) -> bool {
    let i = id.index();
    let eyes = unit_eye_cap(state, id, false);
    let a = &state.sensors.acoustic;
    let widest = eyes
        .max(a.hydrophone(id).map_or(0.0, |s| s.max_range))
        .max(a.sonar_set(id).map_or(0.0, |s| s.max_range))
        .max(
            state
                .asw
                .rows
                .get(i)
                .and_then(|r| r.radar.as_ref())
                .map_or(0.0, |s| s.max_range),
        )
        .max(state.air.radar_range_of(id));
    let at = state.bodies[i].position;
    state.live_ids().any(|t| {
        let u = &state.units[t.index()];
        t != id
            && u.alive
            && u.kind != UnitKind::Torpedo
            && crate::asw::hostile_units(state, id, t)
            && {
                let d = state.bodies[t.index()].position - at;
                d.x * d.x + d.z * d.z <= widest * widest
            }
    })
}

/// The first step of [`update`]: the periscopes move, and the per-unit terms of the visual
/// passes (lookouts, glow, local visibility, periscope eyes and feathers, star shells, what
/// each target shows, the velocities and the broad phase).
fn visual_terms(
    state: &mut SimState,
    events: &mut Vec<SimEvent>,
    scratch: &mut VisualScratch,
    tick: Tick,
    n: usize,
) -> VisualTerms {
    let VisualScratch {
        play,
        lookouts,
        glow,
        local_visibility,
        scope_eyes,
        scopes,
        flare,
        shown,
        ..
    } = scratch;
    // Units streamed out of the patrol (`removed`) neither look nor show: their terms are
    // the ones a removed unit gets (`Rows::fill`), and a patrol keeps a row for every unit
    // it ever streamed in.
    // Units out of play (`detail`) are out of every observer's reach (a hostile within
    // reach brings them into play): they show nothing either.
    let gone =
        |state: &SimState, id: UnitId| state.units[id.index()].removed || !state.detail.full(id);
    // The units that look or are seen (not gone): the per-unit values below are worked out
    // for them only; every other row gets what a gone unit gets.
    crate::scratch::refill(play, state.live_ids().filter(|&id| !gone(state, id)));
    let play = &*play;
    // The watch's efficiency (bridge surfaced, command room submerged; 1.0 without a crew)
    // scales the visual range.
    lookouts.fill(n, 1.0, play.iter().copied(), |id| {
        if gone(state, id) {
            1.0
        } else {
            crate::crew::efficiency(state, id, crate::crew::System::Lookouts)
        }
    });
    // The player's watches turn their sweeping beams while manned
    // (A? the crew): all round, clockwise from the bow, once per `SweepPeriod`.
    let watch = state.sensors.visual.watch;
    if watch.sweeping() {
        let all_round = [(0.0, watch.sectors)];
        for &id in play {
            let o = id.index();
            if !state.units[o].player {
                continue;
            }
            let manned = lookouts.get(o).is_some_and(|&l| l > 0.0);
            if let Some(b) = state.sensors.watch_beams.get_mut(o) {
                b.turn(watch.sweep_period, &all_round, DT, manned);
            }
        }
    }
    // This tick's gun flashes.
    super::SensorState::note_flashes(state, events, tick);
    // The fire lights on each unit (`firelight`: only fires whose effect carries a light in
    // the data, where they burn, each within its range).
    let lights = super::firelight::points(state);
    glow.fill(n, 0.0, play.iter().copied(), |id| {
        if gone(state, id) {
            0.0
        } else {
            super::firelight::lamp(&lights, id, state.bodies[id.index()].position)
        }
    });
    // The periscopes move first; then what each boat sees through them and shows of them.
    periscope::update(state, events);
    let (env, cfg, night_fog) = light(state);
    // One weather everywhere (no fronts): no visibility field, the environment's applies.
    local_visibility.clear();
    // `RealisticSensors` off: the player's own lookouts and periscope are not limited by
    // the weather (fog, rain, spray, waves; `documentation/simulation/sensors.md`,
    // "Realistic sensors").
    let realistic = state.realism.realistic_sensors;
    let scoped = |id: UnitId| {
        let u = &state.units[id.index()];
        u.kind == UnitKind::Submarine && !gone(state, id)
    };
    scope_eyes.fill(n, None, play.iter().copied(), |id| {
        scoped(id).then(|| periscope::eye(state, id)).flatten()
    });
    // The raised masts above the water where the boat is.
    scopes.fill(n, None, play.iter().copied(), |id| {
        if !scoped(id) {
            return None;
        }
        periscope::masts(state, id)
    });
    // Star shells light the targets under them (`asw::AswState::illumination`).
    flare.fill(n, 0.0, play.iter().copied(), |id| {
        if gone(state, id) {
            0.0
        } else {
            state
                .asw
                .illumination(state.bodies[id.index()].position, tick)
        }
    });
    let night_visibility = state.tuning.night_visibility;
    let moonlit = moonlit(state);
    // The burning searchlights light what lies inside their forward beams: within the
    // half-angle of each axis and its reach (`beamlight`).
    let beams = crate::searchlight::beams(state);
    // What each target shows, whoever looks (nothing, removed or out of play).
    shown.fill(n, None, play.iter().copied(), |id| {
        let t = id.index();
        if gone(state, id) {
            return None;
        }
        shown_target(
            state,
            env,
            t,
            Lit {
                scope: scopes[t].and_then(|m| periscope::exposure_of(&m)),
                masts: scopes[t].unwrap_or_default(),
                glow: glow.get(t).copied().unwrap_or(0.0),
                flare: flare.get(t).copied().unwrap_or(0.0),
                beams: super::beamlight::BeamLight::on(&beams, state.bodies[t].position),
                flash: state.sensors.gun_flash(UnitId(t as u32), tick),
                visibility: local_visibility.get(t).copied(),
                moonlit,
            },
        )
    });
    let widest_top_root = broad_phase(state, scratch, n);
    VisualTerms {
        cfg,
        widest_top_root,
        realistic,
        night_visibility,
        night_fog,
    }
}

/// The targets' velocities and the broad phase of the visual passes (part of
/// [`visual_terms`]); returns the largest √top of the targets shown (the horizon's bound).
fn broad_phase(state: &SimState, scratch: &mut VisualScratch, n: usize) -> f64 {
    let VisualScratch {
        shown,
        velocities,
        index,
        visit,
        ..
    } = scratch;
    // The targets' velocities, read for the targets a pass visits: those shown (live) and
    // those an observer's track is not idle for (a held contact in view whose unit was
    // just removed keeps its last velocity until its re-check).
    let velocity = |t: usize| state.bodies[t].forward() * state.bodies[t].speed;
    velocities.fill(n, glam::DVec3::ZERO, state.live_ids(), |id| {
        velocity(id.index())
    });
    state.sensors.tracks.busy_targets(n, visit);
    for t in visit.iter().filter(|&t| t < n) {
        if state.units[t].removed {
            velocities.set(t, velocity(t));
        }
    }
    // The broad phase: the targets shown by position, and the largest √top, which bounds
    // every target's horizon. Only the rows the fill wrote can show anything (in id order,
    // as the units in play come).
    let shown_rows = || {
        shown
            .written()
            .iter()
            .filter_map(|&t| shown[t as usize].as_ref().map(|s| (t, s)))
    };
    index.rebuild(shown_rows().map(|(t, _)| {
        let p = state.bodies[t as usize].position;
        (t, p.x, p.z)
    }));
    shown_rows().map(|(_, s)| s).fold(0.0f64, |m, s| {
        if s.top_root.is_nan() {
            f64::INFINITY
        } else {
            m.max(s.top_root)
        }
    })
}

/// The second step of [`update`]: every observer's visual pass over its row of tracks.
fn visual_passes(
    state: &mut SimState,
    events: &mut Vec<SimEvent>,
    scratch: &mut VisualScratch,
    tick: Tick,
    n: usize,
    brute: bool,
    terms: VisualTerms,
) {
    let VisualScratch {
        lookouts,
        local_visibility,
        scope_eyes,
        shown,
        velocities,
        index,
        visit,
        lanes,
        screens,
        ..
    } = scratch;
    let VisualTerms {
        cfg,
        widest_top_root,
        realistic,
        night_visibility,
        night_fog,
    } = terms;
    let rounds = std::mem::take(&mut state.sensors.rounds);
    state.sensors.positions.clear();
    state
        .sensors
        .positions
        .extend(state.bodies.iter().map(|b| b.position));
    // The passes read the state and write only their own observer's row of tracks and their
    // own events: on several threads for many observers, in blocks of consecutive observers,
    // the events joined in observer order (the same as on one thread).
    let mut tracks = std::mem::take(&mut state.sensors.tracks);
    tracks.widen_all(n);
    // The observers that look (alive, in play): the others only fade their tracks, so the
    // pool pays off by their number, not by the rows (a patrol keeps a row for every unit
    // it ever streamed in). Every row not removed is a live id.
    let looking = || {
        state
            .live_ids()
            .filter(|&id| {
                let u = &state.units[id.index()];
                u.alive && !u.removed && state.detail.observes(id)
            })
            .count()
    };
    let blocks = if brute || n < PARALLEL_OBSERVERS || looking() < PARALLEL_OBSERVERS {
        1
    } else {
        n.div_ceil(OBSERVERS_PER_BLOCK)
    };
    let look = Look {
        state: &*state,
        tick,
        n,
        cfg: &cfg,
        widest_top_root,
        seed: state.seed,
        rounds: &rounds,
        brute,
        realistic,
        night_visibility,
        night_fog,
        lookouts,
        local_visibility,
        scope_eyes,
        shown,
        velocities,
        index,
        screens,
    };
    let (rows, busy) = tracks.rows_mut();
    if blocks <= 1 {
        for (o, (row, busy)) in rows.iter_mut().zip(busy.iter_mut()).enumerate().take(n) {
            // A removed unit looks at nothing; with every track idle its pass visits no
            // target and leaves the row as it is.
            if !brute && state.units[o].removed && busy.is_empty() {
                continue;
            }
            observe(&look, o, row, busy, visit, events);
        }
    } else {
        let block = n.div_ceil(blocks);
        lanes.resize_with(n.div_ceil(block), Default::default);
        let look = &look;
        let parts = rows[..n]
            .chunks_mut(block)
            .zip(busy[..n].chunks_mut(block))
            .zip(lanes.iter_mut());
        opensh_core::parallel::for_each(usize::MAX, parts, |k, ((rows, busy), lane)| {
            observe_block(look, k * block, rows, busy, lane);
        });
        for lane in lanes.iter_mut() {
            events.append(&mut lane.1);
        }
    }
    state.sensors.tracks = tracks;
    state.sensors.rounds = rounds;
}

/// The sensors' light and visual constants this tick (as the visual pass uses them): the
/// environment with the sea's state, the visual constants with the night's fog factor and
/// the enemy's night light factor, and the night's visibility scale (the night's fog
/// distance, `factors::NightFogDistance`), which the player's side's visibility takes
/// (`observer::Observer`) and the enemy's eyes do not: the data set's file gives it to the
/// crew's detection ("increase the range where the crew will detect ships"). The
/// environment's daylight is the sky's: the data set's moonlight acts on the light on each
/// target by who looks ([`as_seen`]).
pub(super) fn light(state: &SimState) -> (SensorEnvironment, VisualConfig, f64) {
    let mut env = state.sensors.environment;
    if let Some(s) = state.sea.douglas_sea_state() {
        env.sea_state = s;
    }
    let mut cfg = state.sensors.visual;
    // The night's visual fog factor by fog level and moon (`factors::NightFog`, the
    // crew's) and the night's fog distance (`factors::NightFogDistance`, the drawn fog's
    // too: `factors::night_look`).
    // The northern lights now, worked out once for the night's look and the enemy's light.
    let aurora = super::aurora::now(state);
    let night = factors::night_look_with(state, aurora);
    if let Some((_, moon)) = moonlit(state)
        && let Some(fog) = state.tuning.sensor_factors.night_fog.as_ref()
    {
        cfg.family_fog = fog.factor(night.fog_level, moon, env.daylight, cfg.family_fog);
    }
    // The enemy's light factor by the sun, the weather and the moon (`factors::NightLight`;
    // the day's `Sim.cfg` value without it).
    if let Some(f) = factors::enemy_light_factor_with(state, cfg.light_factor, aurora) {
        cfg.light_factor = f;
    }
    (env, cfg, night.visibility_scale)
}

/// The data set's moonlight on the visual detection and the moon's weight now
/// (`factors::Moonlight`; `None` without it or without the sky's light).
pub(super) fn moonlit(state: &SimState) -> Option<(factors::Moonlight, f64)> {
    let m = state.tuning.sensor_factors.moonlight?;
    state
        .sensors
        .sky
        .is_some_and(|c| c.light.is_some())
        .then(|| (m, factors::moon_look(state).moon))
}

/// Whether the data set's moonlight ([`moonlit`]) acts on the light the enemy's eyes see:
/// not where the set's night light factor carries the moon for them (`factors::NightLight`).
pub(super) fn moon_reaches_enemy(state: &SimState) -> bool {
    state.tuning.sensor_factors.night_light.is_none()
}

/// Daylight `raw` as the visual model reads it under the data set's moonlight `moonlit`.
pub(super) fn as_seen(raw: f64, moonlit: Option<(factors::Moonlight, f64)>) -> f64 {
    match moonlit {
        Some((m, moon)) => m.lit(raw, moon),
        None => raw,
    }
}

/// What target `t` shows this tick, whoever looks (`None`: nothing to see).
pub(super) fn shown_target(
    state: &SimState,
    env: SensorEnvironment,
    t: usize,
    lit: Lit,
) -> Option<Shown> {
    let info = &state.units[t];
    if info.removed {
        return None;
    }
    let tb = &state.bodies[t];
    // What the enemy's eyes count of it (an aircraft: its presented area, `SeenParts::fixed`).
    let seen;
    let (shape, top) = if info.kind == UnitKind::Aircraft {
        // An aircraft: its presented area at its height.
        let ClassParams::Aircraft(p) = &state.classes[info.class.0 as usize].params else {
            return None;
        };
        if !info.alive {
            return None;
        }
        seen = SeenParts::fixed(p.presented_area());
        (Shape::Fixed(p.presented_area()), tb.position.y.max(1.0))
    } else {
        // Props without a recognition page (buoys, icebergs, wrecks) are no contacts.
        if !is_contact(&state.classes[info.class.0 as usize].params) {
            return None;
        }
        let target = UnitId(t as u32);
        let dims = state.damage.hull(target)?;
        let wave = state.physics.waves(target);
        let (shape, top, _) = silhouette(info.kind, tb, &dims, &wave, lit.scope)?;
        seen = SeenParts::of(
            info.kind,
            tb,
            &dims,
            &wave,
            lit.masts,
            crate::asw::model_box_of(state, target),
        );
        (shape, top)
    };
    let (lit_by, flared) = (lit.glow, lit.flare);
    let mut env = env;
    if let Some(v) = lit.visibility {
        env.visibility = v;
    }
    // The light where the target is: with the mission clock and the mission's light table
    // the table's ambient and sun light at the sun's altitude there (`daylight::envlight`;
    // `documentation/simulation/sensors-light-weather.md`), with the clock alone the sky's light
    // (`daylight::place`), otherwise the environment's.
    let place = daylight::place::sky_at(state, tb.position);
    // Each fire light or star shell adds its own light by its distance (the fires'
    // already weighted, `firelight::lamp`); each searchlight by its distance and the line of
    // sight (`beamlight`).
    let lamp = lit_by.max(0.0) + flared.max(0.0);
    let mut light = TargetLight {
        ambient: env.daylight,
        sun: 0.0,
        sun_azimuth: 0.0,
        sun_altitude: 0.0,
        moonlit: lit.moonlit,
        moon_for_enemy: moon_reaches_enemy(state),
        lamp,
        beams: lit.beams,
        flash: lit.flash,
    };
    if let Some(p) = place {
        let table = state.sensors.env_light.as_ref().and_then(|t| {
            t.sample(
                daylight::envlight::weather_type(p.cover),
                p.light.sun_elevation_deg,
            )
        });
        match table {
            Some((ambient, sun)) => {
                light.ambient = ambient;
                light.sun = sun;
                light.sun_azimuth = p.sun_azimuth_deg;
                light.sun_altitude = p.light.sun_elevation_deg;
            }
            None => light.ambient = p.light.daylight,
        }
    }
    Some(Shown {
        shape,
        top,
        top_root: top.max(0.0).sqrt(),
        env,
        light,
        seen,
    })
}
