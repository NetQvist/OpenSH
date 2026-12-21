//! The acoustic model's pure functions: default sets, radiated noise, the detection rate,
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

/// A boat's noise as the enemy hears it, from the data's hydrophone `sensitivity`
/// (`Sim.cfg [Hydrophone] Sensitivity`): her screws' share of their rated revolutions
/// (`share`, 0..1) cubed × the power of the engine driving them (`engine`, W) ÷ the
/// reference (her electric-motor power `motor` ÷ `sensitivity` ×
/// [`BOAT_NOISE_REFERENCE_FACTOR`]), ÷ her number of screws (`screws`, at least one), plus
/// [`BOAT_NOISE_CONSTANT_FACTOR`] × `sensitivity` unless she runs `silent`: silent running
/// removes only that constant term. A boat without a motor figure counts her engine as
/// the motors. A sensitivity of 0 or less hears nothing of her.
pub fn boat_noise(
    sensitivity: f64,
    share: f64,
    engine: f64,
    motor: f64,
    screws: u32,
    silent: bool,
) -> f64 {
    if sensitivity <= 0.0 {
        return 0.0;
    }
    let share = share.clamp(0.0, 1.0);
    let cube = share * share * share;
    let power_ratio = if motor > 0.0 { engine / motor } else { 1.0 };
    let running =
        cube * power_ratio * sensitivity / BOAT_NOISE_REFERENCE_FACTOR / f64::from(screws.max(1));
    let constant = if silent {
        0.0
    } else {
        BOAT_NOISE_CONSTANT_FACTOR * sensitivity
    };
    running + constant
}

/// Speed above which a submerged propeller cavitates at `keel_depth` metres.
pub fn cavitation_speed(keel_depth: f64) -> f64 {
    CAVITATION_SPEED * (1.0 + keel_depth.max(0.0) / 10.0).sqrt()
}

/// What a listener has of one target this tick: the terms both detection rules read
/// (`sensors::detect`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Heard {
    /// Distance to the target (m; the listening geometry's range).
    pub distance: f64,
    /// The target's radiated noise (1 = a surface ship at the hydrophone's reference
    /// speed; [`radiated_noise`]).
    pub noise: f64,
    /// The hull area the target presents to the sonar (m²; [`echo_area`]).
    pub area: f64,
    /// The listener's own speed (m/s), and as the crew's own-speed term counts it (knots ÷
    /// (screws × top speed in m/s)).
    pub own_speed: f64,
    pub own_share: f64,
    /// The target's share of its full revolutions (the crew's noise term against the
    /// set's `RPMDetLevel`).
    pub revs: f64,
    /// The target's height (m; the crew's waves term).
    pub target_height: f64,
    /// The sea figure where the listener is (m; `detect::wave_figure`): the enemy's waves
    /// term's and the crew's wave height.
    pub waves: f64,
    pub wave_height: f64,
    /// The set's health times its crew factor and the data set's extra factors (0..1).
    pub health: f64,
}

/// Which rule a listener follows: the enemy's, or the player's crew's (with or without
/// "Realistic sensors").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// The enemy's (twoteam/ai_escorts_spec_two_team.md 2.3–2.5 (A)).
    Ai,
    /// The player's crew's (2.5, the player's crew (A)); `realistic`: all terms count.
    Crew { realistic: bool },
}

impl AcousticFamily {
    /// The `Sim.cfg` keys of the enemy's rule for this family (2.4 (D, A)): waves, own
    /// speed, the hydrophone's noise and the sonar's echo area.
    pub fn ai_keys(&self, kind: AcousticKind) -> crate::sensors::detect::AiKeys {
        crate::sensors::detect::AiKeys {
            detection_time: self.detection_time,
            sensitivity: self.sensitivity,
            waves: self.waves,
            surface: if kind == AcousticKind::Sonar {
                self.surface_reference
            } else {
                0.0
            },
            own_speed: self.speed_reference,
            noise: if kind == AcousticKind::Hydrophone {
                self.noise
            } else {
                0.0
            },
            ..Default::default()
        }
    }

    /// This family as an enemy listener of kind `kind` uses it under the impairment total
    /// `total` (`sensors::impairment`; 1 changes nothing), on the data's own keys: a sonar's
    /// `Detection time` × the total (slower to gain) and its `Sensitivity` ÷ it; a
    /// hydrophone's `Noise factor` × the total (the boat is heard as if quieter), its
    /// sensitivity and detection time kept. The sonar's `Lose time` ÷ the total is the
    /// slip's (`detection`). [`AcousticFamily::ai_keys`] reads the result.
    pub fn impaired(&self, kind: AcousticKind, total: f64) -> Self {
        let mut f = *self;
        match kind {
            AcousticKind::Sonar => {
                f.detection_time *= total;
                f.sensitivity /= total;
            }
            AcousticKind::Hydrophone => f.noise *= total,
        }
        f
    }

    /// The `Sensors.cfg` keys of the crew's rule for this family with the base rate of
    /// `set`'s record (twoteam/ai_escorts_spec_two_team.md 2.5, the player's crew (A):
    /// `detect::crew_base_rate` over the set's bearing sectors, both sides of the bow; no
    /// `Detection time` fallback; stock hydrophone 340° ÷ 16° × 0.95 ÷ 30 s ≈ 0.67/s, the
    /// rate inside the sweep's window, [`in_sweep_window`]: on average one pass every
    /// `SweepPeriod` worth about `ProbInsideArc` times the other terms, about 0.03/s;
    /// answers_round4_detect.md AI 2.5 (A)).
    pub fn crew_keys(&self, set: &AcousticSet) -> crate::sensors::detect::CrewKeys {
        let sweeping = set.beam > 0.0;
        let sectors = (2.0 * (set.bearings.1 - set.bearings.0)).clamp(0.0, std::f64::consts::TAU);
        let base_rate = crate::sensors::detect::crew_base_rate(
            set.sweep_period,
            set.beam,
            set.prob_in_beam,
            sectors,
        );
        crate::sensors::detect::CrewKeys {
            base_rate,
            sweeping,
            range: self.range_factor,
            waves: self.family_waves,
            own_speed: self.family_speed,
            aspect: self.family_aspect,
            noise: self.family_noise,
            tracking: self.tracking_modifier,
            decay: self.tracking_decay,
            ..Default::default()
        }
    }
}

/// The rate per second at which `set` (a family `f` of kind `set.kind`) detects a target
/// under `rule`: 0 outside the set's range band or where a term ends the chance.
pub fn acoustic_rate(f: &AcousticFamily, set: &AcousticSet, rule: Rule, h: &Heard) -> f64 {
    use crate::sensors::detect;
    let (lo, hi) = (set.min_range, set.max_range);
    if !(h.distance >= lo && h.distance <= hi) || hi <= lo {
        return 0.0;
    }
    let health = h.health.clamp(0.0, 1.0);
    match rule {
        Rule::Ai => {
            let k = f.ai_keys(set.kind);
            let (strength, s) = ai_acoustic_strength(f, set, h);
            detect::ai_rate(strength, s, k.detection_time)
        }
        Rule::Crew { realistic } => {
            let k = f.crew_keys(set);
            let look = detect::CrewLook {
                distance: h.distance,
                precise_range: set.precise_range.min(hi),
                max_range: hi,
                fog: None,
                light: 1.0,
                wave_height: h.wave_height,
                target_height: h.target_height,
                seen_area: 0.5 * h.area,
                surface: set.surface,
                own_speed: h.own_share,
                enemy_speed: 0.0,
                revs: (set.kind == AcousticKind::Hydrophone).then_some((h.revs, set.rpm_level)),
                sensor_height: 0.0,
            };
            detect::crew_rate(&k, &look, realistic, None) * health
        }
    }
}

/// The enemy's strength of `set` (a family `f` of kind `set.kind`) against a target and the
/// set's sensitivity S (twoteam/ai_escorts_spec_two_team.md 2.3, 2.4 (A)): the strength is
/// 0 outside the set's range band, and with no hull inside its height band (`h.area` 0,
/// [`band_part`]). Above S it gives a chance ([`acoustic_rate`]).
pub fn ai_acoustic_strength(f: &AcousticFamily, set: &AcousticSet, h: &Heard) -> (f64, f64) {
    use crate::sensors::detect;
    let k = f.ai_keys(set.kind);
    let s = k.sensitivity_for(set.raw_sensitivity);
    let (lo, hi) = (set.min_range, set.max_range);
    if !(h.distance >= lo && h.distance <= hi) || hi <= lo {
        return (0.0, s);
    }
    let look = detect::AiLook {
        distance: h.distance,
        band: (lo, hi),
        visibility: f64::INFINITY,
        light: 1.0,
        waves: h.waves,
        area: h.area,
        // The acoustic sets' `MinSurface` is not read (none of their records was
        // checked for one).
        min_surface: 0.0,
        target_speed: 0.0,
        own_speed: h.own_speed,
        noise: h.noise,
    };
    (
        detect::ai_strength(&k, s, &look) * h.health.clamp(0.0, 1.0),
        s,
    )
}

/// Whether `set` may detect a target at relative bearing `rel` (radians clockwise from the
/// bow) with its beam `beam` under `rule`: a sweeping crew set (a `SweepArc`) with
/// "realistic sensors" on looks only inside the window its sweep covers then, the
/// hydrophone and the sonar as the watch (twoteam/ai_escorts_spec_two_team.md 2.5, the
/// player's crew (A); answers_round5_detect AI 2.5 (A)); the beam runs over its sectors
/// ([`sweep_sectors`]) clockwise from the bow. Every other set and rule: always.
pub fn in_sweep_window(
    set: &AcousticSet,
    rule: Rule,
    beam: &crate::sensors::detect::Beam,
    rel: f64,
) -> bool {
    if rule != (Rule::Crew { realistic: true }) || set.beam <= 0.0 {
        return true;
    }
    crate::sensors::detect::in_sweep_window(
        beam,
        set.sweep_period,
        set.beam,
        &sweep_sectors(set),
        rel,
    )
}

/// A set's bearing sectors in the order its beam sweeps them (`(start, width)`, radians
/// clockwise from the bow): the starboard one from its lower limit (the bow for stock's
/// hydrophones, 0–170°), then the port one (190–360°).
pub fn sweep_sectors(set: &AcousticSet) -> [(f64, f64); 2] {
    let width = (set.bearings.1 - set.bearings.0).max(0.0);
    [
        (set.bearings.0, width),
        (std::f64::consts::TAU - set.bearings.1, width),
    ]
}

/// Hull area a target presents to a sonar on bearing `los_bearing` (m²): its width across
/// the line of sight (length side on, beam end on) × the height of its body inside the
/// set's height band (`part`, [`band_part`]; twoteam/ai_escorts_spec_two_team.md 2.2 (A):
/// the part inside the band sets the area).
pub fn echo_area(dims: &HullProfile, heading: f64, los_bearing: f64, part: f64) -> f64 {
    let a = (los_bearing - heading).sin().abs();
    (dims.length * a + dims.beam * (1.0 - a)) * part.max(0.0)
}

/// The height (m) of a target's body inside `set`'s height band: its body runs from the
/// keel (`keel_depth` m below the sea) to `top` (m above the sea, negative below it), the
/// band from `MinHeight` to `MaxHeight`, heights above the sea surface
/// (twoteam/ai_escorts_spec_two_team.md 2.2 (A); answers_round4_detect.md AI 2.6 (A)).
/// 0 when no part lies inside: the set has no chance at all.
pub fn band_part(set: &AcousticSet, keel_depth: f64, top: f64) -> f64 {
    let (lo, hi) = set.target_heights;
    let bottom = -keel_depth;
    (top.min(hi) - bottom.max(lo)).max(0.0)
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

/// Whether `set` covers a target at `g` whose body runs from `target_keel` m below the sea
/// to `top` m above it: in range, some part of the body inside the height band
/// ([`band_part`]), within the bearing and elevation arcs.
pub(super) fn covers(set: &AcousticSet, g: &Geometry, target_keel: f64, top: f64) -> bool {
    let (lo, hi) = set.target_heights;
    g.range >= set.min_range
        && -target_keel <= hi
        && top >= lo
        && top.min(hi) > (-target_keel).max(lo)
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
