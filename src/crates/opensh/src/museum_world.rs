//! The museum's live scene: the data's museum mission (`data/Museum/Museum.mis`) run as a
//! small world (its date and time, weather, sea and moving units) that the museum's chosen
//! model is shown in (`crate::modes::MuseumView`).
//!
//! The original shows the museum's models in a live scene of that mission (the owner,
//! 2026-12-13, `notes/observed/ui/academy-and-museum.md`). The simulation is stepped here on
//! the render thread (three units); the sea comes from its own worker, the sky from the
//! mission's sun and weather as in a mission (`crate::sky`).

use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use glam::{DVec2, DVec3};
use opensh_ocean::SeaState;
use opensh_render::{DrawInstance, Lighting, Renderer};
use opensh_sim::{SimEvent, SimState, Snapshot};
use opensh_vfs::Vfs;

use crate::sea::{self, SeaGrids, SeaUpload, SeaWorker};
use crate::session::MissionInfo;
use crate::sky::{self, MissionSky};
use crate::view::{ViewFrame, ViewMode};
use crate::world::{DrawOptions, PropellerPhases, World};

/// The museum mission (all three data sets have it).
pub const MUSEUM_MISSION: &str = "data/Museum/Museum.mis";

/// Simulated seconds stepped at most per frame (a long frame does not stall the menu).
const MAX_STEP_S: f64 = 0.25;

/// The museum mission loaded without the GPU (on a loader thread: the unit catalogue of a
/// mod pack takes seconds): its simulation, weather started, and its sky.
pub struct SceneStart {
    state: SimState,
    weather: opensh_sim::mission::Weather,
    sky: MissionSky,
    date: u32,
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
    /// Loads the data set's museum mission and starts its weather.
    pub fn load(vfs: &Vfs) -> Result<Self> {
        let start = Instant::now();
        let mut scenario = opensh_sim::mission::load_mission(vfs, MUSEUM_MISSION, 0)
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
        Ok(SceneStart {
            state: scenario.state,
            weather,
            sky: MissionSky::new(info, sky::mission_weather(&weather, &info, sea_type))
                .with_water(vfs, sea_type),
            date: info.date_yyyymmdd(),
        })
    }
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
    /// Simulated seconds not stepped yet (less than a tick).
    carry: f64,
    events: Vec<SimEvent>,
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
        } = start;
        let world = World::new(renderer, date)?;
        let mut sea = SeaWorker::spawn(state.seed)?;
        let sea_state = state
            .sea
            .sea_state()
            .unwrap_or_else(|| sea::sea_state(&weather));
        sea.update(sea_state, state.tick.seconds());
        sea.wait_first(Duration::from_secs(2));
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
            carry: 0.0,
            events,
        })
    }

    /// Runs the scene for `dt` wall seconds (real time).
    pub fn advance(&mut self, dt: f64) {
        let tick = 1.0 / f64::from(opensh_sim::TICKS_PER_SECOND);
        self.carry = (self.carry + dt).min(MAX_STEP_S);
        while self.carry >= tick {
            self.carry -= tick;
            self.events.clear();
            opensh_sim::step(&mut self.state, &[], &mut self.events);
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
        if let Some(u) = snap.units.iter().find(|u| !self.world.is_prepared(u)) {
            self.world.prepare(renderer, vfs, std::slice::from_ref(u));
        }
        self.propellers.advance(&snap.units, time);
        let poses: Vec<_> = crate::headless::snapshot_poses(&snap)
            .into_iter()
            .filter(|p| {
                snap.units
                    .get(p.id.index())
                    .is_some_and(|u| self.world.is_prepared(u))
            })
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
            },
            &mut units,
        );
        out.extend(units);
        if let Some(g) = grids
            && let Err(e) = self.upload.apply(renderer, g, frame.origin)
        {
            tracing::warn!("museum sea: {e:#}");
        }
        // No land in the museum (a game paused under the menu sets its own again).
        renderer.set_terrain(None);
        renderer.set_effects(None);
        renderer.set_ships(None);
        renderer.set_combat(None);
        renderer.set_screws(None);
        renderer.set_hull_water(None);
        if let Some(w) = &snap.weather {
            self.sky.set_weather(sky::view_weather(w));
        }
        self.sky.apply(renderer, time, frame.origin)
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
        }
    }

    /// Frees the scene's models and clears the renderer's sea and sky.
    pub fn release(self, renderer: &mut Renderer) {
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

    /// The data sets from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative
    /// roots against `src/`).
    fn data_sets() -> Vec<(&'static str, Vfs)> {
        [
            ("stock", "OPENSH_DATA"),
            ("oae", "OPENSH_DATA_OAE"),
            ("gwx", "OPENSH_DATA_GWX"),
        ]
        .into_iter()
        .filter_map(|(label, var)| {
            let root = std::path::PathBuf::from(std::env::var_os(var)?);
            let root = if root.is_relative() {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root)
            } else {
                root
            };
            Some((label, Vfs::new([root]).ok()?))
        })
        .collect()
    }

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
