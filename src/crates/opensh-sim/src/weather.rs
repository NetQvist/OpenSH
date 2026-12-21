//! Dynamic weather (owner: weather; design in `documentation/simulation/sensors-light-weather.md`, "Weather").
//!
//! The weather is two layers:
//!
//! - **Levels** ([`Levels`], the mission file's own items: `Fog` 0..3 (the weather level,
//!   3 the rain level), `Clouds` 0..2, `Precip` 0..2, wind speed and heading). The weather
//!   changes in every mission and patrol whatever the mission file says
//!   (`documentation/simulation/fidelity.md`), at intervals by the season and the
//!   latitude ([`interval_hours`]; OAE every 19 hours, `Tuning::weather`), re-read all the
//!   time. With the extra `mission_weather_as_written` a single mission follows its own
//!   interval and drift limits instead ([`Variation`]). Each change walks from the levels before: the wind by up to 15 m/s either way, the
//!   heading by up to 180°, the cloud and weather levels by whole steps; rain only under
//!   overcast, which also adds wind; the packs' own storm rules.
//! - **Conditions** ([`Conditions`]: fog visibility, cloud cover, deck, rain, wind, and the
//!   sea's own wind) follow the target at bounded rates, so nothing jumps: the sensors'
//!   visibility, the sky's cloud cover, the sea (rebuilt in small steps of the wind it follows;
//!   the wave field keeps its random numbers, so the surface changes gradually) and,
//!   through the snapshot ([`WeatherView`]), the picture and the sound.
//!
//! - **Position**: none. The weather is uniform everywhere, with no fronts or patches
//!   (`documentation/simulation/sensors-light-weather.md`); [`DynamicWeather::here`] and
//!   [`DynamicWeather::conditions_at`] are the region's conditions at any place. Saves from
//!   before this keep loading: their old front keys are ignored.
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
use crate::tuning::{ChangeRates, WeatherRule, WindPastMax};
pub use held::HeldWeather;

/// Strongest wind (m/s): the mission editor's limit ("m/s, max 15", stock manual) and the
/// data's largest `WindSpeed` (15 in all three sets); OAE's documentation also caps the
/// wind at 15 m/s.
pub const MAX_WIND: f64 = 15.0;
/// The longest weather interval (hours), on 1 January in the north: the interval is this
/// times one less the season's share.
pub const INTERVAL_MAX_H: f64 = 96.0;
/// The interval is never less than this share of [`INTERVAL_MAX_H`] (cut to whole hours: 9 h).
pub const INTERVAL_FLOOR_SHARE: f64 = 0.1;
/// The season's share reaches 1 on this day of a year of twelve 30½-day months (about 2 July).
pub const SEASON_PEAK_DAY: f64 = 183.0;
/// Within this many degrees of the equator the season's share is pulled towards 1.
pub const TROPICS_LAT: f64 = 20.0;
/// Beyond this many degrees north or south the polar wind floor holds.
pub const POLAR_LAT: f64 = 60.0;
/// Lowest wind of a weather change (m/s; `documentation/simulation/sensors-light-weather.md`).
pub const WIND_FLOOR: f64 = 0.45;
/// Lowest wind of a change beyond [`POLAR_LAT`] (m/s): 7.5 in stock and GWX
/// (`documentation/simulation/sensors-light-weather.md`); `Tuning::polar_wind_floor` carries the
/// set's value (OAE 5).
pub const POLAR_WIND_FLOOR: f64 = 7.5;
/// A change walks the wind aimed at by up to this either way (m/s).
pub const WIND_WALK: f64 = 15.0;
/// After this many rises in a row the next rise is turned into a fall.
pub const RISES_IN_A_ROW: u32 = 2;
/// A change walks the wind's heading by up to this either way (degrees).
pub const HEADING_WALK: f64 = 180.0;
/// Every change that ends overcast adds this to the wind aimed at, up to [`MAX_WIND`] (m/s;
/// `documentation/simulation/sensors-light-weather.md`).
pub const OVERCAST_WIND: f64 = 7.5;
/// The share of changes whose cloud or weather level does not step.
pub const NO_STEP_SHARE: f64 = 0.25;
/// The largest whole step of the cloud and weather levels either way
/// (`documentation/game/sea-floor-and-hazards.md`).
pub const LEVEL_STEP: i64 = 3;
/// GWX: a wind walk past [`MAX_WIND`] within this many hours of a storm's start keeps the
/// excess (`documentation/simulation/sensors-light-weather.md`) ...
pub const STORM_WINDOW_H: f64 = 72.0;
/// ... the first this many times ...
pub const STORM_FOLDS: u32 = 2;
/// ... otherwise the wind falls to this (m/s), and a storm turns to the lightest bad-weather level.
pub const STORM_CALM_WIND: f64 = 3.0;
/// OAE: from this many changes at the rain level on (counting such changes from 1) a
/// change starts from a low wind and weather level ...
pub const STORM_END_CHANGE: u32 = 2;
/// ... the count starting again at 0 when it reaches this (so the 2nd to 5th counted rain
/// changes end the storm, the 6th not, the 7th again) ...
pub const STORM_COUNT_CYCLE: u32 = 5;
/// ... and the low start's wind is a whole number from 0 to this (m/s).
pub const STORM_END_WIND: f64 = 3.0;

/// How fast the wind follows its target (m/s per second of game time) when the data has no
/// `EnvSim` `Wind.WindSpeedChangeSpeed`: the built-in value
/// (`documentation/simulation/sensors-light-weather.md`). Every set's `data/scene.dat` carries 0.01
/// (*data*), read into `WeatherRule::rates`: 0 to 15 m/s in about 25 game minutes.
pub const WIND_RATE: f64 = 1.0;
/// How fast the wind veers or backs (degrees per second of game time) without the data's
/// `Wind.WindHeadingChangeSpeed` (`documentation/simulation/sensors-light-weather.md`; as
/// [`WIND_RATE`]; the sets' 0.01 turns 180° in about 5 game hours).
pub const HEADING_RATE: f64 = 1.0;
/// The fastest fog forms or lifts: this share of the way from the clearest to the thickest
/// level (20 km to 2.1 km, evenly in ln of the visibility, *ours*) per second of game time, the
/// whole way in 1000 s. It is GWX's own `Fog.FogChangeSpeed`; stock's and OAE's (1) would have
/// the fog there within a second.
pub const FOG_RATE: f64 = 0.001;
/// How fast rain sets in or stops without the data's `RainIntensityChangeSpeed` (intensity
/// per second of game time; none to heavy in 100 s, stock's own value).
pub const PRECIP_RATE: f64 = 0.01;
/// The clouds change as fast as the wind drives them: this share of the whole sky (clear to
/// overcast) per second of game time and m/s of wind (*reference*), so in 400 s at 10 m/s and
/// not at all in a dead calm.
pub const CLOUD_RATE: f64 = 0.000_25;
/// The deck's steps from broken cloud to the storm deck: they change with the cover.
pub const DECK_STEPS: f64 = 2.0;
/// The wind aimed at is held to this near a port or settlement (m/s, *reference*;
/// `SeabedSource::port_near`) ...
pub const PORT_WIND: f64 = 6.0;
/// ... looked for this often (s of game time, *reference*).
pub const PORT_CHECK_S: u64 = 10;
/// Time constant (s) of the sea following the actual wind: a minute. The sea follows the
/// wind as it changes, nothing holds it back for hours
/// (`documentation/simulation/sensors-light-weather.md`; A?: within seconds to minutes); the minute
/// is *ours* within that.
pub const SEA_FOLLOW_S: f64 = 60.0;
/// The simulation's sea is rebuilt when its wind has moved this far from the built one
/// (m/s) ...
pub const SEA_STEP: f64 = 0.25;
/// ... or its heading this far (degrees).
pub const SEA_HEADING_STEP: f64 = 2.0;
/// With the extra `mission_weather_as_written`: the wind (m/s) one step of the mission's
/// `WindRand` lets it drift from the start (the file gives steps, not m/s). *Ours* (A?);
/// tunable `weather.wind_rand_step`.
pub const WIND_RAND_STEP: f64 = 5.0;
/// Severity change from which the navigator reports the weather improving or worsening.
/// *Our choice.*
pub const REPORT_SEVERITY: f64 = 0.5;

/// How the targets are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Drift {
    /// No natural change (tools, tests and the museum; forced changes still work).
    #[default]
    Fixed,
    /// A mission: free changes at the seasonal intervals, whatever the mission file says
    /// (with the extra `mission_weather_as_written`, at the file's own interval and within
    /// its drift limits, [`Variation`]).
    Mission,
    /// A campaign patrol: the same free changes (the patrol's region and month set the
    /// season and the polar wind floor).
    Patrol,
}

/// The weather rules of a scenario.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WeatherRules {
    /// Fixed, mission or patrol.
    pub drift: Drift,
    /// A single mission's own variation as its file writes it (`None` for patrols, tools
    /// and saves without it: the seasonal rule in every setting). Used only with the extra
    /// `mission_weather_as_written` ([`WeatherRules::as_written`]).
    pub written: Option<Variation>,
}

/// What a mission file writes about its weather's changes (`[Mission]` `WeatherRndInterval`
/// and `FogRand`, `CloudsRand`, `PrecipRand`, `WindRand`, *data*), with the start levels
/// the drift is bounded around. The seasonal rule ignores it; with the extra
/// `mission_weather_as_written` a single mission changes at [`Variation::interval_h`] (0:
/// never by itself) and each change stays within [`Variation::bound`].
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Variation {
    /// `WeatherRndInterval`: hours between changes as written (0..96; 0 no change by itself).
    pub interval_h: f64,
    /// `FogRand`, `CloudsRand`, `PrecipRand`, `WindRand`: how many steps each item may drift
    /// from the start either way (0..2; 0 fixed).
    pub rand: [i64; 4],
    /// The mission's start levels.
    pub start: Levels,
}

impl WeatherRules {
    /// The rules of a mission: it changes at the seasonal intervals whatever its header says
    /// (`documentation/simulation/sensors-light-weather.md`); the header's `WeatherRndInterval`,
    /// the `*Rand` keys and the start levels are kept for the extra `mission_weather_as_written`
    /// ([`Variation`]).
    pub fn from_header(h: &MisHeader) -> Self {
        Self {
            drift: Drift::Mission,
            written: Some(Variation::from_header(h)),
        }
    }

    /// The rules of a campaign patrol.
    pub fn patrol() -> Self {
        Self {
            drift: Drift::Patrol,
            written: None,
        }
    }

    /// True if the weather can change at all.
    pub fn changes(&self) -> bool {
        self.drift != Drift::Fixed
    }

    /// The mission's own variation when it is in force: with the extra
    /// `mission_weather_as_written` on (`as_written`), in a single mission
    /// ([`Drift::Mission`]) whose file was read. `None`: the seasonal rule.
    pub fn as_written(&self, as_written: bool) -> Option<&Variation> {
        self.written
            .as_ref()
            .filter(|_| as_written && self.drift == Drift::Mission)
    }
}

/// The season's share 0..1 on day `day` (from 0 on 1 January, in a year of twelve 30½-day
/// months) at latitude `lat` (degrees, + north; `None`: the north outside the tropics): 0 on
/// 1 January rising in a straight line to 1 at [`SEASON_PEAK_DAY`] and back to 0 at the
/// year's end; mirrored south of the equator; within [`TROPICS_LAT`] of the equator pulled
/// towards 1 in proportion to the distance from it (1 on the equator).
pub fn season_share(day: f64, lat: Option<f64>) -> f64 {
    let year = 12.0 * 30.5;
    let d = day.rem_euclid(year);
    let mut s = (1.0 - (d - SEASON_PEAK_DAY).abs() / SEASON_PEAK_DAY).clamp(0.0, 1.0);
    if let Some(lat) = lat.filter(|l| l.is_finite()) {
        if lat < 0.0 {
            s = 1.0 - s;
        }
        let near = (1.0 - lat.abs() / TROPICS_LAT).clamp(0.0, 1.0);
        s += (1.0 - s) * near;
    }
    s
}

/// Hours between weather changes on day `day` (as [`season_share`]) at latitude `lat`:
/// [`INTERVAL_MAX_H`] × (1 − the season's share), never under [`INTERVAL_FLOOR_SHARE`] of
/// it, cut to whole hours: 96 h on 1 January, about 48 h in early April and October, 9 h
/// from mid-June to late July and all year on the equator
/// (`documentation/simulation/sensors-light-weather.md`).
pub fn interval_hours(day: f64, lat: Option<f64>) -> f64 {
    let h = INTERVAL_MAX_H * (1.0 - season_share(day, lat));
    // Whole hours (a hair over, so an exact 48 is not cut to 47 by rounding).
    (h.max(INTERVAL_FLOOR_SHARE * INTERVAL_MAX_H) + 1e-9).floor()
}

/// The day of `month` (1..12) and `day` (1..31) plus `hours` in the year of twelve 30½-day
/// months [`season_share`] counts in.
pub fn season_day(month: u32, day: u32, hours: f64) -> f64 {
    f64::from(month.clamp(1, 12) - 1) * 30.5 + f64::from(day.max(1) - 1) + hours / 24.0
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
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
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

/// ln of the visibility between the clearest and the thickest fog level, the way
/// [`ChangeRates::fog`] is a share of.
fn fog_span() -> f64 {
    let v = visibility::FOG_LEVEL_VISIBILITY_M;
    let (clear, thick) = v
        .iter()
        .fold((1.0_f64, f64::MAX), |(a, b), &m| (a.max(m), b.min(m)));
    (clear / thick.max(1.0)).ln().max(0.0)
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

    /// One step of `dt` seconds of game time towards `target` at the bounded rates (the
    /// environment data's, `WeatherRule::rates`; the clouds at the wind's, [`CLOUD_RATE`]).
    pub fn advance(&mut self, target: &Conditions, dt: f64, rates: &ChangeRates) {
        if dt.is_nan() || dt <= 0.0 {
            return;
        }
        let ln_vis = approach(
            self.fog_visibility_m.max(1.0).ln(),
            target.fog_visibility_m.max(1.0).ln(),
            fog_span() * rates.fog.max(0.0) * dt,
        );
        self.fog_visibility_m = ln_vis.exp();
        let clouds = CLOUD_RATE * self.wind_speed.max(0.0) * dt;
        self.cloud_cover = approach(self.cloud_cover, target.cloud_cover, clouds);
        self.deck = approach(self.deck, target.deck, DECK_STEPS * clouds);
        self.precip_intensity = approach(
            self.precip_intensity,
            target.precip_intensity,
            rates.rain.max(0.0) * dt,
        );
        self.wind_speed = approach(self.wind_speed, target.wind_speed, rates.wind.max(0.0) * dt);
        self.wind_heading_deg = approach_angle(
            self.wind_heading_deg,
            target.wind_heading_deg,
            rates.heading.max(0.0) * dt,
        );
        let k = 1.0 - (-dt / SEA_FOLLOW_S).exp();
        self.sea_wind_speed += (self.wind_speed - self.sea_wind_speed) * k;
        let turn = signed_angle(self.sea_wind_heading_deg, self.wind_heading_deg);
        self.sea_wind_heading_deg = (self.sea_wind_heading_deg + turn * k).rem_euclid(360.0);
    }
}

/// How bad mission levels are, for the navigator's "improving" / "worse" (fog and
/// precipitation one per level, clouds a half, wind one per 5 m/s). *Our choice.*
pub fn severity(l: &Levels) -> f64 {
    l.fog as f64 + 0.5 * l.clouds as f64 + l.precip as f64 + l.wind_speed / 5.0
}

/// True if levels are at the rain level (the weather level 3: any rain), what the packs'
/// storm rules count as a storm (`documentation/simulation/sensors-light-weather.md`).
pub fn is_storm(l: &Levels) -> bool {
    l.precip > 0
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
    /// The night's look (the data set's moonlight and night fog distances,
    /// `sensors::factors::night_look`; the snapshot fills it): the drawn moonlight's
    /// multiple and the factor on the drawn fog's visibility, as the watch's.
    pub night: crate::sensors::factors::NightLook,
    /// The season's share ([`season_share`]) on today's date at the player's boat (the
    /// snapshot fills it): the lightning's season.
    pub season: f64,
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
    /// The walk's memory (rises in a row, the packs' storm counts).
    pub walk: Walk,
    /// Tick of the interval's start (the last change), if scheduled.
    pub last_change: Option<u64>,
    /// Sea type and month of the region.
    pub region: (Option<i64>, Option<u32>),
    /// Tick of the last update of the conditions.
    pub last_update: Option<u64>,
}

/// The scenario's weather (`SimState::weather`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DynamicWeather {
    rules: WeatherRules,
    start: Levels,
    target: Levels,
    now: Conditions,
    sea_type: Option<i64>,
    month: Option<u32>,
    next_change: Option<Tick>,
    /// The interval's start: the last change (or the start of the first interval, which
    /// [`Walk::first_cut`] shortens).
    last_change: Option<Tick>,
    changes: u64,
    walk: Walk,
    /// Changes forced from outside (tools, scripts), by time.
    forced: Vec<(Tick, Levels)>,
    /// The sea wind (speed, heading) the simulation's sea was last built for.
    sea_built: (f64, f64),
    /// What was last written into the sensors and the sky (visibility, cover).
    applied: (f64, f64),
    /// A port or settlement near the boat at the last look ([`PORT_CHECK_S`]; `None` before
    /// the first).
    port_near: Option<bool>,
    /// The target is a forced change's (tools, scripts): the port does not hold its wind.
    forced_target: bool,
    last_update: Option<Tick>,
    /// Values held by the debug panel until released ([`held`]).
    held: Option<HeldWeather>,
}

/// What a weather change's walk remembers.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Walk {
    /// The wind's rises in a row ([`RISES_IN_A_ROW`]).
    pub rises: u32,
    /// OAE: changes at the rain level counted ([`STORM_END_CHANGE`], [`STORM_COUNT_CYCLE`]).
    pub rain_changes: u32,
    /// GWX: when the present storm's start was stamped (one change after the change that
    /// brought rain); `None`: the window is closed.
    pub storm_start: Option<Tick>,
    /// GWX: walks past the most folded in this storm ([`STORM_FOLDS`]).
    pub folds: u32,
    /// GWX: the levels held before the last change were at the rain level (the stamp's
    /// test; `documentation/simulation/sensors-light-weather.md`).
    pub rain_before: bool,
    /// Ticks the first interval is cut short by: its clock starts at a random point of it
    /// (`WeatherRule::random_first`); 0 from the first scheduled change on.
    pub first_cut: u64,
}

impl Default for DynamicWeather {
    /// Fixed weather at the mission defaults (a value to load a save into).
    fn default() -> Self {
        Self::new(Levels::default(), WeatherRules::default())
    }
}

mod change;
mod dynamic;
pub mod held;
pub mod local_sea;
mod save;
pub mod start;
mod tick;

use change::*;
pub use tick::*;

#[cfg(test)]
mod tests;
