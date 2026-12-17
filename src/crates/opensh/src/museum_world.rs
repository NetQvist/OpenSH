//! The museum's live scene: the data's museum mission (`data/Museum/Museum.mis`) run as a
//! small world (its date and time, weather, sea and moving units) that the museum's chosen
//! model is shown in (`crate::modes::MuseumView`).
//!
//! The original shows the museum's models in a live scene of that mission (the observer,
//! 2026-12-13, `notes/observed/ui/academy-and-museum.md`). The simulation is stepped here on
//! the render thread (three units); the sea comes from its own worker, the sky from the
//! mission's sun and weather as in a mission (`crate::sky`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use anyhow::{Context, Result};
use glam::{DVec2, DVec3};
use opensh_assets::AssetCache;
use opensh_fxdata::sinking::DataSprite;
use opensh_ocean::SeaState;
use opensh_render::{DrawInstance, Lighting, Renderer};
use opensh_sim::data::UnitCatalog;
use opensh_sim::mission::mis::{AIR_CATEGORY, MisGroup, MisUnit, MisWaypoint};
use opensh_sim::physics::KNOT;
use opensh_sim::state::{ClassParams, UnitId};
use opensh_sim::{SimEvent, SimState, Snapshot, UnitKind};
use opensh_ui::screens::museum::{Category, MuseumView};
use opensh_vfs::Vfs;

use crate::effects::{EffectsInput, EffectsTracker, deck_height};
use crate::sea::{self, SeaGrids, SeaUpload, SeaWorker};
use crate::session::MissionInfo;
use crate::sky::{self, MissionSky};
use crate::view::{ViewFrame, ViewMode};
use crate::world::crew::{CrewInput, Crews};
use crate::world::{DrawOptions, PreparedModel, PropellerPhases, World};

/// The museum mission (all three data sets have it).
pub const MUSEUM_MISSION: &str = "data/Museum/Museum.mis";

/// Simulated seconds stepped at most per frame (a long frame does not stall the menu).
const MAX_STEP_S: f64 = 0.25;
/// Share of its top speed a ship of the museum sails at (twoteam/behaviour_spec_two_team.md
/// 10.4 (A); no data key holds it).
const SHIP_SPEED_SHARE: f64 = 0.4;
/// Height an aircraft of the museum flies at, metres (twoteam/behaviour_spec_two_team.md
/// 10.4 (A); no data key holds it).
const AIR_HEIGHT_M: f64 = 130.0;
/// How far ahead the shown unit's course runs, map metres (it keeps sailing for any time
/// the page stays open; *ours*).
const COURSE_LENGTH_M: f64 = 4.0e6;
/// How far west of the scene's origin the shown unit starts and sails north, map metres:
/// clear of the museum mission's own traffic, which stays within about 4.5 km of the origin
/// in every set (the boat's loop, the merchant's laps; `data/Museum/Museum.mis`), so a ship
/// never meets them (*ours*; aircraft take no part in collisions).
const CLEAR_OF_SCENE_M: f64 = 8000.0;

/// What the scene's worker threads build for the GPU, one piece at a time.
#[derive(Debug)]
enum Built {
    /// A unit's model.
    Model(Box<PreparedModel>),
    /// The data's particle sprites (smoke, flames, bubbles).
    Sprites(Vec<DataSprite>),
}

/// The museum mission loaded without the GPU (on a loader thread: the unit catalogue of a
/// mod pack takes seconds): its simulation, weather started, and its sky; its units'
/// models build on worker threads meanwhile and arrive through `built`.
pub struct SceneStart {
    state: SimState,
    weather: opensh_sim::mission::Weather,
    sky: MissionSky,
    date: u32,
    catalog: UnitCatalog,
    hold: Arc<opensh_assets::shared::Hold>,
    out: Sender<Built>,
    built: Receiver<Built>,
}

impl std::fmt::Debug for SceneStart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SceneStart")
            .field("units", &self.state.units.len())
            .field("date", &self.date)
            .finish_non_exhaustive()
    }
}

impl SceneStart {
    /// Loads the data set's museum mission and starts its weather. `cancel` set stops the
    /// load after its current step (an error) and the model builders not yet started.
    pub fn load(vfs: &Vfs, cancel: &Arc<AtomicBool>) -> Result<Self> {
        let start = Instant::now();
        let cancelled = || -> Result<()> {
            if cancel.load(Ordering::Relaxed) {
                anyhow::bail!("museum scene load cancelled");
            }
            Ok(())
        };
        cancelled()?;
        // The data its readers and model builders share (the libraries, the library files
        // read for a few values, the large scenes) is made once for the preload
        // (`opensh_assets::shared`), held until the last builder ends.
        let hold = Arc::new(opensh_assets::shared::hold());
        let catalog = UnitCatalog::build(vfs);
        let mut scenario = opensh_sim::mission::load_mission_with(vfs, &catalog, MUSEUM_MISSION, 0)
            .with_context(|| format!("loading {MUSEUM_MISSION}"))?;
        let weather = sea::scenario_weather(scenario.weather, true, None);
        let info = MissionInfo::of(&scenario)?;
        let sea_type = sky::sea_type(vfs, &info);
        sky::start_weather(&mut scenario.state, weather, &info, sea_type);
        scenario.state.sea.prepare();
        tracing::info!(
            units = scenario.state.units.len(),
            "museum: {MUSEUM_MISSION} loaded in {:.2?}",
            start.elapsed()
        );
        cancelled()?;
        let date = info.date_yyyymmdd();
        let (out, built) = channel();
        spawn_builders(vfs, &scenario.state, date, cancel, &hold, &out);
        Ok(SceneStart {
            state: scenario.state,
            weather,
            sky: MissionSky::new(info, sky::mission_weather(&weather, &info, sea_type))
                .with_water(vfs, sea_type),
            date,
            catalog,
            hold,
            out,
            built,
        })
    }
}

/// Starts the worker threads that build the scene's unit models (one thread per distinct
/// model; the main thread only uploads them) and the particle sprites; the pieces arrive
/// on the returned channel as they finish. Threads that cannot start are logged; their
/// units are then never drawn. A thread that starts after `cancel` is set builds nothing.
fn spawn_builders(
    vfs: &Vfs,
    state: &SimState,
    date: u32,
    cancel: &Arc<AtomicBool>,
    hold: &Arc<opensh_assets::shared::Hold>,
    out: &Sender<Built>,
) {
    let mut models: Vec<String> = Snapshot::capture(state)
        .units
        .iter()
        .filter(|u| u.kind != UnitKind::Torpedo && !u.model.is_empty())
        .map(|u| u.model.to_string())
        .collect();
    models.sort_unstable();
    models.dedup();
    let roots = vfs.roots().to_vec();
    let mut jobs: Vec<(String, Option<String>)> =
        models.into_iter().map(|m| (m.clone(), Some(m))).collect();
    jobs.push(("sprites".into(), None));
    for (name, model) in jobs {
        let out = out.clone();
        let roots = roots.clone();
        let cancel = Arc::clone(cancel);
        let hold = Arc::clone(hold);
        let spawned = std::thread::Builder::new()
            .name(format!("museum-build {name}"))
            .spawn(move || {
                let _hold = hold;
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(vfs) = Vfs::shared(roots) else { return };
                let mut cache = AssetCache::new();
                let piece = match model {
                    Some(path) => Built::Model(Box::new(PreparedModel::build(
                        &vfs, &mut cache, &path, date,
                    ))),
                    None => Built::Sprites(opensh_fxdata::sinking::data_sprites(&vfs, &mut cache)),
                };
                let _ = out.send(piece);
            });
        if let Err(e) = spawned {
            tracing::warn!("museum: model thread: {e}");
        }
    }
}

/// The unit the museum shows under way in the scene (the page's chosen class).
#[derive(Debug)]
struct Shown {
    view: MuseumView,
    id: UnitId,
    /// The model builds on its own thread, asked for once.
    asked: bool,
    /// Drawn in the last frame: the static model gives way to it.
    drawn: bool,
}

/// The museum mission's world.
pub struct MuseumWorld {
    state: SimState,
    world: World,
    sky: MissionSky,
    sea: SeaWorker,
    sea_state: SeaState,
    upload: SeaUpload,
    propellers: PropellerPhases,
    /// Smoke, wakes and hull washes of the units ([`EffectsTracker`], as in a mission).
    effects: EffectsTracker,
    /// The surfaced boat's bridge watch ([`Crews`], as in a mission).
    crews: Crews,
    /// Models and sprites built on worker threads, not all uploaded yet.
    built: Receiver<Built>,
    out: Sender<Built>,
    _hold: Arc<opensh_assets::shared::Hold>,
    /// The unit catalogue (the shown unit's class).
    catalog: UnitCatalog,
    /// The chosen unit under way.
    shown: Option<Shown>,
    /// Simulated seconds not stepped yet (less than a tick).
    carry: f64,
    events: Vec<SimEvent>,
    /// Wall seconds of the frame ([`MuseumWorld::advance`]; the crew's clips).
    dt: f64,
}

impl std::fmt::Debug for MuseumWorld {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MuseumWorld")
            .field("tick", &self.state.tick)
            .field("units", &self.state.units.len())
            .finish_non_exhaustive()
    }
}

impl MuseumWorld {
    /// The world of a loaded museum mission (its units' models load one per frame,
    /// [`MuseumWorld::draw`]).
    pub fn new(renderer: &mut Renderer, start: SceneStart) -> Result<Self> {
        let t = Instant::now();
        let SceneStart {
            mut state,
            weather,
            sky,
            date,
            catalog,
            hold,
            out,
            built,
        } = start;
        let world = World::new(renderer, date)?;
        let mut sea = SeaWorker::spawn(state.seed)?;
        sea.set_uploader(Some(renderer.ocean_uploader()));
        let sea_state = state
            .sea
            .sea_state()
            .unwrap_or_else(|| sea::sea_state(&weather));
        // The sea's first grids arrive while the scene runs (no waiting for them here).
        sea.update(sea_state, state.tick.seconds());
        // The units under way from the first frame.
        let mut events = Vec::new();
        opensh_sim::step(&mut state, &[], &mut events);
        tracing::info!("museum: scene ready in {:.2?}", t.elapsed());
        Ok(MuseumWorld {
            state,
            world,
            sky,
            sea,
            sea_state,
            upload: SeaUpload::default(),
            propellers: PropellerPhases::default(),
            effects: EffectsTracker::default(),
            crews: Crews::default(),
            built,
            out,
            _hold: hold,
            catalog,
            shown: None,
            carry: 0.0,
            events,
            dt: 0.0,
        })
    }

    /// Runs the scene for `dt` wall seconds (real time).
    pub fn advance(&mut self, dt: f64) {
        self.dt = dt;
        let tick = 1.0 / f64::from(opensh_sim::TICKS_PER_SECOND);
        self.carry = (self.carry + dt).min(MAX_STEP_S);
        while self.carry >= tick {
            self.carry -= tick;
            self.events.clear();
            opensh_sim::step(&mut self.state, &[], &mut self.events);
            self.effects.on_events(&self.events);
        }
        if let Some(s) = self.state.sea.sea_state() {
            self.sea_state = s;
        }
    }

    /// The sea now (`None` before the worker's first grids).
    pub fn sea(&mut self) -> Option<&SeaGrids> {
        self.sea
            .present(self.sea_state, self.state.tick.seconds(), 1.0);
        self.sea.latest()
    }

    /// The water height at `at` (mission frame, metres; 0 without grids).
    pub fn water_height(&mut self, at: DVec2) -> f64 {
        self.sea().map_or(0.0, |g| g.height(at))
    }

    /// Sets the renderer's sea and sky for a frame seen from `frame` and adds the scene's
    /// units whose model is loaded to `out` (one more model loads per frame); returns the
    /// frame's lighting.
    pub fn draw(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        frame: &ViewFrame,
        out: &mut Vec<DrawInstance>,
    ) -> Lighting {
        let time = self.state.tick.seconds();
        let snap = Snapshot::capture(&self.state);
        // One built piece per frame goes to the GPU (the building ran on worker threads).
        match self.built.try_recv() {
            Ok(Built::Model(m)) => self.world.add_prepared(renderer, *m),
            Ok(Built::Sprites(s)) => self.world.set_sprites(renderer, s),
            Err(_) => {}
        }
        self.propellers.advance(&snap.units, time);
        self.ask_shown_model(vfs, &snap);
        let poses: Vec<_> = crate::headless::snapshot_poses(&snap)
            .into_iter()
            .filter(|p| snap.unit(p.id).is_some_and(|u| self.world.is_prepared(u)))
            .collect();
        self.sea.present(self.sea_state, time, 1.0);
        let grids = self.sea.latest();
        let mut units = Vec::new();
        self.world.draw_list(
            &snap.units,
            &poses,
            frame,
            grids,
            &DrawOptions {
                markers: false,
                propellers: &self.propellers,
                weapons: &[],
                ships: None,
                debris: &[],
                guns: None,
                fittings: None,
                pennants: None,
                scope_turns: None,
            },
            &mut units,
        );
        out.extend(units);
        if let Some(s) = &mut self.shown {
            s.drawn = poses.iter().any(|p| p.id == s.id);
        }
        // Smoke, wakes and washes, and the surfaced boat's crew (the mission's paths).
        self.effects.observe(&snap);
        let wind = self.sea_state.wind.direction * self.sea_state.wind.speed;
        let world = &self.world;
        let shape = |u: &opensh_sim::snapshot::UnitView| world.shape(u);
        let effects = self.effects.build(&EffectsInput {
            time,
            units: &snap.units,
            removed_oil: &snap.removed_oil,
            poses: &poses,
            origin: frame.origin,
            sea: grids,
            wind,
            periscope: None,
            shape: &shape,
        });
        effects.with_frame(|f| renderer.set_effects(Some(f)));
        renderer.set_hull_water(Some(&opensh_render::HullWaterFrame {
            hulls: &effects.hulls,
        }));
        renderer.set_hull_streams(&effects.streams, &effects.streamed_hulls);
        renderer.set_hull_bubbles(&effects.bubbles);
        if let Some(g) = grids
            && let Err(e) = self.upload.apply(renderer, g, frame.origin)
        {
            tracing::warn!("museum sea: {e:#}");
        }
        self.draw_crew(renderer, vfs, &snap, &poses, frame, out);
        // No land in the museum (a game paused under the menu sets its own again).
        renderer.set_terrain(None);
        renderer.set_ships(None);
        renderer.set_combat(None);
        renderer.set_screws(None);
        if let Some(w) = &snap.weather {
            self.sky.follow(w);
        }
        self.sky.apply(renderer, time, frame.origin)
    }

    /// Shows `view`'s unit under way in the scene: ships at 40 % of their top speed,
    /// aircraft at their top speed 130 m up (twoteam/behaviour_spec_two_team.md 10.4 (A)),
    /// on a long straight course from the scene's origin, heading north, fitted for the
    /// version's date. Nothing for a boat (shown as before) or a class that does not load;
    /// the previous unit leaves. The same `view` again changes nothing.
    pub fn show(&mut self, vfs: &Vfs, view: &MuseumView) {
        if self.shown.as_ref().is_some_and(|s| s.view == *view) {
            return;
        }
        if let Some(old) = self.shown.take() {
            opensh_sim::mission::remove_units(&mut self.state, &[old.id]);
        }
        let Some((unit, group)) = self.course_of(vfs, view) else {
            return;
        };
        let (ids, report) = opensh_sim::mission::spawn_group(
            &mut self.state,
            vfs,
            &self.catalog,
            &group,
            view.date,
        );
        let Some(&id) = ids.first() else {
            tracing::warn!(
                class = unit.class,
                skipped = report.skipped(),
                "museum: unit not spawned"
            );
            return;
        };
        self.shown = Some(Shown {
            view: view.clone(),
            id,
            asked: false,
            drawn: false,
        });
    }

    /// The unit and group (a straight course) that sail `view`'s class; `None` for a boat or
    /// a class that does not load.
    fn course_of(&self, vfs: &Vfs, view: &MuseumView) -> Option<(MisUnit, MisGroup)> {
        let class = self.catalog.load(vfs, &view.class).ok()?;
        let (type_code, speed_ms, height, category) = match (&class.params, view.category) {
            (ClassParams::Ship(p), Category::Warships | Category::Merchants) => (
                i64::from(p.unit_type),
                p.max_speed() * SHIP_SPEED_SHARE,
                0.0,
                0,
            ),
            (ClassParams::Aircraft(a), Category::Aircraft) => (
                i64::from(a.unit_type),
                a.max_speed,
                AIR_HEIGHT_M,
                AIR_CATEGORY,
            ),
            _ => return None,
        };
        let [east, lat, _] = self
            .state
            .mission_origin
            .unwrap_or(opensh_core::coords::WorldPos::ORIGIN)
            .to_mission();
        let long = east - CLEAR_OF_SCENE_M;
        let speed_kn = speed_ms / KNOT;
        let point = |lat: f64| MisWaypoint {
            speed_kn,
            long,
            lat,
            height,
            loop_to: None,
            ..MisWaypoint::default()
        };
        let unit = MisUnit {
            section: "Museum".into(),
            name: "Museum".into(),
            class: view.class.clone(),
            type_code,
            origin: view.nation.clone(),
            side: 0,
            long,
            lat,
            height,
            heading_deg: 0.0,
            speed_kn,
            crew_rating: opensh_sim::mission::mis::DEFAULT_CREW_RATING,
            waypoints: vec![point(lat), point(lat + COURSE_LENGTH_M)],
            ..MisUnit::default()
        };
        let group = MisGroup {
            name: "Museum".into(),
            command_unit_name: "Museum".into(),
            category,
            units: vec![unit.clone()],
            ..MisGroup::default()
        };
        Some((unit, group))
    }

    /// Starts the shown unit's model on a thread of its own (once; the mission's units
    /// built theirs at the start), under the key the world draws it by.
    fn ask_shown_model(&mut self, vfs: &Vfs, snap: &Snapshot) {
        let Some(shown) = self.shown.as_mut().filter(|s| !s.asked) else {
            return;
        };
        let Some(unit) = snap.unit(shown.id) else {
            return;
        };
        shown.asked = true;
        let (key, model, date) = (
            self.world.model_key(unit),
            unit.model.to_string(),
            shown.view.date,
        );
        if self.world.is_prepared(unit) || model.is_empty() {
            return;
        }
        let (roots, out, hold) = (vfs.roots().to_vec(), self.out.clone(), self._hold.clone());
        let spawned = std::thread::Builder::new()
            .name("museum-build shown".into())
            .spawn(move || {
                let _hold = hold;
                let Ok(vfs) = Vfs::shared(roots) else { return };
                let mut cache = AssetCache::new();
                let built = PreparedModel::build(&vfs, &mut cache, &model, date).with_key(key);
                let _ = out.send(Built::Model(Box::new(built)));
            });
        if let Err(e) = spawned {
            tracing::warn!("museum: model thread: {e}");
        }
    }

    /// Where the shown unit is once it is drawn (the camera's origin, mission frame), else
    /// `None`: its model has not arrived, or there is none (a boat): the page's own model
    /// stands in.
    pub fn shown_origin(&self) -> Option<DVec3> {
        let s = self.shown.as_ref().filter(|s| s.drawn)?;
        self.state.bodies.get(s.id.index()).map(|b| b.position)
    }

    /// The first surfaced boat's bridge watch, posed on its deck.
    fn draw_crew(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        snap: &Snapshot,
        poses: &[opensh_sim::pose::UnitPose],
        frame: &ViewFrame,
        out: &mut Vec<DrawInstance>,
    ) {
        let boat = snap.units.iter().find(|u| {
            u.kind == UnitKind::Submarine
                && u.alive
                && self.world.is_prepared(u)
                && !u.model.is_empty()
        });
        let pose = boat.and_then(|b| poses.iter().find(|p| p.id == b.id));
        let (Some(boat), Some(pose)) = (boat, pose) else {
            self.crews.release(renderer);
            return;
        };
        self.crews.on_events(&self.events, snap);
        self.crews.frame_cues(vfs, self.dt, snap, None);
        self.crews.prepare(renderer, vfs, &self.world, Some(boat));
        let input = CrewInput {
            boat,
            pose,
            surfaced: deck_height(boat.beam, boat.position.y) > 0.0,
            crew: None,
            guns: None,
            time: snap.tick.seconds(),
        };
        self.crews.draw(renderer, &self.world, &input, frame, out);
        self.dt = 0.0;
    }

    /// A view frame for a camera relative to `origin` (mission frame).
    pub fn frame(camera: opensh_render::Camera, origin: DVec3) -> ViewFrame {
        let forward = camera.rotation * -glam::Vec3::Z;
        ViewFrame {
            camera,
            origin,
            bearing: crate::view::bearing_of(forward),
            hidden: None,
            mode: ViewMode::External,
            optic: false,
        }
    }

    /// Frees the scene's models and clears the renderer's sea and sky.
    pub fn release(mut self, renderer: &mut Renderer) {
        self.crews.release(renderer);
        renderer.set_effects(None);
        renderer.set_hull_water(None);
        renderer.set_hull_streams(&[], &[]);
        renderer.set_hull_bubbles(&[]);
        self.world.release(renderer);
        renderer.set_weather(None);
        renderer.set_night_sky(None);
        if let Err(e) = renderer.set_ocean(None) {
            tracing::warn!("museum: clearing the sea: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_testkit::fresh_sets as data_sets;

    /// Every set's museum mission loads with its three units (a VIIC, the Liberator, the
    /// merchant) and its traffic moves: the merchant steams its laps, the aircraft flies
    /// its circuit; the VIIC stays put where it starts stopped (stock) and runs its
    /// submerged laps where it starts under way (the mods, 3 kn).
    #[test]
    #[ignore]
    fn real_museum_mission_runs() {
        let sets = data_sets();
        assert!(!sets.is_empty(), "set OPENSH_DATA");
        for (label, vfs) in sets {
            let scenario = opensh_sim::mission::load_mission(&vfs, MUSEUM_MISSION, 0)
                .unwrap_or_else(|e| panic!("{label}: {e}"));
            let info = MissionInfo::of(&scenario).unwrap();
            let w = scenario.weather;
            println!(
                "{label}: {} units, start {:?}, wind {} m/s, clouds {}, fog {}",
                scenario.state.units.len(),
                info.start,
                w.wind_speed,
                w.clouds,
                w.fog
            );
            let mut state = scenario.state;
            assert_eq!(state.units.len(), 3, "{label}");
            let before: Vec<(DVec3, f64)> =
                state.bodies.iter().map(|b| (b.position, b.speed)).collect();
            let mut events = Vec::new();
            for _ in 0..60 * opensh_sim::TICKS_PER_SECOND {
                events.clear();
                opensh_sim::step(&mut state, &[], &mut events);
            }
            let moved: Vec<f64> = state
                .bodies
                .iter()
                .zip(&before)
                .map(|(b, (a, _))| (b.position - *a).length())
                .collect();
            println!("{label}: moved in a minute {moved:.0?} m");
            for (i, (m, (_, speed))) in moved.iter().zip(&before).enumerate() {
                if *speed > 0.1 {
                    assert!(*m > 30.0, "{label}: unit {i} under way moves ({m} m)");
                } else {
                    assert!(*m < 20.0, "{label}: unit {i} stopped drifts {m} m");
                }
            }
            assert!(state.units.iter().all(|u| u.alive), "{label}");
        }
    }
}
