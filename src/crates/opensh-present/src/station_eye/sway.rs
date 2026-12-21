//! A camera chain's pendulums in motion (`documentation/game/rendering.md`, "Cameras"): the
//! mechanical pendulum that the mount's motion and gravity swing, the shock pendulum that
//! blasts and collisions kick ([`SwayState`]).

use std::f64::consts::TAU;

use glam::{DQuat, DVec3};
use opensh_formats::controllers::PropertyTree;

/// Gravity in the pendulums' spring (m/s²): the spring is `Elasticity` × g (*reference*).
pub const G: f64 = 9.81;
/// The longest pendulum step (s; *reference*): a frame's time is cut into steps no longer.
pub const MAX_STEP: f64 = 1.0 / 30.0;
/// A push acts over one step of this length: a push `p` adds `p × PUSH_SECONDS` rad/s to
/// the swing's rate (*our reading*: the pushes' sizes are the reference's, their unit is
/// not given).
pub const PUSH_SECONDS: f64 = MAX_STEP;
/// The shock pendulum's push: `impact × Coef × SHOCK_PUSH_SHARE`, at most
/// [`SHOCK_PUSH_MAX`] (*reference*).
pub const SHOCK_PUSH_SHARE: f64 = 0.2;
/// The shock pendulum's largest push (*reference*).
pub const SHOCK_PUSH_MAX: f64 = 50.0;
/// The mechanical pendulum's largest push (*reference*).
pub const MECH_PUSH_MAX: f64 = 7.0;
/// A collision's push on the mechanical pendulum: `max(MECH_NEAR / distance, 1) ×
/// strength` (*reference*).
pub const MECH_NEAR: f64 = 0.1;
/// A hit pushes the mechanical pendulum only above this energy (*reference*).
pub const MECH_HIT_FLOOR: f64 = 10_000.0;
/// A hit's push on the mechanical pendulum per unit of energy (*reference*).
pub const MECH_HIT_SCALE: f64 = 1e-5;
/// Frames further apart than this (seconds of shown time) start the swing again at rest
/// (*ours*: a load, a jump of the clock, high time compression).
pub const MAX_FRAME: f64 = 0.25;
/// Jolts waiting to be felt, at most (*ours*).
const MAX_PENDING: usize = 32;

/// One pendulum of a camera chain (*data*: `CElasticPendulum` `Elasticity`, `Dumper` and
/// `MaxAngle`, and the controller's `Coef`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pendulum {
    /// `Elasticity`: the spring in units of g.
    pub elasticity: f64,
    /// `Dumper`: the damping ratio.
    pub dumper: f64,
    /// `MaxAngle` (degrees): the swing's limit either way.
    pub max_angle_deg: f64,
    /// `Coef`: the share of an impact that pushes it.
    pub coef: f64,
}

impl Pendulum {
    /// A pendulum of the given data values.
    pub const fn new(elasticity: f64, dumper: f64, max_angle_deg: f64, coef: f64) -> Self {
        Self {
            elasticity,
            dumper,
            max_angle_deg,
            coef,
        }
    }

    /// The pendulum under `at` (`CMechPendulum.CElasticPendulum` or `CElasticPendulum`) of a
    /// controller; `None` without a spring (nothing would bring the camera back; *ours*).
    pub(super) fn read(t: &PropertyTree, at: &str) -> Option<Self> {
        let n = |key: &str| t.number(&format!("{at}.{key}"));
        let p = Self::new(
            n("Elasticity")?,
            n("Dumper").unwrap_or(0.0),
            n("MaxAngle").unwrap_or(0.0),
            t.number("Coef").unwrap_or(0.0),
        );
        (p.elasticity > 0.0).then_some(p)
    }

    /// The spring (1/s²): `Elasticity` × g (*reference*).
    pub fn spring(&self) -> f64 {
        self.elasticity.max(0.0) * G
    }

    /// The damping (1/s): 2 √spring × `Dumper` (*reference*).
    pub fn damping(&self) -> f64 {
        2.0 * self.spring().sqrt() * self.dumper.max(0.0)
    }

    /// The swing's limit (radians).
    pub fn max_angle(&self) -> f64 {
        self.max_angle_deg.max(0.0).to_radians()
    }

    /// The undamped period (s).
    pub fn period(&self) -> f64 {
        TAU / self.spring().sqrt().max(1e-9)
    }

    /// The push a blast or a collision of `impact` gives this pendulum as a shock pendulum:
    /// `min(impact × Coef × 0.2, 50)` (*reference*).
    pub fn shock_push(&self, impact: f64) -> f64 {
        (impact.max(0.0) * self.coef * SHOCK_PUSH_SHARE).min(SHOCK_PUSH_MAX)
    }
}

/// A collision's push on a mechanical pendulum: `min(max(0.1 / distance, 1) × strength, 7)`
/// (*reference*), `distance` from the contact (m).
pub fn collision_push(strength: f64, distance: f64) -> f64 {
    let near = (MECH_NEAR / distance.max(1e-3)).max(1.0);
    (near * strength.max(0.0)).min(MECH_PUSH_MAX)
}

/// A hit's push on a mechanical pendulum: `min(energy × 1e-5, 7)` above an energy of 10,000,
/// none below (*reference*).
pub fn hit_push(energy: f64) -> f64 {
    if energy > MECH_HIT_FLOOR {
        (energy * MECH_HIT_SCALE).min(MECH_PUSH_MAX)
    } else {
        0.0
    }
}

/// A camera chain's pendulums (`documentation/game/rendering.md`, "Cameras").
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CameraSway {
    /// The mechanical pendulum (`MechShocksPendulum`): gravity and the mount's acceleration
    /// swing it, collisions and hits push it. Without it the camera rides rigidly with the
    /// hull.
    pub mech: Option<Pendulum>,
    /// The shock pendulum (`ShocksCollision`): blasts and collisions push it.
    pub shock: Option<Pendulum>,
}

impl CameraSway {
    /// No pendulum.
    pub const NONE: Self = Self {
        mech: None,
        shock: None,
    };

    /// A shock pendulum alone.
    pub const fn shock(p: Pendulum) -> Self {
        Self {
            mech: None,
            shock: Some(p),
        }
    }
}

/// One pendulum's swing about the hull's axes: pitch (bow up) and roll (starboard down) in
/// radians, and their rates (rad/s).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Swing {
    /// Pitch and roll.
    pub angle: [f64; 2],
    /// Their rates.
    pub rate: [f64; 2],
}

impl Swing {
    /// Swings for `dt` seconds towards `rest` (pitch, roll) with the spring scaled by
    /// `drive` (0..1): steps of at most [`MAX_STEP`] (finer for a spring that needs it), the
    /// spring taken explicitly and the damping implicitly (stable at any damping), each angle
    /// held at ±`MaxAngle` (the rate stops there).
    pub fn advance(&mut self, p: &Pendulum, rest: [f64; 2], drive: f64, dt: f64) {
        if !(dt.is_finite() && dt > 0.0) {
            return;
        }
        let k = p.spring() * drive.clamp(0.0, 1.0);
        let c = p.damping();
        let limit = p.max_angle();
        let longest = MAX_STEP.min(1.0 / p.spring().sqrt().max(1e-9));
        let n = (dt / longest).ceil().clamp(1.0, 100_000.0) as usize;
        let h = dt / n as f64;
        for _ in 0..n {
            for ((angle, rate), rest) in self.angle.iter_mut().zip(&mut self.rate).zip(rest) {
                let r = (*rate + h * k * (rest - *angle)) / (1.0 + h * c);
                let a = *angle + h * r;
                if a.abs() > limit {
                    *angle = a.clamp(-limit, limit);
                    *rate = 0.0;
                } else {
                    *angle = a;
                    *rate = r;
                }
            }
        }
    }

    /// A push of size `push` along `dir` (pitch, roll shares).
    pub fn push(&mut self, dir: [f64; 2], push: f64) {
        for (rate, d) in self.rate.iter_mut().zip(dir) {
            *rate += d * push * PUSH_SECONDS;
        }
    }
}

/// The rest (pitch, roll) of a mechanical pendulum pulled by `force` (the hull's frame: the
/// up axis plus the mount's motion over g, capped at length 1, *reference*; the motion taken
/// as the mount's acceleration, *our reading*), and the share of its spring that pull gives
/// (its length, at most 1).
pub fn rest_angles(force: DVec3) -> ([f64; 2], f64) {
    let len = force.length();
    if len.is_nan() || len <= 1e-9 {
        return ([0.0; 2], 0.0);
    }
    let f = force / len;
    ([f.z.atan2(f.y), f.x.clamp(-1.0, 1.0).asin()], len.min(1.0))
}

/// What jolts a camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JoltKind {
    /// A blast whose effective charge at the boat is `impact`.
    Blast {
        /// The impact.
        impact: f64,
    },
    /// A collision of the boat with closing speed `strength` (m/s).
    Collision {
        /// The strength.
        strength: f64,
    },
}

/// A blast or a collision the camera feels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Jolt {
    /// When (simulation seconds).
    pub at: f64,
    /// Where it came from (mission frame).
    pub from: DVec3,
    /// What.
    pub kind: JoltKind,
}

/// The camera's mount at one moment of shown time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mount {
    /// Shown simulation time (s).
    pub at: f64,
    /// The mount's place (mission frame).
    pub position: DVec3,
    /// The hull's rotation (model to mission frame).
    pub hull: DQuat,
}

/// A camera's pendulums in motion: a function of the mount's track, the jolts and the
/// time steps alone ([`SwayState::advance`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SwayState {
    /// The mechanical pendulum's swing under gravity and the mount's motion.
    hull: Swing,
    /// The mechanical pendulum's swing from pushes (apart, so a stabilised view keeps it).
    kick: Swing,
    /// The shock pendulum's swing.
    shock: Swing,
    /// The mount's last places (time, mission frame), newest last.
    track: Vec<(f64, DVec3)>,
    /// Shown time of the last step.
    last: Option<f64>,
    /// Jolts not yet felt.
    pending: Vec<Jolt>,
}

impl SwayState {
    /// A jolt to be felt once the shown time reaches it.
    pub fn jolt(&mut self, j: Jolt) {
        if self.pending.len() >= MAX_PENDING {
            self.pending.remove(0);
        }
        self.pending.push(j);
    }

    /// Forgets the swing (another camera): the next step starts at rest. Waiting jolts stay.
    pub fn restart(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        *self = Self {
            pending,
            ..Self::default()
        };
    }

    /// Moves the pendulums of a camera with `sway` to the mount's moment: the jolts due by
    /// then push, gravity and the mount's acceleration pull the mechanical pendulum. A step
    /// back in time or longer than [`MAX_FRAME`] starts again at rest; no time passed, no
    /// change.
    pub fn advance(&mut self, sway: &CameraSway, mount: &Mount) {
        let dt = self.last.map_or(f64::INFINITY, |t| mount.at - t);
        if !(0.0..=MAX_FRAME).contains(&dt) {
            self.settle(sway, mount);
            return;
        }
        if dt <= 0.0 {
            return;
        }
        let accel = self.follow(mount);
        let to_hull = mount.hull.inverse();
        let (rest, drive) = rest_angles(to_hull * DVec3::Y + to_hull * accel / G);
        let (due, later): (Vec<Jolt>, Vec<Jolt>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|j| j.at <= mount.at);
        self.pending = later;
        for j in &due {
            self.feel(sway, mount, j);
        }
        match sway.mech {
            Some(m) => {
                self.hull.advance(&m, rest, drive, dt);
                self.kick.advance(&m, [0.0; 2], 1.0, dt);
            }
            None => {
                self.hull = Swing::default();
                self.kick = Swing::default();
            }
        }
        match sway.shock {
            Some(s) => self.shock.advance(&s, [0.0; 2], 1.0, dt),
            None => self.shock = Swing::default(),
        }
        self.last = Some(mount.at);
    }

    /// The swing the hull's motion gives (pitch, roll; radians about the hull's axes): none
    /// for a camera without a mechanical pendulum, which rides rigidly with the hull.
    pub fn hull_swing(&self) -> [f64; 2] {
        self.hull.angle
    }

    /// The swing the jolts give (both pendulums' pushes).
    pub fn kick_swing(&self) -> [f64; 2] {
        [
            self.kick.angle[0] + self.shock.angle[0],
            self.kick.angle[1] + self.shock.angle[1],
        ]
    }

    /// The jolts waiting.
    pub fn pending(&self) -> &[Jolt] {
        &self.pending
    }

    /// Starts at rest at the mount's moment: the mechanical pendulum hanging plumb (its rest
    /// under gravity alone), no kicks, the jolts before it dropped.
    fn settle(&mut self, sway: &CameraSway, mount: &Mount) {
        let (rest, _) = rest_angles(mount.hull.inverse() * DVec3::Y);
        self.hull = match sway.mech {
            Some(m) => {
                let limit = m.max_angle();
                Swing {
                    angle: rest.map(|a| a.clamp(-limit, limit)),
                    rate: [0.0; 2],
                }
            }
            None => Swing::default(),
        };
        self.kick = Swing::default();
        self.shock = Swing::default();
        self.track = vec![(mount.at, mount.position)];
        self.pending.retain(|j| j.at > mount.at);
        self.last = Some(mount.at);
    }

    /// Adds the mount's place to its track; its acceleration (mission frame, m/s²) from the
    /// last three places (zero until there are three).
    fn follow(&mut self, mount: &Mount) -> DVec3 {
        let accel = match self.track.as_slice() {
            [(t0, p0), (t1, p1)] if t1 > t0 && mount.at > *t1 => {
                let v1 = (*p1 - *p0) / (t1 - t0);
                let v2 = (mount.position - *p1) / (mount.at - t1);
                (v2 - v1) / (0.5 * (mount.at - t0))
            }
            _ => DVec3::ZERO,
        };
        self.track.push((mount.at, mount.position));
        if self.track.len() > 2 {
            self.track.remove(0);
        }
        accel
    }

    /// A jolt's pushes, away from where it came from (the hull's frame).
    fn feel(&mut self, sway: &CameraSway, mount: &Mount, j: &Jolt) {
        let away = mount.hull.inverse() * (mount.position - j.from);
        let distance = away.length();
        let dir = if distance > 1e-6 {
            let u = away / distance;
            [-u.z, -u.x]
        } else {
            [0.0; 2]
        };
        let (impact, mech) = match j.kind {
            JoltKind::Blast { impact } => (impact, hit_push(impact)),
            JoltKind::Collision { strength } => (strength, collision_push(strength, distance)),
        };
        if let Some(s) = sway.shock {
            self.shock.push(dir, s.shock_push(impact));
        }
        if sway.mech.is_some() {
            self.kick.push(dir, mech);
        }
    }
}
