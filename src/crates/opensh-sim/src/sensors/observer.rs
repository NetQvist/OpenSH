//! The visual pass of each observer over the targets it may see.

use super::*;

/// The visual pass of observer `o` over its row `row` (non-idle set `busy`): the targets
/// it may see (the broad phase) and those whose track is not idle, in target order;
/// detection, the tracks, and the contact events (in target order). `visit` is a buffer.
/// An enemy eye looks only at its detection rounds; in between its held contacts in view
/// follow their targets.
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
    let waiting = ob.ai_observer && ob.round.is_none();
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
        // A held contact in sight stays in sight between the looks at it: an enemy eye's
        // between its rounds (at every round it looks again), the watch's between its
        // re-evaluations.
        let between_looks = if ob.ai_observer {
            waiting
        } else {
            !(tick.0 + o as u64 + t as u64).is_multiple_of(HELD_RECHECK_TICKS)
        };
        let kept = track.held && track.in_view && eye_terms.is_some() && between_looks;
        if kept {
            track.last_seen = tick;
            track.last_position = tb.position;
            track.last_velocity = velocities[t];
            continue;
        }
        if waiting {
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

/// What observer `o` brings to its pass: its eye, lookouts, weather, caps on the range
/// and its rule (the first step of [`observe`]).
#[derive(Clone, Copy)]
struct Observer<'a> {
    observer: UnitId,
    body: &'a Body,
    /// An enemy eye (the enemy's rule and rounds) rather than the player's watch.
    ai_observer: bool,
    /// The length of the enemy eye's round ending now (`None`: not its round).
    round: Option<f64>,
    eye: Option<f64>,
    eye_terms: Option<EyeTerms>,
    lookout: f64,
    unlimited: bool,
    observer_visibility: Option<f64>,
    observer_sea: f64,
    /// The eye's band (m): its set's range; an enemy unit's own record's, with the lowest
    /// target top it sees and its own sensitivity (`sight::ai_eye`).
    cap: f64,
    min_range: f64,
    min_height: f64,
    /// Its record's `MinSurface` (m²; 0 in every visual record, as read).
    min_surface: f64,
    sensitivity: f64,
    /// The player's watch's set record (the bridge watch's or the periscope's).
    set: detect::CrewRecord,
    /// The enemy's waves term's and the crew's wave height (m) at the observer: the same
    /// sea figure (`detect::wave_figure`).
    waves: f64,
    wave_height: f64,
    /// The observer's speed as the crew's own-speed term counts it (`sight::speed_share`).
    own_share: f64,
    /// The visibility × this: on the player's side the night's fog distance
    /// (`factors::NightFogDistance`) and the pack option's night cut on its lookouts
    /// ([`night_cut`]); 1 for the enemy's eyes, which neither reaches.
    night_cut: f64,
    /// An enemy eye with the packs' wolfpack record under the data set's rule
    /// (`pack_eye`; `None`: the enemy's rule as usual), and the weather level it reads.
    pack: Option<pack_eye::PackEye>,
    weather_level: i64,
}

impl<'a> Observer<'a> {
    fn new(look: &Look<'a>, o: usize) -> Self {
        let Look {
            state,
            tick,
            cfg,
            realistic,
            lookouts,
            local_visibility,
            scope_eyes,
            rounds,
            night_visibility,
            night_fog,
            ..
        } = *look;
        let observer = UnitId(o as u32);
        let scope_eye = scope_eyes[o];
        let info = &state.units[o];
        let body = &state.bodies[o];
        let aircraft_observer = info.kind == UnitKind::Aircraft;
        let ai_observer = !info.player;
        let through_periscope = info.kind == UnitKind::Submarine && !state.on_surface(observer);
        // An enemy ship, boat or aircraft sees with the visual record its `.sns` links.
        let own_eye = ai_observer.then(|| ai_eye(state, observer));
        let eye = match state.damage.hull(observer) {
            // A unit out of play looks at nothing: its contacts fade as out of sight
            // (`detail`).
            _ if !state.detail.observes(observer) => None,
            // Its `.sns` links no visual record: it sees nothing.
            _ if matches!(own_eye, Some(None)) => None,
            _ if aircraft_observer && info.alive => Some(body.position.y.max(1.0)),
            Some(dims) if info.alive => {
                eye_height(info.kind, body, dims.height, !through_periscope, scope_eye)
            }
            _ => None,
        };
        let eye_terms = eye.map(EyeTerms::new);
        let lookout = lookouts.get(o).copied().unwrap_or(1.0);
        let unlimited = info.player && !realistic;
        let observer_visibility = local_visibility.get(o).copied();
        // The sea where the observer is (none for the player's sensors without realistic
        // sensors).
        let observer_sea = if unlimited {
            0.0
        } else {
            local_sea::unit_sea_state(state, observer)
                .unwrap_or(state.sensors.environment.sea_state)
        };
        // The eye's band: its set's range (the data's long contact range without a set).
        let cap = unit_eye_cap(state, observer, through_periscope);
        // The packs' wolfpack record sees by its own rule where the data set's profile
        // gives one (`pack_eye`).
        let pack = own_eye
            .flatten()
            .filter(|e| e.pack)
            .and(state.tuning.pack_eye);
        let weather_level = pack.map_or(0, |_| pack_eye::weather_level(state));
        let (min_range, min_height, min_surface, sensitivity) = match own_eye.flatten() {
            Some(e) => (e.band.0, e.min_height, e.min_surface, e.sensitivity),
            None => (cfg.ai_min_range, cfg.ai_min_height, 0.0, cfg.ai_sensitivity),
        };
        let set = if through_periscope {
            cfg.periscope
        } else {
            cfg.watch
        };
        // The sea's mean rise or fall at the observer (m, from its sea state): the enemy's
        // waves term and the crew's wave height take the same sea figure
        // (`detect::wave_figure`).
        let wave_height = detect::wave_figure_of(observer_sea);
        let waves = wave_height;
        Observer {
            observer,
            body,
            ai_observer,
            round: ai_observer.then(|| rounds.round(observer, tick)).flatten(),
            eye,
            eye_terms,
            lookout,
            unlimited,
            observer_visibility,
            observer_sea,
            cap,
            min_range,
            min_height,
            min_surface,
            sensitivity,
            set,
            waves,
            wave_height,
            own_share: speed_share(state, observer, body.speed),
            night_cut: night_cut(state, ai_observer, body.position, night_visibility)
                * if ai_observer { 1.0 } else { night_fog },
            pack,
            weather_level,
        }
    }
}

/// The night cut on an observer's visibility: with the pack option `pack_night_vision_cut`
/// on, a player-side observer's visibility × [`night_vision_factor`] of the data set's
/// factor at the sun's height where the observer is; 1 for the enemy's eyes (never cut)
/// and with the option off.
pub(super) fn night_cut(
    state: &SimState,
    ai_observer: bool,
    position: DVec3,
    night_visibility: f64,
) -> f64 {
    if ai_observer
        || !state
            .fidelity
            .on(crate::fidelity::Switch::PackNightVisionCut)
    {
        return 1.0;
    }
    // Without a mission clock there is no sun: the darkness stands in for its depth below
    // the horizon (*ours*).
    let sun = daylight::place::sky_at(state, position).map_or_else(
        || -NIGHT_CUT_SUN_DEG * (1.0 - state.sensors.environment.daylight.clamp(0.0, 1.0)),
        |p| p.light.sun_elevation_deg,
    );
    night_vision_factor(night_visibility, sun)
}

/// Sun depth below the horizon (degrees) at which the night cut is complete. *Reference.*
pub const NIGHT_CUT_SUN_DEG: f64 = 15.0;

/// The night cut at sun height `sun_deg` (degrees) for the data set's factor `factor`: 1
/// with the sun at or above the horizon, `factor` from [`NIGHT_CUT_SUN_DEG`] below it,
/// linear in between.
pub fn night_vision_factor(factor: f64, sun_deg: f64) -> f64 {
    let depth = (-sun_deg / NIGHT_CUT_SUN_DEG).clamp(0.0, 1.0);
    1.0 - (1.0 - factor.clamp(0.0, 1.0)) * depth
}

/// The targets observer `ob` visits: those not idle, and those the broad phase finds
/// within its band and the horizon (the second step of [`observe`]); an enemy eye between
/// its rounds visits only those not idle.
fn visit_targets(look: &Look, ob: &Observer, busy: &IdSet, visit: &mut IdSet) {
    let Look {
        n,
        widest_top_root,
        brute,
        index,
        ..
    } = *look;
    visit.reset(n);
    if brute {
        (0..n).for_each(|t| visit.insert(t));
        return;
    }
    visit.union_with(busy);
    if ob.ai_observer && ob.round.is_none() {
        return;
    }
    if let Some(eye) = ob.eye_terms {
        // The enemy's eyes have no horizon.
        let reach = if ob.ai_observer {
            ob.cap
        } else {
            ob.cap.min(horizon(eye.root, widest_top_root))
        };
        let radius = reach * (1.0 + CULL_MARGIN);
        let p = ob.body.position;
        index.query(p.x, p.z, radius, |t| visit.insert(t as usize));
    }
}

/// The rate per second at which observer `ob` sees target `t` (body `tb`) from its eye
/// `eye` (its crew factor included), or `None` when it lies outside the eye's limits
/// (band, horizon, height).
fn sighting(look: &Look, ob: &Observer, t: usize, tb: &Body, eye: EyeTerms) -> Option<f64> {
    let Look { cfg, shown, .. } = *look;
    let s = shown[t].as_ref()?;
    if ob.ai_observer && s.top < ob.min_height {
        return None;
    }
    let d = tb.position - ob.body.position;
    let d2 = d.x * d.x + d.z * d.z;
    // The enemy's eyes have no horizon: the band, the arcs, the height band and the
    // strength are their only limits; the player's watch keeps the earth's curvature.
    let reach = if ob.ai_observer {
        ob.cap
    } else {
        ob.cap.min(horizon(eye.root, s.top_root))
    };
    if !(reach > 0.0 && d2 <= reach * reach) {
        return None;
    }
    let distance = d2.sqrt();
    let band = (if ob.ai_observer { ob.min_range } else { 0.0 }, ob.cap);
    if distance < band.0 {
        return None;
    }
    // Another hull standing between blanks an enemy eye's look at a boat for this round.
    if ob.ai_observer
        && look.state.units[t].kind == UnitKind::Submarine
        && super::blocking::blocked(look.state, look.index, ob.observer, UnitId(t as u32), s.top)
    {
        return Some(0.0);
    }
    // The packs' wolfpack eye: its level from the distance and the weather level alone, in
    // place of the fall-off and the factors (`pack_eye`); a manned eye only.
    if let Some(pack) = ob.pack {
        let level = pack.level(distance, ob.weather_level);
        let rate = pack_eye::rate(level, &cfg.ai_keys(), ob.sensitivity);
        return Some(if ob.lookout > 0.0 {
            rate * ob.lookout
        } else {
            0.0
        });
    }
    // The weather at the observer too (the thicker of the two places; the sea the
    // observer's), with the pack option's night cut on the player's lookouts.
    let visibility = match ob.observer_visibility {
        Some(v) if v < s.env.visibility => v,
        _ => s.env.visibility,
    } * ob.night_cut;
    // The light on the target from the observer's direction (`daylight::envlight`). The
    // enemy's eyes take all of it: their rule divides it by the data's light factor before
    // holding it to 1, so a bright sun, a lamp or a gun flash still counts above full light
    // where that factor is over 1. The player's crew reads at most full light.
    let seen = s
        .light
        .towards(d.x.atan2(-d.z).to_degrees(), ob.ai_observer)
        .max(0.0);
    let light = if ob.ai_observer { seen } else { seen.min(1.0) };
    let sight = Sighting {
        distance,
        band,
        env: SensorEnvironment {
            daylight: light,
            visibility,
            sea_state: ob.observer_sea,
        },
        area: s.shape.area(tb, ob.body.position, 1.0),
        seen: if ob.ai_observer {
            s.seen.area(tb, ob.body.position, ob.min_height)
        } else {
            0.0
        },
        min_surface: ob.min_surface,
        target_speed: tb.speed,
        own_speed: ob.body.speed,
        target_share: speed_share(look.state, UnitId(t as u32), tb.speed),
        own_share: ob.own_share,
        eye: eye.height,
        top: s.top,
        waves: ob.waves,
        wave_height: ob.wave_height,
    };
    let rate = if ob.ai_observer {
        cfg.ai_rate(&sight, ob.sensitivity)
    } else {
        // A sweeping set sees only inside its sweep's window with realistic sensors on; its sectors are read as all round.
        let bearing = d.x.atan2(-d.z) - ob.body.heading;
        let all_round = [(0.0, ob.set.sectors)];
        let beam = look
            .state
            .sensors
            .watch_beams
            .get(ob.observer.index())
            .copied()
            .unwrap_or_default();
        let open = ob.unlimited
            || !ob.set.sweeping()
            || detect::in_sweep_window(
                &beam,
                ob.set.sweep_period,
                ob.set.sweep_arc,
                &all_round,
                bearing,
            );
        if open {
            cfg.crew_rate(&sight, &ob.set, !ob.unlimited, None)
        } else {
            0.0
        }
    };
    Some(rate * ob.lookout.max(0.0))
}

/// The track `track` of observer `ob` on `target` after this tick's look (`in_sight`: the
/// rate at which it is seen, if within the eye's limits): the draw, the contact gained,
/// renewed or lost.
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
        seed,
        velocities,
        ..
    } = *look;
    let Observer { observer, eye, .. } = *ob;
    let o = observer.index();
    let t = target.index();
    let tb = &state.bodies[t];
    let unseen = (tick.0.saturating_sub(track.last_seen.0)) as f64 * DT;
    let round = if ob.ai_observer { ob.round } else { None };
    let hears = {
        let a = &state.sensors.acoustic;
        a.hears(observer, target) || a.sonar_fix(observer, target).is_some()
    };
    // The enemy: a contact the eye holds, or one another sensor of the ship holds (plainly ×200).
    let known = if track.held {
        detect::Known::Own
    } else if round.is_some() && hears {
        detect::Known::Helped
    } else {
        detect::Known::No
    };
    // The crew: a contact any of its sets reported within the decay time:
    // the held value × a sweeping set's rate, or in place of a
    // non-sweeping set's base rate (at least 1 per second).
    let crew = cfg.crew_keys(&ob.set);
    let since = if hears {
        Some(0.0)
    } else {
        (track.held || track.lost_at.is_some()).then_some(unseen)
    };
    let held = since.and_then(|t| detect::crew_held(&crew, t));
    // The enemy: a lost boat near where the ship reckons it is found faster
    // (`documentation/simulation/escorts/contacts-and-crews.md`; `asw::escort::regain_factor`).
    let regain = if round.is_some() && known != detect::Known::Own {
        crate::asw::escort::regain_factor(state, observer, target)
    } else {
        1.0
    };
    let chance = in_sight.map_or(0.0, |rate| {
        let rate = rate * regain;
        let rate = match (round, held) {
            (None, Some(h)) if crew.sweeping => rate * h,
            (None, Some(h)) if crew.base_rate > 0.0 => rate / crew.base_rate * h.max(1.0),
            _ => rate,
        };
        detect::look_chance(rate, known, round)
    });
    let seen = chance > 0.0
        && detect::draw(seed, tick, observer, target, detect::VISUAL) < chance
        && !hidden(look, ob, target);
    if seen {
        track.in_view = true;
        track.last_seen = tick;
        track.last_position = tb.position;
        track.last_velocity = velocities[t];
        track.eta = None;
        if !track.held {
            track.held = true;
            events.push(SimEvent {
                tick,
                kind: SimEventKind::ContactGained { observer, target },
            });
        }
        return;
    }
    // An enemy eye last caught a contact it kept in view at the round before this one: its
    // grace counts from there, as every enemy sensor's does.
    if let Some(length) = ob.round.filter(|_| track.held && track.in_view) {
        let caught = Tick(tick.0.saturating_sub(detect::round_ticks(length)));
        track.last_seen = track.last_seen.min(caught);
    }
    track.in_view = false;
    match in_sight {
        Some(rate) if !track.held => track.note_rate(rate),
        _ => track.eta = None,
    }
    let unseen = (tick.0.saturating_sub(track.last_seen.0)) as f64 * DT;
    let gone = eye.is_none() && !state.units[o].alive;
    // The enemy's eyes keep a contact only the 3 s grace after their last
    // sighting (`grace`); the player's watch keeps the data's decay time.
    let decay = if ob.ai_observer {
        detect::CONTACT_GRACE
    } else {
        cfg.contact_decay
    };
    if track.held && (unseen >= decay || gone) {
        track.held = false;
        track.lost_at = Some(tick);
        events.push(SimEvent {
            tick,
            kind: SimEventKind::ContactLost { observer, target },
        });
    }
}

/// Whether other hulls hide `target` from the player's watch (`blocking::Screens`; an enemy
/// eye's own test is part of its rate, [`sighting`]). A contact hidden this way is not
/// renewed: it stays for the time the watch keeps one out of sight.
fn hidden(look: &Look, ob: &Observer, target: UnitId) -> bool {
    !ob.ai_observer
        && ob
            .eye
            .is_some_and(|height| look.screens.hide(ob.observer, height, target))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_night_cut_ramps_with_the_sun() {
        // From 1 at the horizon to the data set's factor 15 degrees below it.
        assert_eq!(night_vision_factor(0.5, 10.0), 1.0);
        assert_eq!(night_vision_factor(0.5, 0.0), 1.0);
        assert!((night_vision_factor(0.5, -7.5) - 0.75).abs() < 1e-12);
        assert_eq!(night_vision_factor(0.5, -15.0), 0.5);
        assert_eq!(night_vision_factor(0.5, -40.0), 0.5);
        assert_eq!(night_vision_factor(1.0, -40.0), 1.0, "stock: no cut");
    }

    #[test]
    fn the_night_cut_never_reaches_an_enemy_eye() {
        let mut state = SimState::new(1);
        state.sensors.environment.daylight = 0.0;
        let at = DVec3::ZERO;
        // Off by default in every set.
        assert_eq!(night_cut(&state, false, at, 0.5), 1.0);
        state
            .fidelity
            .set(crate::fidelity::Switch::PackNightVisionCut, true);
        assert_eq!(night_cut(&state, true, at, 0.5), 1.0, "the enemy's eyes");
        // The player's lookouts: no clock here, so the darkness stands in for the sun.
        assert_eq!(night_cut(&state, false, at, 0.5), 0.5);
        state.sensors.environment.daylight = 0.5;
        assert!((night_cut(&state, false, at, 0.5) - 0.75).abs() < 1e-12);
        state.sensors.environment.daylight = 1.0;
        assert_eq!(night_cut(&state, false, at, 0.5), 1.0);
    }
}
