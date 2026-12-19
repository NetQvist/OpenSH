use super::*;

/// Rise in metres when looking over the watch on either bow (our fit).
/// The eye stays on its mount ahead and reaches full height at 45 degrees.
const BRIDGE_RISE: f64 = 0.11;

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
            (ViewMode::Ship, Some(boat)) => self.ship_frame(boat),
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

    /// The ship camera: an orbit round the ridden ship.
    fn ship_frame(&self, boat: &UnitPose) -> ViewFrame {
        // Orbit round the ship, the azimuth counted from its heading: it rides
        // with the hull. The orbit's yaw turns the other way from a compass
        // bearing (0 south of the target, a quarter turn east of it).
        let orbit = Orbit {
            target: Vec3::ZERO,
            yaw: if self.ship_loose {
                self.ship_yaw
            } else {
                self.ship_yaw - boat.heading as f32
            },
            pitch: self.ship_pitch,
            distance: self.ship_distance,
            fov_y: self.ship_fov(),
        };
        let eye = orbit.eye();
        ViewFrame {
            camera: Camera::look_at(
                eye,
                Vec3::ZERO,
                self.ship_fov(),
                (self.ship_distance * 0.002).max(0.1),
                FAR,
            ),
            origin: if self.ship_surface {
                let p = boat.position;
                DVec3::new(p.x, p.y.max(0.0), p.z) + DVec3::Y * 2.0
            } else {
                boat.position + DVec3::Y * 2.0
            },
            bearing: bearing_of(-eye),
            hidden: None,
            mode: ViewMode::Ship,
            optic: false,
        }
    }

    /// A first-person view from the boat's model: periscope, UZO, bridge, a gun's sight.
    fn first_person_frame(&self, mode: ViewMode, boat: &UnitPose) -> ViewFrame {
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
        let eye =
            opensh_sim::pose::pose_rotation(boat.heading, boat.pitch, boat.roll).as_dquat() * local;
        // Mounts ride with the hull; a fixed height stays level.
        let eye = if model_eye.is_some() { eye } else { local };
        let station_cam = self.gun_camera().or(self.bridge_camera());
        let fov_y = match (self.optic(), station_cam) {
            (Some(o), _) => periscope::fov_y(o, o.magnification(self.zoomed), self.optic_radius),
            (None, Some(c)) => c.fov_y(self.magnification()),
            (None, None) => DEFAULT_FOV_Y,
        };
        let near = station_cam.map_or(0.2, |c| c.near.clamp(0.05, 1.0));
        let bearing = (boat.heading + rest + self.look).rem_euclid(TAU);
        // The horizon rocks with the hull: the hull's tilt (its pose without the
        // heading, a share of it) turns the whole view.
        // Stabilised aiming views keep the horizon level (`View::stabilize`).
        let share = if self.stabilize && self.aiming() {
            0.0
        } else {
            HULL_TILT_SHARE
        };
        let tilt =
            opensh_sim::pose::pose_rotation(boat.heading, boat.pitch * share, boat.roll * share)
                * opensh_sim::pose::pose_rotation(boat.heading, 0.0, 0.0).inverse();
        let rotation = tilt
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
            hidden: (mode == ViewMode::Uzo && model_eye.is_none()).then_some(boat.id),
            mode: self.mode,
            optic: self.optic().is_some(),
        }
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
