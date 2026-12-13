//! What is drawn: one uploaded model per distinct unit model (loaded once, with equipment
//! for the mission date), one instance per unit at its pose with its propellers turning
//! and its rudders and diving planes at their simulated angles ([`surfaces`]),
//! the weapons' own models from the library ([`weapons`]: running torpedoes with their
//! screws turning, sinking depth charges and hedgehog bombs, falling aircraft stores; a
//! placeholder only where a model fails to load), and (debug only) surface markers over
//! submerged torpedoes and boats. The sea itself is the renderer's ocean pass (`crate::sea`).
//!
//! Ship models also carry their hidden hull halves (`opensh_app::sinking::load_halves`): a
//! ship broken in two (`crate::sinking`) shows the halves instead of the whole hull, every
//! part following the half it hangs under. The debris library's pieces float where the
//! renderer's debris poses put them.
//!
//! Poses are in the mission frame, which has the engine axes (`documentation/simulation/README.md`),
//! so a unit's transform is its heading/pitch/roll rotation and its position relative to the
//! frame's `f64` origin (ADR 0013). Models face −Z (bow) in the engine frame (ADR 0011).
//!
//! Each model also yields its [`HullShape`] (size, funnel outlets, bridge and UZO eye points)
//! for the effects (`crate::effects`) and the bridge cameras (`crate::view`).

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use glam::{DVec2, DVec3, Mat4, Quat, Vec3, Vec4};
use opensh_app::sinking::{
    DataSprite, apply_sprites, break_z, data_sprites, debris_models, load_halves, node_transforms,
};
use opensh_assets::{AssetCache, Model, UnitOptions, load_unit};
use opensh_render::import::SceneImporter;
use opensh_render::primitives::cuboid;
use opensh_render::sinking::{DebrisPiece, HullHalf};
use opensh_render::{DrawInstance, MaterialDesc, PropDisc, Renderer, SceneDesc, UploadedScene};
use opensh_sim::snapshot::UnitView;
use opensh_sim::{UnitId, UnitKind};
use opensh_vfs::Vfs;

use crate::interp::UnitPose;
use crate::sea::SeaGrids;
use crate::sinking::{ShipsBuffers, SinkModel};
use crate::view::ViewFrame;

pub mod crew;
pub mod doors;
pub mod guns;
pub mod masts;
pub mod surfaces;
pub mod weapons;

pub use weapons::{WeaponKind, WeaponPose, weapon_poses};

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
/// Propeller turns per second of a flying aircraft. *Guess* (the era's propellers turned
/// about 1,200-1,500 rpm behind the reduction gear; the data gives none).
pub const AIRCRAFT_PROP_TURNS: f64 = 22.0;
/// Shaft turns per minute per knot of a running torpedo. *Guess* (about 1,500 rpm at
/// 44 kn; the data gives no shaft speed).
pub const TORPEDO_RPM_PER_KNOT: f64 = 34.0;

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
    /// Lowest point (the keel of a ship, below the waterline).
    pub bottom: f32,
    /// Funnel smoke outlets (the `obj_Funnel` nodes of the unit's `.sim`); empty = none.
    pub funnels: Vec<Vec3>,
    /// The UZO mount (`DMY_UZO` node), if the model has one.
    pub uzo: Option<Vec3>,
    /// The bridge watch position (`…Watch…` mount point), if the model has one.
    pub watch: Option<Vec3>,
    /// The surfaced stations' eyes (bridge, deck gun, flak; [`crate::station_eye`]).
    pub stations: crate::station_eye::StationEyes,
}

impl HullShape {
    /// From a box (placeholders): no funnels, no eye points.
    pub fn from_half_extents(half: Vec3) -> Self {
        Self {
            centre: Vec3::ZERO,
            length: 2.0 * half.z,
            beam: 2.0 * half.x,
            top: half.y,
            bottom: -half.y,
            funnels: Vec::new(),
            uzo: None,
            watch: None,
            stations: Default::default(),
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
            bottom: min.y,
            funnels: model.funnels().iter().map(|f| f.outlet).collect(),
            uzo: uzo_eye(model).or_else(|| mount(&|n| n == "dmy_uzo")),
            watch: mount(&|n| n.starts_with("dmy") && n.contains("watch")),
            stations: crate::station_eye::StationEyes::of(model),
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

/// A propeller of a model: its instances in the uploaded scene and the hub and shaft it
/// turns about.
#[derive(Debug, Clone, PartialEq)]
struct Propeller {
    instances: Range<usize>,
    /// Hub (model space).
    hub: Vec3,
    /// Shaft axis (model space, unit, pointing aft).
    axis: Vec3,
    /// Blade length (m).
    radius: f32,
    /// +1 or −1: the port screw of a twin-screw ship turns the other way.
    sense: f32,
}

/// A propeller node's turning geometry in model space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PropellerAxis {
    /// Node index.
    pub node: usize,
    /// Hub: the node's origin (the stock screws are pivoted at their hub), else the centroid
    /// of its vertices.
    pub hub: Vec3,
    /// Shaft axis: the node's Z axis, pointing aft (+Z); the stock boats' shafts are toed
    /// out by about 3°, some ships' inclined by about 3.6°. Aircraft (`helix`): model Z.
    pub axis: Vec3,
    /// Blade radius (m): the farthest vertex from the shaft line.
    pub radius: f32,
    /// +1 / −1 (port screw `…_l` / `… l` / `…_L0…`: −1).
    pub sense: f32,
    /// The centre of the node's bounding box (the pivot OpenSH used before; it lies off
    /// the hub because the node includes the shaft and the blades are not symmetric).
    pub bounds_centre: Vec3,
}

/// A node name for matching: lower case, trimmed, spaces as `_`.
fn propeller_name(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace(' ', "_")
}

fn is_propeller_node(name: &str) -> bool {
    (name.contains("propeller") || name.contains("helix")) && !name.starts_with("aud_")
}

/// The propeller nodes of a model with their hub and shaft axis: nodes whose name contains
/// `propeller` (the stock screws, e.g. `…_propeller_L`/`_R`, `…_PROPELLER L`; `aud_…`
/// sound anchors excluded) or `helix` (aircraft: the drawn blur disc `…fake_helix…`).
/// A matching node with a matching node below it (a shaft bracket such as
/// `…_sup_propellerL` holding `…_propeller_L`) is not a screw and is skipped.
pub fn propeller_axes(model: &Model) -> Vec<PropellerAxis> {
    let names: Vec<String> = model
        .nodes
        .iter()
        .map(|n| propeller_name(&n.name))
        .collect();
    let matching: Vec<usize> = (0..model.nodes.len())
        .filter(|&i| is_propeller_node(&names[i]))
        .collect();
    let mut out = Vec::new();
    for &i in &matching {
        if matching
            .iter()
            .any(|&j| j != i && model.is_descendant(j, i))
        {
            continue;
        }
        let Some((min, max)) = model.subtree_bounds(i) else {
            continue;
        };
        let name = &names[i];
        let mut pts: Vec<Vec3> = Vec::new();
        let mut own: Option<Mat4> = None;
        for p in model
            .parts
            .iter()
            .filter(|p| model.is_descendant(p.node, i))
        {
            if p.node == i {
                own = Some(p.transform);
            }
            pts.extend(
                p.mesh
                    .positions
                    .iter()
                    .map(|&v| p.transform.transform_point3(v)),
            );
        }
        if pts.is_empty() {
            continue;
        }
        let centroid = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
        let aircraft = name.contains("helix");
        let (hub, axis) = match own {
            Some(m) if !aircraft => {
                let z = m.z_axis.truncate().normalize_or_zero();
                let z = if z == Vec3::ZERO {
                    Vec3::Z
                } else if z.z < 0.0 {
                    -z
                } else {
                    z
                };
                (m.w_axis.truncate(), z)
            }
            _ if aircraft => (0.5 * (min + max), Vec3::Z),
            _ => (centroid, Vec3::Z),
        };
        let radius = pts
            .iter()
            .map(|p| (*p - hub).reject_from_normalized(axis).length())
            .fold(0.0, f32::max);
        let sense = if name.ends_with("_l") || name.contains("_l0") {
            -1.0
        } else {
            1.0
        };
        out.push(PropellerAxis {
            node: i,
            hub,
            axis,
            radius,
            sense,
            bounds_centre: 0.5 * (min + max),
        });
    }
    out
}

/// Propeller parts of a model ([`propeller_axes`]) with their scene instances. With
/// `contra` (a torpedo's two screws on one shaft) both turn about the body's axis: model Z
/// through the centre of the model's bounds across (the torpedo screws' node origins lie
/// off the shaft, `notes/content/units/weapon-models.md`), at the screw's own bounds' centre
/// along; a screw whose node name ends in `2` (`…_propeller02`) turns the other way.
fn propellers(model: &Model, parts: &[Range<usize>], contra: bool) -> Vec<Propeller> {
    let mut out = Vec::new();
    let body = model
        .bounds()
        .map_or(Vec3::ZERO, |(lo, hi)| 0.5 * (lo + hi));
    for a in propeller_axes(model) {
        let (hub, axis, sense) = if contra {
            let second = model.nodes[a.node].name.trim_end().ends_with('2');
            let hub = Vec3::new(body.x, body.y, a.bounds_centre.z);
            (hub, Vec3::Z, if second { -1.0 } else { 1.0 })
        } else {
            (a.hub, a.axis, a.sense)
        };
        for (p, range) in model.parts.iter().zip(parts) {
            if model.is_descendant(p.node, a.node) && !range.is_empty() {
                out.push(Propeller {
                    instances: range.clone(),
                    hub,
                    axis,
                    radius: a.radius,
                    sense,
                });
            }
        }
    }
    out
}

/// The turn of a propeller by `angle` (radians) about its shaft through the hub.
fn propeller_spin(hub: Vec3, axis: Vec3, angle: f32) -> Mat4 {
    Mat4::from_translation(hub) * Mat4::from_axis_angle(axis, angle) * Mat4::from_translation(-hub)
}

/// What a scene instance is to a sinking ship.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Role {
    /// The whole hull: hidden when the ship is in two.
    WholeHull,
    /// A hull half: shown only when the ship is in two.
    Half(HullHalf),
    /// Anything else: follows its half when broken (the half it hangs under, else the one
    /// its origin's z lies in).
    Body { half: Option<HullHalf>, z: f32 },
}

/// A model ready to draw.
#[derive(Debug)]
struct LoadedModel {
    scene: UploadedScene,
    shape: HullShape,
    propellers: Vec<Propeller>,
    /// Gun mounts that train and elevate.
    guns: Vec<guns::GunRig>,
    /// Periscope masts that rise and lower.
    masts: Vec<masts::MastRig>,
    /// Rudders and diving planes that turn.
    surfaces: Vec<surfaces::SurfaceRig>,
    /// Torpedo-tube doors that open ([`doors`]).
    doors: Vec<doors::DoorRig>,
    /// Per scene instance (empty: every instance is drawn as is).
    roles: Vec<Role>,
    sink: SinkModel,
    /// Crew sockets of the model ([`crew`]).
    crew: Arc<crew::CrewSockets>,
}

/// A loaded model before upload.
struct BuiltModel {
    scene: SceneDesc,
    shape: HullShape,
    propellers: Vec<Propeller>,
    guns: Vec<guns::GunRig>,
    masts: Vec<masts::MastRig>,
    surfaces: Vec<surfaces::SurfaceRig>,
    doors: Vec<doors::DoorRig>,
    roles: Vec<Role>,
    sink: SinkModel,
    crew: Arc<crew::CrewSockets>,
}

/// Screw load at a steady speed (0..1, the renderer's wash scale).
pub const SCREW_LOAD_STEADY: f32 = 0.3;
/// Acceleration (m/s²) that drives the screw load to 1. *Our choice*.
const SCREW_LOAD_ACCEL: f64 = 0.15;
/// Seconds over which a raised load falls back. *Our choice*.
const SCREW_LOAD_DECAY: f64 = 4.0;
/// Screws farther than this from the camera get no wash (m). *Our choice*.
const SCREW_WASH_RANGE: f64 = 1500.0;
/// Unit models load when a unit comes within this horizontal distance of the focus (the
/// camera), m. *Our choice*: beyond the clearest weather's visibility (20 km) with a margin a
/// ship at 20 kn needs over 15 game minutes to cross (`documentation/architecture.md`,
/// "Memory").
pub const MODEL_LOAD_RANGE: f64 = 30_000.0;
/// A model is released when no unit using it is within this distance of the focus, m
/// (hysteresis over [`MODEL_LOAD_RANGE`]). *Our choice*.
pub const MODEL_KEEP_RANGE: f64 = 40_000.0;

/// Shaft angles of every unit's propellers, advanced with simulation time, and how hard
/// each unit's screws work (from its acceleration).
#[derive(Debug, Clone, Default)]
pub struct PropellerPhases {
    angles: HashMap<UnitId, f64>,
    /// Last speed (m/s) and the screw load.
    loads: HashMap<UnitId, (f64, f32)>,
}

impl PropellerPhases {
    /// Shaft speed in turns per second for a unit (negative = astern): from its speed
    /// through the water (the simulation publishes no shaft speed).
    pub fn turns_per_second(unit: &UnitView) -> f64 {
        let knots = unit.speed * crate::session::MS_TO_KNOTS;
        let rpm_per_knot = match unit.kind {
            UnitKind::Submarine => SUB_RPM_PER_KNOT,
            UnitKind::Ship => SHIP_RPM_PER_KNOT,
            UnitKind::Torpedo => TORPEDO_RPM_PER_KNOT,
            UnitKind::Aircraft => {
                return if unit.alive { AIRCRAFT_PROP_TURNS } else { 0.0 };
            }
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
            // Load: steady 0.3, raised at once by acceleration or deceleration, falling
            // back over a few seconds (an order change works the screws hard).
            let (last, load) = self
                .loads
                .entry(u.id)
                .or_insert((u.speed, SCREW_LOAD_STEADY));
            let accel = ((u.speed - *last) / seconds).abs();
            let target = SCREW_LOAD_STEADY
                + (1.0 - SCREW_LOAD_STEADY) * (accel / SCREW_LOAD_ACCEL).min(1.0) as f32;
            let fall = (-(seconds / SCREW_LOAD_DECAY)).exp() as f32;
            *load = target.max(SCREW_LOAD_STEADY + (*load - SCREW_LOAD_STEADY) * fall);
            *last = u.speed;
        }
    }

    /// How hard a unit's screws work (0..1; [`SCREW_LOAD_STEADY`] when unknown).
    pub fn load(&self, id: UnitId) -> f32 {
        self.loads.get(&id).map_or(SCREW_LOAD_STEADY, |l| l.1)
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
    /// Weapons outside the unit table: charges sinking, stores falling ([`weapon_poses`]).
    pub weapons: &'a [WeaponPose<'a>],
    /// Damaged and sinking ships (broken ones show their halves).
    pub ships: Option<&'a ShipsBuffers>,
    /// Debris pieces (render frame), lifted onto the waves of the sea.
    pub debris: &'a [DebrisPiece],
    /// The gun mounts' lays ([`guns::GunAims`]; `None`: guns at rest).
    pub guns: Option<&'a guns::GunAims>,
}

/// Loads unit models and builds the draw list.
#[derive(Debug)]
pub struct World {
    /// Model per `.dat` path; `None` when loading failed (the placeholder is drawn).
    models: HashMap<String, Option<LoadedModel>>,
    /// Weapon models by [`torpedo_key`] / [`weapon_key`]; `None` when loading failed.
    weapons: HashMap<String, Option<LoadedModel>>,
    torpedo: UploadedScene,
    fallback: UploadedScene,
    depth_charge: UploadedScene,
    torpedo_marker: UploadedScene,
    boat_marker: UploadedScene,
    /// The debris library's pieces (loaded with the first ship).
    debris: Option<Vec<UploadedScene>>,
    /// The data's particle sprites (handed to the renderer with the debris).
    sprites: Vec<DataSprite>,
    cache: AssetCache,
    options: UnitOptions,
    /// Where models stream around (mission frame); `None`: every unit's model loads.
    focus: Option<DVec3>,
    /// Hull shape and sinking setup of models released for distance (kept: small, and the
    /// effects of far units still use them).
    released: HashMap<String, (HullShape, SinkModel)>,
    /// Mines, net panels and survivors (`crate::hazards`).
    hazards: crate::hazards::HazardModels,
    /// The land defences' models (`crate::land::SiteModels`).
    land_sites: crate::land::SiteModels,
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
/// shape, propellers and, for a model with hull halves, the halves appended to the scene
/// and every instance's role in a break.
fn load_model(
    vfs: &Vfs,
    cache: &mut AssetCache,
    path: &str,
    options: &UnitOptions,
) -> Result<BuiltModel> {
    let start = Instant::now();
    let mut model =
        load_unit(vfs, cache, path, options).with_context(|| format!("loading {path}"))?;
    if model.parts.is_empty() {
        bail!("{path} has no visible geometry");
    }
    // The tube doors, their shutters shaded like the hull round them.
    let system = opensh_assets::torpedo_system(vfs, cache, path);
    let tube_doors = opensh_assets::tube_doors(vfs, cache, path, &model, &system);
    opensh_assets::shade_shutters_as_hull(&mut model, &tube_doors);
    let mut importer = SceneImporter::new();
    let placed = importer.add_model(&model, Mat4::IDENTITY);
    let shape = HullShape::of(&model);
    let props = propellers(&model, &placed.parts, false);
    let gun_rigs = guns::GunRig::of(&model, &placed.parts);
    let mast_rigs = masts::MastRig::of(&model, &placed.parts);
    let names = opensh_assets::surface_names(vfs, cache, path);
    let surface_rigs = surfaces::SurfaceRig::of(&model, &names, &placed.parts);
    let door_rigs = doors::DoorRig::of(&model, tube_doors, &placed.parts);
    let mut roles = Vec::new();
    let mut sink = SinkModel {
        break_z: shape.centre.z,
        has_halves: false,
    };
    if let Some((whole, halves)) = load_halves(vfs, cache, path, &model) {
        let world = node_transforms(&model);
        let half_node = |h: HullHalf| halves.iter().find(|(k, _)| *k == h).map(|(_, p)| p.node);
        for (part, range) in model.parts.iter().zip(&placed.parts) {
            let role = if part.node == whole {
                Role::WholeHull
            } else {
                let half = [HullHalf::Fore, HullHalf::Aft]
                    .into_iter()
                    .find(|&h| half_node(h).is_some_and(|n| model.is_descendant(part.node, n)));
                Role::Body {
                    half,
                    z: world[part.node].w_axis.z,
                }
            };
            roles.extend(std::iter::repeat_n(role, range.len()));
        }
        let halves_model = Model {
            parts: halves.iter().map(|(_, p)| p.clone()).collect(),
            materials: model.materials.clone(),
            ..Model::default()
        };
        let placed = importer.add_model(&halves_model, Mat4::IDENTITY);
        for ((h, _), range) in halves.iter().zip(&placed.parts) {
            roles.extend(std::iter::repeat_n(Role::Half(*h), range.len()));
        }
        sink = SinkModel {
            break_z: break_z(&halves).unwrap_or(shape.centre.z),
            has_halves: true,
        };
    }
    let scene = importer.finish();
    let texture_bytes: usize = scene.textures.iter().map(|t| t.pixels.len()).sum();
    tracing::info!(
        "loaded {path}: {} parts, {} triangles, {} textures ({:.1} MB), {} propeller part(s), {} funnel(s), UZO {:?}, watch {:?}, hull halves {} in {:.2?}",
        model.parts.len(),
        model.triangle_count(),
        scene.textures.len(),
        texture_bytes as f64 / 1e6,
        props.len(),
        shape.funnels.len(),
        shape.uzo,
        shape.watch,
        if sink.has_halves { "yes" } else { "no" },
        start.elapsed()
    );
    Ok(BuiltModel {
        scene,
        shape,
        propellers: props,
        guns: gun_rigs,
        masts: mast_rigs,
        surfaces: surface_rigs,
        doors: door_rigs,
        roles,
        sink,
        crew: Arc::new(crew::CrewSockets::of(&model)),
    })
}

/// Builds a weapon model cut out of its library ([`weapons`]) as a render scene with its
/// shape and propellers (a torpedo's two screws turn against each other).
fn build_weapon(model: &Model, label: &str, start: Instant) -> BuiltModel {
    let mut importer = SceneImporter::new();
    let placed = importer.add_model(model, Mat4::IDENTITY);
    let shape = HullShape::of(model);
    let props = propellers(model, &placed.parts, true);
    tracing::info!(
        "loaded {label}: {} parts, {} triangles, {} propeller part(s), length {:.2} m in {:.2?}",
        model.parts.len(),
        model.triangle_count(),
        props.len(),
        shape.length,
        start.elapsed()
    );
    BuiltModel {
        scene: importer.finish(),
        sink: SinkModel {
            break_z: shape.centre.z,
            has_halves: false,
        },
        shape,
        propellers: props,
        guns: Vec::new(),
        masts: Vec::new(),
        surfaces: Vec::new(),
        doors: Vec::new(),
        roles: Vec::new(),
        crew: Arc::default(),
    }
}

/// Uploads a built model.
fn upload(renderer: &mut Renderer, m: BuiltModel) -> Result<LoadedModel> {
    Ok(LoadedModel {
        scene: renderer.upload_scene(&m.scene)?,
        shape: m.shape,
        propellers: m.propellers,
        guns: m.guns,
        masts: m.masts,
        surfaces: m.surfaces,
        doors: m.doors,
        roles: m.roles,
        sink: m.sink,
        crew: m.crew,
    })
}

/// A unit model built on a worker thread, waiting for its upload ([`World::add_prepared`]).
pub struct PreparedModel {
    path: String,
    built: Result<BuiltModel>,
}

impl std::fmt::Debug for PreparedModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparedModel")
            .field("path", &self.path)
            .field("ok", &self.built.is_ok())
            .finish()
    }
}

impl PreparedModel {
    /// Builds the unit model at `path` with the equipment of `date` (`YYYYMMDD`) without
    /// the GPU: the CPU half of [`World::prepare`], for a worker thread.
    pub fn build(vfs: &Vfs, cache: &mut AssetCache, path: &str, date: u32) -> Self {
        let options = UnitOptions {
            date: Some(date),
            ..UnitOptions::default()
        };
        PreparedModel {
            path: path.to_string(),
            built: load_model(vfs, cache, path, &options),
        }
    }
}

/// The weapon-model key of a torpedo unit (its library file and class).
fn torpedo_key(unit: &UnitView) -> String {
    format!("torpedo:{}#{}", unit.model, unit.class)
}

/// The weapon-model key of a charge or store.
fn weapon_key(name: &str) -> String {
    format!("store:{}", name.to_ascii_lowercase())
}

fn push_scene(out: &mut Vec<DrawInstance>, scene: &UploadedScene, transform: Mat4) {
    out.extend(scene.instances.iter().map(|i| DrawInstance {
        transform: transform * i.transform,
        ..*i
    }));
}

/// A model's instances at `transform`, its hull halves hidden; a ship broken in two
/// (`ship`) shows the halves instead of the whole hull, each part with its half. Every
/// instance of the model's own parts keeps its index (the halves come after them), so the
/// propeller ranges stay valid when nothing is skipped.
fn push_model(
    out: &mut Vec<DrawInstance>,
    m: &LoadedModel,
    transform: Mat4,
    ship: Option<&crate::sinking::ShipEntry>,
) {
    if m.roles.is_empty() {
        push_scene(out, &m.scene, transform);
        return;
    }
    let broken = ship.filter(|s| s.broken());
    let visual = broken.map(|s| s.visual());
    let halves = visual.as_ref().map(|v| v.half_poses());
    for (d, role) in m.scene.instances.iter().zip(&m.roles) {
        let pose = match (*role, &halves, &visual) {
            (Role::WholeHull, Some(_), _) => continue,
            (Role::Half(h), Some(hp), _) => hp.of(h),
            (Role::Half(_), None, _) => continue,
            (Role::Body { half: Some(h), .. }, Some(hp), _) => hp.of(h),
            (Role::Body { z, .. }, Some(_), Some(v)) => v.part_pose(z),
            _ => transform,
        };
        out.push(DrawInstance {
            transform: pose * d.transform,
            ..*d
        });
    }
}

/// [`push_model`] with the model's propellers turned to shaft angle `angle`; a ship broken
/// in two (`ship`) keeps its screws still at the whole-ship pose.
fn push_spinning(
    out: &mut Vec<DrawInstance>,
    m: &LoadedModel,
    transform: Mat4,
    ship: Option<&crate::sinking::ShipEntry>,
    angle: f32,
) {
    let first = out.len();
    push_model(out, m, transform, ship);
    if ship.is_some_and(|s| s.broken()) {
        return;
    }
    for p in &m.propellers {
        // Turn about the hub around the shaft.
        let spin = propeller_spin(p.hub, p.axis, angle * p.sense);
        for i in p.instances.clone() {
            if let (Some(d), Some(rest)) = (out.get_mut(first + i), m.scene.instances.get(i)) {
                d.transform = transform * spin * rest.transform;
            }
        }
    }
}

impl World {
    /// Uploads the placeholders and markers. `date` (`YYYYMMDD`) selects unit equipment.
    pub fn new(renderer: &mut Renderer, date: u32) -> Result<Self> {
        let mut up = |label: &str, half: Vec3, color: Vec4| {
            renderer.upload_scene(&placeholder(label, half, color))
        };
        Ok(Self {
            models: HashMap::new(),
            weapons: HashMap::new(),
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
            debris: None,
            sprites: Vec::new(),
            cache: AssetCache::new(),
            options: UnitOptions {
                date: Some(date),
                ..UnitOptions::default()
            },
            focus: None,
            released: HashMap::new(),
            hazards: crate::hazards::HazardModels::default(),
            land_sites: crate::land::SiteModels::default(),
        })
    }

    /// Loads the models of the land sites in `sites` not loaded yet.
    pub fn prepare_land_sites(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        sites: &[opensh_sim::land::LandSiteView],
    ) {
        self.land_sites
            .prepare(renderer, vfs, &mut self.cache, sites);
    }

    /// Appends the land sites of `sites` to `out`.
    pub fn draw_land_sites(
        &self,
        sites: &[opensh_sim::land::LandSiteView],
        frame: &ViewFrame,
        out: &mut Vec<DrawInstance>,
    ) {
        self.land_sites.draw(sites, frame.origin, out);
    }

    /// Loads the hazard models once anything of `view` is to be drawn.
    pub fn prepare_hazards(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        view: &opensh_sim::hazards::HazardView,
    ) {
        self.hazards.prepare(renderer, vfs, &mut self.cache, view);
    }

    /// Appends the mines, net panels and survivors of `view` to `out`.
    pub fn draw_hazards(
        &self,
        view: &opensh_sim::hazards::HazardView,
        frame: &ViewFrame,
        sea: Option<&SeaGrids>,
        out: &mut Vec<DrawInstance>,
    ) {
        self.hazards.draw(view, frame.origin, sea, out);
    }

    /// Streams unit models around `focus` (mission frame, usually the camera): only units
    /// within [`MODEL_LOAD_RANGE`] need their model ([`World::is_prepared`]), and
    /// [`World::release_far`] frees models with no unit within [`MODEL_KEEP_RANGE`]. `None`
    /// (the default) loads every unit's model.
    pub fn set_focus(&mut self, focus: Option<DVec3>) {
        self.focus = focus;
    }

    /// True if `unit` is within `range` of the focus (always without one).
    fn near(&self, unit: &UnitView, range: f64) -> bool {
        self.focus.is_none_or(|f| {
            let d = unit.position - f;
            d.x * d.x + d.z * d.z <= range * range
        })
    }

    /// Frees the models of units no longer near the focus: a model goes when no unit using
    /// it is within [`MODEL_KEEP_RANGE`]; it loads again when one comes within
    /// [`MODEL_LOAD_RANGE`]. Its hull shape stays. Returns the models released.
    pub fn release_far(&mut self, renderer: &mut Renderer, units: &[UnitView]) -> usize {
        if self.focus.is_none() {
            return 0;
        }
        let keep: std::collections::HashSet<&str> = units
            .iter()
            .filter(|u| !u.removed && u.kind != UnitKind::Torpedo)
            .filter(|u| self.near(u, MODEL_KEEP_RANGE))
            .map(|u| u.model.as_str())
            .collect();
        let far: Vec<String> = self
            .models
            .iter()
            .filter(|(k, m)| m.is_some() && !keep.contains(k.as_str()))
            .map(|(k, _)| k.clone())
            .collect();
        for k in &far {
            if let Some(Some(m)) = self.models.remove(k) {
                tracing::debug!("model released (far): {k}");
                renderer.release_scene(m.scene);
                self.released.insert(k.clone(), (m.shape, m.sink));
            }
        }
        far.len()
    }

    /// Loads and uploads every model of `units` not loaded yet (a torpedo: its class's
    /// library model, [`weapons::torpedo_model`]). Failures are logged once and drawn as a
    /// placeholder.
    pub fn prepare(&mut self, renderer: &mut Renderer, vfs: &Vfs, units: &[UnitView]) {
        for u in units {
            if self.is_prepared(u) {
                continue;
            }
            if u.kind == UnitKind::Torpedo {
                let start = Instant::now();
                let label = format!("torpedo {}", u.class);
                let loaded = weapons::torpedo_model(vfs, &mut self.cache, &u.model, &u.class)
                    .and_then(|m| upload(renderer, build_weapon(&m, &label, start)));
                self.insert_weapon(torpedo_key(u), &label, loaded);
                continue;
            }
            if u.kind == UnitKind::Ship && self.debris.is_none() {
                self.load_debris(renderer, vfs);
            }
            let loaded = load_model(vfs, &mut self.cache, &u.model, &self.options)
                .and_then(|m| upload(renderer, m));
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

    /// Uploads a model built on a worker ([`PreparedModel::build`]) unless the unit's model
    /// is loaded already; a failure is logged and drawn as a placeholder.
    pub fn add_prepared(&mut self, renderer: &mut Renderer, prepared: PreparedModel) {
        let PreparedModel { path, built } = prepared;
        if self.models.contains_key(&path) {
            return;
        }
        let entry = match built.and_then(|m| upload(renderer, m)) {
            Ok(m) => Some(m),
            Err(e) => {
                tracing::warn!("{e:#}; drawing a placeholder");
                None
            }
        };
        self.models.insert(path, entry);
    }

    /// Hands the data's particle sprites (smoke, flames, bubbles; [`data_sprites`] on a
    /// worker) to the renderer, once.
    pub fn set_sprites(&mut self, renderer: &mut Renderer, sprites: Vec<DataSprite>) {
        if self.sprites.is_empty() {
            apply_sprites(renderer, &sprites);
            self.sprites = sprites;
        }
    }

    /// Loads and uploads the model of every charge and store in `weapons` not tried yet
    /// ([`weapons::weapon_model`]); failures are logged once (drums then use the
    /// placeholder, bombs the combat pass's streak).
    pub fn prepare_weapons(&mut self, renderer: &mut Renderer, vfs: &Vfs, weapons: &[WeaponPose]) {
        for w in weapons {
            let key = weapon_key(w.name);
            if self.weapons.contains_key(&key) {
                continue;
            }
            let start = Instant::now();
            let label = format!("weapon {}", w.name);
            let loaded = weapons::weapon_model(vfs, &mut self.cache, w.kind, w.name)
                .and_then(|m| upload(renderer, build_weapon(&m, &label, start)));
            self.insert_weapon(key, &label, loaded);
        }
    }

    fn insert_weapon(&mut self, key: String, label: &str, loaded: Result<LoadedModel>) {
        let entry = match loaded {
            Ok(m) => Some(m),
            Err(e) => {
                tracing::warn!("{label}: {e:#}; drawing a placeholder");
                None
            }
        };
        self.weapons.insert(key, entry);
    }

    /// True when the charge or store `name` is drawn with its model (loaded by
    /// [`World::prepare_weapons`]).
    pub fn weapon_modelled(&self, name: &str) -> bool {
        matches!(self.weapons.get(&weapon_key(name)), Some(Some(_)))
    }

    /// Weapon models loaded successfully (torpedo classes, charges, stores).
    pub fn weapon_model_count(&self) -> usize {
        self.weapons.values().filter(|m| m.is_some()).count()
    }

    /// Loads the debris library's pieces and the data's particle sprites (once).
    fn load_debris(&mut self, renderer: &mut Renderer, vfs: &Vfs) {
        let start = Instant::now();
        let mut scenes = Vec::new();
        for d in debris_models(vfs, &mut self.cache) {
            let mut importer = SceneImporter::new();
            importer.add_model(&d, Mat4::IDENTITY);
            match renderer.upload_scene(&importer.finish()) {
                Ok(s) => scenes.push(s),
                Err(e) => tracing::warn!("debris upload failed: {e}"),
            }
        }
        self.sprites = data_sprites(vfs, &mut self.cache);
        apply_sprites(renderer, &self.sprites);
        tracing::info!(
            "sinking: {} debris kinds, {} data sprites in {:.2?}",
            scenes.len(),
            self.sprites.len(),
            start.elapsed()
        );
        self.debris = Some(scenes);
    }

    /// Debris kinds loaded.
    pub fn debris_kinds(&self) -> usize {
        self.debris.as_ref().map_or(0, Vec::len)
    }

    /// True when `unit` needs no model loading (loaded or failed before, or drawn without
    /// a model); the loading screen prepares the others one by one.
    pub fn is_prepared(&self, unit: &UnitView) -> bool {
        unit.removed
            || unit.model.is_empty()
            || !self.near(unit, MODEL_LOAD_RANGE)
            || if unit.kind == UnitKind::Torpedo {
                !unit.alive || self.weapons.contains_key(&torpedo_key(unit))
            } else {
                self.models.contains_key(&unit.model)
            }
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
        for m in self
            .models
            .into_values()
            .chain(self.weapons.into_values())
            .flatten()
        {
            renderer.release_scene(m.scene);
        }
        for d in self.debris.into_iter().flatten() {
            renderer.release_scene(d);
        }
        self.hazards.release(renderer);
        self.land_sites.release(renderer);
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

    /// The crew sockets of a unit's model (`None` while its model is not loaded).
    pub fn crew_sockets(&self, unit: &UnitView) -> Option<Arc<crew::CrewSockets>> {
        match self.models.get(&unit.model) {
            Some(Some(m)) => Some(m.crew.clone()),
            _ => None,
        }
    }

    /// The hull shape of a unit: its model's, or the placeholder's.
    pub fn shape(&self, unit: &UnitView) -> HullShape {
        match unit.kind {
            UnitKind::Torpedo => match self.weapons.get(&torpedo_key(unit)) {
                Some(Some(m)) => m.shape.clone(),
                _ => HullShape::from_half_extents(TORPEDO_HALF),
            },
            _ => match self.models.get(&unit.model) {
                Some(Some(m)) => m.shape.clone(),
                _ => match self.released.get(&unit.model) {
                    Some((shape, _)) => shape.clone(),
                    None => HullShape::from_half_extents(FALLBACK_HALF),
                },
            },
        }
    }

    /// The hull shape and sinking setup of a unit drawn with a model.
    pub fn sink_model(&self, unit: &UnitView) -> Option<(HullShape, SinkModel)> {
        match self.models.get(&unit.model) {
            Some(Some(m)) => Some((m.shape.clone(), m.sink)),
            _ => None,
        }
    }

    /// Propeller discs of the flying aircraft (render frame): one per propeller of the
    /// model, the axis along the aircraft's nose.
    pub fn prop_discs(
        &self,
        units: &[UnitView],
        poses: &[UnitPose],
        origin: DVec3,
    ) -> Vec<PropDisc> {
        let mut out = Vec::new();
        for pose in poses {
            let Some(u) = units.get(pose.id.index()).filter(|u| {
                u.id == pose.id && u.kind == UnitKind::Aircraft && u.alive && !u.removed
            }) else {
                continue;
            };
            let Some(Some(m)) = self.models.get(&u.model) else {
                continue;
            };
            let rot = pose_rotation(pose.heading, pose.pitch, pose.roll);
            for p in &m.propellers {
                out.push(PropDisc {
                    hub: (pose_point(pose, p.hub) - origin).as_vec3(),
                    axis: rot * Vec3::NEG_Z,
                    radius: p.radius.max(0.5),
                    strength: 1.0,
                });
            }
        }
        out
    }

    /// The propeller wash input (`Renderer::set_screws`): every turning screw of a live
    /// ship or submarine within [`SCREW_WASH_RANGE`] of the render origin (not of a ship
    /// broken in two): hub and thrust axis (forward along the shaft) in the render frame,
    /// radius from the node mesh, the unit's velocity, signed rpm from the shaft speed
    /// ([`PropellerPhases::turns_per_second`]) and the load.
    pub fn screws(
        &self,
        units: &[UnitView],
        poses: &[UnitPose],
        origin: DVec3,
        phases: &PropellerPhases,
        ships: Option<&ShipsBuffers>,
    ) -> Vec<opensh_render::ScrewVisual> {
        let mut out = Vec::new();
        for pose in poses {
            let Some(u) = units.get(pose.id.index()).filter(|u| {
                u.id == pose.id
                    && u.alive
                    && !u.removed
                    && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine)
            }) else {
                continue;
            };
            if (pose.position - origin).length() > SCREW_WASH_RANGE
                || ships.and_then(|s| s.get(u.id)).is_some_and(|s| s.broken())
            {
                continue;
            }
            let rpm = (PropellerPhases::turns_per_second(u) * 60.0) as f32;
            if rpm == 0.0 {
                continue;
            }
            let Some(Some(m)) = self.models.get(&u.model) else {
                continue;
            };
            let rot = pose_rotation(pose.heading, pose.pitch, pose.roll);
            let (s, c) = pose.heading.sin_cos();
            let velocity = (DVec3::new(s, 0.0, -c) * u.speed).as_vec3();
            let mut seen: Vec<Vec3> = Vec::new();
            for (k, p) in m.propellers.iter().enumerate() {
                // A screw with several parts is one screw.
                if seen.contains(&p.hub) {
                    continue;
                }
                seen.push(p.hub);
                out.push(opensh_render::ScrewVisual {
                    hub: (pose_point(pose, p.hub) - origin).as_vec3(),
                    axis: rot * -p.axis,
                    radius: p.radius,
                    velocity,
                    rpm,
                    load: phases.load(u.id),
                    seed: u.id.0.wrapping_mul(16).wrapping_add(k as u32),
                });
            }
        }
        out
    }

    /// The draw list for a frame: every unit of `units` at its pose in `poses` (live
    /// torpedoes only; ships stay as wrecks) with its propellers at their angle, the
    /// charges and stores of `options.weapons` with their models, and with `options.markers` a marker pole standing on the waves of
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
            let angle = options.propellers.angle(unit.id);
            match unit.kind {
                UnitKind::Torpedo if !unit.alive => continue,
                UnitKind::Torpedo => match self.weapons.get(&torpedo_key(unit)) {
                    Some(Some(m)) => push_spinning(out, m, transform, None, angle),
                    _ => push_scene(out, &self.torpedo, transform),
                },
                _ => match self.models.get(&unit.model) {
                    Some(Some(m)) => {
                        let ship = options.ships.and_then(|s| s.get(unit.id));
                        let first = out.len();
                        push_spinning(out, m, transform, ship, angle);
                        let lays = options.guns.and_then(|g| g.of(unit.id));
                        let whole = !ship.is_some_and(|s| s.broken());
                        let rest = &m.scene.instances;
                        if let Some(lays) = lays.filter(|_| whole) {
                            guns::pose_instances(out, first, rest, &m.guns, lays, transform);
                        }
                        if whole && !m.masts.is_empty() {
                            let ext = unit.periscopes;
                            masts::pose_instances(out, first, rest, &m.masts, ext, transform);
                        }
                        if whole && !m.surfaces.is_empty() {
                            let s = &m.surfaces;
                            surfaces::pose_instances(out, first, rest, s, unit, transform);
                        }
                        if whole && !m.doors.is_empty() {
                            let (d, open) = (&m.doors, &unit.tube_doors);
                            doors::pose_instances(out, first, rest, d, open, transform);
                        }
                    }
                    // Not loaded because it is far from the focus: not drawn.
                    None if !self.near(unit, MODEL_LOAD_RANGE) => {}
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
        for w in options.weapons {
            let transform = Mat4::from_rotation_translation(
                w.rotation(),
                (w.position - frame.origin).as_vec3(),
            );
            match self.weapons.get(&weapon_key(w.name)) {
                Some(Some(m)) => push_scene(out, &m.scene, transform),
                _ if w.kind == WeaponKind::Drum => push_scene(out, &self.depth_charge, transform),
                // Bombs without a model are the combat pass's streaks.
                _ => {}
            }
        }
        let debris = self.debris.as_deref().unwrap_or(&[]);
        for piece in options.debris {
            let Some(scene) = debris.get(piece.kind) else {
                continue;
            };
            let at = piece.transform.w_axis;
            let world = frame.origin + at.truncate().as_dvec3();
            let wave = sea.map_or(0.0, |s| s.height(DVec2::new(world.x, world.z)));
            let lift = Mat4::from_translation(Vec3::Y * wave as f32);
            push_scene(out, scene, lift * piece.transform);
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
    fn propellers_spin_about_their_own_shaft() {
        // A toed-out shaft (3°) through a hub off the centre line, as the stock boats'.
        let hub = Vec3::new(0.93, -2.24, 27.73);
        let axis = Vec3::new(0.052, 0.0, 0.9986).normalize();
        let spin = propeller_spin(hub, axis, 1.3);
        // The hub and every point on the shaft line stay put.
        assert!((spin.transform_point3(hub) - hub).length() < 1e-4);
        let on_shaft = hub + axis * 2.0;
        assert!((spin.transform_point3(on_shaft) - on_shaft).length() < 1e-4);
        // A blade tip keeps its distance from the shaft and its place along it.
        let tip = hub + Vec3::Y * 0.75;
        let moved = spin.transform_point3(tip);
        assert!(((moved - hub).reject_from(axis).length() - 0.75).abs() < 1e-4);
        assert!((moved - hub).dot(axis).abs() < 1e-4);
        // Port screws turn the other way, whatever the name's spelling.
        for n in [
            "NSS_Uboat7c_propeller_L",
            "NSS_Uboat2A_PROPELLER L",
            " X_PROPELLER  L ",
        ] {
            let n = propeller_name(n);
            assert!(n.ends_with("_l"), "{n}");
        }
        assert!(is_propeller_node(&propeller_name(
            "NSS_Uboat21_PROPELLER R"
        )));
        assert!(!is_propeller_node("aud_propeller_ub7c"));
    }

    #[test]
    fn torpedo_screws_counter_rotate_about_the_body_axis() {
        use opensh_assets::{MeshAsset, ModelNode, Part};
        use std::sync::Arc;
        // A body along Z and two screws aft whose node origins lie off the shaft (as the
        // data's torpedo screws): the vertices sit on the shaft in model space.
        let shift = Vec3::new(-0.09, 0.09, 0.13);
        let disc = |z: f32| {
            let c = Vec3::new(0.0, 0.0, z) - shift;
            Arc::new(MeshAsset {
                positions: vec![
                    c + Vec3::X * 0.2,
                    c - Vec3::X * 0.2,
                    c + Vec3::Y * 0.2,
                    c - Vec3::Y * 0.2,
                ],
                bounds: (c - Vec3::new(0.2, 0.2, 0.0), c + Vec3::new(0.2, 0.2, 0.0)),
                ..MeshAsset::default()
            })
        };
        let body = Arc::new(MeshAsset {
            positions: vec![Vec3::new(-0.27, -0.27, -3.5), Vec3::new(0.27, 0.27, 3.3)],
            bounds: (Vec3::new(-0.27, -0.27, -3.5), Vec3::new(0.27, 0.27, 3.3)),
            ..MeshAsset::default()
        });
        let off = Mat4::from_translation(shift);
        let node = |name: &str, parent| ModelNode {
            name: name.into(),
            parent,
            local: if parent.is_some() {
                off
            } else {
                Mat4::IDENTITY
            },
        };
        let part = |name: &str, node, mesh: Arc<MeshAsset>, t| Part {
            name: name.into(),
            node,
            transform: t,
            mesh,
        };
        let model = Model {
            nodes: vec![
                node("T_Torpedo_X", None),
                node("T-X_propeller01", Some(0)),
                node("T-X_propeller02", Some(0)),
            ],
            parts: vec![
                part("T_Torpedo_X", 0, body, Mat4::IDENTITY),
                part("T-X_propeller01", 1, disc(3.47), off),
                part("T-X_propeller02", 2, disc(3.40), off),
            ],
            ..Model::default()
        };
        let parts = [0..1, 1..2, 2..3];
        let props = propellers(&model, &parts, true);
        assert_eq!(props.len(), 2);
        assert_eq!((props[0].sense, props[1].sense), (1.0, -1.0));
        for p in &props {
            assert_eq!(p.axis, Vec3::Z);
            // On the body's axis (the bounds' centre across), not at the node origin.
            assert!(p.hub.truncate().length() < 1e-5, "{}", p.hub);
            assert!(p.hub.z > 3.3 && p.hub.z < 3.6, "{}", p.hub);
        }
        // Without `contra` (boats and ships) the node gives the hub and both turn alike.
        let plain = propellers(&model, &parts, false);
        assert_eq!((plain[0].sense, plain[1].sense), (1.0, 1.0));
        // A running torpedo's screws turn.
        let u = UnitView {
            kind: UnitKind::Torpedo,
            speed: 15.0,
            ..UnitView::default()
        };
        assert!(PropellerPhases::turns_per_second(&u) > 10.0);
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
