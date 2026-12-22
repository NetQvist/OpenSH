//! Visual effects input (`documentation/rendering/effects/README.md`, "Effects"): ship wakes and torpedo tracks on the sea, explosions and water columns, fire
//! and smoke.
//!
//! Engine-neutral: the caller (the game) describes what is happening this frame in plain
//! values in the render frame (local metres, +Y up), and the renderer draws
//! it. Nothing here accumulates state between frames: every particle is a seeded function
//! of its age and of [`EffectsFrame::time`], so a frame renders the same whatever came
//! before it (headless screenshots are byte-identical, and a frame can be re-rendered).
//!
//! - Wakes are drawn by the ocean pass (`shaders/ocean.wgsl`): an analytic Kelvin wave
//!   pattern behind each hull (normal perturbation), bow-wave and side-wash foam, and a
//!   turbulent foam trail along the recent track that widens and fades with age. Without
//!   an ocean ([`crate::Renderer::set_ocean`]) wakes are not drawn.
//! - Explosions, water columns, smoke and flames are camera-facing billboards drawn after
//!   the forward pass (soft against the depth buffer, lit by sun and sky, emissive in HDR).

pub(crate) mod data_effect;
pub use data_effect::{
    Chosen, DataBitmap, DataEffect, DataEffectId, DataEmitter, EffectChoice, MAX_CHOICE_HOPS,
    NodeChoice, RootChoices, StrengthScaling, strength_scale,
};
pub(crate) mod hull_bubbles;
pub use hull_bubbles::HullBubble;
pub(crate) mod hull_spray;
pub use hull_spray::{HULL_SPRITES, HullEmitter, HullPart, HullSpray, HullSprayId, SprayScales};
pub(crate) mod hull_streams;
pub use hull_streams::HullStream;
pub(crate) mod particles;
pub use particles::{LENS_DROPS_PER_S, LensSprayReach};
pub(crate) mod spray;
pub(crate) mod sprites;
pub(crate) mod surface_mark;
pub(crate) mod wake;

pub use wake::WakeFoamLayers;

use glam::{Vec2, Vec3};

use crate::refill;

pub use sprites::SpriteAlpha;
pub use surface_mark::SurfaceMark;

/// A particle sprite that can come from the data ([`crate::Renderer::set_effect_sprite`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EffectSprite {
    /// Smoke, mist and steam puffs.
    Smoke,
    /// Spray of water columns, splashes and bursting air.
    Spray,
    /// Flame tongues (fires, burning oil).
    Flame,
    /// Air bubbles under water.
    Bubbles,
    /// Hot glow of muzzle flashes, tracers and sparks ("Gunfire and air combat").
    Glow,
    /// Bitmap `i` (0 … 2) of the data's propeller wash ([`crate::PropWash`]).
    Wash(u8),
}

impl EffectSprite {
    pub(crate) fn layer(self) -> u32 {
        match self {
            Self::Smoke => sprites::SpriteLayer::Puff.slot(),
            Self::Spray => sprites::SpriteLayer::Spray.slot(),
            Self::Flame => sprites::SpriteLayer::Flame.slot(),
            Self::Bubbles => sprites::SpriteLayer::Bubble.slot(),
            Self::Glow => sprites::SpriteLayer::Glow.slot(),
            Self::Wash(i) => sprites::SpriteLayer::wash(usize::from(i)).slot(),
        }
    }
}

/// Everything the effects show in one frame ([`crate::Renderer::set_effects`]).
#[derive(Debug, Clone, Copy, Default)]
pub struct EffectsFrame<'a> {
    /// Seconds on any fixed clock (simulation time); drives smoke emission and flicker. The
    /// same time and inputs give the same picture.
    pub time: f64,
    /// Wind at about 10 m above the sea (m/s, render frame; only x and z are used): smoke
    /// drifts with it.
    pub wind: Vec3,
    /// Hulls and torpedoes moving through the water.
    pub wakes: &'a [Wake<'a>],
    /// Short-lived events: explosions, water columns, splashes.
    pub points: &'a [PointEffect],
    /// Continuous smoke sources: funnels and fires.
    pub smoke: &'a [SmokeEmitter],
}

/// A hull or torpedo moving through the water.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wake<'a> {
    /// Hull centre at the waterline (render frame, metres); y is ignored for surface hulls.
    pub position: Vec3,
    /// Compass heading in radians: 0 = towards −Z, π/2 = towards +X (as
    /// [`crate::sky::sun_direction`]'s azimuth).
    pub heading: f32,
    /// Speed through the water (m/s).
    pub speed: f32,
    /// Hull beam (m); for a torpedo its diameter.
    pub beam: f32,
    /// Hull length (m).
    pub length: f32,
    /// What makes the wake.
    pub kind: WakeKind,
    /// A surface hull's wake strip from its data (`None`: the size rule;
    /// `documentation/rendering/effects/wakes.md`, "Wakes"); ignored for other kinds.
    pub hull_strip: Option<HullStrip>,
    /// A surface hull's bow spray from its class's generators (`None`: the defaults;
    /// `documentation/rendering/effects/wake-wash-and-cost.md`, "Hull wash"); ignored for other kinds.
    pub bow_spray: Option<BowSpray>,
    /// Metres the hull centre has run ahead through the water, from any start (0 where it
    /// is not tracked): the foam's coordinate along the track, so its pattern stays with
    /// the water as the hull runs on and does not move when the hull turns or changes
    /// speed (`documentation/rendering/effects/wakes.md`, "Hull foam").
    pub run: f64,
    /// Recent track, newest first: hull-centre positions with their age. Empty = a straight
    /// track along the current heading at the current speed. Points older than the wake's
    /// lifetime are ignored; at most [`MAX_TRAIL_POINTS`] are used.
    pub trail: &'a [TrailPoint],
}

/// One point of a wake's recent track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrailPoint {
    /// Hull-centre position (render frame x, z).
    pub position: Vec2,
    /// Seconds since the hull was there (> 0).
    pub age: f32,
    /// The hull's compass heading there (rad): with the position it places the stern as
    /// the rigid hull had it, so a laid trail point stays where it was laid whatever the
    /// samples round it, and a hull drifting sideways in a turn has its stern where it
    /// was, not on the line between two samples.
    pub heading: f32,
}

/// Kind of wake.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WakeKind {
    /// A surface hull: Kelvin waves, bow wave, side wash and a foam trail with a white
    /// propeller wash at the stern.
    Hull,
    /// A submerged hull at `depth` metres (keel below the surface): no bow wave; Kelvin
    /// waves weaken as `e^(−k·depth)`, the pale turbulent band with depth.
    Submerged {
        /// Depth of the hull below the surface (m).
        depth: f32,
    },
    /// A bubble track (a torpedo): a narrow white line that appears a few seconds behind
    /// the source (the bubbles rise first) and widens with age. `visibility` 1 = a
    /// strong track; the data gives every torpedo the same faint bubble emitter. A steam
    /// torpedo also leaves a thin white `strip` on the surface from its tail (its model's
    /// wake strip in the data; `notes/content/units/weapon-models.md`).
    Bubbles {
        /// Strength of the track (0 … 1).
        visibility: f32,
        /// The surface strip, if the torpedo leaves one.
        strip: Option<WakeStrip>,
    },
}

/// A torpedo's white surface strip (the data's wake strip of its model): a line of
/// `half_width` metres each side from its tail, gone after `time` seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WakeStrip {
    /// Half width (m).
    pub half_width: f32,
    /// Seconds the strip lasts.
    pub time: f32,
    /// Speeds (m/s) of no and of full opacity (`GlobalTransparency`), if the data has them.
    pub opacity: Option<[f32; 2]>,
}

/// A surface hull's wake strip from its class's data (`ShipWake` of the unit's `.val`,
/// `notes/formats/val.md`): what sizes and times its foam band and trail
/// (`documentation/rendering/effects/wakes.md`, "Wakes"). The data's lengths and speeds
/// are in units of 10 m and 10 m/s (`opensh_fxdata::wake_strip::DATA_UNIT`); these are
/// metres and metres a second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullStrip {
    /// Seconds the white strip lasts (`TotalWakeTime`).
    pub time: f32,
    /// Half width at the strip's start (m; `StartParameters.RightVertex.StartPosition[0]`).
    pub half_width: f32,
    /// Speeds (m/s) of no and of full opacity (`GlobalTransparency.MinOpacitySpeed`,
    /// `FullOpacitySpeed`), if the data has them.
    pub opacity: Option<[f32; 2]>,
    /// How its foam layers play (`DisplayLayerN`, the `Speed[]` scroll table).
    pub foam: StripFoam,
}

/// How a wake strip's foam layers play (`notes/formats/val.md`, `ShipWake`): which of the
/// four are drawn and how fast their texture scroll runs at the ship's speed
/// (`documentation/rendering/effects/wake-foam-trail.md`, "Soft foam").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripFoam {
    /// The layers drawn (`DisplayLayer1..4`).
    pub shown: [bool; 4],
    /// Rows of the scroll table, rising in speed: the ship's speed (m/s, `ShipSpeed` × 10)
    /// and the scroll's share of the table's fastest there (the layers' `TextureSpeed`
    /// magnitudes summed); the first [`rows`](Self::rows) are used.
    pub scroll: [[f32; 2]; StripFoam::MAX_ROWS],
    /// Rows in use (0: the full scroll at any speed).
    pub rows: usize,
}

impl Default for StripFoam {
    /// Every layer drawn, the full scroll at any speed.
    fn default() -> Self {
        Self {
            shown: [true; 4],
            scroll: [[0.0; 2]; Self::MAX_ROWS],
            rows: 0,
        }
    }
}

impl StripFoam {
    /// Most scroll rows kept (the data's tables have three).
    pub const MAX_ROWS: usize = 4;

    /// The scroll's share (0 … 1) at `speed` (m/s): linear between the rows, the end rows'
    /// share beyond them; 1 without rows.
    pub fn scroll_share(&self, speed: f32) -> f32 {
        let rows = &self.scroll[..self.rows.min(Self::MAX_ROWS)];
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
            return 1.0;
        };
        let share = if speed <= first[0] {
            first[1]
        } else if speed >= last[0] {
            last[1]
        } else {
            rows.windows(2)
                .find(|w| speed <= w[1][0])
                .map_or(last[1], |w| {
                    let span = (w[1][0] - w[0][0]).max(1e-6);
                    w[0][1] + (w[1][1] - w[0][1]) * (speed - w[0][0]) / span
                })
        };
        if share.is_finite() {
            share.clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    /// The drawn layers as a bit mask (bit `n` for layer `n + 1`; the shader's weights).
    pub(crate) fn mask(&self) -> u32 {
        self.shown
            .iter()
            .enumerate()
            .fold(0, |m, (i, s)| m | (u32::from(*s) << i))
    }
}

/// A surface hull's bow spray from its class's data: the spray generators at its stem (the
/// foremost `FastParticleGenerator`s of the unit's `.val`; `notes/formats/val.md`, "Spray
/// generators"), for the bursts as the bow slams into a crest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BowSpray {
    /// How far (m) the stem's generators lie ahead of the wake's position (the hull's
    /// centre); at most half the hull's length is taken.
    pub forward: f32,
    /// Seconds a particle lives at most (their `Life`).
    pub life: f32,
    /// Particles a second they throw together (their `Creation.Rate`).
    pub rate: f32,
    /// Speeds (m/s) from which they throw and where they are full
    /// (`FastGenSpeedControl.Min`, `Max`); `None`: the renderer's own ramp.
    pub speeds: Option<[f32; 2]>,
    /// Scales of opacity, life and size at the low speed, growing to 1 at the full one
    /// (`FastGenSpeedControl.MinParameters`).
    pub low: [f32; 3],
    /// The class's spray generators (bow, stern, exhaust) registered with
    /// [`crate::Renderer::set_hull_sprays`] (`None`: only the bursts above;
    /// `documentation/rendering/effects/particles.md`, "Hull spray").
    pub spray: Option<HullSprayId>,
    /// How far (m) the model's origin lies ahead of the wake's position (the generators'
    /// places are in the model frame).
    pub model_ahead: f32,
    /// How hard the boat's diesels run, 0 … 1 (0: stopped or on the motors): its exhaust
    /// generators draw while above 0.
    pub exhaust: f32,
    /// Where the hull is now: the height (m) of the model's origin and its rise per metre
    /// ahead (the trim), so a generator's height window sees a bow that has gone under in
    /// a dive. `None`: the hull lies at its waterline.
    pub attitude: Option<[f32; 2]>,
}

/// A short-lived event at a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointEffect {
    /// What happens.
    pub kind: PointEffectKind,
    /// Where (render frame, metres); water effects start at the surface below it.
    pub position: Vec3,
    /// Seconds since it started (the effect ends by itself; see
    /// [`PointEffectKind::duration`]).
    pub age: f32,
    /// Size: 1 = a torpedo warhead (about 300 kg of explosive); the scale grows with the
    /// cube root.
    pub strength: f32,
    /// Picks the random variation; keep it fixed for the effect's life.
    pub seed: u32,
}

/// Kind of [`PointEffect`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointEffectKind {
    /// A tall column of spray (torpedo hit beside a hull, depth charge, mine): white
    /// spray thrown up about 45 m × strength^(1/3), falling back as mist, a base surge.
    WaterColumn,
    /// A small splash (a shell or bomb missing): about 18 m × strength^(1/3).
    ShellSplash,
    /// A fireball with a flash, then a rising cloud of black smoke.
    Explosion,
    /// A charge going off under water at `position` (which is not moved to the surface): a
    /// brief, muffled flash, a gas bubble swelling and pulsing (about 4.5 m ×
    /// strength^(1/3)), then a cloud of bubbles rising to the sea; a shallow one lights a
    /// patch of the sea above it for an instant (fading with its depth). No fire, nothing
    /// above the water: the surface's answer is a [`Self::Dome`] and a
    /// [`Self::WaterColumn`] the caller starts later.
    UnderwaterBlast,
    /// The white dome of water thrown up over a blast under water: a mound about 10 m ×
    /// strength^(1/3) high and 1.5 × as wide that rises in half a second and slumps, then
    /// a patch of white water spreading and fading on the sea.
    Dome,
    /// A blinding flash (a ship's magazine or boilers going up after a break): no
    /// particles of its own; while it lasts it overexposes the view as far as it fills it
    /// (an optic trained on it turns white, a wide view hardly changes;
    /// `particles::flash_overexposure`).
    Flash,
    /// An effect of the data's particle library ([`crate::Renderer::set_data_effects`]):
    /// [`PointEffect::strength`] is its size factor (1: the data's size). Nothing when no
    /// such effect is registered.
    Data(DataEffectId),
    /// As [`Self::Data`], its root's choice already made where it started (a ship's zone
    /// effect or a follow-on carried with its unit; [`data_effect::RootChoices`]): drawn
    /// without choosing the root again, so it does not switch as its ship heaves. The
    /// nodes below the root still choose.
    DataChosen(DataEffectId),
    /// The shock ring of a burst at or near the sea surface (a bomb striking, a shallow
    /// charge): a pale ring flat on the sea at `position`, racing out to about
    /// [`crate::combat::RING_REACH`] m × strength^(1/3) and gone after
    /// [`crate::combat::RING_LIFE`] s (`documentation/rendering/gunfire.md`, "Shock ring").
    ShockRing,
}

impl PointEffectKind {
    /// Seconds after which nothing of the effect remains (for strength 1; the caller can
    /// drop the effect afterwards).
    pub fn duration(self) -> f32 {
        match self {
            Self::WaterColumn => 26.0,
            Self::ShellSplash => 12.0,
            Self::Explosion => 40.0,
            Self::UnderwaterBlast => 14.0,
            Self::Dome => 16.0,
            Self::Flash => particles::FLASH_GONE,
            Self::Data(_) | Self::DataChosen(_) => data_effect::MAX_DURATION,
            Self::ShockRing => crate::combat::RING_LIFE,
        }
    }
}

/// A continuous smoke source.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmokeEmitter {
    /// Where the smoke leaves (funnel top or fire centre; render frame, metres).
    pub position: Vec3,
    /// Velocity of the source (m/s, its ship's): the plume trails behind a moving ship.
    pub velocity: Vec3,
    /// Funnel diameter or size of the fire (m).
    pub size: f32,
    /// Thickness 0 … 1 (a funnel at cruise ≈ 0.4, full power ≈ 1).
    pub density: f32,
    /// What burns.
    pub kind: SmokeKind,
    /// Picks the random variation; keep it fixed for the source's life.
    pub seed: u32,
    /// Seconds since the source went out (0 while it burns or smokes): nothing is born
    /// any more, the smoke already in the air rises, drifts and thins out over its life
    /// (a fire's column lingers about a minute after its flames are gone).
    pub out_for: f32,
}

/// Seconds a puff of a fire's black column lives ([`SmokeKind::Fire`]): how long the
/// column lingers after its source went out ([`SmokeEmitter::out_for`]).
pub const FIRE_SMOKE_LIFE: f32 = 60.0;

/// Kind of [`SmokeEmitter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SmokeKind {
    /// Grey funnel smoke drifting with the wind.
    Funnel,
    /// A burning ship: flames at the base and a thick black column.
    Fire,
}

/// How a column of water thrown up by a hit looks ([`crate::Renderer::set_splash_look`]):
/// read from the data's particle library by the caller; [`Default`] holds the values of
/// all three sets' libraries (`documentation/rendering/effects/particles.md`, "Water
/// column").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplashLook {
    /// Seconds the white flash at the foot of a torpedo's column lasts: the life of the
    /// library's splash bitmaps (`$Splash_water`, `BitmapParticles[0].Life`, 0.8 s).
    pub flash_life: f32,
    /// Albedo (linear RGB) of a column's spray: the hue of the library's torpedo explosion
    /// spray (`$torp_great_explosion`, its first colour key, 226, 233, 233 in sRGB) as
    /// bright as fresh foam ([`SplashLook::spray_albedo_of`]).
    pub spray_albedo: Vec3,
}

impl SplashLook {
    /// Brightest channel of the spray's albedo: as bright as fresh foam. *Our fit*: the
    /// observed column read pure white in daylight.
    pub const SPRAY_BRIGHTNESS: f32 = 0.93;

    /// The spray albedo of an sRGB hue: its linear colour scaled so that its brightest
    /// channel is [`Self::SPRAY_BRIGHTNESS`] (black: white).
    pub fn spray_albedo_of(srgb: [u8; 3]) -> Vec3 {
        let linear = Vec3::from_array(srgb.map(opensh_core::color::srgb_u8_to_linear));
        let max = linear.max_element();
        if max > 0.0 {
            linear / max * Self::SPRAY_BRIGHTNESS
        } else {
            Vec3::splat(Self::SPRAY_BRIGHTNESS)
        }
    }

    /// Clamped to usable values (non-finite fields take the default's).
    pub fn sanitized(self) -> Self {
        let d = Self::default();
        Self {
            flash_life: if self.flash_life.is_finite() {
                self.flash_life.clamp(0.05, 10.0)
            } else {
                d.flash_life
            },
            spray_albedo: if self.spray_albedo.is_finite() {
                self.spray_albedo.clamp(Vec3::ZERO, Vec3::ONE)
            } else {
                d.spray_albedo
            },
        }
    }
}

impl Default for SplashLook {
    fn default() -> Self {
        Self {
            flash_life: 0.8,
            spray_albedo: Self::spray_albedo_of([226, 233, 233]),
        }
    }
}

/// Most keys of a [`FunnelSmokeLook`] curve.
pub const FUNNEL_CURVE_KEYS: usize = 8;

/// How funnel smoke looks ([`crate::Renderer::set_funnel_smoke`]): read from the data's
/// funnel smoke generator by the caller; [`Default`] holds the stock generator's values
/// (`documentation/rendering/effects/particles.md`, "Funnel smoke").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FunnelSmokeLook {
    /// Life of a puff (s).
    pub life: f32,
    /// Peak opacity of one puff (0 … 1).
    pub opacity: f32,
    /// Albedo (linear RGB).
    pub albedo: Vec3,
    /// Opacity over the puff's life: (life share 0 … 1, factor) keys in rising order;
    /// only the first `alpha_keys` are used.
    pub alpha: [Vec2; FUNNEL_CURVE_KEYS],
    pub alpha_keys: usize,
    /// Size over the puff's life relative to its size at birth (the funnel's width), keys
    /// as in `alpha`.
    pub size: [Vec2; FUNNEL_CURVE_KEYS],
    pub size_keys: usize,
}

impl Default for FunnelSmokeLook {
    /// The stock funnel smoke generator (`notes/formats/controllers/dat-effects.md`, "Funnel
    /// smoke"): life 12 s × 0.7, opacity 0.24 × 0.5, the first bitmap's curves; the colour
    /// as `opensh_fxdata::funnel_smoke` derives it from the stock texture.
    fn default() -> Self {
        let mut alpha = [Vec2::ZERO; FUNNEL_CURVE_KEYS];
        let a = [(0.0, 0.0), (0.05, 0.7), (0.4, 1.0), (0.8, 0.3), (1.0, 0.0)];
        for (k, (t, v)) in alpha.iter_mut().zip(a) {
            *k = Vec2::new(t, v);
        }
        let mut size = [Vec2::ZERO; FUNNEL_CURVE_KEYS];
        let s = [
            (0.0, 7.0),
            (0.1, 10.0),
            (0.3, 10.0),
            (0.7, 14.0),
            (1.0, 17.0),
        ];
        for (k, (t, v)) in size.iter_mut().zip(s) {
            *k = Vec2::new(t, v / 7.0);
        }
        Self {
            life: 8.4,
            opacity: 0.12,
            albedo: Vec3::new(0.042, 0.022, 0.016),
            alpha,
            alpha_keys: a.len(),
            size,
            size_keys: s.len(),
        }
    }
}

impl FunnelSmokeLook {
    /// Clamped to usable values (non-finite fields take the default's).
    pub fn sanitized(self) -> Self {
        let d = Self::default();
        let ok = |v: f32| v.is_finite();
        let curve = |keys: [Vec2; FUNNEL_CURVE_KEYS], n: usize, dk, dn| {
            if n == 0 || n > FUNNEL_CURVE_KEYS || keys[..n].iter().any(|k| !k.is_finite()) {
                (dk, dn)
            } else {
                (keys, n)
            }
        };
        let (alpha, alpha_keys) = curve(self.alpha, self.alpha_keys, d.alpha, d.alpha_keys);
        let (size, size_keys) = curve(self.size, self.size_keys, d.size, d.size_keys);
        Self {
            life: if ok(self.life) {
                self.life.clamp(1.0, 120.0)
            } else {
                d.life
            },
            opacity: if ok(self.opacity) {
                self.opacity.clamp(0.0, 1.0)
            } else {
                d.opacity
            },
            albedo: if self.albedo.is_finite() {
                self.albedo.clamp(Vec3::ZERO, Vec3::ONE)
            } else {
                d.albedo
            },
            alpha,
            alpha_keys,
            size,
            size_keys,
        }
    }

    /// The opacity factor at life share `t`.
    pub fn alpha_at(&self, t: f32) -> f32 {
        curve_at(&self.alpha[..self.alpha_keys], t)
    }

    /// The size factor at life share `t`.
    pub fn size_at(&self, t: f32) -> f32 {
        curve_at(&self.size[..self.size_keys], t)
    }
}

/// Piecewise linear through `keys` (x rising), held at the ends; 1 without keys.
fn curve_at(keys: &[Vec2], t: f32) -> f32 {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return 1.0;
    };
    if t <= first.x {
        return first.y;
    }
    for w in keys.windows(2) {
        if t <= w[1].x {
            let span = w[1].x - w[0].x;
            let f = if span > 1e-6 {
                (t - w[0].x) / span
            } else {
                1.0
            };
            return w[0].y + (w[1].y - w[0].y) * f;
        }
    }
    last.y
}

/// Effects quality ([`crate::Renderer::set_effects_settings`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectsSettings {
    /// Wakes on the sea (foam, bow waves, tracks).
    pub wakes: bool,
    /// The Kelvin wave pattern of wakes (normal perturbation of the sea).
    pub kelvin_waves: bool,
    /// Billboard particles (explosions, splashes, smoke, flames).
    pub particles: bool,
    /// Particle count multiplier 0.1 … 1 (fewer, so cheaper): thins OpenSH's own effects
    /// and the data's generators the data flags for it (`DataBitmap::full_density` false).
    pub particle_density: f32,
}

impl Default for EffectsSettings {
    fn default() -> Self {
        Self {
            wakes: true,
            kelvin_waves: true,
            particles: true,
            particle_density: 1.0,
        }
    }
}

impl EffectsSettings {
    /// Every effect off (the frame is exactly as without effects).
    pub const OFF: Self = Self {
        wakes: false,
        kelvin_waves: false,
        particles: false,
        particle_density: 1.0,
    };

    /// Clamped to supported values.
    pub fn sanitized(self) -> Self {
        Self {
            particle_density: if self.particle_density.is_finite() {
                self.particle_density.clamp(0.1, 1.0)
            } else {
                1.0
            },
            ..self
        }
    }
}

/// Most trail points used per wake (older ones are dropped).
pub const MAX_TRAIL_POINTS: usize = wake::MAX_TRACK_POINTS - 2;

/// An owned copy of an [`EffectsFrame`], kept until the next `set_effects`.
#[derive(Debug, Clone, Default)]
pub(crate) struct EffectsState {
    pub time: f64,
    pub wind: Vec3,
    pub wakes: Vec<OwnedWake>,
    pub points: Vec<PointEffect>,
    pub smoke: Vec<SmokeEmitter>,
    /// How funnel smoke looks (kept across frames; [`crate::Renderer::set_funnel_smoke`]).
    pub funnel: FunnelSmokeLook,
    /// How water columns look (kept across frames; [`crate::Renderer::set_splash_look`]).
    pub splash: SplashLook,
    /// The data's effects (kept across frames; [`crate::Renderer::set_data_effects`]).
    pub data: std::sync::Arc<data_effect::DataEffects>,
    /// The classes' hull sprays (kept across frames; [`crate::Renderer::set_hull_sprays`]).
    pub hull: std::sync::Arc<hull_spray::HullSprays>,
}

/// A [`Wake`] with its trail copied.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OwnedWake {
    pub position: Vec3,
    pub heading: f32,
    pub speed: f32,
    pub beam: f32,
    pub length: f32,
    pub kind: WakeKind,
    pub hull_strip: Option<HullStrip>,
    pub bow_spray: Option<BowSpray>,
    pub run: f64,
    pub trail: Vec<TrailPoint>,
}

fn finite3(v: Vec3) -> bool {
    v.is_finite()
}

impl EffectsState {
    /// Copies the frame, dropping entries with non-finite or meaningless values.
    #[cfg(test)]
    pub fn from_frame(frame: &EffectsFrame<'_>) -> Self {
        let mut s = Self::default();
        s.refill(Some(frame));
        s
    }

    /// Replaces this copy with `frame` (`None`: nothing), dropping entries with
    /// non-finite or meaningless values; the buffers are reused.
    pub fn refill(&mut self, frame: Option<&EffectsFrame<'_>>) {
        let frame = frame.copied().unwrap_or_default();
        let wake_ok = |w: &&Wake<'_>| {
            finite3(w.position)
                && w.heading.is_finite()
                && w.speed.is_finite()
                && w.beam.is_finite()
                && w.beam > 0.0
                && w.length.is_finite()
                && w.length > 0.0
                && w.hull_strip.is_none_or(|s| {
                    s.time.is_finite()
                        && s.half_width.is_finite()
                        && s.opacity
                            .is_none_or(|o| o[0].is_finite() && o[1].is_finite())
                })
                && w.bow_spray.is_none_or(|b| {
                    b.forward.is_finite()
                        && b.life.is_finite()
                        && b.life > 0.0
                        && b.rate.is_finite()
                        && b.rate >= 0.0
                        && b.model_ahead.is_finite()
                        && b.exhaust.is_finite()
                })
                && match w.kind {
                    WakeKind::Hull => true,
                    WakeKind::Submerged { depth } => depth.is_finite(),
                    WakeKind::Bubbles { visibility, strip } => {
                        visibility.is_finite()
                            && strip.is_none_or(|s| s.half_width.is_finite() && s.time.is_finite())
                    }
                }
        };
        self.time = if frame.time.is_finite() {
            frame.time
        } else {
            0.0
        };
        self.wind = if finite3(frame.wind) {
            frame.wind
        } else {
            Vec3::ZERO
        };
        refill::rebuild(
            &mut self.wakes,
            frame.wakes.iter().filter(wake_ok),
            |o| &mut o.trail,
            |w, trail| OwnedWake {
                position: w.position,
                heading: w.heading,
                speed: w.speed.max(0.0),
                beam: w.beam,
                length: w.length,
                kind: w.kind,
                hull_strip: w.hull_strip,
                bow_spray: w.bow_spray,
                run: if w.run.is_finite() { w.run } else { 0.0 },
                trail: refill::refilled(
                    trail,
                    w.trail
                        .iter()
                        .filter(|p| {
                            p.position.is_finite()
                                && p.age.is_finite()
                                && p.age > 0.0
                                && p.heading.is_finite()
                        })
                        .take(MAX_TRAIL_POINTS)
                        .copied(),
                ),
            },
        );
        refill::copy_filtered(&mut self.points, frame.points, |p| {
            finite3(p.position)
                && p.age.is_finite()
                && p.age >= 0.0
                && p.strength.is_finite()
                && p.strength > 0.0
        });
        refill::copy_filtered(&mut self.smoke, frame.smoke, |s| {
            finite3(s.position)
                && finite3(s.velocity)
                && s.size.is_finite()
                && s.size > 0.0
                && s.density.is_finite()
                && s.density > 0.0
        });
    }
}

/// Unit forward vector (x, z) of a compass heading (0 = −Z, π/2 = +X).
pub(crate) fn heading_forward(heading: f32) -> Vec2 {
    Vec2::new(heading.sin(), -heading.cos())
}

/// Deterministic hash of three integers to 32 bits (a PCG-style mix; no global state).
pub(crate) fn hash_triple(a: u32, b: u32, c: u32) -> u32 {
    opensh_core::rng::mix32(
        a.wrapping_mul(0x9e37_79b1)
            .wrapping_add(b.wrapping_mul(0x85eb_ca77))
            .wrapping_add(c.wrapping_mul(0xc2b2_ae3d))
            .wrapping_add(0x27d4_eb2f),
    )
}

/// Uniform random number in [0, 1) from three integers.
pub(crate) fn rand3(a: u32, b: u32, c: u32) -> f32 {
    opensh_core::rng::unit_f32_of_u32(hash_triple(a, b, c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splash_look_is_the_datas_spray_hue_as_bright_as_foam() {
        let l = SplashLook::default();
        assert_eq!(l.flash_life, 0.8);
        // The data's 226, 233, 233: green and blue at the foam's brightness, red a little
        // under (the value once held as a constant, 0.87, to its rounding).
        let a = l.spray_albedo;
        assert_eq!((a.y, a.z), (0.93, 0.93));
        assert!((a.x - 0.87).abs() < 0.005, "{a}");
        assert_eq!(SplashLook::spray_albedo_of([0, 0, 0]), Vec3::splat(0.93));
        let bad = SplashLook {
            flash_life: f32::NAN,
            spray_albedo: Vec3::new(2.0, f32::INFINITY, 0.5),
        }
        .sanitized();
        assert_eq!(bad, l);
        let long = SplashLook {
            flash_life: 99.0,
            ..l
        };
        assert_eq!(long.sanitized().flash_life, 10.0);
    }

    #[test]
    fn funnel_look_curves_interpolate_and_sanitize() {
        let l = FunnelSmokeLook::default();
        assert_eq!(l.alpha_at(0.0), 0.0);
        assert!((l.alpha_at(0.4) - 1.0).abs() < 1e-6);
        assert!((l.alpha_at(0.6) - 0.65).abs() < 1e-6);
        assert_eq!(l.alpha_at(2.0), 0.0);
        assert!((l.size_at(1.0) - 17.0 / 7.0).abs() < 1e-5);
        let bad = FunnelSmokeLook {
            life: f32::NAN,
            opacity: 3.0,
            alpha_keys: 99,
            ..l
        }
        .sanitized();
        assert_eq!(bad.life, l.life);
        assert_eq!(bad.opacity, 1.0);
        assert_eq!(bad.alpha_keys, l.alpha_keys);
    }

    #[test]
    fn heading_convention_matches_sun_azimuth() {
        let f = heading_forward(0.0);
        assert!((f - Vec2::new(0.0, -1.0)).length() < 1e-6);
        let e = heading_forward(std::f32::consts::FRAC_PI_2);
        assert!((e - Vec2::new(1.0, 0.0)).length() < 1e-6);
        let s = crate::sky::sun_direction(90.0, 0.0);
        assert!((Vec2::new(s.x, s.z) - e).length() < 1e-6);
    }

    #[test]
    fn rand_is_uniform_ish_and_stable() {
        let n = 10_000;
        let mean: f32 = (0..n).map(|i| rand3(7, i, 3)).sum::<f32>() / n as f32;
        assert!((mean - 0.5).abs() < 0.02, "{mean}");
        assert_eq!(rand3(1, 2, 3), rand3(1, 2, 3));
        assert_ne!(rand3(1, 2, 3), rand3(1, 2, 4));
        assert!((0..1000).all(|i| (0.0..1.0).contains(&rand3(i, 5, 9))));
    }

    #[test]
    fn bad_entries_are_dropped() {
        let trail = [
            TrailPoint {
                position: Vec2::new(0.0, 10.0),
                age: 2.0,
                heading: 0.0,
            },
            TrailPoint {
                position: Vec2::new(f32::NAN, 0.0),
                age: 4.0,
                heading: 0.0,
            },
        ];
        let wakes = [
            Wake {
                position: Vec3::ZERO,
                heading: 0.0,
                speed: 5.0,
                beam: 6.0,
                length: 60.0,
                kind: WakeKind::Hull,
                hull_strip: None,
                bow_spray: None,
                run: 0.0,
                trail: &trail,
            },
            Wake {
                position: Vec3::ZERO,
                heading: f32::INFINITY,
                speed: 5.0,
                beam: 6.0,
                length: 60.0,
                kind: WakeKind::Hull,
                hull_strip: None,
                bow_spray: None,
                run: 0.0,
                trail: &[],
            },
        ];
        let points = [PointEffect {
            kind: PointEffectKind::Explosion,
            position: Vec3::ZERO,
            age: -1.0,
            strength: 1.0,
            seed: 0,
        }];
        let s = EffectsState::from_frame(&EffectsFrame {
            time: 1.0,
            wind: Vec3::ZERO,
            wakes: &wakes,
            points: &points,
            smoke: &[],
        });
        assert_eq!(s.wakes.len(), 1);
        assert_eq!(s.wakes[0].trail.len(), 1);
        assert!(s.points.is_empty());
    }
}
