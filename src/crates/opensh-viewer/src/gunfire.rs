//! `--gunfire`: a gun action on screen (`documentation/rendering.md`, "Gunfire and air
//! combat"): the unit fires its deck gun at a ship off the bow and light flak at a patrol
//! aircraft, which flies over, is hit, trails smoke, falls and crashes into the sea, while
//! a bomber's stick falls near the ship. The clock (`--time`, running in the window)
//! scrubs the action; everything is a function of it, so stills are reproducible.
//!
//! The viewer has no simulation: the shots, the aircraft's path and its fate are scripted
//! below (a 30 s cycle repeated) the way the game's events would arrive. The renderer's
//! [`CombatFrame`] does the rest.
//!
//! Data sprites: the particle library's effects named by the shells (`Shells.sim`,
//! `amun_Shell` links `trace`, `splash`, `explosion`) and guns (`wpn_Cannon` `Fire.effect`)
//! name materials whose textures replace the procedural sprites when the data set has them.

use std::sync::Arc;

use glam::{DVec2, Vec3};
use opensh_assets::{AssetCache, TextureAsset};
use opensh_formats::container::ObjectId;
use opensh_formats::controllers;
use opensh_render::{
    Burst, BurstKind, ColorSpace, CombatFrame, Crash, EffectSprite, FallingStore, MuzzleFlash,
    PropDisc, Renderer, ShellVisual, SmokeTrail, SpriteAlpha, StoreKind, TextureData,
};
use opensh_vfs::Vfs;

use crate::hull::HullInfo;

const PARTICLES: &str = "data/Library/particles.dat";
const MATERIALS: &str = "data/Library/Materials.dat";
const SHELLS: &str = "data/Library/Shells.sim";
const GUNS: &str = "data/Library/GUNS_SUB.sim";

/// Data textures for the particle sprites found for the gun effects.
pub type GunSprites = Vec<(EffectSprite, Arc<TextureAsset>, SpriteAlpha)>;

/// What a library effect node makes: for each particle generator under it, the first
/// bitmap's name and its material's texture name.
fn effect_bitmaps(
    vfs: &Vfs,
    cache: &mut AssetCache,
    node: ObjectId,
) -> Vec<(String, String, Option<Arc<TextureAsset>>)> {
    let (Ok(p), Ok(m)) = (cache.scene(vfs, PARTICLES), cache.scene(vfs, MATERIALS)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut todo = vec![node];
    while let Some(n) = todo.pop() {
        todo.extend(p.children(n).map(|c| c.id));
        for c in p.controllers_of(n) {
            if !c.class.ends_with("ParticleGenerator") {
                continue;
            }
            let Some(items) = controllers::decode(c).ok().and_then(|b| {
                b.tree()
                    .and_then(|t| t.get("BitmapParticles"))
                    .and_then(|v| v.as_array().map(<[_]>::to_vec))
            }) else {
                continue;
            };
            for item in items.iter().take(1) {
                let bitmap = item
                    .get("Name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let Some(mat) = item.get("Material").and_then(|v| v.as_id()) else {
                    continue;
                };
                let tex = [&m, &p].into_iter().find_map(|lib| {
                    let path = if Arc::ptr_eq(lib, &m) {
                        MATERIALS
                    } else {
                        PARTICLES
                    };
                    let t = lib.material(mat)?.texture.as_ref()?;
                    Some((t.name.clone(), path, t.embedded.clone()))
                });
                match tex {
                    Some((name, path, embedded)) => {
                        let asset = cache
                            .textures
                            .resolve(vfs, &name, path, embedded.as_deref());
                        out.push((bitmap, name, asset));
                    }
                    None => out.push((bitmap, String::new(), None)),
                }
            }
        }
    }
    out
}

/// The effect nodes the shells and guns link to, by role: (role, effect name, textures).
#[allow(clippy::type_complexity)]
fn linked_effects(
    vfs: &Vfs,
    cache: &mut AssetCache,
) -> Vec<(
    &'static str,
    String,
    Vec<(String, String, Option<Arc<TextureAsset>>)>,
)> {
    let mut found = Vec::new();
    let Ok(p) = cache.scene(vfs, PARTICLES) else {
        return found;
    };
    let mut visit =
        |cache: &mut AssetCache, path: &str, class: &str, keys: &[(&'static str, &str)]| {
            let Ok(scene) = cache.scene(vfs, path) else {
                return;
            };
            let mut seen = std::collections::HashSet::new();
            for c in scene.controllers.iter().filter(|c| c.class == class) {
                let Some(body) = controllers::decode(c).ok() else {
                    continue;
                };
                let Some(tree) = body.tree() else { continue };
                for &(role, key) in keys {
                    let Some(id) = tree.get(key).and_then(|v| v.as_id()) else {
                        continue;
                    };
                    let Some(name) = p.name(id) else { continue };
                    if seen.insert((role, name.to_string())) {
                        found.push((role, name.to_string(), effect_bitmaps(vfs, cache, id)));
                    }
                }
            }
        };
    visit(
        cache,
        SHELLS,
        "amun_Shell",
        &[
            ("shell trace", "trace"),
            ("shell splash", "splash"),
            ("shell explosion", "explosion"),
        ],
    );
    visit(cache, GUNS, "wpn_Cannon", &[("gun fire", "Fire.effect")]);
    found
}

/// Finds the data textures for the gun effects and logs what the data names.
pub fn load_sprites(vfs: &Vfs, cache: &mut AssetCache) -> GunSprites {
    let found = linked_effects(vfs, cache);
    let mut sprites = GunSprites::new();
    for (role, name, bitmaps) in &found {
        for (bitmap, tex, asset) in bitmaps {
            eprintln!(
                "gunfire data: {role}: effect '{name}' bitmap '{bitmap}' texture '{tex}' {}",
                match asset {
                    Some(a) => format!("{}x{}", a.width, a.height),
                    None => "missing".into(),
                }
            );
        }
    }
    let mut pick = |role: &str, sprite: EffectSprite, mode: SpriteAlpha| {
        let hit = found
            .iter()
            .filter(|(r, ..)| *r == role)
            .flat_map(|(_, _, b)| b.iter())
            .find_map(|(_, _, a)| a.clone());
        if let Some(a) = hit {
            sprites.push((sprite, a, mode));
        }
    };
    pick("shell splash", EffectSprite::Spray, SpriteAlpha::Alpha);
    // The shell trace's additive blob is the glow of tracers and flashes.
    pick("shell trace", EffectSprite::Glow, SpriteAlpha::Luminance);
    eprintln!("gunfire: {} data sprites", sprites.len());
    sprites
}

/// The scripted action (a cycle of [`CYCLE`] s).
#[derive(Debug, Clone)]
pub struct Gunfire {
    /// Data textures to hand to the renderer once.
    pub sprites: GunSprites,
    /// The sprites were handed over.
    pub sprites_applied: bool,
    /// The renderer holds a combat frame.
    pub set: bool,
    /// Where the guns are (model space).
    pub deck: Vec3,
    /// Where the flak is (model space).
    pub flak: Vec3,
    /// Wind (m/s, render frame) for smoke.
    pub wind: Vec3,
}

/// Seconds of one cycle of the script.
pub const CYCLE: f64 = 30.0;
/// Deck gun: period of fire (s), time of flight (s), range (m), bearing off the bow (rad).
const DECK_PERIOD: f64 = 4.0;
const DECK_FLIGHT: f64 = 2.2;
const DECK_RANGE: f32 = 1500.0;
/// Flak: rounds per burst, seconds between rounds, flight time, a tracer every n-th round.
const FLAK_ROUNDS: u32 = 20;
const FLAK_RATE: f64 = 0.215;
const FLAK_FLIGHT: f64 = 1.3;
/// The patrol aircraft: start, velocity, time it is hit (s into the cycle).
const PLANE_START: Vec3 = Vec3::new(-700.0, 160.0, -500.0);
const PLANE_VEL: Vec3 = Vec3::new(60.0, 0.0, 0.0);
const PLANE_HIT: f64 = 17.0;
/// The bomber: start, velocity, release time.
const BOMBER_START: Vec3 = Vec3::new(40.0, 200.0, -1500.0);
const BOMBER_VEL: Vec3 = Vec3::new(0.0, 0.0, 120.0);
const BOMBER_RELEASE: f64 = 5.6;
const G: f32 = 9.81;

fn hash(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    ((h >> 8) as f32) / 16_777_216.0
}

/// An owned combat frame.
#[derive(Debug, Default)]
pub struct Script {
    pub time: f64,
    pub wind: Vec3,
    pub flashes: Vec<MuzzleFlash>,
    pub shells: Vec<ShellVisual>,
    pub bursts: Vec<Burst>,
    pub stores: Vec<FallingStore>,
    pub props: Vec<PropDisc>,
    pub trails: Vec<SmokeTrail>,
    pub crashes: Vec<Crash>,
}

impl Script {
    /// The renderer input.
    pub fn frame(&self) -> CombatFrame<'_> {
        CombatFrame {
            time: self.time,
            wind: self.wind,
            flashes: &self.flashes,
            shells: &self.shells,
            bursts: &self.bursts,
            stores: &self.stores,
            props: &self.props,
            trails: &self.trails,
            crashes: &self.crashes,
        }
    }

    /// Number of events in the frame.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.flashes.len()
            + self.shells.len()
            + self.bursts.len()
            + self.stores.len()
            + self.props.len()
            + self.trails.len()
            + self.crashes.len()
    }
}

/// The patrol aircraft's position `p` seconds into a cycle; `None` once it crashed.
fn plane_at(p: f64) -> Vec3 {
    let hit = PLANE_HIT as f32;
    let t = p as f32;
    if t <= hit {
        PLANE_START + PLANE_VEL * t
    } else {
        // Falling freely after the hit.
        let u = t - hit;
        PLANE_START + PLANE_VEL * t - Vec3::Y * (0.5 * G * u * u)
    }
}

/// Seconds after the hit at which the aircraft reaches the sea.
fn plane_fall_time() -> f64 {
    f64::from((2.0 * (PLANE_START.y) / G).sqrt())
}

impl Gunfire {
    pub fn new(sprites: GunSprites, hull: &HullInfo, wind: Vec3) -> Self {
        let mut g = Self {
            sprites,
            sprites_applied: false,
            set: false,
            deck: Vec3::ZERO,
            flak: Vec3::ZERO,
            wind,
        };
        g.set_hull(hull);
        g
    }

    /// Puts the guns on a (new) hull: the deck gun forward, the flak abaft midships.
    pub fn set_hull(&mut self, hull: &HullInfo) {
        self.deck = Vec3::new(
            hull.centre.x,
            hull.fire.y + 1.5,
            hull.centre.z - 0.3 * hull.length,
        );
        self.flak = Vec3::new(
            hull.centre.x,
            hull.fire.y + 4.0,
            hull.centre.z + 0.12 * hull.length,
        );
    }

    /// Hands the data sprites to the renderer once.
    pub fn apply_sprites(&mut self, renderer: &mut Renderer) {
        if self.sprites_applied {
            return;
        }
        for (sprite, t, mode) in &self.sprites {
            let data = TextureData {
                label: t.name.clone(),
                width: t.width,
                height: t.height,
                pixels: t.rgba.clone(),
                color_space: ColorSpace::Srgb,
            };
            renderer.set_effect_sprite(*sprite, Some((&data, *mode)));
        }
        self.sprites_applied = true;
    }

    /// The events alive at `now`; `sea(x, z)` gives the water height.
    pub fn script(&self, now: f64, sea: impl Fn(f32, f32) -> f32) -> Script {
        let mut s = Script {
            time: now,
            wind: self.wind,
            ..Script::default()
        };
        let on_sea = |p: Vec3| Vec3::new(p.x, sea(p.x, p.z), p.z);
        let cycle = (now / CYCLE).floor() as i64;
        // Deck gun: at a ship 1500 m away, 40 degrees to starboard of the bow.
        let bearing = 40f32.to_radians();
        let target = Vec3::new(DECK_RANGE * bearing.sin(), 0.0, -DECK_RANGE * bearing.cos());
        let n_last = ((now - 1.0) / DECK_PERIOD).floor() as i64;
        let n_first = (((now - 14.0) / DECK_PERIOD).floor() as i64).max(0);
        for n in n_first..=n_last {
            let fired = 1.0 + DECK_PERIOD * n as f64;
            if fired > now {
                continue;
            }
            let k = n as u32;
            let scatter = Vec3::new((hash(k, 1) - 0.5) * 120.0, 0.0, (hash(k, 2) - 0.5) * 200.0);
            let end = on_sea(target + scatter);
            let dir = (end - self.deck).normalize() + Vec3::Y * 0.05;
            s.flashes.push(MuzzleFlash {
                position: self.deck,
                direction: dir,
                fired,
                calibre: 0.088,
                seed: k,
            });
            s.bursts.push(Burst {
                kind: BurstKind::Splash,
                position: end,
                time: fired + DECK_FLIGHT,
                size: 0.088,
                seed: k,
            });
        }
        for c in (cycle - 2).max(0)..=cycle {
            let t0 = c as f64 * CYCLE;
            let seed = c as u32;
            // Light flak at the patrol aircraft: bursts of rounds, a tracer every third,
            // from 6 s to 15 s of the cycle; the 88 flak adds air bursts around it.
            for b in 0..2u32 {
                let start = 6.0 + 5.0 * f64::from(b);
                for j in 0..FLAK_ROUNDS {
                    let fired = t0 + start + FLAK_RATE * f64::from(j);
                    if fired > now || fired < now - 8.0 || fired - t0 >= PLANE_HIT {
                        continue;
                    }
                    let aim = plane_at(fired - t0 + FLAK_FLIGHT);
                    let r = |a: u32| hash(seed ^ (b << 8) ^ (j << 12), a) - 0.5;
                    let end = aim + Vec3::new(r(1), r(2), r(3)) * 30.0;
                    let dir = (end - self.flak).normalize();
                    s.flashes.push(MuzzleFlash {
                        position: self.flak,
                        direction: dir,
                        fired,
                        calibre: 0.02,
                        seed: seed ^ (b << 8) ^ j,
                    });
                    s.shells.push(ShellVisual {
                        origin: self.flak,
                        end,
                        fired,
                        impact: fired + FLAK_FLIGHT,
                        calibre: 0.02,
                        tracer: j % 3 == 0,
                        seed: seed ^ (b << 8) ^ j ^ 0x1000,
                    });
                    s.bursts.push(Burst {
                        kind: BurstKind::Flak,
                        position: end,
                        time: fired + FLAK_FLIGHT,
                        size: 0.02,
                        seed: seed ^ (b << 8) ^ j ^ 0x2000,
                    });
                }
            }
            // Heavy flak bursts around the aircraft every 1.5 s.
            for j in 0..10u32 {
                let at = 5.0 + 1.5 * f64::from(j);
                if at >= PLANE_HIT
                    || t0 + at > now
                    || t0 + at < now - f64::from(opensh_render::combat::FLAK_LIFE)
                {
                    continue;
                }
                let r = |a: u32| hash(seed.wrapping_add(j * 77), a) - 0.5;
                let p = plane_at(at) + Vec3::new(r(1), r(2), r(3)) * 60.0;
                s.bursts.push(Burst {
                    kind: BurstKind::Flak,
                    position: p,
                    time: t0 + at,
                    size: 0.088,
                    seed: seed ^ (j << 4),
                });
            }
            // The aircraft: props running until the hit, then smoke and fire as it falls.
            let p = now - t0;
            let fall = plane_fall_time();
            let crash_t = PLANE_HIT + fall;
            if (0.0..PLANE_HIT).contains(&p) {
                let pos = plane_at(p);
                for side in [-1.0f32, 1.0] {
                    s.props.push(PropDisc {
                        hub: pos
                            + Vec3::new(0.0, -1.0, 0.0)
                            + Vec3::Z * 0.0
                            + Vec3::X * 0.0
                            + Vec3::new(0.0, 0.0, side * 5.0),
                        axis: PLANE_VEL.normalize(),
                        radius: 1.7,
                        strength: 1.0,
                    });
                }
            }
            if p >= PLANE_HIT - 0.001 && p < crash_t {
                let u = (p - PLANE_HIT) as f32;
                s.trails.push(SmokeTrail {
                    position: plane_at(p),
                    velocity: PLANE_VEL - Vec3::Y * (G * u),
                    size: 21.0,
                    density: 1.0,
                    burning: true,
                    falling: true,
                    seed,
                });
            } else if (PLANE_HIT - 6.0..PLANE_HIT).contains(&p) {
                // Smoking from the engine as the hits land.
                let _ = p;
            }
            if p >= crash_t {
                let spot = plane_at(t0 + crash_t - t0);
                s.crashes.push(Crash {
                    position: on_sea(Vec3::new(spot.x, 0.0, spot.z)),
                    time: t0 + crash_t,
                    size: 20.0,
                    seed,
                });
            }
            if p >= PLANE_HIT {
                // The hit itself.
                s.bursts.push(Burst {
                    kind: BurstKind::Hit,
                    position: plane_at(PLANE_HIT),
                    time: t0 + PLANE_HIT,
                    size: 0.02,
                    seed,
                });
            }
            // The bomber's stick: 4 bombs 0.15 s apart, falling 6 s onto the sea near the
            // ship, each with its splash.
            let release = t0 + BOMBER_RELEASE;
            for i in 0..4u32 {
                let rel = release + 0.15 * f64::from(i);
                let drop_t = f64::from((2.0 * BOMBER_START.y / G).sqrt());
                let t = (now - rel) as f32;
                let at = BOMBER_START + BOMBER_VEL * (rel - t0) as f32;
                if t >= 0.0 && f64::from(t) < drop_t {
                    s.stores.push(FallingStore {
                        kind: StoreKind::Bomb,
                        position: at + BOMBER_VEL * t - Vec3::Y * (0.5 * G * t * t),
                        velocity: BOMBER_VEL - Vec3::Y * (G * t),
                        length: 2.0,
                        diameter: 0.45,
                    });
                }
                let land = at + BOMBER_VEL * drop_t as f32 - Vec3::Y * BOMBER_START.y;
                s.bursts.push(Burst {
                    kind: BurstKind::Splash,
                    position: on_sea(land),
                    time: rel + drop_t,
                    size: 0.3,
                    seed: seed ^ (i << 6) ^ 0x300,
                });
            }
            let bp = BOMBER_START + BOMBER_VEL * p as f32;
            if (0.0..22.0).contains(&p) {
                for side in [-1.0f32, 1.0] {
                    s.props.push(PropDisc {
                        hub: bp + Vec3::new(side * 6.0, -0.5, -4.0),
                        axis: BOMBER_VEL.normalize(),
                        radius: 2.0,
                        strength: 1.0,
                    });
                }
            }
        }
        // Keep only what is still alive and started.
        s.bursts.retain(|b| b.time <= now);
        s.crashes.retain(|c| c.time <= now);
        s
    }
}

/// Position of the sea surface for the demo: the grids' height or zero.
pub fn sea_fn(
    grids: Option<&opensh_app::sea::SeaGrids>,
    origin: glam::DVec3,
) -> impl Fn(f32, f32) -> f32 + '_ {
    move |x, z| {
        grids.map_or(0.0, |g| {
            g.height(DVec2::new(origin.x + f64::from(x), origin.z + f64::from(z))) as f32
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gf() -> Gunfire {
        let hull = HullInfo {
            centre: Vec3::ZERO,
            length: 100.0,
            beam: 12.0,
            funnels: Vec::new(),
            fire: Vec3::new(0.0, 5.0, -20.0),
        };
        Gunfire::new(Vec::new(), &hull, Vec3::new(5.0, 0.0, 0.0))
    }

    #[test]
    fn the_script_follows_the_cycle() {
        let g = gf();
        let at = |t: f64| g.script(t, |_, _| 0.0);
        // Before anything: nothing.
        assert!(at(0.0).flashes.is_empty() && at(0.0).bursts.is_empty());
        // The deck gun fires at 1 s; the flak engages from 6 s.
        assert_eq!(at(1.0).flashes.len(), 1);
        let busy = at(8.0);
        assert!(busy.flashes.len() > 5 && !busy.shells.is_empty() && !busy.props.is_empty());
        // After the hit the aircraft burns and falls; later it crashes.
        assert_eq!(at(19.0).trails.len(), 1);
        assert!(at(19.0).props.iter().all(|p| p.hub.z > -1000.0));
        assert_eq!(at(17.0 + plane_fall_time() + 1.0).crashes.len(), 1);
        // The bombs fall and splash.
        assert!(!at(7.0).stores.is_empty());
        assert!(at(14.0).bursts.iter().any(|b| b.size > 0.2));
        // Same input, same script.
        assert_eq!(at(9.3).len(), at(9.3).len());
    }
}
