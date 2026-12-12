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
    /// An aircraft attacking a boat ("Aircraft attacking!"): sent once per attack, when the
    /// boat's crew holds the aircraft (or the first store falls), not when the aircraft
    /// decides to attack.
    AircraftAttacking {
        /// The aircraft.
        aircraft: UnitId,
        /// The boat.
        target: UnitId,
    },
    /// An aircraft released a bomb or depth charge (it falls; `air::FallingStore`).
    StoreReleased {
        /// The aircraft.
        aircraft: UnitId,
        /// Where (mission frame).
        position: DVec3,
    },
    /// A falling bomb struck a hull and exploded (an `Explosion` at the same point follows).
    StoreHit {
        /// The aircraft that dropped it.
        aircraft: UnitId,
        /// The unit struck.
        target: UnitId,
        /// Where.
        position: DVec3,
    },
    /// Flak or a gun hit an aircraft.
    AircraftDamaged {
        /// The aircraft.
        unit: UnitId,
        /// Health left 0..1.
        health: f64,
    },
    /// An aircraft was shot down (it falls; `AircraftCrashed` when it reaches the sea).
    AircraftDestroyed {
        /// The aircraft.
        unit: UnitId,
        /// Who shot it down.
        by: Option<UnitId>,
    },
    /// A shot-down aircraft hit the sea.
    AircraftCrashed {
        /// The aircraft.
        unit: UnitId,
        /// Where.
        position: DVec3,
    },
    /// An aircraft left the scenario: landed at its base, or out of fuel (`ditched`).
    AircraftLanded {
        /// The aircraft.
        unit: UnitId,
        /// Out of fuel at sea.
        ditched: bool,
    },
    /// A gun fired one round (muzzle flash, sound).
    GunFired {
        /// The firing unit.
        unit: UnitId,
        /// Mount index (`guns::GunState::mounts`).
        mount: u8,
        /// Muzzle (mission frame).
        position: DVec3,
        /// The unit aimed at.
        target: Option<UnitId>,
        /// Time of flight (s).
        time: f64,
    },
    /// A round hit a unit (hull or aircraft).
    ShellHit {
        /// The firing unit.
        shooter: UnitId,
        /// The unit hit.
        target: UnitId,
        /// Where (mission frame).
        position: DVec3,
    },
    /// A round missed: a splash on the water (`air` false) or a burst in the air.
    ShellBurst {
        /// Where.
        position: DVec3,
        /// Air burst (time fuse) rather than a splash.
        air: bool,
    },
    /// A dive was ordered with gun crews on deck: the boat dives after `seconds`, when
    /// they are below.
    DeckClearing {
        /// The boat.
        unit: UnitId,
        /// Delay of the dive (s).
        seconds: f64,
    },
    /// A fire started on a unit (`fire`).
    FireStarted {
        /// The unit.
        unit: UnitId,
        /// Burn zone index on the unit (`FireSpot::zone`).
        zone: u16,
        /// Where (mission frame).
        position: DVec3,
        /// What burns.
        kind: crate::fire::FireKind,
    },
    /// A fire went out (burnt out, put out or under water).
    FireOut {
        /// The unit.
        unit: UnitId,
        /// Burn zone index.
        zone: u16,
    },
    /// An ammunition or fuel zone exploded (an `Explosion` of the same strength follows).
    CargoExploded {
        /// The unit.
        unit: UnitId,
        /// Where (mission frame).
        position: DVec3,
        /// Charge (the damage model's units).
        strength: f64,
    },
    /// The crew acknowledged an order and is carrying it out (`physics::orders`; the
    /// player's boat only): the game shows or plays the crew's reply.
    OrderAcknowledged {
        /// The unit.
        unit: UnitId,
        /// The order.
        command: crate::command::Command,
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
