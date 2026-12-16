//! The sensors' tick: the per-unit visual terms, the observers' passes, then the other sets.

use super::*;

/// Runs detection.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let n = state.units.len();
    let mut scratch = std::mem::take(&mut state.scratch.visual);
    let brute = state.scratch.brute_force;
    let terms = visual_terms(state, events, &mut scratch, tick, n);
    visual_passes(state, events, &mut scratch, tick, n, brute, terms);
    state.scratch.visual = scratch;
    // Decoys move before the acoustic sets listen and ping (they may take them for the
    // boat); radars sweep before the receivers listen for them.
    decoy::update(state, events);
    acoustic::update(state, events);
    radar::update(state, events);
    warning::update(state, events);
    intercept::update(state, events);
}

/// What the per-unit visual terms ([`visual_terms`]) hand the observers' passes.
struct VisualTerms {
    cfg: VisualConfig,
    kf: f64,
    widest: [f64; 5],
    realistic: bool,
    night_visibility: f64,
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
    // the ones a removed unit gets (`fill_live`), and a patrol keeps a row for every unit
    // it ever streamed in.
    // Units out of play (`detail`) are out of every observer's reach (a hostile within
    // reach brings them into play): they show nothing either.
    let gone =
        |state: &SimState, id: UnitId| state.units[id.index()].removed || !state.detail.full(id);
    // The units that look or are seen (not gone): the per-unit values below are worked out
    // for them only; every other row gets what a gone unit gets.
    let play: Vec<UnitId> = state.live_ids().filter(|&id| !gone(state, id)).collect();
    // The watch's efficiency (bridge surfaced, command room submerged; 1.0 without a crew)
    // scales the visual range.
    fill_live(lookouts, n, 1.0, play.iter().copied(), |id| {
        if gone(state, id) {
            1.0
        } else {
            crate::crew::efficiency(state, id, crate::crew::System::Lookouts)
        }
    });
    // A burning unit lights itself: less of the darkness loss (`fire::FIRE_NIGHT_LIGHT`).
    fill_live(glow, n, 0.0, play.iter().copied(), |id| {
        if gone(state, id) {
            0.0
        } else {
            state.fire.glow(id)
        }
    });
    // The periscopes move first; then what each boat sees through them and shows of them.
    periscope::update(state, events);
    let (env, cfg, visibility_scale) = light(state);
    local_visibility_terms(
        state,
        local_visibility,
        n,
        env,
        &play,
        visibility_scale,
        gone,
    );
    // `RealisticSensors` off: the player's own lookouts and periscope are not limited by
    // the weather (fog, rain, spray, waves; `documentation/simulation/sensors.md`,
    // "Realistic sensors").
    let realistic = state.realism.realistic_sensors;
    let scoped = |id: UnitId| {
        let u = &state.units[id.index()];
        u.kind == UnitKind::Submarine && !gone(state, id)
    };
    fill_live(scope_eyes, n, None, play.iter().copied(), |id| {
        scoped(id).then(|| periscope::eye(state, id)).flatten()
    });
    // A periscope's feather by the sea where the boat is.
    fill_live(scopes, n, None, play.iter().copied(), |id| {
        if !scoped(id) {
            return None;
        }
        let sea = local_sea::unit_sea_state(state, id).unwrap_or(env.sea_state);
        periscope::exposure(state, id, sea)
    });
    // Star shells light the targets under them (`asw::AswState::illumination`).
    fill_live(flare, n, 0.0, play.iter().copied(), |id| {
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
    // What each target shows, whoever looks (nothing, removed or out of play).
    fill_live(shown, n, None, play.iter().copied(), |id| {
        let t = id.index();
        if gone(state, id) {
            return None;
        }
        shown_target(
            state,
            &cfg,
            env,
            t,
            Lit {
                scope: scopes[t],
                glow: glow.get(t).copied().unwrap_or(0.0),
                flare: flare.get(t).copied().unwrap_or(0.0),
                visibility: local_visibility.get(t).copied(),
                moonlit,
            },
            night_visibility,
        )
    });
    let widest = broad_phase(state, scratch, n);
    let kf = (cfg.fog_factor * cfg.family_fog).clamp(0.0, 1.0);
    VisualTerms {
        cfg,
        kf,
        widest,
        realistic,
        night_visibility,
    }
}

/// Weather by position: the visibility at each unit in play (a step of [`visual_terms`]).
fn local_visibility_terms(
    state: &SimState,
    local_visibility: &mut Vec<f64>,
    n: usize,
    env: SensorEnvironment,
    play: &[UnitId],
    visibility_scale: f64,
    gone: impl Fn(&SimState, UnitId) -> bool,
) {
    local_visibility.clear();
    if state
        .weather
        .as_ref()
        .is_some_and(|w| w.varies_by_position())
    {
        // Units streamed out of the patrol (`removed`) are never looked at.
        let visibility_at = crate::weather::visibility_field(state);
        fill_live(
            local_visibility,
            n,
            env.visibility,
            play.iter().copied(),
            |id| {
                if gone(state, id) {
                    env.visibility
                } else {
                    visibility_at(state.bodies[id.index()].position) * visibility_scale
                }
            },
        );
    }
}

/// The targets' velocities and the broad phase of the visual passes (part of
/// [`visual_terms`]); returns the widest culling terms.
fn broad_phase(state: &SimState, scratch: &mut VisualScratch, n: usize) -> [f64; 5] {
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
    fill_live(velocities, n, glam::DVec3::ZERO, state.live_ids(), |id| {
        velocity(id.index())
    });
    state.sensors.tracks.busy_targets(n, visit);
    for t in visit.iter().filter(|&t| t < n) {
        if state.units[t].removed {
            velocities[t] = velocity(t);
        }
    }
    // The broad phase: the targets shown by position, and the largest of their culling terms
    // (`range_bound`), which bound every target's.
    index.rebuild(shown.iter().enumerate().filter_map(|(t, s)| {
        s.as_ref()?;
        let p = state.bodies[t].position;
        Some((t as u32, p.x, p.z))
    }));
    shown.iter().flatten().fold([0.0f64; 5], |m, s| {
        let terms = [s.reach, s.post, s.env.visibility, s.top_root, s.night_max];
        std::array::from_fn(|k| {
            let v = if terms[k].is_nan() {
                f64::INFINITY
            } else {
                terms[k]
            };
            m[k].max(v)
        })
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
        ..
    } = scratch;
    let VisualTerms {
        cfg,
        kf,
        widest,
        realistic,
        night_visibility,
    } = terms;
    state.sensors.positions.clear();
    state
        .sensors
        .positions
        .extend(state.bodies.iter().map(|b| b.position));
    // The passes read the state and write only their own observer's row of tracks and their
    // own events: on several threads for many observers, in blocks of consecutive observers,
    // the events joined in observer order (the same as on one thread).
    let mut tracks = std::mem::take(&mut state.sensors.tracks);
    for o in 0..n {
        tracks.widen(o, n);
    }
    // The observers that look (alive, in play): the others only fade their tracks, so the
    // pool pays off by their number, not by the rows (a patrol keeps a row for every unit
    // it ever streamed in).
    let looking = || {
        (0..n)
            .filter(|&o| {
                let u = &state.units[o];
                u.alive && !u.removed && state.detail.observes(UnitId(o as u32))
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
        kf,
        widest,
        brute,
        realistic,
        night_visibility,
        lookouts,
        local_visibility,
        scope_eyes,
        shown,
        velocities,
        index,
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
}

/// The sensors' light and visual constants this tick (as the visual pass uses them): the
/// environment with the sea's state and the night's moonlight and fog distance, the visual
/// constants with the night's fog factor, and the night's visibility scale.
pub(super) fn light(state: &SimState) -> (SensorEnvironment, VisualConfig, f64) {
    let mut env = state.sensors.environment;
    if let Some(s) = state.sea.douglas_sea_state() {
        env.sea_state = s;
    }
    let mut cfg = state.sensors.visual;
    // Moonlight (the data set's factor, `factors::Moonlight`; stock: the sky's own light),
    // the night's visual fog factor by fog level and moon (`factors::NightFog`) and the
    // night's fog distance (`factors::NightFogDistance`, the drawn fog's too:
    // `factors::night_look`).
    let night = factors::night_look(state);
    if let Some((m, moon)) = moonlit(state) {
        if let Some(fog) = state.tuning.sensor_factors.night_fog.as_ref() {
            cfg.family_fog = fog.factor(night.fog_level, moon, env.daylight, cfg.family_fog);
        }
        env.daylight = m.lit(env.daylight, moon);
    }
    env.visibility *= night.visibility_scale;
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
        .then(|| (m, factors::night_look(state).moon))
}

/// Daylight `raw` as the visual model reads it under the data set's moonlight `moonlit`.
pub(super) fn as_seen(raw: f64, moonlit: Option<(factors::Moonlight, f64)>) -> f64 {
    match moonlit {
        Some((m, moon)) => m.lit(raw, moon),
        None => raw,
    }
}

impl Backdrop {
    /// The daylight a hull is seen by against it along compass bearing `bearing_deg`.
    pub(super) fn daylight(&self, bearing_deg: f64) -> f64 {
        as_seen(
            daylight::daylight_of_lux(self.sky.backlight_lux(bearing_deg, self.wind)),
            self.moonlit,
        )
    }
}

/// What target `t` shows this tick, whoever looks (`None`: nothing to see).
pub(super) fn shown_target(
    state: &SimState,
    cfg: &VisualConfig,
    env: SensorEnvironment,
    t: usize,
    lit: Lit,
    night_visibility: f64,
) -> Option<Shown> {
    let info = &state.units[t];
    if info.removed {
        return None;
    }
    let tb = &state.bodies[t];
    let (shape, top, masking) = if info.kind == UnitKind::Aircraft {
        // An aircraft: its presented area at its height, never hidden by crests.
        let ClassParams::Aircraft(p) = &state.classes[info.class.0 as usize].params else {
            return None;
        };
        if !info.alive {
            return None;
        }
        (
            Shape::Fixed(p.presented_area()),
            tb.position.y.max(1.0),
            1.0,
        )
    } else {
        // Props without a recognition page (buoys, icebergs, wrecks) are no contacts.
        if !is_contact(&state.classes[info.class.0 as usize].params) {
            return None;
        }
        let target = UnitId(t as u32);
        let dims = state.damage.hull(target)?;
        let wave = state.physics.waves(target);
        let (shape, top, visible) = silhouette(info.kind, tb, &dims, &wave, lit.scope)?;
        // The crests where the target is.
        let hs = local_sea::unit_significant_height(state, target);
        (shape, top, wave_masking(cfg, hs, visible))
    };
    let (lit_by, flared) = (lit.glow, lit.flare);
    let mut env = env;
    if let Some(v) = lit.visibility {
        env.visibility = v;
    }
    // The light where the target is (`daylight::place`; the environment's without a
    // mission clock).
    let place = daylight::place::sky_at(state, tb.position);
    if let Some(p) = place {
        env.daylight = as_seen(p.light.daylight, lit.moonlit);
    }
    // A hull above the water stands out against the night sky's horizon (a periscope
    // head does not), and against the twilight glow and the moon's glitter behind it.
    let outline = info.kind == UnitKind::Ship
        || (info.kind == UnitKind::Submarine && tb.depth() <= SURFACED_MAX_DEPTH);
    let backdrop = place.filter(|_| outline).and_then(|sky| {
        let max = as_seen(
            daylight::daylight_of_lux(sky.backlight_max_lux()),
            lit.moonlit,
        );
        (max > env.daylight).then(|| Backdrop {
            sky,
            wind: crate::weather::wind_at(state, tb.position).unwrap_or(0.0),
            max,
            moonlit: lit.moonlit,
        })
    });
    let env = if lit_by > 0.0 || flared > 0.0 {
        let mut e = env;
        e.daylight += (1.0 - e.daylight.clamp(0.0, 1.0))
            * (crate::fire::FIRE_NIGHT_LIGHT * lit_by).max(flared);
        e
    } else {
        env
    };
    let shown = Shown {
        shape,
        top,
        top_root: top.max(0.0).sqrt(),
        masking,
        env,
        outline,
        backdrop,
        periscope: info.kind == UnitKind::Submarine
            && tb.depth() > SURFACED_MAX_DEPTH
            && lit.scope.is_some(),
        reach: f64::INFINITY,
        post: f64::INFINITY,
        night_max: f64::INFINITY,
    };
    Some(shown.with_bounds(cfg, tb.speed, night_visibility))
}
