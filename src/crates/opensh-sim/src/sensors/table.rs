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
//! save writes as the row's `n`.

use std::collections::BTreeMap;

use glam::DVec3;
use serde::{Deserialize, Serialize};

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
    /// The last [`TrackTable::widen_all`]: its `n` and the rows there were (the widths only
    /// grow, so another call with both the same changes nothing). Not saved.
    widened: Option<(usize, usize)>,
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
            widened: None,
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

    /// Widens the rows of observers `0..n` to `n` targets ([`TrackTable::widen`]; every
    /// tick: only when `n` or the rows changed since the last call).
    pub(super) fn widen_all(&mut self, n: usize) {
        let now = Some((n, self.rows.len()));
        if self.widened == now {
            return;
        }
        for o in 0..n {
            self.widen(o, n);
        }
        self.widened = now;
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

/// A row as saved: its logical width (`n`) and the tracks that are not untouched, by
/// target; the rest load as [`Track::default`]. With a track per observer and target, a
/// patrol's three tables would be nearly all untouched tracks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedRow {
    n: usize,
    tracks: BTreeMap<usize, Track>,
}

impl opensh_save::Mirror for TrackTable {
    type Saved = Vec<SavedRow>;

    fn to_saved(&self) -> Vec<SavedRow> {
        self.rows
            .iter()
            .enumerate()
            .map(|(r, row)| SavedRow {
                n: self.widths[r].max(row.end()),
                tracks: row
                    .iter()
                    .filter(|(_, t)| !untouched(t))
                    .map(|(i, t)| (i, *t))
                    .collect(),
            })
            .collect()
    }

    fn load_saved(&mut self, saved: Vec<SavedRow>) -> Result<(), String> {
        self.rows.clear();
        self.widths.clear();
        self.widened = None;
        for r in saved {
            let mut row = TrackRow::default();
            for (i, t) in r.tracks {
                if i >= r.n {
                    return Err(format!("track {i} beyond the row's width {}", r.n));
                }
                if !untouched(&t) {
                    row.insert(i, t);
                }
            }
            self.widths.push(r.n);
            self.rows.push(row);
        }
        self.rebuild();
        Ok(())
    }

    fn blank() -> TrackTable {
        TrackTable::default()
    }
}

opensh_save::mirror_serde!(TrackTable);

#[cfg(test)]
mod tests;
