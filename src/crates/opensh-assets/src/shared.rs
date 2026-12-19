//! Data derived from a data set's files, shared by every user that asks for the same key
//! (`documentation/game/load-benchmark/README.md`): the library tables the simulation reads (the
//! guns, the anti-submarine and air stores, the electronics), the large scene files that
//! no [`crate::AssetCache`] keeps, and the library files readers parse for a few values
//! ([`scene`]). A mission load asked for each of them 2–15 times, from the scenario's
//! worker, the model workers, the rooms and the crews, each reading and parsing the files
//! again.
//!
//! A value is held weakly: it lives while a user holds its `Arc` (the simulation keeps its
//! libraries for the game), and while a [`Hold`] is alive (a load in progress) every value
//! made or found meanwhile is also kept by it, so users that only borrow it for a moment
//! share it too. When a hold ends, what it kept goes unless another hold kept it too:
//! nothing stays from one load to the next that no game holds, and the museum's preload
//! in the menus keeps nothing alive through a mission's load.

use std::any::Any;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::AssetError;

/// A shared value, kept by a hold.
type Value = Arc<dyn Any + Send + Sync>;

/// What a shared value is, for the holds ([`Hold::let_units_go`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Library tables and files, large scenes.
    Library,
    /// A unit class's own files ([`unit_scene`]).
    Unit,
}

/// What one hold keeps: the values by address (each once), and whether it still keeps
/// the units' files.
struct Kept {
    id: u64,
    values: HashMap<usize, (Value, Kind)>,
    units: bool,
}

/// The holds alive now.
static HOLDS: Mutex<Vec<Kept>> = Mutex::new(Vec::new());
/// Their number (checked without the lock).
static LIVE_HOLDS: AtomicUsize = AtomicUsize::new(0);
/// The next hold's id.
static NEXT_HOLD: AtomicU64 = AtomicU64::new(0);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// While alive, every shared value made or found is kept ([`hold`]).
#[derive(Debug)]
#[must_use = "the values are kept only while the hold lives"]
pub struct Hold(u64);

/// Keeps the shared values made or found from now until the returned hold ends: take one
/// for a load, drop it when the load no longer reads the data or is abandoned.
pub fn hold() -> Hold {
    let id = NEXT_HOLD.fetch_add(1, Ordering::Relaxed);
    lock(&HOLDS).push(Kept {
        id,
        values: HashMap::new(),
        units: true,
    });
    LIVE_HOLDS.fetch_add(1, Ordering::SeqCst);
    Hold(id)
}

impl Hold {
    /// From now on keeps no unit files ([`unit_scene`]) and lets go of those it kept:
    /// a load's readers of the units' files are done (the model build reads its own),
    /// and they would only add to its heap.
    pub fn let_units_go(&self) {
        let gone: Vec<Value> = {
            let mut holds = lock(&HOLDS);
            let Some(k) = holds.iter_mut().find(|k| k.id == self.0) else {
                return;
            };
            k.units = false;
            let units: Vec<usize> = k
                .values
                .iter()
                .filter(|(_, (_, kind))| *kind == Kind::Unit)
                .map(|(a, _)| *a)
                .collect();
            units
                .into_iter()
                .filter_map(|a| k.values.remove(&a).map(|(v, _)| v))
                .collect()
        };
        // Dropped outside the lock.
        drop(gone);
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let kept = {
            let mut holds = lock(&HOLDS);
            let i = holds.iter().position(|k| k.id == self.0);
            i.map(|i| holds.swap_remove(i))
        };
        LIVE_HOLDS.fetch_sub(1, Ordering::SeqCst);
        // Dropped outside the lock (large scenes free a lot).
        drop(kept);
    }
}

/// Every live hold that keeps values of `kind` keeps `v`.
fn keep<T: Send + Sync + 'static>(v: &Arc<T>, kind: Kind) {
    if LIVE_HOLDS.load(Ordering::SeqCst) == 0 {
        return;
    }
    // The address is unique while any hold keeps the value.
    let addr = Arc::as_ptr(v) as usize;
    for k in lock(&HOLDS)
        .iter_mut()
        .filter(|k| k.units || kind == Kind::Library)
    {
        k.values
            .entry(addr)
            .or_insert_with(|| (v.clone() as Value, kind));
    }
}

/// The number of distinct values kept by holds now (tests, the benchmark).
pub fn kept() -> usize {
    let holds = lock(&HOLDS);
    let mut all: Vec<usize> = holds
        .iter()
        .flat_map(|k| k.values.keys().copied())
        .collect();
    all.sort_unstable();
    all.dedup();
    all.len()
}

/// One slot per key: the value while someone holds it.
type Slot<T> = Arc<Mutex<Weak<T>>>;

/// Values of type `T` by key (a data set, or a data set and a file), shared while held
/// (module docs). Use as a `static`.
#[derive(Debug)]
pub struct Shared<T> {
    slots: Mutex<Option<HashMap<String, Slot<T>>>>,
    kind: Kind,
}

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Self {
            slots: Mutex::new(None),
            kind: Kind::Library,
        }
    }
}

/// Slots kept before the dead ones are swept.
const SWEEP_AT: usize = 32;

impl<T: Send + Sync + 'static> Shared<T> {
    /// No values.
    pub const fn new() -> Self {
        Self::of_kind(Kind::Library)
    }

    /// No values; the holds keep them as `kind`.
    pub const fn of_kind(kind: Kind) -> Self {
        Self {
            slots: Mutex::new(None),
            kind,
        }
    }

    /// The value under `key`, made by `build` if nobody holds one. Concurrent callers of
    /// one key wait for the first one's build; other keys build side by side. An error is
    /// not kept (the next caller builds again).
    pub fn get_or_try<E>(
        &self,
        key: &str,
        build: impl FnOnce() -> Result<T, E>,
    ) -> Result<Arc<T>, E> {
        let slot = {
            let mut slots = lock(&self.slots);
            let slots = slots.get_or_insert_with(HashMap::new);
            if slots.len() >= SWEEP_AT {
                // A slot in use by a build (locked) or held elsewhere stays.
                slots.retain(|_, s| {
                    Arc::strong_count(s) > 1 || s.try_lock().map_or(true, |w| w.strong_count() > 0)
                });
            }
            slots.entry(key.to_string()).or_default().clone()
        };
        let mut weak = lock(&slot);
        if let Some(v) = weak.upgrade() {
            keep(&v, self.kind);
            return Ok(v);
        }
        let v = Arc::new(build()?);
        *weak = Arc::downgrade(&v);
        keep(&v, self.kind);
        Ok(v)
    }

    /// The value under `key` if someone holds it (kept by the live holds as when built);
    /// nothing is built.
    pub fn get(&self, key: &str) -> Option<Arc<T>> {
        let slot = lock(&self.slots).as_ref()?.get(key)?.clone();
        let v = lock(&slot).upgrade()?;
        keep(&v, self.kind);
        Some(v)
    }

    /// The value of `vfs`'s data set, made by `build` if nobody holds one.
    pub fn get_or_build(&self, vfs: &Vfs, build: impl FnOnce() -> T) -> Arc<T> {
        let key = crate::textures::data_key(vfs);
        match self.get_or_try::<std::convert::Infallible>(&key, || Ok(build())) {
            Ok(v) => v,
        }
    }
}

/// The scene file `path` of `vfs`'s data set, read and parsed once for every user while
/// someone holds it or a [`Hold`] is alive: the large scenes of the asset caches
/// ([`crate::AssetCache::scene`]) and the library files that readers outside a cache
/// parse for a few values (the sensor libraries, the anti-submarine and hazard
/// libraries). Errors are not kept.
pub fn scene(vfs: &Vfs, path: &str) -> Result<Arc<Scene>, AssetError> {
    SCENES.get_or_try(&file_key(vfs, path), || {
        crate::model::parse_scene(vfs, path)
    })
}

/// A unit class's own file `path` (its model `.dat`, damage zones `.zon`, look `.val`,
/// simulation `.sim`) of `vfs`'s data set, read and parsed once for its readers in a
/// load (the guns, fire zones, keel, armour and collision hulls, wash strips, spray,
/// visual damage): as [`scene`], but a hold keeps it only until
/// [`Hold::let_units_go`], and it is [`light`]: what those readers look at (nodes,
/// names, controllers, the meshes' bounds), without the geometry and the embedded
/// textures, which only the model build needs (it parses the file itself).
pub fn unit_scene(vfs: &Vfs, path: &str) -> Result<Arc<Scene>, AssetError> {
    UNIT_SCENES.get_or_try(&file_key(vfs, path), || {
        crate::model::parse_scene(vfs, path).map(light)
    })
}

/// `scene` without what the units' readers ([`unit_scene`]) never look at: each mesh
/// keeps its id and, for its positions, the two corners of its box (the lowest and the
/// highest x, y and z: a reader of the extents sees the same values); faces, texture
/// coordinates, normals, vertex colours and embedded texture bytes go. Ids, names,
/// nodes, instances, controllers, materials and texture names stay, so every lookup
/// finds what it found in the full scene.
pub fn light(mut scene: Scene) -> Scene {
    for m in &mut scene.meshes {
        if let Some(&first) = m.positions.first() {
            let (lo, hi) = m.positions.iter().fold((first, first), |(lo, hi), p| {
                (
                    std::array::from_fn(|i| lo[i].min(p[i])),
                    std::array::from_fn(|i| hi[i].max(p[i])),
                )
            });
            m.positions = vec![lo, hi];
        }
        m.faces = Vec::new();
        m.uvs = Vec::new();
        m.uv_channels = Vec::new();
        m.normals = None;
    }
    for t in scene
        .materials
        .iter_mut()
        .filter_map(|m| m.texture.as_mut())
        .chain(scene.texture_maps.iter_mut().map(|t| &mut t.texture))
    {
        t.embedded = None;
    }
    for n in &mut scene.nodes {
        n.vertex_colors = Vec::new();
    }
    scene
}

/// The scene file `path` of `vfs`'s data set if someone holds it parsed whole
/// ([`scene`]; not the [`light`] unit files), without reading it: an
/// [`crate::AssetCache`] takes a file another reader holds instead of parsing it again.
pub fn live_scene(vfs: &Vfs, path: &str) -> Option<Arc<Scene>> {
    SCENES.get(&file_key(vfs, path))
}

/// The scenes of [`scene`].
static SCENES: Shared<Scene> = Shared::new();
/// The scenes of [`unit_scene`].
static UNIT_SCENES: Shared<Scene> = Shared::of_kind(Kind::Unit);

/// The key of file `path` of `vfs`'s data set in a [`Shared`] (its data set and its
/// normalised path), for values derived from one file.
pub fn file_key(vfs: &Vfs, path: &str) -> String {
    format!(
        "{}{}",
        crate::textures::data_key(vfs),
        opensh_vfs::normalise(path)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_scene_keeps_the_bounds_and_drops_the_geometry() {
        use opensh_formats::container::ObjectId;
        use opensh_formats::scene::{Material, Mesh, TextureRef};
        let mut scene = Scene::default();
        scene.meshes.push(Mesh {
            id: ObjectId(1),
            unknown8: 0,
            positions: vec![[1.0, -2.0, 3.0], [-4.0, 5.0, 0.5], [0.0, 0.0, 9.0]],
            faces: Vec::new(),
            uvs: vec![[0.0, 0.0]; 3],
            uv_channels: Vec::new(),
            normals: Some(vec![[0.0, 1.0, 0.0]; 3]),
        });
        scene.materials.push(Material {
            id: ObjectId(2),
            opacity: 100,
            diffuse: [0; 3],
            unknown12: 0,
            specular: [0; 3],
            specular_level: 0,
            glossiness: 0,
            unknown18: 0,
            texture_flags: 0,
            texture: Some(TextureRef {
                name: "hull.tga".into(),
                file_size: 64,
                hash: 0,
                embedded: Some(vec![0; 64]),
            }),
        });
        let light = light(scene);
        let m = &light.meshes[0];
        assert_eq!(m.positions, vec![[-4.0, -2.0, 0.5], [1.0, 5.0, 9.0]]);
        assert!(m.uvs.is_empty() && m.normals.is_none());
        let t = light.materials[0].texture.as_ref().unwrap();
        assert_eq!((t.name.as_str(), t.embedded.is_none()), ("hull.tga", true));
    }

    // One test: the holds are process-wide, so tests that take them must not overlap.
    #[test]
    fn shared_while_held_and_gone_after() {
        static S: Shared<u32> = Shared::new();
        static BUILDS: AtomicUsize = AtomicUsize::new(0);
        let build = |v: u32| {
            move || {
                BUILDS.fetch_add(1, Ordering::SeqCst);
                Ok::<u32, ()>(v)
            }
        };
        // Without a hold: shared while a user holds it, built again after.
        let a = S.get_or_try("a", build(1)).unwrap();
        let b = S.get_or_try("a", build(2)).unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        drop((a, b));
        assert_eq!(*S.get_or_try("a", build(3)).unwrap(), 3);
        // Errors are not kept.
        assert!(S.get_or_try("e", || Err::<u32, ()>(())).is_err());
        assert_eq!(*S.get_or_try("e", build(4)).unwrap(), 4);
        // With holds: kept although nobody holds it, until the last hold that kept it ends.
        let h1 = hold();
        let h2 = hold();
        let w = Arc::downgrade(&S.get_or_try("b", build(5)).unwrap());
        assert_eq!(*S.get_or_try("b", build(6)).unwrap(), 5);
        drop(h1);
        assert!(w.upgrade().is_some());
        drop(h2);
        assert!(w.upgrade().is_none(), "freed with the last hold");
        // A hold keeps what was made or found while it lived, not what an earlier one
        // made.
        let h1 = hold();
        let c = Arc::downgrade(&S.get_or_try("c", build(7)).unwrap());
        let d = Arc::downgrade(&S.get_or_try("d", build(8)).unwrap());
        let h2 = hold();
        assert_eq!(*S.get_or_try("d", build(9)).unwrap(), 8);
        assert_eq!(kept(), 2);
        drop(h1);
        assert!(c.upgrade().is_none(), "kept by the first hold only");
        assert!(d.upgrade().is_some(), "found under the second hold");
        drop(h2);
        assert!(d.upgrade().is_none());
        assert_eq!(kept(), 0);
        // 1, 3, 4, 5, 7 and 8 were built; 2, 6 and 9 found the value made before.
        assert_eq!(BUILDS.load(Ordering::SeqCst), 6);
        // A hold that lets the units' values go keeps the others.
        static UNITS: Shared<u32> = Shared::of_kind(Kind::Unit);
        let h = hold();
        let lib = Arc::downgrade(&S.get_or_try("l", build(10)).unwrap());
        let unit = Arc::downgrade(&UNITS.get_or_try("u", build(11)).unwrap());
        assert_eq!(kept(), 2);
        h.let_units_go();
        assert!(unit.upgrade().is_none(), "the unit's value went");
        assert!(lib.upgrade().is_some());
        assert!(
            UNITS.get_or_try("v", build(12)).is_ok() && kept() == 1,
            "no unit value kept after"
        );
        drop(h);
        assert!(lib.upgrade().is_none());
    }
}
