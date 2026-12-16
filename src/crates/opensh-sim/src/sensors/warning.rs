//! Radar warning receivers (`documentation/simulation/sensors-radar.md`, "Radar, warning
//! receivers and decoys"): a `Sensors.dat` set (`SensorType` 4: Metox, Borkum, Naxos, Tunis and the
//! packs' others) hears the radars of hostile units — escorts' dated sets, aircraft's,
//! a boat's own radar when it is on — within its `MaxRange` and the radio horizon, if it
//! covers the radar's band, once per `SweepPeriod`. The data has no band: a radar's band
//! comes from its `MinSurface` class, a receiver's from its name (the data's own set
//! descriptions; see [`receiver_bands`]).

use glam::DVec3;
use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use super::SURFACED_MAX_DEPTH;
use super::library::{ElectronicSet, ElectronicsLibrary};
use crate::air::RadarSet;
use crate::event::{SimEvent, SimEventKind};
use crate::sensors::acoustic::hostile;
use crate::state::{ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// Height of the receiver's aerial above the sea when surfaced (m; the radar's,
/// `radar::AERIAL_HEIGHT`). *Guess.*
pub const AERIAL_HEIGHT: f64 = super::radar::AERIAL_HEIGHT;
/// Height of a snorkel head's receiver above the sea (m). *Guess.*
pub const SNORKEL_AERIAL_HEIGHT: f64 = 1.0;
/// Escort aerial height as a share of the mast (as `asw::radar`). *Guess.*
const ESCORT_AERIAL_SHARE: f64 = 0.8;
/// Escort aerial height without a mast in the data (m; as `asw::radar`). *Guess.*
const ESCORT_DEFAULT_AERIAL: f64 = 15.0;
/// A new signal is reported at most this often (s) once one is held. *Guess.*
pub const REPORT_INTERVAL: f64 = 60.0;
/// A rise of the strongest signal by this much (0..1) since the last report reads as
/// "growing stronger" (and a fall as weaker). *Guess.*
pub const TREND_STEP: f64 = 0.05;
/// Scan period used when a set gives none (s).
pub const DEFAULT_SCAN: f64 = 15.0;
/// Equipment slot of the warning receiver (`Basic.cfg`; bridge).
pub const RECEIVER_SLOT: u16 = 40;

/// A radar's wave band in OpenSH's three classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Band {
    #[default]
    /// Metre waves (about 0.5–3 m): ASV I/II, Type 286/290, the American SC, the
    /// boats' own sets (82 cm, 55 cm; `notes/history/uboat-equipment.md`).
    Metre,
    /// About 10 cm: ASV III, Type 271–277, SG.
    TenCentimetre,
    /// About 3 cm: ASV VII, Type 268, SS.
    ThreeCentimetre,
}

impl Band {
    /// Every band.
    pub const ALL: [Band; 3] = [Band::Metre, Band::TenCentimetre, Band::ThreeCentimetre];

    /// The band of an enemy radar set from its smallest echo (`MinSurface`, *data*): the
    /// data's three classes 1.5 / 0.3 / 0.03 m² match the sets' bands where history gives
    /// them (ASV I/II 1.5 m waves and 1.5 m²; ASV III and Type 271 about 10 cm and 0.3 m²;
    /// `notes/history/aircraft.md`, `convoy-escort-practice.md`). 0 (the generic
    /// `AI_Radar`) counts as metre waves *(guess)*.
    pub fn of_enemy_set(set: &RadarSet) -> Band {
        match set.min_surface {
            s if s <= 0.0 || s >= 1.0 => Band::Metre,
            s if s >= 0.1 => Band::TenCentimetre,
            _ => Band::ThreeCentimetre,
        }
    }
}

/// The bands a receiver hears, by its set name: Metox metre waves (history: about 1.5 m,
/// `notes/history/uboat-equipment.md`); Borkum metre waves (the data's description: 3 to
/// 0.75 m); Naxos 10 cm (the description: 9–12 cm; history: it could not hear 3 cm);
/// Tunis 3 cm (the description) and 10 cm *(guess: the description names only its new
/// band)*. Others (the packs' snorkel receivers, FuMB 37, GWX's receiver named after a
/// radar): every band *(guess)*.
pub fn receiver_bands(name: &str) -> Vec<Band> {
    let n = name.to_ascii_lowercase();
    if n.contains("metox") || n.contains("borkum") {
        vec![Band::Metre]
    } else if n.contains("naxos") {
        vec![Band::TenCentimetre]
    } else if n.contains("tunis") {
        vec![Band::TenCentimetre, Band::ThreeCentimetre]
    } else {
        Band::ALL.to_vec()
    }
}

/// Whether a receiver is a snorkel head's (works while snorkelling, not surfaced only):
/// the packs' `..._RWR` snorkel sets and FuMB 37 *(reading from the names)*.
pub fn on_snorkel(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("snk") || n.contains("schnorchel") || n.contains("fumb37")
}

/// The warning family of `Sensors.cfg`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarningFamily {
    /// `Radar Warning range factor`.
    pub range_factor: f64,
    /// A signal not heard for this long is dropped (s; `Radar Warning decay time`).
    pub decay: f64,
    /// `Radar Warning uses crew efficiency` (true in every set).
    pub uses_crew: bool,
}

impl Default for WarningFamily {
    fn default() -> Self {
        Self {
            range_factor: 1.0,
            decay: 30.0,
            uses_crew: true,
        }
    }
}

impl WarningFamily {
    /// Reads `Sensors.cfg` (stock defaults for what is missing).
    pub fn load(vfs: &Vfs, _lib: &ElectronicsLibrary) -> Self {
        let mut f = Self::default();
        if let Ok(b) = vfs.read("data/Cfg/Sensors.cfg") {
            let ini = Ini::parse(&b, Comments::Inline);
            if let Some(s) = ini.section("SensorParameters") {
                f.range_factor = s
                    .get_f64("Radar Warning range factor")
                    .unwrap_or(f.range_factor);
                f.decay = s.get_f64("Radar Warning decay time").unwrap_or(f.decay);
                f.uses_crew = s
                    .get_bool("Radar Warning uses crew efficiency")
                    .unwrap_or(f.uses_crew);
            }
        }
        f
    }
}

/// A radar transmitting this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Emitter {
    /// The unit.
    pub unit: UnitId,
    /// Its aerial (mission frame).
    pub position: DVec3,
    /// Aerial height above the sea (m).
    pub height: f64,
    /// Band.
    pub band: Band,
}

/// One radar heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Signal {
    /// The transmitting unit.
    pub emitter: UnitId,
    /// Its band.
    pub band: Band,
    /// Where it was when last heard.
    pub position: DVec3,
    /// First heard.
    pub first: Tick,
    /// Last heard.
    pub last: Tick,
}

/// How the signals changed since the last scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SignalTrend {
    /// First heard (none held before).
    #[default]
    New,
    /// Growing stronger.
    Stronger,
    /// About the same.
    Steady,
    /// Growing weaker.
    Weaker,
}

/// What the radio man reports: radar is out there and roughly whether it is growing
/// stronger. No bearing: a receiver of these sets gives none usable (the observer,
/// 2026-12-13).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadarSignalView {
    /// Signals held.
    pub signals: usize,
    /// The strongest, 0..1: 1 close by, 0 at the receiver's range (shown as a level, not
    /// a range).
    pub strength: f64,
    /// Trend of the strongest since the last report.
    pub trend: SignalTrend,
}

/// The receiver for the HUD.
#[derive(Debug, Clone, PartialEq)]
pub struct WarningView {
    /// The set's name.
    pub name: String,
    /// Switched on.
    pub on: bool,
    /// On and able to hear (aerial above the water, set not destroyed).
    pub working: bool,
    /// Bands heard.
    pub bands: Vec<Band>,
    /// Range (m).
    pub range: f64,
    /// What is heard now (`None`: nothing).
    pub heard: Option<RadarSignalView>,
}

#[derive(Debug, Clone, Default)]
struct Row {
    set: Option<ElectronicSet>,
    /// The main set's bands ([`receiver_bands`], resolved when fitted).
    bands: Vec<Band>,
    /// The main set works on the snorkel ([`on_snorkel`], resolved when fitted).
    set_on_snorkel: bool,
    /// The snorkel head's receiver fitted with the snorkel ([`WarningState::set_snorkel_receiver`]);
    /// it listens in place of a set that does not work on the snorkel.
    snorkel: Option<ElectronicSet>,
    /// The snorkel head's set's bands and whether it works on the snorkel (resolved when
    /// fitted).
    snorkel_bands: Vec<Band>,
    snorkel_on_snorkel: bool,
    on: bool,
    working: bool,
    signals: Vec<Signal>,
    last_report: Option<Tick>,
    /// Strength of the strongest signal at the last scan (0 = none).
    strength: f64,
    /// Strength the trend is measured from: at the last report, or the lowest since.
    reference: f64,
    trend: SignalTrend,
}

/// The warning receivers (part of `SensorState`), one row per unit.
#[derive(Debug, Clone, Default)]
pub struct WarningState {
    rows: Vec<Row>,
    /// Constants (`Sensors.cfg`); set by `sensors::library::equip`.
    pub family: WarningFamily,
    /// Scenario date `YYYYMMDD` the snorkel receivers are fitted for (set by
    /// `sensors::library::equip`; 0: none fitted).
    pub date: u32,
}

impl WarningState {
    pub(super) fn on_spawn(&mut self, _class: &UnitClass) {
        self.rows.push(Row::default());
    }

    /// A unit taken out of the scenario for good (`SimState::release_unit`): its sets,
    /// bands and signals are freed (a removed unit's receiver does not work, [`update`]).
    pub(super) fn release(&mut self, id: UnitId) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.set = None;
            r.bands = Vec::new();
            r.snorkel = None;
            r.snorkel_bands = Vec::new();
            r.signals = Vec::new();
        }
    }

    /// Fits (or removes) a unit's receiver; it starts switched on.
    pub fn set_receiver(&mut self, id: UnitId, set: Option<ElectronicSet>) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            let bands = set
                .as_ref()
                .map(|s| receiver_bands(&s.name))
                .unwrap_or_default();
            *r = Row {
                on: set.is_some(),
                set_on_snorkel: set.as_ref().is_some_and(|s| on_snorkel(&s.name)),
                set,
                bands,
                ..Row::default()
            };
        }
    }

    /// Fits (or removes) the snorkel head's receiver that comes with the snorkel
    /// (`library::fit_snorkel_receiver`); it shares the switch with the main set and
    /// listens while the boat snorkels when the main set does not work there. A boat with
    /// no main set gets the switch on.
    pub fn set_snorkel_receiver(&mut self, id: UnitId, set: Option<ElectronicSet>) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            if r.set.is_none() && set.is_some() {
                r.on = true;
            }
            r.snorkel_bands = set
                .as_ref()
                .map(|s| receiver_bands(&s.name))
                .unwrap_or_default();
            r.snorkel_on_snorkel = set.as_ref().is_some_and(|s| on_snorkel(&s.name));
            r.snorkel = set;
        }
    }

    /// A unit's snorkel-head receiver, if any.
    pub fn snorkel_receiver(&self, id: UnitId) -> Option<&ElectronicSet> {
        self.rows.get(id.index())?.snorkel.as_ref()
    }

    /// A unit's receiver.
    pub fn receiver(&self, id: UnitId) -> Option<&ElectronicSet> {
        self.rows.get(id.index())?.set.as_ref()
    }

    /// Switches a receiver on or off.
    pub fn set_on(&mut self, id: UnitId, on: bool) {
        if let Some(r) = self
            .rows
            .get_mut(id.index())
            .filter(|r| r.set.is_some() || r.snorkel.is_some())
        {
            r.on = on;
            if !on {
                r.working = false;
                r.signals.clear();
            }
        }
    }

    /// Switched on.
    pub fn is_on(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.on)
    }

    /// Signals held by a unit's receiver.
    pub fn signals(&self, id: UnitId) -> &[Signal] {
        self.rows.get(id.index()).map_or(&[], |r| &r.signals)
    }

    /// Whether `observer` hears `emitter`.
    pub fn hears(&self, observer: UnitId, emitter: UnitId) -> bool {
        self.signals(observer).iter().any(|s| s.emitter == emitter)
    }
}

/// Every radar transmitting now: escorts with a dated radar (`asw`), aircraft with one
/// (`air`; band from the library's `AI_Sensors.dat` set or the stock table), and boats
/// whose own radar is on and working ([`super::radar::RadarState::emitting`]).
pub fn emitters(state: &SimState) -> Vec<Emitter> {
    let mut out = Vec::new();
    fill_emitters(state, &mut out);
    out
}

/// [`emitters`] into `out` (cleared first).
fn fill_emitters(state: &SimState, out: &mut Vec<Emitter>) {
    out.clear();
    let lib = state.sensors.electronics.as_deref();
    for id in state.live_ids() {
        let info = &state.units[id.index()];
        if !info.alive {
            continue;
        }
        let body = &state.bodies[id.index()];
        match info.kind {
            UnitKind::Ship => {
                let Some(set) = state
                    .asw
                    .rows
                    .get(id.index())
                    .and_then(|r| r.radar.as_ref())
                else {
                    continue;
                };
                let height = match &state.class_of(id).params {
                    ClassParams::Ship(p) => p
                        .mast
                        .map_or(ESCORT_DEFAULT_AERIAL, |m| m * ESCORT_AERIAL_SHARE),
                    _ => ESCORT_DEFAULT_AERIAL,
                };
                out.push(Emitter {
                    unit: id,
                    position: body.position,
                    height,
                    band: Band::of_enemy_set(set),
                });
            }
            UnitKind::Aircraft => {
                let Some(name) = state.air.view(id).and_then(|v| v.radar) else {
                    continue;
                };
                let band = match lib.and_then(|l| l.enemy_radar(&name)) {
                    Some(set) => Band::of_enemy_set(set),
                    None => crate::air::data::stock_radar(&name.to_ascii_lowercase())
                        .as_ref()
                        .map_or(Band::Metre, Band::of_enemy_set),
                };
                out.push(Emitter {
                    unit: id,
                    position: body.position,
                    height: body.position.y.max(1.0),
                    band,
                });
            }
            UnitKind::Submarine if state.sensors.radar.emitting(id) => out.push(Emitter {
                unit: id,
                position: body.position,
                height: super::radar::AERIAL_HEIGHT,
                band: Band::Metre,
            }),
            _ => {}
        }
    }
}

/// The receiver's aerial height (m above the sea), if above it (`set_on_snorkel`: the set
/// works on the snorkel, [`on_snorkel`]).
fn aerial_height(
    state: &SimState,
    id: UnitId,
    set: &ElectronicSet,
    set_on_snorkel: bool,
) -> Option<f64> {
    let body = &state.bodies[id.index()];
    let h = if state.units[id.index()].kind != UnitKind::Submarine
        || body.depth() <= SURFACED_MAX_DEPTH
    {
        AERIAL_HEIGHT
    } else if set_on_snorkel && state.physics.snorkelling(id) {
        SNORKEL_AERIAL_HEIGHT
    } else {
        return None;
    };
    (h >= set.sensor_heights.0.min(SNORKEL_AERIAL_HEIGHT)).then_some(h)
}

/// The range at which a receiver hears a radar (m): its `MaxRange` × the family's range
/// factor × health (set; crew where the data says so); 0 for a band it does not cover.
pub fn hearing_range(
    set: &ElectronicSet,
    bands: &[Band],
    family: &WarningFamily,
    band: Band,
    health: f64,
) -> f64 {
    range_of(set.max_range, bands, family, band, health)
}

/// [`hearing_range`] of a set with `MaxRange` `max_range`.
fn range_of(
    max_range: f64,
    bands: &[Band],
    family: &WarningFamily,
    band: Band,
    health: f64,
) -> f64 {
    if !bands.contains(&band) {
        return 0.0;
    }
    max_range * family.range_factor * health.clamp(0.0, 1.0)
}

/// The warning receivers' per-tick buffer (`scratch`): the radars transmitting.
#[derive(Default)]
pub(crate) struct WarningScratch {
    emitters: Vec<Emitter>,
}

/// Switches a receiver on or off (orders).
pub fn apply(state: &mut SimState, unit: UnitId, on: bool) {
    state.sensors.warning.set_on(unit, on);
}

/// Runs every receiver (in `sensors::update`, after the radars).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if !state
        .sensors
        .warning
        .rows
        .iter()
        .any(|r| r.set.is_some() || r.snorkel.is_some())
    {
        return;
    }
    let mut scratch = std::mem::take(&mut state.scratch.warning);
    fill_emitters(state, &mut scratch.emitters);
    let all = &scratch.emitters;
    for i in 0..state.sensors.warning.rows.len().min(state.units.len()) {
        receiver(state, i, all, events);
    }
    state.scratch.warning = scratch;
}

/// A receiver's ear for one scan ([`hear`]).
struct Ear<'a> {
    id: UnitId,
    side: crate::state::Side,
    from: DVec3,
    aerial: f64,
    max_range: f64,
    health: f64,
    bands: &'a [Band],
    family: &'a WarningFamily,
}

/// [`update`], one unit's receiver: which set listens, whether it works, a scan on its
/// period ([`hear`], [`report`]) and the signals that fade.
fn receiver(state: &mut SimState, i: usize, all: &[Emitter], events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let family = state.sensors.warning.family;
    let id = UnitId(i as u32);
    // On the snorkel the snorkel head's set listens when the main one cannot.
    let row = &state.sensors.warning.rows[i];
    let use_snorkel = row.snorkel.is_some()
        && state.physics.snorkelling(id)
        && (row.set.is_none() || !row.set_on_snorkel);
    let (set, set_on_snorkel) = if use_snorkel {
        (row.snorkel.as_ref(), row.snorkel_on_snorkel)
    } else {
        (row.set.as_ref(), row.set_on_snorkel)
    };
    let Some(set) = set else {
        return;
    };
    let (max_range, sweep_period) = (set.max_range, set.sweep_period);
    let alive = state.units[i].alive;
    let aerial = aerial_height(state, id, set, set_on_snorkel);
    let mut health = state.damage.equipment_health(id, RECEIVER_SLOT);
    if family.uses_crew {
        health *= crate::crew::efficiency(state, id, crate::crew::System::Radio);
    }
    let side = state.units[i].side;
    let from = state.bodies[i].position;
    let row = &mut state.sensors.warning.rows[i];
    row.working = row.on && alive && aerial.is_some() && health > 0.0;
    let bands: &[Band] = if use_snorkel {
        &row.snorkel_bands
    } else {
        &row.bands
    };
    let period = if sweep_period > 0.0 {
        sweep_period
    } else {
        DEFAULT_SCAN
    };
    let scan_ticks = (period / DT).round().max(1.0) as u64;
    if row.working && (tick.0 + i as u64).is_multiple_of(scan_ticks) {
        let aerial = aerial.unwrap_or(AERIAL_HEIGHT);
        let ear = Ear {
            id,
            side,
            from,
            aerial,
            max_range,
            health,
            bands,
            family: &family,
        };
        let strongest = hear(&state.units, &ear, all, &mut row.signals, tick);
        report(row, id, strongest, tick, events);
    }
    let keep = family.decay.max(period);
    fade(&mut state.sensors.warning.rows[i], keep, tick);
}

/// [`receiver`]'s scan: the hostile radars in reach join or refresh the signals; the
/// strongest heard (0..1).
fn hear(
    units: &[crate::state::UnitInfo],
    ear: &Ear,
    all: &[Emitter],
    signals: &mut Vec<Signal>,
    tick: Tick,
) -> f64 {
    let mut strongest: f64 = 0.0;
    for e in all {
        if e.unit == ear.id || !hostile(ear.side, units[e.unit.index()].side) {
            continue;
        }
        let d = e.position - ear.from;
        let range = d.x.hypot(d.z);
        let reach = range_of(ear.max_range, ear.bands, ear.family, e.band, ear.health)
            .min(super::radar::radar_horizon(ear.aerial, e.height));
        if range > reach {
            continue;
        }
        strongest = strongest.max((1.0 - range / reach.max(1.0)).clamp(0.0, 1.0));
        match signals.iter_mut().find(|s| s.emitter == e.unit) {
            Some(s) => {
                s.last = tick;
                s.position = e.position;
                s.band = e.band;
            }
            None => signals.push(Signal {
                emitter: e.unit,
                band: e.band,
                position: e.position,
                first: tick,
                last: tick,
            }),
        }
    }
    strongest
}

/// [`receiver`] after a scan that heard something: the strength and trend, and the radio
/// man's report of a new or growing signal.
fn report(row: &mut Row, id: UnitId, strongest: f64, tick: Tick, events: &mut Vec<SimEvent>) {
    let heard_now = row.signals.iter().any(|s| s.last == tick);
    if !heard_now {
        return;
    }
    let was = row.reference;
    let trend = if row.strength <= 0.0 {
        SignalTrend::New
    } else if strongest >= was + TREND_STEP {
        SignalTrend::Stronger
    } else if strongest <= was - TREND_STEP {
        SignalTrend::Weaker
    } else {
        SignalTrend::Steady
    };
    row.strength = strongest;
    row.trend = trend;
    if trend == SignalTrend::Weaker {
        row.reference = strongest;
    }
    let quiet = row
        .last_report
        .is_none_or(|t| (tick.0 - t.0) as f64 * DT >= REPORT_INTERVAL);
    if trend == SignalTrend::New || (trend == SignalTrend::Stronger && quiet) {
        row.last_report = Some(tick);
        row.reference = strongest;
        events.push(SimEvent {
            tick,
            kind: SimEventKind::RadarSignal {
                observer: id,
                signal: RadarSignalView {
                    signals: row.signals.len(),
                    strength: strongest,
                    trend,
                },
            },
        });
    }
}

/// [`receiver`], last: a receiver not working loses its signals; signals not heard for
/// `keep` seconds fade.
fn fade(row: &mut Row, keep: f64, tick: Tick) {
    if !row.working {
        row.signals.clear();
    }
    row.signals
        .retain(|s| (tick.0.saturating_sub(s.last.0)) as f64 * DT <= keep);
    if row.signals.is_empty() {
        row.strength = 0.0;
        row.reference = 0.0;
        row.trend = SignalTrend::New;
    }
}

/// The receiver of a unit for the HUD.
pub fn view(state: &SimState, id: UnitId) -> Option<WarningView> {
    let row = state.sensors.warning.rows.get(id.index())?;
    let set = row.set.as_ref()?;
    let range = set.max_range * state.sensors.warning.family.range_factor;
    Some(WarningView {
        name: set.name.clone(),
        on: row.on,
        working: row.working,
        bands: row.bands.clone(),
        range,
        heard: (!row.signals.is_empty()).then_some(RadarSignalView {
            signals: row.signals.len(),
            strength: row.strength,
            trend: row.trend,
        }),
    })
}

impl Default for Signal {
    fn default() -> Self {
        Self {
            emitter: UnitId(0),
            band: Band::Metre,
            position: DVec3::ZERO,
            first: Tick(0),
            last: Tick(0),
        }
    }
}

/// The receivers' part of a patrol save (`crate::save`, `documentation/saves.md`): per
/// unit on/off and the signals held with their strength and trend. The sets come back
/// from the fit.
mod save {
    use opensh_save::persist::{join, load_slice, save_slice};
    use opensh_save::{DocSection, Persist, SaveError};

    use super::{Band, Row, Signal, SignalTrend, WarningState};

    opensh_save::persist_enum!(Band {
        Metre as "metre",
        TenCentimetre as "10cm",
        ThreeCentimetre as "3cm",
    });
    opensh_save::persist_enum!(SignalTrend {
        New as "new",
        Stronger as "stronger",
        Steady as "steady",
        Weaker as "weaker",
    });
    opensh_save::persist_struct!(Signal {
        emitter,
        band,
        position,
        first,
        last,
    });
    opensh_save::persist_struct!(Row {
        on,
        working,
        signals,
        last_report,
        strength,
        reference,
        trend,
    } [skip: set, bands, set_on_snorkel, snorkel, snorkel_bands, snorkel_on_snorkel]);

    impl Persist for WarningState {
        fn save(&self, s: &mut DocSection, key: &str) {
            save_slice(s, &join(key, "rows"), &self.rows);
        }
        fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
            load_slice(s, &join(key, "rows"), &mut self.rows)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(name: &str, min_surface: f64) -> RadarSet {
        RadarSet {
            name: name.into(),
            max_range: 10_000.0,
            min_surface,
        }
    }

    #[test]
    fn bands_from_the_data_classes() {
        assert_eq!(Band::of_enemy_set(&set("ASVMarkI", 1.5)), Band::Metre);
        assert_eq!(
            Band::of_enemy_set(&set("ASVMarkIII", 0.3)),
            Band::TenCentimetre
        );
        assert_eq!(
            Band::of_enemy_set(&set("ASVMarkVII", 0.03)),
            Band::ThreeCentimetre
        );
        assert_eq!(Band::of_enemy_set(&set("AI_Radar", 0.0)), Band::Metre);
    }

    #[test]
    fn metox_and_naxos_hear_different_bands() {
        let metox = ElectronicSet::stock_metox();
        let f = WarningFamily::default();
        let mb = receiver_bands("FuMB1Metox");
        let nb = receiver_bands("FuMB7Naxos");
        let naxos = ElectronicSet {
            name: "FuMB7Naxos".into(),
            max_range: 7500.0,
            ..metox.clone()
        };
        assert_eq!(hearing_range(&metox, &mb, &f, Band::Metre, 1.0), 4000.0);
        assert_eq!(
            hearing_range(&metox, &mb, &f, Band::TenCentimetre, 1.0),
            0.0
        );
        assert_eq!(hearing_range(&naxos, &nb, &f, Band::Metre, 1.0), 0.0);
        assert_eq!(
            hearing_range(&naxos, &nb, &f, Band::TenCentimetre, 1.0),
            7500.0
        );
        assert_eq!(
            hearing_range(&naxos, &nb, &f, Band::ThreeCentimetre, 1.0),
            0.0
        );
        let tunis = receiver_bands("FuMB26Tunis");
        assert!(tunis.contains(&Band::ThreeCentimetre));
        assert_eq!(receiver_bands("MetoxPart1"), vec![Band::Metre]);
        assert_eq!(receiver_bands("FuMB37_7").len(), 3);
        assert!(
            on_snorkel("SCHNORCHEL_RWR") && on_snorkel("FuMB37_9") && !on_snorkel("FuMB1Metox")
        );
        // A damaged set hears less.
        assert_eq!(hearing_range(&metox, &mb, &f, Band::Metre, 0.5), 2000.0);
    }
}
