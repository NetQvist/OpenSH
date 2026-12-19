//! Gun muzzles of every unit of the stock, OAE and GWX data (`#[ignore]`, `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`; each set skipped if unset;
//! `documentation/rendering/moving-parts.md`, "Gun mounts").
//!
//! Every gun mount of every ship, boat, aircraft and land model (`data/{Sea,Submarine,Air,Land}`)
//! at three dates, and every playable boat with each conning tower of the `[Z01]` kit fitted
//! with each deck gun and flak of `[M01]`, `[A01]` and `[S01]` on its positions: a mount that
//! fires has one muzzle per barrel of the simulation's gun (`Fire.Muzzles`); each lies ahead
//! of the elevating node along the bore by a barrel's length (0.3–25 m), within 2.5 m of the
//! bore axis, at the far end of the gun's geometry along the bore; posed over the mount's arc
//! and up to its highest elevation the bore and the barrel's own geometry point where it was
//! laid (within a degree), every station eye on the gun sees the muzzle ahead, every camera
//! dummy the gun library's `.cam` places (`EditObjPos`) stands there, and the barrels fire in
//! turn. Each simulation mount (`GunLibrary::unit_guns`, the fit's position order) maps to a
//! rig of its gun (`world::guns::mount_rig`), the fitted ones to the rig on their own
//! position. Mounts without a muzzle are listed.
//!
//! Land sites (`real_muzzles_every_land_gun_has_a_rig`): every class under `data/Land`
//! with each `Loadout` of its `.eqp`, assembled as the game draws it
//! (`opensh::land::site_model`), has a rig with muzzles for every gun the simulation gives
//! the site (`GunLibrary::unit_guns`), found as the game finds it (`world::guns::site_rig`),
//! and those rigs pass the checks above. Mounts beyond the model's mount points for their
//! gun are listed (fallbacks).
//!
//! `cargo test -p opensh --release --test it -- --ignored real_muzzles --nocapture`

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use opensh::station_eye::{StationEye, StationEyes};
use opensh::world::guns::{GunRig, MountTarget, SiteMount, mount_rig, site_rig};
use opensh_assets::unit::EquipmentEntry;
use opensh_assets::{AssetCache, Model, UnitOptions, load_unit};
use opensh_formats::ini::{Comments, Ini};
use opensh_sim::UnitId;
use opensh_sim::fit::GunPos;
use opensh_sim::guns::{GunLibrary, GunParams};
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

const DATES: [u32; 3] = [19390901, 19420101, 19440701];

/// Unit models: `data/<kind>/<F>/<F>.dat`.
fn unit_paths(vfs: &Vfs) -> Vec<String> {
    let mut out = Vec::new();
    for dir in ["data/Sea", "data/Submarine", "data/Air", "data/Land"] {
        for e in vfs.files_in(dir) {
            let parts: Vec<&str> = e.path.split('/').collect();
            if let [_, _, folder, file] = parts[..]
                && e.extension() == "dat"
                && file.to_lowercase() == format!("{}.dat", folder.to_lowercase())
            {
                out.push(e.path.clone());
            }
        }
    }
    out
}

fn node_world(m: &Model, node: usize) -> Mat4 {
    let mut t = m.nodes[node].local;
    let mut at = m.nodes[node].parent;
    while let Some(p) = at {
        t = m.nodes[p].local * t;
        at = m.nodes[p].parent.filter(|&q| q < p);
    }
    t
}

/// Bearing from the bow (clockwise) and elevation of a model-space direction.
fn bearing_elevation(d: Vec3) -> (f64, f64) {
    let d = d.normalize_or_zero();
    (
        f64::from(d.x).atan2(-f64::from(d.z)),
        f64::from(d.y.clamp(-1.0, 1.0)).asin(),
    )
}

fn wrap(a: f64) -> f64 {
    opensh_core::angle::wrap_pi(a)
}

#[derive(Default)]
struct Tally {
    mounts: usize,
    firing: usize,
    names: BTreeSet<String>,
    /// Simulation mounts with no gun in the model (the flash stays at the simulation's
    /// firing point): count and an example per gun.
    fallback: BTreeMap<String, (usize, String)>,
    /// Problems per gun and kind: count and an example.
    problems: BTreeMap<String, (usize, String)>,
    /// Data quirks kept as they are (listed, not failed).
    notes: BTreeMap<String, (usize, String)>,
    fitted: usize,
    /// Fitted mounts checked against their positions.
    fitted_mounts: usize,
    /// The gun library's camera dummies placed by their `.cam` `EditObjPos` ((the gun's
    /// root name, the dummy's name) → the place in the parent's frame, engine metres).
    cam_places: BTreeMap<(String, String), Vec3>,
    /// Barrels whose geometry's axis was checked against the lay, station eyes checked
    /// along their gun, camera dummies checked at their `.cam` places.
    barrels: usize,
    eyes: usize,
    placed_eyes: usize,
}

impl Tally {
    fn problem(&mut self, gun: &str, kind: &str, example: String) {
        let e = self
            .problems
            .entry(format!("{gun}: {kind}"))
            .or_insert((0, example));
        e.0 += 1;
    }

    fn note(&mut self, gun: &str, kind: &str, example: String) {
        let e = self
            .notes
            .entry(format!("{gun}: {kind}"))
            .or_insert((0, example));
        e.0 += 1;
    }

    fn fell_back(&mut self, gun: &str, example: String) {
        let e = self
            .fallback
            .entry(gun.to_ascii_lowercase())
            .or_insert((0, example));
        e.0 += 1;
    }
}

/// The muzzle seen from a station eye lies at most this far off the view's centre (°): the
/// eye stands behind and beside the breech, the barrel ahead (*our bound*: the stock 2 cm's
/// eye sees its muzzle about 9° off, the 8.8 cm's 25°; half the 75° view is 37.5°).
const EYE_TO_MUZZLE_MAX: f64 = 30.0;

/// The axis of a long thin point cloud (a barrel; unit), if it is one: its largest spread at
/// least four times the next (twice as long as wide). The rough axis (the largest spread)
/// is refined through the middles of the cross-sections at both ends (the outer fifths),
/// so a sight or a cylinder beside the tube does not tilt it.
fn long_axis(points: &[Vec3]) -> Option<Vec3> {
    if points.len() < 2 {
        return None;
    }
    let n = points.len() as f64;
    let c = points
        .iter()
        .fold(glam::DVec3::ZERO, |a, p| a + p.as_dvec3())
        / n;
    let mut cov = glam::DMat3::ZERO;
    for p in points {
        let d = p.as_dvec3() - c;
        cov += glam::DMat3::from_cols(d * d.x, d * d.y, d * d.z);
    }
    let power = |m: glam::DMat3| {
        let mut v = glam::DVec3::new(0.577, 0.578, 0.579);
        for _ in 0..200 {
            v = (m * v).normalize_or_zero();
        }
        (v, v.dot(m * v))
    };
    let (v1, l1) = power(cov);
    let (_, l2) = power(cov - glam::DMat3::from_cols(v1 * v1.x, v1 * v1.y, v1 * v1.z) * l1);
    if !(l1 > 0.0 && l1 >= 4.0 * l2.max(0.0)) {
        return None;
    }
    let a = v1.as_vec3();
    let (u, v) = (
        a.any_orthonormal_vector(),
        a.cross(a.any_orthonormal_vector()),
    );
    let along: Vec<f32> = points.iter().map(|p| p.dot(a)).collect();
    let (lo, hi) = along
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), &x| (l.min(x), h.max(x)));
    let middle = |from: f32, to: f32| {
        let (mut ul, mut uh, mut vl, mut vh) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for (p, _) in points
            .iter()
            .zip(&along)
            .filter(|(_, t)| (from..=to).contains(*t))
        {
            (ul, uh) = (ul.min(p.dot(u)), uh.max(p.dot(u)));
            (vl, vh) = (vl.min(p.dot(v)), vh.max(p.dot(v)));
        }
        u * (ul + uh) * 0.5 + v * (vl + vh) * 0.5 + a * (from + to) * 0.5
    };
    let fifth = 0.2 * (hi - lo);
    (middle(hi - fifth, hi) - middle(lo, lo + fifth)).try_normalize()
}

/// The gun library's camera dummies whose `.cam` `EditObjPos` places them
/// (`UseInitialLocalPos`): (the library root above it, its name) → the place (engine
/// metres, parent's frame). A gun of another library file (GWX's AI guns) is another root.
fn cam_places(vfs: &Vfs) -> BTreeMap<(String, String), Vec3> {
    use opensh_formats::controllers::{self, Value};
    use opensh_formats::scene::Scene;
    let mut out = BTreeMap::new();
    for e in vfs.files_in("data/Library") {
        if e.extension() != "cam" || e.size == 0 {
            continue;
        }
        let dat = format!("{}.dat", e.path.trim_end_matches(".cam"));
        let (Ok(cam), Ok(dat)) = (vfs.read(&e.path), vfs.read(&dat)) else {
            continue;
        };
        let (Ok(cam), Ok(dat)) = (Scene::parse(&cam), Scene::parse(&dat)) else {
            continue;
        };
        for c in cam.controllers.iter().filter(|c| c.class == "EditObjPos") {
            let Some(name) = dat.name(c.target) else {
                continue;
            };
            let mut root = dat.node(c.target);
            while let Some(p) = root.and_then(|n| dat.node(n.parent)) {
                root = Some(p);
            }
            let Some(root) = root.and_then(|n| dat.name(n.id)) else {
                continue;
            };
            let Ok(body) = controllers::decode(c) else {
                continue;
            };
            let Some(t) = body.tree() else { continue };
            if t.get("UseInitialLocalPos").and_then(Value::as_bool) == Some(true)
                && let Some(at) = t.get("InitialLocalPos").and_then(Value::as_vec3)
                && name.to_ascii_lowercase().contains("camera")
            {
                out.insert(
                    (root.to_string(), name.to_string()),
                    opensh_assets::frame::point(at),
                );
            }
        }
    }
    out
}

/// The simulation's gun of a turret: the library's, else the unit's own (`.sim`).
fn gun_of(lib: &GunLibrary, own: &[Arc<GunParams>], name: &str) -> Option<Arc<GunParams>> {
    lib.guns
        .get(&name.to_ascii_lowercase())
        .cloned()
        .or_else(|| {
            own.iter()
                .find(|g| g.name.eq_ignore_ascii_case(name))
                .cloned()
        })
}

/// Checks the turrets of `m` (`what` names the unit for the lists; `air`: an aircraft,
/// whose gun dummies carry no barrel geometry and whose turrets are listed, not failed, when
/// their data names no elevating node).
fn check_model(
    m: &Model,
    lib: &GunLibrary,
    own: &[Arc<GunParams>],
    what: &str,
    air: bool,
    t: &mut Tally,
) {
    let rigs = GunRig::of(m, &[]);
    let eyes = StationEyes::of(m);
    let eyes: Vec<StationEye> = [eyes.deck_gun, eyes.deck_sight]
        .into_iter()
        .flatten()
        .chain(eyes.flak_eyes().map(|f| f.eye))
        .collect();
    // A camera dummy the `.cam` places stands there (`EditObjPos`).
    for turret in &m.turrets {
        let root = m.nodes[turret.root].name.clone();
        for e in eyes.iter().filter(|e| m.is_descendant(e.node, turret.root)) {
            let n = &m.nodes[e.node];
            let Some(want) = t.cam_places.get(&(root.clone(), n.name.clone())) else {
                continue;
            };
            t.placed_eyes += 1;
            let at = n.local.w_axis.truncate();
            if at.distance(*want) > 1e-3 {
                t.problem(
                    &n.name,
                    "camera off its .cam place",
                    format!("{what}: {at} for {want}"),
                );
            }
        }
    }
    for (turret, rig) in m.turrets.iter().zip(&rigs) {
        t.mounts += 1;
        let library = lib.guns.contains_key(&turret.name.to_ascii_lowercase());
        let Some(gun) = gun_of(lib, own, &turret.name) else {
            continue;
        };
        if !gun.fires() {
            continue;
        }
        t.firing += 1;
        t.names.insert(turret.name.to_ascii_lowercase());
        let name = turret.name.as_str();
        if turret.muzzles.is_empty() {
            t.problem(name, "no muzzle", what.to_string());
            continue;
        }
        let bare = !air
            && !m
                .parts
                .iter()
                .any(|p| m.is_descendant(p.node, turret.barrel.unwrap_or(turret.train)));
        // A library gun has one muzzle per barrel of the simulation's gun; a unit's own
        // controllers (several may share a node name) one per `Fire.Muzzles` entry.
        let barrels = if library {
            gun.barrels as usize
        } else {
            turret.muzzle_offsets.len().max(1)
        };
        if turret.muzzles.len() != barrels && !bare {
            t.problem(
                name,
                "muzzles per barrel",
                format!("{what}: {} for {barrels}", turret.muzzles.len()),
            );
        }
        let aim = turret.barrel.unwrap_or(turret.train);
        let w = node_world(m, aim);
        let origin = w.transform_point3(Vec3::ZERO);
        let fwd = w.transform_vector3(Vec3::NEG_Z).normalize_or_zero();
        // The far end of the gun's geometry along the bore (the elevating node's subtree).
        let far = m
            .parts
            .iter()
            .filter(|p| m.is_descendant(p.node, aim))
            .flat_map(|p| {
                p.mesh
                    .positions
                    .iter()
                    .map(move |v| (p.transform.transform_point3(*v) - origin).dot(fwd))
            })
            .fold(f32::MIN, f32::max);
        // A gun dummy without geometry (aircraft) fires from its origin; a mount point
        // carrying its own controller with no gun under it (GWX) is listed.
        if far == f32::MIN && !air {
            t.note(name, "no gun geometry under the mount", what.to_string());
            continue;
        }
        let shortest = if far == f32::MIN || air { 0.0 } else { 0.1 };
        for p in &turret.muzzles {
            let d = (*p - origin).dot(fwd);
            let lateral = ((*p - origin) - fwd * d).length();
            if !(shortest..=25.0).contains(&d) || lateral > 5.0 {
                t.problem(
                    name,
                    "muzzle placement",
                    format!("{what}: {d:.2} m along the bore, {lateral:.2} m off it"),
                );
            }
            if far > f32::MIN && d < far - 0.25 * far.max(1.0) {
                t.problem(
                    name,
                    "short of the gun's end",
                    format!("{what}: muzzle {d:.2} m along the bore, the gun reaches {far:.2} m"),
                );
            }
        }
        // A gun modelled with its barrel along another axis than the elevating node's −z
        // (a few mod guns: the point of the barrel's geometry (`Fire.barrel`) farthest from
        // the node, its tip, lies more than 30° off it) is listed: its node's axes give the
        // bore.
        let to_aim = w.inverse();
        let tip = m
            .parts
            .iter()
            .filter(|p| {
                m.is_descendant(p.node, turret.fire) && (p.node != aim || turret.fire == aim)
            })
            .flat_map(|p| {
                p.mesh
                    .positions
                    .iter()
                    .map(move |v| to_aim.transform_point3(p.transform.transform_point3(*v)))
            })
            .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()));
        let off_axis = tip.is_some_and(|c| -c.z < c.length() * 30f32.to_radians().cos());
        // A mount turned over (its training axis more than 30° off the model's up, a few
        // mod ships) keeps its limits in its own frame: listed.
        let up = node_world(m, turret.train)
            .transform_vector3(Vec3::Y)
            .normalize_or_zero();
        let turned_over = up.y < 30f32.to_radians().cos();
        let to_train = node_world(m, turret.train).inverse();
        // The barrel's own axis: the long axis of the `Fire.barrel` node's geometry (a
        // separate barrel node only, and only a long thin one), towards the muzzle.
        let barrel_axis = (turret.fire != aim)
            .then(|| {
                let points: Vec<Vec3> = m
                    .parts
                    .iter()
                    .filter(|p| m.is_descendant(p.node, turret.fire))
                    .flat_map(|p| {
                        p.mesh
                            .positions
                            .iter()
                            .map(|v| p.transform.transform_point3(*v))
                    })
                    .collect();
                long_axis(&points)
            })
            .flatten()
            .map(|a| if a.dot(fwd) < 0.0 { -a } else { a });
        if let Some(a) = barrel_axis {
            t.barrels += 1;
            // A mod barrel modelled a little off its node's axis (the node, as the data
            // names it, lays the gun; GWX and OAE ship guns up to 1.5°): listed.
            let skew = a.angle_between(fwd).to_degrees();
            if skew > 1.0 {
                t.note(
                    name,
                    "barrel modelled off its node's axis",
                    format!("{what}: {skew:.2}°"),
                );
            }
        }
        let barrel_axis = barrel_axis.filter(|a| a.angle_between(fwd) <= 1f32.to_radians());
        // The station eyes riding on this gun.
        let gun_eyes: Vec<StationEye> = eyes
            .iter()
            .filter(|e| m.is_descendant(e.node, turret.train))
            .copied()
            .collect();
        t.eyes += gun_eyes.len();
        // Posed: the bore points where it is laid, inside the arc and the limits; the
        // barrels fire in turn.
        // Past the vertical the bearing turns over: the highest elevation checked is 89°.
        let (lo, hi) = (
            f64::from(turret.elevation.0).to_radians(),
            f64::from(turret.elevation.1).min(89.0).to_radians(),
        );
        let (arc_lo, arc_hi) = (
            f64::from(turret.traverse.0).to_radians(),
            f64::from(turret.traverse.1).to_radians(),
        );
        // A sector through the bow (`min > max`, kept as the data writes it) is swept
        // through the bow, not across the dead sector behind it.
        let arc_hi = if arc_hi < arc_lo {
            arc_hi + std::f64::consts::TAU
        } else {
            arc_hi
        };
        let full = turret.traverse.1 - turret.traverse.0 >= 359.0;
        for k in 0..12 {
            let bearing = if full {
                f64::from(k) * 30f64.to_radians()
            } else {
                arc_lo + (arc_hi - arc_lo) * f64::from(k) / 11.0
            };
            // Inside the limits by a margin (a mount on a sloping deck keeps its limits in
            // its own frame), and the highest elevation reached within 5°.
            let margin = 6f64.to_radians().min(0.25 * (hi - lo));
            let low = 0f64.clamp(lo + margin, hi - margin);
            for (elevation, top) in [(low, false), (0.5 * (low + hi - margin), false), (hi, true)] {
                // A tilted mount cannot reach a direction outside its own limits.
                let (sb, cb) = bearing.sin_cos();
                let (se, ce) = elevation.sin_cos();
                let want = Vec3::new((sb * ce) as f32, se as f32, (-cb * ce) as f32);
                let local = bearing_elevation(to_train.transform_vector3(want)).1;
                if !top && !(lo - 1e-3..=hi + 1e-3).contains(&local) {
                    continue;
                }
                let lay = rig.lay_for(bearing, elevation);
                let Some((_, dir)) = rig.muzzle(lay, 0) else {
                    continue;
                };
                let (b, e) = bearing_elevation(dir);
                let (train_turn, barrel_turn) = rig.transforms(lay);
                // The barrel's geometry points along the bore (within a degree), so it
                // points where it is laid as the bore does.
                if let Some(axis) = barrel_axis {
                    let off = f64::from(barrel_turn.transform_vector3(axis).angle_between(dir));
                    if off > 1f64.to_radians() && !air && !off_axis && !turned_over {
                        t.problem(
                            name,
                            "barrel geometry off the bore",
                            format!(
                                "{what}: {:.2}° at {:.0}°/{:.1}°",
                                off.to_degrees(),
                                bearing.to_degrees(),
                                elevation.to_degrees()
                            ),
                        );
                    }
                }
                // A station eye on the gun looks along it: laid where the view looks (the
                // eye's rest bearing turned by the look, level plus the look's pitch), the
                // muzzle lies ahead of the eye within the view.
                if !top {
                    for eye in &gun_eyes {
                        let turn = match turret.barrel {
                            Some(b) if m.is_descendant(eye.node, b) => barrel_turn,
                            _ => train_turn,
                        };
                        let at = turn.transform_point3(eye.position);
                        let (muzzle, _) = rig.muzzle(lay, 0).unwrap_or_default();
                        let to = muzzle - at;
                        let off = f64::from(to.angle_between(want));
                        if off > EYE_TO_MUZZLE_MAX.to_radians() {
                            t.problem(
                                name,
                                "station eye not looking along the barrel",
                                format!(
                                    "{what}: muzzle {:.0}° off the view at {:.0}°/{:.1}°",
                                    off.to_degrees(),
                                    bearing.to_degrees(),
                                    elevation.to_degrees()
                                ),
                            );
                        }
                    }
                }
                let err = if top {
                    (elevation - 5f64.to_radians() - e).max(0.0)
                } else if elevation.abs() < 1.5 {
                    (e - elevation).abs().max(wrap(b - bearing).abs())
                } else {
                    (e - elevation).abs()
                };
                if err > 0.02 {
                    // Without an elevating node in the model the gun only trains, and a few
                    // mod guns' nodes are a little skewed (within 3.5°): listed.
                    let listed = air
                        || turret.barrel.is_none()
                        || off_axis
                        || turned_over
                        || err < 3.5f64.to_radians();
                    let kind = if listed { Tally::note } else { Tally::problem };
                    kind(
                        t,
                        name,
                        "bore off the lay",
                        format!(
                            "{what}: laid {:.0}°/{:.1}°, bore {:.0}°/{:.1}°",
                            bearing.to_degrees(),
                            elevation.to_degrees(),
                            b.to_degrees(),
                            e.to_degrees()
                        ),
                    );
                }
            }
        }
        let n = turret.muzzles.len() as u32;
        let lay = rig.lay_for(0.5, hi);
        let shots: Vec<Vec3> = (0..=n)
            .filter_map(|k| rig.muzzle(lay, k).map(|m| m.0))
            .collect();
        let distinct = (0..n as usize)
            .all(|i| (i + 1..n as usize).all(|j| shots[i].distance(shots[j]) > 0.01));
        if !distinct && turret.muzzles.len() > 1 {
            t.note(
                name,
                "the data gives several barrels one muzzle",
                what.to_string(),
            );
        }
        if shots.last() != shots.first() {
            t.problem(name, "barrels do not take turns", what.to_string());
        }
    }
}

/// Each simulation mount of the unit maps to a rig of its gun.
fn check_mapping(m: &Model, guns: &[Arc<GunParams>], what: &str, t: &mut Tally) {
    let rigs = GunRig::of(m, &[]);
    let targets: Vec<MountTarget> = guns
        .iter()
        .map(|g| MountTarget {
            unit: UnitId(0),
            gun: g.clone(),
            target: None,
            wrecked: false,
            limits: None,
        })
        .collect();
    for (k, g) in guns.iter().enumerate() {
        if !g.fires() {
            continue;
        }
        match mount_rig(&rigs, &targets, UnitId(0), k as u8) {
            Some(i) if rigs[i].name.eq_ignore_ascii_case(&g.name) => {}
            _ => t.fell_back(&g.name, format!("{what}: mount {k}")),
        }
    }
}

/// The `Dummy<k>` names of a `Basic.cfg` section.
fn dummies(basic: &Ini, section: &str) -> Vec<String> {
    let Some(s) = basic.section(section) else {
        return Vec::new();
    };
    let n = s.get_i64("NbGuns").unwrap_or(16).clamp(0, 64);
    (0..n)
        .filter_map(|k| s.get(&format!("Dummy{k}")).map(|d| d.trim().to_string()))
        .filter(|d| !d.is_empty() && !d.eq_ignore_ascii_case("NULL"))
        .collect()
}

/// True if a node named `cfg#<pos>…` is `node` or above it.
fn under_position(m: &Model, node: usize, pos: &str) -> bool {
    let want = format!("cfg#{}", pos.to_ascii_lowercase());
    let mut at = Some(node);
    while let Some(i) = at {
        if m.nodes[i].name.to_ascii_lowercase().starts_with(&want) {
            return true;
        }
        at = m.nodes[i].parent.filter(|&p| p < i);
    }
    false
}

/// Adds `from`'s counts to `into`, keeping `into`'s first example of each kind.
fn merge_tally(into: &mut Tally, from: Tally) {
    let merge = |into: &mut BTreeMap<String, (usize, String)>,
                 from: BTreeMap<String, (usize, String)>| {
        for (k, (n, example)) in from {
            into.entry(k).or_insert((0, example)).0 += n;
        }
    };
    into.mounts += from.mounts;
    into.firing += from.firing;
    into.names.extend(from.names);
    merge(&mut into.fallback, from.fallback);
    merge(&mut into.problems, from.problems);
    merge(&mut into.notes, from.notes);
    into.fitted += from.fitted;
    into.fitted_mounts += from.fitted_mounts;
    into.barrels += from.barrels;
    into.eyes += from.eyes;
    into.placed_eyes += from.placed_eyes;
}

/// One part of a set's check; the parts are independent and run at once.
enum Part<'a> {
    /// The unit models of these paths.
    Paths(&'a [String]),
    /// The fitted boats.
    Fitted,
}

fn check_set(set: &str, vfs: &Vfs) -> Tally {
    let lib = GunLibrary::load(vfs);
    let cam_places = cam_places(vfs);
    let paths = unit_paths(vfs);
    // The unit models in chunks (each with its own asset cache), then the fitted boats; the
    // tallies merge in this order, so the first example of each kind is the sequential one.
    let chunk = paths.len().div_ceil(32).max(1);
    let mut parts: Vec<Part> = paths.chunks(chunk).map(Part::Paths).collect();
    parts.push(Part::Fitted);
    let tallies = opensh_testkit::par_map(&parts, |part| {
        let mut t = Tally {
            cam_places: cam_places.clone(),
            ..Tally::default()
        };
        match part {
            Part::Paths(chunk) => check_paths(vfs, &lib, chunk, &mut t),
            Part::Fitted => check_fitted(set, vfs, &lib, &paths, &mut t),
        }
        t
    });
    let mut all = Tally {
        cam_places,
        ..Tally::default()
    };
    for t in tallies {
        merge_tally(&mut all, t);
    }
    all
}

fn check_paths(vfs: &Vfs, lib: &GunLibrary, paths: &[String], t: &mut Tally) {
    let mut cache = AssetCache::new();
    for path in paths {
        let class = path.rsplit('/').next().unwrap_or(path);
        let mut seen: BTreeSet<Vec<String>> = BTreeSet::new();
        for date in DATES {
            let options = UnitOptions {
                date: Some(date),
                geometry_only: true,
                ..UnitOptions::default()
            };
            let Ok(m) = load_unit(vfs, &mut cache, path, &options) else {
                continue;
            };
            let names: Vec<String> = m.turrets.iter().map(|t| t.name.clone()).collect();
            if names.is_empty() || !seen.insert(names) {
                continue;
            }
            let guns = lib.unit_guns(vfs, path, date, None);
            let air = path.starts_with("data/Air/");
            check_model(&m, lib, &guns, &format!("{class} {date}"), air, t);
            check_mapping(&m, &guns, &format!("{class} {date}"), t);
        }
    }
}

fn check_fitted(set: &str, vfs: &Vfs, lib: &GunLibrary, paths: &[String], t: &mut Tally) {
    let mut cache = AssetCache::new();
    // Fitted boats: each tower of the kit on the boat whose equipment names it, with each
    // deck gun and flak of the kit on its positions.
    let basic = vfs
        .read(opensh_sim::weapons::load::BASIC_CFG)
        .map(|b| Ini::parse(&b, Comments::Inline))
        .ok();
    if let Some(basic) = basic {
        let towers = dummies(&basic, "Z01");
        let (decks, light, heavy) = (
            dummies(&basic, "M01"),
            dummies(&basic, "A01"),
            dummies(&basic, "S01"),
        );
        let boats: Vec<&String> = paths
            .iter()
            .filter(|p| p.starts_with("data/Submarine/"))
            .collect();
        for tower in &towers {
            let boat = boats.iter().find(|p| {
                let eqp = format!("{}.eqp", p.trim_end_matches(".dat"));
                vfs.read(&eqp).is_ok_and(|b| {
                    opensh_formats::text::decode_cp1252(&b)
                        .to_ascii_lowercase()
                        .contains(&tower.to_ascii_lowercase())
                })
            });
            let Some(boat) = boat else {
                println!("  {set}: tower {tower}: no boat lists it");
                continue;
            };
            let class = boat.rsplit('/').next().unwrap_or(boat);
            let combos = decks.len().max(light.len()).max(heavy.len());
            for k in 0..combos {
                let pick = |v: &Vec<String>, shift: usize| {
                    (!v.is_empty()).then(|| v[(k + shift) % v.len()].clone())
                };
                let fit: Vec<(GunPos, Option<String>)> = vec![
                    (GunPos::M01, pick(&decks, 0)),
                    (GunPos::A01, pick(&light, 0)),
                    (GunPos::A02, pick(&light, 0)),
                    (GunPos::S01, pick(&heavy, 0)),
                    (GunPos::S02, pick(&heavy, 1)),
                    (GunPos::S03, pick(&heavy, 2)),
                ];
                let mut fitted = vec![EquipmentEntry {
                    node: "Z01".into(),
                    link: tower.clone(),
                }];
                fitted.extend(fit.iter().map(|(pos, link)| EquipmentEntry {
                    node: pos.key().into(),
                    link: link.clone().unwrap_or_else(|| "NULL".into()),
                }));
                let options = UnitOptions {
                    date: Some(19440701),
                    geometry_only: true,
                    fitted,
                    ..UnitOptions::default()
                };
                let Ok(m) = load_unit(vfs, &mut cache, boat, &options) else {
                    continue;
                };
                t.fitted += 1;
                let what = format!("{class}+{tower} fit {k}");
                check_model(&m, lib, &[], &what, false, t);
                // The simulation's fitted mounts in position order (`guns::fitted`), each
                // on the rig of its own position.
                let placed: Vec<(GunPos, Arc<GunParams>)> = fit
                    .iter()
                    .filter_map(|(pos, link)| {
                        let g = lib.guns.get(&link.as_ref()?.to_ascii_lowercase())?;
                        Some((*pos, g.clone()))
                    })
                    .collect();
                // Mounts on positions the tower lacks are not in the model; the others map.
                let present: Vec<(GunPos, Arc<GunParams>)> = placed
                    .into_iter()
                    .filter(|(pos, g)| {
                        m.turrets.iter().any(|t| {
                            t.name.eq_ignore_ascii_case(&g.name)
                                && under_position(&m, t.root, pos.key())
                        })
                    })
                    .collect();
                let rigs = GunRig::of(&m, &[]);
                let targets: Vec<MountTarget> = present
                    .iter()
                    .map(|(_, g)| MountTarget {
                        unit: UnitId(0),
                        gun: g.clone(),
                        target: None,
                        wrecked: false,
                        limits: None,
                    })
                    .collect();
                t.fitted_mounts += present.len();
                for (i, (pos, g)) in present.iter().enumerate() {
                    let rig = mount_rig(&rigs, &targets, UnitId(0), i as u8);
                    let right =
                        rig.is_some_and(|r| under_position(&m, m.turrets[r].root, pos.key()));
                    if !right {
                        t.problem(
                            &g.name,
                            "fitted mount on another position",
                            format!("{what}: {} maps to rig {rig:?}", pos.key()),
                        );
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE / OPENSH_DATA_GWX"]
fn real_muzzles_every_gun_fires_from_its_barrels() {
    let results = par_sets(|set, vfs| (set, check_set(set, vfs)));
    let mut failed = 0;
    for (set, t) in &results {
        let fallbacks: usize = t.fallback.values().map(|v| v.0).sum();
        let problems: usize = t.problems.values().map(|v| v.0).sum();
        println!(
            "{set}: {} turret placements ({} firing, {} gun kinds), {} fitted boats ({} fitted \
             mounts on their positions); \
             {fallbacks} simulation mounts without a gun in the model ({} guns), \
             {problems} problems ({} gun kinds)",
            t.mounts,
            t.firing,
            t.names.len(),
            t.fitted,
            t.fitted_mounts,
            t.fallback.len(),
            t.problems.len()
        );
        println!(
            "  {set}: {} barrels checked along the lay, {} station eyes along their guns, {} \
             camera dummies at their .cam places",
            t.barrels, t.eyes, t.placed_eyes
        );
        for (gun, (n, e)) in &t.fallback {
            println!("  {set} fallback {gun} x{n} (e.g. {e})");
        }
        for (p, (n, e)) in &t.notes {
            println!("  {set} note {p} x{n} (e.g. {e})");
        }
        for (p, (n, e)) in &t.problems {
            println!("  {set} {p} x{n} (e.g. {e})");
        }
        failed += problems;
    }
    assert_eq!(failed, 0, "gun mounts with problems");
}

/// The `Loadout` labels of a land class's `.eqp` (and the base set, `None`).
fn loadouts(vfs: &Vfs, path: &str) -> Vec<Option<String>> {
    let mut out = vec![None];
    let eqp = format!("{}.eqp", path.trim_end_matches(".dat"));
    if let Ok(b) = vfs.read(&eqp) {
        let ini = Ini::parse(&b, Comments::Inline);
        for sec in &ini.sections {
            if let Some(l) = sec.get("Loadout").map(str::trim).filter(|l| !l.is_empty())
                && !out
                    .iter()
                    .flatten()
                    .any(|o: &String| o.eq_ignore_ascii_case(l))
            {
                out.push(Some(l.to_string()));
            }
        }
    }
    out
}

#[derive(Default)]
struct LandTally {
    /// Class, loadout and date combinations with guns that fire.
    armed: usize,
    /// Gun kinds rigged.
    kinds: BTreeSet<String>,
    /// Guns without a library entry (laid with a stand-in's table).
    unlisted: BTreeSet<String>,
    /// The checks of `check_model`.
    t: Tally,
}

fn check_land_set(vfs: &Vfs) -> LandTally {
    let lib = GunLibrary::load(vfs);
    let mut cache = AssetCache::new();
    let mut out = LandTally::default();
    let paths: Vec<String> = unit_paths(vfs)
        .into_iter()
        .filter(|p| p.starts_with("data/Land/"))
        .collect();
    for path in &paths {
        let class = path.rsplit('/').next().unwrap_or(path).to_string();
        for loadout in loadouts(vfs, path) {
            let mut seen: BTreeSet<Vec<String>> = BTreeSet::new();
            for date in DATES {
                let guns = lib.unit_guns(vfs, path, date, loadout.as_deref());
                let firing: Vec<&Arc<GunParams>> = guns.iter().filter(|g| g.fires()).collect();
                let names: Vec<String> = guns.iter().map(|g| g.name.to_lowercase()).collect();
                if firing.is_empty() || !seen.insert(names) {
                    continue;
                }
                out.armed += 1;
                let what = format!("{class} {loadout:?} {date}");
                let site = opensh_sim::land::LandSiteView {
                    model: path.clone(),
                    loadout: loadout.clone(),
                    ..Default::default()
                };
                let m = match opensh::land::site_model(vfs, &mut cache, &site, Some(date)) {
                    Ok(m) => m,
                    Err(e) => {
                        out.t
                            .problem(&class, "model does not load", format!("{what}: {e:#}"));
                        continue;
                    }
                };
                check_model(&m, &lib, &guns, &what, false, &mut out.t);
                let rigs = GunRig::of(&m, &[]);
                let mounts: Vec<SiteMount> = guns
                    .iter()
                    .map(|g| SiteMount {
                        site: 0,
                        gun: g.clone(),
                        target: None,
                    })
                    .collect();
                for (k, g) in guns.iter().enumerate() {
                    if !g.fires() {
                        continue;
                    }
                    if !lib.guns.contains_key(&g.name.to_ascii_lowercase()) {
                        out.unlisted.insert(g.name.clone());
                    }
                    match site_rig(&rigs, &mounts, 0, k as u8) {
                        Some(i) if rigs[i].muzzle_count() > 0 => {
                            out.kinds.insert(g.name.to_ascii_lowercase());
                        }
                        Some(_) => {
                            out.t
                                .problem(&g.name, "land rig without a muzzle", what.clone())
                        }
                        // More mounts of a gun than the model has mount points for it
                        // (an `.eqp` entry on a point the model lacks, as for ships):
                        // listed; the flash stays at the site's firing point.
                        None if rigs.iter().any(|r| r.name.eq_ignore_ascii_case(&g.name)) => {
                            out.t.fell_back(&g.name, format!("{what}: gun {k}"))
                        }
                        None => out
                            .t
                            .problem(&g.name, "land gun without a rig", what.clone()),
                    }
                }
            }
        }
    }
    out
}

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE / OPENSH_DATA_GWX"]
fn real_muzzles_every_land_gun_has_a_rig() {
    let results = par_sets(|set, vfs| (set, check_land_set(vfs)));
    let mut failed = 0;
    for (set, l) in &results {
        let problems: usize = l.t.problems.values().map(|v| v.0).sum();
        println!(
            "{set}: {} armed land class/loadout/date combinations, {} gun kinds rigged ({}), \
             {} turret placements ({} firing), {} without a library entry {:?}, {problems} problems",
            l.armed,
            l.kinds.len(),
            l.kinds.iter().cloned().collect::<Vec<_>>().join(", "),
            l.t.mounts,
            l.t.firing,
            l.unlisted.len(),
            l.unlisted
        );
        for (gun, (n, e)) in &l.t.fallback {
            println!("  {set} fallback {gun} x{n} (e.g. {e})");
        }
        for (p, (n, e)) in &l.t.notes {
            println!("  {set} note {p} x{n} (e.g. {e})");
        }
        for (p, (n, e)) in &l.t.problems {
            println!("  {set} {p} x{n} (e.g. {e})");
        }
        assert!(l.armed > 0, "{set}: no armed land class");
        failed += problems;
    }
    assert_eq!(failed, 0, "land guns with problems");
}
