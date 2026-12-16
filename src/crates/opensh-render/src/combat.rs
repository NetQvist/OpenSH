//! Gunfire and air combat on screen (`documentation/rendering/gunfire.md`, "Gunfire and air combat"):
//! muzzle flashes with their smoke, shell tracers and trails, shell splashes on the sea,
//! flak air bursts, hits, falling bombs and depth charges, aircraft propeller discs, smoking
//! and burning aircraft, and aircraft crashing into the sea.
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
    /// [`crate::effects::data_effect::ADDITIVE_RADIANCE`]).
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

/// An owned, sanitised copy of a [`CombatFrame`].
#[derive(Debug, Clone, Default)]
pub(crate) struct CombatState {
    pub time: f64,
    pub wind: Vec3,
    pub flashes: Vec<MuzzleFlash>,
    pub shells: Vec<ShellVisual>,
    pub bursts: Vec<Burst>,
    pub stores: Vec<FallingStore>,
    pub props: Vec<PropDisc>,
    pub trails: Vec<SmokeTrail>,
    pub crashes: Vec<Crash>,
    pub beams: Vec<SearchBeam>,
    pub star_shells: Vec<StarShell>,
}

fn fin(vs: &[Vec3]) -> bool {
    vs.iter().all(|v| v.is_finite())
}

fn pos_f(xs: &[f32]) -> bool {
    xs.iter().all(|x| x.is_finite() && *x > 0.0)
}

impl CombatState {
    /// Copies the frame, dropping entries with non-finite or meaningless values.
    #[cfg(test)]
    pub fn from_frame(f: &CombatFrame<'_>) -> Self {
        let mut s = Self::default();
        s.refill(Some(f));
        s
    }

    /// Replaces this copy with `frame` (`None`: nothing), dropping entries with
    /// non-finite or meaningless values; the buffers are reused.
    pub fn refill(&mut self, frame: Option<&CombatFrame<'_>>) {
        let f = frame.copied().unwrap_or_default();
        self.time = if f.time.is_finite() { f.time } else { 0.0 };
        self.wind = if f.wind.is_finite() {
            f.wind
        } else {
            Vec3::ZERO
        };
        refill::copy_filtered(&mut self.flashes, f.flashes, |m| {
            fin(&[m.position, m.direction])
                && m.fired.is_finite()
                && pos_f(&[m.calibre])
                && m.direction.length_squared() > 0.0
        });
        refill::copy_filtered(&mut self.shells, f.shells, |s| {
            fin(&[s.origin, s.end])
                && s.fired.is_finite()
                && s.impact.is_finite()
                && s.impact > s.fired
                && pos_f(&[s.calibre])
        });
        refill::copy_filtered(&mut self.bursts, f.bursts, |b| {
            fin(&[b.position]) && b.time.is_finite() && pos_f(&[b.size])
        });
        refill::copy_filtered(&mut self.stores, f.stores, |s| {
            fin(&[s.position, s.velocity]) && pos_f(&[s.length, s.diameter])
        });
        refill::copy_filtered(&mut self.props, f.props, |p| {
            fin(&[p.hub, p.axis])
                && p.axis.length_squared() > 0.0
                && pos_f(&[p.radius])
                && p.strength.is_finite()
                && p.strength > 0.0
        });
        refill::copy_filtered(&mut self.trails, f.trails, |t| {
            fin(&[t.position, t.velocity])
                && pos_f(&[t.size])
                && t.density.is_finite()
                && t.density > 0.0
        });
        refill::copy_filtered(&mut self.crashes, f.crashes, |c| {
            fin(&[c.position]) && c.time.is_finite() && pos_f(&[c.size])
        });
        refill::copy_filtered(&mut self.beams, f.beams, |b| {
            fin(&[b.origin, b.direction]) && b.direction.length_squared() > 0.0 && pos_f(&[b.reach])
        });
        refill::copy_filtered(&mut self.star_shells, f.star_shells, |s| {
            fin(&[s.position]) && s.burn.is_finite()
        });
    }

    pub fn is_empty(&self) -> bool {
        self.flashes.is_empty()
            && self.shells.is_empty()
            && self.bursts.is_empty()
            && self.stores.is_empty()
            && self.props.is_empty()
            && self.trails.is_empty()
            && self.crashes.is_empty()
            && self.beams.is_empty()
            && self.star_shells.is_empty()
    }
}

/// The camera as the effects need it.
#[derive(Debug, Clone)]
pub(crate) struct View {
    pub camera: Vec3,
    /// Metres per pixel per metre of distance (`2 tan(fov/2) / height`): streaks and flashes
    /// never get thinner than about two pixels.
    pub per_px: f32,
    /// How the splashes' water columns look.
    pub splash: crate::effects::SplashLook,
    /// The data's effects (bursts and flashes that name one).
    pub data: std::sync::Arc<crate::effects::data_effect::DataEffects>,
}

impl View {
    fn px(&self, at: Vec3, pixels: f32) -> f32 {
        at.distance(self.camera) * self.per_px * pixels
    }
}

/// What the combat state adds to a frame.
#[derive(Debug, Clone, Default)]
pub(crate) struct Derived {
    /// Particle groups, each shaded as one unit.
    pub groups: Vec<Vec<Particle>>,
    /// Point lights (flashes, bursts, fires).
    pub lights: Vec<FireLight>,
}

/// The `cap` items nearest the camera, in their given order.
fn nearest<T>(items: &[T], at: impl Fn(&T) -> Vec3, cap: usize, cam: Vec3) -> Vec<&T> {
    let mut v: Vec<(f32, usize)> = items
        .iter()
        .enumerate()
        .map(|(i, t)| (at(t).distance_squared(cam), i))
        .collect();
    if v.len() > cap {
        v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        v.truncate(cap);
        v.sort_by_key(|x| x.1);
    }
    v.into_iter().map(|(_, i)| &items[i]).collect()
}

fn glow(pos: Vec3, size: f32, emissive: Vec3) -> Particle {
    let mut p = Particle::new(pos, size, SpriteLayer::Glow);
    p.albedo = Vec3::ZERO;
    p.emissive = emissive;
    p.occlusion = 0.0;
    p
}

/// A stretched glow along `half` (a half-length vector) `width` wide.
fn streak(centre: Vec3, half: Vec3, width: f32, emissive: Vec3) -> Particle {
    let mut p = glow(centre, width, emissive);
    p.streak = half;
    p
}

fn light(position: Vec3, colour: Vec3, intensity: f32) -> FireLight {
    FireLight {
        position,
        color: colour * intensity,
        soot_radius: 0.0,
    }
}

/// Muzzle flash colour (a hot yellow-white).
const FLASH_COLOR: Vec3 = Vec3::new(1.0, 0.72, 0.38);
/// Tracer colour (red-orange, *guess*).
const TRACER_COLOR: Vec3 = Vec3::new(1.0, 0.42, 0.12);

/// The particles of the data effect `id` at `age` (`false`: none registered).
fn data_effect(
    v: &View,
    id: Option<crate::effects::DataEffectId>,
    at: (Vec3, glam::Quat),
    (age, seed): (f32, u32),
    density: f32,
    wind: Vec3,
    d: &mut Derived,
) -> bool {
    let Some(fx) = id.and_then(|id| v.data.get(id)) else {
        return false;
    };
    let mut g = Vec::new();
    crate::effects::data_effect::emit(
        &v.data,
        fx,
        crate::effects::data_effect::DataEmit {
            origin: at.0,
            age,
            scale: 1.0,
            rotation: at.1,
            seed,
            density,
            wind,
            ceiling: None,
        },
        &mut g,
    );
    d.groups.push(g);
    true
}

fn muzzle(f: &MuzzleFlash, now: f64, v: &View, density: f32, wind: Vec3, d: &mut Derived) {
    let a = (now - f.fired) as f32;
    if !(0.0..FLASH_LIFE).contains(&a) {
        return;
    }
    let turn = glam::Quat::from_rotation_arc(
        Vec3::NEG_Z,
        f.direction.try_normalize().unwrap_or(Vec3::NEG_Z),
    );
    if data_effect(
        v,
        f.effect,
        (f.position, turn),
        (a, f.seed),
        density,
        wind,
        d,
    ) {
        // The flash's light stays ours (the data's sprites do not light the scene).
        if a < 0.12 {
            let s = (f.calibre / 0.088).clamp(0.2, 3.0);
            d.lights.push(light(
                f.position,
                Vec3::new(1.0, 0.7, 0.35),
                900.0 * s * s * (-a / 0.025).exp(),
            ));
        }
        return;
    }
    // 1 = the 8.8 cm deck gun; the 2 cm flak is a fifth of it.
    let s = (f.calibre / 0.088).clamp(0.2, 3.0);
    let dir = f.direction.normalize();
    let mut g = Vec::new();
    if a < 0.12 {
        // A flash of about 25 ms (*guess*), very bright so bloom and the exposure react.
        let k = (-a / 0.025).exp();
        let core = (1.8 * s).max(v.px(f.position, 2.0));
        g.push(glow(
            f.position + dir * (0.6 * s),
            core,
            FLASH_COLOR * (300.0 * k),
        ));
        g.push(streak(
            f.position + dir * (1.4 * s),
            dir * (1.4 * s),
            (0.55 * s).max(v.px(f.position, 1.5)),
            Vec3::new(1.0, 0.6, 0.25) * (150.0 * k),
        ));
        d.lights.push(light(
            f.position + dir * (1.0 * s),
            Vec3::new(1.0, 0.7, 0.35),
            900.0 * s * s * k,
        ));
    }
    // Powder smoke: puffs thrown forward, then drifting and thinning (*guess*).
    for j in 0..scaled(5, density) {
        let r = |k| rand3(f.seed ^ 0x6d7a_6c65, j, k);
        let t = a - 0.015 * j as f32;
        if t <= 0.0 {
            continue;
        }
        let out = s * (1.0 + 5.0 * (1.0 - (-t / 0.5).exp()) * (0.4 + 0.6 * r(0)));
        let pos = f.position
            + dir * out
            + random_dir(f.seed, j, 1) * (0.4 * s * t.sqrt())
            + Vec3::Y * (0.25 * t)
            + horizontal(wind) * (0.7 * t);
        let mut p = Particle::new(
            pos,
            s * (1.0 + 0.8 * r(2)) * (1.0 + 0.7 * t).powf(0.7),
            SpriteLayer::Puff,
        );
        p.albedo = Vec3::splat(0.6);
        p.opacity = 0.3
            * smoothstep(0.0, 0.15, t)
            * (-t / 2.5).exp()
            * (1.0 - smoothstep(0.7 * FLASH_LIFE, FLASH_LIFE, a));
        p.forward = 0.3;
        p.extinction = 0.2;
        p.rotation = std::f32::consts::TAU * r(3);
        g.push(p);
    }
    d.groups.push(g);
}

/// Position of a shell `u` seconds after it left: straight in the horizontal plane at a
/// constant speed, with gravity bending the path (a vacuum trajectory through both ends).
fn shell_at(s: &ShellVisual, u: f32) -> Vec3 {
    let t = (s.impact - s.fired) as f32;
    s.origin.lerp(s.end, u / t) + Vec3::Y * (0.5 * G * u * (t - u))
}

fn shell(s: &ShellVisual, now: f64, v: &View, wind: Vec3, d: &mut Derived) {
    if !s.tracer && s.trace.is_none() {
        return;
    }
    let t = (s.impact - s.fired) as f32;
    let a = (now - s.fired) as f32;
    if !(0.0..t).contains(&a) {
        return;
    }
    if let Some(trace) = &s.trace {
        data_trace(s, trace, a, v, d);
        return;
    }
    let speed = s.origin.distance(s.end) / t;
    // A bright streak, 50 ms of flight long and no longer than 40 m (*guess*).
    let tail_len = (speed * 0.05).clamp(2.0, 40.0);
    let tail_t = tail_len / speed.max(1.0);
    let head = shell_at(s, a);
    let tail = shell_at(s, (a - tail_t).max(0.0));
    let half = 0.5 * (head - tail);
    if half.length() < 1e-3 {
        return;
    }
    let width = (0.12 + 6.0 * s.calibre)
        .clamp(0.12, 0.5)
        .max(v.px(head, 1.8));
    let mut g = vec![
        streak(tail + half, half, width, TRACER_COLOR * 9.0),
        glow(head, 2.5 * width, TRACER_COLOR * 12.0),
    ];
    // A thin smoke trail behind it, one puff every 60 ms of flight, 1 s long (*guess*).
    let dt = 0.06;
    let k0 = ((a - 1.0).max(0.0) / dt).ceil() as u32;
    let k1 = (a / dt).floor() as u32;
    for k in k0..k1.min(k0 + 18) {
        let u = k as f32 * dt;
        let age = a - u;
        let r = |j| rand3(s.seed ^ 0x7472_6163, k, j);
        let pos = shell_at(s, u)
            + horizontal(wind) * (0.6 * age)
            + Vec3::Y * (0.3 * age)
            + random_dir(s.seed, k, 3) * (0.2 * age);
        let mut p = Particle::new(
            pos,
            (0.4 + 0.5 * age) * (s.calibre / 0.02).clamp(0.6, 2.5),
            SpriteLayer::Puff,
        );
        p.albedo = Vec3::splat(0.7);
        p.opacity = 0.10 * smoothstep(0.0, 0.1, age) * (-age / 0.5).exp();
        p.forward = 0.3;
        p.extinction = 0.05;
        p.rotation = std::f32::consts::TAU * r(4);
        g.push(p);
    }
    d.groups.push(g);
}

/// The data's trace of a round `a` seconds after it left: one additive streak per segment
/// of the span behind the head, as wide as the data's sprites there; at least a pixel wide,
/// its radiance thinned by the widening so a far round stays as bright in all as a near one.
fn data_trace(s: &ShellVisual, trace: &ShellTrace, a: f32, v: &View, d: &mut Derived) {
    let step = trace.span / TRACE_POINTS as f32;
    let mut g = Vec::with_capacity(TRACE_POINTS);
    for k in 0..TRACE_POINTS {
        let u0 = a - step * k as f32;
        if u0 <= 0.0 {
            break;
        }
        let (w, radiance) = (trace.width[k], trace.radiance[k]);
        if w <= 0.0 || radiance.max_element() <= 0.0 {
            continue;
        }
        let head = shell_at(s, u0);
        let tail = shell_at(s, (u0 - step).max(0.0));
        let half = 0.5 * (head - tail);
        let mid = tail + half;
        let drawn = w.max(v.px(mid, 1.0));
        g.push(streak(mid, half, drawn, radiance * (w / drawn)));
    }
    if !g.is_empty() {
        d.groups.push(g);
    }
}

/// Strength of the library's shell splash (1 = 18 m high) for a projectile of `size` m:
/// about 15 m for 8.8 cm, 3 m for 2 cm, 36 m at most for a bomb (*guess*, scaled from
/// shell splashes of a few metres to a few tens of metres).
fn splash_strength(size: f32) -> f32 {
    ((size / 0.1).powf(3.6)).clamp(1e-4, 8.0)
}

fn burst(b: &Burst, now: f64, v: &View, density: f32, wind: Vec3, d: &mut Derived) {
    let a = (now - b.time) as f32;
    if a < 0.0 {
        return;
    }
    if a < crate::effects::data_effect::MAX_DURATION
        && data_effect(
            v,
            b.effect,
            (b.position, glam::Quat::IDENTITY),
            (a, b.seed),
            density,
            wind,
            d,
        )
    {
        return;
    }
    match b.kind {
        BurstKind::Splash => {
            let strength = splash_strength(b.size);
            let c = strength.cbrt();
            if a > SPLASH_LIFE * c.max(0.4) {
                return;
            }
            let k = c.clamp(0.25, 1.0);
            let e = PointEffect {
                kind: PointEffectKind::ShellSplash,
                position: b.position,
                age: a,
                strength,
                seed: b.seed,
            };
            let mut g = Vec::new();
            water_column(
                &e,
                18.0,
                [
                    scaled((32.0 * k) as u32, density),
                    scaled((8.0 * k) as u32, density),
                    scaled((10.0 * k) as u32, density),
                ],
                wind,
                &v.splash,
                &mut g,
            );
            d.groups.push(g);
        }
        BurstKind::Flak => {
            if a > FLAK_LIFE {
                return;
            }
            // Burst radius 6 m for 8.8 cm, 3 m for 2 cm (*guess*; a flak burst's cloud was
            // some ten metres across, *historical* order of magnitude).
            let radius = (6.0 * (b.size / 0.088).sqrt()).clamp(2.0, 10.0);
            let mut g = Vec::new();
            if a < 0.08 {
                let k = (-a / 0.02).exp();
                g.push(glow(
                    b.position,
                    (2.0 * radius).max(v.px(b.position, 2.0)),
                    Vec3::new(1.0, 0.75, 0.4) * (250.0 * k),
                ));
                d.lights.push(light(
                    b.position,
                    Vec3::new(1.0, 0.8, 0.5),
                    4000.0 * (radius / 6.0).powi(2) * k,
                ));
            }
            for j in 0..scaled(7, density) {
                let r = |k| rand3(b.seed ^ 0x666c_616b, j, k);
                let grow = 1.0 - (-a / 0.15).exp();
                let pos = b.position
                    + random_dir(b.seed, j, 4) * (0.5 * radius * r(0) * grow)
                    + Vec3::Y * (0.6 * a)
                    + horizontal(wind) * (0.8 * a);
                let mut p = Particle::new(
                    pos,
                    radius * (0.6 + 0.6 * r(1)) * (0.15 + 0.85 * grow) * (1.0 + 0.04 * a),
                    SpriteLayer::Puff,
                );
                p.albedo = Vec3::splat(0.03);
                p.extinction = 1.0;
                p.opacity = 0.85
                    * smoothstep(0.0, 0.05, a)
                    * (-a / 6.0).exp()
                    * (1.0 - smoothstep(0.7 * FLAK_LIFE, FLAK_LIFE, a));
                p.emissive = fire_color(0.5) * (6.0 * (-a / 0.15).exp());
                p.rotation = std::f32::consts::TAU * r(2);
                g.push(p);
            }
            d.groups.push(g);
        }
        BurstKind::Hit => {
            if a > HIT_LIFE {
                return;
            }
            let s = (b.size / 0.088).clamp(0.2, 3.0);
            let mut g = Vec::new();
            if a < 0.1 {
                let k = (-a / 0.02).exp();
                g.push(glow(
                    b.position,
                    (1.2 * s).max(v.px(b.position, 2.0)),
                    Vec3::new(1.0, 0.7, 0.35) * (200.0 * k),
                ));
                d.lights.push(light(
                    b.position,
                    Vec3::new(1.0, 0.7, 0.35),
                    500.0 * s * s * k,
                ));
            }
            // Sparks thrown out on ballistic paths.
            for j in 0..scaled(6, density) {
                let r = |k| rand3(b.seed ^ 0x7370_726b, j, k);
                let t = a;
                if t > 0.7 * (0.5 + r(3)) {
                    continue;
                }
                let dir = random_dir(b.seed, j, 5);
                let vel = dir * (6.0 + 10.0 * r(0)) * s.sqrt();
                let pos = b.position + vel * t - Vec3::Y * (0.5 * G * t * t);
                let half = (vel - Vec3::Y * (G * t)) * 0.03;
                g.push(streak(
                    pos,
                    half,
                    (0.05 * s.sqrt()).max(v.px(pos, 1.5)),
                    TRACER_COLOR * 30.0,
                ));
            }
            for j in 0..scaled(3, density) {
                let r = |k| rand3(b.seed ^ 0x6869_7473, j, k);
                let t = a - 0.03 * j as f32;
                if t <= 0.0 {
                    continue;
                }
                let pos = b.position
                    + random_dir(b.seed, j, 6) * (0.6 * s * t.sqrt())
                    + Vec3::Y * (0.8 * t)
                    + horizontal(wind) * (0.6 * t);
                let mut p = Particle::new(
                    pos,
                    s * (1.0 + 0.6 * r(0)) * (1.0 + 0.8 * t),
                    SpriteLayer::Puff,
                );
                p.albedo = Vec3::splat(0.12);
                p.extinction = 0.5;
                p.opacity = 0.5 * smoothstep(0.0, 0.1, t) * (-t / 1.5).exp();
                p.rotation = std::f32::consts::TAU * r(1);
                g.push(p);
            }
            d.groups.push(g);
        }
    }
}

fn store(s: &FallingStore, v: &View, d: &mut Derived) {
    let Some(dir) = s.velocity.try_normalize() else {
        return;
    };
    let half = dir * (0.5 * s.length);
    let width = s.diameter.max(v.px(s.position, 1.5));
    let mut p = Particle::new(s.position, width, SpriteLayer::Glow);
    p.streak = half;
    // Dark olive steel, lit by the sun and sky like any particle.
    p.albedo = match s.kind {
        StoreKind::Bomb => Vec3::new(0.07, 0.075, 0.06),
        StoreKind::DepthCharge => Vec3::new(0.09, 0.09, 0.085),
    };
    p.opacity = 1.0;
    p.extinction = 0.3;
    d.groups.push(vec![p]);
}

/// Wedges per propeller disc.
const PROP_WEDGES: u32 = 10;

fn prop(p: &PropDisc, v: &View, d: &mut Derived) {
    let axis = p.axis.normalize();
    let view = (p.hub - v.camera).try_normalize().unwrap_or(Vec3::NEG_Z);
    let facing = axis.dot(view).abs();
    let u = axis.any_orthonormal_vector();
    let w = axis.cross(u);
    // Seen edge-on the disc is a thin line: the wedges' width follows the facing.
    let across = (std::f32::consts::TAU * p.radius / PROP_WEDGES as f32) * (0.12 + 0.88 * facing);
    let mut g = Vec::new();
    for k in 0..PROP_WEDGES {
        let th = std::f32::consts::TAU * (k as f32 + 0.5) / PROP_WEDGES as f32;
        let radial = u * th.cos() + w * th.sin();
        let mut q = Particle::new(
            p.hub + radial * (0.5 * p.radius),
            (1.5 * across).max(v.px(p.hub, 1.0)),
            SpriteLayer::Glow,
        );
        q.streak = radial * (0.5 * p.radius);
        q.albedo = Vec3::splat(0.12);
        q.opacity = 0.2 * p.strength.min(1.0);
        q.extinction = 0.1;
        g.push(q);
    }
    d.groups.push(g);
}

/// A trail drawn by the data's effect (`false`: none registered): its generators run
/// along the aircraft's path since it was first damaged ([`data_effect::emit_along`],
/// `effects/particles.md`, "Aircraft"), each particle starting where the aircraft was.
fn data_trail(
    t: &SmokeTrail,
    now: f64,
    v: &View,
    density: f32,
    wind: Vec3,
    past: &dyn Fn(f32) -> Vec3,
    d: &mut Derived,
) -> bool {
    use crate::effects::data_effect;
    let Some(fx) = t.effect.and_then(|id| v.data.get(id)) else {
        return false;
    };
    let along = data_effect::Along {
        now,
        start: f64::NEG_INFINITY,
        path: past,
        rotation: glam::Quat::IDENTITY,
        seed: t.seed ^ 0x706c_616e,
        density,
        wind,
        ceiling: None,
        under_water: false,
        split: 1,
        spread: 0.0,
    };
    let layer = |b: &crate::effects::DataBitmap| v.data.layer(b);
    let mut g = Vec::new();
    for (gi, e) in fx.emitters.iter().enumerate() {
        data_effect::emit_along(
            gi as u32, e.offset, e.radius, e.cone, &e.bitmaps, &layer, &along, &mut g,
        );
    }
    d.groups.push(g);
    true
}

fn trail(t: &SmokeTrail, now: f64, v: &View, density: f32, wind: Vec3, d: &mut Derived) {
    let dn = t.density.clamp(0.0, 1.0);
    let (interval, life) = (0.1, 14.0);
    let dark = t.burning || t.falling;
    let base = (0.25 * t.size).clamp(0.6, 6.0);
    let past = |a: f32| {
        let fall = if t.falling {
            Vec3::Y * (0.5 * G * a * a)
        } else {
            Vec3::ZERO
        };
        // Where the aircraft was `a` seconds ago (constant velocity, or free fall).
        t.position - t.velocity * a - fall
    };
    if data_trail(t, now, v, density, wind, &past, d) {
        if t.burning {
            let base = (0.25 * t.size).clamp(0.6, 6.0);
            let flicker = 0.85 + 0.15 * (11.0 * now as f32 + t.seed as f32).sin();
            d.lights.push(light(
                t.position,
                Vec3::new(1.0, 0.42, 0.12),
                3.5 * (base * 2.0).powi(2) * flicker,
            ));
        }
        return;
    }
    let mut g = Vec::new();
    let count = scaled((life / interval) as u32, density);
    for (k, a) in emitted(now, interval / density, life, count) {
        let r = |j| rand3(t.seed, k, j);
        let pos = past(a)
            + horizontal(wind) * a
            + Vec3::Y * (if dark { 1.2 * a } else { 0.4 * a })
            + random_dir(t.seed, k, 1) * (0.3 * base * a.sqrt());
        let mut p = Particle::new(
            pos,
            base * (0.8 + 0.5 * r(3)) * (1.0 + 0.5 * a).powf(0.9),
            SpriteLayer::Puff,
        );
        p.albedo = Vec3::splat(if dark { 0.04 } else { 0.35 });
        p.extinction = if dark { 1.0 } else { 0.3 };
        p.opacity = (dn
            * 0.6
            * smoothstep(0.0, 0.3, a)
            * (-a / 7.0).exp()
            * (1.0 - smoothstep(0.8 * life, life, a)))
        .min(1.0);
        p.forward = 0.2;
        p.rotation = std::f32::consts::TAU * r(4);
        g.push(p);
    }
    if t.burning {
        // Flames licking back from the engine.
        let (fi, fl) = (0.04, 0.35);
        for (k, a) in emitted(now, fi / density, fl, scaled((fl / fi) as u32, density)) {
            let r = |j| rand3(t.seed ^ 0x666c_6d65, k, j);
            let f = a / fl;
            let pos = past(a) + random_dir(t.seed, k, 1) * (0.2 * base);
            let mut p = Particle::new(
                pos,
                base * (0.9 - 0.4 * f) * (0.7 + 0.6 * r(2)),
                SpriteLayer::Flame,
            );
            p.albedo = Vec3::ZERO;
            p.emissive = fire_color(1.0 - f) * 12.0 * (1.0 - f).powf(1.5);
            p.opacity = 0.6 * (1.0 - f);
            p.occlusion = 0.2;
            g.push(p);
        }
        let flicker = 0.85 + 0.15 * (11.0 * now as f32 + t.seed as f32).sin();
        d.lights.push(light(
            t.position,
            Vec3::new(1.0, 0.42, 0.12),
            3.5 * (base * 2.0).powi(2) * flicker,
        ));
    }
    d.groups.push(g);
}

fn crash(c: &Crash, now: f64, v: &View, density: f32, wind: Vec3, d: &mut Derived) {
    let splash = &v.splash;
    let a = (now - c.time) as f32;
    if !(0.0..CRASH_LIFE).contains(&a) {
        return;
    }
    // The data's crash effect: drawn as its generators have it, the flash's light kept.
    if data_effect(
        v,
        c.effect,
        (c.position, glam::Quat::IDENTITY),
        (a, c.seed),
        density,
        wind,
        d,
    ) {
        if a < 0.4 {
            d.lights.push(light(
                c.position + Vec3::Y * (0.2 * c.size),
                Vec3::new(1.0, 0.7, 0.35),
                20.0 * c.size * c.size * (-a / 0.12).exp(),
            ));
        }
        return;
    }
    // The splash: a column about half the span high (*guess*).
    let col = PointEffect {
        kind: PointEffectKind::WaterColumn,
        position: c.position,
        age: a,
        strength: (c.size / 90.0).powi(3).clamp(1e-4, 1.0),
        seed: c.seed,
    };
    if a < PointEffectKind::WaterColumn.duration() {
        let mut g = Vec::new();
        water_column(
            &col,
            45.0,
            [
                scaled(50, density),
                scaled(14, density),
                scaled(14, density),
            ],
            wind,
            splash,
            &mut g,
        );
        d.groups.push(g);
    }
    // The fireball of the fuel, a smaller explosion than a torpedo's.
    let blast = PointEffect {
        kind: PointEffectKind::Explosion,
        position: c.position + Vec3::Y * (0.15 * c.size),
        age: a,
        strength: (c.size / 30.0).powi(3).clamp(1e-3, 4.0),
        seed: c.seed.wrapping_add(1),
    };
    if a < 40.0 * blast.strength.cbrt().max(1.0) {
        let mut g = Vec::new();
        explosion(&blast, density, wind, &mut g);
        d.groups.push(g);
    }
    // Burning fuel on the water for about 45 s, fading (*guess*), and its smoke.
    let burn = 45.0;
    if a < burn {
        let fade = (-a / 18.0).exp() * (1.0 - smoothstep(0.7 * burn, burn, a));
        let radius = (0.3 * c.size).max(2.0);
        let mut g = Vec::new();
        let (fi, fl) = (0.05, 1.6);
        for (k, age) in emitted(now, fi / density, fl, scaled((fl / fi) as u32, density)) {
            let r = |j| rand3(c.seed ^ 0x6675_656c, k, j);
            let f = age / fl;
            let te = a - age;
            if te < 0.0 {
                continue;
            }
            let burn_fade = (-te / 18.0).exp() * (1.0 - smoothstep(0.7 * burn, burn, te));
            let dist = radius * r(0).sqrt();
            let ang = std::f32::consts::TAU * r(1);
            let pos = c.position
                + Vec3::new(ang.cos() * dist, 0.4 + 1.3 * age, ang.sin() * dist)
                + horizontal(wind) * (0.2 * age);
            let mut p = Particle::new(
                pos,
                (2.0 + 3.0 * r(2)) * (0.5 + 0.5 * burn_fade) * (1.0 - 0.4 * f),
                SpriteLayer::Flame,
            );
            p.albedo = Vec3::ZERO;
            p.emissive = fire_color(1.0 - f) * 10.0 * (1.0 - f).powf(1.5) * (0.7 + 0.6 * r(3));
            p.opacity = 0.55 * (1.0 - f) * burn_fade;
            p.occlusion = 0.2;
            g.push(p);
        }
        let (si, sl) = (0.4, 25.0);
        for (k, age) in emitted(now, si / density, sl, scaled((sl / si) as u32, density)) {
            let r = |j| rand3(c.seed ^ 0x736d_6f6b, k, j);
            let te = a - age;
            if te < 0.0 {
                continue;
            }
            let burn_fade = 1.0 - smoothstep(0.0, burn, te);
            let rise = 5.0 * 10.0 * (1.0 - (-age / 10.0).exp());
            let pos = c.position
                + Vec3::Y * (1.5 + rise)
                + horizontal(wind) * (0.9 * age)
                + random_dir(c.seed, k, 1) * (0.3 * radius * age.sqrt());
            let mut p = Particle::new(
                pos,
                radius * (0.8 + 0.4 * r(3)) * (1.0 + 0.2 * age).powf(0.9),
                SpriteLayer::Puff,
            );
            p.albedo = Vec3::splat(0.05);
            p.extinction = 1.0;
            p.opacity = 0.75 * smoothstep(0.0, 1.0, age) * (-age / 18.0).exp() * burn_fade;
            p.emissive = fire_color(0.4) * 3.0 * (-age / 1.5).exp() * burn_fade;
            p.rotation = std::f32::consts::TAU * r(4);
            g.push(p);
        }
        d.groups.push(g);
        let size = (0.6 * radius).max(2.0);
        d.lights.push(light(
            c.position + Vec3::Y * (0.6 * size),
            Vec3::new(1.0, 0.42, 0.12),
            3.5 * size * size * fade,
        ));
    }
    // The blast's flash lights the sea for an instant.
    if a < 0.4 {
        d.lights.push(light(
            c.position + Vec3::Y * (0.2 * c.size),
            Vec3::new(1.0, 0.7, 0.35),
            20.0 * c.size * c.size * (-a / 0.12).exp(),
        ));
    }
}

/// Derives the frame's particles and lights from the combat state at the state's time.
pub(crate) fn derive(state: &CombatState, density: f32, view: &View) -> Derived {
    let mut d = Derived::default();
    let (now, wind, cam) = (state.time, horizontal(state.wind), view.camera);
    for f in nearest(&state.flashes, |f| f.position, MAX_FLASHES, cam) {
        muzzle(f, now, view, density, wind, &mut d);
    }
    for s in nearest(&state.shells, |s| s.origin.midpoint(s.end), MAX_SHELLS, cam) {
        shell(s, now, view, wind, &mut d);
    }
    for b in nearest(&state.bursts, |b| b.position, MAX_BURSTS, cam) {
        burst(b, now, view, density, wind, &mut d);
    }
    for s in nearest(&state.stores, |s| s.position, MAX_STORES, cam) {
        store(s, view, &mut d);
    }
    for p in nearest(&state.props, |p| p.hub, MAX_PROPS, cam) {
        prop(p, view, &mut d);
    }
    for t in nearest(&state.trails, |t| t.position, MAX_TRAILS, cam) {
        trail(t, now, view, density, wind, &mut d);
    }
    for c in nearest(&state.crashes, |c| c.position, MAX_CRASHES, cam) {
        crash(c, now, view, density, wind, &mut d);
    }
    for b in nearest(&state.beams, |b| b.origin, MAX_BEAMS, cam) {
        beam(b, view, &mut d);
    }
    for s in nearest(&state.star_shells, |s| s.position, MAX_STAR_SHELLS, cam) {
        star_shell(s, view, &mut d);
    }
    d.groups.retain(|g| !g.is_empty());
    d
}

/// A rising star shell's colour (observed: a small greenish-white dot).
const STAR_RISING: Vec3 = Vec3::new(0.80, 1.0, 0.80);
/// A burning star shell's colour (observed: a neutral white glow).
const STAR_BURNING: Vec3 = Vec3::new(1.0, 1.0, 0.97);
/// The burning star shell's halo: its angular diameter (radians). Observed: a soft disc
/// about 130 px across on 768 lines from the bridge, a few km off (*fit*).
const STAR_HALO: f32 = 0.2;
/// Radiance of the rising dot's core (*fit*: a few bright pixels at night exposure).
const STAR_DOT: f32 = 3.0;
/// Radiance of the burning disc (*fit*: its middle about 80/255 grey on a night frame, as
/// observed; it lights the scene through [`STAR_LIGHT`], not through its own glare).
const STAR_GLOW: f32 = 0.0012;
/// Point-light intensity of a burning star shell (the sea and ships under it lit; the wider
/// ambient light is the game's `light_by_flares`). *Our choice.*
const STAR_LIGHT: f32 = 8000.0;

/// A star shell: a small dot with a faint glow while it rises; then a bright core in a
/// large soft halo of fixed angular size, and a light; no smoke.
fn star_shell(s: &StarShell, v: &View, d: &mut Derived) {
    let b = s.burn.clamp(0.0, 1.0);
    let colour = STAR_RISING.lerp(STAR_BURNING, b);
    let dist = (s.position - v.camera).length().max(1.0);
    let lerp = |a: f32, z: f32| a + (z - a) * b;
    // Rising: a small bright dot with a faint glow. Burning: a large soft disc with no
    // hard core (observed: a grey-white blur, its middle not blown out).
    let core = lerp(v.px(s.position, 1.5), v.px(s.position, 6.0)).max(0.5);
    let halo = lerp(v.px(s.position, 6.0), dist * STAR_HALO);
    d.groups.push(vec![
        glow(s.position, core, colour * lerp(STAR_DOT, STAR_GLOW)),
        glow(s.position, halo, colour * lerp(STAR_GLOW * 0.5, STAR_GLOW)),
    ]);
    if b > 0.0 {
        d.lights
            .push(light(s.position, STAR_BURNING, STAR_LIGHT * b));
    }
}

/// Searchlight colour (observed: a bright white lamp and beam; a faint cold tint, *guess*).
const BEAM_COLOR: Vec3 = Vec3::new(0.96, 0.98, 1.0);
/// The lamp's halo: angular diameter (radians). Observed: a bright white disc with a soft
/// halo about 120-140 px across at about 2 km on 768 lines from the bridge, the beam itself
/// pointing aside (*fit*).
const LAMP_HALO: f32 = 0.12;
/// Radiance of the lamp's halo when the beam faces the camera (*fit*: a soft grey-white
/// disc round a small blown-out core, as observed).
const LAMP_GLOW: f32 = 0.005;
/// Distance from the eye the lamp's halo is drawn at (m): nearer than the sea under it.
const LAMP_HALO_NEAR: f32 = 20.0;
/// Half-angle of the beam's cone (radians, about 0.3°, *guess*).
const BEAM_SPREAD: f32 = 0.005;
/// Glow pieces along a beam.
const BEAM_PIECES: usize = 48;

/// A searchlight: the lamp's glare, the cone lit in the haze and fading with distance, and
/// a light where it falls on the sea or reaches its end.
fn beam(b: &SearchBeam, v: &View, d: &mut Derived) {
    let dir = b.direction.normalize();
    // Where the beam meets the sea, if it points down before its reach.
    let length = if dir.y < -1e-4 {
        (b.origin.y / -dir.y).min(b.reach)
    } else {
        b.reach
    };
    if length < 1.0 {
        return;
    }
    let step = length / BEAM_PIECES as f32;
    // The lamp: a bright core and a large soft halo of fixed angular size, a little
    // stronger when the beam faces the camera.
    let to_eye = (v.camera - b.origin).normalize_or_zero();
    let facing = 0.5 + 0.5 * dir.dot(to_eye).max(0.0);
    let dist = b.origin.distance(v.camera).max(1.0);
    let halo_at = (LAMP_HALO_NEAR / dist).min(1.0);
    let mut g = vec![
        glow(
            b.origin,
            1.2f32.max(v.px(b.origin, 6.0)),
            BEAM_COLOR * (30.0 + 30.0 * facing),
        ),
        // The halo drawn near the eye at the same angular size, so the sea in front of a
        // low lamp does not cut it.
        glow(
            v.camera.lerp(b.origin, halo_at),
            halo_at * dist * LAMP_HALO,
            BEAM_COLOR * (LAMP_GLOW * facing),
        ),
    ];
    for k in 0..BEAM_PIECES {
        let mid = (k as f32 + 0.5) * step;
        let centre = b.origin + dir * mid;
        let width = (0.8 + 2.0 * BEAM_SPREAD * mid).max(v.px(centre, 1.5));
        // The haze glows less the farther along (the cone spreads its light).
        let fade = 1.0 / (1.0 + mid / 300.0);
        g.push(streak(
            centre,
            dir * 0.8 * step,
            width,
            BEAM_COLOR * 0.12 * fade,
        ));
    }
    d.groups.push(g);
    let end = b.origin + dir * length;
    d.lights.push(light(end + Vec3::Y * 2.0, BEAM_COLOR, 60.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_beam_ends_on_the_sea_and_lights_it() {
        let st = CombatState::from_frame(&CombatFrame {
            beams: &[
                SearchBeam {
                    origin: Vec3::new(0.0, 10.0, 0.0),
                    direction: Vec3::new(1.0, -0.01, 0.0),
                    reach: 2000.0,
                },
                SearchBeam {
                    origin: Vec3::ZERO,
                    direction: Vec3::ZERO,
                    reach: 2000.0,
                },
            ],
            ..CombatFrame::default()
        });
        assert_eq!(st.beams.len(), 1, "the beam without a direction is dropped");
        let d = derive(&st, 1.0, &view());
        assert_eq!(d.groups.len(), 1);
        assert_eq!(d.groups[0].len(), 2 + BEAM_PIECES);
        assert_eq!(d.lights.len(), 1);
        // 10 m up, 1 % down: on the sea at 1000 m.
        assert!((d.lights[0].position.x - 1000.0).abs() < 1.0);
    }

    fn view() -> View {
        View {
            camera: Vec3::new(0.0, 10.0, 200.0),
            per_px: 2.0 * (0.5f32 * 1.0).tan() / 1080.0,
            splash: Default::default(),
            data: Default::default(),
        }
    }

    fn flash(t: f64) -> MuzzleFlash {
        MuzzleFlash {
            position: Vec3::new(0.0, 5.0, 0.0),
            direction: Vec3::new(0.0, 0.1, -1.0),
            fired: t,
            calibre: 0.088,
            seed: 1,
            effect: None,
        }
    }

    fn state_with(f: impl FnOnce(&mut CombatState)) -> CombatState {
        let mut s = CombatState {
            time: 10.0,
            wind: Vec3::new(5.0, 0.0, 0.0),
            ..CombatState::default()
        };
        f(&mut s);
        s
    }

    fn count(d: &Derived) -> usize {
        d.groups.iter().map(Vec::len).sum()
    }

    #[test]
    fn flash_is_brief_and_lights_only_at_first() {
        let at = |age: f64| {
            derive(
                &state_with(|s| s.flashes.push(flash(10.0 - age))),
                1.0,
                &view(),
            )
        };
        let young = at(0.01);
        assert!(!young.lights.is_empty() && count(&young) >= 2);
        let bright: f32 = young.lights[0].color.max_element();
        assert!(bright > 300.0, "{bright}");
        // After the flash only smoke is left, and no light.
        let later = at(1.0);
        assert!(later.lights.is_empty() && count(&later) >= 3);
        assert!(later.groups[0].iter().all(|p| p.streak == Vec3::ZERO));
        // Over after the smoke's life; not yet fired: nothing.
        assert_eq!(count(&at(f64::from(FLASH_LIFE) + 0.1)), 0);
        assert_eq!(count(&at(-1.0)), 0);
    }

    #[test]
    fn flash_scales_with_the_bore() {
        let size = |c: f32| {
            let mut f = flash(10.0);
            f.calibre = c;
            derive(&state_with(|s| s.flashes.push(f)), 1.0, &view()).groups[0][0].size
        };
        assert!(size(0.088) > 2.0 * size(0.02));
    }

    fn tracer_shell(t: f64) -> ShellVisual {
        ShellVisual {
            origin: Vec3::new(0.0, 5.0, 0.0),
            end: Vec3::new(0.0, 0.0, -2000.0),
            fired: t,
            impact: t + 3.0,
            calibre: 0.02,
            tracer: true,
            seed: 4,
            trace: None,
        }
    }

    #[test]
    fn tracer_follows_its_path_and_ends_at_the_impact() {
        let s = tracer_shell(10.0 - 1.5);
        let d = derive(&state_with(|st| st.shells.push(s)), 1.0, &view());
        let head = d.groups[0][0];
        assert!(head.streak.length() > 1.0);
        // The streak's centre lies between the origin and the end, near mid-flight.
        assert!(head.pos.z < -800.0 && head.pos.z > -1200.0, "{}", head.pos);
        // Once landed or without a tracer: nothing.
        assert!(
            derive(
                &state_with(|st| st.shells.push(tracer_shell(5.0))),
                1.0,
                &view()
            )
            .groups
            .is_empty()
        );
        let dark = ShellVisual { tracer: false, ..s };
        assert!(
            derive(&state_with(|st| st.shells.push(dark)), 1.0, &view())
                .groups
                .is_empty()
        );
        // Gravity bends the path through both ends.
        assert!((shell_at(&s, 0.0) - s.origin).length() < 1e-4);
        assert!((shell_at(&s, 3.0) - s.end).length() < 1e-3);
        assert!(shell_at(&s, 1.5).y > 5.0);
    }

    /// The stock heavy shells' trace as read: 0.02 s sprites 0.4 m wide shrinking to
    /// nothing, orange to yellow, opacity 1 → 0.7 over the first fifth, then 0 rising to 1.
    fn trace_effect() -> crate::effects::DataEffect {
        use crate::effects::{DataBitmap, DataEffect, DataEmitter};
        DataEffect {
            emitters: vec![DataEmitter {
                life: 1.0,
                bitmaps: vec![DataBitmap {
                    additive: true,
                    life: 0.02,
                    rate: 5000.0,
                    size: 0.4,
                    size_curve: vec![[0.0, 1.0], [1.0, 0.0]],
                    opacity: 1.0,
                    opacity_curve: vec![[0.0, 1.0], [0.2, 0.7], [0.2001, 0.0], [1.0, 1.0]],
                    colours: vec![
                        (0.0, Vec3::new(1.0, 0.2, 0.05)),
                        (0.2, Vec3::new(1.0, 1.0, 0.2)),
                    ],
                    ..DataBitmap::default()
                }],
                ..DataEmitter::default()
            }],
            under_water: false,
        }
    }

    #[test]
    fn data_trace_follows_the_round_and_keeps_its_light_far_away() {
        let trace = ShellTrace::from_effect(&trace_effect()).unwrap();
        assert!((trace.span - 0.02).abs() < 1e-6);
        // Widest at the head, brightest there; the next segment is in the dark gap.
        assert!(trace.width[0] > trace.width[5] && trace.width[0] < 0.4);
        assert!(trace.radiance[0].x > 10.0 * trace.radiance[1].x);
        // Without an additive bitmap, or with nothing to see: no trace.
        let mut dark = trace_effect();
        dark.emitters[0].bitmaps[0].additive = false;
        assert_eq!(ShellTrace::from_effect(&dark), None);
        let s = ShellVisual {
            tracer: false,
            trace: Some(trace),
            calibre: 0.088,
            ..tracer_shell(10.0 - 1.5)
        };
        let d = derive(&state_with(|st| st.shells.push(s)), 1.0, &view());
        let g = &d.groups[0];
        assert_eq!(g.len(), TRACE_POINTS);
        // Head segment at the round, about 1/6 of 20 ms of flight long (667 m/s).
        let head = g[0];
        assert!(
            (head.pos - shell_at(&s, 1.5)).length() < 2.0,
            "{}",
            head.pos
        );
        assert!((head.streak.length() * 2.0 - 667.0 * 0.02 / 6.0).abs() < 0.3);
        // ~1 km off a 0.4 m streak is under a pixel: drawn a pixel wide, as bright in all.
        assert!(head.size > trace.width[0]);
        let energy = head.size * head.emissive.x;
        assert!((energy - trace.width[0] * trace.radiance[0].x).abs() < 1e-3 * energy.max(1.0));
        // Not before it leaves nor once it landed.
        for t in [12.0, 5.0] {
            let gone = ShellVisual {
                fired: t,
                impact: t + 3.0,
                ..s
            };
            assert!(
                derive(&state_with(|st| st.shells.push(gone)), 1.0, &view())
                    .groups
                    .is_empty()
            );
        }
    }

    #[test]
    fn splash_grows_with_the_projectile() {
        let top = |size: f32| {
            let b = Burst {
                kind: BurstKind::Splash,
                position: Vec3::ZERO,
                time: 10.0 - 1.5,
                size,
                seed: 2,
                effect: None,
            };
            derive(&state_with(|s| s.bursts.push(b)), 1.0, &view())
                .groups
                .iter()
                .flatten()
                .map(|p| p.pos.y)
                .fold(0.0, f32::max)
        };
        let (small, deck, bomb) = (top(0.02), top(0.088), top(0.3));
        assert!(small < deck && deck < bomb, "{small} {deck} {bomb}");
        assert!((5.0..30.0).contains(&deck), "{deck}");
        assert!(splash_strength(0.3) <= 8.0);
    }

    #[test]
    fn flak_burst_is_a_dark_cloud_with_a_flash() {
        let b = |age: f64| Burst {
            kind: BurstKind::Flak,
            position: Vec3::new(0.0, 300.0, -500.0),
            time: 10.0 - age,
            size: 0.088,
            seed: 3,
            effect: None,
        };
        let young = derive(&state_with(|s| s.bursts.push(b(0.02))), 1.0, &view());
        assert!(!young.lights.is_empty());
        let old = derive(&state_with(|s| s.bursts.push(b(3.0))), 1.0, &view());
        assert!(old.lights.is_empty());
        let dark = old.groups[0]
            .iter()
            .filter(|p| p.albedo.max_element() < 0.1 && p.opacity > 0.1)
            .count();
        assert!(dark >= 5, "{dark}");
        assert_eq!(
            count(&derive(
                &state_with(|s| s.bursts.push(b(f64::from(FLAK_LIFE) + 1.0))),
                1.0,
                &view()
            )),
            0
        );
    }

    #[test]
    fn stores_props_and_trails_draw() {
        let st = FallingStore {
            kind: StoreKind::Bomb,
            position: Vec3::new(0.0, 200.0, -300.0),
            velocity: Vec3::new(0.0, -80.0, -60.0),
            length: 2.0,
            diameter: 0.4,
        };
        let pr = PropDisc {
            hub: Vec3::new(10.0, 100.0, -300.0),
            axis: Vec3::NEG_Z,
            radius: 1.6,
            strength: 1.0,
        };
        let tr = SmokeTrail {
            position: Vec3::new(0.0, 150.0, -300.0),
            velocity: Vec3::new(0.0, -20.0, -60.0),
            size: 20.0,
            density: 1.0,
            burning: true,
            falling: true,
            seed: 6,
            effect: None,
        };
        let d = derive(
            &state_with(|s| {
                s.stores.push(st);
                s.props.push(pr);
                s.trails.push(tr);
            }),
            1.0,
            &view(),
        );
        assert_eq!(d.groups[0].len(), 1);
        assert!(d.groups[0][0].streak.length() > 0.9);
        assert_eq!(d.groups[1].len(), PROP_WEDGES as usize);
        assert!(d.groups[2].len() > 50);
        assert!(!d.lights.is_empty(), "a burning aircraft lights the air");
        // The nose points along the velocity.
        let nose = st.pose().transform_vector3(Vec3::NEG_Z);
        assert!(nose.dot(st.velocity.normalize()) > 0.999);
        // A disc seen edge-on is a thinner line than seen face-on.
        let width = |hub: Vec3| {
            let p = PropDisc { hub, ..pr };
            derive(&state_with(|s| s.props.push(p)), 1.0, &view()).groups[0][0].size
        };
        assert!(width(Vec3::new(0.0, 10.0, 0.0)) > 2.0 * width(Vec3::new(400.0, 10.0, 200.0)));
    }

    #[test]
    fn crash_splashes_burns_and_ends() {
        let c = Crash {
            position: Vec3::new(0.0, 0.0, -400.0),
            time: 5.0,
            size: 22.0,
            seed: 8,
            effect: None,
        };
        let at = |t: f64| {
            derive(
                &CombatState {
                    time: t,
                    crashes: vec![c],
                    ..CombatState::default()
                },
                1.0,
                &view(),
            )
        };
        let early = at(5.5);
        assert!(count(&early) > 100 && !early.lights.is_empty());
        let mid = at(25.0);
        assert!(count(&mid) > 20, "{}", count(&mid));
        assert_eq!(count(&at(5.0 + f64::from(CRASH_LIFE) + 1.0)), 0);
        assert_eq!(count(&at(4.0)), 0);
    }

    #[test]
    fn same_input_same_output_and_caps_hold() {
        let many: Vec<MuzzleFlash> = (0..200)
            .map(|i| MuzzleFlash {
                position: Vec3::new(i as f32, 5.0, 0.0),
                ..flash(10.0)
            })
            .collect();
        let s = state_with(|st| st.flashes = many);
        let a = derive(&s, 1.0, &view());
        let b = derive(&s, 1.0, &view());
        assert_eq!(a.groups.len(), MAX_FLASHES);
        assert_eq!(count(&a), count(&b));
        assert!(
            a.groups
                .iter()
                .flatten()
                .zip(b.groups.iter().flatten())
                .all(|(x, y)| x.pos == y.pos && x.size == y.size)
        );
        // The nearest are kept: the camera is at x = 0.
        let max_x = a
            .groups
            .iter()
            .flatten()
            .map(|p| p.pos.x)
            .fold(0.0, f32::max);
        assert!(max_x < 70.0, "{max_x}");
    }

    #[test]
    fn bad_input_is_dropped() {
        let mut bad = flash(1.0);
        bad.position = Vec3::NAN;
        let zero_dir = MuzzleFlash {
            direction: Vec3::ZERO,
            ..flash(1.0)
        };
        let st = CombatState::from_frame(&CombatFrame {
            time: f64::NAN,
            wind: Vec3::NAN,
            flashes: &[bad, zero_dir, flash(1.0)],
            shells: &[ShellVisual {
                impact: 0.0,
                ..tracer_shell(1.0)
            }],
            ..CombatFrame::default()
        });
        assert_eq!(st.flashes.len(), 1);
        assert!(st.shells.is_empty());
        assert_eq!((st.time, st.wind), (0.0, Vec3::ZERO));
        assert!(!st.is_empty());
        assert!(CombatState::default().is_empty());
    }
}
