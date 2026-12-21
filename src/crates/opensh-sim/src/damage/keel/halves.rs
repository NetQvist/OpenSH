//! The two halves of a ship broken in two (part of [`super`]; `documentation/simulation/
//! damage-ships.md`, "Sinking motion").
//!
//! When a hull with halves breaks, each half becomes a buoyant body of its own
//! (`physics::ship_body`, [`BuoyantHull::piece`]): its length's share of her mass, volume
//! and waterplane on four samples, half her hit points and its share of her momentum
//! (*reference*). The sea comes in at its broken end, through the break's opening
//! ([`HALF_OPENING`] of beam × draught, Torricelli at the head over the water inside
//! there), and fills the half from that end on, so the broken end goes down first and the
//! half trims and goes under by its own buoyancy and weight. A half below the removal depth
//! (`WRECK_REST_DEPTH`) or with its keel on the sea floor has gone. Each half steps alone,
//! in a fixed order: deterministic.

use super::super::ship::{DISCHARGE, ShipModel};
use super::super::{LoadPoint, Loads};
use crate::physics::ship_body::{self, BodyForces, BodyMotion, BuoyantHull};

/// Samples of a half's body.
pub const SAMPLES: usize = 4;

/// The opening at a half's broken end, as a share of beam × draught: the torn plating and
/// decks the sea comes in by. *Our fit*: both halves of the observed merchant (a C2) wholly
/// under about 60 s after her loss (the overturned part still standing high 40 s after it,
/// all gone by 70 s). The default of the tunable `damage.half_opening`.
pub const HALF_OPENING: f64 = 0.066;

/// One half of a broken hull.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Half {
    /// The fore half (else the aft one).
    pub fore: bool,
    /// Its centre, metres forward of the ship's reference point.
    pub centre: f64,
    /// Its length (m).
    pub length: f64,
    /// Its hit points: half the ship's (*reference*).
    pub hit_points: f64,
    /// Its mass (kg): its length's share of hers.
    pub mass: f64,
    /// Its momentum along her heading (kg·m/s): its share of hers at the break.
    pub momentum: f64,
    /// Its body's calm pose and rates (heave of its centre above the floating line).
    pub motion: BodyMotion,
    /// The water in each of its samples (m³), from its stern end forward.
    pub water: [f64; SAMPLES],
    /// It has gone (below the removal depth, or on the sea floor).
    pub gone: bool,
}

/// The two halves of a ship broken in two.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Halves {
    /// The fore half and the aft half.
    pub halves: [Half; 2],
}

impl Half {
    /// Its body ([`BuoyantHull::piece`]) on the ship `m`, its vertical resistance `ud`.
    pub fn hull(&self, m: &ShipModel, ud: [f64; 2]) -> BuoyantHull {
        BuoyantHull::piece(m, self.centre, self.length, ud)
    }

    /// The sample at its broken end: the fore half's stern, the aft half's bow.
    fn open_end(&self) -> usize {
        if self.fore { 0 } else { SAMPLES - 1 }
    }

    /// What one of its samples holds full (m³): its share of the ship's floodable volume.
    fn sample_capacity(&self, m: &ShipModel) -> f64 {
        let all: f64 = (0..m.compartments).map(|c| m.capacity(c)).sum();
        all * self.length / m.length.max(1e-9) / SAMPLES as f64
    }

    /// Its water as load points: each sample's water, as sea water, at the sample.
    pub fn loads(&self, hull: &BuoyantHull) -> Loads {
        let mut loads = Loads::NONE;
        for (s, &w) in hull.samples().iter().zip(&self.water) {
            loads.push_merged(LoadPoint {
                mass: w * crate::physics::vertical::WATER_DENSITY,
                along: s.place,
                across: 0.0,
            });
        }
        loads
    }

    /// One step `dt`: the sea comes in at its broken end, through `opening` of beam ×
    /// draught ([`HALF_OPENING`] by default), and fills it from there on, its body moves
    /// under its weight, its way decays (`super::SECTIONS_SPEED_DECAY`); it has gone once
    /// its centre lies at or below `rest_y` (m, the floor or the removal depth).
    fn step(&mut self, m: &ShipModel, ud: [f64; 2], opening: f64, rest_y: f64, dt: f64) {
        if self.gone {
            return;
        }
        let hull = self.hull(m, ud);
        let cap = self.sample_capacity(m);
        let end = self.open_end();
        let place = hull.samples()[end].place;
        let depth = hull.draught - (self.motion.heave + place * self.motion.pitch.sin());
        let floor = cap / (hull.draught + hull.freeboard).max(1e-6);
        let head = depth - self.water[end] / floor.max(1e-9);
        if head > 0.0 {
            let area = opening.max(0.0) * m.beam * m.draft;
            let mut q = DISCHARGE * area * (2.0 * crate::physics::model::G * head).sqrt() * dt;
            // From the broken end on: each sample full passes the rest to the next.
            let order: [usize; SAMPLES] = if self.fore {
                [0, 1, 2, 3]
            } else {
                [3, 2, 1, 0]
            };
            for k in order {
                let put = q.min((cap - self.water[k]).max(0.0));
                self.water[k] += put;
                q -= put;
                if q <= 0.0 {
                    break;
                }
            }
        }
        let forces = BodyForces {
            loads: self.loads(&hull),
            ..BodyForces::intact(m.gm)
        };
        ship_body::step(&hull, &forces, &mut self.motion, dt);
        self.momentum *= (-dt / super::SECTIONS_SPEED_DECAY).exp();
        if self.motion.heave <= rest_y {
            self.motion.heave = rest_y;
            self.motion.heave_rate = 0.0;
            self.motion.pitch_rate = 0.0;
            self.motion.roll_rate = 0.0;
            self.momentum = 0.0;
            self.gone = true;
        }
    }
}

impl Halves {
    /// Splits the ship `m` at `seam` (metres forward of her reference point) into her two
    /// halves: each its length's share of her mass and of her momentum at `speed` (m/s),
    /// half her `hit_points` (*reference*), and her calm pose `motion` (each half's centre at
    /// its height on her pitch), dry.
    pub fn split(
        m: &ShipModel,
        seam: f64,
        hit_points: f64,
        speed: f64,
        motion: BodyMotion,
    ) -> Self {
        let half_length = 0.5 * m.length;
        let seam = seam.clamp(-half_length + 1.0, half_length - 1.0);
        let mass = m.displacement * 1000.0;
        let half = |fore: bool| {
            let (lo, hi) = if fore {
                (seam, half_length)
            } else {
                (-half_length, seam)
            };
            let length = hi - lo;
            let centre = 0.5 * (lo + hi);
            let share = length / m.length.max(1e-9);
            Half {
                fore,
                centre,
                length,
                hit_points: 0.5 * hit_points,
                mass: share * mass,
                momentum: share * mass * speed,
                motion: BodyMotion {
                    heave: motion.heave + centre * motion.pitch.sin(),
                    pitch: motion.pitch,
                    roll: motion.roll,
                    ..BodyMotion::default()
                },
                water: [0.0; SAMPLES],
                gone: false,
            }
        };
        Self {
            halves: [half(true), half(false)],
        }
    }

    /// The speed of the halves still in the water together (m/s): their momentum over their
    /// mass; 0 once both have gone.
    pub fn speed(&self) -> f64 {
        let (p, m) = self
            .halves
            .iter()
            .filter(|h| !h.gone)
            .fold((0.0, 0.0), |(p, m), h| (p + h.momentum, m + h.mass));
        if m > 0.0 { p / m } else { 0.0 }
    }

    /// Both halves have gone.
    pub fn gone(&self) -> bool {
        self.halves.iter().all(|h| h.gone)
    }

    /// The height of the highest point of the halves above the sea (m): each half's deck at
    /// its higher end, on its pitch and roll; below 0 once both are wholly under.
    pub fn top(&self, m: &ShipModel) -> f64 {
        self.halves
            .iter()
            .map(|h| {
                let end = 0.5 * h.length * h.motion.pitch.sin().abs();
                let side = 0.5 * m.beam * h.motion.roll.sin().abs();
                h.motion.heave + end + side + m.freeboard * h.motion.pitch.cos().abs()
            })
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// The highest centre of the halves (m above the floating line).
    pub fn highest(&self) -> f64 {
        self.halves
            .iter()
            .map(|h| h.motion.heave)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// The lowest centre of the halves (m above the floating line).
    pub fn lowest(&self) -> f64 {
        self.halves
            .iter()
            .map(|h| h.motion.heave)
            .fold(f64::INFINITY, f64::min)
    }

    /// One step `dt` of both halves ([`Half::step`]), their broken ends open by `opening`.
    pub fn step(&mut self, m: &ShipModel, ud: [f64; 2], opening: f64, rest_y: f64, dt: f64) {
        for h in &mut self.halves {
            h.step(m, ud, opening, rest_y, dt);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::damage::HullProfile;

    fn c2() -> ShipModel {
        ShipModel::new(
            &HullProfile {
                length: 140.5,
                beam: 19.5,
                draft: 7.8,
                height: 30.0,
                displacement: 14_225.0,
            },
            102,
            Some(1.47),
        )
    }

    /// The halves share her hit points and her momentum by their lengths: each half her
    /// hit points, the masses and momenta adding up to hers, the speed kept.
    #[test]
    fn the_halves_split_hit_points_and_momentum() {
        let m = c2();
        let speed = 3.6;
        let h = Halves::split(&m, 10.0, 1200.0, speed, BodyMotion::default());
        let [fore, aft] = h.halves;
        assert!(fore.fore && !aft.fore);
        assert_eq!(fore.hit_points, 600.0);
        assert_eq!(aft.hit_points, 600.0);
        assert!((fore.length + aft.length - m.length).abs() < 1e-9);
        assert!(
            fore.length < aft.length,
            "the seam lies forward of midships"
        );
        let mass = m.displacement * 1000.0;
        assert!((fore.mass + aft.mass - mass).abs() < 1e-6);
        assert!((fore.momentum + aft.momentum - mass * speed).abs() < 1e-3);
        assert!((fore.momentum / fore.mass - speed).abs() < 1e-12);
        assert!((h.speed() - speed).abs() < 1e-12);
        assert!(fore.centre > 0.0 && aft.centre < 0.0);
    }

    /// Each half fills from its broken end: its broken end goes down first (the fore half
    /// trims stern down, the aft half bow down), both are wholly under about a minute after
    /// the break, have gone at the removal depth, and their way dies out.
    #[test]
    fn each_half_goes_down_by_its_broken_end() {
        let m = c2();
        let mut h = Halves::split(&m, 0.0, 1200.0, 3.6, BodyMotion::default());
        let ud = ship_body::UD_FALLBACK;
        let rest = -crate::damage::WRECK_REST_DEPTH;
        let dt = crate::time::DT;
        let mut trims = [0.0f64; 2];
        let mut gone_at = None;
        let mut under_at = None;
        for k in 0..(20 * 1800) {
            h.step(&m, ud, HALF_OPENING, rest, dt);
            if k == 20 * 20 {
                trims = [h.halves[0].motion.pitch, h.halves[1].motion.pitch];
            }
            if under_at.is_none() && h.top(&m) < 0.0 {
                under_at = Some(k as f64 * dt);
            }
            if h.gone() {
                gone_at = Some(k as f64 * dt);
                break;
            }
        }
        eprintln!(
            "trims at 20 s: fore {:.1}°, aft {:.1}°; under at {under_at:?} s, gone at {gone_at:?} s",
            trims[0].to_degrees(),
            trims[1].to_degrees()
        );
        assert!(
            trims[0] > 0.0,
            "the fore half's stern (broken end) down: {trims:?}"
        );
        assert!(
            trims[1] < 0.0,
            "the aft half's bow (broken end) down: {trims:?}"
        );
        assert!(gone_at.is_some(), "both halves gone");
        // The observed merchant's halves: wholly under about a minute after the loss.
        assert!(
            under_at.is_some_and(|t| (45.0..=75.0).contains(&t)),
            "{under_at:?}"
        );
        assert_eq!(h.lowest(), rest);
        assert_eq!(h.speed(), 0.0);
    }
}
