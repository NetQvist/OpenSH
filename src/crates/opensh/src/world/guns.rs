//! Gun mounts that train and elevate (`documentation/rendering/moving-parts.md`, "Gun mounts";
//! `notes/formats/dat/unit-assembly.md`, "Gun mounts").
//!
//! A unit model's [`opensh_assets::Turret`]s name the node that trains (turns about its own
//! up axis) and the node that elevates (turns about its own across axis). Each frame
//! [`GunAims::update`] lays every mount: the gun the player looks from follows the view
//! (bearing and elevation), a gun with a target in the simulation trains on it (elevated
//! by its range table, or along the line of sight at an aircraft), every other gun returns
//! to its rest pose; all at the data's training and elevating speeds, inside the data's
//! limits. [`World::draw_list`] then turns the scene instances under the moving nodes
//! (the per-node draw path, as for propellers), and [`World::posed_station_eyes`] moves
//! the station cameras that hang under them (the flak and deck-gun camera dummies are
//! children of the gun's body, so the eye rides with the gun; the view stays level).
//!
//! Land sites (`crate::land::SiteModels`) carry the same rigs: their guns train on the
//! boat the simulation's site fires at ([`SiteMount`]) and fire from their muzzles
//! ([`World::site_muzzle`]), posed by the site's place and heading.

use std::collections::HashMap;
use std::f64::consts::TAU;
use std::ops::Range;

use glam::{DVec3, Mat4, Vec3};
use opensh_assets::Model;
use opensh_render::DrawInstance;
use opensh_sim::guns::GunParams;
use opensh_sim::guns::limits::MountLimits;
use opensh_sim::land::LandSiteView;
use opensh_sim::snapshot::UnitView;
use opensh_sim::{UnitId, UnitKind};

use super::World;
use crate::combat::Shooter;
use crate::station_eye::{StationEye, StationEyes};
use crate::view::{View, ViewMode};
use opensh_sim::pose::{UnitPose, pose_point, pose_rotation};

/// A gun mount of a loaded model, ready to pose.
#[derive(Debug, Clone, PartialEq)]
pub struct GunRig {
    /// The gun's library name, lower case (matches the simulation's mount).
    pub name: String,
    /// The training node's rest transform (model space).
    train_pivot: Mat4,
    /// The elevating node's rest transform (model space), if the mount has one.
    barrel_pivot: Option<Mat4>,
    /// Model nodes under the training node (pre-order: one range).
    train_nodes: Range<usize>,
    /// Model nodes under the elevating node.
    barrel_nodes: Range<usize>,
    /// Scene instances that train only, and those that also elevate.
    train_instances: Vec<usize>,
    barrel_instances: Vec<usize>,
    /// Model space → the training node's frame (a mount on a sloping deck trains about
    /// its own tilted up axis).
    to_train: Mat4,
    /// The gun's rest bearing (rad, clockwise) and elevation (rad) in the training node's
    /// frame: the elevating node's forward axis (−z; Likely, see
    /// `notes/formats/dat/README.md`), else the training node's.
    rest_yaw: f64,
    rest_elevation: f64,
    /// Training arc (rad from the bow, clockwise, `lo > hi` a sector through the bow;
    /// `None` = all round) and speed (rad/s).
    arc: Option<(f64, f64)>,
    train_speed: f64,
    /// Elevation limits (rad) and speed (rad/s).
    elevation: (f64, f64),
    elevation_speed: f64,
    /// The muzzles at rest (model space; [`opensh_assets::Turret::muzzles`]).
    muzzles: Vec<Vec3>,
    /// The bore's direction at rest (model space): the elevating node's forward (−z).
    bore: Vec3,
    /// Scene instances of the whole intact gun (its root's subtree) and of its wreck model
    /// ([`opensh_assets::Turret::wreck`]; empty without one).
    intact_instances: Vec<usize>,
    wreck_instances: Vec<usize>,
    /// Scene instances of the whole gun and its height (m), for a gun without a wreck
    /// model: once its mount is destroyed it drops through the deck by half its height
    /// ([`fallen`]; `twoteam/behaviour_spec_two_team.md` 7.4 (A)). Empty without a wreck
    /// model (a gun with one keeps `intact_instances`).
    drop_instances: Vec<usize>,
    drop_depth: f32,
}

/// A rig's gone share (0 whole, 1 gone): the intact gun vanishes at once when its mount is
/// `wrecked` (`twoteam/behaviour_spec_two_team.md` 7.4 (A)), and is whole again when it is
/// not (repaired).
fn sunk_share(wrecked: bool) -> f32 {
    if wrecked { 1.0 } else { 0.0 }
}

/// Gravity of the dropping gun (m/s²).
const DROP_GRAVITY: f32 = 9.81;
/// The fastest a gun falls through the deck (m/s; twoteam/behaviour_spec_two_team.md 7.4
/// (A): "up to about 6 m/s").
const DROP_SPEED: f32 = 6.0;

/// How far (m) a gun without a wreck model has fallen `t` seconds after its mount was
/// destroyed: falling from rest with gravity, at most [`DROP_SPEED`] (7.4 (A)).
fn fallen(t: f32) -> f32 {
    let t = t.max(0.0);
    let t_max = DROP_SPEED / DROP_GRAVITY;
    if t < t_max {
        0.5 * DROP_GRAVITY * t * t
    } else {
        0.5 * DROP_SPEED * t_max + DROP_SPEED * (t - t_max)
    }
}

/// A transform that shrinks an instance to a point: how a wreck stays out of sight while
/// its gun is whole, and the sunk gun afterwards (instance indices stay valid).
fn hidden() -> Mat4 {
    Mat4::from_scale(Vec3::splat(1e-4))
}

/// The nodes `node` and below: pre-order puts a subtree in one run of indices.
fn subtree(model: &Model, node: usize) -> Range<usize> {
    let end = (node + 1..model.nodes.len())
        .find(|&i| !model.is_descendant(i, node))
        .unwrap_or(model.nodes.len());
    node..end
}

/// Bearing from the bow (clockwise) and elevation of a model-space direction.
fn bearing_elevation(dir: Vec3) -> (f64, f64) {
    let d = dir.normalize_or_zero();
    let yaw = f64::from(d.x).atan2(-f64::from(d.z)).rem_euclid(TAU);
    (yaw, f64::from(d.y.clamp(-1.0, 1.0)).asin())
}

// `a` in (−π, π].
use opensh_core::angle::wrap_pi as wrap;

impl GunRig {
    /// The rigs of a model's turrets; `parts` are the scene instances of each model part
    /// (`SceneImporter::add_model`).
    pub fn of(model: &Model, parts: &[Range<usize>]) -> Vec<GunRig> {
        let world = opensh_fxdata::sinking::node_transforms(model);
        model
            .turrets
            .iter()
            .filter_map(|t| {
                let train_pivot = *world.get(t.train)?;
                let barrel = t.barrel.filter(|&b| model.is_descendant(b, t.train));
                let barrel_pivot = barrel.and_then(|b| world.get(b).copied());
                let train_nodes = subtree(model, t.train);
                let barrel_nodes = barrel.map_or(0..0, |b| subtree(model, b));
                let mut train_instances = Vec::new();
                let mut barrel_instances = Vec::new();
                for (p, range) in model.parts.iter().zip(parts) {
                    if barrel_nodes.contains(&p.node) {
                        barrel_instances.extend(range.clone());
                    } else if train_nodes.contains(&p.node) {
                        train_instances.extend(range.clone());
                    }
                }
                let (mut intact_instances, mut wreck_instances) = (Vec::new(), Vec::new());
                if let Some(w) = t.wreck {
                    let (whole, wreck) = (subtree(model, t.root), subtree(model, w));
                    for (p, range) in model.parts.iter().zip(parts) {
                        if wreck.contains(&p.node) {
                            wreck_instances.extend(range.clone());
                        } else if whole.contains(&p.node) {
                            intact_instances.extend(range.clone());
                        }
                    }
                }
                let mut drop_instances = Vec::new();
                let mut drop_depth = 0.0;
                if t.wreck.is_none() {
                    let whole = subtree(model, t.root);
                    for (p, range) in model.parts.iter().zip(parts) {
                        if whole.contains(&p.node) {
                            drop_instances.extend(range.clone());
                        }
                    }
                    if let Some(b) = model.subtree_bounds(t.root) {
                        drop_depth = (b.max.y - b.min.y) / 2.0;
                    }
                }
                let aim = barrel_pivot.unwrap_or(train_pivot);
                let bore = aim.transform_vector3(Vec3::NEG_Z).normalize_or_zero();
                let to_train = train_pivot.inverse();
                let (rest_yaw, rest_elevation) =
                    bearing_elevation(to_train.transform_vector3(bore));
                let (lo, hi) = (f64::from(t.traverse.0), f64::from(t.traverse.1));
                Some(GunRig {
                    name: t.name.to_ascii_lowercase(),
                    train_pivot,
                    barrel_pivot,
                    train_nodes,
                    barrel_nodes,
                    train_instances,
                    barrel_instances,
                    to_train,
                    rest_yaw,
                    rest_elevation,
                    arc: (hi - lo < 359.0).then(|| (lo.to_radians(), hi.to_radians())),
                    train_speed: f64::from(t.traverse_speed).to_radians(),
                    elevation: (
                        f64::from(t.elevation.0).to_radians(),
                        f64::from(t.elevation.1).to_radians(),
                    ),
                    elevation_speed: f64::from(t.elevation_speed).to_radians(),
                    muzzles: t.muzzles.clone(),
                    bore,
                    intact_instances,
                    wreck_instances,
                    drop_instances,
                    drop_depth,
                })
            })
            .collect()
    }

    /// The lay (training and elevation away from rest, rad) that points the gun at a
    /// bearing from the bow and an elevation (model space), inside the mount's limits: the
    /// arc in bearings from the bow, the elevation limits in the training node's frame
    /// (level on a level deck).
    pub fn lay_for(&self, bearing: f64, elevation: f64) -> Lay {
        self.lay_for_clamped(bearing, elevation, self.elevation)
    }

    /// [`Self::lay_for`] with the elevation limits (rad) given: a ship's mount takes the
    /// unit's own controller's, as the simulation's does, not the library turret's.
    fn lay_for_clamped(&self, bearing: f64, elevation: f64, limits: (f64, f64)) -> Lay {
        let mut b = bearing.rem_euclid(TAU);
        if let Some((lo, hi)) = self.arc {
            let inside = |x: f64| {
                let (lo, hi, x) = (lo.rem_euclid(TAU), hi.rem_euclid(TAU), x.rem_euclid(TAU));
                if lo <= hi {
                    (lo..=hi).contains(&x)
                } else {
                    x >= lo || x <= hi
                }
            };
            if !inside(b) {
                b = if wrap(b - lo).abs() <= wrap(b - hi).abs() {
                    lo
                } else {
                    hi
                };
            }
        }
        let (sb, cb) = b.sin_cos();
        // Past the vertical the bearing would turn over: the request stops short of it.
        let (se, ce) = elevation.clamp(-1.57, 1.57).sin_cos();
        let want = Vec3::new((sb * ce) as f32, se as f32, (-cb * ce) as f32);
        let (yaw, up) = bearing_elevation(self.to_train.transform_vector3(want));
        Lay {
            train: wrap(yaw - self.rest_yaw),
            elevation: up.clamp(limits.0, limits.1.max(limits.0)) - self.rest_elevation,
        }
    }

    /// [`Self::lay_for`] for a mount with the simulation's limits (`None`: the arc alone):
    /// a bearing the limits close (a dead zone of the data's arc and windows, or the shadow
    /// of the ship's own structure) is held at the nearest open one, and an elevation the
    /// bearing does not allow is held at the nearest one it does (the simulation holds such
    /// a shot, `MountLimits::allows`, so the mount only waits there).
    pub fn lay_for_in(
        &self,
        bearing: f64,
        elevation: f64,
        limits: Option<&MountLimits>,
        elevation_limits: (f64, f64),
    ) -> Lay {
        // A mount with the simulation's limits takes its gun's elevation limits too.
        let clamp = if limits.is_some() {
            elevation_limits
        } else {
            self.elevation
        };
        let Some(l) = limits.filter(|l| !l.is_free()) else {
            return self.lay_for_clamped(bearing, elevation, clamp);
        };
        let deg = bearing.rem_euclid(TAU).to_degrees();
        let Some(open) = l.nearest_open(deg) else {
            return Lay::default();
        };
        let elevation = l
            .elevations(open)
            .map_or(elevation, |(lo, hi)| elevation.clamp(lo, hi));
        self.lay_for_clamped(open.to_radians(), elevation, clamp)
    }

    /// [`Self::slew`] for a mount with the simulation's limits: the training goes round
    /// the closed bearings (the long way when a dead zone is in the short way's path), as
    /// the simulation's mount does ([`MountLimits::train_towards`]).
    fn slew_in(
        &self,
        from: Lay,
        to: Lay,
        seconds: Option<f64>,
        limits: Option<&MountLimits>,
    ) -> Lay {
        let Some(l) = limits.filter(|l| !l.is_free()) else {
            return self.slew(from, to, seconds);
        };
        let Some(s) = seconds else { return to };
        let step = |a: f64, b: f64, rate: f64| {
            let d = b - a;
            let max = rate * s.max(0.0);
            if d.abs() <= max {
                b
            } else {
                a + max * d.signum()
            }
        };
        let bearing = |lay: Lay| (self.rest_yaw + lay.train).rem_euclid(TAU);
        let now = l.train_towards(bearing(from), bearing(to), self.train_speed * s.max(0.0));
        Lay {
            train: wrap(now - self.rest_yaw),
            elevation: step(from.elevation, to.elevation, self.elevation_speed),
        }
    }

    /// The model-space turn of the training node's subtree and of the elevating node's
    /// subtree (which includes the training turn) at `lay`.
    pub fn transforms(&self, lay: Lay) -> (Mat4, Mat4) {
        // Clockwise seen from above: a negative turn about the node's up axis.
        let train = self.train_pivot
            * Mat4::from_rotation_y(-lay.train as f32)
            * self.train_pivot.inverse();
        let barrel = self.barrel_pivot.map_or(train, |p| {
            train * p * Mat4::from_rotation_x(lay.elevation as f32) * p.inverse()
        });
        (train, barrel)
    }

    /// The turn that moves model node `node` at `lay`, if it hangs on this mount.
    fn transform_of(&self, node: usize, lay: Lay) -> Option<Mat4> {
        let (train, barrel) = self.transforms(lay);
        if self.barrel_nodes.contains(&node) {
            Some(barrel)
        } else if self.train_nodes.contains(&node) {
            Some(train)
        } else {
            None
        }
    }

    /// Whether the gun has a wreck model to show once its mount is destroyed.
    pub fn has_wreck(&self) -> bool {
        !self.wreck_instances.is_empty()
    }

    /// Whether the gun has a wreck model or drops through the deck once its mount is
    /// destroyed (what [`pose_wrecks`] poses).
    pub fn has_wreck_or_drop(&self) -> bool {
        self.has_wreck() || self.drop_depth > 0.0
    }

    /// The number of muzzles (barrels; 0: none found, the flash stays at the simulation's
    /// firing point).
    pub fn muzzle_count(&self) -> usize {
        self.muzzles.len()
    }

    /// The muzzle of shot `shot` (the mount's barrels in turn) and the bore's direction at
    /// `lay` (model space), if the mount has a muzzle.
    pub fn muzzle(&self, lay: Lay, shot: u32) -> Option<(Vec3, Vec3)> {
        let n = self.muzzles.len();
        let p = *self.muzzles.get((shot as usize).checked_rem(n)?)?;
        let (_, barrel) = self.transforms(lay);
        Some((
            barrel.transform_point3(p),
            barrel.transform_vector3(self.bore),
        ))
    }

    /// The training pivot (model space): where the mount stands.
    pub fn pivot(&self) -> Vec3 {
        self.train_pivot.w_axis.truncate()
    }

    /// Whether model node `node` hangs on this mount (trains with it).
    pub fn carries(&self, node: usize) -> bool {
        self.train_nodes.contains(&node)
    }

    /// Steps `from` towards `to` at the mount's speeds over `seconds` (`None`: at once).
    fn slew(&self, from: Lay, to: Lay, seconds: Option<f64>) -> Lay {
        let Some(s) = seconds else { return to };
        let step = |a: f64, b: f64, rate: f64| {
            let d = b - a;
            let max = rate * s.max(0.0);
            if d.abs() <= max {
                b
            } else {
                a + max * d.signum()
            }
        };
        // Training takes the short way round (the all-round mounts) or stays inside the
        // arc (limited mounts: the lays are measured from rest, which lies in it).
        let d = if self.arc.is_none() {
            wrap(to.train - from.train)
        } else {
            to.train - from.train
        };
        Lay {
            train: wrap(step(0.0, d, self.train_speed) + from.train),
            elevation: step(from.elevation, to.elevation, self.elevation_speed),
        }
    }
}

/// A mount's lay away from its rest pose (rad): training clockwise, elevation up.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lay {
    /// Training.
    pub train: f64,
    /// Elevation.
    pub elevation: f64,
}

pub use opensh_present::combat::{MountTarget, SiteMount, mount_targets, site_mounts};

/// The pose a land site's model and guns stand at: on its ground, turned to its heading,
/// level (as `crate::land::sites::site_transform`).
pub fn site_pose(site: &LandSiteView) -> UnitPose {
    UnitPose {
        id: UnitId(u32::MAX),
        position: site.position,
        heading: site.heading,
        pitch: 0.0,
        roll: 0.0,
    }
}

/// The gun the player looks from and where (the gun stations).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerAim {
    /// The player's boat.
    pub unit: UnitId,
    /// The station camera's model node (picks the gun it hangs on).
    pub eye_node: usize,
    /// View bearing from the bow (rad, clockwise).
    pub bearing: f64,
    /// View elevation (rad).
    pub elevation: f64,
}

impl PlayerAim {
    /// The aim of `view` when it is at a gun of the player's boat.
    pub fn of(view: &View, player: Option<UnitId>) -> Option<Self> {
        let eye: StationEye = match view.mode {
            ViewMode::DeckGun => view.stations.deck_gun.or(view.stations.deck_sight)?,
            ViewMode::Flak => view.flak()?.eye,
            _ => return None,
        };
        Some(Self {
            unit: player?,
            eye_node: eye.node,
            bearing: eye.yaw + view.look,
            elevation: view.look_pitch,
        })
    }
}

/// What lays the guns this frame.
#[derive(Debug, Clone, Copy)]
pub struct AimInput<'a> {
    /// Every unit.
    pub units: &'a [UnitView],
    /// Their poses.
    pub poses: &'a [UnitPose],
    /// The simulation's mounts and targets ([`mount_targets`]).
    pub targets: &'a [MountTarget],
    /// The gun the player looks from.
    pub player: Option<PlayerAim>,
    /// Simulation seconds since the last update (`None`: lay at once, e.g. a still).
    pub sim_seconds: Option<f64>,
    /// Wall seconds since the last update (the player's own gun follows the view in real
    /// time, also while paused).
    pub wall_seconds: Option<f64>,
    /// The land sites drawn (the snapshot's).
    pub sites: &'a [LandSiteView],
    /// Their guns and targets ([`site_mounts`]).
    pub site_mounts: &'a [SiteMount],
}

/// Every mount's current lay.
#[derive(Debug, Clone, Default)]
pub struct GunAims {
    lays: HashMap<UnitId, Vec<Lay>>,
    /// How far each rig's intact gun has sunk (0..1) once its mount is wrecked, per unit.
    sunk: HashMap<UnitId, Vec<f32>>,
    /// Seconds since each rig's mount was destroyed, for the guns without a wreck model
    /// (they drop through the deck; [`fallen`]), per unit.
    fall: HashMap<UnitId, Vec<f32>>,
    /// The land sites' (by site index).
    sites: HashMap<u32, Vec<Lay>>,
}

/// A simulation mount as a rig lays it: its gun and its target's pose, if it has one
/// (with whether the target flies).
type MountAim<'a> = (
    &'a GunParams,
    Option<(UnitPose, bool)>,
    bool,
    Option<&'a MountLimits>,
);

/// Lays `rigs` (their lays in `lays`) of a mount standing at `pose` on the targets of the
/// simulation's `mounts` (in mount order: the n-th rig of a gun name is the n-th mount of
/// that name); the rig carrying `player`'s eye follows the view instead. A wrecked mount
/// (the third of its tuple) keeps the lay it had (the wreck copies it once, at the
/// destruction; `twoteam/behaviour_spec_two_team.md` 7.4 (A)) and its rig's `sunk` share
/// goes to 1 at once (a gun without a wreck model drops by `fall` seconds instead).
fn lay_rigs(
    rigs: &[GunRig],
    lays: &mut Vec<Lay>,
    (sunk, fall): (&mut Vec<f32>, &mut Vec<f32>),
    pose: &UnitPose,
    mounts: &[MountAim<'_>],
    player: Option<PlayerAim>,
    input: &AimInput<'_>,
) {
    lays.resize(rigs.len(), Lay::default());
    sunk.resize(rigs.len(), 0.0);
    fall.resize(rigs.len(), 0.0);
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (((rig, lay), sunk), fall) in rigs
        .iter()
        .zip(lays.iter_mut())
        .zip(sunk.iter_mut())
        .zip(fall.iter_mut())
    {
        let nth = seen.entry(rig.name.as_str()).or_insert(0);
        let mount = mounts
            .iter()
            .filter(|m| m.0.name.eq_ignore_ascii_case(&rig.name))
            .nth(*nth);
        *nth += 1;
        let destroyed = mount.is_some_and(|m| m.2);
        let wrecked = !rig.wreck_instances.is_empty() && destroyed;
        if rig.drop_depth > 0.0 && destroyed {
            // Falls through the deck, its lay frozen; a still (no time) has fallen already.
            *fall = input
                .sim_seconds
                .map_or(f32::MAX, |s| *fall + s.max(0.0) as f32);
            *sunk = (fallen(*fall) / rig.drop_depth).min(1.0);
            continue;
        }
        *fall = 0.0;
        *sunk = sunk_share(wrecked);
        if *sunk > 0.0 {
            continue;
        }
        let limits = mount.and_then(|m| m.3);
        let elev = mount.map_or(rig.elevation, |m| {
            (m.0.elevation.0.to_radians(), m.0.elevation.1.to_radians())
        });
        let (want, seconds) = if let Some(p) = player.filter(|p| rig.carries(p.eye_node)) {
            (
                rig.lay_for_in(p.bearing, p.elevation, limits, elev),
                input.wall_seconds,
            )
        } else if let Some((gun, Some((t, air)), _, _)) = mount {
            let (bearing, elevation) = lay_on(pose, rig.pivot(), t, gun, *air);
            (
                rig.lay_for_in(bearing, elevation, limits, elev),
                input.sim_seconds,
            )
        } else {
            (Lay::default(), input.sim_seconds)
        };
        *lay = rig.slew_in(*lay, want, seconds, limits);
    }
}

impl GunAims {
    /// The lays of a unit's rigs (rig order), if laid.
    pub fn of(&self, id: UnitId) -> Option<&[Lay]> {
        self.lays.get(&id).map(Vec::as_slice)
    }

    /// The sunk share (0 whole .. 1 gone) of each rig's intact gun, if laid.
    pub fn sunk_of(&self, id: UnitId) -> Option<&[f32]> {
        self.sunk.get(&id).map(Vec::as_slice)
    }

    /// The lays of a land site's rigs (rig order), if laid.
    pub fn of_site(&self, site: u32) -> Option<&[Lay]> {
        self.sites.get(&site).map(Vec::as_slice)
    }

    /// Lays every mount of the units in `input` with a rigged model in `world`.
    pub fn update(&mut self, world: &World, input: &AimInput<'_>) {
        let pose_of = |id: UnitId| opensh_sim::pose::pose_in(input.poses, id);
        let target_of = |t: Option<UnitId>| {
            let t = t?;
            let pose = *pose_of(t)?;
            let air = opensh_sim::snapshot::unit_in(input.units, t)
                .is_some_and(|u| u.kind == UnitKind::Aircraft);
            Some((pose, air))
        };
        self.lays.retain(|id, _| pose_of(*id).is_some());
        self.sunk.retain(|id, _| pose_of(*id).is_some());
        self.fall.retain(|id, _| pose_of(*id).is_some());
        for unit in input.units {
            let rigs = world.gun_rigs(unit);
            if rigs.is_empty() || !unit.alive {
                continue;
            }
            let Some(pose) = pose_of(unit.id) else {
                continue;
            };
            let mounts: Vec<MountAim<'_>> = input
                .targets
                .iter()
                .filter(|m| m.unit == unit.id)
                .map(|m| (&*m.gun, target_of(m.target), m.wrecked, m.limits.as_deref()))
                .collect();
            let lays = self.lays.entry(unit.id).or_default();
            let sunk = self.sunk.entry(unit.id).or_default();
            let fall = self.fall.entry(unit.id).or_default();
            let player = input.player.filter(|p| p.unit == unit.id);
            lay_rigs(rigs, lays, (sunk, fall), pose, &mounts, player, input);
        }
        self.sites
            .retain(|s, _| input.sites.iter().any(|v| v.site == *s));
        for site in input.sites {
            let rigs = world.site_rigs(site);
            if rigs.is_empty() || site.destroyed {
                continue;
            }
            let mounts: Vec<MountAim<'_>> = input
                .site_mounts
                .iter()
                .filter(|m| m.site == site.site)
                .map(|m| (&*m.gun, target_of(m.target), false, None))
                .collect();
            let lays = self.sites.entry(site.site).or_default();
            let drops = (&mut Vec::new(), &mut Vec::new());
            lay_rigs(rigs, lays, drops, &site_pose(site), &mounts, None, input);
        }
    }
}

/// The rig (index into `rigs`) of simulation mount `mount` of unit `id` (`targets`: every
/// unit's mounts in order): the n-th rig of a gun name is the n-th mount of that name.
pub fn mount_rig(rigs: &[GunRig], targets: &[MountTarget], id: UnitId, mount: u8) -> Option<usize> {
    let names: Vec<&str> = targets
        .iter()
        .filter(|m| m.unit == id)
        .map(|m| m.gun.name.as_str())
        .collect();
    nth_rig(rigs, &names, mount)
}

/// The rig (index into `rigs`) of a site's gun `gun` (`mounts`: every site's guns in order,
/// [`site_mounts`]), as [`mount_rig`].
pub fn site_rig(rigs: &[GunRig], mounts: &[SiteMount], site: u32, gun: u8) -> Option<usize> {
    let names: Vec<&str> = mounts
        .iter()
        .filter(|m| m.site == site)
        .map(|m| m.gun.name.as_str())
        .collect();
    nth_rig(rigs, &names, gun)
}

/// The rig of mount `mount` of a carrier whose mounts' guns are `names` (mount order): the
/// n-th rig of a gun name is the n-th mount of that name.
fn nth_rig(rigs: &[GunRig], names: &[&str], mount: u8) -> Option<usize> {
    let name = names.get(usize::from(mount))?;
    let nth = names[..usize::from(mount)]
        .iter()
        .filter(|n| n.eq_ignore_ascii_case(name))
        .count();
    rigs.iter()
        .enumerate()
        .filter(|(_, r)| r.name.eq_ignore_ascii_case(name))
        .nth(nth)
        .map(|(i, _)| i)
}

/// The rigs and mounts a frame's flashes are placed on ([`flash_muzzles`]).
#[derive(Debug, Clone, Copy)]
pub struct MuzzleInput<'a> {
    /// Every unit.
    pub units: &'a [UnitView],
    /// Their poses.
    pub poses: &'a [UnitPose],
    /// The units' mounts ([`mount_targets`]).
    pub targets: &'a [MountTarget],
    /// The land sites drawn.
    pub sites: &'a [LandSiteView],
    /// Their guns ([`site_mounts`]).
    pub site_mounts: &'a [SiteMount],
}

/// The muzzles of the frame's posed guns for `CombatTracker::place_flashes`:
/// `(shooter, mount, shot)` → muzzle and bore direction (mission frame; [`World::muzzle`],
/// [`World::site_muzzle`]).
pub fn flash_muzzles<'a>(
    world: &'a World,
    input: MuzzleInput<'a>,
    aims: &'a GunAims,
) -> impl Fn(Shooter, u8, u32) -> Option<(DVec3, DVec3)> + 'a {
    move |shooter, mount, shot| match shooter {
        Shooter::Unit(id) => {
            let unit = opensh_sim::snapshot::unit_in(input.units, id)?;
            let pose = opensh_sim::pose::pose_in(input.poses, id)?;
            world.muzzle(unit, pose, aims, input.targets, mount, shot)
        }
        Shooter::Site(s) => {
            let site = input.sites.iter().find(|v| v.site == s)?;
            world.site_muzzle(site, aims, input.site_mounts, mount, shot)
        }
    }
}

/// The muzzle of `rig` at `lay` for shot `shot` and the bore's direction, on a carrier at
/// `pose` (mission frame).
fn posed_muzzle(rig: &GunRig, lay: Lay, shot: u32, pose: &UnitPose) -> Option<(DVec3, DVec3)> {
    let (p, d) = rig.muzzle(lay, shot)?;
    let turn = pose_rotation(pose.heading, pose.pitch, pose.roll);
    Some((pose_point(pose, p), (turn * d).as_dvec3()))
}

/// Bearing from the bow and elevation that lay a gun standing at `pivot` (model space) on
/// `boat` at `target`: the elevation that brings a surface target's round down to her
/// waterline (`RangeTable::surface_elevation`, as the simulation lays), the line of sight
/// at an aircraft. The bearing and range are the mount's own, from where it stands.
fn lay_on(
    boat: &UnitPose,
    pivot: Vec3,
    target: &UnitPose,
    gun: &GunParams,
    air: bool,
) -> (f64, f64) {
    let from = pose_point(boat, pivot);
    let d = target.position - from;
    let range = d.x.hypot(d.z);
    let bearing = d.x.atan2(-d.z) - boat.heading;
    let elevation = if air {
        d.y.atan2(range.max(1.0))
    } else {
        gun.table.surface_elevation(from, target.position)
    };
    (bearing, elevation)
}

/// Turns the instances of a unit's mounts drawn from `first` on (its model's instances in
/// order) to their lays; `transform` is the unit's pose.
pub(crate) fn pose_instances(
    out: &mut [DrawInstance],
    first: usize,
    rest: &[DrawInstance],
    rigs: &[GunRig],
    lays: &[Lay],
    transform: Mat4,
) {
    for (rig, lay) in rigs.iter().zip(lays) {
        if *lay == Lay::default() {
            continue;
        }
        let (train, barrel) = rig.transforms(*lay);
        for (list, turn) in [
            (&rig.train_instances, train),
            (&rig.barrel_instances, barrel),
        ] {
            for &i in list {
                if let (Some(d), Some(r)) = (out.get_mut(first + i), rest.get(i)) {
                    d.transform = transform * turn * r.transform;
                }
            }
        }
    }
}

/// Swaps wrecked guns for their wreck models in a unit's drawn instances (from `first`; `rest`
/// are the model's instances at rest): a wreck is shrunk out of sight while its mount is
/// whole; once wrecked the wreck shows, turned as the gun was when it was destroyed (its
/// training, once; the wreck is a still model afterwards: twoteam/
/// behaviour_spec_two_team.md 7.4 (A)), and the intact gun is gone at once. `laid` is the
/// rigs' lays and their `sunk` shares (`None`: at rest, whole). `sink` false (a ship broken
/// in two) keeps the intact guns up.
pub(crate) fn pose_wrecks(
    out: &mut [DrawInstance],
    first: usize,
    rest: &[DrawInstance],
    rigs: &[GunRig],
    laid: (Option<&[Lay]>, Option<&[f32]>),
    sink: bool,
    transform: Mat4,
) {
    let (lays, sunk) = laid;
    for (k, rig) in rigs.iter().enumerate() {
        if rig.wreck_instances.is_empty() {
            // No wreck model: the gun drops through the deck (its lay is frozen, so the
            // instances are already posed) and is gone at the bottom.
            let share = sunk.and_then(|s| s.get(k)).copied().filter(|_| sink);
            let Some(share) = share.filter(|s| *s > 0.0 && rig.drop_depth > 0.0) else {
                continue;
            };
            let down = transform
                * Mat4::from_translation(Vec3::new(0.0, -share * rig.drop_depth, 0.0))
                * transform.inverse();
            for &i in &rig.drop_instances {
                if let Some(d) = out.get_mut(first + i) {
                    d.transform = if share >= 1.0 {
                        transform * hidden()
                    } else {
                        down * d.transform
                    };
                }
            }
            continue;
        }
        let share = sunk.and_then(|s| s.get(k)).copied().filter(|_| sink);
        let share = share.unwrap_or(0.0);
        if share <= 0.0 {
            for &i in &rig.wreck_instances {
                if let Some(d) = out.get_mut(first + i) {
                    d.transform = transform * hidden();
                }
            }
            continue;
        }
        let lay = lays.and_then(|l| l.get(k)).copied().unwrap_or_default();
        let (turn, _) = rig.transforms(lay);
        for &i in &rig.wreck_instances {
            if let (Some(d), Some(r)) = (out.get_mut(first + i), rest.get(i)) {
                d.transform = transform * turn * r.transform;
            }
        }
        for &i in &rig.intact_instances {
            if let Some(d) = out.get_mut(first + i) {
                d.transform = transform * hidden();
            }
        }
    }
}

impl World {
    /// The gun mounts of a unit's model (empty without a model or guns).
    pub fn gun_rigs(&self, unit: &UnitView) -> &[GunRig] {
        self.loaded(unit).map_or(&[], |m| &m.guns)
    }

    /// The muzzle of simulation mount `mount` of `unit` for shot `shot` and the bore's
    /// direction (mission frame), from its model's gun posed at `pose` and its current lay
    /// in `aims` (`targets`: every unit's mounts, [`mount_targets`]; the n-th rig of a gun
    /// name is the n-th mount of that name, as [`GunAims::update`] lays them). `None`
    /// without a loaded model or a rig with a muzzle for the mount.
    pub fn muzzle(
        &self,
        unit: &UnitView,
        pose: &UnitPose,
        aims: &GunAims,
        targets: &[MountTarget],
        mount: u8,
        shot: u32,
    ) -> Option<(DVec3, DVec3)> {
        let rigs = self.gun_rigs(unit);
        let i = mount_rig(rigs, targets, unit.id, mount)?;
        let rig = &rigs[i];
        let lay = aims
            .of(unit.id)
            .and_then(|l| l.get(i))
            .copied()
            .unwrap_or_default();
        posed_muzzle(rig, lay, shot, pose)
    }

    /// The gun mounts of a land site's model (empty without a loaded model or guns).
    pub fn site_rigs(&self, site: &LandSiteView) -> &[GunRig] {
        self.land_sites.rigs(site)
    }

    /// The muzzle of gun `gun` of land site `site` for shot `shot` and the bore's direction
    /// (mission frame), as [`World::muzzle`] (`mounts`: every site's guns, [`site_mounts`]).
    pub fn site_muzzle(
        &self,
        site: &LandSiteView,
        aims: &GunAims,
        mounts: &[SiteMount],
        gun: u8,
        shot: u32,
    ) -> Option<(DVec3, DVec3)> {
        let rigs = self.site_rigs(site);
        let i = site_rig(rigs, mounts, site.site, gun)?;
        let lay = aims
            .of_site(site.site)
            .and_then(|l| l.get(i))
            .copied()
            .unwrap_or_default();
        posed_muzzle(&rigs[i], lay, shot, &site_pose(site))
    }

    /// The station eyes of a boat with every camera on a gun moved with the gun's lay.
    pub fn posed_station_eyes(&self, unit: &UnitView, aims: &GunAims) -> StationEyes {
        let mut eyes = self.shape(unit).stations;
        let (rigs, Some(lays)) = (self.gun_rigs(unit), aims.of(unit.id)) else {
            return eyes;
        };
        let pose = |e: &mut StationEye| {
            for (rig, lay) in rigs.iter().zip(lays) {
                if let Some(m) = rig.transform_of(e.node, *lay) {
                    e.position = m.transform_point3(e.position);
                    return;
                }
            }
        };
        for e in [&mut eyes.deck_gun, &mut eyes.deck_sight]
            .into_iter()
            .flatten()
        {
            pose(e);
        }
        for f in eyes.flak.iter_mut().flatten() {
            pose(&mut f.eye);
        }
        eyes
    }
}

#[cfg(test)]
mod tests;
