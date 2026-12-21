//! A room posed for one frame: the hull's attitude, the pendulums' swing and the dials set
//! from an [`InteriorState`].

use super::*;

/// The hull's attitude, for tilting the room and swinging pendulums.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HullAttitude {
    /// Roll in radians, positive = heeling to starboard.
    pub roll: f32,
    /// Pitch in radians, positive = bow up.
    pub pitch: f32,
}

impl HullAttitude {
    /// The room-to-world rotation (engine frame: bow −Z, starboard +X).
    pub fn rotation(self) -> Quat {
        Quat::from_rotation_x(self.pitch) * Quat::from_rotation_z(-self.roll)
    }
}

/// Gravity (m/s²) of the hanging items' swing.
const GRAVITY: f32 = 9.81;
/// Damping ratio of the hanging items (*reference*: about 0.05 / √9.81; they keep swinging
/// for tens of seconds after a shock or a turn).
pub const PENDULUM_DAMPING: f32 = 0.016;
/// Range of an item's stiffness factor `k` (*reference*): stiffness = 9.81 × `k` / length,
/// `k` drawn once per item from its node ([`stiffness_factor`]), so items do not swing in
/// step.
pub const STIFFNESS_FACTOR: [f32; 2] = [1.0, 2.0];
/// Most acceleration the items feel from the hull's motion and blasts together, in g
/// (*reference*).
pub const MAX_FORCING_G: f32 = 1.0;
/// How long a blast pushes the items (s of game time; *ours*: a short shove).
pub const BLAST_PUSH_SECONDS: f64 = 0.1;
/// The pendulums' step (s of game time): they run on a fixed lattice of game time.
const PENDULUM_STEP: f64 = 1.0 / 120.0;
/// The smallest swing that shows (radians; *ours*: 0.1°).
const VISIBLE_SWING: f32 = 0.1 * std::f32::consts::PI / 180.0;
/// The largest swing the forcing leaves (radians; *ours*: a push capped at 1 g tilts the
/// hang by at most 45°).
const LARGEST_SWING: f32 = std::f32::consts::FRAC_PI_4;
/// Shortest and longest memory of a room's hanging items (s; *ours*: the longest caps the
/// catch-up work when a room is shown again).
const MEMORY_RANGE: [f64; 2] = [30.0, 600.0];
/// Longest gap between two records of the hull's position that still gives an
/// acceleration (s; *ours*: a longer gap is a jump, not motion).
const MOTION_GAP: f64 = 1.0;

/// An item's stiffness factor `k` in [`STIFFNESS_FACTOR`], drawn from its node index (the
/// same every run).
pub fn stiffness_factor(node: usize) -> f32 {
    let bits = opensh_core::rng::splitmix64(node as u64 ^ 0x5EED_9E4D_0001_u64);
    let [lo, hi] = STIFFNESS_FACTOR;
    lo + (hi - lo) * opensh_core::rng::unit_f32(bits)
}

/// Swing state of one pendulum: small rotation angles about the room's X and Z axes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Swing {
    angle: Vec2,
    rate: Vec2,
}

/// The hull's motion the hanging items feel besides its attitude: its linear acceleration
/// from the recorded positions, and the pushes of blasts. Accelerations are in the level
/// frame (the world turned by the heading: −Z ahead, +X to starboard, +Y up), m/s².
#[derive(Debug, Clone, Default)]
struct HullMotion {
    /// The last three position records: (game time, position, heading).
    positions: VecDeque<(f64, glam::DVec3, f64)>,
    /// (game time, acceleration) from each record on: held until the next.
    accel: VecDeque<(f64, Vec3)>,
    /// (game time, push) of the blasts: each lasts [`BLAST_PUSH_SECONDS`].
    blasts: VecDeque<(f64, Vec3)>,
}

impl HullMotion {
    /// The acceleration at `time` from the records made up to then (the latest held),
    /// plus the blasts pushing then, capped at [`MAX_FORCING_G`].
    fn at(&self, time: f64) -> Vec3 {
        let i = self.accel.partition_point(|(t, _)| *t <= time);
        let held = i
            .checked_sub(1)
            .and_then(|j| self.accel.get(j))
            .filter(|(t, _)| time - *t <= MOTION_GAP)
            .map_or(Vec3::ZERO, |(_, a)| *a);
        let pushed: Vec3 = self
            .blasts
            .iter()
            .filter(|(t, _)| *t <= time && time < *t + BLAST_PUSH_SECONDS)
            .map(|(_, p)| *p)
            .sum();
        (held + pushed).clamp_length_max(MAX_FORCING_G * GRAVITY)
    }

    /// Drops records older than `before` (keeping the one in force then).
    fn trim(&mut self, before: f64) {
        while self.accel.len() > 1 && self.accel.get(1).is_some_and(|(t, _)| *t < before) {
            self.accel.pop_front();
        }
        while self
            .blasts
            .front()
            .is_some_and(|(t, _)| *t + BLAST_PUSH_SECONDS < before)
        {
            self.blasts.pop_front();
        }
    }
}

/// A room posed for one frame: dials set from an [`InteriorState`], pendulums swinging.
#[derive(Debug, Clone)]
pub struct InteriorPose {
    pose: Pose,
    rest_local: Vec<Mat4>,
    rest_world: Vec<Mat4>,
    swings: Vec<Swing>,
    /// Per pendulum: its natural angular frequency (rad/s), √(9.81 × k / length).
    omega: Vec<f32>,
    /// Seconds of the hull's motion the items remember ([`InteriorPose::memory`]).
    memory: f64,
    /// The hull's attitude over the last [`InteriorPose::memory`]: (game time, attitude).
    hull_log: VecDeque<(f64, HullAttitude)>,
    /// The hull's acceleration and the blasts over the same time.
    motion: HullMotion,
    /// The last pendulum step run (index: time / [`PENDULUM_STEP`]).
    swung: Option<i64>,
    /// Pendulum steps run (each step of every item counts one; for checks that a room not
    /// shown does none).
    steps: u64,
    /// The runners of the room's props ([`Interior::props`]), fed by
    /// [`InteriorPose::record_cues`].
    props: crate::fittings::PropSet,
}

impl InteriorPose {
    /// The room at rest.
    pub fn new(interior: &Interior) -> Self {
        let pose = Pose::new(&interior.model);
        let omega: Vec<f32> = interior
            .pendulums
            .iter()
            .map(|p| (GRAVITY * stiffness_factor(p.node) / p.length_m.max(1e-3)).sqrt())
            .collect();
        // Long enough for the slowest item's largest swing to die down below what shows:
        // a room shown again starts its items at rest that long ago without a visible jump.
        let slowest = omega.iter().copied().fold(f32::INFINITY, f32::min);
        let memory = if slowest.is_finite() && slowest > 0.0 {
            f64::from((LARGEST_SWING / VISIBLE_SWING).ln() / (PENDULUM_DAMPING * slowest))
        } else {
            0.0
        };
        InteriorPose {
            rest_local: interior.model.nodes.iter().map(|n| n.local).collect(),
            rest_world: pose.world().to_vec(),
            pose,
            swings: vec![Swing::default(); interior.pendulums.len()],
            omega,
            memory: memory.clamp(MEMORY_RANGE[0], MEMORY_RANGE[1]),
            hull_log: VecDeque::new(),
            motion: HullMotion::default(),
            swung: None,
            steps: 0,
            props: crate::fittings::PropSet::new(&interior.props),
        }
    }

    /// Gives the room's props the crew's cues of game time `time` (every frame, the room
    /// shown or not; cheap: their graphs only, posed in [`InteriorPose::update`]).
    pub fn record_cues(&mut self, interior: &Interior, time: f64, cues: &crate::crew::CrewCues) {
        self.props.record(&interior.props, time, cues);
    }

    /// Seconds of the hull's motion the hanging items remember: a room not shown keeps the
    /// hull's attitude and motion this long and swings its items over it when shown again,
    /// from rest that long before. Set from the room's slowest item: by then its largest
    /// swing has died down below 0.1° (between 30 s and 10 min, *ours*).
    pub fn memory(&self) -> f64 {
        self.memory
    }

    /// Records the hull's attitude at game time `time` (every frame, shown or not: a push).
    pub fn record_hull(&mut self, time: f64, hull: HullAttitude) {
        if !time.is_finite() {
            return;
        }
        match self.hull_log.back_mut() {
            Some(last) if last.0 >= time => {
                #[expect(clippy::float_cmp, reason = "the same sample time, not a near one")]
                let same = last.0 == time;
                if same {
                    last.1 = hull;
                }
            }
            _ => self.hull_log.push_back((time, hull)),
        }
        let before = time - self.memory - 1.0;
        while self.hull_log.len() > 2 && self.hull_log.get(1).is_some_and(|(t, _)| *t < before) {
            self.hull_log.pop_front();
        }
        self.motion.trim(before);
    }

    /// Records the hull's place at game time `time` (every simulation snapshot, shown or
    /// not): `position` in the world (metres, +Y up) and the compass `heading` (radians).
    /// The hanging items feel the hull's acceleration from these records: the velocity
    /// change between them, turned into the hull's level frame (surge, turns, heave).
    /// Records at an equal time are ignored; an earlier time starts the record anew.
    pub fn record_motion(&mut self, time: f64, position: glam::DVec3, heading: f64) {
        if !time.is_finite() || !position.is_finite() || !heading.is_finite() {
            return;
        }
        let m = &mut self.motion;
        if let Some(&(t, _, _)) = m.positions.back() {
            if t > time {
                m.positions.clear();
                m.accel.clear();
            } else if t >= time {
                return;
            }
        }
        m.positions.push_back((time, position, heading));
        while m.positions.len() > 3 {
            m.positions.pop_front();
        }
        if let (Some(&(t0, p0, _)), Some(&(t1, p1, _)), Some(&(t2, p2, h2))) =
            (m.positions.front(), m.positions.get(1), m.positions.get(2))
            && t2 - t0 <= 2.0 * MOTION_GAP
            && t1 > t0
            && t2 > t1
        {
            let v01 = (p1 - p0) / (t1 - t0);
            let v12 = (p2 - p1) / (t2 - t1);
            let world = ((v12 - v01) / (0.5 * (t2 - t0))).as_vec3();
            // World to level frame: undo the heading's turn about +Y.
            let level = Quat::from_rotation_y(h2 as f32) * world;
            if level.is_finite() {
                m.accel.push_back((time, level));
            }
        }
    }

    /// Records a blast's push at game time `time` (every frame, shown or not): an
    /// acceleration in the hull's level frame (m/s²) that lasts [`BLAST_PUSH_SECONDS`].
    /// The items feel it with the hull's own acceleration, capped at [`MAX_FORCING_G`].
    pub fn record_blast(&mut self, time: f64, push: Vec3) {
        if time.is_finite() && push.is_finite() {
            let at = self.motion.blasts.partition_point(|(t, _)| *t <= time);
            self.motion.blasts.insert(at, (time, push));
        }
    }

    /// The hull's attitude at `time` from the record (linear between records, the ends
    /// held).
    fn hull_at(&self, time: f64) -> HullAttitude {
        let i = self.hull_log.partition_point(|(t, _)| *t <= time);
        match (
            i.checked_sub(1).and_then(|j| self.hull_log.get(j)),
            self.hull_log.get(i),
        ) {
            (Some(&(ta, a)), Some(&(tb, b))) if tb > ta => {
                let w = ((time - ta) / (tb - ta)) as f32;
                HullAttitude {
                    roll: a.roll + (b.roll - a.roll) * w,
                    pitch: a.pitch + (b.pitch - a.pitch) * w,
                }
            }
            (Some(&(_, a)), _) => a,
            (None, Some(&(_, b))) => b,
            (None, None) => HullAttitude::default(),
        }
    }

    /// Pendulum steps run so far.
    pub fn pendulum_steps(&self) -> u64 {
        self.steps
    }

    /// Sets the dials from `state`, swings the pendulums up to game time `time` over the
    /// recorded hull attitude and motion ([`InteriorPose::record_hull`],
    /// [`InteriorPose::record_motion`], [`InteriorPose::record_blast`]: record before) on
    /// the fixed lattice of `PENDULUM_STEP` and composes the node transforms. Each item is
    /// a damped pendulum (stiffness 9.81 × k / length, damping ratio
    /// [`PENDULUM_DAMPING`]) pulled towards the way gravity less the hull's acceleration
    /// points in the room. The swing at a time is the same whether the room was shown all
    /// along or not: a room shown again after more than [`InteriorPose::memory`] starts its
    /// items at rest that long ago.
    pub fn update(&mut self, interior: &Interior, state: &InteriorState, time: f64) {
        for d in &interior.dials {
            let Some(&rest) = self.rest_local.get(d.node) else {
                continue;
            };
            let local = match state.value(d) {
                Some(v) => d.local_for(rest, v),
                None => rest,
            };
            self.pose.set_local(d.node, local);
        }
        // Gravity less the hull's acceleration, in the room frame, and the swing that
        // would hang along it.
        let hang = |hull: HullAttitude, accel: Vec3| {
            let pull = Vec3::NEG_Y * GRAVITY - accel;
            let down = (hull.rotation().inverse() * pull).normalize_or(Vec3::NEG_Y);
            let target = Quat::from_rotation_arc(Vec3::NEG_Y, down).to_scaled_axis();
            Vec2::new(target.x, target.z)
        };
        if time.is_finite() && !interior.pendulums.is_empty() {
            let lattice = |t: f64| (t / PENDULUM_STEP).floor() as i64;
            let target = lattice(time);
            let memory = (self.memory / PENDULUM_STEP) as i64;
            let first = self.hull_log.front().map_or(target, |(t, _)| lattice(*t));
            let mut k = match self.swung {
                Some(k) if target - k <= memory => k,
                // Shown for the first time, or again after long: at rest that long ago.
                _ => {
                    let k = (target - memory).max(first).min(target);
                    let t = k as f64 * PENDULUM_STEP;
                    let rest = hang(self.hull_at(t), self.motion.at(t));
                    for s in &mut self.swings {
                        *s = Swing {
                            angle: rest,
                            rate: Vec2::ZERO,
                        };
                    }
                    k
                }
            };
            let h = PENDULUM_STEP as f32;
            while k < target {
                k += 1;
                let t = k as f64 * PENDULUM_STEP;
                let aim = hang(self.hull_at(t), self.motion.at(t));
                for (&omega, s) in self.omega.iter().zip(&mut self.swings) {
                    let accel =
                        -omega * omega * (s.angle - aim) - 2.0 * PENDULUM_DAMPING * omega * s.rate;
                    s.rate += accel * h;
                    s.angle += s.rate * h;
                    self.steps += 1;
                }
            }
            self.swung = Some(target);
        }
        for (p, s) in interior.pendulums.iter().zip(&self.swings) {
            let (Some(&world), Some(&local)) =
                (self.rest_world.get(p.node), self.rest_local.get(p.node))
            else {
                continue;
            };
            let pivot = world.w_axis.truncate();
            let swing = Quat::from_scaled_axis(Vec3::new(s.angle.x, 0.0, s.angle.y));
            let moved = Mat4::from_translation(pivot)
                * Mat4::from_quat(swing)
                * Mat4::from_translation(-pivot)
                * world;
            // Parent at rest (pendulums hang from fixed room nodes).
            let parent = world * local.inverse();
            self.pose.set_local(p.node, parent.inverse() * moved);
        }
        let (open, since) = state.hatches.unwrap_or((false, f64::INFINITY));
        for rig in &interior.fittings {
            for n in rig.nodes() {
                if let Some(&rest) = self.rest_local.get(n) {
                    self.pose.set_local(n, rest);
                }
            }
            for (n, local) in rig.locals(open, since) {
                self.pose.set_local(n, local);
            }
        }
        for n in interior
            .props
            .iter()
            .flat_map(crate::fittings::PropRig::nodes)
        {
            if let Some(&rest) = self.rest_local.get(n) {
                self.pose.set_local(n, rest);
            }
        }
        for (n, local) in self.props.locals(&interior.props, time) {
            self.pose.set_local(n, local);
        }
        self.pose.compose(&interior.model);
    }

    /// Model-space transform of every node.
    pub fn world(&self) -> &[Mat4] {
        self.pose.world()
    }

    /// Model-space transform of each part, in [`Model::parts`] order.
    pub fn part_transforms<'a>(&'a self, model: &'a Model) -> impl Iterator<Item = Mat4> + 'a {
        self.pose.part_transforms(model)
    }
}
