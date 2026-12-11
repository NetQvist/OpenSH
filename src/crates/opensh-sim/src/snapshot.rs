//! Immutable views of the state for render, UI and audio (ADR 0010, 0016).

use glam::DVec3;

use crate::command::EngineOrder;
use crate::state::{Side, SimState, UnitId, UnitKind};
use crate::time::Tick;
use crate::{sensors, weapons};

/// The state at one tick, as the outside world may see it.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// When.
    pub tick: Tick,
    /// Every unit, in id order (dead ones included, flagged).
    pub units: Vec<UnitView>,
    /// The player's boat, if any.
    pub player: Option<PlayerView>,
    /// The player's contacts.
    pub contacts: Vec<sensors::ContactView>,
}

/// One unit's pose and status.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitView {
    /// Id.
    pub id: UnitId,
    /// Kind.
    pub kind: UnitKind,
    /// Side.
    pub side: Side,
    /// Display name.
    pub name: String,
    /// Class name.
    pub class: String,
    /// Model path for rendering.
    pub model: String,
    /// Position (mission frame, metres).
    pub position: DVec3,
    /// Compass heading (radians).
    pub heading: f64,
    /// Pitch (radians, bow up positive).
    pub pitch: f64,
    /// Roll (radians, starboard down positive).
    pub roll: f64,
    /// Speed through the water (m/s).
    pub speed: f64,
    /// Alive (not sunk, not detonated).
    pub alive: bool,
    /// Hull integrity 0..1.
    pub integrity: f64,
}

/// What the player's instruments show.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerView {
    /// The boat.
    pub id: UnitId,
    /// Current telegraph order.
    pub telegraph: EngineOrder,
    /// Ordered course, if steering to one (radians).
    pub ordered_course: Option<f64>,
    /// Ordered depth (metres).
    pub ordered_depth: f64,
    /// Rudder angle (radians).
    pub rudder: f64,
    /// Torpedo tubes.
    pub tubes: Vec<weapons::TubeView>,
}

impl Snapshot {
    /// Builds a snapshot of `state`.
    pub fn capture(state: &SimState) -> Self {
        let units = state
            .ids()
            .map(|id| {
                let info = &state.units[id.index()];
                let body = &state.bodies[id.index()];
                let class = state.class_of(id);
                UnitView {
                    id,
                    kind: info.kind,
                    side: info.side,
                    name: info.name.clone(),
                    class: class.name.clone(),
                    model: class.model.clone(),
                    position: body.position,
                    heading: body.heading,
                    pitch: body.pitch,
                    roll: body.roll,
                    speed: body.speed,
                    alive: info.alive,
                    integrity: state.damage.integrity(id),
                }
            })
            .collect();
        let player = state.player().map(|id| {
            let helm = state.physics.helm(id);
            PlayerView {
                id,
                telegraph: helm.telegraph,
                ordered_course: helm.ordered_course,
                ordered_depth: helm.ordered_depth,
                rudder: helm.rudder,
                tubes: state.weapons.tubes(id),
            }
        });
        let contacts = match state.player() {
            Some(p) => state.sensors.contacts_of(p),
            None => Vec::new(),
        };
        Self {
            tick: state.tick,
            units,
            player,
            contacts,
        }
    }
}
