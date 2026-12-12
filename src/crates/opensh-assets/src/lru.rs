//! A cache capped by bytes, least recently used out first (`documentation/architecture.md`,
//! "Memory"). Values are usually `Arc`s, so an entry dropped from the cache lives on while
//! someone still holds it.

use std::collections::HashMap;
use std::hash::Hash;

/// A map holding at most `capacity` bytes of values (each value's size given on insert);
/// inserting past the cap drops the least recently used entries. A single value larger than
/// the cap is still kept until the next insert.
#[derive(Debug)]
pub struct ByteLru<K, V> {
    entries: HashMap<K, Entry<V>>,
    capacity: usize,
    bytes: usize,
    tick: u64,
}

#[derive(Debug)]
struct Entry<V> {
    value: V,
    bytes: usize,
    used: u64,
}

impl<K: Eq + Hash + Clone, V: Clone> ByteLru<K, V> {
    /// An empty cache of at most `capacity` bytes.
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: HashMap::new(),
            capacity,
            bytes: 0,
            tick: 0,
        }
    }

    /// The value under `key` (marked as used now).
    pub fn get(&mut self, key: &K) -> Option<V> {
        self.tick += 1;
        let tick = self.tick;
        self.entries.get_mut(key).map(|e| {
            e.used = tick;
            e.value.clone()
        })
    }

    /// True if `key` is cached (without marking it used).
    pub fn contains(&self, key: &K) -> bool {
        self.entries.contains_key(key)
    }

    /// Stores `value` of `bytes` under `key`, then drops the least recently used other
    /// entries until the total fits the cap.
    pub fn insert(&mut self, key: K, value: V, bytes: usize) {
        self.tick += 1;
        if let Some(old) = self.entries.insert(
            key.clone(),
            Entry {
                value,
                bytes,
                used: self.tick,
            },
        ) {
            self.bytes -= old.bytes;
        }
        self.bytes += bytes;
        self.trim_except(Some(&key));
    }

    /// Sets the cap (dropping entries now if the cache is over it).
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity;
        self.trim_except(None);
    }

    /// The cap in bytes.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Bytes held.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Values held.
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.values().map(|e| &e.value)
    }

    /// Drops everything.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }

    fn trim_except(&mut self, keep: Option<&K>) {
        if self.bytes <= self.capacity {
            return;
        }
        let mut order: Vec<(u64, K)> = self
            .entries
            .iter()
            .filter(|(k, _)| Some(*k) != keep)
            .map(|(k, e)| (e.used, k.clone()))
            .collect();
        order.sort_unstable_by_key(|(used, _)| *used);
        for (_, k) in order {
            if self.bytes <= self.capacity {
                break;
            }
            if let Some(e) = self.entries.remove(&k) {
                self.bytes -= e.bytes;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_least_recently_used_beyond_the_cap() {
        let mut c = ByteLru::new(100);
        c.insert("a", 1, 40);
        c.insert("b", 2, 40);
        assert_eq!(c.get(&"a"), Some(1));
        c.insert("c", 3, 40);
        assert!(c.contains(&"a"));
        assert!(!c.contains(&"b"));
        assert!(c.contains(&"c"));
        assert_eq!(c.bytes(), 80);
    }

    #[test]
    fn an_oversized_value_stays_until_the_next_insert() {
        let mut c = ByteLru::new(10);
        c.insert(1, (), 50);
        assert!(c.contains(&1));
        c.insert(2, (), 5);
        assert!(!c.contains(&1));
        assert_eq!(c.bytes(), 5);
    }

    #[test]
    fn replacing_a_key_counts_its_bytes_once() {
        let mut c = ByteLru::new(100);
        c.insert(1, 'x', 30);
        c.insert(1, 'y', 20);
        assert_eq!(c.bytes(), 20);
        assert_eq!(c.len(), 1);
        c.set_capacity(10);
        assert!(c.is_empty());
    }
}
