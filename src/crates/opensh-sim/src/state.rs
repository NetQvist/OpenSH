//! The simulation state: unit registry, kinematic bodies and one table per
//! system, all dense and indexed by [`UnitId`].
//!
//! Frame: `f64` metres in the mission-local tangent frame with the engine axes:
//! +X east, +Y up (0 = sea level, negative = below), −Z north. Headings are compass
//! radians: 0 = north, π/2 = east.

use glam::DVec3;

use crate::time::Tick;
use crate::{ai, air, asw, crew, damage, fire, guns, physics, realism, sea, sensors, tdc, weapons};

/// A unit's index in every table (spawn order).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct UnitId(pub u32);

impl UnitId {
    /// The table index.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Index into [`SimState::classes`].
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct ClassId(pub u32);

/// What a unit is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum UnitKind {
    /// A submarine (the player's boat or an AI one).
    Submarine,
    /// A surface ship (merchant or warship).
    Ship,
    /// A running torpedo.
    Torpedo,
    /// An aircraft (`air`); `Body::position.y` is its altitude above the sea.
    Aircraft,
}

/// Which side a unit fights for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Side {
    /// The player's side.
    Axis,
    /// The player's enemies.
    Allies,
    /// Neutral shipping.
    Neutral,
}

/// Static parameters of a unit type, shared by all units of that class.
#[derive(Debug, Clone)]
pub struct UnitClass {
    /// Class name as in the data (e.g. the unit folder name).
    pub name: String,
    /// Virtual path of the unit's model (`.dat`) for rendering.
    pub model: String,
    /// Kind-specific parameters.
    pub params: ClassParams,
}

/// Kind-specific class parameters; each owned by its system module.
#[derive(Debug, Clone)]
#[expect(
    clippy::large_enum_variant,
    reason = "one per class, never per unit or per tick; the submarine's large parts are boxed"
)]
pub enum ClassParams {
    /// Surface ship.
    Ship(physics::ShipParams),
    /// Submarine.
    Submarine(physics::SubmarineParams),
    /// Torpedo.
    Torpedo(weapons::TorpedoParams),
    /// Aircraft (`air`).
    Aircraft(air::AircraftParams),
}

/// What kind of vessel a class is, for the recognition manual, maps and messages (from the
/// class data: `ClassParams` and the cfg `UnitType`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum ShipCategory {
    /// Merchant and civilian types (`UnitType` 100–105).
    Merchant,
    /// Warships (`UnitType` 0–13).
    Warship,
    /// Submarines.
    Submarine,
    /// Anything else (other or missing `UnitType`, props that are no contacts, torpedoes).
    #[default]
    Other,
}

impl UnitClass {
    /// The class's category.
    pub fn category(&self) -> ShipCategory {
        match &self.params {
            ClassParams::Ship(p)
            | ClassParams::Submarine(physics::SubmarineParams { ship: p, .. })
                if !p.contact =>
            {
                ShipCategory::Other
            }
            ClassParams::Submarine(_) => ShipCategory::Submarine,
            ClassParams::Ship(p) if p.is_merchant() => ShipCategory::Merchant,
            ClassParams::Ship(p) if p.is_warship() => ShipCategory::Warship,
            _ => ShipCategory::Other,
        }
    }

    /// Hull length and beam in metres from the class data (0 for torpedoes; an aircraft's
    /// fuselage length and wing span).
    pub fn length_beam(&self) -> (f64, f64) {
        match &self.params {
            ClassParams::Ship(p) => (p.hull.length, p.hull.beam),
            ClassParams::Submarine(p) => (p.ship.hull.length, p.ship.hull.beam),
            ClassParams::Torpedo(_) => (0.0, 0.0),
            ClassParams::Aircraft(p) => (p.length, p.span),
        }
    }
}

/// Registry entry of one unit.
#[derive(Debug, Clone)]
pub struct UnitInfo {
    /// Display name (e.g. from the mission).
    pub name: String,
    /// What it is.
    pub kind: UnitKind,
    /// Side.
    pub side: Side,
    /// Its country (the file's `Origin`), whose side of the day it takes ([`crate::sides`]);
    /// `None`: it keeps the side it was spawned with.
    pub country: Option<std::sync::Arc<str>>,
    /// Its class.
    pub class: ClassId,
    /// The player's own boat.
    pub player: bool,
    /// False once sunk or (for torpedoes) detonated or run out.
    pub alive: bool,
    /// When it was spawned.
    pub spawned: Tick,
    /// Taken out of the scenario (`mission::remove_units`): not alive, not in the
    /// snapshot, no sinking.
    pub removed: bool,
    /// Removed for good ([`SimState::release_unit`]): nothing can bring it back, and the
    /// systems have freed what they kept for it.
    pub released: bool,
    /// The mission's `Loadout` for the unit (aircraft stores, ships' `.eqp` loadout
    /// label), if any; set by the mission loader before the fits (`air::equip`,
    /// `guns::equip`).
    pub loadout: Option<String>,
    /// The mission's `CargoInt` (0 freight, 1 ammunition, 2 oil), if any (`fire`).
    pub cargo: Option<i64>,
    /// The mission's `CargoExt` (an index into `Sea/CargoDef.cfg`), if any.
    pub cargo_ext: Option<i64>,
    /// The deck cargo the ship shows: a library root of the cargo table's entry
    /// ([`crate::deck_cargo`]); `None` without cargo or deck-cargo nodes.
    pub deck_cargo: Option<std::sync::Arc<str>>,
    /// Moored at its berth (the mission's `DockedShip`, a ship or a boat): it stays there,
    /// stopped, alerted or not (`documentation/simulation/ai.md`, "Docked ships").
    pub docked: bool,
    /// The date (`YYYYMMDD`) of the fit the unit carries when it is not the scenario's: the
    /// mission's `CfgDate` (`mission::mis::MisUnit::fit_date`); `None`: the scenario date.
    pub fit_date: Option<u32>,
    /// Its `.eqp` mounts no snorkel on its fit date (the `SNK` point's dates,
    /// `sensors::periscope::equip_snorkels`): it cannot raise one, as it draws none.
    pub snorkel_dated_out: bool,
}

/// Kinematic state: what physics writes and everything else reads.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Body {
    /// Position of the unit's reference point (metres, mission frame; y = 0 at sea level).
    pub position: DVec3,
    /// Compass heading in radians (0 = north, π/2 = east).
    pub heading: f64,
    /// Speed through the water along the heading in m/s (negative = astern).
    pub speed: f64,
    /// Vertical speed in m/s (positive = up).
    pub vertical_speed: f64,
    /// Rate of turn in rad/s (positive = to starboard).
    pub turn_rate: f64,
    /// Pitch in radians (positive = bow up).
    pub pitch: f64,
    /// Roll in radians (positive = starboard side down).
    pub roll: f64,
}

impl Body {
    /// Unit vector of the heading in the mission frame (north = −Z, east = +X).
    pub fn forward(&self) -> DVec3 {
        opensh_core::angle::heading_vector(self.heading)
    }

    /// Depth of the reference point below sea level in metres (negative above).
    pub fn depth(&self) -> f64 {
        -self.position.y
    }
}

/// The whole simulation state.
#[derive(Debug, Clone, Default)]
pub struct SimState {
    /// Current time.
    pub tick: Tick,
    /// Seed for all simulation randomness (duds, AI choices); derive per-use streams from
    /// it and the tick so results never depend on call order across systems.
    pub seed: u64,
    /// Unit classes.
    pub classes: Vec<UnitClass>,
    /// Unit registry.
    pub units: Vec<UnitInfo>,
    /// Kinematic bodies, one per unit.
    pub bodies: Vec<Body>,
    /// Physics state (engines, rudder, ballast), one row per unit.
    pub physics: physics::PhysicsState,
    /// Weapons state (tubes, torpedo runs).
    pub weapons: weapons::WeaponsState,
    /// Torpedo data computers (submarines).
    pub tdc: tdc::TdcState,
    /// Damage state (hull, flooding).
    pub damage: damage::DamageState,
    /// Sensor state (contacts).
    pub sensors: sensors::SensorState,
    /// AI state (helmsmen, waypoints).
    pub ai: ai::AiState,
    /// Escort AI and depth charges in the water.
    pub asw: asw::AswState,
    /// The sea (wave field for hull motion and sensors); not modelled by default.
    pub sea: sea::Sea,
    /// Crews (the player's boat; `crew`).
    pub crew: crew::CrewState,
    /// The realism switches; set them with [`SimState::set_realism`] so the systems
    /// follow (default: the data's `[Normal]` preset).
    pub realism: realism::Realism,
    /// The fidelity setting (`fidelity`): profile, escort doctrine and switches; set it
    /// with [`SimState::set_fidelity`] (default: Faithful, every switch off). Saved.
    pub fidelity: crate::fidelity::Fidelity,
    /// The run's overrides of the registered tunables (`tunables`; empty by default);
    /// systems read `tunables.get(..)`. Set with [`SimState::set_tunables`]. Saved when
    /// not empty.
    pub tunables: crate::tunables::Tunables,
    /// Origin of the mission frame (map position of the frame's 0), set by the mission
    /// loader; used to place groups added later (`mission::spawn_group`).
    pub mission_origin: Option<opensh_core::coords::WorldPos>,
    /// The course a mission file lays for the player's boat: its waypoints in world
    /// coordinates, in order (the navigation map shows it at the start, observed; the boat
    /// does not follow it until ordered). Set by the mission loader, not saved (the map's
    /// plotted course is).
    pub player_course: Vec<glam::DVec3>,
    /// Collision avoidance memory of the AI units (`avoid`).
    pub avoid: crate::avoid::AvoidState,
    /// Hull pairs in contact (`collision`).
    pub collisions: crate::collision::Contacts,
    /// Aircraft: flight, patrols, attacks, stores falling (`air`).
    pub air: air::AirState,
    /// Guns on every unit and the shells in flight (`guns`).
    pub guns: guns::GunState,
    /// Land defences in play: coastal batteries, flak, searchlights (`land`).
    pub land: crate::land::LandState,
    /// Ships' and shore searchlights (`searchlight`).
    pub searchlights: crate::searchlight::SearchlightState,
    /// The boats' radio aerial, hatches, flag and crew on deck (`fittings`).
    pub fittings: crate::fittings::FittingsState,
    /// Fires, cargo explosions and burning oil (`fire`).
    pub fire: fire::FireState,
    /// Convoys and formations: stations, zig-zags, reactions (`convoy`).
    pub convoy: crate::convoy::ConvoyState,
    /// The sea floor source and the units' contact with it (`seabed`); no floor by
    /// default. Set with [`SimState::set_seabed`].
    pub seabed: crate::seabed::SeabedState,
    /// Per-data-set tuning (`tuning`); stock by default. Set with [`SimState::set_tuning`].
    pub tuning: crate::tuning::Tuning,
    /// The mission script (objectives, triggers, events) of a scenario loaded from a
    /// mission file; `None` for built-in scenarios and campaign patrols.
    pub mission: Option<Box<crate::mission::script::MissionScript>>,
    /// The countries' sides over the scenario's dates ([`crate::sides`]), set by the mission
    /// loader and for a campaign patrol; `None`: every unit keeps its side.
    pub sides: Option<crate::sides::DatedSides>,
    /// Fuel, compressed air and the air aboard (`supplies`).
    pub supplies: crate::supplies::SuppliesState,
    /// The player's boat fit (`fit`): set by the game for a career patrol (the career's
    /// purchases); in other scenarios the data's default for the year
    /// (`fit::BoatFit::year_default`, set by `sensors::library::equip`); `None` for a boat
    /// the equipment tables do not know (everything counts as fitted).
    pub fit: Option<crate::fit::BoatFit>,
    /// The fitted systems' speed and energy factors on the player's boat (`fit::Boost`;
    /// set by the game with the career's fit, else none).
    pub boost: crate::fit::Boost,
    /// The weather (`weather`): changes over the scenario and drives the sensors'
    /// visibility, the sky's cloud cover and the sea. `None`: fixed, set by the caller
    /// (the default). Set with [`SimState::set_weather`].
    pub weather: Option<crate::weather::DynamicWeather>,
    /// Minefields, nets and the survivors of sinkings (`hazards`).
    pub hazards: crate::hazards::HazardState,
    /// The units' detail levels: full, or out of play alone or in a convoy's group
    /// (`detail`).
    pub detail: crate::detail::DetailState,
    /// The player's boat as last found ([`SimState::player`]): the first unit flagged
    /// `player`, kept by [`SimState::spawn`] and refreshed at the start of every tick. A
    /// cache, not saved.
    player_index: Option<UnitId>,
    /// Every unit flagged `player` as last found ([`SimState::players`]), in id order; kept
    /// with [`Self::player_index`]. A cache, not saved.
    player_ids: Vec<UnitId>,
    /// The units not removed when last refreshed ([`SimState::live_ids`]). A cache, not
    /// saved.
    live: LiveRows,
    /// Reusable per-tick buffers of the systems (`scratch`); not saved.
    pub(crate) scratch: crate::scratch::Scratch,
}

/// The rows of units not [`UnitInfo::removed`] at the last refresh, in id order, and how
/// many rows there were then: every row added since counts as live too.
#[derive(Debug, Clone, Default)]
struct LiveRows {
    ids: std::sync::Arc<[u32]>,
    rows: u32,
}

/// The ids [`SimState::live_ids`] gives: owns a shared list, so the state may change while
/// it is iterated.
#[derive(Debug, Clone)]
pub struct LiveIds {
    ids: std::sync::Arc<[u32]>,
    /// The listed ids still to give: `ids[next..end]`.
    next: usize,
    end: usize,
    /// The rows added since the list was taken.
    tail: std::ops::Range<u32>,
}

impl Iterator for LiveIds {
    type Item = UnitId;

    fn next(&mut self) -> Option<UnitId> {
        if self.next < self.end {
            let id = self.ids[self.next];
            self.next += 1;
            return Some(UnitId(id));
        }
        self.tail.next().map(UnitId)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.end - self.next + self.tail.len();
        (n, Some(n))
    }
}

impl SimState {
    /// An empty state with a random seed for the scenario.
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            ..Self::default()
        }
    }

    /// Sets the sea state; the wave field keeps [`SimState::seed`] and the data's wave keys
    /// (`sea::WaveConfig`). The renderer must build its field from the same
    /// `(sea_state, seed)` (`documentation/simulation/sea.md`, "Sea").
    pub fn set_sea_state(&mut self, sea_state: opensh_ocean::SeaState) {
        self.sea = sea::Sea::new(sea_state, self.seed, self.sea.config());
    }

    /// Sets the weather and applies its conditions now: the sea of its sea wind (keeping
    /// the seed and the wave keys), the sky's cloud cover and the sensors' visibility.
    /// `None` stops the weather and leaves them as they are.
    pub fn set_weather(&mut self, weather: Option<crate::weather::DynamicWeather>) {
        if let Some(w) = &weather {
            self.set_sea_state(w.sea_state());
            if let Some(sky) = self.sensors.sky.as_mut() {
                sky.cloud_cover = w.conditions().cloud_cover.clamp(0.0, 1.0);
            }
            self.sensors.environment.visibility = w.visibility_m();
        }
        self.weather = weather;
    }

    /// Sets the realism switches and applies those the simulation uses: manual targeting
    /// (`tdc::TdcConfig`); limited batteries is read by physics from [`SimState::realism`].
    pub fn set_realism(&mut self, realism: realism::Realism) {
        self.realism = realism;
        self.tdc.config.manual_targeting = realism.manual_targeting;
    }

    /// Sets the fidelity setting (`fidelity::Fidelity`); call it before the first tick (a
    /// load restores the saved one).
    pub fn set_fidelity(&mut self, fidelity: crate::fidelity::Fidelity) {
        self.fidelity = fidelity;
    }

    /// Sets the run's tunable overrides (`tunables::Tunables`); call it before the first
    /// tick (a load restores the saved ones).
    pub fn set_tunables(&mut self, tunables: crate::tunables::Tunables) {
        self.tunables = tunables;
    }

    /// Sets the data set's tuning (`tuning::Tuning`, resolved by the executable from the
    /// data and its profile settings).
    pub fn set_tuning(&mut self, tuning: crate::tuning::Tuning) {
        self.tuning = tuning;
    }

    /// The realism switches in effect (`manual_targeting` as the TDC applies it).
    pub fn effective_realism(&self) -> realism::Realism {
        realism::Realism {
            manual_targeting: self.tdc.config.manual_targeting,
            ..self.realism
        }
    }

    /// Sets (or clears) the sea floor (`seabed`): `None` is the deep ocean everywhere.
    pub fn set_seabed(&mut self, source: Option<std::sync::Arc<dyn crate::seabed::SeabedSource>>) {
        self.seabed.set_source(source);
    }

    /// Registers a class and returns its id.
    pub fn add_class(&mut self, class: UnitClass) -> ClassId {
        self.classes.push(class);
        ClassId(self.classes.len() as u32 - 1)
    }

    /// The date (`YYYYMMDD`) whose fit `unit` carries: its own ([`UnitInfo::fit_date`])
    /// or the scenario's `date`.
    pub fn fit_date(&self, unit: UnitId, date: u32) -> u32 {
        self.units
            .get(unit.index())
            .and_then(|u| u.fit_date)
            .unwrap_or(date)
    }

    /// The class of a unit.
    pub fn class_of(&self, unit: UnitId) -> &UnitClass {
        &self.classes[self.units[unit.index()].class.0 as usize]
    }

    /// True when unit `id` may raise a snorkel: the player's boat under a fit
    /// ([`SimState::fit`]) when the fit has one; any other unit unless its `.eqp` mounts no
    /// snorkel on its fit date ([`UnitInfo::snorkel_dated_out`]), so the simulation snorkels
    /// only with the snorkel the boat draws.
    pub fn snorkel_fitted(&self, id: UnitId) -> bool {
        let unit = self.units.get(id.index());
        match &self.fit {
            Some(fit) if unit.is_some_and(|u| u.player) => fit.has(crate::fit::Slot::Snorkel),
            _ => !unit.is_some_and(|u| u.snorkel_dated_out),
        }
    }

    /// Whether the boat `id` is up: at her surfaced trim
    /// ([`physics::SubmarineParams::surfaced`]), or riding low on her flood water: ordered to
    /// the surface with her main ballast empty, her keel above the line her diesels run to
    /// ([`physics::SubmarineParams::engines_line`]). Her crew, guns, air, sensors and the
    /// ports go by this; the physics by the trim alone. False for other units.
    pub fn on_surface(&self, id: UnitId) -> bool {
        let Some(info) = self.units.get(id.index()) else {
            return false;
        };
        if info.kind != UnitKind::Submarine {
            return false;
        }
        let body = &self.bodies[id.index()];
        if physics::SubmarineParams::surfaced(body) {
            return true;
        }
        let ClassParams::Submarine(p) = &self.class_of(id).params else {
            return false;
        };
        info.alive
            && p.keel_depth(body) <= p.engines_line()
            && p.depths.surfaces(self.physics.answered(id).ordered_depth)
            && self.physics.main_flooded(id) <= 0.0
            && self.damage.flooding(id) > 0.0
    }

    /// The player's boat, if any: the first unit flagged `player`. Cached: a change of the
    /// flags made directly on [`SimState::units`] is seen at the next tick or
    /// [`SimState::refresh_player`]; until then the cache is still used while its unit
    /// keeps the flag, and a scan finds the boat otherwise.
    pub fn player(&self) -> Option<UnitId> {
        match self.player_index {
            Some(id) if self.units.get(id.index()).is_some_and(|u| u.player) => Some(id),
            _ => self.find_player(),
        }
    }

    /// Every player boat: each unit flagged `player`, in id order (multiplayer seats several
    /// in one state; single play has one, [`SimState::player`] is the first).
    /// Dead boats are included (as [`SimState::player`] gives a sunk boat). Cached as
    /// [`SimState::player`]: a cache whose units all keep the flag is used, otherwise the
    /// units are scanned.
    pub fn players(&self) -> impl Iterator<Item = UnitId> + '_ {
        let flagged = |id: &UnitId| self.units.get(id.index()).is_some_and(|u| u.player);
        let valid = !self.player_ids.is_empty() && self.player_ids.iter().all(flagged);
        let cached = valid.then(|| self.player_ids.iter().copied());
        let scan = (!valid).then(|| {
            self.units
                .iter()
                .enumerate()
                .filter(|(_, u)| u.player)
                .map(|(i, _)| UnitId(i as u32))
        });
        cached
            .into_iter()
            .flatten()
            .chain(scan.into_iter().flatten())
    }

    /// True when `id` is a player boat ([`SimState::players`]).
    pub fn is_player(&self, id: UnitId) -> bool {
        self.units.get(id.index()).is_some_and(|u| u.player)
    }

    /// Finds the player's boat again after the `player` flags were changed directly on
    /// [`SimState::units`] ([`SimState::player`]; every tick does this first), and the
    /// units not removed ([`SimState::live_ids`]).
    pub fn refresh_player(&mut self) {
        // One pass over the units: the players, and whether the live list still holds
        // (as `refresh_live` asks); the list is made anew only when it does not.
        let rows = self.units.len() as u32;
        let mut same = rows == self.live.rows;
        let mut next = 0;
        self.player_ids.clear();
        for (i, u) in self.units.iter().enumerate() {
            if u.player {
                self.player_ids.push(UnitId(i as u32));
            }
            if same && !u.removed {
                same = self.live.ids.get(next) == Some(&(i as u32));
                next += 1;
            }
        }
        self.player_index = self.player_ids.first().copied();
        if !(same && next == self.live.ids.len()) {
            self.refresh_live();
        }
    }

    /// The one "as if loaded" step: re-makes the state a loaded game starts afresh on purpose,
    /// so a run that goes on from the save moment and one resumed from the save meet the
    /// same values. The sweeping beams of the watches, hydrophones and sonars go back to
    /// their first sector and the player boat's
    /// crush-depth spread is drawn again at the next tick, from the save time
    /// (A?). [`crate::save::restore`] calls it last;
    /// the save and replay determinism checks apply it to the reference run at the save
    /// moment (`documentation/saves.md`, "Re-made at load"). Everything else a load does
    /// not restore exactly is a save bug.
    pub fn apply_load_resets(&mut self) {
        self.sensors.apply_load_resets();
        self.damage.apply_load_resets();
    }

    /// Releases a unit taken out of the scenario for good (`mission::remove_units` for a
    /// unit no script can bring back, a landed aircraft): marks it
    /// [`UnitInfo::released`] and frees what the systems keep for it
    /// ([`SimState::release_units`]).
    pub fn release_unit(&mut self, id: UnitId) {
        self.release_units(&[id]);
    }

    /// Releases units taken out of the scenario for good. Ids are never reused and every
    /// table keeps a row per unit, so what a removed unit holds would stay for the rest of
    /// the patrol (a long patrol grew its heap with every unit it ever streamed in;
    /// `documentation/simulation/performance.md`, "Long patrols"). Each system frees the unit's
    /// row down to its inline values (guns: mounts; damage: compartments, equipment and
    /// the flooding model; sensors: tracks, sets, radar and receiver; AI: helmsman and
    /// route; escorts: launchers, radar and tracks; weapons: tubes and stores; fire: zones;
    /// aircraft: stores, route and radar), and the other observers drop their idle tracks of
    /// released targets. Nothing that runs reads these rows again: every system acts on
    /// live units only, so the units in play go on exactly as before. Not for a unit a
    /// script may bring back ([`crate::mission::script::MissionScript::may_return`]).
    pub fn release_units(&mut self, ids: &[UnitId]) {
        let mut any = false;
        for &id in ids {
            let Some(u) = self.units.get_mut(id.index()) else {
                continue;
            };
            u.released = true;
            any = true;
            self.release_rows(id);
        }
        if any {
            let units = &self.units;
            self.sensors
                .forget_released(|t| units.get(t).is_some_and(|u| u.released));
        }
    }

    /// Frees the rows of released unit `id` in every system (idempotent).
    pub(crate) fn release_rows(&mut self, id: UnitId) {
        self.weapons.release(id);
        self.damage.release(id);
        self.sensors.release(id);
        self.ai.release(id);
        self.asw.release(id);
        self.air.release(id);
        self.guns.release(id);
        self.fire.release(id);
        self.searchlights.release(id);
    }

    /// Releases the units that are spent but stay in play (end of every tick, `step`): a
    /// torpedo that ran out or went off, and a lost ship or boat whose wreck has come to
    /// rest with nothing burning on it. Nothing moves, steers, sees, hears, hits or fires
    /// for them again, yet a patrol kept their rows until their group left (a wreck where
    /// the patrol fought stays for days) or for ever (torpedoes belong to no group). Their
    /// rows are freed as for a unit removed for good ([`SimState::release_units`]); they
    /// stay in the snapshot as they were (a torpedo's run, a wreck's pose and hull damage).
    /// Then the formations whose members are all released are freed
    /// (`convoy::ConvoyState::release_done`). Not the players' boats, nor a unit the
    /// mission script may bring back. Once a simulated second.
    pub(crate) fn release_spent(&mut self) {
        // Once a second is soon enough (nothing reads the rows meanwhile).
        if self.scratch.keep_spent
            || !self
                .tick
                .0
                .is_multiple_of(u64::from(crate::time::TICKS_PER_SECOND))
        {
            return;
        }
        let mut spent = std::mem::take(&mut self.scratch.spent);
        spent.clear();
        let script = self.mission.as_deref();
        spent.extend(self.live_ids().filter(|&id| {
            let u = &self.units[id.index()];
            let done = match u.kind {
                UnitKind::Torpedo => true,
                UnitKind::Ship | UnitKind::Submarine => {
                    self.damage.at_rest(id) && self.fire.idle(id)
                }
                UnitKind::Aircraft => false,
            };
            !u.alive
                && !u.removed
                && !u.released
                && !u.player
                && done
                && !script.is_some_and(|s| s.may_return(id))
        }));
        if !spent.is_empty() {
            self.release_units(&spent);
        }
        self.scratch.spent = spent;
        // Formations streamed out whole (`mission::remove_units`) are freed here too, a
        // tick or more after: their members have been marked lost by then.
        let units = &self.units;
        self.convoy
            .release_done(|u| units.get(u.index()).is_some_and(|u| u.released));
    }

    /// Keeps the spent units' rows ([`SimState::release_spent`] does nothing): the
    /// reference the release is compared with in tests. Not saved; off in a clone.
    #[doc(hidden)]
    pub fn set_keep_spent(&mut self, on: bool) {
        self.scratch.keep_spent = on;
    }

    /// Takes the units not removed again ([`SimState::live_ids`]): after a removed unit
    /// was brought back during a tick (every tick and [`SimState::refresh_player`] do
    /// this first).
    pub(crate) fn refresh_live(&mut self) {
        let rows = self.units.len() as u32;
        let live = self.units.iter().enumerate().filter(|(_, u)| !u.removed);
        // Every tick asks: the list is made anew only when a unit was removed, brought back
        // or spawned since.
        if rows == self.live.rows
            && live
                .clone()
                .map(|(i, _)| i as u32)
                .eq(self.live.ids.iter().copied())
        {
            return;
        }
        self.live = LiveRows {
            ids: live.map(|(i, _)| i as u32).collect(),
            rows,
        };
    }

    /// Makes every pairwise query (sensors, collisions, avoidance, hazards) test every pair
    /// instead of using the spatial broad phase (`broad`). Same results, slower: the
    /// reference the broad phase is checked against in tests. Not saved; off in a clone.
    #[doc(hidden)]
    pub fn set_brute_force_pairs(&mut self, on: bool) {
        self.scratch.brute_force = on;
    }

    fn find_player(&self) -> Option<UnitId> {
        self.units
            .iter()
            .position(|u| u.player)
            .map(|i| UnitId(i as u32))
    }

    /// Spawns a unit: adds a row to every table (each system initialises its own row from
    /// the class) and returns the new id.
    pub fn spawn(
        &mut self,
        name: impl Into<String>,
        kind: UnitKind,
        side: Side,
        class: ClassId,
        player: bool,
        body: Body,
    ) -> UnitId {
        let id = UnitId(self.units.len() as u32);
        self.units.push(UnitInfo {
            name: name.into(),
            kind,
            side,
            country: None,
            class,
            player,
            alive: true,
            spawned: self.tick,
            removed: false,
            released: false,
            loadout: None,
            cargo: None,
            cargo_ext: None,
            deck_cargo: None,
            docked: false,
            fit_date: None,
            snorkel_dated_out: false,
        });
        if player {
            self.refresh_player();
        }
        self.bodies.push(body);
        let class = self.classes[class.0 as usize].clone();
        self.physics.on_spawn(id, &class);
        self.weapons.on_spawn(id, &class);
        self.tdc.on_spawn(id, &class);
        if let Some(depth) = self.weapons.default_depth(id) {
            self.tdc.set_start_depth(id, depth);
        }
        self.damage.on_spawn(id, &class);
        self.sensors.on_spawn(id, &class);
        self.ai.on_spawn(id, &class);
        self.asw.on_spawn(id, &class);
        self.crew.on_spawn(id, &class);
        self.air.on_spawn(id, &class, &body);
        self.guns.on_spawn(id, &class);
        self.fire.on_spawn(id, &class);
        self.seabed.on_spawn(id);
        self.fittings.on_spawn(id, &class);
        self.detail.on_spawn(id);
        id
    }

    /// Ids of all units, in order.
    pub fn ids(&self) -> impl Iterator<Item = UnitId> + use<> {
        (0..self.units.len() as u32).map(UnitId)
    }

    /// Ids of the units not removed (streamed out of the patrol, landed, dormant), in
    /// order: those not removed at the start of the tick and every unit spawned since. A
    /// unit removed during the tick is still given (its flags tell). A patrol keeps a row
    /// for every unit it ever streamed in, so a loop that skips the removed ones walks
    /// these instead of [`SimState::ids`]. Iterating does not borrow the state.
    pub fn live_ids(&self) -> LiveIds {
        let n = self.units.len() as u32;
        let rows = self.live.rows.min(n);
        let ids = self.live.ids.clone();
        let end = ids.partition_point(|&i| i < rows);
        LiveIds {
            ids,
            next: 0,
            end,
            tail: rows..n,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::ShipParams;

    fn ships(n: usize) -> SimState {
        let mut state = SimState::new(1);
        let class = state.add_class(UnitClass {
            name: "ship".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams::default()),
        });
        for k in 0..n {
            state.spawn(
                format!("ship {k}"),
                UnitKind::Ship,
                Side::Allies,
                class,
                false,
                Body::default(),
            );
        }
        state
    }

    fn ids(it: LiveIds) -> Vec<u32> {
        it.map(|id| id.0).collect()
    }

    #[test]
    fn live_ids_skip_the_removed_and_give_the_spawned() {
        let mut state = ships(5);
        // Before the first refresh every row counts.
        assert_eq!(ids(state.live_ids()), [0, 1, 2, 3, 4]);
        crate::mission::remove_units(&mut state, &[UnitId(1), UnitId(3)]);
        state.refresh_live();
        assert_eq!(ids(state.live_ids()), [0, 2, 4]);
        // Removed during a tick: still given until the next refresh.
        crate::mission::remove_units(&mut state, &[UnitId(4)]);
        let class = state.units[0].class;
        state.spawn(
            String::from("late"),
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body::default(),
        );
        let it = state.live_ids();
        assert_eq!(it.size_hint(), (4, Some(4)));
        assert_eq!(ids(it), [0, 2, 4, 5]);
        state.refresh_player();
        assert_eq!(ids(state.live_ids()), [0, 2, 5]);
        // A state with fewer rows than the list (a restore) gives only its own.
        state.units.truncate(2);
        assert_eq!(ids(state.live_ids()), [0]);
    }

    /// Ships on routes (a helmsman each) with their class's fire zones.
    fn routed(n: usize) -> SimState {
        let mut state = ships(n);
        for id in state.ids().collect::<Vec<_>>() {
            let to = glam::DVec3::new(0.0, 0.0, -5000.0);
            let route = crate::ai::Route::new(vec![crate::ai::Waypoint::new(to, 4.0)], 4.0);
            state.ai.set_route(id, route);
        }
        state
    }

    #[test]
    fn removing_releases_the_rows_and_leaves_the_others() {
        let mut state = routed(3);
        assert!(!state.fire.zones(UnitId(1)).is_empty());
        crate::mission::remove_units(&mut state, &[UnitId(1)]);
        let u = &state.units[1];
        assert!(u.removed && u.released && !u.alive);
        assert!(state.ai.helmsman(UnitId(1)).is_none());
        assert!(state.fire.zones(UnitId(1)).is_empty());
        // The id and every table's row stay; the others keep theirs.
        assert_eq!(state.units.len(), 3);
        for live in [UnitId(0), UnitId(2)] {
            assert!(!state.units[live.index()].released);
            assert!(state.ai.helmsman(live).is_some());
            assert!(!state.fire.zones(live).is_empty());
        }
        // Releasing again changes nothing.
        let before = format!("{state:?}");
        state.release_unit(UnitId(1));
        assert_eq!(format!("{state:?}"), before);
    }

    #[test]
    fn a_unit_the_script_may_bring_back_keeps_its_rows() {
        use crate::mission::script::{Dormant, MissionScript};
        let mut state = routed(3);
        let mut script = MissionScript::default();
        script.dormant.push(Dormant {
            units: vec![UnitId(2)],
            at: crate::Tick(u64::MAX),
            woken: false,
            convoy: None,
        });
        state.mission = Some(Box::new(script));
        // A delete event before its group entered: a spawn event can still wake it.
        crate::mission::remove_units(&mut state, &[UnitId(1), UnitId(2)]);
        assert!(state.units[1].released);
        let held = &state.units[2];
        assert!(held.removed && !held.released);
        assert!(state.ai.helmsman(UnitId(2)).is_some());
        assert!(!state.fire.zones(UnitId(2)).is_empty());
        // Once its group has entered, a removal is for good.
        state.mission.as_mut().unwrap().dormant[0].woken = true;
        crate::mission::remove_units(&mut state, &[UnitId(2)]);
        assert!(state.units[2].released);
        assert!(state.ai.helmsman(UnitId(2)).is_none());
    }
}
