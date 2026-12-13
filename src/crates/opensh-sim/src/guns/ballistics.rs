//! Exterior ballistics and fire dispersion (owner: guns). Pure functions.
//!
//! A shell flies with quadratic air drag, `a = −k·|v|·v − g`. The drag constant `k` of a
//! gun is fitted so that the data's maximum range (`wpn_Cannon` `Range.range`) comes out
//! at the data's elevation for it (`Range.angle`) with the data's muzzle speed
//! (`shell_speed`, m/s): `notes/formats/sim/README.md`. The fit is ours (the data gives the three
//! numbers, not a drag law); quadratic drag is the textbook form for supersonic shells.
//! A table of (elevation → range, time of flight, descent angle) is computed once per gun.

/// Gravity (m/s²).
pub const G: f64 = 9.81;
/// Integration step of the trajectory (s).
const STEP: f64 = 0.02;
/// Elevation step of the table (degrees).
const TABLE_STEP_DEG: f64 = 0.25;

/// One trajectory of the table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrajectoryPoint {
    /// Gun elevation (rad).
    pub elevation: f64,
    /// Horizontal range where the shell comes back to the muzzle height (m).
    pub range: f64,
    /// Time of flight to that range (s).
    pub time: f64,
    /// Angle of descent at that range (rad, positive = falling).
    pub descent: f64,
}

/// Range table of one gun: rising elevations up to the angle of maximum range.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RangeTable {
    /// Muzzle speed (m/s).
    pub muzzle_speed: f64,
    /// Drag constant `k` (1/m).
    pub drag: f64,
    /// Trajectories by elevation (ranges rising).
    pub points: Vec<TrajectoryPoint>,
}

/// Flies one shell from the muzzle (height 0) at `elevation` and returns where it comes
/// back to height 0: (range, time, descent angle).
pub fn trajectory(muzzle_speed: f64, drag: f64, elevation: f64) -> (f64, f64, f64) {
    let (mut x, mut y) = (0.0_f64, 0.0_f64);
    let (mut vx, mut vy) = (
        muzzle_speed * elevation.cos(),
        muzzle_speed * elevation.sin(),
    );
    let mut t = 0.0;
    // Semi-implicit Euler with a fixed small step; ends by linear interpolation at y = 0.
    for _ in 0..200_000 {
        let v = (vx * vx + vy * vy).sqrt();
        let (ax, ay) = (-drag * v * vx, -drag * v * vy - G);
        let (px, py) = (x, y);
        vx += ax * STEP;
        vy += ay * STEP;
        x += vx * STEP;
        y += vy * STEP;
        t += STEP;
        if y < 0.0 && t > STEP {
            let f = py / (py - y);
            let range = px + (x - px) * f;
            let time = t - STEP + STEP * f;
            return (range, time, (-vy).atan2(vx));
        }
    }
    (x, t, 0.0)
}

impl RangeTable {
    /// Fits the drag so that the shell reaches `max_range` at `max_angle` (degrees) and
    /// builds the table up to `max_elevation` (degrees; the mount's limit) or the angle of
    /// maximum range, whichever is lower. Without a usable range the shell flies in vacuum.
    pub fn new(muzzle_speed: f64, max_range: f64, max_angle_deg: f64, max_elevation: f64) -> Self {
        let v0 = muzzle_speed.max(1.0);
        let angle = max_angle_deg.clamp(1.0, 89.0).to_radians();
        let vacuum = v0 * v0 * (2.0 * angle).sin() / G;
        let drag = if max_range > 0.0 && max_range < vacuum {
            // Range falls with drag: bisection on log k.
            let (mut lo, mut hi) = (1e-9_f64.ln(), 1e-1_f64.ln());
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                if trajectory(v0, mid.exp(), angle).0 > max_range {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            (0.5 * (lo + hi)).exp()
        } else {
            0.0
        };
        let top = max_elevation.clamp(1.0, 89.0);
        let mut points = Vec::new();
        let mut e = 0.0;
        let mut best = 0.0;
        while e <= top + 1e-9 {
            let elevation = e.to_radians().max(1e-4);
            let (range, time, descent) = trajectory(v0, drag, elevation);
            if range < best {
                break; // past the angle of maximum range
            }
            best = range;
            points.push(TrajectoryPoint {
                elevation,
                range,
                time,
                descent,
            });
            e += TABLE_STEP_DEG;
        }
        Self {
            muzzle_speed: v0,
            drag,
            points,
        }
    }

    /// Longest range of the table (m).
    pub fn max_range(&self) -> f64 {
        self.points.last().map_or(0.0, |p| p.range)
    }

    /// The trajectory that reaches `range` (interpolated), or `None` beyond the table.
    pub fn at(&self, range: f64) -> Option<TrajectoryPoint> {
        let first = self.points.first()?;
        if range <= first.range {
            let f = (range / first.range.max(1e-9)).clamp(0.0, 1.0);
            return Some(TrajectoryPoint {
                elevation: first.elevation * f,
                range,
                time: first.time * f,
                descent: first.descent * f,
            });
        }
        let i = self.points.iter().position(|p| p.range >= range)?;
        let (a, b) = (self.points[i - 1], self.points[i]);
        let f = (range - a.range) / (b.range - a.range).max(1e-9);
        let lerp = |x: f64, y: f64| x + (y - x) * f;
        Some(TrajectoryPoint {
            elevation: lerp(a.elevation, b.elevation),
            range,
            time: lerp(a.time, b.time),
            descent: lerp(a.descent, b.descent),
        })
    }

    /// Time of flight to a point at slant distance `distance` (m), for fire at aircraft:
    /// the flat trajectory's time at that range (drag dominates at high angles too; our
    /// approximation), or the drag-free time if beyond the table.
    pub fn time_to(&self, distance: f64) -> f64 {
        self.at(distance)
            .map_or(distance / self.muzzle_speed.max(1.0), |p| p.time)
    }
}

/// Dispersion of one shot against a surface target (metres, one standard deviation).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dispersion {
    /// Across the line of fire.
    pub lateral: f64,
    /// Along the line of fire (range).
    pub along: f64,
}

/// Angular dispersion of a gun on a steady platform (rad, one σ). *Guess* (no data; a
/// few mils is the order of naval guns' dispersion with laying errors).
pub const BASE_ANGULAR_SIGMA: f64 = 0.002;
/// Extra angular dispersion per WMO sea state (rad): the platform rolls and pitches
/// (manual: boats are poor gun platforms in a seaway). *Guess.*
pub const SEA_ANGULAR_SIGMA: f64 = 0.001;
/// Range dispersion as a share of the range on a steady platform. *Guess.*
pub const BASE_RANGE_SIGMA: f64 = 0.005;
/// Extra range dispersion per sea state (share of range). *Guess.*
pub const SEA_RANGE_SIGMA: f64 = 0.003;
/// Error of the lead on a moving target, as a share of the target's crossing travel during
/// the time of flight. *Guess.*
pub const LEAD_ERROR: f64 = 0.1;

/// Dispersion of one shot at `range` m in sea state `sea_state` against a target crossing
/// at `crossing_speed` m/s with time of flight `time` s; `crew` is the crew factor (1 =
/// Normal; a better crew lays more steadily: σ / crew, at least 0.5 of it).
pub fn dispersion(
    range: f64,
    sea_state: f64,
    crossing_speed: f64,
    time: f64,
    crew: f64,
) -> Dispersion {
    let crew = crew.clamp(0.5, 2.0);
    let s = sea_state.max(0.0);
    Dispersion {
        lateral: (range * (BASE_ANGULAR_SIGMA + SEA_ANGULAR_SIGMA * s)
            + LEAD_ERROR * crossing_speed.abs() * time)
            / crew,
        along: range * (BASE_RANGE_SIGMA + SEA_RANGE_SIGMA * s) / crew,
    }
}

/// Lead error on an aircraft, as a share of its crossing travel during the time of flight.
/// *Guess* (aircraft change course and speed; the gunner estimates by eye).
pub const AIR_LEAD_ERROR: f64 = 0.25;
/// Angular dispersion of a flak gun against an aircraft (rad, one σ): tracking a fast
/// target by hand from a rolling boat. *Guess*, set so that a few per cent of the rounds hit
/// an aircraft at 1 km (*historical* order of magnitude for light flak: hundreds of rounds
/// per aircraft brought down).
pub const AIR_ANGULAR_SIGMA: f64 = 0.05;

/// Probability that one round hits an aircraft: miss distances are a circular normal of
/// σ = distance × angular σ (sea state adds [`SEA_ANGULAR_SIGMA`] per step) + the lead
/// error, and the aircraft is a disc of radius `radius` (its presented area, plus the
/// burst radius of a time-fused round): `1 − exp(−a²/(2σ²))`.
pub fn air_hit_probability(
    distance: f64,
    crossing_speed: f64,
    time: f64,
    radius: f64,
    sea_state: f64,
    crew: f64,
) -> f64 {
    let crew = crew.clamp(0.5, 2.0);
    let sigma = (distance * (AIR_ANGULAR_SIGMA + SEA_ANGULAR_SIGMA * sea_state.max(0.0))
        + AIR_LEAD_ERROR * crossing_speed.abs() * time)
        / crew;
    if sigma <= 1e-9 {
        return 1.0;
    }
    1.0 - (-(radius * radius) / (2.0 * sigma * sigma)).exp()
}

/// A standard normal number from two uniform numbers in [0, 1) (Box–Muller).
pub fn normal(u1: f64, u2: f64) -> f64 {
    let u1 = u1.max(1e-12);
    (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_fit_reproduces_the_maximum_range() {
        // A deck gun: 750 m/s, 14 175 m at 43° (the stock deck gun's data numbers).
        let t = RangeTable::new(750.0, 14_175.0, 43.0, 43.0);
        let (r, _, _) = trajectory(750.0, t.drag, 43f64.to_radians());
        assert!((r - 14_175.0).abs() < 20.0, "range {r}");
        assert!(t.drag > 0.0);
        let p = t.at(2000.0).unwrap();
        assert!(p.time > 2.6 && p.time < 4.0, "time {}", p.time);
        assert!(p.elevation.to_degrees() < 3.0);
        assert!(t.at(20_000.0).is_none());
    }

    #[test]
    fn vacuum_without_range() {
        let t = RangeTable::new(100.0, 0.0, 45.0, 45.0);
        assert_eq!(t.drag, 0.0);
        let r = t.max_range();
        assert!((r - 100.0 * 100.0 / G).abs() < 15.0, "{r}");
    }

    #[test]
    fn air_probability_falls_with_range_and_crossing_speed() {
        let near = air_hit_probability(500.0, 0.0, 0.7, 4.0, 1.0, 1.0);
        let far = air_hit_probability(2000.0, 0.0, 3.0, 4.0, 1.0, 1.0);
        let crossing = air_hit_probability(500.0, 80.0, 0.7, 4.0, 1.0, 1.0);
        assert!(near > far && near > crossing, "{near} {far} {crossing}");
        assert!(near < 0.5);
    }

    #[test]
    fn normal_is_centred() {
        let n = 2000;
        let mean: f64 = (0..n)
            .map(|i| {
                normal(
                    (i as f64 + 0.5) / n as f64,
                    ((i * 7919) % n) as f64 / n as f64,
                )
            })
            .sum::<f64>()
            / n as f64;
        assert!(mean.abs() < 0.1, "{mean}");
    }
}
