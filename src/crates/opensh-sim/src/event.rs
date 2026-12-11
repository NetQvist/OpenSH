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
    /// Something the player should see: the game lowers time compression to at most
    /// `max_compression` (ADR 0010; `crate::attention`).
    Attention {
        /// Why.
        reason: AttentionReason,
        /// Highest time compression the situation allows (1 = real time).
        max_compression: u32,
    },
}
