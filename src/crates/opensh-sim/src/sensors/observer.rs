//! The visual pass of each observer over the targets it may see.

use super::*;

/// The visual pass of observer `o` over its row `row` (non-idle set `busy`): the targets
/// it may see (the broad phase) and those whose track is not idle, in target order;
/// detection, the tracks, and the contact events (in target order). `visit` is a buffer.
pub(super) fn observe(
    look: &Look,
    o: usize,
    row: &mut TrackRow,
    busy: &mut IdSet,
    visit: &mut IdSet,
    events: &mut Vec<SimEvent>,
) {
    let ob = Observer::new(look, o);
    visit_targets(look, &ob, busy, visit);
    let Look {
        state,
        tick,
        velocities,
        ..
    } = *look;
    let Observer { eye_terms, .. } = ob;
    let mut cursor = 0;
    for t in visit.iter() {
        let target = UnitId(t as u32);
        let tb = &state.bodies[t];
        // The track, or a fresh one kept only if this visit touches it (`table`).
        let mut fresh = None;
        let track = match row.seek(&mut cursor, t) {
            Some(track) => track,
            None => fresh.insert(Track::default()),
        };
        // A held contact in sight between its re-evaluations stays in sight.
        let kept = track.held
            && track.in_view
            && eye_terms.is_some()
            && !(tick.0 + o as u64 + t as u64).is_multiple_of(HELD_RECHECK_TICKS);
        if kept {
            track.last_seen = tick;
            track.last_position = tb.position;
            track.last_velocity = velocities[t];
            continue;
        }
        let in_sight = eye_terms
            .filter(|_| t != o)
            .and_then(|eye| sighting(look, &ob, t, tb, eye));
        follow(look, &ob, track, target, in_sight, events);
        let idle = track.idle();
        if let Some(fresh) = fresh {
            table::keep(row, cursor, t, fresh);
        }
        busy.set(t, !idle);
    }
}

/// What observer `o` brings to its pass: its eye, lookouts, weather and caps on the range
/// (the first step of [`observe`]).
#[derive(Clone, Copy)]
struct Observer<'a> {
    observer: UnitId,
    body: &'a Body,
    aircraft_observer: bool,
    ai_observer: bool,
    through_periscope: bool,
    merchant_observer: bool,
    eye: Option<f64>,
    eye_terms: Option<EyeTerms>,
    lookout: f64,
    unlimited: bool,
    observer_visibility: Option<f64>,
    observer_sea: f64,
    waves: f64,
    cap: f64,
    visibility: f64,
}

impl<'a> Observer<'a> {
    fn new(look: &Look<'a>, o: usize) -> Self {
        let Look {
            state,
            cfg,
            realistic,
            lookouts,
            local_visibility,
            scope_eyes,
            ..
        } = *look;
        let observer = UnitId(o as u32);
        let scope_eye = scope_eyes[o];
        let info = &state.units[o];
        let body = &state.bodies[o];
        let aircraft_observer = info.kind == UnitKind::Aircraft;
        let ai_observer = !info.player;
        let through_periscope =
            info.kind == UnitKind::Submarine && body.depth() > SURFACED_MAX_DEPTH;
        let merchant_observer = matches!(
            &state.classes[info.class.0 as usize].params,
            ClassParams::Ship(p) if p.is_merchant()
        );
        let eye = match state.damage.hull(observer) {
            // A unit out of play looks at nothing: its contacts fade as out of sight
            // (`detail`).
            _ if !state.detail.observes(observer) => None,
            _ if aircraft_observer && info.alive => Some(body.position.y.max(1.0)),
            Some(dims) if info.alive => eye_height(info.kind, body, dims.height, scope_eye),
            _ => None,
        };
        let eye_terms = eye.map(|e| EyeTerms::new(cfg, e));
        let lookout = lookouts.get(o).copied().unwrap_or(1.0);
        let unlimited = info.player && !realistic;
        let observer_visibility = local_visibility.get(o).copied();
        // The sea where the observer is (none for the player's sensors without realistic
        // sensors): its waves term.
        let observer_sea = if unlimited {
            0.0
        } else {
            local_sea::unit_sea_state(state, observer)
                .unwrap_or(state.sensors.environment.sea_state)
        };
        let waves = waves_term(cfg, observer_sea);
        // The observer's own caps on the range.
        let mut cap = f64::INFINITY;
        if aircraft_observer {
            cap = cap.min(cfg.aircraft_range);
        }
        if through_periscope {
            cap = cap.min(cfg.periscope_range);
        }
        let visibility = observer_visibility.unwrap_or(f64::INFINITY);
        Observer {
            observer,
            body,
            aircraft_observer,
            ai_observer,
            through_periscope,
            merchant_observer,
            eye,
            eye_terms,
            lookout,
            unlimited,
            observer_visibility,
            observer_sea,
            waves,
            cap,
            visibility,
        }
    }
}

/// The targets observer `ob` visits: those not idle, and those the broad phase finds
/// within the widest culling bound (the second step of [`observe`]).
fn visit_targets(look: &Look, ob: &Observer, busy: &IdSet, visit: &mut IdSet) {
    let Look {
        n,
        kf,
        widest,
        brute,
        index,
        ..
    } = *look;
    let Observer {
        body,
        eye_terms,
        lookout,
        unlimited,
        waves,
        cap,
        visibility,
        ..
    } = *ob;
    // The targets to visit: those not idle, and those the broad phase finds within the
    // widest culling bound (every target when comparing with the brute force).
    visit.reset(n);
    if brute {
        (0..n).for_each(|t| visit.insert(t));
    } else {
        visit.union_with(busy);
        if let Some(eye) = eye_terms {
            let capped = cap * (1.0 + CULL_MARGIN);
            let radius = if unlimited {
                capped
            } else {
                let mut terms = widest;
                terms[1] *= waves;
                terms[2] = terms[2].min(visibility);
                range_bound(eye, lookout, kf, terms).min(capped)
            };
            let p = body.position;
            index.query(p.x, p.z, radius, |t| visit.insert(t as usize));
        }
    }
}

/// The time observer `ob` takes to see target `t` (body `tb`) from its eye `eye`, or `None`
/// when it cannot see it.
fn sighting(look: &Look, ob: &Observer, t: usize, tb: &Body, eye: EyeTerms) -> Option<f64> {
    let Look {
        cfg,
        kf,
        night_visibility,
        shown,
        ..
    } = *look;
    let Observer {
        body,
        aircraft_observer,
        ai_observer,
        through_periscope,
        merchant_observer,
        lookout,
        unlimited,
        observer_visibility,
        observer_sea,
        waves,
        cap,
        visibility,
        ..
    } = *ob;
    let s = shown[t].as_ref()?;
    if ai_observer && s.top < cfg.ai_min_height {
        return None;
    }
    let d = tb.position - body.position;
    let d2 = d.x * d.x + d.z * d.z;
    // Cheap early-out: beyond any range this observer could reach (exact: the
    // bound is never below the effective range).
    let bound = if unlimited {
        cap * (1.0 + CULL_MARGIN)
    } else {
        s.bound(eye, lookout, visibility, kf, waves)
            .min(cap * (1.0 + CULL_MARGIN))
    };
    if !(bound > 0.0 && d2 <= bound * bound) {
        return None;
    }
    let range = d2.sqrt();
    let area = s.shape.area(tb, body.position, cfg.aspect);
    // The range by the light on the target (night, fire, star shells).
    let lit_range = |env: &SensorEnvironment| {
        visual_range_from(cfg, env, eye, area, s.top_root, tb.speed)
            * (1.0 - (1.0 - night_visibility) * (1.0 - env.daylight.clamp(0.0, 1.0)))
    };
    // The weather at the observer too (the thicker of the two places; the sea
    // the observer's), or none for the player's sensors without realistic sensors.
    let target_env = if unlimited {
        SensorEnvironment {
            visibility: f64::INFINITY,
            sea_state: 0.0,
            ..s.env
        }
    } else {
        let visibility = match observer_visibility {
            Some(v) if v < s.env.visibility => v,
            _ => s.env.visibility,
        };
        SensorEnvironment {
            visibility,
            sea_state: observer_sea,
            ..s.env
        }
    };
    let mut max = lit_range(&target_env);
    // A hull above the water stands out against the night sky's horizon: close
    // in it is seen as by `SILHOUETTE_NIGHT_LIGHT`, out to
    // `SILHOUETTE_NIGHT_RANGE`.
    if s.outline && s.env.daylight < SILHOUETTE_NIGHT_LIGHT {
        let outline = lit_range(&SensorEnvironment {
            daylight: SILHOUETTE_NIGHT_LIGHT,
            ..target_env
        })
        .min(SILHOUETTE_NIGHT_RANGE);
        max = max.max(outline);
    }
    // Against the twilight glow over the sun or in the moon's glitter path the
    // hull is seen by the background's light, to the horizon.
    if let Some(b) = s.backdrop {
        let backlit = b.daylight(opensh_core::angle::bearing_of(d).to_degrees());
        if backlit > s.env.daylight {
            max = max.max(lit_range(&SensorEnvironment {
                daylight: backlit,
                ..target_env
            }));
        }
    }
    max *= if unlimited { 1.0 } else { s.masking } * lookout;
    if aircraft_observer {
        max = max.min(cfg.aircraft_range);
    }
    if through_periscope {
        max = max.min(cfg.periscope_range);
    }
    if merchant_observer && s.periscope {
        max *= MERCHANT_PERISCOPE_LOOKOUT;
    }
    detection_time(cfg, range, max)
}

/// The track `track` of observer `ob` on `target` after this tick's look (`in_sight`: the
/// time to see it, if in sight): progress, contact gained or lost.
fn follow(
    look: &Look,
    ob: &Observer,
    track: &mut Track,
    target: UnitId,
    in_sight: Option<f64>,
    events: &mut Vec<SimEvent>,
) {
    let Look {
        state,
        tick,
        cfg,
        velocities,
        ..
    } = *look;
    let Observer { observer, eye, .. } = *ob;
    let o = observer.index();
    let t = target.index();
    let tb = &state.bodies[t];
    match in_sight {
        Some(time) => {
            track.in_view = true;
            track.last_seen = tick;
            track.last_position = tb.position;
            track.last_velocity = velocities[t];
            if !track.held {
                let bonus = track
                    .lost_at
                    .is_some_and(|l| (tick.0 - l.0) as f64 * DT <= cfg.tracking_decay);
                let rate = if bonus { cfg.tracking_modifier } else { 1.0 };
                track.progress += rate * DT / time;
                track.note_eta(rate, time);
                if track.progress >= 1.0 {
                    track.held = true;
                    track.progress = 0.0;
                    events.push(SimEvent {
                        tick,
                        kind: SimEventKind::ContactGained { observer, target },
                    });
                }
            }
        }
        None => {
            track.in_view = false;
            track.eta = None;
            // Progress fades rather than resets: a lookout who half-saw something
            // keeps looking there (a periscope raised again soon is seen sooner).
            track.progress = (track.progress - DT / PROGRESS_FADE).max(0.0);
            let unseen = (tick.0 - track.last_seen.0) as f64 * DT;
            let gone = eye.is_none() && !state.units[o].alive;
            if track.held && (unseen >= cfg.contact_decay || gone) {
                track.held = false;
                track.lost_at = Some(tick);
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ContactLost { observer, target },
                });
            }
        }
    }
}

/// [`observe`] for the consecutive observers from `first` (rows `rows`, non-idle sets
/// `busy`), with a lane's own visit buffer and events.
pub(super) fn observe_block(
    look: &Look,
    first: usize,
    rows: &mut [TrackRow],
    busy: &mut [IdSet],
    lane: &mut (IdSet, Vec<SimEvent>),
) {
    let (visit, events) = lane;
    events.clear();
    for (k, (row, busy)) in rows.iter_mut().zip(busy.iter_mut()).enumerate() {
        observe(look, first + k, row, busy, visit, events);
    }
}
