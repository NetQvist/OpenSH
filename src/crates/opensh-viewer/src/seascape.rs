//! The model at sea: the ocean, cosmetic wave motion of the hull, its wake, funnel smoke,
//! a fire and torpedo hits (`--ocean`, `--wake`, `--smoke`, `--fire`, `--hit`; keys in
//! [`crate::ui::CONTROLS`]).
//!
//! **Frame**: the render frame moves with the ship. The model stays at the origin heading
//! north (−Z); the sea's world origin moves under it at the ship's speed, so the waves and
//! the world-anchored wake foam pass along the hull. In this frame the ship's velocity is
//! zero and the air moves at the relative wind `w − v`; the renderer's smoke drift
//! (`x_e − v·a + w·a + (v − w)·τ·(1 − e^(−a/τ))`) then gives exactly the world-frame plume
//! seen from the moving ship. Hits stay where they happened in the world, so they drift
//! aft at the ship's speed.
//!
//! **Motion** is cosmetic: heave is the mean wave height over the waterplane, pitch and
//! roll the least-squares slopes of the heights along and across it (roll halved: a
//! narrow beam follows short waves too eagerly). No hydrodynamics; the game's ships get
//! theirs from the simulation.
//!
//! Everything is a function of one clock (`--time`, running in the window), so
//! screenshots are reproducible.

use std::time::Duration;

use anyhow::Result;
use glam::{DVec2, DVec3, Mat4, Vec3};
use opensh_app::sea::{SeaGrids, SeaUpload};
use opensh_core::angle::heading_xz;
use opensh_ocean::SeaState;
use opensh_render::{
    DrawInstance, EffectsFrame, PointEffect, PointEffectKind, Renderer, SmokeEmitter, SmokeKind,
    Wake, WakeKind,
};

use crate::hull::HullInfo;
use crate::sink::{SinkMode, SinkParts, demo_fires};

/// Pieces of debris a sinking ship leaves (`--sink`).
const DEBRIS_PIECES: usize = 40;

/// A sinking ship (`--sink`): how, the model's sinking parts, when the loss begins.
#[derive(Debug, Clone)]
pub struct Sinking {
    pub mode: SinkMode,
    pub parts: SinkParts,
    /// Clock time at which the loss begins (s).
    pub at: f64,
    /// Oil leak (0 … 1).
    pub oil: f32,
    /// Fires on board.
    pub fire: bool,
    /// Where the first fire burns (model space).
    pub fire_anchor: Vec3,
}

/// Metres per second in one knot.
pub use opensh_core::units::KNOT;
/// Highest wind the keys reach (m/s).
pub const MAX_WIND: f64 = 30.0;
/// Highest speed the keys reach (knots).
pub const MAX_SPEED_KN: f64 = 35.0;
/// Explosion height above the water column at a hit (m).
const BLAST_HEIGHT: f32 = 5.0;

/// Rise and sink rates near the surface (m/s): the observed boat rose and sank at about
/// 1.2 m/s at depth (`notes/observed/handling/diving.md`), slower as the tanks finish blowing.
const TRANSIT_RATE: f32 = 0.8;

/// A depth charge going off at clock 0 (`--charge`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChargeDemo {
    /// Its depth (m).
    pub depth: f64,
    /// The hull's side it is on (+1 = starboard).
    pub side: f32,
}

/// How far off the hull's side the `--charge` goes off (m).
const CHARGE_OFF_SIDE: f32 = 40.0;

/// A boat surfacing or diving (`--surfacing`, `--diving`): seconds since its deck crossed
/// the sea level (negative: before).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transit {
    pub surfacing: bool,
    pub t: f32,
}

impl Transit {
    /// Deck height above the sea level and vertical speed (m, m/s) for a deck that floats
    /// `freeboard` m above the water when surfaced: rising at [`TRANSIT_RATE`] and easing
    /// out to the freeboard after breaking the surface; sinking steadily when diving.
    pub fn deck(&self, freeboard: f32) -> (f32, f32) {
        let tau = freeboard / TRANSIT_RATE;
        if self.surfacing {
            if self.t < 0.0 {
                (TRANSIT_RATE * self.t, TRANSIT_RATE)
            } else {
                let e = (-self.t / tau).exp();
                (freeboard * (1.0 - e), TRANSIT_RATE * e)
            }
        } else if self.t < -tau {
            (freeboard, 0.0)
        } else {
            (-TRANSIT_RATE * self.t, -TRANSIT_RATE)
        }
    }
}

/// What is shown at sea (flags at start, keys later).
#[derive(Debug, Clone, PartialEq)]
pub struct SeaSettings {
    /// Draw the ocean (and ride its waves).
    pub ocean: bool,
    /// Wind speed `U₁₀` (m/s); also drives the smoke drift.
    pub wind: f64,
    /// Compass heading the wind blows towards (degrees).
    pub wind_heading: f64,
    /// Wave field seed.
    pub seed: u64,
    /// The ship moves at `speed_kn` and leaves a wake.
    pub under_way: bool,
    /// Ship speed (knots).
    pub speed_kn: f64,
    /// Funnel smoke.
    pub smoke: bool,
    /// A fire on deck.
    pub fire: bool,
}

impl SeaSettings {
    /// True if anything at sea is shown.
    pub fn any(&self) -> bool {
        self.ocean || self.under_way || self.smoke || self.fire
    }

    /// The sea state for the wave field.
    pub fn sea_state(&self) -> SeaState {
        SeaState::wind(
            self.wind.clamp(0.0, MAX_WIND),
            heading_xz(self.wind_heading.to_radians()),
        )
    }

    /// Ship speed through the water (m/s); zero when stopped.
    pub fn speed(&self) -> f64 {
        if self.under_way {
            self.speed_kn.max(0.0) * KNOT
        } else {
            0.0
        }
    }

    /// World position of the render frame's origin at `time` (the ship heads north from
    /// the world origin).
    pub fn origin(&self, time: f64) -> DVec3 {
        DVec3::new(0.0, 0.0, -self.speed() * time)
    }

    /// The wind relative to the ship (m/s, render frame).
    pub fn wind_vector(&self) -> Vec3 {
        self.relative_wind()
    }

    fn relative_wind(&self) -> Vec3 {
        let w = heading_xz(self.wind_heading.to_radians()) * self.wind.max(0.0);
        let ship = DVec2::new(0.0, -self.speed());
        let rel = w - ship;
        Vec3::new(rel.x as f32, 0.0, rel.y as f32)
    }

    /// Status text, e.g. "sea 15 m/s | 10 kn wake | smoke | fire".
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if self.ocean {
            parts.push(format!("sea {:.0} m/s", self.wind));
        } else if self.any() {
            parts.push(format!("no sea, wind {:.0} m/s", self.wind));
        }
        if self.under_way {
            parts.push(format!("{:.0} kn wake", self.speed_kn));
        }
        if self.smoke {
            parts.push("smoke".into());
        }
        if self.fire {
            parts.push("fire".into());
        }
        parts.join(" | ")
    }
}

/// A torpedo hit: when on the clock, which side (+1 = starboard, +X), and its seed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub time: f64,
    pub side: f32,
    pub seed: u32,
}

impl Hit {
    /// True once both its effects are over.
    pub fn over(&self, now: f64) -> bool {
        now - self.time > f64::from(PointEffectKind::Explosion.duration())
    }
}

/// Cosmetic hull motion on the waves: heave, pitch and roll about the waterplane centre.
pub fn ship_motion(hull: &HullInfo, grids: &SeaGrids, origin: DVec3) -> Mat4 {
    const ALONG: usize = 9;
    const ACROSS: usize = 3;
    let mut samples = [(0.0f64, 0.0f64, 0.0f64); ALONG * ACROSS];
    for (i, s) in samples.iter_mut().enumerate() {
        let u = (i % ALONG) as f64 / (ALONG - 1) as f64 - 0.5;
        let v = (i / ALONG) as f64 / (ACROSS - 1) as f64 - 0.5;
        let x = f64::from(hull.centre.x) + 0.8 * v * f64::from(hull.beam);
        let z = f64::from(hull.centre.z) + 0.8 * u * f64::from(hull.length);
        let h = grids.height(DVec2::new(origin.x + x, origin.z + z));
        *s = (
            x - f64::from(hull.centre.x),
            z - f64::from(hull.centre.z),
            h,
        );
    }
    let n = samples.len() as f64;
    let heave = samples.iter().map(|s| s.2).sum::<f64>() / n;
    let slope = |pick: fn(&(f64, f64, f64)) -> f64| {
        let (sxy, sxx) = samples.iter().fold((0.0, 0.0), |(a, b), s| {
            let d = pick(s);
            (a + d * (s.2 - heave), b + d * d)
        });
        if sxx > 0.0 { sxy / sxx } else { 0.0 }
    };
    let dh_dx = slope(|s| s.0);
    let dh_dz = slope(|s| s.1);
    // Positive x-rotation raises the bow (−Z); positive z-rotation raises starboard (+X).
    let pitch = (-dh_dz).atan() as f32;
    let roll = (0.5 * dh_dx).atan() as f32;
    let c = hull.centre;
    Mat4::from_translation(c + Vec3::Y * heave as f32)
        * Mat4::from_rotation_x(pitch)
        * Mat4::from_rotation_z(roll)
        * Mat4::from_translation(-c)
}

/// Effects input for one frame (owned; borrow it with [`SeaEffects::frame`]).
#[derive(Debug, Default)]
pub struct SeaEffects {
    time: f64,
    wind: Vec3,
    wakes: Vec<Wake<'static>>,
    points: Vec<PointEffect>,
    smoke: Vec<SmokeEmitter>,
}

impl SeaEffects {
    /// Builds the effects at `time` for the ship posed by `motion` (model → render frame).
    /// `top` is the model's highest point (smoke without a funnel rises from there);
    /// `grids` put hit splashes on the wave surface.
    pub fn build(
        settings: &SeaSettings,
        hull: &HullInfo,
        top: f32,
        motion: Mat4,
        hits: &[Hit],
        time: f64,
        grids: Option<&SeaGrids>,
    ) -> Self {
        let speed = settings.speed();
        let mut fx = Self {
            time,
            wind: settings.relative_wind(),
            ..Self::default()
        };
        if settings.under_way && speed > 0.0 {
            fx.wakes.push(Wake {
                position: hull.centre,
                heading: 0.0,
                speed: speed as f32,
                beam: hull.beam,
                length: hull.length,
                kind: WakeKind::Hull,
                hull_strip: None,
                bow_spray: None,
                run: 0.0,
                trail: &[],
            });
        }
        if settings.smoke {
            let size = (0.12 * hull.beam).clamp(1.5, 5.0);
            let density = (0.35 + settings.speed_kn.max(0.0) / 20.0).min(1.0) as f32;
            let density = if settings.under_way { density } else { 0.35 };
            for (i, p) in hull.smoke_sources(top).into_iter().enumerate() {
                fx.smoke.push(SmokeEmitter {
                    position: motion.transform_point3(p),
                    velocity: Vec3::ZERO,
                    size,
                    density,
                    kind: SmokeKind::Funnel,
                    seed: 5 + i as u32,
                    out_for: 0.0,
                });
            }
        }
        if settings.fire {
            fx.smoke.push(SmokeEmitter {
                position: motion.transform_point3(hull.fire),
                velocity: Vec3::ZERO,
                size: (0.45 * hull.beam).clamp(3.0, 12.0),
                density: 1.0,
                kind: SmokeKind::Fire,
                seed: 41,
                out_for: 0.0,
            });
        }
        for hit in hits {
            let age = time - hit.time;
            if !(0.0..=f64::from(PointEffectKind::Explosion.duration())).contains(&age) {
                continue;
            }
            // Fixed in the world: aft of where it struck by the distance sailed since.
            let at = hull.centre
                + Vec3::new(
                    hit.side * (0.5 * hull.beam + 1.0),
                    0.0,
                    0.15 * hull.length + (speed * age) as f32,
                );
            let origin = settings.origin(time);
            let sea = grids.map_or(0.0, |g| {
                g.height(DVec2::new(
                    origin.x + f64::from(at.x),
                    origin.z + f64::from(at.z),
                )) as f32
            });
            let water = Vec3::new(at.x, sea, at.z);
            fx.points.push(PointEffect {
                kind: PointEffectKind::WaterColumn,
                position: water,
                age: age as f32,
                strength: 1.0,
                seed: hit.seed,
            });
            fx.points.push(PointEffect {
                kind: PointEffectKind::Explosion,
                position: water + Vec3::Y * BLAST_HEIGHT,
                age: age as f32,
                strength: 0.6,
                seed: hit.seed.wrapping_add(1),
            });
        }
        fx
    }

    /// True if there is nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.wakes.is_empty() && self.points.is_empty() && self.smoke.is_empty()
    }

    /// The renderer input.
    pub fn frame(&self) -> EffectsFrame<'_> {
        EffectsFrame {
            time: self.time,
            wind: self.wind,
            wakes: &self.wakes,
            points: &self.points,
            smoke: &self.smoke,
        }
    }
}

/// The sea state of the viewer: settings, clock, hits and what was given to the renderer.
/// The wave grids come from outside (a worker in the window, synchronous for stills).
#[derive(Debug)]
pub struct SeaView {
    pub settings: SeaSettings,
    pub hull: HullInfo,
    /// Instance hidden while the sea is shown (the demo's ground).
    pub ground: Option<usize>,
    pub hits: Vec<Hit>,
    /// Seconds on the sea and effects clock.
    pub clock: f64,
    /// The clock stands still (window, `T`).
    pub paused: bool,
    upload: SeaUpload,
    ocean_set: bool,
    effects_set: bool,
    instances: Vec<DrawInstance>,
    /// A sinking ship (`--sink`).
    pub sink: Option<Sinking>,
    /// A gun action (`--gunfire`).
    pub gunfire: Option<crate::gunfire::Gunfire>,
    /// A depth charge (`--charge`).
    pub charge: Option<ChargeDemo>,
    /// The weapons' effects of the data, handed to the renderer at the first prepare.
    pub data_effects: Option<std::sync::Arc<opensh_fxdata::data_effects::DataEffectSet>>,
    data_effects_applied: bool,
    /// Propeller wash (`--screws`).
    pub screws: Option<crate::screws::ScrewsDemo>,
    /// The renderer holds screws ([`Renderer::set_screws`]).
    screws_set: bool,
    /// The renderer holds ships ([`Renderer::set_ships`]).
    ships_set: bool,
    /// The sink's data sprites were handed to the renderer.
    pub sprites_applied: bool,
    /// The data's wake foam frames, handed to the renderer at the first prepare.
    pub wake_foam: Option<opensh_app::foam::WakeFoam>,
    /// The data's wake strip of the model (`None`: the renderer's size rule).
    pub wake_strip: Option<opensh_render::HullStrip>,
    /// The data's bow spray generators of the model (`None`: the renderer's defaults).
    pub bow_spray: Option<opensh_fxdata::ship_spray::BowSpray>,
    /// All the model's spray generators (bow, stern, exhaust), handed to the renderer at
    /// the first prepare.
    pub hull_spray: Option<(
        opensh_fxdata::ship_spray::HullSprayBook,
        opensh_render::HullSprayId,
    )>,
    hull_spray_applied: bool,
    /// Surfacing or diving (`--surfacing`, `--diving`).
    pub transit: Option<Transit>,
    /// The sea deforms round the hull (`--no-hull-water` clears it).
    pub hull_water: bool,
    /// The renderer holds hulls in the water ([`Renderer::set_hull_water`]).
    hull_water_set: bool,
}

/// What [`SeaView::prepare`] did, for timing output.
#[derive(Debug, Default, Clone, Copy)]
pub struct Prepared {
    /// Wall time of `set_ocean` (mips and upload; zero when skipped).
    pub ocean_upload: Duration,
    /// Particles and wakes are drawn.
    pub effects: bool,
}

impl SeaView {
    pub fn new(settings: SeaSettings, hull: HullInfo, ground: Option<usize>, clock: f64) -> Self {
        Self {
            settings,
            hull,
            ground,
            hits: Vec::new(),
            clock,
            paused: false,
            upload: SeaUpload::default(),
            ocean_set: false,
            effects_set: false,
            instances: Vec::new(),
            sink: None,
            gunfire: None,
            charge: None,
            data_effects: None,
            data_effects_applied: false,
            screws: None,
            screws_set: false,
            ships_set: false,
            sprites_applied: false,
            wake_foam: None,
            wake_strip: None,
            bow_spray: None,
            hull_spray: None,
            hull_spray_applied: false,
            transit: None,
            hull_water: true,
            hull_water_set: false,
        }
    }

    /// True while anything is shown, so the window keeps drawing (unless paused).
    pub fn animating(&self) -> bool {
        self.active() && !self.paused
    }

    /// True if anything at sea is shown.
    pub fn active(&self) -> bool {
        self.settings.any()
            || !self.hits.is_empty()
            || self.sink.is_some()
            || self.gunfire.is_some()
            || self.charge.is_some()
            || self.screws.is_some()
    }

    /// True if [`SeaView::prepare`] must run (something is shown, or the renderer still
    /// holds the sea or effects of an earlier frame); frames then use
    /// [`SeaView::instances`].
    pub fn needs_prepare(&self) -> bool {
        self.active()
            || self.ocean_set
            || self.effects_set
            || self.ships_set
            || self.screws_set
            || self.hull_water_set
    }

    /// Adds a torpedo hit now on `side` (+1 = starboard).
    pub fn hit(&mut self, side: f32) {
        let seed = 17 + 2 * self.hits.len() as u32 + (self.clock as u32).wrapping_mul(31);
        self.hits.push(Hit {
            time: self.clock,
            side: if side < 0.0 { -1.0 } else { 1.0 },
            seed,
        });
    }

    /// Sets the renderer's ocean and effects for the current clock and poses `scene`
    /// (the model's instances) on the waves into [`SeaView::instances`]. `grids` are the
    /// newest wave grids when the sea is on; `top` is the model's highest point.
    pub fn prepare(
        &mut self,
        renderer: &mut Renderer,
        scene: &[DrawInstance],
        top: f32,
        grids: Option<&SeaGrids>,
    ) -> Result<Prepared> {
        let mut done = Prepared::default();
        if let Some(foam) = self.wake_foam.take()
            && let Err(e) = foam.apply(renderer)
        {
            tracing::warn!("wake foam texture: {e}");
        }
        let origin = self.settings.origin(self.clock);
        let grids = grids.filter(|_| self.settings.ocean);
        match grids {
            Some(g) => {
                done.ocean_upload = self.upload.apply(renderer, g, origin)?;
                self.ocean_set = true;
            }
            None if self.ocean_set => {
                renderer.set_ocean(None)?;
                self.upload.reset();
                self.ocean_set = false;
            }
            None => {}
        }
        // The deck's height above the water: a boat-like freeboard of a third of the beam
        // (*our choice* for a model without a deck node), the tower above it.
        let freeboard = (0.3 * self.hull.beam).clamp(0.8, 4.0);
        let (deck, rise_rate) = self.transit.map_or((freeboard, 0.0), |t| t.deck(freeboard));
        let dive = match self.transit {
            Some(_) => Mat4::from_translation(Vec3::Y * (deck - freeboard)),
            None => self.screws.map_or(Mat4::IDENTITY, |s| s.dive()),
        };
        let motion = dive * grids.map_or(Mat4::IDENTITY, |g| ship_motion(&self.hull, g, origin));
        let clock = self.clock;
        self.hits.retain(|h| !h.over(clock));
        let mut fx = SeaEffects::build(
            &self.settings,
            &self.hull,
            top,
            motion,
            &self.hits,
            clock,
            grids,
        );
        self.hull_wake(&mut fx);
        self.apply_data(renderer);
        self.charge_points(&mut fx, grids, origin, clock);
        if let Some(s) = self.screws.filter(|s| s.depth > 0.5) {
            // A submerged boat leaves no bow wave.
            for w in &mut fx.wakes {
                w.kind = WakeKind::Submerged { depth: s.depth };
            }
        }
        if !fx.is_empty() {
            renderer.set_effects(Some(&fx.frame()));
            self.effects_set = true;
            done.effects = true;
        } else if self.effects_set {
            renderer.set_effects(None);
            self.effects_set = false;
        }
        self.hull_water_step(renderer, grids, freeboard, deck, rise_rate, top);
        self.screws_step(renderer, motion, clock, &mut done);
        if let Some(gun) = self.gunfire.as_mut() {
            gun.apply_sprites(renderer);
            let script = gun.script(clock, crate::gunfire::sea_fn(grids, origin));
            renderer.set_combat(Some(&script.frame()));
            gun.set = true;
            done.effects = true;
        }
        let hide = self.ground.filter(|_| self.settings.ocean);
        self.instances.clear();
        if self.sink_step(renderer, scene, grids, origin, clock) {
            return Ok(done);
        }
        self.instances.extend(
            scene
                .iter()
                .enumerate()
                .filter(|(i, _)| Some(*i) != hide)
                .map(|(_, d)| DrawInstance {
                    transform: motion * d.transform,
                    ..*d
                }),
        );
        Ok(done)
    }

    /// The model's instances posed by the last [`SeaView::prepare`].
    pub fn instances(&self) -> &[DrawInstance] {
        &self.instances
    }

    /// The hull's wake takes the data's strip and bow spray.
    fn hull_wake(&self, fx: &mut SeaEffects) {
        for w in fx.wakes.iter_mut().filter(|w| w.kind == WakeKind::Hull) {
            w.hull_strip = self.wake_strip;
            w.bow_spray = self.bow_spray.map(|b| {
                let mut r = b.to_render(b.forward_of(self.hull.centre));
                if let Some((_, id)) = &self.hull_spray {
                    r.spray = Some(*id);
                    r.model_ahead = self.hull.centre.z;
                    // A boat's exhaust while it runs on the surface.
                    r.exhaust = if self.screws.is_some() || self.transit.is_some() {
                        0.0
                    } else {
                        1.0
                    };
                }
                r
            });
        }
    }

    /// Hands the data's spray book and effect set to the renderer once.
    fn apply_data(&mut self, renderer: &mut Renderer) {
        if let Some((book, _)) = self
            .hull_spray
            .as_ref()
            .filter(|_| !self.hull_spray_applied)
        {
            book.apply(renderer);
            self.hull_spray_applied = true;
        }
        if let Some(set) = self
            .data_effects
            .as_ref()
            .filter(|_| !self.data_effects_applied)
        {
            set.apply(renderer);
            self.data_effects_applied = true;
        }
    }

    /// The depth charge's bursts at the current clock.
    fn charge_points(
        &self,
        fx: &mut SeaEffects,
        grids: Option<&SeaGrids>,
        origin: DVec3,
        clock: f64,
    ) {
        if let Some(c) = self.charge {
            let charges = self.data_effects.as_ref().map(|s| s.roles.charges);
            let at = Vec3::new(
                self.hull.centre.x + c.side * (0.5 * self.hull.beam + CHARGE_OFF_SIDE),
                0.0,
                self.hull.centre.z,
            );
            let sea = grids.map_or(0.0, |g| {
                g.height(DVec2::new(
                    origin.x + f64::from(at.x),
                    origin.z + f64::from(at.z),
                )) as f32
            });
            for (k, b) in
                opensh_fxdata::charge_bursts::depth_charge_bursts(c.depth, charges.as_ref())
                    .into_iter()
                    .enumerate()
            {
                let age = clock - b.delay;
                if age < 0.0 {
                    continue;
                }
                let y = if b.on_surface { sea } else { -(c.depth as f32) };
                fx.points.push(PointEffect {
                    kind: b.kind,
                    position: Vec3::new(at.x, y, at.z),
                    age: age as f32,
                    strength: b.strength,
                    seed: 91 + k as u32,
                });
            }
        }
    }

    /// The sea deforms round the hull: with the sea, under way or surfacing/diving.
    fn hull_water_step(
        &mut self,
        renderer: &mut Renderer,
        grids: Option<&SeaGrids>,
        freeboard: f32,
        deck: f32,
        rise_rate: f32,
        top: f32,
    ) {
        if self.hull_water && grids.is_some() && (self.settings.under_way || self.transit.is_some())
        {
            let deck = match self.screws.filter(|_| self.transit.is_none()) {
                Some(s) => freeboard - s.depth,
                None => deck,
            };
            let hull = opensh_render::HullWater {
                position: self.hull.centre,
                heading: 0.0,
                speed: self.settings.speed() as f32,
                length: self.hull.length,
                beam: self.hull.beam,
                deck,
                rise_rate,
                crossing_age: self.transit.map_or(f32::INFINITY, |t| {
                    if t.t >= 0.0 { t.t } else { f32::INFINITY }
                }),
                tower: 0.0,
                tower_height: (top - freeboard).clamp(0.0, 12.0),
                seed: 3,
                wash: 0.0,
                pitch: 0.0,
                roll: 0.0,
                cut: None,
            };
            renderer.set_hull_water(Some(&opensh_render::HullWaterFrame { hulls: &[hull] }));
            self.hull_water_set = true;
        } else if self.hull_water_set {
            renderer.set_hull_water(None);
            self.hull_water_set = false;
        }
    }

    /// The demo's screws; sets `done.effects` when shown.
    fn screws_step(
        &mut self,
        renderer: &mut Renderer,
        motion: Mat4,
        clock: f64,
        done: &mut Prepared,
    ) {
        if let Some(demo) = self.screws {
            let screws = demo.visuals(&self.hull, motion, self.settings.speed());
            renderer.set_screws(Some(&opensh_render::ScrewsFrame {
                time: clock,
                screws: &screws,
            }));
            self.screws_set = true;
            done.effects = true;
        } else if self.screws_set {
            renderer.set_screws(None);
            self.screws_set = false;
        }
    }

    /// The sinking ship, when shown: poses `scene` into the instances and returns true.
    fn sink_step(
        &mut self,
        renderer: &mut Renderer,
        scene: &[DrawInstance],
        grids: Option<&SeaGrids>,
        origin: DVec3,
        clock: f64,
    ) -> bool {
        if let Some(sink) = &self.sink {
            if !self.sprites_applied {
                sink.parts.apply_sprites(renderer);
                self.sprites_applied = true;
            }
            let t = (clock - sink.at) as f32;
            let fires = if sink.fire {
                demo_fires(&sink.parts.hull, sink.fire_anchor, t)
            } else {
                Vec::new()
            };
            let ship = sink.parts.visual(sink.mode, t, sink.oil, &fires);
            let wind = self.settings.relative_wind();
            renderer.set_ships(Some(&opensh_render::ShipsFrame {
                time: clock,
                wind,
                ships: &[ship],
            }));
            self.ships_set = true;
            let debris = ship.debris(&opensh_render::sinking::DebrisSetup::new(
                sink.parts.debris_kinds,
                DEBRIS_PIECES,
                wind,
                clock,
                0.0,
            ));
            let height = |x: f32, z: f32| {
                grids.map_or(0.0, |g| {
                    g.height(DVec2::new(origin.x + f64::from(x), origin.z + f64::from(z))) as f32
                })
            };
            sink.parts
                .pose(&ship, scene, &debris, height, &mut self.instances);
            return true;
        } else if self.ships_set {
            renderer.set_ships(None);
            self.ships_set = false;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_ocean::{OceanParams, WaveField};
    use std::time::Duration;

    fn settings() -> SeaSettings {
        SeaSettings {
            ocean: true,
            wind: 10.0,
            wind_heading: 90.0,
            seed: 1,
            under_way: true,
            speed_kn: 10.0,
            smoke: true,
            fire: true,
        }
    }

    fn hull() -> HullInfo {
        HullInfo {
            centre: Vec3::new(0.0, 0.0, -1.0),
            length: 100.0,
            beam: 14.0,
            funnels: vec![Vec3::new(0.0, 20.0, 5.0)],
            fire: Vec3::new(0.0, 8.0, -26.0),
        }
    }

    fn grids(wind: f64) -> SeaGrids {
        let mut params = OceanParams::new(SeaState::wind(wind, DVec2::X));
        for c in &mut params.cascades {
            c.resolution = 32;
        }
        let field = WaveField::new(params, 3).unwrap();
        SeaGrids::new(
            10.0,
            field.params().sea,
            field.evaluate(10.0, 1),
            Duration::ZERO,
        )
    }

    #[test]
    fn origin_and_relative_wind() {
        let s = settings();
        let v = 10.0 * KNOT;
        assert!((s.origin(2.0).z + 2.0 * v).abs() < 1e-9);
        // Wind towards east, ship north: relative wind east and south (+Z).
        let w = s.relative_wind();
        assert!((w.x - 10.0).abs() < 1e-4 && (f64::from(w.z) - v).abs() < 1e-4);
        let stopped = SeaSettings {
            under_way: false,
            ..s
        };
        assert_eq!(stopped.origin(100.0), DVec3::ZERO);
        assert_eq!(stopped.describe(), "sea 10 m/s | smoke | fire");
    }

    #[test]
    fn calm_sea_leaves_the_hull_level() {
        let m = ship_motion(&hull(), &grids(0.0), DVec3::ZERO);
        assert!(m.abs_diff_eq(Mat4::IDENTITY, 1e-5), "{m}");
    }

    #[test]
    fn rough_sea_moves_the_hull_a_little() {
        let g = grids(15.0);
        let m = ship_motion(&hull(), &g, DVec3::new(123.0, 0.0, -456.0));
        let up = m.transform_vector3(Vec3::Y);
        let heave = m.transform_point3(hull().centre).y;
        assert!(up.y > 0.9, "tilt {up}");
        assert!(heave.abs() < 5.0 && heave != 0.0, "heave {heave}");
    }

    #[test]
    fn effects_follow_the_settings() {
        let s = settings();
        let hits = [
            Hit {
                time: 2.0,
                side: 1.0,
                seed: 9,
            },
            Hit {
                time: 100.0,
                side: -1.0,
                seed: 3,
            },
        ];
        let fx = SeaEffects::build(&s, &hull(), 22.0, Mat4::IDENTITY, &hits, 10.0, None);
        assert_eq!(fx.wakes.len(), 1);
        assert_eq!(fx.smoke.len(), 2);
        assert_eq!(fx.smoke[0].position, Vec3::new(0.0, 20.0, 5.0));
        // Only the hit that already happened; it has drifted aft by 8 s of sailing.
        assert_eq!(fx.points.len(), 2);
        let expected_z = -1.0 + 15.0 + (8.0 * 10.0 * KNOT) as f32;
        assert!((fx.points[0].position.z - expected_z).abs() < 1e-3);
        assert!(fx.points[0].position.x > 7.0);
        assert!(!fx.is_empty());
        let none = SeaEffects::build(
            &SeaSettings {
                under_way: false,
                smoke: false,
                fire: false,
                ..s
            },
            &hull(),
            22.0,
            Mat4::IDENTITY,
            &[],
            10.0,
            None,
        );
        assert!(none.is_empty());
        assert!(hits[0].over(50.0) && !hits[0].over(20.0));
    }
}
