//! Work spread over the cores with results in a fixed order.

use std::sync::atomic::{AtomicUsize, Ordering};

/// `f(0..n)` on up to `threads` threads (at least one; all cores with
/// [`all_cores`]), each worker taking the next index; the results in index order, the same
/// whatever the thread count or timing. One item or one thread runs on the caller's thread.
/// A panic in `f` is passed on.
pub fn map<R: Send>(n: usize, threads: usize, f: impl Fn(usize) -> R + Sync) -> Vec<R> {
    let threads = threads.clamp(1, n.max(1));
    if threads == 1 {
        return (0..n).map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, R)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= n {
                            break out;
                        }
                        out.push((i, f(i)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| match w.join() {
                Ok(out) => out,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}

/// The number of cores (4 if unknown).
pub fn all_cores() -> usize {
    std::thread::available_parallelism().map_or(4, std::num::NonZero::get)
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
}
