//! The acoustic model's pure functions: default sets, radiated noise, ranges, detection time,
//! echo area, the listening geometry and contact descriptions (part of [`super`]).

use super::*;

/// The default sets of a class: submarines the boat hydrophone; warships of the escort
/// types (`UnitType` 0–4: patrol craft, corvette, frigate, destroyer escort, destroyer)
/// the generic AI hydrophone and sonar; everything else none. The dated sets of a unit's
/// `.sns` replace these (`asw::equip`).
pub fn default_sets(class: &UnitClass) -> (Option<AcousticSet>, Option<AcousticSet>) {
    match &class.params {
        ClassParams::Submarine(_) => (Some(AcousticSet::boat_hydrophone()), None),
        ClassParams::Ship(p) if (0..=4).contains(&p.unit_type) => (
            Some(AcousticSet::ai_hydrophone()),
            Some(AcousticSet::ai_sonar()),
        ),
        _ => (None, None),
    }
}

/// Radiated noise of a unit relative to a surface ship at the hydrophone reference speed:
/// (speed / reference)², at least [`NOISE_FLOOR`]; × [`ELECTRIC_NOISE`] submerged, ×
/// [`CAVITATION_NOISE`] above the cavitation speed for its keel depth, ×
/// [`SILENT_RUNNING_NOISE`] when rigged for silent running.
pub fn radiated_noise(
    cfg: &AcousticConfig,
    speed: f64,
    submerged: bool,
    keel_depth: f64,
    silent: bool,
) -> f64 {
    let v = speed.abs() / cfg.hydrophone.speed_reference.max(0.1);
    let mut l = (v * v).max(NOISE_FLOOR);
    if submerged {
        l *= ELECTRIC_NOISE;
        if speed.abs() > cavitation_speed(keel_depth) {
            l *= CAVITATION_NOISE;
        }
    }
    if silent {
        l *= SILENT_RUNNING_NOISE;
    }
    l
}

/// Speed above which a submerged propeller cavitates at `keel_depth` metres.
pub fn cavitation_speed(keel_depth: f64) -> f64 {
    CAVITATION_SPEED * (1.0 + keel_depth.max(0.0) / 10.0).sqrt()
}

/// Effective hydrophone range (m) of `set` against a target of radiated noise `noise`,
/// for a listener moving at `own_speed` m/s with the set at `health` (0..1): set range ×
/// range factor × (noise / sea noise)^(noise factors) × own-speed term. Sea noise = 1 +
/// waves factors × (sea state − [`CALM_SEA_STATE`])² (rough seas drown the target,
/// *guess of form*); own-speed term: [`OWN_SPEED_EXPONENT`].
pub fn hydrophone_range(
    cfg: &AcousticConfig,
    env: &SensorEnvironment,
    set: &AcousticSet,
    own_speed: f64,
    noise: f64,
    health: f64,
) -> f64 {
    let f = &cfg.hydrophone;
    let kn = (f.noise * f.family_noise).max(0.0);
    let kw = (f.waves * f.family_waves).clamp(0.0, 1.0);
    let rough = (env.sea_state.clamp(0.0, 9.0) - CALM_SEA_STATE).max(0.0);
    let sea_noise = 1.0 + kw * rough * rough;
    let loud = (noise / sea_noise).clamp(0.0, 1.0).powf(kn);
    let v = (own_speed.abs() / f.speed_reference.max(0.1)).min(2.0);
    let own = (1.0 - f.family_speed * v.powf(OWN_SPEED_EXPONENT)).max(0.0);
    set.max_range * f.range_factor * loud * own * health.clamp(0.0, 1.0)
}

/// Effective sonar range (m) of `set` against a target presenting `area` m² of hull, for
/// a sender moving at `own_speed` m/s: × (area / reference)^(¼ × aspect weight)
/// (two-way spreading), × (1 − (own speed / speed factor)⁴), × the waves term.
pub fn sonar_range(
    cfg: &AcousticConfig,
    env: &SensorEnvironment,
    set: &AcousticSet,
    own_speed: f64,
    area: f64,
    health: f64,
) -> f64 {
    let f = &cfg.sonar;
    let aspect = if f.surface_reference > 0.0 {
        (area.max(0.0) / f.surface_reference)
            .powf(0.25 * f.family_aspect)
            .clamp(ASPECT_TERM.0, ASPECT_TERM.1)
    } else {
        1.0
    };
    let own = (1.0 - (own_speed.abs() / f.speed_reference.max(0.1)).powi(4)).max(0.0);
    let kw = (f.waves * f.family_waves).clamp(0.0, 1.0);
    let waves = 1.0 - kw * (env.sea_state / 9.0).clamp(0.0, 1.0);
    (set.max_range * f.range_factor * aspect * own * waves * health.clamp(0.0, 1.0))
        .min(set.max_range * f.range_factor)
}

/// Time (s) to detect at `range` with effective range `max_range` for a family.
pub fn acoustic_detection_time(f: &AcousticFamily, range: f64, max_range: f64) -> Option<f64> {
    (range <= max_range && max_range > 0.0)
        .then(|| f.detection_time * (1.0 + range / (f.sensitivity.max(1e-6) * max_range)))
}

/// Hull area a target presents to a sonar on bearing `los_bearing` (m²): length × beam
/// side on, beam² end on (a submerged hull is about as high as it is wide).
pub fn echo_area(dims: &HullProfile, heading: f64, los_bearing: f64) -> f64 {
    let a = (los_bearing - heading).sin().abs();
    dims.length * dims.beam * a + dims.beam * dims.beam * (1.0 - a)
}

/// Where a target lies for a set: range (m), relative bearing and elevation checks.
pub(super) struct Geometry {
    pub(super) range: f64,
    pub(super) bearing: f64,
    pub(super) rel: f64,
    pub(super) elevation: f64,
}

pub(super) fn geometry(
    listener: &Body,
    listener_keel: f64,
    target: &Body,
    target_keel: f64,
) -> Geometry {
    let d = target.position - listener.position;
    let range = horizontal_hypot(d);
    let bearing = bearing_of(d);
    let rel = angle_diff(bearing, listener.heading).abs();
    let elevation = std::f64::consts::FRAC_PI_2 + (target_keel - listener_keel).atan2(range);
    Geometry {
        range,
        bearing,
        rel,
        elevation,
    }
}

pub(super) fn covers(set: &AcousticSet, g: &Geometry, target_keel: f64) -> bool {
    let h = -target_keel;
    g.range >= set.min_range
        && h >= set.target_heights.0
        && h <= set.target_heights.1
        && g.rel >= set.bearings.0 - 1e-9
        && g.rel <= set.bearings.1 + 1e-9
        && g.elevation >= set.elevations.0 - 1e-9
        && g.elevation <= set.elevations.1 + 1e-9
}

pub(super) fn listening(set: &AcousticSet, listener_keel: f64) -> bool {
    set.sensor_heights
        .is_none_or(|(lo, hi)| -listener_keel >= lo && -listener_keel <= hi)
}

/// Keel depth of a unit (m below the sea).
pub(super) fn keel_depth(body: &Body, dims: Option<&HullProfile>) -> f64 {
    body.depth() + dims.map_or(0.0, |d| d.draft)
}

pub(super) fn is_submerged_boat(kind: UnitKind, body: &Body) -> bool {
    kind == UnitKind::Submarine && body.depth() > crate::sensors::SURFACED_MAX_DEPTH
}

/// Report class of a unit.
pub fn contact_class(class: &UnitClass) -> ContactClass {
    match &class.params {
        ClassParams::Ship(p) if p.is_merchant() => ContactClass::Merchant,
        _ => ContactClass::Warship,
    }
}

/// True if units of sides `a` and `b` fight each other.
pub fn hostile(a: Side, b: Side) -> bool {
    a != b && a != Side::Neutral && b != Side::Neutral
}

/// The player's (or any listener's) held sound contacts as the HUD reports them.
pub fn sound_contacts(state: &SimState, observer: UnitId) -> Vec<SoundContactView> {
    let a = &state.sensors.acoustic;
    let Some(row) = a.hydro.row(observer.index()) else {
        return Vec::new();
    };
    let from = state.bodies[observer.index()];
    row.iter()
        .filter(|(_, t)| t.held)
        .map(|(j, t)| {
            let target = UnitId(j as u32);
            describe(
                &a.config,
                contact_class(state.class_of(target)),
                &from,
                target,
                t,
            )
        })
        .collect()
}

pub(super) fn describe(
    cfg: &AcousticConfig,
    class: ContactClass,
    from: &Body,
    target: UnitId,
    t: &Track,
) -> SoundContactView {
    let d = t.last_position - from.position;
    let range = horizontal_hypot(d);
    let rel_v = t.last_velocity - from.forward() * from.speed;
    let closing = range > 0.0 && rel_v.dot(d) / range < -0.05;
    SoundContactView {
        target,
        bearing: bearing_of(d),
        class,
        speed: cfg.speed_class(class, t.last_velocity.length()),
        closing,
        aspect: super::aspect_of(t.last_velocity, -d),
        range: cfg.range_class(range),
    }
}
