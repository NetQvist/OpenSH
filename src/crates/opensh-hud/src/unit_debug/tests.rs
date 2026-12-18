use glam::{DVec3, Vec3};
use opensh_sim::asw::stand_in_escort_class;
use opensh_sim::{Body, Side, SimState, UnitKind};

use super::*;

/// Five escorts in a row 120 m apart, 600 m ahead of a camera 40 m up looking at them.
fn scene() -> (Snapshot, DebugView, Projector) {
    let mut st = SimState::new(3);
    let class = st.add_class(stand_in_escort_class());
    for k in 0..5 {
        st.spawn(
            format!("Escort {k}"),
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body {
                position: DVec3::new(-240.0 + 120.0 * f64::from(k), 0.0, -600.0),
                ..Body::default()
            },
        );
    }
    let snap = Snapshot::capture(&st);
    let view = DebugView::capture(&st);
    let camera = Camera::look_at(
        Vec3::new(0.0, 40.0, 0.0),
        Vec3::new(0.0, 0.0, -600.0),
        0.9,
        0.5,
        50_000.0,
    );
    (
        snap,
        view,
        Projector::new(&camera, DVec3::ZERO, (1600, 900)),
    )
}

#[test]
fn labels_stand_above_their_units_on_screen() {
    let (snap, view, proj) = scene();
    let input = UnitInput {
        snap: &snap,
        view: &view,
        position_of: &|_| None,
        from: DVec3::new(0.0, 40.0, 0.0),
        range: 20_000.0,
    };
    for detail in [Detail::Compact, Detail::Detailed] {
        let units = label_units(&input, detail);
        assert_eq!(units.len(), 5);
        // Nearest first.
        assert!(units.windows(2).all(|w| w[0].range <= w[1].range));
        let placed = layout(&units, &proj, 1);
        assert_eq!(placed.len(), 5);
        for p in &placed {
            let u = &units[p.index];
            let unit = snap.unit(u.id).unwrap();
            // The unit's own point (its waterline) lies below the label's anchor ...
            let base = proj.project(unit.position).unwrap();
            assert!(p.point.1 < base.1, "anchor above the hull");
            // ... and the label lies above the anchor.
            let (x, y, w, h) = p.rect;
            assert!(y + h <= p.point.1 as i32, "{:?} over {:?}", p.rect, p.point);
            assert!(x <= p.point.0 as i32 && p.point.0 as i32 <= x + w);
            assert!(w > 0 && h > 0);
        }
        // Labels drawn in full do not cover each other.
        let full: Vec<_> = placed.iter().filter(|p| p.alpha == 1.0).collect();
        for (i, a) in full.iter().enumerate() {
            for b in &full[i + 1..] {
                assert!(!overlaps(a.rect, b.rect), "{:?} {:?}", a.rect, b.rect);
            }
        }
        let mut c = OverlayCanvas::new(1600, 900);
        draw_labels(&mut c, &units, &placed, &proj, 1);
        assert!(c.image().pixels.chunks_exact(4).any(|p| p[3] > 0));
    }
}

#[test]
fn the_range_and_the_eye_choose_the_units() {
    let (snap, view, proj) = scene();
    let input = UnitInput {
        snap: &snap,
        view: &view,
        position_of: &|_| None,
        from: DVec3::ZERO,
        range: 610.0,
    };
    // Only the middle escort is within 610 m.
    let units = label_units(&input, Detail::Compact);
    assert_eq!(units.len(), 1);
    assert_eq!(units[0].lines[0], format!("Escort 2 #{}", units[0].id.0));
    // A unit behind the eye has no label.
    let behind = LabelUnit {
        anchor: DVec3::new(0.0, 10.0, 500.0),
        ..units[0].clone()
    };
    assert!(layout(&[behind], &proj, 1).is_empty());
    // The list: a header and one line per unit.
    let list = list_lines(
        &UnitInput {
            range: 1e6,
            ..input
        },
        3,
    );
    assert_eq!(list.len(), 1 + 3 + 1);
    assert!(list[4].0.contains("2 more"));
}
