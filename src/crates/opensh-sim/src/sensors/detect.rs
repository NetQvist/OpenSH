//! The detection rules every sensor uses (`documentation/simulation/sensors.md`,
//! "Detection rule"): the enemy's (twoteam/ai_escorts_spec_two_team.md 2.3–2.6 (A)) and the
//! player's crew's (2.5, the player's crew (A)), and the enemy's detection rounds (2.1 (A)).
//!
//! - **Enemy:** a strength from the distance (`1 / (1 + (1/S − 1)·r²)`) times the `Sim.cfg`
//!   modifiers of the sensor's kind ([`AiKeys`]; a key of 0 switches its modifier off),
//!   capped at 1; at or below the sensitivity `S` no chance, above it rescaled so that `S`
//!   counts as 0, over the `Detection time` a rate per second; the chance in a round of
//!   length `L` is `1 − e^(−rate·L)`. A contact the sensor itself holds works
//!   [`HELD_SPEEDUP`] times faster, at least [`HELD_MIN_RATE`] per second; one another
//!   sensor of the ship holds, plainly [`HELD_SPEEDUP`] times faster (2.6 (A)).
//! - **The player's crew:** a base rate from the sensor's own record ([`crew_base_rate`],
//!   inside the sweep's window, [`in_sweep_window`]) times the `Sensors.cfg` terms in order
//!   ([`CrewKeys`], [`CrewLook`]; a larger factor is a stronger effect, except the light
//!   factor), times the crew factor; each frame `rate × frame time` against an even draw,
//!   no threshold and no rescaling. With "Realistic sensors" off only fog and light count.
//!   A held contact ([`crew_held`]): the `already tracking modifier` falling in a straight
//!   line towards 0 over `decay time`, multiplying a sweeping set's base rate, replacing a
//!   non-sweeping set's (at least 1 per second).
//! - **Rounds:** an enemy unit looks in rounds 0.7–1.3 s apart, 7–13 s while no hostile
//!   unit lies within any of its sensors' bands ([`Rounds`]).

use crate::rng::{Stream, unit_random};
use crate::state::UnitId;
use crate::time::{DT, Tick};

/// A held contact's rate is this many times the normal one (2.6 (A)).
pub const HELD_SPEEDUP: f64 = 200.0;
/// ... and at least this (per second) for the sensor that itself held the contact in its
/// last round (2.6 (A); not for the help from another sensor).
pub const HELD_MIN_RATE: f64 = 50.0;
/// The modifiers' area term is at most this (2.4 (A)).
pub const AREA_MAX: f64 = 5.0;
/// The lowest and highest round length while a hostile unit is in a sensor's band (s;
/// 2.1 (A)).
pub const FAST_ROUND: (f64, f64) = (0.7, 1.3);
/// ... and while none is (s; 2.1 (A)).
pub const SLOW_ROUND: (f64, f64) = (7.0, 13.0);
/// The crew's wave height (m) is at least this (2.5, the player's crew (A)).
pub const MIN_WAVE_HEIGHT: f64 = 0.0001;
/// A boat's raised mast or periscope counts this share of its height in the aspect term's
/// seen area when the hull's top reaches the set's band (2.5, the player's crew (A?)).
pub const MAST_AREA_SHARE: f64 = 0.2;
/// The width (m) of a mast seen alone, the hull below the band (2.5 (A?)).
pub const MAST_WIDTH: f64 = 0.1;

/// The sea figure (m): the drawn sea's mean rise or fall, `H_s / 4 × √(2/π)` for a sea of
/// significant wave height `significant_height` (m; the mean absolute elevation of a
/// Gaussian surface). One figure for every rule that feels the sea's roughness (*rule*):
/// the enemy's waves term (2.4), the crew's wave height (2.5), the lookouts' torpedo-track
/// sighting (`weapons::wake`) and the magnetic pistol's prematures
/// (`weapons::reliability::Reliability::premature_hazard`). `[Mech]` `Waves amplitude`
/// plays no part: it only scales the sea the hulls ride.
pub fn wave_figure(significant_height: f64) -> f64 {
    significant_height.max(0.0) / 4.0 * (2.0 / std::f64::consts::PI).sqrt()
}

/// [`wave_figure`] (m) of a WMO (Douglas) sea state 0..9 ([`significant_height_of`]).
pub fn wave_figure_of(sea_state: f64) -> f64 {
    wave_figure(significant_height_of(sea_state))
}

/// The significant wave height (m) of a WMO (Douglas) sea state: the exact inverse of
/// `sea::douglas_sea_state` (the same code boundaries, linear between them; 20 m at 9), so
/// a modelled sea's `H_s` up to 20 m comes back unchanged through its sea state.
pub fn significant_height_of(sea_state: f64) -> f64 {
    const BOUNDS: [f64; 10] = [0.0, 0.1, 0.5, 1.25, 2.5, 4.0, 6.0, 9.0, 14.0, 20.0];
    let s = sea_state.clamp(0.0, 9.0);
    let i = (s.floor() as usize).min(8);
    BOUNDS[i] + (BOUNDS[i + 1] - BOUNDS[i]) * (s - i as f64)
}

/// One kind of sensor's `Sim.cfg` keys for the enemy's rule (2.4, 2.5 (D, A)). A modifier
/// key of 0 (or missing) switches it off; speeds in m/s.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiKeys {
    /// `Detection time` (s).
    pub detection_time: f64,
    /// `Sensitivity` S (0..1), unless the sensor's own record has one ([`AiKeys::sensitivity_for`]).
    pub sensitivity: f64,
    /// `Fog factor`: any non-zero value switches the fog term on.
    pub fog: f64,
    /// `Light factor`: light on the target ÷ this, at most 1.
    pub light: f64,
    /// `Waves factor` (m): ÷ (1 + (sea figure ÷ this)²) ([`wave_figure`]).
    pub waves: f64,
    /// `Enemy surface factor` (m²): × √(area ÷ this), at most [`AREA_MAX`].
    pub surface: f64,
    /// `Enemy speed factor` (m/s): × (2 − 1 / (1 + (speed ÷ this)²)).
    pub enemy_speed: f64,
    /// `Speed factor` (m/s; own speed): ÷ (1 + (own speed ÷ this)²).
    pub own_speed: f64,
    /// `Noise factor`: × (noise ÷ this), within 0..1.
    pub noise: f64,
}

impl AiKeys {
    /// The sensitivity of a sensor whose own record holds `own` (0: none): the record's
    /// when it is not zero, otherwise this kind's `Sim.cfg` value (2.3, 2.5 (A)).
    pub fn sensitivity_for(&self, own: f64) -> f64 {
        if own > 0.0 { own } else { self.sensitivity }
    }
}

/// What one enemy sensor sees of one target this round (2.3, 2.4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiLook {
    /// Distance to the target (m).
    pub distance: f64,
    /// The sensor's minimum and maximum range (m).
    pub band: (f64, f64),
    /// The weather's fog distance (m).
    pub visibility: f64,
    /// Light on the target (0 night .. 1 day; a fire's or a star shell's light added).
    pub light: f64,
    /// The sea figure (m; [`wave_figure`]).
    pub waves: f64,
    /// Area of the target seen (m²), where the kind has the area term.
    pub area: f64,
    /// The sensor record's `MinSurface` (m²): only the area beyond it counts, and a target
    /// not exceeding it gives no chance (2.4 (A), answers_round5_detect AI 2.14 (A)).
    pub min_surface: f64,
    /// The target's speed (m/s).
    pub target_speed: f64,
    /// The observer's own speed (m/s).
    pub own_speed: f64,
    /// The target's noise (hydrophone; the cube law of 2.10).
    pub noise: f64,
}

/// The distance fall-off of 2.3: `1 / (1 + (1/S − 1)·r²)`, `r` from 0 at the band's
/// minimum to 1 at its maximum; 0 outside the band.
pub fn falloff(distance: f64, band: (f64, f64), s: f64) -> f64 {
    let (lo, hi) = band;
    if !(distance >= lo && distance <= hi) || hi <= lo || s <= 0.0 {
        return 0.0;
    }
    let r = (distance - lo) / (hi - lo);
    1.0 / (1.0 + (1.0 / s.min(1.0) - 1.0) * r * r)
}

/// The enemy sensor's strength (2.3, 2.4): the fall-off times every modifier switched on,
/// capped at 1. `s` is the sensitivity ([`AiKeys::sensitivity_for`]). The fog term counts
/// the plain distance from the ship, from 0 m (2.4 (A)).
pub fn ai_strength(k: &AiKeys, s: f64, look: &AiLook) -> f64 {
    let mut x = falloff(look.distance, look.band, s);
    let range = look.band.1;
    if k.fog != 0.0 && look.visibility < range && look.visibility > 0.0 {
        let v = look.visibility;
        let loss = (look.distance / v) * (1.0 - (v / range).powi(2)) * (1.0 - s);
        x *= (1.0 - loss).max(0.0);
    } else if k.fog != 0.0 && look.visibility <= 0.0 {
        x = 0.0;
    }
    if k.light > 0.0 {
        x *= (look.light.max(0.0) / k.light).min(1.0);
    }
    if k.waves > 0.0 {
        x /= 1.0 + (look.waves.max(0.0) / k.waves).powi(2);
    }
    if look.min_surface > 0.0 && (look.area.is_nan() || look.area <= look.min_surface) {
        return 0.0;
    }
    if k.surface > 0.0 {
        x *= ((look.area - look.min_surface.max(0.0)).max(0.0) / k.surface)
            .sqrt()
            .min(AREA_MAX);
    }
    if k.enemy_speed > 0.0 {
        x *= 2.0 - 1.0 / (1.0 + (look.target_speed.abs() / k.enemy_speed).powi(2));
    }
    if k.own_speed > 0.0 {
        x /= 1.0 + (look.own_speed.abs() / k.own_speed).powi(2);
    }
    if k.noise > 0.0 {
        x *= (look.noise / k.noise).clamp(0.0, 1.0);
    }
    x.min(1.0)
}

/// The rate per second of a strength (2.5): none at or below `s`, otherwise rescaled so
/// that `s` counts as 0 and 1 stays 1, over the detection time.
pub fn ai_rate(strength: f64, s: f64, detection_time: f64) -> f64 {
    if strength.is_nan() || strength <= s || detection_time <= 0.0 || s >= 1.0 {
        return 0.0;
    }
    ((strength.min(1.0) - s) / (1.0 - s)) / detection_time
}

/// How an enemy sensor already knows a target (2.6 (A)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    /// Not held by this ship.
    No,
    /// Held by this sensor itself: [`HELD_SPEEDUP`] times faster, at least
    /// [`HELD_MIN_RATE`].
    Own,
    /// Held by another sensor of the ship only: plainly [`HELD_SPEEDUP`] times faster.
    Helped,
}

/// An enemy sensor's rate on a target it knows as `known` (2.6 (A)); none while the
/// strength gives no rate (the sensor still needs its own strength above S).
pub fn ai_known_rate(rate: f64, known: Known) -> f64 {
    if rate <= 0.0 {
        return 0.0;
    }
    match known {
        Known::No => rate,
        Known::Own => (rate * HELD_SPEEDUP).max(HELD_MIN_RATE),
        Known::Helped => rate * HELD_SPEEDUP,
    }
}

/// The chance of a detection in a round of `length` seconds at `rate` (2.5).
pub fn round_chance(rate: f64, length: f64) -> f64 {
    if rate > 0.0 && length > 0.0 {
        1.0 - (-rate * length).exp()
    } else {
        0.0
    }
}

/// The chance of a detection in one frame of `dt` seconds at `rate` (the crew's rule).
pub fn frame_chance(rate: f64, dt: f64) -> f64 {
    (rate * dt).clamp(0.0, 1.0)
}

/// The crew's base rate per second of a set's record (2.5, the player's crew (A)): without
/// a sweep arc 1 ÷ `SweepPeriod`; with one (the total width of its bearing sectors ÷
/// `SweepArc`) × `ProbInsideArc` ÷ `SweepPeriod`, which counts only inside the sweep's
/// window ([`in_sweep_window`]) with "realistic sensors" on. Angles in any one unit.
pub fn crew_base_rate(sweep_period: f64, sweep_arc: f64, prob_inside: f64, sectors: f64) -> f64 {
    if sweep_period <= 0.0 {
        return 0.0;
    }
    if sweep_arc <= 0.0 {
        return 1.0 / sweep_period;
    }
    sectors.max(0.0) / sweep_arc * prob_inside.max(0.0) / sweep_period
}

/// How much faster than its sweep a beam the player turns by hand moves
/// (answers_round7_weapons_detect r5detect AI 2.5 (A)).
pub const HAND_TURN: f64 = 3.0;

/// A sweeping crew set's beam (2.5, the player's crew (A); answers_round5_detect AI 2.5
/// (A)): its place along the set's bearing sectors laid end to end, from the first
/// sector's lower limit (stock's hydrophones: the bow), how far it moved this tick, the
/// bearing the player at the set orders and, while he has it, the true bearing it points
/// at. Saved, yet a boat set up (the mission's start, a loaded save) has its beams at the
/// start (`SimState::apply_load_resets`); only a load that goes on in step with a running
/// game (`save::restore_in_step`, a multiplayer resync) keeps them.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Beam {
    along: f64,
    moved: f64,
    aim: Option<f64>,
    /// The true relative bearing while the player has the set (radians; may lie in a dead
    /// arc).
    at: Option<f64>,
}

impl Beam {
    /// The player at the set orders the beam onto relative bearing `bearing` (radians
    /// clockwise from the bow; the sweep stops), or hands it back to the sound man's sweep
    /// (`None`; answers_round7_weapons_detect r5detect AI 2.5 (A)).
    pub fn aim(&mut self, bearing: Option<f64>) {
        self.aim = bearing.filter(|b| b.is_finite());
    }

    /// Where the beam points now (radians clockwise from the bow) over `sectors`.
    pub fn bearing(&self, sectors: &[(f64, f64)]) -> Option<f64> {
        if let Some(at) = self.at {
            return Some(at.rem_euclid(std::f64::consts::TAU));
        }
        let mut left = self.along;
        for (i, &(start, width)) in sectors.iter().enumerate() {
            let w = width.max(0.0);
            // A sector's end is the next one's start.
            if left < w || (left <= w && i + 1 == sectors.len()) {
                return Some((start + left).rem_euclid(std::f64::consts::TAU));
            }
            left -= w;
        }
        None
    }

    /// One tick of `dt` s over `sectors` (`(start, width)`, clockwise from the bow,
    /// radians) at the total width ÷ `period` per second. Under the sound man it turns
    /// clockwise only and jumps a dead arc (one round of the sectors takes `period`); no
    /// order rests it. With the player at the set and a bearing ordered
    /// (answers_round7_weapons_detect r5detect AI 2.5 (A)) it turns there the shorter way
    /// by the true angle, straight through a dead arc, at [`HAND_TURN`] times that rate,
    /// and rests, a bearing inside a dead arc kept; handed back it sweeps on from the
    /// nearest sector place. It stands still while not `turning` (the station unmanned or
    /// its part damaged 60 % or more, A? for the crew).
    pub fn turn(&mut self, period: f64, sectors: &[(f64, f64)], dt: f64, turning: bool) {
        use std::f64::consts::{PI, TAU};
        self.moved = 0.0;
        let total: f64 = sectors.iter().map(|s| s.1.max(0.0)).sum();
        if total <= 0.0 || period <= 0.0 {
            return;
        }
        if self.aim.is_none()
            && let Some(at) = self.at.take()
        {
            self.along = nearest_along(sectors, at);
        }
        if !turning {
            return;
        }
        let step = total / period * dt;
        if let Some(goal) = self.aim {
            let from = match self.at {
                Some(at) => at,
                None => self.bearing(sectors).unwrap_or(0.0),
            };
            let diff = (goal - from + PI).rem_euclid(TAU) - PI;
            let d = diff.clamp(-HAND_TURN * step, HAND_TURN * step);
            self.at = Some((from + d).rem_euclid(TAU));
            self.moved = d;
            return;
        }
        self.along = (self.along + step).rem_euclid(total);
        self.moved = step;
    }

    /// Whether relative bearing `b` lies in the window of a beam the player holds: from
    /// where it was a tick ago, over the way it turned, to `arc` ahead of it.
    fn covers_bearing(&self, at: f64, b: f64, arc: f64) -> bool {
        use std::f64::consts::TAU;
        if self.moved >= 0.0 {
            (b - (at - self.moved)).rem_euclid(TAU) <= self.moved + arc
        } else {
            (b - at).rem_euclid(TAU) <= -self.moved + arc
        }
    }

    /// Whether place `u` along the sectors (total width `total`) lies in the window: from
    /// where the beam was a tick ago, over the way it turned, to `arc` ahead of it.
    fn covers(&self, u: f64, total: f64, arc: f64) -> bool {
        if self.moved >= 0.0 {
            (u - (self.along - self.moved)).rem_euclid(total) <= self.moved + arc
        } else {
            (u - self.along).rem_euclid(total) <= -self.moved + arc
        }
    }
}

/// The place of relative bearing `bearing` along `sectors` laid end to end, `None` in a
/// dead arc.
fn along_of(sectors: &[(f64, f64)], bearing: f64) -> Option<f64> {
    use std::f64::consts::TAU;
    let b = bearing.rem_euclid(TAU);
    let mut before = 0.0;
    for &(start, width) in sectors {
        let d = (b - start).rem_euclid(TAU);
        if d <= width + 1e-9 {
            return Some(before + d.min(width));
        }
        before += width.max(0.0);
    }
    None
}

/// [`along_of`], a bearing in a dead arc taken at the nearest sector edge.
fn nearest_along(sectors: &[(f64, f64)], bearing: f64) -> f64 {
    use std::f64::consts::TAU;
    if let Some(u) = along_of(sectors, bearing) {
        return u;
    }
    let gap = |edge: f64| {
        let d = (bearing - edge).rem_euclid(TAU);
        d.min(TAU - d)
    };
    let mut best = (f64::INFINITY, 0.0);
    let mut before = 0.0;
    for &(start, width) in sectors {
        let w = width.max(0.0);
        for (edge, u) in [(start, before), (start + w, before + w)] {
            let g = gap(edge);
            if g < best.0 {
                best = (g, u);
            }
        }
        before += w;
    }
    best.1
}

/// Whether relative bearing `bearing` lies in the window of a sweeping set whose beam is
/// `beam` ([`Beam`]): inside its bearing sectors (`(start, width)`, clockwise from the bow,
/// radians) and within `arc` ahead of where the beam was a tick ago (2.5, the player's crew
/// (A)). A set without sectors covers nothing; one without an arc or period, everything in
/// its sectors.
pub fn in_sweep_window(
    beam: &Beam,
    period: f64,
    arc: f64,
    sectors: &[(f64, f64)],
    bearing: f64,
) -> bool {
    let total: f64 = sectors.iter().map(|s| s.1.max(0.0)).sum();
    if total <= 0.0 {
        return false;
    }
    let Some(u) = along_of(sectors, bearing) else {
        return false;
    };
    if period <= 0.0 || arc <= 0.0 {
        return true;
    }
    match beam.at {
        Some(at) => beam.covers_bearing(at, bearing, arc),
        None => beam.covers(u, total, arc),
    }
}

/// The values of a crew set's own record the crew's rule reads (2.5, the player's crew
/// (A)); angles in radians.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CrewRecord {
    /// `SweepPeriod` (s).
    pub sweep_period: f64,
    /// `SweepArc` (0: the set does not sweep).
    pub sweep_arc: f64,
    /// `ProbInsideArc`.
    pub prob_inside: f64,
    /// The total width of its bearing sectors.
    pub sectors: f64,
    /// `PreciseRange` and `MaxRange` (m).
    pub precise_range: f64,
    pub max_range: f64,
    /// `Surface` (m²): the aspect term's needed area at `MaxRange`.
    pub surface: f64,
}

impl CrewRecord {
    /// The base rate ([`crew_base_rate`]).
    pub fn base_rate(&self) -> f64 {
        crew_base_rate(
            self.sweep_period,
            self.sweep_arc,
            self.prob_inside,
            self.sectors,
        )
    }

    /// Whether the set sweeps (a sweep arc).
    pub fn sweeping(&self) -> bool {
        self.sweep_arc > 0.0
    }
}

/// One sensor family's `Sensors.cfg` keys for the crew's rule, with the set's base rate
/// (2.5, the player's crew (D, A)). A term counts only while its key is not 0.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CrewKeys {
    /// Base rate per second of the set's record ([`crew_base_rate`]).
    pub base_rate: f64,
    /// The set sweeps (`SweepArc` not 0): a held contact multiplies its base rate, else it
    /// replaces it ([`crew_held`]).
    pub sweeping: bool,
    /// `range factor`.
    pub range: f64,
    /// `fog factor`.
    pub fog: f64,
    /// `light factor`: × light ÷ this (larger = weaker); 0 = off.
    pub light: f64,
    /// `waves factor`.
    pub waves: f64,
    /// `speed factor` (own speed).
    pub own_speed: f64,
    /// `aspect`.
    pub aspect: f64,
    /// `enemy speed`.
    pub enemy_speed: f64,
    /// `noise factor`.
    pub noise: f64,
    /// `sensor height factor`.
    pub height: f64,
    /// `already tracking modifier`.
    pub tracking: f64,
    /// `decay time` (s).
    pub decay: f64,
}

/// What the crew's set has of one target: the inputs of the terms (2.5, the player's crew
/// (A)). Speeds as shares: speed in knots ÷ (screws × top speed in m/s).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CrewLook {
    /// Distance (m).
    pub distance: f64,
    /// The record's `PreciseRange` and `MaxRange` (m).
    pub precise_range: f64,
    pub max_range: f64,
    /// The weather's fog band, start and end (m); `None`: no fog.
    pub fog: Option<(f64, f64)>,
    /// Light on the target (about 1 in full daylight).
    pub light: f64,
    /// Wave height near the boat (m, at least [`MIN_WAVE_HEIGHT`]).
    pub wave_height: f64,
    /// The target's top above its own reference level (m; a boat's raised mast added).
    pub target_height: f64,
    /// Area the target shows the set (m²): half its width across the line of sight × its
    /// height inside the set's band (the aspect term).
    pub seen_area: f64,
    /// The record's `Surface` (m²): the needed area at `MaxRange`.
    pub surface: f64,
    /// Own speed: knots ÷ (own screws × own top speed in m/s).
    pub own_speed: f64,
    /// The target's speed: knots ÷ (its screws × its top speed in m/s).
    pub enemy_speed: f64,
    /// The target's revolution share and the record's `RPMDetLevel` (`None`: no noise
    /// term for this set).
    pub revs: Option<(f64, f64)>,
    /// The set's height above the sea (m).
    pub sensor_height: f64,
}

/// The crew's terms in order (2.5, the player's crew (A)): fog and light always, the rest
/// with `realistic` on; a term whose key is 0 is skipped; `None` when a term brings the
/// rate to 0 or below. The product, without the base rate.
pub fn crew_terms(k: &CrewKeys, look: &CrewLook, realistic: bool) -> Option<f64> {
    let mut x = 1.0;
    let mut apply = |t: f64| -> Option<()> {
        x *= t;
        (x > 0.0).then_some(())
    };
    if k.fog != 0.0
        && let Some((start, end)) = look.fog
        && look.distance > start
    {
        let band = (end - start).max(1e-6);
        apply(1.0 - (look.distance - start) / band * k.fog)?;
    }
    if k.light != 0.0 {
        apply((look.light / k.light).max(0.0))?;
    }
    if !realistic {
        return Some(x);
    }
    let wave = look.wave_height.max(MIN_WAVE_HEIGHT);
    if k.waves != 0.0 && look.target_height > 0.0 {
        apply(1.0 - wave * k.waves / look.target_height)?;
    } else if k.waves != 0.0 {
        return None;
    }
    if k.range != 0.0 && look.distance > look.precise_range {
        let band = (look.max_range - look.precise_range).max(1e-6);
        apply(1.0 - (look.distance - look.precise_range) / band * k.range)?;
    }
    if k.aspect != 0.0 && look.max_range > 0.0 {
        let needed = look.surface * (look.distance / look.max_range).powi(2);
        if look.seen_area < needed {
            if look.seen_area <= 0.0 {
                return None;
            }
            apply(1.0 - k.aspect * needed / look.seen_area)?;
        }
    }
    if k.own_speed != 0.0 {
        apply(1.0 - k.own_speed * look.own_speed.abs())?;
    }
    if k.enemy_speed != 0.0 {
        apply(1.0 - k.enemy_speed * look.enemy_speed.abs())?;
    }
    // A set without an `RPMDetLevel` has no threshold to measure against: the term is
    // skipped (A?).
    if k.noise != 0.0
        && let Some((share, level)) = look.revs
        && level > 0.0
    {
        apply((share / level - 1.0) * k.noise)?;
    }
    if k.height != 0.0 {
        apply((k.height * look.sensor_height / wave).min(1.0))?;
    }
    Some(x)
}

/// The held value of a crew contact last reported `since` seconds ago (whole seconds
/// count): `already tracking modifier` × (1 − time ÷ `decay time`) while under the decay
/// time, else `None` (2.5, the player's crew (A)).
pub fn crew_held(k: &CrewKeys, since: f64) -> Option<f64> {
    let t = since.max(0.0).floor();
    (k.decay > 0.0 && t < k.decay).then(|| k.tracking * (1.0 - t / k.decay))
}

/// The crew's rate per second before the crew factor (2.5, the player's crew (A)): the
/// base rate, a held contact's value applied by the set's kind ([`crew_held`]: × the base
/// rate for a sweeping set, the larger of it and 1 per second in place of the base rate
/// otherwise), times the terms ([`crew_terms`]).
pub fn crew_rate(k: &CrewKeys, look: &CrewLook, realistic: bool, held: Option<f64>) -> f64 {
    let base = match (held, k.sweeping) {
        (Some(h), true) => k.base_rate * h,
        (Some(h), false) => h.max(1.0),
        (None, _) => k.base_rate,
    };
    if base <= 0.0 {
        return 0.0;
    }
    crew_terms(k, look, realistic).map_or(0.0, |t| base * t)
}

/// The length of a round (s) for an even draw `u` (0..1).
pub fn round_length(u: f64, slow: bool) -> f64 {
    let (lo, hi) = if slow { SLOW_ROUND } else { FAST_ROUND };
    lo + (hi - lo) * u.clamp(0.0, 1.0)
}

/// The chance that a sensor sees a target in this look at `rate` (per second, 0 when a
/// term ends the chance): the enemy's in a round of `round` seconds at
/// [`ai_known_rate`], the crew's in one frame (`round` `None`; the held contact already in
/// the crew's rate, [`crew_rate`]).
pub fn look_chance(rate: f64, known: Known, round: Option<f64>) -> f64 {
    if rate.is_nan() || rate <= 0.0 {
        return 0.0;
    }
    match round {
        Some(length) => round_chance(ai_known_rate(rate, known), length),
        None => frame_chance(rate, DT),
    }
}

/// The sensor kinds' offsets in [`draw`].
pub const VISUAL: u64 = 1;
/// See [`VISUAL`].
pub const HYDROPHONE: u64 = 2;
/// See [`VISUAL`].
pub const SONAR: u64 = 3;
/// See [`VISUAL`].
pub const RADAR: u64 = 4;
/// See [`VISUAL`]: the enemy sonar's slip (2.6 (A)).
pub const SLIP: u64 = 5;

/// An enemy contact whose sensors all drop keeps its grade this long (s;
/// twoteam/ai_escorts_spec_two_team.md 2.8, "The 3 s grace" (A); answers_round9_sensors
/// confA1 AI 2.8 / 2.9 (A)): every enemy sensor that had the boat in the last round any did
/// still counts as having her this long after that detection, in a round in which none has
/// her (`sensors::grace`). No enemy sensor holds longer: `Contacts.cfg`'s decay times are the
/// player's map contacts', and the sonar's `Lose time` is its slip's (2.6 (A)).
pub const CONTACT_GRACE: f64 = 3.0;

/// The even draw (0..1) of `observer`'s sensor `kind` on `target` at `tick`: one per
/// pair, sensor and tick, whatever the order of the passes.
pub fn draw(seed: u64, tick: Tick, observer: UnitId, target: UnitId, kind: u64) -> f64 {
    let salt = Stream::Detection.salt() ^ (u64::from(target.0) << 8) ^ kind;
    unit_random(seed, tick, observer, salt)
}

/// The draw of a round starting at `tick` for `unit` (`seed`: the scenario's).
fn round_draw(seed: u64, tick: Tick, unit: UnitId) -> f64 {
    unit_random(seed, tick, unit, Stream::DetectionRound.salt())
}

/// The ticks a round of `length` seconds lasts (at least one).
fn round_ticks(length: f64) -> u64 {
    ((length / DT).round() as u64).max(1)
}

/// The enemy's detection rounds (2.1 (A)): per unit the tick of its next round and the
/// length of the round that ends there, and its round of this tick. A unit not yet
/// scheduled (a new unit, a save without rounds) has a fast round at once.
#[derive(Clone, Default)]
pub struct Rounds {
    /// The tick of each unit's next round.
    pub(crate) next: Vec<Tick>,
    /// The length (s) of the round that ends at `next`.
    pub(crate) length: Vec<f64>,
    /// The tick of each unit's last round and that round's length (s; not saved: read
    /// within the tick only).
    last: Vec<(Tick, f64)>,
}

impl std::fmt::Debug for Rounds {
    /// The saved part only (as [`PartialEq`]).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rounds")
            .field("next", &self.next)
            .field("length", &self.length)
            .finish_non_exhaustive()
    }
}

impl PartialEq for Rounds {
    /// The saved part: the next rounds and their lengths (the last round is read within
    /// its tick only).
    fn eq(&self, other: &Self) -> bool {
        self.next == other.next && self.length == other.length
    }
}

impl Rounds {
    /// Grows the table to `n` units (new units are due at once).
    pub fn widen(&mut self, n: usize) {
        if self.next.len() < n {
            self.next.resize(n, Tick(0));
        }
        if self.length.len() < n {
            self.length.resize(n, 0.0);
        }
        if self.last.len() < n {
            self.last.resize(n, (Tick(u64::MAX), 0.0));
        }
    }

    /// Whether `unit`'s next round is due at `tick`.
    pub fn due(&self, unit: UnitId, tick: Tick) -> bool {
        self.next.get(unit.index()).is_none_or(|n| n.0 <= tick.0)
    }

    /// Starts `unit`'s round at `tick` and schedules the next one (slow: no hostile unit
    /// in any of its sensors' bands).
    pub fn begin(&mut self, seed: u64, unit: UnitId, tick: Tick, slow: bool) {
        let i = unit.index();
        self.widen(i + 1);
        let ended = if self.length[i] > 0.0 {
            self.length[i]
        } else {
            FAST_ROUND.0
        };
        self.last[i] = (tick, ended);
        let length = round_length(round_draw(seed, tick, unit), slow);
        self.next[i] = Tick(tick.0 + round_ticks(length));
        self.length[i] = length;
    }

    /// The length (s) of `unit`'s round at `tick`, if it has one then.
    pub fn round(&self, unit: UnitId, tick: Tick) -> Option<f64> {
        self.last
            .get(unit.index())
            .filter(|(t, _)| *t == tick)
            .map(|&(_, l)| l)
    }

    /// Whether `unit` does what follows a round (its torpedo check, its guns' and lights'
    /// choice of target; 2.1 (A)) at `tick`: at its rounds, and every tick while its clock
    /// has not started (no round pass has seen it, as in a test that drives one system
    /// alone).
    pub fn acts(&self, unit: UnitId, tick: Tick) -> bool {
        let started = self.length.get(unit.index()).is_some_and(|&l| l > 0.0);
        !started || self.round(unit, tick).is_some()
    }

    /// The tick of `unit`'s latest round, from its saved schedule (the round that ends at
    /// its next one); `None` while its clock has not started.
    pub fn latest(&self, unit: UnitId) -> Option<Tick> {
        let i = unit.index();
        let (next, length) = (*self.next.get(i)?, *self.length.get(i)?);
        (length > 0.0).then(|| Tick(next.0.saturating_sub(round_ticks(length))))
    }

    /// The ticks of `unit`'s rounds at or after `from`, as its clock runs them while it
    /// stays in fast (`slow` false) or slow rounds (a unit not yet scheduled starts at
    /// `from`).
    pub fn ahead(
        &self,
        seed: u64,
        unit: UnitId,
        from: Tick,
        slow: bool,
    ) -> impl Iterator<Item = Tick> {
        let next = self
            .next
            .get(unit.index())
            .copied()
            .filter(|t| t.0 > 0)
            .unwrap_or(from);
        std::iter::successors(Some(next), move |&t| {
            let l = round_length(round_draw(seed, t, unit), slow);
            Some(Tick(t.0 + round_ticks(l)))
        })
        .skip_while(move |t| t.0 < from.0)
    }

    /// Whether `unit` is in slow rounds now (its last round was scheduled slow).
    pub fn slow(&self, unit: UnitId) -> bool {
        self.length
            .get(unit.index())
            .is_some_and(|&l| l >= SLOW_ROUND.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2.3's worked numbers: with S = 0.01 the strength has halved by about a tenth of
    /// the range, is about 0.14 at a quarter and 0.04 at half of it.
    #[test]
    fn falloff_matches_the_worked_numbers() {
        let band = (0.0, 10_000.0);
        assert!((falloff(1000.0, band, 0.01) - 0.5).abs() < 0.01);
        assert!((falloff(2500.0, band, 0.01) - 0.139).abs() < 0.005);
        assert!((falloff(5000.0, band, 0.01) - 0.039).abs() < 0.002);
        assert_eq!(falloff(10_001.0, band, 0.01), 0.0);
        // The packs' sonar (S 0.01) against stock's (0.03) at half range: about 0.04 / 0.11.
        assert!((falloff(5000.0, band, 0.03) - 0.11).abs() < 0.005);
    }

    /// 2.3: with the rescaling the detection time doubles at about √S of the range.
    #[test]
    fn rate_halves_near_root_s_of_the_range() {
        let band = (0.0, 10_000.0);
        let k = AiKeys {
            detection_time: 0.5,
            sensitivity: 0.01,
            ..AiKeys::default()
        };
        let look = |d| AiLook {
            distance: d,
            band,
            visibility: 20_000.0,
            light: 1.0,
            waves: 0.0,
            area: 0.0,
            min_surface: 0.0,
            target_speed: 0.0,
            own_speed: 0.0,
            noise: 1.0,
        };
        let rate = |d| ai_rate(ai_strength(&k, 0.01, &look(d)), 0.01, 0.5);
        assert!((rate(0.0) - 2.0).abs() < 1e-9);
        let half = rate(1000.0) / rate(0.0);
        assert!((half - 0.5).abs() < 0.03, "{half}");
        // Below the sensitivity no chance at all.
        assert_eq!(rate(10_000.0), 0.0);
        assert!(round_chance(rate(1000.0), 1.0) > 0.6);
    }

    #[test]
    fn crew_terms_follow_the_corrected_rule() {
        let k = CrewKeys {
            base_rate: 0.1,
            sweeping: true,
            range: 1.0,
            fog: 1.0,
            light: 0.8,
            noise: 0.5,
            tracking: 600.0,
            decay: 200.0,
            ..CrewKeys::default()
        };
        let look = CrewLook {
            distance: 15_000.0,
            precise_range: 10_000.0,
            max_range: 20_000.0,
            light: 0.8,
            revs: Some((0.75, 0.25)),
            ..CrewLook::default()
        };
        // Range beyond `PreciseRange`: half left; noise at three quarters revolutions: × 1.
        assert!((crew_rate(&k, &look, true, None) - 0.05).abs() < 1e-12);
        // Realistic sensors off: only fog and light.
        assert!((crew_rate(&k, &look, false, None) - 0.1).abs() < 1e-12);
        // At or below `RPMDetLevel` no chance.
        let quiet = CrewLook {
            revs: Some((0.25, 0.25)),
            ..look
        };
        assert_eq!(crew_rate(&k, &quiet, true, None), 0.0);
        // Held: the modifier falls towards 0 over the decay time, × the sweeping base rate;
        // a non-sweeping set takes the larger of it and 1 per second instead.
        assert_eq!(crew_held(&k, 0.0), Some(600.0));
        assert_eq!(crew_held(&k, 100.4), Some(300.0));
        assert_eq!(crew_held(&k, 200.0), None);
        assert!((crew_rate(&k, &look, false, Some(300.0)) - 30.0).abs() < 1e-9);
        let radar = CrewKeys {
            sweeping: false,
            ..k
        };
        assert!((crew_rate(&radar, &look, false, Some(0.5)) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn the_sweep_window_runs_over_the_sectors() {
        let deg = f64::to_radians;
        // One 360° sector, a 5° arc, 0.95, 15 s: 4.56 per second. Stock's `Visual` record has
        // no arc (`SweepArc` 0): 1/15 s (twoteam/answers_round4_detect.md AI 2.5 (A)); the
        // packs' watch (15° arc, `ProbInsideArc` 10 taken as the number): 16 per second.
        assert!((crew_base_rate(15.0, 5.0, 0.95, 360.0) - 4.56).abs() < 1e-9);
        assert!((crew_base_rate(15.0, 0.0, 0.95, 360.0) - 1.0 / 15.0).abs() < 1e-12);
        assert!((crew_base_rate(15.0, 15.0, 10.0, 360.0) - 16.0).abs() < 1e-9);
        let all = [(0.0, deg(360.0))];
        // Set up, the beam stands at the bow: 3° ahead is in, 90° is not.
        let mut beam = Beam::default();
        assert!(in_sweep_window(&beam, 15.0, deg(5.0), &all, deg(3.0)));
        assert!(!in_sweep_window(&beam, 15.0, deg(5.0), &all, deg(90.0)));
        // A quarter period later the beam is abeam, turned clockwise.
        for _ in 0..(3.75 / DT).round() as usize {
            beam.turn(15.0, &all, DT, true);
        }
        assert!(in_sweep_window(&beam, 15.0, deg(5.0), &all, deg(92.0)));
        // Unmanned it stands where it is.
        let held = beam;
        beam.turn(15.0, &all, 1.0, false);
        assert_eq!(beam.bearing(&all), held.bearing(&all));
        // Stock's hydrophone (0–170°, 190–360°): from the bow, clockwise, the dead arc
        // jumped: 170° of sector after half the period, then 190°; never inside it.
        let hydro = [(0.0, deg(170.0)), (deg(190.0), deg(170.0))];
        let mut h = Beam::default();
        assert_eq!(h.bearing(&hydro), Some(0.0));
        h.turn(30.0, &hydro, 15.0 + 1e-9, true);
        assert!((h.bearing(&hydro).unwrap() - deg(190.0)).abs() < 1e-6);
        assert!(!in_sweep_window(&h, 30.0, deg(16.0), &hydro, deg(180.0)));
        // The player at the set orders 100° from 190° (answers_round7_weapons_detect
        // r5detect AI 2.5 (A)): it turns back the shorter way at three times the sweep's
        // 340°/30 s, 34° a second, and rests there.
        h.aim(Some(deg(100.0)));
        h.turn(30.0, &hydro, 1.0, true);
        assert!((h.bearing(&hydro).unwrap() - deg(156.0)).abs() < 1e-6);
        for _ in 0..5 {
            h.turn(30.0, &hydro, 1.0, true);
        }
        assert!((h.bearing(&hydro).unwrap() - deg(100.0)).abs() < 1e-6);
        // 100° to 200°: straight through the dead arc, the true angle the shorter way; a
        // bearing astern in the dead arc is kept, and covers nothing there.
        h.aim(Some(deg(200.0)));
        for _ in 0..3 {
            h.turn(30.0, &hydro, 1.0, true);
        }
        assert!((h.bearing(&hydro).unwrap() - deg(200.0)).abs() < 1e-6);
        h.aim(Some(deg(180.0)));
        h.turn(30.0, &hydro, 1.0, true);
        assert!((h.bearing(&hydro).unwrap() - deg(180.0)).abs() < 1e-6);
        assert!(!in_sweep_window(&h, 30.0, deg(16.0), &hydro, deg(180.0)));
        // Handed back to the sound man it sweeps on clockwise from the nearest edge.
        h.aim(None);
        h.turn(30.0, &hydro, 1.0, true);
        let b = h.bearing(&hydro).unwrap();
        assert!(
            (b - deg(170.0)).abs() < 1e-6 || (b - deg(201.333_333)).abs() < 1e-3,
            "{b}"
        );
    }

    #[test]
    fn the_wave_figure_is_small_in_an_ordinary_sea() {
        assert_eq!(wave_figure(0.0), 0.0);
        // Sea state 2 (H_s 0.5 m): a mean rise or fall of about 0.1 m, so stock's
        // hydrophone factor 0.5 keeps about 0.96 of the strength.
        let f = wave_figure_of(2.0);
        assert!((f - 0.5 / 4.0 * (2.0 / std::f64::consts::PI).sqrt()).abs() < 1e-12);
        assert!(f > 0.09 && f < 0.11, "{f}");
    }

    #[test]
    fn significant_height_of_inverts_the_douglas_sea_state() {
        for h in [0.0, 0.05, 0.3, 1.0, 3.0, 5.0, 7.5, 12.0, 19.0, 20.0] {
            let back = significant_height_of(crate::sea::douglas_sea_state(h));
            assert!((back - h).abs() < 1e-9, "{h} -> {back}");
        }
    }

    #[test]
    fn sonar_keeps_its_share_of_the_calm_strength_by_wind() {
        // The drawn sea at 10 and 15 m/s of wind, through the sea state as the sensors
        // read it; each set's `Sim.cfg` `[Sonar]` `Waves factor` (stock 0.5, OAE 0.96,
        // GWX 0.6). The figure is in metres: `[Mech] Waves amplitude` plays no part.
        let share = |u10: f64, factor: f64| {
            let s = crate::sea::douglas_sea_state(opensh_ocean::spectrum::observed_hs(u10));
            let calm = AiLook {
                distance: 1000.0,
                band: (0.0, 2000.0),
                visibility: 20_000.0,
                light: 1.0,
                waves: 0.0,
                area: 0.0,
                min_surface: 0.0,
                target_speed: 0.0,
                own_speed: 0.0,
                noise: 1.0,
            };
            let look = AiLook {
                waves: wave_figure_of(s),
                ..calm
            };
            let k = AiKeys {
                waves: factor,
                ..AiKeys::default()
            };
            ai_strength(&k, 0.5, &look) / ai_strength(&k, 0.5, &calm)
        };
        for (factor, at10, at15) in [(0.96, 0.72, 0.48), (0.5, 0.41, 0.20), (0.6, 0.50, 0.26)] {
            let (a, b) = (share(10.0, factor), share(15.0, factor));
            assert!((a - at10).abs() < 0.006, "{factor}: {a}");
            assert!((b - at15).abs() < 0.006, "{factor}: {b}");
        }
    }

    #[test]
    fn rounds_run_fast_or_slow() {
        let mut r = Rounds::default();
        let u = UnitId(3);
        assert!(r.due(u, Tick(0)));
        r.begin(7, u, Tick(0), false);
        assert_eq!(r.round(u, Tick(0)), Some(FAST_ROUND.0));
        let next = r.next[3].0;
        assert!((14..=26).contains(&next), "{next}");
        assert!(!r.due(u, Tick(next - 1)));
        assert!(r.due(u, Tick(next)));
        let ahead: Vec<Tick> = r.ahead(7, u, Tick(1), true).take(3).collect();
        r.begin(7, u, Tick(next), true);
        assert!(r.slow(u));
        assert!(
            r.round(u, Tick(next))
                .is_some_and(|l| (0.7..=1.3).contains(&l))
        );
        let gap = r.next[3].0 - next;
        assert!((140..=260).contains(&gap), "{gap}");
        // The rounds ahead are those the clock then runs.
        assert_eq!(ahead[0], Tick(next));
        assert_eq!(ahead[1], r.next[3]);
    }
}
