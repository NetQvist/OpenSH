//! Forests: the vegetation patches of `data/Terrain/Forests` (`notes/formats/forests.md`) and
//! their stamping onto the land (`documentation/rendering/forests.md`).
//!
//! A patch is a scene file of tree instances (record type 11) pointing into a library kit;
//! [`ForestPatch`] keeps each tree's target, its horizontal offset in metres from the
//! patch's north-west corner and its stored rotation. `Terrain.cfg` names a patch per
//! terrain type and season (`ForestName`, [`crate::landcover::TerrainTypeDef::forest`]).
//!
//! Stamping (our rule; the data says only which patch a terrain type carries): each patch
//! repeats over the map on a grid of its own extent plus one mean tree spacing, anchored at
//! map 0/0, so the forest is continuous and the same at every visit. A stamped tree stands
//! where the terrain type under it carries that patch on the day, the ground is above the
//! beach (`MaxHeightForTex01`) and no steeper than where the slope texture is complete
//! (`MaxGradientValue`), both from `Terrain.cfg`; its height is the terrain's.

use opensh_formats::FormatError;
use opensh_formats::container::ObjectId;
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::landcover::{LandCover, TerrainTexturing};

/// Virtual folder of the patches.
pub const FORESTS_DIR: &str = "data/Terrain/Forests";

/// Metres per scene-file unit (`opensh_formats::scene`, the shared container's frame).
const UNIT_METRES: f32 = 10.0;

/// One tree of a patch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PatchTree {
    /// The instanced library node (a tree model of the kit).
    pub target: ObjectId,
    /// Metres east and south of the patch's north-west corner (engine frame: x east,
    /// z south).
    pub offset: [f32; 2],
    /// Euler angles as stored (radians, node convention).
    pub rotation: [f32; 3],
}

/// A vegetation patch.
#[derive(Debug, Clone, PartialEq)]
pub struct ForestPatch {
    /// The patch's name (`ForestName`).
    pub name: String,
    /// The trees, in file order.
    pub trees: Vec<PatchTree>,
    /// Repeat period east and south (metres): the trees' extent plus one mean spacing.
    pub period: [f32; 2],
}

impl ForestPatch {
    /// Parses a patch file.
    pub fn parse(name: &str, data: &[u8]) -> Result<Self, FormatError> {
        Ok(Self::from_scene(name, &Scene::parse(data)?))
    }

    /// The patch of a parsed scene: every instance is a tree; the stored height is dropped
    /// (trees are snapped to the terrain).
    pub fn from_scene(name: &str, scene: &Scene) -> Self {
        // File frame: x east, z north; engine: z south.
        let at = |t: [f32; 3]| [t[0] * UNIT_METRES, -t[2] * UNIT_METRES];
        let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
        for i in &scene.instances {
            let p = at(i.translation);
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        if scene.instances.is_empty() {
            return ForestPatch {
                name: name.to_string(),
                trees: Vec::new(),
                period: [1.0, 1.0],
            };
        }
        let trees: Vec<PatchTree> = scene
            .instances
            .iter()
            .map(|i| {
                let p = at(i.translation);
                PatchTree {
                    target: i.target,
                    offset: [p[0] - min[0], p[1] - min[1]],
                    rotation: i.rotation,
                }
            })
            .collect();
        let extent = [(max[0] - min[0]).max(1.0), (max[1] - min[1]).max(1.0)];
        let spacing = (extent[0] * extent[1] / trees.len() as f32).sqrt();
        ForestPatch {
            name: name.to_string(),
            trees,
            period: [extent[0] + spacing, extent[1] + spacing],
        }
    }
}

/// Every patch `Terrain.cfg` names, loaded once per data set.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ForestSet {
    /// The patches, in the order `Terrain.cfg` first names them.
    pub patches: Vec<ForestPatch>,
}

impl ForestSet {
    /// Loads every patch named by `cover`'s type definitions; a missing or malformed file
    /// is logged and left out.
    pub fn open(vfs: &Vfs, cover: &LandCover) -> Self {
        let mut set = ForestSet::default();
        for name in cover.defs.iter().filter_map(|d| d.forest.as_deref()) {
            if set.index(name).is_some() {
                continue;
            }
            let path = format!("{FORESTS_DIR}/{name}.dat");
            match vfs.read(&path).map(|b| ForestPatch::parse(name, &b)) {
                Ok(Ok(p)) => set.patches.push(p),
                Ok(Err(e)) => tracing::warn!("{path}: {e}"),
                Err(e) => tracing::warn!("{path}: {e}"),
            }
        }
        set
    }

    /// The patch named `name` (any case).
    pub fn index(&self, name: &str) -> Option<usize> {
        self.patches
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// Per game terrain type (index), the patch it carries on day `mmdd`, from the type's
    /// definition for that day ([`LandCover::def_for`]).
    pub fn by_type(&self, cover: &LandCover, mmdd: u16) -> Vec<Option<u16>> {
        (0..=cover.max_type())
            .map(|t| {
                cover
                    .def_for(t, mmdd)
                    .filter(|d| d.terrain_type == t)
                    .and_then(|d| d.forest.as_deref())
                    .and_then(|n| self.index(n))
                    .and_then(|i| u16::try_from(i).ok())
            })
            .collect()
    }
}

/// Where trees may stand (from `Terrain.cfg`'s `[Terrain]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ForestRules {
    /// Lowest ground (metres): the beach texture's top, `MaxHeightForTex01`.
    pub min_height: f32,
    /// Steepest ground (sine of the slope): where the slope texture is complete,
    /// `MaxGradientValue`.
    pub max_slope: f32,
}

impl ForestRules {
    /// The rules of a data set's texturing values.
    pub fn of(t: &TerrainTexturing) -> Self {
        ForestRules {
            min_height: t.low_max_height,
            max_slope: t.slope_end,
        }
    }
}

/// A stamped tree.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedTree {
    /// Map metres east.
    pub x: f64,
    /// Map metres south.
    pub z: f64,
    /// Terrain height under it (metres).
    pub y: f32,
    /// Patch index in the [`ForestSet`].
    pub patch: u16,
    /// Tree index in the patch.
    pub tree: u32,
    /// A fixed random number in `[0, 1)` per stamped tree (the renderer's thinning order).
    pub rank: f32,
}

/// Horizontal step (metres) of the slope test, as the harbour's settlement rule.
const SLOPE_STEP: f64 = 10.0;

/// Stamps the trees standing in the block `[x0, x1) × [z0, z1)` (map metres) into `out`.
/// `by_type` is [`ForestSet::by_type`] for the day, `type_at` the game terrain type at a
/// map position and `ground` the terrain height there.
pub fn place_block(
    set: &ForestSet,
    by_type: &[Option<u16>],
    type_at: &dyn Fn(f64, f64) -> u8,
    rules: ForestRules,
    block: [f64; 4],
    ground: &mut dyn FnMut(f64, f64) -> f32,
    out: &mut Vec<PlacedTree>,
) {
    let [x0, z0, x1, z1] = block;
    let mut used: Vec<u16> = by_type.iter().flatten().copied().collect();
    used.sort_unstable();
    used.dedup();
    for p in used {
        let Some(patch) = set.patches.get(usize::from(p)) else {
            continue;
        };
        let (px, pz) = (f64::from(patch.period[0]), f64::from(patch.period[1]));
        let (i0, i1) = ((x0 / px).floor() as i64, (x1 / px).floor() as i64);
        let (j0, j1) = ((z0 / pz).floor() as i64, (z1 / pz).floor() as i64);
        for i in i0..=i1 {
            for j in j0..=j1 {
                for (t, tree) in patch.trees.iter().enumerate() {
                    let x = i as f64 * px + f64::from(tree.offset[0]);
                    let z = j as f64 * pz + f64::from(tree.offset[1]);
                    if x < x0 || x >= x1 || z < z0 || z >= z1 {
                        continue;
                    }
                    let ty = usize::from(type_at(x, z));
                    if by_type.get(ty).copied().flatten() != Some(p) {
                        continue;
                    }
                    let y = ground(x, z);
                    if y < rules.min_height {
                        continue;
                    }
                    let dx = f64::from(ground(x + SLOPE_STEP, z) - ground(x - SLOPE_STEP, z));
                    let dz = f64::from(ground(x, z + SLOPE_STEP) - ground(x, z - SLOPE_STEP));
                    let g = dx.hypot(dz) / (2.0 * SLOPE_STEP);
                    if g / (1.0 + g * g).sqrt() > f64::from(rules.max_slope) {
                        continue;
                    }
                    out.push(PlacedTree {
                        x,
                        z,
                        y,
                        patch: p,
                        tree: t as u32,
                        rank: rank(p, t as u32, i, j),
                    });
                }
            }
        }
    }
}

/// A fixed random number in `[0, 1)` for a stamped tree (splitmix64 of its identity).
fn rank(patch: u16, tree: u32, i: i64, j: i64) -> f32 {
    let mut h = (u64::from(patch) << 48) ^ (u64::from(tree) << 20);
    h ^= (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::scene::Instance;

    fn patch() -> ForestPatch {
        // Two trees 100 m apart east-west: file x -5 and +5 units, z +2 units (north).
        let inst = |id: u64, x: f32| Instance {
            id: ObjectId(id),
            parent: ObjectId(1),
            target: ObjectId(100 + id),
            translation: [x, 0.1, 2.0],
            rotation: [0.0, 0.5, 0.0],
        };
        let mut scene = Scene::default();
        scene.instances = vec![inst(2, -5.0), inst(3, 5.0)];
        ForestPatch::from_scene("Forest", &scene)
    }

    #[test]
    fn a_patch_is_offsets_from_its_corner_in_metres() {
        let p = patch();
        assert_eq!(p.trees.len(), 2);
        assert_eq!(p.trees[0].offset, [0.0, 0.0]);
        assert_eq!(p.trees[1].offset, [100.0, 0.0]);
        assert_eq!(p.trees[1].target, ObjectId(103));
        assert_eq!(p.trees[0].rotation, [0.0, 0.5, 0.0]);
        // Extent 100 x 1 (minimum), spacing sqrt(100 / 2).
        let s = 50f32.sqrt();
        assert!((p.period[0] - (100.0 + s)).abs() < 1e-4);
        assert!((p.period[1] - (1.0 + s)).abs() < 1e-4);
    }

    #[test]
    fn stamping_follows_type_height_and_slope() {
        let set = ForestSet {
            patches: vec![patch()],
        };
        // Type 0 carries the patch, type 1 none.
        let by_type = [Some(0u16), None];
        let rules = ForestRules {
            min_height: 5.0,
            max_slope: 0.3,
        };
        let px = f64::from(set.patches[0].period[0]);
        let block = [0.0, 0.0, 2.0 * px, 8.0];
        // Land everywhere at 20 m, west of 2 px type 0.
        let mut out = Vec::new();
        let all = |_: f64, _: f64| 0u8;
        place_block(
            &set,
            &by_type,
            &all,
            rules,
            block,
            &mut |_, _| 20.0,
            &mut out,
        );
        // Two columns of the grid in x, one row in z (period ~8.07 m): 4 trees.
        assert_eq!(out.len(), 4);
        assert!(out.iter().all(|t| t.y == 20.0 && t.patch == 0));
        assert!(out.iter().all(|t| (0.0..1.0).contains(&t.rank)));
        // The same block twice: the same trees.
        let mut again = Vec::new();
        place_block(
            &set,
            &by_type,
            &all,
            rules,
            block,
            &mut |_, _| 20.0,
            &mut again,
        );
        assert_eq!(out, again);
        // Type 1 east of x = px: only the western column.
        out.clear();
        let split = move |x: f64, _: f64| u8::from(x >= px);
        place_block(
            &set,
            &by_type,
            &split,
            rules,
            block,
            &mut |_, _| 20.0,
            &mut out,
        );
        assert_eq!(out.len(), 2);
        // The beach (below 5 m) carries none.
        out.clear();
        place_block(
            &set,
            &by_type,
            &all,
            rules,
            block,
            &mut |_, _| 3.0,
            &mut out,
        );
        assert!(out.is_empty());
        // A slope of 1 in 2 (sine 0.45) is too steep.
        out.clear();
        place_block(
            &set,
            &by_type,
            &all,
            rules,
            block,
            &mut |x, _| 100.0 + 0.5 * x as f32,
            &mut out,
        );
        assert!(out.is_empty());
    }
}
