//! Events: what happened in a tick, for UI messages, sound and effects.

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
        /// The ship the shooter's TDC was locked on at the launch, if any.
        aimed: Option<UnitId>,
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
    /// A magnetic pistol fired early, away from any hull (an `Explosion` at the same point
    /// follows; it can still damage a ship close by).
    TorpedoPremature {
        /// The torpedo.
        torpedo: UnitId,
        /// Where (mission frame).
        position: DVec3,
    },
    /// A magnetic pistol fired under a keel: sent with the `TorpedoHit` of the same
    /// torpedo (whose `Explosion` carries the stronger under-keel charge).
    TorpedoUnderKeel {
        /// The torpedo.
        torpedo: UnitId,
        /// The unit above it.
        target: UnitId,
    },
    /// A torpedo's gyro failed and it runs in circles. Never sent now: torpedoes have no
    /// circular runs (twoteam/behaviour_spec_two_team.md 2.20 (A?)); kept for the report's
    /// line and older saves.
    TorpedoCircling {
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
    /// An explosive object of the scene went off (`hazards::explosives`; sent with its
    /// `Explosion` at the same point, which carries the concussion and the crew's cues): the
    /// presentation plays its effect.
    ExplosiveDetonated {
        /// The object's key.
        key: u64,
        /// Where (mission frame).
        position: DVec3,
        /// It went off at or below the sea's surface.
        in_water: bool,
        /// The particle library's effect to play (object id: `Water_Effect` in the water,
        /// else `Explosion_Effect`; `None`: the record has none).
        effect: Option<u64>,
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
    /// A radar gained a contact (any boat with a radar; the game reports the player's:
    /// string 814 with bearing and range word).
    RadarContact {
        /// The boat whose radar sees it.
        observer: UnitId,
        /// The contact.
        contact: crate::sensors::radar::RadarContactView,
    },
    /// A radar warning receiver hears radar: first heard, or growing stronger ("Detecting
    /// radar signals!").
    RadarSignal {
        /// The boat whose receiver hears it.
        observer: UnitId,
        /// What is heard (no bearing).
        signal: crate::sensors::warning::RadarSignalView,
    },
    /// The enemy noticed a boat's radar (`sensors::intercept`): the first listener that has
    /// heard it long enough while no other listener held it. *Our choice:* the player is
    /// told (the radio man's detected line, string 601).
    RadarIntercepted {
        /// The emitting boat.
        boat: UnitId,
        /// The listener (warship or aircraft).
        by: UnitId,
    },
    /// A decoy left the launcher ("Deploying decoys!").
    DecoyLaunched {
        /// The boat.
        unit: UnitId,
        /// The decoy's serial number.
        decoy: u32,
        /// Decoys left.
        left: u32,
    },
    /// The diesel or the electric room is below its row's `Interval1` while its drive is in
    /// use: "Not enough crew in %s compartment, sir!" (716), once until the level has
    /// recovered (`crew::update`; twoteam/crew_spec_two_team.md 3.6 (A)).
    CrewShort {
        /// The boat.
        unit: UnitId,
        /// The room.
        compartment: crate::crew::Compartment,
    },
    /// The breathing air is spent and every man aboard is lost at once ("Can't breathe!",
    /// `Menu/en_menu.txt` 1950, into the message log; `supplies`, twoteam/crew_spec_two_team.md
    /// 7.8 (A)). It comes again every 10 minutes while the boat stays submerged (the men
    /// already lost: `men` 0); nothing ends the patrol for it (7.8 (A), round 9).
    AirSpent {
        /// The boat.
        unit: UnitId,
        /// The men lost (0 when the air was already spent).
        men: u32,
    },
    /// An order the crew cannot carry out was dropped (an officer off his post, a gun not
    /// crewed; `crew::posts`).
    OrderRefused {
        /// The boat.
        unit: UnitId,
        /// Why.
        reason: crate::crew::CrewRefusal,
    },
    /// A deck fitting was raised or taken in by order (`fittings`).
    FittingSet {
        /// The boat.
        unit: UnitId,
        /// Which.
        fitting: crate::fittings::Fitting,
        /// Raised, opened, mustered.
        up: bool,
    },
    /// A deck fitting cannot be raised: the boat is not surfaced (`fittings`).
    FittingRefused {
        /// The boat.
        unit: UnitId,
        /// Which.
        fitting: crate::fittings::Fitting,
    },
    /// A decoy launch was refused (no decoys aboard, string 4414).
    DecoyRefused {
        /// The boat.
        unit: UnitId,
        /// Why.
        reason: crate::sensors::decoy::DecoyRefusal,
    },
    /// A decoy stopped working.
    DecoyExpired {
        /// The boat that launched it.
        unit: UnitId,
        /// The decoy's serial number.
        decoy: u32,
    },
    /// The player's hydrophone reports a sound contact (new, or its description changed):
    /// The sound contact line (string 815: class, speed, aspect, bearing, range word).
    SoundContact {
        /// The listener (the player's boat).
        observer: UnitId,
        /// What is reported.
        contact: crate::sensors::acoustic::SoundContactView,
    },
    /// One ping of an enemy active sonar heard by the player's boat (every ping: the
    /// sound; [`SimEventKind::Pinged`] is the report; `sensors::acoustic::ping_sounds`).
    PingHeard {
        /// The pinging unit.
        by: UnitId,
        /// The boat that hears it.
        target: UnitId,
        /// Its loudness, 0–100 (`sensors::acoustic::ping_loudness`).
        loudness: f64,
    },
    /// An enemy active sonar is pinging the player's boat ("Enemy is pinging us"): the
    /// report, at most every `sensors::acoustic::PING_REPORT_INTERVAL`, with a heard ping.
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
    /// An escort started a depth-charge run over the boat ("Depth charges in the water").
    DepthChargesInWater {
        /// The attacking escort.
        escort: UnitId,
        /// Charges a run straight across would roll (racks and throwers).
        count: u32,
    },
    /// The escorts' fire calls kept finding no charge: their sensors are blinded for a while
    /// (`sensors::impairment`). Only with a data set whose message id is not 0; the game
    /// logs that line and `attention` drops time compression to ×1.
    EscortsOutOfCharges {
        /// The menu text's id of the line announcing it (the global tuning file).
        message: u32,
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
    /// An escort fired a forward-thrown salvo of contact-fused bombs (`asw`, hedgehog):
    /// they enter the water `count` at a time round `position` a few seconds later.
    HedgehogFired {
        /// The escort.
        escort: UnitId,
        /// Centre of the ring where the bombs land (mission frame, sea level).
        position: DVec3,
        /// Bombs in the salvo.
        count: u32,
    },
    /// An escort fired a star shell: the sea round `position` is lit for a while
    /// (`asw::AswState::illumination`).
    StarShell {
        /// The escort.
        escort: UnitId,
        /// Where it burns (mission frame, sea level below the flare).
        position: DVec3,
    },
    /// An escort asked another to join its hunt (`asw`, coordinated attack).
    EscortCalled {
        /// The escort that joins.
        escort: UnitId,
        /// The escort that holds the contact.
        by: UnitId,
    },
    /// An escort gave up its hunt and returns to its station or route.
    EscortGaveUp {
        /// The escort.
        escort: UnitId,
    },
    /// A convoy turned together away from a threat (`convoy`).
    ConvoyEmergencyTurn {
        /// The convoy.
        convoy: crate::convoy::ConvoyId,
        /// The turn (radians, + = starboard).
        offset: f64,
    },
    /// A convoy was ordered to scatter: every merchant runs on its own course.
    ConvoyScattered {
        /// The convoy.
        convoy: crate::convoy::ConvoyId,
    },
    /// A merchant fell out of its convoy and goes on alone.
    ConvoyStraggler {
        /// The convoy.
        convoy: crate::convoy::ConvoyId,
        /// The ship.
        unit: UnitId,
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
    /// A weapons-page move was refused (the page shows its refusal line, string
    /// 721).
    TorpedoMoveRefused {
        /// The boat.
        unit: UnitId,
        /// Why.
        reason: crate::weapons::TransferRefusal,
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
    /// A boat location's structure took its first damage since it was last whole (the
    /// game's "%s damaged, sir!" with the location's name; observed under shell fire,
    /// also "Watch Tower" and "Forward Deck").
    CompartmentDamaged {
        /// The boat.
        unit: UnitId,
        /// Location index (`damage::equipment::location_index`): 0..7 the compartments
        /// (`damage::BOAT_COMPARTMENTS`, stern first), 8 the tower, 9 the deck casing, 10
        /// the flak (`damage::OUTER_ZONES`).
        compartment: u8,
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
    /// A diesel failed from running hard (`damage::overload`, only with the rule on; whether
    /// or not the failure destroyed it): the time compression drops to 1
    /// (twoteam/behaviour_spec_two_team.md 1.14 (A)).
    DieselOverloadFailure {
        /// The boat.
        unit: UnitId,
    },
    /// Flank was ordered with the diesels running and the overload rule on: the chief
    /// engineer's warning (twoteam/behaviour_spec_two_team.md 1.14 (A)); follows the order's
    /// [`SimEventKind::OrderAcknowledged`].
    DieselOverloadWarning {
        /// The boat.
        unit: UnitId,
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
        /// The firing mount (its index among the shooter's gun mounts).
        mount: u8,
        /// The unit hit.
        target: UnitId,
        /// Where (mission frame).
        position: DVec3,
    },
    /// A land site (`land`) fired a round at a boat.
    LandGunFired {
        /// Index of the site in `LandState::sites`.
        site: u32,
        /// The site's gun (index in `LandSite::guns`).
        gun: u8,
        /// Where the guns are (mission frame).
        position: DVec3,
        /// The boat fired at.
        target: UnitId,
    },
    /// A land site's round struck a boat (the hull damage follows).
    LandShellHit {
        /// Index of the site.
        site: u32,
        /// The boat hit.
        target: UnitId,
        /// Where.
        position: DVec3,
    },
    /// A round from a unit's guns struck a land site (`land`, "Shooting at sites").
    LandSiteHit {
        /// Index of the site in `LandState::sites`.
        site: u32,
        /// The firing unit.
        shooter: UnitId,
        /// Where it struck (mission frame, on the ground).
        position: DVec3,
    },
    /// A land site lost its last hit point (`land`): its guns and light are out.
    LandSiteDestroyed {
        /// Index of the site.
        site: u32,
        /// Where it stood (mission frame).
        position: DVec3,
    },
    /// A round missed: a splash on the water (`air` false) or a burst in the air.
    ShellBurst {
        /// Where.
        position: DVec3,
        /// Air burst (time fuse) rather than a splash.
        air: bool,
    },
    /// A dive was refused: torpedoes are coming in from the deck containers
    /// (`Tuning::dive_waits_for_transfer`, the packs), or the crew is securing the deck
    /// after an alarm broke the work off (`Tuning::external_reload`); the order is dropped.
    DiveRefused {
        /// The boat.
        unit: UnitId,
        /// Seconds until the transfer is done or the deck secured.
        seconds: f64,
        /// The refused order was a crash dive.
        crash: bool,
    },
    /// An aircraft dropped a homing torpedo on a boat (`air::homing`; a data set's
    /// `Tuning::air_homing`).
    HomingTorpedoDropped {
        /// The aircraft.
        aircraft: UnitId,
        /// The boat.
        target: UnitId,
    },
    /// An aircraft dropped a straight-running torpedo (`air::torpedo`).
    AirTorpedoDropped {
        /// The aircraft.
        aircraft: UnitId,
        /// The unit it was aimed at.
        target: Option<UnitId>,
    },
    /// An aircraft's straight-running torpedo hit a ship or a surfaced boat
    /// (`air::torpedo`); its `Explosion` follows in the same tick.
    AirTorpedoHit {
        /// The aircraft that dropped it.
        aircraft: UnitId,
        /// The unit hit.
        target: UnitId,
        /// Where (mission frame).
        position: glam::DVec3,
    },
    /// An aircraft's homing torpedo hit a boat (`air::homing`); `Damaged` follows.
    HomingTorpedoHit {
        /// The boat.
        target: UnitId,
        /// Where (mission frame).
        position: glam::DVec3,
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
    /// A damage zone's named effect started (`Zones.cfg` `Effect<n>=#<name>, <percent>`:
    /// the zone's damage passed the percent), once per zone and effect. Fire links
    /// (`#Fire_*`) are `FireStarted`; the presentation resolves the name in the particle
    /// library (a name it does not know is logged once and skipped).
    ZoneEffect {
        /// The unit.
        unit: UnitId,
        /// Burn zone index on the unit.
        zone: u16,
        /// Where (mission frame).
        position: DVec3,
        /// The effect name as written in the zone (`#Small_splinter_explosion`).
        name: String,
    },
    /// A boat room's named effect stopped: repairs brought the room's damage below its
    /// lowest effect line; the effect is released and dies away
    /// (twoteam/damage_control_spec_two_team.md 2.2 (A)).
    ZoneEffectStopped {
        /// The unit.
        unit: UnitId,
        /// Burn zone index on the unit.
        zone: u16,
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
    /// The cargo explosion's own effect (raised with `CargoExploded` when the data names
    /// one: `Zones.cfg` `[Global Params]` `AmmoExplosion` / `FuelExplosion`; GWX has no
    /// fuel line, so none for a fuel blast there). The presentation resolves `effect` in
    /// the particle library and plays it at `position`, scaled to `size`.
    CargoExplosionEffect {
        /// The unit.
        unit: UnitId,
        /// Where (mission frame): the zone's centre.
        position: DVec3,
        /// The effect name as written in the data (`#Splinter_explosion`, `#oil_explosion`).
        effect: String,
        /// Size of the zone's box (m, cube root of its volume).
        size: f64,
        /// Reach of the blast (m): `CargoExplosionRange` × the cargo's force factor.
        reach: f64,
    },
    /// The crew acknowledged an order and is carrying it out (`physics::orders`; the
    /// player's boat only): the game shows or plays the crew's reply.
    OrderAcknowledged {
        /// The unit.
        unit: UnitId,
        /// The order.
        command: crate::command::Command,
    },
    /// A periscope order of the player's boat was cancelled by a rule (`sensors::periscope`):
    /// a raise refused (the mast was down) or a raised periscope lowered. Once per
    /// cancelled order; the game tells the player why.
    PeriscopeStopped {
        /// The unit.
        unit: UnitId,
        /// Which periscope.
        scope: crate::sensors::periscope::Scope,
        /// Why.
        reason: crate::sensors::periscope::StopReason,
        /// The mast was fully down: the raise was refused rather than the scope lowered.
        refused: bool,
    },
    /// Something the player should see: the game lowers time compression to at most
    /// `max_compression` (`crate::attention`).
    Attention {
        /// The player boat it concerns (every player boat raises its own; the
        /// game applies the limits of the boats it runs).
        boat: UnitId,
        /// Why.
        reason: AttentionReason,
        /// Highest time compression the situation allows (1 = real time).
        max_compression: u32,
    },
    /// A piece of a boat's equipment got worse (`damage::repair::SystemStatus`; the
    /// game's "%s damaged, sir!" / "%s destroyed, sir!", the name is menu string
    /// `451 + slot`).
    EquipmentDamaged {
        /// The boat.
        unit: UnitId,
        /// Equipment slot (`damage::EquipmentDef::slot`).
        slot: u16,
        /// New status.
        status: crate::damage::SystemStatus,
        /// Health left 0..1.
        health: f64,
    },
    /// A piece of equipment is whole again ("%s repaired, sir!").
    EquipmentRepaired {
        /// The boat.
        unit: UnitId,
        /// Equipment slot.
        slot: u16,
    },
    /// A boat location's structure is fully repaired.
    CompartmentRepaired {
        /// The boat.
        unit: UnitId,
        /// Location index, as `CompartmentDamaged`'s (8..10 the tower, deck casing, flak).
        compartment: u8,
    },
    /// A compartment's flooding rose to a new level ("We have flooding / heavy flooding /
    /// critical flooding, sir!" for light / serious / critical).
    FloodingChanged {
        /// The boat.
        unit: UnitId,
        /// Compartment index (stern first).
        compartment: u8,
        /// New level.
        level: crate::damage::FloodLevel,
    },
    /// Water the crew cannot stop (breaches, destroyed compartments) comes in faster than
    /// the pumps remove it (string 4518); once until it is under
    /// control again.
    FloodingUncontrolled {
        /// The boat.
        unit: UnitId,
    },
    /// The damage-control team went to work somewhere else (`None`: nothing to repair).
    RepairTeamMoved {
        /// The boat.
        unit: UnitId,
        /// Where it works now.
        location: Option<crate::crew::Compartment>,
    },
    /// A ship or boat touched the sea floor (`seabed`): once per contact (a new one after
    /// it has been clear of the floor). A boat settling gently does no damage ("bottoming");
    /// a ship's keel on the floor runs her aground.
    SeabedContact {
        /// The unit.
        unit: UnitId,
        /// Impact speed (m/s): the vertical and horizontal closing speed into the floor.
        speed: f64,
        /// The contact did damage (a `Damaged` event of the same tick follows).
        damaged: bool,
    },
    /// A boat touched a moored or ground mine (`hazards`): an `Explosion` at the same
    /// point in the same tick does the damage.
    MineDetonated {
        /// The boat that touched it.
        unit: UnitId,
        /// Where (mission frame).
        position: DVec3,
    },
    /// A submerged boat ran into an anti-submarine net (`hazards`): it is stopped and,
    /// past a touch, damaged. Once per contact.
    NetContact {
        /// The boat.
        unit: UnitId,
        /// Where its hull met the net (mission frame).
        position: DVec3,
        /// Closing speed into the net (m/s).
        speed: f64,
    },
    /// A sunk ship's crew took to the boats (`hazards::survivors`): lifeboats near the
    /// wreck (the men in the water come with the debris, drawn by the game).
    SurvivorsLaunched {
        /// The ship.
        ship: UnitId,
        /// Where (mission frame, sea level).
        position: DVec3,
        /// Lifeboats put out.
        lifeboats: u32,
        /// The player's boat held a visual contact on the ship.
        seen: bool,
    },
    /// A ship took lifeboats of a sunk ship aboard (`hazards::survivors`, *ours*).
    SurvivorsRescued {
        /// The ship that took them aboard.
        rescuer: UnitId,
        /// The sunk ship they came from.
        ship: UnitId,
        /// Where (the rescuer's position, sea level).
        position: DVec3,
        /// Lifeboats taken aboard.
        lifeboats: u32,
    },
    /// A mission message reached the player (`mission::script`: a message event).
    MissionMessage {
        /// The text (`|` = line break).
        text: String,
        /// Marked critical in the mission.
        critical: bool,
    },
    /// A mission objective changed: completed, failed or shown.
    ObjectiveChanged {
        /// Index into `MissionScript::objectives`.
        objective: u16,
        /// Its text (`ObjName`; the game's message log names it).
        name: String,
        /// Its state now.
        status: crate::mission::script::ObjectiveStatus,
        /// Shown to the player.
        shown: bool,
    },
    /// The mission's status changed (accomplished, failed, boat lost).
    MissionStatusChanged {
        /// The new status.
        status: crate::mission::script::MissionStatus,
    },
    /// Units held back by the mission (start delay, spawn event) entered it.
    MissionUnitsEntered {
        /// The units, in id order.
        units: Vec<UnitId>,
    },
    /// Units left the mission at the end of their route (`DeleteOnLastWaypoint`): removed,
    /// not sunk.
    MissionUnitsLeft {
        /// The units, in id order.
        units: Vec<UnitId>,
    },
    /// The weather turned noticeably at a weather change (`weather`): the navigator's
    /// The weather getting better or worse (strings 4714, 4715).
    WeatherChanged {
        /// It turned worse (else better).
        worse: bool,
        /// The levels it is turning to.
        levels: crate::mission::Weather,
    },
    /// Fog set in or lifted at a weather change (`weather`; a set whose fog cut does not
    /// follow the watch's fog warning slows time compression for it, `attention`).
    FogChanged {
        /// Fog now (else it lifted).
        fog: bool,
    },
    /// The weather level (the mission's `Fog`, 0..3) changed at a weather change
    /// (`weather`; forced changes too, none while the weather is held).
    WeatherLevelChanged {
        /// The level before.
        from: i64,
        /// The level now.
        to: i64,
    },
    /// The watch reports the heaviest fog setting in or lifting (`attention`): the weather
    /// level moved into or out of [`crate::attention::HEAVIEST_FOG_LEVEL`] while the player's
    /// boat is shallower than her type's depth + [`crate::attention::FOG_WARNING_MARGIN`]
    /// (the packs' type depths, `Tuning::pack_type_depth`; none in stock).
    FogWarning {
        /// The player's boat.
        unit: UnitId,
        /// The heaviest fog sets in (else it lifts).
        setting_in: bool,
    },
    /// A boat's renewable air is spent and the oxygen bottles are opened (the packs' air
    /// model, `supplies`); once per opening (again after the air was renewed surfaced).
    BottlesOpened {
        /// The boat.
        unit: UnitId,
    },
}
