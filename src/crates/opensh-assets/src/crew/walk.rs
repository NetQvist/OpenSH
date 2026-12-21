//! Men walking between stations (`documentation/rendering/animation-crew.md`, "Crew figures"),
//! part of crew life (`CrewCues::life`, the OpenSH+ extra `crew_life`; without it men appear
//! and go at their seats, [`settle`]): when the crew page moves men or a station is manned
//! or left, figures walk on a straight
//! line between seats (*our choice*: the rooms and conning towers have no walk paths in
//! the data, only the `DMY_Soclu…` seats). A man leaving one seat of a set while another
//! seat of it is taken walks over to that seat and becomes its man; otherwise men come
//! from and go to the set's entry point (the middle of its seats, or a point the host
//! gives).
//!
//! A walking man plays the data's walking clip ([`WALK_CLIP`], looped), cross-fading from
//! his station pose into it and back into the station's clip at the end, and turns to face
//! the way he walks ([`Stride`]). That clip walks with the legs only: its arms stay out at
//! the rest body's T-pose width. The kit grafts the upper body of a standing pose
//! ([`WALK_UPPER_CLIP`]) onto its legs ([`graft`]). He walks at the speed the clip's planted
//! feet slide back at ([`stride_speed`]), so the feet keep their place on the floor; the
//! data's walking clip has no such stride (its feet never leave the floor), so men walk at
//! [`WALK_SPEED`].

use glam::{Mat4, Vec3};
use opensh_core::angle::wrap_pi_shifted_f32;

/// Walking speed when the walking clip's stride cannot be measured ([`stride_speed`]; m/s;
/// *guess*: an unhurried walk in a narrow boat).
pub const WALK_SPEED: f32 = 1.2;
/// A body vertex within this height of the clip's lowest point stands on the floor
/// ([`stride_speed`]; m, *ours*).
pub const FOOT_PLANTED: f32 = 0.03;
/// Measured walking speeds outside this range are not taken ([`stride_speed`]; m/s,
/// *ours*: a clip whose feet barely slide marches in place).
pub const STRIDE_SPEEDS: (f32, f32) = (0.3, 3.0);
/// The walking clip: the deck-gun crew's first walk (`POS_88.anm`; the only walking clips
/// in the data are that crew's `POS_88_mers1..3`, in all three sets). It walks in place
/// over 2 s (the host moves the man); its feet stay on the floor, shuffling in a 0.16 s
/// cycle (*data*, the same in all three sets), so it gives no stride ([`stride_speed`]).
/// *Our choice* of the three.
pub const WALK_CLIP: &str = "POS_88_mers1";
/// The standing pose whose upper body (arms down at the sides) the walking clip takes
/// (`Ch_s2_id_c1`, a standing idle of the chief, arms hanging, in all three sets; its first
/// frame). *Our choice*: the data has no walking clip with the arms down.
pub const WALK_UPPER_CLIP: &str = "Ch_s2_id_c1";
/// The waist band of the graft ([`graft`]): rest-body heights (engine frame, metres from
/// the body's origin at the hips; up is +Y) below which the walking legs are kept and above
/// which the standing upper body is taken, blended between (*our choice*, read off the
/// body: feet at −0.94 m, head at +0.71 m).
pub const WALK_WAIST: (f32, f32) = (-0.05, 0.15);

/// Turn rate of a man turning to the way he walks and back to his seat's way at the end
/// (degrees per second; *guess*: a quick turn on the spot).
pub const WALK_TURN_DEGREES: f32 = 270.0;

/// A figure's walking state beyond [`Walk`]: its walking clip, its seat's rest transform
/// and the turn to the way it walks.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stride {
    /// The walking clip (index into the figure's clips); `None`: glides in his pose.
    pub clip: Option<usize>,
    /// The seat's rest transform in host space (set by [`super::CrewSet::face_watch`]);
    /// turns the way he walks into a turn about the seat's up axis.
    pub rest: Option<Mat4>,
    /// The turn (about the seat's up axis, radians, as [`super::CrewFigure::yaw`]) that
    /// faces the way he walks; `None` when not walking.
    pub heading: Option<f32>,
    /// The turn now, added to the figure's own turn (radians).
    pub turn: f32,
    /// The walking clip played at the last update.
    pub walking: bool,
    /// The speed he walks at (m/s): his walking clip's stride ([`stride_speed`]), else
    /// [`WALK_SPEED`]; `None` until measured (`CrewSet::walk`).
    pub speed: Option<f32>,
}

impl Stride {
    /// The turn about a seat with rest transform `rest` that faces host-space direction
    /// `dir` (the seat's up is its −Z, it faces its −Y at no turn); `None` for a direction
    /// along the seat's up or a degenerate transform.
    pub fn heading_for(rest: Mat4, dir: Vec3) -> Option<f32> {
        let local = rest.inverse().transform_vector3(dir);
        let flat = glam::Vec2::new(local.x, local.y);
        if !flat.is_finite() || flat.length_squared() < 1e-8 {
            return None;
        }
        Some((-flat.x).atan2(-flat.y))
    }

    /// Turns toward the heading (or back to none) at [`WALK_TURN_DEGREES`] over `dt`
    /// seconds, the shortest way round; `own` is the figure's own turn.
    pub fn turn_step(&mut self, own: f32, dt: f32) {
        let want = self.heading.map_or(0.0, |h| wrap_pi_shifted_f32(h - own));
        let step = WALK_TURN_DEGREES.to_radians() * dt.max(0.0);
        let d = wrap_pi_shifted_f32(want - self.turn);
        self.turn = wrap_pi_shifted_f32(self.turn + d.clamp(-step, step));
    }
}

/// Where a figure is.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Walk {
    /// Not decided yet (the first update places every figure without walking).
    #[default]
    Unset,
    /// Not there (hidden).
    Away,
    /// At its seat.
    Here,
    /// Its man is on the way in another figure (hidden until that one arrives).
    Waiting,
    /// On the way (host space).
    Moving {
        /// Start point.
        from: Vec3,
        /// End point.
        to: Vec3,
        /// Metres walked.
        done: f32,
        /// Takes its own seat at the end (else goes away).
        arrive: bool,
        /// Hands over to this figure at the end (a man moved to another seat).
        hand_to: Option<usize>,
    },
}

impl Walk {
    /// Drawn now.
    pub fn shown(&self) -> bool {
        matches!(self, Walk::Here | Walk::Moving { .. })
    }

    /// The way the figure walks (host space, not normalised); `None` when not walking.
    pub fn direction(&self) -> Option<Vec3> {
        match *self {
            Walk::Moving { from, to, .. } if from.distance_squared(to) > 1e-8 => Some(to - from),
            _ => None,
        }
    }

    /// Where the figure stands (host space), given its seat.
    pub fn position(&self, seat: Vec3) -> Vec3 {
        match *self {
            Walk::Moving { from, to, done, .. } => {
                let len = from.distance(to);
                if len > 1e-4 {
                    from.lerp(to, (done / len).clamp(0.0, 1.0))
                } else {
                    to
                }
            }
            _ => seat,
        }
    }

    fn wants_seat(&self) -> bool {
        matches!(
            self,
            Walk::Here | Walk::Waiting | Walk::Moving { arrive: true, .. }
        )
    }
}

/// One step of the figures of a set: `wanted` says who should be at his seat, `seats`
/// where the seats are (host space; `None`: the figure cannot walk and appears or goes at
/// once, e.g. a gun crew turning with its gun), `speeds` how fast each walks (m/s; missing:
/// [`WALK_SPEED`]), `entry` where men come from and go to.
pub fn step(
    walks: &mut [Walk],
    wanted: &[bool],
    seats: &[Option<Vec3>],
    speeds: &[f32],
    entry: Vec3,
    dt: f32,
) {
    let n = walks.len().min(wanted.len()).min(seats.len());
    // First update, and figures that cannot walk: placed at once.
    for i in 0..n {
        if walks[i] == Walk::Unset || seats[i].is_none() {
            walks[i] = if wanted[i] { Walk::Here } else { Walk::Away };
        }
    }
    // A figure waiting for a man nobody brings any more takes the normal way.
    let handed: Vec<usize> = walks
        .iter()
        .filter_map(|w| match w {
            Walk::Moving { hand_to, .. } => *hand_to,
            _ => None,
        })
        .collect();
    for (i, w) in walks.iter_mut().enumerate().take(n) {
        if *w == Walk::Waiting && !handed.contains(&i) {
            *w = Walk::Away;
        }
    }
    let leaving: Vec<usize> = (0..n)
        .filter(|&i| !wanted[i] && walks[i].wants_seat())
        .collect();
    let mut coming: Vec<usize> = (0..n)
        .filter(|&i| wanted[i] && !walks[i].wants_seat())
        .collect();
    for i in leaving {
        let (Some(seat), was_here) = (seats[i], walks[i] == Walk::Here) else {
            continue;
        };
        let from = walks[i].position(seat);
        // A man at his seat moves to a seat being taken (one walk, not two).
        let to_seat = was_here
            .then(|| coming.iter().position(|&j| walks[j] == Walk::Away))
            .flatten()
            .map(|k| coming.remove(k));
        walks[i] = match to_seat.and_then(|j| Some((j, seats[j]?))) {
            Some((j, to)) => {
                walks[j] = Walk::Waiting;
                Walk::Moving {
                    from,
                    to,
                    done: 0.0,
                    arrive: false,
                    hand_to: Some(j),
                }
            }
            None => Walk::Moving {
                from,
                to: entry,
                done: 0.0,
                arrive: false,
                hand_to: None,
            },
        };
    }
    for j in coming {
        let Some(seat) = seats[j] else { continue };
        let from = match walks[j] {
            Walk::Moving { .. } => walks[j].position(seat),
            _ => entry,
        };
        walks[j] = Walk::Moving {
            from,
            to: seat,
            done: 0.0,
            arrive: true,
            hand_to: None,
        };
    }
    // Walk on.
    let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
    for i in 0..n {
        let step = dt * speeds.get(i).copied().unwrap_or(WALK_SPEED);
        let Walk::Moving {
            from,
            to,
            done,
            arrive,
            hand_to,
        } = walks[i]
        else {
            continue;
        };
        let done = done + step;
        if done < from.distance(to) {
            walks[i] = Walk::Moving {
                from,
                to,
                done,
                arrive,
                hand_to,
            };
            continue;
        }
        walks[i] = if arrive { Walk::Here } else { Walk::Away };
        if let Some(j) = hand_to
            && walks.get(j) == Some(&Walk::Waiting)
        {
            walks[j] = Walk::Here;
        }
    }
}

/// Ends every walk at once: a man on his way to his seat is there, one leaving is gone, and
/// a man moved to another seat is at that seat (without crew life, `CrewCues::life`).
pub fn settle(walks: &mut [Walk]) {
    for i in 0..walks.len() {
        let Walk::Moving {
            arrive, hand_to, ..
        } = walks[i]
        else {
            continue;
        };
        walks[i] = if arrive { Walk::Here } else { Walk::Away };
        if let Some(j) = hand_to
            && walks.get(j) == Some(&Walk::Waiting)
        {
            walks[j] = Walk::Here;
        }
    }
    // A figure waiting for a man nobody brings any more is away.
    for w in walks.iter_mut() {
        if *w == Walk::Waiting {
            *w = Walk::Away;
        }
    }
}

/// The speed (m/s) the walking clip carries a man at: how fast its planted feet slide back
/// under the body, which walks in place (`frames`: the body's positions per baked frame,
/// engine frame, up +Y; `times`: their times). Between two frames the vertices within
/// [`FOOT_PLANTED`] of the clip's lowest point in both stand on the floor; their mean
/// horizontal move, summed over the clip's frame pairs with a planted foot, over those
/// pairs' time is the speed (*ours*): a foot that slides back while planted and is lifted
/// forward gives the walk's speed, feet that only shuffle on the floor give none. `None`
/// without such pairs or outside [`STRIDE_SPEEDS`] (the host walks at [`WALK_SPEED`] then).
pub fn stride_speed(frames: &[Vec<Vec3>], times: &[f64]) -> Option<f32> {
    let n = frames.first()?.len();
    if frames.len() < 2 || times.len() != frames.len() || frames.iter().any(|f| f.len() != n) {
        return None;
    }
    let ground = frames
        .iter()
        .flatten()
        .map(|p| p.y)
        .filter(|y| y.is_finite())
        .fold(f32::INFINITY, f32::min);
    if !ground.is_finite() {
        return None;
    }
    let floor = ground + FOOT_PLANTED;
    let (mut slide, mut time) = (glam::Vec2::ZERO, 0.0f32);
    for (f, t) in frames.windows(2).zip(times.windows(2)) {
        let dt = (t[1] - t[0]) as f32;
        if !dt.is_finite() || dt <= 1e-4 {
            continue;
        }
        let moves: Vec<glam::Vec2> = f[0]
            .iter()
            .zip(&f[1])
            .filter(|(a, b)| a.y <= floor && b.y <= floor)
            .map(|(a, b)| glam::Vec2::new(b.x - a.x, b.z - a.z))
            .collect();
        if moves.len() >= 3 {
            slide += moves.iter().sum::<glam::Vec2>() / moves.len() as f32;
            time += dt;
        }
    }
    let v = (time > 0.0).then(|| slide.length() / time)?;
    (STRIDE_SPEEDS.0..=STRIDE_SPEEDS.1)
        .contains(&v)
        .then_some(v)
}

/// The walking frames `walk` with the upper body of the standing pose `upper` (all in
/// the body's vertex order, engine frame): each vertex weighs the standing pose by its
/// rest-body height (`rest`; [`WALK_WAIST`], smooth step), so a T-posed arm (at shoulder
/// height at rest) comes wholly from the standing pose. The standing upper body follows the
/// walking hips: each frame it moves by the mean offset of the waist band's vertices.
/// `None` when the vertex counts differ or the band is empty.
pub fn graft(walk: &[Vec<Vec3>], upper: &[Vec3], rest: &[Vec3]) -> Option<Vec<Vec<Vec3>>> {
    let n = rest.len();
    if upper.len() != n || walk.iter().any(|f| f.len() != n) {
        return None;
    }
    let (lo, hi) = WALK_WAIST;
    let weight: Vec<f32> = rest
        .iter()
        .map(|p| {
            let x = ((p.y - lo) / (hi - lo)).clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        })
        .collect();
    let band: Vec<usize> = (0..n)
        .filter(|&i| rest[i].y >= lo && rest[i].y <= hi)
        .collect();
    if band.is_empty() {
        return None;
    }
    Some(
        walk.iter()
            .map(|frame| {
                let shift =
                    band.iter().map(|&i| frame[i] - upper[i]).sum::<Vec3>() / band.len() as f32;
                frame
                    .iter()
                    .zip(upper)
                    .zip(&weight)
                    .map(|((w, u), &k)| w.lerp(*u + shift, k))
                    .collect()
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graft_keeps_the_legs_and_takes_the_upper_body() {
        // Rest: a foot, a waist vertex, a hand out at shoulder height.
        let rest = [
            Vec3::new(0.0, -0.9, 0.0),
            Vec3::new(0.0, 0.05, 0.0),
            Vec3::new(0.0, 0.45, 0.8),
        ];
        // Walking: the foot steps, the body bobs up 2 cm, the hand stays out.
        let walk = vec![vec![
            Vec3::new(0.2, -0.88, 0.0),
            Vec3::new(0.0, 0.07, 0.0),
            Vec3::new(0.0, 0.47, 0.8),
        ]];
        // Standing: the hand hangs at the side.
        let upper = [
            Vec3::new(0.0, -0.9, 0.0),
            Vec3::new(0.0, 0.05, 0.0),
            Vec3::new(0.0, -0.1, 0.2),
        ];
        let g = graft(&walk, &upper, &rest).expect("same vertices");
        assert!(g[0][0].distance(walk[0][0]) < 1e-6, "the foot walks");
        assert!(
            g[0][2].distance(Vec3::new(0.0, -0.08, 0.2)) < 1e-5,
            "{}",
            g[0][2]
        );
        assert!(graft(&walk, &upper[..2], &rest).is_none());
    }

    #[test]
    fn heading_faces_the_way_walked() {
        // A seat facing host −Y with up −Z (identity): walking along −Y is no turn,
        // along +X a quarter turn, the stride turns there at its rate and back.
        let rest = Mat4::IDENTITY;
        assert!(Stride::heading_for(rest, Vec3::NEG_Y).unwrap().abs() < 1e-5);
        let h = Stride::heading_for(rest, Vec3::X).unwrap();
        // The facing of turn `h`: rot_z(−h)·(−Y) is +X.
        let facing = Mat4::from_rotation_z(-h).transform_vector3(Vec3::NEG_Y);
        assert!(facing.distance(Vec3::X) < 1e-4, "{facing}");
        assert!(Stride::heading_for(rest, Vec3::Z).is_none());
        let mut s = Stride {
            heading: Some(h),
            ..Stride::default()
        };
        s.turn_step(0.0, 0.1);
        assert!((s.turn.abs() - WALK_TURN_DEGREES.to_radians() * 0.1).abs() < 1e-4);
        s.turn_step(0.0, 1.0);
        assert!((s.turn - h).abs() < 1e-4);
        s.heading = None;
        s.turn_step(0.0, 1.0);
        assert!(s.turn.abs() < 1e-4);
    }

    #[test]
    fn a_moved_man_walks_from_seat_to_seat() {
        let seats = [Some(Vec3::ZERO), Some(Vec3::new(2.4, 0.0, 0.0))];
        let mut w = [Walk::Unset; 2];
        step(&mut w, &[true, false], &seats, &[], Vec3::Z, 0.1);
        assert_eq!(w, [Walk::Here, Walk::Away]);
        // The crew page moves him: the first figure walks over, the second waits.
        step(&mut w, &[false, true], &seats, &[], Vec3::Z, 1.0);
        assert!(w[0].shown() && !w[1].shown());
        let at = w[0].position(Vec3::ZERO);
        assert!((at.x - WALK_SPEED).abs() < 1e-4, "{at}");
        step(&mut w, &[false, true], &seats, &[], Vec3::Z, 1.5);
        assert_eq!(w, [Walk::Away, Walk::Here]);
        // He leaves the set: walks to the entry and goes.
        step(
            &mut w,
            &[false, false],
            &seats,
            &[],
            Vec3::new(2.4, 0.0, 1.2),
            0.5,
        );
        assert!(w[1].shown());
        step(
            &mut w,
            &[false, false],
            &seats,
            &[],
            Vec3::new(2.4, 0.0, 1.2),
            0.7,
        );
        assert_eq!(w[1], Walk::Away);
    }
    /// A synthetic walk in place: two feet of four sole vertices and a hip vertex, one step
    /// cycle a second, each foot planted 60 % of it and sliding back at `v` meanwhile, swung
    /// forward 10 cm up for the rest.
    fn gait(v: f32) -> (Vec<Vec<Vec3>>, Vec<f64>) {
        let foot = |phase: f32, side: f32| -> Vec<Vec3> {
            let p = phase.rem_euclid(1.0);
            let reach = v * 0.6 / 2.0;
            let (x, lift) = if p < 0.6 {
                (reach - v * p, 0.0)
            } else {
                let s = (p - 0.6) / 0.4;
                (
                    -reach + 2.0 * reach * s,
                    0.1 * (s * std::f32::consts::PI).sin(),
                )
            };
            [(0.0, 0.0), (0.2, 0.0), (0.0, 0.08), (0.2, 0.08)]
                .iter()
                .map(|(dx, dz)| Vec3::new(x + dx, -0.94 + lift, side + dz))
                .collect()
        };
        let times: Vec<f64> = (0..=40).map(|i| f64::from(i) * 0.05).collect();
        let frames = times
            .iter()
            .map(|&t| {
                let t = t as f32;
                let mut f = foot(t, -0.15);
                f.extend(foot(t + 0.5, 0.15));
                f.push(Vec3::new(0.0, 0.0, 0.0));
                f
            })
            .collect();
        (frames, times)
    }

    #[test]
    fn the_walk_speed_comes_from_the_planted_feet() {
        for v in [0.8, 1.3] {
            let (frames, times) = gait(v);
            let got = stride_speed(&frames, &times).expect("a stride");
            assert!((got - v).abs() < 1e-3, "{got} vs {v}");
        }
        // Marching in place (no slide): not measured, the host keeps the guess.
        let (frames, times) = gait(0.0);
        assert_eq!(stride_speed(&frames, &times), None);
        // Feet that shuffle back and forth on the floor (never lifted): no stride either.
        let times: Vec<f64> = (0..=20).map(|i| f64::from(i) * 0.04).collect();
        let shuffle: Vec<Vec<Vec3>> = (0..=20)
            .map(|i| {
                let x = if i % 2 == 0 { 0.1 } else { 0.3 };
                (0..4)
                    .map(|k| Vec3::new(x, -0.94, k as f32 * 0.05))
                    .collect()
            })
            .collect();
        assert_eq!(stride_speed(&shuffle, &times), None);
        assert_eq!(stride_speed(&frames[..1], &times[..1]), None);
        assert_eq!(stride_speed(&frames, &times[..3]), None);
    }

    #[test]
    fn settling_ends_every_walk_at_once() {
        let mut w = [
            Walk::Moving {
                from: Vec3::ZERO,
                to: Vec3::X,
                done: 0.2,
                arrive: true,
                hand_to: None,
            },
            Walk::Moving {
                from: Vec3::ZERO,
                to: Vec3::X,
                done: 0.2,
                arrive: false,
                hand_to: Some(2),
            },
            Walk::Waiting,
            Walk::Waiting,
            Walk::Here,
        ];
        settle(&mut w);
        assert_eq!(
            w,
            [Walk::Here, Walk::Away, Walk::Here, Walk::Away, Walk::Here]
        );
    }

    #[test]
    fn each_man_walks_at_his_own_speed() {
        let seats = [Some(Vec3::ZERO), Some(Vec3::ZERO)];
        let mut w = [Walk::Unset; 2];
        step(
            &mut w,
            &[false, false],
            &seats,
            &[0.5, 2.0],
            Vec3::X * 10.0,
            0.1,
        );
        step(
            &mut w,
            &[true, true],
            &seats,
            &[0.5, 2.0],
            Vec3::X * 10.0,
            1.0,
        );
        let at: Vec<f32> = w.iter().map(|x| x.position(Vec3::ZERO).x).collect();
        assert!(
            (at[0] - 9.5).abs() < 1e-4 && (at[1] - 8.0).abs() < 1e-4,
            "{at:?}"
        );
    }
}
