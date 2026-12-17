//! Soft layers of a rectangle drawn with a field (`documentation/ui/pipeline.md`, "Shape
//! fields", "Soft art"): the data's art with shadows, fading tails, faint rims or
//! see-through parts is a hard outline (the field's) between two smooth layers of alpha,
//! the one inside it and the one outside. Both are measured from the bitmap: away from the
//! outline a texel's alpha is its own side's layer; on the outline its alpha is the two
//! layers mixed by the share of the texel inside the field's outline, so the texel's own
//! side follows from the other side's layer (spread in from the texels beside it). Drawn
//! magnified, the outline stays sharp and the layers keep the art's softness.

/// Least share of a texel on its own side for which its own side's layer is solved from
/// its alpha. *Our choice*: below it the texel says too little about that side.
const MIN_SHARE: f32 = 0.2;

/// The two layers of a rectangle, per texel (0–1, row-major).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Layers {
    /// Alpha inside the outline.
    pub inner: Vec<f32>,
    /// Alpha outside the outline.
    pub outer: Vec<f32>,
}

/// True if a texel has an 8-neighbour (the rectangle continuing as its edge texels) on the
/// other side of one half.
fn by_outline(alpha: &[f32], w: usize, h: usize, i: usize, j: usize) -> bool {
    let at = |i: i64, j: i64| {
        alpha[(j.clamp(0, h as i64 - 1) as usize) * w + i.clamp(0, w as i64 - 1) as usize]
    };
    let side = alpha[j * w + i] > 0.5;
    (-1..=1)
        .flat_map(|dj| (-1..=1).map(move |di| (di, dj)))
        .any(|(di, dj)| (at(i as i64 + di, j as i64 + dj) > 0.5) != side)
}

/// Spreads the known values of `v` into the unknown texels, front by front (each takes
/// the mean of its known 4-neighbours). Returns false (nothing changed) if none is known.
fn spread(v: &mut [f32], known: &mut [bool], w: usize, h: usize) -> bool {
    if !known.iter().any(|&k| k) {
        return false;
    }
    let near = |k: usize| {
        let (i, j) = (k % w, k / w);
        let mut n = [None; 4];
        if i > 0 {
            n[0] = Some(k - 1);
        }
        if i + 1 < w {
            n[1] = Some(k + 1);
        }
        if j > 0 {
            n[2] = Some(k - w);
        }
        if j + 1 < h {
            n[3] = Some(k + w);
        }
        n
    };
    let mut front: Vec<usize> = (0..w * h)
        .filter(|&k| !known[k] && near(k).iter().flatten().any(|&n| known[n]))
        .collect();
    let mut queued = vec![false; w * h];
    for &k in &front {
        queued[k] = true;
    }
    while !front.is_empty() {
        let values: Vec<f32> = front
            .iter()
            .map(|&k| {
                let (mut sum, mut n) = (0.0, 0.0);
                for &m in near(k).iter().flatten() {
                    if known[m] {
                        sum += v[m];
                        n += 1.0;
                    }
                }
                sum / n
            })
            .collect();
        for (&k, x) in front.iter().zip(values) {
            v[k] = x;
            known[k] = true;
        }
        let mut next = Vec::new();
        for &k in &front {
            for &m in near(k).iter().flatten() {
                if !known[m] && !queued[m] {
                    queued[m] = true;
                    next.push(m);
                }
            }
        }
        front = next;
    }
    true
}

/// The layers of a `w`×`h` rectangle of `alpha`, given each texel's share inside the
/// field's outline (`inside`, 0–1). A texel away from the outline is its side's layer; one
/// on it gives the layer of the side holding most of it (the other side's layer spread in
/// from beside it), so a stroke thinner than its outline goes to the outer layer. With
/// nothing to go by, the inner layer is opaque and the outer empty (crisp art).
pub(super) fn solve(alpha: &[f32], inside: &[f32], w: usize, h: usize) -> Layers {
    let n = w * h;
    let edge: Vec<bool> = (0..n)
        .map(|k| by_outline(alpha, w, h, k % w, k / w))
        .collect();
    // Which layer a texel gives: away from the outline its side's, on it the larger share's.
    let gives_inner = |k: usize| {
        if edge[k] {
            inside[k] >= 0.5
        } else {
            alpha[k] > 0.5
        }
    };
    // Outside first, from the texels away from the outline.
    let mut outer = vec![0.0; n];
    let seeds_out: Vec<bool> = (0..n).map(|k| alpha[k] <= 0.5 && !edge[k]).collect();
    for k in (0..n).filter(|&k| seeds_out[k]) {
        outer[k] = alpha[k];
    }
    if !spread(&mut outer, &mut seeds_out.clone(), w, h) {
        outer.iter_mut().for_each(|v| *v = 0.0);
    }
    let mut inner = vec![1.0; n];
    // Twice: each texel on the outline solved from the other side's layer.
    for _ in 0..2 {
        let mut known = vec![false; n];
        for k in (0..n).filter(|&k| gives_inner(k)) {
            let c = inside[k];
            if !edge[k] {
                inner[k] = alpha[k];
                known[k] = true;
            } else if c >= MIN_SHARE {
                inner[k] = ((alpha[k] - (1.0 - c) * outer[k]) / c).clamp(0.0, 1.0);
                known[k] = true;
            }
        }
        if !spread(&mut inner, &mut known, w, h) {
            inner.iter_mut().for_each(|v| *v = 1.0);
        }
        let mut known = seeds_out.clone();
        for k in (0..n).filter(|&k| edge[k] && !gives_inner(k)) {
            let c = 1.0 - inside[k];
            if c >= MIN_SHARE {
                outer[k] = ((alpha[k] - (1.0 - c) * inner[k]) / c).clamp(0.0, 1.0);
                known[k] = true;
            }
        }
        if !spread(&mut outer, &mut known, w, h) {
            outer.iter_mut().for_each(|v| *v = 0.0);
        }
    }
    Layers { inner, outer }
}

/// The largest step from the outer to the inner layer across the outline: how hard the
/// sharpest edge of the art is (1 for an opaque shape on nothing, near 0 for a fade).
pub(super) fn hardest_step(alpha: &[f32], layers: &Layers, w: usize, h: usize) -> f32 {
    (0..w * h)
        .filter(|&k| by_outline(alpha, w, h, k % w, k / w))
        .map(|k| layers.inner[k] - layers.outer[k])
        .fold(0.0, f32::max)
}
