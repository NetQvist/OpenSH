//! The sea: the scenario's weather as a wave field (`opensh-ocean`, ADR 0015), evaluated
//! into grids for the renderer's ocean pass (`documentation/rendering.md`, "Ocean").
//!
//! - **Window**: a [`SeaWorker`] thread runs the FFT (5–12 ms) off the render thread. Each
//!   frame asks for the grids at the frame's (interpolated) simulation time and draws the
//!   newest grids available, at most one request behind.
//! - **Headless**: [`evaluate`] runs synchronously at the exact time, so screenshots are
//!   deterministic.
//!
//! The grids are also sampled on the CPU to float the markers of submerged units on the
//! waves. Hull wave motion (heave, pitch, roll) comes from the simulation in the snapshot
//! poses; the simulation's sea is set from the same weather (`opensh_sim::sea`).

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use glam::{DVec2, DVec3};
use opensh_ocean::{FieldGrids, OceanParams, SeaState, WaveField};
use opensh_render::{OceanCascade, OceanFrame, Renderer};
use opensh_sim::mission::Weather;

/// Wind speed (m/s) for the built-in slice scenario, which sets no weather: the mission
/// editor's default (`notes/manual/mission-editor-mission-parameters.md`).
pub const SLICE_WIND_SPEED: f64 = 5.0;

/// The direction the wind blows towards for a mission `WindHeading` (compass degrees), as a
/// world `(x, z)` unit vector (`x` east, `z` south; ADR 0014).
///
/// Whether the files' heading is where the wind comes from or where it goes is not known
/// (ADR 0015); we take it as the direction of travel, the wave model's convention
/// (`documentation/ocean.md`), until a black-box observation settles it.
pub fn wind_direction(heading_deg: f64) -> DVec2 {
    compass_xz(heading_deg.to_radians())
}

/// World `(x, z)` unit vector of a compass bearing in radians (north = −z, east = +x).
pub fn compass_xz(bearing: f64) -> DVec2 {
    DVec2::new(bearing.sin(), -bearing.cos())
}

/// The sea state for a mission's weather: a fully developed wind sea at `U₁₀` =
/// `WindSpeed` (m/s; negative or non-finite values become calm).
pub fn sea_state(weather: &Weather) -> SeaState {
    let speed = if weather.wind_speed.is_finite() {
        weather.wind_speed.max(0.0)
    } else {
        0.0
    };
    let heading = if weather.wind_heading_deg.is_finite() {
        weather.wind_heading_deg
    } else {
        0.0
    };
    SeaState::wind(speed, wind_direction(heading))
}

/// The weather the game uses for a scenario: the mission's own, or for the built-in slice
/// scenario (no mission file) a [`SLICE_WIND_SPEED`] wind blowing south, until the slice
/// sets its own weather; `wind` (the `--wind` flag) overrides the speed.
pub fn scenario_weather(weather: Weather, is_mission: bool, wind: Option<f64>) -> Weather {
    let mut w = weather;
    if !is_mission {
        w.wind_speed = SLICE_WIND_SPEED;
        w.wind_heading_deg = 180.0;
    }
    if let Some(speed) = wind {
        w.wind_speed = speed;
    }
    w
}

/// Threads for one grid evaluation: half the cores, 1–8 (the simulation and render threads
/// keep the rest). The result does not depend on it.
pub fn field_threads() -> usize {
    std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 8))
}

/// Wave grids at one simulation time.
#[derive(Debug, Clone)]
pub struct SeaGrids {
    /// Simulation time (seconds since the mission start).
    pub time: f64,
    /// The sea state they were made for.
    pub sea: SeaState,
    /// The grids (world `(x, z)` of the mission frame).
    pub grids: FieldGrids,
    /// Wall time the evaluation took.
    pub cost: Duration,
}

impl SeaGrids {
    /// Surface height above mean sea level (metres) at world `(x, z)` (bilinear, at the
    /// reference point: horizontal displacement ignored, which is fine for cosmetics).
    pub fn height(&self, at: DVec2) -> f64 {
        f64::from(self.grids.sample_reference(at).height)
    }

    /// The renderer input for a render frame whose local origin is `origin` (mission frame,
    /// which has the engine axes; its `(x, z)` stand in for the world's, ADR 0014).
    pub fn ocean_frame(&self, origin: DVec3) -> OceanFrame<'_> {
        OceanFrame {
            cascades: self
                .grids
                .cascades
                .iter()
                .map(|c| OceanCascade {
                    patch_size: c.patch_size,
                    resolution: c.resolution as u32,
                    displacement: &c.displacement,
                    derivatives: &c.derivatives,
                })
                .collect(),
            origin: DVec2::new(origin.x, origin.z),
            sea_level: (-origin.y) as f32,
            wind_speed: self.sea.wind.speed as f32,
        }
    }
}

/// Evaluates the sea synchronously at `time` (headless; deterministic).
pub fn evaluate(sea: SeaState, seed: u64, time: f64) -> Result<SeaGrids> {
    let start = Instant::now();
    let field = WaveField::new(OceanParams::new(sea), seed).context("building the wave field")?;
    let grids = field.evaluate(time, field_threads());
    Ok(SeaGrids {
        time,
        sea,
        grids,
        cost: start.elapsed(),
    })
}

/// Uploads `grids` for a frame at `origin` unless that exact pair is already on the GPU.
/// Returns the wall time spent in `set_ocean` (zero when skipped).
#[derive(Debug, Default)]
pub struct SeaUpload {
    last: Option<(f64, DVec3)>,
}

impl SeaUpload {
    /// Sets the renderer's ocean for this frame.
    pub fn apply(
        &mut self,
        renderer: &mut Renderer,
        grids: &SeaGrids,
        origin: DVec3,
    ) -> Result<Duration> {
        if self.last == Some((grids.time, origin)) {
            return Ok(Duration::ZERO);
        }
        let start = Instant::now();
        renderer.set_ocean(Some(&grids.ocean_frame(origin)))?;
        self.last = Some((grids.time, origin));
        Ok(start.elapsed())
    }
}

struct Request {
    time: f64,
    sea: SeaState,
    recycle: Option<FieldGrids>,
}

/// The wave-grid worker thread (window mode).
#[derive(Debug)]
pub struct SeaWorker {
    requests: Option<Sender<Request>>,
    results: Receiver<SeaGrids>,
    thread: Option<JoinHandle<()>>,
    in_flight: bool,
    latest: Option<SeaGrids>,
    spare: Option<FieldGrids>,
}

impl SeaWorker {
    /// Starts the thread; the field is built on the first request.
    pub fn spawn(seed: u64) -> Result<Self> {
        let (requests, worker_requests) = mpsc::channel::<Request>();
        let (worker_results, results) = mpsc::channel();
        let threads = field_threads();
        let thread = std::thread::Builder::new()
            .name("sea".into())
            .spawn(move || worker(seed, threads, &worker_requests, &worker_results))
            .context("starting the sea thread")?;
        Ok(Self {
            requests: Some(requests),
            results,
            thread: Some(thread),
            in_flight: false,
            latest: None,
            spare: None,
        })
    }

    /// Takes a finished evaluation if there is one, then asks for `sea` at `time` unless a
    /// request is running or the newest grids are already for it. Returns `true` when new
    /// grids arrived.
    pub fn update(&mut self, sea: SeaState, time: f64) -> bool {
        let arrived = self.poll();
        let current = self
            .latest
            .as_ref()
            .is_some_and(|g| g.time == time && g.sea == sea);
        if !self.in_flight
            && !current
            && let Some(tx) = &self.requests
        {
            let recycle = self.spare.take();
            self.in_flight = tx.send(Request { time, sea, recycle }).is_ok();
        }
        arrived
    }

    /// Blocks up to `timeout` for the first grids (window start).
    pub fn wait_first(&mut self, timeout: Duration) {
        if self.latest.is_some() || !self.in_flight {
            return;
        }
        if let Ok(g) = self.results.recv_timeout(timeout) {
            self.accept(g);
        }
    }

    /// The newest grids.
    pub fn latest(&self) -> Option<&SeaGrids> {
        self.latest.as_ref()
    }

    fn poll(&mut self) -> bool {
        let mut arrived = false;
        loop {
            match self.results.try_recv() {
                Ok(g) => {
                    self.accept(g);
                    arrived = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.in_flight = false;
                    self.requests = None;
                    break;
                }
            }
        }
        arrived
    }

    fn accept(&mut self, g: SeaGrids) {
        self.in_flight = false;
        if let Some(old) = self.latest.replace(g) {
            self.spare = Some(old.grids);
        }
    }
}

impl Drop for SeaWorker {
    fn drop(&mut self) {
        self.requests = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn worker(seed: u64, threads: usize, requests: &Receiver<Request>, results: &Sender<SeaGrids>) {
    let mut field: Option<WaveField> = None;
    let mut spare: Option<FieldGrids> = None;
    while let Ok(mut request) = requests.recv() {
        // Only the newest request matters.
        while let Ok(newer) = requests.try_recv() {
            spare = request.recycle.take().or(spare);
            request = newer;
        }
        let start = Instant::now();
        if field.is_none() {
            match WaveField::new(OceanParams::new(request.sea), seed) {
                Ok(f) => field = Some(f),
                Err(e) => {
                    tracing::warn!("no sea: {e}");
                    return;
                }
            }
        }
        let Some(field) = field.as_mut() else { return };
        if field.params().sea != request.sea {
            // Keeps every cell's random numbers: the same surface as a fresh field.
            field.set_sea_state(request.sea);
        }
        let mut grids = request
            .recycle
            .or_else(|| spare.take())
            .unwrap_or_else(|| field.new_grids());
        field.evaluate_into(request.time, &mut grids, threads);
        let out = SeaGrids {
            time: request.time,
            sea: request.sea,
            grids,
            cost: start.elapsed(),
        };
        if results.send(out).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wind_heading_is_the_direction_of_travel() {
        let east = wind_direction(90.0);
        assert!((east - DVec2::X).length() < 1e-12, "{east}");
        let north = wind_direction(0.0);
        assert!((north - DVec2::new(0.0, -1.0)).length() < 1e-12, "{north}");
        let s = sea_state(&Weather {
            wind_speed: 12.0,
            wind_heading_deg: 180.0,
            ..Weather::default()
        });
        assert_eq!(s.wind.speed, 12.0);
        assert!((s.wind.direction - DVec2::Y).length() < 1e-12);
        let bad = sea_state(&Weather {
            wind_speed: f64::NAN,
            wind_heading_deg: f64::INFINITY,
            ..Weather::default()
        });
        assert_eq!(bad.wind.speed, 0.0);
    }

    #[test]
    fn slice_gets_a_default_wind() {
        let w = Weather::default();
        assert_eq!(scenario_weather(w, true, None), w);
        assert_eq!(
            scenario_weather(w, false, None).wind_speed,
            SLICE_WIND_SPEED
        );
        assert_eq!(scenario_weather(w, true, Some(15.0)).wind_speed, 15.0);
    }

    fn small_field(sea: SeaState) -> WaveField {
        let mut params = OceanParams::new(sea);
        for c in &mut params.cascades {
            c.resolution = 16;
        }
        WaveField::new(params, 7).unwrap()
    }

    #[test]
    fn worker_matches_synchronous_evaluation() {
        let sea = SeaState::wind(8.0, wind_direction(30.0));
        let direct = evaluate(sea, 7, 12.5).unwrap();
        let mut w = SeaWorker::spawn(7).unwrap();
        w.update(sea, 12.5);
        w.wait_first(Duration::from_secs(30));
        let got = w.latest().expect("grids");
        assert_eq!(got.time, 12.5);
        for (a, b) in got.grids.cascades.iter().zip(&direct.grids.cascades) {
            assert!(a.displacement == b.displacement && a.derivatives == b.derivatives);
        }
        // Asking again for the same time sends nothing; a new time does.
        assert!(!w.update(sea, 12.5));
        assert!(!w.in_flight);
        w.update(sea, 13.0);
        assert!(w.in_flight);
    }

    #[test]
    fn ocean_frame_follows_the_origin() {
        let field = small_field(SeaState::default());
        let sea = SeaGrids {
            time: 0.0,
            sea: SeaState::default(),
            grids: field.evaluate(0.0, 1),
            cost: Duration::ZERO,
        };
        let f = sea.ocean_frame(DVec3::new(1.0e6, -12.0, -3.0e5));
        assert_eq!(f.origin, DVec2::new(1.0e6, -3.0e5));
        assert_eq!(f.sea_level, 12.0);
        assert_eq!(f.wind_speed, 5.0);
        assert!(f.validate().is_ok());
    }
}
