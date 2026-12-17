//! Hull damage marks (`documentation/rendering/hull-marks.md`): dark scorch and dirt
//! splotches on a hull where it was hit, shell holes through its plating, blast marks on
//! its decks and soot stains above long fires, drawn by the forward shader on the hull's
//! own surfaces (lit like the hull, `forward.wgsl` `hull_marks`).
//!
//! The caller hands over, every frame, each marked hull part as a [`HullMarkSet`]: its pose,
//! its model-space box and the marks in it ([`HullMark`]: a centre on the hull, the side it
//! was struck on, a radius, an opacity and its [`MarkKind`]). The renderer keeps the
//! nearest sets to the camera (at most [`MAX_MARK_SETS`], [`MAX_MARKS`] marks in all) and
//! writes them into the frame uniforms. The look of a scorch is the data's: a mask texture
//! (the splotch's shape and colour) times a tiled dirt texture (its grain), both from
//! texture arrays set once with [`crate::Renderer::set_hull_mark_textures`]; holes and
//! stains are our own, the stains streaked by the dirt texture. Stateless: the same input
//! gives the same frame.

use glam::{Mat4, Vec3};

use crate::scene::{ColorSpace, TextureData};

/// Most marked hull parts per frame (nearest to the camera kept).
pub const MAX_MARK_SETS: usize = 8;
/// Most marks per frame over all sets (each set's own order kept, the nearest sets first).
pub const MAX_MARKS: usize = 64;
/// Most mask and dirt textures (layers of each array).
pub const MAX_MARK_TEXTURES: usize = 4;
/// Edge of the texture arrays' layers (px): every layer is resampled to the largest
/// texture's edge, rounded up to a power of two and capped here.
pub const MAX_MARK_TEXTURE_SIZE: u32 = 512;

/// What a mark is, and how it is laid on the hull.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MarkKind {
    /// The data's scorch splotch (mask times dirt): on a side's surfaces facing sideways
    /// (`side` ±1) or under the keel, on the surfaces facing down (`side` 0).
    #[default]
    Scorch,
    /// A hole torn through the plating (drawn by the shader, the data has no hole picture
    /// of its own: a dark punched centre, a torn rim of bent plating, soot round it): on a
    /// side (`side` ±1) or, `side` 0, in a deck (projected from above). `radius` is the
    /// hole's with its rim and soot; the open centre is about half of it.
    Hole,
    /// The data's scorch splotch laid from above on the surfaces facing up (a shell or bomb
    /// burst on a deck or a roof); `side` is ignored.
    Deck,
    /// Soot stain above a fire: on every surface in an upright column over `centre`
    /// (the fire on its deck) of `radius` across and `turn` (m) high; streaked by the
    /// dirt texture; `side` is ignored.
    Stain,
}

impl MarkKind {
    /// Its code in the uniforms (`forward.wgsl` `MARK_*`).
    fn code(self) -> f32 {
        match self {
            Self::Scorch => 0.0,
            Self::Hole => 1.0,
            Self::Deck => 2.0,
            Self::Stain => 3.0,
        }
    }
}

/// One mark on a hull (model space of its set).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullMark {
    /// Where the hull was struck (model space: +x starboard, +y up, −z towards the bow).
    pub centre: Vec3,
    /// The side it shows on: +1 starboard, −1 port (projected across the hull onto that
    /// side's surfaces), 0 under the keel or on the centre line (projected from below).
    pub side: f32,
    /// Radius (m) of the mask's square half-size.
    pub radius: f32,
    /// Opacity 0..1 (times the textures' alpha).
    pub alpha: f32,
    /// Turn of the mask about the projection axis (radians), so marks differ; for a
    /// [`MarkKind::Stain`] its height (m).
    pub turn: f32,
    /// What it is.
    pub kind: MarkKind,
}

/// The data's look of a hull's marks: which textures, and how the dirt is laid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkStyle {
    /// Mask layer (index into the textures set with `set_hull_mark_textures`).
    pub mask: u32,
    /// Dirt layer.
    pub dirt: u32,
    /// Dirt tiles across a mark's width (the data's `DirtTileFactor`).
    pub dirt_tile: f32,
    /// Turn of the dirt (radians; the data's `DirtRotationAngle`).
    pub dirt_turn: f32,
}

impl Default for MarkStyle {
    fn default() -> Self {
        Self {
            mask: 0,
            dirt: 0,
            dirt_tile: 1.0,
            dirt_turn: 0.0,
        }
    }
}

/// A hull part with marks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullMarkSet<'a> {
    /// Model → render (rigid).
    pub pose: Mat4,
    /// Model-space box the marks apply in (the part's bounds; surfaces outside are never
    /// marked, e.g. the other half of a broken hull).
    pub min: Vec3,
    /// Upper corner of the box.
    pub max: Vec3,
    /// The look.
    pub style: MarkStyle,
    /// The marks.
    pub marks: &'a [HullMark],
}

/// One frame's marked hulls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullMarksFrame<'a> {
    /// The marked hull parts.
    pub sets: &'a [HullMarkSet<'a>],
}

/// The renderer's copy of the last [`HullMarksFrame`] (owned).
#[derive(Debug, Clone, Default)]
pub(crate) struct HullMarksState {
    sets: Vec<(Mat4, Vec3, Vec3, MarkStyle, Vec<HullMark>)>,
}

impl HullMarksState {
    pub fn refill(&mut self, frame: Option<&HullMarksFrame<'_>>) {
        self.sets.clear();
        let Some(f) = frame else { return };
        for s in f.sets {
            let ok = s.pose.is_finite() && s.min.is_finite() && s.max.is_finite();
            let marks: Vec<HullMark> = s
                .marks
                .iter()
                .filter(|m| {
                    m.centre.is_finite()
                        && m.radius.is_finite()
                        && m.radius > 0.0
                        && m.alpha.is_finite()
                        && m.alpha > 0.0
                        && m.turn.is_finite()
                })
                .copied()
                .collect();
            if ok && !marks.is_empty() {
                self.sets.push((s.pose, s.min, s.max, s.style, marks));
            }
        }
    }

    /// The uniform block for a camera at `eye` (render frame).
    pub fn uniforms(&self, eye: Vec3) -> HullMarkUniforms {
        let mut u: HullMarkUniforms = bytemuck::Zeroable::zeroed();
        let mut order: Vec<usize> = (0..self.sets.len()).collect();
        let dist = |i: usize| {
            let (pose, min, max, ..) = &self.sets[i];
            pose.transform_point3(0.5 * (*min + *max))
                .distance_squared(eye)
        };
        order.sort_by(|&a, &b| dist(a).total_cmp(&dist(b)));
        let mut sets = 0;
        let mut marks = 0;
        for i in order {
            if sets == MAX_MARK_SETS || marks == MAX_MARKS {
                break;
            }
            let (pose, min, max, style, list) = &self.sets[i];
            let take = list.len().min(MAX_MARKS - marks);
            let world_to_model = pose.inverse();
            for r in 0..3 {
                u.sets[6 * sets + r] = world_to_model.row(r).to_array();
            }
            u.sets[6 * sets + 3] = min.extend(marks as f32).to_array();
            u.sets[6 * sets + 4] = max.extend(take as f32).to_array();
            u.sets[6 * sets + 5] = [
                style.mask as f32,
                style.dirt as f32,
                style.dirt_tile,
                style.dirt_turn,
            ];
            for m in &list[..take] {
                u.marks[2 * marks] = m.centre.extend(m.radius).to_array();
                u.marks[2 * marks + 1] = [
                    m.side.signum() * f32::from(m.side != 0.0),
                    m.alpha.min(1.0),
                    m.turn,
                    m.kind.code(),
                ];
                marks += 1;
            }
            sets += 1;
        }
        u.params = [sets as f32, marks as f32, 0.0, 0.0];
        u
    }
}

/// The marks' block of the frame uniforms (`frame.wgsl`, `HullMarks`).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct HullMarkUniforms {
    /// x: set count, y: mark count.
    pub params: [f32; 4],
    /// Per set: three rows of world → model, (min, first mark), (max, mark count),
    /// (mask layer, dirt layer, dirt tiles, dirt turn).
    pub sets: [[f32; 4]; 6 * MAX_MARK_SETS],
    /// Per mark: (centre, radius), (side, alpha, turn or stain height, kind).
    pub marks: [[f32; 4]; 2 * MAX_MARKS],
}

/// The layers of one texture array: every texture resampled to one square edge (the
/// largest's, a power of two, at most [`MAX_MARK_TEXTURE_SIZE`]); at most
/// [`MAX_MARK_TEXTURES`]. Empty input: one transparent layer (no marks show).
pub(crate) fn array_layers(textures: &[TextureData]) -> (u32, Vec<Vec<u8>>, ColorSpace) {
    let list = &textures[..textures.len().min(MAX_MARK_TEXTURES)];
    if list.is_empty() {
        return (1, vec![vec![0, 0, 0, 0]], ColorSpace::Srgb);
    }
    let edge = list
        .iter()
        .map(|t| t.width.max(t.height))
        .max()
        .unwrap_or(1)
        .next_power_of_two()
        .min(MAX_MARK_TEXTURE_SIZE);
    let layers = list
        .iter()
        .map(|t| crate::terrain::resample(t, edge, edge))
        .collect();
    (edge, layers, list[0].color_space)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(z: f32) -> HullMark {
        HullMark {
            centre: Vec3::new(5.0, 0.0, z),
            side: 1.0,
            radius: 3.0,
            alpha: 0.5,
            turn: 0.0,
            kind: MarkKind::Scorch,
        }
    }

    #[test]
    fn nearest_sets_are_kept_and_marks_capped() {
        let marks: Vec<HullMark> = (0..40).map(|i| mark(i as f32)).collect();
        let sets: Vec<HullMarkSet> = (0..10)
            .map(|i| HullMarkSet {
                pose: Mat4::from_translation(Vec3::new(100.0 * i as f32, 0.0, 0.0)),
                min: Vec3::splat(-10.0),
                max: Vec3::splat(10.0),
                style: MarkStyle::default(),
                marks: &marks,
            })
            .collect();
        let mut s = HullMarksState::default();
        s.refill(Some(&HullMarksFrame { sets: &sets }));
        // The camera by the farthest: it and its neighbour come first.
        let u = s.uniforms(Vec3::new(900.0, 0.0, 0.0));
        assert_eq!(u.params[0], 2.0);
        assert_eq!(u.params[1], MAX_MARKS as f32);
        // The first set is the one at x = 900: its world → model moves x by −900.
        assert!((u.sets[0][3] + 900.0).abs() < 1e-3, "{:?}", u.sets[0]);
        assert_eq!(u.sets[4][3], 40.0);
        assert_eq!(u.sets[6 + 3][3], 40.0);
        assert_eq!(u.sets[6 + 4][3], 24.0);
        // Marks are packed (centre, radius), (side, alpha, turn).
        assert_eq!(u.marks[0], [5.0, 0.0, 0.0, 3.0]);
        assert_eq!(u.marks[1], [1.0, 0.5, 0.0, 0.0]);
    }

    #[test]
    fn kinds_are_packed_with_their_marks() {
        let marks = [
            HullMark {
                kind: MarkKind::Hole,
                ..mark(0.0)
            },
            HullMark {
                side: 0.0,
                kind: MarkKind::Deck,
                ..mark(1.0)
            },
            HullMark {
                side: 0.0,
                turn: 12.0,
                kind: MarkKind::Stain,
                ..mark(2.0)
            },
        ];
        let sets = [HullMarkSet {
            pose: Mat4::IDENTITY,
            min: Vec3::splat(-10.0),
            max: Vec3::splat(10.0),
            style: MarkStyle::default(),
            marks: &marks,
        }];
        let mut s = HullMarksState::default();
        s.refill(Some(&HullMarksFrame { sets: &sets }));
        let u = s.uniforms(Vec3::ZERO);
        assert_eq!(u.params[1], 3.0);
        assert_eq!(u.marks[1], [1.0, 0.5, 0.0, 1.0]);
        assert_eq!(u.marks[3], [0.0, 0.5, 0.0, 2.0]);
        assert_eq!(u.marks[5], [0.0, 0.5, 12.0, 3.0]);
    }

    #[test]
    fn invalid_marks_are_dropped() {
        let bad = [HullMark {
            radius: f32::NAN,
            ..mark(0.0)
        }];
        let sets = [HullMarkSet {
            pose: Mat4::IDENTITY,
            min: Vec3::splat(-1.0),
            max: Vec3::splat(1.0),
            style: MarkStyle::default(),
            marks: &bad,
        }];
        let mut s = HullMarksState::default();
        s.refill(Some(&HullMarksFrame { sets: &sets }));
        assert_eq!(s.uniforms(Vec3::ZERO).params[0], 0.0);
    }

    #[test]
    fn layers_share_one_square_edge() {
        let t = |w: u32, h: u32| TextureData {
            label: "t".into(),
            width: w,
            height: h,
            pixels: vec![255; (w * h * 4) as usize],
            color_space: ColorSpace::Srgb,
        };
        let (edge, layers, _) = array_layers(&[t(64, 64), t(100, 30)]);
        assert_eq!(edge, 128);
        assert_eq!(layers.len(), 2);
        assert!(layers.iter().all(|l| l.len() == 128 * 128 * 4));
        assert_eq!(array_layers(&[]).0, 1);
    }
}
