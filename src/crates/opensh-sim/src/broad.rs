//! The spatial broad phase of the pairwise queries (`documentation/simulation/core.md`,
//! "Performance"): which units lie near a point, which pairs lie near each other, without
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic generator for the tests.
    fn points(n: u32, seed: u64) -> Vec<(u32, f64, f64)> {
        let mut s = seed;
        let mut next = || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((s >> 11) as f64 / (1u64 << 53) as f64) * 20_000.0 - 10_000.0
        };
        (0..n).map(|id| (id, next(), next())).collect()
    }

    #[test]
    fn query_finds_every_point_in_range_in_id_order() {
        let pts = points(400, 7);
        let mut index = SweepIndex::default();
        index.rebuild(pts.iter().copied());
        let mut set = IdSet::default();
        for &(_, x, z) in pts.iter().take(40) {
            for r in [0.0, 150.0, 1000.0, 4000.0, 30_000.0] {
                set.reset(pts.len());
                index.query(x, z, r, |id| set.insert(id as usize));
                let want: Vec<usize> = pts
                    .iter()
                    .filter(|p| (p.1 - x).powi(2) + (p.2 - z).powi(2) <= r * r)
                    .map(|p| p.0 as usize)
                    .collect();
                let got: Vec<usize> = set.iter().collect();
                assert_eq!(got, want, "r {r}");
            }
        }
        set.reset(pts.len());
        index.query(0.0, 0.0, f64::INFINITY, |id| set.insert(id as usize));
        assert_eq!(set.iter().count(), pts.len());
    }

    #[test]
    fn pairs_match_every_pair_and_odd_points_are_always_found() {
        let mut pts = points(300, 11);
        pts[17].1 = f64::NAN;
        let mut index = SweepIndex::default();
        index.rebuild(pts.iter().copied());
        assert_eq!(index.len(), 300);
        let reach = 900.0;
        let mut got = Vec::new();
        index.pairs(reach, &mut got);
        let mut want = Vec::new();
        for i in 0..pts.len() {
            for j in i + 1..pts.len() {
                let d2 = (pts[i].1 - pts[j].1).powi(2) + (pts[i].2 - pts[j].2).powi(2);
                if d2.is_nan() || d2 <= reach * reach {
                    want.push((i as u32, j as u32));
                }
            }
        }
        assert_eq!(got, want);
        let mut seen = Vec::new();
        index.query(1.0e9, 1.0e9, 1.0, |id| seen.push(id));
        assert_eq!(seen, vec![17]);
    }

    #[test]
    fn id_set_iterates_in_order_and_unions() {
        let mut a = IdSet::default();
        a.reset(10);
        for id in [130, 3, 64, 63] {
            a.insert(id);
        }
        let mut b = IdSet::default();
        b.reset(200);
        b.insert(5);
        b.insert(199);
        a.union_with(&b);
        a.set(64, false);
        assert!(a.contains(130) && !a.contains(64));
        assert_eq!(a.iter().collect::<Vec<_>>(), vec![3, 5, 63, 130, 199]);
        let mut seen = Vec::new();
        a.retain(|id| {
            seen.push(id);
            id != 63
        });
        assert_eq!(seen, vec![3, 5, 63, 130, 199]);
        assert_eq!(a.iter().collect::<Vec<_>>(), vec![3, 5, 130, 199]);
    }
}
