//! Tunables (`documentation/simulation/tuning.md`, "Tunables"): the named constants of
//! OpenSH's own (reference targets, guesses, choices and fits) that a run may override, with
//! their bounds.
//!
//! Every entry of the registry ([`Tunable`], [`TunableDef`]) has a stable key, a default,
//! bounds, a unit, a value marker and a one-line description. [`Tunables`] holds the
//! overrides only: a system reads `state.tunables.get(Tunable::...)` (a typed id, no string
//! lookup), which is the default unless the run set it. Overrides come from a text file
//! (`--tune`, [`Tunables::parse`]), are stored in the state and saved with it when there are
//! any, so a replay reproduces a tuned run. Values the data carries are never registered:
//! they are read from the data.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Where a tunable's default comes from (`instructions/provenance.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Marker {
    /// A reference target OpenSH matches: changed only by measuring again against the
    /// reference, never by feel or a playtest.
    Reference,
    /// A placeholder until something better is known.
    Guess,
    /// A rule OpenSH decides for itself.
    Ours,
    /// Set to meet a target of OpenSH's own playtests.
    Tuning,
    /// Fitted to a measured target.
    OurFit,
}

impl Marker {
    /// The marker as the documentation writes it.
    pub fn name(self) -> &'static str {
        match self {
            Marker::Reference => "reference",
            Marker::Guess => "guess",
            Marker::Ours => "ours",
            Marker::Tuning => "tuning",
            Marker::OurFit => "our fit",
        }
    }
}

/// One registered tunable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TunableDef {
    /// The stable key (`<area>.<name>`) of the override file.
    pub key: &'static str,
    /// The value without an override.
    pub default: f64,
    /// The smallest value an override may set.
    pub min: f64,
    /// The largest value an override may set.
    pub max: f64,
    /// The unit (`m`, `s`, `x` for a factor ...).
    pub unit: &'static str,
    /// Where the default comes from.
    pub marker: Marker,
    /// One line on what the value does.
    pub doc: &'static str,
}

/// The registry: `/// doc` then `Variant = "key", default, min, max, "unit", Marker;`.
macro_rules! tunables {
    ($( $(#[doc = $doc:literal])* $variant:ident = $key:literal, $default:expr, $min:expr,
        $max:expr, $unit:literal, $marker:ident; )*) => {
        /// A registered tunable's id ([`Tunable::def`]).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Tunable {
            $( $(#[doc = $doc])* $variant, )*
        }

        /// Every registered tunable, in [`Tunable`] order.
        pub const REGISTRY: &[TunableDef] = &[$(
            TunableDef {
                key: $key,
                default: $default,
                min: $min,
                max: $max,
                unit: $unit,
                marker: Marker::$marker,
                doc: concat!($($doc),*).trim_ascii(),
            },
        )*];

        impl Tunable {
            /// Every tunable, in registry order.
            pub const ALL: &[Tunable] = &[$(Tunable::$variant),*];
        }
    };
}

tunables! {
    /// How much wider than the observer's seen length the sight corridor is at the observer's end when hulls block an enemy eye.
    CorridorMargin = "sensors.corridor_margin",
        crate::sensors::blocking::CORRIDOR_MARGIN, 0.0, 500.0, "m", Reference;
    /// How long a depth-charge burst deafens hydrophones and sonars with the extra charge_deafening where the data set's tuning gives no time.
    ChargeDeafeningTime = "sensors.charge_deafening_time",
        crate::sensors::acoustic::DISTURBANCE_TIME, 0.0, 600.0, "s", Guess;
    /// The wind at which the enemy impairment's near-surface hydrophone share is full (calm: none).
    NearSurfaceMaxWind = "sensors.near_surface_max_wind",
        crate::sensors::impairment::NEAR_SURFACE_MAX_WIND, 1.0, 50.0, "m/s", Reference;
    /// The multiplier on the cube of the moon's phase in the enemy's night light factor (a half moon an eighth of a full one).
    MoonAlbedo = "sensors.moon_albedo",
        crate::sensors::factors::MOON_ALBEDO, 0.0, 10.0, "x", Reference;
    /// With the extra deck_work_enemy_watch: how near an enemy the boat holds stops her deck transfer.
    DeckWorkEnemyRange = "weapons.deck_work_enemy_range",
        crate::weapons::DECK_WORK_ENEMY_RANGE, 0.0, 100_000.0, "m", Guess;
    /// How far a manual ping or an echo sounding betrays the boat with the extra ping_betrayal, as a multiple of the sonar's maximum range.
    PingBetrayalReach = "sensors.ping_betrayal_reach",
        crate::sensors::acoustic::PING_HEARD_FACTOR, 0.0, 5.0, "x", Guess;
    /// Spacing of the terrain samples along a player sensor's line of sight (the floor source gives no cell size).
    TerrainSampleStep = "sensors.terrain_sample_step",
        crate::sensors::terrain_mask::SAMPLE_STEP, 10.0, 1000.0, "m", Ours;
    /// Share of a target's height above the sea at which a player sensor's line of sight over the terrain ends.
    TerrainTargetShare = "sensors.terrain_target_share",
        crate::sensors::terrain_mask::TARGET_SHARE, 0.0, 1.0, "x", Reference;
    /// Half the opening a searchlight without a lamp record (a shore site's) lights within.
    SearchlightUnrecordedHalfAngle = "sensors.searchlight_unrecorded_half_angle",
        crate::searchlight::UNRECORDED_HALF_ANGLE_DEG, 0.5, 45.0, "deg", Guess;
    /// The trim water the crew may take in against flood water, as a share of the submerged mass (extra `crew_trim_compensation`).
    CrewTrimCapacity = "physics.crew_trim_capacity",
        crate::physics::vertical::TRIM_CAPACITY, 0.0, 0.1, "x", Guess;
    /// How fast the crew floods its trim water in (extra `crew_trim_compensation`).
    CrewTrimFloodRate = "physics.crew_trim_flood_rate",
        crate::physics::vertical::TRIM_FLOOD_RATE, 0.0, 1000.0, "kg/s", Guess;
    /// Rigged for silent running, the crew pumps its trim water anyway this far past the ordered depth (extra `crew_trim_compensation`).
    CrewTrimSilentSlip = "physics.crew_trim_silent_slip",
        crate::physics::vertical::SILENT_PUMP_SLIP, 0.0, 200.0, "m", Guess;
    /// A torpedo hit's second shove on the struck hull, a second after the first, as a share of the first.
    HitSecondShove = "physics.hit_second_shove",
        crate::physics::impulse::SECOND_SHOVE_SHARE, 0.0, 3.0, "x", Guess;
    /// A torpedo hit's vertical kick upward at the hit point, 0.3 s after the first shove, as a share of the torpedo's impulse.
    HitKick = "physics.hit_kick",
        crate::physics::impulse::KICK_SHARE, 0.0, 3.0, "x", Guess;
    /// HP air a torpedo launch takes, as a share of the bank (extra `air_costs`).
    TorpedoAir = "supplies.torpedo_air",
        crate::supplies::TORPEDO_AIR, 0.0, 0.1, "x", Guess;
    /// HP air a diesel start takes, as a share of the bank (extra `air_costs`).
    DieselStartAir = "supplies.diesel_start_air",
        crate::supplies::DIESEL_START_AIR, 0.0, 0.1, "x", Guess;
    /// HP air a wrecked compressor loses per hour, as a share of the bank, scaled by its damage (extra `air_costs`).
    CompressorLeak = "supplies.compressor_leak",
        crate::supplies::AIR_LEAK_RATE, 0.0, 0.5, "x/h", Guess;
    /// How much more damage the player's boat takes with Realistic vulnerability on, when the extra realistic_damage_factors is on.
    RealisticVulnerability = "damage.realistic_vulnerability",
        crate::damage::REALISTIC_VULNERABILITY, 1.0, 4.0, "x", Guess;
    /// How many times slower ships sink with Realistic ship sinking time on, when the extra realistic_damage_factors is on.
    RealisticSinkingFactor = "damage.realistic_sinking_factor",
        crate::damage::ship::REALISTIC_SINKING_FACTOR, 1.0, 10.0, "x", Guess;
    /// A lost ship's hull opens to the sea: each compartment takes a hole of this share of its length × the beam at the keel.
    LostHullOpening = "damage.lost_hull_opening",
        crate::damage::ship::LOST_OPENING, 0.0, 0.05, "x", OurFit;
    /// Each half of a ship broken in two takes the sea at its broken end through this share of beam × draught.
    HalfOpening = "damage.half_opening",
        crate::damage::keel::halves::HALF_OPENING, 0.0, 0.5, "x", OurFit;
    /// The share of her hit points a short hull's damage must reach for a contact hit amidships to break her in two.
    GirderShare = "damage.girder_share",
        crate::damage::ship::GIRDER_SHARE, 0.05, 1.0, "x", Guess;
    /// How often an attacking escort fires a star shell at night under Hard escorts.
    AswAttackStarInterval = "asw.attack_star_interval",
        crate::asw::escort::STAR_INTERVAL_ENGAGED, 10.0, 3600.0, "s", Guess;
    /// How close the listener of an attack plan comes to the remembered contact while the others attack.
    AswListenerStandoff = "asw.listener_standoff",
        crate::asw::escort::LISTENER_STANDOFF, 0.0, 500.0, "m", Ours;
    /// With the extra escort_group_sharing: how far from the ship that holds a contact another escort group's leader takes it.
    AswGroupShareRadius = "asw.group_share_radius",
        crate::asw::escort::GROUP_SHARE_RADIUS, 0.0, 100_000.0, "m", Guess;
    /// With the extra escort_group_sharing: the most a receiving group's reported fix lies off the passing ship's own.
    AswGroupShareError = "asw.group_share_error",
        crate::asw::escort::GROUP_SHARE_ERROR, 0.0, 10_000.0, "m", Guess;
    /// The weight of the formation's course against the way out from its centre in the direction a screen escort sweeps out.
    ConvoySweepAhead = "convoy.sweep_ahead_share",
        crate::convoy::SWEEP_AHEAD_SHARE, 0.0, 2.0, "x", Guess;
    /// How long an AI ship following a coast may come no nearer her waypoint before she takes the next one.
    CoastProgressTime = "ai.coast_progress_time",
        crate::ai::COAST_PROGRESS_TIME, 60.0, 7200.0, "s", Guess;
    /// How far the rays reach that choose the side an AI ship rounds the land on.
    CoastProbe = "avoid.coast_probe",
        crate::avoid::COAST_PROBE, 500.0, 20000.0, "m", Guess;
    /// How often an aircraft's homing torpedo checks whether it reaches the boat.
    AirHomingCheckInterval = "air.homing_check_interval",
        crate::air::homing::CHECK_INTERVAL, 0.05, 60.0, "s", Guess;
    /// With the extra `ai_gunnery_warmup`: the factor on an AI surface gun's laying errors at its first volley at a target.
    AiRangingStart = "guns.ai_ranging_start", 10.0, 1.0, 50.0, "x", Guess;
    /// With the extra `ai_gunnery_warmup`: volleys at one target after which an AI surface gun's laying errors are settled.
    AiRangingVolleys = "guns.ai_ranging_volleys", 40.0, 1.0, 400.0, "volleys", Guess;
    /// With the extra `ai_gunnery_warmup`: an AI gun's added elevation error (σ) for the default crew rating.
    AiElevationError = "guns.ai_elevation_error", 0.0015, 0.0, 0.05, "rad", Guess;
    /// The hull integrity below which headquarters' status answer counts the boat in trouble (the packs; a run's override wins over the profile's `[HQ REPLIES] HullTrouble`).
    HqHullTrouble = "hq.hull_trouble", 0.5, 0.0, 1.0, "x", Guess;
    /// The fuel share below which headquarters' status answer counts the boat in trouble (the packs; a run's override wins over the profile's `[HQ REPLIES] FuelTrouble`).
    HqFuelTrouble = "hq.fuel_trouble", 0.25, 0.0, 1.0, "x", Guess;
    /// How far in from the navigation chart's edge its degree labels stand, where a data set draws them and its profile gives no `[MAP] DegreeLabelInset`.
    MapDegreeLabelInset = "map.degree_label_inset", 12.0, 0.0, 200.0, "px", Guess;
    /// A unit of a campaign group in play farther than this from its station in the formation (without one: from the formation's centre) streams as a group of its own.
    StreamStraggleDistance = "stream.straggle_distance", 5000.0, 500.0, 100_000.0, "m", Ours;
    /// A unit of a campaign group in play slower than this while its formation sails on has stopped and streams as a group of its own.
    StreamStoppedSpeed = "stream.stopped_speed", 0.25, 0.0, 5.0, "m/s", Ours;
    /// With the extra `mission_weather_as_written`: the wind one step of a mission's `WindRand` lets it drift from the start wind.
    WeatherWindRandStep = "weather.wind_rand_step",
        crate::weather::WIND_RAND_STEP, 0.0, 15.0, "m/s", Ours;
    /// With the extra `reactive_air_cover`: the factor on the campaign air sessions' chance in an area just after the boat was sighted there.
    AirSightingBoost = "air.sighting_boost", 1.5, 1.0, 10.0, "x", Guess;
    /// With the extra `reactive_air_cover`: days over which that factor falls back to 1.
    AirSightingDecayDays = "air.sighting_decay_days", 3.0, 0.1, 60.0, "d", Guess;
}

impl Tunable {
    /// The registry entry.
    pub fn def(self) -> &'static TunableDef {
        &REGISTRY[self as usize]
    }

    /// The tunable a key names.
    pub fn by_key(key: &str) -> Option<Tunable> {
        let key = key.trim();
        Tunable::ALL.iter().copied().find(|t| t.def().key == key)
    }
}

/// Keys of tunables that are gone: an override file or a save that still sets one loads,
/// the key skipped with a warning.
const REMOVED: [&str; 1] = ["sensors.periscope_raise_factor"];

/// Whether `key` names a removed tunable ([`REMOVED`]); warns once per key read.
fn removed(key: &str) -> bool {
    let gone = REMOVED.contains(&key.trim());
    if gone {
        tracing::warn!("tunable {key} no longer exists; its value is ignored");
    }
    gone
}

/// Why an override was refused.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum TunableError {
    /// No registered tunable has the key.
    #[error("unknown tunable `{0}` (`--list-tunables` lists them)")]
    Unknown(String),
    /// The value is not a finite number.
    #[error("`{key}`: `{value}` is not a number")]
    NotANumber {
        /// The key.
        key: String,
        /// The text given.
        value: String,
    },
    /// The value is outside the tunable's bounds.
    #[error("`{key}` = {value} is outside {min}..={max}")]
    OutOfBounds {
        /// The key.
        key: &'static str,
        /// The value given.
        value: f64,
        /// The bounds.
        min: f64,
        /// The bounds.
        max: f64,
    },
    /// A line is not `key = value`.
    #[error("line {line}: `{text}` is not `key = value`")]
    Syntax {
        /// Line number from 1.
        line: usize,
        /// The line.
        text: String,
    },
    /// A key is given twice.
    #[error("`{0}` is given twice")]
    Twice(&'static str),
}

/// The run's overrides of registered tunables (empty: every default).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tunables {
    /// The overrides, sorted by id, one per tunable.
    overrides: Vec<(Tunable, f64)>,
}

impl Tunables {
    /// The value of `id`: its override, else its default.
    pub fn get(&self, id: Tunable) -> f64 {
        self.overrides
            .iter()
            .find(|(t, _)| *t == id)
            .map_or(id.def().default, |&(_, v)| v)
    }

    /// Overrides `id` with `value`, refused outside its bounds or when not finite.
    pub fn set(&mut self, id: Tunable, value: f64) -> Result<(), TunableError> {
        let def = id.def();
        if !value.is_finite() {
            return Err(TunableError::NotANumber {
                key: def.key.into(),
                value: value.to_string(),
            });
        }
        if value < def.min || value > def.max {
            return Err(TunableError::OutOfBounds {
                key: def.key,
                value,
                min: def.min,
                max: def.max,
            });
        }
        match self.overrides.binary_search_by_key(&id, |&(t, _)| t) {
            Ok(i) => self.overrides[i].1 = value,
            Err(i) => self.overrides.insert(i, (id, value)),
        }
        Ok(())
    }

    /// Reads an override file: one `key = value` per line, `#` starts a comment, blank
    /// lines are skipped. Unknown keys, values out of bounds and a key given twice are
    /// refused; a removed tunable's key is skipped ([`REMOVED`]).
    pub fn parse(text: &str) -> Result<Tunables, TunableError> {
        let mut out = Tunables::default();
        for (n, raw) in text.lines().enumerate() {
            let line = raw.split_once('#').map_or(raw, |(l, _)| l).trim();
            if line.is_empty() {
                continue;
            }
            let (key, value) = line.split_once('=').ok_or_else(|| TunableError::Syntax {
                line: n + 1,
                text: line.into(),
            })?;
            let (key, value) = (key.trim(), value.trim());
            if removed(key) {
                continue;
            }
            let id = Tunable::by_key(key).ok_or_else(|| TunableError::Unknown(key.into()))?;
            if out.overrides.iter().any(|(t, _)| *t == id) {
                return Err(TunableError::Twice(id.def().key));
            }
            let v: f64 = value.parse().map_err(|_| TunableError::NotANumber {
                key: key.into(),
                value: value.into(),
            })?;
            out.set(id, v)?;
        }
        Ok(out)
    }

    /// No override set.
    pub fn is_empty(&self) -> bool {
        self.overrides.is_empty()
    }

    /// The overrides, in registry order.
    pub fn overrides(&self) -> impl Iterator<Item = (Tunable, f64)> + '_ {
        self.overrides.iter().copied()
    }
}

impl fmt::Display for Tunables {
    /// The overrides as an override file (`key = value` lines).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (t, v) in self.overrides() {
            writeln!(f, "{} = {v}", t.def().key)?;
        }
        Ok(())
    }
}

/// The registry as text, one tunable per line: key, default, bounds, unit, marker and
/// description (`--list-tunables`).
pub fn listing() -> String {
    let mut text = String::new();
    for d in REGISTRY {
        text.push_str(&format!(
            "{} = {}  [{}..={} {}]  *{}*  {}\n",
            d.key,
            d.default,
            d.min,
            d.max,
            d.unit,
            d.marker.name(),
            d.doc
        ));
    }
    text
}

impl Serialize for Tunables {
    /// A map of key to value.
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = s.serialize_map(Some(self.overrides.len()))?;
        for (t, v) in self.overrides() {
            map.serialize_entry(t.def().key, &v)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Tunables {
    /// A map of key to value; unknown keys and values out of bounds are refused, a removed
    /// tunable's key is skipped ([`REMOVED`]).
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let map = std::collections::BTreeMap::<String, f64>::deserialize(d)?;
        let mut out = Tunables::default();
        for (key, v) in map {
            if removed(&key) {
                continue;
            }
            let id = Tunable::by_key(&key)
                .ok_or_else(|| serde::de::Error::custom(TunableError::Unknown(key)))?;
            out.set(id, v).map_err(serde::de::Error::custom)?;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registry_is_in_order_and_its_defaults_lie_in_bounds() {
        assert_eq!(REGISTRY.len(), Tunable::ALL.len());
        for (i, &t) in Tunable::ALL.iter().enumerate() {
            let d = t.def();
            assert_eq!(t as usize, i);
            assert_eq!(Tunable::by_key(d.key), Some(t));
            assert!(d.min <= d.default && d.default <= d.max, "{}", d.key);
            assert!(!d.doc.is_empty() && d.key.contains('.'), "{}", d.key);
        }
        assert_eq!(
            Tunable::CorridorMargin.def().default,
            crate::sensors::blocking::CORRIDOR_MARGIN
        );
        assert!(listing().contains("sensors.ping_betrayal_reach = 1.5"));
        // The masts move over the data's time: no raise factor to tune.
        assert!(!listing().contains("periscope_raise_factor"));
    }

    #[test]
    fn a_removed_tunable_is_skipped_not_refused() {
        let t = Tunables::parse(
            "sensors.periscope_raise_factor = 1.3
sensors.corridor_margin = 80
",
        )
        .unwrap();
        assert_eq!(t.overrides().count(), 1);
        assert!(matches!(
            Tunables::parse("sensors.no_such_thing = 1\n"),
            Err(TunableError::Unknown(_))
        ));
        // A save's map that still holds it loads.
        let json = r#"{"sensors.periscope_raise_factor": 1.3, "sensors.corridor_margin": 80.0}"#;
        let parsed = opensh_save::parse_value(json).unwrap();
        let mut t = Tunables::default();
        opensh_save::json::load_into(&mut t, &parsed).unwrap();
        assert_eq!(
            t.overrides().collect::<Vec<_>>(),
            [(Tunable::CorridorMargin, 80.0)]
        );
    }

    #[test]
    fn overrides_parse_and_bad_files_are_refused() {
        let t = Tunables::parse(
            "# a comment\n\nsensors.corridor_margin = 80  # wider\nsensors.ping_betrayal_reach=1\n",
        )
        .unwrap();
        assert_eq!(t.get(Tunable::CorridorMargin), 80.0);
        assert_eq!(t.get(Tunable::PingBetrayalReach), 1.0);
        assert_eq!(Tunables::default().get(Tunable::PingBetrayalReach), 1.5);
        assert_eq!(Tunables::parse(&t.to_string()).unwrap(), t);
        let err = |text: &str| Tunables::parse(text).unwrap_err();
        assert!(matches!(err("sensors.nope = 1"), TunableError::Unknown(_)));
        assert!(matches!(
            err("sensors.corridor_margin = 501"),
            TunableError::OutOfBounds { .. }
        ));
        assert!(matches!(
            err("sensors.corridor_margin = x"),
            TunableError::NotANumber { .. }
        ));
        assert!(matches!(
            err("sensors.corridor_margin = NaN"),
            TunableError::NotANumber { .. }
        ));
        assert!(matches!(
            err("sensors.corridor_margin"),
            TunableError::Syntax { line: 1, .. }
        ));
        assert!(matches!(
            err("sensors.corridor_margin = 1\nsensors.corridor_margin = 2"),
            TunableError::Twice(_)
        ));
    }

    #[test]
    fn overrides_save_as_a_map_and_bad_saves_are_refused() {
        use opensh_save::{from_value, json, to_value};
        let mut t = Tunables::default();
        t.set(Tunable::PingBetrayalReach, 2.0).unwrap();
        let value = to_value(&t);
        assert_eq!(value, json!({"sensors.ping_betrayal_reach": 2.0}));
        assert_eq!(from_value::<Tunables>(&value).unwrap(), t);
        assert!(from_value::<Tunables>(&json!({"sensors.nope": 1.0})).is_err());
        assert!(from_value::<Tunables>(&json!({"sensors.corridor_margin": -1.0})).is_err());
    }
}
