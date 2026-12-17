//! Gunfire and air combat on screen (`documentation/rendering/gunfire.md`, "Gunfire and air combat"):
//! muzzle flashes with their smoke, shell tracers and trails, shell splashes on the sea,
//! flak air bursts, hits, falling bombs and depth charges with the shock ring of a heavy
//! splash, aircraft propeller discs, smoking and burning aircraft, and aircraft crashing
//! into the sea.
//!
//! Engine-neutral and stateless, like [`crate::sinking`]: the caller (the game) describes
//! what is happening this frame in plain values ([`crate::Renderer::set_combat`]), each
//! event with the time it began on the same clock as [`CombatFrame::time`]; every particle
//! is a closed-form function of its age and seeded random numbers, so a frame renders the
//! same after any history. The renderer adds the particles, the stretched tracer and bomb
//! streaks and the short point lights of flashes and bursts (the fires' light list, shared
//! with [`crate::sinking`]).
//!
//! Values are our choices tuned by eye (marked *guess*) or historical orders of magnitude
//! (marked *historical*); the data's own effect textures replace the sprites through
//! [`crate::Renderer::set_effect_sprite`].

use glam::Vec3;

use crate::effects::particles::{
    G, Particle, emitted, explosion, fire_color, horizontal, random_dir, scaled, water_column,
};
use crate::effects::sprites::SpriteLayer;
use crate::effects::{PointEffect, PointEffectKind, rand3};
use crate::refill;
use crate::sinking::FireLight;
use opensh_core::math::smoothstep;

mod aircraft;
use aircraft::*;
mod bursts;
use bursts::*;
mod frame;
pub(crate) use frame::*;
mod gunfire;
use gunfire::*;
mod helpers;
use helpers::*;
mod shock_ring;
pub(crate) use shock_ring::shock_ring;
use shock_ring::*;
pub use shock_ring::{RING_LIFE, RING_PIECES, RING_REACH, RingShape, ring_shape};
mod state;
pub(crate) use state::*;
#[cfg(test)]
mod tests;

/// Most muzzle flashes drawn (nearest kept).
pub const MAX_FLASHES: usize = 64;
/// Most shells in flight drawn.
pub const MAX_SHELLS: usize = 128;
/// Most bursts (splashes, flak, hits) drawn.
pub const MAX_BURSTS: usize = 128;
/// Most falling stores drawn.
pub const MAX_STORES: usize = 64;
/// Most propeller discs drawn.
pub const MAX_PROPS: usize = 32;
/// Most smoking aircraft drawn.
pub const MAX_TRAILS: usize = 16;
/// Most crashes drawn.
pub const MAX_CRASHES: usize = 8;
/// Most searchlight beams drawn (the nearest).
pub const MAX_BEAMS: usize = 16;
/// Star shells drawn (the nearest).
pub const MAX_STAR_SHELLS: usize = 8;

/// Seconds a muzzle flash's smoke is drawn.
pub const FLASH_LIFE: f32 = 7.0;
/// Seconds a splash is drawn (small ones end sooner).
pub const SPLASH_LIFE: f32 = 12.0;
/// Seconds a flak burst's cloud is drawn.
pub const FLAK_LIFE: f32 = 14.0;
/// Seconds a hit's smoke is drawn.
pub const HIT_LIFE: f32 = 4.0;
/// Seconds a crash is drawn (the fuel burns and smokes for 45 s).
pub const CRASH_LIFE: f32 = 60.0;

/// A gun firing (the simulation's `GunFired`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MuzzleFlash {
    /// The muzzle (render frame, metres).
    pub position: Vec3,
    /// Direction the shell leaves in (need not be normalised).
    pub direction: Vec3,
    /// When the shot was fired (the frame's clock).
    pub fired: f64,
    /// Bore (m): 0.02 for light flak, 0.088 for the deck gun.
    pub calibre: f32,
    /// Picks the random variation; keep it fixed for the shot.
    pub seed: u32,
    /// The gun's fire effect from the data (`wpn_Cannon` `Fire.effect`), drawn instead of
    /// the procedural flash and smoke when registered
    /// ([`crate::Renderer::set_data_effects`]); turned so its forward (−Z) runs along
    /// [`Self::direction`].
    pub effect: Option<crate::effects::DataEffectId>,
}

/// Points a [`ShellTrace`] is drawn with along its span, from the head back.
pub const TRACE_POINTS: usize = 6;

/// A round's glowing trace from the data: its shell's `amun_Shell` `trace` link, a generator
/// laying short-lived additive sprites along the path (`@Shell_trace_Fast` for the guns
/// from 76 mm, `@Bulet_trace_Fast` below; `documentation/rendering/gunfire.md`, "Data
/// effects"), sampled at [`TRACE_POINTS`] ages over the sprites' life.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ShellTrace {
    /// Seconds of flight behind the head the trace spans (the sprites' life).
    pub span: f32,
    /// Width (m) of each segment, from the head back.
    pub width: [f32; TRACE_POINTS],
    /// Radiance each segment adds (linear: colour × opacity ×
    /// `crate::effects::data_effect::ADDITIVE_RADIANCE`).
    pub radiance: [Vec3; TRACE_POINTS],
}

impl ShellTrace {
    /// The trace of a data effect: its first additive bitmap, the sprites' size, colour
    /// and opacity over their life sampled at the middle of each segment; `None` without
    /// one (or with nothing to see).
    pub fn from_effect(effect: &crate::effects::DataEffect) -> Option<Self> {
        use crate::effects::data_effect::{ADDITIVE_RADIANCE, curve_at};
        let b = effect
            .emitters
            .iter()
            .flat_map(|e| &e.bitmaps)
            .find(|b| b.additive)?;
        let mut trace = Self {
            span: b.life,
            ..Self::default()
        };
        for k in 0..TRACE_POINTS {
            let t = (k as f32 + 0.5) / TRACE_POINTS as f32;
            trace.width[k] = (b.size * curve_at(&b.size_curve, t)).max(0.0);
            trace.radiance[k] = b.colour_at(t)
                * (b.opacity * curve_at(&b.opacity_curve, t)).max(0.0)
                * ADDITIVE_RADIANCE;
        }
        let seen = trace
            .width
            .iter()
            .zip(&trace.radiance)
            .any(|(w, r)| *w > 0.0 && r.max_element() > 0.0);
        (seen && trace.span.is_finite() && trace.span > 0.0).then_some(trace)
    }
}

/// A shell in flight (an entry of the simulation's `guns.shells`). Drawn when its shell has
/// a [`ShellTrace`] from the data, else only when it burns a tracer; the splash or burst
/// where it ends is a [`Burst`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellVisual {
    /// Where it left (render frame).
    pub origin: Vec3,
    /// Where it arrives (render frame): the target, the sea or the burst point.
    pub end: Vec3,
    /// Clock time it left.
    pub fired: f64,
    /// Clock time it arrives.
    pub impact: f64,
    /// Bore (m).
    pub calibre: f32,
    /// The round burns a tracer (light flak: every few rounds; the big guns none).
    pub tracer: bool,
    /// Picks the random variation.
    pub seed: u32,
    /// Its shell's trace from the data, drawn instead of the procedural tracer (and its
    /// smoke) on every round that has one.
    pub trace: Option<ShellTrace>,
}

/// What a [`Burst`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BurstKind {
    /// A round (or bomb or depth charge) striking the sea: a column of spray sized by
    /// [`Burst::size`] (`position.y` at the sea surface).
    Splash,
    /// A shell exploding in the air (the simulation's `ShellBurst { air: true }`): a flash
    /// and a black puff of smoke.
    Flak,
    /// A round striking a hull or an aircraft: a flash, sparks and a puff of smoke.
    Hit,
}

/// A short-lived burst at a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Burst {
    /// What it is.
    pub kind: BurstKind,
    /// Where (render frame).
    pub position: Vec3,
    /// When it happened (the frame's clock).
    pub time: f64,
    /// Size of the projectile (m): bore of a shell, diameter of a bomb or a depth charge.
    pub size: f32,
    /// Picks the random variation.
    pub seed: u32,
    /// The round's effect from the data (its shell's `splash` or `explosion` link), drawn
    /// instead of the procedural splash or hit when registered
    /// ([`crate::Renderer::set_data_effects`]).
    pub effect: Option<crate::effects::DataEffectId>,
}

/// What kind of store is falling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StoreKind {
    /// A bomb.
    Bomb,
    /// A depth charge.
    DepthCharge,
}

/// A bomb or depth charge falling (the simulation's `air.stores_in_air()`), drawn as a dark
/// streak along its velocity; a game that has the store's model draws that instead and
/// leaves this out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FallingStore {
    /// What it is.
    pub kind: StoreKind,
    /// Centre (render frame).
    pub position: Vec3,
    /// Velocity (m/s): the nose points along it.
    pub velocity: Vec3,
    /// Body length (m).
    pub length: f32,
    /// Body diameter (m).
    pub diameter: f32,
}

impl FallingStore {
    /// Model → render transform for a store model with its nose along −Z (the render
    /// frame's forward): at `position`, the nose along the velocity.
    pub fn pose(&self) -> glam::Mat4 {
        let fwd = self.velocity.try_normalize().unwrap_or(Vec3::NEG_Y);
        let rot = glam::Quat::from_rotation_arc(Vec3::NEG_Z, fwd);
        glam::Mat4::from_rotation_translation(rot, self.position)
    }
}

/// A running propeller seen as a translucent disc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PropDisc {
    /// The hub (render frame).
    pub hub: Vec3,
    /// Unit axis (the way the aircraft flies).
    pub axis: Vec3,
    /// Blade length (m).
    pub radius: f32,
    /// 0 stopped (nothing drawn) … 1 at flying speed.
    pub strength: f32,
}

/// A damaged aircraft trailing smoke, burning or falling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmokeTrail {
    /// The aircraft (render frame).
    pub position: Vec3,
    /// Its velocity (m/s).
    pub velocity: Vec3,
    /// Its span or length (m): the size of the smoke.
    pub size: f32,
    /// Thickness 0 … 1.
    pub density: f32,
    /// Flames at the source (an engine on fire).
    pub burning: bool,
    /// The aircraft falls freely: the trail curves down behind it.
    pub falling: bool,
    /// Picks the random variation; keep it fixed for the aircraft.
    pub seed: u32,
    /// The data's trail effect for this damage (an aircraft zone's link, `#plane_damaged`,
    /// `#plane_on_fire`), drawn instead of the procedural smoke and flames when registered
    /// ([`crate::Renderer::set_data_effects`]); a burning trail keeps its point light.
    pub effect: Option<crate::effects::DataEffectId>,
}

/// A star shell: a small greenish-white dot while it rises, then a large soft white glow
/// with a halo while it burns and sinks under its parachute.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StarShell {
    /// Where it is (render frame).
    pub position: Vec3,
    /// 0 while rising, 1 once burning (in between: bursting).
    pub burn: f32,
}

/// A searchlight burning (the simulation's `searchlight::beams`): a pale cone from the lamp,
/// swept by the simulation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SearchBeam {
    /// The lamp (render frame).
    pub origin: Vec3,
    /// Where it points (render frame, any length).
    pub direction: Vec3,
    /// How far it reaches (m).
    pub reach: f32,
    /// Half-angle of the cone (radians); 0: the picture's own.
    pub spread: f32,
    /// Beam colour (linear, 0..1); `Vec3::ZERO`: the picture's own.
    pub color: Vec3,
}

/// An aircraft that struck the sea (the simulation's `AircraftCrashed`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crash {
    /// Where it struck (render frame, on the sea surface).
    pub position: Vec3,
    /// When it struck (the frame's clock).
    pub time: f64,
    /// Span or length (m): the size of the splash and the fireball.
    pub size: f32,
    /// Picks the random variation.
    pub seed: u32,
    /// The data's crash effect (the aircraft model's `WaterInteraction` link), drawn
    /// instead of the procedural column, fireball and burning fuel when registered
    /// ([`crate::Renderer::set_data_effects`]); the flash still lights the sea.
    pub effect: Option<crate::effects::DataEffectId>,
}

/// Everything about gunfire and air combat in one frame ([`crate::Renderer::set_combat`]).
#[derive(Debug, Clone, Copy, Default)]
pub struct CombatFrame<'a> {
    /// Seconds on the effects clock (the simulation's time); every event's start is on it.
    pub time: f64,
    /// Wind at 10 m (m/s, render frame; x and z used): smoke drifts with it.
    pub wind: Vec3,
    /// Guns that fired (keep each for [`FLASH_LIFE`] seconds).
    pub flashes: &'a [MuzzleFlash],
    /// Shells in flight.
    pub shells: &'a [ShellVisual],
    /// Splashes, flak bursts and hits (keep each until its life is over: [`SPLASH_LIFE`],
    /// [`FLAK_LIFE`], [`HIT_LIFE`]).
    pub bursts: &'a [Burst],
    /// Bombs and depth charges in the air.
    pub stores: &'a [FallingStore],
    /// Running propellers.
    pub props: &'a [PropDisc],
    /// Smoking, burning and falling aircraft.
    pub trails: &'a [SmokeTrail],
    /// Aircraft that struck the sea (keep each for [`CRASH_LIFE`] seconds).
    pub crashes: &'a [Crash],
    /// Searchlights burning.
    pub beams: &'a [SearchBeam],
    /// Star shells in the air.
    pub star_shells: &'a [StarShell],
}
