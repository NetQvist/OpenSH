use super::*;

impl View {
    /// Mouse drag by pixels: orbits, or turns the first-person view.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        match self.mode {
            ViewMode::External => {
                let mut o = Orbit {
                    target: Vec3::ZERO,
                    yaw: self.yaw,
                    pitch: self.pitch,
                    distance: self.distance,
                    fov_y: DEFAULT_FOV_Y,
                };
                o.drag(dx, dy, DRAG_SPEED);
                self.yaw = o.yaw;
                self.pitch = o.pitch;
            }
            ViewMode::Ship => {
                // As the external orbit, never inverted: up lowers the eye so the view
                // tilts up, down swings it over the boat looking down.
                let mut o = Orbit {
                    target: Vec3::ZERO,
                    yaw: self.ship_yaw,
                    pitch: self.ship_pitch,
                    distance: self.ship_distance,
                    fov_y: DEFAULT_FOV_Y,
                };
                o.drag(dx, dy, DRAG_SPEED);
                self.ship_yaw = o.yaw;
                self.ship_pitch = o.pitch;
            }
            // The remote camera keeps its shot on the weapon.
            ViewMode::Remote => {}
            ViewMode::Free => {
                // Held left button: the view follows the mouse, not inverted (the observer,
                // 2026-12-13): left turns left, up looks up.
                let (yaw, pitch) = drag_turn(dx, dy, LOOK_SPEED);
                self.free_yaw = (self.free_yaw + yaw).rem_euclid(TAU);
                self.free_pitch = (self.free_pitch + pitch).clamp(-1.5, 1.5);
            }
            _ => {
                let k = LOOK_SPEED / f64::from(self.magnification());
                let (yaw, pitch) = drag_turn(dx, dy, k);
                self.look = (self.look + yaw).rem_euclid(TAU);
                let pitch = self.look_pitch + pitch;
                // The data's elevation limits at the bridge and the guns.
                self.look_pitch = match self.gun_camera().or(self.bridge_camera()) {
                    Some(c) => c.clamp_pitch(pitch),
                    None => pitch.clamp(-0.5, 0.8),
                };
            }
        }
    }

    /// Turns a first-person view by `yaw` (radians, + right) and `pitch` (+ up) of the
    /// unmagnified field, divided by the magnification (the picture moves alike at every
    /// power), within the view's elevation limits (the held arrow keys at an optic,
    /// `KeyMap::optic_turn`).
    pub fn turn_optic(&mut self, yaw: f64, pitch: f64) {
        let k = 1.0 / f64::from(self.magnification());
        self.look = (self.look + yaw * k).rem_euclid(TAU);
        let p = self.look_pitch + pitch * k;
        self.look_pitch = match self.gun_camera().or(self.bridge_camera()) {
            Some(c) => c.clamp_pitch(p),
            None => p.clamp(-0.5, 0.8),
        };
    }

    /// Mouse wheel by lines: orbit distance, or zoom in the first-person views.
    pub fn wheel(&mut self, lines: f32) {
        match self.mode {
            ViewMode::External => {
                self.distance =
                    (self.distance * 0.9f32.powf(lines)).clamp(ORBIT_DISTANCE.0, ORBIT_DISTANCE.1);
            }
            ViewMode::Free => {
                let (s, c) = self.free_yaw.sin_cos();
                let (sp, cp) = self.free_pitch.sin_cos();
                let view = DVec3::new(s * cp, sp, -c * cp);
                self.free_eye += view * f64::from(lines) * FREE_WHEEL_STEP;
                self.free_eye.y = self.free_eye.y.clamp(FREE_HEIGHT.0, FREE_HEIGHT.1);
            }
            // The data's `Cam_wheel_zoom`: the zoom levels; the ship camera has none in
            // stock, where the wheel does nothing (the observer's account), the packs' four.
            _ if lines > 0.0 => self.zoom_step(1),
            _ if lines < 0.0 => self.zoom_step(-1),
            _ => {}
        }
    }

    /// Turns the first-person view to a true bearing, given the boat's heading.
    pub fn look_towards(&mut self, bearing: f64, heading: f64) {
        let rest = match self.mode {
            ViewMode::DeckGun => self.stations.deck_gun.map_or(0.0, |e| e.yaw),
            ViewMode::Flak => self.flak().map_or(0.0, |f| f.eye.yaw),
            _ => 0.0,
        };
        self.look = (bearing - heading - rest).rem_euclid(TAU);
        self.look_pitch = 0.0;
    }
}
