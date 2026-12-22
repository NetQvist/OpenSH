use super::*;
use crate::hud::TargetMark;

/// Half the mark's width in layout pixels; it is twice this long (*reference*).
const HALF: f32 = 5.0;

/// The mark's colours by the gyro angle (degrees, up to and without; *reference*): the
/// smaller the turn, the better the shot.
const COLOURS: [(f32, [u8; 4]); 4] = [
    (5.0, [0x44, 0xaa, 0x00, 0xee]),
    (45.0, [0xcc, 0xcc, 0x00, 0xee]),
    (135.0, [0xcc, 0x88, 0x00, 0xee]),
    (f32::INFINITY, [0xaa, 0x22, 0x00, 0xee]),
];

/// The colour of a mark at this gyro angle (degrees, 0–180).
fn colour(gyro: f32) -> [u8; 4] {
    COLOURS
        .iter()
        .find(|(limit, _)| gyro < *limit)
        .map_or(COLOURS[3].1, |c| c.1)
}

/// Draws the locked target's mark: a filled triangle whose tip stands on the view's
/// horizontal centre line at the target, pointing up or down to it; at the view's edge,
/// pointing outwards, when the target lies beside the view. `scale`: screen pixels to a
/// layout pixel.
pub(super) fn draw(mark: TargetMark, area: &ViewArea, scale: f32, out: &mut Vec<DrawCmd>) {
    let half_width = if area.circular {
        area.field.min(area.rect.w / 2.0)
    } else {
        area.rect.w / 2.0
    };
    let (cx, cy) = (
        area.rect.x + area.rect.w / 2.0,
        area.rect.y + area.rect.h / 2.0,
    );
    let color = colour(mark.gyro);
    let rows = (2.0 * HALF * scale).round().max(4.0) as i32;
    let x = mark.x * area.field;
    let beside = x.abs() > half_width || !x.is_finite();
    let mut fill = |x: f32, y: f32, w: f32, h: f32| {
        out.push(DrawCmd::Fill {
            dst: Rect::new(x, y, w, h),
            color,
        });
    };
    for row in 0..rows {
        // The mark `row` pixels behind its tip.
        let (along, half) = (row as f32, (row as f32 + 0.5) * 0.5);
        if beside {
            let tip = cx + half_width.copysign(x);
            let left = if x > 0.0 {
                tip - along - 1.0
            } else {
                tip + along
            };
            fill(left, cy - half, 1.0, 2.0 * half);
        } else {
            let top = if mark.above {
                cy + along
            } else {
                cy - along - 1.0
            };
            fill(cx + x - half, top, 2.0 * half, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(mark: TargetMark) -> (Rect, [u8; 4]) {
        let area = ViewArea {
            rect: Rect::new(100.0, 50.0, 400.0, 400.0),
            circular: true,
            field: 200.0,
        };
        let mut out = Vec::new();
        draw(mark, &area, 1.0, &mut out);
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut ink = [0; 4];
        for c in &out {
            let DrawCmd::Fill { dst, color } = c else {
                panic!("{c:?}");
            };
            (x0, y0) = (x0.min(dst.x), y0.min(dst.y));
            (x1, y1) = (x1.max(dst.right()), y1.max(dst.bottom()));
            ink = *color;
        }
        (Rect::new(x0, y0, x1 - x0, y1 - y0), ink)
    }

    #[test]
    fn the_mark_stands_at_the_target_or_at_the_views_edge() {
        let mark = TargetMark {
            x: 0.5,
            above: true,
            gyro: 3.0,
        };
        // Tip on the centre line at the target, the body under it.
        let (r, ink) = bounds(mark);
        assert_eq!((r.y, r.h), (250.0, 10.0));
        assert!((r.x + r.w / 2.0 - 400.0).abs() < 0.01, "{r:?}");
        assert_eq!(ink, [0x44, 0xaa, 0x00, 0xee]);
        let (r, _) = bounds(TargetMark {
            above: false,
            ..mark
        });
        assert_eq!((r.y, r.h), (240.0, 10.0));
        // Beside the view: at that edge.
        let (r, _) = bounds(TargetMark { x: 1.4, ..mark });
        assert_eq!(r.right(), 500.0);
        let (r, _) = bounds(TargetMark { x: -3.0, ..mark });
        assert_eq!(r.x, 100.0);
    }

    #[test]
    fn the_mark_is_coloured_by_the_gyro_angle() {
        let inks = [0.0, 5.0, 44.9, 45.0, 134.0, 135.0, 180.0].map(colour);
        assert_eq!(inks[1], inks[2]);
        assert_eq!(inks[3], inks[4]);
        assert_eq!(inks[5], inks[6]);
        assert!(inks[0] != inks[1] && inks[2] != inks[3] && inks[4] != inks[5]);
    }
}
