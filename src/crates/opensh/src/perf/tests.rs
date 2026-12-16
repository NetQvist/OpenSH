use super::*;

#[test]
fn ring_keeps_the_newest() {
    let mut r = Ring::new(3);
    assert!(r.is_empty());
    for i in 1..=5 {
        r.push(i);
    }
    assert_eq!(r.len(), 3);
    assert_eq!(r.newest().collect::<Vec<_>>(), [5, 4, 3]);
    let mut r = Ring::new(4);
    r.push(1);
    r.push(2);
    assert_eq!(r.newest().collect::<Vec<_>>(), [2, 1]);
}

#[test]
fn summary_mean_p95_max() {
    let s = summarize((1..=100).map(|i| i as f32));
    assert_eq!(s.count, 100);
    assert_eq!(s.mean, 50.5);
    assert_eq!(s.p95, 95.0);
    assert_eq!(s.max, 100.0);
    let one = summarize([7.0]);
    assert_eq!((one.mean, one.p95, one.max), (7.0, 7.0, 7.0));
    assert_eq!(summarize(std::iter::empty()), Summary::default());
    // Not-a-number samples are ignored.
    assert_eq!(summarize([f32::NAN, 2.0]).count, 1);
}

/// Bounds from the test's own clock readings around the scopes, not fixed budgets: holds
/// however long the sleeps overrun on a loaded machine.
#[test]
fn scopes_are_exclusive_and_off_costs_nothing() {
    // `scope_when`: the global switch is shared with the other tests.
    let nap = Duration::from_millis(4);
    let t0 = Instant::now();
    lap_reset(t0);
    let outer_start = Instant::now();
    let inner;
    {
        let _a = scope_when(true, Stage::World);
        std::thread::sleep(nap);
        let inner_start = Instant::now();
        {
            let _b = scope_when(true, Stage::Land);
            std::thread::sleep(nap);
        }
        inner = inner_start.elapsed();
        std::thread::sleep(nap);
    }
    let outer = outer_start.elapsed();
    let (acc, _) = lap_take(Instant::now());
    let (world, land) = (acc[Stage::World.index()], acc[Stage::Land.index()]);
    assert!(
        land >= nap && land <= inner,
        "land {land:?}, inner {inner:?}"
    );
    assert!(world >= 2 * nap, "world {world:?}");
    // Exclusive: the outer stage is not charged for the nested one.
    assert!(
        world + land <= outer,
        "world {world:?} + land {land:?} > {outer:?}"
    );
    // Off: the guard records nothing.
    assert_eq!(scope_when(false, Stage::Sim).previous, None);
}

#[test]
fn panel_fits_and_header_matches_rows() {
    let mut p = Perf::new(false, None).expect("no log");
    for i in 0..50 {
        p.frames.push(Sample {
            at: f64::from(i) * 0.016,
            interval: if i == 40 { 40.0 } else { 16.0 },
            cpu: 5.0,
            ..Sample::default()
        });
    }
    let c = p.draw(1);
    assert_eq!(c.width(), COLUMNS * GLYPH + 8);
    // Small enough for a 4:3 screen 600 lines high.
    assert!(c.height() < 600, "{}", c.height());
    let c2 = p.draw(2);
    assert_eq!(c2.width(), 2 * c.width());
    let s = summarize(p.recent(WINDOW_S).map(|s| s.interval));
    assert_eq!(s.max, 40.0);
    // The header's columns: 3 + stages + 3 + GPU passes + 1 + 16 + submit + 13 (finish,
    // draws, allocations, wgpu's work) + allocations per stage.
    let cols = csv_header().split(',').count();
    assert_eq!(
        cols,
        3 + STAGES + 3 + GPU_PASSES.len() + 1 + 16 + 1 + 13 + STAGES
    );
}

#[test]
fn counts_and_scale() {
    assert_eq!(count(512), "512");
    assert_eq!(count(45_000), "45k");
    assert_eq!(count(12_300_000), "12.3M");
    assert_eq!(scale_for(720), 1);
    assert_eq!(scale_for(1080), 1);
    assert_eq!(scale_for(2160), 2);
}
