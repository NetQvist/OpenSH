//! The mod options page's background worker: one thread that runs the game's
//! [`super::LayerInspector`] for the layers asked, so that the page never waits for a VFS
//! to be built.

use std::sync::mpsc;

use super::{InspectorRef, LayerReport};

/// What the background worker is asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Job {
    /// The page's current layers (the main list's counts and the conflicts view).
    Current(Vec<String>),
    /// A named set's layers (its fingerprint).
    Set(String, Vec<String>),
}

impl Job {
    pub(super) fn layers(&self) -> &[String] {
        match self {
            Job::Current(l) | Job::Set(_, l) => l,
        }
    }
}

/// The jobs of one batch the worker runs: only the last request of the current layers,
/// each set once (its last request), in the order asked.
pub(super) fn coalesce(batch: Vec<Job>) -> Vec<Job> {
    let mut out: Vec<Job> = Vec::new();
    for job in batch {
        out.retain(|j| match (j, &job) {
            (Job::Current(_), Job::Current(_)) => false,
            (Job::Set(a, _), Job::Set(b, _)) => a != b,
            _ => true,
        });
        out.push(job);
    }
    out
}

/// A finished job and its report.
pub(super) type Done = (Job, Result<LayerReport, String>);

/// The page's background worker: one thread that runs the inspector for the jobs asked
/// (in batches, [`coalesce`]); it ends when the page is closed.
#[derive(Debug)]
pub(super) struct Worker {
    jobs: mpsc::Sender<Job>,
    done: mpsc::Receiver<Done>,
}

impl Worker {
    pub(super) fn start(inspector: InspectorRef) -> Option<Worker> {
        let (jobs, asked) = mpsc::channel::<Job>();
        let (tell, done) = mpsc::channel::<Done>();
        let spawned = std::thread::Builder::new()
            .name("mod layers".into())
            .spawn(move || {
                while let Ok(first) = asked.recv() {
                    let mut batch = vec![first];
                    batch.extend(asked.try_iter());
                    for job in coalesce(batch) {
                        let report = inspector.0.inspect(job.layers());
                        if tell.send((job, report)).is_err() {
                            return;
                        }
                    }
                }
            });
        match spawned {
            Ok(_) => Some(Worker { jobs, done }),
            Err(e) => {
                tracing::warn!("mod options: no worker for the layers: {e}");
                None
            }
        }
    }

    pub(super) fn ask(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    pub(super) fn finished(&self) -> Vec<Done> {
        self.done.try_iter().collect()
    }
}
