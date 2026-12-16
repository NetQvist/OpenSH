//! The loading screen's model build: every model the start needs is built on several worker
//! threads at once (reading and assembling the unit, decoding its textures, the CPU half
//! of the upload: mip chains and vertex interleaving; [`loader::run`]), and the main thread
//! puts them on the GPU in the jobs' order, a frame's budget at a time
//! ([`Batch::step`]), so the loading screen keeps redrawing.
//!
//! The result does not depend on thread timing: the slots are assigned before the build
//! (in the order of the units), every job builds from the data alone (each worker has
//! its own asset cache, which only saves repeated reads; the caches share the library
//! index, built once before the workers start, and the embedded-texture index), and the
//! uploads go in job order whatever order the builds finish in.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use anyhow::anyhow;
use opensh_assets::{AssetCache, UnitOptions};
use opensh_render::{Renderer, SceneUpload};
use opensh_vfs::Vfs;

use super::loader::{self, Done, Job};
use super::{BuiltModel, ModelHandle, World};

/// Worker threads for `jobs` jobs: one per core but one (the main thread uploads and
/// draws the loading screen meanwhile), at most one per job.
pub(super) fn threads_for(jobs: usize) -> usize {
    let cores = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    cores.saturating_sub(1).clamp(1, jobs.max(1))
}

/// Runs `work` on every job on `threads` scoped workers (each with its own fork of `seed`,
/// [`AssetCache::fork`]; a worker takes the next job when it is free) and hands each
/// result to `out` with the job's index, in whatever order they finish. With one thread
/// the jobs run in order on one cache, as a serial load does.
pub(super) fn build_all<T>(
    vfs: &Vfs,
    seed: &AssetCache,
    jobs: &[Job],
    threads: usize,
    work: impl Fn(&Vfs, &mut AssetCache, Job) -> T + Sync,
    out: impl Fn(usize, T) + Sync,
) {
    let next = AtomicUsize::new(0);
    let worker = || {
        let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
        let mut cache = seed.fork();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(job) = jobs.get(i) else {
                break;
            };
            out(i, work(vfs, &mut cache, job.clone()));
        }
    };
    if threads <= 1 {
        worker();
        return;
    }
    std::thread::scope(|s| {
        for n in 0..threads {
            let spawned = std::thread::Builder::new()
                .name(format!("model build {n}"))
                .spawn_scoped(s, worker);
            if let Err(e) = spawned {
                tracing::warn!("models: starting a build thread: {e}");
            }
        }
    });
}

/// A model built and prepared, waiting for (or in the middle of) its upload.
struct Uploading {
    slot: ModelHandle,
    label: String,
    model: BuiltModel<SceneUpload>,
}

/// The models of the loading screen building on workers and going onto the GPU in order.
pub(super) struct Batch {
    /// The jobs' slots, in upload order.
    slots: Vec<ModelHandle>,
    /// Finished builds by job index, until their turn.
    ready: Vec<Option<Done>>,
    /// The next job to upload.
    next: usize,
    /// The model being uploaded (a large one takes several frames).
    current: Option<Uploading>,
    done: Receiver<(usize, Done)>,
    started: Instant,
    threads: usize,
    /// Main-thread time spent uploading.
    spent: Duration,
    /// Every job is in (logged once).
    finished: bool,
}

impl std::fmt::Debug for Batch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Batch")
            .field("jobs", &self.slots.len())
            .field("next", &self.next)
            .field("uploading", &self.current.as_ref().map(|u| &u.label))
            .field("threads", &self.threads)
            .finish_non_exhaustive()
    }
}

impl Batch {
    /// Starts building `jobs` (the models of `slots`, in that order) on worker threads
    /// reading the data at `roots`.
    pub(super) fn start(
        roots: Vec<std::path::PathBuf>,
        options: UnitOptions,
        slots: Vec<ModelHandle>,
        jobs: Vec<Job>,
    ) -> Self {
        let (tx, done) = channel();
        let threads = threads_for(jobs.len());
        let n = jobs.len();
        let spawned = std::thread::Builder::new()
            .name("model batch".into())
            .spawn(move || {
                let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
                let vfs = match Vfs::shared(roots) {
                    Ok(v) => v,
                    Err(e) => {
                        let e = e.to_string();
                        for (i, job) in jobs.into_iter().enumerate() {
                            let _ = tx.send((i, loader::failed(job, &e)));
                        }
                        return;
                    }
                };
                // Every unit's equipment needs the library index: built once, shared.
                let mut seed = AssetCache::new();
                opensh_assets::unit::warm_library(&vfs, &mut seed);
                build_all(
                    &vfs,
                    &seed,
                    &jobs,
                    threads,
                    |vfs, cache, job| loader::run(vfs, cache, &options, job),
                    |i, d| {
                        let _ = tx.send((i, d));
                    },
                );
            });
        if let Err(e) = spawned {
            tracing::warn!("models: starting the build: {e}");
        }
        Self {
            ready: (0..n).map(|_| None).collect(),
            slots,
            next: 0,
            current: None,
            done,
            started: Instant::now(),
            threads,
            spent: Duration::ZERO,
            finished: false,
        }
    }

    /// Uploads finished models in job order for about `budget` (at least one step of
    /// one); `false` once every job is in (or failed).
    pub(super) fn step(
        &mut self,
        world: &mut World,
        renderer: &mut Renderer,
        budget: Duration,
    ) -> bool {
        if self.finished {
            return false;
        }
        let start = Instant::now();
        let more = self.upload(world, renderer, start, budget);
        self.spent += start.elapsed();
        if !more {
            self.finished = true;
            tracing::info!(
                "models: {} built on {} threads and uploaded in {:.2?} ({:.2?} on the main thread)",
                self.slots.len(),
                self.threads,
                self.started.elapsed(),
                self.spent
            );
        }
        more
    }

    /// Frees a model uploaded halfway (the mission ended during the loading).
    pub(super) fn cancel(self, renderer: &mut Renderer) {
        if let Some(up) = self.current {
            renderer.cancel_scene_upload(up.model.scene);
        }
    }

    fn upload(
        &mut self,
        world: &mut World,
        renderer: &mut Renderer,
        start: Instant,
        budget: Duration,
    ) -> bool {
        let mut gone = false;
        loop {
            loop {
                match self.done.try_recv() {
                    Ok((i, d)) => self.ready[i] = Some(d),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        gone = true;
                        break;
                    }
                }
            }
            if let Some(mut up) = self.current.take() {
                let left = budget.saturating_sub(start.elapsed());
                match renderer.step_scene_upload(&mut up.model.scene, left) {
                    Ok((Some(scene), _)) => {
                        world.store_built(
                            renderer,
                            up.slot,
                            &up.label,
                            Ok(up.model.into_loaded(scene)),
                        );
                        self.next += 1;
                    }
                    Ok((None, _)) => {
                        self.current = Some(up);
                        return true;
                    }
                    Err(e) => {
                        renderer.cancel_scene_upload(up.model.scene);
                        world.store_built(renderer, up.slot, &up.label, Err(e.into()));
                        self.next += 1;
                    }
                }
            }
            if self.next >= self.slots.len() {
                return false;
            }
            if start.elapsed() >= budget {
                return true;
            }
            match self.ready[self.next].take() {
                Some(Done::Model { slot, label, built }) => match built {
                    Ok(model) => {
                        self.current = Some(Uploading {
                            slot,
                            label,
                            model: *model,
                        })
                    }
                    Err(e) => {
                        world.store_built(renderer, slot, &label, Err(e));
                        self.next += 1;
                    }
                },
                Some(Done::Debris { .. }) => self.next += 1,
                None if gone => {
                    // A build thread died: the models not built fail (drawn as placeholders).
                    for &slot in &self.slots[self.next..] {
                        world.store_built(
                            renderer,
                            slot,
                            "model build",
                            Err(anyhow!("the model build stopped")),
                        );
                    }
                    self.next = self.slots.len();
                    return false;
                }
                None => return true,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threads_stay_within_the_jobs() {
        assert_eq!(threads_for(0), 1);
        assert_eq!(threads_for(1), 1);
        assert!(threads_for(64) >= 1);
        assert!(threads_for(3) <= 3);
    }

    /// The models of the stock convoy mission (41 units, 13 distinct models and the
    /// torpedoes) built on eight threads, each with its own cache forked from one with the
    /// library index, equal the models built one after another on one cache (the serial
    /// load of `World::prepare`): the same scenes, shapes and rigs, in the same order.
    #[test]
    #[ignore]
    fn real_loading_parallel_models_match_serial() {
        let Some(root) = opensh_testkit::stock_root() else {
            return;
        };
        let vfs = Vfs::new([root]).expect("the data opens");
        let scenario = opensh_sim::mission::load_mission(
            &vfs,
            "data/SingleMissions/English/Happy Times/happy times.mis",
            1,
        )
        .expect("the mission loads");
        let snap = opensh_sim::Snapshot::capture(&scenario.state);
        // The jobs as `World::start_batch` makes them: each distinct model once, in the
        // units' order.
        let mut keys = Vec::new();
        let mut jobs = Vec::new();
        for u in snap
            .units
            .iter()
            .filter(|u| !u.model.is_empty() && !u.removed)
        {
            let (key, job) = if u.kind == opensh_sim::UnitKind::Torpedo {
                (
                    super::super::torpedo_key(u),
                    Job::Torpedo {
                        slot: ModelHandle(jobs.len() as u32),
                        model: u.model.to_string(),
                        class: u.class.to_string(),
                    },
                )
            } else {
                (
                    u.model.to_string(),
                    Job::Unit {
                        slot: ModelHandle(jobs.len() as u32),
                        path: u.model.to_string(),
                        fitted: Vec::new(),
                        deck_cargo: None,
                        date: None,
                    },
                )
            };
            if !keys.contains(&key) {
                keys.push(key);
                jobs.push(job);
            }
        }
        assert!(jobs.len() >= 10, "{} models", jobs.len());
        let options = UnitOptions {
            date: Some(19_400_901),
            ..UnitOptions::default()
        };
        let build = |threads: usize, seed: &AssetCache| {
            let out = std::sync::Mutex::new(Vec::new());
            build_all(
                &vfs,
                seed,
                &jobs,
                threads,
                |vfs, cache, job| loader::build(vfs, cache, &options, job),
                |i, built| out.lock().unwrap().push((i, built)),
            );
            let mut out = out.into_inner().unwrap();
            out.sort_by_key(|(i, _)| *i);
            out
        };
        let serial = build(1, &AssetCache::new());
        let mut seed = AssetCache::new();
        opensh_assets::unit::warm_library(&vfs, &mut seed);
        let parallel = build(8, &seed);
        assert_eq!(serial.len(), jobs.len());
        assert_eq!(parallel.len(), jobs.len());
        for ((i, (slot_a, label_a, a)), (j, (slot_b, label_b, b))) in
            serial.into_iter().zip(parallel)
        {
            assert_eq!((i, slot_a, &label_a), (j, slot_b, &label_b));
            match (a, b) {
                (Ok(a), Ok(b)) => {
                    assert!(a.scene == b.scene, "{label_a}: the scenes differ");
                    assert_eq!(
                        format!("{:?}", a.with_scene(())),
                        format!("{:?}", b.with_scene(())),
                        "{label_a}: shape or rigs differ"
                    );
                }
                (Err(a), Err(b)) => assert_eq!(a.to_string(), b.to_string(), "{label_a}"),
                (a, b) => panic!(
                    "{label_a}: serial ok {}, parallel ok {}",
                    a.is_ok(),
                    b.is_ok()
                ),
            }
        }
    }

    #[test]
    fn build_all_hands_every_job_over_once() {
        let vfs = Vfs::default();
        let jobs: Vec<Job> = (0..20)
            .map(|i| Job::Weapon {
                slot: ModelHandle(i),
                kind: super::super::WeaponKind::Drum,
                name: format!("w{i}"),
            })
            .collect();
        for threads in [1, 4] {
            let seen = std::sync::Mutex::new(Vec::new());
            build_all(
                &vfs,
                &AssetCache::new(),
                &jobs,
                threads,
                |_, _, job| match job {
                    Job::Weapon { slot, .. } => slot.0,
                    _ => u32::MAX,
                },
                |i, slot| seen.lock().unwrap().push((i, slot)),
            );
            let mut seen = seen.into_inner().unwrap();
            seen.sort_unstable();
            let want: Vec<(usize, u32)> = (0..20).map(|i| (i as usize, i)).collect();
            assert_eq!(seen, want, "{threads} threads");
        }
    }
}
