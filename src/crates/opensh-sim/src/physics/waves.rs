//! Wave motion of hulls: heave, pitch and roll from the sea surface (model, values and
//! sources in `documentation/simulation/sea.md`, "Sea").
//!
//! Per unit: the surface height and slope at three hull stations (bow, midship and stern
//! at ±0.4 L and 0) give three excitations: the mean height (heave), the bow-minus-stern
//! slope (pitch) and the mean slope across (roll). Each drives a second-order hull response
//! (natural period from the class's mass, dimensions and centre of gravity; damping ratio
//! per motion), scaled by the data's `Waves amplitude`. A floating hull follows the surface
//! through its waterplane; a dived boat has none and moves with the water's orbital motion
//! at its depth, each wave component decayed by `exp(−k·d)` (the data's
//! `Waves attenuation` as the smallest `k`), roll reduced and the response damped more;
//! awash, the two blend by the share of the waterplane still out of the water
//! (`Ride`, [`waterplane_share`]). The points are
//! sampled at 4 Hz ([`SAMPLE_TICKS`]) for the time of the next sample (the three stations
//! in one SIMD pass, `SurfaceAt::height_slope4`) and interpolated linearly between samples; the response integrates every tick. Units far from the player
//! ([`DETAIL_RANGE`]) and boats too deep for visible motion ([`MIN_MOTION`]) are not
//! sampled: their motion dies out with the hull's own damping. Plain `f64` in unit order,
//! sea queries bit-reproducible (ADR 0015): deterministic.
//!
//! The resulting pose is an offset on top of the unit's calm-water pose in `Body`: other
//! systems keep reading the calm pose (depth, surfaced, hit boxes); the snapshot adds the
//! offset ([`super::PhysicsState::waves`]).

mod save;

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
/// Damping ratios of heave, pitch and roll of a dived boat. *Guess*: with no waterplane
/// there is no wave-making to damp it, but the hull's viscous drag, the planes and the
/// depth keeping hold it (heavily damped, no resonance).
pub const SUBMERGED_DAMPING: [f64; 3] = [0.7, 0.7, 0.5];
/// Share of the orbital slope across the hull that rolls a dived boat. *Guess*: the
/// pressure on a round hull acts through its axis; only the tower and casing take a moment.
pub const SUBMERGED_ROLL_SHARE: f64 = 0.2;
/// Height of a boat's deck above the surfaced waterline (m): below this reference depth
/// most of the waterplane is under. *Historical*: Type VIIC about 1.3 m
/// (`documentation/simulation/physics-review-submarine.md` item 1).
pub const DECK_HEIGHT: f64 = 1.3;
/// Share of the surfaced waterplane the tower keeps once the deck is under. *Guess*
/// (a VIIC's tower is about 3 × 8 m against a waterplane of some 250 m²).
pub const TOWER_WATERPLANE: f64 = 0.1;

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
    /// Surface height above mean sea level at midship (m; 0 when not sampled).
    pub surface: f64,
}

/// What the three hull stations give.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Excitation {
    /// At the surface: mean height (m), bow-up slope angle and starboard-down slope angle
    /// (rad).
    surface_motion: [f64; 3],
    /// The same of the orbital motion at the hull's depth (zero while it is not needed).
    orbital_motion: [f64; 3],
    /// Midship surface height (m).
    surface: f64,
}

impl Excitation {
    fn lerp(self, other: Self, k: f64) -> Self {
        let f = |a: f64, b: f64| a + (b - a) * k;
        let g = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|i| f(a[i], b[i]));
        Self {
            surface_motion: g(self.surface_motion, other.surface_motion),
            orbital_motion: g(self.orbital_motion, other.orbital_motion),
            surface: f(self.surface, other.surface),
        }
    }
}

/// How a sampled hull rides the waves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ride {
    /// Gain on the surface excitation: `Waves amplitude` × the depth factor × the
    /// waterplane share.
    pub surface_gain: f64,
    /// Gain on the orbital excitation: `Waves amplitude` × (1 − the waterplane share).
    pub orbital_gain: f64,
    /// Share of the surfaced waterplane out of the water (1 surfaced, 0 dived).
    pub waterplane: f64,
    /// Depth of the hull's centre below mean sea level for the orbital motion (m).
    pub depth: f64,
    /// Smallest decay rate of a component with depth (1/m; `Waves attenuation`).
    pub floor: f64,
}

impl Ride {
    /// A floating hull: the surface excitation with `gain`.
    pub fn surface(gain: f64) -> Self {
        Self {
            surface_gain: gain,
            orbital_gain: 0.0,
            waterplane: 1.0,
            depth: 0.0,
            floor: 0.0,
        }
    }

    fn orbital(&self) -> bool {
        self.waterplane < 1.0 && self.orbital_gain > 0.0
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
    /// Sampled, riding as given.
    Sampled(Ride),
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
        let ride = match mode {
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
                Ride::surface(0.0)
            }
            Mode::Sampled(r) => r,
        };
        let input = if ride.surface_gain > 0.0 || ride.orbital() {
            let due = match self.sampled {
                None => true,
                Some(_) => (tick.0 + u64::from(id)).is_multiple_of(SAMPLE_TICKS),
            };
            if due && let Some(at) = sea.get() {
                let ahead = SAMPLE_TICKS as f64 * DT;
                let e = excite(at, &hull, body, ahead, &ride);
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
        let mut u = input.surface_motion.map(|x| x * ride.surface_gain);
        if ride.orbital() {
            let share = [1.0, 1.0, SUBMERGED_ROLL_SHARE];
            for (i, u) in u.iter_mut().enumerate() {
                *u += input.orbital_motion[i] * ride.orbital_gain * share[i];
            }
        }
        let mut still = true;
        for (i, (x, v)) in self.motion.iter_mut().enumerate() {
            let w = TAU / hull.periods[i];
            let a = w * w * (u[i] - *x) - 2.0 * ride.damping(i) * w * *v;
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

/// The excitation at the hull's stations, at its position `ahead` seconds on: at the
/// surface, and of the orbital motion at the ride's depth when the hull is (partly) dived.
fn excite(
    at: &SurfaceAt<'_>,
    hull: &HullResponse,
    body: &Body,
    ahead: f64,
    ride: &Ride,
) -> Excitation {
    let heading = body.heading + body.turn_rate * ahead;
    let centre = body.position + body.forward() * (body.speed * ahead);
    let fwd = DVec2::new(heading.sin(), -heading.cos());
    let stbd = DVec2::new(heading.cos(), heading.sin());
    let half_station = STATION * hull.length;
    let c = DVec2::new(centre.x, centre.z);
    // Height and the surface's downward slope to starboard at [aft, mid, fore], the three
    // points in one pass over the components (bit-identical to three full samples).
    let [aft, mid, fore] = [-1.0, 0.0, 1.0].map(|s| c + fwd * (s * half_station));
    let points = [aft, mid, fore, mid];
    let motion = |stations: [(f32, glam::Vec2); 4]| {
        let [aft, mid, fore, _] = stations.map(|(height, slope)| {
            let slope = DVec2::new(f64::from(slope.x), f64::from(slope.y));
            (f64::from(height), -slope.dot(stbd))
        });
        let m = [
            (aft.0 + 2.0 * mid.0 + fore.0) / 4.0,
            ((fore.0 - aft.0) / (2.0 * half_station)).atan(),
            ((aft.1 + mid.1 + fore.1) / 3.0).atan(),
        ];
        (m, mid.0)
    };
    let (surface_motion, surface) = motion(at.height_slope4(points));
    let orbital_motion = if ride.orbital() {
        motion(at.height_slope4_below(points, ride.depth, ride.floor)).0
    } else {
        [0.0; 3]
    };
    Excitation {
        surface_motion,
        orbital_motion,
        surface,
    }
}

/// Distance in the horizontal plane.
pub(crate) fn horizontal_distance(a: DVec3, b: DVec3) -> f64 {
    let d = a - b;
    (d.x * d.x + d.z * d.z).sqrt()
}
