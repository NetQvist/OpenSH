//! How far a unit's sensors reach, for the detail levels (`crate::detail`): upper bounds,
//! never below the range at which the sensors' own passes could gain or hold a contact,
//! from the same terms as those passes (the visual culling bound of `Shown::bound`, the
//! acoustic and radar sets' maximum ranges), without visiting any pair. Part of
//! [`super`].

use super::*;

/// The tick's light, weather and visual constants as the visual pass uses them
/// ([`super::update`]), for [`Reach`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct ReachLook {
    env: SensorEnvironment,
    cfg: VisualConfig,
    kf: f64,
    night_visibility: f64,
    realistic: bool,
    /// The data set's moonlight and the moon's weight (`moonlit`).
    moonlit: Option<(factors::Moonlight, f64)>,
    /// The largest daylight a target has by the light where it is or a bright backdrop
    /// (`daylight::place`; 0 without a mission clock).
    brightest: f64,
}

/// [`ReachLook::brightest`] of `state`.
fn brightest(state: &SimState) -> f64 {
    let moon = moonlit(state);
    state.sensors.places.skies().fold(0.0, |m: f64, s| {
        let lit = s.light.lux.max(s.backlight_max_lux());
        m.max(as_seen(daylight::daylight_of_lux(lit), moon))
    })
}

impl ReachLook {
    /// The light and constants of `state` now.
    pub(crate) fn new(state: &SimState) -> Self {
        let (env, cfg, _) = light(state);
        Self {
            env,
            cfg,
            kf: (cfg.fog_factor * cfg.family_fog).clamp(0.0, 1.0),
            night_visibility: state.tuning.night_visibility,
            realistic: state.realism.realistic_sensors,
            moonlit: moonlit(state),
            brightest: brightest(state),
        }
    }
}

/// One unit's sensors as an observer: its eye, its lookouts and its sets' ranges.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Reach {
    /// The eye's terms (`None`: it sees nothing now).
    eye: Option<EyeTerms>,
    lookouts: f64,
    /// The visibility where it is (infinite without a visibility field).
    visibility: f64,
    /// Its own caps on the visual range (an aircraft's eyes, a periscope).
    cap: f64,
    /// The player's lookouts without realistic sensors: no weather.
    unlimited: bool,
    /// The longest range of its hydrophone, active sonar (as heard: a ping betrays the
    /// pinger farther than it reaches), radar and radar warning receiver (m).
    sets: f64,
}

impl Reach {
    /// Unit `id`'s sensors now (nothing for a unit that is not alive).
    pub(crate) fn of(state: &SimState, look: &ReachLook, id: UnitId) -> Self {
        let i = id.index();
        let info = &state.units[i];
        if !info.alive || info.removed || info.kind == UnitKind::Torpedo {
            return Self::default();
        }
        let body = &state.bodies[i];
        let cfg = &look.cfg;
        let scope = (info.kind == UnitKind::Submarine)
            .then(|| periscope::eye(state, id))
            .flatten();
        let eye = match info.kind {
            UnitKind::Aircraft => Some(body.position.y.max(1.0)),
            _ => state
                .damage
                .hull(id)
                .and_then(|d| eye_height(info.kind, body, d.height, scope)),
        };
        let through_periscope =
            info.kind == UnitKind::Submarine && body.depth() > SURFACED_MAX_DEPTH;
        let cap = cfg.eye_cap(
            info.player,
            info.kind == UnitKind::Aircraft,
            through_periscope,
        );
        let visibility = f64::INFINITY;
        let a = &state.sensors.acoustic;
        let hydrophone = a.hydrophone(id).map_or(0.0, |s| s.max_range);
        let sonar = a
            .sonar_set(id)
            .map_or(0.0, |s| s.max_range * acoustic::PING_HEARD_FACTOR);
        let radar = state.sensors.radar.radar(id).map_or(0.0, |s| {
            s.max_range * state.sensors.radar.family.range_factor
        });
        let escort_radar = state
            .asw
            .rows
            .get(i)
            .and_then(|r| r.radar.as_ref())
            .map_or(0.0, |s| s.max_range);
        let aircraft_radar = state.air.radar_range_of(id);
        let receiver = state.sensors.warning.receiver(id).map_or(0.0, |s| {
            s.max_range * state.sensors.warning.family.range_factor
        });
        Self {
            eye: eye.map(|e| EyeTerms::new(cfg, e)),
            lookouts: crate::crew::efficiency(state, id, crate::crew::System::Lookouts),
            visibility,
            cap,
            unlimited: info.player && !look.realistic,
            sets: hydrophone
                .max(sonar)
                .max(radar)
                .max(escort_radar)
                .max(aircraft_radar)
                .max(receiver),
        }
    }

    /// The longest range of the sets alone (m).
    pub(crate) fn sets(&self) -> f64 {
        self.sets
    }

    /// The farthest this observer could see target `t` now (m; 0 for a target that shows
    /// nothing): the visual pass's culling bound for the pair, with the observer's sea
    /// taken as calm (the waves term at most 1).
    pub(crate) fn visual_to(&self, state: &SimState, look: &ReachLook, t: UnitId) -> f64 {
        if self.eye.is_none() {
            return 0.0;
        }
        let ti = t.index();
        let info = &state.units[ti];
        if !info.alive || info.removed {
            return 0.0;
        }
        let scope = (info.kind == UnitKind::Submarine)
            .then(|| {
                let sea = local_sea::unit_sea_state(state, t).unwrap_or(look.env.sea_state);
                periscope::exposure(state, t, sea)
            })
            .flatten();
        let lit = Lit {
            scope,
            glow: state.fire.glow(t),
            flare: state
                .asw
                .illumination(state.bodies[ti].position, state.tick),
            visibility: None,
            moonlit: look.moonlit,
        };
        let Some(s) = shown_target(state, &look.cfg, look.env, ti, lit, look.night_visibility)
        else {
            return 0.0;
        };
        self.bound(look, &s)
    }

    /// The farthest this observer could see any target (m): the bound for the largest,
    /// tallest (`top`, m) and fastest target the visual model rates, lit as the night's
    /// outline at most (burning and flare-lit ships are in play anyway, `detail`).
    pub(crate) fn visual_any(&self, look: &ReachLook, top: f64) -> f64 {
        if self.eye.is_none() {
            return 0.0;
        }
        let cfg = &look.cfg;
        let mut env = look.env;
        // The brightest light any place gives a target, its backdrop included.
        env.daylight = env.daylight.max(look.brightest);
        let shown = Shown {
            // The area term's largest value (its clamp at 3).
            shape: Shape::Fixed(9.0 * cfg.enemy_surface.abs()),
            top,
            top_root: top.max(0.0).sqrt(),
            masking: 1.0,
            env,
            outline: true,
            backdrop: None,
            periscope: false,
            reach: f64::INFINITY,
            post: f64::INFINITY,
            night_max: f64::INFINITY,
        }
        .with_bounds(cfg, 2.0 * cfg.enemy_speed, look.night_visibility);
        self.bound(look, &shown)
    }

    fn bound(&self, look: &ReachLook, s: &Shown) -> f64 {
        let Some(eye) = self.eye else {
            return 0.0;
        };
        // The thicker of the two places' weather, as the pass takes it; none for the
        // player's lookouts without realistic sensors.
        let visibility = if self.unlimited {
            f64::INFINITY
        } else {
            s.env.visibility.min(self.visibility)
        };
        let b = range_bound(
            eye,
            self.lookouts.max(0.0),
            look.kf,
            [s.reach, s.post, visibility, s.top_root, s.night_max],
        );
        b.min(self.cap)
    }
}
