//! What the stations show, loaded behind the mission's loading screen
//! (`documentation/ui/gpu-backend.md`, "Preloading"): the station pages' bitmaps and fonts on the GPU,
//! the boat's interior rooms, the crew on its bridge and guns, and the event camera's
//! pipeline variant. Without it the first
//! switch to a station decoded its pages and loaded its room on the spot (measured
//! 30–300 ms per page set, 130–250 ms per room; a room was even loaded again on every
//! switch between two rooms).
//!
//! The CPU work (building the rooms; once the unit models are in, reading and decoding
//! the pages' textures on all cores) runs on worker threads; the main thread only puts
//! the results on the GPU as they finish, a part per loading step between the models'
//! uploads, so the loading screen keeps redrawing. The crews on the bridge and guns come
//! last: they need the boat's model.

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
use crate::world::crew::{Crews, PreparedCrew};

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

/// Where a part of the preload is.
#[derive(Debug, Default)]
enum Part<J> {
    /// Not started (the crews wait for the boat's model).
    #[default]
    Waiting,
    /// On a worker.
    Building(J),
    /// Its results go onto the GPU a step at a time.
    Uploading,
    /// On the GPU (or failed, logged).
    Done,
}

impl<J> Part<J> {
    fn done(&self) -> bool {
        matches!(self, Part::Done)
    }

    /// Its worker has finished (or it needs none): only uploads, if anything, are left.
    fn built(&self) -> bool {
        matches!(self, Part::Uploading | Part::Done)
    }
}

/// The stages of the preload, in order.
#[derive(Debug, Default)]
enum Stage {
    /// Nothing started.
    #[default]
    Idle,
    /// The workers decode the HUD's textures and build the rooms; the crews on the boat
    /// build once its model is in; each part's results then go onto the GPU in steps.
    Working {
        hud: Part<HudJob>,
        rooms: Part<JoinHandle<PreparedRooms>>,
        crews: Part<JoinHandle<PreparedCrew>>,
    },
    /// All done.
    Done,
}

/// The preload's progress through the loading steps: [`Preload::start`] sets the workers
/// going while the unit models load, [`Preload::step`] puts their results on the GPU.
#[derive(Debug, Default)]
pub struct Preload {
    stage: Stage,
    /// The rooms' job when it started before the game ([`Preload::set_rooms`]).
    early_rooms: Option<JoinHandle<PreparedRooms>>,
    started: Option<Instant>,
    /// Main-thread time spent (GPU uploads).
    spent: Duration,
}

/// The shortest main-thread step of the preload (its GPU uploads) in a loading frame, when
/// the models' uploads took the frame's budget already. *Our choice*: a loading frame stays
/// near 50 ms.
pub const MIN_STEP: Duration = Duration::from_millis(8);

/// Starts building the rooms of the boat of class `class` (`None` without a boat or
/// thread) on a worker, from fresh caches: what [`Preload::start`] does with the game's
/// (still empty) ones, started before the game is made ([`Preload::set_rooms`]).
pub fn spawn_rooms(
    roots: Vec<std::path::PathBuf>,
    class: &str,
) -> Option<JoinHandle<PreparedRooms>> {
    if class.is_empty() {
        return None;
    }
    let job = Interiors::default().prepare(roots, class);
    spawn("preload rooms", move || {
        let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
        job()
    })
}

/// Starts decoding the HUD textures the boat's stations show (`None` without a HUD or a
/// thread).
fn hud_job(vfs: &Vfs, hud: Option<&GameHud>, guns: &[StationView], class: &str) -> Option<HudJob> {
    let keys = hud?.preload_paths(&boat_stations(guns), crate::game_hud::boat_type(class));
    let job_keys = keys.clone();
    let roots = vfs.roots().to_vec();
    let job = spawn("preload hud", move || {
        let _tag = crate::memory::scope(crate::memory::Tag::HUD);
        match Vfs::shared(roots) {
            Ok(vfs) => opensh_ui::assets::decode_textures(&vfs, &job_keys),
            Err(e) => job_keys.iter().map(|_| Err(e.to_string())).collect(),
        }
    })?;
    Some((keys, job))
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
    /// True once no worker of the preload reads the data the load shares
    /// (`opensh_assets::shared`) any more: the rooms and the crews are built (only their
    /// uploads may be left; the HUD's textures are interface files, not shared).
    pub fn built(&self) -> bool {
        match &self.stage {
            Stage::Idle => false,
            Stage::Working { rooms, crews, .. } => rooms.built() && crews.built(),
            Stage::Done => true,
        }
    }

    /// The rooms' job started before the game ([`spawn_rooms`]), for [`Self::start`].
    pub fn set_rooms(&mut self, job: Option<JoinHandle<PreparedRooms>>) {
        self.early_rooms = job;
    }

    /// Starts the workers (once): the boat's rooms build while the main thread loads the
    /// unit models; the HUD textures of the boat's stations decode once the models are in
    /// ([`Self::step`]).
    pub fn start(&mut self, p: Parts<'_>) {
        if !matches!(self.stage, Stage::Idle) {
            return;
        }
        self.started = Some(Instant::now());
        let roots = p.vfs.roots().to_vec();
        let class = p.class().to_string();
        let hud = if p.hud.is_some() {
            Part::Waiting
        } else {
            Part::Done
        };
        let rooms = self.early_rooms.take().or_else(|| {
            (!class.is_empty())
                .then(|| p.interiors.prepare(roots, &class))
                .and_then(|job| {
                    spawn("preload rooms", move || {
                        let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
                        job()
                    })
                })
        });
        self.stage = Stage::Working {
            hud,
            rooms: rooms.map_or(Part::Done, Part::Building),
            crews: Part::Waiting,
        };
    }

    /// Puts what the workers made on the GPU once they are done, a part of about
    /// `budget` per call (at least one upload step); `false` once everything is in (then
    /// it does nothing). Starts the workers first if [`Self::start`] was not called. The
    /// last part (the crews on the boat) waits for `models_ready` (the unit models in);
    /// until then a call only takes what is finished.
    pub fn step(&mut self, mut p: Parts<'_>, models_ready: bool, budget: Duration) -> bool {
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
        // The HUD textures (hundreds of megabytes decoded on the mod packs' first mission)
        // decode once the models are in: beside the model build they were the largest
        // part of the load's heap peak.
        if models_ready && matches!(hud, Part::Waiting) {
            *hud = hud_job(p.vfs, p.hud.as_deref(), p.guns, p.class())
                .map_or(Part::Done, Part::Building);
        }
        if let Part::Building((_, job)) = hud
            && job.is_finished()
            && let Part::Building((keys, job)) = std::mem::replace(hud, Part::Uploading)
        {
            let decoded = job.join().unwrap_or_else(|_| Vec::new());
            match p.hud {
                Some(h) => {
                    crate::bench::slow("preload: HUD textures and fonts", || {
                        crate::memory::with_tag(crate::memory::Tag::HUD, || {
                            h.add_preloaded(keys, decoded)
                        })
                    });
                }
                None => *hud = Part::Done,
            }
        } else if let Part::Uploading = hud {
            let done = p.hud.as_deref_mut().is_none_or(|h| {
                crate::bench::slow("preload: HUD upload step", || {
                    crate::memory::with_tag(crate::memory::Tag::HUD, || {
                        h.upload_step(p.renderer, budget)
                    })
                })
            });
            if done {
                *hud = Part::Done;
                if let Some(h) = p.hud {
                    tracing::info!(
                        "preload: HUD textures in {:.0?} ({:.1} MB on the GPU)",
                        self.started.map(|s| s.elapsed()).unwrap_or_default(),
                        h.texture_bytes() as f64 / 1e6
                    );
                }
            }
        } else if let Part::Building(job) = rooms
            && job.is_finished()
            && let Part::Building(job) = std::mem::replace(rooms, Part::Uploading)
        {
            match job.join() {
                Ok(prepared) => p.interiors.begin_prepared(prepared),
                Err(_) => {
                    tracing::warn!("preload: the room worker failed");
                    *rooms = Part::Done;
                }
            }
        } else if let Part::Uploading = rooms {
            let done = crate::bench::slow("preload: rooms upload step", || {
                crate::memory::with_tag(crate::memory::Tag::MODELS, || {
                    p.interiors.upload_step(p.renderer, budget)
                })
            });
            if done {
                *rooms = Part::Done;
                tracing::info!(
                    "preload: {} interior rooms in {:.0?}",
                    p.interiors.room_count(),
                    self.started.map(|s| s.elapsed()).unwrap_or_default()
                );
            }
        } else if !models_ready {
            // Nothing finished yet; the models' uploads go on meanwhile.
            return true;
        } else if let Part::Waiting = crews {
            // The bridge watch and gun crews (seen from the deck stations and outside), as
            // soon as the boat's model is in (the workers may still be busy): built on a
            // worker, then uploaded in steps.
            let job = p
                .boat
                .and_then(|boat| p.crews.prepare_job(p.vfs.roots().to_vec(), p.world, boat));
            *crews = match job.and_then(|job| {
                spawn("preload crews", move || {
                    let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
                    job()
                })
            }) {
                Some(job) => Part::Building(job),
                None => {
                    // No boat (or nothing to build): as before, on the spot.
                    crate::bench::slow("preload: deck crews", || {
                        crate::memory::with_tag(crate::memory::Tag::MODELS, || {
                            p.crews.prepare(p.renderer, p.vfs, p.world, p.boat)
                        })
                    });
                    Part::Done
                }
            };
        } else if let Part::Building(job) = crews
            && job.is_finished()
            && let Part::Building(job) = std::mem::replace(crews, Part::Uploading)
        {
            match job.join() {
                Ok(prepared) => p.crews.begin_prepared(prepared),
                Err(_) => {
                    tracing::warn!("preload: the crew worker failed");
                    *crews = Part::Done;
                }
            }
        } else if let Part::Uploading = crews {
            let done = crate::bench::slow("preload: deck crews upload step", || {
                crate::memory::with_tag(crate::memory::Tag::MODELS, || {
                    p.crews.upload_step(p.renderer, budget)
                })
            });
            if done {
                *crews = Part::Done;
            }
        } else if hud.done() && rooms.done() && crews.done() {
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
