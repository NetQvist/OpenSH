//! How far a unit's sensors reach, for the detail levels (`crate::detail`): upper bounds,
//! never below the range at which the sensors' own passes could gain or hold a contact,
//! from the same terms as those passes (the eye's band and the horizon, the acoustic and
//! radar sets' maximum ranges), without visiting any pair. Part of [`super`].

use super::*;

/// The tick's light and weather as the visual pass uses them
/// ([`super::update`]), for [`Reach`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct ReachLook {
    env: SensorEnvironment,
    /// The data set's moonlight and the moon's weight (`moonlit`).
    moonlit: Option<(factors::Moonlight, f64)>,
}

impl ReachLook {
    /// The light and constants of `state` now.
    pub(crate) fn new(state: &SimState) -> Self {
        let (env, _, _) = light(state);
        Self {
            env,
            moonlit: moonlit(state),
        }
    }
}

/// One unit's sensors as an observer: its eye, its lookouts and its sets' ranges.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Reach {
    /// The eye's terms (`None`: it sees nothing now).
    eye: Option<EyeTerms>,
    lookouts: f64,
    /// Its eye's band: its set's range (an AI lookout's, an aircraft's eyes, the watch's,
    /// a periscope's).
    cap: f64,
    /// The longest range of its hydrophone, active sonar (as heard: a ping betrays the
    /// pinger farther than it reaches), radar and radar warning receiver (m).
    sets: f64,
    /// An enemy unit: its eyes have no horizon (twoteam/ai_escorts_spec_two_team.md 2.2 (A)).
    ai: bool,
}

/// The ranges of a unit's sensors from the data (m; 0 where it has none): for the
/// navigation map's sensor circles (twoteam/behaviour_spec_two_team.md 8.9 (A)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SensorRanges {
    /// The end of the eye's band: an AI lookout's `AI_Visual` set, an aircraft's, the
    /// watch's or the periscope's.
    pub visual: f64,
    /// The hydrophone's `MaxRange`.
    pub hydrophone: f64,
    /// The active sonar's `MaxRange`.
    pub sonar: f64,
    /// The longest radar's range (a boat's set with its family's range factor, an escort's
    /// or an aircraft's set).
    pub radar: f64,
    /// The bearing limits (radians off the bow, the same on both sides; `MinBearing`,
    /// `MaxBearing`, the minimum never above the maximum: `sensors::acoustic::bow_arc`) of
    /// the eyes, the hydrophone and the sonar; (0, π) all round. The radar
    /// is drawn all round (its records' limits are not read: every radar record of the three
    /// sets' `AI_Sensors.dat` has 0–180°, and the packs' one arc, `FuMO71`, is linked by no
    /// `.sns`; answers_round5_detect B 8.9 (A)).
    pub visual_arc: (f64, f64),
    pub hydrophone_arc: (f64, f64),
    pub sonar_arc: (f64, f64),
}

/// All round: bearing limits from the bow to the stern.
pub const ALL_ROUND: (f64, f64) = (0.0, std::f64::consts::PI);

impl Default for SensorRanges {
    fn default() -> Self {
        Self {
            visual: 0.0,
            hydrophone: 0.0,
            sonar: 0.0,
            radar: 0.0,
            visual_arc: ALL_ROUND,
            hydrophone_arc: ALL_ROUND,
            sonar_arc: ALL_ROUND,
        }
    }
}

/// Unit `id`'s sensor ranges now (all 0 for a unit that is not alive and for a torpedo).
pub fn sensor_ranges(state: &SimState, id: UnitId) -> SensorRanges {
    let info = &state.units[id.index()];
    if !info.alive || info.removed || info.kind == UnitKind::Torpedo {
        return SensorRanges::default();
    }
    let through_periscope =
        info.kind == UnitKind::Submarine && state.bodies[id.index()].depth() > SURFACED_MAX_DEPTH;
    let a = &state.sensors.acoustic;
    let radar = state
        .sensors
        .radar
        .radar(id)
        .map_or(0.0, |s| {
            s.max_range * state.sensors.radar.family.range_factor
        })
        .max(
            state
                .asw
                .rows
                .get(id.index())
                .and_then(|r| r.radar.as_ref())
                .map_or(0.0, |s| s.max_range),
        )
        .max(state.air.radar_range_of(id));
    let eye_arc = if !info.player && info.kind != UnitKind::Aircraft {
        ai_eye(state, id).map_or(ALL_ROUND, |e| e.bearings)
    } else {
        ALL_ROUND
    };
    SensorRanges {
        visual: unit_eye_cap(state, id, through_periscope),
        hydrophone: a.hydrophone(id).map_or(0.0, |s| s.max_range),
        sonar: a.sonar_set(id).map_or(0.0, |s| s.max_range),
        radar,
        visual_arc: eye_arc,
        hydrophone_arc: a.hydrophone(id).map_or(ALL_ROUND, |s| s.bearings),
        sonar_arc: a.sonar_set(id).map_or(ALL_ROUND, |s| s.bearings),
    }
}

impl Reach {
    /// Unit `id`'s sensors now (nothing for a unit that is not alive).
    pub(crate) fn of(state: &SimState, _look: &ReachLook, id: UnitId) -> Self {
        let i = id.index();
        let info = &state.units[i];
        if !info.alive || info.removed || info.kind == UnitKind::Torpedo {
            return Self::default();
        }
        let body = &state.bodies[i];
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
        let cap = unit_eye_cap(state, id, through_periscope);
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
            eye: eye.map(EyeTerms::new),
            lookouts: crate::crew::efficiency(state, id, crate::crew::System::Lookouts),
            cap,
            sets: hydrophone
                .max(sonar)
                .max(radar)
                .max(escort_radar)
                .max(aircraft_radar)
                .max(receiver),
            ai: !info.player,
        }
    }

    /// The longest range of the sets alone (m).
    pub(crate) fn sets(&self) -> f64 {
        self.sets
    }

    /// The farthest this observer could see target `t` now (m; 0 for a target that shows
    /// nothing): the visual pass's bound for the pair (its eye's band, and the horizon for
    /// the player's watch).
    pub(crate) fn visual_to(&self, state: &SimState, look: &ReachLook, t: UnitId) -> f64 {
        if self.eye.is_none() {
            return 0.0;
        }
        let ti = t.index();
        let info = &state.units[ti];
        if !info.alive || info.removed {
            return 0.0;
        }
        let masts = (info.kind == UnitKind::Submarine)
            .then(|| periscope::masts(state, t))
            .flatten();
        let lit = Lit {
            scope: masts.and_then(|m| periscope::exposure_of(&m)),
            masts: masts.unwrap_or_default(),
            glow: super::firelight::lamp_on(state, t),
            flare: state
                .asw
                .illumination(state.bodies[ti].position, state.tick),
            // The bound reads only the target's height: no searchlight needed.
            beams: Default::default(),
            flash: state.sensors.gun_flash(t, state.tick),
            visibility: None,
            moonlit: look.moonlit,
        };
        let Some(s) = shown_target(state, look.env, ti, lit) else {
            return 0.0;
        };
        self.bound(s.top_root)
    }

    /// The farthest this observer could see any target as tall as `top` (m): its eye's
    /// band and the horizon.
    pub(crate) fn visual_any(&self, _look: &ReachLook, top: f64) -> f64 {
        self.bound(top.max(0.0).sqrt())
    }

    fn bound(&self, top_root: f64) -> f64 {
        let Some(eye) = self.eye else {
            return 0.0;
        };
        if self.lookouts.is_nan() || self.lookouts <= 0.0 {
            return 0.0;
        }
        let b = if self.ai {
            self.cap
        } else {
            self.cap.min(horizon(eye.root, top_root))
        };
        b * (1.0 + CULL_MARGIN) + CULL_MARGIN
    }
}
