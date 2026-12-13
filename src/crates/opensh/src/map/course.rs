//! The plotted course and the navigator who follows it (`notes/manual/sensors-and-radio.md`,
//! "Navigation map"; `notes/manual/officer-orders.md`, "Navigator").
//!
//! The player lays out waypoints on the navigation map; while the course is followed the
//! navigator steers for the next waypoint with ordinary `Command::Course` orders (the same
//! path as the helm keys), re-ordering when the bearing drifts by more than
//! [`course_tolerance`] (so the chief engineer's order echoes stay rare). A waypoint counts as reached within [`ARRIVAL_RADIUS`], or once
//! it is abaft the beam within four times that (so a wide turning circle does not orbit it;
//! the AI's rule, `documentation/simulation/README.md`, "AI"). After the last waypoint the boat
//! holds its course. A helm order by the player stops the following; "return to course"
//! resumes it. *(Our model: the manual describes plotting and following, not the rules.)*

use glam::DVec2;
use opensh_sim::Command;

use crate::map::tools::{range_bearing, wrap_signed};

/// Arrival radius of a waypoint in metres (the AI's default).
pub const ARRIVAL_RADIUS: f64 = 250.0;
/// Smallest bearing change that makes the navigator order a new course (radians, 2°).
pub const COURSE_TOLERANCE: f64 = 2.0 * std::f64::consts::PI / 180.0;

/// What the navigator reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavReport {
    /// Started following ("Following plotted course!").
    Following,
    /// Resumed ("Returning to course, sir!").
    Returning,
    /// Asked to follow without waypoints ("No course plotted, sir!").
    NoCourse,
    /// The last waypoint was reached ("Last waypoint reached!").
    LastWaypoint,
}

/// The waypoints and the follow state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlottedCourse {
    /// Waypoints (plane metres), in order; the passed ones stay for drawing.
    pub waypoints: Vec<DVec2>,
    /// Index of the next waypoint.
    pub next: usize,
    /// The navigator steers along the course.
    pub following: bool,
    /// Waypoints are being laid (the plot-course tool is in hand); the following starts
    /// when the plotting ends ([`PlottedCourse::finish`]).
    pub plotting: bool,
}

impl PlottedCourse {
    /// The waypoints still ahead.
    pub fn remaining(&self) -> &[DVec2] {
        &self.waypoints[self.next.min(self.waypoints.len())..]
    }

    /// Lays a waypoint at the end (a new course replaces a finished one). As observed on the
    /// original (`notes/observed/ui/navigation-map.md`), the following starts when the plotting
    /// ends ([`PlottedCourse::finish`]), not with the first waypoint.
    pub fn add(&mut self, p: DVec2) {
        if self.remaining().is_empty() {
            self.waypoints.clear();
            self.next = 0;
        }
        self.waypoints.push(p);
        self.plotting = true;
    }

    /// Ends the plotting (right click, or another tool): the navigator follows the course
    /// ("Following plotted course!"); `None` if nothing was being plotted.
    pub fn finish(&mut self) -> Option<NavReport> {
        if !std::mem::take(&mut self.plotting) || self.remaining().is_empty() {
            return None;
        }
        self.following = true;
        Some(NavReport::Following)
    }

    /// Removes waypoint `i` (keeps `next` on the same waypoint where possible).
    pub fn remove(&mut self, i: usize) {
        if i >= self.waypoints.len() {
            return;
        }
        self.waypoints.remove(i);
        if i < self.next {
            self.next -= 1;
        }
        if self.remaining().is_empty() {
            self.following = false;
        }
    }

    /// Removes the last waypoint.
    pub fn remove_last(&mut self) {
        if let Some(i) = self.waypoints.len().checked_sub(1) {
            self.remove(i);
        }
    }

    /// Index of the waypoint nearest `p` within `radius` metres.
    pub fn nearest(&self, p: DVec2, radius: f64) -> Option<usize> {
        self.waypoints
            .iter()
            .enumerate()
            .map(|(i, w)| (i, (*w - p).length()))
            .filter(|&(_, d)| d <= radius)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// The player took the helm: stop following.
    pub fn take_helm(&mut self) {
        self.following = false;
    }

    /// Resume following ("return to course").
    pub fn resume(&mut self) -> NavReport {
        if self.remaining().is_empty() {
            NavReport::NoCourse
        } else {
            self.following = true;
            NavReport::Returning
        }
    }

    /// Distance from `boat` along the remaining course to its end (metres).
    pub fn distance_to_end(&self, boat: DVec2) -> f64 {
        let mut last = boat;
        let mut total = 0.0;
        for w in self.remaining() {
            total += (*w - last).length();
            last = *w;
        }
        total
    }

    /// One navigator step for a boat at `boat` heading `heading` (compass radians) with
    /// the ordered course `ordered`: advances past reached waypoints and gives the course
    /// order to steer, if one is needed.
    pub fn update(
        &mut self,
        boat: DVec2,
        heading: f64,
        ordered: Option<f64>,
    ) -> (Option<Command>, Option<NavReport>) {
        if !self.following {
            return (None, None);
        }
        while let Some(&w) = self.remaining().first() {
            let (dist, bearing) = range_bearing(boat, w);
            let abaft = wrap_signed(bearing - heading).abs() > std::f64::consts::FRAC_PI_2;
            if dist <= ARRIVAL_RADIUS || (abaft && dist <= 4.0 * ARRIVAL_RADIUS) {
                self.next += 1;
            } else {
                break;
            }
        }
        let Some(&w) = self.remaining().first() else {
            self.following = false;
            return (None, Some(NavReport::LastWaypoint));
        };
        let (dist, bearing) = range_bearing(boat, w);
        let tolerance = course_tolerance(dist);
        let off = ordered.is_none_or(|c| wrap_signed(bearing - c).abs() > tolerance);
        (off.then_some(Command::Course(bearing)), None)
    }
}

/// The bearing error the navigator accepts at `distance` metres from the waypoint: the
/// larger of [`COURSE_TOLERANCE`] and the angle of half the arrival radius (a miss by that
/// much still arrives).
pub fn course_tolerance(distance: f64) -> f64 {
    COURSE_TOLERANCE.max((0.5 * ARRIVAL_RADIUS / distance.max(1.0)).atan())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_waypoints_and_reports_the_end() {
        let mut c = PlottedCourse::default();
        c.add(DVec2::new(0.0, 5000.0));
        c.add(DVec2::new(5000.0, 5000.0));
        // Laying waypoints does not steer yet; ending the plot starts the following.
        assert_eq!(c.update(DVec2::ZERO, 0.0, None), (None, None));
        assert_eq!(c.finish(), Some(NavReport::Following));
        assert_eq!(c.finish(), None, "once");
        let (cmd, _) = c.update(DVec2::ZERO, 0.0, None);
        let Some(Command::Course(b)) = cmd else {
            panic!("course order");
        };
        assert!(b.abs() < 1e-9);
        // Already steering that course: no new order.
        assert_eq!(c.update(DVec2::ZERO, 0.0, Some(0.0)).0, None);
        // At the first waypoint: steer east for the second.
        let (cmd, _) = c.update(DVec2::new(0.0, 4900.0), 0.0, Some(0.0));
        assert!(matches!(cmd, Some(Command::Course(b)) if (b.to_degrees() - 90.0).abs() < 2.0));
        assert_eq!(c.next, 1);
        let (cmd, rep) = c.update(DVec2::new(4990.0, 5000.0), 1.5, None);
        assert_eq!((cmd, rep), (None, Some(NavReport::LastWaypoint)));
        assert!(!c.following);
        assert_eq!(c.resume(), NavReport::NoCourse);
        // A new course after the end replaces the old waypoints.
        c.add(DVec2::new(1.0, 1.0));
        assert_eq!(c.waypoints.len(), 1);
    }

    #[test]
    fn helm_orders_stop_and_resume_restarts() {
        let mut c = PlottedCourse::default();
        c.add(DVec2::new(0.0, 5000.0));
        c.finish();
        c.take_helm();
        assert_eq!(c.update(DVec2::ZERO, 0.0, None), (None, None));
        assert_eq!(c.resume(), NavReport::Returning);
        assert!(c.update(DVec2::ZERO, 0.0, None).0.is_some());
        assert!((c.distance_to_end(DVec2::ZERO) - 5000.0).abs() < 1e-9);
        c.remove_last();
        assert!(!c.following && c.waypoints.is_empty());
    }

    #[test]
    fn a_waypoint_abaft_the_beam_counts_as_passed() {
        let mut c = PlottedCourse::default();
        c.add(DVec2::new(0.0, 100.0 + ARRIVAL_RADIUS * 2.0));
        c.add(DVec2::new(0.0, 10_000.0));
        c.finish();
        // Boat already past it, heading north.
        c.update(DVec2::new(0.0, 900.0), 0.0, Some(0.0));
        assert_eq!(c.next, 1);
    }
}
