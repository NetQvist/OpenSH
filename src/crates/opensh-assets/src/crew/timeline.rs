//! A crew's timeline (`documentation/rendering/animation-crew.md`, "Crew figures"): what the
//! game told a crew, kept cheaply while nobody looks, and the crew brought up to the game's
//! time when it is drawn.
//!
//! The crew is a function of the game, never of the camera, and a crew that is not seen
//! (a room the player is not in, the bridge watch beyond the draw range) does no animation
//! work: the host records the game's cues every frame ([`CrewTimeline::record`]: a
//! comparison, a push when something changed), and only when the crew is drawn does it
//! catch up ([`CrewTimeline::catch_up`]) and pose it ([`CrewTimeline::pose`]).
//!
//! Catching up runs the figures' logic ([`CrewFigure::tick`]: graphs, clip timelines,
//! walks, turns; no clip sampling) on a fixed lattice of game time, [`CREW_TICK`] apart,
//! with each recorded cue applied at the first tick at or after it. A crew drawn every
//! frame runs the same ticks as one caught up after a while, so what is shown at a game
//! time does not depend on whether, how often or from where it was seen before. After
//! more than [`CREW_CATCH_UP`] unseen the men are put back into their stations instead
//! ([`CrewFigure::reset`]: graph state kept, the clip phased by the game clock, walks at
//! their ends): close to, but not the same as, what continuous play would show (the idle
//! branches' random picks and the clip changes are not replayed).
//!
//! Until the game knows the boat's crew (no living men per compartment in the cues: the
//! first frames of a mission, before the boat's crew is in the game's state) every seat
//! counts as manned; the first cues that know the crew place the men at once
//! ([`Walk::Unset`]), so nobody walks off a seat he never really had.

use super::*;

/// One logic tick of a crew (seconds of game time; *our choice*: reactions within a
/// tenth of a second; clips, turns and walks are shown between ticks).
pub const CREW_TICK: f64 = 0.1;
/// Longest unseen stretch a crew is caught up tick by tick (seconds of game time; *our
/// choice*: 1 200 ticks a man at most, well under a millisecond each).
pub const CREW_CATCH_UP: f64 = 120.0;

/// Work a crew did (for checks that an unseen crew does none).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CrewWork {
    /// Logic ticks run (whole crew).
    pub ticks: u64,
    /// Poses evaluated (whole crew).
    pub poses: u64,
}

/// What the game said at one time: the cues (states and that frame's events) and who
/// should be at his seat.
#[derive(Debug, Clone)]
struct Said {
    time: f64,
    cues: CrewCues,
    wanted: Vec<bool>,
}

/// A crew's record of the game's cues and how far its figures have been advanced.
#[derive(Debug, Clone, Default)]
pub struct CrewTimeline {
    /// The last tick run (index: time / [`CREW_TICK`]); `None` before the first record.
    ticked: Option<i64>,
    /// Cues recorded and not yet ticked, in time order.
    pending: VecDeque<Said>,
    /// The states in force at the last tick (events left out).
    held: Option<(CrewCues, Vec<bool>)>,
    /// The comparison key of the last recorded cues (to record changes only).
    last_key: Option<(CrewCues, Vec<bool>)>,
    /// A tick has applied cues that know the crew (living men per compartment).
    known: bool,
    work: CrewWork,
}

/// The tick at or before `time`.
fn tick_of(time: f64) -> i64 {
    (time / CREW_TICK).floor() as i64
}

/// The time of tick `k`.
fn tick_time(k: i64) -> f64 {
    k as f64 * CREW_TICK
}

/// The cues as the graphs read them: no mouth or line progress (they change every frame
/// while someone speaks), moods and the watched bearing rounded (they drift).
fn logical(c: &CrewCues) -> CrewCues {
    let mut c = c.clone();
    for s in &mut c.speaking {
        s.time = 0.0;
        s.duration = 0.0;
        s.mouth = MouthPose::REST;
    }
    c
}

/// The comparison key: [`logical`] with the drifting values rounded and events dropped.
fn key(c: &CrewCues) -> CrewCues {
    let mut k = states(c);
    for m in &mut k.moods {
        m.fatigue = (m.fatigue * 64.0).round();
        m.morale = (m.morale * 64.0).round();
    }
    if let Some(w) = k.watched.as_mut() {
        w.bearing = (w.bearing.to_degrees() * 2.0).round();
    }
    k
}

/// The states of `c`: its events left out.
fn states(c: &CrewCues) -> CrewCues {
    let mut s = logical(c);
    s.orders.clear();
    s.shock = None;
    s.collision = false;
    s.outcome = None;
    for v in &mut s.speaking {
        v.started = false;
    }
    s
}

/// Whether `c` carries events (one tick's worth).
fn has_events(c: &CrewCues) -> bool {
    !c.orders.is_empty()
        || c.shock.is_some()
        || c.collision
        || c.outcome.is_some()
        || c.speaking.iter().any(|s| s.started)
}

impl CrewTimeline {
    /// Work done so far.
    pub fn work(&self) -> CrewWork {
        self.work
    }

    /// Records the game's cues at `time` (every frame, seen or not): `wanted` says who
    /// should be at his seat ([`CrewSet::manned`]). Cheap: kept only when something the
    /// graphs read changed or an event came; older than [`CREW_CATCH_UP`] is dropped.
    pub fn record(&mut self, time: f64, cues: &CrewCues, wanted: &[bool]) {
        if !time.is_finite() {
            return;
        }
        if self.ticked.is_none() {
            self.ticked = Some(tick_of(time) - 1);
        }
        let k = (key(cues), wanted.to_vec());
        if has_events(cues) || self.last_key.as_ref() != Some(&k) {
            self.pending.push_back(Said {
                time,
                cues: logical(cues),
                wanted: wanted.to_vec(),
            });
            self.last_key = Some(k);
        }
        // What only a catch-up from too long ago would read (and that resets instead).
        while self.pending.len() > 1
            && self
                .pending
                .front()
                .is_some_and(|s| s.time < time - CREW_CATCH_UP - 1.0)
        {
            if let Some(s) = self.pending.pop_front() {
                self.held = Some((states(&s.cues), s.wanted));
            }
        }
    }

    /// Brings the crew up to the last tick at or before `time`: every tick since the last
    /// one runs the walks ([`CrewSet::walk`] with `seat` and `entry`) and the figures'
    /// logic ([`CrewSet::tick`], `values` for gun crews) under the cues recorded up to it.
    /// More than [`CREW_CATCH_UP`] behind, the figures are put back into their stations
    /// first ([`CrewFigure::reset`]). Voice lines said more than a second before `time`
    /// are dropped (nobody heard them).
    pub fn catch_up(
        &mut self,
        set: &mut CrewSet,
        time: f64,
        seat: impl Fn(&CrewFigure) -> Option<Vec3>,
        entry: Option<Vec3>,
        values: impl Fn(&CrewFigure) -> Option<f32>,
    ) {
        if !time.is_finite() {
            return;
        }
        let target = tick_of(time);
        let mut k = self.ticked.unwrap_or(target - 1);
        if tick_time(target - k) > CREW_CATCH_UP {
            for f in &mut set.figures {
                f.reset();
            }
            while self
                .pending
                .front()
                .is_some_and(|s| s.time <= tick_time(target))
            {
                if let Some(s) = self.pending.pop_front() {
                    self.known |= !s.cues.men.is_empty();
                    self.held = Some((states(&s.cues), s.wanted));
                }
            }
            k = target - 1;
        }
        while k < target {
            k += 1;
            let t = tick_time(k);
            let mut cues: Option<CrewCues> = None;
            let mut place = false;
            while self.pending.front().is_some_and(|s| s.time <= t) {
                let Some(s) = self.pending.pop_front() else {
                    break;
                };
                cues = Some(match cues.take() {
                    None => s.cues.clone(),
                    Some(mut acc) => {
                        // Several records in one tick: the latest states, every event.
                        let mut next = s.cues.clone();
                        acc.orders.append(&mut next.orders);
                        next.orders = acc.orders;
                        next.shock = match (acc.shock, next.shock) {
                            (Some(a), Some(b)) => Some(a.max(b)),
                            (a, b) => a.or(b),
                        };
                        next.collision |= acc.collision;
                        next.outcome = next.outcome.or(acc.outcome);
                        for v in &mut next.speaking {
                            v.started |= acc
                                .speaking
                                .iter()
                                .any(|a| a.station == v.station && a.started);
                        }
                        next
                    }
                });
                if !self.known && !s.cues.men.is_empty() {
                    // The crew is known now: the men are where it has them, not walking.
                    self.known = true;
                    place = true;
                }
                self.held = Some((states(&s.cues), s.wanted));
            }
            if place {
                for f in &mut set.figures {
                    f.walk = Walk::Unset;
                }
            }
            let (held, wanted) = self.held.clone().unwrap_or_default();
            let cues = cues.unwrap_or(held);
            let wanted = if wanted.is_empty() {
                vec![true; set.figures.len()]
            } else {
                wanted
            };
            set.walk(CREW_TICK, &wanted, &seat, entry);
            set.tick(t, &cues, &values);
            if t < time - 1.0 {
                for f in &mut set.figures {
                    f.said.clear();
                }
            }
            self.work.ticks += 1;
        }
        self.ticked = Some(target);
    }

    /// Poses the crew at `time` ([`CrewSet::pose`]; `cues`: this frame's, for the faces).
    pub fn pose(&mut self, set: &mut CrewSet, time: f64, cues: &CrewCues) {
        set.pose(time, cues);
        self.work.poses += 1;
    }
}
