//! Sinking and burning ships on screen (`documentation/rendering/sinking.md`, "Sinking ships"):
//! hull halves of a ship broken in two, the waterline foam and air bubbles of a sinking
//! hull, fires with their light and soot, oil slicks spreading on the sea, floating debris.
//!
//! Engine-neutral, like [`crate::effects`]: the caller (the game) describes each damaged
//! ship in plain values every frame ([`crate::Renderer::set_ships`]) and poses its model
//! parts with [`ShipVisual::part_pose`]; the renderer derives everything else. Stateless:
//! every derived value is a closed-form function of the inputs (times since the hit and
//! since the loss, seeds), so a frame renders the same after any history.
//!
//! What the renderer derives per ship (all CPU, see [`derive`]):
//! - **Waterline**: the hull box (or each half's) cut by the sea surface gives an oriented
//!   footprint; the ocean shader rings it with foam and boiling aerated water while the
//!   ship sinks, and a boil marks where it went under until the hull is about 40 m down.
//! - **Bubbles**: streams rising from the submerged hull (fogged under water) and bursts
//!   along the waterline.
//! - **Fire**: each [`FireSpot`] above the water is a fire ([`ShipParticles::Fire`]: the
//!   data's zone fire effect, `#Fire_small` or `#Fire_big`, flames and their smoke; the
//!   procedural black column without it), a flickering point light (hull, sea and smoke lit
//!   at night) and soot darkening the surfaces around it.
//! - **Oil**: a slick spreading from the hull (darker water without glint), drifting
//!   downwind, burning near the hull when a tanker burns.
//! - **Wetness**: the hull below its intact waterline and anything within the wash band
//!   just above the sea looks wet (darker, glossier).
//!
//! Debris is drawn as the caller's models (the data's debris library) at the poses
//! [`ShipVisual::debris`] gives.
//!
//! Motion models are our choices (marked *guess*), tuned by eye; data values (from the
//! particle library's fire, smoke, oil and bubble generators, `notes/formats/controllers/README.md`)
//! are marked *data*.

use std::f32::consts::TAU;

use glam::{Mat4, Quat, Vec2, Vec3};

use crate::effects::{SmokeEmitter, SmokeKind, rand3};
use crate::refill;

/// Most fire point lights per frame (nearest kept).
pub const MAX_SHIP_LIGHTS: usize = 8;
/// Most hull boxes (wetness, soot) per frame (nearest kept; a broken ship takes two).
pub const MAX_WET_BOXES: usize = 8;
/// Most sea-surface patches (waterline foam, boils, slicks) per frame.
pub const MAX_PATCHES: usize = 24;
/// A sinking hull's fire this far under the water (m) still burns at the waterline
/// (*guess*; was 6 m, which kept a slowly settling hull's fires burning for minutes after
/// they had gone under).
pub const FIRE_AT_WATERLINE: f32 = 3.0;
/// Most fire spots used per ship.
pub const MAX_FIRES_PER_SHIP: usize = 6;
/// Seconds afloat before a debris piece is waterlogged: from / to (seeded per piece;
/// *guess*, the data's debris controller has no properties). It then sinks at
/// [`DEBRIS_SINK_SPEED`] and is gone [`DEBRIS_SINK_DEPTH`] down.
pub const DEBRIS_LIFE: (f32, f32) = (600.0, 1200.0);
/// Sinking speed of a waterlogged piece (m/s; *guess*).
pub const DEBRIS_SINK_SPEED: f32 = 0.05;
/// Depth at which a sinking piece is dropped (m).
pub const DEBRIS_SINK_DEPTH: f32 = 3.0;
/// Seconds after the loss until the last debris piece has gone: what is left on the sea
/// where a ship went down (debris, the thinning slick) lasts this long, whatever became
/// of the hull (the caller keeps handing over a deep wreck until then).
pub const AFTERMATH: f32 = 120.0 + DEBRIS_LIFE.1 + DEBRIS_SINK_DEPTH / DEBRIS_SINK_SPEED;
/// Seconds after the loss during which the slick is fed fresh oil at full strength: the
/// particle library's sinking oil spots (`#Oil_spot`) are emitted for 90 s and each lives
/// 60 s (*data*); after that the slick thins out until [`AFTERMATH`] (*guess*).
pub const OIL_FRESH: f32 = 150.0;

/// A slick drifts at this share of the wind speed (*guess*; the surface drift of oil is a
/// few per cent of the wind).
pub const OIL_DRIFT: f32 = 0.015;

/// How a ship is lost (the simulation's loss mode, `documentation/simulation/damage.md`, "Damage").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShipLoss {
    /// Settles on an even keel until the deck is awash, then goes down.
    Founder,
    /// Goes down by the bow.
    PlungeBow,
    /// Goes down by the stern.
    PlungeStern,
    /// Rolls over.
    Capsize,
    /// The hull girder broke: two halves, each on its own path.
    BreakInTwo,
}

/// The hull as a box in model space (render frame axes: bow towards −Z, +Y up, the intact
/// waterline at y = 0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullBox {
    /// Centre of the waterplane (y = 0).
    pub centre: Vec3,
    /// Length (m).
    pub length: f32,
    /// Beam (m).
    pub beam: f32,
    /// Keel below the waterline (m).
    pub draught: f32,
    /// Deck above the waterline (m).
    pub freeboard: f32,
}

impl HullBox {
    /// Model-space corners of the part of the box between `z0` and `z1`.
    fn corners(&self, z0: f32, z1: f32) -> [Vec3; 8] {
        let (hx, c) = (0.5 * self.beam, self.centre);
        let (y0, y1) = (-self.draught, self.freeboard);
        let mut out = [Vec3::ZERO; 8];
        for (i, o) in out.iter_mut().enumerate() {
            *o = Vec3::new(
                c.x + if i & 1 == 0 { -hx } else { hx },
                if i & 2 == 0 { y0 } else { y1 },
                if i & 4 == 0 { z0 } else { z1 },
            );
        }
        out
    }

    /// Bow (−Z) and stern ends of the box in model space.
    fn ends(&self) -> (f32, f32) {
        (
            self.centre.z - 0.5 * self.length,
            self.centre.z + 0.5 * self.length,
        )
    }
}

/// A fire on a ship.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FireSpot {
    /// Where it burns, in model space (on deck).
    pub position: Vec3,
    /// Half size of the burning area (m): the radius of the footprint its flames cover.
    pub size: f32,
    /// How fiercely it burns (0 … 1).
    pub intensity: f32,
    /// A big fire (the data's big fire effect: a freight hold, burning fuel) rather than a
    /// small one (deck cargo, light structure).
    pub big: bool,
}

/// One damaged, burning or sinking ship ([`crate::Renderer::set_ships`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShipVisual<'a> {
    /// Model → render frame of the whole ship this frame: the simulation's pose (position
    /// with its sinkage, heading, pitch with trim, roll with list).
    pub pose: Mat4,
    /// The hull's box in model space.
    pub hull: HullBox,
    /// Velocity (m/s, render frame): smoke trails behind a moving ship.
    pub velocity: Vec3,
    /// How the ship is being lost; `None` while afloat.
    pub loss: Option<ShipLoss>,
    /// Seconds since the loss began (ignored without `loss`).
    pub since_loss: f32,
    /// Seconds since the first damage (oil spreads from then); 0 = undamaged.
    pub damaged_for: f32,
    /// Model-space z where a broken hull parted (used with [`ShipLoss::BreakInTwo`]).
    pub break_z: f32,
    /// Fires on board (at most [`MAX_FIRES_PER_SHIP`] used).
    pub fires: &'a [FireSpot],
    /// Oil leaking: 0 none, about 0.3 a merchant's bunkers, 1 a tanker's cargo.
    pub oil: f32,
    /// Picks the random variation; keep it fixed for the ship.
    pub seed: u32,
}

/// Everything about damaged ships in one frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct ShipsFrame<'a> {
    /// Seconds on the effects clock ([`crate::EffectsFrame::time`]).
    pub time: f64,
    /// Wind at 10 m (m/s, render frame; x and z used).
    pub wind: Vec3,
    /// The ships.
    pub ships: &'a [ShipVisual<'a>],
}

/// Which hull half a model part belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HullHalf {
    /// Forward of the break.
    Fore,
    /// Aft of the break.
    Aft,
}

/// Model → render transforms of the two halves (both the ship's pose while whole).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HalfPoses {
    /// The fore half.
    pub fore: Mat4,
    /// The aft half.
    pub aft: Mat4,
}

impl HalfPoses {
    /// The pose of `half`.
    pub fn of(&self, half: HullHalf) -> Mat4 {
        match half {
            HullHalf::Fore => self.fore,
            HullHalf::Aft => self.aft,
        }
    }
}

/// What [`ShipVisual::debris`] needs besides the ship.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DebrisSetup {
    /// Debris models (`0` = none drawn).
    pub kinds: usize,
    /// Pieces per ship.
    pub count: usize,
    /// Wind at 10 m (m/s, render frame; x and z used).
    pub wind: Vec3,
    /// The effects clock (bob phase).
    pub time: f64,
    /// Mean sea level in the render frame (−origin height: the render origin may be a
    /// camera's eye high above the sea).
    pub sea_level: f32,
    /// Model → render frame of the ship at its first damage (`None`: estimated from the
    /// pose now and the velocity).
    pub hit_pose: Option<Mat4>,
    /// Model → render frame of the ship when its loss began (`None`: estimated likewise).
    pub loss_pose: Option<Mat4>,
}

impl DebrisSetup {
    /// `kinds` models, `count` pieces, the sea at render height `sea_level`, no anchors.
    pub fn new(kinds: usize, count: usize, wind: Vec3, time: f64, sea_level: f32) -> Self {
        Self {
            kinds,
            count,
            wind,
            time,
            sea_level,
            hit_pose: None,
            loss_pose: None,
        }
    }
}

/// A floating piece of debris to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DebrisPiece {
    /// Which of the caller's debris models (`0 … kinds − 1`).
    pub kind: usize,
    /// Model → render frame: afloat at mean sea level (add the wave height at its x, z),
    /// in flight above it.
    pub transform: Mat4,
    /// Seconds it has been in the water (0 while in flight).
    pub afloat: f32,
}

/// Size of a debris piece relative to its model in the data's debris library, ± 30 %
/// per piece (*our fit*: the library's crates read 1.7–3.9 m across, the observer's
/// pieces of the original 0.3–1.5 m crates, planks and barrels, `notes/observed/combat/sinking.md`,
/// "Burning merchant afloat and her sinking").
pub const DEBRIS_SCALE: f32 = 0.4;
/// How far a floating piece's origin lies below the sea (m; *our fit*: most of a crate
/// under water, little showing).
pub const DEBRIS_FLOAT: f32 = 0.25;
/// Launch speeds of debris thrown by a blast, from / to (m/s; *our fit*: they land within
/// about 10–20 m of the hull, the observed pieces lie close along her waterline; was 9–21).
pub const DEBRIS_THROW: (f32, f32) = (5.0, 12.0);
/// Spreading speed of floating debris, from / to (m/s, decaying over 60 s; *our fit*, was
/// 0.2–0.6: the observed pieces stay close to the hull).
pub const DEBRIS_SPREAD: (f32, f32) = (0.03, 0.15);
/// Seconds over which pieces wash out of a damaged hull still afloat (*guess*).
pub const DEBRIS_WASH_OUT: f32 = 240.0;

/// Gravity on thrown debris (m/s²).
const DEBRIS_G: f32 = 9.81;

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Section motion of a hull broken in two, fitted to an observation (by an agent playing
/// the original stock game, 2026-12-12, `notes/observed/combat/sinking.md`; a C2 broken amidships
/// by one torpedo, times after the loss, which came about 2 s after the impact): the
/// halves part at once; by 16 s both lie over, rolling away from each other; by 23 s one
/// stands steep (its broken end down) while the other has turned its red underside up;
/// from 34 s only the overturned one shows, standing high by its other end at 40 s; two
/// burning pieces at 42 s. Angles and depths are
/// *guesses* within those pictures.
pub mod breakup {
    /// The halves part: each end drops this much (degrees) over [`PART_TIME`].
    pub const HINGE: f32 = 6.0;
    /// Seconds over which the halves part and settle.
    pub const PART_TIME: f32 = 10.0;
    /// Distance the halves move apart along the hull, as a share of the length.
    pub const APART: f32 = 0.03;
    /// Sideways drift of each half away from the other, as a share of the length (over
    /// [`GONE_TIME`]).
    pub const DRIFT: f32 = 0.03;
    /// Heel of both halves when they lie over (degrees, reached at [`LIE_OVER_TIME`]).
    pub const LIE_OVER: f32 = 30.0;
    /// Seconds by which both halves lie over.
    pub const LIE_OVER_TIME: f32 = 12.0;
    /// Seconds over which one half capsizes (red underside up), from / to.
    pub const CAPSIZE: (f32, f32) = (15.0, 27.0);
    /// Its final roll (degrees).
    pub const CAPSIZED_ROLL: f32 = 175.0;
    /// Seconds over which the other half stands up steep, from / to.
    pub const STEEP: (f32, f32) = (13.0, 26.0);
    /// Its trim when steep (degrees, broken end down).
    pub const STEEP_TRIM: f32 = 45.0;
    /// Seconds over which the steep half goes under, from / to.
    pub const PLUNGE: (f32, f32) = (18.0, 34.0);
    /// Seconds over which the capsized half settles by its broken end, from / to, and its
    /// trim then (degrees): its other end stands high out of the water, red side up
    /// (observed at 34 and 40 s after the loss).
    pub const CAPSIZED_TRIM_TIME: (f32, f32) = (22.0, 34.0);
    /// See [`CAPSIZED_TRIM_TIME`].
    pub const CAPSIZED_TRIM: f32 = 40.0;
    /// Seconds over which the capsized half goes under, from / to (observed: still
    /// standing high 40 s after the loss, two burning pieces left at 42 s; was 40–60 s,
    /// with the half lying flat and awash, which left nothing to see from 34 s on).
    pub const CAPSIZED_SINKS: (f32, f32) = (44.0, 70.0);
    /// By then both halves are under water (seconds after the loss).
    pub const GONE_TIME: f32 = CAPSIZED_SINKS.1;
}

/// Section motion of one half at `t` seconds after the loss (model space).
#[derive(Debug, Clone, Copy, PartialEq)]
struct HalfMotion {
    /// Trim (radians, positive raises the half's bow end, −Z).
    pitch: f32,
    /// Roll about the half's long axis (radians).
    roll: f32,
    /// Offset of the half's centre (model axes, metres).
    offset: Vec3,
}

impl ShipVisual<'_> {
    /// True if the hull is in two halves: draw the halves (the model's hidden fore/aft
    /// hull meshes) instead of the whole hull.
    pub fn is_broken(&self) -> bool {
        self.loss == Some(ShipLoss::BreakInTwo)
    }

    /// The half a model-space point (a part's origin or centre) belongs to.
    pub fn half_of(&self, model_z: f32) -> HullHalf {
        if model_z < self.break_z {
            HullHalf::Fore
        } else {
            HullHalf::Aft
        }
    }

    /// The half that capsizes (the other stands up steep and goes first); seeded.
    pub fn capsizing_half(&self) -> HullHalf {
        if rand3(self.seed, 0x6272_6b00, 0) < 0.5 {
            HullHalf::Fore
        } else {
            HullHalf::Aft
        }
    }

    /// The motion of `half` (see [`breakup`]).
    fn half_motion(&self, half: HullHalf) -> HalfMotion {
        use breakup::*;
        let t = self.since_loss.max(0.0);
        let h = &self.hull;
        let (bow, stern) = h.ends();
        let (len, end) = match half {
            HullHalf::Fore => (self.break_z - bow, -1.0),
            HullHalf::Aft => (stern - self.break_z, 1.0),
        };
        let len = len.max(1.0);
        // Rolling away from each other: the fore half one way, the aft half the other.
        let side = if rand3(self.seed, 0x6272_6b00, 1) < 0.5 {
            1.0
        } else {
            -1.0
        } * -end;
        // Positive pitch raises the −Z end: the broken end goes down.
        let down = -end;
        let part = smoothstep(0.0, PART_TIME, t);
        let mut pitch = down * HINGE.to_radians() * part;
        let mut roll = side * LIE_OVER.to_radians() * smoothstep(1.0, LIE_OVER_TIME, t);
        let mut y = -0.3 * h.draught * part;
        if half == self.capsizing_half() {
            roll += side
                * (CAPSIZED_ROLL - LIE_OVER).to_radians()
                * smoothstep(CAPSIZE.0, CAPSIZE.1, t);
            pitch += down
                * (CAPSIZED_TRIM - HINGE).max(0.0).to_radians()
                * smoothstep(CAPSIZED_TRIM_TIME.0, CAPSIZED_TRIM_TIME.1, t);
            let depth = 0.5 * len * CAPSIZED_TRIM.to_radians().sin()
                + 2.0 * (h.draught + h.freeboard)
                + h.beam
                + 10.0;
            y -= depth * smoothstep(CAPSIZED_SINKS.0, CAPSIZED_SINKS.1, t);
        } else {
            pitch += down * (STEEP_TRIM - HINGE).to_radians() * smoothstep(STEEP.0, STEEP.1, t);
            let depth = 0.5 * len * STEEP_TRIM.to_radians().sin() + h.draught + h.freeboard + 8.0;
            y -= depth * smoothstep(PLUNGE.0, PLUNGE.1, t);
        }
        // Parting along the hull and drifting apart sideways (the roll's side).
        let along = end * 0.5 * APART * h.length * part;
        let drift = -side * DRIFT * h.length * smoothstep(5.0, GONE_TIME, t);
        HalfMotion {
            pitch,
            roll,
            offset: Vec3::new(drift, y, along),
        }
    }

    /// The pose of each half (see [`breakup`]): each half pitches and rolls about its own
    /// centre and sinks on its own path, on top of the ship's pose (the simulation keeps a
    /// ship broken in sections level at its place until they are gone).
    pub fn half_poses(&self) -> HalfPoses {
        if !self.is_broken() {
            return HalfPoses {
                fore: self.pose,
                aft: self.pose,
            };
        }
        let (bow, stern) = self.hull.ends();
        let mid_y = 0.5 * (self.hull.freeboard - self.hull.draught);
        let pose_of = |half: HullHalf| {
            let z = match half {
                HullHalf::Fore => 0.5 * (bow + self.break_z),
                HullHalf::Aft => 0.5 * (self.break_z + stern),
            };
            let pivot = Vec3::new(self.hull.centre.x, mid_y, z);
            let m = self.half_motion(half);
            self.pose
                * Mat4::from_translation(pivot + m.offset)
                * Mat4::from_quat(Quat::from_rotation_x(m.pitch) * Quat::from_rotation_z(m.roll))
                * Mat4::from_translation(-pivot)
        };
        HalfPoses {
            fore: pose_of(HullHalf::Fore),
            aft: pose_of(HullHalf::Aft),
        }
    }

    /// Model → render transform for a part whose origin (or centre) is at model-space
    /// `model_z`: the ship's pose, or its half's when broken.
    pub fn part_pose(&self, model_z: f32) -> Mat4 {
        if self.is_broken() {
            self.half_poses().of(self.half_of(model_z))
        } else {
            self.pose
        }
    }

    /// Hull boxes with their poses: one, or one per half.
    fn boxes(&self) -> Vec<(Mat4, [Vec3; 8], f32)> {
        let (bow, stern) = self.hull.ends();
        if self.is_broken() {
            let b = self.break_z.clamp(bow + 1.0, stern - 1.0);
            let h = self.half_poses();
            vec![
                (h.fore, self.hull.corners(bow, b), b - bow),
                (h.aft, self.hull.corners(b, stern), stern - b),
            ]
        } else {
            vec![(self.pose, self.hull.corners(bow, stern), self.hull.length)]
        }
    }

    /// Debris: `count` pieces of `kinds` models. A quarter are thrown up by the first
    /// damage (from the middle third of the hull) and, for a ship breaking in two, another
    /// quarter by the break; they fly on ballistic arcs (launched at 50–80° and 9–21 m/s
    /// from the deck), tumbling, and land on the sea. The rest come to the surface beside
    /// the hull over the first two minutes of the loss. Afloat, every piece spreads out
    /// (0.2–0.6 m/s, decaying over 60 s), drifts downwind at 3 % of the wind, bobs and
    /// turns slowly, and after 10–20 minutes becomes waterlogged and sinks out of sight
    /// (*guesses*: the data's debris controller has no properties).
    ///
    /// Pieces leave the ship where it was when they were released: [`DebrisSetup`]'s
    /// anchors, else the pose now less the ship's velocity times their age.
    pub fn debris(&self, setup: &DebrisSetup) -> Vec<DebrisPiece> {
        let DebrisSetup {
            kinds,
            count,
            wind,
            time,
            sea_level,
            hit_pose,
            loss_pose,
        } = *setup;
        if kinds == 0 || !sea_level.is_finite() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let since_hit = self.damaged_for.max(0.0);
        let since_loss = self.loss.map(|_| self.since_loss.max(0.0));
        let broken = self.is_broken();
        let wind = Vec3::new(wind.x, 0.0, wind.z);
        let ship_velocity = Vec3::new(self.velocity.x, 0.0, self.velocity.z);
        for i in 0..count as u32 {
            let r = |k| rand3(self.seed ^ 0x6465_6272, i, k);
            let class = r(0);
            // (age, model z, thrown, the ship's pose at the release)
            let (age, along, thrown, anchor) = if class < 0.25 {
                let z = self.hull.centre.z + (r(2) - 0.5) * self.hull.length / 3.0;
                (since_hit - 0.5 * r(1), z, true, hit_pose)
            } else if broken && class < 0.5 {
                let Some(t) = since_loss else { continue };
                let z = self.break_z + 4.0 * (r(2) - 0.5);
                (t - 0.5 * r(1), z, true, loss_pose)
            } else if since_loss.is_none() && class < 0.6 {
                // Afloat and damaged: pieces wash out of the holed hull along the waterline
                // over the first minutes, each left where the ship was then (she steams on
                // and leaves a line of them behind; observed, GWX).
                let z = self.hull.centre.z + (r(2) - 0.5) * 0.6 * self.hull.length;
                (since_hit - DEBRIS_WASH_OUT * r(1), z, false, None)
            } else {
                let Some(t) = since_loss else { continue };
                let z = self.hull.centre.z + (r(2) - 0.5) * 0.9 * self.hull.length;
                (t - 120.0 * r(1), z, false, loss_pose)
            };
            if age <= 0.0 {
                continue;
            }
            let side = if r(3) < 0.5 { -1.0 } else { 1.0 };
            let local = if thrown {
                let deck = self.hull.centre.y + self.hull.freeboard;
                Vec3::new(self.hull.centre.x, deck, along)
            } else {
                let x = self.hull.centre.x + side * (0.5 * self.hull.beam + 1.0);
                Vec3::new(x, 0.0, along)
            };
            // Where it left the ship (the whole ship's pose: the halves' motion would drag
            // landed pieces along); the ship has moved on since.
            let start = match anchor {
                Some(pose) => pose.transform_point3(local),
                None => self.pose.transform_point3(local) - ship_velocity * age,
            };
            let start_h = if thrown {
                (start.y - sea_level).max(0.0)
            } else {
                0.0
            };
            let dir = Vec2::from_angle(TAU * r(4));
            let dir3 = Vec3::new(dir.x, 0.0, dir.y);
            let (vh, vy) = if thrown {
                let el = (50.0 + 30.0 * r(10)).to_radians();
                let v = DEBRIS_THROW.0 + (DEBRIS_THROW.1 - DEBRIS_THROW.0) * r(11);
                (v * el.cos(), v * el.sin())
            } else {
                (0.0, 0.0)
            };
            let t_land = if thrown {
                (vy + (vy * vy + 2.0 * DEBRIS_G * start_h).sqrt()) / DEBRIS_G
            } else {
                0.0
            };
            let flight = age.min(t_land);
            let afloat = (age - t_land).max(0.0);
            let height = start_h + vy * flight - 0.5 * DEBRIS_G * flight * flight;
            let spread = (DEBRIS_SPREAD.0 + (DEBRIS_SPREAD.1 - DEBRIS_SPREAD.0) * r(5))
                * 60.0
                * (1.0 - (-afloat / 60.0).exp());
            // Waterlogged: it settles and sinks out of sight.
            let life = DEBRIS_LIFE.0 + (DEBRIS_LIFE.1 - DEBRIS_LIFE.0) * r(12);
            let sink = DEBRIS_SINK_SPEED * (afloat - life).max(0.0);
            if sink > DEBRIS_SINK_DEPTH {
                continue;
            }
            let horizontal = Vec3::new(start.x, 0.0, start.z)
                + dir3 * (vh * flight + spread)
                + wind * 0.03 * afloat;
            let pos = horizontal + Vec3::Y * (sea_level + height.max(0.0) - sink);
            // Tumbling in flight, settling flat within two seconds of landing.
            let axis = Vec3::new(r(13) - 0.5, r(14) - 0.5, r(15) - 0.5).normalize_or(Vec3::X);
            let tumble = Quat::from_axis_angle(axis, (4.0 + 6.0 * r(16)) * flight)
                .slerp(Quat::IDENTITY, (afloat / 2.0).min(1.0));
            let yaw = TAU * r(6) + 0.02 * (r(7) - 0.5) * afloat;
            let phase = tone_clock(time * f64::from(0.6 + 0.4 * r(8))) + TAU * r(9);
            let bob = (afloat / 2.0).min(1.0);
            let tilt = Quat::from_rotation_x(0.08 * bob * phase.sin())
                * Quat::from_rotation_z(0.06 * bob * (1.3 * phase).cos());
            // Floating low: a waterlogged piece shows little above the sea.
            let pos = pos - Vec3::Y * (DEBRIS_FLOAT * bob);
            out.push(DebrisPiece {
                kind: (hash_kind(self.seed, i) as usize) % kinds,
                transform: Mat4::from_scale_rotation_translation(
                    Vec3::splat(DEBRIS_SCALE * (0.7 + 0.6 * r(17))),
                    Quat::from_rotation_y(yaw) * tumble * tilt,
                    pos,
                ),
                afloat,
            });
        }
        out
    }
}

fn hash_kind(seed: u32, i: u32) -> u32 {
    crate::effects::hash_triple(seed, i, 0x6b69_6e64)
}

/// An owned copy of a [`ShipsFrame`].
#[derive(Debug, Clone, Default)]
pub(crate) struct ShipsState {
    pub time: f64,
    pub wind: Vec3,
    pub ships: Vec<OwnedShip>,
}

/// A [`ShipVisual`] with its fires copied.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OwnedShip {
    pub pose: Mat4,
    pub hull: HullBox,
    pub velocity: Vec3,
    pub loss: Option<ShipLoss>,
    pub since_loss: f32,
    pub damaged_for: f32,
    pub break_z: f32,
    pub fires: Vec<FireSpot>,
    pub oil: f32,
    pub seed: u32,
}

impl OwnedShip {
    fn view(&self) -> ShipVisual<'_> {
        ShipVisual {
            pose: self.pose,
            hull: self.hull,
            velocity: self.velocity,
            loss: self.loss,
            since_loss: self.since_loss,
            damaged_for: self.damaged_for,
            break_z: self.break_z,
            fires: &self.fires,
            oil: self.oil,
            seed: self.seed,
        }
    }
}

impl ShipsState {
    /// Copies the frame, dropping ships with non-finite or meaningless values.
    #[cfg(test)]
    pub fn from_frame(frame: &ShipsFrame<'_>) -> Self {
        let mut s = Self::default();
        s.refill(Some(frame));
        s
    }

    /// Replaces this copy with `frame` (`None`: no ships), dropping ships with non-finite
    /// or meaningless values; the buffers are reused.
    pub fn refill(&mut self, frame: Option<&ShipsFrame<'_>>) {
        let frame = frame.copied().unwrap_or_default();
        let ok = |s: &&ShipVisual<'_>| {
            s.pose.is_finite()
                && s.hull.centre.is_finite()
                && [s.hull.length, s.hull.beam]
                    .iter()
                    .all(|v| v.is_finite() && *v > 0.0)
                && [s.hull.draught, s.hull.freeboard]
                    .iter()
                    .all(|v| v.is_finite() && *v >= 0.0)
                && s.velocity.is_finite()
                && s.since_loss.is_finite()
                && s.damaged_for.is_finite()
                && s.break_z.is_finite()
                && s.oil.is_finite()
        };
        self.time = if frame.time.is_finite() {
            frame.time
        } else {
            0.0
        };
        self.wind = if frame.wind.is_finite() {
            frame.wind
        } else {
            Vec3::ZERO
        };
        refill::rebuild(
            &mut self.ships,
            frame.ships.iter().filter(ok),
            |o| &mut o.fires,
            |s, fires| OwnedShip {
                pose: s.pose,
                hull: s.hull,
                velocity: s.velocity,
                loss: s.loss,
                since_loss: s.since_loss.max(0.0),
                damaged_for: s.damaged_for.max(0.0),
                break_z: s.break_z,
                fires: refill::refilled(
                    fires,
                    s.fires
                        .iter()
                        .filter(|f| {
                            f.position.is_finite()
                                && f.size.is_finite()
                                && f.size > 0.0
                                && f.intensity.is_finite()
                                && f.intensity > 0.0
                        })
                        .take(MAX_FIRES_PER_SHIP)
                        .copied(),
                ),
                oil: s.oil.clamp(0.0, 1.0),
                seed: s.seed,
            },
        );
    }

    pub fn is_empty(&self) -> bool {
        self.ships.is_empty()
    }
}

/// Kind of a sea-surface patch (`ocean.wgsl`, `sample_patches`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PatchKind {
    /// Foam and aerated water around a hull's waterline footprint.
    Waterline = 0,
    /// Boiling foam where a hull went under.
    Boil = 1,
    /// An oil slick.
    Oil = 2,
    /// The churned water right behind a working screw: narrow, stretched along the way the
    /// ship goes (`screws`).
    ScrewWash = 3,
}

/// A sea-surface patch (render frame, x and z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Patch {
    pub kind: PatchKind,
    pub centre: Vec2,
    /// Unit axis of the half length.
    pub axis: Vec2,
    pub half_length: f32,
    pub half_width: f32,
    /// Foam strength (waterline, boil) or oil thickness (0 … 1).
    pub strength: f32,
    pub seed: u32,
}

/// Colour of a fire's light (*our fit*: orange, the observer's burning merchant (GWX) casts
/// a short broken orange glitter on the sea under each fire; was (1, 0.62, 0.26), a long
/// yellow-white streak).
pub const FIRE_LIGHT_COLOR: Vec3 = Vec3::new(1.0, 0.5, 0.2);
/// A fire's radiant intensity per m² of flame size at full intensity (*our fit*: between
/// the observed C2's bright streak at 560 m (stock) and the GWX merchant's short glitter;
/// was 10, a long bright white streak on the sea).
pub const FIRE_LIGHT: f32 = 5.0;

/// Whole cycles of every tone the fires' flicker (7.3 and 17.9 rad/s) and the debris' bob
/// (1 and 1.3 per phase radian) are made of (s, or phase radians): 20π.
const TONE_PERIOD: f64 = 20.0 * std::f64::consts::PI;

/// A clock (s) for those tones, wrapped in `f64` at [`TONE_PERIOD`] before it becomes
/// `f32`, so the motion keeps its steps after weeks of game time (an `f32` of the plain
/// time steps by 0.125 s after three weeks) and the wrap does not show.
fn tone_clock(t: f64) -> f32 {
    t.rem_euclid(TONE_PERIOD) as f32
}

/// The light of a fire `size` m across burning at `intensity` (0..1), flickering on two
/// incommensurate tones (*guess*) at `time`; `phase` spreads several fires apart.
pub(crate) fn fire_light(size: f32, intensity: f32, time: f64, phase: f32) -> Vec3 {
    let t = tone_clock(time + f64::from(phase) * 1.7);
    let flicker = 0.85 + 0.1 * (7.3 * t).sin() + 0.05 * (17.9 * t + 1.3).sin();
    FIRE_LIGHT_COLOR * FIRE_LIGHT * size * size * intensity * flicker
}

/// The lights of the fires among the effects' smoke sources (burning oil on the sea,
/// [`SmokeKind::Fire`] while its flames burn), added to `lights` and the nearest
/// [`MAX_SHIP_LIGHTS`] kept.
pub(crate) fn smoke_lights(
    smoke: &[SmokeEmitter],
    time: f64,
    camera: Vec3,
    lights: &mut Vec<FireLight>,
) {
    let before = lights.len();
    for (j, s) in smoke.iter().enumerate() {
        if s.kind != SmokeKind::Fire || s.out_for > 0.0 || s.density <= 0.0 {
            continue;
        }
        lights.push(FireLight {
            position: s.position + Vec3::Y * (0.6 * s.size),
            color: fire_light(s.size, s.density.min(1.0), time, j as f32),
            soot_radius: 0.0,
        });
    }
    if lights.len() > before {
        lights.sort_by(|a, b| {
            a.position
                .distance(camera)
                .total_cmp(&b.position.distance(camera))
        });
        lights.truncate(MAX_SHIP_LIGHTS);
    }
}

/// A fire's point light and soot sphere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FireLight {
    pub position: Vec3,
    /// Radiant intensity (relative units; irradiance = intensity / d²).
    pub color: Vec3,
    /// Soot radius (m) around the fire.
    pub soot_radius: f32,
}

/// A hull box for wetness: world → model rows, half extents and the box centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WetBox {
    pub world_to_model: Mat4,
    pub min: Vec3,
    pub max: Vec3,
    /// 1 = sinking (wet everywhere below the intact waterline), lower afloat.
    pub wet: f32,
}

/// A particle source of a ship (built by `effects::particles`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ShipParticles {
    /// Bubbles rising from a submerged point towards the surface (`rate` 0 … 1).
    Bubbles {
        origin: Vec3,
        spread: f32,
        surface: f32,
        rate: f32,
        seed: u32,
    },
    /// Spray bursts of escaping air along a waterline footprint.
    Burst {
        centre: Vec3,
        axis: Vec2,
        half_length: f32,
        half_width: f32,
        rate: f32,
        seed: u32,
    },
    /// A burning zone: the data's fire effect (flames over the zone and their smoke,
    /// `effects::data_effect::emit_fire`), else OpenSH's own flames and column.
    Fire {
        /// Where it burns (render frame).
        position: Vec3,
        /// The ship's velocity: the smoke is left behind.
        velocity: Vec3,
        /// Radius of the burning footprint (m).
        size: f32,
        /// 0 … 1.
        intensity: f32,
        /// The big fire effect rather than the small one.
        big: bool,
        seed: u32,
    },
    /// Oil burning on the water: low flames over a disc.
    OilFire {
        centre: Vec3,
        radius: f32,
        intensity: f32,
        seed: u32,
    },
    /// The data's oil spots on a slick ([`crate::Renderer::set_slick_effect`]): its effect
    /// started anew every run of its generators while fresh oil comes up.
    OilSpots {
        /// Where the oil comes up, on the mean sea.
        origin: Vec3,
        /// Seconds since the oil began to leak.
        age: f32,
        /// Seconds after the start during which it is fed (runs start only before then).
        fed: f32,
        /// The slick's drift (m/s), which carries the spots.
        drift: Vec3,
        /// Size factor (the amount of oil).
        scale: f32,
        seed: u32,
    },
}

/// Everything derived from the ships for one frame.
#[derive(Debug, Clone, Default)]
pub(crate) struct Derived {
    pub smoke: Vec<SmokeEmitter>,
    pub particles: Vec<ShipParticles>,
    pub patches: Vec<Patch>,
    pub lights: Vec<FireLight>,
    pub wet: Vec<WetBox>,
}

/// Oriented footprint of a box (model corners under `pose`) on the plane `y = level`: its
/// centre, unit long axis, half length and half width; `None` if the box does not cross
/// the plane.
pub(crate) fn waterline_footprint(
    pose: Mat4,
    corners: &[Vec3; 8],
    level: f32,
) -> Option<(Vec2, Vec2, f32, f32)> {
    let world: Vec<Vec3> = corners.iter().map(|&c| pose.transform_point3(c)).collect();
    let mut hits: Vec<Vec2> = Vec::new();
    for a in 0..8 {
        for bit in [1, 2, 4] {
            let b = a | bit;
            if b == a {
                continue;
            }
            let (p, q) = (world[a], world[b]);
            if (p.y - level) * (q.y - level) <= 0.0 && (p.y - q.y).abs() > 1e-6 {
                let t = (level - p.y) / (q.y - p.y);
                let x = p.lerp(q, t);
                hits.push(Vec2::new(x.x, x.z));
            }
        }
    }
    if hits.len() < 3 {
        return None;
    }
    // Long axis: the hull's forward projected on the plane (or its side when it stands
    // nearly upright).
    let fwd = pose.transform_vector3(Vec3::NEG_Z);
    let side = pose.transform_vector3(Vec3::X);
    let axis = Vec2::new(fwd.x, fwd.z)
        .try_normalize()
        .or_else(|| Vec2::new(side.x, side.z).try_normalize())
        .unwrap_or(Vec2::Y);
    let perp = Vec2::new(-axis.y, axis.x);
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for h in &hits {
        let p = Vec2::new(h.dot(axis), h.dot(perp));
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let mid = 0.5 * (lo + hi);
    let centre = axis * mid.x + perp * mid.y;
    let half = 0.5 * (hi - lo);
    Some((centre, axis, half.x.max(0.5), half.y.max(0.5)))
}

/// Derives the frame's fires, smoke, bubbles, sea patches and wet boxes from the ships;
/// `sea_level` is the mean sea level (render y), `camera` decides which are kept when
/// there are more than the limits.
pub(crate) fn derive(state: &ShipsState, sea_level: f32, camera: Vec3) -> Derived {
    let mut d = Derived::default();
    let mut order: Vec<(f32, usize)> = state
        .ships
        .iter()
        .enumerate()
        .map(|(i, s)| (s.pose.w_axis.truncate().distance(camera), i))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let wind = Vec3::new(state.wind.x, 0.0, state.wind.z);
    for &(_, i) in &order {
        let ship = &state.ships[i];
        let v = ship.view();
        let sinking = ship.loss.is_some();
        let t_loss = ship.since_loss;
        for (k, (pose, corners, part_len)) in v.boxes().into_iter().enumerate() {
            let seed = ship.seed.wrapping_add(k as u32 * 7919);
            let world: Vec<Vec3> = corners.iter().map(|&c| pose.transform_point3(c)).collect();
            let top = world.iter().map(|p| p.y).fold(f32::MIN, f32::max);
            let bottom = world.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            let centre = world.iter().copied().sum::<Vec3>() / 8.0;
            // Wetness box (model space of this pose).
            let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            for c in &corners {
                lo = lo.min(*c);
                hi = hi.max(*c);
            }
            d.wet.push(WetBox {
                world_to_model: pose.inverse(),
                min: lo - Vec3::splat(1.0),
                max: hi + Vec3::splat(1.0),
                wet: if sinking { 1.0 } else { 0.6 },
            });
            if !sinking {
                continue;
            }
            // Escaping air: strong while the hull goes down, *guess*.
            let air = (0.6 + 0.4 * (-t_loss / 120.0).exp()).min(1.0);
            match waterline_footprint(pose, &corners, sea_level) {
                Some((c, axis, hl, hw)) => {
                    d.patches.push(Patch {
                        kind: PatchKind::Waterline,
                        centre: c,
                        axis,
                        half_length: hl,
                        half_width: hw,
                        strength: air,
                        seed,
                    });
                    d.particles.push(ShipParticles::Burst {
                        centre: Vec3::new(c.x, sea_level, c.y),
                        axis,
                        half_length: hl,
                        half_width: hw,
                        rate: air,
                        seed,
                    });
                }
                None if top < sea_level => {
                    // Gone under: a boil over where it went down, fading as it sinks
                    // deeper (about 40 m), *guess*.
                    let depth = sea_level - top;
                    let strength = (-depth / 15.0).exp();
                    if strength > 0.05 {
                        d.patches.push(Patch {
                            kind: PatchKind::Boil,
                            centre: Vec2::new(centre.x, centre.z),
                            axis: Vec2::Y,
                            half_length: 0.35 * part_len + 0.5 * depth,
                            half_width: 0.35 * part_len + 0.5 * depth,
                            strength,
                            seed,
                        });
                        d.particles.push(ShipParticles::Burst {
                            centre: Vec3::new(centre.x, sea_level, centre.z),
                            axis: Vec2::Y,
                            half_length: 0.25 * part_len,
                            half_width: 0.25 * part_len,
                            rate: strength,
                            seed,
                        });
                    }
                }
                None => {}
            }
            // Bubble streams from the submerged hull: the deck edge where it is under,
            // else halfway up the side (a few points along each side).
            if bottom < sea_level {
                let n = 5;
                for j in 0..n {
                    let f = (j as f32 + 0.5) / n as f32;
                    let (lo, hi) = if j % 2 == 0 { (0, 2) } else { (1, 3) };
                    let deck = corners[hi].lerp(corners[hi + 4], f);
                    let keel = corners[lo].lerp(corners[lo + 4], f);
                    let deck_w = pose.transform_point3(deck);
                    let p = if deck_w.y < sea_level - 0.5 {
                        deck_w
                    } else {
                        pose.transform_point3(deck.lerp(keel, 0.5))
                    };
                    if p.y < sea_level - 0.5 && p.y > sea_level - 60.0 {
                        d.particles.push(ShipParticles::Bubbles {
                            origin: p,
                            spread: 0.15 * part_len / n as f32 + 1.0,
                            surface: sea_level,
                            rate: air,
                            seed: seed.wrapping_add(j * 31),
                        });
                    }
                }
            }
        }
        // Fires: above the water they burn, light and soot; under it they go out.
        let mut burning = 0.0f32;
        for (j, f) in ship.fires.iter().enumerate() {
            let mut pos = v.part_pose(f.position.z).transform_point3(f.position);
            let height = pos.y - sea_level;
            if height < 0.3 {
                // A sinking hull's fire just gone under burns on at the waterline beside
                // it (*guess*, the observed C2's fire on the water by her overturned half,
                // `notes/observed/combat/sinking.md`); deeper it is out.
                if !sinking || height < -FIRE_AT_WATERLINE {
                    continue;
                }
                pos.y = sea_level + 0.3;
            }
            burning = burning.max(f.intensity);
            let size = f.size * f.intensity.clamp(0.0, 1.0).sqrt();
            d.particles.push(ShipParticles::Fire {
                position: pos,
                velocity: ship.velocity,
                size: f.size,
                intensity: f.intensity.clamp(0.0, 1.0),
                big: f.big,
                seed: ship.seed.wrapping_mul(13).wrapping_add(j as u32),
            });
            d.lights.push(FireLight {
                position: pos + Vec3::Y * (0.6 * size),
                color: fire_light(size, f.intensity, state.time, j as f32),
                soot_radius: 1.2 * f.size,
            });
        }
        // Oil slick: spreads with √t from the hull, elongated and carried downwind; a
        // tanker's burns near the hull while the ship burns (*guesses*; history: slicks of
        // hundreds of metres within the hour).
        if ship.oil > 0.0 && ship.damaged_for > 0.0 {
            let t = ship.damaged_for;
            let radius = ((0.5 * ship.hull.beam + 2.5 * t.sqrt()) * ship.oil.cbrt()).min(500.0);
            let here = ship.pose.w_axis.truncate();
            let wind_dir = Vec2::new(wind.x, wind.z).try_normalize().unwrap_or(Vec2::Y);
            let drift = Vec2::new(wind.x, wind.z) * OIL_DRIFT * t.min(3600.0);
            let centre = Vec2::new(here.x, here.z) + 0.5 * drift;
            d.patches.push(Patch {
                kind: PatchKind::Oil,
                centre,
                axis: wind_dir,
                half_length: 1.4 * radius + 0.5 * drift.length(),
                half_width: radius,
                // Fresh oil while she sinks, then the slick thins out where she went down.
                strength: (0.5 + 0.5 * ship.oil)
                    * smoothstep(0.0, 20.0, t)
                    * (1.0
                        - if sinking {
                            smoothstep(OIL_FRESH, AFTERMATH, ship.since_loss)
                        } else {
                            0.0
                        }),
                seed: ship.seed ^ 0x6f69_6c00,
            });
            // The data's dark oil spots on it while she leaks fresh oil (until
            // `OIL_FRESH` after her loss); they drift with the slick.
            d.particles.push(ShipParticles::OilSpots {
                origin: Vec3::new(here.x, sea_level, here.z),
                age: t,
                fed: if sinking {
                    t - ship.since_loss + OIL_FRESH
                } else {
                    f32::INFINITY
                },
                drift: Vec3::new(wind.x, 0.0, wind.z) * OIL_DRIFT,
                scale: ship.oil.cbrt(),
                seed: ship.seed ^ 0x7370_6f74,
            });
            // Only while a fire still burns above the water: a hull gone under feeds no
            // flames here (the simulation's burning oil on the sea is drawn on its own).
            if burning > 0.0 && ship.oil >= 0.5 {
                let r = radius.min(0.6 * ship.hull.length);
                d.particles.push(ShipParticles::OilFire {
                    centre: Vec3::new(here.x, sea_level, here.z),
                    radius: r,
                    intensity: burning * ship.oil,
                    seed: ship.seed ^ 0x6275_726e,
                });
                d.smoke.push(SmokeEmitter {
                    position: Vec3::new(here.x, sea_level + 2.0, here.z),
                    velocity: Vec3::ZERO,
                    size: (0.3 * r).clamp(4.0, 25.0),
                    density: burning * ship.oil,
                    kind: SmokeKind::Fire,
                    seed: ship.seed ^ 0x6f73_6d6b,
                    out_for: 0.0,
                });
                let size = (0.3 * r).clamp(4.0, 25.0);
                d.lights.push(FireLight {
                    position: Vec3::new(here.x, sea_level + 0.6 * size, here.z),
                    color: fire_light(size, burning * ship.oil, state.time, 0.0),
                    soot_radius: 0.0,
                });
            }
        }
    }
    d.patches.truncate(MAX_PATCHES);
    d.wet.truncate(MAX_WET_BOXES);
    d.lights.sort_by(|a, b| {
        a.position
            .distance(camera)
            .total_cmp(&b.position.distance(camera))
    });
    d.lights.truncate(MAX_SHIP_LIGHTS);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hull() -> HullBox {
        HullBox {
            centre: Vec3::ZERO,
            length: 120.0,
            beam: 16.0,
            draught: 7.0,
            freeboard: 5.0,
        }
    }

    fn ship(loss: Option<ShipLoss>, t: f32, pose: Mat4) -> ShipVisual<'static> {
        ShipVisual {
            pose,
            hull: hull(),
            velocity: Vec3::ZERO,
            loss,
            since_loss: t,
            damaged_for: t + 60.0,
            break_z: 5.0,
            fires: &[],
            oil: 0.3,
            seed: 7,
        }
    }

    #[test]
    fn whole_ship_parts_follow_the_pose() {
        let pose = Mat4::from_translation(Vec3::new(10.0, -2.0, 3.0));
        let s = ship(Some(ShipLoss::Founder), 30.0, pose);
        assert!(!s.is_broken());
        assert_eq!(s.part_pose(-40.0), pose);
        assert_eq!(s.half_poses().fore, pose);
    }

    /// Corners of a half's box in the render frame.
    fn half_corners(s: &ShipVisual<'_>, half: HullHalf) -> Vec<Vec3> {
        let (bow, stern) = s.hull.ends();
        let (z0, z1) = match half {
            HullHalf::Fore => (bow, s.break_z),
            HullHalf::Aft => (s.break_z, stern),
        };
        let m = s.half_poses().of(half);
        s.hull
            .corners(z0, z1)
            .iter()
            .map(|&c| m.transform_point3(c))
            .collect()
    }

    /// Roll of a half's deck normal from upright about its long axis (degrees, so a trim
    /// does not count as heel) and the tilt of its long axis from level (degrees).
    fn heel_and_trim(s: &ShipVisual<'_>, half: HullHalf) -> (f32, f32) {
        let m = s.half_poses().of(half);
        let up = m.transform_vector3(Vec3::Y);
        let fwd = m.transform_vector3(Vec3::NEG_Z).normalize();
        // Upright for a hull along `fwd`: world up with the trim taken out.
        let upright = (Vec3::Y - fwd * fwd.y).normalize();
        (
            up.angle_between(upright).to_degrees(),
            fwd.y.clamp(-1.0, 1.0).asin().to_degrees().abs(),
        )
    }

    #[test]
    fn broken_halves_follow_the_observed_break_up() {
        for seed in [7, 8, 11, 12] {
            let at = |t: f32| ShipVisual {
                seed,
                ..ship(Some(ShipLoss::BreakInTwo), t, Mat4::IDENTITY)
            };
            let s = at(0.0);
            assert!(s.is_broken());
            assert_eq!(s.half_of(-30.0), HullHalf::Fore);
            assert_eq!(s.half_of(30.0), HullHalf::Aft);
            // At the moment of the break the halves are still in place.
            assert!(s.half_poses().fore.abs_diff_eq(Mat4::IDENTITY, 1e-5));
            assert!(s.half_poses().aft.abs_diff_eq(Mat4::IDENTITY, 1e-5));
            let cap = s.capsizing_half();
            let steep = if cap == HullHalf::Fore {
                HullHalf::Aft
            } else {
                HullHalf::Fore
            };
            // 16 s: both lie over, rolled to opposite sides, both still afloat.
            let s = at(16.0);
            let side = |h| s.half_poses().of(h).transform_vector3(Vec3::Y).x;
            assert!(
                side(HullHalf::Fore) * side(HullHalf::Aft) < 0.0,
                "seed {seed}"
            );
            for h in [HullHalf::Fore, HullHalf::Aft] {
                let (heel, _) = heel_and_trim(&s, h);
                assert!(
                    (20.0..60.0).contains(&heel),
                    "seed {seed} {h:?} heel {heel}"
                );
                assert!(half_corners(&s, h).iter().any(|c| c.y > 2.0));
            }
            // 23 s: one stands steep, the other shows its underside.
            let s = at(23.0);
            let (_, trim) = heel_and_trim(&s, steep);
            let (heel, _) = heel_and_trim(&s, cap);
            assert!(trim > 30.0, "seed {seed} trim {trim}");
            assert!(heel > 100.0, "seed {seed} heel {heel}");
            // 36 s: only the overturned half shows, keel up.
            let s = at(36.0);
            assert!(
                half_corners(&s, steep).iter().all(|c| c.y < 0.0),
                "seed {seed}"
            );
            let (heel, _) = heel_and_trim(&s, cap);
            assert!(heel > 160.0, "seed {seed} heel {heel}");
            assert!(
                half_corners(&s, cap).iter().any(|c| c.y > 2.0),
                "seed {seed}"
            );
            // 40 s: it still stands high, one end well out of the water.
            let s = at(40.0);
            let top = half_corners(&s, cap)
                .iter()
                .map(|c| c.y)
                .fold(f32::MIN, f32::max);
            assert!(top > 12.0, "seed {seed} top {top}");
            // By the end of the break-up both are under.
            let s = at(breakup::GONE_TIME);
            for h in [HullHalf::Fore, HullHalf::Aft] {
                assert!(
                    half_corners(&s, h).iter().all(|c| c.y < 0.0),
                    "seed {seed} {h:?}"
                );
            }
            // The halves part along the hull.
            let s = at(10.0);
            let f = s
                .half_poses()
                .fore
                .transform_point3(Vec3::new(0.0, 0.0, 5.0));
            let a = s
                .half_poses()
                .aft
                .transform_point3(Vec3::new(0.0, 0.0, 5.0));
            assert!(a.z - f.z > 2.0, "{f} {a}");
        }
        // Both choices of the capsizing half occur.
        let caps: Vec<HullHalf> = (0..16)
            .map(|seed| {
                ShipVisual {
                    seed,
                    ..ship(Some(ShipLoss::BreakInTwo), 0.0, Mat4::IDENTITY)
                }
                .capsizing_half()
            })
            .collect();
        assert!(caps.contains(&HullHalf::Fore) && caps.contains(&HullHalf::Aft));
    }

    #[test]
    fn footprint_of_a_level_and_a_plunging_hull() {
        let h = hull();
        let c = h.corners(-60.0, 60.0);
        let (centre, axis, hl, hw) = waterline_footprint(Mat4::IDENTITY, &c, 0.0).unwrap();
        assert!(centre.length() < 1e-3);
        assert!((axis - Vec2::new(0.0, -1.0)).length() < 1e-5);
        assert!((hl - 60.0).abs() < 1e-3 && (hw - 8.0).abs() < 1e-3);
        // Bow down 40°: only a short piece of the hull crosses the surface.
        let plunge = Mat4::from_rotation_x(-40f32.to_radians());
        let (_, _, hl, _) = waterline_footprint(plunge, &c, 0.0).unwrap();
        assert!(hl < 15.0, "{hl}");
        // Deep below: no footprint.
        let deep = Mat4::from_translation(Vec3::new(0.0, -50.0, 0.0));
        assert!(waterline_footprint(deep, &c, 0.0).is_none());
    }

    /// The fire sources among a frame's ship particles: (position, big).
    fn fires_of(d: &Derived) -> Vec<(Vec3, bool)> {
        d.particles
            .iter()
            .filter_map(|p| match *p {
                ShipParticles::Fire { position, big, .. } => Some((position, big)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn derived_effects_follow_the_state() {
        let fires = [FireSpot {
            position: Vec3::new(0.0, 3.0, -20.0),
            size: 6.0,
            intensity: 1.0,
            big: true,
        }];
        let afloat = ShipVisual {
            fires: &fires,
            ..ship(None, 0.0, Mat4::IDENTITY)
        };
        let st = ShipsState::from_frame(&ShipsFrame {
            time: 3.0,
            wind: Vec3::new(8.0, 0.0, 0.0),
            ships: &[afloat],
        });
        let d = derive(&st, 0.0, Vec3::new(0.0, 10.0, 200.0));
        assert_eq!(fires_of(&d).len(), 1);
        assert!(fires_of(&d)[0].1, "a big fire");
        assert!(d.smoke.is_empty());
        assert_eq!(d.lights.len(), 1);
        assert!(d.patches.iter().any(|p| p.kind == PatchKind::Oil));
        assert!(!d.patches.iter().any(|p| p.kind == PatchKind::Waterline));
        // The fire and the slick's oil spots, fed while she floats.
        assert!(matches!(
            d.particles[..],
            [ShipParticles::Fire { .. }, ShipParticles::OilSpots { fed, .. }] if fed == f32::INFINITY
        ));
        // Sinking, the fire just under: it burns on at the waterline; far under it is
        // out; foam rings the waterline.
        let sinking_at = |y: f32| {
            let s = ShipVisual {
                fires: &fires,
                ..ship(
                    Some(ShipLoss::Founder),
                    200.0,
                    Mat4::from_translation(Vec3::Y * y),
                )
            };
            let st = ShipsState::from_frame(&ShipsFrame {
                time: 3.0,
                wind: Vec3::ZERO,
                ships: &[s],
            });
            derive(&st, 0.0, Vec3::ZERO)
        };
        let deep_fire = sinking_at(-12.0);
        assert!(fires_of(&deep_fire).is_empty() && deep_fire.lights.is_empty());
        assert!(
            fires_of(&sinking_at(-7.0)).is_empty(),
            "out a few metres under"
        );
        // A tanker's fire gone under feeds no burning oil at the hull either.
        let tanker = ShipVisual {
            fires: &fires,
            oil: 1.0,
            damaged_for: 300.0,
            ..ship(
                Some(ShipLoss::Founder),
                200.0,
                Mat4::from_translation(Vec3::Y * -12.0),
            )
        };
        let d = derive(
            &ShipsState::from_frame(&ShipsFrame {
                time: 3.0,
                wind: Vec3::ZERO,
                ships: &[tanker],
            }),
            0.0,
            Vec3::ZERO,
        );
        assert!(fires_of(&d).is_empty() && d.lights.is_empty());
        assert!(
            !d.particles
                .iter()
                .any(|p| matches!(p, ShipParticles::OilFire { .. }))
        );
        let d = sinking_at(-4.0);
        assert_eq!(fires_of(&d).len(), 1);
        assert!((fires_of(&d)[0].0.y - 0.3).abs() < 1e-4);
        assert!(d.patches.iter().any(|p| p.kind == PatchKind::Waterline));
        assert!(
            d.particles
                .iter()
                .any(|p| matches!(p, ShipParticles::Bubbles { .. }))
        );
        // Far under: a boil fading with depth.
        let deep = |y: f32| {
            let s = ship(
                Some(ShipLoss::Founder),
                300.0,
                Mat4::from_translation(Vec3::Y * y),
            );
            let st = ShipsState::from_frame(&ShipsFrame {
                time: 0.0,
                wind: Vec3::ZERO,
                ships: &[s],
            });
            derive(&st, 0.0, Vec3::ZERO)
                .patches
                .iter()
                .find(|p| p.kind == PatchKind::Boil)
                .map_or(0.0, |p| p.strength)
        };
        assert!(deep(-10.0) > deep(-30.0) && deep(-30.0) > 0.0 && deep(-200.0) == 0.0);
    }

    #[test]
    fn debris_appears_and_drifts() {
        let s = ship(Some(ShipLoss::Founder), 300.0, Mat4::IDENTITY);
        let wind = Vec3::new(10.0, 0.0, 0.0);
        let a = s.debris(&DebrisSetup::new(12, 40, wind, 5.0, 0.0));
        assert!(a.len() > 30, "{}", a.len());
        assert!(a.iter().all(|p| p.kind < 12 && p.transform.is_finite()));
        assert_eq!(a, s.debris(&DebrisSetup::new(12, 40, wind, 5.0, 0.0)));
        let mean_x = a.iter().map(|p| p.transform.w_axis.x).sum::<f32>() / a.len() as f32;
        assert!(mean_x > 20.0, "{mean_x}");
        // Afloat and undamaged: none.
        let intact = ShipVisual {
            damaged_for: 0.0,
            ..ship(None, 0.0, Mat4::IDENTITY)
        };
        assert!(
            intact
                .debris(&DebrisSetup::new(12, 40, wind, 5.0, 0.0))
                .is_empty()
        );
        assert!(
            s.debris(&DebrisSetup::new(0, 40, wind, 5.0, 0.0))
                .is_empty()
        );
    }

    #[test]
    fn debris_flies_lands_and_floats_at_sea_level() {
        // The render origin is a camera 60 m up: the sea is at y = −60.
        let level = -60.0;
        let pose = Mat4::from_translation(Vec3::new(0.0, level, 0.0));
        let wind = Vec3::new(5.0, 0.0, 0.0);
        let at = |since_hit: f32, since_loss: f32| {
            let s = ShipVisual {
                damaged_for: since_hit,
                since_loss,
                ..ship(Some(ShipLoss::BreakInTwo), since_loss, pose)
            };
            s.debris(&DebrisSetup::new(12, 48, wind, 3.0, level))
        };
        // Right after the hit, pieces are in the air above the deck, none below the sea.
        let early = at(1.2, 0.0);
        assert!(!early.is_empty());
        assert!(early.iter().all(|p| p.transform.w_axis.y >= level - 1e-3));
        assert!(early.iter().any(|p| p.transform.w_axis.y > level + 10.0));
        // A minute on, every piece floats low at the sea's mean level (waves are added by
        // the caller), spread out around the ship, not in a row.
        let late = at(120.0, 60.0);
        assert!(late.len() > 20, "{}", late.len());
        for p in &late {
            let y = p.transform.w_axis.y;
            assert!((y - (level - DEBRIS_FLOAT)).abs() < 0.01, "{y}");
        }
        let xs: Vec<f32> = late.iter().map(|p| p.transform.w_axis.x).collect();
        let zs: Vec<f32> = late.iter().map(|p| p.transform.w_axis.z).collect();
        let spread = |v: &[f32]| {
            let m = v.iter().sum::<f32>() / v.len() as f32;
            (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt()
        };
        assert!(
            spread(&xs) > 5.0 && spread(&zs) > 5.0,
            "{} {}",
            spread(&xs),
            spread(&zs)
        );
        // Long after, waterlogged pieces have sunk out of sight.
        assert!(at(3600.0, 3600.0).is_empty());
    }

    #[test]
    fn debris_does_not_follow_the_render_origin_height() {
        // The same ship seen from two camera heights: the pieces move with the frame
        // exactly (their world height is the same), whatever the eye's height.
        let s = |dy: f32| {
            let pose = Mat4::from_translation(Vec3::new(0.0, -dy, 0.0));
            ship(Some(ShipLoss::Founder), 30.0, pose).debris(&DebrisSetup::new(
                12,
                40,
                Vec3::X,
                2.0,
                -dy,
            ))
        };
        let (low, high) = (s(5.0), s(400.0));
        assert_eq!(low.len(), high.len());
        for (a, b) in low.iter().zip(&high) {
            let d = a.transform.w_axis - b.transform.w_axis;
            assert!(
                (d.y - 395.0).abs() < 1e-2 && d.x.abs() < 1e-3 && d.z.abs() < 1e-3,
                "{d}"
            );
        }
    }

    #[test]
    fn landed_debris_stays_where_it_was_released() {
        // A damaged ship steaming on and turning: the pieces thrown at the hit stay where
        // the hit was, not following (or circling with) the ship. (Seconds after the hit,
        // before pieces wash out along her waterline: those are left on her track.)
        let hit = Mat4::IDENTITY;
        let at = |pose: Mat4| {
            let s = ShipVisual {
                velocity: Vec3::new(0.0, 0.0, -4.0),
                damaged_for: 1.0,
                ..ship(None, 0.0, pose)
            };
            s.debris(&DebrisSetup {
                hit_pose: Some(hit),
                ..DebrisSetup::new(12, 40, Vec3::ZERO, 1.0, 0.0)
            })
        };
        let a = at(Mat4::from_translation(Vec3::new(0.0, 0.0, -240.0)));
        let b = at(Mat4::from_rotation_translation(
            Quat::from_rotation_y(2.0),
            Vec3::new(-150.0, 0.0, -300.0),
        ));
        assert!(!a.is_empty());
        for (p, q) in a.iter().zip(&b) {
            let d = (p.transform.w_axis - q.transform.w_axis).truncate();
            assert!(d.length() < 1e-3, "{d}");
            assert!(p.transform.w_axis.truncate().length() < 100.0);
        }
    }

    #[test]
    fn fire_flicker_keeps_moving_after_weeks() {
        // Unchanged at small times.
        let t = 12.5f64;
        let plain = 0.85 + 0.1 * (7.3 * t as f32).sin() + 0.05 * (17.9 * t as f32 + 1.3).sin();
        let lit = fire_light(1.0, 1.0, t, 0.0);
        assert!((lit.x - FIRE_LIGHT_COLOR.x * FIRE_LIGHT * plain).abs() < 1e-4);
        // Three weeks in, every frame still flickers (a plain `f32` clock steps by 0.125 s)
        // and the wrap is a whole number of cycles.
        let weeks = 3.0 * 7.0 * 86_400.0;
        let frames: Vec<f32> = (0..8)
            .map(|i| fire_light(1.0, 1.0, weeks + f64::from(i) / 60.0, 0.3).x)
            .collect();
        assert!(frames.windows(2).all(|w| w[0] != w[1]), "{frames:?}");
        let k = (weeks / TONE_PERIOD).floor();
        let a = fire_light(1.0, 1.0, 5.0, 0.3).x;
        let b = fire_light(1.0, 1.0, 5.0 + k * TONE_PERIOD, 0.3).x;
        assert!((a - b).abs() < 1e-3 * a, "{a} {b}");
        let c = (1.3 * tone_clock(TONE_PERIOD - 1e-9)).cos();
        assert!((c - 1.0).abs() < 1e-4, "the bob's 1.3 tone wraps whole");
    }

    #[test]
    fn bad_ships_are_dropped() {
        let mut bad = ship(None, 0.0, Mat4::IDENTITY);
        bad.hull.length = f32::NAN;
        let good = ship(None, 0.0, Mat4::IDENTITY);
        let st = ShipsState::from_frame(&ShipsFrame {
            time: f64::NAN,
            wind: Vec3::NAN,
            ships: &[bad, good],
        });
        assert_eq!(st.ships.len(), 1);
        assert_eq!(st.time, 0.0);
        assert_eq!(st.wind, Vec3::ZERO);
    }
}
