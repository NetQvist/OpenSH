//! The game's visual effects (`documentation/game/rendering-effects.md`, "Effects"): what the simulation
//! reports becomes `opensh_render::effects` input every frame.
//!
//! - Wakes: ships, a surfaced boat (Kelvin waves, bow wave, foam trail: the hull's strip of
//!   the data), a boat awash (its tower's strip), none once hull and tower are under for a
//!   boat with strips in the data (one without: a fainter submerged wake, none below
//!   [`SUBMERGED_WAKE_DEPTH`]), each boat's masts while their heads are above the water (a
//!   narrow feather each), torpedoes (a bubble track inside the data's depth band: steam
//!   types visible, electric faint). Each unit's trail is its position sampled
//!   every [`TRAIL_INTERVAL`] seconds of simulation time.
//! - Bursts from events: a torpedo hit (water column plus explosion), a bomb striking a hull
//!   (an explosion), a depth charge (water column when shallow, a low boil of white water
//!   when deep), a charge entering the water (a small splash); each kept with its start time
//!   until its effect is over.
//! - Hulls in the water (`opensh_render::hullwater`): every ship and the boats near the
//!   surface deform the sea round them; a boat's deck crossing the sea level (surfacing,
//!   diving) is timed here so the renderer can draw the water draining off or closing over.
//! - Smoke: funnel smoke from every ship under way (density from its speed). Fires on
//!   damaged ships are the renderer's sinking ships (`crate::sinking`, from the
//!   simulation's fires); gunfire and aircraft are `crate::combat`.
//! - Land sites under fire ([`site_fires`]): a damaged site smoulders, a destroyed one
//!   burns for [`SITE_BURN`] and its column drifts off; its destruction bursts.
//! - Follow-on effects ([`launchers`]): the data effects' launchers start their linked
//!   effects under their owners after their delays.
//!
//! Everything is a function of simulation time (`time`), so a headless frame is
//! deterministic and a window frame shows the interpolated moment.

use std::collections::{HashMap, HashSet, VecDeque};

use glam::{DVec2, DVec3, Vec2, Vec3};
use opensh_core::angle::{heading_vector, wrap_pi_shifted};
use opensh_render::HullWater;
use opensh_render::effects::{
    EffectsFrame, FIRE_SMOKE_LIFE, HullStrip, MAX_TRAIL_POINTS, PointEffect, PointEffectKind,
    SmokeEmitter, SmokeKind, TrailPoint, Wake, WakeKind, WakeStrip,
};
use opensh_sim::snapshot::UnitView;
use opensh_sim::state::{ClassParams, SimState, UnitClass};
use opensh_sim::{SimEvent, SimEventKind, Snapshot, UnitId, UnitKind};

use crate::shape::{HullShape, TORPEDO_HALF};
use opensh_app::sea::SeaGrids;
use opensh_fxdata::ship_spray::BowSpray;
use opensh_sim::pose::UnitPose;
use opensh_sim::pose::pose_point;

mod build;
mod cut;
mod events;
mod fires;
mod launchers;
mod observe;
mod pierce;
mod strips;
#[cfg(test)]
mod tests;

pub use fires::*;
pub use launchers::{LAUNCH_DROP, MAX_FOLLOW_ONS};
use pierce::*;
pub use strips::*;

/// The periscope's feather: a narrow hull this long and wide (m), its stem this far
/// behind the front of the scope's head (*our choice*: a small V and a short streak).
const FEATHER_LENGTH: f32 = 2.0;
const FEATHER_BEAM: f32 = 0.4;
const FEATHER_SET_BACK: f64 = 0.1;
/// The bridge rail's height relative to the watch's mount point (m; *our choice*: the
/// stock VIIC's watch stands at 5.6 m, its UZO at 5.5 m, about eye and chest height over
/// a bridge deck near 4.2 m; the bulwark's top a little under the watch).
const TOWER_RAIL: f32 = -0.2;
/// Height (m) a boat's exposed part stands above the water for its full wake width.
const EXPOSURE_FULL: f32 = 1.0;
/// Time constants (s) of the wake width growing and shrinking with the exposure.
const EXPOSURE_RISE: f64 = 1.5;
const EXPOSURE_FALL: f64 = 3.0;
/// The tower's breadth as a share of the beam.
const TOWER_BEAM: f32 = 0.4;
/// Below this width (m) an exposure is over.
const EXPOSURE_GONE: f32 = 0.05;
/// Points along a boat's length tested against the sea for [`piercing_span`].
const PIERCE_SAMPLES: usize = 64;

/// Seconds of simulation time between two trail samples of a unit (the renderer derives
/// each point's speed from the history, so a speed change shows as lag along the wake).
pub const TRAIL_INTERVAL: f64 = 5.0;
/// A unit turning samples its trail whenever its heading has changed this much (rad, 6°)
/// since the last sample, at most every [`TRAIL_TURN_MIN_INTERVAL`] seconds.
const TRAIL_TURN_STEP: f64 = 0.105;
const TRAIL_TURN_MIN_INTERVAL: f64 = 0.25;
/// Trail samples fall on whole multiples of this many seconds of simulation time, the
/// unit's position interpolated between the snapshots around each: the samples do not
/// depend on how often snapshots arrive (frame rate, time compression, headless).
const TRAIL_LATTICE: f64 = TRAIL_TURN_MIN_INTERVAL;
/// A unit that moved more than this beyond twice its speed since its last trail sample
/// starts a new trail (m).
const TRAIL_JUMP_M: f64 = 30.0;
/// Trail samples older than this are dropped (seconds; the renderer fades a trail over a
/// few minutes).
pub const TRAIL_LIFETIME: f64 = 600.0;
/// Reference-point depth (metres) to which a boat counts as surfaced for its wake.
pub const SURFACED_WAKE_DEPTH: f64 = 4.0;
/// Reference-point depth below which a submerged boat leaves no wake at all (metres; *our
/// choice*: the renderer's submerged wake has faded to nothing well before).
pub const SUBMERGED_WAKE_DEPTH: f64 = 25.0;
/// Seconds a torpedo's bubble trail lasts: the renderer has faded its oldest end to nothing
/// by then (`opensh_render::effects::wake`, the `Bubbles` lifetime). A spent torpedo's
/// trail (hit, ran out, sank) stays on the sea until its newest point is this old, then it
/// is freed. *Open value* (no data value; `documentation/open-values.md`).
pub const TORPEDO_TRAIL_LIFETIME: f64 = 90.0;
/// Bubble track strength of every torpedo: the data gives all types the same bubble
/// emitter (`notes/content/units/weapon-models.md`); a steam torpedo's thin white line is its
/// surface strip on top ([`EffectsTracker::set_torpedo_classes`]). The electric torpedo, which has only the bubbles,
/// leaves a short, faint white streak, fainter than a steam torpedo's wake but visible
/// (historically "no wake", `notes/history/torpedoes.md`); the value is a *guess*, tuned
/// to that.
pub const BUBBLE_TRACK: f32 = 0.2;
/// The engines' share of their rated revolutions (`UnitView::shaft_share`) at or below
/// which a funnel gives no smoke: the engines stopped. *Ours.*
const SMOKE_IDLE_SHARE: f64 = 0.02;
/// Strength of a torpedo hit's water column (45 m × strength^(1/3) tall) and fire column,
/// relative to the renderer's reference: a huge white water column and a column
/// of fire across the middle of a C2's hull, both reaching above the masts in the binocular
/// view at 560 m. The values are *tuned* (our fit).
pub const IMPACT_COLUMN: f32 = 2.5;
/// The impact's column stands this far outside the hull's side, back along the
/// torpedo's run (m; *our fit*: the column hides the hull's side, in front of it).
pub const IMPACT_STANDOFF: f64 = 5.0;
/// The impact's water spreads along the hull: side columns this far fore and aft of the
/// hit (m) at [`IMPACT_SIDE_COLUMN`] strength (*our fit*: the column covers about
/// a third of the C2's length).
pub const IMPACT_SPREAD: f64 = 14.0;
/// Strength of the side columns.
pub const IMPACT_SIDE_COLUMN: f32 = 1.5;
/// A ship lost within this many seconds of a torpedo hit broke there: a second fireball
/// and smoke at the hit (the C2 breaks in two about 2 s after the
/// impact, fire and smoke on the break, then flash and smoke fill the view).
pub const BREAK_BURST_WINDOW: f64 = 10.0;
/// Strength of that break burst (*our fit*, tuned for the shots 2–10 s after the
/// impact: flash and smoke fill the binocular view at 560 m).
/// Was 2.5: a fireball filling the optic 2 s after the hit, where grey smoke and some
/// fire on the break is wanted.
pub const BREAK_FIRE: f32 = 1.2;
/// Secondary blasts along the hull after the break burst: (metres from the hit along the
/// hull, seconds after the break, strength). *Our fit* to the same shots: the smoke spread
/// along the middle third of the hull within a few seconds, with burning wreckage thrown
/// out (the third burning piece).
pub const BREAK_SECONDARIES: [(f64, f64, f32); 3] =
    [(-14.0, 0.8, 0.8), (11.0, 1.7, 0.6), (-4.0, 3.2, 0.5)];
/// The white-out after a break: a [`PointEffectKind::Flash`] with the last secondary blast
/// (metres from the hit along the hull, seconds after the break). *Our fit*: the
/// binocular view turns white 5 to 10 s after the impact (the break about 2 s after
/// it), not at the impact or the break.
pub const BREAK_FLASH: (f64, f64) = (-4.0, 3.2);
/// Burning oil on the sea (`UnitView::burning_oil`, `Snapshot::removed_oil`) shows as fires at the sea surface,
/// one per this many metres of the patch's radius (at most [`OIL_FIRES`]; *our choice*).
pub const OIL_FIRE_SPACING: f64 = 15.0;
/// Most fires drawn for one patch of burning oil.
pub const OIL_FIRES: usize = 3;
/// A bomb's explosion relative to a torpedo warhead (*guess*: a 250 lb bomb's charge
/// against the 280 kg warhead).
pub const BOMB_STRENGTH: f32 = 0.25;

/// Seconds a destroyed land site burns (*our choice*; the data gives land units no fire):
/// then its column drifts off ([`FIRE_SMOKE_LIFE`]).
pub const SITE_BURN: f64 = 600.0;
/// Size of a destroyed site's fire (m; *our choice*: a bunker's or a battery's width).
pub const SITE_FIRE_SIZE: f32 = 6.0;
/// A damaged site smoulders this big at the end of its strength (m; scaled by the
/// damage; *our choice*).
pub const SITE_SMOKE_SIZE: f32 = 3.0;
/// Height above a site's ground at which its fire burns (m; *our choice*: on its roof).
pub const SITE_FIRE_HEIGHT: f64 = 2.0;

/// A boat's deck above the sea level when surfaced, as a share of its beam (m per m; *our
/// choice*: about 1.9 m for a 6.2 m beam, the models carry no deck node).
pub const FREEBOARD_PER_BEAM: f64 = 0.3;
/// A ship's deck above the sea level for its hull in the water (m; ships never cross it).
const SHIP_DECK: f32 = 4.0;
/// Below this reference-point depth a boat is not drawn into the sea (m): nothing of it
/// reaches the surface.
const HULL_WATER_DEPTH: f64 = 15.0;

/// A boat's vertical motion and its deck's last crossing of the sea level.
#[derive(Debug, Clone, Copy, PartialEq)]
struct HullTrack {
    /// Simulation seconds and reference-point height of the last sample.
    t: f64,
    y: f64,
    /// Vertical speed (m/s, smoothed).
    rate: f64,
    /// Deck above the sea level at the last sample.
    above: bool,
    /// When the deck last crossed the sea level (simulation seconds).
    crossed: Option<f64>,
}

/// Deck height above the sea level (m) of a boat whose reference point is at `y`.
pub fn deck_height(beam: f64, y: f64) -> f64 {
    FREEBOARD_PER_BEAM * beam + y
}

/// A point effect with its start (simulation seconds, mission frame).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Burst {
    kind: PointEffectKind,
    position: DVec3,
    /// True: `position.y` is replaced by the sea surface below it.
    on_surface: bool,
    start: f64,
    strength: f32,
    seed: u32,
}

impl Burst {
    fn over(&self, now: f64) -> bool {
        let scale = self.strength.max(1.0).cbrt();
        now - self.start > f64::from(self.kind.duration() * scale)
    }
}

/// A trail sample: simulation seconds, the reference point's position, the heading and
/// its `(sin, cos)` (worked out once when sampled: each frame turns every sample's offset
/// to its heading, `EffectsTracker::build`).
type TrailSample = (f64, DVec3, f64, (f64, f64));

/// The trail sample at `t` of a unit at `p` heading `h`.
fn trail_sample(t: f64, p: DVec3, h: f64) -> TrailSample {
    (t, p, h, h.sin_cos())
}

/// Per-unit trails and the running bursts.
#[derive(Debug, Clone, Default)]
pub struct EffectsTracker {
    /// Samples, newest first: (simulation seconds, position).
    /// Samples: time, reference-point position, heading.
    trails: HashMap<UnitId, VecDeque<TrailSample>>,
    /// Each moving unit's last observed (time, position, heading): the trail's lattice
    /// samples are interpolated from it and the newest snapshot.
    seen: HashMap<UnitId, (f64, DVec3, f64)>,
    /// Metres each moving unit has run ahead through the water since first seen, at its
    /// last observed position: the wake foam's coordinate along the track ([`WakeSpec::run`]).
    runs: HashMap<UnitId, f64>,
    /// Boats' vertical motion and deck crossings.
    hulls: HashMap<UnitId, HullTrack>,
    /// Boats' calm-water poses of the last seconds: their stations' crossings
    /// ([`cut::stations`]).
    calm: HashMap<UnitId, cut::CalmHistory>,
    bursts: Vec<Burst>,
    count: u32,
    /// The last torpedo hit on each unit (simulation seconds, mission frame): a ship lost
    /// soon after breaks there ([`BREAK_BURST_WINDOW`]).
    hits: HashMap<UnitId, (f64, DVec3)>,
    /// Each ship's last heading (radians; the impact's columns spread along its hull).
    headings: HashMap<UnitId, f64>,
    /// Trails of torpedoes that are gone (hit, ran out, sank), fading on the sea until
    /// [`TORPEDO_TRAIL_LIFETIME`] after their end.
    spent: HashMap<UnitId, SpentTrail>,
    /// How much of each boat stands out of the sea, smoothed in time ([`Exposure`]; behind
    /// a lock: [`EffectsTracker::build`] takes `&self`).
    exposure: ExposureMemory,
    /// Surface strips of the torpedo classes that leave one, with the running depths (m)
    /// at which they are laid, by lower-case class name
    /// ([`EffectsTracker::set_torpedo_classes`]).
    strips: HashMap<String, (WakeStrip, Option<[f32; 2]>)>,
    /// Wake strips of the ship and boat classes from their data, read when a class's first
    /// unit is seen ([`EffectsTracker::set_hull_strips`], [`EffectsTracker::stream_hull_strips`]).
    hull_strips: HullStrips,
    /// Torpedo launches of the last seconds, oldest first (`crate::launch`).
    launches: Vec<crate::launch::Launch>,
    /// The data's bubbles of the tubes and torpedoes (`crate::launch`;
    /// [`EffectsTracker::set_torpedo_bubbles`]).
    torpedo_bubbles: opensh_fxdata::torpedo_bubbles::TorpedoBubbles,
    /// Patches of burning oil seen on the sea, by ship and spill time, with their index in
    /// the ship's list: their smoke lingers after the simulation has put them out
    /// ([`oil_fires`]).
    spills: HashMap<(UnitId, u64), (opensh_sim::fire::BurningOil, u32)>,
    /// The depth charges' effects from the data ([`EffectsTracker::set_charge_effects`];
    /// `None`: OpenSH's own blast, dome and column).
    charges: Option<opensh_fxdata::data_effects::ChargeEffects>,
    /// Land sites hit, by site index: their smoke and fire ([`site_fires`]).
    sites: std::collections::BTreeMap<u32, SiteDamage>,
    /// The player's boat and whether its diesels run ([`EffectsTracker::set_player_diesels`]).
    diesels: Option<(UnitId, bool)>,
    /// The boat whose mark on the sea is switched off
    /// ([`EffectsTracker::set_mark_hidden`]).
    mark_hidden: Option<UnitId>,
    /// The boats' stream nodes' crossings ([`crate::hull_streams::StreamMemory`]; behind a
    /// lock: [`EffectsTracker::build`] takes `&self`).
    streams: StreamLock,
    /// Each hull's last cut against the drawn sea ([`EffectsTracker::last_cut`]; behind a
    /// lock: [`EffectsTracker::build`] takes `&self`).
    cuts: CutLock,
    /// The damage zones' named effects of the data ([`EffectsTracker::set_zone_effects`]).
    zone_names: Vec<(String, opensh_render::DataEffectId)>,
    /// The particle library's registered effects by object id
    /// ([`EffectsTracker::set_library_effects`]): an explosive object's effect.
    library_ids: Vec<(u64, opensh_render::DataEffectId)>,
    /// Zone effects playing on ships ([`ZoneFx`]).
    zone_fx: Vec<ZoneFx>,
    /// The data effects' root choices ([`EffectsTracker::set_root_choices`]): the effects
    /// carried with their units choose once, where they start ([`EffectsTracker::start_kind`]).
    root_choices: opensh_render::RootChoices,
    /// Zone effect names already reported as unknown.
    zone_unknown: HashSet<String>,
    /// The data effects' launchers waiting and the follow-on effects they started
    /// ([`launchers`]).
    launch: launchers::Launchers,
}

/// A damage zone's named effect playing on a ship (`SimEventKind::ZoneEffect`): placed at
/// the zone and carried with the hull. A later line of the same zone takes over from it
/// (`documentation/simulation/fires.md`): `end` is when that happened.
#[derive(Debug, Clone, PartialEq)]
struct ZoneFx {
    unit: UnitId,
    zone: u16,
    /// What plays ([`EffectsTracker::start_kind`]).
    kind: PointEffectKind,
    /// Where it began (mission frame) until [`ZoneFx::offset`] is worked out.
    position: DVec3,
    /// The place in the ship's own frame, taken from the first snapshot that has the unit.
    offset: Option<Vec3>,
    start: f64,
    /// When a higher line of the zone took over (`INFINITY`: not yet).
    end: f64,
    seed: u32,
}

impl ZoneFx {
    fn over(&self, now: f64) -> bool {
        now >= self.end || now - self.start > f64::from(self.kind.duration())
    }
}

/// The hulls' last cuts behind a lock (cloned by value).
#[derive(Debug, Default)]
struct CutLock(std::sync::Mutex<HashMap<UnitId, cut::TrackedCut>>);

impl Clone for CutLock {
    fn clone(&self) -> Self {
        Self(std::sync::Mutex::new(self.lock().clone()))
    }
}

impl CutLock {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<UnitId, cut::TrackedCut>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// [`crate::hull_streams::StreamMemory`] behind a lock (cloned by value).
#[derive(Debug, Default)]
struct StreamLock(std::sync::Mutex<crate::hull_streams::StreamMemory>);

impl Clone for StreamLock {
    fn clone(&self) -> Self {
        Self(std::sync::Mutex::new(self.lock().clone()))
    }
}

impl StreamLock {
    fn lock(&self) -> std::sync::MutexGuard<'_, crate::hull_streams::StreamMemory> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// A boat's exposed part, smoothed in time: a trough passing over a boat at periscope
/// depth bares its tower for a moment; its wash grows and fades with how far and how long
/// the tower stands out, and is the tower's breadth, never the whole hull's.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Exposure {
    /// Time of the last update (simulation seconds).
    t: f64,
    /// Width of the surface wake (m): the exposed part's breadth times how far it stands
    /// out ([`EXPOSURE_FULL`]), smoothed ([`EXPOSURE_RISE`], [`EXPOSURE_FALL`]).
    width: f32,
    /// When this exposure began (`-∞`: already out when first seen); its trail starts
    /// there (an old trail of the whole hull's breadth does not light up for a trough).
    since: f64,
    /// The exposed span's model-space `z` ends (front, back), kept while the wash fades.
    span: (f32, f32),
}

/// [`Exposure`] per unit behind a lock (cloned by value).
#[derive(Debug, Default)]
struct ExposureMemory(std::sync::Mutex<HashMap<UnitId, Exposure>>);

impl Clone for ExposureMemory {
    fn clone(&self) -> Self {
        Self(std::sync::Mutex::new(self.lock().clone()))
    }
}

impl ExposureMemory {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<UnitId, Exposure>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// A spent torpedo's trail: where and when it ended, how visible its bubbles are, and its
/// samples (newest first).
#[derive(Debug, Clone, PartialEq)]
struct SpentTrail {
    end: f64,
    position: DVec3,
    heading: f64,
    kind: WakeKind,
    samples: VecDeque<TrailSample>,
}

/// Everything the tracker needs of a frame.
#[derive(Clone, Copy)]
pub struct EffectsInput<'a> {
    /// Simulation time of the frame (seconds).
    pub time: f64,
    /// Units of the newest snapshot (in play, id order).
    pub units: &'a [UnitView],
    /// The burning oil of units taken out of the scenario, of the same snapshot
    /// (`Snapshot::removed_oil`).
    pub removed_oil: &'a [opensh_sim::fire::BurningOil],
    /// Their poses at `time`.
    pub poses: &'a [UnitPose],
    /// Render origin (mission frame).
    pub origin: DVec3,
    /// The sea for surface heights (flat sea level without).
    pub sea: Option<&'a SeaGrids>,
    /// Wind (m/s, mission frame `(x, z)`).
    pub wind: DVec2,
    /// The player's boat and the height of its periscope head above its reference point:
    /// a model without masts ([`HullShape::masts`] empty, a placeholder) leaves one
    /// feather there while the head is above the water. A model with masts leaves one
    /// for each of them (`mast_feathers`).
    pub periscope: Option<(UnitId, f64)>,
    /// The hull shape of a unit's model (borrowed from the world's models).
    pub shape: &'a dyn Fn(&UnitView) -> &'a HullShape,
}

impl std::fmt::Debug for EffectsInput<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EffectsInput")
            .field("time", &self.time)
            .field("units", &self.units.len())
            .field("origin", &self.origin)
            .field("wind", &self.wind)
            .field("periscope", &self.periscope)
            .finish_non_exhaustive()
    }
}

/// One frame's effects, owned (the renderer's frame borrows from it).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EffectsBuffers {
    /// Simulation time.
    pub time: f64,
    /// Wind (render frame).
    pub wind: Vec3,
    /// Wakes with the index of their trail in `trails`.
    pub wakes: Vec<(WakeSpec, usize)>,
    /// Trails (render frame).
    pub trails: Vec<Vec<TrailPoint>>,
    /// Point effects.
    pub points: Vec<PointEffect>,
    /// Smoke sources.
    pub smoke: Vec<SmokeEmitter>,
    /// Hulls in the water (`Renderer::set_hull_water`).
    pub hulls: Vec<HullWater>,
    /// The boats' stream nodes still pouring (`Renderer::set_hull_streams`).
    pub streams: Vec<opensh_render::HullStream>,
    /// The places of the hulls (`hulls`) whose stream sets draw the water off their decks.
    pub streamed_hulls: Vec<Vec3>,
    /// The boats' hull bubble nodes (`Renderer::set_hull_bubbles`).
    pub bubbles: Vec<opensh_render::HullBubble>,
    /// The marks on the sea over the dived boats (`Renderer::set_surface_marks`).
    pub marks: Vec<opensh_render::SurfaceMark>,
}

/// A wake without its trail.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WakeSpec {
    /// Hull centre (render frame).
    pub position: Vec3,
    /// Compass heading (radians).
    pub heading: f32,
    /// Speed (m/s).
    pub speed: f32,
    /// Beam (m).
    pub beam: f32,
    /// Length (m).
    pub length: f32,
    /// Kind.
    pub kind: WakeKind,
    /// A surface hull's wake strip from its class's data (`None`: the renderer's size rule).
    pub hull_strip: Option<HullStrip>,
    /// A surface hull's bow spray from its class's generators (`None`: the renderer's
    /// defaults).
    pub bow_spray: Option<opensh_render::BowSpray>,
    /// Metres the hull centre has run ahead through the water (`opensh_render::Wake::run`).
    pub run: f64,
}

impl EffectsBuffers {
    /// Calls `f` with the renderer's frame view of these buffers.
    pub fn with_frame<R>(&self, f: impl FnOnce(&EffectsFrame<'_>) -> R) -> R {
        let wakes: Vec<Wake<'_>> = self
            .wakes
            .iter()
            .map(|(w, trail)| Wake {
                position: w.position,
                heading: w.heading,
                speed: w.speed,
                beam: w.beam,
                length: w.length,
                kind: w.kind,
                hull_strip: w.hull_strip,
                bow_spray: w.bow_spray,
                run: w.run,
                trail: self.trails.get(*trail).map_or(&[], Vec::as_slice),
            })
            .collect();
        f(&EffectsFrame {
            time: self.time,
            wind: self.wind,
            wakes: &wakes,
            points: &self.points,
            smoke: &self.smoke,
        })
    }
}

/// The part of a boat's hull that pierces the sea: where its casing (or its tower) stands
/// above the local sea surface, from the pose (pitch included) and the waves.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pierce {
    /// Centre of the piercing part at its waterplane (mission frame).
    centre: DVec3,
    /// Its length (m).
    length: f32,
    /// Model-space `z` of that centre.
    local_z: f32,
    /// Its model-space `z` ends (front, back).
    ends: (f32, f32),
    /// The wake width it makes (m): the breadth of the part that stands out (the beam
    /// with the casing out, the tower's with only the tower) times how far it stands out
    /// (full at [`EXPOSURE_FULL`]).
    width: f32,
}

impl EffectsTracker {
    /// Takes the torpedo classes' surface strips from the data (`TorpedoParams`
    /// `surface_wake`: the steam models' wake strip); call once with the scenario's
    /// classes ([`torpedo_classes`]). Without it no torpedo lays a strip.
    pub fn set_torpedo_classes<'a>(&mut self, classes: impl IntoIterator<Item = &'a UnitClass>) {
        self.strips = classes
            .into_iter()
            .filter_map(|c| match &c.params {
                ClassParams::Torpedo(p) => p.surface_wake.map(|w| {
                    (
                        c.name.to_ascii_lowercase(),
                        (
                            WakeStrip {
                                half_width: w.half_width as f32,
                                time: w.time as f32,
                                opacity: w.opacity.map(|o| o.map(|v| v as f32)),
                            },
                            w.depths.map(|d| d.map(|v| v as f32)),
                        ),
                    )
                }),
                _ => None,
            })
            .collect();
    }

    /// Unit `id`'s cut against the drawn sea in the last [`EffectsTracker::build`] (a hull
    /// with its model's profile within reach of the sea; `documentation/rendering/
    /// hulls-in-water.md`, "The cut"), for diagnostics.
    pub fn last_cut(&self, id: UnitId) -> Option<opensh_render::hullwater::HullCut> {
        self.cuts.lock().get(&id).map(|tracked| tracked.cut.clone())
    }

    /// Takes the ship and boat classes' wake strips (their `.val`'s `ShipWake`:
    /// [`hull_strips`]); a class without one gets the renderer's size rule.
    pub fn set_hull_strips(&mut self, strips: HullStrips) {
        self.hull_strips = strips;
    }

    /// Takes the depth charges' effects of the data (`opensh_fxdata::data_effects`; registered
    /// with the renderer): with the blast and the sea's answer the charges show them instead
    /// of OpenSH's own ([`depth_charge_bursts`]).
    pub fn set_charge_effects(&mut self, charges: opensh_fxdata::data_effects::ChargeEffects) {
        self.charges = charges.complete().then_some(charges);
    }

    /// Hands the classes' spray generators read so far to `renderer` (bow and stern spray,
    /// the boats' exhaust; `documentation/rendering/effects/particles.md`, "Hull spray"):
    /// call each frame before the effects; it does the work only when classes were added.
    pub fn apply_hull_sprays(&mut self, renderer: &mut opensh_render::Renderer) {
        self.hull_strips.apply_sprays(renderer);
    }

    /// The wave field's seed (the scenario's, as the renderer's sea): a boat's stream
    /// nodes first seen look back at the waves as they were (`hull_streams`).
    pub fn set_sea_seed(&mut self, seed: u64) {
        self.streams.lock().set_seed(seed);
    }

    /// Takes the damage zones' named effects of the data (`DataEffectSet::zone_effects`).
    pub fn set_zone_effects(&mut self, names: Vec<(String, opensh_render::DataEffectId)>) {
        self.zone_names = names;
    }

    /// Takes the particle library's registered effects by object id
    /// (`DataEffectSet::library_ids`, sorted by id).
    pub fn set_library_effects(&mut self, ids: Vec<(u64, opensh_render::DataEffectId)>) {
        self.library_ids = ids;
    }

    /// The data effects' root choices (the set the renderer was given).
    pub fn set_root_choices(&mut self, choices: opensh_render::RootChoices) {
        self.root_choices = choices;
    }

    /// What plays for the data effect `id` started `height` m above the sea (mission frame)
    /// and carried with its unit: its root chosen here, once
    /// (`PointEffectKind::DataChosen`, so the unit's heave does not switch it; *ours*);
    /// `None`: nothing plays. Without the data's table the effect as it is.
    fn start_kind(&self, id: opensh_render::DataEffectId, height: f64) -> Option<PointEffectKind> {
        if self.root_choices.is_empty() {
            return Some(PointEffectKind::Data(id));
        }
        self.root_choices
            .choose(id, height as f32)
            .map(PointEffectKind::DataChosen)
    }

    /// Zone effects still playing (for tests and the HUD).
    pub fn zone_effect_count(&self) -> usize {
        self.zone_fx.len()
    }

    /// The simulation's sea (cheap: shared), whose samplers the look-back uses while its
    /// sea state is the drawn one's (else it builds its own from the seed).
    pub fn set_sea(&mut self, sea: &opensh_sim::sea::Sea) {
        self.streams.lock().set_waves(sea);
    }

    /// Whether the player's boat runs on its diesels (`PlayerView::on_diesels`): its
    /// exhaust shows while surfaced. Other boats show it while surfaced and under way.
    pub fn set_player_diesels(&mut self, player: Option<(UnitId, bool)>) {
        self.diesels = player;
    }

    /// Switches the mark on the sea over boat `boat` off (`None`: every dived boat with a
    /// mark in the data shows it).
    pub fn set_mark_hidden(&mut self, boat: Option<UnitId>) {
        self.mark_hidden = boat;
    }

    /// Reads the wake strips of the classes of `units` not read yet (a class whose first
    /// unit spawned since; once per class).
    pub fn stream_hull_strips(&mut self, vfs: &opensh_vfs::Vfs, units: &[UnitView]) {
        self.hull_strips
            .read(vfs, units.iter().map(|u| (&*u.class, u.kind, &*u.model)));
    }

    /// The wake of a torpedo of class `class`: the bubble track, with the class's surface
    /// strip if it has one.
    /// The strip only while the torpedo runs within its data's depths.
    fn torpedo_wake(&self, class: &str, depth: f32) -> WakeKind {
        WakeKind::Bubbles {
            visibility: BUBBLE_TRACK,
            strip: self
                .strips
                .get(&class.to_ascii_lowercase())
                .filter(|(_, depths)| depths.is_none_or(|[lo, hi]| depth >= lo && depth <= hi))
                .map(|(s, _)| *s),
        }
    }

    /// The torpedo launches of the last seconds (`crate::launch`).
    pub fn launches(&self) -> &[crate::launch::Launch] {
        &self.launches
    }

    /// Sets the data's bubbles of the tubes and torpedoes (`opensh_fxdata::torpedo_bubbles`).
    pub fn set_torpedo_bubbles(&mut self, bubbles: opensh_fxdata::torpedo_bubbles::TorpedoBubbles) {
        self.torpedo_bubbles = bubbles;
    }

    /// The data's bubbles of the tubes and torpedoes ([`Self::set_torpedo_bubbles`]).
    pub fn torpedo_bubbles(&self) -> &opensh_fxdata::torpedo_bubbles::TorpedoBubbles {
        &self.torpedo_bubbles
    }

    /// The sampled track of unit `id`, newest first: simulation seconds, the reference
    /// point (mission frame) and the heading; a running torpedo's bubbles are left along
    /// it (`crate::launch`).
    pub fn track(&self, id: UnitId) -> impl Iterator<Item = (f64, DVec3, f64)> + '_ {
        self.trails
            .get(&id)
            .into_iter()
            .flatten()
            .map(|&(t, p, h, _)| (t, p, h))
    }

    /// Bursts still running (for tests and the HUD).
    pub fn burst_count(&self) -> usize {
        self.bursts.len()
    }

    /// Units with a trail kept, and spent torpedo trails still fading (tests, memory
    /// checks).
    pub fn trail_count(&self) -> (usize, usize) {
        (self.trails.len(), self.spent.len())
    }
}

pub use opensh_fxdata::charge_bursts::{
    CHARGE_BUBBLES_DEPTH, COLUMN_DEPTH, ChargeBurst, DEPTH_CHARGE_STRENGTH, DOME_DEPTH,
    SILENT_DEPTH, depth_charge_bursts,
};

/// Hands the weapons' effects of the data (`opensh_fxdata::data_effects`; the same set the
/// renderer was given) to the effects and combat trackers.
pub fn use_data_effects(
    set: &opensh_fxdata::data_effects::DataEffectSet,
    effects: &mut EffectsTracker,
    combat: &mut crate::combat::CombatTracker,
) {
    effects.set_charge_effects(set.roles.charges);
    effects.set_zone_effects(set.zone_effects.clone());
    effects.set_library_effects(set.library_ids.clone());
    effects.set_root_choices(opensh_render::RootChoices::of(
        set.effects.iter().map(|(_, e)| e),
    ));
    effects.set_torpedo_bubbles(set.roles.torpedoes.clone());
    effects.set_effect_launchers(set.launchers.clone(), set.ship_fire, set.burning_oil);
    combat.set_data_effects(set.roles.clone(), set.durations());
}
