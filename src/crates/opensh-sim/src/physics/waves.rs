//! Wave motion of hulls: heave, pitch and roll from the sea surface (model, values and
//! sources in `documentation/simulation.md`, "Sea").
//!
//! Per unit: the surface height at six hull points (bow, midship and stern stations at
//! ±0.4 L and 0, each on the port and starboard waterline) gives three excitations: the
//! mean height (heave), the bow-minus-stern slope (pitch) and the port-minus-starboard
//! slope (roll). Each drives a second-order hull response (natural period from the class's
//! mass, dimensions and centre of gravity; damping ratio per motion), scaled by the data's
//! `Waves amplitude` and attenuated with depth by `Waves attenuation`. The points are
//! sampled at 4 Hz ([`SAMPLE_TICKS`]) for the time of the next sample (the three stations
//! in one SIMD pass, `SurfaceAt::height_slope4`) and interpolated linearly between samples; the response integrates every tick. Units far from the player
//! ([`DETAIL_RANGE`]) and boats too deep for visible motion ([`MIN_MOTION`]) are not
//! sampled: their motion dies out with the hull's own damping. Plain `f64` in unit order,
//! sea queries bit-reproducible (ADR 0015): deterministic.
//!
//! The resulting pose is an offset on top of the unit's calm-water pose in `Body`: other
//! systems keep reading the calm pose (depth, surfaced, hit boxes); the snapshot adds the
//! offset ([`super::PhysicsState::waves`]).

use std::cell::OnceCell;
use std::f64::consts::{PI, TAU};

use glam::{DVec2, DVec3};
use opensh_ocean::SurfaceAt;

use super::model::G;
use super::params::ShipParams;
use crate::sea::Sea;
use crate::state::Body;
use crate::time::{DT, Tick};

/// Ticks between two samples of the sea at a hull (4 Hz).
pub const SAMPLE_TICKS: u64 = 5;
/// Units farther than this from the player's boat (m) are not sampled (their pose is
/// cosmetic and too far to see; ADR 0010 multi-rate). Every unit is sampled when there is
/// no player.
pub const DETAIL_RANGE: f64 = 15_000.0;
/// A boat is not sampled once the attenuated, scaled significant wave height at its depth
/// falls below this (m).
pub const MIN_MOTION: f64 = 0.01;
/// Bow and stern stations at ± this share of the length from midship.
pub const STATION: f64 = 0.4;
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
/// Smallest metacentric height as a share of the beam (guards odd data). *Guess.*
pub const MIN_GM_RATIO: f64 = 0.02;
/// Shortest natural period (s); keeps the response stable at the tick step.
pub const MIN_PERIOD: f64 = 1.5;
/// Largest wave pitch and roll (rad).
pub const MAX_ANGLE: [f64; 2] = [20.0 * PI / 180.0, 40.0 * PI / 180.0];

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
/// naval architecture*, `physics-review-ships.md` "Heel, roll and loading": laden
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
    /// Surface height above mean sea level at midship (m; 0 when not sampled).
    pub surface: f64,
}

/// What six hull points give.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Excitation {
    /// Mean surface height (m).
    heave: f64,
    /// Bow-up slope angle (rad).
    pitch: f64,
    /// Starboard-down slope angle (rad).
    roll: f64,
    /// Midship surface height (m).
    surface: f64,
}

impl Excitation {
    fn lerp(self, other: Self, k: f64) -> Self {
        let f = |a: f64, b: f64| a + (b - a) * k;
        Self {
            heave: f(self.heave, other.heave),
            pitch: f(self.pitch, other.pitch),
            roll: f(self.roll, other.roll),
            surface: f(self.surface, other.surface),
        }
    }
}

/// Per-unit wave state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct WaveRow {
    /// `None` for torpedoes.
    pub response: Option<HullResponse>,
    /// Last sample tick while sampled.
    sampled: Option<Tick>,
    prev: Excitation,
    next: Excitation,
    /// Response states (value, rate): heave, pitch, roll.
    motion: [(f64, f64); 3],
    surface: f64,
}

/// How a unit is treated this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    /// Sampled, with the given input gain (amplitude × depth attenuation).
    Sampled(f64),
    /// Not sampled: the motion dies out.
    Free,
    /// Damage owns the pose (sinking, flooding ship): no wave offset.
    Off,
}

impl WaveRow {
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
        }
    }

    /// One tick; `sea` gives the surface at the time of the next sample.
    pub fn step(&mut self, id: u32, tick: Tick, body: &Body, mode: Mode, sea: &SeaClock<'_>) {
        let Some(hull) = self.response else {
            return;
        };
        let gain = match mode {
            Mode::Off => {
                *self = Self {
                    response: self.response,
                    ..Self::default()
                };
                return;
            }
            Mode::Free => {
                self.sampled = None;
                self.surface = 0.0;
                0.0
            }
            Mode::Sampled(g) => g,
        };
        let input = if gain > 0.0 {
            let due = match self.sampled {
                None => true,
                Some(_) => (tick.0 + u64::from(id)).is_multiple_of(SAMPLE_TICKS),
            };
            if due && let Some(at) = sea.get() {
                let ahead = SAMPLE_TICKS as f64 * DT;
                let e = excite(at, &hull, body, ahead);
                self.prev = if self.sampled.is_some() { self.next } else { e };
                self.next = e;
                self.sampled = Some(tick);
            }
            match self.sampled {
                Some(s) => {
                    let k = ((tick.0 - s.0) as f64 / SAMPLE_TICKS as f64).min(1.0);
                    self.prev.lerp(self.next, k)
                }
                None => Excitation::default(),
            }
        } else {
            self.sampled = None;
            Excitation::default()
        };
        self.surface = input.surface;
        let u = [input.heave, input.pitch, input.roll].map(|x| x * gain);
        let mut still = true;
        for (i, (x, v)) in self.motion.iter_mut().enumerate() {
            let w = TAU / hull.periods[i];
            let a = w * w * (u[i] - *x) - 2.0 * DAMPING[i] * w * *v;
            *v += a * DT;
            *x += *v * DT;
            still &= x.abs() < 1.0e-6 && v.abs() < 1.0e-6 && u[i] == 0.0;
        }
        if still {
            self.motion = [(0.0, 0.0); 3];
        }
    }
}

/// The sea surface at the time of this tick's samples, evaluated on first use (once per
/// tick for all units).
pub(crate) struct SeaClock<'a> {
    sea: &'a Sea,
    time: f64,
    cell: OnceCell<Option<SurfaceAt<'a>>>,
}

impl<'a> SeaClock<'a> {
    /// Samples taken at `tick` are for the body after the tick's step plus one sample
    /// interval: time `(tick + 1 + SAMPLE_TICKS) · DT` (the snapshot after a step carries
    /// the next tick, whose time the renderer draws).
    pub fn new(sea: &'a Sea, tick: Tick) -> Self {
        Self {
            sea,
            time: Tick(tick.0 + 1 + SAMPLE_TICKS).seconds(),
            cell: OnceCell::new(),
        }
    }

    fn get(&self) -> Option<&SurfaceAt<'a>> {
        self.cell
            .get_or_init(|| self.sea.surface_at(self.time))
            .as_ref()
    }
}

/// The excitation at the hull's six points, at its position `ahead` seconds on.
fn excite(at: &SurfaceAt<'_>, hull: &HullResponse, body: &Body, ahead: f64) -> Excitation {
    let heading = body.heading + body.turn_rate * ahead;
    let centre = body.position + body.forward() * (body.speed * ahead);
    let fwd = DVec2::new(heading.sin(), -heading.cos());
    let stbd = DVec2::new(heading.cos(), heading.sin());
    let half_station = STATION * hull.length;
    let c = DVec2::new(centre.x, centre.z);
    // Height and the surface's downward slope to starboard at [aft, mid, fore], the three
    // points in one pass over the components (bit-identical to three full samples).
    let [aft, mid, fore] = [-1.0, 0.0, 1.0].map(|s| c + fwd * (s * half_station));
    let [aft, mid, fore, _] = at
        .height_slope4([aft, mid, fore, mid])
        .map(|(height, slope)| {
            let slope = DVec2::new(f64::from(slope.x), f64::from(slope.y));
            (f64::from(height), -slope.dot(stbd))
        });
    Excitation {
        heave: (aft.0 + 2.0 * mid.0 + fore.0) / 4.0,
        pitch: ((fore.0 - aft.0) / (2.0 * half_station)).atan(),
        roll: ((aft.1 + mid.1 + fore.1) / 3.0).atan(),
        surface: mid.0,
    }
}

/// Distance in the horizontal plane.
pub(crate) fn horizontal_distance(a: DVec3, b: DVec3) -> f64 {
    let d = a - b;
    (d.x * d.x + d.z * d.z).sqrt()
}
