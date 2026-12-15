//! A ship's spray generators from the data: the `FastParticleGenerator`s of its `.val` with
//! the places of the nodes they sit on (in the same-name `.dat`, or in the `.val` itself in
//! some mod files; `notes/formats/val.md`, "Spray generators"), and the bow's among them for
//! the renderer's bow spray bursts (`documentation/rendering/effects/wakes.md`, "Bow spray").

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
        }
    }

    /// How far (m) the stem's generators lie ahead of the model-frame point `centre` (the
    /// bow is towards −z).
    pub fn forward_of(&self, centre: Vec3) -> f32 {
        centre.z - self.position.z
    }
}

/// The bow's spray of `gens`: the foremost generator (the least z), if it lies ahead of the
/// model's origin, with every generator within [`BOW_GROUP`] of it (the stem's port,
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
