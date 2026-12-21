//! The hazards' numbers from the data: mine damage, models, controllers, lifeboats, layouts.

use super::*;

/// Model `path` built for its geometry only; `None` if it does not load.
fn geometry(vfs: &Vfs, path: &str) -> Option<opensh_assets::Model> {
    let mut cache = opensh_assets::AssetCache::default();
    let mut b = opensh_assets::ModelBuilder::new(vfs, &mut cache);
    b.set_geometry_only(true);
    b.add_file(path, glam::Mat4::IDENTITY).ok()?;
    Some(b.finish())
}

/// The model-space origin of node `i` of `model`.
fn node_origin(model: &opensh_assets::Model, i: usize) -> glam::Vec3 {
    // A root's local transform is its model-space one; a child's needs its parents'.
    let mut m = model.nodes[i].local;
    let mut at = model.nodes[i].parent;
    while let Some(p) = at {
        m = model.nodes[p].local * m;
        at = model.nodes[p].parent.filter(|&q| q < p);
    }
    m.w_axis.truncate()
}

/// Bounds of model `path` and the model-space origin of its node `node` (geometry only);
/// `None` if the file or node is missing or has no geometry.
pub(super) fn model_bounds(
    vfs: &Vfs,
    path: &str,
    node: &str,
) -> Option<(glam::Vec3, glam::Vec3, glam::Vec3)> {
    let model = geometry(vfs, path)?;
    let i = model
        .nodes
        .iter()
        .position(|n| n.name.eq_ignore_ascii_case(node))?;
    let bounds = model.subtree_bounds(i)?;
    Some((bounds.min, bounds.max, node_origin(&model, i)))
}

/// The body radius (m) of model `path`: the farthest horizontal (x or z) extent about the
/// origin of node `node` (`None`: the model's first root) of the geometry of that node and
/// the nodes below it. A cable is no part of the body: a node below it whose name holds
/// `cable` (the library bomb's `GroundCable`) is left out with its subtree, and the height
/// is not measured (the mine's mesh carries its mooring cable down to the sea floor).
/// `None` if the model does not load, lacks the node or the body has no geometry.
pub(super) fn body_radius(vfs: &Vfs, path: &str, node: Option<&str>) -> Option<f64> {
    let model = geometry(vfs, path)?;
    let i = match node {
        Some(name) => model
            .nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case(name))?,
        None => model.nodes.iter().position(|n| n.parent.is_none())?,
    };
    let o = node_origin(&model, i);
    // True if node `j` (at or below `i`) is a cable or hangs on one below `i`.
    let on_cable = |j: usize| {
        let mut at = Some(j);
        while let Some(k) = at.filter(|&k| k != i) {
            if model.nodes[k].name.to_ascii_lowercase().contains("cable") {
                return true;
            }
            at = model.nodes[k].parent.filter(|&p| p < k);
        }
        false
    };
    let r = model
        .parts
        .iter()
        .filter(|p| model.is_descendant(p.node, i) && !on_cable(p.node))
        .flat_map(|p| {
            let (lo, hi) = (p.mesh.bounds.min, p.mesh.bounds.max);
            (0..8).map(move |c| {
                let v = glam::Vec3::new(
                    if c & 1 == 0 { lo.x } else { hi.x },
                    if c & 2 == 0 { lo.y } else { hi.y },
                    if c & 4 == 0 { lo.z } else { hi.z },
                );
                let w = p.transform.transform_point3(v) - o;
                w.x.abs().max(w.z.abs())
            })
        })
        .fold(None, |m: Option<f32>, d| Some(m.map_or(d, |m| m.max(d))))?;
    r.is_finite().then_some(f64::from(r))
}

impl HazardConfig {
    /// [`Self::load`], shared by the loads of one data set ([`opensh_assets::shared`]):
    /// it builds the mine's and the net's models, a mission's load did that each time.
    pub fn shared(vfs: &Vfs) -> std::sync::Arc<Self> {
        static SHARED: opensh_assets::shared::Shared<HazardConfig> =
            opensh_assets::shared::Shared::new();
        SHARED.get_or_build(vfs, || Self::load(vfs))
    }

    /// Reads the sizes from the data's mine, net and lifeboat models; a model that does
    /// not load keeps its default (logged).
    pub fn load(vfs: &Vfs) -> Self {
        let mut c = Self::default();
        match body_radius(vfs, MINE_MODEL.0, Some(MINE_MODEL.1)) {
            Some(r) if r > 0.1 => c.mine_radius = r,
            Some(_) => {}
            None => tracing::warn!("hazards: no mine model; default mine size"),
        }
        match model_bounds(vfs, NET_MODEL.0, NET_MODEL.1) {
            Some((lo, hi, o)) if hi.x - lo.x > 1.0 && hi.y - lo.y > 1.0 => {
                c.net_stride = f64::from(hi.x - lo.x);
                c.net_start = f64::from(o.x - lo.x);
                c.net_top = f64::from(hi.y - o.y);
                c.net_drop = f64::from(o.y - lo.y);
            }
            _ => tracing::warn!("hazards: no net model; default net size"),
        }
        match mine_damage(vfs) {
            Some(d) => c.mine_damage = d,
            None => tracing::warn!("hazards: no mine damage record; the stock one"),
        }
        if let Some(q) = controller_value(vfs, MINEFIELD_OBJECT, "StaticObject", "SquareLength")
            .filter(|q| *q > 0.0)
        {
            c.mine_square = q;
        }
        c.survivors = model_bounds(vfs, LIFEBOAT_MODEL.0, LIFEBOAT_MODEL.1).is_some();
        if c.survivors {
            c.lifeboats = data::lifeboats_by_model(vfs);
            c.raft_drift = data::raft_drifts(vfs);
            // A boat without a mover drifts like the first raft.
            for i in 1..c.raft_drift.len() {
                if c.raft_drift[i].time <= 0.0 {
                    c.raft_drift[i] = c.raft_drift[0];
                }
            }
        }
        c
    }

    /// Lifeboats the ship with model `model` launches (0: none).
    pub fn lifeboats_of(&self, model: &str) -> u32 {
        let key = model.to_ascii_lowercase();
        self.lifeboats
            .binary_search_by(|(m, _)| m.as_str().cmp(&key))
            .map_or(0, |i| self.lifeboats[i].1)
    }

    /// How the fields' mines are laid out.
    pub fn mine_layout(&self) -> field::MineLayout {
        field::MineLayout {
            square: self.mine_square,
            body_radius: self.mine_radius,
        }
    }
}

/// The first `class` controller of `path` (read and parsed once) for which `pick` gives a
/// value; controllers are decoded only until one does.
pub(super) fn first_controller<T>(
    vfs: &Vfs,
    path: &str,
    class: &str,
    pick: impl Fn(&opensh_formats::controllers::PropertyTree) -> Option<T>,
) -> Option<T> {
    let scene = opensh_assets::shared::scene(vfs, path).ok()?;
    scene
        .controllers
        .iter()
        .filter(|c| c.class == class)
        .find_map(|c| pick(&crate::guns::data::tree(c)?))
}

/// A number of the first `class` controller of `path` that has `key`.
pub(super) fn controller_value(vfs: &Vfs, path: &str, class: &str, key: &str) -> Option<f64> {
    first_controller(vfs, path, class, |t| t.number(key))
}

/// The mine's damage record (`Explossive` `AmmoDamageInfo` in [`MINE_DAMAGE_FILE`]; the
/// explosive record of [`super::explosives::explosive_record`]).
pub fn mine_damage(vfs: &Vfs) -> Option<AmmoDamage> {
    super::explosives::explosive_record(vfs, MINE_DAMAGE_FILE).map(|r| r.damage)
}

/// The `VisibleUnderWater` flag (`Under`) of node `node` in `path` or the nearest of its
/// descendants that has one (`None` without one): whether the model is drawn when it is
/// under water (the observer, 2026-12-13: the mine is seen under water by this flag).
pub fn visible_under_water(vfs: &Vfs, path: &str, node: &str) -> Option<bool> {
    let scene = opensh_assets::shared::scene(vfs, path).ok()?;
    let root = scene.nodes.iter().find(|n| {
        scene
            .name(n.id)
            .is_some_and(|m| m.eq_ignore_ascii_case(node))
    })?;
    // Breadth first from the node.
    let mut level = vec![root.id];
    while !level.is_empty() {
        for id in &level {
            let flag = scene
                .controllers
                .iter()
                .filter(|c| c.target == *id && c.class == "VisibleUnderWater")
                .find_map(|c| crate::guns::data::tree(c)?.get("Under")?.as_bool());
            if flag.is_some() {
                return flag;
            }
        }
        level = scene
            .nodes
            .iter()
            .filter(|n| level.contains(&n.parent))
            .map(|n| n.id)
            .collect();
    }
    None
}
