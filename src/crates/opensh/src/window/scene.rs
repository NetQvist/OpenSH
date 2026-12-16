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
    /// The event camera following the player's torpedoes (`crate::event_cam`).
    pub(crate) event_cam: crate::event_cam::EventCam,
    /// The remote camera riding the player's weapons in flight (`crate::remote_cam`).
    pub(crate) remote_cam: crate::remote_cam::RemoteCam,
    /// The `EventCamera` video option (the realism setting can still turn it off).
    pub(crate) event_cam_option: bool,
    /// The event camera's view of this frame (set before the HUD, completed with the
    /// world when the main frame does not show it).
    pub(crate) event_cam_view: Option<opensh_render::SecondaryView>,
    /// The sun is below the night threshold (last frame).
    pub(crate) night: bool,
    /// The victory pennants are up (raised in base, `Raise_pennants`).
    pub(crate) pennants_up: bool,
    /// The pennants flown on the player's boat (model names, point order).
    pub(crate) pennants: Vec<String>,
    /// The water on the view's lens (rain, a dipped periscope).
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
            event_cam: crate::event_cam::EventCam::new(true),
            remote_cam: crate::remote_cam::RemoteCam::default(),
            event_cam_option: true,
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
        poses: &mut [UnitPose],
        clock: SceneClock,
        sound: Option<&mut GameAudio>,
    ) {
        let SceneClock { at, rate, dt } = clock;
        // Torpedoes leaving their tubes are drawn coming out of the mouth (`launch`).
        let launches = self.effects.launches();
        crate::launch::adjust_poses(launches, at, &snap.units, poses, &self.world);
        // What the crew reacts to this frame, outside and in the room (`world::crew::cues`).
        let crew_cues = self.crews.frame_cues(
            vfs,
            f64::from(dt.unwrap_or(0.0)),
            snap,
            sound.as_deref().map(GameAudio::speech_player),
        );
        let boat = snap
            .player
            .as_ref()
            .and_then(|p| snap.units.get(p.id.index()).filter(|u| u.id == p.id));
        self.interiors
            .record(&crew_cues, crate::interior::hull_of(boat), at);
        // The crowd lines the crew's graphs said last frame (`PlayPhrase`: the cheer).
        let mut phrases = self.crews.take_phrases();
        phrases.extend(self.interiors.take_crew_phrases());
        if !phrases.is_empty()
            && let Some(s) = sound
        {
            s.say_crowd(&phrases);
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
                sites: &snap.land,
                site_mounts: &self.combat_view.site_mounts,
            },
        );
        if let Some(boat) = player.and_then(|p| snap.units.get(p.index())) {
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
                .units
                .get(p.id.index())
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

    /// Builds the frame's world: models of units seen for the first time, propellers,
    /// sinking ships, screws, launches, combat, the draw list (units, weapons, hazards,
    /// land sites, crews, land), effects and the sea; the renderer gets each part's frame.
    pub(crate) fn build(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        input: &SceneInput<'_>,
    ) -> FrameInputs {
        let SceneInput {
            snap,
            poses,
            frame,
            time,
            ..
        } = *input;
        let world_perf = crate::perf::scope(crate::perf::Stage::World);
        self.world_skipped = !self.world_seen(input);
        self.stream_models(renderer, vfs, input);
        if let Some(t0) = self.propeller_time {
            self.propellers.advance(&snap.units, time - t0);
        }
        self.propeller_time = Some(time);
        // Charges and stores with their models (bombs without one stay combat streaks).
        // The tables outlive the borrows of `self` below (an `Arc`, not a copy).
        let combat_view = Arc::clone(&self.combat_view);
        let weapons = crate::world::weapon_poses(&snap.depth_charges, &combat_view.stores);
        self.world.stream_weapons(vfs, &weapons);
        let wind = self.sea_state.wind.direction * self.sea_state.wind.speed;
        let (ships, debris) = self.build_ships(renderer, input, wind);
        self.build_marks(renderer, vfs, input, &ships);
        self.build_combat(renderer, input, wind);
        self.world.prepare_pennants(renderer, vfs, &self.pennants);
        let pennants = snap
            .player
            .as_ref()
            .filter(|_| !self.pennants.is_empty())
            .map(|p| crate::world::pennants::PennantsPose {
                unit: p.id,
                names: &self.pennants,
            });
        let scope_turns = snap
            .player
            .as_ref()
            .map(|p| crate::world::masts::ScopeTurns::of(input.view, p.id));
        self.world.draw_list(
            &snap.units,
            poses,
            frame,
            self.sea.latest(),
            &DrawOptions {
                markers: self.markers,
                propellers: &self.propellers,
                weapons: &weapons,
                ships: Some(&ships),
                debris: &debris,
                guns: Some(&self.gun_aims),
                fittings: crate::world::fittings::FittingsPose::of(snap).map(|mut f| {
                    let since = self.pennants_changed.map_or(f64::INFINITY, |t| time - t);
                    f.pennants = (self.pennants_up, since.max(0.0));
                    f
                }),
                pennants,
                scope_turns,
            },
            &mut self.instances,
        );
        // The flags, pennants and figures that wave (`world::morphs`), while a view shows
        // the world (their poses are functions of the time: nothing to catch up).
        if self.world_seen(input) {
            let morphed = self.world.pose_morphs(
                renderer,
                &snap.units,
                poses,
                frame,
                crate::world::morphs::MorphDrive {
                    fittings: crate::world::fittings::FittingsPose::of(snap).as_ref(),
                    aims: Some(&self.gun_aims),
                    now: time,
                },
            );
            if self.log_parts {
                tracing::info!("morphs: {morphed} meshes blended");
            }
        }
        self.draw_more(renderer, vfs, input);
        // The event camera also sees the own boat hidden in a first-person view.
        let hidden_world = (frame.hidden.is_some() && self.event_cam.is_open()).then(|| {
            self.draw_unhidden(
                input,
                &DrawOptions {
                    markers: self.markers,
                    propellers: &self.propellers,
                    weapons: &weapons,
                    ships: Some(&ships),
                    debris: &debris,
                    guns: Some(&self.gun_aims),
                    fittings: crate::world::fittings::FittingsPose::of(snap),
                    pennants: None,
                    scope_turns,
                },
            )
        });
        drop(world_perf);
        self.build_effects(renderer, input, wind);
        self.upload_sea(renderer, frame.origin);
        FrameInputs { hidden_world }
    }

    /// Models of units that appeared since (e.g. a new class) load on the model loader and
    /// show once they are in (`world::loader`); far ones are let go.
    fn stream_models(&mut self, renderer: &mut Renderer, vfs: &Vfs, input: &SceneInput<'_>) {
        let SceneInput { snap, frame, .. } = *input;
        let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
        self.world.set_focus(Some(frame.origin));
        self.world.stream(renderer, vfs, &snap.units);
        self.world.release_far(renderer, &snap.units);
        // Wake strips of classes whose first unit appeared since (once per class).
        self.effects.stream_hull_strips(vfs, &snap.units);
    }

    /// Damage marks where the hulls were hit (their classes' looks read once).
    fn build_marks(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        input: &SceneInput<'_>,
        ships: &crate::sinking::ShipsBuffers,
    ) {
        let SceneInput {
            snap, poses, frame, ..
        } = *input;
        self.marks.prepare(renderer, vfs, &snap.units);
        let world = &self.world;
        let shape = |u: &opensh_sim::snapshot::UnitView| world.sink_model(u).map(|m| m.0);
        let marked = self.marks.build(&crate::hull_marks::MarksInput {
            units: &snap.units,
            poses,
            origin: frame.origin,
            ships: Some(ships),
            shape: &shape,
        });
        if self.log_parts {
            tracing::info!(
                "hull marks: {} parts, {} marks",
                marked.sets.len(),
                marked.sets.iter().map(|s| s.marks.len()).sum::<usize>()
            );
        }
        marked.apply(renderer);
    }

    /// Gunfire, bursts, aircraft and searchlights for the renderer: the flashes of new
    /// shots at the muzzles of the posed guns ([`Self::lay_guns`] laid them).
    fn build_combat(&mut self, renderer: &mut Renderer, input: &SceneInput<'_>, wind: glam::DVec2) {
        let SceneInput {
            snap,
            poses,
            frame,
            time,
            ..
        } = *input;
        let world = &self.world;
        let view = &*self.combat_view;
        let props = world.prop_discs(&snap.units, poses, frame.origin);
        self.combat.place_flashes(crate::world::guns::flash_muzzles(
            world,
            crate::world::guns::MuzzleInput {
                units: &snap.units,
                poses,
                targets: &view.mount_targets,
                sites: &snap.land,
                site_mounts: &view.site_mounts,
            },
            &self.gun_aims,
        ));
        let combat = self.combat.build(&crate::combat::CombatInput {
            time,
            units: &snap.units,
            poses,
            origin: frame.origin,
            sea: self.sea.latest(),
            wind,
            view,
            props: &props,
            charges: &snap.depth_charges,
            modelled: &|name| world.weapon_modelled(name),
        });
        if self.log_parts {
            tracing::info!(
                "combat: {} flashes, {} shells, {} bursts, {} stores, {} propellers, {} trails, {} crashes, {} searchlights",
                combat.flashes.len(),
                combat.shells.len(),
                combat.bursts.len(),
                combat.stores.len(),
                combat.props.len(),
                combat.trails.len(),
                combat.crashes.len(),
                combat.beams.len()
            );
        }
        combat.with_frame(|f| renderer.set_combat(Some(f)));
    }

    /// The sea shown this frame to the renderer (its costs counted for the exit report).
    fn upload_sea(&mut self, renderer: &mut Renderer, origin: glam::DVec3) {
        let Some(g) = self.sea.latest() else {
            return;
        };
        let _perf = crate::perf::scope(crate::perf::Stage::Sea);
        match self.sea_upload.apply(renderer, g, origin) {
            Ok(d) if !d.is_zero() => {
                self.sea_stats.uploads += 1;
                self.sea_stats.upload += d;
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("sea upload: {e:#}"),
        }
    }

    /// Sinking ships (and their debris), screws and torpedo launches for the renderer.
    fn build_ships(
        &self,
        renderer: &mut Renderer,
        input: &SceneInput<'_>,
        wind: glam::DVec2,
    ) -> (
        crate::sinking::ShipsBuffers,
        Vec<opensh_render::sinking::DebrisPiece>,
    ) {
        let SceneInput {
            snap,
            poses,
            frame,
            time,
            ..
        } = *input;
        let wind3 = glam::Vec3::new(wind.x as f32, 0.0, wind.y as f32);
        let world = &self.world;
        let sink_model = |u: &opensh_sim::snapshot::UnitView| world.sink_model(u);
        let ships = self.ships.build(&crate::sinking::ShipsInput {
            time,
            units: &snap.units,
            poses,
            origin: frame.origin,
            wind: wind3,
            model: &sink_model,
        });
        let debris = ships.debris(self.world.debris_kinds());
        ships.with_frame(|f| renderer.set_ships(Some(f)));
        let screws = self.world.screws(
            &snap.units,
            poses,
            frame.origin,
            &self.propellers,
            Some(&ships),
        );
        renderer.set_screws((!screws.is_empty()).then_some(&opensh_render::ScrewsFrame {
            time,
            screws: &screws,
        }));
        let launches =
            crate::launch::visuals(&self.effects, time, &snap.units, poses, frame.origin, world);
        renderer.set_launches(Some(&launches.frame()));
        if self.log_parts {
            tracing::info!(
                "ships: {} damaged or sinking ({} broken), {} debris pieces; screws: {} with wash; launches: {} under way",
                ships.ships.len(),
                ships.ships.iter().filter(|s| s.broken()).count(),
                debris.len(),
                screws.len(),
                launches.launches.len()
            );
        }
        (ships, debris)
    }

    /// The frame's world with the own boat a first-person view hides (for the event
    /// camera): the units, the mines, nets and survivors, the land sites and the land.
    fn draw_unhidden(
        &self,
        input: &SceneInput<'_>,
        options: &DrawOptions<'_>,
    ) -> Vec<DrawInstance> {
        let SceneInput {
            snap, poses, frame, ..
        } = *input;
        let all = ViewFrame {
            hidden: None,
            ..*frame
        };
        let mut world = Vec::new();
        self.world.draw_list(
            &snap.units,
            poses,
            &all,
            self.sea.latest(),
            options,
            &mut world,
        );
        // The hazards and land sites are drawn once the main frame loaded their models
        // (`draw_more` runs first).
        self.world
            .draw_hazards(&snap.hazards, &all, self.sea.latest(), &mut world);
        self.world
            .draw_land_sites(&snap.land, &all, Some(&self.gun_aims), &mut world);
        if let Some(land) = self.land.as_ref() {
            land.draw(frame.origin, &mut world);
        }
        world
    }

    /// The rest of the frame's draw list after the units: mines, nets and survivors, the
    /// land defences, the player's bridge watch and gun crews, the land.
    fn draw_more(&mut self, renderer: &mut Renderer, vfs: &Vfs, input: &SceneInput<'_>) {
        let SceneInput {
            snap,
            poses,
            frame,
            time,
            ..
        } = *input;
        // Mines, nets and survivors (`hazards`).
        crate::memory::with_tag(crate::memory::Tag::MODELS, || {
            self.world.prepare_hazards(renderer, vfs, &snap.hazards)
        });
        self.world
            .draw_hazards(&snap.hazards, frame, self.sea.latest(), &mut self.instances);
        // The land defences (`land::SiteModels`).
        crate::memory::with_tag(crate::memory::Tag::MODELS, || {
            self.world.prepare_land_sites(renderer, vfs, &snap.land)
        });
        self.world
            .draw_land_sites(&snap.land, frame, Some(&self.gun_aims), &mut self.instances);
        // The player's bridge watch and gun crews (`world::crew`): while no view shows
        // the world they only record the game (no posing or mesh writes).
        if self.world_seen(input) {
            let at = crate::world::crew::PlayerFrame {
                snap,
                poses,
                guns: &self.gun_aims,
                time,
            };
            self.crews
                .draw_player(renderer, vfs, &self.world, at, frame, &mut self.instances);
        } else {
            self.crews.record_player(snap, poses, &self.gun_aims, time);
        }
        let seen = self.world_seen(input);
        if let Some(land) = self.land.as_mut() {
            let _tag = crate::memory::scope(crate::memory::Tag::LAND);
            let _perf = crate::perf::scope(crate::perf::Stage::Land);
            if let Err(e) = land.update(renderer, frame, UploadCap::FRAME) {
                tracing::warn!("land: {e:#}");
            }
            // The stream follows the eye while hidden (no tiles missing when the world
            // shows again); the harbour pieces are listed only for a view of the world.
            if seen {
                land.draw(frame.origin, &mut self.instances);
            }
        }
    }

    /// Wakes, bursts, smoke and the water on the hulls for the renderer.
    fn build_effects(
        &mut self,
        renderer: &mut Renderer,
        input: &SceneInput<'_>,
        wind: glam::DVec2,
    ) {
        let SceneInput {
            snap,
            poses,
            frame,
            view,
            time,
            ..
        } = *input;
        let world = &self.world;
        let shape = |u: &opensh_sim::snapshot::UnitView| world.shape(u);
        let effects_perf = crate::perf::scope(crate::perf::Stage::Effects);
        let effects_tag = crate::memory::scope(crate::memory::Tag::EFFECTS);
        let effects_input = EffectsInput {
            time,
            units: &snap.units,
            poses,
            origin: frame.origin,
            sea: self.sea.latest(),
            wind,
            periscope: snap.player.as_ref().map(|p| (p.id, view.periscope_height)),
            shape: &shape,
        };
        // No view shows the world (a room, a full-screen page): nothing to build, the
        // renderer draws none of it; only the state the next build goes on from.
        if !self.world_seen(input) {
            self.effects.record_hidden(&effects_input);
            return;
        }
        // The player's diesels (its exhaust) and the classes' spray generators (handed to
        // the renderer when a class was added).
        self.effects
            .set_player_diesels(snap.player.as_ref().map(|p| (p.id, p.on_diesels)));
        self.effects.apply_hull_sprays(renderer);
        let effects = self.effects.build(&effects_input);
        drop(effects_tag);
        drop(effects_perf);
        if self.log_parts {
            tracing::info!(
                "effects: {} wakes, {} bursts, {} smoke sources",
                effects.wakes.len(),
                effects.points.len(),
                effects.smoke.len()
            );
        }
        effects.with_frame(|f| renderer.set_effects(Some(f)));
        renderer.set_hull_water(Some(&opensh_render::HullWaterFrame {
            hulls: &effects.hulls,
        }));
        renderer.set_hull_streams(&effects.streams, &effects.streamed_hulls);
        renderer.set_hull_bubbles(&effects.bubbles);
    }

    /// Lights the frame (sky, flares) and picks what it shows: the boat's room when one is
    /// open (its camera, light and instances, its exposure), else the world; the event
    /// camera gets the world when the main frame does not show it.
    #[expect(clippy::float_cmp, reason = "any change of the setting applies")]
    pub(crate) fn compose(
        &mut self,
        renderer: &mut Renderer,
        input: &SceneInput<'_>,
        mut built: FrameInputs,
    ) -> FrameDesc<'_> {
        let SceneInput {
            frame, time, dt, ..
        } = *input;
        self.catch_up_world(renderer, input);
        let lighting = self.light(renderer, input);
        // Indoors: the room's camera, light and instances instead of the world's.
        // The room's crew stands still with the outdoor figures (`CharacterAnim`).
        let crew_time = self.crews.posed_time(time);
        let room = match indoor_state(input) {
            Some((gauges, hull)) => self
                .interiors
                .frame(renderer, &gauges, hull, self.night, crew_time),
            None => None,
        };
        // The event camera sees the world even when the main frame does not (a room, or
        // the own boat hidden in a first-person view).
        if let Some(mut view) = self.event_cam_view.take()
            && (room.is_some() || frame.hidden.is_some())
        {
            let world = match built.hidden_world.take() {
                Some(w) => w,
                None => self.instances.clone(),
            };
            view.world = Some(opensh_render::SecondaryWorld {
                lighting,
                instances: world,
            });
            if let Err(e) = renderer.set_secondary_view(Some(view)) {
                tracing::warn!("event camera: {e}");
            }
        }
        match room {
            Some((f, instances)) => {
                let mut e = renderer.exposure_settings();
                if self.outdoor_exposure.is_none() {
                    self.outdoor_exposure = Some(e);
                }
                if e.compensation_ev != f.exposure_compensation_ev {
                    e.compensation_ev = f.exposure_compensation_ev;
                    renderer.set_exposure_settings(e);
                }
                FrameDesc {
                    camera: f.camera,
                    lighting: f.lighting,
                    instances,
                    delta_time: dt,
                }
            }
            None => {
                if let Some(e) = self.outdoor_exposure.take() {
                    renderer.set_exposure_settings(e);
                }
                FrameDesc {
                    camera: frame.camera,
                    lighting,
                    instances: &self.instances,
                    delta_time: dt,
                }
            }
        }
    }

    /// The event camera opened after the build left the world's effects and land out:
    /// they are added now.
    fn catch_up_world(&mut self, renderer: &mut Renderer, input: &SceneInput<'_>) {
        if !self.world_skipped || !self.world_seen(input) {
            return;
        }
        self.world_skipped = false;
        let wind = self.sea_state.wind.direction * self.sea_state.wind.speed;
        self.build_effects(renderer, input, wind);
        if let Some(land) = self.land.as_ref() {
            land.draw(input.frame.origin, &mut self.instances);
        }
    }

    /// The frame's light: the sky at the shown time, the storm's lightning and lens drops,
    /// the flares; whether it is night (the HUD's and the rooms' lamps).
    fn light(
        &mut self,
        renderer: &mut Renderer,
        input: &SceneInput<'_>,
    ) -> opensh_render::Lighting {
        let origin = input.frame.origin;
        let mut lighting = self.sky.apply(renderer, input.time, origin);
        self.apply_storm(renderer, input);
        crate::combat::light_by_flares(&mut lighting, &self.combat_view, origin);
        self.night = self.sky.sun().sun_elevation_deg() < crate::game_hud::NIGHT_SUN_ELEVATION;
        lighting
    }

    /// The event camera of this frame: whether it may show (the `EventCamera` option and
    /// the realism's `barred`), its camera as the renderer's secondary view, and its window
    /// and icons on the original HUD `ghud` (`None`: the text HUD, which has no window for
    /// it) of a `size` screen, for the units' `poses` seen from `frame` at `time`.
    pub(crate) fn update_event_cam(
        &mut self,
        renderer: &mut Renderer,
        ghud: Option<&mut GameHud>,
        barred: bool,
        (poses, frame, time): (&[UnitPose], &ViewFrame, f64),
        (w, h): (u32, u32),
    ) {
        self.event_cam.set_enabled(self.event_cam_option && !barred);
        self.event_cam_view = None;
        let Some(g) = ghud else {
            let _ = renderer.set_secondary_view(None);
            return;
        };
        let sea = self.sea.latest();
        let height = |x: f64, z: f64| sea.map_or(0.0, |s| s.height(glam::DVec2::new(x, z)));
        let camera = self.event_cam.camera(time, poses, frame.origin, &height);
        let window = camera.and_then(|camera| {
            let layout = self.event_cam.window(&mut g.ui, w, h)?;
            let (pw, ph) = layout.picture_size();
            let view = opensh_render::SecondaryView {
                camera,
                width: pw,
                height: ph,
                world: None,
                blur: self.event_cam.blur(time, pw),
            };
            match renderer.set_secondary_view(Some(view.clone())) {
                Ok(Some(picture)) => {
                    self.event_cam_view = Some(view);
                    Some((layout, picture, (pw, ph)))
                }
                Ok(None) => None,
                Err(e) => {
                    tracing::warn!("event camera: {e}");
                    None
                }
            }
        });
        if window.is_none() {
            let _ = renderer.set_secondary_view(None);
        }
        let icons = g.event_cam_icons(&self.event_cam.icon_kinds(), h);
        g.set_event_cam(Some(crate::game_hud::EventCamHud { window, icons }));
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
    let boat = snap.units.get(p.id.index()).filter(|u| u.id == p.id);
    let t = info.time_at(time);
    let hours = f64::from(t.hour) + f64::from(t.minute) / 60.0 + t.second / 3600.0;
    let mut gauges = crate::interior::gauges(p, boat, hours);
    gauges.hatches = crate::interior::hatches_of(p, snap.tick.seconds());
    (gauges.by_type, gauges.by_command) = hydrophone.dial_values();
    Some((gauges, crate::interior::hull_of(boat)))
}

/// The view's filters on the renderer: the periscope's blur (`crate::periscope::scene_blur`)
/// at a screen `height` pixels high, and whether an opaque full-screen page hides the 3D
/// view (`world_hidden`: only the interface is drawn).
pub(crate) fn set_view_filters(
    renderer: &mut Renderer,
    view: &View,
    snap: &Snapshot,
    height: u32,
    world_hidden: bool,
) {
    renderer.set_scene_blur(crate::periscope::scene_blur(view, snap, height as f32));
    renderer.set_world_hidden(world_hidden);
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
        let wet = self.lens.update(
            dt.unwrap_or(0.0),
            crate::sky::wet_lens_view(frame.mode),
            clearance,
            self.sky.lens_wetness(),
        );
        if self.log_parts {
            tracing::info!("lens: wetness {wet:?}, {clearance:.2} m above the sea");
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
        let still = bare(include_str!("../headless.rs"));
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
