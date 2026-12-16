//! A sensor's tracks: one row per observer, one [`Track`] per target it has met, and per
//! row the set of targets whose track is not idle (part of [`super`]).
//!
//! An idle track (not held, no progress, no estimate, not in view) stays idle when its
//! target is out of reach: the detection passes visit only the targets the broad phase
//! (`crate::broad`) finds in reach plus the row's non-idle tracks, and so do exactly what
//! a pass over every target does. Every write outside the passes goes through
//! [`TrackTable::track_mut`], which marks the track as not idle (always safe: the next pass
//! clears the mark if it is).
//!
//! A row is sparse ([`SparseRow`]): it holds the tracks that are not untouched (every field
//! as [`Track::default`]), in target order. A pass over a target the row has no track for
//! steps a fresh default track and keeps it only if the step touched it (a target in reach
//! but not seen leaves a default track as it was), so a row holds the targets its observer
//! has seen or heard. Units are never removed from the state: dense rows as wide as every
//! unit a patrol ever streamed in grew the tables with the units in play times the units
//! ever streamed in (three tables of some 100 bytes a track). A target with no track reads
//! as [`Track::default`] ([`TrackTable::get`] gives `None`): not held, no estimate.
//!
//! Each row keeps its logical width too (the units there were at the last pass), which the
//! save writes as the row's `n`: the save text is that of the dense table it stands for.

use glam::DVec3;
use opensh_save::persist::{join, parse_key};
use opensh_save::{DocSection, Persist, SaveError};

use crate::Tick;

use super::Track;
use crate::broad::{IdSet, SparseRow};

impl Track {
    /// True when a pass that does not see the target leaves the track unchanged.
    pub(super) fn idle(&self) -> bool {
        !self.held && self.progress.to_bits() == 0 && self.eta.is_none() && !self.in_view
    }
}

/// One observer's tracks, by target.
pub(super) type TrackRow = SparseRow<Track>;

/// Rows of tracks with their sets of non-idle targets.
#[derive(Clone, Default)]
pub struct TrackTable {
    rows: Vec<TrackRow>,
    /// Per row, the targets whose track may not be idle (a superset).
    busy: Vec<IdSet>,
    /// Per row, its logical width (the save's `n`; beyond every target the row holds).
    widths: Vec<usize>,
}

impl std::fmt::Debug for TrackTable {
    /// The tracks only, each row's tracks that are not untouched with their targets: the
    /// non-idle sets are derived (a restored table rebuilds them) and an untouched track is
    /// the same as none.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(
                self.rows
                    .iter()
                    .map(|row| RowView(row.iter().filter(|(_, t)| !untouched(t)).collect())),
            )
            .finish()
    }
}

/// A row's tracks for [`TrackTable`]'s `Debug`.
struct RowView<'a>(Vec<(usize, &'a Track)>);

impl std::fmt::Debug for RowView<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map().entries(self.0.iter().copied()).finish()
    }
}

impl From<Vec<Vec<Track>>> for TrackTable {
    /// A table from dense rows (one track per target); untouched tracks are left out.
    fn from(dense: Vec<Vec<Track>>) -> Self {
        let widths = dense.iter().map(Vec::len).collect();
        let rows = dense
            .into_iter()
            .map(|row| {
                let mut sparse = TrackRow::default();
                for (t, track) in row.into_iter().enumerate() {
                    if !untouched(&track) {
                        sparse.insert(t, track);
                    }
                }
                sparse
            })
            .collect();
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
            s.reset(row.end());
            for (t, track) in row.iter() {
                if !track.idle() {
                    s.insert(t);
                }
            }
            s
        }));
    }

    /// Adds an empty row (a new observer).
    pub(super) fn push_row(&mut self) {
        self.rows.push(TrackRow::default());
        self.busy.push(IdSet::default());
        self.widths.push(0);
    }

    /// Frees the tracks of `observer`, a unit taken out of the scenario: nobody reads them
    /// again (the row keeps its logical width, so the save's shape does not change).
    pub(super) fn release_row(&mut self, observer: usize) {
        if let Some(row) = self.rows.get_mut(observer) {
            *row = TrackRow::default();
        }
        if let Some(busy) = self.busy.get_mut(observer) {
            *busy = IdSet::default();
        }
    }

    /// Drops every row's idle tracks of the targets `gone` names, units released for good
    /// (`SimState::release_unit`): no pass visits them again (a removed unit is never in
    /// reach, and a pass visits an idle track only in reach) and nothing reads a track
    /// that is not held, so they only took room. A track still fading is dropped by a
    /// later release once idle. The rows keep their logical widths.
    pub(super) fn forget(&mut self, gone: &impl Fn(usize) -> bool) {
        for (row, busy) in self.rows.iter_mut().zip(&mut self.busy) {
            row.retain(|t, track| {
                let drop = gone(t) && track.idle();
                if drop {
                    busy.set(t, false);
                }
                !drop
            });
        }
    }

    /// The targets whose track in `observer`'s row may not be idle (a superset of the
    /// held ones).
    pub(super) fn busy_of(&self, observer: usize) -> Option<&IdSet> {
        self.busy.get(observer)
    }

    /// The row of `observer`.
    pub(super) fn row(&self, observer: usize) -> Option<&TrackRow> {
        self.rows.get(observer)
    }

    /// The track of (`observer`, `target`).
    pub(super) fn get(&self, observer: usize, target: usize) -> Option<&Track> {
        self.rows.get(observer)?.get(target)
    }

    /// Widens `observer`'s row to `n` targets (its logical width: what it holds does not
    /// change).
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

    /// The track of (`observer`, `target`) for writing, added if the row has none; marked
    /// not idle.
    pub(super) fn track_mut(&mut self, observer: usize, target: usize) -> &mut Track {
        self.widen(observer, target + 1);
        self.busy[observer].insert(target);
        self.rows[observer].entry(target, Track::default)
    }

    /// Every row and its non-idle set, for detection passes (as [`TrackTable::pass`]).
    pub(super) fn rows_mut(&mut self) -> (&mut [TrackRow], &mut [IdSet]) {
        (&mut self.rows, &mut self.busy)
    }

    /// `observer`'s row and its non-idle set, for a detection pass: the pass visits the
    /// targets in the set (and those in reach) in target order with [`step`], and updates
    /// the set with [`Track::idle`] after each visit.
    pub(super) fn pass(&mut self, observer: usize) -> (&mut TrackRow, &mut IdSet) {
        (&mut self.rows[observer], &mut self.busy[observer])
    }
}

/// One visit of a detection pass to `target` in `row` (targets in increasing order, the
/// same `cursor` through the pass): `f` steps the track (a default one if the row has
/// none, kept only if the step touched it); then `busy` notes whether the track is idle.
/// Returns what `f` returns and the track as it now stands (`None`: none kept).
pub(super) fn step<'r, R>(
    row: &'r mut TrackRow,
    busy: &mut IdSet,
    cursor: &mut usize,
    target: usize,
    f: impl FnOnce(&mut Track) -> R,
) -> (R, Option<&'r Track>) {
    let (r, track) = row.step(cursor, target, |t| !untouched(t), f);
    busy.set(target, track.is_some_and(|t| !t.idle()));
    (r, track)
}

/// Keeps `fresh`, the track a pass's visit to `target` stepped where `row` had none, if the
/// visit touched it (the pass's `cursor` as [`SparseRow::seek`] left it).
pub(super) fn keep(row: &mut TrackRow, cursor: usize, target: usize, fresh: Track) {
    if !untouched(&fresh) {
        row.insert_at(cursor, target, fresh);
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

/// The table's text: `key.n` rows, each `key.<row>.n` tracks (its logical width) and only
/// the tracks that are not untouched (`key.<row>.<target>.…`); the rest load as
/// [`Track::default`]. With a track per observer and target, a patrol's three tables were
/// 330,000 lines (10 MB) of a 11 MB save, nearly all of them untouched. Saves with every
/// track (the full table) load the same.
impl Persist for TrackTable {
    fn save(&self, s: &mut DocSection, key: &str) {
        s.set(&join(key, "n"), self.rows.len());
        for (r, row) in self.rows.iter().enumerate() {
            let rk = join(key, &r.to_string());
            s.set(&join(&rk, "n"), self.widths[r].max(row.end()));
            for (i, t) in row.iter() {
                if !untouched(t) {
                    t.save(s, &join(&rk, &i.to_string()));
                }
            }
        }
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let n: usize = parse_key(s, &join(key, "n"))?;
        self.rows.clear();
        self.widths.clear();
        for r in 0..n {
            let rk = join(key, &r.to_string());
            let m: usize = parse_key(s, &join(&rk, "n"))?;
            self.widths.push(m);
            let mut row = TrackRow::default();
            for i in 0..m {
                let ik = join(&rk, &i.to_string());
                if s.get(&join(&ik, PRESENT)).is_some() {
                    let mut t = Track::default();
                    t.load(s, &ik)?;
                    if !untouched(&t) {
                        row.insert(i, t);
                    }
                }
            }
            self.rows.push(row);
        }
        self.rebuild();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table of `n` rows.
    fn rows(n: usize) -> TrackTable {
        let mut table = TrackTable::default();
        for _ in 0..n {
            table.push_row();
        }
        table
    }

    #[test]
    fn writes_mark_tracks_busy_and_rebuild_finds_them() {
        let mut table = rows(2);
        table.track_mut(1, 3).progress = 0.5;
        assert_eq!(table.pass(1).1.iter().collect::<Vec<_>>(), vec![3]);
        let dense = vec![Vec::new(), {
            let mut row = vec![Track::default(); 4];
            row[3].progress = 0.5;
            row
        }];
        let rebuilt = TrackTable::from(dense);
        assert_eq!(rebuilt.busy[1].iter().collect::<Vec<_>>(), vec![3]);
        assert!(rebuilt.busy[0].iter().next().is_none());
        assert_eq!(format!("{rebuilt:?}"), format!("{table:?}"));
        assert!(Track::default().idle());
    }

    #[test]
    fn a_pass_keeps_only_the_tracks_it_touches() {
        let mut table = rows(1);
        table.widen(0, 200);
        let (row, busy) = table.pass(0);
        let mut cursor = 0;
        for t in [5, 17, 150, 199] {
            let ((), track) = step(row, busy, &mut cursor, t, |track| {
                // A target in reach but not seen: the step leaves a default track as is.
                track.eta = None;
                track.progress = (track.progress - 0.1).max(0.0);
                if t == 17 || t == 150 {
                    track.in_view = true;
                    track.last_seen = Tick(9);
                }
            });
            assert_eq!(track.is_some(), t == 17 || t == 150);
        }
        assert_eq!(row.len(), 2);
        assert_eq!(busy.iter().collect::<Vec<_>>(), vec![17, 150]);
        // Later passes find the kept tracks and keep the order.
        let mut cursor = 0;
        for t in [3, 17, 100, 150] {
            step(row, busy, &mut cursor, t, |track| {
                if t == 100 {
                    track.held = true;
                } else {
                    track.in_view = false;
                }
            });
        }
        let held: Vec<usize> = row.iter().map(|(t, _)| t).collect();
        assert_eq!(held, vec![17, 100, 150]);
        assert_eq!(busy.iter().collect::<Vec<_>>(), vec![100]);
        assert!(table.get(0, 100).is_some_and(|t| t.held));
        assert!(table.get(0, 5).is_none());
        // The save gives the logical width.
        let mut doc = DocSection::new("t");
        table.save(&mut doc, "tracks");
        assert_eq!(parse_key::<usize>(&doc, "tracks.0.n").unwrap(), 200);
    }

    #[test]
    fn saves_only_touched_tracks_and_loads_full_tables_the_same() {
        let mut table = rows(3);
        table.widen(2, 4);
        table.track_mut(1, 2).progress = 0.25;
        table.track_mut(2, 0).lost_at = Some(Tick(7));
        // Not untouched: idle() tells -0.0 apart.
        table.track_mut(0, 1).progress = -0.0;
        let mut sparse = DocSection::new("t");
        table.save(&mut sparse, "tracks");
        // The same table as dense rows, every track saved.
        let dense: Vec<Vec<Track>> = (0..3)
            .map(|r| {
                (0..table.widths[r])
                    .map(|t| table.get(r, t).copied().unwrap_or_default())
                    .collect()
            })
            .collect();
        let mut full = DocSection::new("t");
        dense.save(&mut full, "tracks");
        assert!(
            sparse.len() < full.len(),
            "{} vs {}",
            sparse.len(),
            full.len()
        );
        for doc in [&sparse, &full] {
            let mut back = rows(1);
            back.track_mut(0, 5).held = true;
            back.load(doc, "tracks").unwrap();
            assert_eq!(format!("{back:?}"), format!("{table:?}"));
            assert_eq!(back.widths, table.widths);
            assert_eq!(
                back.get(0, 1).unwrap().progress.to_bits(),
                (-0.0f64).to_bits()
            );
            // The non-idle sets as a restore always rebuilds them.
            let rebuilt = TrackTable::from(dense.clone());
            for (a, b) in back.busy.iter().zip(&rebuilt.busy) {
                assert_eq!(a.iter().collect::<Vec<_>>(), b.iter().collect::<Vec<_>>());
            }
            // Saved again: the same text.
            let mut again = DocSection::new("t");
            back.save(&mut again, "tracks");
            assert!(again.entries().eq(sparse.entries()));
        }
    }

    #[test]
    fn a_released_row_is_freed_and_keeps_its_width() {
        let mut table = rows(3);
        table.widen(1, 64);
        table.track_mut(1, 40).held = true;
        table.release_row(1);
        assert!(table.pass(1).0.is_empty());
        assert!(table.pass(1).1.iter().next().is_none());
        assert_eq!(table.widths[1], 64);
        // A write after the release (a pass over a removed observer) adds it again.
        table.track_mut(1, 2).held = true;
        assert_eq!(table.rows[1].len(), 1);
        // Out of range: nothing happens.
        table.release_row(9);
    }

    #[test]
    fn forgetting_released_targets_drops_only_their_idle_tracks() {
        let mut table = rows(2);
        table.widen(0, 64);
        // Target 5: seen once and lost (idle, touched); 6: still held; 7: live, idle.
        for t in [5, 6, 7] {
            let track = table.track_mut(0, t);
            track.last_seen = Tick(3);
            track.held = t == 6;
        }
        let gone = |t: usize| t == 5 || t == 6;
        table.forget(&gone);
        let held: Vec<usize> = table.rows[0].iter().map(|(t, _)| t).collect();
        assert_eq!(held, vec![6, 7], "the held track waits until it fades");
        assert!(!table.busy[0].contains(5));
        assert_eq!(table.widths[0], 64, "the row keeps its width");
        // Faded: the next release drops it; a row left empty gives its room back.
        table.track_mut(0, 6).held = false;
        table.forget(&|t| t >= 5);
        assert!(table.rows[0].is_empty());
    }
}
