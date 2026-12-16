//! Interpolation between published snapshots on a smooth display clock (ADR 0010: the
//! renderer interpolates, the simulation only publishes).
//!
//! Snapshots arrive with jitter (the simulation thread's batches, scheduling under load), so
//! the shown simulation time is not derived from the arrival times directly: a display
//! clock advances by each frame's wall time times the simulation rate, a little faster or
//! slower (at most [`MAX_SPEED_UP`] / [`MAX_SLOW_DOWN`]) to stay a fixed delay behind the
//! snapshots' timeline (the earliest arrivals): one mean publish interval plus the worst
//! recent lateness ([`Interpolator::delay`]). It never goes backwards and never steps, except forwards after a long stall
//! ([`SNAP_SECONDS`]) or when simulation time itself goes back (a new state). It never runs
//! past the newest snapshot (no extrapolation): a snapshot later than the delay holds the
//! view until it arrives. Poses are interpolated between the two held snapshots around the
//! clock's time.

use std::collections::VecDeque;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use opensh_sim::Snapshot;
use opensh_sim::pose::UnitPose;
use opensh_sim::snapshot::UnitView;

/// The pose of a unit between its views `p` and `c` by `t`.
fn lerp_pose(p: &UnitView, c: &UnitView, t: f64) -> UnitPose {
    UnitPose {
        id: c.id,
        position: p.position.lerp(c.position, t),
        heading: lerp_angle(p.heading, c.heading, t),
        pitch: lerp_angle(p.pitch, c.pitch, t),
        roll: lerp_angle(p.roll, c.roll, t),
    }
}

/// `a + (b − a)·t` along the shorter way round the circle.
pub fn lerp_angle(a: f64, b: f64, t: f64) -> f64 {
    let d = (b - a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    a + d * t
}

/// The unit `u` (by id) of a snapshot.
fn unit<'a>(s: &'a Snapshot, u: &UnitView) -> Option<&'a UnitView> {
    s.units.get(u.id.index()).filter(|p| p.id == u.id)
}

/// Poses of every unit of `curr`, interpolated from `prev` by `t` (0 = `prev`, 1 = `curr`).
/// Units new in `curr` take their `curr` pose.
pub fn interpolate(prev: &Snapshot, curr: &Snapshot, t: f64) -> Vec<UnitPose> {
    let mut out = Vec::new();
    interpolate_into(prev, curr, t, curr, &mut out);
    out
}

/// Poses of every unit of `units` between `prev` and `curr` by `t`, appended to `out`; a
/// unit missing from either takes its pose in `curr`, else in `units`.
fn interpolate_into(
    prev: &Snapshot,
    curr: &Snapshot,
    t: f64,
    units: &Snapshot,
    out: &mut Vec<UnitPose>,
) {
    let t = t.clamp(0.0, 1.0);
    out.extend(
        units
            .units
            .iter()
            .map(|u| match (unit(prev, u), unit(curr, u)) {
                (Some(p), Some(c)) => lerp_pose(p, c, t),
                (_, Some(c)) => UnitPose::of(c),
                _ => UnitPose::of(u),
            }),
    );
}

/// A frame's poses ([`Interpolator::poses`]), used as a slice. The buffer goes back to the
/// interpolator when this is dropped, so the next frame's poses reuse it.
#[derive(Debug)]
pub struct Poses {
    poses: Vec<UnitPose>,
    spare: Arc<Mutex<Vec<UnitPose>>>,
}

impl Deref for Poses {
    type Target = [UnitPose];
    fn deref(&self) -> &[UnitPose] {
        &self.poses
    }
}

impl DerefMut for Poses {
    fn deref_mut(&mut self) -> &mut [UnitPose] {
        &mut self.poses
    }
}

impl Drop for Poses {
    fn drop(&mut self) {
        let mut spare = self.spare.lock().unwrap_or_else(PoisonError::into_inner);
        if spare.capacity() < self.poses.capacity() {
            *spare = std::mem::take(&mut self.poses);
        }
    }
}

/// Shortest and longest arrival interval taken into the averages (seconds).
const INTERVAL_RANGE: (f64, f64) = (0.001, 0.25);
/// Weight of a new arrival in the interval average.
const ARRIVAL_SMOOTHING: f64 = 0.2;
/// The remembered lateness of the snapshots decays over this time (seconds).
const LATENESS_MEMORY: f64 = 30.0;
/// How fast the timeline gives way to arrivals that stay late (fraction of the rate):
/// follows a simulation running up to this much slower than its reported rate.
const TIMELINE_DECAY: f64 = 0.02;
/// Least extra display delay (seconds; one frame at a high refresh rate).
const MIN_MARGIN: f64 = 0.005;
/// Longest display delay (seconds).
const MAX_DELAY: f64 = 0.3;
/// The clock closes its distance to the target over about this time (seconds).
const CORRECTION_SECONDS: f64 = 0.5;
/// Most the clock runs fast to catch up (fraction of the rate).
pub const MAX_SPEED_UP: f64 = 0.1;
/// Most the clock runs slow (fraction of the rate; large after the rate rises, when the
/// newest snapshot is suddenly near).
pub const MAX_SLOW_DOWN: f64 = 0.5;
/// A clock this far behind its target (wall seconds) jumps to it.
pub const SNAP_SECONDS: f64 = 0.5;
/// Longest frame step the clock takes (seconds; a longer stall jumps by [`SNAP_SECONDS`]).
const MAX_FRAME: f64 = 0.25;
/// Most snapshots held.
const HISTORY: usize = 256;

/// Holds the recent snapshots and runs the display clock.
#[derive(Debug, Default)]
pub struct Interpolator {
    /// Oldest first; the oldest is at or before the clock.
    history: VecDeque<Arc<Snapshot>>,
    /// Wall-clock origin of the `f64` wall times.
    epoch: Option<Instant>,
    /// Wall time of the last arrival.
    arrived: Option<f64>,
    /// Mean time between arrivals (seconds).
    interval: f64,
    /// The largest recent lateness of an arrival behind the timeline (wall seconds,
    /// decaying over [`LATENESS_MEMORY`]).
    late: f64,
    /// Simulated seconds per wall second (0: paused).
    rate: f64,
    /// The snapshots' timeline: `simulation time − rate × wall time` of the earliest
    /// arrivals (an upper envelope: a snapshot can arrive late, never early).
    offset: Option<f64>,
    /// The display clock (simulation seconds) and the wall time it was advanced at.
    clock: Option<(f64, f64)>,
    /// The poses' buffer between frames ([`Poses`]).
    spare: Arc<Mutex<Vec<UnitPose>>>,
}

impl Interpolator {
    fn wall(&mut self, now: Instant) -> f64 {
        let epoch = *self.epoch.get_or_insert(now);
        now.saturating_duration_since(epoch).as_secs_f64()
    }

    /// Adds a newly published snapshot that arrived at `now`, from a simulation running at
    /// `rate` simulated seconds per wall second (0 while paused).
    #[expect(clippy::float_cmp, reason = "any change of rate re-anchors")]
    pub fn push(&mut self, snapshot: Arc<Snapshot>, now: Instant, rate: f64) {
        let wall = self.wall(now);
        let time = snapshot.tick.seconds();
        if self.history.back().is_some_and(|b| time < b.tick.seconds()) {
            // Time went back (a new state): start over.
            self.history.clear();
            self.clock = None;
            self.offset = None;
        }
        let since = self.arrived.map_or(0.0, |last| wall - last);
        if let Some(last) = self.arrived {
            let dt = (wall - last).clamp(INTERVAL_RANGE.0, INTERVAL_RANGE.1);
            if self.interval > 0.0 {
                self.interval += ARRIVAL_SMOOTHING * (dt - self.interval);
            } else {
                self.interval = dt;
            }
        }
        self.arrived = Some(wall);
        let rate = if rate.is_finite() { rate.max(0.0) } else { 0.0 };
        if rate != self.rate {
            self.offset = None;
            self.rate = rate;
        }
        let sample = time - rate * wall;
        self.offset = Some(match self.offset {
            Some(o) => {
                let o = o - TIMELINE_DECAY * rate * since;
                // Far below the timeline (a stall): start it again from here.
                if sample < o - SNAP_SECONDS * rate {
                    sample
                } else {
                    o.max(sample)
                }
            }
            None => sample,
        });
        let late = match self.offset {
            Some(o) if rate > 0.0 => (o - sample) / rate,
            _ => 0.0,
        };
        self.late = (self.late * (-since / LATENESS_MEMORY).exp()).max(late);
        self.history.push_back(snapshot);
        while self.history.len() > HISTORY {
            self.history.pop_front();
        }
    }

    /// The newest snapshot.
    pub fn latest(&self) -> Option<&Arc<Snapshot>> {
        self.history.back()
    }

    /// Simulated seconds per wall second of the last publish (0: paused).
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// How far behind the snapshots' timeline the view runs (wall seconds): one mean
    /// interval (the next snapshot must be there) plus the recent worst lateness.
    pub fn delay(&self) -> f64 {
        (self.interval + self.late + MIN_MARGIN).min(MAX_DELAY)
    }

    /// Advances the display clock to the frame at `now` (once per frame) and returns the
    /// simulation time shown.
    pub fn advance(&mut self, now: Instant) -> f64 {
        let wall = self.wall(now);
        let Some(newest) = self.history.back().map(|s| s.tick.seconds()) else {
            return 0.0;
        };
        let rate = self.rate;
        let target = match self.offset {
            Some(o) if rate > 0.0 => (o + rate * (wall - self.delay())).min(newest),
            _ => newest,
        };
        let time = match self.clock {
            Some((t, at)) if rate > 0.0 => {
                let dt = (wall - at).clamp(0.0, MAX_FRAME);
                // How far a step at the plain rate would leave the clock behind the target.
                let behind = (target - t) / rate - dt;
                if behind > SNAP_SECONDS {
                    target
                } else {
                    let k = 1.0 + (behind / CORRECTION_SECONDS).clamp(-MAX_SLOW_DOWN, MAX_SPEED_UP);
                    t + rate * dt * k
                }
            }
            // Paused: hold.
            Some((t, _)) => t,
            None => target,
        };
        let prev = self.clock.map_or(f64::NEG_INFINITY, |c| c.0);
        let time = time.max(prev).min(newest);
        self.clock = Some((time, wall));
        // Keep one snapshot at or before the clock.
        while self.history.len() > 2 && self.history[1].tick.seconds() <= time {
            self.history.pop_front();
        }
        time
    }

    /// The simulation time shown (the clock after the last [`Interpolator::advance`]; the
    /// newest snapshot's before the first).
    pub fn time(&self) -> f64 {
        match (self.clock, self.history.back()) {
            (Some((t, _)), _) => t,
            (None, Some(s)) => s.tick.seconds(),
            _ => 0.0,
        }
    }

    /// Poses of the newest snapshot's units at the shown time (in the buffer of the last
    /// frame's poses once those are dropped).
    pub fn poses(&self) -> Poses {
        let mut poses =
            std::mem::take(&mut *self.spare.lock().unwrap_or_else(PoisonError::into_inner));
        poses.clear();
        self.poses_into(&mut poses);
        Poses {
            poses,
            spare: Arc::clone(&self.spare),
        }
    }

    /// Appends the poses of the newest snapshot's units at the shown time to `out`.
    fn poses_into(&self, out: &mut Vec<UnitPose>) {
        let Some(newest) = self.history.back() else {
            return;
        };
        let t = self.time();
        let pair = self
            .history
            .iter()
            .zip(self.history.iter().skip(1))
            .find(|(_, b)| b.tick.seconds() >= t);
        match pair {
            Some((a, b)) => {
                let (ta, tb) = (a.tick.seconds(), b.tick.seconds());
                let f = if tb > ta { (t - ta) / (tb - ta) } else { 1.0 };
                interpolate_into(a, b, f, newest, out);
            }
            None => out.extend(newest.units.iter().map(UnitPose::of)),
        }
    }
}

#[cfg(test)]
mod tests;
