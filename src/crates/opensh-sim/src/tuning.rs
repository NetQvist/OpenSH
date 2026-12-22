//! Per-data-set tuning: values and switches the data cannot express but a data set expects
//! of its engine (`documentation/simulation/tuning.md`, "Tuning").
//!
//! The simulation never asks which data set runs. The executable resolves each value (the
//! data first, then the profile's settings, `opensh-app/profiles/<id>.ini`) and hands the
//! result over with [`crate::SimState::set_tuning`]. [`Tuning::default`] is the stock
//! behaviour: every default equals the constant it replaces, so a state without tuning runs
//! exactly as before.
//!
//! A data set's optional rules are pack options (`crate::fidelity::SwitchKind::PackOption`):
//! the executable hands over the tuning the data profile ships ([`Tuning::ship`]), which
//! keeps every carried option's values ([`PackOptions`]); [`Tuning::with_pack_options`]
//! applies the player's choices once when a game starts or loads. An option switched off
//! takes the feature's neutral value, stock's ([`Tuning::default`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::attention;
use crate::damage::repair;
use crate::fidelity::{Fidelity, Switch, SwitchKind};

/// Largest time compression per attention situation (`attention::AttentionReason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttentionCaps {
    /// A contact on an enemy unit.
    pub enemy_detected: u32,
    /// The player's boat damaged or in a collision.
    pub damaged: u32,
    /// An explosion or a torpedo launch near the boat.
    pub under_attack: u32,
    /// One of the player's torpedoes hits.
    pub torpedo_impact: u32,
    /// The boat or a contact sinks.
    pub sunk: u32,
    /// An ordered depth is reached.
    pub order_completed: u32,
    /// A mission message arrives or the mission is accomplished or failed (`Main.cfg`
    /// `RadioReport`).
    pub radio_report: u32,
    /// Fog starting or ending (`None`: no attention, stock; the packs: ×16).
    pub fog_change: Option<u32>,
    /// [`Self::fog_change`] follows the watch's fog warning (`SimEventKind::FogWarning`:
    /// the weather level into or out of the heaviest fog while the boat is shallower than
    /// her type's depth + 2 m; the packs); false: every fog change at any depth
    /// (`SimEventKind::FogChanged`).
    pub fog_change_near_surface: bool,
}

impl Default for AttentionCaps {
    fn default() -> Self {
        AttentionCaps {
            enemy_detected: attention::ENEMY_DETECTED,
            damaged: attention::DAMAGED,
            under_attack: attention::UNDER_ATTACK,
            torpedo_impact: attention::TORPEDO_IMPACT,
            sunk: attention::SUNK,
            order_completed: attention::ORDER_COMPLETED,
            radio_report: attention::RADIO_REPORT,
            fog_change: None,
            fog_change_near_surface: false,
        }
    }
}

/// One period of a data set's own torpedo failure rates (the packs' patch settings file,
/// OAE): from `from` (`YYYYMMDD`, inclusive) on, until the next period.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FailurePeriod {
    /// First day (`YYYYMMDD`).
    pub from: u32,
    /// Chance that a torpedo fired with the impact pistol fails at launch.
    pub impact_dud: f64,
    /// Chance that a torpedo fired with the magnetic pistol fails at launch.
    pub magnetic_failure: f64,
}

/// The packs' torpedo failure at firing (OAE only, GWX ships it switched off).
/// It is added to the dated failures
/// (`weapons::reliability`), replaces nothing and does not depend on `DudTorpedoes`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TorpedoTuning {
    /// The data set's failure rates by period, oldest first (the packs' patch settings
    /// file `Val3`..`Val8`); empty: no base rate.
    pub failure_periods: Vec<FailurePeriod>,
    /// The failure at firing is on (profile `[TORPEDOES] WaveDepthFailure`): a torpedo
    /// fails with its period's rate when set at least `0.4 × wind` deep (m, wind in m/s),
    /// 98 % shallower than `wind / 4`, linear between; see
    /// [`TorpedoTuning::launch_failure_chance`].
    pub wave_depth_failure: bool,
}

/// Wave-depth failure: at or above this set depth (as a share of the wind speed in m/s,
/// metres) a torpedo is safe from the waves. Mod-pack documentation (clean-room rewrite,
/// `oae/hsie-patch-v16b1`; the OAE manual gives the same rule of thumb).
pub const WAVE_SAFE_DEPTH_PER_WIND: f64 = 0.4;
/// Wave-depth failure: at or above this set depth (share of the wind speed) and below the
/// safe depth the chance falls linearly; shallower it is [`WAVE_FAILURE_MAX`]. Same source.
pub const WAVE_SHALLOW_DEPTH_PER_WIND: f64 = 0.25;
/// Wave-depth failure chance of the shallowest settings. Same source.
pub const WAVE_FAILURE_MAX: f64 = 0.98;
/// Depth a torpedo that failed in the waves runs at (m). Same source.
pub const WAVE_FAILURE_DEPTH: f64 = 25.0;

impl TorpedoTuning {
    /// The data set's failure rates on `date` (`YYYYMMDD`), if it has its own table.
    pub fn period(&self, date: u32) -> Option<&FailurePeriod> {
        self.failure_periods.iter().rev().find(|p| date >= p.from)
    }

    /// Chance that a torpedo set to run at `depth` (m) fails in a seaway of `wind` (m/s)
    /// and runs at [`WAVE_FAILURE_DEPTH`]: [`WAVE_FAILURE_MAX`] at or above the shallow
    /// limit (`wind / 4`), falling linearly to `base` at the safe depth (`0.4 × wind`),
    /// `base` deeper (and in a calm). 0 when the switch is off.
    pub fn wave_failure_chance(&self, depth: f64, wind: f64, base: f64) -> f64 {
        if !self.wave_depth_failure {
            return 0.0;
        }
        if wind <= 0.0 {
            return base;
        }
        let shallow = WAVE_SHALLOW_DEPTH_PER_WIND * wind;
        let safe = WAVE_SAFE_DEPTH_PER_WIND * wind;
        if depth <= shallow {
            WAVE_FAILURE_MAX
        } else if depth >= safe {
            base
        } else {
            let t = (depth - shallow) / (safe - shallow);
            WAVE_FAILURE_MAX + t * (base - WAVE_FAILURE_MAX)
        }
    }

    /// The failure chance at firing on `date` of a torpedo set to `depth` in a wind of
    /// `wind` (m/s), fired with the magnetic pistol or not: [`Self::wave_failure_chance`]
    /// with the period's rate for that pistol as the base (0 without a table).
    pub fn launch_failure_chance(&self, date: u32, magnetic: bool, depth: f64, wind: f64) -> f64 {
        let base = self.period(date).map_or(0.0, |p| {
            if magnetic {
                p.magnetic_failure
            } else {
                p.impact_dud
            }
        });
        self.wave_failure_chance(depth, wind, base)
    }
}

/// Reloading tubes in heavy weather: the tube work of a boat stops while the wind at her is
/// above her own storm limit's wind (`StormConditions`, `guns::storm_limit`; the rain does
/// not count) and her depth gauge reads less than [`StormReload::depth`]
/// (`weapons::storm_holds_reload`). A boat without a storm limit is never held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StormReload {
    /// Keel depth (m) from which the reload goes on in any wind.
    pub depth: f64,
}

/// Torpedoes moved in from the deck containers under the packs' rules (both packs' manuals:
/// not in bad weather, at slow speed, no diving while the work runs, and an alarm costs
/// minutes to secure the deck). The weather limit is the boat's own deck-work limit
/// (`weapons::stores::deck_work_allowed`). Stock: none of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExternalReload {
    /// While a transfer or the securing runs, the telegraph is held to at most this share
    /// of flank, ahead or astern (`physics::refuse_dives`); the work never pauses for speed.
    /// `None`: no cap.
    pub speed_cap: Option<f64>,
    /// Seconds the crew needs to secure the deck after a crash dive interrupts the work
    /// (shortest, longest; drawn in whole seconds, each equally likely).
    pub secure: (f64, f64),
}

impl ExternalReload {
    /// The securing time for a draw `u` in 0..1: a whole number of seconds from the
    /// shortest to the longest, each equally likely.
    pub fn secure_time(&self, u: f64) -> f64 {
        let lo = self.secure.0.max(0.0).round();
        let hi = self.secure.1.round().max(lo);
        (lo + (u.clamp(0.0, 1.0) * (hi - lo + 1.0)).floor()).min(hi)
    }
}

/// Homing torpedoes dropped by aircraft (OAE's executable patch: from 1 July 1943 an
/// aircraft that drops charges on a dived boat also drops one; it searches about 10 game
/// minutes, finds slow boats less often, and a hit costs 75 % of the boat's hit points).
/// Stock: none (`air`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AirHoming {
    /// First day (`YYYYMMDD`).
    pub from: u32,
    /// How long it searches (s).
    pub search: f64,
    /// Share of the boat's hull hit points a hit costs.
    pub hull_share: f64,
}

/// What a data set's snorkel rule allows ([`SnorkelWind::limit`]; the telegraph shares are
/// the physics' `vertical::snorkel_cap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnorkelLimit {
    /// No rule (stock, and GWX as shipped): the diesels' full power.
    Free,
    /// The rule in calm weather: a capped telegraph once settled on the snorkel.
    Calm,
    /// Above the first wind: a lower cap ("slow").
    Slow,
    /// Above the second wind: the telegraph held to nothing.
    Closed,
}

/// A data set's snorkel rule with its wind limits (the packs' patch settings file (data),
/// `Val20`/`Val21`: OAE above 10 m/s "slow", above 13 m/s "impossible"; GWX's file holds 10
/// and 15 but GWX ships with the rule off: the
/// profile's `[DIVING] SnorkelRule`). Stock has none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnorkelWind {
    /// Wind (m/s) above which the lower cap holds.
    pub slow: f64,
    /// Wind (m/s) above which the telegraph is held to nothing.
    pub max: f64,
}

impl SnorkelWind {
    /// The limit in `wind` (m/s).
    pub fn limit(&self, wind: f64) -> SnorkelLimit {
        if wind > self.max {
            SnorkelLimit::Closed
        } else if wind > self.slow {
            SnorkelLimit::Slow
        } else {
            SnorkelLimit::Calm
        }
    }
}

/// Diesel damage from running hard (the packs' patch settings file (data), `Val9`..`Val16`, the
/// same in OAE and GWX): each game second the
/// diesels run, one of them is damaged with the chance `base × factor[n] × t^exponent[n]`,
/// `n` the diesels hurt but not destroyed (0, 1, 2 or more) and `t` the ordered engine
/// setting as a share of full (the telegraph step's fraction, or an ordered speed's share of
/// the top speed; 0..1); chances below `floor` never damage. Stock has none, and both packs
/// ship it off: it applies only where the profile switches it on (`[DAMAGE] DieselOverload`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DieselOverload {
    /// Base chance per second (packs 2e-4).
    pub base: f64,
    /// Factor by diesels damaged (packs 1, 4, 8).
    pub factor: [f64; 3],
    /// Exponent on the ordered setting by diesels damaged (packs 200, 20, 10).
    pub exponent: [f64; 3],
    /// Chances below this never damage (packs 1e-6).
    pub floor: f64,
}

impl DieselOverload {
    /// Chance per game second of a diesel failing at ordered setting `speed` (0..1) with
    /// `damaged` diesels hurt but not destroyed; 0 below the floor.
    pub fn chance(&self, speed: f64, damaged: usize) -> f64 {
        let n = damaged.min(2);
        let p = self.base * self.factor[n] * speed.clamp(0.0, 1.0).powf(self.exponent[n]);
        if p < self.floor { 0.0 } else { p.min(1.0) }
    }
}

/// What a weather change's wind walk does past [`crate::weather::MAX_WIND`]
/// (`documentation/simulation/sensors-light-weather.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindPastMax {
    /// Held at the most (stock).
    #[default]
    Clamp,
    /// A fresh whole value from 0 to the most (OAE).
    Redraw,
    /// GWX's storm window: the excess over the most is kept the first two times within
    /// 72 hours of a storm's start, otherwise the wind falls to 3 m/s and a storm turns to
    /// the lightest bad-weather level (`crate::weather`).
    Fold,
}

/// A data set's weather rules beyond stock's
/// (fixed in the packs' patch, no data key: the profile's `[WEATHER]`). `Default` is stock.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WeatherRule {
    /// A change comes once the game clock is more than this many whole hours past the last
    /// change, whatever the season and latitude (OAE 18); `None`: the seasonal interval
    /// (stock, GWX).
    pub fixed_interval_h: Option<f64>,
    /// The first interval's clock starts at a random point of it (OAE, GWX); stock at its
    /// beginning.
    pub random_first: bool,
    /// The first change comes at the mission's start (a walk from the starting weather; the
    /// first interval counts from it), unless the weather is held or a forced change is due
    /// then (OAE, *reference*); stock and GWX change first after the first interval.
    pub change_at_start: bool,
    /// The wind walk past the most.
    pub past_max: WindPastMax,
    /// OAE's storm end: the second change at the rain level (the count starting again after
    /// five) starts from a calm, clear sky.
    pub storm_end: bool,
    /// The least wind everywhere, the far north and south included (m/s; GWX 3); `None`:
    /// the latitude's floor.
    pub least_wind: Option<f64>,
    /// How fast the weather follows a change (the environment data's).
    pub rates: ChangeRates,
}

/// How fast the weather follows a change, per second of game time: the sky scene's values
/// (`documentation/simulation/sensors-light-weather.md`, "Rates"). `Default`: the built-in ones, for
/// a value the data does not carry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChangeRates {
    /// The wind's speed (m/s; `EnvSim` `Wind.WindSpeedChangeSpeed`, 0.01 in every set).
    pub wind: f64,
    /// The wind's heading (degrees; `Wind.WindHeadingChangeSpeed`, 0.01 in every set).
    pub heading: f64,
    /// Fog (share of the way from the clearest to the thickest level; `Fog.FogChangeSpeed`,
    /// at most `weather::FOG_RATE`, which is GWX's).
    pub fog: f64,
    /// Rain (intensity 0..1; the `Rain` controller's `RainIntensityChangeSpeed`, stock 0.01,
    /// OAE and GWX 0.017).
    pub rain: f64,
}

impl Default for ChangeRates {
    fn default() -> Self {
        Self {
            wind: crate::weather::WIND_RATE,
            heading: crate::weather::HEADING_RATE,
            fog: crate::weather::FOG_RATE,
            rain: crate::weather::PRECIP_RATE,
        }
    }
}

/// A range rounded to steps that grow with the distance (the packs' officers; stock: none).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RangeRounding {
    /// Rows `(bound, step)` in metres, ascending: a range up to `bound` is rounded to a
    /// multiple of `step`.
    pub steps: Vec<(f64, f64)>,
    /// The step beyond the last bound.
    pub beyond: f64,
}

impl RangeRounding {
    /// `metres` rounded to its step; unchanged without rows (stock).
    pub fn round(&self, metres: f64) -> f64 {
        let step = self
            .steps
            .iter()
            .find(|(bound, _)| metres <= *bound)
            .map_or(self.beyond, |(_, step)| *step);
        if step > 0.0 && !self.steps.is_empty() {
            (metres / step).round() * step
        } else {
            metres
        }
    }
}

/// The pack options a data profile carries (module docs): the state it ships each in and
/// every carried option's values when on. Empty for stock and for a tuning built by hand.
#[derive(Clone, PartialEq, Default)]
pub struct PackOptions {
    /// Each carried pack option with its shipped state (on or off).
    pub shipped: BTreeMap<Switch, bool>,
    /// The tuning with every carried option on (`None`: none carried).
    pub on_values: Option<Box<Tuning>>,
}

impl fmt::Debug for PackOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PackOptions")
            .field("shipped", &self.shipped)
            .finish_non_exhaustive()
    }
}

/// Everything a data set may tune (module docs). `Default` is stock.
#[derive(Debug, Clone, PartialEq)]
pub struct Tuning {
    /// Time-compression caps of the attention events.
    pub attention: AttentionCaps,
    /// How long the extra `charge_deafening`'s blanket lasts after a depth-charge explosion
    /// (s; 0 = the extra's own time, stock and GWX; OAE: its tuning file). Without the extra
    /// no set has the blanket (`sensors::acoustic::disturbance_time`).
    pub disturbance_time: f64,
    /// Equipment repair times × this (compartment structure, flooding and leak work
    /// unchanged; the packs' patch settings file `Val1`).
    pub equipment_repair_factor: f64,
    /// Repair times × this with the realism switch `RealisticRepairTime` (2: the observer,
    /// 2026-12-12).
    pub realistic_repair_factor: f64,
    /// The damage page's repair estimates are rounded up to whole steps of this many
    /// seconds (`None`: shown as they are, stock; the packs: one hour).
    pub repair_estimate_step: Option<f64>,
    /// Torpedo failures.
    pub torpedo: TorpedoTuning,
    /// The packs' hydrophone block by boat type (m, keel; II, VII, IX, XXI, the crew layout's
    /// type; profile `[SENSORS] HydrophoneBlockDepth`, *reference*; `None`: no block, stock
    /// and GWX): the player's hydrophone hears nothing while her keel is shallower than her
    /// type's depth or the diesels drive her, and a while after
    /// (`sensors::acoustic::hydrophone_block_cause`).
    pub hydrophone_block_depth: Option<[f64; 4]>,
    /// Tube reloads stop near the surface above the boat's own storm wind (`None`: never).
    pub storm_reload: Option<StormReload>,
    /// The periscopes are lowered (and stay down) above this speed through the water (m/s;
    /// `None`: never, stock).
    pub periscope_max_speed: Option<f64>,
    /// Above this speed through the water the periscope view blurs (vibration; m/s;
    /// `None`: never, stock). A view flag only (`PeriscopeView::blurred`).
    pub periscope_blur_speed: Option<f64>,
    /// The data set's night-vision factor (the packs' patch settings file `Val2`, 0.5; 1 =
    /// stock): with the pack option `pack_night_vision_cut` the visibility of the player's
    /// lookouts × a factor ramping from 1 at sun height 0° to this at −15°
    /// (`sensors::observer`); never the enemy's eyes. Off, it changes nothing.
    pub night_visibility: f64,
    /// The least drain on the battery while the electric screws turn (kW, the first screw;
    /// 0 = none, stock; the packs 22, from the
    /// packs' patch, no data key). Nothing while the screws stand or the diesels drive.
    pub electric_floor_kw: f64,
    /// A data set's snorkel rule: the telegraph capped on the snorkel, lower in wind
    /// (`None`: no rule, stock and GWX).
    pub snorkel_wind: Option<SnorkelWind>,
    /// Diesels damaged by running hard (`None`: never, stock).
    pub diesel_overload: Option<DieselOverload>,
    /// The data set's weather rules (`crate::weather`; stock: the default).
    pub weather: WeatherRule,
    /// A boat's hull damage in a collision with a ship × this (1 = stock; the pack's
    /// the patch settings file (data), `Val17`: OAE 16, GWX 8).
    pub boat_collision_factor: f64,
    /// The air the crew breathes (`supplies::AirModel`: stock CO2; the packs' oxygen with
    /// bottles).
    pub air: crate::supplies::AirModel,
    /// A surfaced boat refuses to dive while a torpedo comes in from a deck container
    /// (`physics::refuse_dives`; the packs, the observer 2026-12-13; stock: false).
    pub dive_waits_for_transfer: bool,
    /// Deck-container reloads: the telegraph cap and the securing time after a crash dive
    /// (`None`: stock, `weapons`).
    pub external_reload: Option<ExternalReload>,
    /// Least water under the keel a crash dive leaves (m; OAE's tuning file, `Minimum
    /// depth under keel crash dive`): in shallow water the crash dive levels off at the
    /// sea depth − this, and is refused when that is shallower than periscope depth
    /// (`physics`, `None`: stock, no correction).
    pub crash_dive_keel: Option<f64>,
    /// Rigged for silent running with the keel below [`Tuning::silent_creep_depth`], the
    /// ordered depth itself grows slowly by the speed band the boat makes
    /// (`physics::vertical::creep_rate`); a shallower depth order is taken as usual (OAE;
    /// stock false).
    pub silent_depth_creep: bool,
    /// The keel depth (m) below which the silent-running creep acts (OAE 100 m,
    /// *reference*: `[DIVING] SilentCreepDepth`; the default the same).
    pub silent_creep_depth: f64,
    /// The packs' fix of the crash dive's dive tank: when its fast mode ends (an order given
    /// during a crash dive) the dive tank is set to half at once; stock false leaves it
    /// flooded for the pumps (`physics`; `documentation/simulation/depth/dive-sequence.md`).
    pub crash_tank_fix: bool,
    /// The player boat's hull crush depth is spread at random once per mission by up to
    /// this share either way (OAE's tuning file, `Percentage of the crush depth that is
    /// randomized at start of mission` with its switch on; `None`: stock, GWX;
    /// `documentation/simulation/damage.md`).
    pub crush_depth_spread: Option<f64>,
    /// A near depth charge pushes the boat this many metres off her depth at full jolt
    /// (`asw::jolt_boats`; GWX; 0: stock, the lurch only).
    pub charge_push: f64,
    /// Aircraft drop homing torpedoes (`None`: stock, `air`).
    pub air_homing: Option<AirHoming>,
    /// A tower fitted with a rotating radar keeps the fixed forward set of the boat's
    /// table beside it (OAE; stock false, `sensors::library::fit_unit`).
    pub fixed_front_radar: bool,
    /// The data set's extra sensor factors: the enemy's sensors by year, near the surface,
    /// shallow water, thermal layers, moonlight (`sensors::factors`; stock: none).
    pub sensor_factors: crate::sensors::factors::SensorFactors,
    /// A campaign patrol starts in a random weather of its region instead of the campaign
    /// layer's (OAE; `weather::start`; stock false).
    pub random_start_weather: bool,
    /// Lowest wind (m/s) of a weather change beyond 60° north or south
    /// (`documentation/simulation/fidelity.md`; 7.5 stock and GWX, 5 OAE; `weather::wind_floor`).
    pub polar_wind_floor: f64,
    /// The wind cuts the ordered speed of computer-controlled ships and boats (GWX's patch,
    /// the profile's `[WEATHER] WindCutsOrders`; stock and OAE: never, `physics::heavy_weather`).
    pub wind_cuts_orders: bool,
    /// A radar switched off by high waves comes back on when they pass (the packs; stock:
    /// it stays off until ordered on again, `sensors::radar`).
    pub radar_resumes_after_waves: bool,
    /// The packs' depth of each boat type (m, keel; II, VII, IX, XXI, the crew layout's
    /// type: [`Tuning::type_depth`]; profile `[SENSORS] PackTypeDepth`, *reference*; `None`:
    /// stock). With it the player's radar is switched off deeper than her type's depth and
    /// after every load (`sensors::radar`), and the watch's fog warning is given only
    /// shallower than her type's depth + 2 m (`attention`).
    pub pack_type_depth: Option<[f64; 4]>,
    /// The packs' wolfpack eye: a visual record of the packs' wolfpack range sees by
    /// distance and weather level alone (`sensors::pack_eye`; profile `[SENSORS]
    /// PackEyeNear`, `PackEyeFar`, `PackEyeCertain`, *reference*; `None`: stock, an
    /// ordinary eye).
    pub pack_eye: Option<crate::sensors::pack_eye::PackEye>,
    /// The enemy notices a boat's radar and takes a fix on it (`sensors::intercept`; our own
    /// rule, off: otherwise nothing
    /// detects the boat's radar or radio).
    pub enemy_radar_intercept: bool,
    /// Sea and rain clutter on radar (`sensors::clutter`; our own model, off:
    /// the only wave term then is Sim.cfg `[Radar]`
    /// `Waves factor`).
    pub radar_clutter: bool,
    /// The range the weapons officer passes to the TDC with the attack card's tick is
    /// rounded to these steps (the packs, the profile's `[REPORTS]` `RangeSteps`, as the
    /// officers' reports; stock: exact).
    pub estimate_range: RangeRounding,
    /// The data profile's pack options ([`PackOptions`]; stock: none).
    pub pack: PackOptions,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            attention: AttentionCaps::default(),
            disturbance_time: 0.0,
            equipment_repair_factor: 1.0,
            realistic_repair_factor: repair::REALISTIC_REPAIR,
            repair_estimate_step: None,
            torpedo: TorpedoTuning::default(),
            hydrophone_block_depth: None,
            storm_reload: None,
            periscope_max_speed: None,
            periscope_blur_speed: None,
            night_visibility: 1.0,
            electric_floor_kw: 0.0,
            snorkel_wind: None,
            diesel_overload: None,
            weather: WeatherRule::default(),
            boat_collision_factor: 1.0,
            air: crate::supplies::AirModel::default(),
            dive_waits_for_transfer: false,
            external_reload: None,
            crash_dive_keel: None,
            silent_depth_creep: false,
            silent_creep_depth: crate::physics::vertical::CREEP_DEPTH,
            crash_tank_fix: false,
            crush_depth_spread: None,
            charge_push: 0.0,
            air_homing: None,
            fixed_front_radar: false,
            sensor_factors: crate::sensors::factors::SensorFactors::default(),
            radar_resumes_after_waves: false,
            pack_type_depth: None,
            pack_eye: None,
            enemy_radar_intercept: false,
            radar_clutter: false,
            estimate_range: RangeRounding::default(),
            random_start_weather: false,
            polar_wind_floor: crate::weather::POLAR_WIND_FLOOR,
            wind_cuts_orders: false,
            pack: PackOptions::default(),
        }
    }
}

/// Whether pack option `switch` is read by its system while the game runs (from
/// [`Fidelity::on`]) rather than applied to the tuning: the night-vision cut and the
/// aircraft's homing torpedoes keep their values in the tuning either way.
fn read_at_run_time(switch: Switch) -> bool {
    matches!(
        switch,
        Switch::PackNightVisionCut | Switch::PackAirHomingTorpedoes
    )
}

impl Tuning {
    /// Copies the values of pack option `switch` from `from` (nothing for an extra).
    fn take_option(&mut self, switch: Switch, from: &Tuning) {
        match switch {
            Switch::PackRepairTime => self.equipment_repair_factor = from.equipment_repair_factor,
            Switch::PackRangeRounding => self.estimate_range = from.estimate_range.clone(),
            Switch::PackSnorkelRule => self.snorkel_wind = from.snorkel_wind,
            Switch::PackPeriscopeSpeed => {
                self.periscope_max_speed = from.periscope_max_speed;
                self.periscope_blur_speed = from.periscope_blur_speed;
            }
            Switch::PackHydrophoneBlock => {
                self.hydrophone_block_depth = from.hydrophone_block_depth
            }
            Switch::PackStormReload => self.storm_reload = from.storm_reload,
            Switch::PackFogWarning => {
                self.attention.fog_change = from.attention.fog_change;
                self.attention.fog_change_near_surface = from.attention.fog_change_near_surface;
            }
            Switch::PackDieselOverload => self.diesel_overload = from.diesel_overload,
            Switch::PackCollisionDamage => self.boat_collision_factor = from.boat_collision_factor,
            Switch::PackOxygen => self.air = from.air,
            Switch::PackWeatherRules => {
                // The rates are the environment data's, not the rule's.
                let rates = self.weather.rates;
                self.weather = WeatherRule {
                    rates,
                    ..from.weather
                };
                self.polar_wind_floor = from.polar_wind_floor;
            }
            Switch::PackTorpedoLaunchFailure => {
                self.torpedo.wave_depth_failure = from.torpedo.wave_depth_failure;
            }
            Switch::PackDeckReload => {
                self.external_reload = from.external_reload;
                self.dive_waits_for_transfer = from.dive_waits_for_transfer;
            }
            Switch::PackSilentDepthCreep => {
                self.silent_depth_creep = from.silent_depth_creep;
                self.silent_creep_depth = from.silent_creep_depth;
            }
            Switch::PackElectricFloor => self.electric_floor_kw = from.electric_floor_kw,
            Switch::PackRandomStartWeather => self.random_start_weather = from.random_start_weather,
            Switch::PackRandomSensors => {
                self.sensor_factors.random_sonar = from.sensor_factors.random_sonar;
                self.sensor_factors.random_thermocline = from.sensor_factors.random_thermocline;
            }
            Switch::PackChargePush => self.charge_push = from.charge_push,
            Switch::PackWindCutsOrders => self.wind_cuts_orders = from.wind_cuts_orders,
            Switch::PackNightVisionCut => self.night_visibility = from.night_visibility,
            Switch::PackAirHomingTorpedoes => self.air_homing = from.air_homing,
            _ => {}
        }
    }

    /// Whether this tuning carries pack option `switch`: its values differ from stock's
    /// neutral ones.
    pub fn carries(&self, switch: Switch) -> bool {
        if switch.kind() != SwitchKind::PackOption {
            return false;
        }
        let neutral = Tuning::default();
        let mut probe = Tuning::default();
        probe.take_option(switch, self);
        probe != neutral
    }

    /// The tuning a data profile ships, from `full` (every option the data profile carries
    /// on, [`Tuning::carries`]) and the carried options it ships off (`off`): those take
    /// their neutral values, but for the ones their system reads while the game runs.
    /// [`Tuning::pack`] keeps the shipped states and `full`'s values for
    /// [`Tuning::with_pack_options`].
    pub fn ship(full: Tuning, off: &BTreeSet<Switch>) -> Tuning {
        let mut full = full;
        full.pack = PackOptions::default();
        let shipped: BTreeMap<Switch, bool> = Switch::ALL
            .iter()
            .filter(|&&s| full.carries(s))
            .map(|&s| (s, !off.contains(&s)))
            .collect();
        if shipped.is_empty() {
            return full;
        }
        let pack = PackOptions {
            shipped,
            on_values: Some(Box::new(full.clone())),
        };
        let mut t = full;
        t.pack = pack;
        t.with_pack_options(&Fidelity::default())
    }

    /// The state each carried pack option is shipped in: the defaults of
    /// `Fidelity::pack_defaults`.
    pub fn pack_defaults(&self) -> BTreeMap<Switch, bool> {
        self.pack.shipped.clone()
    }

    /// Whether the data profile offers pack option `switch` (it carries its values).
    pub fn offers(&self, switch: Switch) -> bool {
        self.pack.shipped.contains_key(&switch)
    }

    /// This tuning with the pack options as `fidelity` sets them: each carried option
    /// takes its values when on (the fidelity's override, else the shipped state) and its
    /// neutral values (stock's) when off; the night-vision cut and the aircraft's homing
    /// torpedoes are left to their systems ([`Fidelity::on`]). Applied once when a game
    /// starts or loads, never per tick. Without carried options (stock), the tuning as it
    /// is.
    pub fn with_pack_options(&self, fidelity: &Fidelity) -> Tuning {
        let mut t = self.clone();
        let Some(on) = self.pack.on_values.as_deref() else {
            return t;
        };
        let neutral = Tuning::default();
        for (&s, &shipped) in &self.pack.shipped {
            if read_at_run_time(s) {
                continue;
            }
            let want = fidelity.overrides.get(&s).copied().unwrap_or(shipped);
            t.take_option(s, if want { on } else { &neutral });
        }
        t
    }
}

impl Tuning {
    /// The packs' depth of boat type `type_index` (0..3: II, VII, IX, XXI, the crew
    /// layout's; any other the VII's, as the air model's rows) from
    /// [`Self::pack_type_depth`]; `None` without the table (stock).
    pub fn type_depth(&self, type_index: usize) -> Option<f64> {
        let row = if type_index < 4 { type_index } else { 1 };
        self.pack_type_depth.map(|d| d[row])
    }
}

impl StormReload {
    /// The reload is held at `keel` depth (m) in `wind` (m/s) for a boat whose storm limit
    /// allows `limit_wind` (m/s).
    pub fn holds(&self, wind: f64, limit_wind: f64, keel: f64) -> bool {
        wind > limit_wind && keel < self.depth
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rates as a data set's sky scene gives them.
    const DATA_RATES: ChangeRates = ChangeRates {
        wind: 0.01,
        heading: 0.01,
        fog: 0.001,
        rain: 0.017,
    };

    #[test]
    fn default_is_stock() {
        let t = Tuning::default();
        assert_eq!(t.attention.enemy_detected, attention::ENEMY_DETECTED);
        assert_eq!(t.disturbance_time, 0.0, "no charge deafening");
        assert_eq!(t.equipment_repair_factor, 1.0);
        assert_eq!(t.realistic_repair_factor, 2.0);
        assert!(t.repair_estimate_step.is_none());
        assert!(t.torpedo.failure_periods.is_empty() && !t.torpedo.wave_depth_failure);
        assert_eq!(t.torpedo.wave_failure_chance(1.0, 15.0, 0.1), 0.0);
        assert!(t.storm_reload.is_none() && !t.silent_depth_creep);
        assert!(t.periscope_max_speed.is_none() && t.periscope_blur_speed.is_none());
        assert_eq!(t.night_visibility, 1.0);
        assert_eq!(t.boat_collision_factor, 1.0);
        assert!(!t.dive_waits_for_transfer);
        assert!(t.sensor_factors.is_empty() && !t.radar_resumes_after_waves);
        assert_eq!(t.type_depth(1), None, "no type depths in stock");
    }

    /// A tuning that carries every pack option, each with values apart from stock's.
    fn every_option() -> Tuning {
        let mut t = Tuning {
            equipment_repair_factor: 60.0,
            estimate_range: RangeRounding {
                steps: vec![(1000.0, 50.0)],
                beyond: 100.0,
            },
            snorkel_wind: Some(SnorkelWind {
                slow: 10.0,
                max: 13.0,
            }),
            periscope_max_speed: Some(3.8),
            periscope_blur_speed: Some(2.5),
            hydrophone_block_depth: Some([7.7, 9.0, 9.5, 8.5]),
            storm_reload: Some(StormReload { depth: 16.0 }),
            diesel_overload: Some(DieselOverload {
                base: 2e-4,
                factor: [1.0, 4.0, 8.0],
                exponent: [200.0, 20.0, 10.0],
                floor: 1e-6,
            }),
            boat_collision_factor: 16.0,
            air: crate::supplies::AirModel::oxygen(3.5, 1.0),
            weather: WeatherRule {
                fixed_interval_h: Some(18.0),
                random_first: true,
                storm_end: true,
                rates: DATA_RATES,
                ..WeatherRule::default()
            },
            polar_wind_floor: 5.0,
            external_reload: Some(ExternalReload {
                speed_cap: Some(0.25),
                secure: (270.0, 781.0),
            }),
            dive_waits_for_transfer: true,
            silent_depth_creep: true,
            electric_floor_kw: 22.0,
            random_start_weather: true,
            charge_push: 3.0,
            wind_cuts_orders: true,
            night_visibility: 0.5,
            air_homing: Some(AirHoming {
                from: 19430701,
                search: 600.0,
                hull_share: 0.75,
            }),
            ..Tuning::default()
        };
        t.attention.fog_change = Some(16);
        t.attention.fog_change_near_surface = true;
        t.torpedo.wave_depth_failure = true;
        t.sensor_factors.random_sonar = 0.15;
        t
    }

    fn pack_options() -> impl Iterator<Item = Switch> {
        Switch::ALL
            .iter()
            .copied()
            .filter(|s| s.kind() == SwitchKind::PackOption)
    }

    #[test]
    fn each_pack_option_off_gives_the_neutral_tuning() {
        let full = every_option();
        assert!(
            pack_options().all(|s| full.carries(s)),
            "every option carried"
        );
        assert!(
            !full.carries(Switch::ChargeDeafening),
            "an extra is no option"
        );
        let all_on = Tuning::ship(full.clone(), &BTreeSet::new());
        assert_eq!(all_on.pack.shipped.len(), pack_options().count());
        for s in pack_options() {
            let mut off = Fidelity::default();
            off.set(s, false);
            let t = all_on.with_pack_options(&off);
            if read_at_run_time(s) {
                assert!(t.carries(s), "{s}: kept for its system");
                continue;
            }
            assert!(!t.carries(s), "{s}: neutral when off");
            // Only that option's values move.
            let mut back = t.clone();
            back.take_option(s, &full);
            back.pack = all_on.pack.clone();
            assert_eq!(back, all_on, "{s}");
        }
        // The weather rule off keeps the environment data's rates.
        let mut off = Fidelity::default();
        off.set(Switch::PackWeatherRules, false);
        let t = all_on.with_pack_options(&off);
        assert_eq!(t.weather.rates, DATA_RATES);
        assert_eq!(t.polar_wind_floor, crate::weather::POLAR_WIND_FLOOR);
        assert_eq!(t.weather.fixed_interval_h, None);
    }

    #[test]
    fn shipped_state_is_the_default_and_overrides_turn_options_on_and_off() {
        let off = BTreeSet::from([
            Switch::PackSnorkelRule,
            Switch::PackDieselOverload,
            Switch::PackNightVisionCut,
        ]);
        let shipped = Tuning::ship(every_option(), &off);
        let defaults = shipped.pack_defaults();
        assert_eq!(defaults.get(&Switch::PackSnorkelRule), Some(&false));
        assert_eq!(defaults.get(&Switch::PackRepairTime), Some(&true));
        assert!(shipped.offers(Switch::PackOxygen));
        // Shipped off: neutral, but for the run-time options, whose values stay.
        assert!(shipped.snorkel_wind.is_none() && shipped.diesel_overload.is_none());
        assert_eq!(shipped.night_visibility, 0.5);
        assert_eq!(shipped.equipment_repair_factor, 60.0);
        // Every default: the shipped tuning exactly, in both profiles.
        for profile in crate::fidelity::Profile::ALL {
            let f = Fidelity::new(profile).with_pack_defaults(defaults.clone());
            assert_eq!(shipped.with_pack_options(&f), shipped, "{profile}");
        }
        // An option shipped off turned on takes the carried values; one shipped on turned
        // off takes stock's.
        let mut f = Fidelity::default();
        f.set(Switch::PackSnorkelRule, true);
        f.set(Switch::PackRepairTime, false);
        let t = shipped.with_pack_options(&f);
        assert_eq!(t.snorkel_wind, every_option().snorkel_wind);
        assert_eq!(t.equipment_repair_factor, 1.0);
        // Applying again from the result gives the same (applied once, but harmless twice).
        assert_eq!(t.with_pack_options(&f), t);
        assert_eq!(t.with_pack_options(&Fidelity::default()), shipped);
    }

    #[test]
    fn stock_carries_no_option() {
        let stock = Tuning::ship(Tuning::default(), &BTreeSet::new());
        assert_eq!(stock, Tuning::default());
        assert!(stock.pack_defaults().is_empty());
        let mut f = Fidelity::default();
        f.set(Switch::PackRepairTime, true);
        assert_eq!(stock.with_pack_options(&f), stock, "nothing to turn on");
    }

    #[test]
    fn snorkel_wind_limits() {
        let w = SnorkelWind {
            slow: 10.0,
            max: 13.0,
        };
        assert_eq!(w.limit(0.0), SnorkelLimit::Calm);
        assert_eq!(w.limit(10.0), SnorkelLimit::Calm);
        assert_eq!(w.limit(10.5), SnorkelLimit::Slow);
        assert_eq!(w.limit(13.0), SnorkelLimit::Slow);
        assert_eq!(w.limit(13.5), SnorkelLimit::Closed);
    }

    #[test]
    fn diesel_overload_chances() {
        let d = DieselOverload {
            base: 2e-4,
            factor: [1.0, 4.0, 8.0],
            exponent: [200.0, 20.0, 10.0],
            floor: 1e-6,
        };
        // Healthy diesels: only flank risks damage (Full, 0.94, is below the floor).
        assert!((d.chance(1.0, 0) - 2e-4).abs() < 1e-12);
        assert_eq!(d.chance(0.94, 0), 0.0);
        // One damaged: Full and Standard risk it, One-third not.
        assert!(d.chance(0.94, 1) > 1e-4);
        assert!(d.chance(0.80, 1) > 1e-6 && d.chance(0.80, 1) < 2e-5);
        assert_eq!(d.chance(0.57, 1), 0.0);
        // Two (or more) damaged: Standard often, One-third rarely.
        assert!(d.chance(0.80, 2) > 1e-4);
        assert_eq!(d.chance(0.80, 3), d.chance(0.80, 2));
        assert_eq!(d.chance(0.0, 2), 0.0);
        assert!(Tuning::default().snorkel_wind.is_none());
        assert!(Tuning::default().diesel_overload.is_none());
        assert_eq!(Tuning::default().weather, WeatherRule::default());
    }

    #[test]
    fn wave_failure_curve() {
        let t = TorpedoTuning {
            wave_depth_failure: true,
            ..TorpedoTuning::default()
        };
        // Wind 10 m/s: shallow limit 2.5 m, safe at 4 m.
        assert_eq!(t.wave_failure_chance(2.0, 10.0, 0.05), WAVE_FAILURE_MAX);
        assert_eq!(t.wave_failure_chance(5.0, 10.0, 0.05), 0.05);
        let mid = t.wave_failure_chance(3.25, 10.0, 0.05);
        assert!((mid - (WAVE_FAILURE_MAX + 0.05) / 2.0).abs() < 1e-12);
        assert_eq!(t.wave_failure_chance(1.0, 0.0, 0.05), 0.05);
    }

    #[test]
    fn type_depths_by_the_crew_layouts_type() {
        let t = Tuning {
            pack_type_depth: Some([12.0, 13.0, 13.6, 16.0]),
            ..Tuning::default()
        };
        assert_eq!(t.type_depth(0), Some(12.0));
        assert_eq!(t.type_depth(2), Some(13.6));
        assert_eq!(t.type_depth(3), Some(16.0));
        // A boat in no family takes the VII's row.
        assert_eq!(t.type_depth(7), Some(13.0));
    }

    #[test]
    fn periods_and_storm() {
        let t = TorpedoTuning {
            failure_periods: vec![
                FailurePeriod {
                    from: 0,
                    impact_dud: 0.25,
                    magnetic_failure: 0.15,
                },
                FailurePeriod {
                    from: 19400615,
                    impact_dud: 0.1,
                    magnetic_failure: 0.1,
                },
            ],
            wave_depth_failure: false,
        };
        assert_eq!(t.period(19391001).unwrap().impact_dud, 0.25);
        assert_eq!(t.period(19400614).unwrap().impact_dud, 0.25);
        assert_eq!(t.period(19400616).unwrap().impact_dud, 0.1);
        // A VIIC's limit of 9 m/s: held in 10 m/s at 10 m, going on at 16 m or in 9 m/s.
        let s = StormReload { depth: 16.0 };
        assert!(s.holds(10.0, 9.0, 10.0) && !s.holds(10.0, 9.0, 16.0) && !s.holds(9.0, 9.0, 0.0));
        // A XXI's 13 m/s: not held in 10 m/s.
        assert!(!s.holds(10.0, 13.0, 0.0));
    }
}
