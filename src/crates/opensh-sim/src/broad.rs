//! The spatial broad phase of the pairwise queries (`documentation/simulation/performance.md`,
//! "Spatial broad phase"): which units lie near a point, which pairs lie near each other, without
//! testing every pair.
//!
//! [`SweepIndex`] holds points of the horizontal plane sorted along x, rebuilt every tick
//! into the same buffers (a `scratch` member of each system that queries it). A query
//! returns a **superset** of the points within its radius (a small margin covers rounding);
//! the caller keeps its own exact test, so a system using the index finds exactly what a
//! test of every pair finds. Results never depend on the index's order: callers gather
//! ids into an [`IdSet`] (iterated in id order) or sort the pairs found, so contacts,
//! events and random draws come in the same order as from the loops over every pair.
//!
//! Points that are not finite (a body gone NaN) are returned by every query: a test of
//! every pair would still have looked at them.

/// Relative margin on a query radius (rounding of the callers' own bounds).
const MARGIN_REL: f64 = 1.0e-9;
/// Absolute margin on a query radius (m).
const MARGIN_ABS: f64 = 1.0e-6;

/// Points of the horizontal plane (x, z) sorted along x, with their ids.
#[derive(Debug, Default, Clone)]
pub(crate) struct SweepIndex {
    /// (x, z, id), sorted by x.
    sorted: Vec<(f64, f64, u32)>,
    /// Ids of the points with a non-finite coordinate (returned by every query).
    odd: Vec<u32>,
}

impl SweepIndex {
    /// Replaces the points with `points` (id, x, z), keeping the buffers.
    pub(crate) fn rebuild(&mut self, points: impl IntoIterator<Item = (u32, f64, f64)>) {
        self.sorted.clear();
        self.odd.clear();
        for (id, x, z) in points {
            if x.is_finite() && z.is_finite() {
                self.sorted.push((x, z, id));
            } else {
                self.odd.push(id);
            }
        }
        self.sorted
            .sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    }

    /// Number of points.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.sorted.len() + self.odd.len()
    }

    /// Calls `f` with the id of every point within `radius` (m, horizontal) of (x, z), and
    /// perhaps a few more (never fewer); in no particular order. A radius that is infinite
    /// or NaN, or a centre that is not finite, returns every point; a negative radius none
    /// but the odd points.
    pub(crate) fn query(&self, x: f64, z: f64, radius: f64, mut f: impl FnMut(u32)) {
        for &id in &self.odd {
            f(id);
        }
        if !(radius.is_finite() && x.is_finite() && z.is_finite()) {
            if radius.is_nan() || radius > 0.0 || !(x.is_finite() && z.is_finite()) {
                for &(_, _, id) in &self.sorted {
                    f(id);
                }
            }
            return;
        }
        if radius < 0.0 {
            return;
        }
        let r = radius * (1.0 + MARGIN_REL) + MARGIN_ABS;
        let r2 = r * r;
        let start = self.sorted.partition_point(|p| p.0 < x - r);
        for &(px, pz, id) in &self.sorted[start..] {
            if px > x + r {
                break;
            }
            let (dx, dz) = (px - x, pz - z);
            if dz.abs() <= r && dx * dx + dz * dz <= r2 {
                f(id);
            }
        }
    }

    /// Appends to `out` every pair (a, b), a < b, of points within `reach` (m) of each
    /// other, and perhaps a few more (never fewer); then sorts `out`. Pairs with an odd point
    /// are all included.
    pub(crate) fn pairs(&self, reach: f64, out: &mut Vec<(u32, u32)>) {
        let ordered = |a: u32, b: u32| if a < b { (a, b) } else { (b, a) };
        for (k, &a) in self.odd.iter().enumerate() {
            for &b in &self.odd[k + 1..] {
                out.push(ordered(a, b));
            }
            for &(_, _, b) in &self.sorted {
                out.push(ordered(a, b));
            }
        }
        if reach.is_nan() || reach == f64::INFINITY {
            for (k, &(_, _, a)) in self.sorted.iter().enumerate() {
                for &(_, _, b) in &self.sorted[k + 1..] {
                    out.push(ordered(a, b));
                }
            }
        } else if reach >= 0.0 {
            let r = reach * (1.0 + MARGIN_REL) + MARGIN_ABS;
            let r2 = r * r;
            for (k, &(ax, az, a)) in self.sorted.iter().enumerate() {
                for &(bx, bz, b) in &self.sorted[k + 1..] {
                    if bx - ax > r {
                        break;
                    }
                    let dz = bz - az;
                    if dz.abs() <= r && (bx - ax) * (bx - ax) + dz * dz <= r2 {
                        out.push(ordered(a, b));
                    }
                }
            }
        }
        out.sort_unstable();
    }
}

/// A set of ids below a capacity, iterated in increasing order (one bit per id).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct IdSet {
    words: Vec<u64>,
}

impl IdSet {
    /// Empties the set and makes room for ids below `n`.
    pub(crate) fn reset(&mut self, n: usize) {
        self.words.clear();
        self.words.resize(n.div_ceil(64), 0);
    }

    /// Adds `id` (grows the set if needed).
    pub(crate) fn insert(&mut self, id: usize) {
        let w = id / 64;
        if w >= self.words.len() {
            self.words.resize(w + 1, 0);
        }
        self.words[w] |= 1 << (id % 64);
    }

    /// Sets `id` present or absent.
    pub(crate) fn set(&mut self, id: usize, present: bool) {
        if present {
            self.insert(id);
        } else if let Some(w) = self.words.get_mut(id / 64) {
            *w &= !(1 << (id % 64));
        }
    }

    /// True if `id` is in the set.
    #[cfg(test)]
    pub(crate) fn contains(&self, id: usize) -> bool {
        self.words
            .get(id / 64)
            .is_some_and(|w| w & (1 << (id % 64)) != 0)
    }

    /// Keeps the ids for which `keep` returns true (called once per id, in increasing
    /// order).
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(usize) -> bool) {
        for (k, word) in self.words.iter_mut().enumerate() {
            let mut bits = *word;
            while bits != 0 {
                let b = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                if !keep(k * 64 + b) {
                    *word &= !(1 << b);
                }
            }
        }
    }

    /// True if the set holds no id.
    pub(crate) fn is_empty(&self) -> bool {
        self.words.iter().all(|&w| w == 0)
    }

    /// Adds every id of `other`.
    pub(crate) fn union_with(&mut self, other: &IdSet) {
        if other.words.len() > self.words.len() {
            self.words.resize(other.words.len(), 0);
        }
        for (w, o) in self.words.iter_mut().zip(&other.words) {
            *w |= o;
        }
    }

    /// The ids in increasing order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.words.iter().enumerate().flat_map(|(k, &w)| {
            let mut bits = w;
            std::iter::from_fn(move || {
                (bits != 0).then(|| {
                    let b = bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    k * 64 + b
                })
            })
        })
    }
}

/// Values for a few ids out of many, in increasing id order: a row of a per-observer table
/// (one value per target) that holds only the targets it has something for. A dense row
/// is as wide as every unit there ever was (ids are never reused), so a table of dense
/// rows grows with the units in play times the units ever streamed in; a sparse row grows
/// with the targets the observer has met.
///
/// Lookups are binary searches; a pass visiting ids in increasing order walks the row
/// once with a cursor ([`SparseRow::seek`] and [`SparseRow::insert_at`], or
/// [`SparseRow::step`] for a step written as a closure), inserting in place.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SparseRow<T> {
    ids: Vec<u32>,
    values: Vec<T>,
}

impl<T> Default for SparseRow<T> {
    fn default() -> Self {
        Self {
            ids: Vec::new(),
            values: Vec::new(),
        }
    }
}

impl<T> SparseRow<T> {
    /// Number of ids held.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.ids.len()
    }

    /// True if the row holds no id.
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// One past the largest id held (0 when empty).
    pub(crate) fn end(&self) -> usize {
        self.ids.last().map_or(0, |&i| i as usize + 1)
    }

    /// Where `id` is (`Ok`) or would go (`Err`).
    fn find(&self, id: usize) -> Result<usize, usize> {
        match u32::try_from(id) {
            Ok(id) => self.ids.binary_search(&id),
            Err(_) => Err(self.ids.len()),
        }
    }

    /// The value of `id`.
    pub(crate) fn get(&self, id: usize) -> Option<&T> {
        self.find(id).ok().map(|k| &self.values[k])
    }

    /// The value of `id` for writing.
    pub(crate) fn get_mut(&mut self, id: usize) -> Option<&mut T> {
        self.find(id).ok().map(|k| &mut self.values[k])
    }

    /// The value of `id` for writing, inserted from `make` if absent.
    pub(crate) fn entry(&mut self, id: usize, make: impl FnOnce() -> T) -> &mut T {
        let k = match self.find(id) {
            Ok(k) => k,
            Err(k) => {
                self.ids.insert(k, id as u32);
                self.values.insert(k, make());
                k
            }
        };
        &mut self.values[k]
    }

    /// Inserts or replaces the value of `id`.
    pub(crate) fn insert(&mut self, id: usize, value: T) {
        match self.find(id) {
            Ok(k) => self.values[k] = value,
            Err(k) => {
                self.ids.insert(k, id as u32);
                self.values.insert(k, value);
            }
        }
    }

    /// The ids and values in increasing id order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (usize, &T)> + '_ {
        self.ids.iter().map(|&i| i as usize).zip(self.values.iter())
    }

    /// Keeps the ids for which `keep` returns true (called once per id held, in
    /// increasing order); gives the room back when the row ends up empty.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(usize, &T) -> bool) {
        let mut k = 0;
        for i in 0..self.ids.len() {
            if keep(self.ids[i] as usize, &self.values[i]) {
                self.ids.swap(k, i);
                self.values.swap(k, i);
                k += 1;
            }
        }
        self.ids.truncate(k);
        self.values.truncate(k);
        if k == 0 {
            *self = Self::default();
        }
    }

    /// Moves `cursor` (a pass's position, starting at 0, ids increasing from one call to
    /// the next) to where `id` is or would go, and gives its value if the row has one.
    pub(crate) fn seek(&mut self, cursor: &mut usize, id: usize) -> Option<&mut T> {
        // A linear walk: a pass visits most of the ids a row holds, so the walk over the
        // whole pass costs about the row's length (cheaper than a search per visit).
        let mut k = *cursor;
        while self.ids.get(k).is_some_and(|&i| (i as usize) < id) {
            k += 1;
        }
        let k = k.min(self.ids.len());
        *cursor = k;
        if self.ids.get(k).is_some_and(|&i| i as usize == id) {
            Some(&mut self.values[k])
        } else {
            None
        }
    }

    /// Inserts `value` for `id` where [`SparseRow::seek`] left `cursor` for it (the row
    /// had none).
    pub(crate) fn insert_at(&mut self, cursor: usize, id: usize, value: T) {
        debug_assert!(cursor == 0 || (self.ids[cursor - 1] as usize) < id);
        debug_assert!(self.ids.get(cursor).is_none_or(|&i| i as usize > id));
        self.ids.insert(cursor, id as u32);
        self.values.insert(cursor, value);
    }

    /// One step of a pass that visits ids in increasing order: runs `f` on the value of
    /// `id`, or on a fresh `T::default()` when the row has none (kept only if `keep` says
    /// so afterwards); returns what `f` returns and the value as it now stands in the row
    /// (`None`: not held). `cursor` starts at 0 for the pass and must only be used with
    /// ids increasing from one step to the next.
    pub(crate) fn step<R>(
        &mut self,
        cursor: &mut usize,
        id: usize,
        keep: impl FnOnce(&T) -> bool,
        f: impl FnOnce(&mut T) -> R,
    ) -> (R, Option<&T>)
    where
        T: Default,
    {
        if let Some(value) = self.seek(cursor, id) {
            let r = f(value);
            return (r, Some(&self.values[*cursor]));
        }
        let mut value = T::default();
        let r = f(&mut value);
        if !keep(&value) {
            return (r, None);
        }
        self.insert_at(*cursor, id, value);
        (r, Some(&self.values[*cursor]))
    }
}

#[cfg(test)]
mod tests;
