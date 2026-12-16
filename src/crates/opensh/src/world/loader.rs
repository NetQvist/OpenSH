//! The model loader: one worker thread that builds the models of units, torpedoes and
//! charges first seen during a mission (and the debris library with the first ship), so a
//! frame never waits for a model to load. The worker also does the CPU half of the upload
//! (mip chains, vertex interleaving; `opensh_render::SceneUpload`); the main thread puts
//! one finished model per frame on the GPU ([`super::World::stream`]); until then the unit
//! is not drawn. The loading screen builds the models in range on several workers at once
//! ([`super::batch`]) with the same [`run`].

use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Instant;

use anyhow::{Result, anyhow};
use glam::Mat4;
use opensh_assets::unit::EquipmentEntry;
use opensh_assets::{AssetCache, UnitOptions};
use opensh_fxdata::sinking::{DataSprite, data_sprites, debris_kinds};
use opensh_render::SceneUpload;
use opensh_render::import::SceneImporter;
use opensh_vfs::Vfs;

use super::{BuiltModel, ModelHandle, WeaponKind, build_weapon, load_model, weapons};

/// A model to build.
#[derive(Debug, Clone)]
pub(super) enum Job {
    /// A unit model (`.dat` path) with its fitted equipment (the player's boat in a
    /// career, [`super::fitted`]; empty: the class's).
    Unit {
        slot: ModelHandle,
        path: String,
        fitted: Vec<EquipmentEntry>,
        /// The ship's deck cargo (`UnitOptions::deck_cargo`); `None`: none.
        deck_cargo: Option<String>,
        /// The date the model is fitted for when not the world's (`UnitOptions::date`).
        date: Option<u32>,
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
        built: Result<Box<BuiltModel<SceneUpload>>>,
    },
    Debris {
        /// The pieces, prepared for upload (failures logged and left out).
        scenes: Vec<SceneUpload>,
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
                let vfs = Vfs::shared(roots).map_err(|e| e.to_string());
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

/// Builds one job's model (the CPU half of the loads in [`super::World::prepare`]) and
/// prepares its upload.
pub(super) fn run(vfs: &Vfs, cache: &mut AssetCache, options: &UnitOptions, job: Job) -> Done {
    match job {
        Job::Debris => {
            let kinds = debris_kinds(vfs, cache, &crate::hazards::SWIMMER_NODES);
            Done::Debris {
                scenes: kinds
                    .models
                    .iter()
                    .filter_map(|d| {
                        let mut importer = SceneImporter::new();
                        importer.add_model(d, Mat4::IDENTITY);
                        SceneUpload::prepare(importer.finish())
                            .inspect_err(|e| tracing::warn!("debris: {e}"))
                            .ok()
                    })
                    .collect(),
                sprites: data_sprites(vfs, cache),
                men: crate::hazards::DebrisMen::with_links(vfs, cache, kinds.swimmers),
            }
        }
        job => {
            let (slot, label, built) = build(vfs, cache, options, job);
            Done::Model {
                slot,
                label,
                built: built.and_then(BuiltModel::prepared).map(Box::new),
            }
        }
    }
}

/// Builds the model of a unit, torpedo or weapon job: its slot, its label for the log
/// and the model (the debris job builds nothing here; [`run`] does it).
pub(super) fn build(
    vfs: &Vfs,
    cache: &mut AssetCache,
    options: &UnitOptions,
    job: Job,
) -> (ModelHandle, String, Result<BuiltModel>) {
    let start = Instant::now();
    match job {
        Job::Unit {
            slot,
            path,
            fitted,
            deck_cargo,
            date,
        } => {
            let built = if fitted.is_empty() && deck_cargo.is_none() && date.is_none() {
                load_model(vfs, cache, &path, options)
            } else {
                let options = UnitOptions {
                    fitted,
                    deck_cargo,
                    date: date.or(options.date),
                    ..options.clone()
                };
                load_model(vfs, cache, &path, &options)
            };
            (slot, path, built)
        }
        Job::Torpedo { slot, model, class } => {
            let label = format!("torpedo {class}");
            let built = weapons::torpedo_model(vfs, cache, &model, &class)
                .map(|m| build_weapon(&m, &label, start));
            (slot, label, built)
        }
        Job::Weapon { slot, kind, name } => {
            let label = format!("weapon {name}");
            let built = weapons::weapon_model(vfs, cache, kind, &name)
                .map(|m| build_weapon(&m, &label, start));
            (slot, label, built)
        }
        Job::Debris => (
            ModelHandle(u32::MAX),
            "debris".into(),
            Err(anyhow!("the debris library is no model job")),
        ),
    }
}

/// A job that cannot run (the data did not open).
pub(super) fn failed(job: Job, error: &str) -> Done {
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
