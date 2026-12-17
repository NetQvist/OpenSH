//! Rain's and storms' extras from the data for the renderer (`documentation/rendering/storm.md`): the lightning's
//! schedule, sprites and light, the lens's drops and the cloud transition mask.
//!
//! The lightning is the render layer's: a pure function of a seed, the clock and the
//! weather ([`opensh_world::LightningData::strike`]), never read by the simulation.

use glam::{Vec2, Vec3};
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_render::{
    CloudKind, FlashFacing, FlashSprite, LensDroplets, LensSprayReach, PrecipitationKind, Renderer,
    Weather,
};
use opensh_vfs::Vfs;
use opensh_world::sky::RgbaImage;
use opensh_world::storm::FlashSprite as DataSprite;
use opensh_world::{DropletData, LightningData, LightningEffect, Strike};

use opensh_assets::frame::UNIT_METRES;

/// Radiance the bolt adds at full texture and opacity, per unit of its light's intensity.
/// *Our choice* (the data's intensity has no unit here): a bolt about as bright as the
/// low sun's disc.
pub const FLASH_SPRITE_RADIANCE: f32 = 20.0;

/// Radiance the glows (on the cloud base and on the sea) add at full texture and opacity,
/// per unit of the light's intensity. *Our choice*: the data blends the glows' white
/// textures by their alpha × opacity (at most about a fifth) towards the light's colour,
/// a soft lightening of the deck, not a light source; this makes the lit cloud base a few
/// times as bright as the flash's light spread over the whole deck (`FLASH_DECK_GAIN`).
pub const FLASH_GLOW_RADIANCE: f32 = 2.5;

/// Ambient radiance the flash adds at its light's range, per unit of intensity; falls with
/// the square of the distance beyond the range. *Our choice*: a near flash lights the
/// night about as a dull overcast day's sky does (`Lighting::sky_color` about 0.1 … 0.4).
pub const FLASH_AMBIENT: f32 = 0.15;

/// Speed of sound (m/s) for the thunder's delay.
pub const SOUND_SPEED_M_S: f32 = 343.0;

/// Cloud cover from which the sky counts as fully overcast for the lightning, and the cover
/// below it where it starts to: *our choice* (a deck with rain covers at least 0.85,
/// `opensh_render::weather::mission`; the mission's overcast level 1.0).
pub const LIGHTNING_COVER: (f32, f32) = (0.7, 0.85);

/// First and last month (1..12) of the lightning season, and the last day of the last
/// month: about April to early October (twoteam/behaviour_spec_two_team.md 5.7 (A); "early
/// October" read as up to the 10th, *our reading*).
pub const LIGHTNING_MONTHS: (u8, u8, u8) = (4, 10, 10);

/// Whether a date (`month` 1..12, `day` 1..31) at `latitude_deg` lies in the lightning
/// season: about April to early October, northern hemisphere only
/// (twoteam/behaviour_spec_two_team.md 5.7 (A)).
pub fn lightning_season(month: u8, day: u8, latitude_deg: f64) -> bool {
    let (first, last, last_day) = LIGHTNING_MONTHS;
    latitude_deg > 0.0 && ((first..last).contains(&month) || (month == last && day <= last_day))
}

/// The storm's strength for the lightning (0 … 1): under a full overcast (an overcast or
/// storm deck, [`LIGHTNING_COVER`]), with or without rain, in the lightning season
/// (`season`, [`lightning_season`]); none otherwise (twoteam/behaviour_spec_two_team.md 5.7
/// (A); the data ties lightning to no weather value, its `Flash` gives the schedule; the
/// observer saw none in the winter storm shots taken).
pub fn storm_strength(w: &Weather, season: bool) -> f32 {
    if !season {
        return 0.0;
    }
    let deck = match w.cloud_kind {
        CloudKind::Storm | CloudKind::Overcast => 1.0,
        CloudKind::Broken => w.cloud_mix,
    };
    let full = opensh_core::math::smoothstep(LIGHTNING_COVER.0, LIGHTNING_COVER.1, w.cloud_cover);
    (deck * full).clamp(0.0, 1.0)
}

/// The renderer's spray sources ([`LensSprayReach`]).
#[derive(Debug, Clone, Copy)]
enum Source {
    Droplets,
    Column,
    Dome,
    Splash,
    Spray,
}

/// The packs' effects with an `EffectsProximityCtrl` that stand for the renderer's spray
/// sources (*our pairing*, by what the effects are): the bow's splash for the thrown
/// droplets, the torpedo's explosion for a water column, the depth charge's for the dome
/// over a blast, the shell's splash for a splash, the hull's water interaction for the
/// other spray.
const PROXIMITY_SOURCES: &[(&str, Source)] = &[
    ("BAZA_FX_ShipNoseSplash", Source::Droplets),
    ("Torpedo_explosion", Source::Column),
    ("DC_WaterExplosion", Source::Dome),
    ("BAZA_Splash_obuz", Source::Splash),
    ("water_interaction", Source::Spray),
];

/// How wet a lens in the open is (0 … 1) in `w`: the rain's intensity. *Our choice*.
pub fn lens_wetness(w: &Weather) -> f32 {
    if w.precipitation == PrecipitationKind::Rain {
        w.precipitation_intensity.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// One frame's flash: sprites and light ([`opensh_render::LightningFrame`]'s parts).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Flash {
    pub sprites: Vec<FlashSprite>,
    pub light: Vec3,
}

/// The data's storm extras, loaded once per mission.
#[derive(Debug, Clone)]
pub struct StormLook {
    pub lightning: LightningData,
    pub droplets: DropletData,
    /// The cloud transition mask and the span (m) it is laid over.
    pub transition: Option<(RgbaImage, f32)>,
    /// The lightning textures in upload order, and per effect its bolt's, sky glow's and
    /// water glow's layer.
    textures: Vec<TextureData>,
    layers: Vec<[Option<u32>; 3]>,
}

impl StormLook {
    /// Loads the `Flash` and `Rain`-side data, the droplet settings and the transition
    /// mask; `None` (logged) without the sky scene's `Flash` controller.
    pub fn load(vfs: &Vfs) -> Option<Self> {
        let lightning = LightningData::load(vfs)
            .inspect_err(|e| tracing::warn!("lightning: {e}"))
            .ok()?;
        let droplets = DropletData::load(vfs)
            .inspect_err(|e| tracing::warn!("lens droplets: {e}"))
            .unwrap_or_else(|_| DropletData {
                diffraction: 0.0,
                water_speed: 0.0,
                max_blur_mip: 0,
                normal_map: None,
                proximity: Vec::new(),
            });
        let transition = opensh_world::SkyScene::load(vfs).ok().and_then(|scene| {
            let mask = opensh_world::storm::load_misc_image(vfs, &scene.clouds.transition_texture)?;
            // Laid over the sky scene's far distance on both sides of the eye.
            let span = 2.0 * scene.camera[1] * UNIT_METRES;
            (span > 0.0).then_some((mask, span))
        });
        let mut textures: Vec<TextureData> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        let mut layer_of = |s: Option<&DataSprite>| -> Option<u32> {
            let s = s?;
            let image = s.texture.as_ref()?;
            if let Some(i) = names
                .iter()
                .position(|n| n.eq_ignore_ascii_case(&s.texture_name))
            {
                return Some(i as u32);
            }
            if textures.len() >= opensh_render::storm::MAX_FLASH_TEXTURES {
                return None;
            }
            names.push(s.texture_name.clone());
            textures.push(texture(&s.texture_name, image));
            Some(textures.len() as u32 - 1)
        };
        let layers = lightning
            .effects
            .iter()
            .map(|e| {
                [
                    layer_of(e.bolt.as_ref()),
                    layer_of(e.sky_glow.as_ref()),
                    layer_of(e.water_glow.as_ref()),
                ]
            })
            .collect();
        Some(Self {
            lightning,
            droplets,
            transition,
            textures,
            layers,
        })
    }

    /// How spray near the eye wets the lens, from the packs' `EffectsProximityCtrl` of the
    /// effects that stand for the renderer's sources (`PROXIMITY_SOURCES`):
    /// `DropletsMinimumDistance` the reach (metres, our reading), `DropletsPerSec` the
    /// source's rate (over `LENS_DROPS_PER_S`), the longest `DropletsMaxDuration` the run-off
    /// time and the mean `DropletsSizeScale` the drops' size; else
    /// [`LensSprayReach::DEFAULT`] (*our choice*; stock has none).
    pub fn lens_reach(&self) -> LensSprayReach {
        let mut reach = LensSprayReach::DEFAULT;
        let (mut dry, mut scale, mut n) = (0.0f32, 0.0f32, 0u32);
        for &(effect, source) in PROXIMITY_SOURCES {
            let Some(d) = self
                .droplets
                .proximity
                .iter()
                .find(|p| p.effect.eq_ignore_ascii_case(effect) && p.distance > 0.0)
            else {
                continue;
            };
            let (field, slot) = match source {
                Source::Droplets => (&mut reach.droplets, 0),
                Source::Column => (&mut reach.column, 1),
                Source::Dome => (&mut reach.dome, 2),
                Source::Splash => (&mut reach.splash, 3),
                Source::Spray => (&mut reach.spray, 4),
            };
            *field = d.distance;
            if d.per_second > 0.0 {
                reach.rate[slot] = d.per_second / opensh_render::LENS_DROPS_PER_S;
            }
            dry = dry.max(d.max_duration);
            if d.size_scale > 0.0 {
                scale += d.size_scale;
                n += 1;
            }
        }
        if dry > 0.0 {
            reach.dry_s = dry;
        }
        if n > 0 {
            reach.drop_scale = scale / n as f32;
        }
        reach
    }

    /// Hands the textures, the transition mask and the lens's spray reach to the renderer
    /// (once).
    pub fn apply(&self, renderer: &mut Renderer) {
        renderer.set_lightning_textures(&self.textures);
        renderer.set_lens_spray_reach(self.lens_reach());
        if let Some(map) = &self.droplets.normal_map {
            let mut t = texture("lens droplets", map);
            // A normal map: linear values.
            t.color_space = ColorSpace::Linear;
            // A map without alpha (the 24-bit stock one) is water everywhere its shift is.
            renderer.set_droplet_texture(&t);
        }
        if let Some((mask, span)) = &self.transition {
            let mut t = texture("cloud transition", mask);
            t.color_space = ColorSpace::Linear;
            if let Err(e) = renderer.set_cloud_transition(Some((&t, *span))) {
                tracing::warn!("cloud transition: {e}");
            }
        }
    }

    /// The lens's drops for a wetness (`None`: no lens looked through, or no drop map).
    /// A dry lens (`Some(0.0)`) is still handed over: spray reaching the eye wets it in
    /// the renderer ([`Self::lens_reach`]).
    pub fn lens(&self, wetness: Option<f32>, time_s: f64) -> Option<LensDroplets> {
        let wetness = wetness?.clamp(0.0, 1.0);
        self.droplets.normal_map.as_ref()?;
        Some(LensDroplets {
            wetness,
            time_s,
            diffraction: self.droplets.diffraction,
            water_speed: self.droplets.water_speed,
            blur_mip: self.droplets.max_blur_mip as f32,
        })
    }

    /// The strike lit at `time_s` at the storm's `strength` ([`storm_strength`]) and its age
    /// (see [`LightningData::strike_at`]).
    pub fn strike_at(&self, seed: u64, time_s: f64, strength: f32) -> Option<(Strike, f32)> {
        self.lightning.strike_at(seed, time_s, strength)
    }

    /// Where a strike stands from `anchor` (render frame, metres, at sea level): its point
    /// on the sea under the bolt.
    pub fn strike_point(anchor: Vec3, s: &Strike) -> Vec3 {
        let d = s.distance * UNIT_METRES;
        Vec3::new(
            anchor.x + s.bearing.cos() * d,
            anchor.y,
            anchor.z + s.bearing.sin() * d,
        )
    }

    /// The flash of strike `s` at `age` seconds: the bolt standing at the data's height over
    /// the strike point, the glow under the cloud base `cloud_base_m` and the glow on the
    /// sea; its light on the scene seen from `eye`.
    pub fn flash(&self, s: &Strike, age: f32, anchor: Vec3, eye: Vec3, cloud_base_m: f32) -> Flash {
        let Some(effect) = self.lightning.effects.get(s.effect) else {
            return Flash::default();
        };
        let at = Self::strike_point(anchor, s);
        let color = opensh_core::color::srgb_to_linear_rgb(effect.light_color);
        let intensity = effect.intensity_at(age);
        let [bolt_layer, sky_layer, water_layer] = self.layers[s.effect];
        let mut sprites = Vec::new();
        let level = color * (intensity * FLASH_SPRITE_RADIANCE);
        if let (Some(b), Some(layer)) = (&effect.bolt, bolt_layer) {
            bolt_sprites(
                &mut sprites,
                b,
                layer,
                at + Vec3::Y * (s.height * UNIT_METRES),
                age,
                level,
            );
        }
        let glow_level = color * (intensity * FLASH_GLOW_RADIANCE);
        let mut glow = |g: &Option<DataSprite>, layer: Option<u32>, y: f32, facing| {
            let (Some(g), Some(layer)) = (g, layer) else {
                return;
            };
            if age >= g.life_s || g.life_s <= 0.0 {
                return;
            }
            let t = age / g.life_s;
            let half = 0.5 * g.size * g.size_at(t) * UNIT_METRES;
            sprites.push(FlashSprite {
                texture: layer,
                position: Vec3::new(at.x, y, at.z),
                half_size: Vec2::new(half, half * g.aspect.max(0.01)),
                pivot: Vec2::splat(0.5),
                facing,
                radiance: glow_level * g.opacity_at(t),
                alpha_blended: !g.additive,
            });
        };
        glow(
            &effect.sky_glow,
            sky_layer,
            cloud_base_m.max(at.y + 1.0),
            FlashFacing::CloudBase,
        );
        glow(
            &effect.water_glow,
            water_layer,
            at.y + 0.5,
            FlashFacing::Flat,
        );
        Flash {
            sprites,
            light: flash_light(effect, color, intensity, age, eye.distance(at)),
        }
    }

    /// The thunder of a strike: its effect's name (the sound table's key) and the delay
    /// (s) the sound takes from the bolt to `ears`.
    pub fn thunder(&self, s: &Strike, anchor: Vec3, ears: Vec3) -> Option<(&str, f32, Vec3)> {
        let effect = self.lightning.effects.get(s.effect)?;
        let at = Self::strike_point(anchor, s) + Vec3::Y * (s.height * UNIT_METRES);
        Some((&effect.name, at.distance(ears) / SOUND_SPEED_M_S, at))
    }
}

/// The bolts of the data's emitter: one every 1 / `Rate` seconds while it emits, at most
/// `MaxParticles`, each living `Life` with the opacity curve.
fn bolt_sprites(
    out: &mut Vec<FlashSprite>,
    b: &DataSprite,
    layer: u32,
    at: Vec3,
    age: f32,
    level: Vec3,
) {
    if b.rate <= 0.0 || b.life_s <= 0.0 {
        return;
    }
    let count = ((b.emit_s * b.rate).ceil() as u32).clamp(1, b.max_particles.max(1));
    for k in 0..count {
        let born = k as f32 / b.rate;
        let t = (age - born) / b.life_s;
        if !(0.0..1.0).contains(&t) {
            continue;
        }
        let width = b.size * b.size_at(t) * UNIT_METRES;
        out.push(FlashSprite {
            texture: layer,
            position: at,
            half_size: Vec2::new(0.5 * width, 0.5 * width * b.aspect.max(0.01)),
            pivot: Vec2::new(b.ref_point[0], b.ref_point[1]),
            facing: FlashFacing::Upright,
            radiance: level * b.opacity_at(t),
            alpha_blended: !b.additive,
        });
    }
}

/// The flash's ambient light at `distance_m`: the light's colour and flickering intensity,
/// enveloped by the sky glow's opacity curve (the flash's brightness over its life; full
/// without one), falling with the square of the distance beyond the light's range.
fn flash_light(
    e: &LightningEffect,
    color: Vec3,
    intensity: f32,
    age: f32,
    distance_m: f32,
) -> Vec3 {
    let envelope = e
        .sky_glow
        .as_ref()
        .filter(|g| g.life_s > 0.0)
        .map_or(1.0, |g| {
            if age >= g.life_s {
                0.0
            } else {
                opensh_world::storm::curve_at(&g.opacity_curve, age / g.life_s)
            }
        });
    let range = e.light_range.unwrap_or(100.0) * UNIT_METRES;
    let falloff = (range / distance_m.max(range)).powi(2);
    color * (intensity * envelope * falloff * FLASH_AMBIENT)
}

fn texture(label: &str, i: &RgbaImage) -> TextureData {
    TextureData {
        label: label.into(),
        width: i.width,
        height: i.height,
        pixels: i.rgba.clone(),
        color_space: ColorSpace::Srgb,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weather(kind: CloudKind, cover: f32, rain: f32) -> Weather {
        Weather {
            cloud_kind: kind,
            cloud_cover: cover,
            precipitation: PrecipitationKind::Rain,
            precipitation_intensity: rain,
            ..Weather::default()
        }
    }

    #[test]
    fn a_full_overcast_strikes_in_summer_rain_or_not() {
        assert_eq!(
            storm_strength(&weather(CloudKind::Broken, 0.5, 1.0), true),
            0.0
        );
        assert_eq!(
            storm_strength(&weather(CloudKind::Storm, 1.0, 1.0), true),
            1.0
        );
        let mut dry = weather(CloudKind::Overcast, 1.0, 0.0);
        dry.precipitation = PrecipitationKind::None;
        assert_eq!(storm_strength(&dry, true), 1.0);
        assert_eq!(storm_strength(&dry, false), 0.0);
        // About April to early October, northern hemisphere.
        assert!(lightning_season(4, 1, 50.0) && lightning_season(10, 10, 50.0));
        assert!(!lightning_season(10, 11, 50.0) && !lightning_season(3, 31, 50.0));
        assert!(!lightning_season(7, 1, -30.0) && !lightning_season(1, 15, 50.0));
    }

    #[test]
    fn the_lens_reach_takes_the_packs_proximity_distances() {
        let prox = |effect: &str, distance: f32| opensh_world::storm::ProximityDroplets {
            effect: effect.into(),
            distance,
            size_scale: 1.0,
            max_duration: 1.0,
            per_second: distance.max(3.0),
        };
        let mut look = StormLook {
            lightning: LightningData {
                height: 20.0,
                distance: (120.0, 180.0),
                interval_s: (10.0, 20.0),
                effects: Vec::new(),
                effect_names: Vec::new(),
            },
            droplets: DropletData {
                diffraction: 0.03,
                water_speed: 3.0,
                max_blur_mip: 4,
                normal_map: None,
                proximity: Vec::new(),
            },
            transition: None,
            textures: Vec::new(),
            layers: Vec::new(),
        };
        assert_eq!(look.lens_reach(), LensSprayReach::DEFAULT);
        look.droplets.proximity = vec![
            prox("baza_fx_shipnosesplash", 1.0),
            prox("Torpedo_explosion", 20.0),
            prox("BulletSplash", 1.0),
        ];
        let r = look.lens_reach();
        assert_eq!((r.droplets, r.column), (1.0, 20.0));
        // The column's 20 drops a second against the reference 3; a second to run off.
        assert_eq!(r.rate[0], 1.0);
        assert!((r.rate[1] - 20.0 / 3.0).abs() < 1e-5 && r.rate[2] == 1.0);
        assert_eq!((r.dry_s, r.drop_scale), (1.0, 1.0));
        assert_eq!(
            (r.dome, r.splash, r.spray),
            (
                LensSprayReach::DEFAULT.dome,
                LensSprayReach::DEFAULT.splash,
                LensSprayReach::DEFAULT.spray
            )
        );
        // No drop map: no lens drops at all.
        assert!(look.lens(Some(1.0), 0.0).is_none());
    }

    #[test]
    fn strikes_stand_around_the_anchor() {
        let s = Strike {
            cell: 0,
            start_s: 0.0,
            effect: 0,
            bearing: 0.0,
            distance: 150.0,
            height: 20.0,
        };
        let p = StormLook::strike_point(Vec3::new(5.0, 0.0, 7.0), &s);
        assert!((p - Vec3::new(5.0 + 1500.0, 0.0, 7.0)).length() < 1e-3);
    }

    fn data_sprite(size: f32, opacity: f32, additive: bool) -> DataSprite {
        DataSprite {
            node: String::new(),
            texture: None,
            texture_name: String::new(),
            size,
            aspect: 1.0,
            size_curve: Vec::new(),
            opacity,
            opacity_variation: 0.0,
            opacity_curve: Vec::new(),
            life_s: 0.5,
            emit_s: 0.5,
            rate: 10.0,
            max_particles: 6,
            ref_point: [0.5, 0.5],
            alignment: 2,
            additive,
        }
    }

    #[test]
    fn glows_are_soft_light_on_the_cloud_base_and_the_sea() {
        let effect = LightningEffect {
            name: "@L".into(),
            life_s: 0.2,
            light_color: Vec3::ONE,
            light_intensity: 1.2,
            light_range: Some(100.0),
            flicker: vec![(0.0, 1.2), (1.0, 1.2)],
            bolt: Some(data_sprite(15.0, 0.7, true)),
            sky_glow: Some(data_sprite(120.0, 0.3, false)),
            water_glow: Some(data_sprite(50.0, 0.2, false)),
        };
        let look = StormLook {
            lightning: LightningData {
                height: 20.0,
                distance: (120.0, 180.0),
                interval_s: (10.0, 20.0),
                effects: vec![effect],
                effect_names: Vec::new(),
            },
            droplets: DropletData {
                diffraction: 0.0,
                water_speed: 0.0,
                max_blur_mip: 0,
                normal_map: None,
                proximity: Vec::new(),
            },
            transition: None,
            textures: Vec::new(),
            layers: vec![[Some(0), Some(1), Some(2)]],
        };
        let s = Strike {
            cell: 0,
            start_s: 0.0,
            effect: 0,
            bearing: 0.0,
            distance: 150.0,
            height: 20.0,
        };
        let f = look.flash(&s, 0.05, Vec3::ZERO, Vec3::ZERO, 450.0);
        let by_layer = |l: u32| f.sprites.iter().find(|x| x.texture == l).unwrap();
        let (bolt, sky, sea) = (by_layer(0), by_layer(1), by_layer(2));
        // The intensity is the track's value (1.2), not the stored one times it.
        assert!((bolt.radiance.x - 1.2 * FLASH_SPRITE_RADIANCE * 0.7).abs() < 1e-3);
        assert!(!bolt.alpha_blended && bolt.facing == FlashFacing::Upright);
        // The sky glow lies under the deck's base, lit only where the deck is.
        assert_eq!(sky.facing, FlashFacing::CloudBase);
        assert_eq!(sky.position.y, 450.0);
        assert!(sky.alpha_blended);
        assert!((sky.radiance.x - 1.2 * FLASH_GLOW_RADIANCE * 0.3).abs() < 1e-4);
        assert!((sky.half_size.x - 600.0).abs() < 1e-3);
        assert_eq!(sea.facing, FlashFacing::Flat);
        assert!((sea.radiance.x - 1.2 * FLASH_GLOW_RADIANCE * 0.2).abs() < 1e-4);
    }
}
