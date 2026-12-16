//! The game's visual effects (`documentation/game/README.md`, "Effects"): what the simulation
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
//!
//! Everything is a function of simulation time (`time`), so a headless frame is
//! deterministic and a window frame shows the interpolated moment.

use std::collections::{HashMap, HashSet, VecDeque};

use glam::{DVec2, DVec3, Vec2, Vec3};
use opensh_core::angle::heading_vector;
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
use opensh_app::ship_spray::BowSpray;
use opensh_sim::pose::UnitPose;
use opensh_sim::pose::pose_point;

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
/// is freed. *Open value* (no observed time; `documentation/open-values.md`).
pub const TORPEDO_TRAIL_LIFETIME: f64 = 90.0;
/// Bubble track strength of every torpedo: the data gives all types the same bubble
/// emitter (`notes/content/units/weapon-models.md`); a steam torpedo's thin white line is its
/// surface strip on top ([`EffectsTracker::set_torpedo_classes`]). Observed in the original
/// (`notes/observed/combat/torpedo-camera.md`): the electric torpedo, which has only the bubbles,
/// leaves a short, faint white streak, fainter than a steam torpedo's wake but visible
/// (historically "no wake", `notes/history/torpedoes.md`); the value is a *guess* fitted to
/// that.
pub const BUBBLE_TRACK: f32 = 0.2;
/// The engines' share of their rated revolutions (`UnitView::shaft_share`) at or below
/// which a funnel gives no smoke: the engines stopped. *Ours.*
const SMOKE_IDLE_SHARE: f64 = 0.02;
/// Strength of a torpedo hit's water column (45 m × strength^(1/3) tall) and fire column,
/// relative to the renderer's reference. Observed by an agent playing the original stock
/// game (2026-12-12, `notes/observed/combat/sinking.md`): a huge white water column and a column
/// of fire across the middle of a C2's hull, both reaching above the masts in the binocular
/// view at 560 m. The values are *our fit* to those pictures.
pub const IMPACT_COLUMN: f32 = 2.5;
/// The impact's column stands this far outside the hull's side, back along the
/// torpedo's run (m; *our fit*: the observed column hid the hull's side, in front of it).
pub const IMPACT_STANDOFF: f64 = 5.0;
/// The impact's water spreads along the hull: side columns this far fore and aft of the
/// hit (m) at [`IMPACT_SIDE_COLUMN`] strength (*our fit*: the observed column covered about
/// a third of the C2's length).
pub const IMPACT_SPREAD: f64 = 14.0;
/// Strength of the side columns.
pub const IMPACT_SIDE_COLUMN: f32 = 1.5;
/// A ship lost within this many seconds of a torpedo hit broke there: a second fireball
/// and smoke at the hit (observed 2026-12-12: the C2 broke in two about 2 s after the
/// impact, fire and smoke on the break, then flash and smoke filled the view).
pub const BREAK_BURST_WINDOW: f64 = 10.0;
/// Strength of that break burst (*our fit* to the observation's shots 2–10 s after the
/// impact: flash and smoke filled the binocular view at 560 m, `tools/local/game/sinking/`
/// comparisons kept locally).
/// Was 2.5: a fireball filling the optic 2 s after the hit, where the observation shows
/// grey smoke and some fire on the break.
pub const BREAK_FIRE: f32 = 1.2;
/// Secondary blasts along the hull after the break burst: (metres from the hit along the
/// hull, seconds after the break, strength). *Our fit* to the same shots: the smoke spread
/// along the middle third of the hull within a few seconds, with burning wreckage thrown
/// out (the "third burning piece" of the observation, `notes/observed/combat/sinking.md`).
pub const BREAK_SECONDARIES: [(f64, f64, f32); 3] =
    [(-14.0, 0.8, 0.8), (11.0, 1.7, 0.6), (-4.0, 3.2, 0.5)];
/// The white-out after a break: a [`PointEffectKind::Flash`] with the last secondary blast
/// (metres from the hit along the hull, seconds after the break). *Our fit* to the hit
/// observed in the original stock game (`notes/observed/combat/sinking.md`, "White-out"):
/// the binocular view turned white 5 to 10 s after the impact (the break about 2 s after
/// it), not at the impact or the break; its cause is not known.
pub const BREAK_FLASH: (f64, f64) = (-4.0, 3.2);
/// Burning oil on the sea (`UnitView::burning_oil`) shows as fires at the sea surface,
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
    /// Boats' vertical motion and deck crossings.
    hulls: HashMap<UnitId, HullTrack>,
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
    torpedo_bubbles: opensh_app::torpedo_bubbles::TorpedoBubbles,
    /// Patches of burning oil seen on the sea, by ship and spill time, with their index in
    /// the ship's list: their smoke lingers after the simulation has put them out
    /// ([`oil_fires`]).
    spills: HashMap<(UnitId, u64), (opensh_sim::fire::BurningOil, u32)>,
    /// The depth charges' effects from the data ([`EffectsTracker::set_charge_effects`];
    /// `None`: OpenSH's own blast, dome and column).
    charges: Option<opensh_app::data_effects::ChargeEffects>,
    /// Land sites hit, by site index: their smoke and fire ([`site_fires`]).
    sites: std::collections::BTreeMap<u32, SiteDamage>,
    /// The player's boat and whether its diesels run ([`EffectsTracker::set_player_diesels`]).
    diesels: Option<(UnitId, bool)>,
    /// The boats' stream nodes' crossings ([`crate::hull_streams::StreamMemory`]; behind a
    /// lock: [`EffectsTracker::build`] takes `&self`).
    streams: StreamLock,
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

/// What a land site under fire shows ([`site_fires`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SiteDamage {
    /// Where it stands (mission frame; `y` its ground).
    pub position: DVec3,
    /// Health 0..1.
    pub health: f64,
    /// When it was destroyed (simulation seconds), if it is.
    pub destroyed_at: Option<f64>,
}

/// The smoke of a land site under fire (`to_render` places a mission-frame point): a
/// damaged site smoulders (a small [`SmokeKind::Fire`] as thick as it is damaged), a
/// destroyed one burns ([`SITE_FIRE_SIZE`]) for [`SITE_BURN`], then its column drifts off;
/// `None` once that is over or for an unhurt site. *Our choice*: the data gives land units
/// no fire or damage look (no wreck model, no zones' fires).
pub fn site_fires(
    site: u32,
    d: &SiteDamage,
    now: f64,
    to_render: impl Fn(DVec3) -> Vec3,
) -> Option<SmokeEmitter> {
    let position = to_render(d.position + DVec3::Y * SITE_FIRE_HEIGHT);
    let seed = site.wrapping_mul(0x5173_1E5D) ^ 0x7369_7465;
    match d.destroyed_at {
        Some(at) => {
            let out_for = (now - at - SITE_BURN).max(0.0) as f32;
            (out_for <= FIRE_SMOKE_LIFE).then_some(SmokeEmitter {
                position,
                velocity: Vec3::ZERO,
                size: SITE_FIRE_SIZE,
                density: 1.0,
                kind: SmokeKind::Fire,
                seed,
                out_for,
            })
        }
        None => {
            let hurt = (1.0 - d.health).clamp(0.0, 1.0) as f32;
            (hurt > 0.0).then_some(SmokeEmitter {
                position,
                velocity: Vec3::ZERO,
                size: SITE_SMOKE_SIZE * hurt.sqrt().max(0.3),
                density: hurt,
                kind: SmokeKind::Fire,
                seed,
                out_for: 0.0,
            })
        }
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
    /// Units of the newest snapshot.
    pub units: &'a [UnitView],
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

/// A class's wake strips from the data by role (`opensh_app::wake_strip::read_unit`; the
/// roles by each strip's height band, `notes/formats/val.md`, "Units"): the hull's (laid
/// with its waterline point at the sea, the surfaced trail), the awash one (a boat's
/// tower strip, laid while the hull is under and the tower cuts the water) and the masts'
/// feathers (a raised periscope's or snorkel's).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ClassStrips {
    /// The hull's strip.
    pub hull: Option<StripRule>,
    /// The tower's, while awash.
    pub awash: Option<StripRule>,
    /// A mast's feather.
    pub mast: Option<StripRule>,
}

/// One wake strip of a class: the renderer's strip and when it is laid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripRule {
    /// Size, time and opacity speeds (m, s, m/s).
    pub strip: HullStrip,
    /// Depths (m) of the strip's node below the sea between which it is laid (`Height`).
    pub depths: Option<[f32; 2]>,
    /// Seconds over which it fades in and out (`1 / FadeInSpeed`, `1 / FadeOutSpeed`).
    pub fade: Option<[f32; 2]>,
}

impl StripRule {
    fn of(w: &opensh_app::wake_strip::WakeData) -> Option<Self> {
        Some(Self {
            strip: w.hull_strip()?,
            depths: w
                .height
                .map(|h| h.map(|v| v * opensh_core::units::WAKE_DATA_UNIT_F32)),
            fade: w.fade_times(),
        })
    }

    /// Whether the strip is laid with its node `depth` metres below the sea.
    pub fn lays_at(&self, depth: f32) -> bool {
        self.depths
            .is_none_or(|[lo, hi]| depth >= lo && depth <= hi)
    }
}

impl ClassStrips {
    /// The roles of a unit's strips: the hull's is laid with its node at the sea (the
    /// widest such), the awash one only below it, the masts' are on masts.
    pub fn of(strips: &[opensh_app::wake_strip::WakeData]) -> Self {
        let widest = |f: &dyn Fn(&opensh_app::wake_strip::WakeData) -> bool| {
            strips
                .iter()
                .filter(|w| f(w))
                .filter_map(StripRule::of)
                .max_by(|a, b| a.strip.half_width.total_cmp(&b.strip.half_width))
        };
        Self {
            hull: widest(&|w| !w.on_mast() && w.lays_at(0.0)),
            awash: widest(&|w| !w.on_mast() && !w.lays_at(0.0)),
            mast: widest(&|w| w.on_mast()),
        }
    }

    /// Whether the data has any strip for the class.
    pub fn any(&self) -> bool {
        self.hull.is_some() || self.awash.is_some() || self.mast.is_some()
    }
}

/// The ship and boat classes' wake strips from the data, by class name: their model's
/// `.val` and its mounted parts' (`opensh_app::wake_strip::read_unit`; a boat's conning
/// tower carries its awash and periscope strips), each read once, when the class's first
/// unit is seen (a class first met later in a campaign included).
#[derive(Debug, Clone, Default)]
pub struct HullStrips {
    /// The classes looked at so far: their strips by role.
    read: HashMap<String, ClassStrips>,
    /// The classes looked at so far: their bow spray generators
    /// (`opensh_app::ship_spray`), `None` without any (the renderer's defaults).
    bows: HashMap<String, Option<BowSpray>>,
    /// The classes looked at so far: all their spray generators (bow, stern, exhaust) as
    /// registered in [`Self::sprays`], `None` without any.
    spray_ids: HashMap<String, Option<opensh_render::HullSprayId>>,
    /// The classes' hull sprays for the renderer ([`EffectsTracker::apply_hull_sprays`]).
    sprays: opensh_app::ship_spray::HullSprayBook,
    /// The book's version last handed to the renderer.
    applied: Option<u64>,
    /// The boat classes looked at so far: their stream sets (`crate::hull_streams`), `None`
    /// without any.
    streams: HashMap<String, Option<std::sync::Arc<crate::hull_streams::StreamSet>>>,
    /// The boat classes looked at so far: their hull bubble nodes
    /// (`opensh_app::hull_bubbles`), `None` without any.
    bubbles: HashMap<String, Option<std::sync::Arc<opensh_app::hull_bubbles::BubbleSet>>>,
}

impl HullStrips {
    /// Reads the strips of the ship and boat classes in `units` (class name, kind, model
    /// path) not looked at yet.
    pub fn read<'a>(
        &mut self,
        vfs: &opensh_vfs::Vfs,
        units: impl IntoIterator<Item = (&'a str, UnitKind, &'a str)>,
    ) {
        for (class, kind, model) in units {
            if self.read.contains_key(class) {
                continue;
            }
            let hull = matches!(kind, UnitKind::Ship | UnitKind::Submarine);
            let strips = if hull {
                ClassStrips::of(&opensh_app::wake_strip::read_unit(vfs, model))
            } else {
                ClassStrips::default()
            };
            tracing::debug!("wake strips of {class} from the data: {strips:?}");
            self.read.insert(class.to_owned(), strips);
            let bow = hull
                .then(|| {
                    opensh_app::ship_spray::bow_spray(&opensh_app::ship_spray::read(vfs, model))
                })
                .flatten();
            tracing::debug!("bow spray of {class} from the data: {bow:?}");
            self.bows.insert(class.to_owned(), bow);
            let spray = hull.then(|| self.sprays.add(vfs, model)).flatten();
            self.spray_ids.insert(class.to_owned(), spray);
            let streams = (kind == UnitKind::Submarine)
                .then(|| crate::hull_streams::read(vfs, model, &mut self.sprays))
                .flatten()
                .map(std::sync::Arc::new);
            self.streams.insert(class.to_owned(), streams);
            let bubbles = (kind == UnitKind::Submarine)
                .then(|| opensh_app::hull_bubbles::read(vfs, model, &mut self.sprays))
                .flatten()
                .map(std::sync::Arc::new);
            self.bubbles.insert(class.to_owned(), bubbles);
        }
    }

    /// The hull bubble nodes of boat class `class`, if read and in the data.
    pub fn bubble_set(&self, class: &str) -> Option<&opensh_app::hull_bubbles::BubbleSet> {
        self.bubbles.get(class).and_then(Option::as_deref)
    }

    /// The stream set of boat class `class`, if read and in the data.
    pub fn stream_set(
        &self,
        class: &str,
    ) -> Option<&std::sync::Arc<crate::hull_streams::StreamSet>> {
        self.streams.get(class).and_then(Option::as_ref)
    }

    /// The registered hull spray of `class` (all its generators), if read and in the data.
    pub fn spray(&self, class: &str) -> Option<opensh_render::HullSprayId> {
        self.spray_ids.get(class).copied().flatten()
    }

    /// Hands the classes' hull sprays to `renderer` when classes were added since the last
    /// call (and the first time).
    pub fn apply_sprays(&mut self, renderer: &mut opensh_render::Renderer) {
        if self.applied != Some(self.sprays.version) {
            self.sprays.apply(renderer);
            self.applied = Some(self.sprays.version);
        }
    }

    /// Sets the strips of `class` (a scenario's own, tests).
    pub fn insert(&mut self, class: &str, strips: ClassStrips) {
        self.read.insert(class.to_owned(), strips);
    }

    /// The hull strip of `class` (its name as in the units), if read and in the data.
    pub fn get(&self, class: &str) -> Option<HullStrip> {
        self.read.get(class).and_then(|c| c.hull).map(|r| r.strip)
    }

    /// Every strip of `class` by role (empty if not read or not in the data).
    pub fn strips(&self, class: &str) -> ClassStrips {
        self.read.get(class).copied().unwrap_or_default()
    }

    /// The bow spray generators of `class` (model frame), if read and in the data.
    pub fn bow(&self, class: &str) -> Option<BowSpray> {
        self.bows.get(class).copied().flatten()
    }
}

/// The wake strips of the ship and boat classes of `state`, read for the classes that have
/// units in it (the rest when their first unit is seen, [`EffectsTracker::stream_hull_strips`]).
pub fn hull_strips(vfs: &opensh_vfs::Vfs, state: &SimState) -> HullStrips {
    let mut strips = HullStrips::default();
    strips.read(
        vfs,
        state.units.iter().map(|u| {
            let c = &state.classes[u.class.0 as usize];
            (c.name.as_str(), u.kind, c.model.as_str())
        }),
    );
    strips
}

/// A torpedo class whose track shows: the steam types (class names with `G7a`, the T I
/// family; `notes/content/rules/boats.md`, `[TORPEDO_TYPE…]`).
pub fn steam_torpedo(class: &str) -> bool {
    class.to_ascii_lowercase().contains("g7a")
}

/// Every torpedo class of `state`: the registered ones and those the boats carry (a class
/// is registered at its first shot).
pub fn torpedo_classes(state: &SimState) -> impl Iterator<Item = &UnitClass> {
    state.classes.iter().chain(state.weapons.torpedo_kinds())
}

/// Compass heading → horizontal unit vector (mission frame `x` east, `z` south).
/// `a` wrapped into `[−π, π)`.
fn wrap_pi(a: f64) -> f64 {
    (a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

fn forward(heading: f64) -> DVec3 {
    heading_vector(heading)
}

/// The sea's height above `p` (its `x, z`): the grids' reference point whose displaced
/// surface point lies there (in a steep sea the drawn surface over a point is several
/// metres of horizontal displacement away from the grid sample at the point itself).
fn surface(sea: Option<&SeaGrids>, p: DVec3) -> f64 {
    sea.map_or(0.0, |s| {
        let at = DVec2::new(p.x, p.z);
        let mut reference = at;
        for _ in 0..3 {
            reference = at - s.displacement_reference(reference).0.as_dvec2();
        }
        f64::from(s.displacement_reference(reference).1)
    })
}

/// How much the waves wash along a hull's waterline (0 … 0.8, the hull water's `wash`):
/// the spread of the sea's height at six points beside the hull (bow, middle and stern,
/// each side), from none below 0.3 m to the most at 2 m (*our fit*: observed in the
/// original stock game, two boats stopped in a 10 m/s wind show a faint rim of disturbed
/// water at the waterline, in a storm some white water round the hull;
/// `notes/observed/presentation/wake.md`). A function of the sea at the game's time.
fn waterline_wash(
    sea: Option<&SeaGrids>,
    centre: DVec3,
    heading: f64,
    length: f32,
    beam: f32,
) -> f32 {
    if sea.is_none() {
        return 0.0;
    }
    let fwd = heading_vector(heading);
    let side = DVec3::new(-fwd.z, 0.0, fwd.x);
    let (half, out) = (0.45 * f64::from(length), 0.5 * f64::from(beam) + 1.0);
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for along in [-half, 0.0, half] {
        for across in [-out, out] {
            let h = surface(sea, centre + fwd * along + side * across);
            lo = lo.min(h);
            hi = hi.max(h);
        }
    }
    let t = ((hi - lo - 0.3) / (2.0 - 0.3)).clamp(0.0, 1.0);
    (0.8 * t * t * (3.0 - 2.0 * t)) as f32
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

/// The piercing part of a boat (`None`: wholly under). Its casing is `FREEBOARD_PER_BEAM`
/// beams above the model's waterline from stem to stern; the tower (round the bridge
/// watch, 14 % of the length) stands to its bridge rail. The whole hull when everything is
/// out.
fn piercing_span(
    pose: &UnitPose,
    shape: &HullShape,
    length: f32,
    beam: f32,
    surface: &dyn Fn(DVec3) -> f64,
) -> Option<Pierce> {
    let deck = (FREEBOARD_PER_BEAM * f64::from(beam)) as f32;
    let stem = shape.centre.z - 0.5 * length;
    // The tower's top: the bridge rail, just under the watch's mount (not the model's top,
    // which counts the masts and periscopes: they leave no wake of the tower's breadth).
    let tower = shape.watch.map(|w| {
        let rail = (w.y + TOWER_RAIL).min(shape.top).max(deck);
        (w.z + 0.03 * length, 0.07 * length, rail)
    });
    let mut span: Option<(f32, f32)> = None;
    // How far the casing and the tower stand out at most (m).
    let (mut casing, mut tower_out) = (0.0f32, 0.0f32);
    for i in 0..=PIERCE_SAMPLES {
        let z = stem + length * i as f32 / PIERCE_SAMPLES as f32;
        let in_tower = tower.is_some_and(|(tz, half, _)| (z - tz).abs() <= half);
        let deck_out = {
            let p = pose_point(pose, Vec3::new(shape.centre.x, deck, z));
            (p.y - surface(p)) as f32
        };
        let out = match tower {
            Some((_, _, height)) if in_tower => {
                let p = pose_point(pose, Vec3::new(shape.centre.x, height, z));
                let out = (p.y - surface(p)) as f32;
                tower_out = tower_out.max(out);
                out
            }
            _ => deck_out,
        };
        casing = casing.max(deck_out);
        if out > 0.0 {
            span = Some(span.map_or((z, z), |(a, b)| (a.min(z), b.max(z))));
        }
    }
    let (front, back) = span?;
    let width = if casing > 0.0 {
        beam * (casing / EXPOSURE_FULL).min(1.0)
    } else {
        TOWER_BEAM * beam * (tower_out / EXPOSURE_FULL).min(1.0)
    };
    let step = length / PIERCE_SAMPLES as f32;
    if back - front >= length - 1.5 * step {
        return Some(Pierce {
            centre: pose_point(pose, shape.centre),
            length,
            local_z: shape.centre.z,
            ends: (stem, stem + length),
            width,
        });
    }
    // Half a sample beyond the outermost piercing points.
    Some(span_of(
        pose,
        shape,
        front - 0.5 * step,
        back + 0.5 * step,
        width,
    ))
}

/// The heads (mission frame) and breadths (m) of a boat's masts: every mast of its model
/// ([`HullShape::masts`]), a periscope raised by its own share (`UnitView::periscopes`, as
/// the world draws it), the others as drawn. A model without masts (a placeholder): the
/// player's periscope head `periscope` metres above the reference point, over the bridge
/// watch.
fn mast_heads(
    u: &UnitView,
    pose: &UnitPose,
    shape: &HullShape,
    periscope: Option<(UnitId, f64)>,
) -> Vec<(DVec3, f32)> {
    use opensh_assets::masts::MastRaise;
    if shape.masts.is_empty() {
        return periscope
            .filter(|(id, _)| *id == u.id)
            .map(|(_, height)| {
                let at = shape.watch.map_or(pose.position, |w| {
                    pose_point(pose, Vec3::new(w.x, 0.0, w.z))
                });
                (DVec3::new(at.x, pose.position.y + height, at.z), 0.0)
            })
            .into_iter()
            .collect();
    }
    shape
        .masts
        .iter()
        .map(|m| {
            let share = match m.raise {
                MastRaise::Periscope(i) => u.periscopes.get(i).copied().unwrap_or(0.0),
                MastRaise::Fixed => 0.0,
            };
            (pose_point(pose, m.head_at(share)), m.width)
        })
        .collect()
}

/// The [`Pierce`] of model-space `z` from `front` to `back` (at least the feather's
/// length).
fn span_of(pose: &UnitPose, shape: &HullShape, front: f32, back: f32, width: f32) -> Pierce {
    let len = (back - front).max(FEATHER_LENGTH);
    let mid = 0.5 * (front + back);
    Pierce {
        centre: pose_point(pose, Vec3::new(shape.centre.x, 0.0, mid)),
        length: len,
        local_z: mid,
        ends: (front, back),
        width,
    }
}

/// Smooths a boat's exposure in time: the wake width follows [`Pierce::width`] with
/// [`EXPOSURE_RISE`] / [`EXPOSURE_FALL`], the span is the newest exposed one (kept while
/// the wash fades). First seen (or after a jump back in time): as it stands, its trail
/// from long ago if the casing is out (`casing_out`), else from now. The new memory and the exposed part to draw
/// (`None` once the width is gone).
fn smooth_exposure(
    memory: Option<Exposure>,
    now: f64,
    pierce: Option<Pierce>,
    pose: &UnitPose,
    shape: &HullShape,
    casing_out: bool,
    [rise, fall]: [f64; 2],
) -> (Exposure, Option<Pierce>) {
    let target = pierce.map_or(0.0, |p| p.width);
    let next = match memory.filter(|m| now >= m.t && now - m.t < 10.0) {
        None => Exposure {
            t: now,
            width: target,
            since: if casing_out { f64::NEG_INFINITY } else { now },
            span: pierce.map_or((0.0, 0.0), |p| p.ends),
        },
        Some(m) => {
            let dt = now - m.t;
            let tau = if target > m.width { rise } else { fall };
            let width = m.width + (target - m.width) * (1.0 - (-dt / tau).exp()) as f32;
            Exposure {
                t: now,
                width,
                since: if m.width < EXPOSURE_GONE {
                    now
                } else {
                    m.since
                },
                span: pierce.map_or(m.span, |p| p.ends),
            }
        }
    };
    let shown = (next.width >= EXPOSURE_GONE).then(|| {
        let ends = pierce.map_or(next.span, |p| p.ends);
        Pierce {
            width: next.width,
            ..pierce.unwrap_or_else(|| span_of(pose, shape, ends.0, ends.1, next.width))
        }
    });
    (next, shown)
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

    /// Takes the ship and boat classes' wake strips (their `.val`'s `ShipWake`:
    /// [`hull_strips`]); a class without one gets the renderer's size rule.
    pub fn set_hull_strips(&mut self, strips: HullStrips) {
        self.hull_strips = strips;
    }

    /// Takes the depth charges' effects of the data (`opensh_app::data_effects`; registered
    /// with the renderer): with the blast and the sea's answer the charges show them instead
    /// of OpenSH's own ([`depth_charge_bursts`]).
    pub fn set_charge_effects(&mut self, charges: opensh_app::data_effects::ChargeEffects) {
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

    /// Samples the trails from a snapshot (call with every published snapshot, or at least
    /// every [`TRAIL_INTERVAL`]); forgets units that are gone and old samples.
    pub fn observe(&mut self, snap: &Snapshot) {
        let now = snap.tick.seconds();
        // Land sites under fire: kept while hurt (a site the snapshot no longer lists,
        // streamed out with its group, is dropped).
        self.sites
            .retain(|k, _| snap.land.iter().any(|s| s.site == *k));
        for s in snap.land.iter().filter(|s| s.destroyed || s.health < 1.0) {
            let e = self.sites.entry(s.site).or_insert(SiteDamage {
                position: s.position,
                health: s.health,
                destroyed_at: None,
            });
            e.position = s.position;
            e.health = s.health;
            if s.destroyed && e.destroyed_at.is_none() {
                e.destroyed_at = Some(now);
            }
        }
        // Burning oil: remembered until its column has drifted off ([`oil_out_for`]).
        for u in &snap.units {
            for (k, o) in u.burning_oil.iter().enumerate() {
                self.spills.insert((o.source, o.since.0), (*o, k as u32));
            }
        }
        self.spills
            .retain(|_, (o, _)| oil_out_for(o, now) <= FIRE_SMOKE_LIFE);
        self.hulls.retain(|id, _| {
            snap.units
                .iter()
                .any(|u| u.id == *id && u.alive && !u.removed)
        });
        // The stream sets' nodes crossing the calm sea as the boats dive and surface.
        {
            let streams = self.streams.0.get_mut().unwrap_or_else(|e| e.into_inner());
            streams.retain(|id| {
                snap.units
                    .iter()
                    .any(|u| u.id == id && u.alive && !u.removed)
            });
            for u in snap
                .units
                .iter()
                .filter(|u| u.kind == UnitKind::Submarine && u.alive && !u.removed)
            {
                if let Some(set) = self.hull_strips.stream_set(&u.class) {
                    streams.observe(now, u, set);
                }
            }
        }
        for u in snap
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::Submarine && u.alive && !u.removed)
        {
            // The calm-water height: a surfaced boat riding the waves neither dives nor
            // surfaces with every crest (the wave heave is not a crossing).
            let calm_y = u.position.y - u.heave;
            let above = deck_height(u.beam, calm_y) > 0.0;
            let track = self.hulls.entry(u.id).or_insert(HullTrack {
                t: now,
                y: calm_y,
                rate: 0.0,
                above,
                crossed: None,
            });
            let dt = now - track.t;
            if dt < 0.0 {
                // A restart: forget the history.
                *track = HullTrack {
                    t: now,
                    y: calm_y,
                    rate: 0.0,
                    above,
                    crossed: None,
                };
            } else if dt > 0.0 {
                let rate = (calm_y - track.y) / dt;
                let k = (dt / 2.0).min(1.0);
                track.rate += (rate - track.rate) * k;
                if above != track.above {
                    track.crossed = Some(now);
                }
                *track = HullTrack {
                    t: now,
                    y: calm_y,
                    above,
                    ..*track
                };
            }
        }
        self.headings
            .retain(|id, _| snap.units.iter().any(|u| u.id == *id && !u.removed));
        for u in snap
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::Ship && u.alive)
        {
            self.headings.insert(u.id, u.heading);
        }
        // A torpedo that is gone leaves its trail to fade; units no longer reported, or
        // stopped, free theirs.
        for u in &snap.units {
            let spent = u.kind == UnitKind::Torpedo && (!u.alive || u.removed);
            if spent && let Some(samples) = self.trails.remove(&u.id).filter(|t| !t.is_empty()) {
                let kind = self.torpedo_wake(&u.class, u.position.y.min(0.0).abs() as f32);
                self.spent.entry(u.id).or_insert(SpentTrail {
                    end: now,
                    position: u.position,
                    heading: u.heading,
                    kind,
                    samples,
                });
            }
        }
        self.spent
            .retain(|_, s| now >= s.end && now - s.end <= TORPEDO_TRAIL_LIFETIME);
        let present: std::collections::HashSet<UnitId> = snap
            .units
            .iter()
            .filter(|u| !u.removed)
            .map(|u| u.id)
            .collect();
        self.trails.retain(|id, _| present.contains(id));
        self.seen.retain(|id, _| present.contains(id));
        for u in &snap.units {
            let moving = u.alive && !u.removed && u.speed.abs() > 0.1;
            if !moving {
                self.trails.remove(&u.id);
                self.seen.remove(&u.id);
                continue;
            }
            let trail = self.trails.entry(u.id).or_default();
            let seen = self.seen.insert(u.id, (now, u.position, u.heading));
            // A sample from the future (a restart) or one the unit cannot have come from
            // (a teleport, a slot taken by another unit) starts a new trail: kept, it would
            // draw a foam band from the old place to the new, ahead of the bow too.
            let jumped = trail.front().is_some_and(|(t, p, ..)| {
                let dt = now - t;
                dt < 0.0 || (u.position - *p).length() > TRAIL_JUMP_M + 2.0 * u.speed.abs() * dt
            });
            if jumped {
                trail.clear();
            }
            let from = seen.filter(|(t, _, _)| *t < now && !jumped && !trail.is_empty());
            let Some((t0, p0, h0)) = from else {
                if trail.is_empty() {
                    trail.push_front(trail_sample(now, u.position, u.heading));
                }
                continue;
            };
            // Every TRAIL_INTERVAL, and more often while the unit turns (a hard-over boat,
            // a torpedo's gyro turn), so the renderer's curve keeps the arc; on the lattice
            // of simulation time between the last snapshot and this one.
            let turn = wrap_pi(u.heading - h0);
            let start = t0.max(now - TRAIL_LIFETIME);
            let mut k = (start / TRAIL_LATTICE).floor() + 1.0;
            while k * TRAIL_LATTICE <= now {
                let tau = k * TRAIL_LATTICE;
                k += 1.0;
                let a = (tau - t0) / (now - t0);
                let heading = h0 + turn * a;
                if trail.front().is_none_or(|(t, _, h, _)| {
                    tau - t >= TRAIL_INTERVAL
                        || (tau - t >= TRAIL_TURN_MIN_INTERVAL
                            && wrap_pi(heading - h).abs() >= TRAIL_TURN_STEP)
                }) {
                    trail.push_front(trail_sample(tau, p0.lerp(u.position, a), heading));
                }
            }
            while trail.back().is_some_and(|(t, ..)| now - t > TRAIL_LIFETIME)
                || trail.len() > MAX_TRAIL_POINTS
            {
                trail.pop_back();
            }
        }
        self.bursts.retain(|b| !b.over(now));
        // A hit no loss followed within the window no longer matters.
        self.hits
            .retain(|_, (t, _)| now >= *t && now - *t <= BREAK_BURST_WINDOW);
    }

    fn burst(
        &mut self,
        kind: PointEffectKind,
        position: DVec3,
        on_surface: bool,
        start: f64,
        strength: f32,
    ) {
        self.count = self.count.wrapping_add(1);
        self.bursts.push(Burst {
            kind,
            position,
            on_surface,
            start,
            strength,
            seed: self.count.wrapping_mul(0x9E37_79B9),
        });
    }

    /// Starts the bursts of `events`.
    pub fn on_events(&mut self, events: &[SimEvent]) {
        crate::launch::record(&mut self.launches, events);
        for e in events {
            let t = e.tick.seconds();
            match e.kind {
                SimEventKind::TorpedoHit {
                    position,
                    target,
                    torpedo,
                } => {
                    // The water is thrown up outside the hull's side, towards where the
                    // torpedo came from (its last heading), so the column stands in front
                    // of the hull as seen from the shooter.
                    let back = self
                        .trails
                        .get(&torpedo)
                        .and_then(|t| t.front())
                        .map_or(DVec3::ZERO, |&(_, _, h, _)| -forward(h) * IMPACT_STANDOFF);
                    let column = position + back;
                    self.burst(PointEffectKind::WaterColumn, column, true, t, IMPACT_COLUMN);
                    if let Some(&h) = self.headings.get(&target) {
                        for side in [-1.0, 1.0] {
                            let p = column + forward(h) * (side * IMPACT_SPREAD);
                            self.burst(
                                PointEffectKind::WaterColumn,
                                p,
                                true,
                                t,
                                IMPACT_SIDE_COLUMN,
                            );
                        }
                    }
                    // No fireball of its own: the data's torpedo explosion
                    // (`@ref_torp_great_explosion`) is white water and a white splash; the
                    // fire comes with a break (a fire burst there, below) and the fires it
                    // starts. Where a break would burst: a few metres above the waterline.
                    let up = DVec3::new(position.x, position.y.max(0.0) + 3.0, position.z);
                    self.hits.insert(target, (t, up));
                }
                SimEventKind::Sunk { unit } => {
                    if let Some((hit, at)) = self.hits.remove(&unit)
                        && (0.0..=BREAK_BURST_WINDOW).contains(&(t - hit))
                    {
                        self.burst(PointEffectKind::Explosion, at, false, t, BREAK_FIRE);
                        let along = self.headings.get(&unit).map_or(DVec3::X, |&h| forward(h));
                        for (d, delay, strength) in BREAK_SECONDARIES {
                            let p = at + along * d;
                            self.burst(PointEffectKind::Explosion, p, false, t + delay, strength);
                        }
                        let (d, delay) = BREAK_FLASH;
                        self.burst(
                            PointEffectKind::Flash,
                            at + along * d,
                            false,
                            t + delay,
                            1.0,
                        );
                    }
                }
                SimEventKind::DepthChargeDetonated { position, .. }
                | SimEventKind::MineDetonated { position, .. } => {
                    // At its depth under water, then the sea's answer above it (a mine
                    // goes off like a charge at its depth).
                    for b in depth_charge_bursts(-position.y, self.charges.as_ref()) {
                        self.burst(b.kind, position, b.on_surface, t + b.delay, b.strength);
                    }
                }
                SimEventKind::StoreHit { position, .. } => {
                    self.burst(
                        PointEffectKind::Explosion,
                        position,
                        false,
                        t,
                        BOMB_STRENGTH,
                    );
                }
                // A land site destroyed: its magazine or structure goes up (*our choice*:
                // a bomb's explosion, the data has no land unit's).
                SimEventKind::LandSiteDestroyed { position, .. } => {
                    let up = position + DVec3::Y * SITE_FIRE_HEIGHT;
                    self.burst(PointEffectKind::Explosion, up, false, t, BOMB_STRENGTH);
                }
                SimEventKind::DepthChargeLaunched { position, .. } => {
                    match self.charges {
                        // The data's splash, and its bubbles a little under the entry (*our
                        // pairing*: the sinking charge's).
                        Some(c) => {
                            if let Some(id) = c.splash {
                                self.burst(PointEffectKind::Data(id), position, true, t, 1.0);
                            }
                            if let Some(id) = c.bubbles {
                                let below = position - DVec3::Y * CHARGE_BUBBLES_DEPTH;
                                self.burst(PointEffectKind::Data(id), below, false, t, 1.0);
                            }
                        }
                        None => self.burst(PointEffectKind::ShellSplash, position, true, t, 0.02),
                    }
                }
                _ => {}
            }
        }
    }

    /// The torpedo launches of the last seconds (`crate::launch`).
    pub fn launches(&self) -> &[crate::launch::Launch] {
        &self.launches
    }

    /// Sets the data's bubbles of the tubes and torpedoes (`opensh_app::torpedo_bubbles`).
    pub fn set_torpedo_bubbles(&mut self, bubbles: opensh_app::torpedo_bubbles::TorpedoBubbles) {
        self.torpedo_bubbles = bubbles;
    }

    /// The data's bubbles of the tubes and torpedoes ([`Self::set_torpedo_bubbles`]).
    pub fn torpedo_bubbles(&self) -> &opensh_app::torpedo_bubbles::TorpedoBubbles {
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

    /// A frame that shows no outside view (a room, a full-screen page): nothing is built,
    /// only the boats' exposures follow the sea as [`Self::build`] would, so their wakes
    /// and trails go on from the right state when the world shows again.
    pub fn record_hidden(&self, input: &EffectsInput<'_>) {
        let mut memory = self.exposure.lock();
        if !memory.is_empty() {
            let posed: HashSet<UnitId> = input.poses.iter().map(|p| p.id).collect();
            memory.retain(|id, _| posed.contains(id));
        }
        for pose in input.poses {
            let Some(u) = input.units.get(pose.id.index()).filter(|u| {
                u.id == pose.id && !u.removed && u.kind == UnitKind::Submarine && u.alive
            }) else {
                continue;
            };
            let shape = (input.shape)(u);
            let length = if u.length > 0.0 {
                u.length as f32
            } else {
                shape.length
            };
            let beam = if u.beam > 0.0 {
                u.beam as f32
            } else {
                shape.beam
            };
            let pierce = piercing_span(pose, shape, length, beam, &|p| surface(input.sea, p));
            self.step_exposure(&mut memory, input.time, u, pose, shape, pierce, beam);
        }
    }

    /// Smooths a live boat's exposure to `pierce` at `time` in `memory`: the part shown and
    /// when the exposure began.
    #[allow(clippy::too_many_arguments)]
    fn step_exposure(
        &self,
        memory: &mut HashMap<UnitId, Exposure>,
        time: f64,
        u: &UnitView,
        pose: &UnitPose,
        shape: &HullShape,
        pierce: Option<Pierce>,
        beam: f32,
    ) -> (Option<Pierce>, f64) {
        let class_strips = self.hull_strips.strips(&u.class);
        let casing_out = pierce.is_some_and(|p| p.width > TOWER_BEAM * beam);
        // The data's fade times of the strip laid (the hull's, else the tower's): three
        // time constants of the smoothing.
        let fade = class_strips
            .hull
            .or(class_strips.awash)
            .and_then(|r| r.fade)
            .map(|[up, down]| {
                [
                    f64::from(up / 3.0).clamp(0.05, 30.0),
                    f64::from(down / 3.0).clamp(0.05, 30.0),
                ]
            })
            .unwrap_or([EXPOSURE_RISE, EXPOSURE_FALL]);
        let (next, shown) = smooth_exposure(
            memory.get(&u.id).copied(),
            time,
            pierce,
            pose,
            shape,
            casing_out,
            fade,
        );
        memory.insert(u.id, next);
        (shown, next.since)
    }

    /// The effects of a frame.
    pub fn build(&self, input: &EffectsInput<'_>) -> EffectsBuffers {
        let mut out = EffectsBuffers {
            time: input.time,
            wind: Vec3::new(input.wind.x as f32, 0.0, input.wind.y as f32),
            ..EffectsBuffers::default()
        };
        let rel = |p: DVec3| (p - input.origin).as_vec3();
        let mut memory = self.exposure.lock();
        let mut streams = self.streams.lock();
        // Only boats have an exposure: a few entries against every pose of the frame.
        if !memory.is_empty() {
            let posed: HashSet<UnitId> = input.poses.iter().map(|p| p.id).collect();
            memory.retain(|id, _| posed.contains(id));
        }
        for pose in input.poses {
            let Some(u) = input
                .units
                .get(pose.id.index())
                .filter(|u| u.id == pose.id && !u.removed)
            else {
                continue;
            };
            let shape = (input.shape)(u);
            let length = if u.length > 0.0 {
                u.length as f32
            } else {
                shape.length
            };
            let beam = if u.beam > 0.0 {
                u.beam as f32
            } else {
                shape.beam
            };
            // Calm-water depth of the reference point (the wave heave left out).
            let depth = u.heave - pose.position.y;
            let speed = u.speed.max(0.0);
            // The samples are of the reference point; the wake sits at `at` (the hull
            // centre, the periscope): each sample is moved by that offset turned to the
            // sample's heading, so the track runs through the wake's own point (a model
            // whose origin is far from its centre otherwise drew the track ahead of it).
            let trail = |pose: &UnitPose, at: DVec3, since: f64| -> Vec<TrailPoint> {
                let d = at - pose.position;
                let (sin_now, cos_now) = pose.heading.sin_cos();
                self.trails.get(&pose.id).map_or_else(Vec::new, |t| {
                    t.iter()
                        .filter(|(when, ..)| input.time - when > 0.0 && *when >= since)
                        .map(|(when, p, _, (sin_h, cos_h))| {
                            // The turn since the sample, sin and cos of `h − heading`.
                            let s = sin_h * cos_now - cos_h * sin_now;
                            let c = cos_h * cos_now + sin_h * sin_now;
                            let x = p.x + d.x * c - d.z * s;
                            let z = p.z + d.z * c + d.x * s;
                            TrailPoint {
                                position: Vec2::new(
                                    (x - input.origin.x) as f32,
                                    (z - input.origin.z) as f32,
                                ),
                                age: (input.time - when) as f32,
                            }
                        })
                        .collect()
                })
            };
            // The class's wake strips from the data: the hull's for a surface wake of
            // (nearly) the whole hull, the awash one for a boat's tower alone, a mast's for
            // a feather (`FEATHER_LENGTH` long).
            let class_strips = self.hull_strips.strips(&u.class);
            let unit_beam = beam;
            let strip_of = |kind: WakeKind, beam: f32, length: f32| {
                if kind != WakeKind::Hull {
                    None
                } else if beam >= 0.8 * unit_beam {
                    class_strips.hull
                } else if length <= FEATHER_LENGTH {
                    class_strips.mast
                } else {
                    class_strips.awash
                }
                .map(|r| r.strip)
            };
            // Its bow spray generators likewise, placed ahead of the wake's point `at`.
            let class_bow = self.hull_strips.bow(&u.class);
            let class_spray = self.hull_strips.spray(&u.class);
            // A boat's diesels: the player's as the boat says, another boat's while under
            // way (a surfaced boat runs on them).
            let exhaust = if u.kind != UnitKind::Submarine || !u.alive {
                0.0
            } else {
                match self.diesels {
                    Some((id, on)) if id == u.id => {
                        if on {
                            u.shaft_share.clamp(0.0, 1.0).max(0.1) as f32
                        } else {
                            0.0
                        }
                    }
                    _ => u.shaft_share.clamp(0.0, 1.0) as f32,
                }
            };
            let bow_of = |kind: WakeKind, at: DVec3, beam: f32| {
                class_bow
                    .filter(|_| kind == WakeKind::Hull && beam >= 0.8 * unit_beam)
                    .map(|b| {
                        let ahead = |p: DVec3| (p - at).dot(heading_vector(pose.heading)) as f32;
                        let mut r = b.to_render(ahead(pose_point(pose, b.position)));
                        r.spray = class_spray;
                        r.model_ahead = ahead(pose_point(pose, glam::Vec3::ZERO));
                        // Where the hull is now (a diving boat's bow goes under before
                        // its tower): the origin's height and the rise ahead of it.
                        let origin = pose_point(pose, glam::Vec3::ZERO).y;
                        let ahead10 = pose_point(pose, glam::Vec3::new(0.0, 0.0, -10.0)).y;
                        r.attitude = Some([origin as f32, ((ahead10 - origin) / 10.0) as f32]);
                        r.exhaust = exhaust;
                        r
                    })
            };
            // A wake whose trail starts at `since` (simulation seconds).
            let wake_since = |kind: WakeKind,
                              at: DVec3,
                              beam: f32,
                              length: f32,
                              since: f64,
                              out: &mut EffectsBuffers| {
                out.trails.push(trail(pose, at, since));
                out.wakes.push((
                    WakeSpec {
                        position: rel(at),
                        heading: pose.heading as f32,
                        speed: speed as f32,
                        beam,
                        length,
                        kind,
                        hull_strip: strip_of(kind, beam, length),
                        bow_spray: bow_of(kind, at, beam),
                    },
                    out.trails.len() - 1,
                ));
            };
            let wake =
                |kind: WakeKind, at: DVec3, beam: f32, length: f32, out: &mut EffectsBuffers| {
                    out.trails.push(trail(pose, at, f64::NEG_INFINITY));
                    out.wakes.push((
                        WakeSpec {
                            position: rel(at),
                            heading: pose.heading as f32,
                            speed: speed as f32,
                            beam,
                            length,
                            kind,
                            hull_strip: strip_of(kind, beam, length),
                            bow_spray: bow_of(kind, at, beam),
                        },
                        out.trails.len() - 1,
                    ));
                };
            let centre = pose_point(pose, shape.centre);
            let pierce = if u.kind == UnitKind::Submarine && u.alive {
                piercing_span(pose, shape, length, beam, &|p| surface(input.sea, p))
            } else {
                None
            };
            // The exposed part as it shows: smoothed in time, as wide as the part that is
            // out and as far as it is out.
            let (shown, since) = if u.kind == UnitKind::Submarine && u.alive {
                self.step_exposure(&mut memory, input.time, u, pose, shape, pierce, beam)
            } else {
                (None, f64::NEG_INFINITY)
            };
            match u.kind {
                UnitKind::Torpedo if u.alive => {
                    wake(
                        self.torpedo_wake(&u.class, depth as f32),
                        pose.position,
                        2.0 * TORPEDO_HALF.x,
                        2.0 * TORPEDO_HALF.z,
                        &mut out,
                    );
                }
                UnitKind::Torpedo => {}
                UnitKind::Ship if u.alive && speed > 0.1 => {
                    wake(WakeKind::Hull, centre, beam, length, &mut out);
                }
                UnitKind::Submarine if u.alive && speed > 0.1 => {
                    // Only the part of the hull piercing the sea makes a surface wake: as the
                    // boat dives its front retreats aft with the waterline, the tower's own
                    // when only the tower is out, none once it is under.
                    match shown {
                        Some(span) => wake_since(
                            WakeKind::Hull,
                            span.centre,
                            span.width.max(FEATHER_BEAM),
                            span.length,
                            since,
                            &mut out,
                        ),
                        // With the data's strips: none is laid once the hull and tower
                        // are under (their height bands end above periscope depth; only
                        // the masts' feathers below). Without: the older pale band.
                        None if !class_strips.any() && depth <= SUBMERGED_WAKE_DEPTH => wake(
                            WakeKind::Submerged {
                                depth: depth as f32,
                            },
                            centre,
                            beam,
                            length,
                            &mut out,
                        ),
                        None => {}
                    }
                    if shown.is_none() {
                        // Each mast whose head is above the water leaves its own feather:
                        // a narrow hull whose stem is at the head (a little behind its
                        // front), nothing ahead of it.
                        for (head, width) in mast_heads(u, pose, shape, input.periscope) {
                            if head.y > surface(input.sea, head) {
                                let fwd = forward(pose.heading);
                                let at = DVec3::new(head.x, 0.0, head.z)
                                    - fwd * (0.5 * f64::from(FEATHER_LENGTH) + FEATHER_SET_BACK);
                                let beam = width.max(FEATHER_BEAM);
                                wake(WakeKind::Hull, at, beam, FEATHER_LENGTH, &mut out);
                            }
                        }
                    }
                }
                _ => {}
            }
            // The hull in the water.
            if u.alive && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine) {
                let deck = if u.kind == UnitKind::Ship {
                    Some(SHIP_DECK)
                } else {
                    (depth <= HULL_WATER_DEPTH).then(|| deck_height(f64::from(beam), -depth) as f32)
                };
                if let Some(deck) = deck {
                    let track = self.hulls.get(&u.id);
                    let freeboard = (FREEBOARD_PER_BEAM * f64::from(beam)) as f32;
                    // A boat partly under: the waves and the white water of the part that
                    // still pierces the sea (not of the whole hull out to the drowned bow).
                    let (wet_centre, wet_length, wet_z) = match pierce {
                        Some(span) => (span.centre, span.length, span.local_z),
                        None => (centre, length, shape.centre.z),
                    };
                    let tower = shape.watch.map_or(0.0, |w| wet_z - w.z);
                    out.hulls.push(HullWater {
                        position: rel(DVec3::new(wet_centre.x, 0.0, wet_centre.z)),
                        heading: pose.heading as f32,
                        speed: speed as f32,
                        length: wet_length,
                        beam,
                        deck,
                        rise_rate: track.map_or(0.0, |t| t.rate as f32),
                        crossing_age: track
                            .and_then(|t| t.crossed)
                            .map_or(f32::INFINITY, |c| (input.time - c).max(0.0) as f32),
                        tower,
                        tower_height: if u.kind == UnitKind::Submarine {
                            (shape.top - freeboard).clamp(0.0, 8.0)
                        } else {
                            0.0
                        },
                        seed: u.id.0.wrapping_mul(2_654_435_761),
                        wash: waterline_wash(input.sea, wet_centre, pose.heading, wet_length, beam),
                    });
                }
            }
            // The water its stream set pours out of the hull after its nodes crossed the sea.
            if u.kind == UnitKind::Submarine
                && u.alive
                && depth <= HULL_WATER_DEPTH
                && let Some(set) = self.hull_strips.stream_set(&u.class)
            {
                // The boat's own water as drawn (pushed just above, if any; its seed is the
                // unit's).
                let hull = out
                    .hulls
                    .last()
                    .filter(|h| h.seed == u.id.0.wrapping_mul(2_654_435_761))
                    .copied();
                // Its data draws the water off its casing: none of ours.
                if let Some(h) = hull {
                    out.streamed_hulls.push(h.position);
                }
                streams.step(
                    input.time,
                    u,
                    pose,
                    set,
                    input.origin,
                    &|p| surface(input.sea, p),
                    input.sea,
                    hull.as_ref(),
                    &mut out.streams,
                );
            }
            // The bubbles rising off its casing while under the sea (the renderer shows only
            // the nodes under it).
            if u.kind == UnitKind::Submarine
                && u.alive
                && let Some(set) = self.hull_strips.bubble_set(&u.class)
            {
                let turn = opensh_sim::pose::pose_rotation(pose.heading, pose.pitch, pose.roll);
                let velocity = (forward(pose.heading) * u.speed).as_vec3();
                for (i, n) in set.nodes.iter().enumerate() {
                    out.bubbles.push(opensh_render::HullBubble {
                        spray: set.spray,
                        emitter: n.emitter,
                        position: rel(pose_point(pose, n.position)),
                        basis: glam::Mat3::from_quat(turn * n.rotation),
                        velocity,
                        seed: u.id.0.wrapping_mul(2_654_435_761) ^ (i as u32).wrapping_mul(97),
                    });
                }
            }
            // Funnel smoke: by the engines, not the hull's speed (a ship working up from
            // rest smokes at once, one drifting with her engines stopped does not).
            if u.kind != UnitKind::Ship || !u.alive || u.shaft_share <= SMOKE_IDLE_SHARE {
                continue;
            }
            let top = shape.top.max(2.0);
            let velocity = (forward(pose.heading) * u.speed).as_vec3();
            let seed = u.id.0.wrapping_mul(7919);
            let density = (0.25 + 0.75 * u.shaft_share).clamp(0.2, 1.0) as f32;
            let size = (0.22 * beam).clamp(1.5, 6.0);
            let midships = [Vec3::new(shape.centre.x, 0.7 * top, shape.centre.z)];
            let outlets: &[Vec3] = if shape.funnels.is_empty() {
                &midships
            } else {
                &shape.funnels
            };
            for (i, o) in outlets.iter().enumerate() {
                out.smoke.push(SmokeEmitter {
                    position: rel(pose_point(pose, *o)),
                    velocity,
                    size,
                    density,
                    kind: SmokeKind::Funnel,
                    seed: seed.wrapping_add(i as u32),
                    out_for: 0.0,
                });
            }
        }
        // Spent torpedoes' trails, fading from their oldest end (the renderer drops points
        // past the lifetime; the end point itself is as old as the torpedo's end).
        let mut spent: Vec<(&UnitId, &SpentTrail)> = self.spent.iter().collect();
        spent.sort_by_key(|(id, _)| **id);
        for (_, s) in spent {
            let gone = input.time - s.end;
            if !(0.0..=TORPEDO_TRAIL_LIFETIME).contains(&gone) {
                continue;
            }
            out.trails.push(
                s.samples
                    .iter()
                    .filter(|(when, ..)| input.time - when > gone)
                    .map(|(when, p, ..)| TrailPoint {
                        position: Vec2::new(
                            (p.x - input.origin.x) as f32,
                            (p.z - input.origin.z) as f32,
                        ),
                        age: (input.time - when) as f32,
                    })
                    .collect(),
            );
            out.wakes.push((
                WakeSpec {
                    position: rel(s.position),
                    heading: s.heading as f32,
                    speed: 0.0,
                    beam: 2.0 * TORPEDO_HALF.x,
                    length: 2.0 * TORPEDO_HALF.z,
                    kind: s.kind,
                    hull_strip: None,
                    bow_spray: None,
                },
                out.trails.len() - 1,
            ));
        }
        // Land sites under fire: smouldering or burning.
        for (k, d) in &self.sites {
            out.smoke.extend(site_fires(*k, d, input.time, rel));
        }
        // Burning oil on the sea: fires at the surface over the patch, and the columns
        // of patches the simulation has put out, still drifting off.
        let on_sea = |p: DVec3| rel(DVec3::new(p.x, surface(input.sea, p), p.z));
        let mut shown = HashSet::new();
        for u in input.units {
            for (k, o) in u.burning_oil.iter().enumerate() {
                shown.insert((o.source, o.since.0));
                out.smoke
                    .extend(oil_fires(o, u.id.0, k as u32, input.time, on_sea));
            }
        }
        let mut gone: Vec<_> = self
            .spills
            .iter()
            .filter(|(key, _)| !shown.contains(*key))
            .collect();
        gone.sort_by_key(|(key, _)| **key);
        for (_, (o, k)) in gone {
            let out_for = oil_out_for(o, input.time);
            if out_for > 0.0 && out_for <= FIRE_SMOKE_LIFE {
                out.smoke
                    .extend(oil_fires(o, o.source.0, *k, input.time, on_sea));
            }
        }
        for b in &self.bursts {
            let age = input.time - b.start;
            if age < 0.0 || b.over(input.time) {
                continue;
            }
            let mut p = b.position;
            if b.on_surface {
                p.y = surface(input.sea, p);
            }
            out.points.push(PointEffect {
                kind: b.kind,
                position: rel(p),
                age: age as f32,
                strength: b.strength,
                seed: b.seed,
            });
        }
        out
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

/// The fires of a patch of burning oil (`to_render` places a mission-frame point on the
/// sea surface in the render frame): one at the centre, the others spread over the inner
/// part of the patch at seeded angles, each a [`SmokeKind::Fire`] (flames and a black
/// column) about half as wide as its share of the patch (*our fit* to the observed fire
/// on the water by the broken C2: one tall column, not a wall of flame). At `now` past
/// the patch's full burn the flames are out and its column lingers ([`oil_out_for`]).
pub fn oil_fires(
    oil: &opensh_sim::fire::BurningOil,
    unit: u32,
    k: u32,
    now: f64,
    to_render: impl Fn(DVec3) -> Vec3,
) -> Vec<SmokeEmitter> {
    let n = ((oil.radius / OIL_FIRE_SPACING).ceil() as usize).clamp(1, OIL_FIRES);
    let seed = unit.wrapping_mul(0x2C1B_3C6D) ^ k.wrapping_mul(0x297A_2D39) ^ 0x6f69_6c66;
    let out_for = oil_out_for(oil, now);
    // The column in the air came from the full fire; nothing new rises once it is out.
    let intensity = if out_for > 0.0 {
        1.0
    } else {
        oil.intensity.clamp(0.0, 1.0)
    };
    let size = ((0.6 * oil.radius / n as f64).clamp(3.0, 8.0) * intensity.sqrt()) as f32;
    (0..n)
        .map(|j| {
            let p = if j == 0 {
                oil.position
            } else {
                let a = std::f64::consts::TAU
                    * (j as f64 / (n - 1) as f64 + f64::from(seed % 997) / 997.0);
                let r = 0.55 * oil.radius;
                oil.position + DVec3::new(a.cos() * r, 0.0, a.sin() * r)
            };
            SmokeEmitter {
                position: to_render(p),
                velocity: Vec3::ZERO,
                size,
                density: intensity as f32,
                kind: SmokeKind::Fire,
                seed: seed.wrapping_add(j as u32 * 7919),
                out_for,
            }
        })
        .collect()
}

/// Seconds since a patch of burning oil went out as drawn (0 while it burns): its flames
/// end when the simulation's oil begins to die down ([`opensh_sim::fire::BurningOil::burn`],
/// from the data's burning-oil life), and its black column then drifts off over the
/// renderer's [`FIRE_SMOKE_LIFE`] instead of vanishing with the patch.
pub fn oil_out_for(oil: &opensh_sim::fire::BurningOil, now: f64) -> f32 {
    (now - oil.since.seconds() - oil.burn).max(0.0) as f32
}

pub use opensh_app::charge_bursts::{
    CHARGE_BUBBLES_DEPTH, COLUMN_DEPTH, ChargeBurst, DEPTH_CHARGE_STRENGTH, DOME_DEPTH,
    SILENT_DEPTH, depth_charge_bursts,
};

/// Hands the weapons' effects of the data (`opensh_app::data_effects`; the same set the
/// renderer was given) to the effects and combat trackers.
pub fn use_data_effects(
    set: &opensh_app::data_effects::DataEffectSet,
    effects: &mut EffectsTracker,
    combat: &mut crate::combat::CombatTracker,
) {
    effects.set_charge_effects(set.roles.charges);
    effects.set_torpedo_bubbles(set.roles.torpedoes.clone());
    combat.set_data_effects(set.roles.clone(), set.durations());
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_assets::masts::{MastRaise, WaterlineMast};
    use opensh_sim::Tick;

    fn unit(id: u32, kind: UnitKind, speed: f64, y: f64) -> UnitView {
        UnitView {
            id: UnitId(id),
            kind,
            class: "G7e_TII".into(),
            position: DVec3::new(0.0, y, 0.0),
            speed,
            length: 60.0,
            beam: 8.0,
            ..UnitView::default()
        }
    }

    /// A steam class with the stock data's surface strip and an electric one without.
    fn steam_and_electric() -> Vec<UnitClass> {
        use opensh_sim::weapons::{SurfaceWake, TorpedoParams};
        let class = |name: &str, surface_wake| UnitClass {
            name: name.into(),
            model: String::new(),
            params: ClassParams::Torpedo(TorpedoParams {
                surface_wake,
                ..TorpedoParams::default()
            }),
        };
        vec![
            class(
                "G7a_TI",
                Some(SurfaceWake {
                    half_width: 1.5,
                    time: 5.0,
                    opacity: Some([2.0, 50.0]),
                    depths: Some([0.0, 100.0]),
                }),
            ),
            class("G7e_TII", None),
        ]
    }

    #[test]
    fn only_torpedo_classes_with_a_strip_in_the_data_lay_one() {
        let mut t = EffectsTracker::default();
        let steam = WakeKind::Bubbles {
            visibility: BUBBLE_TRACK,
            strip: Some(WakeStrip {
                half_width: 1.5,
                time: 5.0,
                opacity: Some([2.0, 50.0]),
            }),
        };
        let plain = WakeKind::Bubbles {
            visibility: BUBBLE_TRACK,
            strip: None,
        };
        // Before the classes are known: bubbles only.
        assert_eq!(t.torpedo_wake("G7a_TI", 3.0), plain);
        t.set_torpedo_classes(&steam_and_electric());
        assert_eq!(t.torpedo_wake("g7a_ti", 3.0), steam);
        assert_eq!(t.torpedo_wake("G7e_TII", 3.0), plain);
        // The data's depths 0 … 10 (0 to 100 m): laid at any running depth.
        assert_eq!(t.torpedo_wake("G7a_TI", 12.0), steam);
        assert_eq!(t.torpedo_wake("G7a_TI", 101.0), plain);
        // A running steam torpedo's wake carries it.
        let mut u = unit(0, UnitKind::Torpedo, 15.0, -3.0);
        u.class = "G7a_TI".into();
        let b = build(&t, std::slice::from_ref(&u), 0.0);
        assert_eq!(b.wakes[0].0.kind, steam);
    }

    fn snap(t: u64, units: Vec<UnitView>) -> Snapshot {
        Snapshot {
            tick: Tick(t),
            units,
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            sea_scale: Default::default(),
            hazards: Default::default(),
            land: Vec::new(),
            clock_shift_s: 0,
        }
    }

    fn build(tracker: &EffectsTracker, units: &[UnitView], time: f64) -> EffectsBuffers {
        let poses: Vec<UnitPose> = units.iter().map(UnitPose::of).collect();
        let hull = HullShape::from_half_extents(Vec3::new(4.0, 10.0, 30.0));
        let shape = |_: &UnitView| &hull;
        tracker.build(&EffectsInput {
            time,
            units,
            poses: &poses,
            origin: DVec3::ZERO,
            sea: None,
            wind: DVec2::new(3.0, 0.0),
            periscope: Some((UnitId(1), 9.0)),
            shape: &shape,
        })
    }

    /// A 67 m boat (beam 6.2 m: casing 1.86 m up) with its tower round z = −3 m, its rail
    /// 5 m up.
    fn boat_shape() -> HullShape {
        HullShape {
            watch: Some(Vec3::new(0.0, 5.2, -3.0)),
            ..HullShape::from_half_extents(Vec3::new(3.1, 5.0, 33.5))
        }
    }

    /// The boat at reference height `y` and `pitch` (bow down negative) under way at
    /// 4 m/s; its periscope head at `head` (model space) if given.
    fn dive_frame(y: f64, pitch: f64, head: Option<DVec3>) -> EffectsBuffers {
        let masts = head
            .map(|h| WaterlineMast {
                raise: MastRaise::Fixed,
                head: h.as_vec3(),
                axis: Vec3::Y,
                travel: 0.0,
                width: 0.17,
            })
            .into_iter()
            .collect();
        masts_frame(y, pitch, masts, [0.0; 2])
    }

    /// [`dive_frame`] with the model's masts `masts`, the periscopes raised by `shares`.
    fn masts_frame(
        y: f64,
        pitch: f64,
        masts: Vec<WaterlineMast>,
        shares: [f64; 2],
    ) -> EffectsBuffers {
        let mut u = unit(0, UnitKind::Submarine, 4.0, y);
        u.length = 67.0;
        u.beam = 6.2;
        u.pitch = pitch;
        u.periscopes = shares;
        let units = vec![u];
        let poses: Vec<UnitPose> = units.iter().map(UnitPose::of).collect();
        let hull = HullShape {
            masts,
            ..boat_shape()
        };
        let shape = |_: &UnitView| &hull;
        EffectsTracker::default().build(&EffectsInput {
            time: 10.0,
            units: &units,
            poses: &poses,
            origin: DVec3::ZERO,
            sea: None,
            wind: DVec2::ZERO,
            periscope: Some((UnitId(0), 12.0)),
            shape: &shape,
        })
    }

    /// The stock Type VIIC's two periscopes as its model has them (housed heads 5.26 and
    /// 5.24 m up, 1.4 and 3.9 m forward of the reference point, 5 m of travel each).
    fn two_scopes() -> Vec<WaterlineMast> {
        [(0, -1.4, 5.26), (1, -3.9, 5.24)]
            .into_iter()
            .map(|(i, z, y)| WaterlineMast {
                raise: MastRaise::Periscope(i),
                head: Vec3::new(0.0, y, z),
                axis: Vec3::Y,
                travel: 5.0,
                width: 0.17,
            })
            .collect()
    }

    #[test]
    fn every_raised_scope_leaves_its_own_feather() {
        // At periscope depth (the reference point 9 m under, the housed heads under the
        // water) under way: both scopes raised, two feathers, one behind each head.
        let feathers = |b: &EffectsBuffers| -> Vec<f64> {
            b.wakes
                .iter()
                .filter(|(w, _)| w.kind == WakeKind::Hull)
                .map(|(w, _)| {
                    assert_eq!(w.beam, FEATHER_BEAM);
                    assert_eq!(w.length, FEATHER_LENGTH);
                    f64::from(w.position.dot(forward(0.0).as_vec3())) + 0.5 * f64::from(w.length)
                })
                .collect()
        };
        let pose = UnitPose::of(&unit(0, UnitKind::Submarine, 4.0, -9.0));
        let along = |z: f32| pose_point(&pose, Vec3::new(0.0, 0.0, z)).dot(forward(0.0));
        let both = feathers(&masts_frame(-9.0, 0.0, two_scopes(), [1.0, 1.0]));
        assert_eq!(both.len(), 2, "{both:?}");
        for (stem, z) in both.iter().zip([-1.4, -3.9]) {
            assert!(
                (stem - (along(z) - FEATHER_SET_BACK)).abs() < 1e-3,
                "{both:?}"
            );
        }
        // Only the observation scope up: its feather alone.
        let obs = feathers(&masts_frame(-9.0, 0.0, two_scopes(), [0.0, 1.0]));
        assert_eq!(obs.len(), 1);
        assert!((obs[0] - (along(-3.9) - FEATHER_SET_BACK)).abs() < 1e-3);
        // Both lowered under the water (housed, or half up with the heads 1.2 m under):
        // none.
        for shares in [[0.0, 0.0], [0.5, 0.5]] {
            let none = feathers(&masts_frame(-9.0, 0.0, two_scopes(), shares));
            assert!(none.is_empty(), "{shares:?}: {none:?}");
        }
    }

    #[test]
    fn a_diving_boats_wake_starts_where_its_hull_pierces_the_sea() {
        // Bow down 4°, going under: the surface wake's stem (and the hull-water footprint's)
        // is the forward-most point of casing or tower still above the sea, retreating aft
        // as the boat goes down; once the tower is under, only the submerged wake.
        let pitch = -4f64.to_radians();
        let shape = boat_shape();
        let pose = |y: f64| UnitPose {
            position: DVec3::new(0.0, y, 0.0),
            pitch,
            ..UnitPose::of(&unit(0, UnitKind::Submarine, 4.0, y))
        };
        let fwd = forward(0.0);
        let mut last = f64::INFINITY;
        let mut report = Vec::new();
        for y in [0.5, -0.5, -1.0, -1.5, -2.0, -3.0, -4.0, -5.0, -7.0] {
            // The forward-most point above the sea, sampled finely here.
            let front = (0..=670)
                .filter_map(|i| {
                    let z = -33.5 + 0.1 * i as f32;
                    let tower = (z - (-3.0 + 0.03 * 67.0)).abs() <= 0.07 * 67.0;
                    let top = if tower { 5.0 } else { 1.86 };
                    let p = pose_point(&pose(y), Vec3::new(0.0, top, z));
                    (p.y > 0.0).then(|| p.dot(fwd))
                })
                .fold(f64::NEG_INFINITY, f64::max);
            let b = dive_frame(y, pitch, None);
            let hull = b
                .wakes
                .iter()
                .find(|(w, _)| w.kind == WakeKind::Hull && w.length > FEATHER_LENGTH);
            report.push(format!(
                "y {y}: front {front:.1}, wakes {:?}",
                b.wakes
                    .iter()
                    .map(|(w, _)| (w.kind, w.length))
                    .collect::<Vec<_>>()
            ));
            if front.is_finite() {
                let (w, _) = hull.unwrap_or_else(|| panic!("no surface wake: {report:?}"));
                let stem = f64::from(w.position.dot(fwd.as_vec3())) + 0.5 * f64::from(w.length);
                assert!(
                    (stem - front).abs() < 1.2,
                    "stem {stem:.2} vs front {front:.2}: {report:?}"
                );
                assert!(stem <= last + 1e-6, "front moved forward: {report:?}");
                last = stem;
                let h = &b.hulls[0];
                assert!((h.length - w.length).abs() < 1e-3, "{report:?}");
            } else {
                assert!(
                    hull.is_none(),
                    "a surface wake with nothing out: {report:?}"
                );
                assert!(
                    b.wakes
                        .iter()
                        .any(|(w, _)| matches!(w.kind, WakeKind::Submerged { .. })),
                    "{report:?}"
                );
            }
        }
        // It did retreat, and went from the whole hull to none.
        assert!(last < 0.0, "{report:?}");
        let surfaced = dive_frame(0.5, 0.0, None);
        assert_eq!(surfaced.wakes[0].0.length, 67.0);
        let _ = shape;
    }

    #[test]
    fn a_trough_baring_the_tower_gives_a_brief_tower_sized_wash() {
        // At periscope depth in a heavy sea, over a minute: the boat's reference point
        // 7.5 m under (the tower's rail 2.5 m under the mean sea), the sea relative to it
        // dropping by 3.5 m for 3 s round 20 s and by 3 m for 1 s round 45 s (a flat sea
        // and a heaving boat: the same as troughs passing). The surface wake stays the
        // scope's feather except while the tower is out and a few seconds after, then
        // grows and shrinks smoothly, never wider than the tower, its trail no older than
        // the exposure.
        let hull = boat_shape();
        let tracker = EffectsTracker::default();
        let lift = |t: f64| -> f64 {
            let bump = |c: f64, half: f64, a: f64| {
                let x = ((t - c) / half).clamp(-1.0, 1.0);
                a * 0.5 * (1.0 + (std::f64::consts::PI * x).cos())
            };
            bump(20.0, 3.0, 3.5) + bump(45.0, 1.0, 3.0)
        };
        let rail = 5.0;
        let (beam, dt) = (6.2f32, 0.05);
        let mut tracker = tracker;
        let (mut last_width, mut last_out) = (FEATHER_BEAM, f64::NEG_INFINITY);
        let (mut peak_long, mut peak_brief) = (0.0f32, 0.0f32);
        for i in 0..=1200 {
            let t = i as f64 * dt;
            let y = -7.5 + lift(t);
            let mut u = unit(0, UnitKind::Submarine, 3.0, y);
            u.length = 67.0;
            u.beam = f64::from(beam);
            if i % 100 == 0 {
                tracker.observe(&snap(i, vec![u.clone()]));
            }
            if y + rail > 0.0 {
                last_out = t;
            }
            let units = vec![u];
            let poses: Vec<UnitPose> = units.iter().map(UnitPose::of).collect();
            let b = tracker.build(&EffectsInput {
                time: t,
                units: &units,
                poses: &poses,
                origin: DVec3::ZERO,
                sea: None,
                wind: DVec2::ZERO,
                periscope: Some((UnitId(0), 12.0)),
                shape: &|_: &UnitView| &hull,
            });
            let surface: Vec<&(WakeSpec, usize)> = b
                .wakes
                .iter()
                .filter(|(w, _)| w.kind == WakeKind::Hull)
                .collect();
            assert_eq!(surface.len(), 1, "t {t}: {:?}", b.wakes);
            let (w, trail) = surface[0];
            let msg = format!("t {t:.2}: beam {:.2} length {:.1}", w.beam, w.length);
            assert!(w.beam <= TOWER_BEAM * beam + 1e-3, "{msg}");
            if t - last_out > 12.0 {
                assert_eq!(w.beam, FEATHER_BEAM, "{msg}");
                assert_eq!(w.length, FEATHER_LENGTH, "{msg}");
            }
            // Smooth: no faster than the rise towards the full tower width.
            let step = TOWER_BEAM * beam * (dt / EXPOSURE_RISE) as f32 * 1.05 + 1e-3;
            assert!(
                (w.beam - last_width).abs() <= step,
                "{msg} after {last_width:.2}"
            );
            last_width = w.beam;
            // The trail of an exposure starts with it (none of the whole dive's trail).
            if w.length > FEATHER_LENGTH {
                let exposed_since = if t < 35.0 { 17.0 } else { 44.0 };
                for p in &b.trails[*trail] {
                    assert!(f64::from(p.age) <= t - exposed_since + 1e-3, "{msg}: {p:?}");
                }
            }
            if t < 35.0 {
                peak_long = peak_long.max(w.beam);
            } else {
                peak_brief = peak_brief.max(w.beam);
            }
        }
        // Proportionate: the tower 1 m out for two seconds widens the wash about half way,
        // 0.5 m out for a moment less.
        assert!(peak_long > 0.4 * TOWER_BEAM * beam, "{peak_long}");
        eprintln!("peaks: {peak_long:.2} m, {peak_brief:.2} m");
        assert!(peak_brief < 0.7 * peak_long, "{peak_brief} vs {peak_long}");
    }

    #[test]
    fn no_foam_ahead_of_the_periscope() {
        // At periscope depth, only the scope's head out (1 m above the sea): its feather's
        // stem a little behind the head, nothing of the hull's wake or footprint ahead.
        let head = DVec3::new(0.0, 12.0, 2.0);
        let b = dive_frame(-11.0, 0.0, Some(head));
        let fwd = forward(0.0);
        let head_along = pose_point(
            &UnitPose::of(&unit(0, UnitKind::Submarine, 4.0, -11.0)),
            head.as_vec3(),
        )
        .dot(fwd);
        let surface: Vec<&WakeSpec> = b
            .wakes
            .iter()
            .map(|(w, _)| w)
            .filter(|w| w.kind == WakeKind::Hull)
            .collect();
        assert_eq!(surface.len(), 1, "{:?}", b.wakes);
        let w = surface[0];
        assert_eq!(w.beam, FEATHER_BEAM);
        let stem = f64::from(w.position.dot(fwd.as_vec3())) + 0.5 * f64::from(w.length);
        assert!(
            stem <= head_along && stem > head_along - 0.5,
            "stem {stem} head {head_along}"
        );
        // The scope down (head under): no feather.
        let b = dive_frame(-11.0, 0.0, Some(DVec3::new(0.0, 9.0, 2.0)));
        assert!(b.wakes.iter().all(|(w, _)| w.kind != WakeKind::Hull));
    }

    #[test]
    fn wakes_by_kind_and_depth() {
        let units = vec![
            UnitView {
                shaft_share: 0.6,
                ..unit(0, UnitKind::Ship, 5.0, 0.0)
            },
            unit(1, UnitKind::Submarine, 2.0, -8.0),
            unit(2, UnitKind::Submarine, 2.0, -60.0),
            unit(3, UnitKind::Torpedo, 15.0, -3.0),
        ];
        let b = build(&EffectsTracker::default(), &units, 0.0);
        let kinds: Vec<WakeKind> = b.wakes.iter().map(|(w, _)| w.kind).collect();
        assert_eq!(kinds.len(), 4, "{kinds:?}");
        assert_eq!(kinds[0], WakeKind::Hull);
        assert_eq!(kinds[1], WakeKind::Submerged { depth: 8.0 });
        // The player's periscope head 1 m above the surface: a feather.
        assert_eq!(b.wakes[2].0.beam, 0.4);
        assert_eq!(
            kinds[3],
            WakeKind::Bubbles {
                visibility: BUBBLE_TRACK,
                strip: None,
            }
        );
        // The ship smokes; nothing burns.
        assert_eq!(b.smoke.len(), 1);
        assert_eq!(b.smoke[0].kind, SmokeKind::Funnel);
        assert!(steam_torpedo("G7a_TI"));
    }

    /// The stock Type VIIC's strips in metres: the hull's (30 s, ±9 m, laid from 4.5 m
    /// above to 1.5 m below the sea, fading out over 10 s), the tower's awash one (10 s,
    /// ±6 m, 1.9–5.6 m down) and a periscope's (5 s, ±1 m, 1–5 m down).
    fn boat_strips() -> ClassStrips {
        let rule = |time, half_width, depths, fade| StripRule {
            strip: HullStrip {
                time,
                half_width,
                opacity: Some([0.1, 5.0]),
                foam: opensh_render::StripFoam::default(),
            },
            depths: Some(depths),
            fade: Some(fade),
        };
        ClassStrips {
            hull: Some(rule(30.0, 9.0, [-4.5, 1.5], [1.0 / 0.7, 10.0])),
            awash: Some(rule(10.0, 6.0, [1.9, 5.6], [1.0 / 0.9, 10.0])),
            mast: Some(rule(5.0, 1.0, [1.0, 5.0], [1.0 / 0.9, 1.25])),
        }
    }

    #[test]
    fn the_data_strips_leave_no_trail_once_the_boat_is_under() {
        let mut t = EffectsTracker::default();
        let mut strips = HullStrips::default();
        strips.insert("G7e_TII", boat_strips());
        t.set_hull_strips(strips);
        // The roles by height band; the hull's laid at the surface only.
        let s = boat_strips();
        assert!(s.hull.unwrap().lays_at(0.0) && !s.hull.unwrap().lays_at(7.5));
        assert!(!s.awash.unwrap().lays_at(0.0) && s.awash.unwrap().lays_at(4.0));
        // At periscope depth (the reference 8 m down): no foam trail, only the
        // periscope's feather (its head 1 m out), which takes the mast's strip.
        // (Unit 1, the player, at index 1: a ship lying still at index 0.)
        let still = unit(0, UnitKind::Ship, 0.0, 0.0);
        let units = vec![still.clone(), unit(1, UnitKind::Submarine, 3.0, -8.0)];
        let b = build(&t, &units, 0.0);
        assert!(
            b.wakes
                .iter()
                .all(|(w, _)| !matches!(w.kind, WakeKind::Submerged { .. })),
            "{:?}",
            b.wakes
        );
        let feathers: Vec<_> = b.wakes.iter().map(|(w, _)| w).collect();
        assert_eq!(feathers.len(), 1, "{:?}", b.wakes);
        assert_eq!(feathers[0].hull_strip, s.mast.map(|r| r.strip));
        // Surfaced (first seen so; the same tracker would still be rising from the dive):
        // the hull's strip.
        let mut t = EffectsTracker::default();
        let mut strips = HullStrips::default();
        strips.insert("G7e_TII", boat_strips());
        t.set_hull_strips(strips);
        let b = build(&t, &[still, unit(1, UnitKind::Submarine, 8.0, 0.0)], 0.0);
        assert_eq!(b.wakes[0].0.hull_strip, s.hull.map(|r| r.strip));
        // Without data: the older pale band.
        let b = build(&EffectsTracker::default(), &units, 0.0);
        assert!(
            b.wakes
                .iter()
                .any(|(w, _)| matches!(w.kind, WakeKind::Submerged { .. }))
        );
    }

    #[test]
    fn hulls_in_the_water_time_the_deck_crossing() {
        // A boat (beam 8 m: deck 2.4 m above its reference point) rising from 10 m at
        // 1 m/s: its deck breaks the surface between y = -3 and -2, the sample at 8 s.
        let mut t = EffectsTracker::default();
        let mut u = unit(1, UnitKind::Submarine, 3.0, -10.0);
        for s in 0..=10u64 {
            u.position.y = -10.0 + s as f64;
            t.observe(&snap(s * 20, vec![u.clone()]));
        }
        let ship = unit(0, UnitKind::Ship, 5.0, 0.0);
        let deep = unit(2, UnitKind::Submarine, 3.0, -60.0);
        let b = build(&t, &[ship, u, deep], 10.0);
        // The ship and the rising boat; the deep boat reaches nothing.
        assert_eq!(b.hulls.len(), 2);
        let boat = b.hulls[1];
        assert!((boat.deck - 2.4).abs() < 1e-4, "{}", boat.deck);
        assert!((boat.rise_rate - 1.0).abs() < 0.2, "{}", boat.rise_rate);
        assert!(
            (boat.crossing_age - 2.0).abs() < 1e-4,
            "{}",
            boat.crossing_age
        );
        assert!(boat.tower_height > 0.0);
        // A ship never crosses the sea level.
        assert_eq!(b.hulls[0].crossing_age, f32::INFINITY);
        assert!(b.hulls[0].deck > 0.0);
    }

    #[test]
    fn a_boat_riding_big_waves_neither_dives_nor_surfaces() {
        // A surfaced boat (beam 8 m: deck 2.4 m up) heaving ±4 m on a storm's waves: its
        // calm-water deck stays out, so no surfacing bulge or diving wash is drawn over
        // the casing with every crest (the observer, 2026-12-13: a hump of water over the
        // whole hull in very heavy waves).
        // (Unit 0: units are looked up by their id's index in the slice.)
        let mut t = EffectsTracker::default();
        let mut u = unit(0, UnitKind::Submarine, 1.0, 0.0);
        for s in 0..=40u64 {
            u.heave = 4.0 * (s as f64 * 0.7).sin();
            u.position.y = u.heave;
            t.observe(&snap(s * 20, vec![u.clone()]));
        }
        let b = build(&t, std::slice::from_ref(&u), 40.0);
        let boat = b.hulls[0];
        assert_eq!(boat.crossing_age, f32::INFINITY);
        assert!((boat.deck - 2.4).abs() < 1e-4, "{}", boat.deck);
        assert!(boat.rise_rate.abs() < 1e-6, "{}", boat.rise_rate);
    }

    #[test]
    fn trails_sample_and_age() {
        let mut t = EffectsTracker::default();
        let mut u = unit(0, UnitKind::Ship, 5.0, 0.0);
        for s in 0..10u64 {
            u.position.z = -5.0 * s as f64;
            t.observe(&snap(s * 20, vec![u.clone()]));
        }
        let b = build(&t, std::slice::from_ref(&u), 10.0);
        let trail = &b.trails[b.wakes[0].1];
        // Samples at 0 and 5 s, newest first.
        let ages: Vec<f32> = trail.iter().map(|p| p.age).collect();
        assert_eq!(ages, [5.0, 10.0]);
    }

    #[test]
    fn a_turning_unit_samples_its_trail_more_often() {
        // A torpedo's gyro turn, 25°/s, seen every 0.25 s: a sample for every 6° of it, so
        // the renderer's curve keeps the short arc; straight again, every 5 s.
        let mut t = EffectsTracker::default();
        let mut u = unit(0, UnitKind::Torpedo, 15.0, -3.0);
        let mut times = 0;
        for k in 0..12u64 {
            u.heading = (25.0 * 0.25 * k as f64).to_radians();
            t.observe(&snap(k * 5, vec![u.clone()]));
            times += 1;
        }
        let turning = t.trails[&u.id].len();
        assert!(turning >= times / 2, "{turning} samples in {times} looks");
        for k in 12..72u64 {
            t.observe(&snap(k * 5, vec![u.clone()]));
        }
        // 15 s straight on: three more.
        assert_eq!(t.trails[&u.id].len(), turning + 3);
    }

    #[test]
    fn trails_do_not_depend_on_the_snapshot_rate() {
        // A ship on a 200 m circle at 8 m/s, seen every tick (a fast window), every few
        // ticks unevenly (a slow one) and once a second (headless): the same samples, at
        // the same simulation times, within the chord of the slowest rate.
        let pose = |tick: u64| {
            let t = tick as f64 / f64::from(opensh_sim::TICKS_PER_SECOND);
            let a = 8.0 * t / 200.0;
            let mut u = unit(0, UnitKind::Ship, 8.0, 0.0);
            u.position = DVec3::new(200.0 * a.cos(), 0.0, 200.0 * a.sin());
            u.heading = a + std::f64::consts::FRAC_PI_2;
            u
        };
        let run = |steps: &[u64]| {
            let mut t = EffectsTracker::default();
            let (mut tick, mut i) = (0u64, 0usize);
            while tick <= 2400 {
                t.observe(&snap(tick, vec![pose(tick)]));
                tick += steps[i % steps.len()];
                i += 1;
            }
            t.trails[&UnitId(0)].clone()
        };
        let every = run(&[1]);
        assert!(every.len() > 20, "{}", every.len());
        for other in [run(&[3, 1, 7, 2, 5]), run(&[20])] {
            assert_eq!(other.len(), every.len());
            for (a, b) in every.iter().zip(&other) {
                assert_eq!(a.0, b.0, "sample times");
                assert!((a.1 - b.1).length() < 0.05, "{a:?} {b:?}");
                assert!((a.2 - b.2).abs() < 1e-3, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn trails_run_through_the_wake_point_and_behind_it() {
        // A ship heading north at 5 m/s whose hull centre is 30 m astern of its reference
        // point (a model origin forward of its centre): the track starts at the centre and
        // every point lies astern of it. Samples of the reference point itself would have
        // started the track 30 m ahead of the wake.
        let mut t = EffectsTracker::default();
        let mut u = unit(0, UnitKind::Ship, 5.0, 0.0);
        for s in 0..11u64 {
            u.position.z = -5.0 * s as f64;
            t.observe(&snap(s * 20, vec![u.clone()]));
        }
        let units = [u];
        let poses: Vec<UnitPose> = units.iter().map(UnitPose::of).collect();
        let mut hull = HullShape::from_half_extents(Vec3::new(4.0, 10.0, 30.0));
        hull.centre = Vec3::new(0.0, 0.0, 30.0);
        let shape = |_: &UnitView| &hull;
        let b = t.build(&EffectsInput {
            time: 11.0,
            units: &units,
            poses: &poses,
            origin: DVec3::ZERO,
            sea: None,
            wind: DVec2::new(3.0, 0.0),
            periscope: None,
            shape: &shape,
        });
        let (w, i) = &b.wakes[0];
        let trail = &b.trails[*i];
        assert!(!trail.is_empty());
        // The newest sample (the ship stopped sampling at 10 s, where it still is) sits on
        // the centre; the older ones 25 m apart astern (one sample every 5 s at 5 m/s).
        assert!(
            (trail[0].position.y - w.position.z).abs() < 1e-3,
            "{trail:?}"
        );
        for (i, p) in trail.iter().enumerate() {
            assert!(
                (p.position.y - (w.position.z + 25.0 * i as f32)).abs() < 1e-3,
                "{trail:?}"
            );
        }
    }

    #[test]
    fn trails_restart_after_a_jump() {
        let mut t = EffectsTracker::default();
        let mut u = unit(0, UnitKind::Ship, 5.0, 0.0);
        for s in 0..6u64 {
            u.position.z = -5.0 * s as f64;
            t.observe(&snap(s * 20, vec![u.clone()]));
        }
        assert_eq!(t.trails[&u.id].len(), 2);
        // The slot now holds a unit 2 km away.
        u.position.x = 2000.0;
        t.observe(&snap(120, vec![u.clone()]));
        assert_eq!(t.trails[&u.id].len(), 1);
        // A restart at an earlier time.
        t.observe(&snap(0, vec![u.clone()]));
        assert_eq!(t.trails[&u.id].len(), 1);
        assert_eq!(t.trails[&u.id][0].0, 0.0);
    }

    #[test]
    fn a_ship_lost_after_a_hit_bursts_at_the_break() {
        let hit = |t: u64, target: u32| SimEvent {
            tick: Tick(t),
            kind: SimEventKind::TorpedoHit {
                torpedo: UnitId(9),
                target: UnitId(target),
                position: DVec3::new(10.0, -3.0, 0.0),
            },
        };
        let sunk = |t: u64, unit: u32| SimEvent {
            tick: Tick(t),
            kind: SimEventKind::Sunk { unit: UnitId(unit) },
        };
        let mut t = EffectsTracker::default();
        // Unit 0 breaks 2 s after its hit; unit 1 founders long after.
        // A hit is a water column only (no fireball: the data's torpedo explosion).
        t.on_events(&[hit(0, 0), hit(0, 1)]);
        assert_eq!(t.burst_count(), 2);
        t.on_events(&[sunk(40, 0)]);
        // The break burst, its secondaries and the white-out's flash.
        let after_break = 3 + BREAK_SECONDARIES.len() + 1;
        assert_eq!(t.burst_count(), after_break);
        t.on_events(&[sunk(20 * 600, 1)]);
        assert_eq!(t.burst_count(), after_break);
        // At 3 s: the break burst and the secondaries begun by 1 s after the break (2 s).
        let b = build(&t, &[], 3.0);
        let fire = b
            .points
            .iter()
            .filter(|p| p.kind == PointEffectKind::Explosion)
            .count();
        let begun = BREAK_SECONDARIES.iter().filter(|s| s.1 <= 1.0).count();
        assert_eq!(fire, 1 + begun);
        // The white-out: 5 to 10 s after the hit (observed), not at the hit or the break.
        let flash = |at: f64| {
            build(&t, &[], at)
                .points
                .iter()
                .any(|p| p.kind == PointEffectKind::Flash)
        };
        assert!(!flash(1.0) && !flash(3.0) && !flash(5.0));
        assert!(flash(5.5) && flash(9.5));
        assert!(!flash(14.0));
    }

    #[test]
    fn bursts_from_events_end() {
        let mut t = EffectsTracker::default();
        t.on_events(&[
            SimEvent {
                tick: Tick(0),
                kind: SimEventKind::TorpedoHit {
                    torpedo: UnitId(3),
                    target: UnitId(0),
                    position: DVec3::new(0.0, -3.0, 0.0),
                },
            },
            SimEvent {
                tick: Tick(0),
                kind: SimEventKind::DepthChargeDetonated {
                    position: DVec3::new(0.0, -100.0, 0.0),
                    strength: 1.0,
                    range: 10.0,
                },
            },
        ]);
        let b = build(&t, &[], 1.0);
        let kinds: Vec<_> = b.points.iter().map(|p| p.kind).collect();
        assert_eq!(
            kinds,
            [
                PointEffectKind::WaterColumn,
                PointEffectKind::UnderwaterBlast
            ]
        );
        assert_eq!(b.points[0].position.y, 0.0, "on the surface");
        t.observe(&snap(30 * 100, vec![]));
        assert_eq!(t.burst_count(), 0);
    }

    #[test]
    fn a_depth_charge_bursts_at_its_depth_and_the_sea_answers_later() {
        let at = |depth: f64, time: f64| {
            let mut t = EffectsTracker::default();
            t.on_events(&[SimEvent {
                tick: Tick(0),
                kind: SimEventKind::DepthChargeDetonated {
                    position: DVec3::new(5.0, -depth, 7.0),
                    strength: 1000.0,
                    range: 40.0,
                },
            }]);
            build(&t, &[], time).points
        };
        // At once: only the blast, at the charge's depth (no fireball, nothing on top).
        for depth in [10.0, 30.0, 100.0] {
            let now = at(depth, 0.05);
            assert_eq!(now.len(), 1, "{depth} m");
            assert_eq!(now[0].kind, PointEffectKind::UnderwaterBlast);
            assert_eq!(now[0].position, Vec3::new(5.0, -depth as f32, 7.0));
        }
        // The surface's answer: above the charge, later and lower the deeper.
        let surface = |depth: f64, kind: PointEffectKind| {
            depth_charge_bursts(depth, None)
                .into_iter()
                .find(|b| b.kind == kind)
                .inspect(|b| assert!(b.on_surface))
        };
        let (c10, c30) = (
            surface(10.0, PointEffectKind::WaterColumn).unwrap(),
            surface(30.0, PointEffectKind::WaterColumn).unwrap(),
        );
        assert!(c10.delay < c30.delay && c10.strength > c30.strength);
        let (d10, d60) = (
            surface(10.0, PointEffectKind::Dome).unwrap(),
            surface(60.0, PointEffectKind::Dome).unwrap(),
        );
        assert!(d10.delay < d60.delay && d10.strength > d60.strength);
        assert!(d10.delay < c10.delay, "the dome comes before the column");
        // Deep: a boil only, seconds later; very deep: nothing on the sea.
        let boil = surface(120.0, PointEffectKind::ShellSplash).unwrap();
        assert!(boil.delay > 5.0);
        assert!(surface(120.0, PointEffectKind::WaterColumn).is_none());
        assert!(surface(120.0, PointEffectKind::Dome).is_none());
        assert_eq!(depth_charge_bursts(500.0, None).len(), 1);
        // 10 m: the column is up 1.2 s after the blast, on the sea (flat here: y = 0).
        let later = at(10.0, c10.delay + 0.1);
        let column = later
            .iter()
            .find(|p| p.kind == PointEffectKind::WaterColumn)
            .expect("the column");
        assert_eq!(column.position, Vec3::new(5.0, 0.0, 7.0));
        assert!(
            at(10.0, c10.delay - 0.1)
                .iter()
                .all(|p| p.kind != PointEffectKind::WaterColumn)
        );
        assert!(later.iter().all(|p| p.kind != PointEffectKind::Explosion));
    }

    #[test]
    fn a_spent_torpedo_trail_fades_and_is_freed() {
        let mut t = EffectsTracker::default();
        t.set_torpedo_classes(&steam_and_electric());
        let mut u = unit(3, UnitKind::Torpedo, 15.0, -3.0);
        u.class = "G7a_TI".into();
        for s in 0..=12u64 {
            u.position.z = -15.0 * s as f64;
            t.observe(&snap(s * 20, vec![u.clone()]));
        }
        assert_eq!(t.trail_count(), (1, 0));
        // It hits at 12 s: the trail stays on the sea, no longer behind a running torpedo.
        u.alive = false;
        u.speed = 0.0;
        t.observe(&snap(12 * 20, vec![u.clone()]));
        assert_eq!(t.trail_count(), (0, 1));
        let b = build(&t, std::slice::from_ref(&u), 20.0);
        assert_eq!(b.wakes.len(), 1);
        let (w, i) = b.wakes[0];
        assert_eq!(
            w.kind,
            WakeKind::Bubbles {
                visibility: BUBBLE_TRACK,
                strip: Some(WakeStrip {
                    half_width: 1.5,
                    time: 5.0,
                    opacity: Some([2.0, 50.0]),
                }),
            }
        );
        assert_eq!(w.speed, 0.0);
        assert!(
            b.trails[i].iter().all(|p| p.age >= 8.0),
            "{:?}",
            b.trails[i]
        );
        assert_eq!(b.trails[i].len(), 3, "the samples at 0, 5 and 10 s");
        // Gone once its newest point has outlived the trail's life.
        let end = 12.0 + TORPEDO_TRAIL_LIFETIME + 1.0;
        t.observe(&snap((end * 20.0) as u64, vec![u.clone()]));
        assert_eq!(t.trail_count(), (0, 0));
        assert!(build(&t, std::slice::from_ref(&u), end).wakes.is_empty());
    }

    #[test]
    fn trails_of_stopped_or_vanished_units_are_freed() {
        let mut t = EffectsTracker::default();
        let mut ship = unit(0, UnitKind::Ship, 5.0, 0.0);
        let still = unit(1, UnitKind::Ship, 0.0, 0.0);
        t.observe(&snap(0, vec![ship.clone(), still.clone()]));
        assert_eq!(t.trail_count(), (1, 0), "a ship at rest keeps no trail");
        ship.removed = true;
        t.observe(&snap(20, vec![ship.clone(), still.clone()]));
        assert_eq!(t.trail_count(), (0, 0));
        ship.removed = false;
        t.observe(&snap(40, vec![ship]));
        t.observe(&snap(60, vec![still]));
        assert_eq!(t.trail_count(), (0, 0), "no longer reported");
    }

    #[test]
    fn burning_oil_shows_fires_on_the_sea() {
        let mut state = opensh_sim::SimState::new(1);
        state
            .fire
            .add_burning_oil(UnitId(0), DVec3::new(100.0, 0.0, 50.0), 50.0, Tick(0));
        let mut u = unit(0, UnitKind::Ship, 0.0, -200.0);
        u.alive = false;
        u.burning_oil = state.fire.oil_of(UnitId(0));
        let b = build(&EffectsTracker::default(), std::slice::from_ref(&u), 0.0);
        assert_eq!(b.smoke.len(), 1, "a fresh 5 m patch: one fire");
        assert_eq!(b.smoke[0].kind, SmokeKind::Fire);
        assert_eq!(b.smoke[0].position, Vec3::new(100.0, 0.0, 50.0));
        let mut wide = u.burning_oil[0];
        wide.radius = 50.0;
        let fires = oil_fires(&wide, 0, 0, 0.0, |p| p.as_vec3());
        assert_eq!(fires.len(), OIL_FIRES);
        assert!(
            fires
                .iter()
                .all(|f| f.position.distance(Vec3::new(100.0, 0.0, 50.0)) <= 50.0)
        );
    }

    #[test]
    fn burnt_out_oil_leaves_its_column_drifting_off() {
        let mut state = opensh_sim::SimState::new(1);
        state
            .fire
            .add_burning_oil(UnitId(0), DVec3::new(100.0, 0.0, 50.0), 50.0, Tick(0));
        let mut u = unit(0, UnitKind::Ship, 0.0, -200.0);
        u.alive = false;
        u.burning_oil = state.fire.oil_of(UnitId(0));
        let mut t = EffectsTracker::default();
        t.observe(&snap(0, vec![u.clone()]));
        // Put out by the simulation: the patch is gone from the snapshot.
        u.burning_oil.clear();
        let burn = opensh_sim::fire::OIL_BURN;
        let late = burn + 20.0;
        t.observe(&snap(Tick::from_seconds(late).0, vec![u.clone()]));
        let b = build(&t, std::slice::from_ref(&u), late);
        assert_eq!(b.smoke.len(), 1);
        assert!(
            (b.smoke[0].out_for - 20.0).abs() < 0.1,
            "{}",
            b.smoke[0].out_for
        );
        assert_eq!(b.smoke[0].density, 1.0);
        let gone = burn + f64::from(FIRE_SMOKE_LIFE) + 5.0;
        t.observe(&snap(Tick::from_seconds(gone).0, vec![u.clone()]));
        assert!(build(&t, std::slice::from_ref(&u), gone).smoke.is_empty());
    }

    #[test]
    fn ships_under_way_smoke() {
        let mut u = unit(0, UnitKind::Ship, 5.0, 0.0);
        // Engines stopped, still making way: no smoke.
        let b = build(&EffectsTracker::default(), std::slice::from_ref(&u), 0.0);
        assert!(b.smoke.is_empty());
        // Engines working up from rest: smoke at once, the denser the more load.
        u.speed = 0.0;
        u.shaft_share = 0.5;
        let b = build(&EffectsTracker::default(), std::slice::from_ref(&u), 0.0);
        assert_eq!(b.smoke.len(), 1);
        assert_eq!(b.smoke[0].kind, SmokeKind::Funnel);
        assert!((b.smoke[0].density - 0.625).abs() < 1e-6);
        u.alive = false;
        let b = build(&EffectsTracker::default(), std::slice::from_ref(&u), 0.0);
        assert!(b.smoke.is_empty());
    }

    #[test]
    fn land_sites_under_fire_smoulder_then_burn() {
        let site = |health: f64, destroyed: bool| opensh_sim::land::LandSiteView {
            site: 3,
            position: DVec3::new(10.0, 20.0, 30.0),
            health,
            destroyed,
            ..Default::default()
        };
        let mut t = EffectsTracker::default();
        let mut s = snap(0, Vec::new());
        s.land = vec![site(1.0, false)];
        t.observe(&s);
        assert!(
            build(&t, &[], 0.0).smoke.is_empty(),
            "an unhurt site: nothing"
        );
        s.land = vec![site(0.5, false)];
        t.observe(&s);
        let b = build(&t, &[], 1.0);
        assert_eq!(b.smoke.len(), 1, "a damaged site smoulders");
        assert!((b.smoke[0].density - 0.5).abs() < 1e-6);
        assert_eq!(b.smoke[0].position, Vec3::new(10.0, 22.0, 30.0));
        let mut s = snap(20, Vec::new());
        s.land = vec![site(0.0, true)];
        t.observe(&s);
        let b = build(&t, &[], 30.0);
        assert_eq!(b.smoke[0].size, SITE_FIRE_SIZE, "a destroyed site burns");
        assert_eq!(b.smoke[0].out_for, 0.0);
        let late = 20.0 + SITE_BURN + FIRE_SMOKE_LIFE as f64 + 1.0;
        assert!(
            build(&t, &[], late).smoke.is_empty(),
            "burnt out and drifted off"
        );
        // A site no longer listed is forgotten.
        t.observe(&snap(30, Vec::new()));
        assert!(build(&t, &[], 31.0).smoke.is_empty());
    }
}
