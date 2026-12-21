//! The visual model: its constants from the data, eye heights, exposure, and the eye's
//! rates under the two detection rules (`detect`).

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
            ai_min_range: 0.0,
            ai_sensitivity: 0.0,
            // Stand-ins until the data's records are read (`load`).
            watch: detect::CrewRecord {
                sweep_period: 15.0,
                sweep_arc: 0.0,
                prob_inside: 0.0,
                sectors: std::f64::consts::TAU,
                precise_range: 6000.0,
                max_range: 8000.0,
                surface: 150.0,
            },
            periscope: detect::CrewRecord {
                sweep_period: 30.0,
                sweep_arc: 0.0,
                prob_inside: 0.0,
                sectors: std::f64::consts::TAU,
                precise_range: 5000.0,
                max_range: 6000.0,
                surface: 150.0,
            },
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
        if let Some(r) = sensor_set_value(vfs, AI_SENSORS, "obj_Sensor", "AI_Visual", "MinRange")
            .filter(|r| r.is_finite() && *r >= 0.0)
        {
            c.ai_min_range = r;
        }
        if let Some(s) = sensor_set_value(vfs, AI_SENSORS, "obj_Sensor", "AI_Visual", "Sensitivity")
        {
            c.ai_sensitivity = s.max(0.0);
        }
        // A key the record lacks counts 0, as in the library (`library::sets`).
        let record = |set: &str, r: &mut detect::CrewRecord| {
            let value = |key: &str| {
                sensor_set_value(vfs, BOAT_SENSORS, "SensorData", set, key)
                    .filter(|v| v.is_finite() && *v >= 0.0)
            };
            if let Some(v) = value("SweepPeriod") {
                r.sweep_period = v;
            }
            r.sweep_arc = value("SweepArc").unwrap_or(0.0).to_radians();
            r.prob_inside = value("ProbInsideArc").unwrap_or(0.0);
            r.precise_range = value("PreciseRange").unwrap_or(0.0);
            if let Some(v) = value("MaxRange").filter(|v| *v > 0.0) {
                r.max_range = v;
            }
            r.surface = value("Surface").unwrap_or(0.0);
        };
        record("Visual", &mut c.watch);
        record("Periscope", &mut c.periscope);
        if let Some(r) = sensor_set_value(vfs, BOAT_SENSORS, "SensorData", "Visual", "MaxRange")
            .filter(|r| r.is_finite() && *r > 0.0)
        {
            c.watch_range = r;
        }
        c
    }

    /// The longest range an observer's eyes reach (m): an AI lookout without a record of its
    /// own ([`ai_eye`]) is capped by the `AI_Visual` set, an aircraft by its value too, the
    /// player's bridge watch (a boat not looking through a periscope) by the `Visual` set, a
    /// periscope by its set.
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

/// An enemy ship's, boat's or aircraft's eyes: band (m), lowest target top (m),
/// `MinSurface` (m²), own sensitivity (0: `Sim.cfg`'s), bearing limits (radians off the bow,
/// both sides) and whether the record is the packs' wolfpack record (`pack_eye`, known by
/// its range).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct AiEyeLimits {
    pub(super) band: (f64, f64),
    pub(super) min_height: f64,
    pub(super) min_surface: f64,
    pub(super) sensitivity: f64,
    pub(super) bearings: (f64, f64),
    pub(super) pack: bool,
}

/// The eyes of enemy unit `id`, a ship, boat or aircraft alike: the visual record its `.sns`
/// links on the date, or the default eyes (`documentation/simulation/sensors.md`; each
/// class's own record, OAE's longer one of its aircraft and the packs' wolfpack record too,
/// which sees by its own rule where the profile gives one, `pack_eye`), `AI_Visual`'s values
/// without a fit. Always some: a unit left without eyes gets the default ones.
pub(super) fn ai_eye(state: &SimState, id: UnitId) -> Option<AiEyeLimits> {
    use crate::asw::data::EyeFit;
    let cfg = &state.sensors.visual;
    let aircraft = state.units[id.index()].kind == UnitKind::Aircraft;
    let widest = cfg.eye_cap(false, aircraft, false);
    match state.asw.rows.get(id.index()).map(|r| &r.eye) {
        Some(EyeFit::Own(e)) => Some(AiEyeLimits {
            band: e.band,
            min_height: e.min_height,
            min_surface: e.min_surface,
            sensitivity: e.sensitivity,
            bearings: e.bearings,
            pack: e.is_pack_record(),
        }),
        _ => Some(AiEyeLimits {
            band: (cfg.ai_min_range, widest),
            min_height: cfg.ai_min_height,
            min_surface: 0.0,
            sensitivity: cfg.ai_sensitivity,
            bearings: (0.0, std::f64::consts::PI),
            pack: super::pack_eye::is_pack_record(widest),
        }),
    }
}

/// The end of unit `id`'s eye band (m; [`VisualConfig::eye_cap`], an enemy unit's own
/// record's [`ai_eye`], 0 when it has none); the data's long contact range where nothing
/// caps it.
pub(super) fn unit_eye_cap(state: &SimState, id: UnitId, through_periscope: bool) -> f64 {
    let info = &state.units[id.index()];
    let cfg = &state.sensors.visual;
    let cap = if info.player {
        cfg.eye_cap(true, info.kind == UnitKind::Aircraft, through_periscope)
    } else {
        ai_eye(state, id).map_or(0.0, |e| e.band.1)
    };
    if cap.is_finite() {
        cap
    } else {
        cfg.nominal_range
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
/// [`periscope::eye`]). A boat that is `up` (`SimState::on_surface`) sees from her bridge,
/// lower by as much as she rides below her surfaced trim.
pub(super) fn eye_height(
    kind: UnitKind,
    body: &Body,
    height: f64,
    up: bool,
    scope_eye: Option<f64>,
) -> Option<f64> {
    match kind {
        UnitKind::Ship => Some((0.6 * height).max(BRIDGE_EYE_HEIGHT)),
        UnitKind::Submarine => {
            if up {
                let low = (body.depth() - SURFACED_MAX_DEPTH).max(0.0);
                Some((BRIDGE_EYE_HEIGHT - low).max(1.0))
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

/// A target's silhouette, independent of the observer: its shape (area or side/end
/// areas), top height (m) and visible height (m), or `None` if it is not visible at all
/// (submerged submarine, torpedo, wreck under water). A boat below the surface is seen
/// while its tower breaks the waves ([`tower_exposure`]; only where the waves are sampled)
/// or by its raised periscopes (`scope`: [`periscope::exposure`], side and end areas and
/// head height),
/// whichever shows more.
pub(super) fn silhouette(
    kind: UnitKind,
    body: &Body,
    dims: &crate::damage::HullProfile,
    wave: &WaveView,
    scope: Option<(f64, f64, f64)>,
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
                (_, Some((side, end, head))) if side.max(end) >= tower_area => {
                    return Some((Shape::Aspect { side, end }, head, head));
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
}

/// What a target shows the enemy's eyes and radar, part by part, before the sensor's band
/// cuts it: the hull, the superstructure or a boat's tower, and the raised masts. Each
/// part counts only the height it has inside the band, which starts at its `MinHeight`
/// above the sea ([`SeenParts::area`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct SeenParts {
    /// The hull: length, breadth, and its bottom and top above the sea (m). With a model
    /// the main object's box as it lies (`asw::ModelBox`); without one the silhouette's
    /// height from the sea up ([`silhouette`]: ships 0.4 × the mast, a surfaced boat 2.5 m,
    /// a dived boat's tower as far as it breaks the waves; *guesses*).
    hull: Option<(f64, f64, f64, f64)>,
    /// A ship's superstructure or a boat's tower, seen as a block twice as long as broad:
    /// breadth, bottom and top above the sea (m). A ship's is her main box again from the
    /// draught line (box bottom + the `.sim` `draught`) to its top, none with `draught`
    /// unset; a boat's the tower's own box stacked on her main box's top (a boat takes no
    /// `draught`; none for a boat without a tower term).
    block: Option<(f64, f64, f64)>,
    /// The raised masts above the water (`periscope::masts`).
    masts: [Option<super::periscope::RaisedMast>; 2],
    /// The tower's top above the water (m; ≤ 0 under it): the masts count above it.
    tower_top: f64,
    /// An aircraft's presented area, the same from every side (m²).
    fixed: f64,
}

impl SeenParts {
    /// An aircraft's: its presented area from every side.
    pub(super) fn fixed(area: f64) -> Self {
        Self {
            fixed: area.max(0.0),
            ..Self::default()
        }
    }

    /// A ship's or a boat's at `body` (calm-water pose; `wave` the waves at the hull): with
    /// its model's boxes (`boxes`, `asw::ModelBox`) the main box as it lies, the
    /// superstructure or tower block and the masts above the block's top; without them the
    /// hull by its silhouette's height ([`silhouette`]) and the masts above the tower's
    /// top; and the raised masts `masts`.
    pub(super) fn of(
        kind: UnitKind,
        body: &Body,
        dims: &crate::damage::HullProfile,
        wave: &WaveView,
        masts: [Option<super::periscope::RaisedMast>; 2],
        boxes: Option<&crate::asw::ModelBox>,
    ) -> Self {
        // How far the hull's origin stands above the water at the hull.
        let lift = body.position.y
            + if kind == UnitKind::Submarine && wave.active {
                wave.pose.heave - wave.surface
            } else {
                0.0
            };
        if let Some(b) = boxes.filter(|b| b.length > 0.0 && b.breadth > 0.0) {
            let line = b.draught_line() + lift;
            let (block, tower_top) = match (kind, b.tower) {
                (UnitKind::Submarine, Some((height, breadth))) => {
                    (Some((breadth, line, line + height)), line + height)
                }
                (UnitKind::Submarine, None) => (None, tower_exposure(body, dims.height, wave)),
                _ => (
                    (b.draught > 0.0).then_some((b.breadth, line, b.top + lift)),
                    0.0,
                ),
            };
            return Self {
                hull: Some((b.length, b.breadth, b.bottom + lift, b.top + lift)),
                block,
                masts,
                tower_top,
                fixed: 0.0,
            };
        }
        let hull_height = match kind {
            UnitKind::Ship => SHIP_SILHOUETTE * dims.height,
            UnitKind::Submarine if body.depth() <= SURFACED_MAX_DEPTH => SUBMARINE_SILHOUETTE,
            UnitKind::Submarine if wave.active => {
                tower_exposure(body, dims.height, wave).clamp(0.0, SUBMARINE_SILHOUETTE)
            }
            _ => 0.0,
        };
        let tower_top = match kind {
            UnitKind::Submarine if wave.active => tower_exposure(body, dims.height, wave),
            UnitKind::Submarine => dims.height + body.position.y,
            _ => 0.0,
        };
        Self {
            hull: (hull_height > 0.0).then_some((dims.length, dims.beam, 0.0, hull_height)),
            block: None,
            masts,
            tower_top,
            fixed: 0.0,
        }
    }

    /// The area (m²) a target at `body` shows an eye at `from` whose band starts `band_low`
    /// m above the sea. With θ the line of sight's angle off the target's bow, the side
    /// weight `1 − |cos θ|` and the end weight `1 − |sin θ|`:
    /// - the hull: its height in the band × (length × side weight + breadth × end weight),
    ///   plus the deck, length × breadth × both weights; nothing without height in the band;
    /// - the superstructure or tower block: its height in the band × its breadth ×
    ///   (2 × side weight + end weight);
    /// - each mast: (its box's length × side weight + breadth × end weight) × the height its
    ///   tip stands above the higher of the band's lower edge and the tower's top.
    pub(super) fn area(&self, body: &Body, from: DVec3, band_low: f64) -> f64 {
        let los = body.position - from;
        let off = los.x.atan2(-los.z) - body.heading;
        let side = 1.0 - off.cos().abs();
        let end = 1.0 - off.sin().abs();
        let low = band_low.max(0.0);
        let mut area = self.fixed;
        if let Some((length, breadth, bottom, top)) = self.hull {
            let h = top - low.max(bottom);
            if h > 0.0 {
                area += h * (length * side + breadth * end) + length * breadth * side * end;
            }
        }
        if let Some((breadth, bottom, top)) = self.block {
            let h = top - low.max(bottom);
            if h > 0.0 {
                area += h * breadth * (2.0 * side + end);
            }
        }
        let floor = low.max(self.tower_top);
        for m in self.masts.iter().flatten() {
            area += (m.along * side + m.across * end) * (m.tip - floor).max(0.0);
        }
        area
    }
}

/// The area (m²) unit `id` shows a sensor at `from` whose band starts `band_low` m above the
/// sea, by the eyes' rule ([`SeenParts::area`]): 0 for a unit without a hull profile.
pub(crate) fn seen_area(state: &SimState, id: UnitId, from: DVec3, band_low: f64) -> f64 {
    let info = &state.units[id.index()];
    let Some(dims) = state.damage.hull(id) else {
        return 0.0;
    };
    let body = &state.bodies[id.index()];
    let masts = (info.kind == UnitKind::Submarine)
        .then(|| super::periscope::masts(state, id))
        .flatten()
        .unwrap_or_default();
    SeenParts::of(
        info.kind,
        body,
        &dims,
        &state.physics.waves(id),
        masts,
        crate::asw::model_box_of(state, id),
    )
    .area(body, from, band_low)
}

impl EyeTerms {
    pub(super) fn new(eye: f64) -> Self {
        Self {
            height: eye,
            root: eye.max(0.0).sqrt(),
        }
    }
}

/// The geometric horizon between an eye with √height `eye_root` and a target top with
/// √height `top_root` (m): nothing is seen beyond it.
pub(super) fn horizon(eye_root: f64, top_root: f64) -> f64 {
    HORIZON_PER_SQRT_M * (eye_root + top_root)
}

/// What an observer's eye has of one target this tick: the terms both detection rules
/// read (`detect`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Sighting {
    /// Horizontal distance (m).
    pub(super) distance: f64,
    /// The eye's sensor band: its set's minimum and maximum range (m).
    pub(super) band: (f64, f64),
    /// Light on the target (0..1, with the data set's night factor), the visibility (the
    /// thicker of the two places) and the observer's sea.
    pub(super) env: SensorEnvironment,
    /// Area of the target seen from the eye (m²): its width across the line of sight ×
    /// its visible height (the crew's rule).
    pub(super) area: f64,
    /// The area the enemy's eyes count ([`SeenParts::area`]) and their record's
    /// `MinSurface` (m²).
    pub(super) seen: f64,
    pub(super) min_surface: f64,
    /// The target's and the observer's speeds (m/s).
    pub(super) target_speed: f64,
    pub(super) own_speed: f64,
    /// The crew's speed terms' shares of the target's and the observer's speeds
    /// ([`speed_share`]).
    pub(super) target_share: f64,
    pub(super) own_share: f64,
    /// The eye's height (m).
    pub(super) eye: f64,
    /// The target's top above the water (m).
    pub(super) top: f64,
    /// The enemy's waves term's and the crew's wave height (m) at the observer: the same
    /// sea figure (`detect::wave_figure`).
    pub(super) waves: f64,
    pub(super) wave_height: f64,
}

/// A unit's speed `speed` (m/s) as the crew's speed terms count it: knots ÷ (screws × top
/// speed in m/s). The
/// screws are the entries of the `.sim`'s propeller list, the top speed its `max_speed`
/// (`documentation/simulation/sensors.md`; A?): a boat with none listed counts two; a ship
/// without a `.sim` two (A?); a ship whose `.sim` lists no propeller has no top speed, so
/// under way the term ends every chance (infinite share) and stopped it loses nothing.
pub(super) fn speed_share(state: &SimState, id: UnitId, speed: f64) -> f64 {
    let (screws, top) = match &state.class_of(id).params {
        ClassParams::Submarine(p) => {
            let screws = if p.screw_count == 0 { 2 } else { p.screw_count };
            (screws, p.ship.max_speed())
        }
        ClassParams::Ship(p) => (p.propellers.unwrap_or(2), p.max_speed()),
        _ => return 0.0,
    };
    let knots = speed.abs() / KNOT;
    if screws > 0 && top > 0.0 {
        knots / (f64::from(screws) * top)
    } else if knots > 0.0 && screws == 0 {
        f64::INFINITY
    } else {
        0.0
    }
}

impl VisualConfig {
    /// The `Sim.cfg` `[Visual]` keys of the enemy's rule
    /// (`documentation/simulation/sensor-factors.md`).
    pub fn ai_keys(&self) -> detect::AiKeys {
        detect::AiKeys {
            detection_time: self.detection_time,
            sensitivity: self.sensitivity,
            fog: self.fog_factor,
            light: self.light_factor,
            waves: self.waves_factor,
            surface: self.enemy_surface,
            enemy_speed: self.enemy_speed,
            own_speed: 0.0,
            noise: 0.0,
        }
    }

    /// The `Sensors.cfg` `Visual` keys of the crew's rule with the base rate of the set's
    /// record `set`.
    pub fn crew_keys(&self, set: &detect::CrewRecord) -> detect::CrewKeys {
        detect::CrewKeys {
            base_rate: set.base_rate(),
            sweeping: set.sweeping(),
            range: self.range_factor,
            fog: self.family_fog,
            light: self.family_light,
            waves: self.family_waves,
            own_speed: 0.0,
            aspect: self.aspect,
            enemy_speed: self.enemy_speed_weight,
            noise: 0.0,
            height: self.height_factor,
            tracking: self.tracking_modifier,
            decay: self.tracking_decay,
        }
    }

    /// The enemy eye's rate per second on a sighting: 0 at or below the sensitivity.
    pub(super) fn ai_rate(&self, s: &Sighting, own_sensitivity: f64) -> f64 {
        let k = self.ai_keys();
        let sens = k.sensitivity_for(own_sensitivity);
        let look = detect::AiLook {
            distance: s.distance,
            band: s.band,
            visibility: s.env.visibility,
            light: s.env.daylight,
            waves: s.waves,
            area: s.seen,
            min_surface: s.min_surface,
            target_speed: s.target_speed,
            own_speed: s.own_speed,
            noise: 1.0,
        };
        detect::ai_rate(detect::ai_strength(&k, sens, &look), sens, k.detection_time)
    }

    /// The player's watch's rate per second on a sighting,
    /// before the crew factor and the sweep's window: the record `set`'s base rate (`held`:
    /// the held value, `detect::crew_held`) times the terms; with `realistic` off only fog
    /// and light. The fog band runs from 0 m to the visibility (A?: the weather carries
    /// only the fog's end); the aspect term's seen area is half the target's width across
    /// the line of sight × its visible height (a boat's raised mast is not added, A?).
    pub(super) fn crew_rate(
        &self,
        s: &Sighting,
        set: &detect::CrewRecord,
        realistic: bool,
        held: Option<f64>,
    ) -> f64 {
        let (lo, hi) = s.band;
        if !(s.distance >= lo && s.distance <= hi) || hi <= lo {
            return 0.0;
        }
        let v = s.env.visibility;
        let look = detect::CrewLook {
            distance: s.distance,
            precise_range: set.precise_range.min(hi),
            max_range: hi,
            // The crew's haze counts at every distance, whatever the set's range (only the
            // enemy's rule asks whether the visibility falls short of it).
            fog: Some((0.0, v.max(0.0))),
            light: s.env.daylight,
            wave_height: s.wave_height,
            target_height: s.top,
            seen_area: 0.5 * s.area,
            surface: set.surface,
            own_speed: s.own_share,
            enemy_speed: s.target_share,
            revs: None,
            sensor_height: s.eye,
        };
        detect::crew_rate(&self.crew_keys(set), &look, realistic, held)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sensors::periscope::RaisedMast;

    /// The seen area by parts: side and end weights by the angle
    /// off the bow, the deck with both, a mast only above the band's edge and the tower.
    #[test]
    fn the_seen_area_counts_each_part_in_the_band() {
        let at = |deg: f64| {
            // The target at the origin heading north; the eye 1 km off at `deg` off her bow.
            let b = Body::default();
            let r = deg.to_radians();
            (b, DVec3::new(1000.0 * r.sin(), 0.0, -1000.0 * r.cos()))
        };
        let mast = RaisedMast {
            along: 1.0,
            across: 0.3,
            tip: 3.0,
        };
        let masts = SeenParts {
            masts: [Some(mast), None],
            tower_top: -2.0,
            ..SeenParts::default()
        };
        let (b, beam) = at(90.0);
        assert!((masts.area(&b, beam, 0.0) - 3.0).abs() < 1e-9);
        let (b, bow) = at(0.0);
        assert!((masts.area(&b, bow, 0.0) - 0.9).abs() < 1e-9);
        // At 45° each weight is 1 − √½; the packs' band from 0.1 m.
        let (b, oblique) = at(45.0);
        let w = 1.0 - std::f64::consts::FRAC_1_SQRT_2;
        assert!((masts.area(&b, oblique, 0.1) - 1.3 * w * 2.9).abs() < 1e-9);
        // A tower 1 m out: the mast counts only above it.
        let towered = SeenParts {
            tower_top: 1.0,
            ..masts
        };
        assert!((towered.area(&b, beam, 0.0) - 2.0).abs() < 1e-9);
        // A surfaced hull 67 × 6.2 m, 2.5 m out: beam-on its side, at 45° side, end and deck.
        let hull = SeenParts {
            hull: Some((67.0, 6.2, 0.0, 2.5)),
            ..SeenParts::default()
        };
        assert!((hull.area(&b, beam, 0.0) - 167.5).abs() < 1e-6);
        let expect = 2.5 * (67.0 + 6.2) * w + 67.0 * 6.2 * w * w;
        assert!((hull.area(&b, oblique, 0.0) - expect).abs() < 1e-6);
        // Nothing of the hull in a band starting above it.
        assert_eq!(hull.area(&b, beam, 3.0), 0.0);
        // A tower block 3.5 m broad from 1 m to 6 m: beam-on twice its
        // breadth, bow-on once, above the band's edge; the masts count above its top.
        let towered = SeenParts {
            block: Some((3.5, 1.0, 6.0)),
            ..hull
        };
        assert!((towered.area(&b, beam, 0.0) - (167.5 + 5.0 * 3.5 * 2.0)).abs() < 1e-6);
        let (b, bow) = at(0.0);
        assert!((towered.area(&b, bow, 0.0) - (2.5 * 6.2 + 5.0 * 3.5)).abs() < 1e-6);
        assert!((towered.area(&b, bow, 2.0) - (0.5 * 6.2 + 4.0 * 3.5)).abs() < 1e-6);
    }
}
