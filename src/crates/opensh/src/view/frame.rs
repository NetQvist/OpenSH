use super::*;
use crate::station_eye::{CameraSway, Jolt, JoltKind, Mount};
use opensh_gamesound::concussion;
use opensh_sim::{SimEvent, SimEventKind, Snapshot};

/// Rise in metres when looking over the watch on either bow (our fit).
/// The eye stays on its mount ahead and reaches full height at 45 degrees.
const BRIDGE_RISE: f64 = 0.11;

/// The fade in from black at a mission's start (*reference*): the picture is black on its
/// first shown frame and clears over this many seconds of shown game time.
pub const START_FADE: f64 = 3.0;

/// The start fade `age` seconds of shown game time after the mission's first shown frame
/// (0 clear .. 1 black): black at the start, clearing evenly over [`START_FADE`]. A time
/// before the first frame (the shown time stepped back) is clear: the fade never holds
/// the picture black.
pub fn start_fade(age: f64) -> f64 {
    if age.is_nan() || age < 0.0 {
        0.0
    } else {
        (1.0 - age / START_FADE).max(0.0)
    }
}

/// A near blast's screen fade `age` seconds after it (0..1 of its depth): the two stages,
/// down over [`FADE_DOWN`] and back over [`FADE_BACK`].
pub fn blast_fade(age: f64) -> f64 {
    if age.is_nan() || age < 0.0 {
        0.0
    } else if age < FADE_DOWN {
        age / FADE_DOWN
    } else if age < FADE_DOWN + FADE_BACK {
        1.0 - (age - FADE_DOWN) / FADE_BACK
    } else {
        0.0
    }
}

impl View {
    /// The viewpoint for the given poses.
    pub fn frame(&self, poses: &[UnitPose], player: Option<UnitId>) -> ViewFrame {
        let own = player.and_then(|p| pose_of(poses, p));
        if self.mode == ViewMode::Free {
            return self.free_frame();
        }
        if self.mode == ViewMode::Remote
            && let Some((eye, target)) = self.remote_shot
        {
            return self.remote_frame(eye, target);
        }
        let ridden = match self.mode {
            ViewMode::Ship => self.ship_focus.and_then(|id| pose_of(poses, id)).or(own),
            _ => own,
        };
        match (self.mode, ridden) {
            (ViewMode::Ship, Some(boat)) => {
                let target = self.look_target.and_then(|id| pose_of(poses, id));
                self.ship_frame(boat, target)
            }
            (mode, Some(boat)) if mode.first_person() => self.first_person_frame(mode, boat),
            _ => self.orbit_frame(poses, player, own),
        }
    }

    /// The free camera's viewpoint.
    fn free_frame(&self) -> ViewFrame {
        let rotation = Quat::from_rotation_y(-self.free_yaw as f32)
            * Quat::from_rotation_x(self.free_pitch as f32);
        ViewFrame {
            camera: Camera {
                position: Vec3::ZERO,
                rotation,
                fov_y: self.outside_fov,
                near: 0.2,
                far: FAR,
            },
            origin: self.free_eye,
            bearing: self.free_yaw,
            hidden: None,
            mode: ViewMode::Free,
            optic: false,
        }
    }

    /// The remote shot's viewpoint (the event camera's eye looking at its target).
    fn remote_frame(&self, eye: DVec3, target: DVec3) -> ViewFrame {
        let dir = (target - eye).as_vec3();
        ViewFrame {
            camera: Camera::look_at(Vec3::ZERO, dir, self.outside_fov, 0.1, FAR),
            origin: eye,
            bearing: bearing_of(dir),
            hidden: None,
            mode: ViewMode::Remote,
            optic: false,
        }
    }

    /// The ship camera: an orbit round the ridden ship, its azimuth always counted from her
    /// bow (`station_eye::TurnLimits::azimuth`: wrapped, within the camera's limits, locked on
    /// `target`'s bearing where the camera is `Targetable`). Its up is the true vertical, or
    /// with [`View::ship_loose`] her tilted up: the whole view rolls and pitches with her.
    fn ship_frame(&self, boat: &UnitPose, target: Option<&UnitPose>) -> ViewFrame {
        use opensh_sim::pose::pose_rotation;
        // The orbit's yaw turns the other way from a compass bearing (0 south of the
        // target, a quarter turn east of it); the eye at `ship_yaw` looks along `-ship_yaw`
        // from the bow.
        let bearing = target.map(|t| {
            let d = t.position - boat.position;
            opensh_core::angle::bearing_of(d) - boat.heading
        });
        let look = self.ship_turn().azimuth(-f64::from(self.ship_yaw), bearing);
        let orbit = Orbit {
            target: Vec3::ZERO,
            yaw: -look as f32 - boat.heading as f32,
            pitch: self.ship_pitch,
            distance: self.ship_distance,
            fov_y: self.ship_fov(),
        };
        let mut camera = Camera::look_at(
            orbit.eye(),
            Vec3::ZERO,
            self.ship_fov(),
            (self.ship_distance * 0.002).max(0.1),
            FAR,
        );
        if self.ship_loose {
            let tilt = pose_rotation(boat.heading, boat.pitch, boat.roll)
                * pose_rotation(boat.heading, 0.0, 0.0).inverse();
            camera.position = tilt * camera.position;
            camera.rotation = tilt * camera.rotation;
        }
        ViewFrame {
            bearing: bearing_of(-camera.position),
            camera,
            origin: if self.ship_surface {
                let p = boat.position;
                DVec3::new(p.x, p.y.max(0.0), p.z) + DVec3::Y * 2.0
            } else {
                boat.position + DVec3::Y * 2.0
            },
            hidden: None,
            mode: ViewMode::Ship,
            optic: false,
        }
    }

    /// The eye of a first-person `mode` in the boat's model space, whether it is the
    /// model's (it rides with the hull; a fixed height above the reference point stays
    /// level) and the rest direction relative to the bow (a gun's).
    fn station_eye_local(&self, mode: ViewMode) -> (DVec3, bool, f64) {
        // Eye in the boat's model space: the drawn head of the periscope looked
        // through, the model's UZO / watch position, a gun's sight; else a fixed
        // height above the reference point.
        let deck = if self.deck_sight() {
            self.stations.deck_sight.or(self.stations.deck_gun)
        } else {
            self.stations.deck_gun
        };
        let gun_eye = match mode {
            ViewMode::DeckGun => deck,
            ViewMode::Flak => self.flak().map(|f| f.eye),
            _ => None,
        };
        let model_eye = match mode {
            // At the scope's head, which rides with the hull.
            _ if mode.periscope() => self.periscope_eye,
            ViewMode::Uzo => self.uzo_eye.or(self.bridge_eye),
            ViewMode::Bridge if !self.zoomed => self.bridge_eye.map(|eye| {
                // Stand a little taller to see over the lookouts. Work in boat
                // space so the shift follows roll and leaves bearings alone.
                let angle = self.look.rem_euclid(TAU);
                let turn = opensh_core::math::smoothstep_f64(
                    0.0,
                    std::f64::consts::FRAC_PI_4,
                    angle.min(TAU - angle),
                );
                eye + DVec3::Y * (BRIDGE_RISE * turn)
            }),
            ViewMode::Bridge => self.bridge_eye,
            // Without the gun in the model: from the bridge.
            ViewMode::DeckGun | ViewMode::Flak => {
                gun_eye.map(|e| e.position.as_dvec3()).or(self.bridge_eye)
            }
            _ => None,
        };
        // A gun looks along its rest direction plus the turn.
        let rest = gun_eye.map_or(0.0, |e| e.yaw);
        let local = model_eye.unwrap_or(if mode.periscope() {
            DVec3::Y * self.periscope_height
        } else {
            DVec3::Y * BRIDGE_EYE_HEIGHT
        });
        (local, model_eye.is_some(), rest)
    }

    /// The eye of a first-person `mode` relative to the boat's reference point (mission
    /// frame), the rest direction and whether the eye is the model's.
    fn station_eye_offset(&self, mode: ViewMode, boat: &UnitPose) -> (DVec3, f64, bool) {
        let (local, model, rest) = self.station_eye_local(mode);
        // Mounts ride with the hull; a fixed height stays level.
        let eye = if model {
            opensh_sim::pose::pose_rotation(boat.heading, boat.pitch, boat.roll).as_dquat() * local
        } else {
            local
        };
        (eye, rest, model)
    }

    /// A first-person view from the boat's model: periscope, UZO, bridge, a gun's sight.
    fn first_person_frame(&self, mode: ViewMode, boat: &UnitPose) -> ViewFrame {
        let (eye, rest, model) = self.station_eye_offset(mode, boat);
        let station_cam = self.gun_camera().or(self.bridge_camera());
        let fov_y = match (self.optic(), station_cam) {
            (Some(o), _) => periscope::fov_y(o, o.magnification(self.zoomed), self.optic_radius),
            (None, Some(c)) => c.fov_y(self.magnification()),
            (None, None) => DEFAULT_FOV_Y,
        };
        let near = station_cam.map_or(0.2, |c| c.near.clamp(0.05, 1.0));
        let bearing = (boat.heading + rest + self.look).rem_euclid(TAU);
        let rotation = self.hull_turn(mode, boat)
            * Quat::from_rotation_y(-bearing as f32)
            * Quat::from_rotation_x(self.look_pitch as f32);
        ViewFrame {
            camera: Camera {
                position: Vec3::ZERO,
                rotation,
                fov_y,
                near,
                far: FAR,
            },
            origin: boat.position + eye,
            bearing,
            // The own boat stays in every optic (the periscope sees its deck, bow
            // and wake); only without the model's mount would the UZO's eye sit
            // inside the tower.
            hidden: (mode == ViewMode::Uzo && !model).then_some(boat.id),
            mode: self.mode,
            optic: self.optic().is_some(),
        }
    }

    /// How the hull and the camera's pendulums turn a first-person view (applied before the
    /// look's own turn): the hull's pitch and roll in full (the camera rides with it), the
    /// mechanical pendulum's swing against it and the jolts' kicks, both about the hull's
    /// axes. Stabilised aiming views (`View::stabilize`) drop the hull's part, its tilt and
    /// the swing it drives, and keep the kicks.
    fn hull_turn(&self, mode: ViewMode, boat: &UnitPose) -> Quat {
        use opensh_sim::pose::pose_rotation;
        let stabilised = self.stabilize && self.aiming();
        let (swing, kick) = if self.sway_mode == Some(mode) {
            (self.sway.hull_swing(), self.sway.kick_swing())
        } else {
            ([0.0; 2], [0.0; 2])
        };
        let level = pose_rotation(boat.heading, 0.0, 0.0).inverse();
        let tilt = if stabilised {
            Quat::IDENTITY
        } else {
            pose_rotation(boat.heading, boat.pitch, boat.roll) * level
        };
        let (pitch, roll) = if stabilised {
            (kick[0], kick[1])
        } else {
            (swing[0] + kick[0], swing[1] + kick[1])
        };
        tilt * pose_rotation(boat.heading, pitch, roll) * level
    }

    /// The active first-person camera's pendulums: its library camera's (the bridge's, a
    /// gun's). A camera without a shock pendulum of its own (the bridge, the periscopes, the
    /// UZO and binoculars, whose chains carry none) borrows the deck gun's (*ours*: a near
    /// blast kicks every station).
    pub fn camera_sway(&self) -> CameraSway {
        let own = self
            .gun_camera()
            .or(self.bridge_camera())
            .map_or(CameraSway::NONE, |c| c.sway);
        CameraSway {
            mech: own.mech,
            shock: own.shock.or(self.cameras.deck_gun.sway.shock),
        }
    }

    /// The simulation's blasts and collisions for the camera (`snap`: the state after
    /// them): a blast near the player's boat (`opensh_gamesound::concussion::near_blast`)
    /// jolts the camera with its impact and fades the screen; a collision of the boat jolts
    /// it with its closing speed (*ours*: the speed as the collision's strength), from the
    /// other hull. Call with every batch of events.
    pub fn on_events(&mut self, events: &[SimEvent], snap: &Snapshot) {
        for (jolt, closeness) in camera_jolts(events, snap) {
            if let Some(c) = closeness {
                self.near_blasts.push((jolt.at, c));
            }
            self.sway.jolt(jolt);
        }
        let now = snap.tick.seconds();
        self.near_blasts
            .retain(|(t, _)| now - t < FADE_DOWN + FADE_BACK);
    }

    /// Moves the first-person camera's pendulums to the shown time `time` (simulation
    /// seconds) for the poses shown (`station_eye::SwayState::advance`): the jolts due push,
    /// the mount's motion and gravity pull. Call once a frame before [`Self::frame`]. Another
    /// view, or none, starts them again at rest.
    pub fn advance_sway(&mut self, poses: &[UnitPose], player: Option<UnitId>, time: f64) {
        let boat = player.and_then(|p| pose_of(poses, p));
        let Some(boat) = boat.filter(|_| self.mode.first_person()) else {
            self.sway.restart();
            self.sway_mode = None;
            return;
        };
        if self.sway_mode != Some(self.mode) {
            self.sway.restart();
            self.sway_mode = Some(self.mode);
        }
        let (eye, _, _) = self.station_eye_offset(self.mode, boat);
        let mount = Mount {
            at: time,
            position: boat.position + eye,
            hull: opensh_sim::pose::pose_rotation(boat.heading, boat.pitch, boat.roll).as_dquat(),
        };
        let sway = self.camera_sway();
        self.sway.advance(&sway, &mount);
    }

    /// Marks the mission's first shown frame at shown game time `time` (simulation
    /// seconds), where the start fade ([`start_fade`]) begins; later calls keep the first.
    /// The window calls it every frame; a still never does, so it shows no start fade.
    pub fn mark_shown(&mut self, time: f64) {
        if self.shown_from.is_none() && time.is_finite() {
            self.shown_from = Some(time);
        }
    }

    /// How far the screen is darkened at shown time `time` (0 clear .. 1 black): the
    /// deepest of the start fade ([`start_fade`] since [`Self::mark_shown`]'s first frame)
    /// and the near blasts' two-stage fades ([`blast_fade`]), each [`FADE_DEPTH`] × its
    /// closeness. A pure function of the shown time, the first frame and the blasts seen
    /// ([`Self::on_events`]).
    pub fn screen_fade(&self, time: f64) -> f32 {
        let start = self.shown_from.map_or(0.0, |t0| start_fade(time - t0));
        self.near_blasts
            .iter()
            .map(|&(t, closeness)| blast_fade(time - t) * closeness * FADE_DEPTH)
            .fold(start, f64::max) as f32
    }

    /// The external orbit camera round the focused unit.
    fn orbit_frame(
        &self,
        poses: &[UnitPose],
        player: Option<UnitId>,
        own: Option<&UnitPose>,
    ) -> ViewFrame {
        let focus = self
            .focus
            .and_then(|f| pose_of(poses, f))
            .or(own)
            .or(poses.first());
        let mut origin = focus.map_or(DVec3::ZERO, |p| p.position + DVec3::Y * 2.0);
        // Another unit (a ship) going down: the camera stays at the surface over
        // the place, with her debris, oil and smoke, instead of following the hull
        // into the dark (`SUNK_FOCUS_HEIGHT`; the own boat is followed under water).
        if self.focus.is_some_and(|f| Some(f) != player) {
            origin.y = origin.y.max(SUNK_FOCUS_HEIGHT);
        }
        let orbit = Orbit {
            target: Vec3::ZERO,
            yaw: self.yaw,
            pitch: self.pitch,
            distance: self.distance,
            fov_y: self.outside_fov,
        };
        let eye = orbit.eye();
        let near = (self.distance * 0.002).max(0.1);
        ViewFrame {
            camera: Camera::look_at(eye, Vec3::ZERO, self.outside_fov, near, FAR),
            origin,
            bearing: bearing_of(-eye),
            hidden: None,
            mode: ViewMode::External,
            optic: false,
        }
    }
}

/// The camera jolts in a batch of simulation events (`snap`: the state after them), each
/// with a near blast's closeness: a blast near the player's boat
/// (`opensh_gamesound::concussion::near_blast`) with its impact, a collision of the boat
/// with its closing speed (*ours*: the speed as the collision's strength), from the other
/// hull. None without a player's boat. Shared by the outside views and the rooms
/// (`crate::interior::Interiors::on_events`).
pub fn camera_jolts(events: &[SimEvent], snap: &Snapshot) -> Vec<(Jolt, Option<f64>)> {
    let Some((id, at)) = snap
        .player
        .as_ref()
        .and_then(|p| snap.unit(p.id))
        .map(|u| (u.id, u.position))
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in events {
        let t = e.tick.seconds();
        if let Some(near) = concussion::near_blast(&e.kind, at) {
            let jolt = Jolt {
                at: t,
                from: near.position,
                kind: JoltKind::Blast {
                    impact: near.impact,
                },
            };
            out.push((jolt, Some(near.closeness)));
        } else if let SimEventKind::Collision { a, b, speed } = e.kind {
            let other = match (a == id, b == id) {
                (true, _) => b,
                (_, true) => a,
                _ => continue,
            };
            if let Some(u) = snap.unit(other) {
                let jolt = Jolt {
                    at: t,
                    from: u.position,
                    kind: JoltKind::Collision { strength: speed },
                };
                out.push((jolt, None));
            }
        }
    }
    out
}

#[cfg(test)]
mod start_fade_tests {
    use super::*;

    #[test]
    fn the_start_fades_in_from_black_over_three_seconds() {
        assert_eq!(start_fade(0.0), 1.0);
        assert!((start_fade(1.5) - 0.5).abs() < 1e-12);
        assert_eq!(start_fade(START_FADE), 0.0);
        assert_eq!(start_fade(10.0), 0.0);
        // A step back in time or a broken clock never holds the picture black.
        assert_eq!(start_fade(-1.0), 0.0);
        assert_eq!(start_fade(f64::NAN), 0.0);
    }

    #[test]
    fn the_screen_fade_starts_at_the_first_shown_frame() {
        let mut view = View::default();
        // Before a frame was shown (a still): no start fade.
        assert_eq!(view.screen_fade(100.0), 0.0);
        view.mark_shown(100.0);
        view.mark_shown(101.0);
        assert_eq!(view.shown_from, Some(100.0), "the first frame counts");
        assert_eq!(view.screen_fade(100.0), 1.0);
        assert!((view.screen_fade(101.5) - 0.5).abs() < 1e-6);
        assert_eq!(view.screen_fade(103.0), 0.0);
        // A near blast during the fade: the deeper of the two.
        view.near_blasts.push((101.5, 1.0));
        let blast = (FADE_DEPTH) as f32;
        assert!((view.screen_fade(101.5 + FADE_DOWN) - blast).abs() < 1e-6);
        assert!((view.screen_fade(101.5) - 0.5).abs() < 1e-6);
    }
}
