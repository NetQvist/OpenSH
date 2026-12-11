//! Map geometry: the mission frame on the chart, the map camera (centre and scale), scale
//! bars and the latitude/longitude grid.
//!
//! Positions on the maps are mission-frame plane points `(east, north)` in metres
//! (`opensh_sim::tdc::solve::plane`). The chart is the data's flat map space (ADR 0014):
//! world `x` = mission `east` + origin, so distances on the map are map metres, the
//! simulation's metric, and the latitude/longitude grid is a set of straight lines.

use glam::DVec2;
use opensh_core::coords::{GeoPos, METRES_PER_DEGREE, WorldPos};

/// Where the mission frame lies on the chart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapFrame {
    origin: WorldPos,
}

impl MapFrame {
    /// The frame whose origin is at `(lat, lon)` degrees (`MissionInfo::origin_lat_lon`).
    pub fn new((lat, lon): (f64, f64)) -> Self {
        Self {
            origin: WorldPos::from_geo(GeoPos::new(lon, lat, 0.0)),
        }
    }

    /// Latitude/longitude of a plane point.
    pub fn geo(&self, p: DVec2) -> GeoPos {
        WorldPos::new(self.origin.0.x + p.x, 0.0, self.origin.0.z - p.y).to_geo()
    }

    /// The plane point of a latitude/longitude (the short way across the date line).
    pub fn plane(&self, g: GeoPos) -> DVec2 {
        let d = self.origin.delta_to(WorldPos::from_geo(g));
        DVec2::new(d.x, -d.z)
    }

    /// Plane units (metres) per degree, on both axes (map space).
    pub fn metres_per_degree(&self) -> f64 {
        METRES_PER_DEGREE
    }
}

/// What part of the plane a map shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapCamera {
    /// Plane point at the centre of the screen.
    pub centre: DVec2,
    /// Metres per screen pixel.
    pub mpp: f64,
}

impl MapCamera {
    /// Screen position (pixels, y down) of a plane point on a `size` screen.
    pub fn to_screen(&self, p: DVec2, size: DVec2) -> DVec2 {
        DVec2::new(
            size.x * 0.5 + (p.x - self.centre.x) / self.mpp,
            size.y * 0.5 - (p.y - self.centre.y) / self.mpp,
        )
    }

    /// Plane point under a screen position.
    pub fn to_plane(&self, s: DVec2, size: DVec2) -> DVec2 {
        DVec2::new(
            self.centre.x + (s.x - size.x * 0.5) * self.mpp,
            self.centre.y - (s.y - size.y * 0.5) * self.mpp,
        )
    }

    /// Zooms by `factor` (> 1 = closer), keeping the plane point under `at` fixed; the
    /// scale stays within `limits` (metres per pixel).
    pub fn zoom_at(&mut self, factor: f64, at: DVec2, size: DVec2, limits: (f64, f64)) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let fixed = self.to_plane(at, size);
        self.mpp = (self.mpp / factor).clamp(limits.0, limits.1);
        let moved = self.to_plane(at, size);
        self.centre += fixed - moved;
    }

    /// Moves the view with a mouse drag of `delta` pixels (the chart follows the mouse).
    pub fn drag(&mut self, delta: DVec2) {
        self.centre += DVec2::new(-delta.x, delta.y) * self.mpp;
    }

    /// The plane rectangle on screen: (south-west, north-east).
    pub fn bounds(&self, size: DVec2) -> (DVec2, DVec2) {
        let half = size * 0.5 * self.mpp;
        (self.centre - half, self.centre + half)
    }
}

/// The largest 1, 2 or 5 × 10ⁿ not above `x` (`x` > 0).
pub fn nice_step(x: f64) -> f64 {
    if !(x.is_finite() && x > 0.0) {
        return 1.0;
    }
    let p = 10f64.powf(x.log10().floor());
    let m = x / p;
    p * if m >= 5.0 {
        5.0
    } else if m >= 2.0 {
        2.0
    } else {
        1.0
    }
}

/// A scale bar at most `max_px` pixels long: (length in metres, length in pixels, label).
pub fn scale_bar(mpp: f64, max_px: f64) -> (f64, f64, String) {
    let metres = nice_step(max_px * mpp);
    (metres, metres / mpp, distance_text(metres))
}

/// A distance as `850 m`, `1.2 km` or `25 km`.
pub fn distance_text(metres: f64) -> String {
    if metres < 1000.0 {
        format!("{metres:.0} m")
    } else if metres < 10_000.0 {
        let km = metres / 1000.0;
        if (km - km.round()).abs() < 1e-6 {
            format!("{km:.0} km")
        } else {
            format!("{km:.1} km")
        }
    } else {
        format!("{:.0} km", metres / 1000.0)
    }
}

/// Grid spacings in degrees, finest first (1′ … 10°).
const GRID_STEPS: [f64; 11] = [
    1.0 / 60.0,
    2.0 / 60.0,
    5.0 / 60.0,
    10.0 / 60.0,
    15.0 / 60.0,
    0.5,
    1.0,
    2.0,
    5.0,
    10.0,
    30.0,
];

/// The latitude/longitude grid spacing (degrees) for lines at least `min_px` apart.
pub fn grid_step(mpp: f64, min_px: f64) -> f64 {
    let wanted = min_px * mpp / METRES_PER_DEGREE;
    GRID_STEPS
        .iter()
        .copied()
        .find(|&s| s >= wanted)
        .unwrap_or(GRID_STEPS[GRID_STEPS.len() - 1])
}

/// A latitude (`ns` = "NS") or longitude (`ns` = "EW") label: `47°30'N` (the degree sign
/// as `o`, the font is ASCII).
pub fn angle_label(deg: f64, ns: [char; 2]) -> String {
    let hemi = if deg < 0.0 { ns[1] } else { ns[0] };
    let total = (deg.abs() * 60.0).round() as i64;
    let (d, m) = (total / 60, total % 60);
    if m == 0 {
        format!("{d}o{hemi}")
    } else {
        format!("{d}o{m:02}'{hemi}")
    }
}

/// Seconds as `M:SS` (under an hour) or `H:MM:SS`.
pub fn duration_text(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    if s < 3600 {
        format!("{}:{:02}", s / 60, s % 60)
    } else {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_round_trip_and_zoom_keeps_the_cursor_point() {
        let size = DVec2::new(800.0, 600.0);
        let mut cam = MapCamera {
            centre: DVec2::new(1000.0, -500.0),
            mpp: 10.0,
        };
        let p = DVec2::new(1500.0, 200.0);
        let s = cam.to_screen(p, size);
        assert!((cam.to_plane(s, size) - p).length() < 1e-9);
        assert!(s.y < 300.0, "north is up");
        cam.zoom_at(2.0, s, size, (1.0, 1e5));
        assert!((cam.to_screen(p, size) - s).length() < 1e-9);
        assert_eq!(cam.mpp, 5.0);
        cam.drag(DVec2::new(10.0, 0.0));
        assert!((cam.to_screen(p, size) - s - DVec2::new(10.0, 0.0)).length() < 1e-9);
    }

    #[test]
    fn frame_matches_the_world_axes() {
        let f = MapFrame::new((50.0, -20.0));
        let g = f.geo(DVec2::new(METRES_PER_DEGREE, METRES_PER_DEGREE));
        assert!((g.lon + 19.0).abs() < 1e-9 && (g.lat - 51.0).abs() < 1e-9);
        let p = f.plane(GeoPos::new(-21.0, 49.5, 0.0));
        assert!((p - DVec2::new(-METRES_PER_DEGREE, -0.5 * METRES_PER_DEGREE)).length() < 1e-6);
    }

    #[test]
    fn steps_and_labels() {
        assert_eq!(nice_step(730.0), 500.0);
        assert_eq!(nice_step(0.3), 0.2);
        let (m, px, text) = scale_bar(50.0, 200.0);
        assert_eq!((m, px, text.as_str()), (10_000.0, 200.0, "10 km"));
        assert_eq!(distance_text(1500.0), "1.5 km");
        assert_eq!(angle_label(-4.5, ['E', 'W']), "4o30'W");
        assert_eq!(angle_label(48.0, ['N', 'S']), "48oN");
        assert_eq!(grid_step(1000.0, 120.0), 1.0);
        assert_eq!(duration_text(95.0), "1:35");
        assert_eq!(duration_text(3725.0), "1:02:05");
    }
}
