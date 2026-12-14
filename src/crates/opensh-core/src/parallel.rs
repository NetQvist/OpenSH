//! Work spread over the cores with results in a fixed order, on one shared pool of worker
//! threads that are started once and then wait (`rayon`'s global pool, one thread per
//! core). Per-tick and per-frame work hands its items to the pool instead of starting
//! threads each call. The caller's thread works too: it takes items from the start of the
//! list at once, and the pool's threads take the next free item as they wake, so a call
//! never waits for a worker to start before work begins, and an item is never waited for
//! unless a thread has taken it. Every function here gives the same results whatever the
//! thread count or timing: each item is computed alone and the results keep the items'
//! order. A call from inside the pool (nested) is fine.

use std::sync::{Mutex, PoisonError};

/// `f(0..n)` on up to `threads` threads (at least one; all cores with [`all_cores`]); the
/// results in index order, the same whatever the thread count or timing. One item or one
/// thread runs on the caller's thread; more run on the caller's and the shared pool's. A
/// panic in `f` is passed on.
pub fn map<R: Send>(n: usize, threads: usize, f: impl Fn(usize) -> R + Sync) -> Vec<R> {
    if threads <= 1 || n <= 1 {
        return (0..n).map(f).collect();
    }
    let mut out: Vec<Option<R>> = (0..n).map(|_| None).collect();
    for_each(threads, out.iter_mut(), |i, slot| *slot = Some(f(i)));
    out.into_iter()
        .map(|r| r.expect("parallel::map: every item runs once"))
        .collect()
}

/// `f(i, &mut items[i])` for every item, on the caller's thread and the shared pool (on
/// the caller's alone for one item). Each call sees only its own item, so the result does
/// not depend on which thread runs it or when. A panic in `f` is passed on.
pub fn for_each_mut<T: Send>(items: &mut [T], f: impl Fn(usize, &mut T) + Sync) {
    for_each(usize::MAX, items.iter_mut(), f);
}

/// Runs independent jobs on up to `threads` threads (the caller's and the shared pool's;
/// in order on the caller's alone for one thread or one job) and returns once all are done.
/// A panic in a job is passed on.
pub fn run<F: FnOnce() + Send>(threads: usize, jobs: impl IntoIterator<Item = F, IntoIter: Send>) {
    for_each(threads, jobs.into_iter(), |_, job| job());
}

/// `f(i, item)` for the `i`-th item of `items`, on up to `threads` threads: the caller's,
/// and as many of the shared pool's as the iterator's lower size bound gives work to. The
/// threads take the next item in turn (a short lock on the iterator), so nothing is
/// collected first and a steady caller allocates nothing; each item is taken once. A panic
/// in `f` is passed on once all threads have stopped.
pub fn for_each<I>(threads: usize, items: I, f: impl Fn(usize, I::Item) + Sync)
where
    I: Iterator + Send,
    I::Item: Send,
{
    let helpers = threads
        .saturating_sub(1)
        .min(pool_threads())
        .min(items.size_hint().0.saturating_sub(1));
    if helpers == 0 {
        items.enumerate().for_each(|(i, t)| f(i, t));
        return;
    }
    let items = Mutex::new(items.enumerate());
    let drain = || {
        loop {
            let next = items.lock().unwrap_or_else(PoisonError::into_inner).next();
            let Some((i, item)) = next else {
                break;
            };
            f(i, item);
        }
    };
    rayon::in_place_scope(|s| {
        for _ in 0..helpers {
            s.spawn(|_| drain());
        }
        drain();
    });
}

/// The number of cores (4 if unknown).
pub fn all_cores() -> usize {
    std::thread::available_parallelism().map_or(4, std::num::NonZero::get)
}

/// The shared pool's worker threads.
pub fn pool_threads() -> usize {
    rayon::current_num_threads()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_keep_their_order_with_any_thread_count() {
        let serial: Vec<usize> = (0..100).map(|i| i * i).collect();
        for threads in [0, 1, 3, 16, 200] {
            assert_eq!(map(100, threads, |i| i * i), serial);
        }
        assert!(map(0, 8, |i| i).is_empty());
    }

    #[test]
    fn each_item_is_visited_once_with_its_index() {
        let mut items = vec![0usize; 1000];
        for_each_mut(&mut items, |i, v| *v += i + 1);
        assert!(items.iter().enumerate().all(|(i, v)| *v == i + 1));
        let mut one = [7];
        for_each_mut(&mut one, |i, v| *v += i);
        assert_eq!(one, [7]);
    }

    #[test]
    fn jobs_run_once_and_may_nest() {
        let mut out = vec![0u64; 64];
        run(
            4,
            out.chunks_mut(8).enumerate().map(|(k, part)| {
                move || {
                    for_each_mut(part, |i, v| *v = (k * 8 + i) as u64);
                }
            }),
        );
        assert!(out.iter().enumerate().all(|(i, v)| *v == i as u64));
    }

    #[test]
    fn a_panic_is_passed_on() {
        let caught = std::panic::catch_unwind(|| {
            map(10, 4, |i| {
                assert!(i != 5, "item five");
                i
            })
        });
        assert!(caught.is_err());
    }
}
