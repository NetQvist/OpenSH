//! The gull flock near land and around ships (`documentation/rendering/animation.md`,
//! "Gulls"): ten birds that come out when the player's boat nears land, hold on the boat,
//! then follow a ship passing close or circle the boat, and leave when the land is gone.
//!
//! The flock is a pure function of game time, the run's seed and the world it is handed
//! ([`FlockWorld`]: the player's boat, the units and the land at each lattice time). It
//! moves on a fixed lattice of game time ([`STEP_S`]); [`Flock::advance`] steps it up to a
//! time, so a flock stepped every frame and one caught up at once are the same, and the
//! camera never feeds it. Draws are counter-based on the seed, the placement and the bird.
//!
//! Distances of the rule are in scene units of [`SCENE_UNIT_M`]; positions are in the
//! mission frame (metres, engine axes: `x` east, `y` up, `z` south).

use glam::DVec3;
use opensh_core::rng::{splitmix64, unit_f64};

/// The lattice step (s): the simulation's 20 Hz (*ours*).
pub const STEP_S: f64 = 0.05;
/// Birds in the flock (*reference*).
pub const BIRDS: usize = 10;
/// One scene unit of the rule in metres (*reference*; A?: the scale is to be confirmed by
/// observation).
pub const SCENE_UNIT_M: f64 = 10.0;
/// Seconds between two looks at the land (*reference*).
pub const LAND_CHECK_S: f64 = 1.0;
/// The flock comes out this far from the boat toward the land's centre (units,
/// *reference*).
pub const PLACE_TOWARD_LAND: f64 = 100.0;
/// ... at this height (units, *reference*).
pub const PLACE_HEIGHT: f64 = 4.0;
/// ... each bird scattered up to this far across and a quarter of it up and down (units,
/// *guess*: "slightly scattered").
pub const PLACE_SCATTER: f64 = 3.0;
/// The birds hold on the boat this long after they came out before they look for a ship
/// (s, *reference*).
pub const HOLD_S: f64 = 150.0;
/// A ship this close to the boat is followed (units, *reference*).
pub const FOLLOW_PICK: f64 = 80.0;
/// ... while she stays this close (units, *reference*) ...
pub const FOLLOW_KEEP: f64 = 160.0;
/// ... for at most this long (s, *reference*).
pub const FOLLOW_MAX_S: f64 = 150.0;
/// The circle around the boat: radius (units, *reference*) ...
pub const CIRCLE_RADIUS: f64 = 20.0;
/// ... height `CIRCLE_RISE (sin t + 1)` (units, *reference*) ...
pub const CIRCLE_RISE: f64 = 2.0;
/// ... with `t` the game time over this (s, *reference*): one turn in 2π · 30 ≈ 188 s.
pub const CIRCLE_TIME_S: f64 = 30.0;
/// With the land gone the flock is hidden once no bird is this close to the boat (units,
/// *reference*).
pub const HIDE_RANGE: f64 = 100.0;
/// Alignment: the steer toward the other birds' mean velocity, per second (*reference*).
pub const ALIGN_WEIGHT: f64 = 1.5;
/// Steering to the goal, per second (*reference*: half weight).
pub const GOAL_WEIGHT: f64 = 0.5;
/// The speed a bird steers for on its way to the goal (velocity units of [`SPEED_MAX`];
/// *our fit*: 15 m/s, a gull's cruise, at [`RATE`]).
pub const CRUISE: f64 = 0.25;
/// A bird steers for the goal at the distance over this (s) when nearer, so it slows as it
/// comes in (*ours*).
pub const ARRIVE_S: f64 = 8.0;
/// The push away from a unit a bird comes within its half length and [`AVOID_MARGIN`] of,
/// per second (*guess*).
pub const AVOID_WEIGHT: f64 = 1.0;
/// See [`AVOID_WEIGHT`] (units, *guess*).
pub const AVOID_MARGIN: f64 = 0.5;
/// A bird lower than this over the sea or the ground climbs (units, *reference*).
pub const GROUND_CLEAR: f64 = 2.1;
/// The climb's push, per second (*guess*).
pub const GROUND_WEIGHT: f64 = 1.0;
/// Speed damping, per second (*guess*).
pub const DAMPING: f64 = 0.1;
/// Speeds are held between these (velocity units, *reference*) ...
pub const SPEED_MIN: f64 = 0.1;
/// ... see [`SPEED_MIN`].
pub const SPEED_MAX: f64 = 1.0;
/// ... and move a bird this many scene units a second per velocity unit (*reference*): 6
/// to 60 m/s.
pub const RATE: f64 = 6.0;
/// Bank = this × the turn rate (rad per rad/s, *reference*), into the turn.
pub const BANK_PER_TURN: f64 = 20.0;
/// The bank is held within this (rad, *ours*: about 70°).
pub const BANK_MAX: f64 = 1.2;
/// Each bird keeps its own place around the goal, up to this far across and a quarter of
/// it up and down (units, *ours*: with no separation term the birds would otherwise
/// gather on one point).
pub const GOAL_SPREAD: f64 = 2.0;
/// A gap in time longer than this is not caught up: the flock starts afresh, hidden
/// (s, *ours*: a loaded save or a jump of the clock).
pub const MAX_CATCH_UP_S: f64 = 3600.0;

/// A unit the birds avoid, and follow when it is a ship, at a lattice time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlockUnit {
    /// Its identity (the same unit has the same id at every time).
    pub id: u64,
    /// Position (mission frame, m).
    pub position: DVec3,
    /// Half its length (m).
    pub radius: f64,
    /// A surface ship the birds may follow.
    pub ship: bool,
}

/// What the flock sees of the world at a lattice time. The game hands the player's path,
/// the units and the land; tests hand a made-up world.
pub trait FlockWorld {
    /// The player's boat at game time `t` (mission frame, m); `None`: no boat (the flock
    /// stays hidden).
    fn boat(&self, t: f64) -> Option<DVec3>;
    /// The units at game time `t`, the player's boat left out, into `out` (cleared).
    fn units(&self, t: f64, out: &mut Vec<FlockUnit>);
    /// The centre of the land within one land cell of `at` (mission frame, m; the height is
    /// not used); `None`: no land near.
    fn land_near(&mut self, at: DVec3) -> Option<DVec3>;
    /// The height of the ground or the sea (whichever is higher) under `x`, `z` (m).
    fn ground(&mut self, x: f64, z: f64) -> f64;
}

/// Where the birds fly to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Goal {
    /// Over the boat.
    Hold,
    /// Over a ship (by [`FlockUnit::id`]) since a time (s).
    Follow {
        /// The ship.
        unit: u64,
        /// When the birds took her up.
        since: f64,
    },
    /// Round the boat.
    Circle,
    /// Back to the land they came from (the land is gone from near the boat; *ours*).
    Leave {
        /// The land's centre (mission frame, m).
        land: DVec3,
    },
}

/// One bird.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bird {
    /// Position (mission frame, m).
    pub position: DVec3,
    /// Velocity in velocity units (× [`RATE`] × [`SCENE_UNIT_M`] = m/s).
    velocity: DVec3,
    /// Compass heading of the horizontal velocity (rad).
    pub heading: f64,
    /// Pitch of the velocity (rad, up positive).
    pub pitch: f64,
    /// Bank (rad, starboard down positive: into a turn to starboard).
    pub bank: f64,
    /// Its own place around the goal (m).
    spread: DVec3,
}

impl Bird {
    /// Speed (m/s).
    pub fn speed(&self) -> f64 {
        self.velocity.length() * RATE * SCENE_UNIT_M
    }
}

/// The gull flock.
#[derive(Debug, Clone)]
pub struct Flock {
    seed: u64,
    /// The next lattice step's index (its time is `tick × STEP_S`).
    tick: u64,
    /// The birds while the flock is out (empty while hidden).
    birds: Vec<Bird>,
    /// The birds' positions one lattice step before (drawn between them and `birds`).
    before: Vec<DVec3>,
    goal: Goal,
    /// When the birds may look for a ship (s).
    look_after: f64,
    /// Placements so far (each scatters afresh).
    placements: u64,
    /// The centre of the land last seen near the boat (mission frame, m).
    land: Option<DVec3>,
    /// Scratch for the units of a step.
    units: Vec<FlockUnit>,
}

/// The circle's offset from the boat at game time `t` (s), in metres.
pub fn circle_offset(t: f64) -> DVec3 {
    let a = t / CIRCLE_TIME_S;
    DVec3::new(
        CIRCLE_RADIUS * a.sin(),
        CIRCLE_RISE * (a.sin() + 1.0),
        CIRCLE_RADIUS * a.cos(),
    ) * SCENE_UNIT_M
}

/// A uniform draw in `-1..1` for `(seed, a, b, c)`.
fn draw(seed: u64, a: u64, b: u64, c: u64) -> f64 {
    let h = splitmix64(seed ^ splitmix64(a ^ splitmix64(b ^ splitmix64(c))));
    unit_f64(h) * 2.0 - 1.0
}

/// The compass heading of a direction (rad; north is −z).
fn heading_of(v: DVec3) -> f64 {
    v.x.atan2(-v.z)
}

impl Flock {
    /// A hidden flock for a run's seed, at game time 0.
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            tick: 0,
            birds: Vec::new(),
            before: Vec::new(),
            goal: Goal::Hold,
            look_after: 0.0,
            placements: 0,
            land: None,
            units: Vec::new(),
        }
    }

    /// The game time the flock has been stepped to (s).
    pub fn time(&self) -> f64 {
        self.tick as f64 * STEP_S
    }

    /// The flock is out (birds to draw, the gulls heard).
    pub fn is_out(&self) -> bool {
        !self.birds.is_empty()
    }

    /// The birds (none while hidden).
    pub fn birds(&self) -> &[Bird] {
        &self.birds
    }

    /// Where the birds fly to.
    pub fn goal(&self) -> Goal {
        self.goal
    }

    /// Where bird `i` is drawn at game time `t` (s, at or after [`Flock::time`]): between
    /// its last two lattice steps, so it moves smoothly at any frame rate, one step behind
    /// the flock.
    pub fn drawn_position(&self, i: usize, t: f64) -> Option<DVec3> {
        let b = self.birds.get(i)?;
        let s = ((t - self.time()) / STEP_S).clamp(0.0, 1.0);
        Some(
            self.before
                .get(i)
                .map_or(b.position, |p| p.lerp(b.position, s)),
        )
    }

    /// The flock's centre while it is out: where the gulls are heard from.
    pub fn centre(&self) -> Option<DVec3> {
        (!self.birds.is_empty())
            .then(|| self.birds.iter().map(|b| b.position).sum::<DVec3>() / self.birds.len() as f64)
    }

    /// Hides the flock and puts its clock at the lattice time at or before `t` (s).
    pub fn reset(&mut self, t: f64) {
        self.birds.clear();
        self.before.clear();
        self.goal = Goal::Hold;
        self.land = None;
        self.tick = (t.max(0.0) / STEP_S).floor() as u64;
    }

    /// Steps the flock on its lattice up to game time `to` (s). Returns the steps taken. A
    /// clock that went back, or a gap over [`MAX_CATCH_UP_S`], starts it afresh, hidden.
    pub fn advance(&mut self, to: f64, world: &mut impl FlockWorld) -> usize {
        let now = self.time();
        if to < now - STEP_S || to - now > MAX_CATCH_UP_S {
            self.reset(to);
            return 0;
        }
        let mut steps = 0;
        while (self.tick + 1) as f64 * STEP_S <= to + 1e-9 {
            self.tick += 1;
            self.step(world);
            steps += 1;
        }
        steps
    }

    /// One lattice step at the new tick's time.
    fn step(&mut self, world: &mut impl FlockWorld) {
        let t = self.time();
        let Some(boat) = world.boat(t) else {
            self.birds.clear();
            return;
        };
        let check_every = (LAND_CHECK_S / STEP_S).round().max(1.0) as u64;
        let checking = self.tick.is_multiple_of(check_every);
        // A hidden flock between two looks needs no units.
        let mut units = std::mem::take(&mut self.units);
        units.clear();
        if checking || !self.birds.is_empty() {
            world.units(t, &mut units);
        }
        if checking {
            self.check(t, boat, &units, world);
        }
        if !self.birds.is_empty() {
            self.fly(t, boat, &units, world);
        }
        self.units = units;
    }

    /// The once-a-second look at the land and the ships.
    fn check(&mut self, t: f64, boat: DVec3, units: &[FlockUnit], world: &mut impl FlockWorld) {
        let land = world.land_near(boat);
        if land.is_some() {
            self.land = land;
        }
        match (land, self.birds.is_empty()) {
            (Some(land), true) => self.place(t, boat, land),
            (Some(_), false) => {
                if matches!(self.goal, Goal::Leave { .. }) {
                    self.goal = Goal::Hold;
                    self.look_after = t + HOLD_S;
                }
            }
            (None, true) => {}
            (None, false) => {
                if !matches!(self.goal, Goal::Leave { .. }) {
                    let land = self.land.unwrap_or(boat);
                    self.goal = Goal::Leave { land };
                }
                let near = self
                    .birds
                    .iter()
                    .any(|b| b.position.distance(boat) < HIDE_RANGE * SCENE_UNIT_M);
                if !near {
                    self.birds.clear();
                }
                return;
            }
        }
        if self.birds.is_empty() {
            return;
        }
        // Following: the ship gone, too far or followed long enough ends it.
        if let Goal::Follow { unit, since } = self.goal {
            let keep = units.iter().find(|u| u.id == unit).is_some_and(|u| {
                horizontal(u.position - boat) <= FOLLOW_KEEP * SCENE_UNIT_M
                    && t - since < FOLLOW_MAX_S
            });
            if !keep {
                self.goal = Goal::Circle;
                self.look_after = t + HOLD_S;
            }
            return;
        }
        if t >= self.look_after {
            let pick = units
                .iter()
                .filter(|u| u.ship)
                .map(|u| (u, horizontal(u.position - boat)))
                .filter(|(_, d)| *d <= FOLLOW_PICK * SCENE_UNIT_M)
                .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.id.cmp(&b.0.id)));
            self.goal = match pick {
                Some((u, _)) => Goal::Follow {
                    unit: u.id,
                    since: t,
                },
                None => Goal::Circle,
            };
        }
    }

    /// The flock comes out toward `land` from `boat`.
    fn place(&mut self, t: f64, boat: DVec3, land: DVec3) {
        let toward = DVec3::new(land.x - boat.x, 0.0, land.z - boat.z);
        let dir = toward.try_normalize().unwrap_or(DVec3::X);
        let ahead = boat + dir * PLACE_TOWARD_LAND * SCENE_UNIT_M;
        let anchor = DVec3::new(ahead.x, PLACE_HEIGHT * SCENE_UNIT_M, ahead.z);
        let p = self.placements;
        self.placements += 1;
        let seed = self.seed;
        let d = |bird: usize, axis: u64| draw(seed, p, bird as u64, axis);
        self.birds = (0..BIRDS)
            .map(|i| {
                let scatter = DVec3::new(d(i, 0), 0.25 * d(i, 1), d(i, 2)) * PLACE_SCATTER;
                let spread = DVec3::new(d(i, 3), 0.25 * d(i, 4), d(i, 5)) * GOAL_SPREAD;
                let position = anchor + scatter * SCENE_UNIT_M;
                let velocity = (boat - position).try_normalize().unwrap_or(-dir) * SPEED_MIN;
                Bird {
                    position,
                    velocity,
                    heading: heading_of(velocity),
                    pitch: 0.0,
                    bank: 0.0,
                    spread: spread * SCENE_UNIT_M,
                }
            })
            .collect();
        self.before.clear();
        self.goal = Goal::Hold;
        self.look_after = t + HOLD_S;
    }

    /// The goal point of the flock at `t` (before each bird's own place).
    fn goal_point(&self, t: f64, boat: DVec3, units: &[FlockUnit]) -> DVec3 {
        let lift = DVec3::Y * PLACE_HEIGHT * SCENE_UNIT_M;
        match self.goal {
            Goal::Hold => boat + lift,
            Goal::Follow { unit, .. } => {
                units
                    .iter()
                    .find(|u| u.id == unit)
                    .map_or(boat, |u| u.position)
                    + lift
            }
            Goal::Circle => DVec3::new(boat.x, 0.0, boat.z) + circle_offset(t),
            Goal::Leave { land } => DVec3::new(land.x, 0.0, land.z) + lift,
        }
    }

    /// Moves the birds one step: alignment, goal, avoidance and the ground, damped and
    /// clamped.
    fn fly(&mut self, t: f64, boat: DVec3, units: &[FlockUnit], world: &mut impl FlockWorld) {
        let goal = self.goal_point(t, boat, units);
        self.before.clear();
        self.before.extend(self.birds.iter().map(|b| b.position));
        let n = self.birds.len() as f64;
        let sum: DVec3 = self.birds.iter().map(|b| b.velocity).sum();
        let unit_m = SCENE_UNIT_M;
        let next: Vec<Bird> = self
            .birds
            .iter()
            .map(|b| {
                let v = b.velocity;
                // Alignment with the others' mean velocity.
                let others = if n > 1.0 { (sum - v) / (n - 1.0) } else { v };
                let mut steer = (others - v) * ALIGN_WEIGHT;
                // To the goal, slowing on the way in.
                let to_goal = (goal + b.spread - b.position) / unit_m;
                let dist = to_goal.length();
                let want = (dist / (ARRIVE_S * RATE)).min(CRUISE);
                let desired = to_goal.try_normalize().unwrap_or(DVec3::ZERO) * want;
                steer += (desired - v) * GOAL_WEIGHT;
                // Away from the units close by.
                for u in units {
                    let away = b.position - u.position;
                    let reach = u.radius + AVOID_MARGIN * unit_m;
                    if away.length_squared() < reach * reach {
                        steer += away.try_normalize().unwrap_or(DVec3::Y) * AVOID_WEIGHT;
                    }
                }
                // Up from the ground or the sea.
                let ground = world.ground(b.position.x, b.position.z);
                if b.position.y - ground < GROUND_CLEAR * unit_m {
                    steer += DVec3::Y * GROUND_WEIGHT;
                }
                let mut nv = (v + steer * STEP_S) * (1.0 - DAMPING * STEP_S);
                let speed = nv.length();
                nv = match nv.try_normalize() {
                    Some(d) => d * speed.clamp(SPEED_MIN, SPEED_MAX),
                    None => v,
                };
                let position = b.position + nv * RATE * unit_m * STEP_S;
                let heading = heading_of(nv);
                let mut turn = heading - b.heading;
                turn = (turn + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                    - std::f64::consts::PI;
                let bank = (BANK_PER_TURN * turn / STEP_S).clamp(-BANK_MAX, BANK_MAX);
                Bird {
                    position,
                    velocity: nv,
                    heading,
                    pitch: nv.y.atan2(horizontal(nv)),
                    bank,
                    spread: b.spread,
                }
            })
            .collect();
        self.birds = next;
    }
}

/// Horizontal length of a vector.
fn horizontal(v: DVec3) -> f64 {
    v.x.hypot(v.z)
}

#[cfg(test)]
mod tests;
