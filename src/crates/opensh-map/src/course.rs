//! The plotted course and the navigator who follows it.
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

use crate::tools::range_bearing;
use opensh_core::angle::wrap_pi;

/// Arrival radius of a waypoint in metres (the AI's default).
pub const ARRIVAL_RADIUS: f64 = 250.0;
/// Smallest bearing change that makes the navigator order a new course (radians, 2°).
pub const COURSE_TOLERANCE: f64 = 2.0 * std::f64::consts::PI / 180.0;

/// What the navigator reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavReport {
    /// Started following (string of `id::FOLLOWING`).
    Following,
    /// Resumed (`id::RETURNING`).
    Returning,
    /// Asked to follow without waypoints (`id::NO_COURSE`).
    NoCourse,
    /// The last waypoint was reached (`id::LAST_WAYPOINT`).
    LastWaypoint,
}

/// The waypoints and the follow state.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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
    /// The selected waypoint (an index into `waypoints`): the one a click picked with the
    /// plot tool; Del removes it and the next click lays the new point after it.
    #[serde(skip)]
    pub selected: Option<usize>,
    /// The boat's own starting mark is the selected point (a click on the boat). It is not
    /// a waypoint: it can be picked but never deleted.
    #[serde(skip)]
    pub start_selected: bool,
}

impl PlottedCourse {
    /// The waypoints still ahead.
    pub fn remaining(&self) -> &[DVec2] {
        &self.waypoints[self.next.min(self.waypoints.len())..]
    }

    /// Lays a waypoint at the end (a new course replaces a finished one). The
    /// following starts when the plotting
    /// ends ([`PlottedCourse::finish`]), not with the first waypoint.
    pub fn add(&mut self, p: DVec2) {
        if self.remaining().is_empty() {
            self.waypoints.clear();
            self.next = 0;
            self.selected = None;
            self.start_selected = false;
        }
        self.waypoints.push(p);
        self.plotting = true;
    }

    /// Selects waypoint `i` (`None` if there is none); the boat's own start is not a
    /// waypoint and cannot be selected.
    pub fn select(&mut self, i: usize) {
        self.selected = (i < self.waypoints.len()).then_some(i);
        self.start_selected = false;
    }

    /// Selects the boat's own starting mark (a click on the boat).
    pub fn select_start(&mut self) {
        self.selected = None;
        self.start_selected = true;
    }

    /// Drops the selection.
    pub fn deselect(&mut self) {
        self.selected = None;
        self.start_selected = false;
    }

    /// Lays `p` with a waypoint selected: a plain click discards every point after the
    /// selected one and lays `p` after it; with `insert` (Ctrl+click) `p` goes in after it and
    /// the rest stays. The new point becomes the selected one. Without a selection `p` is
    /// appended ([`PlottedCourse::add`]). With the boat's start selected the "after" is the
    /// very beginning: a plain click starts a fresh course, Ctrl+click puts `p` first of the
    /// points still ahead.
    pub fn add_after_selected(&mut self, p: DVec2, insert: bool) {
        if self.start_selected {
            self.start_selected = false;
            if insert {
                // First from where the boat is now: before the next waypoint, after the
                // ones already passed.
                self.next = self.next.min(self.waypoints.len());
                self.waypoints.insert(self.next, p);
            } else {
                self.waypoints.clear();
                self.waypoints.push(p);
                self.next = 0;
            }
            self.selected = Some(self.next);
            self.plotting = true;
            return;
        }
        let Some(i) = self.selected.filter(|&i| i < self.waypoints.len()) else {
            self.add(p);
            self.selected = None;
            return;
        };
        if insert {
            self.waypoints.insert(i + 1, p);
            if i + 1 < self.next {
                self.next += 1;
            }
        } else {
            self.waypoints.truncate(i + 1);
            self.waypoints.push(p);
            // After a waypoint already passed the new point is the next one to sail to.
            self.next = self.next.min(i + 1);
        }
        self.selected = Some(i + 1);
        self.plotting = true;
    }

    /// Lays `points` after the last waypoint (on their own once the course is finished) and
    /// follows the course.
    pub fn append(&mut self, points: &[DVec2]) {
        for &p in points {
            self.add(p);
        }
        self.plotting = false;
        self.following = !self.remaining().is_empty();
    }

    /// Removes the selected waypoint (Del); false if none is selected (the boat's start
    /// cannot be removed).
    pub fn delete_selected(&mut self) -> bool {
        let Some(i) = self.selected.take() else {
            return false;
        };
        self.remove(i);
        true
    }

    /// Clears the route (Shift+Del). The boat's own starting point is not stored with the
    /// waypoints (the course starts at the boat), so it stays and can never be deleted.
    pub fn clear(&mut self) {
        self.waypoints.clear();
        self.next = 0;
        self.following = false;
        self.plotting = false;
        self.deselect();
    }

    /// Ends the plotting (right click, or another tool): the navigator follows the course
    /// (the following report); `None` if nothing was being plotted.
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
        self.selected = match self.selected {
            Some(s) if s == i => None,
            Some(s) if s > i => Some(s - 1),
            other => other,
        };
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
            let abaft = wrap_pi(bearing - heading).abs() > std::f64::consts::FRAC_PI_2;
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
        let off = ordered.is_none_or(|c| wrap_pi(bearing - c).abs() > tolerance);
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

    fn course_of(n: usize) -> PlottedCourse {
        let mut c = PlottedCourse::default();
        for k in 0..n {
            c.add(DVec2::new(k as f64 * 1000.0, 5000.0));
        }
        c
    }

    #[test]
    fn selection_delete_and_clear() {
        let mut c = course_of(3);
        c.select(7);
        assert_eq!(c.selected, None, "no such waypoint");
        c.select(1);
        assert!(c.delete_selected());
        assert_eq!((c.waypoints.len(), c.selected), (2, None));
        assert!(!c.delete_selected(), "nothing selected");
        // Removing an earlier waypoint keeps the selection on the same one.
        c.select(1);
        c.remove(0);
        assert_eq!(c.selected, Some(0));
        c.finish();
        c.clear();
        assert!(c.waypoints.is_empty() && !c.following && !c.plotting);
        assert_eq!((c.next, c.selected), (0, None));
    }

    #[test]
    fn a_click_after_the_selection_truncates_and_ctrl_inserts() {
        let mut c = course_of(4);
        c.select(1);
        c.add_after_selected(DVec2::new(-1.0, -1.0), false);
        assert_eq!(c.waypoints.len(), 3);
        assert_eq!(c.waypoints[2], DVec2::new(-1.0, -1.0));
        assert_eq!(c.selected, Some(2));

        let mut c = course_of(4);
        c.select(1);
        c.add_after_selected(DVec2::new(-1.0, -1.0), true);
        assert_eq!(c.waypoints.len(), 5);
        assert_eq!(c.waypoints[2], DVec2::new(-1.0, -1.0));
        assert_eq!(c.waypoints[3], DVec2::new(2000.0, 5000.0));
        assert_eq!(c.selected, Some(2));

        // Nothing selected: appended.
        let mut c = course_of(2);
        c.add_after_selected(DVec2::new(9.0, 9.0), false);
        assert_eq!((c.waypoints.len(), c.selected), (3, None));
    }

    #[test]
    fn inserting_behind_passed_points_keeps_the_next_target() {
        let mut c = course_of(4);
        c.finish();
        c.next = 3;
        c.select(0);
        c.add_after_selected(DVec2::new(5.0, 5.0), true);
        assert_eq!(c.next, 4, "still the same waypoint");
        assert_eq!(c.waypoints[c.next], DVec2::new(3000.0, 5000.0));
    }

    #[test]
    fn a_point_laid_after_a_passed_one_is_sailed_to() {
        let (p, q) = (DVec2::new(-1.0, -1.0), DVec2::new(-2.0, -2.0));
        // Two of three points passed; plotting on from the first.
        let mut c = course_of(3);
        c.finish();
        c.next = 2;
        c.select(0);
        c.add_after_selected(p, false);
        c.add_after_selected(q, false);
        assert_eq!(c.remaining(), [p, q]);
        assert_eq!(c.finish(), Some(NavReport::Following));

        // Ctrl+click from the boat: first of the points still ahead.
        let mut c = course_of(3);
        c.next = 2;
        c.select_start();
        c.add_after_selected(p, true);
        assert_eq!(c.remaining(), [p, DVec2::new(2000.0, 5000.0)]);
        assert_eq!(c.selected, Some(2));
    }

    #[test]
    fn the_start_can_be_selected_but_not_deleted() {
        let mut c = course_of(3);
        c.select_start();
        assert!(!c.delete_selected());
        assert_eq!(c.waypoints.len(), 3);
        c.add_after_selected(DVec2::new(7.0, 7.0), true);
        assert_eq!(c.waypoints.len(), 4);
        assert_eq!(c.waypoints[0], DVec2::new(7.0, 7.0));
        assert!(!c.start_selected);
        let mut c = course_of(3);
        c.select_start();
        c.add_after_selected(DVec2::new(7.0, 7.0), false);
        assert_eq!(c.waypoints, vec![DVec2::new(7.0, 7.0)]);
        c.select_start();
        c.clear();
        assert!(!c.start_selected);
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
