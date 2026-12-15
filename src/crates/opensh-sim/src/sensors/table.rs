//! A sensor's tracks: one row per observer, one [`Track`] per target, and per row the set
//! of targets whose track is not idle (part of [`super`]).
//!
//! An idle track (not held, no progress, no estimate, not in view) stays idle when its
//! target is out of reach: the detection passes visit only the targets the broad phase
//! (`crate::broad`) finds in reach plus the row's non-idle tracks, and so do exactly what
//! a pass over every target does. Every write outside the passes goes through
//! [`TrackTable::track_mut`], which marks the track as not idle (always safe: the next pass
//! clears the mark if it is).
//!
//! A row is as wide as the units there were at the last pass (its logical width, which the
//! save gives), but holds tracks only as far as they were written: a row is grown to the
//! full width only for an observer that looks or listens ([`TrackTable::reaching`]). Units
//! are never removed from the state, so with full rows the tables grew with the square of
//! every unit a patrol ever streamed in (three tables of some 100 bytes a track); the rows
//! of the dead, the removed and those out of play (most of them) stay short. A track past a
//! row's end is an untouched one ([`TrackTable::get`] gives `None`, which every reader takes
//! as [`Track::default`]: not held, no estimate).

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
    /// Per row, its logical width (the save's `n`; at least the row's length).
    widths: Vec<usize>,
}

impl std::fmt::Debug for TrackTable {
    /// The tracks only, each row up to its last touched track: the non-idle sets are
    /// derived (a restored table rebuilds them) and untouched tracks at a row's end are
    /// the same as none.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.rows.iter().map(|row| {
                let end = row.iter().rposition(|t| !untouched(t)).map_or(0, |i| i + 1);
                &row[..end]
            }))
            .finish()
    }
}

impl From<Vec<Vec<Track>>> for TrackTable {
    fn from(rows: Vec<Vec<Track>>) -> Self {
        let widths = rows.iter().map(Vec::len).collect();
        let mut t = Self {
            rows,
            busy: Vec::new(),
            widths,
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
        self.widths.push(0);
    }

    /// Frees the tracks of `observer`, a unit taken out of the scenario: nobody reads them
    /// again (the row keeps its logical width, so the save's shape does not change).
    pub(super) fn release_row(&mut self, observer: usize) {
        if let Some(row) = self.rows.get_mut(observer) {
            *row = Vec::new();
        }
        if let Some(busy) = self.busy.get_mut(observer) {
            *busy = IdSet::default();
        }
    }

    /// The row of `observer`.
    pub(super) fn row(&self, observer: usize) -> Option<&[Track]> {
        self.rows.get(observer).map(Vec::as_slice)
    }

    /// The track of (`observer`, `target`).
    pub(super) fn get(&self, observer: usize, target: usize) -> Option<&Track> {
        self.rows.get(observer)?.get(target)
    }

    /// Widens `observer`'s row to `n` targets without growing what it holds (the tracks
    /// past its end are untouched).
    pub(super) fn widen(&mut self, observer: usize, n: usize) {
        let w = &mut self.widths[observer];
        *w = (*w).max(n);
    }

    /// Every target some row's track is not idle for, into `out` (ids below `n`).
    pub(super) fn busy_targets(&self, n: usize, out: &mut IdSet) {
        out.reset(n);
        for busy in &self.busy {
            out.union_with(busy);
        }
    }

    /// Grows `observer`'s row to hold `n` targets (new tracks are idle).
    pub(super) fn ensure(&mut self, observer: usize, n: usize) {
        self.widen(observer, n);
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
    /// [`Track::idle`] after each visit. A pass that may visit targets beyond the non-idle
    /// ones (`reaching`: a set with a reach, or every pair) gets the row grown to `n`.
    pub(super) fn pass(
        &mut self,
        observer: usize,
        n: usize,
        reaching: bool,
    ) -> (&mut [Track], &mut IdSet) {
        if reaching {
            self.ensure(observer, n);
        }
        (&mut self.rows[observer], &mut self.busy[observer])
    }

    /// Grows a row of [`TrackTable::rows_mut`] to `n` targets for an observer that looks.
    pub(super) fn reaching(row: &mut Vec<Track>, n: usize) {
        if row.len() < n {
            row.resize(n, Track::default());
        }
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
            s.set(&join(&rk, "n"), self.widths[r].max(row.len()));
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
        self.widths.clear();
        for (r, row) in self.rows.iter_mut().enumerate() {
            let rk = join(key, &r.to_string());
            let m: usize = parse_key(s, &join(&rk, "n"))?;
            self.widths.push(m);
            row.clear();
            row.resize(m, Track::default());
            let mut held = 0;
            for (i, t) in row.iter_mut().enumerate() {
                let ik = join(&rk, &i.to_string());
                if s.get(&join(&ik, PRESENT)).is_some() {
                    t.load(s, &ik)?;
                    held = i + 1;
                }
            }
            // Only as far as the saved tracks (the rest are untouched).
            row.truncate(held);
            row.shrink_to_fit();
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
        assert_eq!(
            table.pass(1, 0, false).1.iter().collect::<Vec<_>>(),
            vec![3]
        );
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

    #[test]
    fn a_released_row_is_freed_and_keeps_its_width() {
        let mut table = TrackTable::default();
        for _ in 0..3 {
            table.push_row();
        }
        table.ensure(1, 64);
        table.track_mut(1, 40).held = true;
        table.release_row(1);
        assert_eq!(table.pass(1, 0, false).0.len(), 0);
        assert!(table.pass(1, 0, false).1.iter().next().is_none());
        assert_eq!(table.widths[1], 64);
        assert_eq!(table.rows[1].capacity(), 0);
        // A write after the release (a pass over a removed observer) grows it again.
        table.track_mut(1, 2).held = true;
        assert_eq!(table.rows[1].len(), 3);
        // Out of range: nothing happens.
        table.release_row(9);
    }

    #[test]
    fn rows_of_observers_that_do_not_look_stay_short_and_save_their_width() {
        let mut table = TrackTable::default();
        for _ in 0..3 {
            table.push_row();
        }
        for o in 0..3 {
            table.widen(o, 3);
        }
        table.pass(1, 3, true).0[2].progress = 0.5;
        assert_eq!(table.pass(0, 3, false).0.len(), 0);
        assert!(table.get(0, 2).is_none());
        let mut short = DocSection::new("t");
        table.save(&mut short, "tracks");
        let mut grown = table.clone();
        grown.ensure(0, 3);
        grown.ensure(2, 3);
        let mut full = DocSection::new("t");
        grown.save(&mut full, "tracks");
        assert!(short.entries().eq(full.entries()));
        assert_eq!(format!("{table:?}"), format!("{grown:?}"));
    }
}
