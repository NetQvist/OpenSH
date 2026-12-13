//! The model loader: one worker thread that builds the models of units, torpedoes and
//! charges first seen during a mission (and the debris library with the first ship), so a
//! frame never waits for a model to load. The main thread puts one finished model per frame
//! on the GPU ([`super::World::stream`]); until then the unit is not drawn. The loading
//! screen still loads the models in range synchronously ([`super::World::prepare`]).

use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Instant;

use anyhow::{Result, anyhow};
use glam::Mat4;
use opensh_app::sinking::{DataSprite, data_sprites, debris_models};
use opensh_assets::unit::EquipmentEntry;
use opensh_assets::{AssetCache, UnitOptions};
use opensh_render::SceneDesc;
use opensh_render::import::SceneImporter;
use opensh_vfs::Vfs;

use super::{BuiltModel, ModelHandle, WeaponKind, build_weapon, load_model, weapons};

/// A model to build.
#[derive(Debug)]
pub(super) enum Job {
    /// A unit model (`.dat` path) with its fitted equipment (the player's boat in a
    /// career, [`super::fitted`]; empty: the class's).
    Unit {
        slot: ModelHandle,
        path: String,
        fitted: Vec<EquipmentEntry>,
    },
    /// A torpedo class's model from its library.
    Torpedo {
        slot: ModelHandle,
        model: String,
        class: String,
    },
    /// A charge's or store's model from its library.
    Weapon {
        slot: ModelHandle,
        kind: WeaponKind,
        name: String,
    },
    /// The debris library's pieces and the data's particle sprites.
    Debris,
}

/// A built model, waiting for its upload.
pub(super) enum Done {
    Model {
        slot: ModelHandle,
        /// For the log (`torpedo …`, `weapon …`, the path).
        label: String,
        built: Result<Box<BuiltModel>>,
    },
    Debris {
        scenes: Vec<SceneDesc>,
        sprites: Vec<DataSprite>,
        men: crate::hazards::DebrisMen,
    },
}

/// The worker's ends of the channels (the worker stops when the [`Loader`] is dropped).
#[derive(Debug)]
pub(super) struct Loader {
    jobs: Sender<Job>,
    done: Receiver<Done>,
}

impl Loader {
    /// Starts the worker on the data at `roots` (`None`, logged, if the thread cannot
    /// start).
    pub(super) fn spawn(roots: Vec<std::path::PathBuf>, options: UnitOptions) -> Option<Self> {
        let (jobs, inbox) = channel::<Job>();
        let (outbox, done) = channel();
        std::thread::Builder::new()
            .name("model loader".into())
            .spawn(move || {
                let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
                let vfs = Vfs::new(roots).map_err(|e| e.to_string());
                let mut cache = AssetCache::new();
                while let Ok(job) = inbox.recv() {
                    let done = match &vfs {
                        Ok(vfs) => run(vfs, &mut cache, &options, job),
                        Err(e) => failed(job, e),
                    };
                    if outbox.send(done).is_err() {
                        break;
                    }
                }
            })
            .inspect_err(|e| tracing::warn!("model loader: starting the thread: {e}"))
            .ok()?;
        Some(Self { jobs, done })
    }

    /// Queues `job`; false when the worker is gone.
    pub(super) fn send(&self, job: Job) -> bool {
        self.jobs.send(job).is_ok()
    }

    /// The next finished job, if any. `Err` when the worker is gone.
    pub(super) fn try_take(&self) -> Result<Option<Done>, ()> {
        match self.done.try_recv() {
            Ok(d) => Ok(Some(d)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(()),
        }
    }
}

/// Builds one job's model (the CPU half of the loads in [`super::World::prepare`]).
fn run(vfs: &Vfs, cache: &mut AssetCache, options: &UnitOptions, job: Job) -> Done {
    let start = Instant::now();
    match job {
        Job::Unit { slot, path, fitted } => {
            let built = if fitted.is_empty() {
                load_model(vfs, cache, &path, options)
            } else {
                let options = UnitOptions {
                    fitted,
                    ..options.clone()
                };
                load_model(vfs, cache, &path, &options)
            };
            Done::Model {
                slot,
                built: built.map(Box::new),
                label: path,
            }
        }
        Job::Torpedo { slot, model, class } => {
            let label = format!("torpedo {class}");
            let built = weapons::torpedo_model(vfs, cache, &model, &class)
                .map(|m| Box::new(build_weapon(&m, &label, start)));
            Done::Model { slot, label, built }
        }
        Job::Weapon { slot, kind, name } => {
            let label = format!("weapon {name}");
            let built = weapons::weapon_model(vfs, cache, kind, &name)
                .map(|m| Box::new(build_weapon(&m, &label, start)));
            Done::Model { slot, label, built }
        }
        Job::Debris => Done::Debris {
            scenes: debris_models(vfs, cache)
                .iter()
                .map(|d| {
                    let mut importer = SceneImporter::new();
                    importer.add_model(d, Mat4::IDENTITY);
                    importer.finish()
                })
                .collect(),
            sprites: data_sprites(vfs, cache),
            men: crate::hazards::DebrisMen::load(vfs, cache),
        },
    }
}

/// A job that cannot run (the data did not open).
fn failed(job: Job, error: &str) -> Done {
    let model = |slot, label: String| Done::Model {
        slot,
        label,
        built: Err(anyhow!("the model loader cannot open the data: {error}")),
    };
    match job {
        Job::Unit { slot, path, .. } => model(slot, path),
        Job::Torpedo { slot, class, .. } => model(slot, format!("torpedo {class}")),
        Job::Weapon { slot, name, .. } => model(slot, format!("weapon {name}")),
        Job::Debris => Done::Debris {
            scenes: Vec::new(),
            sprites: Vec::new(),
            men: crate::hazards::DebrisMen::default(),
        },
    }
}
