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

/// Damping ratio of the hanging items (our choice: they swing a few times and settle).
const PENDULUM_DAMPING: f32 = 0.08;
/// The pendulums' step (s of game time): they run on a fixed lattice of game time.
const PENDULUM_STEP: f64 = 1.0 / 120.0;
/// Seconds of the hull's motion the hanging items remember (*our choice*: at the damping
/// above their swing from before has died down to under a thousandth): a room not shown
/// keeps the hull's attitude this long ([`InteriorPose::record_hull`]) and swings its
/// items over it when shown again.
pub const PENDULUM_MEMORY: f64 = 30.0;

/// Swing state of one pendulum: small rotation angles about the room's X and Z axes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Swing {
    angle: Vec2,
    rate: Vec2,
}

/// A room posed for one frame: dials set from an [`InteriorState`], pendulums swinging.
#[derive(Debug, Clone)]
pub struct InteriorPose {
    pose: Pose,
    rest_local: Vec<Mat4>,
    rest_world: Vec<Mat4>,
    swings: Vec<Swing>,
    /// The hull's attitude over the last [`PENDULUM_MEMORY`]: (game time, attitude).
    hull_log: VecDeque<(f64, HullAttitude)>,
    /// The last pendulum step run (index: time / [`PENDULUM_STEP`]).
    swung: Option<i64>,
    /// Pendulum steps run (each step of every item counts one; for checks that a room not
    /// shown does none).
    steps: u64,
}

impl InteriorPose {
    /// The room at rest.
    pub fn new(interior: &Interior) -> Self {
        let pose = Pose::new(&interior.model);
        InteriorPose {
            rest_local: interior.model.nodes.iter().map(|n| n.local).collect(),
            rest_world: pose.world().to_vec(),
            pose,
            swings: vec![Swing::default(); interior.pendulums.len()],
            hull_log: VecDeque::new(),
            swung: None,
            steps: 0,
        }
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
        while self.hull_log.len() > 2
            && self
                .hull_log
                .get(1)
                .is_some_and(|(t, _)| *t < time - PENDULUM_MEMORY - 1.0)
        {
            self.hull_log.pop_front();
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
    /// recorded hull motion ([`InteriorPose::record_hull`]: record before) on the fixed
    /// lattice of [`PENDULUM_STEP`] and composes the node transforms. The swing at a time
    /// is the same whether the room was shown all along or not: a room shown again after
    /// more than [`PENDULUM_MEMORY`] starts its items at rest that long ago.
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
        // Gravity in the room frame, and the swing that would hang along it.
        let hang = |hull: HullAttitude| {
            let down = hull.rotation().inverse() * Vec3::NEG_Y;
            let target = Quat::from_rotation_arc(Vec3::NEG_Y, down).to_scaled_axis();
            Vec2::new(target.x, target.z)
        };
        if time.is_finite() && !interior.pendulums.is_empty() {
            let lattice = |t: f64| (t / PENDULUM_STEP).floor() as i64;
            let target = lattice(time);
            let memory = (PENDULUM_MEMORY / PENDULUM_STEP) as i64;
            let first = self.hull_log.front().map_or(target, |(t, _)| lattice(*t));
            let mut k = match self.swung {
                Some(k) if target - k <= memory => k,
                // Shown for the first time, or again after long: at rest that long ago.
                _ => {
                    let k = (target - memory).max(first).min(target);
                    let rest = hang(self.hull_at(k as f64 * PENDULUM_STEP));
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
                let aim = hang(self.hull_at(k as f64 * PENDULUM_STEP));
                for (p, s) in interior.pendulums.iter().zip(&mut self.swings) {
                    let omega = (9.81 / p.length_m).sqrt();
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
