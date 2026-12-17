//! The visual model: its constants from the data, eye heights, exposure and ranges.

use super::*;

impl Default for VisualConfig {
    fn default() -> Self {
        Self {
            detection_time: 0.5,
            sensitivity: 0.01,
            fog_factor: 1.0,
            light_factor: 1.0,
            waves_factor: 1.0,
            enemy_surface: 400.0,
            enemy_speed: 15.0 * KNOT,
            range_factor: 0.5,
            family_fog: 1.0,
            family_light: 0.8,
            family_waves: 0.8,
            aspect: 0.9,
            enemy_speed_weight: 0.2,
            height_factor: 0.5,
            tracking_modifier: 600.0,
            tracking_decay: 200.0,
            contact_decay: 60.0,
            nominal_range: 20_000.0,
            periscope_range: 6000.0,
            ai_min_height: 0.0,
            aircraft_range: AIRCRAFT_VISUAL_RANGE,
            ai_range: f64::INFINITY,
            watch_range: f64::INFINITY,
        }
    }
}

impl VisualConfig {
    /// Reads `data/Cfg/Sim.cfg`, `Sensors.cfg`, `Contacts.cfg` and the sensor libraries
    /// (`Sensors.dat` `Periscope`, `AI_Sensors.dat` `AI_Visual`); missing files or keys keep
    /// the stock default (logged).
    pub fn load(vfs: &Vfs) -> Self {
        let mut c = Self::default();
        let read = |path: &str| match vfs.read(path) {
            Ok(bytes) => Some(Ini::parse(&bytes, Comments::Inline)),
            Err(e) => {
                tracing::warn!("{path}: {e}; visual sensor defaults used");
                None
            }
        };
        let set = |ini: &Option<Ini>, section: &str, key: &str, field: &mut f64| match ini
            .as_ref()
            .and_then(|i| i.section(section)?.get_f64(key))
        {
            Some(v) => *field = v,
            None => tracing::warn!("[{section}] {key} missing; default {field} used"),
        };
        let sim = read("data/Cfg/Sim.cfg");
        set(&sim, "Visual", "Detection time", &mut c.detection_time);
        set(&sim, "Visual", "Sensitivity", &mut c.sensitivity);
        set(&sim, "Visual", "Fog factor", &mut c.fog_factor);
        set(&sim, "Visual", "Light factor", &mut c.light_factor);
        set(&sim, "Visual", "Waves factor", &mut c.waves_factor);
        set(&sim, "Visual", "Enemy surface factor", &mut c.enemy_surface);
        let mut knots = c.enemy_speed / KNOT;
        set(&sim, "Visual", "Enemy speed factor", &mut knots);
        c.enemy_speed = knots * KNOT;
        let sensors = read("data/Cfg/Sensors.cfg");
        let s = "SensorParameters";
        set(&sensors, s, "Visual range factor", &mut c.range_factor);
        set(&sensors, s, "Visual fog factor", &mut c.family_fog);
        set(&sensors, s, "Visual light factor", &mut c.family_light);
        set(&sensors, s, "Visual waves factor", &mut c.family_waves);
        set(&sensors, s, "Visual aspect", &mut c.aspect);
        set(&sensors, s, "Visual enemy speed", &mut c.enemy_speed_weight);
        set(
            &sensors,
            s,
            "Visual sensor height factor",
            &mut c.height_factor,
        );
        set(
            &sensors,
            s,
            "Visual already tracking modifier",
            &mut c.tracking_modifier,
        );
        set(&sensors, s, "Visual decay time", &mut c.tracking_decay);
        let contacts = read("data/Cfg/Contacts.cfg");
        set(
            &contacts,
            "ContactSettings",
            "Decay Time For Precise Sensor Contacts",
            &mut c.contact_decay,
        );
        set(&contacts, "ContactRange", "Long", &mut c.nominal_range);
        if let Some(r) = sensor_set_value(vfs, BOAT_SENSORS, "SensorData", "Periscope", "MaxRange")
            .filter(|r| *r > 0.0)
        {
            c.periscope_range = r;
        }
        if let Some(h) = sensor_set_value(vfs, AI_SENSORS, "obj_Sensor", "AI_Visual", "MinHeight") {
            c.ai_min_height = h.max(0.0);
        }
        if let Some(r) = sensor_set_value(vfs, AI_SENSORS, "obj_Sensor", "AI_Visual", "MaxRange")
            .filter(|r| r.is_finite() && *r > 0.0)
        {
            c.aircraft_range = r;
            c.ai_range = r;
        }
        if let Some(r) = sensor_set_value(vfs, BOAT_SENSORS, "SensorData", "Visual", "MaxRange")
            .filter(|r| r.is_finite() && *r > 0.0)
        {
            c.watch_range = r;
        }
        c
    }

    /// The longest range an observer's eyes reach (m): an AI lookout is capped by the
    /// `AI_Visual` set, an aircraft by its own set, the player's bridge watch (a boat not
    /// looking through a periscope) by the `Visual` set, a periscope by its set.
    pub(super) fn eye_cap(&self, player: bool, aircraft: bool, through_periscope: bool) -> f64 {
        let mut cap = f64::INFINITY;
        if !player {
            cap = cap.min(self.ai_range);
        }
        if aircraft {
            cap = cap.min(self.aircraft_range);
        }
        if through_periscope {
            cap = cap.min(self.periscope_range);
        } else if player && !aircraft {
            cap = cap.min(self.watch_range);
        }
        cap
    }
}

/// One value of the sensor set `name` (controller class `class`) in the library `path`;
/// `None` (logged) when the file, the set or the value is missing.
pub(crate) fn sensor_set_value(
    vfs: &Vfs,
    path: &str,
    class: &str,
    name: &str,
    key: &str,
) -> Option<f64> {
    use opensh_formats::controllers;
    // Shared with the other readers of the library file (`opensh_assets::shared::scene`).
    let dat = opensh_assets::shared::scene(vfs, path)
        .map_err(|e| tracing::warn!("{path}: {e}; visual sensor defaults used"))
        .ok()?;
    let found = dat.controllers.iter().find_map(|c| {
        if c.class != class || !dat.name(c.target)?.trim().eq_ignore_ascii_case(name) {
            return None;
        }
        let body = controllers::decode(c).ok()?;
        body.tree()?.number(key)
    });
    if found.is_none() {
        tracing::warn!("{path}: {name} {key} missing; default used");
    }
    found
}

/// True if sensors may hold a unit of this class (`ShipParams::contact`: props without a
/// recognition page, such as buoys, icebergs and wrecks, are never contacts).
pub(crate) fn is_contact(params: &ClassParams) -> bool {
    match params {
        ClassParams::Ship(p) => p.contact,
        ClassParams::Submarine(p) => p.ship.contact,
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => true,
    }
}

/// An observer's eye: height above the water, or `None` if it cannot see (dead, torpedo,
/// submarine without a raised periscope above the water: `scope_eye`,
/// [`periscope::eye`]).
pub(super) fn eye_height(
    kind: UnitKind,
    body: &Body,
    height: f64,
    scope_eye: Option<f64>,
) -> Option<f64> {
    match kind {
        UnitKind::Ship => Some((0.6 * height).max(BRIDGE_EYE_HEIGHT)),
        UnitKind::Submarine => {
            if body.depth() <= SURFACED_MAX_DEPTH {
                Some(BRIDGE_EYE_HEIGHT)
            } else {
                scope_eye
            }
        }
        UnitKind::Aircraft => Some(body.position.y.max(1.0)),
        UnitKind::Torpedo => None,
    }
}

/// True while a wave covers the periscope head of a boat at `body` (calm-water pose) with
/// the wave motion `wave`. The head stands [`PERISCOPE_EYE_HEIGHT`] above mean sea level
/// at the ordered periscope depth (`periscope_limit` − margin) and moves with the boat's
/// depth and heave; the water at midship is the wave surface.
pub fn periscope_dipped(body: &Body, periscope_limit: f64, wave: &WaveView) -> bool {
    wave.active && periscope_clearance(body, periscope_limit, wave) <= 0.0
}

/// Height of the periscope head above the local water (m; negative = under water).
pub fn periscope_clearance(body: &Body, periscope_limit: f64, wave: &WaveView) -> f64 {
    let scope_depth = periscope_limit - PERISCOPE_MARGIN;
    PERISCOPE_EYE_HEIGHT + (scope_depth - body.depth()) + wave.pose.heave - wave.surface
}

/// How far a boat's tower top stands above the local water (m; negative = under water):
/// the tower top `height` above the calm-water reference point, plus heave, minus the
/// wave surface at midship. Only meaningful while the waves are sampled at the hull.
pub fn tower_exposure(body: &Body, height: f64, wave: &WaveView) -> f64 {
    height + body.position.y + wave.pose.heave - wave.surface
}

/// Range multiplier for a target whose visible height is `visible` (m) in a sea of
/// significant height `hs` (m): crests (about `H_s/2` high) hide a low target, so
/// `1 − k·WAVES_MASK_LOSS·min(1, H_s/(2·visible))` with `k` the visual waves factor
/// (`Sim.cfg` × `Sensors.cfg`, as for the sea-state term).
pub fn wave_masking(cfg: &VisualConfig, hs: f64, visible: f64) -> f64 {
    if hs <= 0.0 {
        return 1.0;
    }
    let kw = (cfg.waves_factor * cfg.family_waves).clamp(0.0, 1.0);
    let hidden = (hs / (2.0 * visible.max(0.1))).min(1.0);
    1.0 - kw * WAVES_MASK_LOSS * hidden
}

/// A target's silhouette, independent of the observer: its shape (area or side/end
/// areas), top height (m) and visible height (m), or `None` if it is not visible at all
/// (submerged submarine, torpedo, wreck under water). A boat below the surface is seen
/// while its tower breaks the waves ([`tower_exposure`]; only where the waves are sampled)
/// or by its raised periscopes (`scope`: [`periscope::exposure`], area and head height),
/// whichever shows more.
pub(super) fn silhouette(
    kind: UnitKind,
    body: &Body,
    dims: &crate::damage::HullProfile,
    wave: &WaveView,
    scope: Option<(f64, f64)>,
) -> Option<(Shape, f64, f64)> {
    let tower = match kind {
        UnitKind::Submarine if body.depth() > SURFACED_MAX_DEPTH && wave.active => {
            Some(tower_exposure(body, dims.height, wave)).filter(|e| *e > 0.0)
        }
        _ => None,
    };
    let (visible, top) = match kind {
        UnitKind::Ship => (SHIP_SILHOUETTE * dims.height, dims.height + body.position.y),
        UnitKind::Submarine if body.depth() <= SURFACED_MAX_DEPTH => {
            (SUBMARINE_SILHOUETTE, dims.height + body.position.y)
        }
        UnitKind::Submarine => {
            let tower_area = tower.map_or(0.0, |e| dims.length * e.min(SUBMARINE_SILHOUETTE));
            match (tower, scope) {
                (_, Some((area, head))) if area >= tower_area => {
                    return Some((Shape::Fixed(area), head, head));
                }
                (Some(exposed), _) => (exposed.min(SUBMARINE_SILHOUETTE), exposed),
                _ => return None,
            }
        }
        _ => return None,
    };
    if top <= 0.0 {
        return None;
    }
    let shape = Shape::Aspect {
        side: dims.length * visible,
        end: dims.beam * visible,
    };
    Some((shape, top, visible))
}

impl Shape {
    /// The area (m²) of a target at `body` seen from `from`, with the aspect weight
    /// `aspect_weight`.
    pub(super) fn area(self, body: &Body, from: DVec3, aspect_weight: f64) -> f64 {
        match self {
            Self::Fixed(area) => area,
            Self::Aspect { side, end } => {
                let los = body.position - from;
                let bearing = los.x.atan2(-los.z);
                let aspect = (bearing - body.heading).sin().abs();
                let seen = side * aspect + end * (1.0 - aspect);
                (1.0 - aspect_weight) * side + aspect_weight * seen
            }
        }
    }

    /// An upper bound of [`Shape::area`] from any side.
    pub(super) fn max_area(self, aspect_weight: f64) -> f64 {
        match self {
            Self::Fixed(area) => area,
            Self::Aspect { side, end } => {
                (1.0 - aspect_weight).abs() * side.abs() + aspect_weight.abs() * side.max(end).abs()
            }
        }
    }
}

impl EyeTerms {
    pub(super) fn new(cfg: &VisualConfig, eye: f64) -> Self {
        Self {
            gain: (eye / REFERENCE_EYE_HEIGHT).powf(0.5 * cfg.height_factor),
            root: eye.max(0.0).sqrt(),
        }
    }
}

/// Effective visual range (m) of an observer with eye height `eye` against a target of
/// silhouette `area`, top height `top` and speed `speed` in `env`.
pub fn visual_range(
    cfg: &VisualConfig,
    env: &SensorEnvironment,
    eye: f64,
    area: f64,
    top: f64,
    speed: f64,
) -> f64 {
    visual_range_from(
        cfg,
        env,
        EyeTerms::new(cfg, eye),
        area,
        top.max(0.0).sqrt(),
        speed,
    )
}

/// [`visual_range`] from the observer's precomputed terms and √top (same arithmetic).
pub(super) fn visual_range_from(
    cfg: &VisualConfig,
    env: &SensorEnvironment,
    eye: EyeTerms,
    area: f64,
    top_root: f64,
    speed: f64,
) -> f64 {
    let mut r = cfg.nominal_range * cfg.range_factor;
    r *= (area / cfg.enemy_surface).sqrt().clamp(0.02, 3.0);
    r *= 1.0 + cfg.enemy_speed_weight * (speed.abs() / cfg.enemy_speed).min(2.0);
    r *= eye.gain;
    let kf = (cfg.fog_factor * cfg.family_fog).clamp(0.0, 1.0);
    r *= 1.0 - kf + kf * (env.visibility / r).min(1.0);
    let kl = (cfg.light_factor * cfg.family_light).clamp(0.0, 1.0);
    r *= 1.0 - kl * (1.0 - env.daylight.clamp(0.0, 1.0));
    r *= waves_term(cfg, env.sea_state);
    let horizon = HORIZON_PER_SQRT_M * (eye.root + top_root);
    r.min(horizon)
}

/// The visual range's waves term in sea state `sea_state` (WMO 0..9): `1 − k·`
/// `WAVES_MAX_LOSS``·sea/9`, `k` the visual waves factor (Sim × family). The sea is the
/// observer's (`weather::local_sea::unit_sea_state`).
pub fn waves_term(cfg: &VisualConfig, sea_state: f64) -> f64 {
    let kw = (cfg.waves_factor * cfg.family_waves).clamp(0.0, 1.0);
    1.0 - kw * WAVES_MAX_LOSS * (sea_state / 9.0).clamp(0.0, 1.0)
}

impl Shown {
    /// Sets the culling bounds ([`Shown::reach`], [`Shown::night_max`]) for a target moving
    /// at `speed`.
    pub(super) fn with_bounds(
        mut self,
        cfg: &VisualConfig,
        speed: f64,
        night_visibility: f64,
    ) -> Self {
        let (shape, masking, env, outline) = (self.shape, self.masking, self.env, self.outline);
        // Each factor of `visual_range_from` bounded alone: fog ≤ 1, area at its largest,
        // the light (and the night visibility on top) at the larger of the target's light and
        // the night outline's.
        let kl = (cfg.light_factor * cfg.family_light).clamp(0.0, 1.0);
        let night = |d: f64| 1.0 - (1.0 - night_visibility) * (1.0 - d.clamp(0.0, 1.0));
        let light = |d: f64| 1.0 - kl * (1.0 - d.clamp(0.0, 1.0));
        let levels = [
            env.daylight,
            if outline && env.daylight < SILHOUETTE_NIGHT_LIGHT {
                SILHOUETTE_NIGHT_LIGHT
            } else {
                env.daylight
            },
            self.backdrop.map_or(env.daylight, |b| b.max),
        ];
        let (mut night_max, mut lit_max) = (0.0f64, 0.0f64);
        let mut bounded = true;
        for d in levels {
            bounded &= night(d) >= 0.0;
            night_max = night_max.max(night(d));
            lit_max = lit_max.max(light(d) * night(d));
        }
        let speed_gain = 1.0 + cfg.enemy_speed_weight * (speed.abs() / cfg.enemy_speed).min(2.0);
        // Odd data (negative factors) could flip signs: no culling then.
        bounded &= cfg.nominal_range * cfg.range_factor > 0.0 && speed_gain > 0.0;
        let (reach, post) = if bounded {
            (
                cfg.nominal_range
                    * cfg.range_factor
                    * (shape.max_area(cfg.aspect) / cfg.enemy_surface)
                        .sqrt()
                        .clamp(0.02, 3.0)
                    * speed_gain,
                lit_max * masking.abs(),
            )
        } else {
            (f64::INFINITY, f64::INFINITY)
        };
        let unbounded = |x: f64| if x.is_nan() { f64::INFINITY } else { x };
        self.reach = unbounded(reach);
        self.post = unbounded(post);
        self.night_max = if bounded {
            night_max * masking.abs()
        } else {
            f64::INFINITY
        };
        self
    }

    /// An upper bound of the effective range (m) for an observer with `eye`, lookout
    /// efficiency `lookouts` and local visibility `visibility` (m; infinite without a
    /// visibility field), before the observer's caps; `kf` is the visual fog weight,
    /// `waves` the waves term of the observer's sea ([`waves_term`]).
    pub(super) fn bound(
        &self,
        eye: EyeTerms,
        lookouts: f64,
        visibility: f64,
        kf: f64,
        waves: f64,
    ) -> f64 {
        range_bound(
            eye,
            lookouts,
            kf,
            [
                self.reach,
                self.post * waves,
                self.env.visibility.min(visibility),
                self.top_root,
                self.night_max,
            ],
        )
    }
}

/// The culling bound of [`Shown::bound`] from a target's terms `[reach, post, visibility,
/// √top, night_max]`. Non-decreasing in every term, so the terms' largest values over
/// several targets bound each of them (the broad phase's query radius).
pub(super) fn range_bound(eye: EyeTerms, lookouts: f64, kf: f64, terms: [f64; 5]) -> f64 {
    let [reach, post, visibility, top_root, night_max] = terms;
    let r0 = eye.gain * reach;
    // `visual_range_from`'s fog term, `r·(1 − kf + kf·min(1, v/r))`, is non-decreasing in r.
    let fogged = if kf <= 0.0 {
        r0
    } else if kf >= 1.0 {
        r0.min(visibility)
    } else {
        r0 * (1.0 - kf) + kf * r0.min(visibility)
    };
    let horizon = HORIZON_PER_SQRT_M * (eye.root + top_root);
    let b = (fogged * post).min(horizon * night_max) * lookouts;
    let b = b * (1.0 + CULL_MARGIN) + CULL_MARGIN;
    if b.is_nan() { f64::INFINITY } else { b }
}

/// Time (s) to detect a target at `range` with effective range `max_range`; `None`
/// beyond it.
pub fn detection_time(cfg: &VisualConfig, range: f64, max_range: f64) -> Option<f64> {
    (range <= max_range && max_range > 0.0)
        .then(|| cfg.detection_time * (1.0 + range / (cfg.sensitivity * max_range)))
}
