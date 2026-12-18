//! World positions and coordinate frames (ADR 0013, ADR 0014).
//!
//! OpenSH's simulation world is the data's own **map space**: a flat equirectangular plane
//! of 120,000 metres per degree on both axes (`notes/content/world/world.md`), extended by a
//! height. A [`WorldPos`] holds it as `f64` metres in the engine's axis convention
//! (ADR 0011: right-handed, +Y up):
//!
//! | Axis | Meaning | From degrees |
//! |------|---------|--------------|
//! | `x` | east | `lon × 120,000` |
//! | `y` | up, metres above sea level | height |
//! | `z` | south (north is `-z`) | `-lat × 120,000` |
//!
//! Mission `Long`/`Lat` values are exactly `x` and `-z`; `Locations.cfg` and the terrain
//! cells use degrees ([`GeoPos`]). Distances and bearings are Euclidean in map space
//! (ADR 0014); the only non-linearity is the wrap of `x` at the date line, handled by
//! [`WorldPos::delta_to`]. Hot math runs in `f32` relative to a [`LocalFrame`] origin.

use std::f64::consts::TAU;

use glam::{DVec3, Vec3};

/// Map metres per degree, on both axes (no latitude correction).
pub const METRES_PER_DEGREE: f64 = 120_000.0;
/// East-west extent of the world in map metres (360 degrees).
pub const WORLD_WIDTH: f64 = 360.0 * METRES_PER_DEGREE;
/// North-south extent of the world in map metres (180 degrees).
pub const WORLD_HEIGHT: f64 = 180.0 * METRES_PER_DEGREE;
/// Radius of the sphere whose circumference equals [`WORLD_WIDTH`] (about 6,875 km).
/// Used only where a curved Earth is wanted on top of map space: horizon distance,
/// visual curvature, great-circle comparisons (ADR 0014).
pub const MAP_RADIUS: f64 = WORLD_WIDTH / TAU;

/// Wraps a longitude in degrees into `[-180, 180)`. NaN stays NaN.
pub fn wrap_lon(lon: f64) -> f64 {
    (lon + 180.0).rem_euclid(360.0) - 180.0
}

/// Wraps an east-west map coordinate or difference into `[-WORLD_WIDTH/2, WORLD_WIDTH/2)`.
/// Values already inside are returned unchanged (bit-exact), so small differences keep
/// their full precision.
fn wrap_east(x: f64) -> f64 {
    let half_w = WORLD_WIDTH * 0.5;
    if (-half_w..half_w).contains(&x) {
        x
    } else {
        (x + half_w).rem_euclid(WORLD_WIDTH) - half_w
    }
}

/// A geodetic position: longitude and latitude in degrees (east and north positive) and a
/// height in metres above sea level.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct GeoPos {
    /// Longitude in degrees, east positive.
    pub lon: f64,
    /// Latitude in degrees, north positive.
    pub lat: f64,
    /// Height in metres above sea level (negative = depth).
    pub height: f64,
}

impl GeoPos {
    /// A position from degrees and metres.
    pub const fn new(lon: f64, lat: f64, height: f64) -> Self {
        GeoPos { lon, lat, height }
    }

    /// Longitude wrapped into `[-180, 180)`, latitude clamped to `[-90, 90]`.
    pub fn normalised(self) -> Self {
        GeoPos {
            lon: wrap_lon(self.lon),
            lat: self.lat.clamp(-90.0, 90.0),
            height: self.height,
        }
    }

    /// Great-circle distance in metres on a sphere of `radius` metres (haversine), ignoring
    /// heights. Not the gameplay metric (that is [`WorldPos::horizontal_distance`]); for
    /// comparisons and true-geography displays.
    pub fn great_circle_distance(self, other: GeoPos, radius: f64) -> f64 {
        let (p1, p2) = (self.lat.to_radians(), other.lat.to_radians());
        let dp = p2 - p1;
        let dl = (other.lon - self.lon).to_radians();
        let h = (dp * 0.5).sin().powi(2) + p1.cos() * p2.cos() * (dl * 0.5).sin().powi(2);
        2.0 * radius * h.sqrt().min(1.0).asin()
    }
}

/// A position in map space, `f64` metres (`x` east, `y` up, `z` south; see the module
/// docs). The canonical world position of the simulation (ADR 0013, 0014).
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct WorldPos(pub DVec3);

impl WorldPos {
    /// 0 E / 0 N at sea level.
    pub const ORIGIN: WorldPos = WorldPos(DVec3::ZERO);

    /// A position from east, up and south metres.
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        WorldPos(DVec3::new(x, y, z))
    }

    /// From degrees and height (exact: a linear scale, no projection).
    pub fn from_geo(g: GeoPos) -> Self {
        WorldPos::new(
            g.lon * METRES_PER_DEGREE,
            g.height,
            -g.lat * METRES_PER_DEGREE,
        )
    }

    /// To degrees and height. Longitude is wrapped into `[-180, 180)`.
    pub fn to_geo(self) -> GeoPos {
        GeoPos {
            lon: wrap_lon(self.0.x / METRES_PER_DEGREE),
            lat: -self.0.z / METRES_PER_DEGREE,
            height: self.0.y,
        }
    }

    /// From a mission file's `Long`, `Lat` and `Height` (map metres, metres;
    /// `notes/formats/mis/README.md`).
    pub fn from_mission(long: f64, lat: f64, height: f64) -> Self {
        WorldPos::new(long, height, -lat)
    }

    /// To mission `[Long, Lat, Height]`.
    pub fn to_mission(self) -> [f64; 3] {
        [self.0.x, -self.0.z, self.0.y]
    }

    /// Map metres east of 0 E.
    pub fn east(self) -> f64 {
        self.0.x
    }

    /// Map metres north of the equator.
    pub fn north(self) -> f64 {
        -self.0.z
    }

    /// Metres above sea level.
    pub fn height(self) -> f64 {
        self.0.y
    }

    /// The same place with `x` wrapped into `[-WORLD_WIDTH/2, WORLD_WIDTH/2)` and `z`
    /// clamped to the poles.
    pub fn wrapped(self) -> Self {
        let half_h = WORLD_HEIGHT * 0.5;
        WorldPos::new(
            wrap_east(self.0.x),
            self.0.y,
            self.0.z.clamp(-half_h, half_h),
        )
    }

    /// The shortest vector from `self` to `other` in map space: the east-west part is
    /// wrapped across the date line into `[-WORLD_WIDTH/2, WORLD_WIDTH/2)`.
    pub fn delta_to(self, other: WorldPos) -> DVec3 {
        let d = other.0 - self.0;
        DVec3::new(wrap_east(d.x), d.y, d.z)
    }

    /// Straight-line distance in metres (map space, with height).
    pub fn distance(self, other: WorldPos) -> f64 {
        self.delta_to(other).length()
    }

    /// Horizontal distance in metres (map space): the gameplay metric of ADR 0014.
    pub fn horizontal_distance(self, other: WorldPos) -> f64 {
        let d = self.delta_to(other);
        d.x.hypot(d.z)
    }

    /// Bearing from `self` to `other` in degrees, clockwise from north, in `[0, 360)`.
    /// 0 if the two coincide horizontally.
    pub fn bearing_to(self, other: WorldPos) -> f64 {
        let d = self.delta_to(other);
        if d.x == 0.0 && d.z == 0.0 {
            return 0.0;
        }
        d.x.atan2(-d.z).to_degrees().rem_euclid(360.0)
    }

    /// Moves by `delta` metres, wrapping at the date line and clamping at the poles.
    pub fn offset(self, delta: DVec3) -> Self {
        WorldPos(self.0 + delta).wrapped()
    }

    /// Moves `distance` metres horizontally along `bearing` degrees (clockwise from north).
    pub fn travel(self, bearing: f64, distance: f64) -> Self {
        self.offset(bearing_vector(bearing) * distance)
    }
}

/// The horizontal unit vector of a bearing in degrees (clockwise from north), in engine
/// axes: 0 = north = `-Z`, 90 = east = `+X`.
pub fn bearing_vector(bearing: f64) -> DVec3 {
    crate::angle::heading_vector(bearing.to_radians())
}

/// An `f32` engine frame anchored at a world origin (origin rebasing, ADR 0013): local
/// coordinates are `world - origin` (shortest across the date line), in metres with the
/// engine axes. Map space is flat, so the frame is a pure translation.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LocalFrame {
    origin: WorldPos,
}

impl LocalFrame {
    /// A frame with its origin at `origin` (wrapped into the world).
    pub fn new(origin: WorldPos) -> Self {
        LocalFrame {
            origin: origin.wrapped(),
        }
    }

    /// The world position of local `(0, 0, 0)`.
    pub fn origin(&self) -> WorldPos {
        self.origin
    }

    /// A world position in this frame. Precise to `f32` relative to the origin.
    pub fn to_local(&self, p: WorldPos) -> Vec3 {
        self.origin.delta_to(p).as_vec3()
    }

    /// A local position back in the world.
    pub fn to_world(&self, v: Vec3) -> WorldPos {
        self.origin.offset(v.as_dvec3())
    }

    /// A new frame at `focus` if it is more than `max_distance` metres (horizontally) from
    /// the origin, else `None`. Callers re-express their local data with
    /// [`LocalFrame::shift_to`].
    pub fn rebase(&self, focus: WorldPos, max_distance: f64) -> Option<LocalFrame> {
        (self.origin.horizontal_distance(focus) > max_distance).then(|| LocalFrame::new(focus))
    }

    /// The vector to add to coordinates of this frame to express them in `other`.
    pub fn shift_to(&self, other: &LocalFrame) -> Vec3 {
        other.origin.delta_to(self.origin).as_vec3()
    }
}

/// Distance in metres to the geometric horizon from `eye_height` metres above the sea, on
/// a sphere of [`MAP_RADIUS`] (visual; ADR 0014). 0 at or below the surface.
pub fn horizon_distance(eye_height: f64) -> f64 {
    let h = eye_height.max(0.0);
    (h * (2.0 * MAP_RADIUS + h)).sqrt()
}

/// How far a sea-level point `distance` metres away lies below the tangent plane on a
/// sphere of [`MAP_RADIUS`] (visual curvature; ADR 0014). Approximation `d² / 2R`, good to
/// better than 0.1 % up to 100 km.
pub fn curvature_drop(distance: f64) -> f64 {
    distance * distance / (2.0 * MAP_RADIUS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn geo_round_trip_and_mission() {
        let kiel = GeoPos::new(10.152, 54.345, 0.0);
        let w = WorldPos::from_geo(kiel);
        assert_eq!(w.east(), 10.152 * 120_000.0);
        assert_eq!(w.north(), 54.345 * 120_000.0);
        assert!(w.0.z < 0.0, "north is -Z");
        let back = w.to_geo();
        assert!(close(back.lon, kiel.lon, 1e-12) && close(back.lat, kiel.lat, 1e-12));
        let m = WorldPos::from_mission(1_218_240.0, 6_521_400.0, -50.0);
        assert_eq!(m.to_mission(), [1_218_240.0, 6_521_400.0, -50.0]);
        assert!(close(m.to_geo().lon, 10.152, 1e-12));
        assert_eq!(m.height(), -50.0);
    }

    #[test]
    fn date_line() {
        let west = WorldPos::from_geo(GeoPos::new(179.99, 10.0, 0.0));
        let east = WorldPos::from_geo(GeoPos::new(-179.99, 10.0, 0.0));
        // 0.02 degrees apart across the date line, not 359.98.
        assert!(close(west.horizontal_distance(east), 2_400.0, 1e-6));
        assert!(close(west.bearing_to(east), 90.0, 1e-9));
        assert!(close(east.bearing_to(west), 270.0, 1e-9));
        let moved = west.travel(90.0, 2_400.0);
        assert!(close(moved.to_geo().lon, -179.99, 1e-9));
        assert!(moved.east() < 0.0, "wrapped to the west half");
        assert_eq!(wrap_lon(180.0), -180.0);
        assert_eq!(wrap_lon(-540.0), -180.0);
        assert!(close(wrap_lon(359.5), -0.5, 1e-12));
        // A frame at the date line keeps local coordinates continuous.
        let frame = LocalFrame::new(west);
        let v = frame.to_local(east);
        assert!(close(f64::from(v.x), 2_400.0, 1e-3) && v.z.abs() < 1e-3);
        assert!(frame.to_world(v).horizontal_distance(east) < 1e-3);
    }

    #[test]
    fn poles() {
        let near = WorldPos::from_geo(GeoPos::new(0.0, 89.99, 0.0));
        let past = near.travel(0.0, 10_000.0);
        assert_eq!(past.to_geo().lat, 90.0, "clamped at the pole");
        // Map space is flat: a pole is a line, opposite meridians are far apart there.
        let opposite = WorldPos::from_geo(GeoPos::new(180.0, 89.99, 0.0));
        assert!(close(
            near.horizontal_distance(opposite),
            WORLD_WIDTH / 2.0,
            1e-6
        ));
        let south = WorldPos::from_geo(GeoPos::new(10.0, -89.995, 0.0)).travel(180.0, 5_000.0);
        assert_eq!(south.to_geo().lat, -90.0);
        let pole = WorldPos::from_geo(GeoPos::new(10.0, -90.0, 0.0));
        assert!(close(pole.bearing_to(near), 0.0, 1e-9) || pole.east() != near.east());
        assert!(close(pole.horizontal_distance(south), 0.0, 1e-6));
        assert_eq!(
            GeoPos::new(190.0, 95.0, 1.0).normalised(),
            GeoPos::new(-170.0, 90.0, 1.0)
        );
    }

    #[test]
    fn bearings() {
        let o = WorldPos::ORIGIN;
        let cases = [
            (0.0, 0.0),
            (90.0, 90.0),
            (180.0, 180.0),
            (270.0, 270.0),
            (45.0, 45.0),
        ];
        for (b, expect) in cases {
            let p = o.travel(b, 1_000.0);
            assert!(close(o.bearing_to(p), expect, 1e-9), "{b}");
            assert!(close(o.horizontal_distance(p), 1_000.0, 1e-9));
        }
        assert_eq!(o.bearing_to(o), 0.0);
        let n = bearing_vector(0.0);
        assert!(close(n.z, -1.0, 1e-15) && n.x.abs() < 1e-15);
    }

    #[test]
    fn far_from_origin_local_precision() {
        // Near the far east edge and far north: f32 world coordinates would be ~2 m coarse.
        let base = WorldPos::from_geo(GeoPos::new(175.0, 80.0, 0.0));
        let frame = LocalFrame::new(base);
        let p = base.offset(DVec3::new(0.125, -3.5, 0.0625));
        let v = frame.to_local(p);
        assert_eq!(v, Vec3::new(0.125, -3.5, 0.0625));
        assert!(frame.to_world(v).distance(p) < 1e-9);
        assert!(frame.rebase(p, 10.0).is_none());
        let far = base.travel(270.0, 50_000.0);
        let next = frame.rebase(far, 10_000.0).expect("rebases");
        // A point's local coordinates shift by shift_to when moving between frames.
        let shifted = frame.to_local(p) + frame.shift_to(&next);
        assert!((shifted - next.to_local(p)).length() < 1e-2);
    }

    #[test]
    fn great_circle_and_curvature() {
        let a = GeoPos::new(0.0, 0.0, 0.0);
        let b = GeoPos::new(1.0, 0.0, 0.0);
        // At the equator one degree of the map sphere is exactly one degree of map space.
        assert!(close(
            a.great_circle_distance(b, MAP_RADIUS),
            METRES_PER_DEGREE,
            1e-6
        ));
        let c = GeoPos::new(179.0, 0.0, 0.0);
        let d = GeoPos::new(-179.0, 0.0, 0.0);
        assert!(close(
            c.great_circle_distance(d, MAP_RADIUS),
            240_000.0,
            1e-6
        ));
        let p = GeoPos::new(0.0, 90.0, 0.0);
        let q = GeoPos::new(180.0, 90.0, 0.0);
        assert!(p.great_circle_distance(q, MAP_RADIUS) < 1e-6);
        // ~11.7 km horizon from a 10 m tower on the map sphere.
        assert!(close(horizon_distance(10.0), 11_726.0, 1.0));
        assert_eq!(horizon_distance(-5.0), 0.0);
        assert!(close(curvature_drop(horizon_distance(10.0)), 10.0, 1e-3));
    }
}
