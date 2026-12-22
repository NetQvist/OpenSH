//! The game's 3D scene ([`Scene3d`]): world models, land, sky, sea, effects, sinking ships,
//! combat, propellers, guns, crews, the boat's rooms and the event camera. Each frame
//! [`Scene3d::advance`] moves it to the shown time, [`Scene3d::build`] hands the renderer
//! its world, effects and sea, and [`Scene3d::compose`] lights it and picks the camera
//! (outside or the room) for the frame.
//!
//! It is the game's one frame-assembly path: the window's frame (`frame.rs`) and the
//! headless still (`crate::headless`, with a fixed clock: one frame at the simulation's
//! time, its land and models loaded first, the sea of [`crate::sea::evaluate`] through
//! [`SeaWorker::fixed`]) both drive it, so a still shows what the game shows.

use super::*;
use crate::view::ViewFrame;
use opensh_sim::pose::UnitPose;

mod build;
mod compose;

/// Sea cost counters (wall time, summed) for the exit report.
#[derive(Debug, Default)]
pub(crate) struct SeaStats {
    pub(crate) grids: u32,
    pub(crate) fft: Duration,
    pub(crate) uploads: u32,
    pub(crate) upload: Duration,
}

/// What a mission's scene starts from ([`Scene3d::new`]).
pub(crate) struct SceneStart {
    pub(crate) world: World,
    pub(crate) land: Option<Land>,
    pub(crate) sky: MissionSky,
    pub(crate) effects: EffectsTracker,
    pub(crate) sea: SeaWorker,
    pub(crate) sea_state: SeaState,
    /// Debug marker poles from the start (`--markers`).
    pub(crate) markers: bool,
}

/// The 3D world of one mission.
pub(crate) struct Scene3d {
    pub(crate) world: World,
    /// Terrain and harbours (`None`: no world data, or `--no-land`).
    pub(crate) land: Option<Land>,
    /// When the loading screen started waiting for the land.
    pub(crate) land_wait: Option<Instant>,
    /// Distinct models to load when loading started (the loading screen's progress).
    pub(crate) load_total: Option<usize>,
    /// Sun, moon, stars and weather.
    pub(crate) sky: MissionSky,
    /// Wakes, bursts and smoke.
    pub(crate) effects: EffectsTracker,
    /// Damaged and sinking ships.
    pub(crate) ships: crate::sinking::SinkTracker,
    /// Hits on the hulls, for their damage marks.
    pub(crate) marks: crate::hull_marks::MarkTracker,
    /// Gunfire and aircraft effects.
    pub(crate) combat: crate::combat::CombatTracker,
    /// The newest guns and aircraft tables.
    pub(crate) combat_view: Arc<crate::combat::CombatView>,
    /// Propeller angles and the simulation time they were advanced to.
    pub(crate) propellers: PropellerPhases,
    pub(crate) propeller_time: Option<f64>,
    /// The gun mounts' lays and the simulation time they were laid at.
    pub(crate) gun_aims: crate::world::guns::GunAims,
    /// The player's bridge watch and gun crews.
    pub(crate) crews: crate::world::crew::Crews,
    pub(crate) gun_time: Option<f64>,
    /// Debug marker poles over submerged boats and torpedoes (Shift+F12).
    pub(crate) markers: bool,
    /// Rooms whose "no interior" notice was logged (bit 1 command room, 2 radio room).
    pub(crate) interior_notice: u8,
    /// The boat's rooms (`crate::interior`).
    pub(crate) interiors: crate::interior::Interiors,
    /// What the stations show, loaded behind the loading screen ([`Game::load_step`]).
    pub(crate) preload: crate::preload::Preload,
    /// A room to show (`Some(None)`: leave the interior), applied at the next frame (it
    /// needs the renderer).
    pub(crate) want_interior: Option<Option<crate::interior::Place>>,
    /// The exposure settings outside, kept while indoors.
    pub(crate) outdoor_exposure: Option<opensh_render::ExposureSettings>,
    pub(crate) instances: Vec<DrawInstance>,
    /// This frame's build saw no view of the world: the effects and the land's pieces
    /// were left out ([`Self::compose`] adds them if the event camera opened since).
    pub(crate) world_skipped: bool,
    pub(crate) sea: SeaWorker,
    pub(crate) sea_state: SeaState,
    pub(crate) sea_upload: SeaUpload,
    pub(crate) sea_stats: SeaStats,
    /// The event camera following the player's torpedoes (`opensh_hud::event_cam`).
    pub(crate) event_cam: opensh_hud::event_cam::EventCam,
    /// The remote camera riding the player's weapons in flight (`crate::remote_cam`).
    pub(crate) remote_cam: crate::remote_cam::RemoteCam,
    /// The `EventCamera` video option (the realism setting can still turn it off).
    pub(crate) event_cam_option: bool,
    /// Opt-in help for dark water in the external orbit camera.
    pub(crate) underwater_visibility: bool,
    /// The event camera's view of this frame (set before the HUD, completed with the
    /// world when the main frame does not show it).
    pub(crate) event_cam_view: Option<opensh_render::SecondaryView>,
    /// The sun is below the night threshold (last frame).
    pub(crate) night: bool,
    /// The victory pennants are up (raised in base, `Raise_pennants`).
    pub(crate) pennants_up: bool,
    /// The pennants flown on the player's boat (model names, point order).
    pub(crate) pennants: Vec<String>,
    /// The water and the dip blur on the view's lens (rain, a dipped camera).
    pub(crate) lens: crate::sky::LensWater,
    /// When the pennants were last raised or lowered (simulation seconds).
    pub(crate) pennants_changed: Option<f64>,
    /// Lightning shown this many seconds into the schedule's next flash instead of the
    /// frame's time (headless `--flash-age`, a testing aid; `None` in the game).
    pub(crate) flash_age: Option<f32>,
    /// Log what each part of a build holds (the headless still's log; off in the window,
    /// which builds every frame).
    pub(crate) log_parts: bool,
}

/// What one frame of the scene is built from.
pub(crate) struct SceneInput<'a> {
    pub(crate) snap: &'a Snapshot,
    /// The interpolated poses of the shown time.
    pub(crate) poses: &'a [UnitPose],
    /// The camera of the frame.
    pub(crate) frame: &'a ViewFrame,
    pub(crate) view: &'a View,
    pub(crate) info: &'a MissionInfo,
    /// Simulation time shown.
    pub(crate) time: f64,
    /// Wall time since the last frame (`None`: the first frame).
    pub(crate) dt: Option<f32>,
    /// The sound station's dial and knob (the radio room's hydrophone dials show them).
    pub(crate) hydrophone: &'a crate::hydrophone::HydrophoneStation,
    /// The main view shows the outside world: no room and no opaque full-screen page
    /// over it (the event camera's inset shows it too, [`Scene3d::world_seen`]).
    pub(crate) world_shown: bool,
    /// The mark on the sea over the player's dived boat is switched off (Ctrl+NumPad Del).
    pub(crate) mark_hidden: bool,
}

/// What [`Scene3d::build`] leaves for [`Scene3d::compose`] besides its own instances.
pub(crate) struct FrameInputs {
    /// The world with the own boat a first-person view hides (for the event camera).
    hidden_world: Option<Vec<DrawInstance>>,
}

/// The scene's clock of a frame ([`Scene3d::advance`]): the shown simulation time, the
/// rate the display clock runs at and the frame's wall time step (`None`: a still).
#[derive(Debug, Clone, Copy)]
pub(crate) struct SceneClock {
    /// The shown time, seconds.
    pub(crate) at: f64,
    /// The display clock's rate.
    pub(crate) rate: f64,
    /// The frame's wall time step, seconds.
    pub(crate) dt: Option<f32>,
}

impl Scene3d {
    /// The scene of a mission start: nothing loaded yet.
    pub(crate) fn new(start: SceneStart) -> Self {
        Self {
            world: start.world,
            land: start.land,
            land_wait: None,
            load_total: None,
            sky: start.sky,
            effects: start.effects,
            ships: crate::sinking::SinkTracker::default(),
            marks: crate::hull_marks::MarkTracker::default(),
            combat: crate::combat::CombatTracker::default(),
            combat_view: Arc::default(),
            propellers: PropellerPhases::default(),
            propeller_time: None,
            gun_aims: crate::world::guns::GunAims::default(),
            crews: crate::world::crew::Crews::default(),
            gun_time: None,
            markers: start.markers,
            interior_notice: 0,
            interiors: crate::interior::Interiors::default(),
            preload: crate::preload::Preload::default(),
            want_interior: None,
            outdoor_exposure: None,
            instances: Vec::new(),
            world_skipped: false,
            sea: start.sea,
            sea_state: start.sea_state,
            sea_upload: SeaUpload::default(),
            sea_stats: SeaStats::default(),
            event_cam: opensh_hud::event_cam::EventCam::new(true),
            remote_cam: crate::remote_cam::RemoteCam::default(),
            event_cam_option: true,
            underwater_visibility: false,
            event_cam_view: None,
            night: false,
            pennants_up: false,
            pennants: Vec::new(),
            pennants_changed: None,
            lens: crate::sky::LensWater::default(),
            flash_age: None,
            log_parts: false,
        }
    }

    /// Logs the average sea costs.
    pub(crate) fn report_sea(&self) {
        let s = &self.sea_stats;
        let avg = |d: Duration, n: u32| d.as_secs_f64() * 1e3 / f64::from(n.max(1));
        tracing::info!(
            "sea: {} grid sets, FFT {:.2} ms avg (worker thread); {} uploads, set_ocean {:.2} ms avg (render thread)",
            s.grids,
            avg(s.fft, s.grids),
            s.uploads,
            avg(s.upload, s.uploads)
        );
    }

    /// Frees the scene's GPU resources and clears the renderer's frames (the land, rooms,
    /// crews, effects, sea and world).
    pub(crate) fn release(mut self, renderer: &mut Renderer) {
        if let Some(land) = self.land {
            tracing::info!("{}", land.summary());
            land.release(renderer);
        }
        self.interiors.leave(renderer);
        self.interiors.unload(renderer);
        self.crews.release(renderer);
        if let Some(e) = self.outdoor_exposure.take() {
            renderer.set_exposure_settings(e);
        }
        renderer.set_interior(None);
        renderer.set_effects(None);
        renderer.set_ships(None);
        renderer.set_combat(None);
        renderer.set_screws(None);
        renderer.set_launches(None);
        renderer.set_hull_water(None);
        renderer.set_hull_streams(&[], &[]);
        renderer.set_hull_bubbles(&[]);
        renderer.set_surface_marks(&[]);
        renderer.set_terrain(None);
        renderer.reset_exposure();
        renderer.set_overlay(None);
        renderer.set_weather(None);
        renderer.set_night_sky(None);
        if let Err(e) = renderer.set_ocean(None) {
            tracing::warn!("clearing the sea: {e}");
        }
        self.world.release(renderer);
    }

    /// Moves the scene to the shown time `at` (the display clock runs at `rate`):
    /// torpedoes leaving their tubes, what the crew reacts to (its crowd lines to
    /// `sound`), the sea's grids.
    pub(crate) fn advance(
        &mut self,
        vfs: &Vfs,
        snap: &Snapshot,
        _poses: &mut [UnitPose],
        clock: SceneClock,
        sound: Option<&mut GameAudio>,
    ) {
        let SceneClock { at, rate, dt } = clock;
        // What the crew reacts to this frame, outside and in the room (`world::crew::cues`).
        let mut crew_cues = self.crews.frame_cues(
            vfs,
            f64::from(dt.unwrap_or(0.0)),
            snap,
            sound.as_deref().map(GameAudio::speech_player),
        );
        // The gramophone's play and stop for the rooms' props (`opensh_assets::fittings`).
        let mut sound = sound;
        if let Some(order) = sound
            .as_deref_mut()
            .and_then(GameAudio::take_gramophone_cue)
        {
            crew_cues.orders.push(order);
        }
        let boat = snap.player.as_ref().and_then(|p| snap.unit(p.id));
        self.interiors
            .record(&crew_cues, crate::interior::hull_of(boat), at);
        self.interiors.record_motion(boat, snap.tick.seconds());
        // The crowd lines the crew's graphs said last frame (`PlayPhrase`: the cheer).
        let mut phrases = self.crews.take_phrases();
        phrases.extend(self.interiors.take_crew_phrases());
        if let Some(s) = sound {
            s.set_watch_rest(self.crews.watch_rest());
            if !phrases.is_empty() {
                s.say_crowd(&phrases);
            }
        }
        // The sea at the shown time: the worker's grids asked ahead, blended (`sea.rs`),
        // scaled by position as the simulation's hulls ride it (`weather::local_sea`).
        self.sea.set_scale(std::sync::Arc::clone(&snap.sea_scale));
        if self.sea.present(self.sea_state, at, rate)
            && let Some(g) = self.sea.latest()
        {
            self.sea_stats.grids += 1;
            self.sea_stats.fft += g.cost;
        }
    }

    /// Lays the guns (the one looked from follows the view) and moves the gun cameras with
    /// them (`world::guns`). The first lay of a scene (no earlier simulation time, or no
    /// wall time `wall` for the player's gun: a still, a loaded game) puts them on their
    /// targets at once; later ones slew.
    pub(crate) fn lay_guns(
        &mut self,
        view: &mut View,
        snap: &Snapshot,
        poses: &[UnitPose],
        time: f64,
        wall: Option<f32>,
    ) {
        let player = snap.player.as_ref().map(|p| p.id);
        let sim = self.gun_time.map(|t0| (time - t0).max(0.0));
        self.gun_time = Some(time);
        self.gun_aims.update(
            &self.world,
            &crate::world::guns::AimInput {
                units: &snap.units,
                poses,
                targets: &self.combat_view.mount_targets,
                player: crate::world::guns::PlayerAim::of(view, player),
                sim_seconds: sim,
                wall_seconds: wall.map(f64::from),
                time,
                sites: &snap.land,
                site_mounts: &self.combat_view.site_mounts,
            },
        );
        if let Some(boat) = player.and_then(|p| snap.unit(p)) {
            view.stations = self.world.posed_station_eyes(boat, &self.gun_aims);
        }
    }

    /// The periscope camera's height, and the optic's eye at its scope's drawn head
    /// (`World::mast_head`).
    pub(crate) fn place_periscope_eye(&self, view: &mut View, snap: &Snapshot) {
        if let Some(p) = &snap.player {
            view.stabilize = !p.realism.no_stabilize_view;
            view.periscope_height = crate::session::periscope_camera_height(p, view.mode);
            let scope = crate::session::periscope_scope(view.mode);
            view.periscope_eye = snap
                .unit(p.id)
                .and_then(|u| self.world.mast_head(u, scope))
                .map(|h| h.as_dvec3());
        }
    }

    /// The remote camera's shot at `time` on the weapon it follows (`None`: none in this
    /// frame), over the sea shown (`crate::remote_cam`).
    pub(crate) fn remote_shot(
        &mut self,
        player: Option<opensh_sim::UnitId>,
        poses: &[UnitPose],
        time: f64,
    ) -> Option<(glam::DVec3, glam::DVec3)> {
        let sea = self.sea.latest();
        let height = |x: f64, z: f64| sea.map_or(0.0, |s| s.height(glam::DVec2::new(x, z)));
        self.remote_cam
            .shot(time, poses, &self.combat_view, player, &height)
    }

    /// Whether a view of the frame shows the outside world: the main view (no room, no
    /// full-screen page) or the event camera's inset (which sees it from a room too).
    fn world_seen(&self, input: &SceneInput<'_>) -> bool {
        (input.world_shown && !self.interiors.is_shown()) || self.event_cam.is_open()
    }
}

/// The boat's room state of the frame: its gauges at the mission's clock (the hatches, the
/// hydrophone's dials) and the hull's attitude; `None` without a player.
fn indoor_state(
    input: &SceneInput<'_>,
) -> Option<(
    opensh_assets::interior::InteriorState,
    opensh_assets::interior::HullAttitude,
)> {
    let SceneInput {
        snap,
        info,
        time,
        hydrophone,
        ..
    } = *input;
    let p = snap.player.as_ref()?;
    let boat = snap.unit(p.id);
    let t = info.time_at(time);
    let hours = f64::from(t.hour) + f64::from(t.minute) / 60.0 + t.second / 3600.0;
    let mut gauges = crate::interior::gauges(p, boat, hours);
    gauges.hatches = crate::interior::hatches_of(p, snap.tick.seconds());
    (gauges.by_type, gauges.by_command) = hydrophone.dial_values();
    Some((gauges, crate::interior::hull_of(boat)))
}

/// The view's filters on the renderer: the periscope's blur (`crate::periscope::scene_blur`)
/// at a screen `height` pixels high, whether an opaque full-screen page hides the 3D view
/// (`world_hidden`: only the interface is drawn), and the near blasts' screen fade at shown
/// time `time` (`View::screen_fade`).
pub(crate) fn set_view_filters(
    renderer: &mut Renderer,
    view: &View,
    snap: &Snapshot,
    height: u32,
    world_hidden: bool,
    time: f64,
) {
    renderer.set_scene_blur(opensh_hud::periscope::scene_blur(view, snap, height as f32));
    renderer.set_world_hidden(world_hidden);
    renderer.set_screen_fade(view.screen_fade(time));
}

impl Scene3d {
    /// The lightning around the player's boat and the drops on the view's lens this frame
    /// (`crate::sky::MissionSky::apply_storm`); with [`Self::flash_age`] the schedule's
    /// next flash that far into it.
    fn apply_storm(&mut self, renderer: &mut Renderer, input: &SceneInput<'_>) {
        let SceneInput {
            snap,
            poses,
            frame,
            time,
            dt,
            ..
        } = *input;
        let eye = frame.camera.position;
        let eye_world = frame.origin + eye.as_dvec3();
        // At the player's boat on the sea (the camera's place without one): the flashes
        // stand around the boat, not the camera.
        let boat = snap
            .player
            .as_ref()
            .and_then(|p| poses.iter().find(|u| u.id == p.id))
            .map_or(eye_world, |p| p.position);
        let anchor = (glam::DVec3::new(boat.x, 0.0, boat.z) - frame.origin).as_vec3();
        let sea_y = self.sea.latest().map_or(0.0, |s| {
            s.height(glam::DVec2::new(eye_world.x, eye_world.z))
        });
        let clearance = (eye_world.y - sea_y) as f32;
        let lens = self.lens.update(
            dt.unwrap_or(0.0),
            crate::sky::LensCamera::of(input.view, frame.mode),
            clearance,
            self.sky.lens_wetness(),
        );
        let wet = lens.wet;
        if self.log_parts {
            tracing::info!("lens: {lens:?}, {clearance:.2} m above the sea");
        }
        // The dip blur through the scene's blur, over the view's own (the periscope's).
        if lens.blur > 0.0 {
            let px = lens.blur * input.view.cameras.blur_px;
            renderer.set_scene_blur(renderer.scene_blur().max(px));
        }
        let at = match self.flash_age {
            Some(age) => self
                .sky
                .next_flash(time, anchor, eye, frame.camera.forward())
                .map_or(time, |t| t + f64::from(age.max(0.0))),
            None => time,
        };
        let clock = self.lens.clock;
        self.sky.apply_storm(renderer, at, anchor, eye, wet, clock);
    }
}

impl Game {
    /// The event camera of this frame ([`Scene3d::update_event_cam`]) on the window's HUD.
    pub(super) fn update_event_cam(
        &mut self,
        renderer: &mut Renderer,
        poses: &[UnitPose],
        frame: &ViewFrame,
        time: f64,
    ) {
        let size = (self.size.width.max(1), self.size.height.max(1));
        let barred = self
            .link
            .latest()
            .and_then(|s| s.player.as_ref().map(|p| p.realism.no_event_camera))
            .unwrap_or(false);
        self.scene.update_event_cam(
            renderer,
            self.hud.ghud.as_mut(),
            barred,
            (poses, frame, time),
            size,
        );
    }
}

#[cfg(test)]
mod tests {
    /// The window's frame and the headless still assemble the 3D frame through the same
    /// scene: both call its steps, and the still hands the renderer no frame part of its
    /// own (`game/rendering.md`, "One frame-assembly path").
    #[test]
    fn the_still_and_the_window_build_frames_with_one_scene() {
        // Without white space: calls are formatted over several lines.
        let bare = |s: &str| s.split_whitespace().collect::<String>();
        let still = bare(
            &[
                include_str!("../headless.rs"),
                include_str!("../headless/shots.rs"),
                include_str!("../headless/still.rs"),
                include_str!("../headless/hud_shot.rs"),
                include_str!("../headless/shot_tools.rs"),
            ]
            .concat(),
        );
        let window = bare(include_str!("frame.rs"));
        for step in [
            "scene.advance(",
            "scene.lay_guns(",
            "scene.place_periscope_eye(",
            "scene.build(",
            "update_event_cam(",
            "set_view_filters(",
            "scene.compose(",
        ] {
            assert!(still.contains(step), "the still skips {step}");
            assert!(window.contains(step), "the window skips {step}");
        }
        for part in [
            "draw_list(",
            "set_ships(",
            "set_combat(",
            "set_screws(",
            "set_launches(",
            "set_effects(",
            "set_hull_water(",
            "set_ocean(",
            "set_scene_blur(",
            "set_secondary_view(",
            "apply_storm(",
            "light_by_flares(",
            "interiors.frame(",
        ] {
            assert!(!still.contains(part), "the still builds {part} itself");
        }
    }
}
