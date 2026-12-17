//! The event camera driven by the data's shots ([`EventScript`]): which event starts which
//! shot, who may cut whom (priority), where the subject's frame is, and the camera's
//! position and look at a time. Used when the set has `EventCamera.dat`; without it the
//! torpedo-only fallback shots of the parent module run.

use super::*;
use script::{EventShot, Follow, event};

/// How far from the player's boat (metres) events of other units start a shot. *Guess*:
/// the data has no range; the shots look at things the crew could see or hear.
pub const EVENT_RANGE_M: f64 = 4000.0;
/// Seconds after the launch when the running shot takes over from the launch shot: the
/// observed cut (`SHOTS[0].start_s`).
pub const CRUISE_AFTER_S: f64 = SHOTS[0].start_s;
/// How far under the sea (a share of the hull's length, at least [`SINK_SHOT_MIN_M`]) a
/// lost ship's reference point is when her sinking shot starts: the deck about awash.
/// twoteam/behaviour_spec_two_team.md 7.5 (A: "starts once the ship is a little under");
/// the depth is *our guess*.
pub const SINK_SHOT_DEPTH_SHARE: f64 = 0.02;
/// Smallest depth (m) for [`SINK_SHOT_DEPTH_SHARE`] (*guess*).
pub const SINK_SHOT_MIN_M: f64 = 2.0;
/// Longest wait (s) after the loss for the hull to go under before the shot starts
/// anyway (a hull that settles only slowly, or stays level; *guess*).
pub const SINK_SHOT_MAX_WAIT_S: f64 = 240.0;
/// A boat's calm-water height (metres) below which it counts as dived for the
/// end-of-mission shot (*ours*).
pub const DIVED_BELOW_M: f64 = -3.0;

/// What a shot is fixed to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Subject {
    /// A unit; the frame's heading is the unit's plus `yaw`.
    Unit { id: UnitId, yaw: f64 },
    /// A fixed point in the world (a depth charge's blast) with a heading.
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
    /// For a torpedo cruise shot: the torpedo.
    pub torpedo: Option<UnitId>,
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
        let Some(script) = self.script.as_ref().filter(|_| self.enabled) else {
            return false;
        };
        let Some(i) = script.shots.iter().position(|s| s.event == event) else {
            return false;
        };
        let new = &script.shots[i];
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
        self.active = Some(Active {
            shot: i,
            started: now,
            subject,
            last: at,
            torpedo,
        });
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
                // The shot waits until the hull goes under ([`Self::scripted_sinking`]).
                if let Some(u) = snapshot.unit(*unit)
                    && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine)
                    && near(u.position)
                    && self.scripted()
                {
                    self.sinking_due.push((*unit, now));
                }
            }
            SimEventKind::DepthChargeLaunched {
                escort, position, ..
            } if near(*position) => {
                if let Some((s, at)) = unit_subject(*escort, 0.0) {
                    self.start(event::DEPTH_CHARGES_LAUNCH, s, at, now, None);
                }
            }
            SimEventKind::DepthChargeDetonated { position, .. } if near(*position) => {
                let heading = player.map_or(0.0, |p| p.heading);
                let s = Subject::Fixed {
                    position: *position,
                    heading,
                };
                self.start(event::DEPTH_CHARGE, s, (*position, heading), now, None);
            }
            SimEventKind::AircraftDamaged { unit, .. } => {
                if let Some(u) = snapshot.unit(*unit)
                    && near(u.position)
                    && let Some((s, at)) = unit_subject(*unit, 0.0)
                {
                    self.start(event::PLANE_DAMAGED, s, at, now, None);
                }
            }
            SimEventKind::StoreReleased { aircraft, position } if near(*position) => {
                if let Some((s, at)) = unit_subject(*aircraft, 0.0) {
                    self.start(event::PLANE_FIRE_BOMB, s, at, now, None);
                }
            }
            SimEventKind::AircraftAttacking { aircraft, target }
                if Some(*target) == player.map(|p| p.id) =>
            {
                if let Some((s, at)) = unit_subject(*aircraft, 0.0) {
                    self.start(event::PLANE_CRUISE, s, at, now, None);
                }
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
        self.start(
            ev,
            Subject::Unit { id: shooter, yaw },
            (b.position, t.heading),
            now,
            Some(torpedo),
        );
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

    /// The player's torpedo hit `target` at `position`.
    pub(super) fn scripted_impact(
        &mut self,
        target: UnitId,
        position: DVec3,
        heading: f64,
        now: f64,
        snapshot: &Snapshot,
    ) {
        let (subject, at) = match snapshot.unit(target) {
            Some(u) => (
                Subject::Unit {
                    id: target,
                    yaw: 0.0,
                },
                (u.position, u.heading),
            ),
            None => (Subject::Fixed { position, heading }, (position, heading)),
        };
        let (ahead, right) = shots::axes(at.1);
        let rel = position - at.0;
        let ev = match (rel.dot(ahead) >= 0.0, rel.dot(right) >= 0.0) {
            (true, false) => event::IMPACT_FRONT_LEFT,
            (true, true) => event::IMPACT_FRONT_RIGHT,
            (false, false) => event::IMPACT_BACK_LEFT,
            (false, true) => event::IMPACT_BACK_RIGHT,
        };
        self.start(ev, subject, at, now, None);
    }

    /// Starts the sinking shot of each lost ship whose deck has gone about awash (or whose
    /// wait ran out); a ship that left the frame is forgotten.
    fn scripted_sinking(&mut self, snapshot: &Snapshot, now: f64) {
        let due = std::mem::take(&mut self.sinking_due);
        for (id, lost) in due {
            let Some(u) = snapshot.unit(id) else { continue };
            let under =
                u.position.y - u.heave <= -(SINK_SHOT_DEPTH_SHARE * u.length).max(SINK_SHOT_MIN_M);
            if !(under || now - lost >= SINK_SHOT_MAX_WAIT_S) {
                self.sinking_due.push((id, lost));
                continue;
            }
            let s = Subject::Unit { id, yaw: 0.0 };
            if !self.start(event::SHIP_SINK, s, (u.position, u.heading), now, None) {
                // A shot of a higher priority runs: try again until the wait ends.
                if now - lost < SINK_SHOT_MAX_WAIT_S {
                    self.sinking_due.push((id, lost));
                }
            }
        }
    }

    /// Follows the running shot's subject and ends it when its life is spent or its
    /// torpedo is gone; starts the due cruise shot.
    pub(super) fn scripted_observe(&mut self, snapshot: &Snapshot, now: f64) {
        if let Some((torpedo, at)) = self.cruise_due
            && now >= at
        {
            self.cruise_due = None;
            self.scripted_cruise(torpedo, now, snapshot);
        }
        self.scripted_sinking(snapshot, now);
        let Some(script) = self.script.clone() else {
            return;
        };
        let Some(mut a) = self.active else { return };
        let shot = &script.shots[a.shot];
        let torpedo_gone = a.shot_is(&script, event::TORPEDO_CRUISE)
            && a.torpedo
                .is_some_and(|t| !self.running.iter().any(|r| r.0 == t));
        if now - a.started >= shot.life || torpedo_gone {
            self.active = None;
            self.focused = false;
            return;
        }
        if let Subject::Unit { id, yaw } = a.subject
            && let Some(u) = snapshot.unit(id)
        {
            a.last = (u.position, u.heading + yaw);
            self.active = Some(a);
        }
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
        let (position, heading) = match a.subject {
            Subject::Unit { id, yaw } => opensh_sim::pose::pose_in(poses, id)
                .map_or(a.last, |p| (p.position, p.heading + yaw)),
            Subject::Fixed { position, heading } => (position, heading),
        };
        let t = (time - a.started).max(0.0);
        let (mut eye, mut target) = shot_look(shot, position, heading, t);
        // Under water with the subject: not through the surface.
        if position.y < sea(position.x, position.z) - 0.3 {
            eye.y = eye.y.min(sea(eye.x, eye.z) - UNDER_SURFACE_M);
        }
        if event::is_impact(shot.event)
            && let Some(shake) = self.impact
        {
            let (yaw, pitch) = shake.swing(time - a.started);
            let look = target - eye;
            let side = look.cross(DVec3::Y).normalize_or_zero();
            target = eye
                + glam::DQuat::from_axis_angle(DVec3::Y, yaw)
                    * (glam::DQuat::from_axis_angle(side, pitch) * look);
        }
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

impl Active {
    fn shot_is(&self, script: &EventScript, event: i32) -> bool {
        script.shots[self.shot].event == event
    }
}

/// A path point in the world: the subject's pose carries the frame, the follow flags say
/// which of its axes count.
fn world(local: DVec3, f: &Follow, position: DVec3, heading: f64) -> DVec3 {
    let (ahead, right) = shots::axes(if f.yaw { heading } else { 0.0 });
    let rotated = right * local.x + ahead * local.z;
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
    let eye = shot.camera.at(t).map_or(position, |p| {
        world(p, &shot.camera_follow, position, heading)
    });
    let target = shot.target.at(t).map_or(position, |p| {
        world(p, &shot.target_follow, position, heading)
    });
    if (target - eye).length() < 0.05 {
        let (ahead, _) = shots::axes(heading);
        return (eye, eye + ahead);
    }
    (eye, target)
}
