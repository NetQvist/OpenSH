//! The sea floor for the simulation (`documentation/game/sea-floor-and-hazards.md`, "Sea floor"): the world
//! relief under the units, as the drawn terrain shapes it (`opensh_world::tiles::height_at`
//! through `opensh_app::harbour::TerrainGround`, so the floor the boat touches is the floor
//! the player sees), handed to the simulation as its `SeabedSource`; and the officers' line
//! for a contact.
//!
//! The source decodes terrain cells on demand on the simulation thread (a 16-cell cache;
//! a cell takes 0.1-0.5 ms once). The simulation samples it only when a unit has moved a
//! step that grows with the water under its keel (`opensh_sim::seabed`), so the cost is a
//! few queries per unit and second.

use std::sync::{Arc, Mutex};

use glam::DVec3;
use opensh_app::harbour::{Ground, TerrainGround};
use opensh_core::coords::WorldPos;
use opensh_sim::seabed::SeabedSource;
use opensh_sim::{SimEvent, SimEventKind, SimState, Snapshot};
use opensh_world::TerrainDatabase;

use crate::land::LandData;
use crate::messages::Messages;

/// "We're in shallow waters, sir!" (the navigator's line and voice clip; English string
/// table). The data has no line for touching the bottom; this is the nearest.
pub const SHALLOW_WATERS: u32 = 4409;

/// The floor from the world relief, in the mission frame of `origin`.
pub struct WorldSeabed {
    ground: Mutex<TerrainGround>,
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
    /// The floor of `db` around a mission whose frame starts at `origin`.
    pub fn new(db: Arc<TerrainDatabase>, origin: WorldPos) -> Self {
        Self {
            ground: Mutex::new(TerrainGround::new(db)),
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
}

/// Gives the simulation the world's sea floor (nothing without land data: deep ocean).
pub fn install(state: &mut SimState, land: Option<&Arc<LandData>>) {
    let Some(data) = land else {
        return;
    };
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    state.set_seabed(Some(Arc::new(WorldSeabed::new(data.db.clone(), origin))));
}

/// The log line for the player's boat touching the sea floor (`SeabedContact`): the
/// navigator's "We're in shallow waters, sir!" (`speech::Report::ShallowWaters`, which the
/// event log reports with its voice line); the damage itself is reported by the `Damaged`
/// event that follows a hard contact.
pub fn log_line(event: &SimEvent, snapshot: &Snapshot, messages: &Messages) -> Option<String> {
    let SimEventKind::SeabedContact { unit, .. } = event.kind else {
        return None;
    };
    snapshot.player.as_ref().filter(|p| p.id == unit)?;
    Some(crate::speech::Report::ShallowWaters.text(messages))
}
