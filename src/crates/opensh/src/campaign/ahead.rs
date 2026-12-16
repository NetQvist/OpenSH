//! The next streaming update's placements made ahead on a worker
//! (`documentation/game/threads.md`, "Data on the simulation thread", streaming ahead):
//! after every update the [`super::PatrolStreamer`] hands the worker the next update's
//! campaign time and the areas it will ask about; the worker dead-reckons the campaign's
//! groups there ([`Campaign::spawns_in`], kept in the campaign's placement memo), asks the class
//! read-ahead for the classes of the groups that may enter ([`super::prefetch`]) and, when
//! headquarters' report scan is due at that update, places the groups in its reach too.
//! The next update first waits for the worker, then finds the placements in the memo.
//!
//! Deterministic: a placement is a pure function of the group's entry, the time and the
//! seed, so one made on the worker is the one the update would make; the wait only moves
//! where it is made. An area a little larger than the update's own covers the boat's way
//! until then; a group the worker missed is placed on the thread as before.

use std::collections::BTreeSet;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;

use opensh_campaign::time::CampaignTime;
use opensh_campaign::{Area, Campaign};

use super::prefetch::Requests;

/// What the next update will ask about.
#[derive(Debug, Clone)]
pub struct Job {
    /// The next update's campaign time.
    pub t: CampaignTime,
    /// The patrol's seed.
    pub seed: u64,
    /// Where groups may enter at the next update: their classes are read ahead.
    pub entering: Area,
    /// The report scan's reach, when the scan is due at the next update.
    pub reports: Option<Area>,
    /// Classes to read ahead besides the entering groups' (the air cover's, the friendly
    /// boats', the player's).
    pub classes: BTreeSet<String>,
    /// Classes the scenario has loaded, lower case (only their units' files are read).
    pub loaded: BTreeSet<String>,
}

struct Pending {
    jobs: Mutex<usize>,
    done: Condvar,
}

/// The worker (module docs).
pub struct PlacementsAhead {
    campaign: Arc<Campaign>,
    requests: Requests,
    pending: Arc<Pending>,
    tx: Option<Sender<Job>>,
    handle: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for PlacementsAhead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlacementsAhead")
            .field(
                "pending",
                &*self
                    .pending
                    .jobs
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner),
            )
            .finish()
    }
}

impl PlacementsAhead {
    /// A worker placing `campaign`'s groups and asking `requests` for their classes.
    pub fn new(campaign: Arc<Campaign>, requests: Requests) -> Self {
        let pending = Arc::new(Pending {
            jobs: Mutex::new(0),
            done: Condvar::new(),
        });
        let (tx, rx) = mpsc::channel::<Job>();
        let (c, r, p) = (
            Arc::clone(&campaign),
            requests.clone(),
            Arc::clone(&pending),
        );
        let handle = std::thread::Builder::new()
            .name("placements ahead".into())
            .spawn(move || {
                let _tag = crate::memory::scope(crate::memory::Tag::SIM);
                for job in rx {
                    run(&c, &r, job);
                    *p.jobs.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
                    p.done.notify_all();
                }
            })
            .ok();
        if handle.is_none() {
            tracing::warn!(
                "no placements thread: the streaming updates place on the simulation thread"
            );
        }
        Self {
            campaign,
            requests,
            pending,
            tx: handle.is_some().then_some(tx),
            handle,
        }
    }

    /// Hands `job` to the worker (made here when there is none).
    pub fn send(&self, job: Job) {
        let Some(tx) = &self.tx else {
            run(&self.campaign, &self.requests, job);
            return;
        };
        *self
            .pending
            .jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner) += 1;
        if let Err(mpsc::SendError(job)) = tx.send(job) {
            // The worker is gone: made here.
            *self
                .pending
                .jobs
                .lock()
                .unwrap_or_else(PoisonError::into_inner) -= 1;
            run(&self.campaign, &self.requests, job);
        }
    }

    /// Waits until every job handed over is done (its classes asked for).
    pub fn wait(&self) {
        let mut jobs = self
            .pending
            .jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        while *jobs > 0 {
            jobs = self
                .pending
                .done
                .wait(jobs)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Drop for PlacementsAhead {
    fn drop(&mut self) {
        // The worker ends when the channel closes (after the job it runs), and drops its
        // handle on the class read-ahead, which can then end too.
        self.tx = None;
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Places the job's groups (kept in the campaign's memo) and asks for their classes.
fn run(campaign: &Campaign, requests: &Requests, job: Job) {
    let Job {
        t,
        seed,
        entering,
        reports,
        mut classes,
        loaded,
    } = job;
    for g in campaign.spawns_in(t, &entering, seed) {
        classes.extend(g.units.into_iter().map(|u| u.class));
    }
    requests.request(
        classes
            .iter()
            .map(|c| (c.as_str(), !loaded.contains(&c.to_ascii_lowercase()))),
    );
    if let Some(area) = reports {
        campaign.spawns_in(t, &area, seed);
    }
}
