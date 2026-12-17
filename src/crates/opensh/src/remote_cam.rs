//! The remote camera (`documentation/game/event-camera.md`, "Remote camera"): the data's
//! `Remote_camera` command (no key in any set; the external cameras' page), read as a
//! full-screen camera riding behind one of the player's weapons in flight: a running
//! torpedo to its hit, a round of the boat's guns to where it falls. `,` / `.` step to the
//! previous / next weapon in flight; when the followed one ends the camera shows the hit
//! or the fall for a moment, then the newest weapon still in flight, else the camera shown
//! before. Barred by the realism setting "No external view" (a camera away from the boat).
//!
//! A view only: it reads the published snapshot, the frame's unit poses and the combat
//! view (`crate::combat::CombatView`), and never feeds the world. The data defines no
//! library camera for it (`data/Library/Cameras.dat` has none) and the original's remote
//! camera was not observed: every shot here is *ours*.

use glam::DVec3;
use opensh_core::angle::{bearing_of, heading_vector};
use opensh_sim::pose::UnitPose;
use opensh_sim::snapshot::Snapshot;
use opensh_sim::{SimEvent, SimEventKind, UnitId, UnitKind};

use crate::combat::{CombatView, ShellView, Shooter};
use crate::view::ViewMode;

/// Chase shot behind a torpedo: metres behind, metres up, metres ahead the camera looks
/// (*ours*).
pub const TORPEDO_CHASE: [f64; 3] = [9.0, 1.2, 14.0];
/// Chase shot behind a round: metres behind, up, and ahead looked at (*ours*).
pub const SHELL_CHASE: [f64; 3] = [14.0, 2.0, 60.0];
/// While a torpedo runs under water the camera stays this far below the local surface
/// (metres), as the event camera does.
pub const UNDER_SURFACE_M: f64 = opensh_hud::event_cam::UNDER_SURFACE_M;
/// Seconds a torpedo's hit is shown (the event camera's linger).
pub const TORPEDO_LINGER_S: f64 = opensh_hud::event_cam::HIT_LINGER_S;
/// Seconds a round's fall is shown (*ours*: its splash or burst).
pub const SHELL_LINGER_S: f64 = 2.5;
/// The fall of a round seen from behind its track: metres back along the track and the
/// height above the sea (*ours*).
pub const SHELL_FALL_EYE: [f64; 2] = [70.0, 18.0];

/// A weapon in flight the camera can ride.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Remote {
    /// A running torpedo of the player.
    Torpedo(UnitId),
    /// A round of the player's guns: its mount and firing time (simulation seconds).
    Shell { mount: u8, fired: f64 },
}

/// How the followed weapon ended: shown from `at` (simulation seconds).
#[derive(Debug, Clone, Copy, PartialEq)]
struct End {
    at: f64,
    shot: EndShot,
    /// Seconds it is shown.
    linger: f64,
}

/// The shot of an end.
#[derive(Debug, Clone, Copy, PartialEq)]
enum EndShot {
    /// A torpedo hit: the event camera's hit shot (impact, the torpedo's heading), over
    /// the sea of the moment it is shown.
    Hit { impact: DVec3, heading: f64 },
    /// Eye and look-at point (mission frame).
    Fixed(DVec3, DVec3),
}

/// The remote camera's state.
#[derive(Debug, Clone, Default)]
pub struct RemoteCam {
    /// The player's torpedoes in the water with their launch times.
    torpedoes: Vec<(UnitId, f64)>,
    follow: Option<Remote>,
    /// The followed weapon's last place and direction of travel (mission frame).
    last: Option<(DVec3, DVec3)>,
    end: Option<End>,
    /// The camera to go back to when nothing is left in flight.
    back: Option<ViewMode>,
}

impl RemoteCam {
    /// The weapon followed (`None` while showing an end or idle).
    pub fn followed(&self) -> Option<Remote> {
        self.follow
    }

    /// The camera shown before the remote camera started.
    pub fn back(&self) -> Option<ViewMode> {
        self.back
    }

    /// Takes a published batch of events: the player's launches and the torpedoes' ends.
    pub fn on_events(&mut self, events: &[SimEvent], snapshot: &Snapshot) {
        let player = snapshot.player.as_ref().map(|p| p.id);
        for e in events {
            match &e.kind {
                SimEventKind::TorpedoFired {
                    shooter, torpedo, ..
                } if Some(*shooter) == player => {
                    self.torpedoes.push((*torpedo, e.tick.seconds()));
                }
                SimEventKind::TorpedoHit {
                    torpedo, position, ..
                } => {
                    if self.follow == Some(Remote::Torpedo(*torpedo)) {
                        let heading = self.last.map_or(0.0, |l| bearing_of(l.1));
                        self.end_with(e.tick.seconds(), Some((*position, heading)));
                    }
                    self.torpedoes.retain(|t| t.0 != *torpedo);
                }
                SimEventKind::TorpedoDud { torpedo, .. }
                | SimEventKind::TorpedoRanOut { torpedo }
                | SimEventKind::TorpedoPremature { torpedo, .. } => {
                    if self.follow == Some(Remote::Torpedo(*torpedo)) {
                        self.end_with(e.tick.seconds(), None);
                    }
                    self.torpedoes.retain(|t| t.0 != *torpedo);
                }
                _ => {}
            }
        }
        // Torpedoes gone from the snapshot without an event.
        self.torpedoes.retain(|&(id, _)| {
            snapshot
                .units
                .get(id.index())
                .is_some_and(|u| u.id == id && u.alive && !u.removed && u.kind == UnitKind::Torpedo)
        });
    }

    /// A torpedo hit (impact, heading) shows the event camera's hit shot; without one the
    /// camera moves on at once.
    fn end_with(&mut self, at: f64, hit: Option<(DVec3, f64)>) {
        self.follow = None;
        self.end = hit.map(|(impact, heading)| End {
            at,
            shot: EndShot::Hit { impact, heading },
            linger: TORPEDO_LINGER_S,
        });
    }

    /// The player's weapons in flight at `now`, oldest first, with their launch times.
    pub fn in_flight(
        &self,
        combat: &CombatView,
        player: Option<UnitId>,
        now: f64,
    ) -> Vec<(Remote, f64)> {
        let mut all: Vec<(Remote, f64)> = self
            .torpedoes
            .iter()
            .map(|&(id, at)| (Remote::Torpedo(id), at))
            .collect();
        if let Some(p) = player {
            all.extend(
                combat
                    .shells
                    .iter()
                    .filter(|s| s.shooter == Shooter::Unit(p) && s.fired <= now && now < s.impact)
                    .map(|s| {
                        (
                            Remote::Shell {
                                mount: s.mount,
                                fired: s.fired,
                            },
                            s.fired,
                        )
                    }),
            );
        }
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        all
    }

    /// Starts on the newest weapon in flight (the data's `Remote_camera`), coming back to
    /// `from` when nothing is left; false (nothing changes) with nothing in flight.
    pub fn start(
        &mut self,
        combat: &CombatView,
        player: Option<UnitId>,
        now: f64,
        from: ViewMode,
    ) -> bool {
        let Some(&(newest, _)) = self.in_flight(combat, player, now).last() else {
            return false;
        };
        if from != ViewMode::Remote {
            self.back = Some(from);
        }
        self.ride(newest);
        true
    }

    /// The next (`forward`) or previous weapon in flight, wrapping (`,` / `.`).
    pub fn cycle(&mut self, combat: &CombatView, player: Option<UnitId>, now: f64, forward: bool) {
        let all = self.in_flight(combat, player, now);
        if all.is_empty() {
            return;
        }
        let n = all.len();
        let i = self
            .follow
            .and_then(|f| all.iter().position(|a| a.0 == f))
            .map_or(n - 1, |i| {
                if forward {
                    (i + 1) % n
                } else {
                    (i + n - 1) % n
                }
            });
        self.ride(all[i].0);
    }

    fn ride(&mut self, remote: Remote) {
        if self.follow != Some(remote) {
            self.last = None;
        }
        self.follow = Some(remote);
        self.end = None;
    }

    /// Stops following (the camera left for another).
    pub fn stop(&mut self) {
        self.follow = None;
        self.end = None;
        self.last = None;
    }

    /// The camera's eye and look-at point (mission frame) at simulation time `now`:
    /// `poses` are the frame's unit poses, `sea` the surface height at (x, z). Moves on
    /// when the followed weapon has ended and its end was shown; `None` when nothing is
    /// left to show (the caller goes back to [`Self::back`]) or, while [`Self::followed`]
    /// is still set, when its torpedo has no pose in this frame yet.
    #[expect(
        clippy::float_cmp,
        reason = "a shell is known by its exact firing time"
    )]
    pub fn shot(
        &mut self,
        now: f64,
        poses: &[UnitPose],
        combat: &CombatView,
        player: Option<UnitId>,
        sea: &dyn Fn(f64, f64) -> f64,
    ) -> Option<(DVec3, DVec3)> {
        for _ in 0..4 {
            if let Some(e) = self.end {
                if now - e.at < e.linger {
                    return Some(end_shot(e, sea));
                }
                self.end = None;
            }
            match self.follow {
                Some(Remote::Torpedo(id)) if self.torpedoes.iter().any(|t| t.0 == id) => {
                    // Not yet in the frame's poses (launched in a newer snapshot than the
                    // one shown): still followed, no shot yet.
                    let p = pose_of(poses, id)?;
                    let dir = heading_vector(p.heading);
                    self.last = Some((p.position, dir));
                    return Some(torpedo_shot(p.position, dir, sea));
                }
                // Gone without an event: on to the next.
                Some(Remote::Torpedo(_)) => self.follow = None,
                Some(Remote::Shell { mount, fired }) => {
                    let round = player.and_then(|p| {
                        combat.shells.iter().find(|s| {
                            s.shooter == Shooter::Unit(p) && s.mount == mount && s.fired == fired
                        })
                    });
                    match round {
                        Some(s) if now < s.impact => {
                            let (pos, vel) = round_at(s, (now - s.fired).max(0.0));
                            let dir = vel.normalize_or(DVec3::NEG_Z);
                            self.last = Some((pos, dir));
                            return Some(shell_shot(pos, dir));
                        }
                        Some(s) => {
                            self.follow = None;
                            self.end = Some(End {
                                at: s.impact,
                                shot: {
                                    let (eye, target) = fall_shot(s, sea);
                                    EndShot::Fixed(eye, target)
                                },
                                linger: SHELL_LINGER_S,
                            });
                        }
                        None => self.follow = None,
                    }
                }
                None if self.end.is_none() => {
                    let next = self.in_flight(combat, player, now).last().map(|a| a.0)?;
                    self.ride(next);
                }
                None => {}
            }
        }
        None
    }
}

/// The unit's pose in `poses`.
fn pose_of(poses: &[UnitPose], id: UnitId) -> Option<&UnitPose> {
    poses
        .get(id.index())
        .filter(|p| p.id == id)
        .or_else(|| poses.iter().find(|p| p.id == id))
}

/// The chase shot of a torpedo at `position` running along `dir`.
pub fn torpedo_shot(position: DVec3, dir: DVec3, sea: &dyn Fn(f64, f64) -> f64) -> (DVec3, DVec3) {
    let [behind, up, ahead] = TORPEDO_CHASE;
    let mut eye = position - dir * behind + DVec3::Y * up;
    let surface = sea(position.x, position.z);
    if position.y < surface {
        eye.y = eye.y.min(sea(eye.x, eye.z) - UNDER_SURFACE_M);
    }
    (eye, position + dir * ahead)
}

/// The chase shot of a round at `position` flying along `dir` (unit vector).
pub fn shell_shot(position: DVec3, dir: DVec3) -> (DVec3, DVec3) {
    let [behind, up, ahead] = SHELL_CHASE;
    (
        position - dir * behind + DVec3::Y * up,
        position + dir * ahead,
    )
}

/// Where a round is `u` seconds after it left and its velocity: straight over the ground,
/// gravity bending a vacuum path through both ends (as the renderer draws it).
pub fn round_at(s: &ShellView, u: f64) -> (DVec3, DVec3) {
    let g = opensh_sim::guns::ballistics::G;
    let t = (s.impact - s.fired).max(1e-3);
    let ground = (s.end - s.origin) / t;
    let pos = s.origin.lerp(s.end, u / t) + DVec3::Y * (0.5 * g * u * (t - u));
    (pos, ground + DVec3::Y * (0.5 * g * (t - 2.0 * u)))
}

/// The fall of a round: from behind its track over the sea, looking at where it fell.
fn fall_shot(s: &ShellView, sea: &dyn Fn(f64, f64) -> f64) -> (DVec3, DVec3) {
    let [back, up] = SHELL_FALL_EYE;
    let mut along = s.end - s.origin;
    along.y = 0.0;
    let along = along.normalize_or(DVec3::NEG_Z);
    let mut eye = s.end - along * back;
    eye.y = sea(eye.x, eye.z) + up;
    let target = DVec3::new(s.end.x, sea(s.end.x, s.end.z) + 3.0, s.end.z);
    (eye, target)
}

/// The shot of an end: a torpedo hit is the event camera's hit shot over the sea of now.
fn end_shot(e: End, sea: &dyn Fn(f64, f64) -> f64) -> (DVec3, DVec3) {
    match e.shot {
        EndShot::Hit { impact, heading } => opensh_hud::event_cam::hit_shot(impact, heading, sea),
        EndShot::Fixed(eye, target) => (eye, target),
    }
}

#[cfg(test)]
mod tests;
