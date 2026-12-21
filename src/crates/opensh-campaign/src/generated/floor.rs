//! The sea floor under a generated battle and the shallow-water check of the search: no
//! ground above [`SHALLOW_TOP_M`] in a square of [`SHALLOW_HALF_SIDE_M`] × 2 centred on the
//! spot.

use std::sync::Mutex;

use opensh_core::coords::WorldPos;
use opensh_vfs::Vfs;
use opensh_world::tiles::{DbCells, height_at};
use opensh_world::{CellCache, TerrainDatabase};

/// Highest ground allowed in the square around the spot, metres (*reference*).
pub(super) const SHALLOW_TOP_M: f64 = -20.0;
/// Half the side of the square checked around the spot, metres (*reference*: a 20 km
/// square, centred on the spot).
pub(super) const SHALLOW_HALF_SIDE_M: f64 = 10_000.0;
/// Distance between the samples of the square, metres (*ours*: about the relief's own
/// sample distance, 21 × 21 samples).
const SHALLOW_STEP_M: f64 = 1_000.0;
/// Terrain cells kept decoded while a battle is searched (*ours*).
const CELLS: usize = 8;

/// The ground under the battle area.
pub(super) trait SeaFloor {
    /// Height of the ground in metres at a place in mission metres (east, north): negative
    /// under the sea; `None` where nothing is known (counted as deep water).
    fn height_m(&self, east: f64, north: f64) -> Option<f64>;
}

impl<F: Fn(f64, f64) -> Option<f64>> SeaFloor for F {
    fn height_m(&self, east: f64, north: f64) -> Option<f64> {
        self(east, north)
    }
}

/// The ground of the data set's terrain (`data/Terrain`), by the rule the drawn terrain and
/// the simulation's sea floor use (`opensh_world::tiles::height_at`): the relief, and under
/// the sea mask the sea floor with the fill where the data has no bathymetry.
pub(super) struct TerrainFloor {
    db: TerrainDatabase,
    cache: Mutex<CellCache>,
}

impl TerrainFloor {
    /// The terrain of `vfs`; `None` when the set has none (every place counts as deep).
    pub(super) fn load(vfs: &Vfs) -> Option<Self> {
        match TerrainDatabase::open(vfs) {
            Ok(db) => Some(TerrainFloor {
                db,
                cache: Mutex::new(CellCache::new(CELLS)),
            }),
            Err(e) => {
                tracing::debug!("generated battle without terrain: {e}");
                None
            }
        }
    }
}

impl SeaFloor for TerrainFloor {
    fn height_m(&self, east: f64, north: f64) -> Option<f64> {
        let w = WorldPos::from_mission(east, north, 0.0).wrapped();
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let mut cells = DbCells {
            db: &self.db,
            cache: &mut cache,
        };
        let h = f64::from(height_at(&mut cells, w.0.x, w.0.z));
        h.is_finite().then_some(h)
    }
}

/// Whether the water around `spot` is deep enough: no sample of the square of side
/// 2 × [`SHALLOW_HALF_SIDE_M`] centred on it higher than [`SHALLOW_TOP_M`]. Without a floor
/// every place passes.
pub(super) fn deep_around(floor: Option<&dyn SeaFloor>, spot: (f64, f64)) -> bool {
    let Some(floor) = floor else {
        return true;
    };
    let n = (SHALLOW_HALF_SIDE_M / SHALLOW_STEP_M).round() as i32;
    for i in -n..=n {
        for j in -n..=n {
            let (e, no) = (
                spot.0 + f64::from(i) * SHALLOW_STEP_M,
                spot.1 + f64::from(j) * SHALLOW_STEP_M,
            );
            if floor.height_m(e, no).is_some_and(|h| h > SHALLOW_TOP_M) {
                return false;
            }
        }
    }
    true
}
