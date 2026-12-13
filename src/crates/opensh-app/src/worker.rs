//! A single background thread that runs load jobs one at a time (ADR 0010: the stateful
//! loader has one owner thread; the window never blocks on I/O or parsing). Shared by the
//! viewer (model files) and the game's museum (model and year).
//!
//! Only the newest request matters: when several are queued, the older ones are skipped.
//! Each request gets an increasing id; the result carries it, so the receiver can also drop
//! a result that a newer request has superseded.

use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use anyhow::{Context, Result};

/// The outcome of one request.
#[derive(Debug)]
pub struct Done<T, K = String> {
    /// The id [`LoadWorker::request`] returned.
    pub id: u64,
    /// What was asked for.
    pub key: K,
    /// The job's result.
    pub result: Result<T>,
}

struct Request<K> {
    id: u64,
    key: K,
}

/// Owns the worker thread; dropping it lets the current job finish and joins the thread.
#[derive(Debug)]
pub struct LoadWorker<K = String> {
    tx: Option<Sender<Request<K>>>,
    thread: Option<JoinHandle<()>>,
    next_id: u64,
}

impl<K: Send + std::fmt::Debug + 'static> LoadWorker<K> {
    /// Starts the thread. `job` runs on it for each request that is not superseded;
    /// `done` is called on it with each result (e.g. to post it to an event loop).
    pub fn spawn<T, J, D>(name: &str, mut job: J, done: D) -> Result<Self>
    where
        T: Send + 'static,
        J: FnMut(&K) -> Result<T> + Send + 'static,
        D: Fn(Done<T, K>) + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<Request<K>>();
        let thread = std::thread::Builder::new()
            .name(name.to_string())
            .spawn(move || {
                while let Ok(mut req) = rx.recv() {
                    // Skip to the newest queued request.
                    while let Ok(newer) = rx.try_recv() {
                        req = newer;
                    }
                    let result = job(&req.key);
                    done(Done {
                        id: req.id,
                        key: req.key,
                        result,
                    });
                }
            })
            .with_context(|| format!("starting thread {name}"))?;
        Ok(Self {
            tx: Some(tx),
            thread: Some(thread),
            next_id: 1,
        })
    }

    /// Queues a job for `key` and returns its id (ids increase with each call).
    pub fn request(&mut self, key: impl Into<K>) -> u64 {
        let key = key.into();
        let id = self.next_id;
        self.next_id += 1;
        if let Some(tx) = &self.tx {
            // The thread only stops when `tx` is dropped, so sending cannot fail unless the
            // job panicked; then no result arrives, which the caller sees as "still loading".
            if let Err(e) = tx.send(Request { id, key }) {
                tracing::error!("load worker has stopped; {:?} will not load", e.0.key);
            }
        }
        id
    }
}

impl<K> Drop for LoadWorker<K> {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    #[test]
    fn runs_jobs_and_reports_ids() {
        let (tx, rx) = mpsc::channel();
        let mut worker = LoadWorker::spawn(
            "test",
            |key: &String| Ok(key.len()),
            move |d: Done<usize>| tx.send(d).unwrap(),
        )
        .unwrap();
        let id = worker.request("abc");
        let done = rx.recv().unwrap();
        assert_eq!((done.id, done.key.as_str()), (id, "abc"));
        assert_eq!(done.result.unwrap(), 3);
        let id2 = worker.request("x");
        assert!(id2 > id);
        assert!(rx.recv().unwrap().result.is_ok());
    }

    #[test]
    fn skips_superseded_requests() {
        // The first job signals that it runs, then blocks until the others are queued;
        // after it only the newest runs.
        let started = Arc::new(Barrier::new(2));
        let release = Arc::new(Barrier::new(2));
        let (job_started, job_release) = (started.clone(), release.clone());
        let (tx, rx) = mpsc::channel();
        let mut worker = LoadWorker::spawn(
            "test",
            move |key: &String| {
                if key == "first" {
                    job_started.wait();
                    job_release.wait();
                }
                Ok(key.clone())
            },
            move |d: Done<String>| tx.send(d).unwrap(),
        )
        .unwrap();
        worker.request("first");
        started.wait();
        worker.request("second");
        let last = worker.request("third");
        release.wait();
        drop(worker); // joins: everything has been reported
        let keys: Vec<(u64, String)> = rx.iter().map(|d| (d.id, d.key)).collect();
        assert_eq!(keys.len(), 2, "{keys:?}");
        assert_eq!(keys[0].1, "first");
        assert_eq!(keys[1], (last, "third".to_string()));
    }

    #[test]
    fn errors_are_reported() {
        let (tx, rx) = mpsc::channel();
        let mut worker = LoadWorker::spawn(
            "test",
            |_: &String| -> Result<()> { anyhow::bail!("broken") },
            move |d: Done<()>| tx.send(d).unwrap(),
        )
        .unwrap();
        worker.request("x");
        assert!(rx.recv().unwrap().result.is_err());
    }
}
