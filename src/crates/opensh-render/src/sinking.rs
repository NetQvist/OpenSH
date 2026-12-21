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
//! - **Fire**: each [`FireSpot`] above the water is a fire (`ShipParticles::Fire`: the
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
use opensh_core::math::smoothstep;

use crate::effects::{SmokeEmitter, SmokeKind, rand3};
use crate::refill;

mod derived;
pub(crate) use derived::*;
mod light_grid;
pub use light_grid::*;
mod lights;
pub use lights::*;
mod state;
pub(crate) use state::*;
#[cfg(test)]
mod tests;
mod visual;

/// Most point lights per frame (fires, flashes, flares, a room's lamps; the nearest to the
/// camera kept). Each fragment loops over only those that reach it ([`LightUniforms`]).
pub const MAX_SHIP_LIGHTS: usize = 64;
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

/// A piece of debris let go where the waterline crossed a ship's deck line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DebrisRelease {
    /// Which piece (varies its kind and look).
    pub slot: u32,
    /// Model z of the deck point it left from.
    pub z: f32,
    /// Seconds since it was released.
    pub age: f32,
    /// Model → render frame of the ship when it was released.
    pub pose: Mat4,
}

/// What [`ShipVisual::debris`] needs besides the ship.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DebrisSetup<'a> {
    /// Debris models (`0` = none drawn).
    pub kinds: usize,
    /// Most pieces per ship.
    pub count: usize,
    /// Wind at 10 m (m/s, render frame; x and z used).
    pub wind: Vec3,
    /// The effects clock (bob phase).
    pub time: f64,
    /// Mean sea level in the render frame (−origin height: the render origin may be a
    /// camera's eye high above the sea).
    pub sea_level: f32,
    /// The pieces let go so far (the caller notes where the waterline crossed the deck:
    /// `opensh_present::sinking`); none: no debris.
    pub releases: &'a [DebrisRelease],
}

impl DebrisSetup<'_> {
    /// `kinds` models, at most `count` pieces, the sea at render height `sea_level`, no
    /// releases yet.
    pub fn new(kinds: usize, count: usize, wind: Vec3, time: f64, sea_level: f32) -> Self {
        Self {
            kinds,
            count,
            wind,
            time,
            sea_level,
            releases: &[],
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
/// per piece (*our fit*: the library's crates read 1.7–3.9 m across, against a look of
/// 0.3–1.5 m crates, planks and barrels).
pub const DEBRIS_SCALE: f32 = 0.4;
/// How far a floating piece's origin lies below the sea (m; *our fit*: most of a crate
/// under water, little showing).
pub const DEBRIS_FLOAT: f32 = 0.25;
/// Spreading speed of floating debris, from / to (m/s, decaying over 60 s; *our fit*, was
/// 0.2–0.6: the pieces stay close to the hull).
pub const DEBRIS_SPREAD: (f32, f32) = (0.03, 0.15);
/// Metres of deck line to a piece of debris: a ship lets go one piece for each stretch of
/// this length that the waterline crosses (about one piece per 10 m of hull length).
pub const DEBRIS_SPACING: f32 = 10.0;
/// Most pieces of debris a ship lets go (the biggest liners' deck lines).
pub const DEBRIS_MAX_PER_SHIP: usize = 80;

/// Section motion of a hull broken in two, tuned (a C2 broken amidships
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
    /// The length of the observed merchant the times above are set by (m: the stock C2's).
    pub const REFERENCE_LENGTH: f32 = 140.5;
    /// The scale of every break-up time for a hull `length` metres long: √(length /
    /// [`REFERENCE_LENGTH`]) (a hull's motions go as the root of its size), within 0.5..2
    /// (*our fit*). The observed merchant keeps her times.
    pub fn time_scale(length: f32) -> f32 {
        if length > 0.0 {
            (length / REFERENCE_LENGTH).sqrt().clamp(0.5, 2.0)
        } else {
            1.0
        }
    }
}
