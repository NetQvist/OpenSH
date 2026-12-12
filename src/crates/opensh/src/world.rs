//! What is drawn: one uploaded model per distinct unit model (loaded once, with equipment
//! for the mission date), one instance per unit at its pose with its propellers turning, a
//! placeholder for torpedoes and sinking depth charges, and (debug only) surface markers over
//! submerged torpedoes and boats. The sea itself is the renderer's ocean pass (`crate::sea`).
//!
//! Poses are in the mission frame, which has the engine axes (`documentation/simulation.md`),
//! so a unit's transform is its heading/pitch/roll rotation and its position relative to the
//! frame's `f64` origin (ADR 0013). Models face −Z (bow) in the engine frame (ADR 0011).
//!
//! Each model also yields its [`HullShape`] (size, funnel outlets, bridge and UZO eye points)
//! for the effects (`crate::effects`) and the bridge cameras (`crate::view`).

use std::collections::HashMap;
use std::ops::Range;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use glam::{DVec2, DVec3, Mat4, Quat, Vec3, Vec4};
use opensh_assets::{AssetCache, Model, UnitOptions, load_unit};
use opensh_render::import::SceneImporter;
use opensh_render::primitives::cuboid;
use opensh_render::{DrawInstance, MaterialDesc, Renderer, SceneDesc, UploadedScene};
use opensh_sim::snapshot::UnitView;
use opensh_sim::{UnitId, UnitKind};
use opensh_vfs::Vfs;

use crate::interp::UnitPose;
use crate::sea::SeaGrids;
use crate::view::ViewFrame;

/// Torpedo placeholder half extents (metres): about 7 m long, 0.53 m across.
pub const TORPEDO_HALF: Vec3 = Vec3::new(0.27, 0.27, 3.6);
/// Placeholder for a unit whose model failed to load.
const FALLBACK_HALF: Vec3 = Vec3::new(4.0, 4.0, 35.0);
/// Depth charge placeholder: a drum about 0.5 m across and 0.7 m long (*our estimate* for
/// a 290 lb charge).
const DEPTH_CHARGE_HALF: Vec3 = Vec3::new(0.25, 0.35, 0.25);
/// Surface marker over a running torpedo: a pole 5 m tall (debug aid).
const TORPEDO_MARKER_HALF: Vec3 = Vec3::new(0.3, 2.5, 0.3);
/// Surface marker over a submerged boat: a pole 10 m tall (debug aid).
const BOAT_MARKER_HALF: Vec3 = Vec3::new(0.75, 5.0, 0.75);
/// Reference-point depth (metres) below which a boat gets a surface marker (at periscope
/// depth the hull is under water).
pub const MARKER_DEPTH: f64 = 4.0;
/// Shaft turns per minute per knot of a submarine. *Guess* (a medium boat's diesels turn
/// about 470 rpm at its 17 kn top speed; the data gives no shaft speed).
pub const SUB_RPM_PER_KNOT: f64 = 28.0;
/// Shaft turns per minute per knot of a surface ship. *Guess* (a slow merchant's engine
/// turns about 75 rpm at 9 kn).
pub const SHIP_RPM_PER_KNOT: f64 = 8.0;

/// Rotation of a unit pose: heading about +Y (compass sense), then pitch (bow up) and roll
/// (starboard down) about the unit's own axes.
pub fn pose_rotation(heading: f64, pitch: f64, roll: f64) -> Quat {
    Quat::from_rotation_y(-heading as f32)
        * Quat::from_rotation_x(pitch as f32)
        * Quat::from_rotation_z(-roll as f32)
}

/// Object → render transform of a pose for a frame with `origin`.
pub fn pose_transform(pose: &UnitPose, origin: DVec3) -> Mat4 {
    Mat4::from_rotation_translation(
        pose_rotation(pose.heading, pose.pitch, pose.roll),
        (pose.position - origin).as_vec3(),
    )
}

/// A model point (model space, engine frame) of a unit at `pose`, in the mission frame.
pub fn pose_point(pose: &UnitPose, local: Vec3) -> DVec3 {
    pose.position + (pose_rotation(pose.heading, pose.pitch, pose.roll) * local).as_dvec3()
}

/// What effects and cameras need of a unit model (model space, metres; engine frame: bow
/// towards −Z, waterline at y = 0 for ships).
#[derive(Debug, Clone, PartialEq)]
pub struct HullShape {
    /// Waterplane centre (x, z of the bounds centre, y = 0).
    pub centre: Vec3,
    /// Overall length (z extent).
    pub length: f32,
    /// Beam (x extent).
    pub beam: f32,
    /// Highest point (masts included).
    pub top: f32,
    /// Funnel smoke outlets (the `obj_Funnel` nodes of the unit's `.sim`); empty = none.
    pub funnels: Vec<Vec3>,
    /// The UZO mount (`DMY_UZO` node), if the model has one.
    pub uzo: Option<Vec3>,
    /// The bridge watch position (`…Watch…` mount point), if the model has one.
    pub watch: Option<Vec3>,
}

impl HullShape {
    /// From a box (placeholders): no funnels, no eye points.
    pub fn from_half_extents(half: Vec3) -> Self {
        Self {
            centre: Vec3::ZERO,
            length: 2.0 * half.z,
            beam: 2.0 * half.x,
            top: half.y,
            funnels: Vec::new(),
            uzo: None,
            watch: None,
        }
    }

    /// From a built model.
    pub fn of(model: &Model) -> Self {
        let (min, max) = model
            .bounds()
            .unwrap_or((Vec3::splat(-1.0), Vec3::splat(1.0)));
        let mount = |pred: &dyn Fn(&str) -> bool| {
            model
                .mount_points
                .iter()
                .find(|m| pred(&m.name.to_ascii_lowercase()))
                .map(|m| m.transform.w_axis.truncate())
        };
        Self {
            centre: Vec3::new(0.5 * (min.x + max.x), 0.0, 0.5 * (min.z + max.z)),
            length: (max.z - min.z).max(1.0),
            beam: (max.x - min.x).max(0.5),
            top: max.y,
            funnels: model.funnels().iter().map(|f| f.outlet).collect(),
            uzo: uzo_eye(model).or_else(|| mount(&|n| n == "dmy_uzo")),
            watch: mount(&|n| n.starts_with("dmy") && n.contains("watch")),
        }
    }
}

/// Where the eye looks through the UZO: just above the top of the UZO's geometry (the
/// drawn part of a node named `…uzo…`, not its shadow or reflection helpers) and a little
/// aft of it, so the instrument itself stays out of view. *Our placement.*
fn uzo_eye(model: &Model) -> Option<Vec3> {
    model
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| {
            let name = n.name.to_ascii_lowercase();
            name.contains("uzo") && !name.starts_with("shd_") && !name.starts_with("reflect_")
        })
        .filter_map(|(i, _)| model.subtree_bounds(i))
        .max_by(|a, b| a.1.y.total_cmp(&b.1.y))
        .map(|(min, max)| Vec3::new(0.5 * (min.x + max.x), max.y + 0.1, max.z + 0.3))
}

/// A propeller of a model: its instances in the uploaded scene and the hub it turns about.
#[derive(Debug, Clone, PartialEq)]
struct Propeller {
    instances: Range<usize>,
    /// Hub (model space): the centre of the propeller's geometry.
    hub: Vec3,
    /// +1 or −1: the port screw of a twin-screw ship turns the other way.
    sense: f32,
}

/// Propeller parts of a model: parts under a node whose name contains `propeller` (the
/// stock models' screws, e.g. `…_propeller_L`/`_R`; `aud_…` sound anchors have no parts).
fn propellers(model: &Model, parts: &[Range<usize>]) -> Vec<Propeller> {
    let mut out = Vec::new();
    for (i, node) in model.nodes.iter().enumerate() {
        let name = node.name.to_ascii_lowercase();
        if !name.contains("propeller") || name.starts_with("aud_") {
            continue;
        }
        let Some((min, max)) = model.subtree_bounds(i) else {
            continue;
        };
        let hub = 0.5 * (min + max);
        let sense = if name.ends_with("_l") { -1.0 } else { 1.0 };
        for (p, range) in model.parts.iter().zip(parts) {
            if model.is_descendant(p.node, i) && !range.is_empty() {
                out.push(Propeller {
                    instances: range.clone(),
                    hub,
                    sense,
                });
            }
        }
    }
    out
}

/// A model ready to draw.
#[derive(Debug)]
struct LoadedModel {
    scene: UploadedScene,
    shape: HullShape,
    propellers: Vec<Propeller>,
}

/// Shaft angles of every unit's propellers, advanced with simulation time.
#[derive(Debug, Clone, Default)]
pub struct PropellerPhases {
    angles: HashMap<UnitId, f64>,
}

impl PropellerPhases {
    /// Shaft speed in turns per second for a unit (negative = astern): from its speed
    /// through the water (the simulation publishes no shaft speed).
    pub fn turns_per_second(unit: &UnitView) -> f64 {
        let knots = unit.speed * crate::session::MS_TO_KNOTS;
        let rpm_per_knot = match unit.kind {
            UnitKind::Submarine => SUB_RPM_PER_KNOT,
            UnitKind::Ship => SHIP_RPM_PER_KNOT,
            UnitKind::Torpedo | UnitKind::Aircraft => 0.0,
        };
        if unit.alive {
            knots * rpm_per_knot / 60.0
        } else {
            0.0
        }
    }

    /// Turns every unit's shafts by `seconds` of simulation time at its current speed.
    pub fn advance(&mut self, units: &[UnitView], seconds: f64) {
        if !(seconds.is_finite() && seconds > 0.0) {
            return;
        }
        for u in units {
            let turns = Self::turns_per_second(u) * seconds;
            if turns != 0.0 {
                let a = self.angles.entry(u.id).or_insert(0.0);
                *a = (*a + turns * std::f64::consts::TAU).rem_euclid(std::f64::consts::TAU);
            }
        }
    }

    /// The shaft angle of a unit (radians).
    pub fn angle(&self, id: UnitId) -> f32 {
        self.angles.get(&id).copied().unwrap_or(0.0) as f32
    }
}

/// Per-frame drawing options.
#[derive(Debug, Clone, Copy)]
pub struct DrawOptions<'a> {
    /// The debug surface markers over submerged boats and running torpedoes.
    pub markers: bool,
    /// Propeller angles.
    pub propellers: &'a PropellerPhases,
    /// Depth charges sinking in the water (mission frame).
    pub depth_charges: &'a [DVec3],
}

/// Loads unit models and builds the draw list.
#[derive(Debug)]
pub struct World {
    /// Model per `.dat` path; `None` when loading failed (the placeholder is drawn).
    models: HashMap<String, Option<LoadedModel>>,
    torpedo: UploadedScene,
    fallback: UploadedScene,
    depth_charge: UploadedScene,
    torpedo_marker: UploadedScene,
    boat_marker: UploadedScene,
    cache: AssetCache,
    options: UnitOptions,
}

fn placeholder(label: &str, half: Vec3, color: Vec4) -> SceneDesc {
    let mut scene = SceneDesc::default();
    let mut mesh = cuboid(half);
    mesh.label = label.into();
    let mesh = scene.add_mesh(mesh);
    let material = scene.add_material(MaterialDesc {
        label: label.into(),
        base_color_factor: color,
        roughness: 0.4,
        metallic: 0.3,
        ..MaterialDesc::default()
    });
    scene.add_instance(mesh, material, Mat4::IDENTITY);
    scene
}

/// Builds a unit model (equipment mounted per `options`) as a render scene, with its hull
/// shape and the instance ranges of its parts.
fn load_model(
    vfs: &Vfs,
    cache: &mut AssetCache,
    path: &str,
    options: &UnitOptions,
) -> Result<(SceneDesc, HullShape, Vec<Propeller>)> {
    let start = Instant::now();
    let model = load_unit(vfs, cache, path, options).with_context(|| format!("loading {path}"))?;
    if model.parts.is_empty() {
        bail!("{path} has no visible geometry");
    }
    let mut importer = SceneImporter::new();
    let placed = importer.add_model(&model, Mat4::IDENTITY);
    let scene = importer.finish();
    let shape = HullShape::of(&model);
    let props = propellers(&model, &placed.parts);
    tracing::info!(
        "loaded {path}: {} parts, {} triangles, {} propeller part(s), {} funnel(s), UZO {:?}, watch {:?} in {:.2?}",
        model.parts.len(),
        model.triangle_count(),
        props.len(),
        shape.funnels.len(),
        shape.uzo,
        shape.watch,
        start.elapsed()
    );
    Ok((scene, shape, props))
}

fn push_scene(out: &mut Vec<DrawInstance>, scene: &UploadedScene, transform: Mat4) {
    out.extend(scene.instances.iter().map(|i| DrawInstance {
        transform: transform * i.transform,
        ..*i
    }));
}

impl World {
    /// Uploads the placeholders and markers. `date` (`YYYYMMDD`) selects unit equipment.
    pub fn new(renderer: &mut Renderer, date: u32) -> Result<Self> {
        let mut up = |label: &str, half: Vec3, color: Vec4| {
            renderer.upload_scene(&placeholder(label, half, color))
        };
        Ok(Self {
            models: HashMap::new(),
            torpedo: up(
                "torpedo placeholder",
                TORPEDO_HALF,
                Vec4::new(0.25, 0.27, 0.28, 1.0),
            )?,
            fallback: up(
                "missing model",
                FALLBACK_HALF,
                Vec4::new(0.6, 0.2, 0.6, 1.0),
            )?,
            depth_charge: up(
                "depth charge placeholder",
                DEPTH_CHARGE_HALF,
                Vec4::new(0.12, 0.13, 0.12, 1.0),
            )?,
            torpedo_marker: up(
                "torpedo marker",
                TORPEDO_MARKER_HALF,
                Vec4::new(1.0, 0.45, 0.05, 1.0),
            )?,
            boat_marker: up(
                "submerged boat marker",
                BOAT_MARKER_HALF,
                Vec4::new(1.0, 0.85, 0.1, 1.0),
            )?,
            cache: AssetCache::new(),
            options: UnitOptions {
                date: Some(date),
                ..UnitOptions::default()
            },
        })
    }

    /// Loads and uploads every model of `units` not loaded yet (torpedoes use the
    /// placeholder). Failures are logged once and drawn as a placeholder.
    pub fn prepare(&mut self, renderer: &mut Renderer, vfs: &Vfs, units: &[UnitView]) {
        for u in units {
            if self.is_prepared(u) {
                continue;
            }
            let loaded = load_model(vfs, &mut self.cache, &u.model, &self.options).and_then(
                |(desc, shape, propellers)| {
                    Ok(LoadedModel {
                        scene: renderer.upload_scene(&desc)?,
                        shape,
                        propellers,
                    })
                },
            );
            let entry = match loaded {
                Ok(m) => Some(m),
                Err(e) => {
                    tracing::warn!("{e:#}; drawing a placeholder");
                    None
                }
            };
            self.models.insert(u.model.clone(), entry);
        }
        let missing = self.cache.textures.missing();
        if !missing.is_empty() {
            tracing::debug!("missing textures: {missing:?}");
        }
    }

    /// True when `unit` needs no model loading (loaded or failed before, or drawn without
    /// a model); the loading screen prepares the others one by one.
    pub fn is_prepared(&self, unit: &UnitView) -> bool {
        unit.kind == UnitKind::Torpedo
            || unit.removed
            || unit.model.is_empty()
            || self.models.contains_key(&unit.model)
    }

    /// Distinct models of `units` still to load.
    pub fn models_to_load(&self, units: &[UnitView]) -> usize {
        let mut models: Vec<&str> = units
            .iter()
            .filter(|u| !self.is_prepared(u))
            .map(|u| u.model.as_str())
            .collect();
        models.sort_unstable();
        models.dedup();
        models.len()
    }

    /// Frees everything this world uploaded (a mission ends).
    pub fn release(self, renderer: &mut Renderer) {
        for m in self.models.into_values().flatten() {
            renderer.release_scene(m.scene);
        }
        for s in [
            self.torpedo,
            self.fallback,
            self.depth_charge,
            self.torpedo_marker,
            self.boat_marker,
        ] {
            renderer.release_scene(s);
        }
    }

    /// Number of distinct models loaded successfully.
    pub fn model_count(&self) -> usize {
        self.models.values().filter(|m| m.is_some()).count()
    }

    /// The hull shape of a unit: its model's, or the placeholder's.
    pub fn shape(&self, unit: &UnitView) -> HullShape {
        match unit.kind {
            UnitKind::Torpedo => HullShape::from_half_extents(TORPEDO_HALF),
            _ => match self.models.get(&unit.model) {
                Some(Some(m)) => m.shape.clone(),
                _ => HullShape::from_half_extents(FALLBACK_HALF),
            },
        }
    }

    /// The draw list for a frame: every unit of `units` at its pose in `poses` (live
    /// torpedoes only; ships stay as wrecks) with its propellers at their angle, the sinking
    /// depth charges, and with `options.markers` a marker pole standing on the waves of
    /// `sea` (flat sea level without) over every running torpedo and every live submarine
    /// deeper than [`MARKER_DEPTH`].
    pub fn draw_list(
        &self,
        units: &[UnitView],
        poses: &[UnitPose],
        frame: &ViewFrame,
        sea: Option<&SeaGrids>,
        options: &DrawOptions<'_>,
        out: &mut Vec<DrawInstance>,
    ) {
        out.clear();
        for pose in poses {
            let Some(unit) = units.get(pose.id.index()).filter(|u| u.id == pose.id) else {
                continue;
            };
            // Removed units (campaign traffic streamed out) are gone.
            if frame.hidden == Some(unit.id) || unit.removed {
                continue;
            }
            let transform = pose_transform(pose, frame.origin);
            match unit.kind {
                UnitKind::Torpedo if !unit.alive => continue,
                UnitKind::Torpedo => push_scene(out, &self.torpedo, transform),
                _ => match self.models.get(&unit.model) {
                    Some(Some(m)) => {
                        let first = out.len();
                        push_scene(out, &m.scene, transform);
                        let angle = options.propellers.angle(unit.id);
                        for p in &m.propellers {
                            // Turn about the hub around the shaft (the model's Z axis).
                            let spin = Mat4::from_translation(p.hub)
                                * Mat4::from_rotation_z(angle * p.sense)
                                * Mat4::from_translation(-p.hub);
                            for i in p.instances.clone() {
                                if let (Some(d), Some(rest)) =
                                    (out.get_mut(first + i), m.scene.instances.get(i))
                                {
                                    d.transform = transform * spin * rest.transform;
                                }
                            }
                        }
                    }
                    _ => push_scene(out, &self.fallback, transform),
                },
            }
            if !options.markers {
                continue;
            }
            let marker = match unit.kind {
                UnitKind::Torpedo if pose.position.y < 0.0 => {
                    Some((&self.torpedo_marker, TORPEDO_MARKER_HALF.y))
                }
                UnitKind::Submarine if unit.alive && pose.position.y < -MARKER_DEPTH => {
                    Some((&self.boat_marker, BOAT_MARKER_HALF.y))
                }
                _ => None,
            };
            if let Some((scene, half_height)) = marker {
                let wave = sea.map_or(0.0, |s| {
                    s.height(DVec2::new(pose.position.x, pose.position.z))
                });
                // A third of the pole below the local surface.
                let foot = DVec3::new(
                    pose.position.x,
                    wave + f64::from(half_height) / 3.0,
                    pose.position.z,
                );
                push_scene(
                    out,
                    scene,
                    Mat4::from_translation((foot - frame.origin).as_vec3()),
                );
            }
        }
        for &p in options.depth_charges {
            push_scene(
                out,
                &self.depth_charge,
                Mat4::from_translation((p - frame.origin).as_vec3()),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_turns_the_bow() {
        // Bow is −Z in the model; heading 90° (east) points it to +X.
        let bow = pose_rotation(90f64.to_radians(), 0.0, 0.0) * Vec3::NEG_Z;
        assert!((bow - Vec3::X).length() < 1e-6, "{bow}");
        let up = pose_rotation(0.0, 10f64.to_radians(), 0.0) * Vec3::NEG_Z;
        assert!(up.y > 0.1, "bow up: {up}");
        let starboard = pose_rotation(0.0, 0.0, 10f64.to_radians()) * Vec3::X;
        assert!(starboard.y < -0.1, "starboard down: {starboard}");
    }

    #[test]
    fn transforms_are_origin_relative() {
        let pose = UnitPose {
            id: UnitId(0),
            position: DVec3::new(2.0e7 + 0.25, 0.0, 0.0),
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
        };
        let m = pose_transform(&pose, DVec3::new(2.0e7, 0.0, 0.0));
        assert_eq!(m.w_axis.x, 0.25);
        let bow = pose_point(
            &UnitPose {
                heading: 90f64.to_radians(),
                ..pose
            },
            Vec3::new(0.0, 0.0, -10.0),
        );
        assert!((bow - pose.position - DVec3::new(10.0, 0.0, 0.0)).length() < 1e-5);
    }

    #[test]
    fn propellers_turn_with_speed_and_direction() {
        let mut u = UnitView {
            id: UnitId(3),
            kind: UnitKind::Submarine,
            side: opensh_sim::Side::Axis,
            name: String::new(),
            class: String::new(),
            model: String::new(),
            position: DVec3::ZERO,
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
            speed: 0.0,
            alive: true,
            integrity: 1.0,
            ..UnitView::default()
        };
        let mut p = PropellerPhases::default();
        p.advance(std::slice::from_ref(&u), 1.0);
        assert_eq!(p.angle(u.id), 0.0, "stopped");
        u.speed = 10.0 / crate::session::MS_TO_KNOTS;
        let tps = PropellerPhases::turns_per_second(&u);
        assert!((tps - 10.0 * SUB_RPM_PER_KNOT / 60.0).abs() < 1e-9);
        p.advance(std::slice::from_ref(&u), 0.01);
        assert!(p.angle(u.id) > 0.0);
        u.speed = -u.speed;
        assert!(PropellerPhases::turns_per_second(&u) < 0.0, "astern");
    }
}
