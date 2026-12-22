//! The mark on the sea over a dived boat
//! (`documentation/rendering/effects/surface-mark.md`): the picture a boat's data names, flat
//! on the waves above her and turned with her, so an outside view still shows where she is
//! once the water hides her. The game hands the boats with a mark every frame
//! ([`crate::Renderer::set_surface_marks`]) and the picture once
//! ([`crate::Renderer::set_surface_mark_picture`]).

use glam::{Vec2, Vec3};

use super::data_effect::{FLAT_LIFT, FLAT_SOFT};
use super::heading_forward;
use super::particles::{Particle, ParticleGroups};
use super::sprites::SpriteLayer;

/// A dived boat's mark this frame ([`crate::Renderer::set_surface_marks`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceMark {
    /// The boat's reference point (render frame).
    pub position: Vec3,
    /// Its compass heading (radians): the picture's top lies towards the bow.
    pub heading: f32,
    /// The mark's width across and its length along the boat (m).
    pub size: Vec2,
    /// How deep the boat's lowest point lies below the calm sea (m).
    pub keel: f32,
    /// The depth of the lowest point from which the mark shows in full (m).
    pub depth: f32,
    /// The boat's velocity (render frame, m/s; the mark moves with her).
    pub velocity: Vec3,
}

/// Metres above [`SurfaceMark::depth`] over which the mark fades in (*reference*).
const FADE_IN: f32 = 1.0;
/// No mark while the eye is this near the boat (m; *reference*).
const NEAR: f32 = 15.0;
/// The eye's height above the sea at the mark (m) where the mark is gone and where it shows
/// in full (*reference*; the even fade between them is *ours*).
const EYE_HEIGHT: (f32, f32) = (1.0, 2.0);

impl SurfaceMark {
    fn ok(&self) -> bool {
        self.position.is_finite()
            && self.heading.is_finite()
            && self.size.is_finite()
            && self.size.min_element() > 0.0
            && self.keel.is_finite()
            && self.depth.is_finite()
            && self.velocity.is_finite()
    }

    /// How much of the mark shows (0 … 1) from `eye` with the sea `sea` high at the mark.
    pub(crate) fn opacity(&self, eye: Vec3, sea: f32) -> f32 {
        if self.position.distance(eye) <= NEAR {
            return 0.0;
        }
        let (gone, full) = EYE_HEIGHT;
        let deep = ((self.keel - self.depth) / FADE_IN + 1.0).clamp(0.0, 1.0);
        let above = ((eye.y - sea - gone) / (full - gone)).clamp(0.0, 1.0);
        deep * above
    }
}

/// The marks that show from `eye`, each as its own group into `out`; `surface` is the sea's
/// height at (x, z). Returns how many.
pub(crate) fn marks(
    list: &[SurfaceMark],
    eye: Vec3,
    surface: &dyn Fn(f32, f32) -> f32,
    out: &mut ParticleGroups,
) -> usize {
    let mut shown = 0;
    for m in list.iter().filter(|m| m.ok()) {
        let ahead = heading_forward(m.heading);
        let along = Vec3::new(ahead.x, 0.0, ahead.y) * (0.5 * m.size.y);
        let across = Vec3::new(-ahead.y, 0.0, ahead.x) * (0.5 * m.size.x);
        // On the highest water under it, so no crest cuts through the picture.
        let sea = [
            Vec3::ZERO,
            along + across,
            along - across,
            -along + across,
            -along - across,
        ]
        .into_iter()
        .map(|c| surface(m.position.x + c.x, m.position.z + c.z))
        .fold(f32::NEG_INFINITY, f32::max);
        let opacity = m.opacity(eye, sea);
        if !(sea.is_finite() && opacity > 1e-2) {
            continue;
        }
        let mut p = Particle::new(
            Vec3::new(m.position.x, sea + FLAT_LIFT, m.position.z),
            FLAT_SOFT,
            SpriteLayer::Mark,
        );
        p.streak = along;
        p.sheet = across;
        p.albedo = Vec3::ONE;
        p.opacity = opacity;
        p.velocity = Some(Vec3::new(m.velocity.x, 0.0, m.velocity.z));
        out.start().push(p);
        out.finish();
        shown += 1;
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark() -> SurfaceMark {
        SurfaceMark {
            position: Vec3::new(100.0, -20.0, -300.0),
            heading: 0.0,
            size: Vec2::splat(4.0),
            keel: 25.0,
            depth: 10.0,
            velocity: Vec3::ZERO,
        }
    }

    fn drawn(m: SurfaceMark, eye: Vec3, surface: &dyn Fn(f32, f32) -> f32) -> Vec<Particle> {
        let mut out = ParticleGroups::default();
        let n = marks(&[m], eye, surface, &mut out);
        let all: Vec<Particle> = out.as_slice().iter().flatten().copied().collect();
        assert_eq!(n, all.len());
        all
    }

    #[test]
    fn the_mark_fades_in_as_the_boat_goes_under() {
        let eye = Vec3::new(100.0, 30.0, -200.0);
        let at = |keel| SurfaceMark { keel, ..mark() }.opacity(eye, 0.0);
        assert_eq!(at(5.0), 0.0, "surfaced");
        assert_eq!(at(9.0), 0.0, "a metre short of the data's depth");
        assert!((at(9.5) - 0.5).abs() < 1e-5);
        assert_eq!(at(10.0), 1.0);
        assert_eq!(at(200.0), 1.0);
    }

    #[test]
    fn no_mark_for_an_eye_at_the_water_or_close_to_the_boat() {
        let from = |y: f32, sea: f32| mark().opacity(Vec3::new(100.0, y, -200.0), sea);
        assert_eq!(from(-5.0, 0.0), 0.0, "under water");
        assert_eq!(from(1.0, 0.0), 0.0);
        assert!((from(1.5, 0.0) - 0.5).abs() < 1e-5);
        assert_eq!(from(2.0, 0.0), 1.0);
        assert_eq!(from(4.0, 3.0), 0.0, "a crest as high as the eye");
        let m = SurfaceMark {
            position: Vec3::new(0.0, -8.0, 0.0),
            ..mark()
        };
        assert_eq!(m.opacity(Vec3::new(0.0, 6.0, 0.0), 0.0), 0.0, "14 m away");
        assert_eq!(m.opacity(Vec3::new(0.0, 8.0, 0.0), 0.0), 1.0, "16 m away");
    }

    #[test]
    fn it_lies_on_the_waves_with_its_top_towards_the_bow() {
        let eye = Vec3::new(100.0, 40.0, -200.0);
        // Heading east; the sea rises to the east.
        let m = SurfaceMark {
            heading: std::f32::consts::FRAC_PI_2,
            size: Vec2::new(4.0, 6.0),
            ..mark()
        };
        let p = drawn(m, eye, &|x, _| 0.1 * (x - 100.0))[0];
        assert!((p.streak - Vec3::X * 3.0).length() < 1e-5, "{:?}", p.streak);
        assert!((p.sheet - Vec3::Z * 2.0).length() < 1e-5, "{:?}", p.sheet);
        assert_eq!((p.pos.x, p.pos.z), (100.0, -300.0), "over the boat");
        assert!((p.pos.y - (0.3 + FLAT_LIFT)).abs() < 1e-5, "{}", p.pos.y);
    }

    #[test]
    fn broken_values_draw_nothing() {
        let eye = Vec3::new(100.0, 40.0, -200.0);
        for m in [
            SurfaceMark {
                size: Vec2::ZERO,
                ..mark()
            },
            SurfaceMark {
                heading: f32::NAN,
                ..mark()
            },
        ] {
            assert!(drawn(m, eye, &|_, _| 0.0).is_empty());
        }
        assert!(drawn(mark(), eye, &|_, _| f32::NAN).is_empty());
    }
}
