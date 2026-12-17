//! `--hull-cut`: the player's boat's cut against the sea drawn over a still, a diagnostic
//! (`documentation/rendering/hulls-in-water.md`, "The cut"). Over the boat: each slice's
//! deck on the centre line, green where it stands out of the sea, amber where it lies less
//! than a metre under, red deeper; the keel in grey; the sea along the hull in cyan; the
//! waterline's first and last slices as magenta posts from keel to deck. In the lower right a
//! side elevation, stem on the left: the dry part of each slice light, the wet part blue,
//! the deck coloured as above, the sea in cyan.

use glam::{Vec3, Vec4Swizzles};
use opensh_render::hullwater::{HullCut, SliceCut};
use opensh_render::{Camera, RgbaImage};

type Rgb = [u8; 3];

const KEEL: Rgb = [150, 150, 150];
const SEA: Rgb = [0, 230, 255];
const POST: Rgb = [255, 0, 220];
const DRY: Rgb = [200, 200, 190];
const WET: Rgb = [30, 70, 160];

/// The deck's colour by how far it stands out (`margin`, m).
fn deck_colour(margin: f32) -> Rgb {
    if margin > 0.0 {
        [40, 230, 60]
    } else if margin > -1.0 {
        [255, 170, 0]
    } else {
        [230, 30, 30]
    }
}

/// Draws `cut` seen by `camera` over `image`, and prints its summary.
pub(super) fn draw(image: &mut RgbaImage, camera: &Camera, cut: &HullCut) {
    if cut.slices.is_empty() {
        return;
    }
    let (w, h) = (image.width as f32, image.height as f32);
    let vp = camera.view_projection(w / h);
    let project = |p: Vec3| {
        let c = vp * p.extend(1.0);
        (c.w > 1e-3).then(|| {
            let n = c.xy() / c.w;
            ((n.x * 0.5 + 0.5) * w, (0.5 - n.y * 0.5) * h)
        })
    };
    let sea_at = |s: &SliceCut| Vec3::new(s.deck.x, s.sea, s.deck.z);
    for pair in cut.slices.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        for (from, to, colour, width) in [
            (a.keel, b.keel, KEEL, 1),
            (sea_at(a), sea_at(b), SEA, 1),
            (a.deck, b.deck, deck_colour(a.margin()), 2),
        ] {
            if let (Some(p), Some(q)) = (project(from), project(to)) {
                line(image, p, q, colour, width);
            }
        }
    }
    if let Some((first, last)) = cut.waterline {
        for s in [&cut.slices[first], &cut.slices[last]] {
            if let (Some(p), Some(q)) = (project(s.keel), project(s.deck)) {
                line(image, p, q, POST, 1);
            }
        }
    }
    elevation(image, cut);
    let out: Vec<usize> = (0..cut.slices.len())
        .filter(|&k| cut.slices[k].deck_out())
        .collect();
    println!(
        "hull cut: {:.1} kn, {} slices, waterline {:?}, deck out at slices {:?}, stem margin {:+.2} m, stern margin {:+.2} m, tower out {:?} m",
        cut.speed / 0.514_444,
        cut.slices.len(),
        cut.waterline,
        out.first().zip(out.last()),
        cut.slices[0].margin(),
        cut.slices[cut.slices.len() - 1].margin(),
        cut.tower_out
    );
    if let Some(h) = &cut.water {
        stations(h);
    }
}

/// Prints the looks of `h`'s stations (`documentation/rendering/hulls-in-water.md`, "From
/// the motion"): those with any.
fn stations(h: &opensh_render::HullWater) {
    use opensh_render::hullwater::{Local, STATIONS, looks, spray_count, throws, trail};
    let Some(c) = &h.cut else {
        return;
    };
    let t = trail(h);
    let mut thrown = Vec::new();
    throws(h, true, &mut thrown);
    let spray = spray_count(&thrown, h.length / (STATIONS - 1) as f32);
    println!(
        "hull looks: {:.1} kn, pitch {:+.1} deg, wet {:.1}..{:.1} m, entry draught {:.2} m, trail {:.1}..{:.1} m strength {:.2}, spray {spray:.0} drops (uncapped, own particles)",
        h.speed / 0.514_444,
        h.pitch.to_degrees(),
        c.wet[0],
        c.wet[1],
        c.entry_draught,
        t.front,
        t.back,
        t.strength
    );
    for (k, s) in c.stations.iter().enumerate() {
        let l = looks(Local::station(s), h.speed.max(0.0), h.pitch, h.beam);
        if l == Default::default() && s.crossing_age.is_infinite() {
            continue;
        }
        println!(
            "  st {k:2}: deck {:+.2} rise {:+.2} age {:6.1} | crossed {:+.2} m/s at {:.1} kn {:+.1} deg | welling {:.2} film {:.2} shed {:.2} white {:.2}",
            s.deck,
            s.rise_rate,
            s.crossing_age,
            s.crossing_rate,
            s.crossing_speed / 0.514_444,
            s.crossing_pitch.to_degrees(),
            l.welling,
            l.film,
            l.shed,
            l.white
        );
    }
}

/// The side elevation in the lower right: a quarter of the image high, two fifths wide.
fn elevation(image: &mut RgbaImage, cut: &HullCut) {
    let (w, h) = (image.width as f32, image.height as f32);
    let (x0, y0, pw, ph) = (0.58 * w, 0.73 * h, 0.4 * w, 0.24 * h);
    let lo = cut
        .slices
        .iter()
        .map(|s| s.keel.y.min(s.sea))
        .fold(f32::MAX, f32::min)
        - 0.5;
    let hi = cut
        .slices
        .iter()
        .map(|s| s.deck.y.max(s.sea))
        .fold(f32::MIN, f32::max)
        + 0.5;
    // Metres to pixels, the same across and up (a hull's length to the panel's width).
    let n = cut.slices.len();
    let along = |k: usize| x0 + pw * k as f32 / (n - 1) as f32;
    let up = |y: f32| y0 + ph - (y - lo) / (hi - lo).max(1.0) * ph;
    for py in y0 as u32..(y0 + ph) as u32 {
        for px in x0 as u32..(x0 + pw) as u32 {
            blend(image, px, py, [10, 10, 20], 0.6);
        }
    }
    for k in 0..n {
        let s = &cut.slices[k];
        let x = along(k);
        let wet_top = s.deck.y.min(s.sea);
        let dry_bottom = s.keel.y.max(s.sea);
        if wet_top > s.keel.y {
            line(image, (x, up(s.keel.y)), (x, up(wet_top)), WET, 2);
        }
        if s.deck.y > dry_bottom {
            line(image, (x, up(dry_bottom)), (x, up(s.deck.y)), DRY, 2);
        }
    }
    for k in 1..n {
        let (a, b) = (&cut.slices[k - 1], &cut.slices[k]);
        let (xa, xb) = (along(k - 1), along(k));
        line(image, (xa, up(a.sea)), (xb, up(b.sea)), SEA, 1);
        line(
            image,
            (xa, up(a.deck.y)),
            (xb, up(b.deck.y)),
            deck_colour(a.margin()),
            2,
        );
    }
}

/// Blends `colour` into pixel (x, y) by `alpha`.
fn blend(image: &mut RgbaImage, x: u32, y: u32, colour: Rgb, alpha: f32) {
    if x >= image.width || y >= image.height {
        return;
    }
    let i = 4 * (y as usize * image.width as usize + x as usize);
    for (p, c) in image.pixels[i..i + 3].iter_mut().zip(colour) {
        let v = f32::from(*p);
        *p = (v + (f32::from(c) - v) * alpha).round() as u8;
    }
}

/// A line `width` pixels thick from `a` to `b` (pixels; clipped to the image).
fn line(image: &mut RgbaImage, a: (f32, f32), b: (f32, f32), colour: Rgb, width: u32) {
    let (w, h) = (image.width as f32, image.height as f32);
    // Lines reaching far off the image (a point behind the eye's side) are left out.
    let far = |p: (f32, f32)| p.0 < -w || p.0 > 2.0 * w || p.1 < -h || p.1 > 2.0 * h;
    if far(a) || far(b) {
        return;
    }
    let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().max(1.0) as u32;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        for dx in 0..width {
            for dy in 0..width {
                let (px, py) = (x + dx as f32, y + dy as f32);
                if px >= 0.0 && py >= 0.0 {
                    blend(image, px as u32, py as u32, colour, 1.0);
                }
            }
        }
    }
}
