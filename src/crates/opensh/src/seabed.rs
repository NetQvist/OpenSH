//! The sea floor for the simulation (`documentation/game/sea-floor-and-hazards.md`, "Sea floor"): the world
//! relief under the units, as the drawn terrain shapes it (`opensh_world::tiles::height_at`
//! through `opensh_app::harbour::TerrainGround`, so the floor the boat touches is the floor
//! the player sees), handed to the simulation as its `SeabedSource`. A contact's crew lines
//! come from the damage it does (`opensh_gamesound::events`); the original says nothing for
//! a touch itself.
//!
//! The source decodes terrain cells on demand on the simulation thread (a 16-cell cache;
//! a cell takes 0.1-0.5 ms once). The simulation samples it only when a unit has moved a
//! step that grows with the water under its keel (`opensh_sim::seabed`), so the cost is a
//! few queries per unit and second.

use std::sync::{Arc, Mutex};

use glam::DVec3;
use opensh_app::harbour::{Ground, TerrainGround};
use opensh_core::coords::WorldPos;
use opensh_sim::SimState;
use opensh_sim::seabed::SeabedSource;
use opensh_world::TerrainDatabase;
use opensh_world::locations::{Locations, PortCells};

use crate::land::LandData;

/// The floor from the world relief, in the mission frame of `origin`.
pub struct WorldSeabed {
    ground: Mutex<TerrainGround>,
    ports: PortCells,
    origin: WorldPos,
}

impl std::fmt::Debug for WorldSeabed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorldSeabed")
            .field("origin", &self.origin)
            .finish_non_exhaustive()
    }
}

impl WorldSeabed {
    /// The floor of `db` around a mission whose frame starts at `origin`, with the data's
    /// ports and settlements.
    pub fn new(db: Arc<TerrainDatabase>, locations: &Locations, origin: WorldPos) -> Self {
        Self {
            ground: Mutex::new(TerrainGround::new(db)),
            ports: PortCells::new(locations),
            origin,
        }
    }
}

impl SeabedSource for WorldSeabed {
    fn depth_at(&self, x: f64, z: f64) -> Option<f64> {
        // A mission-frame point p is at world origin + p (`land` module docs).
        let w = self.origin.offset(DVec3::new(x, 0.0, z));
        let mut ground = self.ground.lock().unwrap_or_else(|e| e.into_inner());
        let height = ground.height(w.0.x, w.0.z);
        height.is_finite().then_some(-height)
    }

    fn port_near(&self, x: f64, z: f64) -> bool {
        self.ports.near(self.origin.offset(DVec3::new(x, 0.0, z)))
    }
}

/// Gives the simulation the world's sea floor and the harbours' quays and piers
/// (`crate::quays`; nothing without land data: deep ocean).
pub fn install(state: &mut SimState, land: Option<&Arc<LandData>>) {
    let Some(data) = land else {
        return;
    };
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    let floor = WorldSeabed::new(data.db.clone(), &data.locations, origin);
    state.set_seabed(Some(Arc::new(floor)));
    crate::quays::install(state, data);
}
