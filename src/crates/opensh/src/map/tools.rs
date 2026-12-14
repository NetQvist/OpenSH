//! Plotting tools of the navigation and attack maps (`notes/manual/sensors-and-radio.md`,
//! "Navigation map"; `notes/manual/torpedo-attacks.md`, "Angle on bow" and "Speed"):
//! marks, the liner (range and bearing), the compass (circles), the course plotter, a
//! protractor for the angle on bow, a timed-speed tool (two fixes of the target and the time
//! between them) and the eraser.
//!
//! All geometry is in mission-frame plane metres `(east, north)` and compass radians, as
//! pure functions; the clicks come from [`crate::map`].

use std::f64::consts::TAU;

use glam::DVec2;

/// The selected tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    /// Drag to pan, nothing else.
    #[default]
    Pan,
    /// Drop a mark.
    Mark,
    /// Liner: a line from one point to another with its range and bearing.
    Ruler,
    /// Compass: a circle from its centre and a point on it.
    Compass,
    /// Plot course: each click adds a waypoint (navigation map only).
    Course,
    /// Protractor: target, a point ahead on its course, then the observer: the angle on bow.
    Protractor,
    /// Timed speed: the target's position now, and again later: its speed and course.
    Speed,
    /// Eraser: removes the nearest drawing or waypoint.
    Delete,
}

impl Tool {
    /// Short name for the tool strip and the help line.
    pub fn name(self) -> &'static str {
        match self {
            Tool::Pan => "Pan",
            Tool::Mark => "Mark",
            Tool::Ruler => "Line",
            Tool::Compass => "Circle",
            Tool::Course => "Course",
            Tool::Protractor => "AOB",
            Tool::Speed => "Speed",
            Tool::Delete => "Erase",
        }
    }

    /// What to do next with the tool, given the points placed so far.
    pub fn hint(self, placed: usize) -> &'static str {
        match (self, placed) {
            (Tool::Pan, _) => "drag to pan, wheel to zoom",
            (Tool::Mark, _) => "click to drop a mark",
            (Tool::Ruler, 0) => "click the start of the line",
            (Tool::Ruler, _) => "click the end of the line",
            (Tool::Compass, 0) => "click the centre of the circle",
            (Tool::Compass, _) => "click a point on the circle",
            (Tool::Course, _) => "click to add a waypoint (Ctrl+Z removes the last)",
            (Tool::Protractor, 0) => "click the target",
            (Tool::Protractor, 1) => "click a point ahead of the target on its course",
            (Tool::Protractor, _) => "click own boat (the line of sight)",
            (Tool::Speed, 0) => "click the target's position to start the timer",
            (Tool::Speed, _) => "wait, then click the target's new position",
            (Tool::Delete, _) => "click a drawing or waypoint to remove it",
        }
    }
}

/// Range (metres) and compass bearing (radians) from `a` to `b`.
pub fn range_bearing(a: DVec2, b: DVec2) -> (f64, f64) {
    let d = b - a;
    (d.length(), compass(d))
}

/// Compass direction of a plane vector, in [0, 2π).
pub fn compass(v: DVec2) -> f64 {
    v.x.atan2(v.y).rem_euclid(TAU)
}

/// Unit vector of a compass direction.
pub fn direction(bearing: f64) -> DVec2 {
    DVec2::new(bearing.sin(), bearing.cos())
}

/// An angle wrapped to (−π, π].
pub use opensh_core::angle::wrap_pi as wrap_signed;

/// The angle on bow from the protractor: the target at `target`, a point `ahead` on its
/// course, the observer at `observer`. Signed, (−π, π]: positive = the observer is on the
/// target's starboard side (the TDC's convention, `opensh_sim::tdc`).
pub fn angle_on_bow(target: DVec2, ahead: DVec2, observer: DVec2) -> f64 {
    wrap_signed(compass(observer - target) - compass(ahead - target))
}

/// Speed (m/s) and course (compass radians) between two timed fixes. `None` if no time
/// passed.
pub fn speed_course(a: Fix, b: Fix) -> Option<(f64, f64)> {
    let dt = b.time - a.time;
    (dt > 0.0).then(|| {
        let (dist, course) = range_bearing(a.pos, b.pos);
        (dist / dt, course)
    })
}

/// A point with the simulation time it was taken (seconds since the start).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fix {
    /// Position.
    pub pos: DVec2,
    /// Simulation time in seconds.
    pub time: f64,
}

/// A finished drawing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Drawing {
    /// A mark with the time it was dropped.
    Mark(Fix),
    /// A line.
    Ruler(DVec2, DVec2),
    /// A circle: centre and a point on it.
    Circle(DVec2, DVec2),
    /// A protractor reading: target, ahead, observer.
    Protractor(DVec2, DVec2, DVec2),
    /// A timed speed measurement.
    Speed(Fix, Fix),
    /// A bearing plotted from the sound station's notepad (`crate::hydrophone`): a line
    /// from the boat along the dial's bearing, with the contact type's word (a menu
    /// string id).
    Bearing {
        /// The boat's position when plotted.
        from: DVec2,
        /// The line's far end.
        to: DVec2,
        /// The contact type (menu string 820–823).
        label: u32,
    },
}

impl Drawing {
    /// Plane distance from `p` to the drawing (for the eraser).
    pub fn distance(&self, p: DVec2) -> f64 {
        match *self {
            Drawing::Mark(f) => (f.pos - p).length(),
            Drawing::Ruler(a, b) => segment_distance(p, a, b),
            Drawing::Circle(c, e) => ((p - c).length() - (e - c).length())
                .abs()
                .min((p - c).length()),
            Drawing::Protractor(t, a, o) => {
                segment_distance(p, t, a).min(segment_distance(p, t, o))
            }
            Drawing::Speed(a, b) => segment_distance(p, a.pos, b.pos),
            Drawing::Bearing { from, to, .. } => segment_distance(p, from, to),
        }
    }

    /// The reading the drawing gives, if any.
    pub fn measurement(&self) -> Option<Measurement> {
        match *self {
            Drawing::Ruler(a, b) => {
                let (range, bearing) = range_bearing(a, b);
                Some(Measurement::RangeBearing {
                    from: a,
                    range,
                    bearing,
                })
            }
            Drawing::Circle(c, e) => Some(Measurement::Radius((e - c).length())),
            Drawing::Protractor(t, a, o) => Some(Measurement::AngleOnBow(angle_on_bow(t, a, o))),
            Drawing::Speed(a, b) => {
                speed_course(a, b).map(|(speed, course)| Measurement::Speed { speed, course })
            }
            Drawing::Mark(_) | Drawing::Bearing { .. } => None,
        }
    }
}

/// What a tool measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Measurement {
    /// Range (m) and bearing (rad) of a line starting at `from`.
    RangeBearing {
        /// Start of the line.
        from: DVec2,
        /// Length.
        range: f64,
        /// Compass bearing.
        bearing: f64,
    },
    /// A circle's radius (m).
    Radius(f64),
    /// Signed angle on bow (rad).
    AngleOnBow(f64),
    /// Speed (m/s) and course (rad).
    Speed {
        /// Speed.
        speed: f64,
        /// Course.
        course: f64,
    },
}

/// Distance from `p` to the segment `a`–`b`.
pub fn segment_distance(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let len2 = d.length_squared();
    if len2 <= 0.0 {
        return (p - a).length();
    }
    let t = ((p - a).dot(d) / len2).clamp(0.0, 1.0);
    (p - (a + d * t)).length()
}

/// What a click with a tool did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ToolAction {
    /// Nothing finished yet (a point was placed).
    Placed,
    /// A drawing was finished (and stored).
    Drew(Drawing),
    /// Add a waypoint here.
    Waypoint(DVec2),
    /// Erase the nearest item to here.
    Erase(DVec2),
}

/// The current tool and the points it has placed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolState {
    /// Selected tool.
    pub tool: Tool,
    /// Points placed for the drawing in progress.
    pub pending: Vec<Fix>,
}

impl ToolState {
    /// Selects a tool (dropping a drawing in progress).
    pub fn select(&mut self, tool: Tool) {
        self.tool = tool;
        self.pending.clear();
    }

    /// Cancels the drawing in progress; true if there was one.
    pub fn cancel(&mut self) -> bool {
        let had = !self.pending.is_empty();
        self.pending.clear();
        had
    }

    /// A click at `pos` at simulation time `time`.
    pub fn click(&mut self, pos: DVec2, time: f64) -> Option<ToolAction> {
        let fix = Fix { pos, time };
        let action = match self.tool {
            Tool::Pan => return None,
            Tool::Mark => ToolAction::Drew(Drawing::Mark(fix)),
            Tool::Course => ToolAction::Waypoint(pos),
            Tool::Delete => ToolAction::Erase(pos),
            Tool::Ruler | Tool::Compass | Tool::Speed => {
                let Some(first) = self.pending.first().copied() else {
                    self.pending.push(fix);
                    return Some(ToolAction::Placed);
                };
                self.pending.clear();
                ToolAction::Drew(match self.tool {
                    Tool::Ruler => Drawing::Ruler(first.pos, pos),
                    Tool::Compass => Drawing::Circle(first.pos, pos),
                    _ => Drawing::Speed(first, fix),
                })
            }
            Tool::Protractor => {
                if self.pending.len() < 2 {
                    self.pending.push(fix);
                    return Some(ToolAction::Placed);
                }
                let (t, a) = (self.pending[0].pos, self.pending[1].pos);
                self.pending.clear();
                ToolAction::Drew(Drawing::Protractor(t, a, pos))
            }
        };
        Some(action)
    }
}

/// Index of the drawing nearest to `p` within `radius` metres.
pub fn nearest(drawings: &[Drawing], p: DVec2, radius: f64) -> Option<usize> {
    drawings
        .iter()
        .enumerate()
        .map(|(i, d)| (i, d.distance(p)))
        .filter(|&(_, d)| d <= radius)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    #[test]
    fn range_and_bearing_are_compass() {
        let (r, b) = range_bearing(v(0.0, 0.0), v(100.0, 0.0));
        assert!((r - 100.0).abs() < 1e-9);
        assert!((b.to_degrees() - 90.0).abs() < 1e-9);
        let (_, b) = range_bearing(v(0.0, 0.0), v(-1.0, -1.0));
        assert!((b.to_degrees() - 225.0).abs() < 1e-9);
    }

    #[test]
    fn angle_on_bow_sign_follows_the_tdc() {
        // Target heading north, observer due east: on its starboard beam, AOB +90.
        let aob = angle_on_bow(v(0.0, 0.0), v(0.0, 100.0), v(1000.0, 0.0));
        assert!((aob.to_degrees() - 90.0).abs() < 1e-9);
        // Observer to the west, a little ahead: port bow, AOB -60.
        let o = direction(-60f64.to_radians()) * 1000.0;
        let aob = angle_on_bow(v(0.0, 0.0), v(0.0, 100.0), o);
        assert!((aob.to_degrees() + 60.0).abs() < 1e-9);
        // Agrees with the TDC: AOB = bearing(observer → target) + 180 − course.
        let course = 0.0;
        let bearing = compass(v(0.0, 0.0) - o);
        assert!((wrap_signed(bearing + PI - course) - aob).abs() < 1e-9);
    }

    #[test]
    fn timed_speed() {
        let a = Fix {
            pos: v(0.0, 0.0),
            time: 10.0,
        };
        let b = Fix {
            pos: v(0.0, 600.0),
            time: 70.0,
        };
        let (s, c) = speed_course(a, b).unwrap();
        assert!((s - 10.0).abs() < 1e-9 && c.abs() < 1e-9);
        assert!(speed_course(b, b).is_none());
    }

    #[test]
    fn tool_clicks_build_drawings() {
        let mut t = ToolState::default();
        assert_eq!(t.click(v(0.0, 0.0), 0.0), None, "pan does nothing");
        t.select(Tool::Ruler);
        assert_eq!(t.click(v(0.0, 0.0), 0.0), Some(ToolAction::Placed));
        let Some(ToolAction::Drew(d)) = t.click(v(0.0, 500.0), 1.0) else {
            panic!("a line");
        };
        assert!(matches!(
            d.measurement(),
            Some(Measurement::RangeBearing { range, .. }) if (range - 500.0).abs() < 1e-9
        ));
        t.select(Tool::Protractor);
        t.click(v(0.0, 0.0), 0.0);
        t.click(v(0.0, 1.0), 0.0);
        assert!(matches!(
            t.click(v(5.0, 0.0), 0.0),
            Some(ToolAction::Drew(Drawing::Protractor(..)))
        ));
        assert!(t.pending.is_empty());
        t.select(Tool::Speed);
        t.click(v(0.0, 0.0), 0.0);
        assert!(t.cancel());
        assert!(!t.cancel());
    }

    #[test]
    fn eraser_finds_the_nearest() {
        let d = [
            Drawing::Ruler(v(0.0, 0.0), v(100.0, 0.0)),
            Drawing::Circle(v(0.0, 0.0), v(0.0, 500.0)),
        ];
        assert_eq!(nearest(&d, v(50.0, 3.0), 10.0), Some(0));
        assert_eq!(nearest(&d, v(0.0, 498.0), 10.0), Some(1));
        assert_eq!(nearest(&d, v(300.0, 300.0), 10.0), None);
    }
}
