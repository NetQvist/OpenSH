//! Data derived from a data set's files, shared by every user that asks for the same key
//! (`documentation/game/load-benchmark.md`): the library tables the simulation reads (the
//! guns, the anti-submarine and air stores, the electronics), the large scene files that
//! no [`crate::AssetCache`] keeps. A mission load asked for each of them 2–15 times, from
//! the scenario's worker, the model workers, the rooms and the crews, each reading and
//! parsing the files again.
//!
//! A value is held weakly: it lives while a user holds its `Arc` (the simulation keeps its
//! libraries for the game), and while a [`Hold`] is alive (a load in progress) every value
//! made is also kept, so users that only borrow it for a moment share it too. When the
//! last hold ends, the kept values go: nothing stays from one load to the next that no
//! game holds.

use std::any::Any;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use opensh_vfs::Vfs;

/// Holds alive now.
static HOLDS: AtomicUsize = AtomicUsize::new(0);
/// The values made while a hold is alive.
static KEPT: Mutex<Vec<Arc<dyn Any + Send + Sync>>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// While alive, every shared value made is kept ([`hold`]).
#[derive(Debug)]
#[must_use = "the values are kept only while the hold lives"]
pub struct Hold(());

/// Keeps the shared values made from now until the returned hold (and every other) ends:
/// take one for a load, drop it when the load is done or abandoned.
pub fn hold() -> Hold {
    HOLDS.fetch_add(1, Ordering::SeqCst);
    Hold(())
}

impl Drop for Hold {
    fn drop(&mut self) {
        if HOLDS.fetch_sub(1, Ordering::SeqCst) == 1 {
            // Dropped outside the lock (large scenes free a lot).
            let kept = std::mem::take(&mut *lock(&KEPT));
            drop(kept);
        }
    }
}

/// The number of values kept by holds now (tests, the benchmark).
pub fn kept() -> usize {
    lock(&KEPT).len()
}

/// One slot per key: the value while someone holds it.
type Slot<T> = Arc<Mutex<Weak<T>>>;

/// Values of type `T` by key (a data set, or a data set and a file), shared while held
/// (module docs). Use as a `static`.
#[derive(Debug)]
pub struct Shared<T> {
    slots: Mutex<Option<HashMap<String, Slot<T>>>>,
}

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Self {
            slots: Mutex::new(None),
        }
    }
}

/// Slots kept before the dead ones are swept.
const SWEEP_AT: usize = 32;

impl<T: Send + Sync + 'static> Shared<T> {
    /// No values.
    pub const fn new() -> Self {
        Self {
            slots: Mutex::new(None),
        }
    }

    /// The value under `key`, made by `build` if nobody holds one. Concurrent callers of
    /// one key wait for the first one's build; other keys build side by side. An error is
    /// not kept (the next caller builds again).
    pub fn get_or_try<E>(
        &self,
        key: &str,
        build: impl FnOnce() -> Result<T, E>,
    ) -> Result<Arc<T>, E> {
        let slot = {
            let mut slots = lock(&self.slots);
            let slots = slots.get_or_insert_with(HashMap::new);
            if slots.len() >= SWEEP_AT {
                // A slot in use by a build (locked) or held elsewhere stays.
                slots.retain(|_, s| {
                    Arc::strong_count(s) > 1 || s.try_lock().map_or(true, |w| w.strong_count() > 0)
                });
            }
            slots.entry(key.to_string()).or_default().clone()
        };
        let mut weak = lock(&slot);
        if let Some(v) = weak.upgrade() {
            return Ok(v);
        }
        let v = Arc::new(build()?);
        *weak = Arc::downgrade(&v);
        if HOLDS.load(Ordering::SeqCst) > 0 {
            lock(&KEPT).push(v.clone());
        }
        Ok(v)
    }

    /// The value of `vfs`'s data set, made by `build` if nobody holds one.
    pub fn get_or_build(&self, vfs: &Vfs, build: impl FnOnce() -> T) -> Arc<T> {
        let key = crate::textures::data_key(vfs);
        match self.get_or_try::<std::convert::Infallible>(&key, || Ok(build())) {
            Ok(v) => v,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // One test: the holds are process-wide, so tests that take them must not overlap.
    #[test]
    fn shared_while_held_and_gone_after() {
        static S: Shared<u32> = Shared::new();
        static BUILDS: AtomicUsize = AtomicUsize::new(0);
        let build = |v: u32| {
            move || {
                BUILDS.fetch_add(1, Ordering::SeqCst);
                Ok::<u32, ()>(v)
            }
        };
        // Without a hold: shared while a user holds it, built again after.
        let a = S.get_or_try("a", build(1)).unwrap();
        let b = S.get_or_try("a", build(2)).unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        drop((a, b));
        assert_eq!(*S.get_or_try("a", build(3)).unwrap(), 3);
        // Errors are not kept.
        assert!(S.get_or_try("e", || Err::<u32, ()>(())).is_err());
        assert_eq!(*S.get_or_try("e", build(4)).unwrap(), 4);
        // With a hold: kept although nobody holds it, until the last hold ends.
        let h1 = hold();
        let h2 = hold();
        let w = Arc::downgrade(&S.get_or_try("b", build(5)).unwrap());
        assert_eq!(*S.get_or_try("b", build(6)).unwrap(), 5);
        drop(h1);
        assert!(w.upgrade().is_some());
        drop(h2);
        assert!(w.upgrade().is_none(), "freed with the last hold");
        // 1, 3, 4 and 5 were built; 2 and 6 found the value made before.
        assert_eq!(BUILDS.load(Ordering::SeqCst), 4);
    }
}
