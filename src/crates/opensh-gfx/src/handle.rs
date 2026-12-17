//! Typed, generational handles and the slot store behind them.
//!
//! A handle is an index plus a generation: removing a resource bumps the slot's generation,
//! so stale handles are detected instead of silently aliasing a newer resource. Slots are
//! reused, which keeps resource tables dense for later streaming.

use std::fmt;
use std::marker::PhantomData;

/// Generational handle to a resource of kind `T`.
pub struct Handle<T> {
    index: u32,
    generation: u32,
    _kind: PhantomData<fn() -> T>,
}

impl<T> Handle<T> {
    fn new(index: u32, generation: u32) -> Self {
        Self {
            index,
            generation,
            _kind: PhantomData,
        }
    }

    /// Slot index (stable while the resource lives).
    pub fn index(self) -> u32 {
        self.index
    }

    /// Generation of the slot when the handle was issued.
    pub fn generation(self) -> u32 {
        self.generation
    }
}

// Manual impls: derive would require `T: Clone` etc.
impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Handle<T> {}
impl<T> PartialEq for Handle<T> {
    fn eq(&self, o: &Self) -> bool {
        (self.index, self.generation) == (o.index, o.generation)
    }
}
impl<T> Eq for Handle<T> {}
impl<T> PartialOrd for Handle<T> {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl<T> Ord for Handle<T> {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        (self.index, self.generation).cmp(&(o.index, o.generation))
    }
}
impl<T> std::hash::Hash for Handle<T> {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        (self.index, self.generation).hash(h);
    }
}
impl<T> fmt::Debug for Handle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = std::any::type_name::<T>()
            .rsplit("::")
            .next()
            .unwrap_or("?");
        write!(f, "{kind}#{}v{}", self.index, self.generation)
    }
}

/// Dense slot storage of values `V` addressed by [`Handle<K>`]s (`K` is a marker kind).
#[derive(Debug)]
pub struct Slots<K, V> {
    entries: Vec<(u32, Option<V>)>,
    free: Vec<u32>,
    _kind: PhantomData<fn() -> K>,
}

impl<K, V> Default for Slots<K, V> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            free: Vec::new(),
            _kind: PhantomData,
        }
    }
}

impl<K, V> Slots<K, V> {
    /// Stores `value`, reusing a free slot if any.
    pub fn insert(&mut self, value: V) -> Handle<K> {
        if let Some(index) = self.free.pop() {
            let e = &mut self.entries[index as usize];
            e.1 = Some(value);
            Handle::new(index, e.0)
        } else {
            self.entries.push((0, Some(value)));
            Handle::new(self.entries.len() as u32 - 1, 0)
        }
    }

    /// The value, if the handle is still live.
    pub fn get(&self, h: Handle<K>) -> Option<&V> {
        match self.entries.get(h.index as usize) {
            Some((generation, Some(v))) if *generation == h.generation => Some(v),
            _ => None,
        }
    }

    /// The value for changing, if the handle is still live.
    pub fn get_mut(&mut self, h: Handle<K>) -> Option<&mut V> {
        match self.entries.get_mut(h.index as usize) {
            Some((generation, Some(v))) if *generation == h.generation => Some(v),
            _ => None,
        }
    }

    /// Removes and returns the value; the handle (and copies of it) become stale.
    pub fn remove(&mut self, h: Handle<K>) -> Option<V> {
        let e = self.entries.get_mut(h.index as usize)?;
        if e.0 != h.generation || e.1.is_none() {
            return None;
        }
        e.0 = e.0.wrapping_add(1);
        self.free.push(h.index);
        e.1.take()
    }

    /// The live values.
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.iter().filter_map(|(_, v)| v.as_ref())
    }

    /// The live handles and their values.
    pub fn iter(&self) -> impl Iterator<Item = (Handle<K>, &V)> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(i, (g, v))| Some((Handle::new(i as u32, *g), v.as_ref()?)))
    }

    /// The live handles and their values, for changing.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Handle<K>, &mut V)> {
        self.entries
            .iter_mut()
            .enumerate()
            .filter_map(|(i, (g, v))| Some((Handle::new(i as u32, *g), v.as_mut()?)))
    }

    /// The live values, for changing.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.entries.iter_mut().filter_map(|(_, v)| v.as_mut())
    }

    /// Number of live values.
    pub fn len(&self) -> usize {
        self.entries.len() - self.free.len()
    }

    /// `true` if no value is stored.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_handles_rejected() {
        let mut s: Slots<(), &str> = Slots::default();
        let a = s.insert("a");
        let b = s.insert("b");
        assert_eq!(s.get(a), Some(&"a"));
        assert_eq!(s.remove(a), Some("a"));
        assert_eq!(s.get(a), None);
        assert_eq!(s.remove(a), None);
        let c = s.insert("c");
        assert_eq!(c.index(), a.index(), "slot reused");
        assert_ne!(c, a);
        assert_eq!(s.get(a), None);
        assert_eq!(s.get(c), Some(&"c"));
        assert_eq!(s.get(b), Some(&"b"));
        assert_eq!(s.len(), 2);
    }
}
