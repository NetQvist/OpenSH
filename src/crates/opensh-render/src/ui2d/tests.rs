use super::*;
use crate::handle::Slots;

#[test]
fn layout_sizes() {
    assert_eq!(std::mem::size_of::<QuadRaw>(), 96);
    assert_eq!(std::mem::size_of::<EdgeParams>(), 32);
}

#[test]
fn batches_by_texture_and_skips_degenerate() {
    let mut slots: Slots<UiTextureKind, ()> = Slots::default();
    let a = slots.insert(());
    let b = slots.insert(());
    let dead = slots.insert(());
    slots.remove(dead);
    let img = |texture, x: f32| UiCommand::Image {
        texture,
        src: UiRect::new(0.0, 0.0, 4.0, 4.0),
        dst: UiRect::new(x, 0.0, 4.0, 4.0),
        tint: [255; 4],
        clip: None,
    };
    let fill = UiCommand::Fill {
        dst: UiRect::new(0.0, 0.0, 2.0, 2.0),
        color: [255, 255, 255, 128],
    };
    let cmds = [
        fill,
        img(a, 0.0),
        img(a, 4.0),
        fill,
        img(dead, 0.0),
        img(b, 0.0),
        img(b, 100.0), // off screen
        UiCommand::ExtendEdges {
            content: UiRect::new(4.0, 0.0, 8.0, 16.0),
        },
        img(a, 0.0),
    ];
    let p = pack(
        &UiFrame {
            width: 16,
            height: 16,
            commands: &cmds,
        },
        |h| slots.get(h).map(|_| false),
    );
    assert_eq!(p.quads.len(), 6);
    assert_eq!(
        p.steps,
        vec![
            Step::Draw {
                texture: Some(a),
                instances: 0..4
            },
            Step::Draw {
                texture: Some(b),
                instances: 4..5
            },
            Step::Edges { index: 0 },
            Step::Draw {
                texture: Some(a),
                instances: 5..6
            },
        ]
    );
    assert_eq!(p.edges[0].content, [4, 0, 12, 16]);
    assert_eq!(p.edges[0].size, [16, 16, 2, EDGE_BAND]);
    // Fill colour premultiplied in linear light: white at half alpha.
    assert!((p.quads[0].color[0] - 128.0 / 255.0).abs() < 1e-6);
}

#[test]
fn clip_shrinks_the_area_only() {
    let mut slots: Slots<UiTextureKind, ()> = Slots::default();
    let a = slots.insert(());
    let cmds = [UiCommand::Image {
        texture: a,
        src: UiRect::new(0.0, 0.0, 8.0, 8.0),
        dst: UiRect::new(-2.0, 1.0, 8.0, 8.0),
        tint: [255; 4],
        clip: Some(UiRect::new(0.0, 0.0, 4.0, 100.0)),
    }];
    let p = pack(
        &UiFrame {
            width: 16,
            height: 16,
            commands: &cmds,
        },
        |_| Some(false),
    );
    assert_eq!(p.quads[0].area, [0.0, 1.0, 4.0, 9.0]);
    assert_eq!(p.quads[0].dst, [-2.0, 1.0, 8.0, 8.0]);
}

fn close(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4
}

/// Clockwise on screen (y down): up turns to the right; the inverse turn undoes it.
#[test]
fn pivot_math() {
    let (s, c) = 90f32.to_radians().sin_cos();
    let pivot = [10.0, 20.0];
    assert!(close(rotate_point([10.0, 15.0], pivot, s, c), [15.0, 20.0]));
    assert!(close(rotate_point([15.0, 20.0], pivot, s, c), [10.0, 25.0]));
    assert!(close(rotate_point(pivot, pivot, s, c), pivot));
    let (s, c) = 33f32.to_radians().sin_cos();
    let p = rotate_point([3.0, -7.0], pivot, s, c);
    assert!(close(rotate_point(p, pivot, -s, c), [3.0, -7.0]));
    // A 40 x 10 bar about its centre: a quarter turn stands it up; 45 degrees gives
    // the square of side (40 + 10) / sqrt 2.
    let bar = UiRect::new(0.0, 0.0, 40.0, 10.0);
    let b = rotated_bounds(bar, [20.0, 5.0], 90.0);
    assert!((b.x - 15.0).abs() < 1e-4 && (b.y + 15.0).abs() < 1e-4);
    assert!((b.w - 10.0).abs() < 1e-4 && (b.h - 40.0).abs() < 1e-4);
    let b = rotated_bounds(bar, [20.0, 5.0], 45.0);
    let side = 50.0 / 2f32.sqrt();
    assert!((b.w - side).abs() < 1e-3 && (b.h - side).abs() < 1e-3);
    // About a corner pivot the bounds swing round it.
    let b = rotated_bounds(bar, [0.0, 0.0], 90.0);
    assert!((b.x + 10.0).abs() < 1e-4 && b.y.abs() < 1e-4);
}

#[test]
fn rotated_quads_cover_their_turned_bounds() {
    let mut slots: Slots<UiTextureKind, ()> = Slots::default();
    let a = slots.insert(());
    let rot = |degrees, clip| UiCommand::Rotated {
        texture: a,
        src: UiRect::new(0.0, 0.0, 8.0, 2.0),
        dst: UiRect::new(4.0, 7.0, 8.0, 2.0),
        pivot: [8.0, 8.0],
        degrees,
        tint: [255; 4],
        clip,
    };
    let cmds = [
        rot(90.0, None),
        rot(90.0, Some(UiRect::new(0.0, 0.0, 16.0, 6.0))),
        rot(10.0, Some(UiRect::new(0.0, 12.0, 16.0, 4.0))),
    ];
    let p = pack(
        &UiFrame {
            width: 16,
            height: 16,
            commands: &cmds,
        },
        |_| Some(false),
    );
    assert_eq!(p.quads.len(), 2, "the third is clipped away");
    let q = &p.quads[0];
    assert_eq!(q.mode, 2);
    assert!(
        q.area
            .iter()
            .zip([7.0, 4.0, 9.0, 12.0])
            .all(|(a, b)| (a - b).abs() < 1e-4)
    );
    assert!((q.rot[0]).abs() < 1e-6 && (q.rot[1] - 1.0).abs() < 1e-6);
    assert_eq!(&q.rot[2..], &[8.0, 8.0]);
    assert_eq!(
        q.dst,
        [4.0, 7.0, 8.0, 2.0],
        "the quad keeps its unturned frame"
    );
    assert!((p.quads[1].area[3] - 6.0).abs() < 1e-4);
}
