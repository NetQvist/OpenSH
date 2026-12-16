use super::*;

#[test]
fn sparse_rows_insert_look_up_and_iterate_in_id_order() {
    let mut row = SparseRow::<u8>::default();
    assert!(row.is_empty());
    assert_eq!(row.end(), 0);
    row.insert(40, 4);
    row.insert(3, 1);
    row.insert(17, 2);
    row.insert(17, 3);
    *row.entry(9, || 0) += 7;
    *row.entry(40, || 0) += 1;
    assert_eq!(
        row.iter().collect::<Vec<_>>(),
        vec![(3, &1), (9, &7), (17, &3), (40, &5)]
    );
    assert_eq!(row.len(), 4);
    assert_eq!(row.end(), 41);
    assert_eq!(row.get(9), Some(&7));
    assert_eq!(row.get(10), None);
    assert_eq!(row.get(usize::MAX), None);
    *row.get_mut(3).unwrap() = 8;
    assert_eq!(row.get(3), Some(&8));
    assert!(row.get_mut(4).is_none());
    row.retain(|id, &v| id != 9 && v != 3);
    assert_eq!(row.iter().collect::<Vec<_>>(), vec![(3, &8), (40, &5)]);
    row.retain(|_, _| false);
    assert!(row.is_empty() && row.end() == 0);
}

#[test]
fn a_sparse_rows_cursor_finds_and_inserts_in_order() {
    let mut row = SparseRow::<u8>::default();
    row.insert(4, 40);
    row.insert(9, 90);
    let mut cursor = 0;
    assert!(row.seek(&mut cursor, 1).is_none());
    row.insert_at(cursor, 1, 10);
    assert_eq!(row.seek(&mut cursor, 4).copied(), Some(40));
    assert!(row.seek(&mut cursor, 7).is_none());
    row.insert_at(cursor, 7, 70);
    *row.seek(&mut cursor, 9).unwrap() += 1;
    assert!(row.seek(&mut cursor, 12).is_none());
    row.insert_at(cursor, 12, 120);
    assert_eq!(
        row.iter().map(|(i, &v)| (i, v)).collect::<Vec<_>>(),
        vec![(1, 10), (4, 40), (7, 70), (9, 91), (12, 120)]
    );
}

#[test]
fn a_sparse_rows_steps_keep_only_what_is_kept() {
    let mut row = SparseRow::<u8>::default();
    row.insert(10, 1);
    row.insert(30, 3);
    let mut cursor = 0;
    let mut seen = Vec::new();
    for id in [2, 10, 20, 25, 30, 40] {
        let (r, now) = row.step(
            &mut cursor,
            id,
            |v| *v != 0,
            |v| {
                let was = *v;
                // Ids 20 and 40 get a value; 2 and 25 stay at the default.
                if id == 20 || id == 40 {
                    *v = id as u8;
                } else if was != 0 {
                    *v += 1;
                }
                was
            },
        );
        seen.push((r, now.copied()));
    }
    assert_eq!(
        seen,
        vec![
            (0, None),
            (1, Some(2)),
            (0, Some(20)),
            (0, None),
            (3, Some(4)),
            (0, Some(40))
        ]
    );
    assert_eq!(
        row.iter().map(|(i, &v)| (i, v)).collect::<Vec<_>>(),
        vec![(10, 2), (20, 20), (30, 4), (40, 40)]
    );
}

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
