//! Dynamic weather (owner: weather; design in `documentation/simulation/sensors.md`, "Weather").
//!
//! The weather is two layers:
//!
//! - **Levels** ([`Levels`], the mission file's own items: `Fog` 0..3, `Clouds` 0..2,
//!   `Precip` 0..2, wind speed and heading). Every weather interval (`WeatherRndInterval`
//!   hours, the data) a new target is drawn from the rules ([`WeatherRules`]): in a mission
//!   each item drifts at most as far from its start as its variation key allows (`FogRand`
//!   and friends; the manual: "how far clouds may drift from the start"), in a campaign
//!   patrol the items wander freely, pulled towards a regional, seasonal mean
//!   ([`Climate`], *guesses* from history). The packs' limits on fog and storms
//!   (`Tuning::bad_weather`, the packs' patch settings file (data) `Val22`/`Val23`) cut a run of fog or
//!   storm intervals short, and their weather timer starts at a random point of the first
//!   interval.
//! - **Conditions** ([`Conditions`]: fog visibility, cloud cover, deck, rain, wind, and the
//!   sea's own wind) follow the target at bounded rates, so nothing jumps: the sensors'
//!   visibility, the sky's cloud cover, the sea (rebuilt in small steps of its lagging wind;
//!   the wave field keeps its random numbers, so the surface changes gradually) and,
//!   through the snapshot ([`WeatherView`]), the picture and the sound.
//!
//! - **Position** ([`field`]): drifting fronts over the region's weather, so the
//!   conditions differ from place to place; "here" is the player's position, and every
//!   consumer above reads the weather there ([`DynamicWeather::here`]); the sensors also
//!   read it at each observer and target ([`visibility_at`]).
//!
//! All randomness is a hash of the scenario seed and the interval's number, so the weather
//! does not depend on call order, and the whole state is the one struct [`DynamicWeather`]
//! (see [`DynamicWeather::saved`] / [`DynamicWeather::restore`] for saves).

use glam::DVec2;
use opensh_core::visibility::{self, Precipitation};
use opensh_ocean::SeaState;

use crate::event::{SimEvent, SimEventKind};
use crate::mission::Weather as Levels;
use crate::mission::mis::MisHeader;
use crate::sea;
use crate::sensors::daylight;
use crate::state::SimState;
use crate::time::{TICKS_PER_SECOND, Tick};
use crate::tuning::BadWeatherLimit;
pub use held::HeldWeather;

/// Strongest wind (m/s): the mission editor's limit ("m/s, max 15", stock manual) and the
/// data's largest `WindSpeed` (15 in all three sets); OAE's documentation also caps the
/// wind at 15 m/s.
pub const MAX_WIND: f64 = 15.0;
/// Shortest and longest weather interval (hours): the mission editor's range (stock
/// manual, "min: 2h, max: 96h"). The data has 0 and 1 in a few files; they are read as 2.
pub const INTERVAL_HOURS: (f64, f64) = (2.0, 96.0);
/// The weather interval of a campaign patrol (hours): `WeatherRndInterval` of the campaign
/// layers, 5 in every layer of all three sets (data).
pub const PATROL_INTERVAL_H: f64 = 5.0;
/// Wind (m/s) from which an interval counts as a storm for the packs' storm limit.
/// *Guess*: the top of a strong breeze (Beaufort 6 ends at 13.8 m/s), where deck work stops
/// on most boats of the packs (`StormConditions` 7–13 m/s).
pub const STORM_WIND: f64 = 12.0;
/// Wind a storm cut short by the packs' limit falls to (m/s). *Guess.*
pub const STORM_BREAK_WIND: f64 = STORM_WIND - 2.0;

/// How fast the wind follows its target (m/s per second; 2 m/s per hour). *Guess.*
pub const WIND_RATE: f64 = 2.0 / 3600.0;
/// How fast the wind veers or backs (degrees per second; 15° per hour). *Guess.*
pub const HEADING_RATE: f64 = 15.0 / 3600.0;
/// How fast fog forms or lifts: ln of the visibility per second (a factor of 40 in 30
/// minutes; the levels' whole range, 20 km to 2.1 km, in about 18). *Guess.*
pub const FOG_RATE: f64 = 3.689 / 1800.0;
/// How fast the cloud cover changes (share per second; half the sky per hour). *Guess.*
pub const CLOUD_RATE: f64 = 0.5 / 3600.0;
/// How fast the deck thickens or thins (deck steps per second; one per hour). *Guess.*
pub const DECK_RATE: f64 = 1.0 / 3600.0;
/// How fast rain sets in or stops (intensity per second; none to heavy in 20 minutes).
/// *Guess.*
pub const PRECIP_RATE: f64 = 1.0 / 1200.0;
/// Time constant (s) of the sea building up under a stronger wind: 3 hours. *Guess*
/// (physics: a wind sea needs hours to develop; a fully developed 15 m/s sea a day).
pub const SEA_RISE_S: f64 = 3.0 * 3600.0;
/// Time constant (s) of the sea going down after the wind drops: 6 hours (the swell
/// lingers). *Guess.*
pub const SEA_FALL_S: f64 = 6.0 * 3600.0;
/// The simulation's sea is rebuilt when its wind has moved this far from the built one
/// (m/s) ...
pub const SEA_STEP: f64 = 0.25;
/// ... or its heading this far (degrees).
pub const SEA_HEADING_STEP: f64 = 2.0;
/// Severity change from which the navigator reports the weather improving or worsening.
/// *Our choice.*
pub const REPORT_SEVERITY: f64 = 0.5;

/// How far a weather item may drift from its start: the mission's `FogRand`,
/// `CloudsRand`, `PrecipRand`, `WindRand` (0..2; the manual's dialog shows "Small Changes";
/// the other names are not known: 0 = none and 2 = large are *Likely* from the order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Variation {
    /// Stays at the start.
    #[default]
    None,
    /// At most one level (wind: 3 m/s) from the start.
    Small,
    /// At most two levels (wind: 6 m/s) from the start.
    Large,
}

impl Variation {
    /// The variation of a `*Rand` value (out of range clamped).
    pub fn from_level(v: i64) -> Self {
        match v {
            ..=0 => Self::None,
            1 => Self::Small,
            _ => Self::Large,
        }
    }

    /// Levels the item may move from its start.
    pub fn reach(self) -> i64 {
        match self {
            Self::None => 0,
            Self::Small => 1,
            Self::Large => 2,
        }
    }

    /// Metres per second the wind may move from its start. *Guess.*
    pub fn wind_reach(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Small => 3.0,
            Self::Large => 6.0,
        }
    }

    /// Largest wind change at one interval (m/s). *Guess.*
    pub fn wind_step(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Small => 2.0,
            Self::Large => 3.0,
        }
    }

    /// Chance that a level item changes (one level) at an interval. *Guess.*
    pub fn change_chance(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Small => 0.5,
            Self::Large => 0.7,
        }
    }
}

/// How the targets are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Drift {
    /// A mission: each item within its variation of the start.
    #[default]
    Mission,
    /// A campaign patrol: every item free, pulled towards the [`Climate`] (the manual calls
    /// the mission weather unimportant for campaign data; the campaign layers' variation
    /// keys are all 0, yet the packs limit fog and storms there).
    Patrol,
}

/// The weather rules of a scenario.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherRules {
    /// Seconds between weather changes.
    pub interval_s: f64,
    /// Fog variation.
    pub fog: Variation,
    /// Cloud variation.
    pub clouds: Variation,
    /// Precipitation variation.
    pub precip: Variation,
    /// Wind speed variation (the heading has no variation key; it stays in a mission).
    pub wind: Variation,
    /// Mission or patrol.
    pub drift: Drift,
}

impl Default for WeatherRules {
    /// Fixed weather (no item varies).
    fn default() -> Self {
        Self {
            interval_s: INTERVAL_HOURS.0 * 3600.0,
            fog: Variation::None,
            clouds: Variation::None,
            precip: Variation::None,
            wind: Variation::None,
            drift: Drift::Mission,
        }
    }
}

impl WeatherRules {
    /// The rules of a mission header (`WeatherRndInterval` clamped to the editor's 2..96 h;
    /// the variation keys).
    pub fn from_header(h: &MisHeader) -> Self {
        let [fog, clouds, precip, wind] = h.weather_rand.map(Variation::from_level);
        Self {
            interval_s: interval_seconds(h.weather_interval_h),
            fog,
            clouds,
            precip,
            wind,
            drift: Drift::Mission,
        }
    }

    /// The rules of a campaign patrol with weather intervals of `interval_h` hours.
    pub fn patrol(interval_h: f64) -> Self {
        Self {
            interval_s: interval_seconds(interval_h),
            fog: Variation::Large,
            clouds: Variation::Large,
            precip: Variation::Large,
            wind: Variation::Large,
            drift: Drift::Patrol,
        }
    }

    /// True if the weather can change at all.
    pub fn changes(&self) -> bool {
        self.drift == Drift::Patrol
            || [self.fog, self.clouds, self.precip, self.wind]
                .iter()
                .any(|v| *v != Variation::None)
    }
}

/// Seconds of a `WeatherRndInterval` in hours, clamped to [`INTERVAL_HOURS`].
pub fn interval_seconds(hours: f64) -> f64 {
    let h = if hours.is_finite() { hours } else { 0.0 };
    h.clamp(INTERVAL_HOURS.0, INTERVAL_HOURS.1) * 3600.0
}

/// A sea region's weather in a month, for patrols. *Guesses* shaped by history
/// (`notes/history/weather-and-sea.md`: frequent winter gales in the North Atlantic and the
/// Arctic, fog in spring and summer where cold and warm water meet, a milder
/// Mediterranean); the data has no climate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Climate {
    /// Mean wind (m/s) the patrol's wind is pulled towards.
    pub mean_wind: f64,
    /// Chance per interval that fog sets in (light winds only).
    pub fog_onset: f64,
}

/// The [`Climate`] of sea type `sea_type` (0 Atlantic, 80 Mediterranean, 150 Arctic; the
/// colour tables' region ids) in `month` (1..12); unknown: the Atlantic in spring.
pub fn climate(sea_type: Option<i64>, month: Option<u32>) -> Climate {
    let season = match month.unwrap_or(4) {
        12 | 1 | 2 => 0,
        6..=8 => 2,
        _ => 1,
    };
    let (winds, fog): ([f64; 3], [f64; 3]) = match sea_type {
        Some(80) => ([6.0, 5.0, 4.0], [0.03, 0.03, 0.02]),
        Some(visibility::ARCTIC_SEA_TYPE) => ([11.0, 9.0, 7.0], [0.06, 0.10, 0.12]),
        _ => ([10.0, 8.0, 6.0], [0.05, 0.12, 0.15]),
    };
    Climate {
        mean_wind: winds[season],
        fog_onset: fog[season],
    }
}

/// The continuous weather everything reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conditions {
    /// Meteorological visibility of the fog or haze alone (m).
    pub fog_visibility_m: f64,
    /// Cloud cover 0..1.
    pub cloud_cover: f64,
    /// The deck: 0 broken cloud, 1 overcast, 2 storm deck (continuous between).
    pub deck: f64,
    /// Precipitation intensity 0..1.
    pub precip_intensity: f64,
    /// Wind speed (m/s).
    pub wind_speed: f64,
    /// Wind heading (compass degrees, the mission's convention).
    pub wind_heading_deg: f64,
    /// The wind the sea has grown to (m/s; lags the wind).
    pub sea_wind_speed: f64,
    /// The heading of the sea's wind (degrees).
    pub sea_wind_heading_deg: f64,
}

/// The deck of mission levels: storm deck with heavy precipitation, overcast with any
/// precipitation or full cloud, else broken cloud (the renderer's reading).
pub fn deck_of(clouds: i64, precip: i64) -> f64 {
    if precip >= 2 {
        2.0
    } else if precip >= 1 || clouds >= 2 {
        1.0
    } else {
        0.0
    }
}

impl Conditions {
    /// The conditions settled at `levels` (the sea fully grown).
    pub fn settled(levels: &Levels) -> Self {
        let wind = clean_wind(levels.wind_speed);
        let heading = clean_heading(levels.wind_heading_deg);
        Self {
            fog_visibility_m: visibility::fog_level_visibility(levels.fog),
            cloud_cover: daylight::cloud_cover(levels.clouds, levels.precip),
            deck: deck_of(levels.clouds, levels.precip),
            precip_intensity: visibility::precip_level_intensity(levels.precip),
            wind_speed: wind,
            wind_heading_deg: heading,
            sea_wind_speed: wind,
            sea_wind_heading_deg: heading,
        }
    }

    /// One step of `dt` seconds towards `target` at the bounded rates.
    pub fn advance(&mut self, target: &Conditions, dt: f64) {
        if dt.is_nan() || dt <= 0.0 {
            return;
        }
        let ln_vis = approach(
            self.fog_visibility_m.max(1.0).ln(),
            target.fog_visibility_m.max(1.0).ln(),
            FOG_RATE * dt,
        );
        self.fog_visibility_m = ln_vis.exp();
        self.cloud_cover = approach(self.cloud_cover, target.cloud_cover, CLOUD_RATE * dt);
        self.deck = approach(self.deck, target.deck, DECK_RATE * dt);
        self.precip_intensity = approach(
            self.precip_intensity,
            target.precip_intensity,
            PRECIP_RATE * dt,
        );
        self.wind_speed = approach(self.wind_speed, target.wind_speed, WIND_RATE * dt);
        self.wind_heading_deg = approach_angle(
            self.wind_heading_deg,
            target.wind_heading_deg,
            HEADING_RATE * dt,
        );
        let tau = if self.wind_speed > self.sea_wind_speed {
            SEA_RISE_S
        } else {
            SEA_FALL_S
        };
        let k = 1.0 - (-dt / tau).exp();
        self.sea_wind_speed += (self.wind_speed - self.sea_wind_speed) * k;
        let turn = signed_angle(self.sea_wind_heading_deg, self.wind_heading_deg);
        self.sea_wind_heading_deg =
            (self.sea_wind_heading_deg + turn * (1.0 - (-dt / SEA_RISE_S).exp())).rem_euclid(360.0);
    }
}

fn clean_wind(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, MAX_WIND)
    } else {
        0.0
    }
}

fn clean_heading(v: f64) -> f64 {
    if v.is_finite() {
        v.rem_euclid(360.0)
    } else {
        0.0
    }
}

/// `from` moved towards `to` by at most `step`.
fn approach(from: f64, to: f64, step: f64) -> f64 {
    if (to - from).abs() <= step {
        to
    } else {
        from + step.copysign(to - from)
    }
}

/// Signed shortest turn from `from` to `to` (degrees, −180..180).
fn signed_angle(from: f64, to: f64) -> f64 {
    (to - from + 540.0).rem_euclid(360.0) - 180.0
}

fn approach_angle(from: f64, to: f64, step: f64) -> f64 {
    let d = signed_angle(from, to);
    if d.abs() <= step {
        to.rem_euclid(360.0)
    } else {
        (from + step.copysign(d)).rem_euclid(360.0)
    }
}

/// How bad mission levels are, for the navigator's "improving" / "worse" (fog and
/// precipitation one per level, clouds a half, wind one per 5 m/s). *Our choice.*
pub fn severity(l: &Levels) -> f64 {
    l.fog as f64 + 0.5 * l.clouds as f64 + l.precip as f64 + l.wind_speed / 5.0
}

/// True if levels count as a storm for the packs' limit ([`STORM_WIND`]).
pub fn is_storm(l: &Levels) -> bool {
    l.wind_speed >= STORM_WIND
}

/// The nearest mission levels of conditions `c` (the radio's weather report): fog by the
/// level whose visibility is nearest on a log scale, clouds and precipitation by the
/// nearest level, the wind as it is.
pub fn levels_of(c: &Conditions) -> Levels {
    let fog = visibility::FOG_LEVEL_VISIBILITY_M
        .iter()
        .enumerate()
        .min_by(|a, b| {
            let d = |v: f64| (v.ln() - c.fog_visibility_m.max(1.0).ln()).abs();
            d(*a.1).total_cmp(&d(*b.1))
        })
        .map_or(0, |(i, _)| i as i64);
    Levels {
        fog,
        clouds: (c.cloud_cover * 2.0).round().clamp(0.0, 2.0) as i64,
        precip: (c.precip_intensity * 2.0).round().clamp(0.0, 2.0) as i64,
        wind_speed: c.wind_speed,
        wind_heading_deg: c.wind_heading_deg,
    }
}

/// The weather for the outside world (snapshot): what the game draws and reports.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherView {
    /// The levels the weather is turning to (the navigator's report).
    pub levels: Levels,
    /// The continuous conditions here (at the player) now.
    pub conditions: Conditions,
    /// What falls (rain, or snow in the Arctic outside summer).
    pub precipitation: Precipitation,
    /// Sea-level visibility from fog, precipitation and spray (m): the sensors' cap.
    pub visibility_m: f64,
    /// The simulation's sea state (the renderer must draw the same).
    pub sea: Option<SeaState>,
    /// Sea type (region) of the weather.
    pub sea_type: Option<i64>,
    /// Month 1..12.
    pub month: Option<u32>,
    /// The weather can change in this scenario.
    pub changing: bool,
    /// Values held by the debug panel ([`held`]), if any.
    pub held: Option<HeldWeather>,
    /// The fog patches (`opensh_core::fog_patches`), as patchy as the fog here: the
    /// renderer thickens and thins its fog by them where the sensors do.
    pub fog_patches: opensh_core::fog_patches::FogPatches,
    /// The night's look (the data set's moonlight and night fog distances,
    /// `sensors::factors::night_look`; the snapshot fills it): the drawn moonlight's
    /// multiple and the factor on the drawn fog's visibility, as the watch's.
    pub night: crate::sensors::factors::NightLook,
}

/// What a save needs to resume the weather (the rules come from the scenario again).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SavedWeather {
    /// The start levels (the mission's drift is anchored to them).
    pub start: Levels,
    /// The target levels.
    pub target: Levels,
    /// The conditions now.
    pub now: Conditions,
    /// Tick of the next weather change, if scheduled.
    pub next_change: Option<u64>,
    /// Weather changes so far.
    pub changes: u64,
    /// Consecutive intervals with fog and with a storm.
    pub runs: (u32, u32),
    /// Sea type and month of the region.
    pub region: (Option<i64>, Option<u32>),
    /// Tick of the last update of the conditions.
    pub last_update: Option<u64>,
    /// The fronts' drift, anchor and "here".
    pub field: field::FieldState,
}

/// The scenario's weather (`SimState::weather`).
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicWeather {
    rules: WeatherRules,
    start: Levels,
    target: Levels,
    now: Conditions,
    sea_type: Option<i64>,
    month: Option<u32>,
    next_change: Option<Tick>,
    changes: u64,
    fog_run: u32,
    storm_run: u32,
    /// Changes forced from outside (tools, scripts), by time.
    forced: Vec<(Tick, Levels)>,
    /// The sea wind (speed, heading) the simulation's sea was last built for.
    sea_built: (f64, f64),
    /// What was last written into the sensors and the sky (visibility, cover).
    applied: (f64, f64),
    last_update: Option<Tick>,
    /// Weather by position ([`field`]).
    field: field::FieldState,
    /// Values held by the debug panel until released ([`held`]).
    held: Option<HeldWeather>,
}

impl Default for DynamicWeather {
    /// Fixed weather at the mission defaults (a value to load a save into).
    fn default() -> Self {
        Self::new(Levels::default(), WeatherRules::default())
    }
}

impl DynamicWeather {
    /// Weather starting settled at `start` under `rules`.
    pub fn new(start: Levels, rules: WeatherRules) -> Self {
        let start = Levels {
            wind_speed: clean_wind(start.wind_speed),
            wind_heading_deg: clean_heading(start.wind_heading_deg),
            ..start
        };
        let now = Conditions::settled(&start);
        let mut w = Self {
            rules,
            start,
            target: start,
            now,
            sea_type: None,
            month: None,
            next_change: None,
            changes: 0,
            fog_run: u32::from(start.fog > 0),
            storm_run: u32::from(is_storm(&start)),
            forced: Vec::new(),
            sea_built: (now.sea_wind_speed, now.sea_wind_heading_deg),
            applied: (f64::NAN, f64::NAN),
            last_update: None,
            field: field::FieldState::default(),
            held: None,
        };
        w.applied = (w.visibility_m(), now.cloud_cover);
        w
    }

    /// Sets the region (sea type, month 1..12): snow and the patrol's climate.
    pub fn with_region(mut self, sea_type: Option<i64>, month: Option<u32>) -> Self {
        self.set_region(sea_type, month);
        self
    }

    /// See [`DynamicWeather::with_region`] (a patrol moving into another region or month).
    pub fn set_region(&mut self, sea_type: Option<i64>, month: Option<u32>) {
        self.sea_type = sea_type;
        self.month = month;
        // The start's values are the caller's: written again only once they move.
        if !self.applied.0.is_nan() {
            self.applied.0 = self.visibility_m();
        }
    }

    /// The region: sea type and month 1..12.
    pub fn region(&self) -> (Option<i64>, Option<u32>) {
        (self.sea_type, self.month)
    }

    /// The rules.
    pub fn rules(&self) -> &WeatherRules {
        &self.rules
    }

    /// The start levels.
    pub fn start(&self) -> &Levels {
        &self.start
    }

    /// The levels the weather is turning to.
    pub fn levels(&self) -> &Levels {
        &self.target
    }

    /// The region's conditions now (without the fronts of [`field`]).
    pub fn conditions(&self) -> &Conditions {
        &self.now
    }

    /// How strongly the fronts vary the weather: [`field::PATROL_AMPLITUDE`] in a patrol,
    /// [`field::MISSION_AMPLITUDE`] in a mission whose weather may change, 0 (one weather
    /// everywhere) when it is fixed.
    pub fn field_amplitude(&self) -> f64 {
        if self.held.is_some() {
            return 0.0;
        }
        match self.rules.drift {
            Drift::Patrol => field::PATROL_AMPLITUDE,
            Drift::Mission if self.rules.changes() => field::MISSION_AMPLITUDE,
            Drift::Mission => 0.0,
        }
    }

    /// The conditions at world position `x`/`z` (m): the fronts' ([`field`]), then the fog
    /// patches (`opensh_core::fog_patches`; none under held weather).
    pub fn conditions_at(&self, x: f64, z: f64) -> Conditions {
        if self.held.is_some() {
            return self.now;
        }
        let p = DVec2::new(x, z);
        let fronts = self.fronts_at(p);
        match self.field.patch_anchor {
            Some(_) => field::with_patches(&fronts, &self.field.patches(1.0), p),
            None => fronts,
        }
    }

    /// The conditions at `p` from the fronts alone (no fog patches).
    fn fronts_at(&self, p: DVec2) -> Conditions {
        let k = self.field_amplitude();
        if k == 0.0 {
            return self.now;
        }
        field::apply(&self.now, k * self.field.anomaly(p))
    }

    /// Whether the conditions differ by position: fronts, or fog patches once anchored (not
    /// under held weather).
    pub fn varies_by_position(&self) -> bool {
        self.held.is_none() && (self.field_amplitude() > 0.0 || self.field.patch_anchor.is_some())
    }

    /// The fog patches now, as patchy as the fog of the fronts here (at the player): what
    /// the renderer draws (`WeatherView::fog_patches`). None under held weather.
    pub fn fog_patches(&self) -> opensh_core::fog_patches::FogPatches {
        if self.held.is_some() {
            return opensh_core::fog_patches::FogPatches::NONE;
        }
        let fog = self.fronts_at(self.field.at).fog_visibility_m;
        self.field
            .patches(opensh_core::fog_patches::patchiness(fog))
    }

    /// The conditions "here": at the player's position at the last update.
    pub fn here(&self) -> Conditions {
        self.conditions_at(self.field.at.x, self.field.at.y)
    }

    /// Sea-level visibility (m) at world position `x`/`z`.
    pub fn visibility_at(&self, x: f64, z: f64) -> f64 {
        self.visibility_of(&self.conditions_at(x, z))
    }

    /// The field's running state.
    pub fn field(&self) -> &field::FieldState {
        &self.field
    }

    /// Weather changes so far.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// When the next change is due (`None` before the first update or with fixed weather).
    pub fn next_change(&self) -> Option<Tick> {
        self.next_change
    }

    /// What falls here now.
    pub fn precipitation(&self) -> Precipitation {
        self.precipitation_of(&self.here())
    }

    fn precipitation_of(&self, c: &Conditions) -> Precipitation {
        if let Some(h) = self.held {
            return if c.precip_intensity > 0.0 {
                h.precipitation()
            } else {
                Precipitation::None
            };
        }
        let level = i64::from(c.precip_intensity > 0.0);
        Precipitation::of_mission(level, self.sea_type, self.month)
    }

    /// Sea-level visibility here now (m), the mapping the renderer draws with
    /// (`opensh_core::visibility`).
    pub fn visibility_m(&self) -> f64 {
        self.visibility_of(&self.here())
    }

    fn visibility_of(&self, c: &Conditions) -> f64 {
        visibility::effective_visibility_m(
            c.fog_visibility_m,
            self.precipitation_of(c),
            c.precip_intensity,
            c.wind_speed,
        )
    }

    /// The sea state of the sea's wind here now.
    pub fn sea_state(&self) -> SeaState {
        let here = self.here();
        sea::sea_state(&Levels {
            wind_speed: here.sea_wind_speed,
            wind_heading_deg: here.sea_wind_heading_deg,
            ..Levels::default()
        })
    }

    /// Forces the target to `levels` at `at` (or at once if already past): tools,
    /// scripted changes. The conditions still follow at their rates.
    pub fn force(&mut self, at: Tick, levels: Levels) {
        let i = self.forced.partition_point(|(t, _)| *t <= at);
        self.forced.insert(i, (at, levels));
    }

    /// Holds the weather at `held` (pinned at once, kept until released), or with `None`
    /// releases it: the conditions then return to the natural weather at their rates
    /// ([`held`]).
    pub fn hold(&mut self, held: Option<HeldWeather>) {
        self.held = held.map(HeldWeather::clean);
    }

    /// The values held by the debug panel, if any.
    pub fn held(&self) -> Option<HeldWeather> {
        self.held
    }

    /// The forced changes still to come (time, levels).
    pub fn forced(&self) -> &[(Tick, Levels)] {
        &self.forced
    }

    /// The state a save keeps.
    pub fn saved(&self) -> SavedWeather {
        SavedWeather {
            start: self.start,
            target: self.target,
            now: self.now,
            next_change: self.next_change.map(|t| t.0),
            changes: self.changes,
            runs: (self.fog_run, self.storm_run),
            region: (self.sea_type, self.month),
            last_update: self.last_update.map(|t| t.0),
            field: self.field,
        }
    }

    /// Weather resumed from a save under `rules`.
    pub fn restore(rules: WeatherRules, s: &SavedWeather) -> Self {
        let mut w = Self::new(s.start, rules).with_region(s.region.0, s.region.1);
        w.target = s.target;
        w.now = s.now;
        w.next_change = s.next_change.map(Tick);
        w.changes = s.changes;
        (w.fog_run, w.storm_run) = s.runs;
        w.last_update = s.last_update.map(Tick);
        w.field = s.field;
        w.sea_built = (f64::NAN, f64::NAN);
        w.applied = (f64::NAN, f64::NAN);
        w
    }

    /// The view for the snapshot (`sea`: the simulation's sea state).
    pub fn view(&self, sea: Option<SeaState>) -> WeatherView {
        WeatherView {
            levels: self.target,
            conditions: self.here(),
            precipitation: self.precipitation(),
            visibility_m: self.visibility_m(),
            sea,
            sea_type: self.sea_type,
            month: self.month,
            changing: self.rules.changes() || !self.forced.is_empty() || self.held.is_some(),
            held: self.held,
            fog_patches: self.fog_patches(),
            night: crate::sensors::factors::NightLook::NONE,
        }
    }

    /// The target conditions of the target levels (the sea's wind is the wind's).
    fn target_conditions(&self) -> Conditions {
        Conditions::settled(&self.target)
    }

    /// Draws the target of change number `n` (1 = the first).
    fn draw(&self, seed: u64, n: u64, limit: Option<BadWeatherLimit>) -> (Levels, u32, u32) {
        let r = |salt: u64| roll(seed, n, salt);
        let cur = self.target;
        let mut next = match self.rules.drift {
            Drift::Mission => {
                let s = self.start;
                let rules = self.rules;
                let wind = if rules.wind == Variation::None {
                    cur.wind_speed
                } else {
                    let step = (2.0 * r(7) - 1.0) * rules.wind.wind_step();
                    let reach = rules.wind.wind_reach();
                    (cur.wind_speed + step).clamp(
                        (s.wind_speed - reach).max(0.0),
                        (s.wind_speed + reach).min(MAX_WIND),
                    )
                };
                Levels {
                    fog: step_level(cur.fog, s.fog, 3, rules.fog, r(1), r(2)),
                    clouds: step_level(cur.clouds, s.clouds, 2, rules.clouds, r(3), r(4)),
                    precip: step_level(cur.precip, s.precip, 2, rules.precip, r(5), r(6)),
                    wind_speed: wind,
                    wind_heading_deg: cur.wind_heading_deg,
                }
            }
            Drift::Patrol => patrol_step(&cur, climate(self.sea_type, self.month), &r),
        };
        next.wind_speed = (clean_wind(next.wind_speed) * 10.0).round() / 10.0;
        let mut fog_run = if next.fog > 0 { self.fog_run + 1 } else { 0 };
        let mut storm_run = if is_storm(&next) {
            self.storm_run + 1
        } else {
            0
        };
        if let Some(limit) = limit {
            if fog_run > limit.fog_intervals.max(1) {
                next.fog = 0;
                fog_run = 0;
            }
            if storm_run > limit.storm_intervals.max(1) {
                next.wind_speed = next.wind_speed.min(STORM_BREAK_WIND);
                next.precip = next.precip.min(1);
                storm_run = 0;
            }
        }
        (next, fog_run, storm_run)
    }

    /// Takes `levels` as the new target; an event when the weather turns noticeably.
    fn retarget(&mut self, levels: Levels, tick: Tick, events: &mut Vec<SimEvent>) {
        let before = severity(&self.target);
        let fog_before = self.target.fog > 0;
        self.target = Levels {
            wind_speed: clean_wind(levels.wind_speed),
            wind_heading_deg: clean_heading(levels.wind_heading_deg),
            fog: levels.fog.clamp(0, 3),
            clouds: levels.clouds.clamp(0, 2),
            precip: levels.precip.clamp(0, 2),
        };
        let fog = self.target.fog > 0;
        if fog != fog_before {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::FogChanged { fog },
            });
        }
        let delta = severity(&self.target) - before;
        if delta.abs() >= REPORT_SEVERITY {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::WeatherChanged {
                    worse: delta > 0.0,
                    levels: self.target,
                },
            });
        }
    }
}

/// One level item's step in a mission: with the variation's chance one level up or down,
/// kept within its reach of the start and the item's range.
fn step_level(cur: i64, start: i64, max: i64, v: Variation, change: f64, dir: f64) -> i64 {
    if change >= v.change_chance() {
        return cur;
    }
    let lo = (start - v.reach()).max(0);
    let hi = (start + v.reach()).min(max);
    let up = if cur <= lo {
        true
    } else if cur >= hi {
        false
    } else {
        dir < 0.5
    };
    (cur + if up { 1 } else { -1 }).clamp(lo, hi)
}

/// A patrol interval's change: the wind a random step pulled to the climate's mean, the
/// heading veering, clouds and rain following the wind's trend, fog only in light winds.
/// *Guesses* (`documentation/open-values.md`).
fn patrol_step(cur: &Levels, c: Climate, r: &impl Fn(u64) -> f64) -> Levels {
    let wind = cur.wind_speed + (2.0 * r(7) - 1.0) * 3.0 + 0.3 * (c.mean_wind - cur.wind_speed);
    let wind = wind.clamp(0.0, MAX_WIND);
    let heading = (cur.wind_heading_deg + (2.0 * r(8) - 1.0) * 30.0).rem_euclid(360.0);
    // Worse weather comes with the wind above its mean.
    let up_bias = (0.5 + 0.25 * ((wind - c.mean_wind) / 5.0).clamp(-1.0, 1.0)).clamp(0.1, 0.9);
    let walk = |v: i64, max: i64, chance: f64, change: f64, dir: f64| {
        if change >= chance {
            v
        } else if dir < up_bias {
            (v + 1).min(max)
        } else {
            (v - 1).max(0)
        }
    };
    let clouds = walk(cur.clouds, 2, 0.5, r(3), r(4));
    let precip = if clouds == 0 {
        0
    } else {
        walk(cur.precip, 2, 0.4, r(5), r(6)).min(clouds)
    };
    let fog = if wind >= 8.0 {
        (cur.fog - 1).max(0)
    } else if cur.fog == 0 {
        i64::from(r(1) < c.fog_onset)
    } else if r(1) < 0.5 {
        if r(2) < 0.6 {
            cur.fog - 1
        } else {
            (cur.fog + 1).min(3)
        }
    } else {
        cur.fog
    };
    Levels {
        fog,
        clouds,
        precip,
        wind_speed: wind,
        wind_heading_deg: heading,
    }
}

/// Uniform in `[0, 1)` for change `n` and `salt` under `seed` (SplitMix64's finaliser,
/// public-domain constants).
fn roll(seed: u64, n: u64, salt: u64) -> f64 {
    use opensh_core::rng::{GOLDEN, finalize, unit_f64};
    let h = finalize(seed ^ 0x5745_4154_4845_5221);
    let h = finalize(h ^ n.wrapping_mul(GOLDEN));
    let h = finalize(h ^ salt.wrapping_add(GOLDEN));
    unit_f64(h)
}

/// One tick of the weather: forced and scheduled changes, then (once per simulated second)
/// the conditions and what follows them (sensors' visibility, the sky's cover, the sea).
/// Runs first in the tick (`step`). Without weather ([`SimState::weather`] `None`) it does
/// nothing.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let seed = state.seed;
    let limit = state.tuning.bad_weather;
    let random_start = state.tuning.random_start_weather;
    let here = state.player().map_or(DVec2::ZERO, |p| {
        let b = &state.bodies[p.index()];
        DVec2::new(b.position.x, b.position.z)
    });
    let Some(w) = state.weather.as_mut() else {
        return;
    };
    w.field.seed = seed;
    w.field.at = here;
    w.field.anchor_at(here);
    let interval = Tick::from_seconds(w.rules.interval_s.max(1.0)).0.max(1);
    if w.next_change.is_none() && w.rules.drift == Drift::Patrol && random_start && w.changes == 0 {
        // OAE: a patrol starts in a random weather of its region (`start`).
        let c = climate(w.sea_type, w.month);
        w.restart(start::random_start(seed, c));
    }
    if w.next_change.is_none() && w.rules.changes() {
        // The packs' weather timer starts at a random point of the first interval
        // (documentation, *Likely*); stock waits a whole interval.
        let first = match limit {
            Some(_) => 1 + (roll(seed, 0, 99) * interval as f64) as u64,
            None => interval,
        };
        w.next_change = Some(Tick(tick.0 + first));
    }
    // Natural changes go on under held weather, unreported (`held`).
    let mut unheard = Vec::new();
    let events = if w.held.is_some() {
        &mut unheard
    } else {
        events
    };
    while let Some(&(at, levels)) = w.forced.first() {
        if at > tick {
            break;
        }
        w.forced.remove(0);
        w.fog_run = u32::from(levels.fog > 0);
        w.storm_run = u32::from(is_storm(&levels));
        w.retarget(levels, tick, events);
    }
    if let Some(next) = w.next_change
        && tick >= next
    {
        w.changes += 1;
        let (levels, fog_run, storm_run) = w.draw(seed, w.changes, limit);
        w.fog_run = fog_run;
        w.storm_run = storm_run;
        w.retarget(levels, tick, events);
        w.next_change = Some(Tick(next.0 + interval));
    }
    if !tick.0.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
        return;
    }
    let dt = w.last_update.map_or(0.0, |last| {
        (tick.0.saturating_sub(last.0)) as f64 / f64::from(TICKS_PER_SECOND)
    });
    w.last_update = Some(tick);
    match w.held {
        Some(h) => w.now = h.conditions(),
        None => {
            let target = w.target_conditions();
            w.now.advance(&target, dt);
        }
    }
    let now = w.now;
    w.field.drift(&now, dt);
    let here = w.here();
    let visibility = w.visibility_of(&here);
    let cover = here.cloud_cover;
    let applied = w.applied;
    w.applied = (visibility, cover);
    let (sea_wind, sea_heading) = (here.sea_wind_speed, here.sea_wind_heading_deg);
    let rebuild = !((sea_wind - w.sea_built.0).abs() < SEA_STEP
        && signed_angle(w.sea_built.1, sea_heading).abs() < SEA_HEADING_STEP);
    let sea_state = rebuild.then(|| {
        w.sea_built = (sea_step(w.sea_built.0, sea_wind), sea_heading);
        sea::sea_state(&Levels {
            wind_speed: w.sea_built.0,
            wind_heading_deg: sea_heading,
            ..Levels::default()
        })
    });
    // Write only what moved, so a fixed weather never overrides a caller's values.
    if applied.0.is_nan() || (visibility - applied.0).abs() > 1e-6 * applied.0.abs() {
        state.sensors.environment.visibility = visibility;
    }
    if (applied.1.is_nan() || (cover - applied.1).abs() > 1e-9)
        && let Some(sky) = state.sensors.sky.as_mut()
    {
        sky.cloud_cover = cover.clamp(0.0, 1.0);
    }
    if let Some(sea_state) = sea_state
        && state.sea.is_modelled()
    {
        state.sea = sea::Sea::new(sea_state, seed, state.sea.config());
    }
}

/// The sea wind (m/s) to build the simulation's sea for, from the `built` one and the
/// weather's `now`: one [`SEA_STEP`] towards `now` once it has moved that far, so a
/// growing or calming sea changes in even steps whatever the update interval; `now` itself
/// after a jump of two steps or more (a restart, a hold, a forced change, a load) or with
/// nothing built yet.
fn sea_step(built: f64, now: f64) -> f64 {
    let moved = now - built;
    if !built.is_finite() || moved.abs() >= 2.0 * SEA_STEP {
        now
    } else if moved.abs() >= SEA_STEP {
        built + SEA_STEP.copysign(moved)
    } else {
        built
    }
}

/// The weather's conditions at world position `p` (`None` without a dynamic weather).
pub fn conditions_at(state: &SimState, p: glam::DVec3) -> Option<Conditions> {
    state.weather.as_ref().map(|w| w.conditions_at(p.x, p.z))
}

/// Sea-level visibility (m) at `p`: the weather's there, scaled from the environment's
/// own value so a hand-set visibility still holds where the weather is "here". Without a
/// dynamic weather, the environment's visibility.
pub fn visibility_at(state: &SimState, p: glam::DVec3) -> f64 {
    visibility_field(state)(p)
}

/// [`visibility_at`] for many positions: the weather "here" worked out once.
pub fn visibility_field(state: &SimState) -> impl Fn(glam::DVec3) -> f64 + '_ {
    let env = state.sensors.environment.visibility;
    let field = state
        .weather
        .as_ref()
        .filter(|w| w.varies_by_position())
        .map(|w| (w, w.visibility_m()))
        .filter(|&(_, here)| here > 0.0);
    move |p: glam::DVec3| match field {
        Some((w, here)) => env * w.visibility_at(p.x, p.z) / here,
        None => env,
    }
}

/// The wind (m/s) at `p`: the weather's there, else the modelled sea's, else `None`.
pub fn wind_at(state: &SimState, p: glam::DVec3) -> Option<f64> {
    conditions_at(state, p)
        .map(|c| c.wind_speed)
        .or_else(|| state.sea.sea_state().map(|s| s.wind.speed))
}

/// The wind over the sea now (m/s): the weather's own wind, else the modelled sea's, else
/// `None`, here (at the player). Deck work is gated on the wind at the boat
/// (`guns::manning`, [`wind_at`]; `StormConditions`, the observer, 2026-12-13).
pub fn wind_speed(state: &SimState) -> Option<f64> {
    state
        .weather
        .as_ref()
        .map(|w| w.here().wind_speed)
        .or_else(|| state.sea.sea_state().map(|s| s.wind.speed))
}

/// The world `(x, z)` direction a heading in degrees blows towards (`sea::wind_direction`).
pub fn wind_vector(c: &Conditions) -> DVec2 {
    sea::wind_direction(c.wind_heading_deg) * c.wind_speed
}

pub mod field;
pub mod held;
pub mod local_sea;
mod save;
pub mod start;
#[cfg(test)]
mod tests;
