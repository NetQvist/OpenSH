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
use std::sync::Arc;

use glam::{DVec3, Mat4, Vec3};
use opensh_assets::Model;
use opensh_render::DrawInstance;
use opensh_sim::guns::{GunParams, GunRole};
use opensh_sim::land::LandSiteView;
use opensh_sim::snapshot::UnitView;
use opensh_sim::{SimState, UnitId, UnitKind};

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
    /// Training arc (rad from the bow, clockwise; `None` = all round) and speed (rad/s).
    arc: Option<(f64, f64)>,
    train_speed: f64,
    /// Elevation limits (rad) and speed (rad/s).
    elevation: (f64, f64),
    elevation_speed: f64,
    /// The muzzles at rest (model space; [`opensh_assets::Turret::muzzles`]).
    muzzles: Vec<Vec3>,
    /// The bore's direction at rest (model space): the elevating node's forward (−z).
    bore: Vec3,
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
        let world = opensh_app::sinking::node_transforms(model);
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
                })
            })
            .collect()
    }

    /// The lay (training and elevation away from rest, rad) that points the gun at a
    /// bearing from the bow and an elevation (model space), inside the mount's limits: the
    /// arc in bearings from the bow, the elevation limits in the training node's frame
    /// (level on a level deck).
    pub fn lay_for(&self, bearing: f64, elevation: f64) -> Lay {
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
            elevation: up.clamp(self.elevation.0, self.elevation.1) - self.rest_elevation,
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

/// A simulation gun mount and its target (every unit's mounts, in mount order), captured
/// with the combat view (`crate::combat::CombatView`).
#[derive(Debug, Clone, PartialEq)]
pub struct MountTarget {
    /// The unit carrying it.
    pub unit: UnitId,
    /// The gun (its name matches the model's turret; its range table gives the elevation).
    pub gun: Arc<GunParams>,
    /// The unit it is laid on, if any.
    pub target: Option<UnitId>,
}

/// Every unit's mounts with their targets.
pub fn mount_targets(state: &SimState) -> Vec<MountTarget> {
    state
        .ids()
        .flat_map(|id| {
            state.guns.mounts(id).iter().map(move |m| MountTarget {
                unit: id,
                gun: m.gun.clone(),
                target: m.target(),
            })
        })
        .collect()
}

/// A land site's gun and its target (every site's guns, in gun order), captured with the
/// combat view: the simulation keeps a site's guns by name only, so the gun is the
/// library's of that name (a stand-in of its role and name without one).
#[derive(Debug, Clone, PartialEq)]
pub struct SiteMount {
    /// The site (index in `LandState::sites`).
    pub site: u32,
    /// The gun (its name matches the model's turret; its range table gives the elevation).
    pub gun: Arc<GunParams>,
    /// The boat it fires at, if any.
    pub target: Option<UnitId>,
}

/// Every land site's guns with their targets (the site's).
pub fn site_mounts(state: &SimState) -> Vec<SiteMount> {
    let lib = state.guns.library.as_deref();
    state
        .land
        .active()
        .flat_map(|(i, s)| {
            let target = s.target.filter(|_| s.in_action()).map(UnitId);
            s.guns.iter().map(move |g| {
                let gun = lib
                    .and_then(|l| l.guns.get(&g.name.to_ascii_lowercase()))
                    .cloned()
                    .unwrap_or_else(|| {
                        let stand_in = if g.anti_aircraft {
                            GunParams::stand_in_flak()
                        } else {
                            GunParams::stand_in_deck_gun()
                        };
                        Arc::new(GunParams {
                            name: g.name.clone(),
                            role: if g.anti_aircraft {
                                GunRole::AntiAircraft
                            } else {
                                GunRole::Surface
                            },
                            ..stand_in
                        })
                    });
                SiteMount {
                    site: i as u32,
                    gun,
                    target,
                }
            })
        })
        .collect()
}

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
    /// The land sites' (by site index).
    sites: HashMap<u32, Vec<Lay>>,
}

/// A simulation mount as a rig lays it: its gun and its target's pose, if it has one
/// (with whether the target flies).
type MountAim<'a> = (&'a GunParams, Option<(UnitPose, bool)>);

/// Lays `rigs` (their lays in `lays`) of a mount standing at `pose` on the targets of the
/// simulation's `mounts` (in mount order: the n-th rig of a gun name is the n-th mount of
/// that name); the rig carrying `player`'s eye follows the view instead.
fn lay_rigs(
    rigs: &[GunRig],
    lays: &mut Vec<Lay>,
    pose: &UnitPose,
    mounts: &[MountAim<'_>],
    player: Option<PlayerAim>,
    input: &AimInput<'_>,
) {
    lays.resize(rigs.len(), Lay::default());
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (rig, lay) in rigs.iter().zip(lays.iter_mut()) {
        let nth = seen.entry(rig.name.as_str()).or_insert(0);
        let mount = mounts
            .iter()
            .filter(|m| m.0.name.eq_ignore_ascii_case(&rig.name))
            .nth(*nth);
        *nth += 1;
        let (want, seconds) = if let Some(p) = player.filter(|p| rig.carries(p.eye_node)) {
            (rig.lay_for(p.bearing, p.elevation), input.wall_seconds)
        } else if let Some((gun, Some((t, air)))) = mount {
            let (bearing, elevation) = lay_on(pose, t, gun, *air);
            (rig.lay_for(bearing, elevation), input.sim_seconds)
        } else {
            (Lay::default(), input.sim_seconds)
        };
        *lay = rig.slew(*lay, want, seconds);
    }
}

impl GunAims {
    /// The lays of a unit's rigs (rig order), if laid.
    pub fn of(&self, id: UnitId) -> Option<&[Lay]> {
        self.lays.get(&id).map(Vec::as_slice)
    }

    /// The lays of a land site's rigs (rig order), if laid.
    pub fn of_site(&self, site: u32) -> Option<&[Lay]> {
        self.sites.get(&site).map(Vec::as_slice)
    }

    /// Lays every mount of the units in `input` with a rigged model in `world`.
    pub fn update(&mut self, world: &World, input: &AimInput<'_>) {
        let pose_of = |id: UnitId| {
            input
                .poses
                .get(id.index())
                .filter(|p| p.id == id)
                .or_else(|| input.poses.iter().find(|p| p.id == id))
        };
        let target_of = |t: Option<UnitId>| {
            let t = t?;
            let pose = *pose_of(t)?;
            let air = input
                .units
                .get(t.index())
                .is_some_and(|u| u.id == t && u.kind == UnitKind::Aircraft);
            Some((pose, air))
        };
        self.lays.retain(|id, _| pose_of(*id).is_some());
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
                .map(|m| (&*m.gun, target_of(m.target)))
                .collect();
            let lays = self.lays.entry(unit.id).or_default();
            let player = input.player.filter(|p| p.unit == unit.id);
            lay_rigs(rigs, lays, pose, &mounts, player, input);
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
                .map(|m| (&*m.gun, target_of(m.target)))
                .collect();
            let lays = self.sites.entry(site.site).or_default();
            lay_rigs(rigs, lays, &site_pose(site), &mounts, None, input);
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
            let unit = input.units.get(id.index()).filter(|u| u.id == id)?;
            let pose = input
                .poses
                .get(id.index())
                .filter(|p| p.id == id)
                .or_else(|| input.poses.iter().find(|p| p.id == id))?;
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

/// Bearing from the bow and elevation that lay a gun on `boat` at `target`: the range
/// table's elevation for a surface target, the line of sight at an aircraft.
fn lay_on(boat: &UnitPose, target: &UnitPose, gun: &GunParams, air: bool) -> (f64, f64) {
    let d = target.position - boat.position;
    let range = d.x.hypot(d.z);
    let bearing = d.x.atan2(-d.z) - boat.heading;
    let elevation = if air {
        d.y.atan2(range.max(1.0))
    } else {
        gun.table
            .at(range)
            .map_or(gun.elevation.1.to_radians(), |p| p.elevation)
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
mod tests {
    use super::*;
    use opensh_assets::{ModelNode, Turret};
    use std::f64::consts::PI;

    fn node(name: &str, parent: Option<usize>, local: Mat4) -> ModelNode {
        ModelNode {
            name: name.into(),
            parent,
            local,
        }
    }

    /// A gun facing aft (its slot turned half round) 2 m to starboard: root, training
    /// node, body with a camera 1 m behind the pivot (forward of it as the gun faces).
    fn aft_gun() -> Model {
        Model {
            nodes: vec![
                node(
                    "cfg#A01",
                    None,
                    Mat4::from_rotation_translation(
                        glam::Quat::from_rotation_y(std::f32::consts::PI),
                        Vec3::new(2.0, 5.0, 0.0),
                    ),
                ),
                node("Gun_Rotation", Some(0), Mat4::IDENTITY),
                node("Gun_Body", Some(1), Mat4::from_translation(Vec3::Y)),
                node(
                    "DMY_Gun_Camera",
                    Some(2),
                    Mat4::from_translation(Vec3::new(0.0, 0.0, 1.0)),
                ),
                node("Other", Some(0), Mat4::IDENTITY),
            ],
            turrets: vec![Turret {
                name: "Gun".into(),
                root: 0,
                train: 1,
                barrel: Some(2),
                traverse: (0.0, 360.0),
                traverse_speed: 90.0,
                elevation: (-10.0, 75.0),
                elevation_speed: 45.0,
                muzzles: Vec::new(),
                fire: 2,
                muzzle_offsets: Vec::new(),
            }],
            ..Model::default()
        }
    }

    #[test]
    fn rigs_rest_aft_and_lay_on_a_bearing() {
        let rig = &GunRig::of(&aft_gun(), &[])[0];
        assert_eq!(rig.train_nodes, 1..4);
        assert_eq!(rig.barrel_nodes, 2..4);
        // At rest it faces aft (model space), straight ahead of its turned slot.
        assert!(rig.rest_yaw.abs() < 1e-5, "{}", rig.rest_yaw);
        assert!((bearing_elevation(rig.bore).0 - PI).abs() < 1e-5);
        assert!(rig.arc.is_none());
        // Aft and level: no lay; abeam to starboard: a quarter turn back (anticlockwise).
        let lay = rig.lay_for(PI, 0.0);
        assert!(lay.train.abs() < 1e-6 && lay.elevation.abs() < 1e-6);
        let lay = rig.lay_for(0.5 * PI, 2.0);
        assert!((lay.train + 0.5 * PI).abs() < 1e-6);
        assert!((lay.elevation - 75f64.to_radians()).abs() < 1e-6);
    }

    #[test]
    fn the_camera_rides_with_the_gun() {
        let model = aft_gun();
        let rig = &GunRig::of(&model, &[])[0];
        let world = opensh_app::sinking::node_transforms(&model);
        let cam = world[3].transform_point3(Vec3::ZERO);
        // At rest the gun looks aft; the camera 1 m behind the pivot sits forward of it.
        assert!(cam.abs_diff_eq(Vec3::new(2.0, 6.0, -1.0), 1e-5), "{cam}");
        // Trained to starboard (from aft: 90° anticlockwise): the camera swings inboard.
        let lay = rig.lay_for(0.5 * PI, 0.0);
        let m = rig.transform_of(3, lay).unwrap();
        let p = m.transform_point3(cam);
        assert!(p.abs_diff_eq(Vec3::new(1.0, 6.0, 0.0), 1e-5), "{p}");
        // Elevated: the camera behind the trunnion drops.
        let up = rig
            .transform_of(
                3,
                Lay {
                    train: 0.0,
                    elevation: 0.3,
                },
            )
            .unwrap();
        assert!(up.transform_point3(cam).y < cam.y);
        // Nodes off the gun do not move.
        assert!(rig.transform_of(4, lay).is_none());
    }

    /// A deck gun as on the VIIC's casing, 8 m forward of the tower (at z = 0): slot on the
    /// deck facing the bow, training node, elevating body 0.85 m up, the barrel's tip
    /// 2.75 m forward of the trunnions; a flak mount on the tower behind it.
    fn deck_gun_and_flak() -> Model {
        let slot = Vec3::new(0.0, 1.75, -8.05);
        Model {
            nodes: vec![
                node("cfg#M01", None, Mat4::from_translation(slot)),
                node("Deck_Rotation", Some(0), Mat4::IDENTITY),
                node("Deck_Body", Some(1), Mat4::from_translation(0.85 * Vec3::Y)),
                node(
                    "cfg#F01",
                    None,
                    Mat4::from_translation(Vec3::new(0.0, 3.8, 1.3)),
                ),
                node("Flak_Rotation", Some(3), Mat4::IDENTITY),
            ],
            turrets: vec![
                Turret {
                    name: "88mm_Deck".into(),
                    root: 0,
                    train: 1,
                    barrel: Some(2),
                    traverse: (0.0, 360.0),
                    traverse_speed: 10.0,
                    elevation: (-10.0, 30.0),
                    elevation_speed: 10.0,
                    muzzles: vec![slot + Vec3::new(0.0, 0.85, -2.75)],
                    fire: 2,
                    muzzle_offsets: Vec::new(),
                },
                Turret {
                    name: "20mm_Flak".into(),
                    root: 3,
                    train: 4,
                    barrel: None,
                    traverse: (0.0, 360.0),
                    traverse_speed: 30.0,
                    elevation: (-10.0, 90.0),
                    elevation_speed: 30.0,
                    muzzles: vec![Vec3::new(-0.1, 3.8, 0.3), Vec3::new(0.1, 3.8, 0.3)],
                    fire: 4,
                    muzzle_offsets: Vec::new(),
                },
            ],
            ..Model::default()
        }
    }

    #[test]
    fn the_deck_gun_fires_from_its_barrel_tip_forward_of_the_tower() {
        let rigs = GunRig::of(&deck_gun_and_flak(), &[]);
        // The simulation lists the flak first: its mount 1 is the deck gun's rig 0.
        let gun = |name: &str| MountTarget {
            unit: UnitId(3),
            gun: Arc::new(GunParams {
                name: name.into(),
                ..GunParams::stand_in_deck_gun()
            }),
            target: None,
        };
        let targets = [gun("20mm_flak"), gun("88mm_Deck")];
        assert_eq!(mount_rig(&rigs, &targets, UnitId(3), 1), Some(0));
        assert_eq!(mount_rig(&rigs, &targets, UnitId(3), 0), Some(1));
        assert_eq!(mount_rig(&rigs, &targets, UnitId(4), 0), None);
        let pose = UnitPose {
            id: UnitId(3),
            position: DVec3::new(100.0, 0.0, 200.0),
            heading: 0.5 * PI,
            pitch: 0.0,
            roll: 0.0,
        };
        let at = |lay: Lay| {
            let (p, d) = rigs[0].muzzle(lay, 0).unwrap();
            let turn = pose_rotation(pose.heading, pose.pitch, pose.roll);
            (pose_point(&pose, p), (turn * d).as_dvec3())
        };
        let near = |a: DVec3, b: DVec3| a.abs_diff_eq(b, 1e-4);
        // At rest, heading east: 10.8 m ahead of the boat's centre (the tower), 2.6 m up,
        // the bore along the bow.
        let (p, d) = at(Lay::default());
        assert!(near(p, DVec3::new(110.8, 2.6, 200.0)), "{p}");
        assert!(near(d, DVec3::X), "{d}");
        // Trained abeam to starboard: the tip swings 2.75 m to the boat's right, south.
        let (p, _) = at(rigs[0].lay_for(0.5 * PI, 0.0));
        assert!(near(p, DVec3::new(108.05, 2.6, 202.75)), "{p}");
        // Elevated 30°: the tip rises about the trunnions.
        let (p, d) = at(rigs[0].lay_for(0.0, 30f64.to_radians()));
        let (s, c) = 30f64.to_radians().sin_cos();
        assert!(
            near(p, DVec3::new(108.05 + 2.75 * c, 2.6 + 2.75 * s, 200.0)),
            "{p}"
        );
        assert!((d.y - s).abs() < 1e-5, "{d}");
        // The flak's two barrels fire in turn.
        let a = rigs[1].muzzle(Lay::default(), 0).unwrap().0;
        let b = rigs[1].muzzle(Lay::default(), 1).unwrap().0;
        assert!((a.x + 0.1).abs() < 1e-6 && (b.x - 0.1).abs() < 1e-6);
        assert_eq!(rigs[1].muzzle(Lay::default(), 2).unwrap().0, a);
    }

    #[test]
    fn a_land_site_lays_its_gun_on_the_boat_and_fires_from_the_tip() {
        let rigs = GunRig::of(&deck_gun_and_flak(), &[]);
        let gun = Arc::new(GunParams {
            name: "88mm_Deck".into(),
            ..GunParams::stand_in_deck_gun()
        });
        let mounts = [SiteMount {
            site: 4,
            gun: gun.clone(),
            target: Some(UnitId(0)),
        }];
        assert_eq!(site_rig(&rigs, &mounts, 4, 0), Some(0));
        assert_eq!(site_rig(&rigs, &mounts, 5, 0), None);
        // A site facing north on a 20 m cliff, the boat 3 km due east.
        let site = LandSiteView {
            site: 4,
            position: DVec3::new(0.0, 20.0, 0.0),
            ..LandSiteView::default()
        };
        let pose = site_pose(&site);
        let boat = UnitPose {
            id: UnitId(0),
            position: DVec3::new(3000.0, 0.0, 0.0),
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
        };
        let input = AimInput {
            units: &[],
            poses: &[],
            targets: &[],
            player: None,
            sim_seconds: None,
            wall_seconds: None,
            sites: &[],
            site_mounts: &[],
        };
        let mut lays = Vec::new();
        lay_rigs(
            &rigs,
            &mut lays,
            &pose,
            &[(&*gun, Some((boat, false)))],
            None,
            &input,
        );
        let (p, d) = posed_muzzle(&rigs[0], lays[0], 0, &pose).unwrap();
        // Trained abeam to the east, elevated by the range table, the tip on the cliff.
        assert!(d.x > 0.9 && d.z.abs() < 1e-3 && d.y > 0.0, "{d}");
        assert!((p.y - 22.6).abs() < 0.5, "{p}");
        // The flak, with no mount of its name, stays at rest.
        assert_eq!(lays[1], Lay::default());
    }

    #[test]
    fn a_mount_on_a_sloping_deck_lays_where_it_is_told() {
        // The deck gun's slot pitched 5° bow-down (the sheer): it trains about its own
        // tilted axis, so the lay makes up for the slope.
        let mut model = deck_gun_and_flak();
        model.nodes[0].local = Mat4::from_translation(Vec3::new(0.0, 1.75, -8.05))
            * Mat4::from_rotation_x(-5f32.to_radians());
        let rig = &GunRig::of(&model, &[])[0];
        for (bearing, elevation) in [(0.0, 0.0), (PI, 0.0), (0.5 * PI, 0.3), (4.0, 0.1)] {
            let (_, dir) = rig.muzzle(rig.lay_for(bearing, elevation), 0).unwrap();
            let (b, e) = bearing_elevation(dir);
            assert!(wrap(b - bearing).abs() < 1e-4, "{bearing}: {b}");
            assert!((e - elevation).abs() < 1e-4, "{elevation}: {e}");
        }
    }

    #[test]
    fn slewing_keeps_to_the_speeds_and_the_short_way() {
        let rig = &GunRig::of(&aft_gun(), &[])[0];
        let from = Lay {
            train: 170f64.to_radians(),
            elevation: 0.0,
        };
        let to = Lay {
            train: -170f64.to_radians(),
            elevation: 1.0,
        };
        let one = rig.slew(from, to, Some(0.1));
        // 9° of training (90°/s) across ±180°, 4.5° of elevation.
        assert!(
            (one.train - 179f64.to_radians()).abs() < 1e-9,
            "{}",
            one.train
        );
        assert!((one.elevation - 4.5f64.to_radians()).abs() < 1e-9);
        assert_eq!(rig.slew(from, to, None), to);
    }

    #[test]
    fn limited_arcs_clamp_to_the_nearer_edge() {
        let mut model = aft_gun();
        model.turrets[0].traverse = (30.0, 330.0);
        model.nodes[0].local = Mat4::IDENTITY;
        let rig = &GunRig::of(&model, &[])[0];
        assert!(rig.rest_yaw.abs() < 1e-6 || (rig.rest_yaw - TAU).abs() < 1e-6);
        let lay = rig.lay_for(10f64.to_radians(), 0.0);
        assert!((lay.train - 30f64.to_radians()).abs() < 1e-6);
        let lay = rig.lay_for(-10f64.to_radians(), 0.0);
        assert!((wrap(lay.train) - wrap(330f64.to_radians())).abs() < 1e-6);
    }
}
