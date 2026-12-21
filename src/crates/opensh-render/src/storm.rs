//! The storm's extra draws (`documentation/rendering/storm.md`): lightning sprites and light, rain splashes on decks, and
//! water drops on the lens of an optic or the bridge camera.
//!
//! Engine-neutral like the rest of the renderer: the caller decides when a flash happens and
//! where (the game's lightning schedule, from the weather and a seeded clock), which sprites
//! it shows and how bright, and how wet the lens is; the renderer draws what it is given.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

/// Most lightning sprites drawn in one frame.
pub const MAX_FLASH_SPRITES: usize = 16;

/// Most lightning textures (layers of the array; the data's four bolts and two glows fit).
pub const MAX_FLASH_TEXTURES: usize = 8;

/// Most rain splash instances (heavy rain, density 1). *Our choice*: about a thousand show at
/// once on the sea and decks in view; the rest are between lives or out of the view.
pub(crate) const MAX_SPLASHES: f32 = 12_000.0;

/// How a lightning sprite stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlashFacing {
    /// Upright, turned about the vertical to face the camera (the bolt).
    #[default]
    Upright,
    /// Lying level, facing up or down (the glow on the sea): soft-edged light.
    Flat,
    /// Lying level under the cloud deck's base (the glow on the clouds): soft-edged light
    /// only where the deck is, as dense as the deck's texture there; none without a deck.
    CloudBase,
}

impl FlashFacing {
    /// The shader's mode bits (`precip.wgsl` `FlashSprite::radiance.w`): 1 flat, 4 on the
    /// cloud deck.
    fn mode_bits(self) -> u32 {
        match self {
            Self::Upright => 0,
            Self::Flat => 1,
            Self::CloudBase => 1 | 4,
        }
    }
}

/// One lightning sprite of a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlashSprite {
    /// Layer of the lightning texture array ([`crate::Renderer::set_lightning_textures`]).
    pub texture: u32,
    /// Where the sprite's pivot stands (render frame, metres).
    pub position: Vec3,
    /// Half width and half height (m); for a flat sprite along x and z.
    pub half_size: Vec2,
    /// The texture point (u, v from its top left) that stands at `position`.
    pub pivot: Vec2,
    /// How it stands.
    pub facing: FlashFacing,
    /// Radiance at full texture (linear RGB).
    pub radiance: Vec3,
    /// Blended by the texture's alpha (else added by its colour).
    pub alpha_blended: bool,
}

/// A lightning flash in a frame: its sprites and the light it sheds on the scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightningFrame<'a> {
    /// Sprites (at most [`MAX_FLASH_SPRITES`] are drawn).
    pub sprites: &'a [FlashSprite],
    /// The flash's light on the scene (radiance added to the ambient from above, the fog's
    /// light and the cloud deck; linear RGB).
    pub light: Vec3,
}

/// Water drops on the lens (the tonemap pass, `shaders/tonemap.wgsl`): a periscope's or
/// binocular's optic or the bridge camera in rain or spray.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LensDroplets {
    /// How wet the lens is, 0 … 1 (the share of the picture's cells with drops).
    pub wetness: f32,
    /// Clock (s): the drops' life and run-off. Any origin.
    pub time_s: f64,
    /// How far a drop shifts the picture behind it, as a share of the picture's height
    /// (the data's `DifractionCoef`).
    pub diffraction: f32,
    /// Run-off speed of the drops (the data's `WaterSpeed`; see `RUN_OFF_PER_SPEED`).
    pub water_speed: f32,
    /// The blur seen through a drop as a mip level (the data's `MaxBlurMipMap`).
    pub blur_mip: f32,
}

/// The drop texture's repeats over the picture's height. *Our choice*: the stock 32-texel
/// map is a tile of about four drops across, so a drop is about a fortieth of the
/// picture's height.
pub const DROPLET_TILES: f32 = 10.0;

/// A drop's run-off in picture heights per second per unit of the data's `WaterSpeed`.
/// *Our choice* (the data's unit is Unknown): `WaterSpeed` 3 runs a drop down a tenth of
/// the picture in about two seconds once it starts to run.
pub const RUN_OFF_PER_SPEED: f32 = 0.016;

/// The renderer's storm state: this frame's lightning, the lens, the droplet texture.
#[derive(Debug)]
pub(crate) struct StormState {
    /// The data's droplet normal map (a flat 1×1 until set) and its repeat sampler.
    pub droplets: wgpu::TextureView,
    pub droplet_sampler: wgpu::Sampler,
    /// The lens's drops ([`crate::Renderer::set_lens_droplets`]).
    pub lens: Option<LensDroplets>,
    /// This frame's lightning sprites ([`crate::Renderer::set_lightning`]).
    pub sprites: Vec<FlashSprite>,
    /// How near spray counts at the lens ([`crate::Renderer::set_lens_spray_reach`]).
    pub lens_reach: crate::LensSprayReach,
    /// The lens's water from spray ([`SprayLens::wetness`]).
    pub spray: SprayLens,
    /// The spray reaching the eye in the frame being prepared
    /// ([`crate::effects::particles::lens_spray`]).
    pub frame_spray: f32,
}

/// The lens's water from spray (0 … 1) and the lens clock it was last worked out at.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct SprayLens {
    wet: f32,
    clock: f64,
}

impl StormState {
    pub fn new(droplets: wgpu::TextureView, device: &wgpu::Device) -> Self {
        Self {
            droplets,
            droplet_sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("lens droplets"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            lens: None,
            sprites: Vec::new(),
            lens_reach: crate::LensSprayReach::DEFAULT,
            spray: SprayLens::default(),
            frame_spray: 0.0,
        }
    }
}

impl SprayLens {
    /// The lens clock of the last call.
    pub fn clock(&self) -> f64 {
        self.clock
    }

    /// The lens's water from the spray reaching the eye this frame (`spray`,
    /// [`crate::effects::particles::lens_spray`]) at the lens clock `clock` (s): the
    /// spray's level `1 − e^(−spray / LENS_SPRAY_FULL)`, or what is left of earlier spray,
    /// drying over [`LENS_SPRAY_DRY_S`]. `None` (no lens looked through) dries it at once.
    pub fn wetness(&mut self, spray: Option<f32>, clock: f64, dry_s: f32) -> f32 {
        let Some(spray) = spray else {
            self.wet = 0.0;
            self.clock = clock;
            return 0.0;
        };
        let level = 1.0 - (-spray.max(0.0) / LENS_SPRAY_FULL).exp();
        // A jump of the clock (a new mission, a pause) dries at most a second's worth.
        let dt = (clock - self.clock).clamp(0.0, 1.0) as f32;
        self.clock = clock;
        self.wet = (self.wet - dt / dry_s.max(0.05)).max(level);
        self.wet
    }
}

/// The spray at the eye (`crate::effects::particles::lens_spray`) that wets the lens to
/// `1 − 1/e` (about two opaque particles at the eye) at the reference rate
/// ([`crate::effects::particles::LENS_DROPS_PER_S`]; the packs' `DropletsPerSec` weighs each
/// source against it). *Our choice*.
pub const LENS_SPRAY_FULL: f32 = 2.0;

/// How long (s, the lens clock) the spray's water takes to run off without the packs'
/// `DropletsMaxDuration` (`LensSprayReach::dry_s`). *Our choice*.
pub const LENS_SPRAY_DRY_S: f32 = 4.0;

/// One lightning sprite as the shader reads it (`precip.wgsl` `FlashSprite`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct FlashSpriteRaw {
    pub center: [f32; 4],
    pub size: [f32; 4],
    pub radiance: [f32; 4],
}

/// Period (m) the rain's world anchor is reduced by: a whole number of every box the drops,
/// flakes and splashes wrap in (`precip.wgsl`: 16, 24, 64, 128 and 256 m).
pub(crate) const RAIN_PERIOD_M: f64 = 768.0;

/// How far the wind has carried the falling rain and snow, summed over the weather clock:
/// the wind of the moment times the whole clock jumped every drop whenever the wind changed.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct RainDrift {
    clock: Option<f64>,
    /// A drop's way (x, z), and the part times its weight 0 … 1 (`wx_rain_velocity`).
    drop: glam::DVec2,
    weight: glam::DVec2,
    flake: glam::DVec2,
}

/// Longest step (s) of the clock [`RainDrift`] sums over; a jump starts afresh.
const DRIFT_MAX_STEP_S: f64 = 30.0;
/// The weighted part's wrap (m): it has no period, so the drops hop once per this far.
const DRIFT_WRAP_M: f64 = 6144.0;

impl RainDrift {
    /// On to the clock `time` in the wind `wind` (x, z; m/s).
    pub fn step(&mut self, time: f64, wind: glam::DVec2) {
        let since = self.clock.map(|c| time - c);
        let dt = match since {
            Some(dt) if (0.0..=DRIFT_MAX_STEP_S).contains(&dt) => dt,
            _ => {
                *self = Self::default();
                time.rem_euclid(DRIFT_WRAP_M)
            }
        };
        self.clock = Some(time);
        // `weather.wgsl` `wx_rain_velocity`: response = base + part × weight.
        let speed = wind.length();
        let s = ((speed - 6.0) / 9.0).clamp(0.0, 1.0);
        let gale = s * s * (3.0 - 2.0 * s);
        let base = speed / 45.0 * (1.0 - gale) + 0.8 * gale;
        self.drop = (self.drop + wind * base * dt).rem_euclid(glam::DVec2::splat(RAIN_PERIOD_M));
        self.weight = (self.weight - wind * 0.3 * gale * dt) % DRIFT_WRAP_M;
        self.flake = (self.flake + wind * 0.7 * dt).rem_euclid(glam::DVec2::splat(RAIN_PERIOD_M));
    }
}

/// The storm's draws (`precip.wgsl` `Storm`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct StormUniforms {
    /// x: lightning sprites, y: splash instances, z: splash strength, w: rain drops round
    /// the eye (the rest of the instances are the distant rain's).
    pub counts: [f32; 4],
    /// xyz: the render origin's world position modulo [`RAIN_PERIOD_M`]: the drops, flakes
    /// and splashes stand in the world, not in the render frame, which moves with the view.
    pub anchor: [f32; 4],
    /// How far the wind has carried them ([`RainDrift`]): xy a drop's (x, z), zw the part to
    /// multiply by its weight.
    pub drift: [f32; 4],
    /// xy: a flake's.
    pub flakes: [f32; 4],
    pub sprites: [FlashSpriteRaw; MAX_FLASH_SPRITES],
}

impl StormUniforms {
    /// The uniforms of a frame's flash (none: no sprites) and splashes.
    pub fn new(
        flash: &[FlashSprite],
        (splashes, splash_strength): (u32, f32),
        near_drops: u32,
        origin: glam::DVec3,
        drift: &RainDrift,
    ) -> Self {
        let mut u = Self::zeroed();
        let a = origin
            .rem_euclid(glam::DVec3::splat(RAIN_PERIOD_M))
            .as_vec3();
        u.anchor = a.extend(0.0).to_array();
        u.drift = [drift.drop.x, drift.drop.y, drift.weight.x, drift.weight.y].map(|v| v as f32);
        u.flakes = [drift.flake.x as f32, drift.flake.y as f32, 0.0, 0.0];
        let n = flash.len().min(MAX_FLASH_SPRITES);
        for (raw, s) in u.sprites.iter_mut().zip(&flash[..n]) {
            let mode = s.facing.mode_bits() | if s.alpha_blended { 2 } else { 0 };
            *raw = FlashSpriteRaw {
                center: s.position.extend(s.texture as f32).to_array(),
                size: [s.half_size.x, s.half_size.y, s.pivot.x, s.pivot.y],
                radiance: s.radiance.max(Vec3::ZERO).extend(mode as f32).to_array(),
            };
        }
        u.counts = [
            n as f32,
            splashes as f32,
            splash_strength.clamp(0.0, 1.0),
            near_drops as f32,
        ];
        u
    }
}

/// The tonemap's lens block (`tonemap.wgsl` `Params::lens`, `Params::lens2`).
pub(crate) fn lens_params(d: Option<&LensDroplets>, drop_scale: f32) -> ([f32; 4], [f32; 4]) {
    let Some(d) = d.filter(|d| d.wetness > 0.0) else {
        return ([0.0; 4], [0.0; 4]);
    };
    // The clock wrapped where the drops' cycles repeat (hashes take whole cycles).
    let t = d.time_s.rem_euclid(3600.0) as f32;
    (
        [
            d.wetness.clamp(0.0, 1.0),
            t,
            d.diffraction.max(0.0),
            d.water_speed.max(0.0) * RUN_OFF_PER_SPEED,
        ],
        // Bigger drops: fewer tiles of the drop map over the picture.
        [
            d.blur_mip.clamp(0.0, 8.0),
            DROPLET_TILES / drop_scale.clamp(0.1, 10.0),
            0.0,
            0.0,
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(flash: &[FlashSprite], splashes: (u32, f32), near: u32) -> StormUniforms {
        let still = RainDrift::default();
        StormUniforms::new(flash, splashes, near, glam::DVec3::ZERO, &still)
    }

    /// A change of the wind late in a mission moves the rain on by one frame's way, not by
    /// the change times the whole clock.
    #[test]
    fn rain_does_not_jump_when_the_wind_changes() {
        let mut d = RainDrift::default();
        d.step(3000.0, glam::DVec2::new(12.0, 0.0));
        let before = d;
        d.step(3000.016, glam::DVec2::new(12.5, 0.3));
        assert!((d.drop - before.drop).length() < 0.3, "{before:?} {d:?}");
        assert!((d.weight - before.weight).length() < 0.3);
        assert!((d.flake - before.flake).length() < 0.3);
    }

    #[test]
    fn the_rain_period_holds_whole_boxes() {
        for edge in [16.0, 24.0, 64.0, 128.0, 256.0] {
            assert_eq!(RAIN_PERIOD_M % edge, 0.0, "{edge}");
        }
    }

    #[test]
    fn spray_wets_the_lens_and_runs_off() {
        let mut st = SprayLens::default();
        assert_eq!(st.wetness(Some(0.0), 10.0, LENS_SPRAY_DRY_S), 0.0);
        let full = st.wetness(Some(LENS_SPRAY_FULL), 10.0, LENS_SPRAY_DRY_S);
        assert!((full - (1.0 - (-1.0f32).exp())).abs() < 1e-6);
        // Drying over LENS_SPRAY_DRY_S on the lens clock, unless more spray comes.
        let later = st.wetness(Some(0.0), 11.0, LENS_SPRAY_DRY_S);
        assert!((later - (full - 1.0 / LENS_SPRAY_DRY_S)).abs() < 1e-5);
        assert!(st.wetness(Some(100.0), 11.5, LENS_SPRAY_DRY_S) > 0.99);
        // No lens looked through: dry at once.
        assert_eq!(st.wetness(None, 12.0, LENS_SPRAY_DRY_S), 0.0);
        assert_eq!(st.wetness(Some(0.0), 12.1, LENS_SPRAY_DRY_S), 0.0);
    }

    #[test]
    fn sprites_pack_their_mode_and_are_capped() {
        let s = FlashSprite {
            texture: 3,
            position: Vec3::new(1.0, 2.0, 3.0),
            half_size: Vec2::new(10.0, 20.0),
            pivot: Vec2::new(0.5, 0.8),
            facing: FlashFacing::Flat,
            radiance: Vec3::splat(2.0),
            alpha_blended: true,
        };
        let many = vec![s; MAX_FLASH_SPRITES + 4];
        let u = new(&many, (10, 2.0), 7);
        assert_eq!(u.counts, [MAX_FLASH_SPRITES as f32, 10.0, 1.0, 7.0]);
        assert_eq!(u.sprites[0].center, [1.0, 2.0, 3.0, 3.0]);
        assert_eq!(u.sprites[0].radiance[3], 3.0);
        let deck = FlashSprite {
            facing: FlashFacing::CloudBase,
            ..s
        };
        assert_eq!(new(&[deck], (0, 0.0), 0).sprites[0].radiance[3], 7.0);
        let bolt = FlashSprite {
            facing: FlashFacing::Upright,
            alpha_blended: false,
            ..s
        };
        assert_eq!(new(&[bolt], (0, 0.0), 0).sprites[0].radiance[3], 0.0);
        assert_eq!(
            std::mem::size_of::<StormUniforms>(),
            64 + 48 * MAX_FLASH_SPRITES
        );
    }

    #[test]
    fn a_dry_lens_turns_the_drops_off() {
        assert_eq!(lens_params(None, 1.0).0[0], 0.0);
        let d = LensDroplets {
            wetness: 0.5,
            time_s: 7200.5,
            diffraction: 0.03,
            water_speed: 3.0,
            blur_mip: 4.0,
        };
        let (a, b) = lens_params(Some(&d), 1.0);
        assert_eq!(a[0], 0.5);
        assert!((a[1] - 0.5).abs() < 1e-3);
        assert!((a[3] - 3.0 * RUN_OFF_PER_SPEED).abs() < 1e-6);
        assert_eq!(b[0], 4.0);
    }
}
