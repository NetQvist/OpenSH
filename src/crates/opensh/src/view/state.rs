use super::*;

impl View {
    /// Switches the active camera to `mode`. Leaving a periscope keeps its aim
    /// ([`View::scope_aims`]); entering one takes up its own aim, so each periscope turns,
    /// tilts and zooms on its own. The other first-person views go on from the last aim.
    pub fn set_mode(&mut self, mode: ViewMode) {
        if mode == self.mode {
            return;
        }
        if mode == ViewMode::Ship {
            self.ship_fit_pending = true;
        }
        if let Some(s) = self.mode.scope() {
            self.scope_aims[s.index()] = self.aim();
        }
        if let Some(s) = mode.scope() {
            let a = self.scope_aims[s.index()];
            self.look = a.look;
            self.look_pitch = a.look_pitch;
            self.zoomed = a.zoomed;
        }
        self.mode = mode;
    }

    /// The active view's aim.
    pub fn aim(&self) -> Aim {
        Aim {
            look: self.look,
            look_pitch: self.look_pitch,
            zoomed: self.zoomed,
        }
    }

    /// Where periscope `scope` points: the live aim while it is looked through, else where
    /// it was left. The drawn mast turns with it (`world::masts`), whatever the camera.
    pub fn scope_aim(&self, scope: Scope) -> Aim {
        if self.mode.scope() == Some(scope) {
            self.aim()
        } else {
            self.scope_aims[scope.index()]
        }
    }

    /// The optic looked through, if any.
    pub fn optic(&self) -> Option<&Optic> {
        periscope::optic_of(&self.optics, self.mode, self.zoomed)
    }

    /// An aiming view: an optic (periscope, UZO, binoculars) or a gun's sight, the views
    /// "No stabilize view" lets rock with the hull.
    pub fn aiming(&self) -> bool {
        self.optic().is_some() || self.gun_camera().is_some()
    }

    /// Magnification of the active camera.
    pub fn magnification(&self) -> f32 {
        if let Some(c) = self.gun_camera() {
            return c.zoom(self.gun_zoom);
        }
        self.optic().map_or(1.0, |o| o.magnification(self.zoomed))
    }

    /// The library camera of a gun view (the deck gun's sight when zoomed), if at a gun.
    pub fn gun_camera(&self) -> Option<&StationCamera> {
        let c = &*self.cameras;
        match self.mode {
            ViewMode::DeckGun if self.deck_sight() => Some(&c.deck_sight),
            ViewMode::DeckGun => Some(&c.deck_gun),
            ViewMode::Flak if self.flak().is_some_and(|f| f.heavy) => Some(&c.heavy_flak),
            ViewMode::Flak => Some(&c.flak),
            _ => None,
        }
    }

    /// Looking through the deck gun's sight: zoomed past the first level (*our reading*:
    /// the deck gun page's frame belongs to the sight camera, and the observed open view at
    /// 1× showed no frame; the zoom steps of the sight then follow).
    pub fn deck_sight(&self) -> bool {
        self.mode == ViewMode::DeckGun && self.gun_zoom > 0
    }

    /// The flak gun looked from, if the boat has one.
    pub fn flak(&self) -> Option<&station_eye::FlakEye> {
        self.stations.flak_at(self.flak_index)
    }

    /// The camera of the bridge view (not zoomed: the binoculars are an optic).
    pub(super) fn bridge_camera(&self) -> Option<&StationCamera> {
        (self.mode == ViewMode::Bridge && !self.zoomed).then(|| &self.cameras.bridge)
    }

    /// The zoom levels of the active gun camera (1 when none).
    pub fn gun_zoom_steps(&self) -> usize {
        match self.mode {
            ViewMode::DeckGun => {
                let c = &self.cameras;
                // The open view's level, then the sight's levels above the first.
                1 + c.deck_sight.zoom_levels.len().saturating_sub(1)
            }
            _ => self.gun_camera().map_or(1, |c| c.zoom_levels.len().max(1)),
        }
    }

    /// Next zoom step of a gun (wrapping; Tab).
    pub fn cycle_gun_zoom(&mut self) {
        self.gun_zoom = (self.gun_zoom + 1) % self.gun_zoom_steps().max(1);
    }

    /// The ship camera's zoom (its library camera's level at [`View::ship_zoom`]).
    pub fn ship_magnification(&self) -> f32 {
        self.cameras.ship.zoom(self.ship_zoom)
    }

    /// The ship camera's vertical field: the outside cameras' field narrowed by its zoom.
    pub(super) fn ship_fov(&self) -> f32 {
        let z = self.ship_magnification().max(1.0);
        2.0 * ((self.outside_fov * 0.5).tan() / z).atan()
    }

    /// One zoom step in (`delta` > 0) or out of the active camera, held at its first and
    /// last level (the data's `Cam_zoom_in` / `Cam_zoom_out`, the wheel's
    /// `Cam_wheel_zoom`): a gun's levels, the ship camera's, an optic's low / high power
    /// (on the bridge: the binoculars). The external and free cameras have no zoom levels
    /// in the data.
    pub fn zoom_step(&mut self, delta: i32) {
        let step = |at: usize, levels: usize| {
            let top = levels.max(1) - 1;
            match delta.signum() {
                1 => (at + 1).min(top),
                -1 => at.saturating_sub(1).min(top),
                _ => at.min(top),
            }
        };
        match self.mode {
            ViewMode::External | ViewMode::Free => {}
            ViewMode::Ship => {
                let n = self.cameras.ship.zoom_levels.len();
                self.ship_zoom = step(self.ship_zoom, n);
            }
            ViewMode::DeckGun | ViewMode::Flak => {
                self.gun_zoom = step(self.gun_zoom, self.gun_zoom_steps());
            }
            _ if delta > 0 => self.zoomed = true,
            _ if delta < 0 => self.zoomed = false,
            _ => {}
        }
    }

    /// The next zoom step of the active camera, back to the first after the last (the
    /// data's `Cam_zoom_cycle`, Tab).
    pub fn cycle_zoom(&mut self) {
        match self.mode {
            ViewMode::Ship => {
                let n = self.cameras.ship.zoom_levels.len().max(1);
                self.ship_zoom = (self.ship_zoom + 1) % n;
            }
            ViewMode::DeckGun | ViewMode::Flak => self.cycle_gun_zoom(),
            _ => self.zoomed = !self.zoomed,
        }
    }

    /// Turns the view to look along the boat's heading (the data's `View_to_heading`):
    /// a first-person view straight over the bow, the ship camera from astern, the
    /// external and free cameras along `heading` (compass, radians).
    pub fn look_ahead(&mut self, heading: f64) {
        match self.mode {
            ViewMode::Ship => self.ship_yaw = 0.0,
            // The orbit's yaw 0 stands south of the target looking north; positive moves
            // the camera east (see [`View::yaw`]): it looks along `heading` at `-heading`.
            ViewMode::External => self.yaw = (-heading) as f32,
            ViewMode::Free => self.free_yaw = heading.rem_euclid(TAU),
            _ => self.look_towards(heading, heading),
        }
    }

    /// Takes the bridge, gun and UZO eye points from the player's boat model.
    pub fn set_eyes(&mut self, shape: &crate::world::HullShape) {
        self.uzo_eye = shape.uzo.map(|p| p.as_dvec3() + DVec3::Y * UZO_EYE_ABOVE);
        self.stations = shape.stations;
        self.bridge_eye = shape
            .stations
            .bridge
            .map(|e| e.position.as_dvec3())
            .or_else(|| {
                shape
                    .watch
                    .map(|p| p.as_dvec3() + DVec3::Y * WATCH_EYE_ABOVE)
            });
    }

    /// Enters a gun station: the gun's rest direction, the first zoom step; `flak` picks the
    /// flak gun (`None`: keep the current one).
    pub fn enter_gun(&mut self, mode: ViewMode, flak: Option<usize>) {
        let changed = self.mode != mode;
        self.set_mode(mode);
        if changed {
            self.look = 0.0;
            self.look_pitch = 0.0;
            self.gun_zoom = 0;
        }
        if let Some(i) = flak {
            if i != self.flak_index {
                self.look = 0.0;
                self.look_pitch = 0.0;
            }
            self.flak_index = i;
        }
        self.zoomed = false;
    }

    /// Switches to the free camera (F12): above the player's boat, looking forward
    /// along it past the bow (the original's first frame); without a boat, where the
    /// current camera is ([`View::enter_free_here`]). It then keeps its place in the water.
    /// F12 again while free flies the camera back to that start above the player's boat
    /// (the observer's request).
    pub fn enter_free(&mut self, poses: &[UnitPose], player: Option<UnitId>) {
        let Some(boat) = player.and_then(|p| pose_of(poses, p)) else {
            self.enter_free_here(poses, player);
            return;
        };
        let (s, c) = boat.heading.sin_cos();
        self.free_eye = DVec3::new(
            boat.position.x + s * FREE_START_AHEAD,
            FREE_START_HEIGHT,
            boat.position.z - c * FREE_START_AHEAD,
        );
        self.free_yaw = boat.heading.rem_euclid(TAU);
        self.free_pitch = 0.0;
        self.start_free();
    }

    /// Switches to the free camera, starting where the current camera is and looking the
    /// same way (from a first-person view: behind and above the boat as the orbit would).
    pub fn enter_free_here(&mut self, poses: &[UnitPose], player: Option<UnitId>) {
        if self.mode == ViewMode::Free {
            return;
        }
        let mut from = self.clone();
        if from.mode.first_person() || from.mode == ViewMode::Ship {
            from.mode = ViewMode::External;
        }
        let f = from.frame(poses, player);
        let fwd = f.camera.forward();
        self.free_eye = f.origin + f.camera.position.as_dvec3();
        self.free_yaw = bearing_of(fwd);
        self.free_pitch = f64::from(fwd.y.clamp(-1.0, 1.0)).asin();
        self.clamp_free();
        self.start_free();
    }

    pub(super) fn start_free(&mut self) {
        self.set_mode(ViewMode::Free);
        self.zoomed = false;
        self.free_fwd = (0.0, 0.0);
        self.free_rise = (0.0, 0.0, 0);
    }

    /// Switches to the ship camera (F12, then `,`) on the player's boat: its starboard
    /// side, bow to the right, a little above the water, riding with it. Without a boat the frame falls
    /// back to the external orbit.
    pub fn enter_ship(&mut self) {
        self.set_mode(ViewMode::Ship);
        self.zoomed = false;
        self.ship_zoom = 0;
        self.ship_on(None);
    }

    /// Puts the ship camera on `ship` (`None`: the player's boat) at the start view, its
    /// horizon as its camera's `Tight` gives (level in every set).
    pub fn ship_on(&mut self, ship: Option<UnitId>) {
        self.ship_focus = ship;
        self.ship_loose = !self.cameras.ship.turn.tight;
        self.ship_rate = (0.0, 0.0);
        self.ship_yaw = SHIP_START_YAW;
        self.ship_pitch = SHIP_START_PITCH;
        self.ship_distance = SHIP_DISTANCE;
        self.ship_fit_pending = true;
    }

    /// Sets the ship camera's start distance from the ridden ship's length
    /// ([`SHIP_DISTANCE_LENGTHS`]) once after [`Self::ship_on`]; call before
    /// [`Self::frame`] with the latest snapshot.
    pub fn fit_ship_distance(&mut self, snap: &opensh_sim::Snapshot) {
        if !self.ship_fit_pending || self.mode != ViewMode::Ship {
            return;
        }
        let id = self.ship_focus.or(snap.player.as_ref().map(|p| p.id));
        let length = id
            .and_then(|id| snap.unit(id))
            .map_or(0.0, |u| u.length as f32);
        if length > 0.0 {
            self.ship_distance =
                (length * SHIP_DISTANCE_LENGTHS).clamp(ORBIT_DISTANCE.0, ORBIT_DISTANCE.1);
        }
        self.ship_fit_pending = false;
    }

    /// The ship camera's horizon between level (the true vertical up) and rolling and
    /// pitching with the ridden ship (her tilted up): the data's `Cam_tight_toggle`. The
    /// azimuth stays counted from her bow either way.
    pub fn toggle_ship_tight(&mut self) {
        self.ship_loose = !self.ship_loose;
    }

    /// The ship camera's turning: its camera's limits and `Tight`, `Targetable`
    /// (`station_eye::TurnLimits`).
    pub fn ship_turn(&self) -> station_eye::TurnLimits {
        self.cameras.ship.turn
    }

    /// The ship camera's keys for `seconds` (wall time, so the same under time compression):
    /// Home / End move it away or back ([`Self::ship_move`]); the turn and tilt keys swing it
    /// round and over as a drag does, never inverted, at the camera's keyed rate
    /// (`station_eye::StationCamera::turn_rate`, else [`SHIP_TURN_FALLBACK`]) per second of
    /// full input, the rate following the keys ([`approach_rate`]). Elevation within the
    /// camera's limits and the orbit's.
    pub fn ship_keys(&mut self, m: FreeMove, seconds: f64) {
        if self.mode != ViewMode::Ship || !(seconds.is_finite() && seconds > 0.0) {
            return;
        }
        self.ship_move(m.rise, seconds);
        let full = self.cameras.ship.turn_rate.unwrap_or(SHIP_TURN_FALLBACK);
        let (yaw, pitch) = self.ship_rate;
        self.ship_rate = (
            approach_rate(yaw, m.turn * full, seconds),
            approach_rate(pitch, m.tilt * full, seconds),
        );
        // As a drag: right (+) swings the eye the orbit's negative way, up (+) lowers it
        // so the view tilts up. The eye at `ship_yaw` looks along `-ship_yaw` from the bow,
        // held within the camera's azimuth limits as the frame shows it.
        let yaw = f64::from(self.ship_yaw) - self.ship_rate.0 * seconds;
        let look = self.ship_turn().azimuth(-yaw, None);
        self.ship_yaw = (-look as f32).rem_euclid(std::f32::consts::TAU);
        // The orbit's pitch is the eye's height angle, the view's elevation turned over: the
        // camera's elevation limits apply to its negative.
        let pitch = f64::from(self.ship_pitch) - self.ship_rate.1 * seconds;
        let limit = f64::from(opensh_render::camera::MAX_PITCH);
        let held = -self.cameras.ship.clamp_pitch(-pitch);
        self.ship_pitch = held.clamp(-limit, limit) as f32;
    }

    /// The external free camera's caps (its `FreeMove` node, `station_eye::FreeCamera`).
    pub fn free_caps(&self) -> station_eye::FreeCaps {
        self.cameras.free.caps
    }

    /// Holds the free camera within its caps: the pitch within ±`MaxAngle`, the height
    /// between [`FREE_DEPTH`] and `MaxHeight` above the sea.
    pub(super) fn clamp_free(&mut self) {
        let caps = self.free_caps();
        let p = caps.max_pitch();
        self.free_pitch = self.free_pitch.clamp(-p, p);
        let top = caps.max_height_m.max(FREE_DEPTH);
        self.free_eye.y = self.free_eye.y.clamp(FREE_DEPTH, top);
    }

    /// The lens effects of the active camera (`station_eye::CameraEffects`: drops and dip
    /// blur), if its library camera carries them: the optic's, the bridge's, a gun's or its
    /// sight's, the ship camera's, the free camera's.
    pub fn lens_effects(&self) -> Option<station_eye::CameraEffects> {
        let c = &*self.cameras;
        match self.mode {
            ViewMode::Periscope => c.optic_effects.periscope,
            ViewMode::ObsPeriscope => c.optic_effects.obs_periscope,
            ViewMode::Uzo => c.optic_effects.uzo,
            ViewMode::Bridge if self.zoomed => c.optic_effects.binocular,
            ViewMode::Bridge => c.bridge.effects,
            ViewMode::DeckGun | ViewMode::Flak => self.gun_camera().and_then(|g| g.effects),
            ViewMode::Ship => c.ship.effects,
            ViewMode::Free => c.free.effects,
            _ => None,
        }
    }

    /// Moves the free camera by `m` over `seconds` (wall time). The forward / back key
    /// accelerates with the time held ([`free_ramp_distance`]), along the view direction;
    /// Home / End move the height smoothly ([`FREE_STEP_HEIGHT`] per [`FREE_STEP_SECONDS`]). A key
    /// released (a call with no movement) resets its ramp.
    #[expect(clippy::float_cmp, reason = "the held direction is exactly ±1")]
    pub fn fly(&mut self, m: FreeMove, seconds: f64) {
        if self.mode != ViewMode::Free || !(seconds.is_finite() && seconds > 0.0) {
            return;
        }
        let speed = if m.speed > 0.0 { m.speed } else { 1.0 };
        self.free_yaw = (self.free_yaw + m.turn * FREE_TURN * seconds).rem_euclid(TAU);
        self.free_pitch += m.tilt * FREE_TURN * seconds;
        self.clamp_free();
        let (s, c) = self.free_yaw.sin_cos();
        // North = −Z, east = +X.
        let right = DVec3::new(c, 0.0, s);
        let (sp, cp) = self.free_pitch.sin_cos();
        let view = DVec3::new(s * cp, sp, -c * cp);
        // Forward / back: the ramp of the time held in one direction.
        if m.forward == 0.0 {
            self.free_fwd = (0.0, 0.0);
        } else {
            let dir = m.forward.signum();
            let held = if self.free_fwd.0 == dir {
                self.free_fwd.1
            } else {
                0.0
            };
            let d = free_ramp_distance(held + seconds) - free_ramp_distance(held);
            self.free_eye += view * dir * d * speed;
            self.free_fwd = (dir, held + seconds);
        }
        self.free_eye += right * m.strafe * FREE_MAX_SPEED * 0.1 * speed * seconds;
        // Home / End: a smooth climb or descent at the account's average rate (about one
        // "step" of [`FREE_STEP_HEIGHT`] per [`FREE_STEP_SECONDS`]; the observer, 2026-12-13:
        // smooth, not stepped).
        if m.rise == 0.0 {
            self.free_rise = (0.0, 0.0, 0);
        } else {
            let dir = m.rise.signum();
            self.free_eye.y += dir * FREE_STEP_HEIGHT / FREE_STEP_SECONDS * seconds;
        }
        self.clamp_free();
    }

    /// Home (`+1`) moves the ship camera away from the boat, End (`−1`) back (*our choice*)
    /// for `seconds`.
    pub fn ship_move(&mut self, away: f64, seconds: f64) {
        if self.mode == ViewMode::Ship && seconds.is_finite() && seconds > 0.0 {
            let d = self.ship_distance + away as f32 * SHIP_ZOOM_SPEED * seconds as f32;
            self.ship_distance = d.clamp(ORBIT_DISTANCE.0, ORBIT_DISTANCE.1);
        }
    }

    /// The menu string of the camera's title label, for the cameras that have their own
    /// (`EXTERNAL VIEW`, `SHIP CAMERA`).
    pub fn title_string(&self) -> Option<u32> {
        match self.mode {
            ViewMode::Free => Some(FREE_TITLE),
            ViewMode::Ship => Some(SHIP_TITLE),
            _ => None,
        }
    }

    /// The listener at this camera over a snapshot's own poses (headless runs: no
    /// interpolation); `station_open` as in [`ViewFrame::ears`]. The place as the game's
    /// frame takes it: the camera library's `Environment` of the view's camera
    /// (`environment`, e.g. `GameAudio::camera_environment`; none behind a station screen)
    /// through `sound_map::listening_at`.
    pub fn snapshot_ears(
        &self,
        snap: &opensh_sim::Snapshot,
        station_open: bool,
        environment: impl Fn(opensh_gamesound::sound_map::DataCamera<'_>) -> Option<i32>,
    ) -> Ears {
        let poses: Vec<UnitPose> = snap.units.iter().map(UnitPose::of).collect();
        let mut ears = self
            .frame(&poses, snap.player.as_ref().map(|p| p.id))
            .ears(station_open);
        let camera = self
            .mode
            .library_camera()
            .filter(|_| !station_open)
            .map(opensh_gamesound::sound_map::DataCamera::Named);
        ears.listening = opensh_gamesound::sound_map::listening_at(
            self.mode.vantage(station_open),
            camera.and_then(environment),
            ears.position.y,
        );
        ears
    }
}
