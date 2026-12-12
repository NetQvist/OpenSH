//! Events: what happened in a tick, for UI messages, sound and effects (ADR 0016).

use glam::DVec3;

use crate::attention::AttentionReason;
use crate::state::UnitId;
use crate::time::Tick;

/// One event.
#[derive(Debug, Clone, PartialEq)]
pub struct SimEvent {
    /// When.
    pub tick: Tick,
    /// What.
    pub kind: SimEventKind,
}

/// Event kinds.
#[derive(Debug, Clone, PartialEq)]
pub enum SimEventKind {
    /// A torpedo left a tube.
    TorpedoFired {
        /// The firing boat.
        shooter: UnitId,
        /// The new torpedo unit.
        torpedo: UnitId,
        /// Tube index.
        tube: u8,
    },
    /// A torpedo hit a hull and detonated.
    TorpedoHit {
        /// The torpedo.
        torpedo: UnitId,
        /// The unit hit.
        target: UnitId,
        /// Where (mission frame).
        position: DVec3,
    },
    /// A torpedo hit but did not detonate.
    TorpedoDud {
        /// The torpedo.
        torpedo: UnitId,
        /// The unit hit.
        target: UnitId,
    },
    /// A torpedo reached the end of its run.
    TorpedoRanOut {
        /// The torpedo.
        torpedo: UnitId,
    },
    /// An explosion (for effects and sound).
    Explosion {
        /// Where (mission frame).
        position: DVec3,
        /// Charge equivalent (data units, e.g. the torpedo's impulse).
        strength: f64,
    },
    /// A unit was damaged.
    Damaged {
        /// The unit.
        unit: UnitId,
        /// Hull integrity left, 0..1.
        integrity: f64,
    },
    /// A unit sank (it stays as a wreck).
    Sunk {
        /// The unit.
        unit: UnitId,
    },
    /// An observer gained a contact.
    ContactGained {
        /// Who sees.
        observer: UnitId,
        /// Who is seen.
        target: UnitId,
    },
    /// An observer lost a contact.
    ContactLost {
        /// Who saw.
        observer: UnitId,
        /// Who was seen.
        target: UnitId,
    },
    /// The player's hydrophone reports a sound contact (new, or its description changed):
    /// "Sound contact, sir! <class> <speed> <closing>! Bearing NNN! <range> range!".
    SoundContact {
        /// The listener (the player's boat).
        observer: UnitId,
        /// What is reported.
        contact: crate::sensors::acoustic::SoundContactView,
    },
    /// An enemy active sonar is pinging the player's boat ("Enemy is pinging us").
    Pinged {
        /// The pinging unit.
        by: UnitId,
        /// The boat that hears it.
        target: UnitId,
    },
    /// An echo from a manual sonar ping (`Command::SonarPing`).
    SonarEcho {
        /// The pinging unit.
        observer: UnitId,
        /// The unit that returned the echo.
        target: UnitId,
        /// True bearing (compass radians).
        bearing: f64,
        /// Measured range (m; less accurate on the first pings).
        range: f64,
    },
    /// An escort started a depth-charge pattern ("Depth charges in the water").
    DepthChargesInWater {
        /// The attacking escort.
        escort: UnitId,
        /// Charges in the pattern.
        count: u32,
    },
    /// A depth charge was launched (rack or thrower).
    DepthChargeLaunched {
        /// The escort.
        escort: UnitId,
        /// Where it entered the water (mission frame).
        position: DVec3,
        /// Its detonation depth (m).
        depth: f64,
    },
    /// A depth charge exploded (always together with an `Explosion` at the same point).
    DepthChargeDetonated {
        /// Where (mission frame).
        position: DVec3,
        /// Charge (`explosion_impulse`).
        strength: f64,
        /// Radius of effect (`explosion_range`, m).
        range: f64,
    },
    /// A compartment of a boat leaks after a shock.
    Leak {
        /// The boat.
        unit: UnitId,
        /// Compartment index (`damage::BOAT_COMPARTMENTS`, stern first).
        compartment: u8,
    },
    /// The crew stopped a compartment's leak (no more water coming in there).
    LeakStopped {
        /// The boat.
        unit: UnitId,
        /// Compartment index.
        compartment: u8,
    },
    /// A tube finished reloading and is ready to fire ("Tube N loaded").
    TubeReloaded {
        /// The boat.
        unit: UnitId,
        /// Tube index.
        tube: u8,
    },
    /// Two hulls collided (`collision`); `speed` is the closing speed along the contact
    /// normal (m/s).
    Collision {
        /// First unit.
        a: UnitId,
        /// Second unit.
        b: UnitId,
        /// Closing speed (m/s).
        speed: f64,
    },
    /// A compartment of a boat was destroyed and floods.
    CompartmentDestroyed {
        /// The boat.
        unit: UnitId,
        /// Compartment index.
        compartment: u8,
    },
    /// A boat system was damaged.
    SystemDamaged {
        /// The boat.
        unit: UnitId,
        /// Which system.
        system: crate::damage::BoatSystem,
        /// Health left 0..1.
        health: f64,
    },
    /// A boat is below its crush depth (repeated every 10 s while it stays there).
    CrushDepth {
        /// The boat.
        unit: UnitId,
        /// Keel depth (m).
        depth: f64,
        /// Current crush depth (m).
        crush: f64,
    },
    /// Something the player should see: the game lowers time compression to at most
    /// `max_compression` (ADR 0010; `crate::attention`).
    Attention {
        /// Why.
        reason: AttentionReason,
        /// Highest time compression the situation allows (1 = real time).
        max_compression: u32,
    },
}
