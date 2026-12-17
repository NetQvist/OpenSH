//! Drawing with a rectangle's field on the CPU: the mirror of the GPU's (`ui2d.wgsl`,
//! `shaped`), so the CPU raster and the GPU layer draw fields alike.

use super::{FIELD_RANGE, FIELD_SCALE, TexelRect, sample, sample_layers};

/// A premultiplied linear RGBA sample.
type Px = [f32; 4];

/// One rectangle's field ([`super::ShapeField::find`]).
#[derive(Debug, Clone, Copy)]
pub struct FieldView<'a> {
    /// The source rectangle.
    pub rect: TexelRect,
    pub(super) rgb: &'a [[u8; 3]],
    pub(super) layers: &'a [[u8; 2]],
}

impl FieldView<'_> {
    fn field_xy(&self, u: f32, v: f32) -> (usize, usize, f32, f32) {
        let s = FIELD_SCALE as f32;
        (
            (self.rect.w * FIELD_SCALE) as usize,
            (self.rect.h * FIELD_SCALE) as usize,
            (u - self.rect.x as f32) * s,
            (v - self.rect.y as f32) * s,
        )
    }

    /// Signed distance (source texels, positive inside) from the outline at the level-0
    /// texel coordinates (`u`, `v`) of the texture.
    pub fn distance(&self, u: f32, v: f32) -> f32 {
        let (fw, fh, x, y) = self.field_xy(u, v);
        sample(self.rgb, fw, fh, x, y).clamp(-FIELD_RANGE, FIELD_RANGE)
    }

    /// Soft art: the inner and outer layer (alpha 0–1) at (`u`, `v`).
    pub fn layers(&self, u: f32, v: f32) -> Option<[f32; 2]> {
        if self.layers.is_empty() {
            return None;
        }
        let (fw, fh, x, y) = self.field_xy(u, v);
        Some(sample_layers(self.layers, fw, fh, x, y))
    }

    /// A magnified sample `s` (premultiplied, linear) with its coverage from the field: the
    /// distance in screen pixels (`footprint`: texels per pixel) through a one-pixel ramp.
    /// Crisp art takes its colour from `s` where it has coverage, else from the straight
    /// texels; soft art is its inner layer inside the outline and its outer layer outside,
    /// each coloured from the texels on its own side. `texel(x, y)` is level 0's straight
    /// linear colour and alpha, clamped to the quad's source window.
    pub fn shade(
        &self,
        s: Px,
        u: f32,
        v: f32,
        footprint: f32,
        texel: impl Fn(i64, i64) -> Px,
    ) -> Px {
        let core = (self.distance(u, v) / footprint + 0.5).clamp(0.0, 1.0);
        let filtered = [s[0], s[1], s[2]].map(|c| c / s[3].max(1e-4));
        let taps = Taps::new(u, v, &texel);
        let straight = taps.colour(|_| 1.0, [0.0; 3]);
        let Some([inner, outer]) = self.layers(u, v) else {
            let k = (s[3] * 4.0).clamp(0.0, 1.0);
            let col: [f32; 3] =
                std::array::from_fn(|c| straight[c] + (filtered[c] - straight[c]) * k);
            return [col[0] * core, col[1] * core, col[2] * core, core];
        };
        let side = |on_inner: bool, fallback: [f32; 3]| {
            if taps.all(|a| (a > 0.5) == on_inner) && s[3] > 1e-4 {
                return filtered;
            }
            let weight = |a: f32| match ((a > 0.5) == on_inner, on_inner) {
                (false, _) => 0.0,
                (true, true) => 1.0,
                (true, false) => a,
            };
            taps.colour(weight, fallback)
        };
        let ci = side(true, straight);
        let co = side(false, ci);
        let (pin, pout) = (inner * core, outer * (1.0 - core));
        [
            ci[0] * pin + co[0] * pout,
            ci[1] * pin + co[1] * pout,
            ci[2] * pin + co[2] * pout,
            pin + pout,
        ]
    }
}

/// The 2×2 level-0 texels around a point with their bilinear weights.
struct Taps {
    texels: [Px; 4],
    weights: [f32; 4],
}

impl Taps {
    fn new(u: f32, v: f32, texel: &impl Fn(i64, i64) -> Px) -> Taps {
        let (fu, fv) = (u - 0.5, v - 0.5);
        let (bx, by) = (fu.floor(), fv.floor());
        let (tx, ty) = (fu - bx, fv - by);
        let (x, y) = (bx as i64, by as i64);
        Taps {
            texels: [
                texel(x, y),
                texel(x + 1, y),
                texel(x, y + 1),
                texel(x + 1, y + 1),
            ],
            weights: [
                (1.0 - tx) * (1.0 - ty),
                tx * (1.0 - ty),
                (1.0 - tx) * ty,
                tx * ty,
            ],
        }
    }

    fn all(&self, f: impl Fn(f32) -> bool) -> bool {
        self.texels.iter().all(|t| f(t[3]))
    }

    /// The colour of the taps weighted by their bilinear weight times `weight(alpha)`;
    /// `fallback` if all weigh nothing.
    fn colour(&self, weight: impl Fn(f32) -> f32, fallback: [f32; 3]) -> [f32; 3] {
        let (mut acc, mut sum) = ([0.0f32; 3], 0.0f32);
        for (t, w) in self.texels.iter().zip(self.weights) {
            let k = w * weight(t[3]);
            for c in 0..3 {
                acc[c] += t[c] * k;
            }
            sum += k;
        }
        if sum <= 1e-5 {
            return fallback;
        }
        acc.map(|c| c / sum)
    }
}
