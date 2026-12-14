//! A sensor's tracks: one row per observer, one [`Track`] per target, and per row the set
//! of targets whose track is not idle (part of [`super`]).
//!
//! An idle track (not held, no progress, no estimate, not in view) stays idle when its
//! target is out of reach: the detection passes visit only the targets the broad phase
//! (`crate::broad`) finds in reach plus the row's non-idle tracks, and so do exactly what
//! a pass over every target does. Every write outside the passes goes through
//! [`TrackTable::track_mut`], which marks the track as not idle (always safe: the next pass
//! clears the mark if it is).

use opensh_save::{DocSection, Persist, SaveError};

use super::Track;
use crate::broad::IdSet;

impl Track {
    /// True when a pass that does not see the target leaves the track unchanged.
    pub(super) fn idle(&self) -> bool {
        !self.held && self.progress.to_bits() == 0 && self.eta.is_none() && !self.in_view
    }
}

/// Rows of tracks with their sets of non-idle targets.
#[derive(Clone, Default)]
pub struct TrackTable {
    rows: Vec<Vec<Track>>,
    /// Per row, the targets whose track may not be idle (a superset).
    busy: Vec<IdSet>,
}

impl std::fmt::Debug for TrackTable {
    /// The tracks only: the non-idle sets are derived (a restored table rebuilds them).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.rows.fmt(f)
    }
}

impl From<Vec<Vec<Track>>> for TrackTable {
    fn from(rows: Vec<Vec<Track>>) -> Self {
        let mut t = Self {
            rows,
            busy: Vec::new(),
        };
        t.rebuild();
        t
    }
}

impl TrackTable {
    /// Recomputes every row's non-idle set from the tracks.
    fn rebuild(&mut self) {
        self.busy.clear();
        self.busy.extend(self.rows.iter().map(|row| {
            let mut s = IdSet::default();
            s.reset(row.len());
            for (t, track) in row.iter().enumerate() {
                if !track.idle() {
                    s.insert(t);
                }
            }
            s
        }));
    }

    /// Adds an empty row (a new observer).
    pub(super) fn push_row(&mut self) {
        self.rows.push(Vec::new());
        self.busy.push(IdSet::default());
    }

    /// The row of `observer`.
    pub(super) fn row(&self, observer: usize) -> Option<&[Track]> {
        self.rows.get(observer).map(Vec::as_slice)
    }

    /// The track of (`observer`, `target`).
    pub(super) fn get(&self, observer: usize, target: usize) -> Option<&Track> {
        self.rows.get(observer)?.get(target)
    }

    /// Grows `observer`'s row to `n` targets (new tracks are idle).
    pub(super) fn ensure(&mut self, observer: usize, n: usize) {
        let row = &mut self.rows[observer];
        if row.len() < n {
            row.resize(n, Track::default());
        }
    }

    /// The track of (`observer`, `target`) for writing, the row grown to hold it; marked not
    /// idle.
    pub(super) fn track_mut(&mut self, observer: usize, target: usize) -> &mut Track {
        self.ensure(observer, target + 1);
        self.busy[observer].insert(target);
        &mut self.rows[observer][target]
    }

    /// Every row and its non-idle set, for detection passes (as [`TrackTable::pass`]).
    pub(super) fn rows_mut(&mut self) -> (&mut [Vec<Track>], &mut [IdSet]) {
        (&mut self.rows, &mut self.busy)
    }

    /// `observer`'s row and its non-idle set, for a detection pass: the pass visits the
    /// targets in the set (and those in reach), and updates the set with
    /// [`Track::idle`] after each visit.
    pub(super) fn pass(&mut self, observer: usize) -> (&mut [Track], &mut IdSet) {
        (&mut self.rows[observer], &mut self.busy[observer])
    }
}

impl Persist for TrackTable {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.rows.save(s, key);
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.rows.load(s, key)?;
        self.rebuild();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_mark_tracks_busy_and_rebuild_finds_them() {
        let mut table = TrackTable::default();
        table.push_row();
        table.push_row();
        table.ensure(1, 5);
        table.track_mut(1, 3).progress = 0.5;
        assert_eq!(table.pass(1).1.iter().collect::<Vec<_>>(), vec![3]);
        let rows = table.rows.clone();
        let rebuilt = TrackTable::from(rows);
        assert_eq!(rebuilt.busy[1].iter().collect::<Vec<_>>(), vec![3]);
        assert!(rebuilt.busy[0].iter().next().is_none());
        assert!(Track::default().idle());
    }
}
