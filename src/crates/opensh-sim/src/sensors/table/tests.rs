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
