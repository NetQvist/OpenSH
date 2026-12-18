//! A turning hull's trail frame by frame (the observer: in a turn the wake "expands
//! suddenly in circles and becomes bigger"): the stern points stay where they were laid,
//! the packed band keeps to the curve it had the frame before, and its width changes
//! smoothly.
use super::*;
use crate::effects::TrailPoint;

/// A Type VIIC with the stock wake strip (30 s, 9 m start half width).
fn boat(speed: f32) -> OwnedWake {
    OwnedWake {
        position: Vec3::ZERO,
        heading: 0.0,
        speed,
        beam: 6.2,
        length: 67.0,
        kind: WakeKind::Hull,
        hull_strip: Some(HullStrip {
            time: 30.0,
            half_width: 9.0,
            opacity: Some([0.1, 5.0]),
            foam: StripFoam::default(),
        }),
        bow_spray: None,
        run: 0.0,
        trail: Vec::new(),
    }
}

/// Seconds between drawn frames.
const FRAME: f32 = 1.0 / 30.0;

/// The frames of a run: 40 s straight at `speed`, then the rudder over to a turn rate
/// `rate` (rad/s, reached over 4 s) with a drift angle `drift` (rad: the hull's centre
/// moving that much outside her heading, as a hull sliding sideways in a turn), sampled
/// as the presentation samples a track (`opensh-present`, `observe_trails`: on a lattice
/// of 0.25 s, a sample every 5 s or every 0.105 rad of heading). Each frame's wake is
/// handed to `frame` with the seconds since the rudder went over.
fn run_turn(
    speed: f32,
    rate: f32,
    drift: f32,
    seconds: f32,
    mut frame: impl FnMut(&OwnedWake, f32),
) {
    let straight = 40.0;
    let (mut pos, mut heading, mut t) = (Vec2::ZERO, 0.0f32, 0.0f32);
    // (time, centre, heading), newest first.
    let mut samples: Vec<(f32, Vec2, f32)> = vec![(0.0, pos, heading)];
    let mut lattice = 0.0f32;
    while t < straight + seconds {
        let k = ((t - straight) / 4.0).clamp(0.0, 1.0);
        heading += rate * k * FRAME;
        let fwd = heading_forward(heading);
        let side = Vec2::new(-fwd.y, fwd.x);
        let beta = drift * k;
        pos += (fwd * beta.cos() - side * (beta.sin() * rate.signum())) * speed * FRAME;
        t += FRAME;
        while lattice + 0.25 <= t {
            lattice += 0.25;
            let (t0, _, h0) = samples[0];
            if lattice - t0 >= 5.0 || (lattice - t0 >= 0.25 && (heading - h0).abs() >= 0.105) {
                samples.insert(0, (lattice, pos, heading));
            }
        }
        if t < straight {
            continue;
        }
        let mut w = boat(speed);
        w.position = Vec3::new(pos.x, 0.0, pos.y);
        w.heading = heading;
        w.trail = samples
            .iter()
            .filter(|s| t - s.0 > 0.0)
            .map(|s| TrailPoint {
                position: s.1,
                age: t - s.0,
                heading: s.2,
            })
            .collect();
        frame(&w, t - straight);
    }
}

/// The half width of the band `line` (x, z, half width) where `p` projects onto it, as
/// the shader interpolates it along a segment, and the distance to it.
fn band_at(p: Vec2, line: &[[f32; 4]]) -> (f32, f32) {
    line.windows(2)
        .map(|s| {
            let (a, b) = (Vec2::new(s[0][0], s[0][1]), Vec2::new(s[1][0], s[1][1]));
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
            (s[0][2] + (s[1][2] - s[0][2]) * t, p.distance(a + ab * t))
        })
        .min_by(|x, y| x.1.total_cmp(&y.1))
        .unwrap()
}

#[test]
fn a_turning_trail_stays_where_it_was_laid_and_widens_smoothly() {
    // Standard and slow speed, hard turns, with and without the hull sliding sideways.
    for (speed, rate, drift) in [
        (8.0, 0.04, 0.0),
        (8.0, 0.06, 0.0),
        (4.0, 0.04, 0.0),
        (8.0, 0.04, 0.2),
        (8.0, 0.06, 0.35),
    ] {
        let case = format!("{speed} m/s, {rate} rad/s, drift {drift}");
        let mut scratch = TrailScratch::default();
        let mut last_sterns: Vec<(Vec2, f32)> = Vec::new();
        let mut last_band: Vec<[f32; 4]> = Vec::new();
        let mut last_ages: Vec<f32> = Vec::new();
        let (mut widest, mut moved, mut step) = (0.0f32, 0.0f32, 0.0f32);
        run_turn(speed, rate, drift, 60.0, |w, turning| {
            // 1. A laid stern point stays where it was laid: each sample's stern is
            // where it was the frame before (the stern now and the end interpolated at
            // the lifetime excepted).
            let sterns: Vec<(Vec2, f32)> = stern_trail(w)[1..]
                .iter()
                .filter(|p| p.1 < lifetime(w) - 1e-3)
                .map(|p| (p.0, p.1))
                .collect();
            for &(p, age) in &sterns {
                if let Some(q) = last_sterns
                    .iter()
                    .find(|q| (q.1 + FRAME - age).abs() < 1e-3)
                {
                    assert!(
                        p.distance(q.0) < 1e-3,
                        "{case}: a stern point {age:.2} s old moved {:.3} m",
                        p.distance(q.0)
                    );
                }
            }
            last_sterns = sterns;
            // 2. The packed band.
            let (u, _) = pack(
                std::slice::from_ref(w),
                Vec3::ZERO,
                0.0,
                WakeLook::default(),
                &mut scratch,
            );
            let n = u.wakes[2][3] as usize;
            let band = u.points[..n].to_vec();
            let ages: Vec<f32> = scratch.curve.iter().map(|c| c.age).collect();
            widest = widest.max(band.iter().map(|p| p[2]).fold(0.0, f32::max));
            // A one-way turn lays a curve that bends one way only (`wake-physics.md`,
            // "What this means for OpenSH", 1): no S. Past the stern's own first half
            // length, and past the turn's entry, the first hull length of the turn, where
            // the stern kicks out before it follows (as a real stern does, the more so
            // as the hull slides sideways).
            let dists: Vec<f32> = scratch.curve.iter().map(|c| c.dist).collect();
            for (k, q) in band.windows(3).enumerate() {
                let (a, b, c) = (
                    Vec2::new(q[0][0], q[0][1]),
                    Vec2::new(q[1][0], q[1][1]),
                    Vec2::new(q[2][0], q[2][1]),
                );
                let bend = (b - a).normalize().perp_dot((c - b).normalize());
                let age = scratch.curve[k + 1].age;
                if dists[k + 1] > 0.5 * w.length && age < turning - w.length / speed {
                    assert!(
                        bend * rate.signum() <= 2e-3,
                        "{case}: the trail bends back ({bend:.4}) {:.0} m astern",
                        dists[k + 1]
                    );
                }
            }
            if !last_band.is_empty() {
                // Its points past the newest few metres lie on the curve of the frame
                // before (within the chords' sagitta and the turn's slow spread), and
                // the band there is as wide as it was.
                for (p, &age) in last_band.iter().zip(&last_ages) {
                    if !(0.3..55.0).contains(&age) {
                        continue;
                    }
                    let (hw, off) = band_at(Vec2::new(p[0], p[1]), &band);
                    moved = moved.max(off);
                    step = step.max((hw - p[2]).abs());
                }
            }
            last_band = band;
            last_ages = ages;
        });
        assert!(
            moved < 1.0,
            "{case}: the band moved {moved:.2} m in a frame"
        );
        assert!(
            step < 1.0,
            "{case}: the band's half width jumped {step:.2} m in a frame"
        );
        // Within three beams each side in a hard turn, the sweep included
        // (`wake-physics.md`, "What this means for OpenSH", 1).
        assert!(widest < 3.0 * 6.2, "{case}: half width {widest:.1} m");
    }
}
