//! Areas for campaign queries. Distances are map metres (ADR 0014: the flat 120 km per
//! degree map is the gameplay metric, so a radius means the same as in the sim).

use opensh_core::coords::{GeoPos, METRES_PER_DEGREE, WorldPos};

/// Where to look for campaign groups.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Area {
    /// The whole world.
    World,
    /// Within `radius_m` map metres of `centre`.
    Circle {
        /// Centre (longitude and latitude in degrees).
        centre: GeoPos,
        /// Radius in map metres.
        radius_m: f64,
    },
    /// A latitude/longitude box in degrees (`west <= lon <= east`, no date-line wrap).
    Box {
        /// Western longitude.
        west: f64,
        /// Eastern longitude.
        east: f64,
        /// Southern latitude.
        south: f64,
        /// Northern latitude.
        north: f64,
    },
}

/// An axis-aligned box in map metres (east, north).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bounds {
    pub min_e: f64,
    pub max_e: f64,
    pub min_n: f64,
    pub max_n: f64,
}

impl Bounds {
    /// An empty box.
    pub(crate) const EMPTY: Bounds = Bounds {
        min_e: f64::INFINITY,
        max_e: f64::NEG_INFINITY,
        min_n: f64::INFINITY,
        max_n: f64::NEG_INFINITY,
    };

    /// Grows the box to hold a disc of `margin` metres around a point.
    pub(crate) fn add(&mut self, east: f64, north: f64, margin: f64) {
        if !east.is_finite() || !north.is_finite() {
            return;
        }
        self.min_e = self.min_e.min(east - margin);
        self.max_e = self.max_e.max(east + margin);
        self.min_n = self.min_n.min(north - margin);
        self.max_n = self.max_n.max(north + margin);
    }
}

impl Area {
    /// A circle around a position.
    pub fn around(centre: GeoPos, radius_m: f64) -> Self {
        Area::Circle { centre, radius_m }
    }

    /// Whether a map position (metres east, north) lies in the area.
    pub fn contains(&self, east: f64, north: f64) -> bool {
        match *self {
            Area::World => true,
            Area::Circle { centre, radius_m } => {
                WorldPos::from_geo(GeoPos::new(centre.lon, centre.lat, 0.0))
                    .horizontal_distance(WorldPos::from_mission(east, north, 0.0))
                    <= radius_m
            }
            Area::Box {
                west,
                east: e,
                south,
                north: n,
            } => {
                let (lon, lat) = (east / METRES_PER_DEGREE, north / METRES_PER_DEGREE);
                (west..=e).contains(&lon) && (south..=n).contains(&lat)
            }
        }
    }

    /// Whether the area can overlap `b` (a cheap pre-filter; may say yes wrongly near the
    /// date line, never no wrongly elsewhere).
    pub(crate) fn touches(&self, b: &Bounds) -> bool {
        if b.min_e > b.max_e {
            return false;
        }
        match *self {
            Area::World => true,
            Area::Circle { centre, radius_m } => {
                let ce = centre.lon * METRES_PER_DEGREE;
                let cn = centre.lat * METRES_PER_DEGREE;
                let de = (ce.clamp(b.min_e, b.max_e) - ce).abs();
                let dn = (cn.clamp(b.min_n, b.max_n) - cn).abs();
                // Near the date line the wrapped distance can be shorter: accept.
                de.hypot(dn) <= radius_m || ce.abs() + radius_m > 170.0 * METRES_PER_DEGREE
            }
            Area::Box {
                west,
                east,
                south,
                north,
            } => {
                b.max_e >= west * METRES_PER_DEGREE
                    && b.min_e <= east * METRES_PER_DEGREE
                    && b.max_n >= south * METRES_PER_DEGREE
                    && b.min_n <= north * METRES_PER_DEGREE
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_and_box() {
        let a = Area::around(GeoPos::new(-20.0, 50.0, 0.0), 500_000.0);
        // 4 degrees east = 480 km in map metres.
        assert!(a.contains(-16.0 * METRES_PER_DEGREE, 50.0 * METRES_PER_DEGREE));
        assert!(!a.contains(-15.0 * METRES_PER_DEGREE, 50.0 * METRES_PER_DEGREE));
        let mut b = Bounds::EMPTY;
        b.add(-10.0 * METRES_PER_DEGREE, 50.0 * METRES_PER_DEGREE, 1000.0);
        assert!(!a.touches(&b));
        b.add(-16.5 * METRES_PER_DEGREE, 50.0 * METRES_PER_DEGREE, 0.0);
        assert!(a.touches(&b));
        assert!(!a.touches(&Bounds::EMPTY));
        let bx = Area::Box {
            west: -30.0,
            east: -10.0,
            south: 40.0,
            north: 60.0,
        };
        assert!(bx.contains(-20.0 * METRES_PER_DEGREE, 45.0 * METRES_PER_DEGREE));
        assert!(!bx.contains(-5.0 * METRES_PER_DEGREE, 45.0 * METRES_PER_DEGREE));
        assert!(bx.touches(&b));
    }
}
