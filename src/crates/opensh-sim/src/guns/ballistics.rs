//! Exterior ballistics and fire dispersion (owner: guns). Pure functions.
//!
//! A shell flies with quadratic air drag, `a = −k·|v|·v − g`. The drag constant `k` of a
//! gun is fitted so that the data's maximum range (`wpn_Cannon` `Range.range`) comes out
//! at the data's elevation for it (`Range.angle`) with the data's muzzle speed
//! (`shell_speed`, m/s): `notes/formats/sim/README.md`. The fit is ours (the data gives the three
//! numbers, not a drag law); quadratic drag is the textbook form for supersonic shells.
//! A table of (elevation → range, time of flight, descent angle) is computed once per gun.

use glam::DVec3;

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

    /// The elevation (rad) that lays a shell from `pivot` on the waterline of a surface
    /// target at `target` (both in the mission frame, `y` up from the sea): the table's
    /// elevation for the horizontal range, which brings the shell back to the muzzle's
    /// height, plus the slope from the muzzle down (or up) to the target's waterline (her
    /// reference point's height `target.y`, never below the sea: a dived boat's reference
    /// point lies below what shows of her). Beyond the table, its longest-range elevation.
    pub fn surface_elevation(&self, pivot: DVec3, target: DVec3) -> f64 {
        let range = (target.x - pivot.x).hypot(target.z - pivot.z);
        match self.at(range) {
            Some(p) => p.elevation + (target.y.max(0.0) - pivot.y).atan2(range.max(1.0)),
            None => self.points.last().map_or(0.0, |p| p.elevation),
        }
    }

    /// Time of flight to a point at slant distance `distance` (m), for fire at aircraft:
    /// the flat trajectory's time at that range (drag dominates at high angles too; our
    /// approximation), or the drag-free time if beyond the table.
    pub fn time_to(&self, distance: f64) -> f64 {
        self.at(distance)
            .map_or(distance / self.muzzle_speed.max(1.0), |p| p.time)
    }
}

/// Integration step of [`height_at`] (s): the step a shell flown tick by tick takes (five
/// a tick, `flak`). *Ours.*
const FLIGHT_STEP: f64 = 0.01;
/// Longest flight [`height_at`] follows (s). *Ours*, a bound only (a round within its gun's
/// reach arrives well before).
const LONGEST_FLIGHT: f64 = 120.0;

/// Height (m, relative to the muzzle) at which a shell leaving at `muzzle_speed` and
/// `elevation` (rad) with drag `drag` passes the horizontal distance `range` (m), flown by
/// the steps of a shell in flight; `None` if it never gets that far (it falls below 10 km
/// under the muzzle or flies longer than two minutes first).
pub fn height_at(muzzle_speed: f64, drag: f64, elevation: f64, range: f64) -> Option<f64> {
    let (mut x, mut y) = (0.0_f64, 0.0_f64);
    let (mut vx, mut vy) = (
        muzzle_speed * elevation.cos(),
        muzzle_speed * elevation.sin(),
    );
    let steps = (LONGEST_FLIGHT / FLIGHT_STEP) as u32;
    for _ in 0..steps {
        if x >= range {
            return Some(y);
        }
        let v = (vx * vx + vy * vy).sqrt();
        let (px, py) = (x, y);
        vx += -drag * v * vx * FLIGHT_STEP;
        vy += (-drag * v * vy - G) * FLIGHT_STEP;
        x += vx * FLIGHT_STEP;
        y += vy * FLIGHT_STEP;
        if x >= range {
            let f = (range - px) / (x - px).max(1e-12);
            return Some(py + (y - py) * f);
        }
        if y < -10_000.0 || vx <= 0.0 {
            return None;
        }
    }
    None
}

/// The elevation (rad) that lays a shell of `muzzle_speed` and `drag` on a point `range` m
/// off and `rise` m above the muzzle (below: negative), from the estimate `start` (the range
/// table's elevation): corrected by the height it passes there, a few times; the estimate
/// itself where the point is out of reach.
pub fn lay_elevation(muzzle_speed: f64, drag: f64, range: f64, rise: f64, start: f64) -> f64 {
    let range = range.max(1.0);
    let mut e = start + (rise / range).atan();
    for _ in 0..4 {
        let Some(h) = height_at(muzzle_speed, drag, e, range) else {
            return start;
        };
        let off = rise - h;
        if off.abs() < 0.01 {
            break;
        }
        e += (off / range).atan();
    }
    e
}

/// Where a straight segment from `a` to `b` first enters an upright box (`centre`, `half`
/// extents, in the same frame): the share 0..=1 of the way along it (0 when `a` lies
/// inside), `None` if it misses the box.
pub fn segment_box(a: DVec3, b: DVec3, centre: DVec3, half: DVec3) -> Option<f64> {
    let d = b - a;
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    for k in 0..3 {
        let (lo, hi) = (centre[k] - half[k], centre[k] + half[k]);
        if d[k].abs() < 1e-12 {
            if a[k] < lo || a[k] > hi {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((lo - a[k]) / d[k], (hi - a[k]) / d[k]);
        enter = enter.max(t0.min(t1));
        leave = leave.min(t0.max(t1));
        if enter > leave {
            return None;
        }
    }
    Some(enter)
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
/// target by hand from a rolling boat; the error a round at aircraft leaves the muzzle with
/// (`flak`). *Guess*, set so that a few per cent of the rounds strike an aircraft at 1 km
/// (*historical* order of magnitude for light flak: hundreds of rounds per aircraft brought
/// down).
pub const AIR_ANGULAR_SIGMA: f64 = 0.05;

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
    fn a_laid_shell_passes_the_point_it_is_laid_on() {
        let t = RangeTable::new(750.0, 14_175.0, 43.0, 43.0);
        // The table's trajectory comes back to the muzzle height at its range.
        let p = t.at(3000.0).unwrap();
        let h = height_at(750.0, t.drag, p.elevation, 3000.0).unwrap();
        assert!(h.abs() < 0.5, "{h}");
        // Laid 3 m below the muzzle at 900 m, and 4 m above it at 3 km.
        for (range, rise) in [(900.0, -3.0), (3000.0, 4.0)] {
            let start = t.at(range).unwrap().elevation;
            let e = lay_elevation(750.0, t.drag, range, rise, start);
            let h = height_at(750.0, t.drag, e, range).unwrap();
            assert!((h - rise).abs() < 0.05, "{range} m: {h}");
        }
        // Out of reach: none.
        assert!(height_at(750.0, t.drag, 0.01, 30_000.0).is_none());
    }

    #[test]
    fn a_surface_lay_comes_down_from_the_mounts_height_to_the_waterline() {
        let t = RangeTable::new(750.0, 14_175.0, 43.0, 43.0);
        let pivot = DVec3::new(0.0, 8.0, 0.0);
        for range in [300.0, 1000.0, 4000.0] {
            let target = DVec3::new(0.0, 0.0, -range);
            let e = t.surface_elevation(pivot, target);
            // Lower than the table's lay from a mount at the waterline, and the shell laid
            // so passes the waterline within a few decimetres of it (the slope added to the
            // flat lay is an approximation: 0.6 m at 4 km).
            assert!(e < t.at(range).unwrap().elevation, "{range}: {e}");
            let h = height_at(750.0, t.drag, e, range).unwrap();
            assert!((h + 8.0).abs() < 0.1 + 2e-4 * range, "{range}: {h}");
        }
        // A dived boat's reference point below the sea: laid on the sea above it.
        let deep = DVec3::new(0.0, -12.0, -1000.0);
        assert_eq!(
            t.surface_elevation(pivot, deep),
            t.surface_elevation(pivot, DVec3::new(0.0, 0.0, -1000.0))
        );
        // Beyond the table: its longest lay.
        let far = DVec3::new(0.0, 0.0, -30_000.0);
        assert_eq!(
            t.surface_elevation(pivot, far),
            t.points.last().unwrap().elevation
        );
    }

    #[test]
    fn a_segment_enters_a_box_at_its_near_face() {
        let (c, h) = (DVec3::ZERO, DVec3::new(5.0, 2.0, 3.0));
        let u = segment_box(
            DVec3::new(-10.0, 0.0, 0.0),
            DVec3::new(10.0, 0.0, 0.0),
            c,
            h,
        );
        assert!((u.unwrap() - 0.25).abs() < 1e-12);
        // Passing over it, or stopping short: none.
        let over = segment_box(
            DVec3::new(-10.0, 3.0, 0.0),
            DVec3::new(10.0, 3.0, 0.0),
            c,
            h,
        );
        assert!(over.is_none());
        let short = segment_box(
            DVec3::new(-10.0, 0.0, 0.0),
            DVec3::new(-6.0, 0.0, 0.0),
            c,
            h,
        );
        assert!(short.is_none());
        // Starting inside: at once.
        assert_eq!(segment_box(DVec3::ZERO, DVec3::X, c, h), Some(0.0));
    }

    #[test]
    fn vacuum_without_range() {
        let t = RangeTable::new(100.0, 0.0, 45.0, 45.0);
        assert_eq!(t.drag, 0.0);
        let r = t.max_range();
        assert!((r - 100.0 * 100.0 / G).abs() < 15.0, "{r}");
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
