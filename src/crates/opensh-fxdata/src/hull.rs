//! What both the game and the model viewer need of a unit model's hull: its extent (centre
//! of the waterplane, length, beam, top, keel) and its funnel smoke outlets, in model space
//! (engine frame: bow towards −Z, waterline at y = 0 for ships,
//! `notes/formats/dat/README.md`).
//!
//! Funnels come from the unit's `obj_Funnel` controllers (`Model::funnels`, the outlet at the
//! top of each funnel; `notes/formats/sim/README.md`). Models without them (loose `.dat` files
//! opened without their `.sim`) fall back to node names: mount points named `…dummy_funnel…`
//! and nodes whose last `_`-separated word is `Cos`, `Cosh` or `cos` + digits.

use glam::Vec3;
use opensh_assets::Model;
use opensh_core::bounds::Aabb;
use opensh_render::hullwater::{HullProfile, HullSlice, HullTower, PROFILE_LEVELS, PROFILE_SLICES};

use crate::sinking::node_transforms;

/// Columns across the beam in which a slice's top is taken ([`hull_profile`]).
const COLUMNS: usize = 64;
/// The share of a slice's half breadth, about the centre line, whose columns' tops give its
/// deck (the median of them: thin rails, wires, posts and periscope tubes stand on few
/// columns and leave it).
const DECK_SPAN: f32 = 0.5;
/// A tower rises at least this far above the hull's median deck (m; *our choice*: the
/// boats' towers stand 2.5–4 m over their casings, a boat's bow rises less than 1 m over
/// its casing amidships).
const TOWER_RISE: f32 = 1.0;

/// How far over the hull's median deck the slices round a tower still count as its own
/// (m; *our choice*: its platforms and fairings stand 0.4 m and more over the casing, a
/// casing's own rise towards the bow stays under this near the tower).
const TOWER_SKIRT: f32 = 0.3;

/// A hull's profile from its model (`documentation/rendering/hulls-in-water.md`, "The
/// cut"): [`PROFILE_SLICES`] slices from its stem to its stern, each its keel, its deck and
/// its half breadth at [`PROFILE_LEVELS`] heights, and its tower; `None` for a model without
/// geometry. From every drawn part but the guns (`Model::turrets`) and the masts and
/// periscopes (`Model::extensibles`), whatever file they come from (stock's towers carry the
/// casing, the packs' hulls their own deck). Each slice cuts the triangles with the plane
/// across the hull there; its deck is the median of the tops of the columns across the
/// middle of its breadth ([`DECK_SPAN`]), so thin things on deck (rails, the jumping wire,
/// periscope tubes, aerials) leave it; the tower is the run of slices round the highest one
/// (at least [`TOWER_RISE`] over the hull's median deck) whose deck stands more than
/// [`TOWER_SKIRT`] over that median; under it the deck runs straight between the slices
/// before and after it.
/// Done once per class as the model loads (a few milliseconds a hull).
pub fn hull_profile(model: &Model) -> Option<HullProfile> {
    let left_out: Vec<usize> = model
        .turrets
        .iter()
        .map(|t| t.root)
        .chain(model.extensibles.iter().map(|e| e.node))
        .collect();
    let parts: Vec<&opensh_assets::Part> = model
        .parts
        .iter()
        .filter(|p| !left_out.iter().any(|&n| model.is_descendant(p.node, n)))
        .collect();
    let triangles = parts.iter().flat_map(|p| {
        let m = &p.mesh;
        m.indices.chunks_exact(3).filter_map(move |t| {
            let at = |i: u32| {
                m.positions
                    .get(i as usize)
                    .map(|v| p.transform.transform_point3(*v))
            };
            Some([at(t[0])?, at(t[1])?, at(t[2])?])
        })
    });
    profile_of_triangles(triangles)
}

/// A slice's cut through the triangles: segments in (x, y).
type Section = Vec<[f32; 4]>;

/// [`hull_profile`] of triangles (model frame).
pub fn profile_of_triangles(
    triangles: impl Iterator<Item = [Vec3; 3]> + Clone,
) -> Option<HullProfile> {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for t in triangles.clone() {
        for v in t {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    let length = hi.z - lo.z;
    if !length.is_finite() || length <= 0.5 || hi.x <= lo.x {
        return None;
    }
    let n = PROFILE_SLICES;
    let step = length / (n - 1) as f32;
    // The planes: the end slices just inside the hull's ends.
    let plane = |k: usize| (lo.z + step * k as f32).clamp(lo.z + 0.3 * step, hi.z - 0.3 * step);
    let mut sections: Vec<Section> = vec![Vec::new(); n];
    for t in triangles {
        let (zmin, zmax) = (
            t[0].z.min(t[1].z).min(t[2].z),
            t[0].z.max(t[1].z).max(t[2].z),
        );
        let first = (((zmin - lo.z) / step).floor().max(0.0) as usize).min(n - 1);
        let last = (((zmax - lo.z) / step).ceil().max(0.0) as usize).min(n - 1);
        for (k, section) in sections.iter_mut().enumerate().take(last + 1).skip(first) {
            let z = plane(k);
            if z < zmin || z > zmax {
                continue;
            }
            cut_triangle(&t, z, section);
        }
    }
    let cx = 0.5 * (lo.x + hi.x);
    let beam = hi.x - lo.x;
    // Each slice's keel, deck (before the tower) and widest half breadth.
    let raw: Vec<Option<(f32, f32)>> = sections
        .iter()
        .map(|s| keel_and_deck(s, cx, lo.x, beam))
        .collect();
    let mut decks: Vec<f32> = raw.iter().flatten().map(|r| r.1).collect();
    if decks.is_empty() {
        return None;
    }
    let median = median_of(&mut decks);
    // Slices without geometry take their nearest neighbour's.
    let filled: Vec<(f32, f32)> = (0..n)
        .map(|k| {
            (0..n)
                .flat_map(|d| [k.checked_sub(d), Some(k + d)])
                .flatten()
                .find_map(|j| raw.get(j).copied().flatten())
                .unwrap_or((lo.y, median))
        })
        .collect();
    let mut deck: Vec<f32> = filled.iter().map(|r| r.1).collect();
    let keel: Vec<f32> = filled.iter().map(|r| r.0).collect();
    let tower = find_tower(&deck, median).map(|(a, b, top)| {
        // Under the tower the deck runs straight between the slices before and after it.
        let before = if a > 0 {
            deck[a - 1]
        } else {
            deck[b.min(n - 1)]
        };
        let after = if b + 1 < n { deck[b + 1] } else { before };
        for (k, d) in deck.iter_mut().enumerate().take(b + 1).skip(a) {
            let f = (k + 1 - a) as f32 / (b + 2 - a) as f32;
            *d = before + (after - before) * f;
        }
        let mut halves: Vec<f32> = (a..=b)
            .map(|k| width_at(&sections[k], cx, 0.5 * (deck[k] + top)))
            .collect();
        HullTower {
            front: lo.z + step * a as f32,
            back: lo.z + step * b as f32,
            top,
            half_beam: median_of(&mut halves),
        }
    });
    let slices = (0..n)
        .map(|k| {
            let (keel, deck) = (keel[k], deck[k].max(keel[k] + 0.05));
            let mut s = HullSlice {
                keel,
                deck,
                widths: [0.0; PROFILE_LEVELS],
            };
            let section = &sections[k];
            for j in 0..PROFILE_LEVELS {
                s.widths[j] = width_at(section, cx, s.level(j));
            }
            s
        })
        .collect();
    Some(HullProfile {
        centre_x: cx,
        stem: lo.z,
        stern: hi.z,
        slices,
        tower,
    })
}

/// Adds the segment along which triangle `t` crosses the plane `z` (a triangle lying in the
/// plane: its edges).
#[expect(
    clippy::float_cmp,
    reason = "a vertex exactly on the plane is a point of the cut"
)]
fn cut_triangle(t: &[Vec3; 3], z: f32, out: &mut Section) {
    if t.iter().all(|v| v.z == z) {
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            out.push([a.x, a.y, b.x, b.y]);
        }
        return;
    }
    let mut points: [(f32, f32); 3] = [(0.0, 0.0); 3];
    let mut count = 0;
    for i in 0..3 {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        if a.z == z {
            points[count] = (a.x, a.y);
            count += 1;
        } else if (a.z - z) * (b.z - z) < 0.0 {
            let f = (z - a.z) / (b.z - a.z);
            points[count] = (a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f);
            count += 1;
        }
        if count == 3 {
            break;
        }
    }
    if count >= 2 {
        let (a, b) = (points[0], points[1]);
        out.push([a.0, a.1, b.0, b.1]);
    }
}

/// A section's keel and deck (model y): its lowest point, and the median top of the columns
/// across the middle of its breadth ([`DECK_SPAN`]; `left`, `beam` the model's extent
/// across); `None` without geometry.
fn keel_and_deck(section: &Section, cx: f32, left: f32, beam: f32) -> Option<(f32, f32)> {
    if section.is_empty() {
        return None;
    }
    let (mut keel, mut top, mut half) = (f32::MAX, f32::MIN, 0.0f32);
    for s in section {
        keel = keel.min(s[1]).min(s[3]);
        top = top.max(s[1]).max(s[3]);
        half = half.max((s[0] - cx).abs()).max((s[2] - cx).abs());
    }
    let w = beam / COLUMNS as f32;
    let mut tops = [f32::MIN; COLUMNS];
    for s in section {
        let (x0, x1) = (s[0].min(s[2]), s[0].max(s[2]));
        let first = (((x0 - left) / w).floor().max(0.0) as usize).min(COLUMNS - 1);
        let last = (((x1 - left) / w).floor().max(0.0) as usize).min(COLUMNS - 1);
        for (c, t) in tops.iter_mut().enumerate().take(last + 1).skip(first) {
            let xc = (left + (c as f32 + 0.5) * w).clamp(x0, x1);
            let y = if s[2] - s[0] == 0.0 {
                s[1].max(s[3])
            } else {
                s[1] + (s[3] - s[1]) * (xc - s[0]) / (s[2] - s[0])
            };
            *t = t.max(y);
        }
    }
    let mut middle: Vec<f32> = tops
        .iter()
        .enumerate()
        .filter(|(c, t)| {
            **t > f32::MIN && (left + (*c as f32 + 0.5) * w - cx).abs() <= DECK_SPAN * half
        })
        .map(|(_, t)| *t)
        .collect();
    let deck = if middle.is_empty() {
        top
    } else {
        median_of(&mut middle)
    };
    Some((keel, deck))
}

/// The tower among the slices' decks (`deck`; `median` the hull's): the slices (first,
/// last) round the highest whose deck stands more than [`TOWER_SKIRT`] over the median, and
/// its top; `None` when nothing rises [`TOWER_RISE`] over it.
fn find_tower(deck: &[f32], median: f32) -> Option<(usize, usize, f32)> {
    let (peak, top) = deck
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    if top - median < TOWER_RISE {
        return None;
    }
    // It reaches on while the deck stands clearly over the casing (its platforms and
    // fairings).
    let skirt = median + TOWER_SKIRT;
    let mut a = peak;
    while a > 0 && deck[a - 1] > skirt {
        a -= 1;
    }
    let mut b = peak;
    while b + 1 < deck.len() && deck[b + 1] > skirt {
        b += 1;
    }
    Some((a, b, top))
}

/// Half breadth (m from the centre line `cx`) of a section at height `y`: the farthest
/// point where a segment crosses it.
#[expect(
    clippy::float_cmp,
    reason = "a level segment lies wholly at its height"
)]
fn width_at(section: &Section, cx: f32, y: f32) -> f32 {
    let mut half = 0.0f32;
    for s in section {
        let (y0, y1) = (s[1], s[3]);
        if (y0 - y) * (y1 - y) > 0.0 {
            continue;
        }
        let x = if y1 == y0 {
            (s[0] - cx).abs().max((s[2] - cx).abs())
        } else {
            (s[0] + (s[2] - s[0]) * (y - y0) / (y1 - y0) - cx).abs()
        };
        half = half.max(x);
    }
    half
}

/// The median of `v` (sorted in place; 0 when empty).
fn median_of(v: &mut [f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_unstable_by(f32::total_cmp);
    v[v.len() / 2]
}

/// A hull's extent (model space, metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullExtent {
    /// Waterplane centre (x, z of the bounds centre, y = 0).
    pub centre: Vec3,
    /// Overall length (z extent, at least 1 m).
    pub length: f32,
    /// Beam (x extent, at least 0.5 m).
    pub beam: f32,
    /// Highest point (masts included).
    pub top: f32,
    /// Lowest point (the keel of a ship, below the waterline).
    pub bottom: f32,
}

impl HullExtent {
    /// From bounds; a 2 m cube about the origin when there are none.
    pub fn of_bounds(bounds: Option<Aabb>) -> Self {
        let Aabb { min, max } = bounds.unwrap_or(Aabb {
            min: Vec3::splat(-1.0),
            max: Vec3::splat(1.0),
        });
        Self {
            centre: Vec3::new(0.5 * (min.x + max.x), 0.0, 0.5 * (min.z + max.z)),
            length: (max.z - min.z).max(1.0),
            beam: (max.x - min.x).max(0.5),
            top: max.y,
            bottom: min.y,
        }
    }

    /// Of a built model.
    pub fn of(model: &Model) -> Self {
        Self::of_bounds(model.bounds())
    }
}

/// The funnel smoke outlets of a model: the data's funnels, else by node name (see the
/// module notes); empty = none.
pub fn funnel_outlets(model: &Model) -> Vec<Vec3> {
    if !model.funnels().is_empty() {
        return model.funnels().iter().map(|f| f.outlet).collect();
    }
    let dummies: Vec<Vec3> = model
        .mount_points
        .iter()
        .filter(|m| m.name.to_ascii_lowercase().contains("dummy_funnel"))
        .map(|m| m.transform.w_axis.truncate())
        .collect();
    if !dummies.is_empty() {
        return dummies;
    }
    let world = node_transforms(model);
    model
        .nodes
        .iter()
        .zip(&world)
        .filter(|(n, _)| is_funnel_name(&n.name))
        .map(|(_, t)| t.w_axis.truncate())
        .collect()
}

/// True for funnel node names: the last `_` word is `cos`, `cosh` or `cos` + digits
/// (any case); shadow and reflection helpers (`SHD_…`, `reflect_…`) are not funnels.
pub fn is_funnel_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("shd_") || lower.starts_with("reflect_") {
        return false;
    }
    let Some(word) = lower.rsplit('_').next() else {
        return false;
    };
    match word.strip_prefix("cos") {
        Some("h") | Some("") => true,
        Some(rest) => rest.chars().all(|c| c.is_ascii_digit()),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;
    use opensh_assets::{ModelNode, MountPoint};

    #[test]
    fn funnel_names() {
        for yes in ["Ship_Cosh", "Ship_Cos", "Ship_Class_cos04", "X_COS1"] {
            assert!(is_funnel_name(yes), "{yes}");
        }
        for no in [
            "SHD_Ship_Cosh",
            "reflect_Ship_Cos",
            "Ship_Cosmetic",
            "Ship_Pipes01",
        ] {
            assert!(!is_funnel_name(no), "{no}");
        }
        // A bare name is its own last word.
        assert!(is_funnel_name("Cosh"));
    }

    fn node(name: &str, parent: Option<usize>, at: Vec3) -> ModelNode {
        ModelNode {
            name: name.into(),
            parent,
            local: Mat4::from_translation(at),
        }
    }

    #[test]
    fn funnels_by_node_name_then_by_dummy() {
        let mut model = Model {
            nodes: vec![
                node("Ship", None, Vec3::new(0.0, 4.0, -1.0)),
                node("Ship_Cosh", Some(0), Vec3::new(0.0, 18.0, 12.0)),
                node("SHD_Ship_Cosh", Some(1), Vec3::ZERO),
            ],
            ..Model::default()
        };
        assert_eq!(funnel_outlets(&model), vec![Vec3::new(0.0, 22.0, 11.0)]);
        model.mount_points.push(MountPoint {
            name: "Ship_dummy_funnel".into(),
            node: 1,
            transform: Mat4::from_translation(Vec3::new(0.0, 25.0, 10.0)),
        });
        assert_eq!(funnel_outlets(&model), vec![Vec3::new(0.0, 25.0, 10.0)]);
    }

    #[test]
    fn extent_of_bounds() {
        let e = HullExtent::of_bounds(Some(Aabb::new(
            Vec3::new(-5.0, -6.0, -40.0),
            Vec3::new(5.0, 10.0, 30.0),
        )));
        assert_eq!(e.centre, Vec3::new(0.0, 0.0, -5.0));
        assert_eq!(
            (e.length, e.beam, e.top, e.bottom),
            (70.0, 10.0, 10.0, -6.0)
        );
        assert_eq!(HullExtent::of_bounds(None).length, 2.0);
    }

    /// The 12 triangles of the box from `lo` to `hi`.
    fn cuboid(lo: Vec3, hi: Vec3) -> Vec<[Vec3; 3]> {
        let c = |i: usize| {
            Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            )
        };
        let faces = [
            [0, 1, 3, 2],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 3, 7, 5],
        ];
        faces
            .iter()
            .flat_map(|f| [[c(f[0]), c(f[1]), c(f[2])], [c(f[0]), c(f[2]), c(f[3])]])
            .collect()
    }

    #[test]
    fn profile_of_a_boxy_boat_with_a_tower_and_a_rail() {
        // A 60 m hull 6 m across, keel 4 m under the waterline, deck 2 m over it; a tower
        // 2 m across from 5 m ahead to 5 m behind the middle, its top 6 m up; a thin rail
        // along the whole deck off to one side, 1 m high.
        let mut t = cuboid(Vec3::new(-3.0, -4.0, -30.0), Vec3::new(3.0, 2.0, 30.0));
        t.extend(cuboid(Vec3::new(-1.0, 2.0, -5.0), Vec3::new(1.0, 6.0, 5.0)));
        t.extend(cuboid(
            Vec3::new(2.4, 2.0, -29.0),
            Vec3::new(2.5, 3.0, 29.0),
        ));
        let p = profile_of_triangles(t.into_iter()).unwrap();
        assert_eq!(p.slices.len(), PROFILE_SLICES);
        assert!((p.stem + 30.0).abs() < 1e-4 && (p.stern - 30.0).abs() < 1e-4);
        assert!(p.centre_x.abs() < 1e-4);
        for (k, s) in p.slices.iter().enumerate() {
            // The rail leaves the deck; under the tower the deck runs on at 2 m.
            assert!((s.keel + 4.0).abs() < 1e-3, "{k}: {s:?}");
            assert!((s.deck - 2.0).abs() < 1e-3, "{k}: {s:?}");
            for j in 0..PROFILE_LEVELS {
                assert!((s.widths[j] - 3.0).abs() < 1e-3, "{k} {j}: {s:?}");
            }
        }
        let tower = p.tower.unwrap();
        assert!((tower.top - 6.0).abs() < 1e-3, "{tower:?}");
        assert!(
            (tower.front + 5.0).abs() < 0.5 && (tower.back - 5.0).abs() < 0.5,
            "{tower:?}"
        );
        assert!((tower.half_beam - 1.0).abs() < 1e-3, "{tower:?}");
        // Without a tower: none found.
        let flat = profile_of_triangles(
            cuboid(Vec3::new(-3.0, -4.0, -30.0), Vec3::new(3.0, 2.0, 30.0)).into_iter(),
        )
        .unwrap();
        assert!(flat.tower.is_none());
        assert!(profile_of_triangles(std::iter::empty()).is_none());
    }

    #[test]
    fn profile_follows_a_fine_bow_and_a_rising_sheer() {
        // A wedge bow: the half breadth grows from nothing at the stem to 3 m 10 m aft, the
        // deck rising 0.8 m towards the stem (a sheer); a box behind it.
        let (a, b, c) = (
            Vec3::new(0.0, -3.0, -40.0),
            Vec3::new(-3.0, -3.0, -30.0),
            Vec3::new(3.0, -3.0, -30.0),
        );
        let (d, e, f) = (
            Vec3::new(0.0, 2.8, -40.0),
            Vec3::new(-3.0, 2.0, -30.0),
            Vec3::new(3.0, 2.0, -30.0),
        );
        let mut t = vec![
            [a, b, c],
            [d, e, f],
            [a, b, e],
            [a, e, d],
            [a, c, f],
            [a, f, d],
        ];
        t.extend(cuboid(
            Vec3::new(-3.0, -3.0, -30.0),
            Vec3::new(3.0, 2.0, 30.0),
        ));
        let p = profile_of_triangles(t.into_iter()).unwrap();
        let near =
            |z: f32| ((z - p.stem) / p.length() * (PROFILE_SLICES - 1) as f32).round() as usize;
        let bow = &p.slices[near(-35.0)];
        assert!((bow.widest() - 1.5).abs() < 0.1, "{bow:?}");
        assert!((bow.deck - 2.4).abs() < 0.1, "{bow:?}");
        assert!((p.slices[near(0.0)].deck - 2.0).abs() < 1e-3);
        assert!(p.tower.is_none(), "a sheer is no tower");
    }
}
