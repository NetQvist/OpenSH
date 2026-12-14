//! What the stations show, loaded behind the mission's loading screen
//! (`documentation/ui/gpu-backend.md`, "Preloading"): the station pages' bitmaps and fonts on the GPU,
//! the boat's interior rooms, the crew on its bridge and guns, and the event camera's
//! pipeline variant. Without it the first
//! switch to a station decoded its pages and loaded its room on the spot (measured
//! 30–300 ms per page set, 130–250 ms per room; a room was even loaded again on every
//! switch between two rooms).
//!
//! The CPU work (reading and decoding the pages' textures on all cores, building the
//! rooms) runs on worker threads while the unit models build on others; the main thread
//! only puts the results on the GPU as they finish, a part per loading step between the
//! models' uploads, so the loading screen keeps redrawing. The crews on the bridge and
//! guns come last: they need the boat's model.

use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use opensh_render::Renderer;
use opensh_sim::guns::{GunStation, StationView};
use opensh_sim::snapshot::UnitView;
use opensh_ui::assets::Texture;
use opensh_ui::hud::Station;
use opensh_vfs::Vfs;

use crate::game_hud::GameHud;
use crate::interior::{Interiors, PreparedRooms};
use crate::world::World;
use crate::world::crew::Crews;

/// The stations of the boat whose gun stations are `guns`: every station, without the
/// deck gun or the flak page when the boat has no such gun.
pub fn boat_stations(guns: &[StationView]) -> Vec<Station> {
    let has = |s: GunStation| guns.iter().any(|v| v.station == s && !v.guns.is_empty());
    Station::ALL
        .into_iter()
        .filter(|s| match s {
            Station::DeckGun => has(GunStation::Deck),
            Station::FlakGun => has(GunStation::Flak),
            _ => true,
        })
        .collect()
}

/// What the preload needs from the game.
#[derive(Debug)]
pub struct Parts<'a> {
    /// The renderer.
    pub renderer: &'a mut Renderer,
    /// The data.
    pub vfs: &'a Vfs,
    /// The original's HUD (`None`: the interim text HUD).
    pub hud: Option<&'a mut GameHud>,
    /// The interior rooms.
    pub interiors: &'a mut Interiors,
    /// The unit models (the boat's crew sockets).
    pub world: &'a World,
    /// The crew on the boat's bridge and guns.
    pub crews: &'a mut Crews,
    /// The player's boat.
    pub boat: Option<&'a UnitView>,
    /// The player's gun stations.
    pub guns: &'a [StationView],
}

impl Parts<'_> {
    /// The player's boat class (`SSTypeVIIC`), empty without a boat.
    fn class(&self) -> &str {
        self.boat.map_or("", |b| &*b.class)
    }
}

/// The HUD textures decoding on a worker: their keys and the job.
type HudJob = (Vec<String>, JoinHandle<Vec<Result<Texture, String>>>);

/// The stages of the preload, in order.
#[derive(Debug, Default)]
enum Stage {
    /// Nothing started.
    #[default]
    Idle,
    /// The workers decode the HUD's textures and build the rooms; the crews on the boat
    /// come once its model is in (`crews` true when done).
    Working {
        hud: Option<HudJob>,
        rooms: Option<JoinHandle<PreparedRooms>>,
        crews: bool,
    },
    /// All done.
    Done,
}

/// The preload's progress through the loading steps: [`Preload::start`] sets the workers
/// going while the unit models load, [`Preload::step`] puts their results on the GPU.
#[derive(Debug, Default)]
pub struct Preload {
    stage: Stage,
    started: Option<Instant>,
    /// Main-thread time spent (GPU uploads).
    spent: Duration,
}

/// Spawns `job` on a named worker thread (`None`, logged, if the thread cannot start).
fn spawn<T: Send + 'static>(
    name: &str,
    job: impl FnOnce() -> T + Send + 'static,
) -> Option<JoinHandle<T>> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(job)
        .inspect_err(|e| tracing::warn!("preload: starting {name}: {e}"))
        .ok()
}

impl Preload {
    /// Starts the workers (once): the HUD textures of the boat's stations decode and the
    /// boat's rooms build while the main thread loads the unit models.
    pub fn start(&mut self, p: Parts<'_>) {
        if !matches!(self.stage, Stage::Idle) {
            return;
        }
        self.started = Some(Instant::now());
        let roots = p.vfs.roots().to_vec();
        let class = p.class().to_string();
        let hud = p.hud.and_then(|h| {
            let stations = boat_stations(p.guns);
            let keys = h.preload_paths(&stations, crate::game_hud::boat_type(&class));
            let job_keys = keys.clone();
            let roots = roots.clone();
            let job = spawn("preload hud", move || {
                let _tag = crate::memory::scope(crate::memory::Tag::HUD);
                match Vfs::new(roots) {
                    Ok(vfs) => opensh_ui::assets::decode_textures(&vfs, &job_keys),
                    Err(e) => job_keys.iter().map(|_| Err(e.to_string())).collect(),
                }
            })?;
            Some((keys, job))
        });
        let rooms = (!class.is_empty())
            .then(|| p.interiors.prepare(roots, &class))
            .and_then(|job| {
                spawn("preload rooms", move || {
                    let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
                    job()
                })
            });
        self.stage = Stage::Working {
            hud,
            rooms,
            crews: false,
        };
    }

    /// Puts what the workers made on the GPU once they are done, a part per call;
    /// `false` once everything is in (then it does nothing). Starts the workers first if
    /// [`Self::start`] was not called. The last part (the crews on the boat) waits for
    /// `models_ready` (the unit models in); until then a call only takes what is finished.
    pub fn step(&mut self, mut p: Parts<'_>, models_ready: bool) -> bool {
        if matches!(self.stage, Stage::Idle) {
            self.start(Parts {
                renderer: p.renderer,
                vfs: p.vfs,
                hud: p.hud.as_deref_mut(),
                interiors: p.interiors,
                world: p.world,
                crews: p.crews,
                boat: p.boat,
                guns: p.guns,
            });
        }
        let t = Instant::now();
        let Stage::Working { hud, rooms, crews } = &mut self.stage else {
            return false;
        };
        if let Some((_, job)) = hud
            && job.is_finished()
            && let Some((keys, job)) = hud.take()
        {
            let decoded = job.join().unwrap_or_else(|_| Vec::new());
            if let Some(h) = p.hud {
                let n = crate::bench::slow("preload: HUD upload", || {
                    crate::memory::with_tag(crate::memory::Tag::HUD, || {
                        h.finish_preload(p.renderer, keys, decoded)
                    })
                });
                tracing::info!(
                    "preload: {n} HUD textures in {:.0?} ({:.1} MB on the GPU)",
                    self.started.map(|s| s.elapsed()).unwrap_or_default(),
                    h.texture_bytes() as f64 / 1e6
                );
            }
        } else if let Some(job) = rooms
            && job.is_finished()
            && let Some(job) = rooms.take()
        {
            match job.join() {
                Ok(prepared) => {
                    let n = crate::bench::slow("preload: rooms upload", || {
                        crate::memory::with_tag(crate::memory::Tag::MODELS, || {
                            p.interiors.add_prepared(p.renderer, prepared)
                        })
                    });
                    tracing::info!(
                        "preload: {n} interior rooms in {:.0?}",
                        self.started.map(|s| s.elapsed()).unwrap_or_default()
                    );
                }
                Err(_) => tracing::warn!("preload: the room worker failed"),
            }
        } else if !models_ready {
            // Nothing finished yet; the models' uploads go on meanwhile.
            return true;
        } else if !*crews {
            // The bridge watch and gun crews (seen from the deck stations and outside), as
            // soon as the boat's model is in (the workers may still be busy).
            crate::bench::slow("preload: deck crews", || {
                crate::memory::with_tag(crate::memory::Tag::MODELS, || {
                    p.crews.prepare(p.renderer, p.vfs, p.world, p.boat)
                })
            });
            *crews = true;
        } else if hud.is_none() && rooms.is_none() {
            crate::bench::slow("preload: secondary view", || {
                p.renderer.prepare_secondary_view()
            });
            self.stage = Stage::Done;
            tracing::info!(
                "preload: stations ready {:.0?} after the start ({:.0?} on the main thread)",
                self.started.map(|s| s.elapsed()).unwrap_or_default(),
                self.spent + t.elapsed()
            );
            return true;
        } else {
            // Workers still busy: the loading screen draws meanwhile.
            std::thread::sleep(Duration::from_millis(2));
            return true;
        }
        self.spent += t.elapsed();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gun(station: GunStation, guns: &[&str]) -> StationView {
        StationView {
            station,
            guns: guns.iter().map(|g| g.to_string()).collect(),
            manned: true,
            ready: true,
            mode: opensh_sim::guns::FireMode::default(),
            target: None,
            ammo: None,
            range: None,
            engage: None,
            aim: Default::default(),
            air: Default::default(),
            rounds: Vec::new(),
            firing: false,
            clip: 0,
            loaded: 1.0,
            mounts: Vec::new(),
        }
    }

    #[test]
    fn a_boat_without_guns_has_no_gun_stations() {
        let all = boat_stations(&[
            gun(GunStation::Deck, &["88"]),
            gun(GunStation::Flak, &["20"]),
        ]);
        assert_eq!(all, Station::ALL.to_vec());
        let none = boat_stations(&[]);
        assert!(!none.contains(&Station::DeckGun) && !none.contains(&Station::FlakGun));
        assert_eq!(none.len(), Station::ALL.len() - 2);
        let flak_only =
            boat_stations(&[gun(GunStation::Deck, &[]), gun(GunStation::Flak, &["20"])]);
        assert!(!flak_only.contains(&Station::DeckGun) && flak_only.contains(&Station::FlakGun));
    }
}
