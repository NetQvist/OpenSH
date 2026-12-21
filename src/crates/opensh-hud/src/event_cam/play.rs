//! The event camera driven by the data's shots ([`EventScript`]): which event starts which
//! shot, who may cut whom (priority), where the subject's frame is, and the camera's
//! position and look at a time. Used when the set has `EventCamera.dat`; without it the
//! torpedo-only fallback shots of the parent module run.
//!
//! Every gate that starts or ends a shot is a pure function of positions here
//! ([`target_pass`], [`impact_view`], [`sink_shot_due`], [`near_charges`],
//! [`plane_firing`], [`out_of_range`]); [`EventCam`] feeds them the published snapshots
//! and events.

use super::*;
use script::{EventShot, Follow, event};

/// The gameplay range the event range is cut from (m): 6,000 m (*reference*). OpenSH has
/// no setting for it yet; a setting would feed [`event_range`].
pub const GAMEPLAY_RANGE_DEFAULT_M: f64 = 6000.0;
/// How much shorter than the gameplay range the event range is (m, *reference*).
pub const EVENT_RANGE_MARGIN_M: f64 = 2000.0;
/// The event range of a gameplay range (m): other units' events farther from the player's
/// boat start no shot, and a running shot ends at once when the boat is farther than this
/// from its subject or its look-at point.
pub const fn event_range(gameplay_range: f64) -> f64 {
    gameplay_range - EVENT_RANGE_MARGIN_M
}
/// The event range with the default gameplay range: 4,000 m.
pub const EVENT_RANGE_M: f64 = event_range(GAMEPLAY_RANGE_DEFAULT_M);
/// Seconds after the launch when the running shot takes over from the launch shot: the
/// observed cut (`SHOTS[0].start_s`).
pub const CRUISE_AFTER_S: f64 = SHOTS[0].start_s;
/// A player's torpedo coming within this distance (m) of the ship it was aimed at raises
/// its target-pass shot, once (*reference*).
pub const TARGET_PASS_M: f64 = 200.0;
/// A torpedo ending within this distance (m) of the ship it was aimed at shows an impact
/// view; farther away, none (*reference*).
pub const IMPACT_VIEW_M: f64 = 200.0;
/// A lost ship's sinking shot starts once her reference point is more than this far (m)
/// below the sea level (*reference*).
pub const SINK_SHOT_DEPTH_M: f64 = 7.0;
/// A depth charge coming within this distance (m) of the player's boat raises the depth
/// charge shot, once per charge (*reference*).
pub const CHARGE_NEAR_M: f64 = 55.0;
/// A charge seen in the last snapshot within this horizontal distance (m) of one now is the
/// same charge (*ours*: the snapshot gives charges no names; they sink straight down, and
/// no two of a pattern fall this close).
pub const CHARGE_SAME_M: f64 = 3.0;
/// The plane-explosion shot ends this long (s) after the plane reaches the sea
/// (*reference*).
pub const PLANE_END_AFTER_SEA_S: f64 = 4.0;
/// An aircraft's store target within this angle (degrees) of its heading, and within its
/// reach ([`store_reach`]), raises the plane-firing shot (*reference*).
pub const PLANE_FIRING_CONE_DEG: f64 = 15.0;
/// A boat's calm-water height (metres) below which it counts as dived for the
/// end-of-mission shot (*ours*).
pub const DIVED_BELOW_M: f64 = -3.0;

/// What a shot is fixed to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Subject {
    /// A unit; the frame's heading is the unit's plus `yaw`.
    Unit { id: UnitId, yaw: f64 },
    /// A fixed point in the world (a depth charge near the boat) with a heading.
    Fixed { position: DVec3, heading: f64 },
}

/// The running event shot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Active {
    /// Index into the script's shots.
    pub shot: usize,
    /// Simulation time it started.
    pub started: f64,
    pub subject: Subject,
    /// The subject's last known pose (mission frame position, heading), for when its unit
    /// leaves the frame's poses.
    pub last: (DVec3, f64),
    /// For a torpedo shot (launch, run, target pass): the torpedo.
    pub torpedo: Option<UnitId>,
    /// The shot is mirrored across the subject's length axis (the target pass on the
    /// ship's right: the data holds the left-hand shot only).
    pub mirror: bool,
    /// The shot ends at this time whatever its life (the plane explosion after the plane
    /// reached the sea).
    pub ends_at: Option<f64>,
}

/// Ahead and starboard axes of a heading, as [`shots::axes`].
fn frame(heading: f64) -> (DVec3, DVec3) {
    shots::axes(heading)
}

/// The target pass: `Some(right)` when a torpedo at `torpedo` is strictly within
/// [`TARGET_PASS_M`] of the aimed ship's reference point `ship` (heading `ship_heading`),
/// `right` when it is on the ship's starboard side of her length axis.
pub fn target_pass(torpedo: DVec3, ship: DVec3, ship_heading: f64) -> Option<bool> {
    let rel = torpedo - ship;
    if rel.length_squared() >= TARGET_PASS_M * TARGET_PASS_M {
        return None;
    }
    Some(rel.dot(frame(ship_heading).1) >= 0.0)
}

/// The impact view of a torpedo ending at `end` with its aimed ship at `ship` on
/// `ship_heading`: front or back by the sign of the end point along her length axis, left
/// or right by its sign across; `None` when the end is not strictly within
/// [`IMPACT_VIEW_M`] of her.
pub fn impact_view(end: DVec3, ship: DVec3, ship_heading: f64) -> Option<i32> {
    let rel = end - ship;
    if rel.length_squared() >= IMPACT_VIEW_M * IMPACT_VIEW_M {
        return None;
    }
    let (ahead, right) = frame(ship_heading);
    Some(match (rel.dot(ahead) >= 0.0, rel.dot(right) >= 0.0) {
        (true, false) => event::IMPACT_FRONT_LEFT,
        (true, true) => event::IMPACT_FRONT_RIGHT,
        (false, false) => event::IMPACT_BACK_LEFT,
        (false, true) => event::IMPACT_BACK_RIGHT,
    })
}

/// Whether a lost ship whose reference point is `calm_height` m above the calm sea (her
/// height without the wave heave) is deep enough for her sinking shot: more than
/// [`SINK_SHOT_DEPTH_M`] under.
pub fn sink_shot_due(calm_height: f64) -> bool {
    calm_height < -SINK_SHOT_DEPTH_M
}

/// The depth charges near the player's boat: `raised` are the charges whose shot was
/// raised (their positions in the last snapshot), `charges` the charges now, `boat` the
/// boat's position. Returns the raised charges' positions now (a raised charge gone from
/// the water is dropped) and the first charge newly strictly within [`CHARGE_NEAR_M`] of
/// the boat, whose shot is due.
pub fn near_charges(
    raised: &[DVec3],
    charges: &[DVec3],
    boat: DVec3,
) -> (Vec<DVec3>, Option<DVec3>) {
    let same = |a: DVec3, b: DVec3| {
        let (dx, dz) = (a.x - b.x, a.z - b.z);
        dx * dx + dz * dz < CHARGE_SAME_M * CHARGE_SAME_M
    };
    let mut now = Vec::new();
    let mut due = None;
    for &c in charges {
        if raised.iter().any(|&r| same(r, c)) {
            now.push(c);
        } else if (c - boat).length_squared() < CHARGE_NEAR_M * CHARGE_NEAR_M {
            now.push(c);
            due = due.or(Some(c));
        }
    }
    (now, due)
}

/// How far ahead (m, over the sea) a store let go now from `height` m at `speed` m/s
/// comes down: level flight, no drag (*ours*: the published state carries no store
/// ranges).
pub fn store_reach(height: f64, speed: f64) -> f64 {
    speed.max(0.0) * (2.0 * height.max(0.0) / opensh_sim::physics::model::G).sqrt()
}

/// Whether an aircraft at `aircraft` on `heading` with a store `reach` (m) has its store
/// target `target` within that reach (over the sea) and within [`PLANE_FIRING_CONE_DEG`]
/// of its heading.
pub fn plane_firing(aircraft: DVec3, heading: f64, reach: f64, target: DVec3) -> bool {
    let to = DVec3::new(target.x - aircraft.x, 0.0, target.z - aircraft.z);
    let d = to.length();
    if d > reach {
        return false;
    }
    if d < 1e-6 {
        return true;
    }
    let (ahead, _) = frame(heading);
    ahead.dot(to / d) >= PLANE_FIRING_CONE_DEG.to_radians().cos()
}

/// Whether a shot ends at once: the boat at `boat` is farther than `range` from the
/// shot's `subject` or its look-at point `target`.
pub fn out_of_range(boat: DVec3, subject: DVec3, target: DVec3, range: f64) -> bool {
    let r2 = range * range;
    (subject - boat).length_squared() > r2 || (target - boat).length_squared() > r2
}

impl EventCam {
    /// Takes the data's shots (`None`: the fallback torpedo shots).
    pub fn set_script(&mut self, script: Option<EventScript>) {
        self.script = script.map(std::sync::Arc::new);
        self.active = None;
    }

    /// The event number of the running shot.
    pub fn event(&self) -> Option<i32> {
        let a = self.active?;
        Some(self.script.as_ref()?.shots[a.shot].event)
    }

    /// The running shot is mirrored ([`Active::mirror`]).
    pub fn mirrored(&self) -> bool {
        self.active.is_some_and(|a| a.mirror)
    }

    pub(super) fn scripted(&self) -> bool {
        self.script.is_some()
    }

    /// Starts the shot of `event` on `subject` at `now` when it may cut the running one.
    /// `at` is the subject's pose now.
    pub(super) fn start(
        &mut self,
        event: i32,
        subject: Subject,
        at: (DVec3, f64),
        now: f64,
        torpedo: Option<UnitId>,
    ) -> bool {
        self.start_mirrored(event, subject, at, now, torpedo, false)
    }

    /// [`Self::start`] with the shot mirrored across the subject's length axis.
    fn start_mirrored(
        &mut self,
        event: i32,
        subject: Subject,
        at: (DVec3, f64),
        now: f64,
        torpedo: Option<UnitId>,
        mirror: bool,
    ) -> bool {
        let Some(script) = self.script.as_ref().filter(|_| self.enabled) else {
            return false;
        };
        let Some(i) = script.shots.iter().position(|s| s.event == event) else {
            return false;
        };
        let new = &script.shots[i];
        let candidate = Active {
            shot: i,
            started: now,
            subject,
            last: at,
            torpedo,
            mirror,
            ends_at: None,
        };
        // A shot out of the event range would end at once ([`Self::scripted_observe`]):
        // it does not start, and the running shot keeps the picture.
        if let Some(boat) = self.boat {
            let (_, target) = scripted_view(new, &candidate, at, 0.0, &|_, _| 0.0);
            if out_of_range(boat, at.0, target, EVENT_RANGE_M) {
                return false;
            }
        }
        if let Some(a) = self.active {
            let cur = &script.shots[a.shot];
            let over = now - a.started >= cur.life;
            let same = a.shot == i && a.subject == subject;
            let wins =
                new.priority > cur.priority || (new.priority == cur.priority && new.interrupt_same);
            if !over && (same || !wins) {
                return false;
            }
        }
        self.active = Some(candidate);
        self.last = None;
        true
    }

    /// Events the shots answer, besides the player's torpedoes (`on_events`).
    pub(super) fn scripted_event(&mut self, kind: &SimEventKind, now: f64, snapshot: &Snapshot) {
        let player = snapshot.player.as_ref().and_then(|p| snapshot.unit(p.id));
        let near = |p: DVec3| player.is_none_or(|u| (u.position - p).length() <= EVENT_RANGE_M);
        let unit_subject = |id: UnitId, yaw: f64| {
            snapshot
                .unit(id)
                .map(|u| (Subject::Unit { id, yaw }, (u.position, u.heading + yaw)))
        };
        match kind {
            SimEventKind::Sunk { unit } if Some(*unit) != player.map(|p| p.id) => {
                // The shot waits until the hull is deep enough ([`Self::scripted_sinking`]).
                if let Some(u) = snapshot.unit(*unit)
                    && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine)
                    && near(u.position)
                    && !self.sinking_due.contains(unit)
                {
                    self.sinking_due.push(*unit);
                }
            }
            SimEventKind::DepthChargeLaunched {
                escort, position, ..
            } if near(*position) => {
                if let Some((s, at)) = unit_subject(*escort, 0.0) {
                    self.start(event::DEPTH_CHARGES_LAUNCH, s, at, now, None);
                }
            }
            // The plane's explosion: shot down while above the water (one already in the
            // sea raises nothing).
            SimEventKind::AircraftDestroyed { unit, .. } => {
                if let Some(u) = snapshot.unit(*unit)
                    && u.position.y > 0.0
                    && near(u.position)
                    && let Some((s, at)) = unit_subject(*unit, 0.0)
                {
                    self.start(event::PLANE_DAMAGED, s, at, now, None);
                }
            }
            SimEventKind::AircraftCrashed { unit, .. } => self.plane_in_sea(*unit, now),
            SimEventKind::AircraftAttacking { aircraft, target } => {
                self.attacks.retain(|a| a.0 != *aircraft);
                self.attacks.push((*aircraft, *target));
                self.plane_fired.retain(|a| a != aircraft);
                if Some(*target) == player.map(|p| p.id)
                    && let Some((s, at)) = unit_subject(*aircraft, 0.0)
                {
                    self.start(event::PLANE_CRUISE, s, at, now, None);
                }
            }
            // A store let go: its target was in reach (the gate in
            // [`Self::scripted_plane_firing`] may not have seen it, an aircraft torpedo's
            // run being longer than the store's fall); raised once per attack.
            SimEventKind::StoreReleased { aircraft, position } if near(*position) => {
                self.raise_plane_firing(*aircraft, now, snapshot);
            }
            SimEventKind::MissionStatusChanged { status } => {
                use opensh_sim::mission::script::MissionStatus;
                if matches!(status, MissionStatus::Failed | MissionStatus::BoatLost)
                    && let Some(u) = player
                    && let Some((s, at)) = unit_subject(u.id, 0.0)
                {
                    let ev = if u.position.y - u.heave < DIVED_BELOW_M {
                        event::END_MISSION_UNDERWATER
                    } else {
                        event::END_MISSION_SURFACE
                    };
                    self.start(ev, s, at, now, None);
                }
            }
            _ => {}
        }
    }

    /// The plane of a running plane-explosion shot reached the sea at `now`: the shot ends
    /// [`PLANE_END_AFTER_SEA_S`] later.
    fn plane_in_sea(&mut self, unit: UnitId, now: f64) {
        let Some(script) = self.script.as_ref() else {
            return;
        };
        if let Some(a) = self.active.as_mut()
            && script.shots[a.shot].event == event::PLANE_DAMAGED
            && matches!(a.subject, Subject::Unit { id, .. } if id == unit)
            && a.ends_at.is_none()
        {
            a.ends_at = Some(now + PLANE_END_AFTER_SEA_S);
        }
    }

    /// Raises the plane-firing shot of `aircraft`, once per attack.
    fn raise_plane_firing(&mut self, aircraft: UnitId, now: f64, snapshot: &Snapshot) {
        if self.plane_fired.contains(&aircraft) {
            return;
        }
        self.plane_fired.push(aircraft);
        if let Some(u) = snapshot.unit(aircraft) {
            let s = Subject::Unit {
                id: aircraft,
                yaw: 0.0,
            };
            self.start(
                event::PLANE_FIRE_BOMB,
                s,
                (u.position, u.heading),
                now,
                None,
            );
        }
    }

    /// The player's torpedo left its tube: the launch shot on the boat, frame along the
    /// launch course, on the side the tube is.
    pub(super) fn scripted_launch(
        &mut self,
        shooter: UnitId,
        torpedo: UnitId,
        now: f64,
        snapshot: &Snapshot,
    ) {
        let (Some(b), Some(t)) = (snapshot.unit(shooter), snapshot.unit(torpedo)) else {
            return;
        };
        let (_, right) = shots::axes(t.heading);
        let side = (t.position - b.position).dot(right);
        let ev = if side >= 0.0 {
            event::TORPEDO_LAUNCH_RIGHT
        } else {
            event::TORPEDO_LAUNCH_LEFT
        };
        let yaw = t.heading - b.heading;
        if self.start(
            ev,
            Subject::Unit { id: shooter, yaw },
            (b.position, t.heading),
            now,
            Some(torpedo),
        ) {
            self.launch_shake = None;
        }
        self.cruise_due = Some((torpedo, now + CRUISE_AFTER_S));
    }

    /// The torpedo's run shot ([`event::TORPEDO_CRUISE`]).
    pub(super) fn scripted_cruise(&mut self, torpedo: UnitId, now: f64, snapshot: &Snapshot) {
        if let Some(u) = snapshot.unit(torpedo)
            && u.alive
        {
            self.start(
                event::TORPEDO_CRUISE,
                Subject::Unit {
                    id: torpedo,
                    yaw: 0.0,
                },
                (u.position, u.heading),
                now,
                Some(torpedo),
            );
        }
    }

    /// The player's `torpedo` ended at `position` with a blast (a hit or an early
    /// detonation): the impact view by where the end lies against the ship it was aimed at
    /// ([`impact_view`]), with that ship as the subject; none without an aimed ship in the
    /// snapshot or when the end is farther from her.
    pub(super) fn scripted_impact(
        &mut self,
        torpedo: UnitId,
        position: DVec3,
        now: f64,
        snapshot: &Snapshot,
    ) {
        let Some(&(_, ship)) = self.aimed.iter().find(|a| a.0 == torpedo) else {
            return;
        };
        let Some(u) = snapshot.unit(ship) else {
            return;
        };
        if let Some(ev) = impact_view(position, u.position, u.heading) {
            let subject = Subject::Unit { id: ship, yaw: 0.0 };
            self.start(ev, subject, (u.position, u.heading), now, None);
        }
    }

    /// Starts the sinking shot of each lost ship whose reference point has gone deep
    /// enough ([`sink_shot_due`]), once; a ship that left the frame is forgotten.
    fn scripted_sinking(&mut self, snapshot: &Snapshot, now: f64) {
        let due = std::mem::take(&mut self.sinking_due);
        for id in due {
            let Some(u) = snapshot.unit(id) else { continue };
            if !sink_shot_due(u.position.y - u.heave) {
                self.sinking_due.push(id);
                continue;
            }
            let s = Subject::Unit { id, yaw: 0.0 };
            self.start(event::SHIP_SINK, s, (u.position, u.heading), now, None);
        }
    }

    /// Raises the target-pass shot of each of the player's torpedoes now within
    /// [`TARGET_PASS_M`] of its aimed ship, once per torpedo: on the torpedo, mirrored when
    /// it is on the ship's right.
    fn scripted_target_pass(&mut self, snapshot: &Snapshot, now: f64) {
        let aimed = self.aimed.clone();
        for (torpedo, ship) in aimed {
            if self.passed.contains(&torpedo) {
                continue;
            }
            let (Some(t), Some(s)) = (snapshot.unit(torpedo), snapshot.unit(ship)) else {
                continue;
            };
            let Some(right) = target_pass(t.position, s.position, s.heading) else {
                continue;
            };
            self.passed.push(torpedo);
            let subject = Subject::Unit {
                id: torpedo,
                yaw: 0.0,
            };
            self.start_mirrored(
                event::TORPEDO_TARGET_LEFT,
                subject,
                (t.position, t.heading),
                now,
                Some(torpedo),
                right,
            );
        }
    }

    /// Raises the depth-charge shot for a charge newly near the player's boat
    /// ([`near_charges`]), fixed where the charge is, in the boat's heading.
    fn scripted_charges(&mut self, snapshot: &Snapshot, now: f64) {
        let Some(boat) = snapshot.player.as_ref().and_then(|p| snapshot.unit(p.id)) else {
            return;
        };
        let charges: Vec<DVec3> = snapshot.depth_charges.iter().map(|c| c.position).collect();
        let (raised, due) = near_charges(&self.charges_near, &charges, boat.position);
        self.charges_near = raised;
        if let Some(position) = due {
            let heading = boat.heading;
            let s = Subject::Fixed { position, heading };
            self.start(event::DEPTH_CHARGE, s, (position, heading), now, None);
        }
    }

    /// Raises the plane-firing shot of each attacking aircraft whose target lies within
    /// its store's reach and cone ([`plane_firing`]).
    fn scripted_plane_firing(&mut self, snapshot: &Snapshot, now: f64) {
        let player = snapshot.player.as_ref().and_then(|p| snapshot.unit(p.id));
        self.attacks
            .retain(|a| snapshot.unit(a.0).is_some_and(|u| u.alive));
        let attacks = self.attacks.clone();
        for (aircraft, target) in attacks {
            let (Some(a), Some(t)) = (snapshot.unit(aircraft), snapshot.unit(target)) else {
                continue;
            };
            let near = player.is_none_or(|u| (u.position - a.position).length() <= EVENT_RANGE_M);
            let reach = store_reach(a.position.y, a.speed);
            if near && plane_firing(a.position, a.heading, reach, t.position) {
                self.raise_plane_firing(aircraft, now, snapshot);
            }
        }
    }

    /// Follows the running shot's subject and ends it when its life is spent, its torpedo
    /// is gone, its end time has come or the boat is out of the event range; starts the
    /// due shots.
    pub(super) fn scripted_observe(&mut self, snapshot: &Snapshot, now: f64) {
        if let Some((torpedo, at)) = self.cruise_due
            && now >= at
        {
            self.cruise_due = None;
            self.scripted_cruise(torpedo, now, snapshot);
        }
        self.scripted_sinking(snapshot, now);
        self.scripted_target_pass(snapshot, now);
        self.scripted_charges(snapshot, now);
        self.scripted_plane_firing(snapshot, now);
        let Some(script) = self.script.clone() else {
            return;
        };
        let Some(mut a) = self.active else { return };
        let shot = &script.shots[a.shot];
        if let Subject::Unit { id, yaw } = a.subject
            && let Some(u) = snapshot.unit(id)
        {
            a.last = (u.position, u.heading + yaw);
            // The plane reached the sea (the event may have come in an earlier batch).
            if shot.event == event::PLANE_DAMAGED && u.position.y <= 0.0 && a.ends_at.is_none() {
                a.ends_at = Some(now + PLANE_END_AFTER_SEA_S);
            }
        }
        let torpedo_shot = matches!(
            shot.event,
            event::TORPEDO_CRUISE | event::TORPEDO_TARGET_LEFT
        );
        let torpedo_gone = torpedo_shot
            && a.torpedo
                .is_some_and(|t| !self.running.iter().any(|r| r.0 == t));
        let t = now - a.started;
        let calm = |_: f64, _: f64| 0.0;
        let (eye, target) = scripted_view(shot, &a, a.last, t, &calm);
        let range = snapshot
            .player
            .as_ref()
            .and_then(|p| snapshot.unit(p.id))
            .is_some_and(|b| out_of_range(b.position, a.last.0, target, EVENT_RANGE_M));
        if t >= shot.life || torpedo_gone || a.ends_at.is_some_and(|e| now >= e) || range {
            self.active = None;
            self.focused = false;
            return;
        }
        // The launch shots: a torpedo passing close to the camera shakes it.
        if matches!(
            shot.event,
            event::TORPEDO_LAUNCH_LEFT | event::TORPEDO_LAUNCH_RIGHT
        ) && self.launch_shake.is_none()
            && let Some(torpedo) = a.torpedo.and_then(|id| snapshot.unit(id))
            && launch_shake_due(eye, torpedo.position)
        {
            self.launch_shake = Some((now, Shake::weights(shake_seed(now, a.torpedo))));
        }
        self.active = Some(a);
    }

    /// The scripted shot's camera at `time`.
    pub(super) fn scripted_camera(
        &self,
        time: f64,
        poses: &[UnitPose],
        origin: DVec3,
        sea: &dyn Fn(f64, f64) -> f64,
    ) -> Option<Camera> {
        let a = self.active?;
        let script = self.script.as_ref()?;
        let shot = &script.shots[a.shot];
        let pose = match a.subject {
            Subject::Unit { id, yaw } => opensh_sim::pose::pose_in(poses, id)
                .map_or(a.last, |p| (p.position, p.heading + yaw)),
            Subject::Fixed { position, heading } => (position, heading),
        };
        let t = (time - a.started).max(0.0);
        let (eye, mut target) = scripted_view(shot, &a, pose, t, sea);
        if event::is_impact(shot.event)
            && let Some(impact) = self.impact
        {
            let weights = Shake::weights(shake_seed(a.started, None));
            target = shaken(eye, target, impact.swing(time - a.started, weights));
        }
        target = self.launch_shaken(eye, target, time);
        let local = |p: DVec3| -> Vec3 { (p - origin).as_vec3() };
        Some(Camera::look_at(
            local(eye),
            local(target),
            FOV_Y_DEG.to_radians(),
            0.1,
            20_000.0,
        ))
    }

    /// The impact shot's start (for the blur), when one runs.
    pub(super) fn scripted_impact_start(&self) -> Option<f64> {
        let a = self.active?;
        event::is_impact(self.script.as_ref()?.shots[a.shot].event).then_some(a.started)
    }
}

/// The running shot's (eye, look-at) `t` s after its start for its subject at `pose`,
/// mirrored as the shot is, the eye kept under the sea (`sea`) with an under-water
/// subject.
fn scripted_view(
    shot: &EventShot,
    a: &Active,
    (position, heading): (DVec3, f64),
    t: f64,
    sea: &dyn Fn(f64, f64) -> f64,
) -> (DVec3, DVec3) {
    let (mut eye, target) = shot_look_mirrored(shot, position, heading, t, a.mirror);
    // Under water with the subject: not through the surface.
    if position.y < sea(position.x, position.z) - 0.3 {
        eye.y = eye.y.min(sea(eye.x, eye.z) - UNDER_SURFACE_M);
    }
    (eye, target)
}

/// A path point in the world: the subject's pose carries the frame, the follow flags say
/// which of its axes count; `mirror` flips the subject frame's starboard axis.
fn world(local: DVec3, f: &Follow, position: DVec3, heading: f64, mirror: bool) -> DVec3 {
    let (ahead, right) = shots::axes(if f.yaw { heading } else { 0.0 });
    let x = if mirror { -local.x } else { local.x };
    let rotated = right * x + ahead * local.z;
    let pick = |follow: bool, subject: f64, default: f64| if follow { subject } else { default };
    DVec3::new(
        pick(f.translate[0], position.x, f.default.x) + rotated.x,
        pick(f.translate[1], position.y, f.default.y) + local.y,
        pick(f.translate[2], position.z, f.default.z) + rotated.z,
    )
}

/// The shot's (eye, look-at) `t` seconds after its start for a subject at `position`
/// with `heading`, mission frame.
pub fn shot_look(shot: &EventShot, position: DVec3, heading: f64, t: f64) -> (DVec3, DVec3) {
    shot_look_mirrored(shot, position, heading, t, false)
}

/// [`shot_look`] with the shot mirrored across the subject's length axis when `mirror`.
pub fn shot_look_mirrored(
    shot: &EventShot,
    position: DVec3,
    heading: f64,
    t: f64,
    mirror: bool,
) -> (DVec3, DVec3) {
    let eye = shot.camera.at(t).map_or(position, |p| {
        world(p, &shot.camera_follow, position, heading, mirror)
    });
    let target = shot.target.at(t).map_or(position, |p| {
        world(p, &shot.target_follow, position, heading, mirror)
    });
    if (target - eye).length() < 0.05 {
        let (ahead, _) = shots::axes(heading);
        return (eye, eye + ahead);
    }
    (eye, target)
}
