//! A sensor's tracks: one row per observer, one [`Track`] per target, and per row the set
//! of targets whose track is not idle (part of [`super`]).
//!
//! An idle track (not held, no progress, no estimate, not in view) stays idle when its
//! target is out of reach: the detection passes visit only the targets the broad phase
//! (`crate::broad`) finds in reach plus the row's non-idle tracks, and so do exactly what
//! a pass over every target does. Every write outside the passes goes through
//! [`TrackTable::track_mut`], which marks the track as not idle (always safe: the next pass
//! clears the mark if it is).

use glam::DVec3;
use opensh_save::persist::{join, parse_key};
use opensh_save::{DocSection, Persist, SaveError};

use crate::Tick;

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

/// True when every field of `t` has the bits of [`Track::default`] (so `-0.0` progress,
/// which [`Track::idle`] tells apart, is not).
fn untouched(t: &Track) -> bool {
    let zero = |v: DVec3| v.to_array().iter().all(|c| c.to_bits() == 0);
    t.progress.to_bits() == 0
        && !t.held
        && t.last_seen == Tick::default()
        && zero(t.last_position)
        && zero(t.last_velocity)
        && t.lost_at.is_none()
        && !t.in_view
        && t.eta.is_none()
}

/// The field whose key tells a saved track from an untouched one left out.
const PRESENT: &str = "progress";

/// The table's text: `key.n` rows, each `key.<row>.n` tracks and only the tracks that are
/// not untouched (`key.<row>.<target>.…`); the rest load as [`Track::default`]. With a
/// track per observer and target, a patrol's three tables were 330,000 lines (10 MB) of a
/// 11 MB save, nearly all of them untouched. Saves with every track (the full table) load
/// the same.
impl Persist for TrackTable {
    fn save(&self, s: &mut DocSection, key: &str) {
        s.set(&join(key, "n"), self.rows.len());
        for (r, row) in self.rows.iter().enumerate() {
            let rk = join(key, &r.to_string());
            s.set(&join(&rk, "n"), row.len());
            for (i, t) in row.iter().enumerate() {
                if !untouched(t) {
                    t.save(s, &join(&rk, &i.to_string()));
                }
            }
        }
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let n: usize = parse_key(s, &join(key, "n"))?;
        self.rows.truncate(n);
        self.rows.resize_with(n, Vec::new);
        for (r, row) in self.rows.iter_mut().enumerate() {
            let rk = join(key, &r.to_string());
            let m: usize = parse_key(s, &join(&rk, "n"))?;
            row.clear();
            row.resize(m, Track::default());
            for (i, t) in row.iter_mut().enumerate() {
                let ik = join(&rk, &i.to_string());
                if s.get(&join(&ik, PRESENT)).is_some() {
                    t.load(s, &ik)?;
                }
            }
        }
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

    #[test]
    fn saves_only_touched_tracks_and_loads_full_tables_the_same() {
        let mut table = TrackTable::default();
        for _ in 0..3 {
            table.push_row();
        }
        table.ensure(2, 4);
        table.track_mut(1, 2).progress = 0.25;
        table.track_mut(2, 0).lost_at = Some(Tick(7));
        // Not untouched: idle() tells -0.0 apart.
        table.track_mut(0, 1).progress = -0.0;
        let mut sparse = DocSection::new("t");
        table.save(&mut sparse, "tracks");
        let mut full = DocSection::new("t");
        table.rows.save(&mut full, "tracks");
        assert!(
            sparse.len() < full.len(),
            "{} vs {}",
            sparse.len(),
            full.len()
        );
        for doc in [&sparse, &full] {
            let mut back = TrackTable::default();
            back.push_row();
            back.ensure(0, 9);
            back.track_mut(0, 5).held = true;
            back.load(doc, "tracks").unwrap();
            assert_eq!(format!("{back:?}"), format!("{table:?}"));
            assert_eq!(back.rows[0][1].progress.to_bits(), (-0.0f64).to_bits());
            // The non-idle sets as a restore always rebuilds them.
            let rebuilt = TrackTable::from(table.rows.clone());
            for (a, b) in back.busy.iter().zip(&rebuilt.busy) {
                assert_eq!(a.iter().collect::<Vec<_>>(), b.iter().collect::<Vec<_>>());
            }
        }
    }
}
