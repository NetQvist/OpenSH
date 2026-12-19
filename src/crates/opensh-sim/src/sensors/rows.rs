//! Per-unit buffers the sensors refill every tick for the units in play only (part of
//! [`super`]): a patrol keeps a row for every unit it ever streamed in, so a fill that
//! wrote every row (`scratch::fill_live`) cost the removed rows too. [`Rows`] resets only
//! the rows its last fill wrote.

use crate::state::UnitId;

/// One value per unit row: the fill's own value for the rows it was given, a fixed `rest`
/// for every other row (the same as `scratch::fill_live` leaves), read as a slice.
#[derive(Debug)]
pub(crate) struct Rows<T> {
    values: Vec<T>,
    /// The rows written since the last fill (any other row holds `rest`), in the order
    /// written.
    written: Vec<u32>,
}

impl<T> Default for Rows<T> {
    fn default() -> Self {
        Self {
            values: Vec::new(),
            written: Vec::new(),
        }
    }
}

impl<T: Clone> Rows<T> {
    /// Makes `n` rows: `f(id)` for the rows `ids` gives, `rest` for the others. Only the
    /// rows the last fill wrote are set back to `rest`, so `rest` must be the same value at
    /// every fill of a buffer.
    pub(crate) fn fill(
        &mut self,
        n: usize,
        rest: T,
        ids: impl IntoIterator<Item = UnitId>,
        mut f: impl FnMut(UnitId) -> T,
    ) {
        for &i in &self.written {
            if let Some(v) = self.values.get_mut(i as usize) {
                *v = rest.clone();
            }
        }
        self.written.clear();
        self.values.truncate(n);
        self.values.resize(n, rest);
        for id in ids {
            self.values[id.index()] = f(id);
            self.written.push(id.0);
        }
    }

    /// Sets row `i` after a fill.
    pub(crate) fn set(&mut self, i: usize, value: T) {
        self.values[i] = value;
        self.written.push(i as u32);
    }

    /// The rows written since the last fill, in the order written (every row not listed
    /// holds the fill's `rest`).
    pub(crate) fn written(&self) -> &[u32] {
        &self.written
    }
}

impl<T> std::ops::Deref for Rows<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.values
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fill matches one that writes every row, whatever the fills before it.
    #[test]
    fn a_fill_matches_a_fresh_one() {
        let mut rows = Rows::default();
        let fills: [(usize, &[u32]); 5] = [
            (5, &[0, 2, 4]),
            (7, &[1, 6]),
            (7, &[]),
            (4, &[3]),
            (9, &[0, 8]),
        ];
        for (n, ids) in fills {
            let f = |id: UnitId| id.0 as i64 * 10 + 1;
            rows.fill(n, -1, ids.iter().map(|&i| UnitId(i)), f);
            let mut fresh = vec![-1; n];
            for &i in ids {
                fresh[i as usize] = f(UnitId(i));
            }
            assert_eq!(&rows[..], &fresh[..]);
        }
        rows.set(2, 5);
        rows.fill(9, -1, [UnitId(1)], |_| 3);
        assert_eq!(&rows[..], &[-1, 3, -1, -1, -1, -1, -1, -1, -1]);
    }
}
