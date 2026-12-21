//! The boats' own search radar (`documentation/simulation/sensors-radar.md`, "Radar, warning
//! receivers and decoys"): a `Sensors.dat` set (`SensorType` 1) fitted by the career's tables
//! (`sensors::library`), switched on and off by the player, its beam sweeping the set's bearing
//! window once per `SweepPeriod`; a target the beam passes is seen with the set's
//! `ProbInsideArc` when its echo is in range. Contacts are held while echoes keep coming.
//! A radar that is on and working radiates: enemy warning receivers hear it
//! (`sensors::warning::emitters`). With a data set's type depths (`Tuning::pack_type_depth`,
//! the packs) the player's radar is switched off while her keel is deeper than her type's
//! depth and at the first tick after every load ([`update`]).
//!
//! The enemy's radar rule lives here too ([`enemy_rate`], [`enemy_echo`]): a set of
//! `AI_Sensors.dat` sees a target's seen area inside its band by the enemy's detection rule
//! (`super::detect`) at the observer's detection rounds. The aircraft's radar runs it
//! (`air`).

use std::sync::Arc;

use glam::DVec3;
use opensh_core::angle::{angle_diff, bearing_of};
use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use super::SURFACED_MAX_DEPTH;
use super::library::ElectronicSet;
use crate::event::{SimEvent, SimEventKind};
use crate::state::{ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// Height of the boat's radar aerial above the sea when surfaced (m): the bridge eye
/// (`sensors::BRIDGE_EYE_HEIGHT`, 5 m) plus the aerial on the bridge. *Guess.*
pub const AERIAL_HEIGHT: f64 = 6.0;
/// Radar horizon per square root of height (m per √m; 4/3 earth radius, as `air`).
pub const RADAR_HORIZON: f64 = 4120.0;
/// Visible height of a ship's echo as a share of its mast height (as the visual
/// silhouette, `sensors`). *Guess.*
pub const SHIP_ECHO_HEIGHT: f64 = 0.4;
/// Visible height of a surfaced boat (m; as `sensors`).
pub const BOAT_ECHO_HEIGHT: f64 = 2.5;
/// Echo of a snorkel head for the boats' own radar (m²). *Guess.*
pub const SNORKEL_ECHO: f64 = 0.5;
/// Echo of a raised periscope head for the boats' own radar (m²). *Guess.*
pub const PERISCOPE_ECHO: f64 = 0.1;
/// A surfaced boat's radar is swamped from this sea state (WMO; waves over the aerial).
/// *Guess* (the packs' documents: the radar goes off in high waves).
pub const SWAMP_SEA_STATE: f64 = 6.0;
/// Sweep period used when a set gives none (s; the data's common value).
pub const DEFAULT_SWEEP: f64 = 15.0;
/// Equipment slot of the radar set (`Basic.cfg`; radio room).
pub const RADAR_SLOT: u16 = 6;
/// Equipment slot of the radar aerial (bridge).
pub const AERIAL_SLOT: u16 = 3;
/// Most echoes the player's scope shows per update: the nearest held contacts
/// ([`RadarView::scope_echoes`]). The radar's contacts themselves are not limited.
/// *Reference.*
pub const SCOPE_ECHOES: usize = 10;

/// The radar family of `Sensors.cfg` and the contact keeping of `Contacts.cfg`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadarFamily {
    /// `Radar range factor`.
    pub range_factor: f64,
    /// `Radar waves factor` (`Sensors.cfg`; 0 in every set).
    pub waves: f64,
    /// `Sim.cfg [Radar] Waves factor` (stock 1.0, OAE and GWX 0.9): the global multiplier
    /// on the family's waves weight, as for the visual and acoustic sets.
    pub sim_waves: f64,
    /// `Sim.cfg [Radar] Detection time` (s; 1 in every set): the enemy's radar rule
    /// (`asw::radar`; twoteam/ai_escorts_spec_two_team.md 2.5 (A)); the boats' own radar
    /// sees by its per-sweep chance (`prob_in_beam`).
    pub detection_time: f64,
    /// `Sim.cfg [Radar] Sensitivity` (0.01 in every set): the enemy's radar rule.
    pub sensitivity: f64,
    /// `Sim.cfg [Radar] Enemy surface factor` (m²; 5.0 in every set): the enemy's radar
    /// rule's area term.
    pub surface: f64,
    /// `Radar aspect` (1: the echo follows the target's aspect fully).
    pub aspect: f64,
    /// `Radar uses crew efficiency` (stock false, the packs true).
    pub uses_crew: bool,
    /// A contact without an echo is kept this long (s; `Contacts.cfg` `Decay Time For
    /// Precise Sensor Contacts`, as the visual contacts).
    pub contact_decay: f64,
}

impl Default for RadarFamily {
    fn default() -> Self {
        Self {
            range_factor: 1.0,
            waves: 0.0,
            sim_waves: 1.0,
            detection_time: 1.0,
            sensitivity: 0.01,
            surface: 5.0,
            aspect: 1.0,
            uses_crew: false,
            contact_decay: 60.0,
        }
    }
}

impl RadarFamily {
    /// Reads `Sensors.cfg` and `Contacts.cfg` (stock defaults for what is missing).
    pub fn load(vfs: &Vfs) -> Self {
        let mut f = Self::default();
        let read = |path: &str| {
            vfs.read(path)
                .map(|b| Ini::parse(&b, Comments::Inline))
                .map_err(|e| tracing::debug!("{path}: {e}"))
                .ok()
        };
        if let Some(s) = read("data/Cfg/Sensors.cfg") {
            let p = "SensorParameters";
            let get = |k: &str| s.section(p).and_then(|s| s.get_f64(k));
            f.range_factor = get("Radar range factor").unwrap_or(f.range_factor);
            f.waves = get("Radar waves factor").unwrap_or(f.waves);
            f.aspect = get("Radar aspect").unwrap_or(f.aspect);
            f.uses_crew = s
                .section(p)
                .and_then(|s| s.get_bool("Radar uses crew efficiency"))
                .unwrap_or(f.uses_crew);
        }
        if let Some(s) = read("data/Cfg/Sim.cfg") {
            let get = |k: &str| s.section("Radar").and_then(|s| s.get_f64(k));
            f.sim_waves = get("Waves factor").unwrap_or(f.sim_waves);
            f.detection_time = get("Detection time").unwrap_or(f.detection_time);
            f.sensitivity = get("Sensitivity").unwrap_or(f.sensitivity);
            f.surface = get("Enemy surface factor").unwrap_or(f.surface);
        }
        if let Some(c) = read("data/Cfg/Contacts.cfg") {
            f.contact_decay = c
                .get("ContactSettings", "Decay Time For Precise Sensor Contacts")
                .and_then(opensh_formats::ini::parse_f64)
                .unwrap_or(f.contact_decay);
        }
        f
    }
}

/// How the beam moves.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum RadarMode {
    /// Searches the whole window once per sweep period.
    #[default]
    Sweep,
    /// Rests on one relative bearing (radians, clockwise from the bow).
    Focus {
        /// The bearing.
        bearing: f64,
    },
}

/// A radar order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RadarCommand {
    /// Switch on (true) or off.
    Power(bool),
    /// Search the whole window.
    Sweep,
    /// Rest the beam on a relative bearing (radians, clockwise from the bow).
    Focus {
        /// The bearing.
        bearing: f64,
    },
}

/// One radar contact.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct RadarTrack {
    /// The contact.
    pub target: UnitId,
    /// Its position at the last echo (exact: a radar measures range and bearing).
    pub position: DVec3,
    /// Its velocity then (m/s, horizontal).
    pub velocity: DVec3,
    /// First echo.
    pub first: Tick,
    /// Last echo.
    pub last_echo: Tick,
}

/// A radar contact as the operator reports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadarContactView {
    /// The contact.
    pub target: UnitId,
    /// True bearing from the boat (compass radians).
    pub bearing: f64,
    /// Range (m).
    pub range: f64,
    /// What it is: a radar shows ships, boats and aircraft apart only by height (the
    /// operator calls aircraft).
    pub kind: UnitKind,
    /// Seconds since the last echo.
    pub age: f64,
}

/// The radar for the HUD and map.
#[derive(Debug, Clone, PartialEq)]
pub struct RadarView {
    /// The set's name (`Sensors.dat` node).
    pub name: String,
    /// Switched on.
    pub on: bool,
    /// On and able to work (aerial above the water, set not destroyed).
    pub working: bool,
    /// The beam's relative bearing (radians, clockwise from the bow).
    pub beam: f64,
    /// Where the beam stood one tick before (radians, relative): the beam of a frame is the
    /// arc from here to [`Self::beam`] widened ahead by [`Self::beam_width`] (twoteam/
    /// behaviour_spec_two_team.md 8.6 (A)).
    pub previous_beam: f64,
    /// Beam width (radians): the set's `SweepArc`.
    pub beam_width: f64,
    /// Sweep or focus.
    pub mode: RadarMode,
    /// The set's range against the reference echo (m).
    pub max_range: f64,
    /// Bearing windows (start, length; relative radians).
    pub windows: Vec<(f64, f64)>,
    /// The aerial turns (the packs' rotating sets).
    pub revolving: bool,
    /// Held contacts, every one (the scope draws [`Self::scope_echoes`]).
    pub contacts: Vec<RadarContactView>,
    /// The weather's clutter at the set (`super::clutter`): the scope's speckle.
    pub clutter: super::clutter::Clutter,
    /// How far the sea's clutter reaches from the aerial (m, its 1/e range).
    pub clutter_range: f64,
}

impl RadarView {
    /// The echoes the scope shows this update: the [`SCOPE_ECHOES`] nearest held contacts
    /// ([`nearest_echoes`]). [`Self::contacts`] keeps every held contact.
    pub fn scope_echoes(&self) -> Vec<RadarContactView> {
        nearest_echoes(&self.contacts, SCOPE_ECHOES)
    }
}

/// The `n` nearest of `contacts`, nearer first; equal ranges by the lower unit id, so the
/// choice never depends on the order the contacts come in. Any number of contacts beyond
/// `n` is simply left out.
pub fn nearest_echoes(contacts: &[RadarContactView], n: usize) -> Vec<RadarContactView> {
    let mut sorted = contacts.to_vec();
    sorted.sort_by(|a, b| {
        a.range
            .total_cmp(&b.range)
            .then(a.target.0.cmp(&b.target.0))
    });
    sorted.truncate(n);
    sorted
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Row {
    /// The set (shared: read every tick while the row changes).
    #[serde(skip)]
    set: Option<Arc<ElectronicSet>>,
    /// A fixed forward set kept beside a rotating one (`Tuning::fixed_front_radar`); it
    /// shares the switch and the contacts, sweeping its own window.
    #[serde(skip)]
    front: Option<Arc<ElectronicSet>>,
    front_phase: f64,
    front_beam: f64,
    on: bool,
    working: bool,
    mode: RadarMode,
    phase: f64,
    beam: f64,
    /// `beam` before the last tick's move.
    previous_beam: f64,
    /// Where the beam stood before its last move (it keeps that while the beam rests): the
    /// holding mode's arc starts there ([`held`]).
    hold_from: f64,
    tracks: Vec<RadarTrack>,
}

/// The boats' radars (part of `SensorState`), one row per unit.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct RadarState {
    rows: Vec<Row>,
    /// Constants (`Sensors.cfg`, `Contacts.cfg`); set by `sensors::library::equip`.
    #[serde(skip)]
    pub family: RadarFamily,
    /// A game was loaded and [`update`] has not run since: the packs switch the player's
    /// radar off then (not saved; set by a loaded game's resets,
    /// `crate::SimState::apply_load_resets`, not by a load in step).
    #[serde(skip)]
    loaded: LoadMark,
}

/// [`RadarState::loaded`]: left out of the state's debug text (which save checks compare: it
/// is no state of the game, only the news that one was loaded).
#[derive(Clone, Copy, Default)]
struct LoadMark(bool);

impl std::fmt::Debug for LoadMark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LoadMark")
    }
}

impl RadarState {
    pub(super) fn on_spawn(&mut self, _class: &UnitClass) {
        self.rows.push(Row::default());
    }

    /// A unit taken out of the scenario for good (`SimState::release_unit`): its sets and
    /// tracks are freed (a removed unit's radar does not work, [`update`]).
    pub(super) fn release(&mut self, id: UnitId) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.set = None;
            r.front = None;
            r.tracks = Vec::new();
        }
    }

    /// Fits (or removes) a unit's radar; it starts switched off.
    pub fn set_radar(&mut self, id: UnitId, set: Option<ElectronicSet>) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            *r = Row {
                set: set.map(Arc::new),
                ..Row::default()
            };
        }
    }

    /// Fits (or removes) the fixed forward set kept beside a unit's rotating radar
    /// (`Tuning::fixed_front_radar`).
    pub fn set_front_radar(&mut self, id: UnitId, set: Option<ElectronicSet>) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.front = set.map(Arc::new);
            r.front_phase = 0.0;
        }
    }

    /// The fixed forward set beside a unit's rotating radar, if any.
    pub fn front_radar(&self, id: UnitId) -> Option<&ElectronicSet> {
        self.rows.get(id.index())?.front.as_deref()
    }

    /// A unit's radar set.
    pub fn radar(&self, id: UnitId) -> Option<&ElectronicSet> {
        self.rows.get(id.index())?.set.as_deref()
    }

    /// Where a unit's turning aerial points (relative bearing, radians clockwise from the
    /// bow): the beam of a set whose data turns it (`Revolving`); it stands where it
    /// stopped while the set is off. `None` without a revolving set.
    pub fn aerial(&self, id: UnitId) -> Option<f64> {
        let r = self.rows.get(id.index())?;
        r.set.as_ref().filter(|s| s.revolving).map(|_| r.beam)
    }

    /// A game was loaded (`SensorState::apply_load_resets`): the next [`update`] switches the
    /// player's radar off where the data set says so.
    pub(super) fn mark_loaded(&mut self) {
        self.loaded = LoadMark(true);
    }

    /// Switched on.
    pub fn is_on(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.on)
    }

    /// Switches a radar on or off (no set: nothing).
    pub fn set_on(&mut self, id: UnitId, on: bool) {
        if let Some(r) = self.rows.get_mut(id.index()).filter(|r| r.set.is_some()) {
            r.on = on;
            if !on {
                r.working = false;
            }
        }
    }

    /// The radar radiates (on and working as of the last tick): enemy receivers hear it.
    pub fn emitting(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.on && r.working)
    }

    /// Units with a radar fitted.
    pub fn fitted(&self) -> impl Iterator<Item = UnitId> + '_ {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.set.is_some())
            .map(|(i, _)| UnitId(i as u32))
    }

    /// Held contacts of a unit's radar.
    pub fn tracks(&self, id: UnitId) -> &[RadarTrack] {
        self.rows.get(id.index()).map_or(&[], |r| &r.tracks)
    }

    /// Held contacts of a unit's radar for writing (`super::terrain_mask`).
    pub(super) fn tracks_mut(&mut self, id: UnitId) -> Option<&mut Vec<RadarTrack>> {
        self.rows.get_mut(id.index()).map(|r| &mut r.tracks)
    }

    /// Whether `observer`'s radar holds `target`.
    pub fn holds(&self, observer: UnitId, target: UnitId) -> bool {
        self.tracks(observer).iter().any(|t| t.target == target)
    }
}

/// The radar's range against an echo of `area` m² (m): the set's range at its reference
/// echo `Surface`, falling with the fourth root of the area below it (radar equation),
/// × the family's range factor, × health (set
/// and aerial; crew where the data says so). The weather's clutter lowers the echo
/// (`super::clutter`) before it comes here.
pub fn radar_range(set: &ElectronicSet, family: &RadarFamily, area: f64, health: f64) -> f64 {
    if area <= 0.0 || set.max_range <= 0.0 {
        return 0.0;
    }
    let reference = set.surface.max(0.01);
    set.max_range
        * family.range_factor
        * (area / reference).powf(0.25).min(1.0)
        * health.clamp(0.0, 1.0)
}

/// The radar horizon between an aerial `aerial` m and a target `height` m above the sea.
pub fn radar_horizon(aerial: f64, height: f64) -> f64 {
    RADAR_HORIZON * (aerial.max(0.0).sqrt() + height.max(0.0).sqrt())
}

/// The echo a unit shows a radar at `from` (area m², height of its top m), if any: a
/// ship its silhouette (length or beam × [`SHIP_ECHO_HEIGHT`] × mast, blended by the
/// aspect), a surfaced boat length × [`BOAT_ECHO_HEIGHT`], a snorkelling boat
/// [`SNORKEL_ECHO`], a raised periscope head above the water [`PERISCOPE_ECHO`], an
/// aircraft its presented area at its height; props that are no contacts (buoys, icebergs:
/// `ShipParams::contact`) none.
pub fn echo(state: &SimState, t: UnitId, from: DVec3, aspect_weight: f64) -> Option<(f64, f64)> {
    let info = state.units.get(t.index())?;
    if !info.alive || !super::is_contact(&state.class_of(t).params) {
        return None;
    }
    let body = &state.bodies[t.index()];
    match (&state.class_of(t).params, info.kind) {
        (ClassParams::Aircraft(p), UnitKind::Aircraft) => {
            Some((p.presented_area(), body.position.y.max(1.0)))
        }
        (ClassParams::Ship(_), UnitKind::Ship) => {
            let dims = state.damage.hull(t)?;
            let visible = SHIP_ECHO_HEIGHT * dims.height;
            let side = dims.length * visible;
            let end = dims.beam * visible;
            let d = body.position - from;
            let los = d.x.atan2(-d.z);
            let s = (los - body.heading).sin().abs();
            let blended = end + (side - end) * s;
            let area = side + (blended - side) * aspect_weight.clamp(0.0, 1.0);
            Some((area, dims.height))
        }
        (ClassParams::Submarine(p), UnitKind::Submarine) => {
            if crate::physics::SubmarineParams::surfaced(body) {
                Some((p.ship.hull.length * BOAT_ECHO_HEIGHT, BOAT_ECHO_HEIGHT))
            } else if state.physics.snorkelling(t) {
                Some((SNORKEL_ECHO, 1.0))
            } else if p.keel_depth(body) <= p.depths.periscope
                && super::periscope::head_exposed(state, t)
            {
                Some((PERISCOPE_ECHO, 1.0))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// The health that scales the radar: set and aerial, and the radio room's crew where the
/// data's family uses crew efficiency.
fn health(state: &SimState, id: UnitId, family: &RadarFamily) -> f64 {
    let set = state.damage.equipment_health(id, RADAR_SLOT);
    let aerial = state.damage.equipment_health(id, AERIAL_SLOT);
    let crew = crate::crew::radio_set_factor(state, id, family.uses_crew);
    set.min(aerial) * crew
}

/// Where the aerial is (m above the sea), if above it: surfaced boats only (the sets'
/// `MinSensorHeight` is 1 m in every set).
fn aerial_height(state: &SimState, id: UnitId) -> Option<f64> {
    let body = &state.bodies[id.index()];
    match state.units[id.index()].kind {
        UnitKind::Submarine if body.depth() <= SURFACED_MAX_DEPTH => Some(AERIAL_HEIGHT),
        UnitKind::Ship => Some(AERIAL_HEIGHT),
        _ => None,
    }
}

/// The beam's relative bearing at sweep phase `phase` (0..1): the beam turns clockwise through
/// the set's own covered arcs at their total width per period, jumping over each dead arc
/// from one arc's end to the next arc's start and from the last arc's end back to the first
/// arc's start; an all-round set just turns round (twoteam/answers_round5_misc.md B 8.6 (A)).
pub fn beam_at(set: &ElectronicSet, phase: f64) -> f64 {
    use std::f64::consts::TAU;
    let phase = phase.rem_euclid(1.0);
    if set.all_round() || set.windows.is_empty() {
        return (phase * TAU).rem_euclid(TAU);
    }
    let total: f64 = set.windows.iter().map(|w| w.1).sum();
    let mut s = phase * total;
    for &(start, len) in &set.windows {
        if s <= len {
            return (start + s).rem_euclid(TAU);
        }
        s -= len;
    }
    let (start, len) = set.windows[set.windows.len() - 1];
    (start + len).rem_euclid(TAU)
}

/// How fast the beam turns (radians a second): the covered arcs' total width (the whole
/// circle for an all-round set) per sweep period; the holding mode turns at the same rate
/// (twoteam/answers_round5_misc.md B 8.6 (A)).
fn turn_rate(set: &ElectronicSet) -> f64 {
    let period = if set.sweep_period > 0.0 {
        set.sweep_period
    } else {
        DEFAULT_SWEEP
    };
    let total: f64 = if set.all_round() || set.windows.is_empty() {
        std::f64::consts::TAU
    } else {
        set.windows.iter().map(|w| w.1).sum()
    };
    total / period
}

/// Where the arc of a step starts: the beam's last position `previous` when the beam moved on
/// continuously to `beam` within `step` radians (clockwise), else the beam itself (it jumped
/// over a dead arc or back to the first arc's start: nothing in between is crossed).
fn step_start(previous: f64, beam: f64, step: f64) -> f64 {
    let d = (beam - previous).rem_euclid(std::f64::consts::TAU);
    if d <= 2.0 * step + 1e-9 {
        previous
    } else {
        beam
    }
}

/// Whether relative bearing `rel` lies in the beam's arc of one step from `a` to `b`: from the
/// lower end clockwise to the upper end, widened ahead (clockwise) by `width`, the set's
/// `SweepArc`; never behind (twoteam/answers_round5_misc.md B 8.6 (A): one-sided, no centred
/// window).
fn swept(a: f64, b: f64, rel: f64, width: f64) -> bool {
    let d = angle_diff(b, a);
    let (from, len) = if d >= 0.0 { (a, d) } else { (b, -d) };
    (rel - from).rem_euclid(std::f64::consts::TAU) <= len + width
}

/// Whether relative bearing `rel` lies in the holding mode's arc: always clockwise from `from`,
/// where the beam stood before its last move, to `width` (the set's `SweepArc`) beyond `now`
/// (twoteam/answers_round7_misc_water.md r5misc B 8.6 (A)). After a clockwise move that is the
/// move widened ahead; after a counter-clockwise step smaller than `width` the arc is `width`
/// less the step, clockwise of the old place (the bearings just passed over are not covered);
/// after a larger one it runs almost the whole way round, leaving a gap of the step less
/// `width` just counter-clockwise of the old place. At rest the last move's arc stays.
fn held(from: f64, now: f64, rel: f64, width: f64) -> bool {
    use std::f64::consts::TAU;
    (rel - from).rem_euclid(TAU) <= (now + width - from).rem_euclid(TAU)
}

/// Applies a radar order.
pub fn apply(state: &mut SimState, unit: UnitId, command: RadarCommand) {
    let Some(row) = state.sensors.radar.rows.get_mut(unit.index()) else {
        return;
    };
    let Some(set) = row.set.as_ref() else {
        return;
    };
    match command {
        RadarCommand::Power(on) => {
            row.on = on;
            if !on {
                row.working = false;
            }
        }
        RadarCommand::Sweep => row.mode = RadarMode::Sweep,
        RadarCommand::Focus { bearing } => {
            // A bearing outside the windows rests on the nearest edge.
            let rel = bearing.rem_euclid(std::f64::consts::TAU);
            let rel = if set.covers(rel) {
                rel
            } else {
                set.windows
                    .iter()
                    .flat_map(|&(s, l)| [s, s + l])
                    .min_by(|a, b| {
                        angle_diff(rel, *a)
                            .abs()
                            .total_cmp(&angle_diff(rel, *b).abs())
                    })
                    .unwrap_or(rel)
                    .rem_euclid(std::f64::consts::TAU)
            };
            row.mode = RadarMode::Focus { bearing: rel };
        }
    }
}

/// Runs every radar (in `sensors::update`).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let family = state.sensors.radar.family;
    let resume = state.tuning.radar_resumes_after_waves;
    let LoadMark(loaded) = std::mem::take(&mut state.sensors.radar.loaded);
    for i in 0..state.sensors.radar.rows.len().min(state.units.len()) {
        let id = UnitId(i as u32);
        let Some(set) = state.sensors.radar.rows[i].set.clone() else {
            continue;
        };
        if pack_switches_off(state, id, loaded) {
            let row = &mut state.sensors.radar.rows[i];
            row.on = false;
            row.working = false;
        }
        let decay = family.contact_decay.max(2.0 * set.sweep_period);
        let alive = state.units[i].alive;
        let aerial = aerial_height(state, id).filter(|h| *h >= set.sensor_heights.0);
        let hp = health(state, id, &family);
        // The sea and the clutter where the set is (`weather::local_sea`, the weather's
        // fronts).
        let at = state.bodies[i].position;
        let sea = crate::weather::local_sea::unit_sea_state(state, id)
            .unwrap_or(state.sensors.environment.sea_state);
        let waves = (1.0 - 0.5 * family.sim_waves * family.waves * (sea / 9.0)).clamp(0.0, 1.0);
        let clutter = super::clutter::at_unit(state, id, at);
        // High waves over a surfaced boat's aerial: the set goes off; it stays off until
        // ordered on again, unless the data set brings it back when the waves pass.
        let swamped = state.units[i].kind == UnitKind::Submarine
            && aerial.is_some()
            && sea >= SWAMP_SEA_STATE;
        let row = &mut state.sensors.radar.rows[i];
        if swamped && !resume {
            row.on = false;
        }
        row.working = row.on && alive && aerial.is_some() && hp > 0.0 && !swamped;
        if !row.working {
            row.tracks
                .retain(|k| alive && (tick.0.saturating_sub(k.last_echo.0)) as f64 * DT <= decay);
            continue;
        }
        let aerial = aerial.unwrap_or(AERIAL_HEIGHT);
        let (previous, beam, focus, front) = move_beams(row, &set);
        let body = state.bodies[i];
        let look = Look {
            aerial,
            hp,
            clutter,
            waves,
        };
        let mut echoes = scan(state, id, &set, (previous, beam), focus, &look);
        if let Some((f, before, now)) = front {
            for e in scan(state, id, &f, (before, now), false, &look) {
                if !echoes.iter().any(|x| x.0 == e.0) {
                    echoes.push(e);
                }
            }
        }
        let row = &mut state.sensors.radar.rows[i];
        note_echoes(row, &state.units, (id, body.position), echoes, tick, events);
        let units = &state.units;
        state.sensors.radar.rows[i].tracks.retain(|k| {
            units.get(k.target.index()).is_some_and(|u| u.alive)
                && (tick.0.saturating_sub(k.last_echo.0)) as f64 * DT <= decay
        });
    }
}

/// The packs' rule for the player's boat (with the data set's type depths,
/// `Tuning::type_depth`; the type the crew layout's): her radar goes off while her keel is
/// deeper than her type's depth, and at the first tick after a load (`loaded`). Ordered on
/// again it works once she is at or above that depth (and surfaced, [`aerial_height`]).
/// Other units and stock: never.
fn pack_switches_off(state: &SimState, id: UnitId, loaded: bool) -> bool {
    if !state.units[id.index()].player {
        return false;
    }
    let Some(depth) = state
        .tuning
        .type_depth(crate::supplies::boat_type(state, id))
    else {
        return false;
    };
    if loaded {
        return true;
    }
    match &state.class_of(id).params {
        ClassParams::Submarine(p) => p.keel_depth(&state.bodies[id.index()]) > depth,
        _ => false,
    }
}

/// A fixed forward set and its beam before and now ([`move_beams`]).
type FrontBeam = (Arc<ElectronicSet>, f64, f64);

/// [`update`], a working radar: moves its beam (sweeping, or turning to and resting on its
/// focus bearing, the holding mode, which looks every tick like the sweep: twoteam/
/// answers_round7_misc_water.md r5misc B 8.6 (A)) and a fixed forward set's beside it; the
/// arc's start (the step's start sweeping, where the beam stood before its last move holding)
/// and the beam now, whether it is in the holding mode, and the forward set with its beam
/// before and now.
fn move_beams(row: &mut Row, set: &ElectronicSet) -> (f64, f64, bool, Option<FrontBeam>) {
    // Move the beam.
    let period = if set.sweep_period > 0.0 {
        set.sweep_period
    } else {
        DEFAULT_SWEEP
    };
    let before = row.beam;
    let rate = turn_rate(set);
    let beam = match row.mode {
        RadarMode::Sweep => {
            row.phase = (row.phase + DT / period).rem_euclid(1.0);
            beam_at(set, row.phase)
        }
        RadarMode::Focus { bearing } => {
            // Turns the shorter way to the bearing at the sweep rate and rests there (the
            // set's ability to turn to a bearing; at the player's station the direction
            // handle moves it, A?).
            let left = angle_diff(bearing, before);
            if left.abs() <= rate * DT {
                bearing
            } else {
                (before + left.signum() * rate * DT).rem_euclid(std::f64::consts::TAU)
            }
        }
    };
    let previous = match row.mode {
        RadarMode::Sweep => step_start(before, beam, 1.5 * rate * DT),
        RadarMode::Focus { .. } => before,
    };
    row.previous_beam = previous;
    if angle_diff(beam, before).abs() > 1e-12 {
        row.hold_from = previous;
    }
    row.beam = beam;
    let focus = matches!(row.mode, RadarMode::Focus { .. });
    let previous = if focus { row.hold_from } else { previous };
    // A fixed forward set beside it sweeps its own window at its own period.
    let front = row.front.clone().map(|f| {
        let period = if f.sweep_period > 0.0 {
            f.sweep_period
        } else {
            DEFAULT_SWEEP
        };
        let before = row.front_beam;
        row.front_phase = (row.front_phase + DT / period).rem_euclid(1.0);
        row.front_beam = beam_at(&f, row.front_phase);
        let from = step_start(before, row.front_beam, 1.5 * turn_rate(&f) * DT);
        (f, from, row.front_beam)
    });
    (previous, beam, focus, front)
}

/// [`update`], the echoes of a scan: each refreshes its track, or starts one with a
/// `RadarContact` (`(id, from)`: the observer and where it is).
fn note_echoes(
    row: &mut Row,
    units: &[crate::state::UnitInfo],
    (id, from): (UnitId, DVec3),
    echoes: Vec<(UnitId, DVec3, DVec3)>,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    for (t, position, velocity) in echoes {
        match row.tracks.iter_mut().find(|k| k.target == t) {
            Some(k) => {
                k.position = position;
                k.velocity = velocity;
                k.last_echo = tick;
            }
            None => {
                row.tracks.push(RadarTrack {
                    target: t,
                    position,
                    velocity,
                    first: tick,
                    last_echo: tick,
                });
                let d = position - from;
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::RadarContact {
                        observer: id,
                        contact: RadarContactView {
                            target: t,
                            bearing: bearing_of(d),
                            range: d.x.hypot(d.z),
                            kind: units[t.index()].kind,
                            age: 0.0,
                        },
                    },
                });
            }
        }
    }
}

/// What a radar scan needs of its boat this tick.
struct Look {
    aerial: f64,
    hp: f64,
    clutter: super::clutter::Clutter,
    waves: f64,
}

/// The echoes one set of `id` gets this tick: targets in its window, passed by the beam
/// (`beams`: the arc's start and the beam now; in the holding mode `focus` the arc of
/// [`held`]) and in reach, each seen with the set's chance (target, position, velocity).
fn scan(
    state: &SimState,
    id: UnitId,
    set: &ElectronicSet,
    beams: (f64, f64),
    focus: bool,
    look: &Look,
) -> Vec<(UnitId, DVec3, DVec3)> {
    let family = state.sensors.radar.family;
    let tick = state.tick;
    let (previous, beam) = beams;
    let width = set.beam.max(1e-3);
    let body = state.bodies[id.index()];
    let mut echoes: Vec<(UnitId, DVec3, DVec3)> = Vec::new();
    for t in state.live_ids() {
        if t == id {
            continue;
        }
        let ti = &state.units[t.index()];
        if !ti.alive || ti.kind == UnitKind::Torpedo {
            continue;
        }
        let tb = &state.bodies[t.index()];
        let d = tb.position - body.position;
        let range = d.x.hypot(d.z);
        if range > set.max_range * family.range_factor {
            continue;
        }
        let rel = angle_diff(d.x.atan2(-d.z), body.heading).rem_euclid(std::f64::consts::TAU);
        if !set.covers(rel) {
            continue;
        }
        // The holding mode looks every tick over its arc from where the beam stood before its
        // last move; a sweeping beam over its step's arc.
        let in_beam = if focus {
            held(previous, beam, rel, width)
        } else {
            swept(previous, beam, rel, width)
        };
        if !in_beam {
            continue;
        }
        let Some((area, height)) = echo(state, t, body.position, family.aspect) else {
            continue;
        };
        // The boats' own sets work on metre waves (`warning::Band`).
        let band = super::warning::Band::Metre;
        let area = look.clutter.through(band, area, range, look.aerial);
        let reach = (radar_range(set, &family, area, look.hp)
            * look.clutter.range_factor(band)
            * look.waves)
            .min(radar_horizon(look.aerial, height));
        if range > reach {
            continue;
        }
        let draw = crate::rng::unit_random(
            state.seed,
            tick,
            t,
            crate::rng::Stream::RadarBeam.salt() ^ u64::from(id.0),
        );
        if draw < set.prob_in_beam.clamp(0.0, 1.0) {
            echoes.push((t, tb.position, tb.forward() * tb.speed));
        }
    }
    echoes
}

/// The radar of a unit for the HUD and the map.
pub fn view(state: &SimState, id: UnitId) -> Option<RadarView> {
    let row = state.sensors.radar.rows.get(id.index())?;
    let set = row.set.as_ref()?;
    let from = state.bodies[id.index()].position;
    Some(RadarView {
        name: set.name.clone(),
        on: row.on,
        working: row.working,
        beam: row.beam,
        previous_beam: row.previous_beam,
        beam_width: set.beam,
        mode: row.mode,
        max_range: set.max_range * state.sensors.radar.family.range_factor,
        windows: set.windows.clone(),
        revolving: set.revolving,
        clutter: super::clutter::at_unit(state, id, from),
        clutter_range: super::clutter::Clutter::sea_range(
            aerial_height(state, id).unwrap_or(AERIAL_HEIGHT),
        ),
        contacts: row
            .tracks
            .iter()
            .map(|k| {
                let d = k.position - from;
                RadarContactView {
                    target: k.target,
                    bearing: bearing_of(d),
                    range: d.x.hypot(d.z),
                    kind: state.units[k.target.index()].kind,
                    age: (state.tick.0.saturating_sub(k.last_echo.0)) as f64 * DT,
                }
            })
            .collect(),
    })
}

/// What one enemy radar has of one target in a round ([`enemy_rate`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnemyRadarLook {
    /// Horizontal distance from the aerial (m).
    pub range: f64,
    /// The target's seen area inside the set's band, after the weather's clutter (m²;
    /// [`enemy_echo`], `super::clutter::Clutter::through`).
    pub area: f64,
    /// The sea figure at the observer (m; `super::detect::wave_figure`).
    pub waves: f64,
    /// The weather clutter's range factor on the strength
    /// (`super::clutter::Clutter::range_factor`; 1 without clutter).
    pub clutter: f64,
}

/// The enemy radar's rate (per second) on one target (twoteam/ai_escorts_spec_two_team.md
/// 2.2–2.5 (A)): within the set's `MaxRange`, no radar horizon, with only the area beyond its
/// `MinSurface` counting (none at or below it); the strength by the enemy's detection rule
/// (`super::detect::ai_strength`: the distance fall-off over the set's range, the `Sim.cfg
/// [Radar]` `Waves factor` and `Enemy surface factor` terms) times the clutter's range factor,
/// rescaled by the `[Radar]` `Sensitivity` over its `Detection time`
/// (`super::detect::ai_rate`). A round's chance and the ×200 for a held contact are
/// `super::detect::look_chance`'s.
pub fn enemy_rate(family: &RadarFamily, set: &crate::air::RadarSet, look: &EnemyRadarLook) -> f64 {
    use super::detect::{AiKeys, AiLook, ai_rate, ai_strength};
    let in_reach = look.range <= set.max_range && look.area > set.min_surface;
    if !in_reach {
        return 0.0;
    }
    let keys = AiKeys {
        detection_time: family.detection_time,
        sensitivity: family.sensitivity,
        waves: family.sim_waves,
        surface: family.surface,
        ..Default::default()
    };
    let ai = AiLook {
        distance: look.range,
        band: (0.0, set.max_range),
        visibility: f64::INFINITY,
        light: 1.0,
        waves: look.waves,
        area: look.area,
        min_surface: set.min_surface,
        target_speed: 0.0,
        own_speed: 0.0,
        noise: 1.0,
    };
    let s = keys.sensitivity;
    ai_rate(
        ai_strength(&keys, s, &ai) * look.clutter.max(0.0),
        s,
        keys.detection_time,
    )
}

/// The seen area (m²) unit `t` shows an enemy radar at `from` whose band starts `low` m above
/// the sea, if any (twoteam/ai_escorts_spec_two_team.md 2.4, 2.14 (A)): a ship always, a boat
/// surfaced or at periscope depth with a raised mast above the water; the area is the eyes'
/// (`super::seen_area`: hull side, end and deck by the angle off her bow, the tower, the raised
/// masts, each inside the band). Other units show none.
pub fn enemy_echo(state: &SimState, t: UnitId, from: DVec3, low: f64) -> Option<f64> {
    let info = state.units.get(t.index())?;
    if !info.alive || !super::is_contact(&state.class_of(t).params) {
        return None;
    }
    let shows = match (&state.class_of(t).params, info.kind) {
        (ClassParams::Ship(_), UnitKind::Ship) => true,
        (ClassParams::Submarine(p), UnitKind::Submarine) => {
            let body = &state.bodies[t.index()];
            crate::physics::SubmarineParams::surfaced(body)
                || (p.keel_depth(body) <= p.depths.periscope
                    && super::periscope::exposure(state, t).is_some())
        }
        _ => false,
    };
    if !shows {
        return None;
    }
    let area = super::seen_area(state, t, from, low);
    (area > 0.0).then_some(area)
}

/// The lower edge of an enemy radar set's band (m above the sea): its record's `MinHeight`
/// (`AI_Sensors.dat`, at least 0; `asw::AswLibrary::radar_low`), 0 when the library has
/// none for it.
pub fn enemy_band_low(state: &SimState, set: &crate::air::RadarSet) -> f64 {
    state
        .asw
        .library
        .as_ref()
        .and_then(|l| l.radar_low.get(&set.name.to_ascii_lowercase()).copied())
        .unwrap_or(0.0)
}

impl Default for RadarTrack {
    fn default() -> Self {
        Self {
            target: UnitId(0),
            position: DVec3::ZERO,
            velocity: DVec3::ZERO,
            first: Tick(0),
            last_echo: Tick(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_follows_the_echo() {
        let set = ElectronicSet::stock_gema();
        let f = RadarFamily::default();
        // At or above the reference echo: the full range.
        assert!((radar_range(&set, &f, 400.0, 1.0) - 7500.0).abs() < 1e-6);
        assert!((radar_range(&set, &f, 40.0, 1.0) - 7500.0).abs() < 1e-6);
        // A sixteenth of it: half the range; a broken set sees nothing.
        assert!((radar_range(&set, &f, 2.5, 1.0) - 3750.0).abs() < 1e-6);
        assert_eq!(radar_range(&set, &f, 400.0, 0.0), 0.0);
        // The horizon from the bridge to a 2.5 m hull.
        assert!((radar_horizon(6.0, 2.5) - 4120.0 * (6f64.sqrt() + 2.5f64.sqrt())).abs() < 1e-6);
    }

    #[test]
    fn beam_sweeps_the_window() {
        let gema = ElectronicSet::stock_gema();
        // Clockwise across −20..20 degrees, then back to the start (no forth and back).
        let start = beam_at(&gema, 0.0);
        let mid = beam_at(&gema, 0.5);
        assert!((angle_diff(start, -20f64.to_radians())).abs() < 1e-9);
        assert!(angle_diff(mid, 0.0).abs() < 1e-9);
        assert!(angle_diff(beam_at(&gema, 0.999), 20f64.to_radians()).abs() < 0.01);
        // Two arcs: the beam jumps over the dead arc between them.
        let two = ElectronicSet {
            windows: vec![(0.0, 1.0), (3.0, 1.0)],
            ..ElectronicSet::stock_gema()
        };
        assert!((beam_at(&two, 0.49) - 0.98).abs() < 1e-9);
        assert!((beam_at(&two, 0.51) - 3.02).abs() < 1e-9);
        assert!((step_start(0.98, 3.02, 0.05) - 3.02).abs() < 1e-12);
        assert!((step_start(0.5, 0.52, 0.05) - 0.5).abs() < 1e-12);
        for k in 0..100 {
            assert!(gema.covers(beam_at(&gema, k as f64 / 100.0)));
        }
        let round = ElectronicSet {
            windows: vec![(0.0, std::f64::consts::TAU)],
            ..ElectronicSet::stock_gema()
        };
        assert!((beam_at(&round, 0.25) - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    }

    #[test]
    fn the_fixed_front_sweep_round_trips() {
        let mut r = RadarState::default();
        r.rows.resize(1, Row::default());
        r.set_radar(UnitId(0), Some(ElectronicSet::stock_gema()));
        r.set_front_radar(UnitId(0), Some(ElectronicSet::stock_gema()));
        r.rows[0].front_phase = 0.375;
        r.rows[0].front_beam = -0.25;
        let saved = opensh_save::to_value(&r);
        let mut back = r.clone();
        back.rows[0].front_phase = 0.0;
        back.rows[0].front_beam = 0.0;
        opensh_save::load_into(&mut back, &saved).unwrap();
        assert_eq!(back.rows[0].front_phase, 0.375);
        assert_eq!(back.rows[0].front_beam, -0.25);
    }

    #[test]
    fn only_a_revolving_set_has_a_turning_aerial() {
        let mut r = RadarState::default();
        r.rows.resize(2, Row::default());
        r.set_radar(UnitId(0), Some(ElectronicSet::stock_gema()));
        let rotating = ElectronicSet {
            revolving: true,
            ..ElectronicSet::stock_gema()
        };
        r.set_radar(UnitId(1), Some(rotating));
        r.rows[1].beam = 1.25;
        assert_eq!(r.aerial(UnitId(0)), None);
        // It stands where the beam is, on or off.
        assert_eq!(r.aerial(UnitId(1)), Some(1.25));
        assert_eq!(r.aerial(UnitId(2)), None);
    }

    #[test]
    fn swept_is_one_sided_ahead_and_wraps() {
        let a = 355f64.to_radians();
        let b = 5f64.to_radians();
        let w = 2.5f64.to_radians();
        assert!(swept(a, b, 0.0, 0.0));
        assert!(!swept(a, b, 10f64.to_radians(), 0.0));
        // Widened ahead (clockwise) only: 7 degrees is inside, 352 behind the start is not.
        assert!(swept(a, b, 7f64.to_radians(), w));
        assert!(!swept(a, b, 352f64.to_radians(), w));
        // A resting beam covers its sweep arc clockwise from its bearing.
        assert!(swept(b, b, 7f64.to_radians(), w) && !swept(b, b, 3f64.to_radians(), w));
        // Turning counter-clockwise covers the same bearings widened ahead of the upper end.
        assert!(swept(b, a, 0.0, 0.0) && swept(b, a, 7f64.to_radians(), w));
    }

    fn echo_at(target: u32, range: f64) -> RadarContactView {
        RadarContactView {
            target: UnitId(target),
            bearing: 0.1 * f64::from(target),
            range,
            kind: UnitKind::Ship,
            age: 0.0,
        }
    }

    #[test]
    fn the_scope_shows_the_ten_nearest_of_fourteen_echoes() {
        // Fourteen echoes in no order, 500 m apart: the scope shows the ten nearest, nearer
        // first; the four farthest are simply left out.
        let ranges = [
            6000.0, 500.0, 7000.0, 2500.0, 1000.0, 4500.0, 3000.0, 6500.0, 1500.0, 5500.0, 4000.0,
            2000.0, 5000.0, 3500.0,
        ];
        let contacts: Vec<_> = ranges
            .iter()
            .enumerate()
            .map(|(i, &r)| echo_at(i as u32 + 1, r))
            .collect();
        let view = RadarView {
            name: String::new(),
            on: true,
            working: true,
            beam: 0.0,
            previous_beam: 0.0,
            beam_width: 0.1,
            mode: RadarMode::Sweep,
            max_range: 10_000.0,
            windows: Vec::new(),
            revolving: true,
            contacts,
            clutter: super::super::clutter::Clutter::NONE,
            clutter_range: 0.0,
        };
        let shown = view.scope_echoes();
        assert_eq!(SCOPE_ECHOES, 10);
        assert_eq!(shown.len(), 10);
        let got: Vec<f64> = shown.iter().map(|e| e.range).collect();
        let want: Vec<f64> = (1..=10).map(|k| 500.0 * f64::from(k)).collect();
        assert_eq!(got, want);
        // The radar's contacts stay whole.
        assert_eq!(view.contacts.len(), 14);
        // Fewer than ten: all of them.
        assert_eq!(nearest_echoes(&view.contacts[..3], SCOPE_ECHOES).len(), 3);
    }

    #[test]
    fn equal_ranges_on_the_scope_go_by_unit_id_whatever_the_order() {
        // Nine near echoes, then three sharing the tenth place's range: the lowest unit id
        // takes it, and the same one in any order of the list.
        let mut contacts: Vec<_> = (1..=9).map(|k| echo_at(k, 100.0 * f64::from(k))).collect();
        contacts.extend([
            echo_at(30, 2000.0),
            echo_at(12, 2000.0),
            echo_at(21, 2000.0),
        ]);
        let shown = nearest_echoes(&contacts, SCOPE_ECHOES);
        assert_eq!(shown.len(), 10);
        assert_eq!(shown[9].target, UnitId(12));
        contacts.reverse();
        let again = nearest_echoes(&contacts, SCOPE_ECHOES);
        assert_eq!(shown, again);
        // Two at the same range among the nearest: the lower id first.
        let pair = nearest_echoes(&[echo_at(8, 700.0), echo_at(3, 700.0)], SCOPE_ECHOES);
        assert_eq!(
            pair.iter().map(|e| e.target).collect::<Vec<_>>(),
            [UnitId(3), UnitId(8)]
        );
    }

    #[test]
    fn the_holding_arc_runs_clockwise_from_before_the_last_move() {
        let d = |x: f64| x.to_radians();
        let w = d(10.0);
        // At rest (no move yet): the arc clockwise from the bearing.
        assert!(held(d(30.0), d(30.0), d(35.0), w) && !held(d(30.0), d(30.0), d(25.0), w));
        // A clockwise move of 5 degrees: from the old place to 10 beyond the new.
        assert!(held(d(30.0), d(35.0), d(44.0), w) && !held(d(30.0), d(35.0), d(46.0), w));
        // Counter-clockwise by 4 (smaller than the arc): 6 degrees clockwise of the old place;
        // the bearings just passed over are not covered.
        assert!(held(d(30.0), d(26.0), d(35.0), w) && !held(d(30.0), d(26.0), d(37.0), w));
        assert!(!held(d(30.0), d(26.0), d(28.0), w));
        // Counter-clockwise by 25 (larger): almost round, a 15-degree gap just
        // counter-clockwise of the old place.
        assert!(held(d(30.0), d(5.0), d(200.0), w) && held(d(30.0), d(5.0), d(14.0), w));
        assert!(!held(d(30.0), d(5.0), d(20.0), w));
    }
}
