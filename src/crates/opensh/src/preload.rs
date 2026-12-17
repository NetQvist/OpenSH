//! What the stations show, loaded behind the mission's loading screen
//! (`documentation/ui/gpu-backend.md`, "Preloading"): the station pages' bitmaps and fonts on the GPU,
//! the boat's interior rooms, the crew on its bridge and guns, and the event camera's
//! pipeline variant. Without it the first
//! switch to a station decoded its pages and loaded its room on the spot (measured
//! 30–300 ms per page set, 130–250 ms per room; a room was even loaded again on every
//! switch between two rooms).
//!
//! The CPU work (building the rooms; reading and decoding the pages' textures) runs on
//! worker threads beside the unit models' build; the main thread only puts the results on
//! the GPU as they finish, a part per loading step between the models' uploads, so the
//! loading screen keeps redrawing. The pages' textures stream: decoded a part at a time on
//! a few threads, at most [`HUD_PARTS_AHEAD`] parts ahead of the uploads, each part's
//! pixels freed once on the GPU, so the hundreds of megabytes the mod packs' pages decode
//! to are never on the heap at once. The crews on the bridge and guns come last: they need
//! the boat's model.

use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use opensh_render::Renderer;
use opensh_sim::guns::{GunStation, StationView};
use opensh_sim::snapshot::UnitView;
use opensh_ui::assets::Texture;
use opensh_ui::hud::Station;
use opensh_vfs::Vfs;

use crate::interior::{Interiors, PreparedRooms};
use crate::world::World;
use crate::world::crew::{Crews, PreparedCrew};
use opensh_hud::game_hud::GameHud;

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

/// A part of the HUD's textures, decoded: each key and its texture (or why it failed).
type HudPart = Vec<(String, Result<Texture, String>)>;

/// The HUD textures decoding on a worker, handed over a part at a time, and whether a
/// part handed over waits for its upload.
type HudJob = (Receiver<HudPart>, bool);

/// The decoded bytes of a part of the HUD's textures (a part ends with the texture that
/// reaches it). *Our choice*: a few of the largest pages' bitmaps.
const HUD_PART_BYTES: usize = 8 << 20;

/// Parts decoded ahead of the main thread's uploads at most (besides the one the worker
/// fills): bounds the decoded pixels on the heap. *Our choice.*
pub const HUD_PARTS_AHEAD: usize = 0;

/// Threads decoding the HUD's textures (beside the unit models' build, which has the
/// other cores). *Our choice*: enough to keep ahead of the uploads.
const HUD_THREADS: usize = 4;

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

/// Starts decoding the HUD textures the boat's stations show, in key order, a part of
/// about [`HUD_PART_BYTES`] at a time (`None` without a HUD or a thread).
fn hud_job(vfs: &Vfs, hud: Option<&GameHud>, guns: &[StationView], class: &str) -> Option<HudJob> {
    let keys = hud?.preload_paths(&boat_stations(guns), opensh_hud::game_hud::boat_type(class));
    let roots = vfs.roots().to_vec();
    let (tx, rx) = sync_channel(HUD_PARTS_AHEAD);
    spawn("preload hud", move || {
        let _tag = crate::memory::scope(crate::memory::Tag::HUD);
        let vfs = match Vfs::shared(roots) {
            Ok(vfs) => vfs,
            Err(e) => {
                let failed = keys.into_iter().map(|k| (k, Err(e.to_string()))).collect();
                let _ = tx.send(failed);
                return;
            }
        };
        let (mut part, mut bytes): (HudPart, usize) = (Vec::new(), 0);
        for run in keys.chunks(HUD_THREADS) {
            let decoded = opensh_ui::assets::decode_textures_on(&vfs, run, HUD_THREADS);
            for (key, t) in run.iter().zip(decoded) {
                bytes += t.as_ref().map_or(0, Texture::bytes);
                part.push((key.clone(), t));
            }
            if bytes >= HUD_PART_BYTES {
                // Waits while the uploads are behind; ends if the load was abandoned.
                if tx.send(std::mem::take(&mut part)).is_err() {
                    return;
                }
                bytes = 0;
            }
        }
        if !part.is_empty() {
            let _ = tx.send(part);
        }
    })?;
    Some((rx, false))
}

/// One main-thread step of the HUD's textures while they stream: the parts decoded so far
/// added (in key order, so the ids are those of one whole decode) and uploaded for about
/// `budget`. Once the worker has handed over the last part, the fonts load and the part
/// goes on to its last uploads ([`Part::Uploading`]). False when there was nothing to do
/// (the worker still decodes), so the other parts get the step.
fn hud_stream_step(
    hud: &mut Part<HudJob>,
    game_hud: Option<&mut GameHud>,
    renderer: &mut Renderer,
    budget: Duration,
) -> bool {
    let Part::Building((rx, pending)) = hud else {
        return false;
    };
    let Some(h) = game_hud else {
        *hud = Part::Done;
        return false;
    };
    let ended = loop {
        match rx.try_recv() {
            Ok(part) => {
                let (keys, decoded) = part.into_iter().unzip();
                crate::memory::with_tag(crate::memory::Tag::HUD, || h.add_decoded(keys, decoded));
                *pending = true;
            }
            Err(TryRecvError::Empty) => break false,
            Err(TryRecvError::Disconnected) => break true,
        }
    };
    if ended {
        crate::bench::slow("preload: HUD fonts", || {
            crate::memory::with_tag(crate::memory::Tag::HUD, || {
                h.add_preloaded(Vec::new(), Vec::new())
            })
        });
        *hud = Part::Uploading;
        return true;
    }
    if !*pending {
        return false;
    }
    let all = crate::bench::slow("preload: HUD upload step", || {
        crate::memory::with_tag(crate::memory::Tag::HUD, || h.upload_some(renderer, budget))
    });
    *pending = !all;
    true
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

    /// Starts the workers (once): the boat's rooms build and the HUD textures of the
    /// boat's stations decode while the main thread loads the unit models.
    pub fn start(&mut self, p: Parts<'_>) {
        if !matches!(self.stage, Stage::Idle) {
            return;
        }
        self.started = Some(Instant::now());
        let roots = p.vfs.roots().to_vec();
        let class = p.class().to_string();
        let hud =
            hud_job(p.vfs, p.hud.as_deref(), p.guns, p.class()).map_or(Part::Done, Part::Building);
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
        // stream beside the model build: a part decoded, uploaded and freed at a time.
        let streamed = hud_stream_step(hud, p.hud.as_deref_mut(), p.renderer, budget);
        if streamed {
            // The step went to the HUD's part.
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
            *crews = start_crews(&mut p);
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

/// The bridge watch and gun crews' job, started as soon as the boat's model is in (the
/// workers may still be busy); built on a worker, or on the spot without a boat.
fn start_crews(p: &mut Parts<'_>) -> Part<JoinHandle<PreparedCrew>> {
    // The bridge watch and gun crews (seen from the deck stations and outside), as
    // soon as the boat's model is in (the workers may still be busy): built on a
    // worker, then uploaded in steps.
    let job = p
        .boat
        .and_then(|boat| p.crews.prepare_job(p.vfs.roots().to_vec(), p.world, boat));
    match job.and_then(|job| {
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
