use super::*;

/// Clips a source rectangle to the texture and shrinks the destination by the same
/// proportions (a crop running off the image is cut, not stretched). A negative source
/// width or height mirrors the image (crops like `u, v, -1.0, 1.0` reuse one corner piece
/// for the opposite corner); the result keeps the sign. A mirrored span lying wholly
/// before the texture's start wraps round to its far edge (the weapons page's bow-facing
/// torpedo pictures crop `0, v, -1, h`: the whole row, mirrored), and a span starting at
/// the far edge to the start.
pub(super) fn clip_source(src: Rect, dst: Rect, tw: f32, th: f32) -> Option<(Rect, Rect)> {
    fn axis(s0: f32, sw: f32, limit: f32) -> Option<(f32, f32, f32, f32)> {
        if sw == 0.0 {
            return None;
        }
        let s0 = if sw < 0.0 && s0 <= 0.0 && s0 + sw < 0.0 {
            s0 + limit
        } else if sw > 0.0 && (s0 - limit).abs() < 0.5 {
            // A span starting right at the far edge wraps round to the start (the weapons
            // page's empty-place outline crops `0, 1, -1, h` of its picture: the top rows).
            0.0
        } else {
            s0
        };
        let (lo, hi) = if sw > 0.0 {
            (s0, s0 + sw)
        } else {
            (s0 + sw, s0)
        };
        // A span past an edge by less than a texel is the crop's rounding (the stock
        // binoculars' quarter pieces crop `0.00195313, 0, 1, 1` of a 256-texel picture):
        // it reads the edge texels and keeps its whole destination. Cut, the piece fell
        // short of its mirrored twin and left a seam between them.
        let (lo, hi) = (
            if (-1.0..0.0).contains(&lo) { 0.0 } else { lo },
            if hi > limit && hi < limit + 1.0 {
                limit
            } else {
                hi
            },
        );
        let (s0, sw) = if sw > 0.0 {
            (lo, hi - lo)
        } else {
            (hi, lo - hi)
        };
        let (c0, c1) = (lo.max(0.0), hi.min(limit));
        if c1 <= c0 {
            return None;
        }
        let f0 = (c0 - s0) / sw;
        let f1 = (c1 - s0) / sw;
        let (fmin, fmax) = (f0.min(f1), f0.max(f1));
        // New signed start/size and the destination fractions.
        Some((s0 + fmin * sw, (fmax - fmin) * sw, fmin, fmax))
    }
    let (sx, sw, fx0, fx1) = axis(src.x, src.w, tw)?;
    let (sy, sh, fy0, fy1) = axis(src.y, src.h, th)?;
    Some((
        Rect::new(sx, sy, sw, sh),
        Rect::new(
            dst.x + fx0 * dst.w,
            dst.y + fy0 * dst.h,
            (fx1 - fx0) * dst.w,
            (fy1 - fy0) * dst.h,
        ),
    ))
}

/// A picture's destination with its edges on whole screen pixels, as the original's
/// pictures lay at its native resolution: pieces that meet on the canvas (the stock
/// binoculars' quarters, sliced frames) then meet on screen at any scale. With
/// fractional edges each covered part of the shared pixel and the two partial
/// coverages let the background show through a 1-px seam. Kept as it is when it would
/// round to nothing.
pub(super) fn snap_to_pixels(dst: Rect) -> Rect {
    let (x0, y0) = (dst.x.round(), dst.y.round());
    let (x1, y1) = ((dst.x + dst.w).round(), (dst.y + dst.h).round());
    if x1 > x0 && y1 > y0 {
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    } else {
        dst
    }
}

/// Splits a 1:1 source that starts inside the texture and runs off its right or bottom
/// edge into pieces that continue at the opposite edge (texture wrap), with the matching
/// destination pieces. Sources inside the texture come back unchanged.
pub(super) fn wrap_pieces(src: Rect, dst: Rect, tw: f32, th: f32) -> Vec<(Rect, Rect)> {
    fn axis(s0: f32, sw: f32, limit: f32) -> Vec<(f32, f32, f32, f32)> {
        // (source start, source length, destination fraction start, fraction length)
        if sw <= 0.0 || s0 < 0.0 || s0 >= limit || s0 + sw <= limit + 0.5 || sw > limit {
            return vec![(s0, sw, 0.0, 1.0)];
        }
        let first = limit - s0;
        vec![
            (s0, first, 0.0, first / sw),
            (0.0, sw - first, first / sw, (sw - first) / sw),
        ]
    }
    let mut out = Vec::new();
    for (sx, sw, fx, fw) in axis(src.x, src.w, tw) {
        for (sy, sh, fy, fh) in axis(src.y, src.h, th) {
            out.push((
                Rect::new(sx, sy, sw, sh),
                Rect::new(
                    dst.x + fx * dst.w,
                    dst.y + fy * dst.h,
                    fw * dst.w,
                    fh * dst.h,
                ),
            ));
        }
    }
    out
}
