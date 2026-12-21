//! Wave motion of hulls: heave, pitch and roll from the sea surface (model, values and
//! sources in `documentation/simulation/sea.md`, "Sea").
//!
//! Per unit: the surface height and slope at three hull stations (bow, midship and stern
//! at ±0.4 L and 0) give three excitations: the mean height (heave), the bow-minus-stern
//! slope (pitch) and the mean slope across (roll). Each drives a second-order hull response
//! (natural period from the class's mass, dimensions and centre of gravity; damping ratio
//! per motion): the hull meets the drawn sea's heights and slopes times the data's
//! `Waves amplitude` ([`Ride::amplitude`]), faded with depth ([`depth_fade`]); the drawn sea
//! and the water the sensors read stay whole. A floating hull follows the surface
//! through its waterplane; a boat going under loses that grip with the share of its
//! waterplane still out of the water (`Ride`, [`waterplane_share`]) and a dived boat does
//! not move with the waves at all (the observer: submerged, the boat is not affected by the
//! waves); the water over a shallow dived boat is still sampled for its periscopes and tower
//! (sensors). The points are
//! sampled at 4 Hz ([`SAMPLE_TICKS`]) for the time of the next sample (the three stations
//! in one SIMD pass, `SurfaceAt::height_slope4`) and interpolated linearly between samples;
//! the response integrates every tick. Hulls farther from the player are sampled less often
//! ([`RATES`]); hulls out of the player's sight ([`DETAIL_RANGE`], the visibility at the
//! player) and dived boats are not sampled for motion: their motion dies out with the
//! hull's own damping. Plain `f64` in unit order,
//! sea queries bit-reproducible: deterministic.
//!
//! The resulting pose is an offset on top of the unit's calm-water pose in `Body`: other
//! systems keep reading the calm pose (depth, surfaced, hit boxes); the snapshot adds the
//! offset ([`super::PhysicsState::waves`]).

mod save;

use std::f64::consts::{PI, TAU};

use glam::{DVec2, DVec3, Vec2};
use opensh_ocean::SurfaceAt;

use super::model::G;
use super::params::ShipParams;
use crate::sea::Sea;
use crate::state::Body;
use crate::time::{DT, Tick};

/// Ticks between two samples of the sea at a hull (4 Hz).
pub const SAMPLE_TICKS: u64 = 5;
/// Units farther than this from the player's boat (m) are not sampled (their pose is
/// cosmetic and too far to see; multi-rate). Every unit is sampled when there is
/// no player.
pub const DETAIL_RANGE: f64 = 15_000.0;
/// The sample rates by distance from the player's boat: (from this distance (m), ticks
/// between two samples). Near hulls are sampled at 4 Hz, farther ones every second and
/// every 1.5 s: at a distance the rolling and pitching are seen only coarsely, and the hull's own
/// response smooths the slower samples (each a multiple of [`SAMPLE_TICKS`]). *Guess*
/// (multi-rate). The player's boat, and every hull when there is no player, is sampled
/// at the first rate.
pub const RATES: [(f64, u64); 3] = [(0.0, SAMPLE_TICKS), (1_500.0, 20), (6_000.0, 30)];
/// Hulls are out of the player's sight beyond the sea-level visibility at the player's boat
/// times this (not sampled; at most [`DETAIL_RANGE`]). *Guess*: a margin so the motion has
/// settled in before the hull comes out of the haze.
pub const SIGHT_MARGIN: f64 = 1.25;

/// The place in [`RATES`] of a hull `distance` (m) from the player's boat.
pub fn rate_at(distance: f64) -> usize {
    RATES.iter().rposition(|r| distance >= r.0).unwrap_or(0)
}
/// Fixed-point steps that find the reference points under the hull's stations on the
/// displaced (drawn) surface from the stations themselves (a cold start). Two leave a few
/// centimetres in a storm.
pub const DRAWN_ITERATIONS: usize = 2;
/// The steps from the displacement found at the same stations one sample before (a warm
/// start, `WaveRow::warm_start`): one lands closer to the drawn height than two cold
/// ones (`opensh-ocean`, `warm_one_step_beats_cold_two_steps_along_a_track`).
pub const WARM_ITERATIONS: usize = 1;
/// A hull is not sampled once the attenuated significant wave height at its depth falls
/// below this (m).
pub const MIN_MOTION: f64 = 0.01;
/// Bow and stern stations at ± this share of the length from midship.
pub const STATION: f64 = 0.4;
/// The depth fade's factor: the waves a hull meets at depth `d` are the surface's ×
/// `1 / (1 + 1.85·(a·d)²)`, `a` the data's `Waves attenuation` ([`depth_fade`]).
/// *Reference.*
pub const DEPTH_FADE: f64 = 1.85;

/// Share of the surface's waves a hull whose reference point lies `depth` m down meets,
/// with the data's `Waves attenuation` `attenuation` (`Sim.cfg [Mech]`; stock and GWX
/// 0.03, OAE 0.06): `1 / (1 + DEPTH_FADE·(attenuation·depth)²)`, 1 at the surface and
/// above (*reference*). It falls off more gently than an exponential near the surface.
pub fn depth_fade(attenuation: f64, depth: f64) -> f64 {
    let x = attenuation.max(0.0) * depth.max(0.0);
    1.0 / (1.0 + DEPTH_FADE * x * x)
}

/// Sea water density (kg/m³).
pub const RHO: f64 = 1025.0;
/// Added mass in heave as a share of the mass. *Guess* (strip theory gives 0.5–1.2 for
/// ship sections).
pub const HEAVE_ADDED_MASS: f64 = 1.0;
/// Added pitch inertia as a share of the hull's own. *Guess.*
pub const PITCH_ADDED_INERTIA: f64 = 1.0;
/// Pitch radius of gyration as a share of the length. *Guess* (typical 0.24–0.26).
pub const PITCH_GYRADIUS: f64 = 0.25;
/// Roll radius of gyration, added inertia included, as a share of the beam. *Guess*
/// (typical 0.35–0.45; gives the common rule `T = 0.8·B/√GM`).
pub const ROLL_GYRADIUS: f64 = 0.4;
/// Damping ratios (share of critical) of heave, pitch and roll. *Guess* (wave radiation
/// damps heave and pitch strongly; roll is lightly damped).
pub const DAMPING: [f64; 3] = [0.25, 0.25, 0.08];
/// Growth of the roll damping ratio with the roll amplitude (per radian): the damping
/// ratio is [`DAMPING`]'s plus this × the amplitude of the oscillation now,
/// `√(φ² + (φ̇/ω)²)`. Eddies at the bilges and the casing damp large rolls much more than
/// small ones (the quadratic roll damping of naval architecture, as an equivalent linear
/// ratio). *Guess*: 20° of roll is damped about three times as much as a small roll.
pub const ROLL_DAMPING_GROWTH: f64 = 0.5;
/// Smallest metacentric height as a share of the beam (guards odd data). *Guess.*
pub const MIN_GM_RATIO: f64 = 0.02;
/// Shortest natural period (s); keeps the response stable at the tick step.
pub const MIN_PERIOD: f64 = 1.5;
/// Largest wave pitch and roll (rad).
pub const MAX_ANGLE: [f64; 2] = [20.0 * PI / 180.0, 40.0 * PI / 180.0];
/// Damping ratios of heave, pitch and roll of a dived boat: the motion left from the
/// surface dies out without overshoot. *Guess*: with no waterplane there is no wave-making
/// to damp it, but the hull's viscous drag, the planes and the depth keeping hold it.
pub const SUBMERGED_DAMPING: [f64; 3] = [0.7, 0.7, 0.5];
/// Height of a boat's deck above the surfaced waterline (m): below this reference depth
/// most of the waterplane is under. *Historical*: Type VIIC about 1.3 m
/// (`documentation/simulation/physics-review-submarine.md` item 1).
pub const DECK_HEIGHT: f64 = 1.3;
/// Share of the surfaced waterplane the tower keeps once the deck is under. *Guess*
/// (a VIIC's tower is about 3 × 8 m against a waterplane of some 250 m²).
pub const TOWER_WATERPLANE: f64 = 0.1;

/// How far above the calm water a dived boat's highest mast may reach at its periscope
/// depth (m): the water over a boat is sampled for its sensors down to that much below
/// periscope depth, plus the significant wave height ([`sensing_depth`]). *Guess*, with
/// margin: the stock VIIC's raised periscope head stands about 2.8 m above calm water at
/// periscope depth (`documentation/simulation/sensors.md`).
pub const SENSE_REACH: f64 = 6.0;

/// Deepest reference-point depth (m) at which a dived boat's periscopes, snorkel or tower
/// can meet the waves of a sea of significant height `hs` (m): the water over it is
/// sampled for its sensors down to here.
pub fn sensing_depth(p: &super::SubmarineParams, hs: f64) -> f64 {
    (p.depths.periscope - p.depths.keel).max(p.tower_height()) + SENSE_REACH + hs.max(0.0)
}

/// Share of a boat's surfaced waterplane still out of the water at reference-point depth
/// `depth` (m): 1 surfaced (to `surfaced`, the surfaced tolerance), falling linearly to
/// [`TOWER_WATERPLANE`] as the deck goes under ([`DECK_HEIGHT`]), then to 0 as the tower
/// top (`tower` above the reference point) goes under.
pub fn waterplane_share(depth: f64, surfaced: f64, tower: f64) -> f64 {
    let deck = DECK_HEIGHT.max(surfaced + 0.1);
    let tower = tower.max(deck + 0.1);
    if depth <= surfaced {
        1.0
    } else if depth <= deck {
        1.0 - (1.0 - TOWER_WATERPLANE) * (depth - surfaced) / (deck - surfaced)
    } else if depth < tower {
        TOWER_WATERPLANE * (tower - depth) / (tower - deck)
    } else {
        0.0
    }
}

/// A hull's wave response: natural periods of heave, pitch and roll.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullResponse {
    /// Waterline length used for the stations (m).
    pub length: f64,
    /// Beam (m).
    pub beam: f64,
    /// Natural periods (s): heave, pitch, roll.
    pub periods: [f64; 3],
    /// Metacentric height (m): from the data's centre of gravity, clamped to the type's
    /// band ([`gm_band`]).
    pub gm: f64,
    /// Height of the centre of gravity above the keel (m), consistent with `gm`.
    pub kg: f64,
}

/// The band of a ship type's metacentric height as shares of the beam (*history /
/// naval architecture*, `documentation/simulation/physics-review-ships.md` "Heel, roll and loading": laden
/// merchants 0.03–0.07 B, escorts and destroyers 0.06–0.10 B, cruisers, carriers and
/// battleships 0.05–0.09 B), and the share of the cfg beam that is the waterline beam
/// (battleships' bulges: 0.9, *guess*). `None` for submarines and props (no clamp).
pub fn gm_band(unit_type: i32, submarine: bool) -> Option<(f64, f64, f64)> {
    if submarine {
        return None;
    }
    match unit_type {
        0..=5 | 12 => Some((0.06, 0.10, 1.0)),
        6 | 7 => Some((0.05, 0.09, 1.0)),
        8..=11 => Some((0.05, 0.09, 0.9)),
        _ => Some((0.03, 0.07, 1.0)),
    }
}

impl HullResponse {
    /// From the class: cfg `Length`, `Width`, `Draft`, the mass (`obj_Hydro.mass` or the
    /// surfaced displacement) and `obj_Hydro.gc_height`, read as the height of the centre of
    /// gravity above the keel (Likely: stock submarines hold half their draught, merchants
    /// about their draught). Form coefficients from the block coefficient `C_b = m/(ρLBT)`:
    /// waterplane `C_wp = (1 + 2C_b)/3`, centre of buoyancy `KB = T(5/6 − C_b/(3C_wp))`
    /// (Morrish), waterplane inertias `C_wp²·LB³/12` and `C_wp²·BL³/12` (public
    /// ship-theory approximations). `submarine` picks the fallback centre of gravity when
    /// the data has none (half the draught; ships: the draught).
    pub fn for_ship(p: &ShipParams, submarine: bool) -> Self {
        let band = gm_band(p.unit_type, submarine);
        let l = p.hull.length.max(5.0);
        let b = p.hull.beam.max(1.0) * band.map_or(1.0, |(.., w)| w);
        let t = p.hull.draught.max(0.3);
        let box_mass = RHO * l * b * t;
        let m = if p.mass > 0.0 {
            p.mass
        } else {
            0.55 * box_mass
        };
        let cb = (m / box_mass).clamp(0.35, 0.9);
        let cwp = (1.0 + 2.0 * cb) / 3.0;
        let area = cwp * l * b;
        let heave = TAU * ((1.0 + HEAVE_ADDED_MASS) * m / (RHO * G * area)).sqrt();
        let long_inertia = cwp * cwp * b * l * l * l / 12.0;
        let gyr = PITCH_GYRADIUS * l;
        let pitch =
            TAU * ((1.0 + PITCH_ADDED_INERTIA) * m * gyr * gyr / (RHO * G * long_inertia)).sqrt();
        let kb = t * (5.0 / 6.0 - cb / (3.0 * cwp));
        let bm = cwp * cwp * b * b / (12.0 * cb * t);
        let kg = if p.gc_height > 0.0 {
            p.gc_height
        } else if submarine {
            0.5 * t
        } else {
            t
        };
        let gm = match band {
            Some((lo, hi, _)) => (kb + bm - kg).clamp(lo * b, hi * b),
            None => (kb + bm - kg).max(MIN_GM_RATIO * b),
        };
        let roll = TAU * ROLL_GYRADIUS * b / (G * gm).sqrt();
        Self {
            length: l,
            beam: b,
            periods: [heave, pitch, roll].map(|p| p.max(MIN_PERIOD)),
            gm,
            kg: kb + bm - gm,
        }
    }
}

/// The wave offset on a unit's calm-water pose.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WavePose {
    /// Heave (m, up).
    pub heave: f64,
    /// Pitch (rad, bow up).
    pub pitch: f64,
    /// Roll (rad, starboard down).
    pub roll: f64,
}

/// A unit's waves this tick: its motion and the water around it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WaveView {
    /// The sea is being sampled at this hull.
    pub active: bool,
    /// The wave offset on the calm-water pose.
    pub pose: WavePose,
    /// The drawn surface's height above mean sea level at midship (m; 0 when not sampled):
    /// the water the periscopes, snorkel and tower meet.
    pub surface: f64,
    /// The water the hull meets at midship (m; 0 when not sampled): the drawn height ×
    /// `Waves amplitude` ([`Ride::amplitude`]). Her sections and screws are judged against
    /// it.
    pub hull_surface: f64,
    /// Bow-up slope angle of the water the hull meets along her (rad; 0 when not sampled):
    /// the drawn slope × `Waves amplitude`.
    pub slope: f64,
}

/// What the three hull stations give.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Excitation {
    /// The water the hull meets (the drawn sea × `Waves amplitude`): mean height (m),
    /// bow-up slope angle and starboard-down slope angle (rad).
    surface_motion: [f64; 3],
    /// Midship height of the drawn surface (m).
    surface: f64,
    /// Midship height of the water the hull meets (m).
    hull_surface: f64,
}

impl Excitation {
    fn lerp(self, other: Self, k: f64) -> Self {
        let f = |a: f64, b: f64| a + (b - a) * k;
        let g = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|i| f(a[i], b[i]));
        Self {
            surface_motion: g(self.surface_motion, other.surface_motion),
            surface: f(self.surface, other.surface),
            hull_surface: f(self.hull_surface, other.hull_surface),
        }
    }
}

/// How a hull rides the waves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ride {
    /// Gain on the surface excitation: the depth factor × the waterplane share (1 afloat,
    /// 0 dived or not sampled).
    pub gain: f64,
    /// Share of the surfaced waterplane out of the water (1 surfaced, 0 dived).
    pub waterplane: f64,
    /// Sample the water over the hull even without motion (a shallow dived boat: its
    /// periscopes and tower).
    pub sense: bool,
    /// Sample the detailed sea at the drawn points (the player's boat, or every hull when
    /// there is no player).
    pub fine: bool,
    /// The field's height scale where the hull is (`weather::local_sea`; 1: the field as
    /// it is): heights and slopes are scaled by it, as the renderer draws them.
    pub scale: f64,
    /// The data's `Waves amplitude` (`Sim.cfg [Mech]`; stock and GWX 0.5, OAE 0.7; *data*):
    /// the share of the drawn sea's heights and slopes the hull meets, her motion, her
    /// sections and her screws alike. The drawn sea and the water over her masts stay
    /// whole.
    pub amplitude: f64,
    /// The sample rate: the place in [`RATES`] (0 for a `fine` ride).
    pub rate: usize,
}

impl Ride {
    /// A floating hull: the surface excitation with `gain`, meeting `amplitude` of the
    /// drawn sea ([`Ride::amplitude`]).
    pub fn surface(gain: f64, amplitude: f64) -> Self {
        Self {
            gain,
            waterplane: 1.0,
            sense: false,
            fine: false,
            scale: 1.0,
            amplitude,
            rate: 0,
        }
    }

    /// Ticks between two samples.
    pub fn every(&self) -> u64 {
        RATES[self.rate.min(RATES.len() - 1)].1
    }

    /// Not sampled: the motion dies out with this ride's damping.
    pub fn idle(self) -> Self {
        Self {
            gain: 0.0,
            sense: false,
            ..self
        }
    }

    fn sampled(&self) -> bool {
        self.gain > 0.0 || self.sense
    }

    fn damping(&self, i: usize) -> f64 {
        if self.waterplane >= 1.0 {
            DAMPING[i]
        } else {
            SUBMERGED_DAMPING[i] + (DAMPING[i] - SUBMERGED_DAMPING[i]) * self.waterplane
        }
    }
}

/// Per-unit wave state.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct WaveRow {
    /// `None` for torpedoes.
    #[serde(skip)]
    pub response: Option<HullResponse>,
    /// Last sample tick while sampled.
    sampled: Option<Tick>,
    prev: Excitation,
    next: Excitation,
    /// Response states (value, rate): heave, pitch, roll.
    motion: [(f64, f64); 3],
    /// The drawn midship surface (m), as [`WaveView::surface`].
    surface: f64,
    /// The water the hull meets at midship (m), as [`WaveView::hull_surface`].
    hull_surface: f64,
    /// Bow-up slope of the water the hull meets (rad), as [`WaveView::slope`].
    slope: f64,
    /// The displacement of the detailed sea found at the three stations by the last
    /// sample, when it was one of the detailed sea: the next sample's warm start.
    drawn: Option<[(f32, f32); 3]>,
    /// Ticks from the last sample to the next ([`Ride::every`] when it was taken; 0 reads
    /// as [`SAMPLE_TICKS`]).
    every: u64,
}
impl WaveRow {
    /// A row with `response` and no running state (no sample yet).
    pub(crate) fn of(response: Option<HullResponse>) -> Self {
        Self {
            response,
            ..Self::default()
        }
    }
}

/// How a unit is treated this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    /// Riding as given (not sampled with no gain and nothing to sense: the motion dies
    /// out).
    Ride(Ride),
    /// Damage owns the pose (sinking, flooding ship): no wave offset.
    Off,
}

impl WaveRow {
    /// Ticks from the last sample to the next.
    fn interval(&self) -> u64 {
        if self.every == 0 {
            SAMPLE_TICKS
        } else {
            self.every
        }
    }

    pub fn view(&self) -> WaveView {
        let [h, p, r] = self.motion;
        WaveView {
            active: self.sampled.is_some(),
            pose: WavePose {
                heave: h.0,
                pitch: p.0.clamp(-MAX_ANGLE[0], MAX_ANGLE[0]),
                roll: r.0.clamp(-MAX_ANGLE[1], MAX_ANGLE[1]),
            },
            surface: self.surface,
            hull_surface: self.hull_surface,
            slope: self.slope,
        }
    }

    /// The surface this tick's [`WaveRow::step`] samples (`Some(fine)`: the detailed one
    /// when `fine`, the cheap one otherwise), or `None` when it takes no sample: not riding,
    /// nothing to sample, or between two samples ([`Ride::every`], staggered by `id`).
    pub(crate) fn sample_due(&self, id: u32, tick: Tick, mode: Mode) -> Option<bool> {
        let Mode::Ride(ride) = mode else {
            return None;
        };
        if self.response.is_none() || !ride.sampled() {
            return None;
        }
        let due = match self.sampled {
            None => true,
            // The slower rates' samples fall on every [`SAMPLE_TICKS`]th tick only, so
            // their surfaces are evaluated on those ticks alone (`SeaClock`).
            Some(_) if ride.rate > 0 => {
                (tick.0 + u64::from(id) * SAMPLE_TICKS).is_multiple_of(ride.every())
            }
            Some(_) => (tick.0 + u64::from(id)).is_multiple_of(SAMPLE_TICKS),
        };
        due.then_some(ride.fine)
    }

    /// The warm start of the detailed sample due at `tick`: the displacement the last
    /// sample found, if it was of the detailed sea and on schedule (one interval before);
    /// `None` for a cold start ([`DRAWN_ITERATIONS`]).
    pub(crate) fn warm_start(&self, tick: Tick) -> Option<[Vec2; 3]> {
        let last = self.sampled?;
        if last.0 + self.interval() != tick.0 {
            return None;
        }
        self.drawn.map(|d| d.map(|(x, z)| Vec2::new(x, z)))
    }

    /// Keeps the displacement of the sample just taken (`None` after a sample of the cheap
    /// sea) for the next warm start.
    pub(crate) fn set_drawn(&mut self, drawn: Option<[Vec2; 3]>) {
        self.drawn = drawn.map(|d| d.map(|v| (v.x, v.y)));
    }

    /// Where the hull `body` is sampled for [`WaveRow::step`] when
    /// [`WaveRow::sample_due`] asks for a sample ([`sample_stations`] takes it).
    pub(crate) fn stations(&self, body: &Body, mode: Mode) -> Option<Stations> {
        let (Some(hull), Mode::Ride(ride)) = (self.response, mode) else {
            return None;
        };
        Some(Stations::of(
            &hull,
            body,
            ride.every() as f64 * DT,
            ride.scale,
            ride.amplitude,
        ))
    }

    /// One tick; `sample`: the new sample of the sea when [`WaveRow::sample_due`] asked for
    /// one and the sea has a surface ([`Stations::excitation`]).
    pub(crate) fn step(&mut self, tick: Tick, mode: Mode, sample: Option<Excitation>) {
        let Some(hull) = self.response else {
            return;
        };
        let ride = match mode {
            Mode::Off => {
                *self = Self {
                    response: self.response,
                    ..Self::default()
                };
                return;
            }
            Mode::Ride(r) => r,
        };
        let input = if ride.sampled() {
            if let Some(e) = sample {
                self.prev = if self.sampled.is_some() { self.next } else { e };
                self.next = e;
                self.sampled = Some(tick);
                self.every = ride.every();
            }
            match self.sampled {
                Some(s) => {
                    let k = ((tick.0 - s.0) as f64 / self.interval() as f64).min(1.0);
                    self.prev.lerp(self.next, k)
                }
                None => Excitation::default(),
            }
        } else {
            self.sampled = None;
            Excitation::default()
        };
        self.surface = input.surface;
        self.hull_surface = input.hull_surface;
        self.slope = input.surface_motion[1];
        let u = input.surface_motion.map(|x| x * ride.gain);
        let mut still = true;
        for (i, (x, v)) in self.motion.iter_mut().enumerate() {
            let w = TAU / hull.periods[i];
            let zeta = if i == 2 {
                ride.damping(i) + ROLL_DAMPING_GROWTH * x.hypot(*v / w)
            } else {
                ride.damping(i)
            };
            let a = w * w * (u[i] - *x) - 2.0 * zeta * w * *v;
            *v += a * DT;
            *x += *v * DT;
            still &= x.abs() < 1.0e-6 && v.abs() < 1.0e-6 && u[i] == 0.0;
        }
        if still {
            self.motion = [(0.0, 0.0); 3];
        }
    }
}

/// The sea surfaces at the time of this tick's samples (once per tick for all units).
pub(crate) struct SeaClock<'a> {
    /// The cheap surface at each rate's sample time, where asked for and the sea has one.
    coarse: [Option<SurfaceAt<'a>>; RATES.len()],
    /// The detailed surface (sampled at the first rate).
    fine: Option<SurfaceAt<'a>>,
}

impl<'a> SeaClock<'a> {
    /// Samples taken at `tick` are for the body after the tick's step plus one sample
    /// interval: time `(tick + 1 + every) · DT` (the snapshot after a step carries the next
    /// tick, whose time the renderer draws). Evaluates the cheap surface for each rate in
    /// `coarse`, the detailed one if `fine`.
    pub fn new(sea: &'a Sea, tick: Tick, coarse: [bool; RATES.len()], fine: bool) -> Self {
        let time = |every: u64| Tick(tick.0 + 1 + every).seconds();
        Self {
            coarse: std::array::from_fn(|r| {
                coarse[r]
                    .then(|| sea.surface_at(time(RATES[r].1)))
                    .flatten()
            }),
            fine: fine.then(|| sea.detail_at(time(SAMPLE_TICKS))).flatten(),
        }
    }

    /// The detailed surface if `fine`, else the cheap one of rate `rate` (`None` if not
    /// asked for or the sea has none).
    pub fn get(&self, fine: bool, rate: usize) -> Option<&SurfaceAt<'a>> {
        if fine {
            self.fine.as_ref()
        } else {
            self.coarse[rate].as_ref()
        }
    }
}

/// A hull's three stations for a sample of the sea: aft, midship and fore along its
/// course, at its position `ahead` seconds on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stations {
    /// Aft, midship and fore (mission frame, horizontal).
    points: [DVec2; 3],
    /// Starboard unit vector.
    stbd: DVec2,
    /// Distance of the bow and stern stations from midship (m).
    half_station: f64,
    /// The field's wave-length levels at the hull for its height scale (`Ride::scale`,
    /// `opensh_core::sea_scale::length_levels`: the far sea's own wave lengths, as the
    /// renderer draws them).
    levels: [(f64, f64); 2],
    /// The level these stations sample (0, or 1 for [`Stations::second`]).
    level: usize,
    /// The share of the drawn heights and slopes the hull meets ([`Ride::amplitude`]).
    amplitude: f64,
}

impl Stations {
    fn of(hull: &HullResponse, body: &Body, ahead: f64, scale: f64, amplitude: f64) -> Self {
        let heading = body.heading + body.turn_rate * ahead;
        let centre = body.position + body.forward() * (body.speed * ahead);
        let fwd = DVec2::new(heading.sin(), -heading.cos());
        let stbd = DVec2::new(heading.cos(), heading.sin());
        let half_station = STATION * hull.length;
        let c = DVec2::new(centre.x, centre.z);
        Self {
            points: [-1.0, 0.0, 1.0].map(|s| c + fwd * (s * half_station)),
            stbd,
            half_station,
            levels: opensh_core::sea_scale::length_levels(scale),
            level: 0,
            amplitude,
        }
    }

    /// The stations' points in the field at their level (world / the level's length).
    fn field_points(&self) -> [DVec2; 3] {
        let length = self.levels[self.level].0;
        self.points.map(|p| p / length)
    }

    /// The same stations at the second wave-length level, where the hull is in a
    /// cross-fade between two (`None` where one level is drawn alone).
    pub(crate) fn second(&self) -> Option<Self> {
        (self.level == 0 && self.levels[1].1 > 0.0).then_some(Self { level: 1, ..*self })
    }

    /// The excitation from the surface's height and slope at the three stations: the
    /// samples of the first level and, in a cross-fade, of the second ([`Stations::second`]).
    /// The hull's motion is driven by the drawn heights and slopes × [`Ride::amplitude`];
    /// the drawn midship height is kept whole for the sensors.
    pub(crate) fn excitation(
        &self,
        samples: [(f32, Vec2); 3],
        second: Option<[(f32, Vec2); 3]>,
    ) -> Excitation {
        let level = |k: usize, samples: [(f32, Vec2); 3]| {
            let (length, amplitude) = self.levels[k];
            samples.map(|(height, slope)| {
                let slope = DVec2::new(f64::from(slope.x), f64::from(slope.y));
                (f64::from(height) * amplitude, slope * (amplitude / length))
            })
        };
        let mut sum = level(0, samples);
        if let Some(second) = second {
            for (s, t) in sum.iter_mut().zip(level(1, second)) {
                s.0 += t.0;
                s.1 += t.1;
            }
        }
        let drawn = sum[1].0;
        let a = self.amplitude;
        let [aft, mid, fore] = sum.map(|(height, slope)| (a * height, -a * slope.dot(self.stbd)));
        Excitation {
            surface_motion: [
                (aft.0 + 2.0 * mid.0 + fore.0) / 4.0,
                ((fore.0 - aft.0) / (2.0 * self.half_station)).atan(),
                ((aft.1 + mid.1 + fore.1) / 3.0).atan(),
            ],
            surface: drawn,
            hull_surface: mid.0,
        }
    }
}

/// How a hull's stations are sampled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pass {
    /// The cheap sea at the reference points.
    Coarse,
    /// The detailed sea at the drawn points, from the stations ([`DRAWN_ITERATIONS`]).
    Cold,
    /// The detailed sea at the drawn points, from the last sample's displacement
    /// ([`WARM_ITERATIONS`], [`WaveRow::warm_start`]).
    Warm,
}

impl Pass {
    pub(crate) fn fine(self) -> bool {
        self != Self::Coarse
    }

    fn iterations(self) -> usize {
        match self {
            Self::Coarse => 0,
            Self::Cold => DRAWN_ITERATIONS,
            Self::Warm => WARM_ITERATIONS,
        }
    }
}

/// The surface's height and downward slope at every station of `hulls`, three per hull in
/// order, into `out`, and the displacement of the last step at each into `drawn` (zero
/// for the cheap sea): from `at`, the detailed surface at the drawn (displaced) points
/// for a fine `pass`, else the cheap one at the reference points. Each hull comes with its
/// warm start (zero for a cold one). The stations of several hulls go through the
/// components together, eight to a pass (`SurfaceAt::height_slope4xg_drawn_from`); each
/// lane is to the bit what a sample of that hull alone gives.
pub(crate) fn sample_stations(
    at: &SurfaceAt<'_>,
    pass: Pass,
    hulls: impl Iterator<Item = (Stations, [Vec2; 3])>,
    points: &mut Vec<(DVec2, Vec2)>,
    out: &mut Vec<(f32, Vec2)>,
    drawn: &mut Vec<Vec2>,
) {
    let iterations = pass.iterations();
    points.clear();
    points.extend(hulls.flat_map(|(h, start)| {
        let p = h.field_points();
        [0, 1, 2].map(|k| (p[k], start[k]))
    }));
    out.clear();
    drawn.clear();
    for chunk in points.chunks(8) {
        let lane = |k: usize| chunk[k.min(chunk.len() - 1)];
        let group = |g: usize| [0, 1, 2, 3].map(|k| lane(4 * g + k).0);
        let start = |g: usize| [0, 1, 2, 3].map(|k| lane(4 * g + k).1);
        if chunk.len() <= 4 {
            let ([a], [d]) = at.height_slope4xg_drawn_from([group(0)], [start(0)], iterations);
            out.extend(a.into_iter().take(chunk.len()));
            drawn.extend(d.into_iter().take(chunk.len()));
        } else {
            let ([a, b], [da, db]) = at.height_slope4xg_drawn_from(
                [group(0), group(1)],
                [start(0), start(1)],
                iterations,
            );
            out.extend(a.into_iter().chain(b).take(chunk.len()));
            drawn.extend(da.into_iter().chain(db).take(chunk.len()));
        }
    }
}

/// Distance in the horizontal plane.
pub(crate) fn horizontal_distance(a: DVec3, b: DVec3) -> f64 {
    opensh_core::angle::horizontal(a - b)
}

#[cfg(test)]
mod level_tests {
    use super::*;

    fn stations(scale: f64) -> Stations {
        Stations {
            points: [DVec2::new(-40.0, 0.0), DVec2::ZERO, DVec2::new(40.0, 0.0)],
            stbd: DVec2::Y,
            half_station: 40.0,
            levels: opensh_core::sea_scale::length_levels(scale),
            level: 0,
            amplitude: 1.0,
        }
    }

    #[test]
    fn a_hull_rides_the_far_sea_at_its_own_wave_lengths() {
        let flat = [(1.0f32, Vec2::new(0.0, 0.5)); 3];
        // The field as it is: one level, the samples unchanged.
        let here = stations(1.0);
        assert!(here.second().is_none());
        assert_eq!(here.field_points()[2], DVec2::new(40.0, 0.0));
        let e = here.excitation(flat, None);
        assert_eq!(e.surface, 1.0);
        // Between two levels: both sampled, at their own lengths, the slopes shortened.
        let far = stations(2f64.powf(1.125));
        let second = far.second().expect("a cross-fade");
        assert!(second.field_points()[2].x < far.field_points()[2].x);
        let e = far.excitation(flat, Some(flat));
        let [(l0, a0), (l1, a1)] = far.levels;
        assert!((e.surface - (a0 + a1)).abs() < 1e-12);
        let roll = (-(0.5 * (a0 / l0 + a1 / l1))).atan();
        assert!((e.surface_motion[2] - roll).abs() < 1e-9);
    }
}

#[cfg(test)]
mod amplitude_tests {
    use super::*;

    /// Three stations 40 m apart along a hull heading along +x, starboard +z, meeting
    /// `amplitude` of the drawn sea.
    fn stations(amplitude: f64) -> Stations {
        Stations {
            points: [DVec2::new(-40.0, 0.0), DVec2::ZERO, DVec2::new(40.0, 0.0)],
            stbd: DVec2::Y,
            half_station: 40.0,
            levels: opensh_core::sea_scale::length_levels(1.0),
            level: 0,
            amplitude,
        }
    }

    /// A regular sea along the hull at time `t` (s): 1.5 m high, 110 m long, 8 s period;
    /// the height and its slope at each station.
    fn sea(st: &Stations, t: f64) -> [(f32, Vec2); 3] {
        let (h, k, w) = (1.5, TAU / 110.0, TAU / 8.0);
        st.points.map(|p| {
            let phase = k * p.x - w * t;
            (
                (h * phase.cos()) as f32,
                Vec2::new((-h * k * phase.sin()) as f32, 0.0),
            )
        })
    }

    /// Heave and pitch RMS of a hull riding `sea` with `amplitude` for 120 s after 60 s,
    /// and her last view.
    fn ride(amplitude: f64) -> ([f64; 2], WaveView) {
        let hull = HullResponse {
            length: 100.0,
            beam: 6.2,
            periods: [5.2, 5.7, 4.4],
            gm: 0.9,
            kg: 2.4,
        };
        let mut row = WaveRow::of(Some(hull));
        let st = stations(amplitude);
        let mode = Mode::Ride(Ride::surface(1.0, amplitude));
        let (warm, n) = (1200, 2400);
        let mut sum = [0.0; 2];
        for k in 0..warm + n {
            let tick = Tick(k);
            let sample = row
                .sample_due(0, tick, mode)
                .map(|_| st.excitation(sea(&st, (k + 1 + SAMPLE_TICKS) as f64 * DT), None));
            row.step(tick, mode, sample);
            if k >= warm {
                let p = row.view().pose;
                sum[0] += p.heave * p.heave;
                sum[1] += p.pitch * p.pitch;
            }
        }
        (sum.map(|s| (s / n as f64).sqrt()), row.view())
    }

    #[test]
    fn a_hull_in_a_sea_of_half_amplitude_heaves_half_as_much() {
        let (full, whole) = ride(1.0);
        let (half, halved) = ride(0.5);
        assert!(full[0] > 0.2, "{full:?}");
        // Heave is linear in the water's height: exactly half.
        assert!((half[0] / full[0] - 0.5).abs() < 1e-9, "{half:?} {full:?}");
        // Pitch through the slope's angle: very nearly half.
        assert!((half[1] / full[1] - 0.5).abs() < 0.01, "{half:?} {full:?}");
        // The drawn sea stays whole for the sensors; the hull's water is halved.
        assert_eq!(halved.surface, whole.surface);
        assert!((halved.hull_surface - 0.5 * whole.hull_surface).abs() < 1e-12);
        assert!((whole.hull_surface - whole.surface).abs() < 1e-12);
        assert!((halved.slope.tan() - 0.5 * whole.slope.tan()).abs() < 1e-3);
        // No amplitude, no motion.
        assert_eq!(ride(0.0).0, [0.0; 2]);
    }

    #[test]
    fn the_waves_fade_with_depth_more_gently_than_an_exponential() {
        assert_eq!(depth_fade(0.03, 0.0), 1.0);
        assert_eq!(depth_fade(0.03, -4.0), 1.0);
        assert_eq!(depth_fade(0.0, 50.0), 1.0);
        let at = |a: f64, d: f64| 1.0 / (1.0 + 1.85 * (a * d) * (a * d));
        for (a, d) in [(0.03, 5.0), (0.03, 12.0), (0.06, 12.0), (0.03, 100.0)] {
            assert!((depth_fade(a, d) - at(a, d)).abs() < 1e-15, "{a} {d}");
            assert!(depth_fade(a, d) > (-a * d).exp(), "{a} {d}");
        }
        // Stock's attenuation at 12 m keeps about four fifths, OAE's about a half.
        assert!((depth_fade(0.03, 12.0) - 0.8066).abs() < 1e-3);
        assert!((depth_fade(0.06, 12.0) - 0.5105).abs() < 1e-3);
        assert!(depth_fade(0.06, 12.0) < depth_fade(0.03, 12.0));
    }
}
