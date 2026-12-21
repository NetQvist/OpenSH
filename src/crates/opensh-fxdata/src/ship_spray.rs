//! A ship's spray generators from the data: the `FastParticleGenerator`s of its `.val` with
//! the places of the nodes they sit on (in the same-name `.dat`, or in the `.val` itself in
//! some mod files; `notes/formats/val.md`, "Spray generators"), and the bow's among them for
//! the renderer's bow spray bursts (`documentation/rendering/effects/wake-wash-and-cost.md`,
//! "Hull wash").

use glam::{Mat4, Vec3};
use opensh_assets::frame;
use opensh_formats::container::ObjectId;
use opensh_formats::controllers;
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

/// One spray generator of a ship's `.val`: where it sits and its first bitmap particle.
#[derive(Debug, Clone, PartialEq)]
pub struct SprayGenerator {
    /// The node's name, if the data names it.
    pub node: Option<String>,
    /// The node's place in the model at rest (engine frame, metres: +x starboard, +y up from
    /// the waterline, −z towards the bow; the model's origin is the unit's position).
    pub position: Vec3,
    /// Seconds a particle lives at full speed (`BitmapParticles[0].Life[0]` ×
    /// `GlobalScale.LifeScale`).
    pub life: f32,
    /// Particles a second (`Creation.Rate`; `× DensityScale`).
    pub rate: f32,
    /// Particle size (m; `Size.Size × SizeScale`).
    pub size: f32,
    /// Direction particles are thrown in (`Velocity.SpeedDirection`, engine frame).
    pub direction: Vec3,
    /// The particle's material (`BitmapParticles[0].Material`), naming its texture.
    pub material: Option<ObjectId>,
    /// The speeds from which it emits and where it is full (`FastGenSpeedControl.Min`,
    /// `Max`; data units of 10 m/s, `opensh_core::units::WAKE_DATA_UNIT`).
    pub speed_window: Option<[f32; 2]>,
    /// The height window (`FastGenHeightControl.Min`, `Max`; data units: the node's
    /// height above the sea, our reading, `notes/formats/val.md`, "Units").
    pub height_window: Option<[f32; 2]>,
    /// Scales of opacity, life and size at the speed window's low end
    /// (`FastGenSpeedControl.MinParameters`: `OpacityScale`, `LifeScale`, `SizeScale`).
    pub low_scale: Option<[f32; 3]>,
}

/// Generators within this distance (m) of the foremost one belong to the bow's group (the
/// data puts a stem's generators, port, starboard and centre, on one point or nodes a few
/// centimetres apart).
const BOW_GROUP: f32 = 0.5;

/// A ship's bow spray from its generators (model frame).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BowSpray {
    /// Where the stem's generators sit (model frame, metres, as [`SprayGenerator::position`]).
    pub position: Vec3,
    /// The longest `Life` (s) of the group's generators that throw their particles (a
    /// non-zero `SpeedDirection`; of the whole group when none does).
    pub life: f32,
    /// Particles a second those generators emit together (`Creation.Rate` summed).
    pub rate: f32,
    /// The material of the first of them (the spray's texture).
    pub material: Option<ObjectId>,
    /// The first's speed window (data units, [`SprayGenerator::speed_window`]).
    pub speed_window: Option<[f32; 2]>,
    /// The first's scales at the window's low end ([`SprayGenerator::low_scale`]).
    pub low_scale: Option<[f32; 3]>,
}

impl BowSpray {
    /// The renderer's bow spray, the stem `forward` metres ahead of the wake's point
    /// (speeds in m/s).
    pub fn to_render(&self, forward: f32) -> opensh_render::BowSpray {
        opensh_render::BowSpray {
            forward,
            life: self.life,
            rate: self.rate,
            speeds: self
                .speed_window
                .map(|w| w.map(|v| v * opensh_core::units::WAKE_DATA_UNIT_F32)),
            low: self.low_scale.unwrap_or([1.0; 3]),
            spray: None,
            model_ahead: 0.0,
            exhaust: 0.0,
            attitude: None,
        }
    }

    /// How far (m) the stem's generators lie ahead of the model-frame point `centre` (the
    /// bow is towards −z).
    pub fn forward_of(&self, centre: Vec3) -> f32 {
        centre.z - self.position.z
    }
}

/// The bow's spray of `gens`: the foremost generator (the least z), if it lies ahead of the
/// model's origin, with every generator within `BOW_GROUP` of it (the stem's port,
/// starboard and centre generators). Every ship and boat of the three sets has its bow
/// generators there, at the stem on or near the waterline (`notes/formats/val.md`, "Spray
/// generators").
pub fn bow_spray(gens: &[SprayGenerator]) -> Option<BowSpray> {
    let front = gens
        .iter()
        .filter(|g| g.life > 0.0)
        .min_by(|a, b| a.position.z.total_cmp(&b.position.z))?;
    if front.position.z >= 0.0 {
        return None;
    }
    let group: Vec<&SprayGenerator> = gens
        .iter()
        .filter(|g| g.life > 0.0 && g.position.distance(front.position) <= BOW_GROUP)
        .collect();
    // The generators that throw their particles (a non-zero `SpeedDirection`; the rest lay
    // foam at the stem), or the whole group when none does.
    let thrown: Vec<&SprayGenerator> = group
        .iter()
        .copied()
        .filter(|g| g.direction.length() > 0.01)
        .collect();
    let spray = if thrown.is_empty() { &group } else { &thrown };
    Some(BowSpray {
        position: front.position,
        life: spray.iter().map(|g| g.life).fold(0.0, f32::max),
        rate: spray.iter().map(|g| g.rate).sum(),
        material: spray.first().and_then(|g| g.material),
        speed_window: spray.first().and_then(|g| g.speed_window),
        low_scale: spray.first().and_then(|g| g.low_scale),
    })
}

/// The spray generators of a unit's `.val` scene, placed with its model `dat` (lifted to
/// the waterline as the model is, `opensh_assets::unit::waterline_lift`).
pub fn from_scenes(val: &Scene, dat: &Scene) -> Vec<SprayGenerator> {
    let lift = opensh_assets::unit::waterline_lift(dat);
    let mut gens = Vec::new();
    for c in val
        .controllers
        .iter()
        .filter(|c| c.class == "FastParticleGenerator")
    {
        let Some(world) = node_world(val, dat, c.target) else {
            tracing::debug!("spray generator on {} without a node", c.target);
            continue;
        };
        let Some(body) = controllers::decode(c).ok() else {
            continue;
        };
        let Some(tree) = body.tree() else { continue };
        let scale = |k: &str| {
            tree.get("GlobalScale")
                .and_then(|s| s.get(k))
                .and_then(|v| v.as_f32())
                .unwrap_or(1.0)
        };
        let Some(item) = tree
            .get("BitmapParticles")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
        else {
            continue;
        };
        let f = |p: &str, k: &str| item.get(p).and_then(|s| s.get(k)).and_then(|v| v.as_f32());
        let window = |class: &str| {
            val.controllers_of(c.target)
                .find(|w| w.class == class)
                .and_then(|w| controllers::decode(w).ok())
                .and_then(|b| {
                    let t = b.tree()?;
                    Some([t.get("Min")?.as_f32()?, t.get("Max")?.as_f32()?])
                })
        };
        let dir = f32x3(item.get("Velocity").and_then(|v| v.get("SpeedDirection")));
        gens.push(SprayGenerator {
            node: dat
                .name(c.target)
                .or_else(|| val.name(c.target))
                .map(str::to_owned),
            position: world.transform_point3(Vec3::ZERO) - Vec3::Y * lift,
            life: item
                .get("Life")
                .and_then(|v| v.as_floats())
                .and_then(|l| l.first().copied())
                .unwrap_or(0.0)
                * scale("LifeScale"),
            rate: f("Creation", "Rate").unwrap_or(0.0) * scale("DensityScale"),
            size: f("Size", "Size").unwrap_or(0.0) * scale("SizeScale"),
            direction: world.transform_vector3(frame::direction(dir)),
            material: item.get("Material").and_then(|v| v.as_id()),
            speed_window: window("FastGenSpeedControl"),
            height_window: window("FastGenHeightControl"),
            low_scale: val
                .controllers_of(c.target)
                .find(|w| w.class == "FastGenSpeedControl")
                .and_then(|w| controllers::decode(w).ok())
                .and_then(|b| {
                    let t = b.tree()?;
                    let k = |n: &str| t.get(&format!("MinParameters.{n}"))?.as_f32();
                    Some([k("OpacityScale")?, k("LifeScale")?, k("SizeScale")?])
                }),
        });
    }
    gens
}

fn f32x3(v: Option<&controllers::Value>) -> [f32; 3] {
    v.and_then(|v| v.as_vec3()).unwrap_or([0.0; 3])
}

/// The rest transform of node `id` (engine frame) through its parents in either scene (a
/// mod `.val`'s own nodes hang under the `.dat`'s).
pub(crate) fn node_world(val: &Scene, dat: &Scene, id: ObjectId) -> Option<Mat4> {
    let mut node = dat.node(id).or_else(|| val.node(id))?;
    let mut m = frame::local_transform(node.translation, node.rotation);
    for _ in 0..64 {
        let Some(parent) = dat.node(node.parent).or_else(|| val.node(node.parent)) else {
            return Some(m);
        };
        m = frame::local_transform(parent.translation, parent.rotation) * m;
        node = parent;
    }
    Some(m)
}

/// Reads the spray generators of the unit whose model is `dat_path` (empty when its `.val`
/// or model is missing or does not parse; logged at debug level).
pub fn read(vfs: &Vfs, dat_path: &str) -> Vec<SprayGenerator> {
    // The unit's files are shared with its other readers during a load
    // (`opensh_assets::shared::unit_scene`).
    let parse = |path: &str| {
        opensh_assets::shared::unit_scene(vfs, path)
            .map_err(|e| tracing::debug!("{path}: {e}"))
            .ok()
    };
    let Some(val) = crate::wake_strip::val_path(dat_path).and_then(|p| parse(&p)) else {
        return Vec::new();
    };
    let Some(dat) = parse(dat_path) else {
        return Vec::new();
    };
    from_scenes(&val, &dat)
}

/// The classes' hull sprays read so far and their textures, for
/// `opensh_render::Renderer::set_hull_sprays` (`documentation/rendering/effects/particles.md`,
/// "Hull spray"): every `FastParticleGenerator` of a class's `.val` as a
/// [`opensh_render::HullEmitter`], the bow's group (as [`bow_spray`] picks it), a boat's
/// exhaust (its bitmaps' textures named `…Exhaust…`, the packs' boats) and the rest at the
/// stern.
#[derive(Debug, Clone, Default)]
pub struct HullSprayBook {
    /// The sprays, [`opensh_render::HullSprayId`]`(i)` = `sprays[i]`.
    pub sprays: Vec<opensh_render::HullSpray>,
    /// Their textures (`DataBitmap::sprite` indexes this) and how each is blended.
    pub sprites: Vec<(
        std::sync::Arc<opensh_assets::TextureAsset>,
        opensh_render::SpriteAlpha,
    )>,
    /// Texture key → index in `sprites`.
    keys: std::collections::HashMap<String, u16>,
    /// Bumped on every class added (the renderer is handed the book again).
    pub version: u64,
}

/// A generator of a `.val`: its node's rest transform and its values.
struct ValGenerator {
    world: Mat4,
    generator: opensh_assets::particle_gen::ParticleGen,
    /// The bitmaps' `Velocity.SpeedDirection` as stored (original frame, not normalised).
    directions: Vec<[f32; 3]>,
    /// Any bitmap moves with the hull (`LocalMovement`).
    local: bool,
    tree: controllers::PropertyTree,
    speed: Option<controllers::PropertyTree>,
    height: Option<[f32; 2]>,
}

impl HullSprayBook {
    /// Reads the spray generators of the unit whose model is `dat_path` and adds them as a
    /// class (`None` when its `.val` has none or does not parse).
    pub fn add(&mut self, vfs: &Vfs, dat_path: &str) -> Option<opensh_render::HullSprayId> {
        use opensh_assets::frame::UNIT_METRES;
        use opensh_render::{HullEmitter, HullPart, HullSpray, SprayScales};
        let val_path = crate::wake_strip::val_path(dat_path)?;
        let val = opensh_assets::shared::scene(vfs, &val_path)
            .map_err(|e| tracing::debug!("{val_path}: {e}"))
            .ok()?;
        let dat = opensh_assets::shared::unit_scene(vfs, dat_path).ok()?;
        let lift = opensh_assets::unit::waterline_lift(&dat);
        let gens: Vec<ValGenerator> = val
            .controllers
            .iter()
            .filter(|c| c.class == "FastParticleGenerator")
            .filter_map(|c| {
                let world = node_world(&val, &dat, c.target)?;
                let generator = opensh_assets::particle_gen::ParticleGen::of_controller(c)?;
                let tree = controllers::decode(c).ok()?.tree()?.clone();
                let directions = tree
                    .get("BitmapParticles")
                    .and_then(|v| v.as_array())
                    .unwrap_or(&[])
                    .iter()
                    .map(|b| f32x3(b.path("Velocity.SpeedDirection")))
                    .collect();
                let local = tree
                    .get("BitmapParticles")
                    .and_then(|v| v.as_array())
                    .unwrap_or(&[])
                    .iter()
                    .any(|b| b.path("LocalMovement").and_then(|v| v.as_bool()) == Some(true));
                let window = |class: &str| {
                    val.controllers_of(c.target)
                        .find(|w| w.class == class)
                        .and_then(|w| controllers::decode(w).ok())
                        .and_then(|b| b.tree().cloned())
                };
                let height = window("FastGenHeightControl")
                    .and_then(|t| Some([t.get("Min")?.as_f32()?, t.get("Max")?.as_f32()?]));
                Some(ValGenerator {
                    world,
                    generator,
                    directions,
                    local,
                    tree,
                    speed: window("FastGenSpeedControl"),
                    height,
                })
            })
            .collect();
        // The bow's group: the foremost generator ahead of the origin and those by it.
        let place = |g: &ValGenerator| g.world.transform_point3(Vec3::ZERO) - Vec3::Y * lift;
        let front = gens
            .iter()
            .map(place)
            .filter(|p| p.z < 0.0)
            .min_by(|a, b| a.z.total_cmp(&b.z));
        let mut emitters = Vec::new();
        for g in &gens {
            let p = &g.generator;
            let s = p.global;
            let position = place(g);
            let exhaust = p.bitmaps.iter().any(|b| {
                b.material
                    .and_then(|m| Self::texture_ref(vfs, &val, &val_path, m))
                    .map(|(t, _)| t.name)
                    .is_some_and(|n| n.to_ascii_lowercase().contains("exhaust"))
            });
            let part = if exhaust {
                HullPart::Exhaust
            } else if front.is_some_and(|f| position.distance(f) <= BOW_GROUP) {
                HullPart::Bow
            } else {
                HullPart::Stern
            };
            let bitmaps = p
                .bitmaps
                .iter()
                .zip(&g.directions)
                .map(|(b, d)| {
                    let mode = crate::data_effects::sprite_mode(b);
                    let sprite = b
                        .material
                        .and_then(|m| self.sprite(vfs, &val, &val_path, m, mode));
                    let mut out = crate::data_effects::data_bitmap(b, &s, sprite);
                    out.full_density = !p.density_modifier;
                    // The direction as long as the data gives it (*our reading*: its
                    // length scales the throw; a zero one throws nothing).
                    out.direction = g.world.transform_vector3(Vec3::new(d[0], d[1], -d[2]));
                    out
                })
                .collect();
            // A wind vector of the data (original frame) in the model frame, in m/s as the
            // world's wind it adds to (*Likely*: read in the 10 m unit of the particles'
            // speeds, the merchants' 0.3 up and 0.75 aft drove their bow spray 12 m up and
            // 30 m aft over its 4 s life, where slow merchants show a small low spot).
            let wind = |v: Option<&controllers::Value>| {
                let [x, y, z] = f32x3(v);
                g.world.transform_vector3(Vec3::new(x, y, -z))
            };
            let speed = g.speed.as_ref();
            let num = |k: &str| speed.and_then(|t| t.get(k)).and_then(|v| v.as_f32());
            let low = |k: &str| num(&format!("MinParameters.{k}")).unwrap_or(1.0);
            let drift = wind(g.tree.get("Wind.LocalWind"));
            emitters.push(HullEmitter {
                part,
                position,
                radius: p.emission_area[0] * UNIT_METRES,
                cone: p.emission_area[1].to_radians(),
                drift,
                drift_low: match speed {
                    Some(t) => wind(t.get("MinParameters.LocalWind")),
                    None => drift,
                },
                life: if p.life_time > 0.0 { p.life_time } else { 1.0 },
                speeds: num("Min")
                    .zip(num("Max"))
                    .map(|(a, b)| [a, b].map(|v| v * opensh_core::units::WAKE_DATA_UNIT_F32)),
                low: SprayScales {
                    velocity: low("VelocityScale"),
                    weight: low("WeightScale"),
                    size: low("SizeScale"),
                    opacity: low("OpacityScale"),
                    life: low("LifeScale"),
                    density: low("DensityScale"),
                },
                heights: g.height.map(|h| h.map(|v| v * UNIT_METRES)),
                bitmaps,
                local: g.local,
            });
        }
        let spray = HullSpray { emitters }.sanitized();
        if spray.emitters.is_empty() {
            return None;
        }
        tracing::debug!(
            "hull spray of {dat_path}: {:?}",
            spray
                .emitters
                .iter()
                .map(|e| (e.part, e.bitmaps.len()))
                .collect::<Vec<_>>()
        );
        self.sprays.push(spray);
        self.version += 1;
        Some(opensh_render::HullSprayId((self.sprays.len() - 1) as u16))
    }

    /// The texture of material `m` (the `.val`'s own or the material library's): its name
    /// and the scene holding it.
    fn texture_ref(
        vfs: &Vfs,
        val: &Scene,
        val_path: &str,
        m: ObjectId,
    ) -> Option<(opensh_formats::scene::TextureRef, String)> {
        if let Some(t) = val.material(m).and_then(|m| m.texture.clone()) {
            return Some((t, val_path.to_string()));
        }
        let lib =
            opensh_assets::shared::scene(vfs, opensh_assets::particle_gen::MATERIAL_LIBRARY).ok();
        if let Some(t) = lib.as_deref().and_then(|l| l.material(m)?.texture.clone()) {
            return Some((t, opensh_assets::particle_gen::MATERIAL_LIBRARY.to_string()));
        }
        // Else any library file holding it (the packs' boats name materials of their
        // effect libraries: without this their stems drew untextured discs).
        let index =
            opensh_assets::unit::library_index(vfs, &mut opensh_assets::AssetCache::default());
        let path = index.material_file(m)?;
        let scene = opensh_assets::shared::scene(vfs, path).ok()?;
        let t = scene.material(m)?.texture.clone()?;
        Some((t, path.to_string()))
    }

    /// The sprite index of material `m`'s texture (registered once per texture): `val` is
    /// the scene holding the material (`val_path` its file), the material library else.
    pub fn sprite(
        &mut self,
        vfs: &Vfs,
        val: &Scene,
        val_path: &str,
        m: ObjectId,
        mode: opensh_render::SpriteAlpha,
    ) -> Option<u16> {
        let (t, path) = Self::texture_ref(vfs, val, val_path, m)?;
        let key = format!("{}:{mode:?}", t.name.to_ascii_lowercase());
        if let Some(i) = self.keys.get(&key) {
            return Some(*i);
        }
        if self.sprites.len() >= opensh_render::HULL_SPRITES {
            return None;
        }
        let asset = opensh_assets::TextureLibrary::new().resolve(
            vfs,
            &t.name,
            &path,
            t.embedded.as_deref(),
        )?;
        self.sprites.push((asset, mode));
        let i = (self.sprites.len() - 1) as u16;
        self.keys.insert(key, i);
        Some(i)
    }

    /// Adds a set of generators read elsewhere (a boat's stream set,
    /// `opensh_present::hull_streams`), its bitmaps' sprites registered with [`Self::sprite`];
    /// `None` when it has none that the renderer keeps.
    pub fn add_set(
        &mut self,
        spray: opensh_render::HullSpray,
    ) -> Option<opensh_render::HullSprayId> {
        if spray.emitters.is_empty() {
            return None;
        }
        self.sprays.push(spray);
        self.version += 1;
        Some(opensh_render::HullSprayId((self.sprays.len() - 1) as u16))
    }

    /// Hands the sprays and their textures to `renderer`.
    pub fn apply(&self, renderer: &mut opensh_render::Renderer) {
        use opensh_render::scene::{ColorSpace, TextureData};
        let data: Vec<TextureData> = self
            .sprites
            .iter()
            .map(|(t, _)| TextureData {
                label: t.name.clone(),
                width: t.width,
                height: t.height,
                pixels: t.rgba.clone(),
                color_space: ColorSpace::Srgb,
            })
            .collect();
        let sprites: Vec<(&TextureData, opensh_render::SpriteAlpha)> = data
            .iter()
            .zip(&self.sprites)
            .map(|(d, (_, mode))| (d, *mode))
            .collect();
        renderer.set_hull_sprays(self.sprays.clone(), &sprites);
        tracing::info!(
            "hull sprays: {} classes, {} textures",
            self.sprays.len(),
            self.sprites.len()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generator(z: f32, life: f32, rate: f32, direction: Vec3) -> SprayGenerator {
        SprayGenerator {
            node: None,
            position: Vec3::new(0.0, 0.0, z),
            life,
            rate,
            size: 0.3,
            direction,
            material: None,
            speed_window: None,
            height_window: None,
            low_scale: None,
        }
    }

    #[test]
    fn the_bow_group_is_the_foremost_generators() {
        let gens = [
            generator(50.0, 2.0, 500.0, Vec3::Y),
            generator(-54.7, 1.0, 1000.0, Vec3::new(0.83, 0.55, 0.0)),
            generator(-54.7, 1.0, 1000.0, Vec3::new(-0.83, 0.55, 0.0)),
            // Foam at the stem, not thrown.
            generator(-54.6, 3.0, 2000.0, Vec3::ZERO),
        ];
        let bow = bow_spray(&gens).expect("a bow");
        assert_eq!(bow.position.z, -54.7);
        assert_eq!((bow.life, bow.rate), (1.0, 2000.0));
        assert_eq!(bow.forward_of(Vec3::new(0.0, 0.0, 1.0)), 55.7);
        // Nothing ahead of the origin: no bow.
        assert!(bow_spray(&gens[..1]).is_none());
        assert!(bow_spray(&[]).is_none());
    }
}
