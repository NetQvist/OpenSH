//! Where a ship's mount stands and which bearings and elevations it may fire in (part of
//! [`super`]).
//!
//! A mount's limits are the intersection of three things, the data first:
//!
//! 1. the data's training arc (`obj_Turret.Traverse`, [`GunParams::traverse`]; a wrapped
//!    sector keeps its min and max, `min > max` runs through the bow) and elevation limits;
//! 2. the data's firing windows (`obj_Turret.Fire[]`, [`GunParams::windows`]): where there
//!    are any, a bearing outside every window is closed, and inside one the elevation must
//!    lie in that window's range;
//! 3. **the shadow rule (ours)**: no mount fires through, nor trains its barrels into, its
//!    own ship's structure. Per mount and per whole degree of bearing the table holds the
//!    elevation the line of fire needs to clear the ship's own model ([`shadow_table`]):
//!    from the mount's pivot raised to its bores (the data's muzzle offsets), past the thin
//!    parts a shell goes through ([`THIN_EXTENT`], [`THIN_WIDTH`]); a bearing needing more
//!    than the gun's highest elevation is a dead zone like one outside the arc, elsewhere
//!    the gun fires only at or above the clearance. The data's limits stay; the shadow only
//!    narrows them.
//!
//! A shot the limits do not allow at its bearing is held ([`MountLimits::lay_in`]), never
//! raised to a lob: the round flies the trajectory the target needs. A gun that cannot
//! depress to a target's waterline but reaches her upper works lays at its lowest allowed
//! elevation.
//!
//! The table is built when a unit is fitted ([`fit_unit`]) from the unit's own model and
//! shared by the units of a class, never per tick. Only ships (surface units) carry one;
//! a boat's mounts keep the data's limits alone (*ours*: the player's deck gun and flak
//! over the tower stay as the data has them).
//!
//! Bearings are measured from the mount, not the ship's origin: [`MountLimits::offset`]
//! is where its pivot stands in the hull.

use std::sync::Arc;

use glam::{DVec3, Mat4, Vec3};
use opensh_assets::{AssetCache, Model, UnitOptions, load_unit};
use opensh_vfs::Vfs;

use super::data::GunParams;
use super::firing::in_sector;
use crate::state::{SimState, UnitId, UnitKind};

/// How much higher than the bare clearance the line of fire must run (degrees; *ours*: the
/// barrel's own thickness above its axis and the model's rough edges).
pub const SHADOW_MARGIN_DEG: f64 = 1.0;

/// A triangle of the ship's structure whose largest horizontal extent is under this (m) is
/// left out: masts, funnel stays, rigging, rails and aerials, which a shell passes through
/// (*ours*; the models' node names do not say which parts are thin, so the size of each
/// triangle decides).
pub const THIN_EXTENT: f32 = 1.0;

/// A triangle narrower than this (m; its least width, twice its area over its longest
/// side) is left out too: the long stays, cables, yards and rails, which run for metres one
/// way but are a few centimetres across, so the horizontal extent alone keeps them (*ours*).
pub const THIN_WIDTH: f32 = 0.3;

/// The bearings the shadow table is built at: one per degree.
const BINS: usize = 360;

/// Where a ship's mount stands and where it may fire (see the module).
#[derive(Debug, Clone, PartialEq)]
pub struct MountLimits {
    /// The pivot in the model's frame (x to starboard, y above the waterline, the bow
    /// towards −z), metres from the unit's origin.
    pub offset: Vec3,
    /// The data's training arc (degrees from the bow, clockwise; `min > max` wraps).
    arc: (f64, f64),
    /// Per whole degree of bearing from the bow: the elevations (rad) the mount may fire at
    /// there, `lo > hi` where it may not fire at all.
    elevation: Vec<[f32; 2]>,
    /// Per whole degree: the elevation (rad) the structure needs (`-π/2`: none).
    shadow: Vec<f32>,
    /// Per whole degree: the barrels may train there (inside the data's arc, not into the
    /// structure); a bearing only the data's firing windows close is trained across.
    trainable: Vec<bool>,
    /// Nothing closes: all-round arc, no windows, no shadow reaching the gun's elevation.
    free: bool,
}

impl MountLimits {
    /// The limits of `gun` standing at `offset` with the structure's clearance per degree
    /// `shadow` (rad; [`shadow_table`], empty: no structure).
    pub fn new(gun: &GunParams, offset: Vec3, shadow: &[f32]) -> Self {
        let (emin, emax) = (gun.elevation.0.to_radians(), gun.elevation.1.to_radians());
        let mut elevation = Vec::with_capacity(BINS);
        let mut shadow_out = Vec::with_capacity(BINS);
        let mut trainable = Vec::with_capacity(BINS);
        for b in 0..BINS {
            let deg = b as f64;
            let clear = f64::from(shadow.get(b).copied().unwrap_or(f32::NEG_INFINITY));
            shadow_out.push(clear.max(-std::f64::consts::FRAC_PI_2) as f32);
            let window = if gun.windows.is_empty() {
                Some((emin, emax))
            } else {
                // Windows meeting at a boundary: the bearing may use either's range.
                gun.windows
                    .iter()
                    .filter(|w| in_sector(w[0], w[1], deg))
                    .map(|w| (w[2].to_radians().max(emin), w[3].to_radians().min(emax)))
                    .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            };
            let (lo, hi) = window.unwrap_or((1.0, 0.0));
            let margin = SHADOW_MARGIN_DEG.to_radians() * f64::from(clear > -1.5);
            let lo = lo.max(clear + margin);
            let in_arc = in_sector(gun.traverse.0, gun.traverse.1, deg);
            trainable.push(in_arc && clear + margin <= emax);
            let open = in_arc && lo <= hi;
            elevation.push(if open {
                [lo as f32, hi as f32]
            } else {
                [1.0, 0.0]
            });
        }
        let free = gun.traverse.1 - gun.traverse.0 >= 359.0
            && elevation
                .iter()
                .all(|e| e[0] <= e[1] && f64::from(e[0]) <= emin + 1e-6);
        Self {
            offset,
            arc: gun.traverse,
            elevation,
            shadow: shadow_out,
            trainable,
            free,
        }
    }

    fn bin(deg: f64) -> usize {
        (deg.rem_euclid(360.0).round() as usize) % BINS
    }

    /// Whether the mount may point at relative bearing `deg` (from the bow, clockwise) at
    /// all: inside the data's arc and a window, and not a dead zone of the shadow.
    pub fn open(&self, deg: f64) -> bool {
        let e = self.elevation[Self::bin(deg)];
        in_sector(self.arc.0, self.arc.1, deg) && e[0] <= e[1]
    }

    /// The open bearing (degrees from the bow) nearest to `deg`, `deg` itself when it is
    /// open; `None` when every bearing is closed.
    pub fn nearest_open(&self, deg: f64) -> Option<f64> {
        let deg = deg.rem_euclid(360.0);
        if self.open(deg) {
            return Some(deg);
        }
        (1..=360).find_map(|k| {
            [1.0, -1.0].into_iter().find_map(|sgn| {
                let b = (deg + sgn * 0.5 * f64::from(k)).rem_euclid(360.0);
                self.open(b).then_some(b)
            })
        })
    }

    /// The elevations (rad) the mount may fire at relative bearing `deg`, `None` where it
    /// may not point at all.
    pub fn elevations(&self, deg: f64) -> Option<(f64, f64)> {
        let e = self.elevation[Self::bin(deg)];
        self.open(deg).then(|| (f64::from(e[0]), f64::from(e[1])))
    }

    /// Whether a shot at elevation `elevation` (rad, the angle the round leaves at) may be
    /// fired at relative bearing `deg`: the bearing is open and the elevation lies within
    /// the ones it allows. A shot it does not allow is held (*ours*): the round flies the
    /// trajectory it needs, so a gun able to point high cannot lob a low shot over the
    /// structure in its way, nor send a flat one through it.
    pub fn allows(&self, deg: f64, elevation: f64) -> bool {
        self.lay_in(deg, (elevation, elevation)).is_some()
    }

    /// The elevation (rad) the mount lays at, at relative bearing `deg`, for a target its
    /// rounds strike when they leave between `low` and `high` (rad; a ship's or boat's
    /// waterline and top, an aircraft's one solution twice): `low` where the bearing allows
    /// it; the lowest elevation allowed where that lies within the band (the gun cannot
    /// depress to her waterline but reaches her upper works); `None` where no elevation of
    /// the band is allowed: hold fire (*ours*).
    pub fn lay_in(&self, deg: f64, (low, high): (f64, f64)) -> Option<f64> {
        let (lo, hi) = self.elevations(deg)?;
        if (lo..=hi).contains(&low) {
            Some(low)
        } else {
            (low < lo && high >= lo).then_some(lo)
        }
    }

    /// The elevation (degrees) the structure needs at relative bearing `deg`, without the
    /// margin; `None` where nothing stands in the way.
    pub fn clearance_deg(&self, deg: f64) -> Option<f64> {
        let c = self.shadow[Self::bin(deg)];
        (c > -1.5).then(|| f64::from(c).to_degrees())
    }

    /// Whether nothing closes (the fast path: the plain arc test applies).
    pub fn is_free(&self) -> bool {
        self.free
    }

    /// The mount's pivot in the mission frame relative to the unit's origin at `heading`
    /// (rad): across, along and up.
    pub fn world_offset(&self, heading: f64) -> DVec3 {
        let (s, c) = heading.sin_cos();
        let (x, y, z) = (
            f64::from(self.offset.x),
            f64::from(self.offset.y),
            f64::from(self.offset.z),
        );
        // Forward (north = -Z, east = +X): (sin h, 0, -cos h); starboard: (cos h, 0, sin h).
        DVec3::new(c * x - s * z, y, s * x + c * z)
    }

    /// The runs of closed bearings, as (first, last) whole degrees from the bow, clockwise
    /// (a run through the bow ends past 359: `(350, 10)`), whatever closes them.
    pub fn closed_sectors(&self) -> Vec<(u16, u16)> {
        self.runs(|b| !self.open(b as f64))
    }

    /// The runs of bearings where the mount must stay above `deg` degrees of elevation
    /// (or may not fire at all): the low fire it cannot do, whatever bars it.
    pub fn needing_sectors(&self, deg: f64) -> Vec<(u16, u16)> {
        let floor = deg.to_radians() as f32;
        self.runs(|b| {
            let e = self.elevation[b];
            e[0] > e[1] || e[0] > floor
        })
    }

    /// The runs of bearings the shadow alone closes (it needs more than the gun's
    /// highest elevation).
    pub fn shadow_sectors(&self, gun: &GunParams) -> Vec<(u16, u16)> {
        let top = gun.elevation.1.to_radians() as f32;
        self.runs(|b| self.shadow[b] + SHADOW_MARGIN_DEG.to_radians() as f32 > top)
    }

    fn runs(&self, closed: impl Fn(usize) -> bool) -> Vec<(u16, u16)> {
        let flags: Vec<bool> = (0..BINS).map(&closed).collect();
        if flags.iter().all(|&f| f) {
            return vec![(0, 359)];
        }
        let Some(start) = flags.iter().position(|&f| !f) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut open_at: Option<usize> = None;
        for k in 1..=BINS {
            let b = (start + k) % BINS;
            let f = flags[b];
            match (f, open_at) {
                (true, None) => open_at = Some(start + k),
                (false, Some(from)) => {
                    out.push(((from % BINS) as u16, ((start + k - 1) % BINS) as u16));
                    open_at = None;
                }
                _ => {}
            }
        }
        out
    }

    /// Whether the barrels may train to relative bearing `deg`: inside the data's arc and
    /// not a dead zone of the structure's shadow. A bearing the data's firing windows alone
    /// close is trained across (the windows bar fire there, not the mount's training).
    pub fn trainable(&self, deg: f64) -> bool {
        in_sector(self.arc.0, self.arc.1, deg) && self.trainable[Self::bin(deg)]
    }

    /// The training (rad from the bow) a mount at `current` takes towards `wanted` in one
    /// step of at most `step` rad without crossing a bearing it may not train to
    /// ([`Self::trainable`]): a wanted bearing that is closed is held at the nearest open
    /// one, and the way round is the shorter one it may train along (the long way when a
    /// dead zone is in the way).
    pub fn train_towards(&self, current: f64, wanted: f64, step: f64) -> f64 {
        let tau = std::f64::consts::TAU;
        let deg = |a: f64| a.rem_euclid(tau).to_degrees();
        // The nearest bearing to `a` that passes `ok` (in whole half-degrees out to 180).
        let nearest = |a: f64, prefer: f64, ok: &dyn Fn(f64) -> bool| -> Option<f64> {
            let d = deg(a);
            if ok(d) {
                return Some(a.rem_euclid(tau));
            }
            let toward = if crate::air::flight::angle_to(a, prefer) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            (1..=360).find_map(|k| {
                [toward, -toward].into_iter().find_map(|sgn| {
                    let b = d + sgn * 0.5 * f64::from(k);
                    ok(b).then(|| b.to_radians().rem_euclid(tau))
                })
            })
        };
        let Some(now) = nearest(current, wanted, &|b| self.trainable(b)) else {
            return current.rem_euclid(tau);
        };
        let Some(goal) = nearest(wanted, now, &|b| self.open(b)) else {
            return now;
        };
        let cw = (goal - now).rem_euclid(tau);
        let ccw = tau - cw;
        let clear = |dist: f64, sgn: f64| -> bool {
            let n = (dist.to_degrees() * 2.0).ceil() as usize;
            (0..=n).all(|k| {
                let a = now + sgn * (dist * k as f64 / n.max(1) as f64);
                self.trainable(deg(a))
            })
        };
        let (cw_ok, ccw_ok) = (clear(cw, 1.0), clear(ccw, -1.0));
        let (dist, sgn) = match (cw_ok, ccw_ok) {
            (true, true) if cw <= ccw => (cw, 1.0),
            (true, true) => (ccw, -1.0),
            (true, false) => (cw, 1.0),
            (false, true) => (ccw, -1.0),
            (false, false) => return now,
        };
        (now + sgn * dist.min(step)).rem_euclid(tau)
    }
}

/// A mount's training step: the limits' ([`MountLimits::train_towards`]) when it has some
/// that close anything, else the plain arc's ([`super::train_towards`]).
pub fn train_step(
    limits: Option<&MountLimits>,
    traverse: (f64, f64),
    current: f64,
    wanted: f64,
    step: f64,
) -> f64 {
    match limits {
        Some(l) if !l.is_free() => l.train_towards(current, wanted, step),
        _ => super::hand::train_towards(traverse, current, wanted, step),
    }
}

// ---------------------------------------------------------------------------------------
// The ship's geometry

/// A triangle of the ship's structure (model frame) and the part it belongs to.
#[derive(Debug, Clone, Copy)]
struct Tri {
    v: [Vec3; 3],
    part: u32,
}

/// What makes a mount's shadow: the ship's structure as triangles with the parts of each
/// turret, built once per class.
#[derive(Debug)]
struct Structure {
    tris: Vec<Tri>,
}

/// World (model-space) transform of a node at rest.
fn node_world(model: &Model, node: usize) -> Mat4 {
    let mut m = model.nodes[node].local;
    let mut at = model.nodes[node].parent;
    while let Some(p) = at {
        m = model.nodes[p].local * m;
        at = model.nodes[p].parent.filter(|&q| q < p);
    }
    m
}

/// Whether part `p` is the moving part of a gun (its barrels and cradle), a wreck model
/// or the bare mount: left out of every mount's shadow.
fn is_gun_part(model: &Model, node: usize) -> bool {
    model.turrets.iter().any(|t| {
        t.wreck.is_some_and(|w| model.is_descendant(node, w))
            || t.barrel.is_some_and(|b| model.is_descendant(node, b))
    })
}

impl Structure {
    /// The ship's triangles: every part but the guns' barrels and wreck models, the thin
    /// triangles ([`THIN_EXTENT`]) left out.
    fn of(model: &Model) -> Self {
        let mut tris = Vec::new();
        for (pi, p) in model.parts.iter().enumerate() {
            if is_gun_part(model, p.node) {
                continue;
            }
            let pos: Vec<Vec3> = p
                .mesh
                .positions
                .iter()
                .map(|v| p.transform.transform_point3(*v))
                .collect();
            for t in p.mesh.indices.chunks_exact(3) {
                let v = [t[0], t[1], t[2]].map(|i| pos.get(i as usize).copied());
                let [Some(a), Some(b), Some(c)] = v else {
                    continue;
                };
                if thin([a, b, c]) {
                    continue;
                }
                tris.push(Tri {
                    v: [a, b, c],
                    part: pi as u32,
                });
            }
        }
        Self { tris }
    }
}

/// Whether a triangle of the structure is one a shell passes through: under
/// [`THIN_EXTENT`] across horizontally, or under [`THIN_WIDTH`] at its narrowest.
fn thin(v: [Vec3; 3]) -> bool {
    let ext = |f: fn(Vec3) -> f32| {
        let lo = f(v[0]).min(f(v[1])).min(f(v[2]));
        let hi = f(v[0]).max(f(v[1])).max(f(v[2]));
        hi - lo
    };
    ext(|p| p.x).max(ext(|p| p.z)) < THIN_EXTENT || least_width(v[0], v[1], v[2]) < THIN_WIDTH
}

/// The least width of a triangle (m): twice its area over its longest side, its height
/// across that side (0 for a degenerate one).
fn least_width(a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let longest = (b - a).length().max((c - b).length()).max((a - c).length());
    if longest <= 0.0 {
        return 0.0;
    }
    (b - a).cross(c - a).length() / longest
}

/// The clearance table of a mount standing at `pivot` (model frame): per whole degree of
/// bearing from the bow (clockwise), the elevation (rad) at which a line from the pivot
/// just clears the structure, `-π/2` where nothing stands in the way. `own` marks the
/// parts of the mount's own gun, which are no obstacle; geometry within `radius` of the
/// pivot horizontally (the gun house and its barbette) is ignored.
fn shadow_table(
    structure: &Structure,
    pivot: Vec3,
    own: &dyn Fn(u32) -> bool,
    radius: f32,
) -> Vec<f32> {
    let mut best = vec![-std::f32::consts::FRAC_PI_2; BINS];
    let dirs: Vec<(f32, f32)> = (0..BINS)
        .map(|b| {
            let (s, c) = (b as f32).to_radians().sin_cos();
            (s, -c)
        })
        .collect();
    for tri in &structure.tris {
        if own(tri.part) {
            continue;
        }
        // Positions relative to the pivot: horizontal (x, z) and height.
        let p = tri.v.map(|v| v - pivot);
        if p.iter().all(|v| v.y < -0.5) && p.iter().all(|v| v.y < 0.0) {
            // Entirely below the pivot's axis: at most a downward slope, no obstacle to
            // any elevation at or above the horizontal.
            continue;
        }
        let phi = p.map(|v| v.x.atan2(-v.z).to_degrees());
        let rel = [0.0, wrap180(phi[1] - phi[0]), wrap180(phi[2] - phi[0])];
        let lo = rel[0].min(rel[1]).min(rel[2]);
        let hi = rel[0].max(rel[1]).max(rel[2]);
        // A triangle seen across 180 degrees or more surrounds the pivot (or stands edge
        // on through it): no shadow of its own.
        if hi - lo >= 179.0 || !hi.is_finite() || !lo.is_finite() {
            continue;
        }
        let first = (phi[0] + lo).ceil() as i32;
        let last = (phi[0] + hi).floor() as i32;
        for k in first..=last {
            let b = k.rem_euclid(BINS as i32) as usize;
            let (dx, dz) = dirs[b];
            // The cut of the vertical plane through the pivot along (dx, dz) with the
            // triangle: its end points as (distance ahead, height).
            let s = p.map(|v| dx * v.z - dz * v.x);
            let d = p.map(|v| dx * v.x + dz * v.z);
            let mut cut: [(f32, f32); 3] = [(0.0, 0.0); 3];
            let mut n = 0;
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                let (si, sj) = (s[i], s[j]);
                if (si < 0.0 && sj > 0.0) || (si > 0.0 && sj < 0.0) {
                    let t = si / (si - sj);
                    cut[n] = (d[i] + (d[j] - d[i]) * t, p[i].y + (p[j].y - p[i].y) * t);
                    n += 1;
                } else if si == 0.0 {
                    cut[n] = (d[i], p[i].y);
                    n += 1;
                }
            }
            if n < 2 {
                continue;
            }
            // The cut's ends, nearest and farthest; a face square to the bearing cuts
            // upright, both ends at one distance, and its top counts too.
            cut[..n].sort_by(|x, y| x.0.total_cmp(&y.0));
            let (mut a, z) = (cut[0], cut[n - 1]);
            if z.0 <= radius {
                continue;
            }
            if a.0 < radius {
                let t = (radius - a.0) / (z.0 - a.0).max(1e-6);
                a = (radius, a.1 + (z.1 - a.1) * t);
            }
            let up = a.1.atan2(a.0).max(z.1.atan2(z.0));
            if up > best[b] {
                best[b] = up;
            }
        }
    }
    best
}

fn wrap180(a: f32) -> f32 {
    (a + 180.0).rem_euclid(360.0) - 180.0
}

/// Where a mount's line of fire starts for its shadow: the pivot (the trunnions) raised to
/// its bores, which stand above it by the data's muzzle offsets at rest (`Fire.Muzzles`,
/// the model's `muzzles`; their mean for several barrels). A gun whose trunnions sit at the
/// rim of its tub or bandstand fires over the rim.
fn bore_origin(pivot: Vec3, muzzles: &[Vec3]) -> Vec3 {
    if muzzles.is_empty() {
        return pivot;
    }
    let rise = muzzles.iter().map(|m| m.y - pivot.y).sum::<f32>() / muzzles.len() as f32;
    pivot + Vec3::Y * rise
}

/// The limits of every mount of a ship class: one per turret of its model, in model order.
#[derive(Debug)]
pub struct ClassLimits {
    turrets: Vec<(String, Arc<MountLimits>)>,
    gun: Vec<Arc<GunParams>>,
}

impl ClassLimits {
    /// The limits of the `nth` mount of gun `name` (the n-th turret of that name in the
    /// model, as the renderer's rigs are matched).
    pub fn of(&self, name: &str, nth: usize) -> Option<Arc<MountLimits>> {
        self.turrets
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(name))
            .nth(nth)
            .map(|(_, l)| l.clone())
    }

    /// The turrets with their gun's name and limits, for reports.
    pub fn turrets(&self) -> impl Iterator<Item = (&str, &MountLimits, &GunParams)> {
        self.turrets
            .iter()
            .zip(&self.gun)
            .map(|((n, l), g)| (n.as_str(), &**l, &**g))
    }
}

/// The limits of a ship model's mounts for the guns the unit carries (`guns`: its fit, so
/// each model turret finds its data). `None` when the model does not load.
pub fn class_limits(
    vfs: &Vfs,
    model_path: &str,
    date: u32,
    loadout: Option<&str>,
    guns: &[Arc<GunParams>],
) -> Option<ClassLimits> {
    let mut cache = AssetCache::new();
    let options = UnitOptions {
        date: Some(date),
        loadout: loadout.map(str::to_string),
        geometry_only: true,
        ..UnitOptions::default()
    };
    let model = load_unit(vfs, &mut cache, model_path, &options)
        .inspect_err(|e| tracing::debug!("{model_path}: no model for the mounts ({e})"))
        .ok()?;
    Some(limits_of_model(&model, guns))
}

/// [`class_limits`] from a loaded model.
pub fn limits_of_model(model: &Model, guns: &[Arc<GunParams>]) -> ClassLimits {
    let structure = Structure::of(model);
    let mut turrets = Vec::new();
    let mut gun_of = Vec::new();
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for t in &model.turrets {
        let key = t.name.to_ascii_lowercase();
        let nth = seen.entry(key.clone()).or_insert(0);
        let gun = guns
            .iter()
            .filter(|g| g.name.eq_ignore_ascii_case(&t.name))
            .nth(*nth);
        *nth += 1;
        let Some(gun) = gun else { continue };
        // The ray starts at the elevating node's pivot (the trunnions), else the training
        // node's.
        let pivot_node = t.barrel.unwrap_or(t.train);
        let pivot: Vec3 = node_world(model, pivot_node).w_axis.truncate();
        let train_at: Vec3 = node_world(model, t.train).w_axis.truncate();
        // Own parts: the whole gun mounted at the mount point.
        let own = |part: u32| {
            model
                .parts
                .get(part as usize)
                .is_some_and(|p| model.is_descendant(p.node, t.root))
        };
        // The house's reach: the parts under the training node but not the barrels.
        let radius = model
            .parts
            .iter()
            .filter(|p| {
                model.is_descendant(p.node, t.train)
                    && !t.barrel.is_some_and(|b| model.is_descendant(p.node, b))
            })
            .flat_map(|p| {
                p.mesh
                    .positions
                    .iter()
                    .map(|v| p.transform.transform_point3(*v))
            })
            .map(|v| (v.x - train_at.x).hypot(v.z - train_at.z))
            .fold(1.0_f32, f32::max);
        // A prop (director, range finder, aerial: no round to fire) has no line of fire.
        let shadow = if gun.fires() {
            shadow_table(&structure, bore_origin(pivot, &t.muzzles), &own, radius)
        } else {
            Vec::new()
        };
        turrets.push((
            t.name.clone(),
            Arc::new(MountLimits::new(gun, pivot, &shadow)),
        ));
        gun_of.push(gun.clone());
    }
    ClassLimits {
        turrets,
        gun: gun_of,
    }
}

/// Gives the mounts of ship `id` their limits from its model (`date` and `loadout` as the
/// unit's fit): done once per class by [`fit_ships`]; boats and aircraft keep none.
pub fn fit_unit(state: &mut SimState, id: UnitId, class: &ClassLimits) {
    let Some(row) = state.guns.rows.get_mut(id.index()) else {
        return;
    };
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for m in &mut row.mounts {
        let key = m.gun.name.to_ascii_lowercase();
        let nth = seen.entry(key).or_insert(0);
        m.limits = class.of(&m.gun.name, *nth);
        *nth += 1;
    }
}

/// The class limits already read: by model, loadout, fit date and number of guns.
pub type LimitCache =
    std::collections::HashMap<(String, Option<String>, u32, usize), Option<Arc<ClassLimits>>>;

/// Fits the mount limits of the ships among `ids` (their guns already fitted), one model
/// load per class, loadout and date.
pub fn fit_ships(
    vfs: &Vfs,
    state: &mut SimState,
    date: u32,
    ids: &[UnitId],
    cache: &mut LimitCache,
) {
    for &id in ids {
        if state.units[id.index()].kind != UnitKind::Ship {
            continue;
        }
        let guns: Vec<Arc<GunParams>> = state.guns.rows[id.index()]
            .mounts
            .iter()
            .map(|m| m.gun.clone())
            .collect();
        if guns.is_empty() {
            continue;
        }
        let model = state.class_of(id).model.clone();
        let loadout = state.units[id.index()].loadout.clone();
        let fit_date = state.fit_date(id, date);
        let class = cache
            .entry((model.clone(), loadout.clone(), fit_date, guns.len()))
            .or_insert_with(|| {
                class_limits(vfs, &model, fit_date, loadout.as_deref(), &guns).map(Arc::new)
            })
            .clone();
        if let Some(class) = class {
            fit_unit(state, id, &class);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box of triangles, `width` across and `height` tall, standing `ahead` m ahead of the
    /// model's origin (the bow is −z) with its foot at the waterline.
    fn block(ahead: f32, width: f32, height: f32, thickness: f32) -> Vec<Tri> {
        let (z0, z1) = (-ahead, -ahead + thickness);
        let (x0, x1) = (-0.5 * width, 0.5 * width);
        let quad = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| {
            [
                Tri {
                    v: [a, b, c],
                    part: 0,
                },
                Tri {
                    v: [a, c, d],
                    part: 0,
                },
            ]
        };
        let p = |x, y, z| Vec3::new(x, y, z);
        let mut t = Vec::new();
        // The face towards the origin and the roof.
        t.extend(quad(
            p(x0, 0.0, z0),
            p(x1, 0.0, z0),
            p(x1, height, z0),
            p(x0, height, z0),
        ));
        t.extend(quad(
            p(x0, height, z0),
            p(x1, height, z0),
            p(x1, height, z1),
            p(x0, height, z1),
        ));
        t.to_vec()
    }

    fn gun(elevation: (f64, f64)) -> GunParams {
        GunParams {
            elevation,
            ..GunParams::stand_in_ship_gun()
        }
    }

    #[test]
    fn a_tall_block_aft_shadows_the_bearings_it_covers() {
        // A mount 5 m up at the origin; a 30 m block 20 m astern, 24 m wide (±31° seen
        // from the mount) and 8 m deep.
        let s = Structure {
            tris: block(-20.0, 24.0, 30.0, 8.0),
        };
        let table = shadow_table(&s, Vec3::new(0.0, 5.0, 0.0), &|_| false, 2.0);
        // Dead astern: atan(25 / 20) = 51 degrees.
        let aft = f64::from(table[180]).to_degrees();
        assert!((aft - 51.3).abs() < 0.5, "{aft}");
        // Ahead and abeam nothing stands in the way.
        assert!(table[0] < -1.5 && table[90] < -1.5 && table[270] < -1.5);
        // A gun that can reach only 30 degrees may not point astern; one that reaches 80
        // may, but only above the clearance.
        let low = MountLimits::new(&gun((-4.0, 30.0)), Vec3::new(0.0, 5.0, 0.0), &table);
        assert!(!low.open(180.0) && low.open(90.0) && low.open(0.0));
        let high = MountLimits::new(&gun((-4.0, 80.0)), Vec3::new(0.0, 5.0, 0.0), &table);
        assert!(high.open(180.0));
        let (lo, _) = high.elevations(180.0).unwrap();
        assert!(lo.to_degrees() > 51.0, "{lo}");
        // A flat shot astern is held; a shot high enough passes.
        assert!(!high.allows(180.0, 0.02));
        assert!(high.allows(180.0, 1.2));
        assert!(!high.allows(180.0, 1.5), "above the gun's 80 degrees");
        // The sector the block covers: 180 +- about 31 degrees at the dead zone's edge.
        let closed = low.closed_sectors();
        assert_eq!(closed.len(), 1, "{closed:?}");
        assert!(closed[0].0 > 140 && closed[0].1 < 220, "{closed:?}");
    }

    #[test]
    fn the_guns_own_parts_are_no_shadow() {
        let mut tris = block(-20.0, 24.0, 30.0, 8.0);
        for t in &mut tris {
            t.part = 7;
        }
        let s = Structure { tris };
        let own = s.clone_own(7);
        let table = shadow_table(&s, Vec3::new(0.0, 5.0, 0.0), &own, 2.0);
        assert!(table.iter().all(|&e| e < -1.5));
    }

    impl Structure {
        fn clone_own(&self, part: u32) -> impl Fn(u32) -> bool + use<> {
            move |p| p == part
        }
    }

    #[test]
    fn a_window_holds_low_fire_over_the_bow() {
        // Dido's forward window: 330..30 degrees, elevation 2..45; abeam one down to -4.
        let g = GunParams {
            windows: vec![[330.0, 30.0, 2.0, 45.0], [30.0, 135.0, -4.0, 45.0]],
            ..gun((-4.0, 45.0))
        };
        let l = MountLimits::new(&g, Vec3::ZERO, &[]);
        // Over the bow a flat shot is held, never raised to a lob; higher than the window's
        // floor passes.
        assert!(!l.allows(0.0, 0.01));
        assert!(l.allows(0.0, 0.2));
        // Abeam the same flat shot is allowed; astern, outside every window, nothing is.
        assert!(l.allows(90.0, 0.01));
        assert!(!l.allows(200.0, 0.2));
        assert!(!l.open(200.0));
        // A target whose waterline lies below the floor but whose top the gun reaches: laid
        // at the window's floor (2 degrees, 0.035 rad); one wholly below it, or a lob's worth
        // above, is held.
        let floor = l.elevations(0.0).unwrap().0;
        assert!((floor - 2f64.to_radians()).abs() < 1e-6);
        assert_eq!(l.lay_in(0.0, (0.01, 0.3)), Some(floor));
        assert_eq!(l.lay_in(0.0, (0.01, 0.03)), None);
        assert_eq!(l.lay_in(90.0, (0.01, 0.3)), Some(0.01));
        assert_eq!(l.lay_in(0.0, (1.0, 1.2)), None);
        assert!(l.open(350.0) && l.open(30.0) && l.open(100.0));
    }

    /// A ring of wall `radius` m round the origin, `top` m high, in 30-degree panels.
    fn rim(radius: f32, top: f32) -> Vec<Tri> {
        let at = |k: i32, y: f32| {
            let a = (k as f32 * 30.0).to_radians();
            Vec3::new(radius * a.sin(), y, -radius * a.cos())
        };
        (0..12)
            .flat_map(|k| {
                let (a0, a1, b0, b1) = (at(k, 0.0), at(k + 1, 0.0), at(k, top), at(k + 1, top));
                [
                    Tri {
                        v: [a0, a1, b1],
                        part: 0,
                    },
                    Tri {
                        v: [a0, b1, b0],
                        part: 0,
                    },
                ]
            })
            .collect()
    }

    #[test]
    fn a_tub_rim_below_the_bores_lets_the_gun_fire_flat() {
        // A light gun on a raised platform, its trunnions 1.17 m over the floor and its tub's
        // rim 3 cm higher, 2 m out; the data's muzzles stand 0.2 m over the trunnions.
        let s = Structure {
            tris: rim(2.06, 1.2),
        };
        let pivot = Vec3::new(0.0, 1.17, 0.0);
        let muzzles = [Vec3::new(0.08, 1.37, -1.6), Vec3::new(-0.08, 1.37, -1.6)];
        let gun = gun((-5.0, 85.0));
        // From the trunnions the rim shadows every bearing: a flat shot is held all round.
        let low = MountLimits::new(&gun, pivot, &shadow_table(&s, pivot, &|_| false, 1.0));
        assert!((0..360).all(|b| !low.allows(f64::from(b), -0.003)));
        // From the bores it clears: the flat shot passes over the rim.
        let origin = bore_origin(pivot, &muzzles);
        assert!((origin.y - 1.37).abs() < 1e-6);
        let l = MountLimits::new(&gun, pivot, &shadow_table(&s, origin, &|_| false, 1.0));
        assert!((0..360).all(|b| l.allows(f64::from(b), -0.003)), "{l:?}");
        assert_eq!(bore_origin(pivot, &[]), pivot);
    }

    #[test]
    fn rigging_over_a_mount_casts_no_shadow() {
        // A stay running 30 m fore and aft 13 m over a mount, 4 cm across, and a 0.5 m mast;
        // a solid deckhouse face is kept.
        let stay = [
            Vec3::new(-0.02, 18.0, -15.0),
            Vec3::new(0.02, 18.0, -15.0),
            Vec3::new(0.02, 18.0, 15.0),
        ];
        assert!(thin(stay));
        let mast = [
            Vec3::new(-0.25, 0.0, 4.0),
            Vec3::new(0.25, 0.0, 4.0),
            Vec3::new(0.25, 20.0, 4.0),
        ];
        assert!(thin(mast));
        let wall = block(10.0, 6.0, 4.0, 1.0);
        assert!(wall.iter().all(|t| !thin(t.v)));
    }

    #[test]
    fn a_wrapped_arc_keeps_its_sector() {
        // A director that may not train aft: 210..150 is the forward sector.
        let g = GunParams {
            traverse: (210.0, 150.0),
            ..gun((-5.0, 80.0))
        };
        let l = MountLimits::new(&g, Vec3::ZERO, &[]);
        assert!(l.open(0.0) && l.open(149.0) && l.open(211.0));
        assert!(!l.open(180.0) && !l.open(160.0));
        assert_eq!(l.closed_sectors(), vec![(151, 209)]);
    }

    #[test]
    fn a_mount_never_trains_through_a_dead_zone() {
        let g = gun((-4.0, 40.0));
        // Closed 80..100 by a shadow needing more than the gun can give.
        let mut shadow = vec![-std::f32::consts::FRAC_PI_2; BINS];
        for s in &mut shadow[80..=100] {
            *s = 1.2;
        }
        let l = MountLimits::new(&g, Vec3::ZERO, &shadow);
        assert!(!l.open(90.0));
        let mut train = 60.0_f64.to_radians();
        let want = 120.0_f64.to_radians();
        for _ in 0..4000 {
            train = l.train_towards(train, want, 0.5_f64.to_radians());
            assert!(l.open(train.to_degrees()), "{}", train.to_degrees());
        }
        assert!((train - want).abs() < 1e-6, "{}", train.to_degrees());
        // A wanted bearing inside the zone is held at the nearer edge.
        let mut train = 60.0_f64.to_radians();
        for _ in 0..4000 {
            train = l.train_towards(train, 85.0_f64.to_radians(), 0.5_f64.to_radians());
        }
        assert!(
            (train.to_degrees() - 79.0).abs() < 1.5,
            "{}",
            train.to_degrees()
        );
    }

    #[test]
    fn a_mount_trains_across_a_bearing_only_the_windows_close() {
        // A forward gun, arc 215..145 through the bow, whose windows leave 350..10 without
        // fire: resting at the bow it reaches a target to port, and from starboard it
        // swings across the bow to port (never the long way, outside its arc).
        let g = GunParams {
            traverse: (215.0, 145.0),
            windows: vec![[215.0, 350.0, -4.0, 30.0], [10.0, 145.0, -4.0, 30.0]],
            ..gun((-5.0, 30.0))
        };
        let l = MountLimits::new(&g, Vec3::ZERO, &[]);
        assert!(!l.open(0.0) && l.trainable(0.0) && !l.trainable(180.0));
        for start in [0.0, 60.0] {
            let mut train = f64::to_radians(start);
            let want = 314.0_f64.to_radians();
            for _ in 0..1000 {
                train = l.train_towards(train, want, 0.5_f64.to_radians());
                assert!(l.trainable(train.to_degrees()), "{}", train.to_degrees());
            }
            assert!(
                (train - want).abs() < 1e-6,
                "{start}: {}",
                train.to_degrees()
            );
        }
    }
}
