//! Immutable views of the state for render, UI and audio.
//!
//! A snapshot holds the units in play only ([`Snapshot::units`], id order; a unit taken
//! out of the scenario leaves it), found by id through [`Snapshot::unit`]; the burning oil
//! that removed units left on the sea is its own list ([`Snapshot::removed_oil`]). So a
//! publish follows the units in play, not every unit a long patrol ever streamed in.
//!
//! What a unit keeps from spawn on (name, class, model) is shared text (`Arc<str>`): a
//! publish clones reference counts, not strings. [`SnapshotCache`] keeps the units'
//! texts between captures, the id index while the units in play stay the same, and the
//! views of released units still in play (`UnitInfo::released`: a spent torpedo, a wreck
//! at rest), which no longer change but for their burning oil: a publish copies those
//! instead of building them again.

use std::sync::Arc;

use glam::DVec3;

use crate::command::EngineOrder;
use crate::physics::Depths;
use crate::realism::Realism;
use crate::state::{ClassParams, ShipCategory, Side, SimState, UnitId, UnitKind};
use crate::time::Tick;
use crate::{asw, crew, damage, sensors, tdc, weapons};

/// The state at one tick, as the outside world may see it.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// When.
    pub tick: Tick,
    /// The units in play, in id order: sunk ships, wrecks and spent torpedoes included
    /// (flagged), units taken out of the scenario left out. Not indexed by id: find a unit
    /// with [`Self::unit`].
    pub units: Vec<UnitView>,
    /// Where each unit of [`Self::units`] sits, by id (built by the capture; a snapshot
    /// put together by hand, or whose list was changed, finds its units by a search).
    pub index: UnitIndex,
    /// The burning oil on the sea that units taken out of the scenario spilled (a unit in
    /// play has its own in [`UnitView::burning_oil`]): in id order, each unit's patches in
    /// the order [`UnitView::burning_oil`] would give them. [`Self::burning_oil`] gives
    /// both.
    pub removed_oil: Vec<crate::fire::BurningOil>,
    /// The player's boat, if any.
    pub player: Option<PlayerView>,
    /// The player's contacts.
    pub contacts: Vec<sensors::ContactView>,
    /// Depth charges sinking in the water (for rendering).
    pub depth_charges: Vec<asw::DepthChargeView>,
    /// The weather (`weather`; `None` when the scenario sets none): what the picture,
    /// the sound and the reports follow.
    pub weather: Option<crate::weather::WeatherView>,
    /// The sea's height scale by position round the player's boat
    /// (`weather::local_sea::sea_scale_grid`; uniform where the sea is one everywhere):
    /// the renderer draws the field scaled by it, as the hulls ride it.
    pub sea_scale: std::sync::Arc<opensh_core::sea_scale::SeaScale>,
    /// Mines and net panels near the player's boat, lifeboats and men in the water
    /// (`hazards`).
    pub hazards: crate::hazards::HazardView,
    /// The land sites in play, for drawing their models (`land`).
    pub land: Vec<crate::land::LandSiteView>,
    /// Seconds the debug panel moved the clock (`debug`; 0 normally): the game's mission
    /// clock is the start plus the tick's seconds plus this.
    pub clock_shift_s: i64,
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
    /// Display name (fixed from spawn on; shared between snapshots).
    pub name: Arc<str>,
    /// Class name (shared between snapshots).
    pub class: Arc<str>,
    /// Model path for rendering (shared between snapshots).
    pub model: Arc<str>,
    /// Position (mission frame, metres) of the unit's model origin, including the wave
    /// heave; a boat's model sits off her reference point by its own offset
    /// (`SubmarineParams::model_shift`: stock VIIC 0.27 m lower).
    pub position: DVec3,
    /// The wave heave in `position.y` (m, up; `physics::waves`): `position.y − heave` is the
    /// calm-water height, which says whether a boat is surfaced or dived.
    pub heave: f64,
    /// Compass heading (radians).
    pub heading: f64,
    /// Pitch (radians, bow up positive), including the wave pitch.
    pub pitch: f64,
    /// Roll (radians, starboard down positive), including the wave roll.
    pub roll: f64,
    /// The wave pitch and roll in `pitch` and `roll` (radians; `physics::waves`): `pitch −
    /// wave_pitch` is the calm-water pitch, as `heave` is for the height.
    pub wave_pitch: f64,
    pub wave_roll: f64,
    /// Speed through the water (m/s).
    pub speed: f64,
    /// Alive (not sunk, not detonated).
    pub alive: bool,
    /// Hull integrity 0..1.
    pub integrity: f64,
    /// For a torpedo: the boat that fired it.
    pub launcher: Option<UnitId>,
    /// Merchant, warship, submarine or other (class data).
    pub category: ShipCategory,
    /// Hull length in metres (class data; 0 for torpedoes).
    pub length: f64,
    /// Hull beam in metres (class data; 0 for torpedoes).
    pub beam: f64,
    /// How a lost surface ship goes down (founder, plunge by bow or stern, capsize, break);
    /// `None` while afloat and for submarines. `pitch` and `roll` already show the
    /// flooding ship's trim and list and the wreck's motion.
    pub loss: Option<damage::LossMode>,
    /// Fires burning on the unit (`fire`): positions in the unit's model space (the
    /// render model's frame), size and intensity. Kept while a sinking ship goes down
    /// until each fire is under water.
    pub fires: Vec<crate::fire::FireSpot>,
    /// Burning oil on the sea that the unit spilled (mission frame; stays after it sank).
    pub burning_oil: Vec<crate::fire::BurningOil>,
    /// Raised share of the attack and observation periscope masts (0 housed ..= 1 fully
    /// raised; `sensors::periscope::Scope::index` order; 0 without periscopes): the model's
    /// masts rise with it.
    pub periscopes: [f64; 2],
    /// Which of the two masts are destroyed (`sensors::periscope::Mast::destroyed`; same
    /// order): housed, and the model's mast is not drawn.
    pub masts_destroyed: [bool; 2],
    /// Raised share of the snorkel mast (0 stowed ..= 1 raised;
    /// `sensors::periscope::SnorkelMast::level`; 0 without one): the model's snorkel moves
    /// with it.
    pub snorkel: f64,
    /// The snorkel is destroyed (`sensors::periscope::SnorkelMast::destroyed`): stowed, and
    /// the model's snorkel is not drawn.
    pub snorkel_destroyed: bool,
    /// Rudder angle (radians, + = starboard; `physics::Helm::rudder`): the model's rudders
    /// turn with it.
    pub rudder: f64,
    /// Diving planes `[bow, stern]` (radians, + = rise; `PhysicsState::planes`).
    pub planes: [f64; 2],
    /// Bow planes rigged out, 0 folded ..= 1 out (`PhysicsState::bow_planes_out`).
    pub bow_planes_out: f64,
    /// How far each torpedo tube's outer door is open, 0 shut ..= 1 open, in tube order
    /// (`weapons::WeaponsState::doors`; empty without tubes): the model's doors follow it.
    pub tube_doors: Vec<f32>,
    /// Propeller shaft revolutions per minute now, signed (negative = astern; 0 at all
    /// stop, for a lost boat, a torpedo or an aircraft; a lost ship's run down):
    /// [`shaft_rpm`]. Every screw of the unit turns at it (the data gives one plant per
    /// unit, no per-shaft figures).
    pub shaft_rpm: f64,
    /// The share of the driving plant's rated revolutions the screws turn at now, 0 ..= 1
    /// (ahead and astern alike; [`view_shaft_share`]), so `shaft_rpm` over it gives the
    /// rated revolutions: the propeller wash's density, the funnel smoke and the engine
    /// sounds follow it.
    pub shaft_share: f64,
    /// Where the unit's turning radar aerial points (relative bearing, radians clockwise
    /// from the bow; `sensors::radar::RadarState::aerial`): the model's aerial turns with
    /// the beam. `None` without a revolving set.
    pub radar_aerial: Option<f64>,
    /// The deck cargo the ship shows (a library root, `deck_cargo`): its model hangs on
    /// the model's deck-cargo nodes. `None` without.
    pub deck_cargo: Option<Arc<str>>,
    /// The date (`YYYYMMDD`) the unit's model is fitted for: an AI unit's `CfgDate`
    /// (`UnitInfo::fit_date`, `documentation/simulation/missions.md` "Fit date"); `None`:
    /// the scenario date.
    pub fit_date: Option<u32>,
    /// The ranges of the unit's sensors from the data (`sensors::sensor_ranges`): the
    /// navigation map's circles round a clicked ship.
    pub sensor_ranges: sensors::SensorRanges,
    /// Each gun mount's last round and last finished reload, in mount order
    /// (`guns::mount_motions`; empty without guns): the drawn barrels recoil and the
    /// loader's clip plays from them.
    pub gun_motions: Vec<crate::guns::MountMotion>,
}

/// Rated shaft revolutions per minute per knot of the plant's flank speed when the data
/// gives no `eng_rpm`: submarines. *Our choice* (a medium boat's diesels turn about 470
/// rpm at its 17 kn top speed).
pub const SUB_RPM_PER_KNOT: f64 = 28.0;
/// As [`SUB_RPM_PER_KNOT`] for surface ships. *Our choice* (a slow merchant's engine turns
/// about 75 rpm at 9 kn).
pub const SHIP_RPM_PER_KNOT: f64 = 8.0;

/// A unit's shaft revolutions per minute now (signed, negative = astern). A ship: her
/// shafts (`physics::shafts::ship_shaft_rpm`), following the engine throttle
/// (`PhysicsState::throttle`, the signed share of flank that follows the telegraph or
/// ordered speed at the machinery's rate, so the screws spin up and down with the engines,
/// not with the hull's speed) through the revolutions law × the rated revolutions
/// (`ShipParams::rated_rpm`) a second behind, and running down once she is lost. A
/// submarine: `PhysicsState::shaft_rpm`, the throttle × the plant's power share × its rated
/// revolutions (`SubmarineParams::rated_rpm`), a second behind, so the shafts wind down and
/// stand still through the change from the diesels to the motors. 0 for a lost boat, a
/// torpedo or an aircraft.
pub fn shaft_rpm(state: &SimState, id: UnitId) -> f64 {
    match &state.class_of(id).params {
        ClassParams::Ship(_) => crate::physics::shafts::ship_shaft_rpm(state, id),
        _ if !state.units[id.index()].alive => 0.0,
        // A boat's shafts follow her plant's power a second behind (`physics::dive`).
        ClassParams::Submarine(_) => state.physics.shaft_rpm(id),
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => 0.0,
    }
}

/// A unit's throttle magnitude now, 0 ..= 1, the share the enemy hears her screws by
/// (`sensors::acoustic::unit_noise`): a boat's shafts' share of her plant's rated
/// revolutions (`|shaft_rpm|` over the rated rpm), a ship's engine throttle's magnitude but
/// never more than the share of her rated revolutions her screws turn ([`view_shaft_share`]),
/// so screws that have run down (engines out, a ship going down) make no noise; 0 for a lost
/// unit, a torpedo or an aircraft.
pub fn shaft_share(state: &SimState, id: UnitId) -> f64 {
    if !state.units[id.index()].alive {
        return 0.0;
    }
    match &state.class_of(id).params {
        ClassParams::Submarine(p) => submarine_shaft_share(state, id, p).min(1.0),
        ClassParams::Ship(p) => {
            let throttle = state.physics.throttle(id).abs().min(1.0);
            let rated = p.rated_rpm();
            if rated > 0.0 {
                throttle.min(shaft_rpm(state, id).abs() / rated)
            } else {
                throttle
            }
        }
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => 0.0,
    }
}

/// The share of a unit's rated revolutions its screws turn at now, 0 ..= 1
/// (`UnitView::shaft_share`): a ship's shafts ([`shaft_rpm`]) over her rated revolutions
/// (`ShipParams::rated_rpm`), with the revolutions law, the lag and her damage in them;
/// any other unit's [`shaft_share`]. 0 for a lost unit.
pub fn view_shaft_share(state: &SimState, id: UnitId) -> f64 {
    match &state.class_of(id).params {
        ClassParams::Ship(p) if state.units[id.index()].alive => {
            let rated = p.rated_rpm();
            if rated > 0.0 {
                (shaft_rpm(state, id).abs() / rated).min(1.0)
            } else {
                0.0
            }
        }
        _ => shaft_share(state, id),
    }
}

/// A boat's shaft revolutions as a share of the rated revolutions of the plant driving now
/// (the diesels while they run, else the motors).
fn submarine_shaft_share(state: &SimState, id: UnitId, p: &crate::physics::SubmarineParams) -> f64 {
    let rated = p.rated_rpm(state.physics.diesels_running(id));
    if rated > 0.0 {
        state.physics.shaft_rpm(id).abs() / rated
    } else {
        0.0
    }
}

impl Default for UnitView {
    /// Unit 0, a neutral ship at the origin, alive and undamaged (for tests and
    /// placeholders).
    fn default() -> Self {
        Self {
            id: UnitId(0),
            kind: UnitKind::Ship,
            side: Side::Neutral,
            name: Arc::default(),
            class: Arc::default(),
            model: Arc::default(),
            position: DVec3::ZERO,
            heave: 0.0,
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
            wave_pitch: 0.0,
            wave_roll: 0.0,
            speed: 0.0,
            alive: true,
            integrity: 1.0,
            launcher: None,
            category: ShipCategory::Other,
            length: 0.0,
            beam: 0.0,
            loss: None,
            fires: Vec::new(),
            burning_oil: Vec::new(),
            periscopes: [0.0; 2],
            masts_destroyed: [false; 2],
            snorkel: 0.0,
            snorkel_destroyed: false,
            rudder: 0.0,
            planes: [0.0; 2],
            bow_planes_out: 0.0,
            tube_doors: Vec::new(),
            shaft_rpm: 0.0,
            shaft_share: 0.0,
            radar_aerial: None,
            deck_cargo: None,
            fit_date: None,
            sensor_ranges: sensors::SensorRanges::default(),
            gun_motions: Vec::new(),
        }
    }
}

/// A unit's texts that stay from spawn on, as the snapshots share them.
#[derive(Debug, Clone, Default)]
struct UnitMeta {
    name: Arc<str>,
    class: Arc<str>,
    model: Arc<str>,
}

/// The units' shared texts of the last capture, reused by the next one
/// ([`Snapshot::capture_with`]). An entry is rebuilt only when its unit's texts differ
/// (a new unit, or another state captured with the same cache), so a cache never gives
/// stale names.
///
/// It also keeps the id index of the last capture, shared while the units in play are the
/// same, and the view of each released unit still in play
/// ([`crate::state::UnitInfo::released`]: a spent torpedo, a wreck at rest): nothing
/// moves, steers, damages or turns anything of a released unit again (every system acts on
/// live units only and has freed its rows), so its view stays as it was but for the
/// burning oil it spilled (the sea's list, which burns on), filled anew each capture.
/// Copying a released unit's view costs a fraction of building it. A kept view is used
/// only while its unit's texts, flags and body still match it (another state captured
/// with the same cache builds it again); debug builds check it against a view built anew.
#[derive(Debug, Clone, Default)]
pub struct SnapshotCache {
    meta: Vec<UnitMeta>,
    /// The view of each released unit as last built, its burning oil left out.
    released: Vec<Option<UnitView>>,
    /// The units with burning oil on the sea this capture (a scratch list).
    oil: Vec<UnitId>,
    /// The removed units' burning oil this capture: (source, place in the sea's list) (a
    /// scratch list).
    removed_oil: Vec<(UnitId, usize)>,
    /// The index of the last capture.
    index: UnitIndex,
}

impl SnapshotCache {
    /// The shared texts of unit `index`: the cached ones when they still match.
    fn meta(&mut self, index: usize, name: &str, class: &str, model: &str) -> &UnitMeta {
        meta_slot(&mut self.meta, index, name, class, model)
    }
}

/// Where each unit sits in [`Snapshot::units`], by id: a slot per id up to the highest in
/// play (`u32::MAX`: not in play). Shared between snapshots while the units in play stay
/// the same (a rebuild costs a slot per id up to the highest in play, only when units
/// enter or leave). Derived from the units, so two indexes always compare equal (the
/// snapshots compare by their units).
#[derive(Debug, Clone, Default)]
pub struct UnitIndex {
    /// The ids of the units the index was built for, in list order.
    ids: Arc<[UnitId]>,
    /// The place in the list by id.
    slots: Arc<[u32]>,
}

impl PartialEq for UnitIndex {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl UnitIndex {
    /// The index of `units` (in id order or not), reusing `last` when it was built for
    /// the same ids.
    fn of(units: &[UnitView], last: &UnitIndex) -> UnitIndex {
        if last.ids.len() == units.len() && last.ids.iter().zip(units).all(|(a, u)| *a == u.id) {
            return last.clone();
        }
        let top = units.iter().map(|u| u.id.index() + 1).max().unwrap_or(0);
        let mut slots = vec![u32::MAX; top];
        for (k, u) in units.iter().enumerate() {
            slots[u.id.index()] = k as u32;
        }
        UnitIndex {
            ids: units.iter().map(|u| u.id).collect(),
            slots: slots.into(),
        }
    }

    /// Unit `id`'s place in `units`: `Some(None)` when the index says it is not there,
    /// `None` when the index was not built for `units` (search instead).
    fn find(&self, units: &[UnitView], id: UnitId) -> Option<Option<usize>> {
        if self.ids.len() != units.len() {
            return None;
        }
        match self.slots.get(id.index()) {
            Some(&k) if k != u32::MAX => {
                let k = k as usize;
                (units.get(k).map(|u| u.id) == Some(id)).then_some(Some(k))
            }
            _ => Some(None),
        }
    }
}

/// The shared texts of unit `index` in `meta`: the cached ones when they still match.
fn meta_slot<'a>(
    meta: &'a mut Vec<UnitMeta>,
    index: usize,
    name: &str,
    class: &str,
    model: &str,
) -> &'a UnitMeta {
    if index >= meta.len() {
        meta.resize_with(index + 1, UnitMeta::default);
    }
    let slot = &mut meta[index];
    if *slot.name != *name || *slot.class != *class || *slot.model != *model {
        *slot = UnitMeta {
            name: name.into(),
            class: class.into(),
            model: model.into(),
        };
    }
    slot
}

/// What the player's instruments show, with the class figures the UI needs (so the game
/// never reads class data).
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerView {
    /// The boat.
    pub id: UnitId,
    /// Current telegraph order (with an ordered speed: the nearest step).
    pub telegraph: EngineOrder,
    /// Exact ordered speed (m/s), if one was ordered instead of a telegraph step.
    pub ordered_speed: Option<f64>,
    /// Ordered course, if steering to one (radians).
    pub ordered_course: Option<f64>,
    /// Ordered depth (metres).
    pub ordered_depth: f64,
    /// Rudder angle (radians).
    pub rudder: f64,
    /// The telegraph as the engine room has answered it (the answering needle; equal to
    /// [`Self::telegraph`] when no order waits; `PhysicsState::answered`).
    pub answered_telegraph: EngineOrder,
    /// The rudder angle ordered (radians, + = starboard), shown at once; `None` while a
    /// course is ordered (`PhysicsState::ordered_rudder`).
    pub ordered_rudder: Option<f64>,
    /// Torpedo tubes.
    pub tubes: Vec<weapons::TubeView>,
    /// Torpedoes outside the tubes (reserves, external containers).
    pub stores: weapons::StoresView,
    /// The TDC's dials and firing solution (submarines).
    pub tdc: Option<tdc::TdcView>,
    /// Keel depth in metres (the depth gauge): `depths.keel_depth` of the reference-point depth.
    pub keel_depth: f64,
    /// Water under the keel (metres; the least along the hull), `None` where the sea floor
    /// is unknown (`seabed`; the depth-under-keel gauge and the sonar operator).
    pub depth_under_keel: Option<f64>,
    /// The navigator's sounded water under the keel (metres; `None` where the sea floor is
    /// unknown): [`Self::depth_under_keel`] with his error drawn for this tick
    /// (`sensors::acoustic::sounded_depth`), what he reports when asked.
    pub sounded_depth_under_keel: Option<f64>,
    /// Depth of the sea floor under the boat's midship (metres), if known.
    pub seabed_depth: Option<f64>,
    /// The boat touches the sea floor (resting on the bottom or aground).
    pub on_bottom: bool,
    /// Share (0..1) by which the interior ambience is lowered below a thermal layer
    /// (`sensors::factors::interior_quiet`; 0 in stock).
    pub layer_quiet: f64,
    /// On the surface (diesels; false = electric motors).
    pub surfaced: bool,
    /// The class's keel depths (surface, periscope, snorkel, crash, max, torpedo launch);
    /// all 0 for a player that is not a submarine.
    pub depths: Depths,
    /// Flank speed on the surface (m/s).
    pub max_speed_surfaced: f64,
    /// Flank speed submerged (m/s; 0 for a ship).
    pub max_speed_submerged: f64,
    /// Battery charge 0..1 (1 for a ship).
    pub battery: f64,
    /// Fuel, compressed air and the air aboard (`supplies`; `None` for a ship).
    pub supplies: Option<crate::supplies::SuppliesView>,
    /// A crash dive is in progress.
    pub crash_diving: bool,
    /// The crew per compartment with efficiency and fatigue (F7 screen); `None` without a
    /// crew.
    pub crew: Option<crew::CrewView>,
    /// Rigged for silent running.
    pub silent_running: bool,
    /// The snorkel is ordered up.
    pub snorkel_ordered: bool,
    /// The attack and observation periscopes (`sensors::periscope::Scope::index` order).
    pub periscopes: [sensors::periscope::PeriscopeView; 2],
    /// The diesels run on the snorkel (submerged, head valve open; charging the battery).
    pub snorkelling: bool,
    /// The diesels drive the boat (surfaced, the first seconds of an ordinary dive, or on
    /// the snorkel; `PhysicsState::diesels_running`); false: the electric motors (or a
    /// ship).
    pub on_diesels: bool,
    /// On standard propulsion: no diesel charges the battery (false: recharge mode, the
    /// default; `Command::Propulsion`).
    pub standard_propulsion: bool,
    /// Propeller revolutions now as a share of the driving plant's rated revolutions,
    /// 0 and up (ahead and astern alike; a ship without a rated figure: the engine
    /// throttle's magnitude; for the engine sounds; past 1 only if a plant runs over its
    /// rating).
    pub shaft_share: f64,
    /// Rated revolutions per minute of the plant driving now (`.sim` `eng_rpm` of the
    /// diesels, or `E_propulsion.eng_rpm` of the motors; 0 where the data has none).
    /// Shaft revolutions now: `shaft_share × rated_rpm`.
    pub rated_rpm: f64,
    /// Keel depth (m) at which the whole hull, conning tower included, is under: the
    /// surfaced keel depth plus the tower's height (0 for a ship).
    pub hull_under_depth: f64,
    /// The pumps are discharging water overboard (noisy).
    pub pumping: bool,
    /// Radiated noise for the noise meter: √(noise relative to a ship at the reference
    /// speed), 0..1 (`sensors::acoustic::radiated_noise`).
    pub noise: f64,
    /// Seconds until an enemy detects the boat (the stealth meter;
    /// `attention::player_detection_time`): 0 detected, `None` no enemy in reach.
    pub detection_time: Option<f64>,
    /// The boat is hunted (`attention::hunted`): submerged with a known hostile in sight,
    /// held within 1 km or selected, or after damage any hostile within 4.5 km (the
    /// music's tension sets, the `PrayState` compression ceiling).
    pub hunted: bool,
    /// Held hydrophone contacts as the sound operator reports them.
    pub sound_contacts: Vec<sensors::acoustic::SoundContactView>,
    /// The ships the boat has in plain sight (`tdc::sight`: what its bridge or raised
    /// periscope draws), reported or not: what the lock takes besides the contacts.
    pub sighted: Vec<sensors::ContactView>,
    /// What the hydrophone hears this tick by the acoustic model, held or not (the sound
    /// station's headphones; `sensors::acoustic::HydrophoneSignal`).
    pub hydrophone: Vec<sensors::acoustic::HydrophoneSignal>,
    /// The hydrophone is blocked (`AcousticState::hydrophone_blocked`): the sound man's
    /// follow order ends.
    pub hydrophone_blocked: bool,
    /// The boat's radar (`None` without one).
    pub radar: Option<sensors::radar::RadarView>,
    /// The radar warning receiver (`None` without one): what it hears, no bearing.
    pub radar_warning: Option<sensors::warning::WarningView>,
    /// The decoy launcher (`None` without one).
    pub decoys: Option<sensors::decoy::DecoyLauncherView>,
    /// The radio aerial, hatches, flag and crew on deck (`fittings`).
    pub fittings: crate::fittings::Fittings,
    /// Boat compartments for the damage screen (empty for a ship).
    pub compartments: Vec<damage::CompartmentView>,
    /// Boat systems with their health 0..1 (empty for a ship).
    pub systems: Vec<(damage::BoatSystem, f64)>,
    /// Current crush depth, keel metres (`None` for a ship).
    pub crush_depth: Option<f64>,
    /// The damage page: locations, equipment, the damage-control team, pumps (`None` for
    /// a ship).
    pub damage: Option<damage::BoatDamageView>,
    /// The hull's structural hit points when whole (`DamageState::hull_hit_points`; 0
    /// without a hull): the hit points behind [`damage::BoatDamageView::hull`].
    pub hull_hit_points: f64,
    /// The run's seed (`SimState::seed`), for the presentation's draws that must come out
    /// the same in every replay of the run (the rooms' damage reactions).
    pub seed: u64,
    /// Torpedoes of a TDC salvo still to be launched (fire is refused while > 0).
    pub salvo_pending: usize,
    /// Torpedoes left in the bow and stern room reserves.
    pub reserves: (usize, usize),
    /// The realism switches in effect (map contact updates, manual targeting, view
    /// options, noise meter...).
    pub realism: Realism,
    /// The boat has an active sonar (the sound man's "Sonar" orders; its dated set).
    pub sonar_fitted: bool,
    /// The boat has a snorkel (`SimState::snorkel_fitted`: the fit's, by the data's dates).
    pub snorkel_fitted: bool,
    /// The boat's fit (tower, guns, equipment; `SimState::fit`), `None` when the mission
    /// gave the class's own (the crew screen draws the fitted tower and guns).
    pub fit: Option<crate::fit::BoatFit>,
    /// The bridge is in a storm: the weather at the boat above its storm limit (the wind
    /// above the limit's wind, or the rain above its rain: `guns::deck_too_rough`, the test
    /// that keeps the men off the guns; false without the limit or any wind). The bridge
    /// watch stands at its storm places then.
    pub bridge_storm: bool,
}

impl Default for PlayerView {
    /// Unit 0, all stop, surfaced, no tubes, no class figures (for tests and placeholders).
    fn default() -> Self {
        Self {
            id: UnitId(0),
            telegraph: EngineOrder::Stop,
            ordered_speed: None,
            ordered_course: None,
            ordered_depth: 0.0,
            rudder: 0.0,
            answered_telegraph: EngineOrder::Stop,
            ordered_rudder: None,
            tubes: Vec::new(),
            stores: weapons::StoresView::default(),
            tdc: None,
            keel_depth: 0.0,
            depth_under_keel: None,
            sounded_depth_under_keel: None,
            seabed_depth: None,
            on_bottom: false,
            layer_quiet: 0.0,
            surfaced: true,
            depths: NO_DEPTHS,
            max_speed_surfaced: 0.0,
            max_speed_submerged: 0.0,
            battery: 1.0,
            supplies: None,
            crash_diving: false,
            crew: None,
            silent_running: false,
            snorkel_ordered: false,
            periscopes: Default::default(),
            snorkelling: false,
            on_diesels: false,
            standard_propulsion: false,
            shaft_share: 0.0,
            rated_rpm: 0.0,
            hull_under_depth: 0.0,
            pumping: false,
            noise: 0.0,
            detection_time: None,
            hunted: false,
            sound_contacts: Vec::new(),
            sighted: Vec::new(),
            hydrophone: Vec::new(),
            hydrophone_blocked: false,
            radar: None,
            radar_warning: None,
            decoys: None,
            fittings: crate::fittings::Fittings::default(),
            compartments: Vec::new(),
            systems: Vec::new(),
            crush_depth: None,
            damage: None,
            hull_hit_points: 0.0,
            seed: 0,
            salvo_pending: 0,
            reserves: (0, 0),
            realism: Realism::default(),
            sonar_fitted: false,
            snorkel_fitted: false,
            fit: None,
            bridge_storm: false,
        }
    }
}

/// Depths of a player that is not a submarine.
const NO_DEPTHS: Depths = Depths {
    surface: 0.0,
    keel: 0.0,
    periscope: 0.0,
    snorkel: 0.0,
    crash: 0.0,
    max: 0.0,
    torpedo_launch: 0.0,
};

impl Snapshot {
    /// Builds a snapshot of `state` (one-off; a publisher keeps a [`SnapshotCache`] and
    /// calls [`Self::capture_with`]).
    pub fn capture(state: &SimState) -> Self {
        Self::capture_with(state, &mut SnapshotCache::default())
    }

    /// Builds a snapshot of `state`, sharing the units' `UnitMeta` through `cache`.
    pub fn capture_with(state: &SimState, cache: &mut SnapshotCache) -> Self {
        Self::capture_for(state, cache, state.player())
    }

    /// [`Self::capture_with`] seen from player boat `viewer` (a multiplayer machine's own
    /// boat; `None`: no player view, no contacts): [`Self::player`], the
    /// contacts, the sea's scale grid and the mines and nets shown are the viewer's. A
    /// sunk viewer (an observer after a loss) still gets its player view, of the wreck, as
    /// a single player whose boat was lost does.
    pub fn capture_for(
        state: &SimState,
        cache: &mut SnapshotCache,
        viewer: Option<UnitId>,
    ) -> Self {
        cache.meta.truncate(state.units.len());
        cache.released.truncate(state.units.len());
        cache.oil.clear();
        cache.oil.extend(state.fire.oil().iter().map(|o| o.source));
        // The units in play: those not removed (`live_ids` also gives the ones removed
        // during the last tick, which the flag leaves out).
        let units: Vec<UnitView> = state
            .live_ids()
            .filter(|id| !state.units[id.index()].removed)
            .map(|id| view_of(state, cache, id))
            .collect();
        let index = UnitIndex::of(&units, &cache.index);
        cache.index = index.clone();
        let removed_oil = removed_oil(state, cache);
        let viewer = viewer.filter(|v| v.index() < state.units.len());
        let player = viewer.map(|id| player_view(state, id));
        let contacts = match viewer {
            Some(p) => state.sensors.contacts_of(p),
            None => Vec::new(),
        };
        Self {
            tick: state.tick,
            units,
            index,
            removed_oil,
            player,
            contacts,
            depth_charges: state.asw.views(),
            weather: state.weather.as_ref().map(|w| {
                let view = w.view(state.sea.sea_state());
                let (day, lat) = crate::weather::season_place(state, view.month);
                crate::weather::WeatherView {
                    night: crate::sensors::factors::night_look(state),
                    season: crate::weather::season_share(day, lat),
                    ..view
                }
            }),
            sea_scale: std::sync::Arc::new(crate::weather::local_sea::sea_scale_grid_for(
                state, viewer,
            )),
            hazards: crate::hazards::HazardView::capture_for(state, viewer),
            land: crate::land::LandSiteView::capture(state),
            clock_shift_s: crate::debug::clock_shift_s(state),
        }
    }

    /// Unit `id` if it is in play (O(1) through [`Self::index`]; a search when the list
    /// was put together or changed by hand).
    pub fn unit(&self, id: UnitId) -> Option<&UnitView> {
        match self.index.find(&self.units, id) {
            Some(k) => k.map(|k| &self.units[k]),
            None => self.units.iter().find(|u| u.id == id),
        }
    }

    /// [`Self::unit`], to change (tests, views put together by hand).
    pub fn unit_mut(&mut self, id: UnitId) -> Option<&mut UnitView> {
        match self.index.find(&self.units, id) {
            Some(k) => k.map(|k| &mut self.units[k]),
            None => self.units.iter_mut().find(|u| u.id == id),
        }
    }

    /// Every patch of burning oil on the sea in unit id order (the units in play's and
    /// [`Self::removed_oil`]), each with its place among its unit's patches (the order
    /// the snapshots kept when every unit was listed).
    pub fn burning_oil(&self) -> impl Iterator<Item = (u32, &crate::fire::BurningOil)> {
        burning_oil(&self.units, &self.removed_oil)
    }
}

/// Every patch of burning oil of `units` (in id order) and `removed` (in id order, a
/// unit's patches together) in unit id order, each with its place among its unit's
/// patches ([`Snapshot::burning_oil`]; for lists of interpolated views with the
/// snapshot's removed oil).
pub fn burning_oil<'a>(
    units: &'a [UnitView],
    removed: &'a [crate::fire::BurningOil],
) -> impl Iterator<Item = (u32, &'a crate::fire::BurningOil)> {
    let mut units = units
        .iter()
        .filter(|u| !u.burning_oil.is_empty())
        .peekable();
    let mut removed = removed.iter().peekable();
    // The unit's patches being given, and the place of the next.
    let mut run: std::slice::Iter<'a, crate::fire::BurningOil> = [].iter();
    let mut k = 0u32;
    let mut last: Option<UnitId> = None;
    std::iter::from_fn(move || {
        if let Some(o) = run.next() {
            k += 1;
            return Some((k - 1, o));
        }
        let next_unit = units.peek().map(|u| u.id);
        let next_removed = removed.peek().map(|o| o.source);
        let from_unit = match (next_unit, next_removed) {
            (None, None) => return None,
            (Some(a), Some(b)) => a < b,
            (Some(_), None) => true,
            (None, Some(_)) => false,
        };
        if from_unit {
            let u = units.next()?;
            run = u.burning_oil.iter();
            k = 1;
            return run.next().map(|o| (0, o));
        }
        let o = removed.next()?;
        if last != Some(o.source) {
            k = 0;
        }
        last = Some(o.source);
        k += 1;
        Some((k - 1, o))
    })
}

/// Unit `id` in `units`, a list in id order (a snapshot's [`Snapshot::units`], or views
/// made from them in their order): a binary search. With the snapshot at hand,
/// [`Snapshot::unit`] is quicker.
pub fn unit_in(units: &[UnitView], id: UnitId) -> Option<&UnitView> {
    if let Some(u) = units.get(id.index()).filter(|u| u.id == id) {
        return Some(u);
    }
    units
        .binary_search_by_key(&id, |u| u.id)
        .ok()
        .map(|k| &units[k])
}

impl Default for Snapshot {
    /// No units, no player, no weather, tick 0 (for tests and placeholders).
    fn default() -> Self {
        Self {
            tick: Tick(0),
            units: Vec::new(),
            index: UnitIndex::default(),
            removed_oil: Vec::new(),
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            sea_scale: Arc::default(),
            hazards: crate::hazards::HazardView::default(),
            land: Vec::new(),
            clock_shift_s: 0,
        }
    }
}

/// The burning oil of the units taken out of the scenario, in id order, each unit's
/// patches in the sea's order (a step of [`Snapshot::capture_with`]).
fn removed_oil(state: &SimState, cache: &mut SnapshotCache) -> Vec<crate::fire::BurningOil> {
    let oil = state.fire.oil();
    cache.removed_oil.clear();
    cache.removed_oil.extend(
        oil.iter()
            .enumerate()
            .filter(|(_, o)| state.units.get(o.source.index()).is_some_and(|u| u.removed))
            .map(|(k, o)| (o.source, k)),
    );
    // By source, then by place in the sea's list (the pairs are unique).
    cache.removed_oil.sort_unstable();
    cache.removed_oil.iter().map(|&(_, k)| oil[k]).collect()
}

/// One unit as the snapshot shows it, a released unit's from `cache` when its kept view
/// still matches ([`SnapshotCache`]).
fn view_of(state: &SimState, cache: &mut SnapshotCache, id: UnitId) -> UnitView {
    let i = id.index();
    let info = &state.units[i];
    if !info.released {
        return unit_view(state, cache, id);
    }
    if cache.released.len() <= i {
        cache.released.resize(i + 1, None);
    }
    let class = state.class_of(id);
    let meta = meta_slot(&mut cache.meta, i, &info.name, &class.name, &class.model);
    let body = &state.bodies[i];
    // The body as the view was built from it, to the bit.
    let same = |a: f64, b: f64| a.to_bits() == b.to_bits();
    let kept = cache.released[i].as_ref().filter(|v| {
        v.id == id
            && Arc::ptr_eq(&v.name, &meta.name)
            && Arc::ptr_eq(&v.class, &meta.class)
            && Arc::ptr_eq(&v.model, &meta.model)
            && v.kind == info.kind
            && v.side == info.side
            && v.alive == info.alive
            && same(v.heading, body.heading)
            && same(v.speed, body.speed)
            && same(v.position.x, body.position.x)
            && same(v.position.z, body.position.z)
            // A lost ship's shafts run down after she is released.
            && same(v.shaft_rpm, shaft_rpm(state, id))
    });
    let mut view = match kept {
        Some(v) => v.clone(),
        None => {
            let mut v = unit_view(state, cache, id);
            v.burning_oil = Vec::new();
            cache.released[i] = Some(v.clone());
            v
        }
    };
    if cache.oil.contains(&id) {
        view.burning_oil = state.fire.oil_of(id);
    }
    debug_assert_eq!(
        view,
        unit_view(state, cache, id),
        "kept view of released {id:?}"
    );
    view
}

/// One unit as the snapshot shows it (a step of [`Snapshot::capture_with`]).
fn unit_view(state: &SimState, cache: &mut SnapshotCache, id: UnitId) -> UnitView {
    let info = &state.units[id.index()];
    let body = &state.bodies[id.index()];
    let class = state.class_of(id);
    // The calm-water pose plus the wave motion (`physics::waves`).
    let wave = state.physics.waves(id).pose;
    let (length, beam) = class.length_beam();
    let meta = cache.meta(id.index(), &info.name, &class.name, &class.model);
    // A boat's model is drawn off her reference point by its own offset
    // (`SubmarineParams::model_shift`) and
    // turned about her centre of gravity, which lies on the reference point's line below it
    // by the surfaced draught less `gc_height` (`documentation/open-values/rendering-world.md`;
    // a VIIC's model about ½ m further along at 14° than turned about its origin).
    let model_offset = match &class.params {
        ClassParams::Submarine(p) => {
            let turn = crate::pose::pose_rotation(
                body.heading,
                body.pitch + wave.pitch,
                body.roll + wave.roll,
            );
            let pivot = glam::DVec3::new(
                0.0,
                -(p.surfaced_draught() - crate::physics::vertical::gc_height(p)),
                0.0,
            );
            pivot + (turn * (p.model_offset() - pivot).as_vec3()).as_dvec3()
        }
        _ => DVec3::ZERO,
    };
    UnitView {
        id,
        kind: info.kind,
        side: info.side,
        name: Arc::clone(&meta.name),
        class: Arc::clone(&meta.class),
        model: Arc::clone(&meta.model),
        position: body.position + DVec3::Y * wave.heave + model_offset,
        heave: wave.heave,
        heading: body.heading,
        pitch: body.pitch + wave.pitch,
        roll: body.roll + wave.roll,
        wave_pitch: wave.pitch,
        wave_roll: wave.roll,
        speed: body.speed,
        alive: info.alive,
        integrity: state.damage.integrity(id) * state.air.health(id),
        launcher: state.weapons.run(id).map(|r| r.shooter),
        category: class.category(),
        length,
        beam,
        loss: state.damage.loss_mode(id),
        fires: state.fire.spots(id),
        burning_oil: state.fire.oil_of(id),
        periscopes: sensors::periscope::Scope::ALL.map(|s| {
            state
                .sensors
                .periscopes
                .mast(id, s)
                .map_or(0.0, |m| m.extension)
        }),
        masts_destroyed: sensors::periscope::Scope::ALL.map(|s| {
            state
                .sensors
                .periscopes
                .mast(id, s)
                .is_some_and(|m| m.destroyed)
        }),
        snorkel: state.sensors.periscopes.snorkel(id).level,
        snorkel_destroyed: state.sensors.periscopes.snorkel(id).destroyed,
        rudder: state.physics.helm(id).rudder,
        planes: state.physics.planes(id),
        bow_planes_out: state.physics.bow_planes_out(id),
        tube_doors: state.weapons.doors(id),
        shaft_rpm: shaft_rpm(state, id),
        shaft_share: view_shaft_share(state, id),
        radar_aerial: state.sensors.radar.aerial(id),
        deck_cargo: info.deck_cargo.clone(),
        fit_date: info.fit_date,
        sensor_ranges: sensors::sensor_ranges(state, id),
        gun_motions: crate::guns::mount_motions(state, id),
    }
}

/// The player's boat as the snapshot shows it (a step of [`Snapshot::capture_with`]).
fn player_view(state: &SimState, id: UnitId) -> PlayerView {
    let helm = state.physics.helm(id);
    let body = &state.bodies[id.index()];
    let (depths, surfaced_max, submerged_max) = match &state.class_of(id).params {
        ClassParams::Submarine(p) => (p.depths, p.ship.max_speed(), p.electric.max_speed),
        ClassParams::Ship(p) => (NO_DEPTHS, p.max_speed(), 0.0),
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => (NO_DEPTHS, 0.0, 0.0),
    };
    let on_diesels = state.physics.diesels_running(id);
    // The plant driving now: its rated revolutions; the hull's top under at.
    let (rated_rpm, hull_under_depth) = match &state.class_of(id).params {
        ClassParams::Submarine(p) => (
            if on_diesels {
                p.ship.propulsion.rpm
            } else {
                p.electric.rpm
            },
            p.depths.datum() + p.tower_height(),
        ),
        ClassParams::Ship(p) => (p.propulsion.rpm, 0.0),
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => (0.0, 0.0),
    };
    PlayerView {
        id,
        telegraph: helm.telegraph,
        ordered_speed: helm.ordered_speed,
        ordered_course: helm.ordered_course,
        ordered_depth: helm.ordered_depth,
        rudder: helm.rudder,
        answered_telegraph: state.physics.answered(id).telegraph,
        ordered_rudder: state.physics.ordered_rudder(id),
        tubes: player_tubes(state, id),
        stores: weapons::stores::view(state, id),
        tdc: tdc::view(state, id),
        keel_depth: depths.keel_depth(body.depth()),
        depth_under_keel: crate::seabed::depth_under_keel(state, id),
        sounded_depth_under_keel: crate::sensors::acoustic::sounded_depth(state, id),
        seabed_depth: state.seabed.floor_under(id),
        on_bottom: state.seabed.in_contact(id)
            && crate::seabed::depth_under_keel(state, id).is_some_and(|d| d < 0.1),
        layer_quiet: crate::sensors::factors::interior_quiet_for(state, id),
        surfaced: state.on_surface(id),
        depths,
        max_speed_surfaced: surfaced_max,
        max_speed_submerged: submerged_max,
        battery: state.physics.battery(id),
        supplies: crate::supplies::view(state, id),
        crash_diving: state.physics.crash_diving(id),
        crew: crew::view(state, id),
        silent_running: state.sensors.acoustic.silent_running(id),
        snorkel_ordered: state.physics.snorkel_ordered(id),
        periscopes: sensors::periscope::views(state, id),
        snorkelling: state.physics.snorkelling(id),
        on_diesels,
        standard_propulsion: state.physics.standard_propulsion(id),
        shaft_share: match &state.class_of(id).params {
            ClassParams::Submarine(p) => submarine_shaft_share(state, id, p),
            ClassParams::Ship(p) if p.propulsion.rpm > 0.0 => {
                shaft_rpm(state, id).abs() / p.propulsion.rpm
            }
            _ => state.physics.throttle(id).abs(),
        },
        rated_rpm: rated_rpm.max(0.0),
        hull_under_depth,
        pumping: state.physics.pumping(id) || state.damage.pumping(id),
        noise: player_noise(state, id),
        detection_time: crate::attention::detection_time(state, id),
        hunted: crate::attention::hunted(state, id),
        sound_contacts: sensors::acoustic::sound_contacts(state, id),
        sighted: crate::tdc::sight::plain_sight(state, id),
        hydrophone: state.sensors.acoustic.heard_by(id, state.player()),
        hydrophone_blocked: state.sensors.acoustic.hydrophone_blocked(id, state.tick),
        radar: sensors::radar::view(state, id),
        radar_warning: sensors::warning::view(state, id),
        decoys: sensors::decoy::view(state, id),
        fittings: state.fittings.get(id),
        compartments: state.damage.compartment_views(id),
        systems: state.damage.systems(id),
        crush_depth: state.damage.crush_depth(id),
        damage: damage::repair::view(state, id),
        hull_hit_points: state.damage.hull_hit_points(id),
        seed: state.seed,
        salvo_pending: state.tdc.salvo_pending(id),
        reserves: state.weapons.reserves(id),
        realism: state.effective_realism(),
        sonar_fitted: state.sensors.acoustic.sonar_set(id).is_some(),
        snorkel_fitted: state.snorkel_fitted(id),
        fit: state.fit.clone(),
        bridge_storm: crate::guns::deck_too_rough(state, id).unwrap_or(false),
    }
}

/// The tubes with each tube's own TDC solution and torpedo speed.
fn player_tubes(state: &SimState, id: UnitId) -> Vec<weapons::TubeView> {
    let mut tubes = state.weapons.tubes(id);
    for (tube, (speed, solution)) in tubes.iter_mut().zip(tdc::tube_solutions(state, id)) {
        tube.torpedo_speed = speed;
        tube.solution = solution;
    }
    tubes
}

/// The noise-meter value of a unit: √(radiated noise), 0..1.
fn player_noise(state: &SimState, id: UnitId) -> f64 {
    let body = &state.bodies[id.index()];
    let keel = body.depth() + state.damage.hull(id).map_or(0.0, |h| h.draft);
    sensors::acoustic::unit_noise(state, id, keel)
        .clamp(0.0, 1.0)
        .sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Body, ClassParams, UnitClass};

    #[test]
    fn cache_shares_unit_texts_and_follows_changes() {
        let mut st = SimState::new(1);
        let class = st.add_class(UnitClass {
            name: "C".into(),
            model: "m".into(),
            params: ClassParams::Ship(Default::default()),
        });
        st.spawn(
            "a",
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body::default(),
        );
        let mut cache = SnapshotCache::default();
        let first = Snapshot::capture_with(&st, &mut cache);
        let second = Snapshot::capture_with(&st, &mut cache);
        assert!(Arc::ptr_eq(&first.units[0].name, &second.units[0].name));
        assert_eq!(second, Snapshot::capture(&st));
        st.units[0].name = "b".into();
        assert_eq!(&*Snapshot::capture_with(&st, &mut cache).units[0].name, "b");
    }

    #[test]
    fn released_units_keep_their_views_and_match_a_fresh_capture() {
        let (mut st, _) = steamer(100.0);
        let class = st.units[0].class;
        for name in ["b", "c", "d"] {
            let body = Body {
                speed: 4.0,
                ..Body::default()
            };
            st.spawn(name, UnitKind::Ship, Side::Axis, class, false, body);
        }
        let mut cache = SnapshotCache::default();
        let mut events = Vec::new();
        let mut last = None;
        for t in 0..200 {
            if t == 20 {
                // Streamed out for good, its burning oil left on the sea.
                crate::mission::remove_units(&mut st, &[UnitId(1)]);
                let at = st.bodies[1].position;
                st.fire.add_burning_oil(UnitId(1), at, 50.0, st.tick);
            }
            if t == 40 {
                // Spent but in play (as a wreck at rest).
                st.units[2].alive = false;
                st.release_units(&[UnitId(2)]);
            }
            crate::step::step(&mut st, &[], &mut events);
            let snap = Snapshot::capture_with(&st, &mut cache);
            assert_eq!(snap, Snapshot::capture(&st), "tick {t}");
            last = Some(snap);
        }
        // The removed unit left the list, its oil did not; the wreck stays, from the cache.
        let last = last.unwrap();
        assert!(last.unit(UnitId(1)).is_none());
        assert_eq!(last.units.len(), 3);
        assert!(!last.removed_oil.is_empty());
        assert!(last.removed_oil.iter().all(|o| o.source == UnitId(1)));
        assert_eq!(last.burning_oil().count(), last.removed_oil.len());
        assert!(cache.released[2].is_some());
        assert!(cache.released[0].is_none() && cache.released.get(3).is_none_or(Option::is_none));
        // Another state with the same cache: its released unit lies elsewhere.
        let mut other = st.clone();
        other.bodies[2].position.x += 100.0;
        assert_eq!(
            Snapshot::capture_with(&other, &mut cache),
            Snapshot::capture(&other)
        );
        assert_eq!(
            Snapshot::capture_with(&st, &mut cache),
            Snapshot::capture(&st)
        );
    }

    #[test]
    fn units_are_found_by_id_and_the_index_follows_the_units_in_play() {
        let (mut st, _) = steamer(100.0);
        let class = st.units[0].class;
        for name in ["b", "c", "d", "e"] {
            st.spawn(
                name,
                UnitKind::Ship,
                Side::Axis,
                class,
                false,
                Body::default(),
            );
        }
        let mut cache = SnapshotCache::default();
        let first = Snapshot::capture_with(&st, &mut cache);
        let again = Snapshot::capture_with(&st, &mut cache);
        assert!(
            Arc::ptr_eq(&first.index.slots, &again.index.slots),
            "shared while the same"
        );
        crate::mission::remove_units(&mut st, &[UnitId(1), UnitId(3)]);
        let snap = Snapshot::capture_with(&st, &mut cache);
        let ids: Vec<u32> = snap.units.iter().map(|u| u.id.0).collect();
        assert_eq!(ids, [0, 2, 4]);
        for id in [0, 2, 4] {
            assert_eq!(snap.unit(UnitId(id)).map(|u| u.id), Some(UnitId(id)));
        }
        for id in [1, 3, 5, 99] {
            assert!(snap.unit(UnitId(id)).is_none(), "{id}");
        }
        // A list changed by hand is searched.
        let mut hand = snap;
        hand.units.push(UnitView {
            id: UnitId(7),
            ..UnitView::default()
        });
        assert!(hand.unit(UnitId(7)).is_some() && hand.unit(UnitId(2)).is_some());
        hand.unit_mut(UnitId(2)).unwrap().speed = 3.0;
        assert_eq!(hand.unit(UnitId(2)).unwrap().speed, 3.0);
        let bare = Snapshot {
            units: hand.units.clone(),
            ..Snapshot::default()
        };
        assert!(bare.unit(UnitId(7)).is_some() && bare.unit(UnitId(1)).is_none());
    }

    #[test]
    fn burning_oil_comes_in_unit_order_with_each_units_places() {
        let oil = |source: u32, x: f64| {
            let mut st = SimState::new(1);
            st.fire
                .add_burning_oil(UnitId(source), DVec3::new(x, 0.0, 0.0), 10.0, Tick(0));
            st.fire.oil()[0]
        };
        let unit = |id: u32, xs: &[f64]| UnitView {
            id: UnitId(id),
            burning_oil: xs.iter().map(|&x| oil(id, x)).collect(),
            ..UnitView::default()
        };
        let units = [
            unit(0, &[1.0]),
            unit(2, &[]),
            unit(3, &[2.0, 3.0]),
            unit(6, &[4.0]),
        ];
        let removed = [oil(1, 5.0), oil(1, 6.0), oil(4, 7.0), oil(9, 8.0)];
        let got: Vec<(u32, u32, f64)> = burning_oil(&units, &removed)
            .map(|(k, o)| (o.source.0, k, o.position.x))
            .collect();
        assert_eq!(
            got,
            [
                (0, 0, 1.0),
                (1, 0, 5.0),
                (1, 1, 6.0),
                (3, 0, 2.0),
                (3, 1, 3.0),
                (4, 0, 7.0),
                (6, 0, 4.0),
                (9, 0, 8.0)
            ]
        );
    }

    /// A cargo ship of 10 kn with `rpm` rated revolutions, crew delays off.
    fn steamer(rpm: f64) -> (SimState, UnitId) {
        let mut st = SimState::new(1);
        let class = st.add_class(UnitClass {
            name: "C".into(),
            model: "m".into(),
            params: ClassParams::Ship(crate::physics::ShipParams {
                mass: 5.0e6,
                propulsion: crate::physics::Propulsion {
                    max_speed: 10.0 * crate::physics::KNOT,
                    power: 2_000.0 * 745.7,
                    rpm,
                },
                ..Default::default()
            }),
        });
        let id = st.spawn(
            "a",
            UnitKind::Ship,
            Side::Allies,
            class,
            true,
            Body::default(),
        );
        st.physics.set_crew_orders(false);
        (st, id)
    }

    /// The unit's shaft rpm after `seconds` with `order` given at the start.
    fn rpm_after(st: &mut SimState, id: UnitId, order: EngineOrder, seconds: f64) -> f64 {
        let mut events = Vec::new();
        let telegraph = crate::command::Order {
            unit: id,
            command: crate::command::Command::Telegraph(order),
        };
        crate::step::step(st, &[telegraph], &mut events);
        for _ in 1..(seconds * crate::time::TICKS_PER_SECOND as f64) as usize {
            crate::step::step(st, &[], &mut events);
        }
        Snapshot::capture(st).unit(id).unwrap().shaft_rpm
    }

    #[test]
    fn shaft_rpm_follows_the_engine_order() {
        let (mut st, id) = steamer(100.0);
        assert_eq!(
            Snapshot::capture(&st).unit(id).unwrap().shaft_rpm,
            0.0,
            "all stop"
        );
        // Spinning up with the engines, not at once: a ship's screws follow the order
        // within about a second (Slow's 0.4
        // share in 0.4 s), so a fifth of a second in they are still on the way.
        let early = rpm_after(&mut st, id, EngineOrder::Slow, 0.2);
        let slow = rpm_after(&mut st, id, EngineOrder::Slow, 60.0);
        assert!(early > 0.0 && early < slow, "spins up: {early} then {slow}");
        let full = rpm_after(&mut st, id, EngineOrder::Full, 60.0);
        assert!(
            full > slow && full <= 100.0,
            "rises with the order: {slow} → {full}"
        );
        let stop = rpm_after(&mut st, id, EngineOrder::Stop, 60.0);
        assert_eq!(stop, 0.0, "stopped at all stop");
        let astern = rpm_after(&mut st, id, EngineOrder::FullAstern, 60.0);
        assert!(astern < 0.0, "astern turns the other way: {astern}");
        // The share of the rated revolutions, ahead and astern alike: the revolutions
        // law's share of the throttle (`physics::shafts`); the enemy hears the throttle.
        let share = Snapshot::capture(&st).unit(id).unwrap().shaft_share;
        assert!(
            (share - astern.abs() / 100.0).abs() < 1e-9,
            "{share} {astern}"
        );
        let throttle = shaft_share(&st, id);
        let law = crate::physics::shafts::revolution_share(throttle, 10.0 * crate::physics::KNOT);
        assert!((law - share).abs() < 1e-9, "{throttle} {share}");
        // Without an `eng_rpm` the rated revolutions come from the flank speed.
        let (mut st, id) = steamer(0.0);
        let derived = rpm_after(&mut st, id, EngineOrder::Flank, 120.0);
        assert!(
            (derived - 10.0 * SHIP_RPM_PER_KNOT).abs() < 1.0,
            "derived flank rpm {derived}"
        );
    }
}
