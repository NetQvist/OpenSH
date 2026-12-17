//! Forests: the vegetation patches of `data/Terrain/Forests` (`notes/formats/forests.md`) and
//! their stamping onto the land (`documentation/rendering/forests.md`).
//!
//! A patch is a scene file of tree instances (record type 11) pointing into a library kit;
//! [`ForestPatch`] keeps each tree's target, its horizontal offset in metres from the
//! patch's north-west corner and its stored rotation. `Terrain.cfg` names a patch per
//! terrain type and season (`ForestName`, [`crate::landcover::TerrainTypeDef::forest`]).
//!
//! Stamping (`twoteam/behaviour_spec_two_team.md` 5.16 (A); the data says only which patch a
//! terrain type carries): the map is cut into [`TILE`] squares anchored at map 0/0; each
//! coastal square without buildings gets ONE copy of the patch the terrain type at the
//! square's centre carries on the day, centred within [`CENTRE_SCATTER`] of the square's centre and turned by a random
//! angle, the same at every visit (the random numbers are a hash of the square). A tree
//! stands on the terrain under it and is dropped where the ground is below
//! [`ForestRules::min_height`]; its height is the terrain's.

use opensh_formats::FormatError;
use opensh_formats::container::ObjectId;
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::landcover::LandCover;

/// Virtual folder of the patches.
pub const FORESTS_DIR: &str = "data/Terrain/Forests";

/// Side of a forest square (map metres; spec 5.16 (A): the 5 km terrain tile).
pub const TILE: f64 = 5_000.0;

/// How far (metres) a patch's centre may lie from its square's centre, each way (spec 5.16
/// (A): within 1 km).
pub const CENTRE_SCATTER: f64 = 1_000.0;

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
    /// The trees' extent east and south (metres, at least 1); the patch turns about its
    /// middle.
    pub extent: [f32; 2],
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
                extent: [1.0, 1.0],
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
        ForestPatch {
            name: name.to_string(),
            trees,
            extent,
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

/// Where trees may stand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ForestRules {
    /// Lowest ground (metres): trees on lower ground are dropped (`twoteam/
    /// behaviour_spec_two_team.md` 5.16 (A): 6 m; no data key holds it, `Terrain.cfg`'s
    /// `MaxHeightForTex01` is the beach texture's top).
    pub min_height: f32,
}

impl Default for ForestRules {
    fn default() -> Self {
        ForestRules { min_height: 6.0 }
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
    /// The copy's turn about the vertical (radians, as [`glam`]'s `Quat::from_rotation_y`),
    /// added to the tree's own stored rotation.
    pub yaw: f32,
    /// A fixed random number in `[0, 1)` per stamped tree (the renderer's thinning order).
    pub rank: f32,
}

/// One forest square's copy of a patch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileCopy {
    /// Patch index in the [`ForestSet`].
    pub patch: u16,
    /// Map metres of the patch's middle.
    pub centre: [f64; 2],
    /// Turn about the vertical (radians, `Quat::from_rotation_y` sense: x' = x cos + z sin,
    /// z' = z cos − x sin).
    pub yaw: f32,
}

/// What the world says of a forest square (see [`place_block`]).
pub trait TileSite {
    /// True if the square is coastal (its highest sample at least [`ForestRules::min_height`]
    /// and its lowest below sea level) and has no buildings; only such a square carries a
    /// forest.
    fn forested(&mut self, i: i64, j: i64) -> bool;
    /// The game terrain type at a map position.
    fn type_at(&self, x: f64, z: f64) -> u8;
    /// The terrain height (metres) at a map position.
    fn ground(&mut self, x: f64, z: f64) -> f32;
}

/// The copy of a patch the square `(i, j)` carries, if any. `by_type` is
/// [`ForestSet::by_type`] for the day.
pub fn tile_copy(
    set: &ForestSet,
    by_type: &[Option<u16>],
    site: &mut dyn TileSite,
    i: i64,
    j: i64,
) -> Option<TileCopy> {
    if !site.forested(i, j) {
        return None;
    }
    // The type at the square's centre picks the patch.
    let at = [(i as f64 + 0.5) * TILE, (j as f64 + 0.5) * TILE];
    let ty = usize::from(site.type_at(at[0], at[1]));
    let patch = by_type.get(ty).copied().flatten()?;
    set.patches.get(usize::from(patch))?;
    let h = |k: u64| unit_random(patch, k, i, j);
    let centre = [
        (i as f64 + 0.5) * TILE + (2.0 * f64::from(h(1)) - 1.0) * CENTRE_SCATTER,
        (j as f64 + 0.5) * TILE + (2.0 * f64::from(h(2)) - 1.0) * CENTRE_SCATTER,
    ];
    Some(TileCopy {
        patch,
        centre,
        yaw: h(3) * std::f32::consts::TAU,
    })
}

/// Stamps the trees standing in the block `[x0, z0, x1, z1]` (map metres) into `out`: those
/// of every square copy ([`tile_copy`]) that reaches the block.
pub fn place_block(
    set: &ForestSet,
    by_type: &[Option<u16>],
    site: &mut dyn TileSite,
    rules: ForestRules,
    block: [f64; 4],
    out: &mut Vec<PlacedTree>,
) {
    let [x0, z0, x1, z1] = block;
    // A copy lies within its patch's half diagonal of its centre, which is within the
    // scatter of the square's centre.
    let reach = set
        .patches
        .iter()
        .map(|p| f64::from(p.extent[0].hypot(p.extent[1])) * 0.5)
        .fold(0.0, f64::max)
        + CENTRE_SCATTER
        + 0.5 * TILE * std::f64::consts::SQRT_2;
    let (i0, i1) = (
        ((x0 - reach) / TILE).floor() as i64,
        ((x1 + reach) / TILE).floor() as i64,
    );
    let (j0, j1) = (
        ((z0 - reach) / TILE).floor() as i64,
        ((z1 + reach) / TILE).floor() as i64,
    );
    for i in i0..=i1 {
        for j in j0..=j1 {
            let Some(copy) = tile_copy(set, by_type, site, i, j) else {
                continue;
            };
            let patch = &set.patches[usize::from(copy.patch)];
            let (sin, cos) = f64::from(copy.yaw).sin_cos();
            let mid = [
                f64::from(patch.extent[0]) * 0.5,
                f64::from(patch.extent[1]) * 0.5,
            ];
            for (t, tree) in patch.trees.iter().enumerate() {
                let (dx, dz) = (
                    f64::from(tree.offset[0]) - mid[0],
                    f64::from(tree.offset[1]) - mid[1],
                );
                let x = copy.centre[0] + dx * cos + dz * sin;
                let z = copy.centre[1] + dz * cos - dx * sin;
                if x < x0 || x >= x1 || z < z0 || z >= z1 {
                    continue;
                }
                let y = site.ground(x, z);
                if y < rules.min_height {
                    continue;
                }
                out.push(PlacedTree {
                    x,
                    z,
                    y,
                    patch: copy.patch,
                    tree: t as u32,
                    yaw: copy.yaw,
                    rank: unit_random(copy.patch, 16 + t as u64, i, j),
                });
            }
        }
    }
}

/// A fixed random number in `[0, 1)` from a patch, a salt and a square (splitmix64).
fn unit_random(patch: u16, salt: u64, i: i64, j: i64) -> f32 {
    let mut h = (u64::from(patch) << 48) ^ (salt << 20);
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
        assert_eq!(p.extent, [100.0, 1.0]);
    }

    /// A world of one type, flat ground, coastal squares `ok` and no others.
    struct Flat {
        height: f32,
        ok: fn(i64, i64) -> bool,
    }

    impl TileSite for Flat {
        fn forested(&mut self, i: i64, j: i64) -> bool {
            (self.ok)(i, j)
        }
        fn type_at(&self, _: f64, _: f64) -> u8 {
            0
        }
        fn ground(&mut self, _: f64, _: f64) -> f32 {
            self.height
        }
    }

    #[test]
    fn one_copy_per_coastal_square_near_its_centre_the_same_every_time() {
        let set = ForestSet {
            patches: vec![patch()],
        };
        let by_type = [Some(0u16), None];
        let mut site = Flat {
            height: 20.0,
            ok: |i, j| (i, j) == (0, 0),
        };
        let a = tile_copy(&set, &by_type, &mut site, 0, 0).unwrap();
        assert_eq!(a, tile_copy(&set, &by_type, &mut site, 0, 0).unwrap());
        assert!((a.centre[0] - 0.5 * TILE).abs() <= CENTRE_SCATTER);
        assert!((a.centre[1] - 0.5 * TILE).abs() <= CENTRE_SCATTER);
        assert!((0.0..std::f32::consts::TAU).contains(&a.yaw));
        // A square that is not coastal, or has buildings, carries none.
        assert!(tile_copy(&set, &by_type, &mut site, 1, 0).is_none());
        // A type with no patch carries none.
        struct Other(Flat);
        impl TileSite for Other {
            fn forested(&mut self, i: i64, j: i64) -> bool {
                self.0.forested(i, j)
            }
            fn type_at(&self, _: f64, _: f64) -> u8 {
                1
            }
            fn ground(&mut self, x: f64, z: f64) -> f32 {
                self.0.ground(x, z)
            }
        }
        let mut other = Other(Flat {
            height: 20.0,
            ok: |_, _| true,
        });
        assert!(tile_copy(&set, &by_type, &mut other, 0, 0).is_none());
    }

    #[test]
    fn stamping_puts_the_trees_of_one_copy_and_drops_low_ground() {
        let set = ForestSet {
            patches: vec![patch()],
        };
        let by_type = [Some(0u16)];
        let rules = ForestRules::default();
        let whole = [-20_000.0, -20_000.0, 20_000.0, 20_000.0];
        let mut site = Flat {
            height: 20.0,
            ok: |i, j| (i, j) == (0, 0),
        };
        let mut out = Vec::new();
        place_block(&set, &by_type, &mut site, rules, whole, &mut out);
        // One copy: the patch's two trees, 100 m apart whatever the turn.
        assert_eq!(out.len(), 2);
        let d = (out[0].x - out[1].x).hypot(out[0].z - out[1].z);
        assert!((d - 100.0).abs() < 1e-6);
        assert!(out.iter().all(|t| t.y == 20.0 && t.patch == 0));
        assert!(out.iter().all(|t| (0.0..1.0).contains(&t.rank)));
        let mut again = Vec::new();
        place_block(&set, &by_type, &mut site, rules, whole, &mut again);
        assert_eq!(out, again);
        // Cut into two blocks the same trees come out once each.
        let mut split = Vec::new();
        for b in [
            [-20_000.0, -20_000.0, 2_500.0, 20_000.0],
            [2_500.0, -20_000.0, 20_000.0, 20_000.0],
        ] {
            place_block(&set, &by_type, &mut site, rules, b, &mut split);
        }
        assert_eq!(split.len(), 2);
        // Ground below 6 m carries none.
        site.height = 5.0;
        out.clear();
        place_block(&set, &by_type, &mut site, rules, whole, &mut out);
        assert!(out.is_empty());
    }
}
