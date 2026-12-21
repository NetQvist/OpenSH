//! The fidelity setting (`documentation/simulation/fidelity.md`): which behaviours the
//! simulation runs where more than one is offered.
//!
//! A [`Fidelity`] is a [`Profile`] (Faithful, OpenSH+), an [`EscortDoctrine`]
//! and per-switch overrides. Each [`Switch`] has a [`SwitchKind`] that sets its default: an
//! extra's by the profile, a pack option's by the data profile's shipped state
//! ([`Fidelity::pack_defaults`], filled from the data set's tuning,
//! `crate::tuning::Tuning::pack_defaults`); an override wins over either. Systems ask
//! [`Fidelity::on`] (through [`crate::SimState::fidelity`]); the setting is saved with the
//! simulation (the overrides, never the pack defaults) and so carried by saves and replays.
//! Units never damage or sink themselves, stall or loop in any setting: such behaviour is
//! never behind a switch.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// The fidelity profile: the set of defaults the switches take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Profile {
    /// The intended behaviour and numbers; every switch off (the default).
    #[default]
    #[serde(rename = "faithful")]
    Faithful,
    /// Faithful with OpenSH's own enhancements on.
    #[serde(rename = "opensh+")]
    OpenShPlus,
}

impl Profile {
    /// Every profile, from the most faithful.
    pub const ALL: [Profile; 2] = [Profile::Faithful, Profile::OpenShPlus];

    /// The profile's text name (`faithful`, `opensh+`).
    pub fn name(self) -> &'static str {
        match self {
            Profile::Faithful => "faithful",
            Profile::OpenShPlus => "opensh+",
        }
    }

    /// The profile a text name gives (case ignored; `opensh_plus` also names OpenSH+).
    pub fn parse(text: &str) -> Option<Profile> {
        let t = text.trim().to_ascii_lowercase();
        if t == "opensh_plus" {
            return Some(Profile::OpenShPlus);
        }
        Profile::ALL.into_iter().find(|p| p.name() == t)
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Profile {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Profile::parse(s).ok_or_else(|| format!("unknown fidelity `{s}` (faithful or opensh+)"))
    }
}

/// How escorts hunt a boat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum EscortDoctrine {
    /// The intended hunt (the default).
    #[default]
    #[serde(rename = "faithful")]
    Faithful,
    /// A harder hunt (OpenSH's own).
    #[serde(rename = "hard")]
    Hard,
}

impl EscortDoctrine {
    /// Every doctrine.
    pub const ALL: [EscortDoctrine; 2] = [EscortDoctrine::Faithful, EscortDoctrine::Hard];

    /// The doctrine's text name (`faithful`, `hard`).
    pub fn name(self) -> &'static str {
        match self {
            EscortDoctrine::Faithful => "faithful",
            EscortDoctrine::Hard => "hard",
        }
    }

    /// The doctrine a text name gives (case ignored).
    pub fn parse(text: &str) -> Option<EscortDoctrine> {
        let t = text.trim().to_ascii_lowercase();
        EscortDoctrine::ALL.into_iter().find(|d| d.name() == t)
    }
}

impl fmt::Display for EscortDoctrine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for EscortDoctrine {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        EscortDoctrine::parse(s)
            .ok_or_else(|| format!("unknown escort doctrine `{s}` (faithful or hard)"))
    }
}

/// What a switch is, which sets its default in each profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SwitchKind {
    /// An OpenSH enhancement: on only in OpenSH+.
    Extra,
    /// A data set's optional rule: the data profile's shipped state in every profile unless
    /// set ([`Fidelity::pack_defaults`]).
    PackOption,
}

impl SwitchKind {
    /// The switch's default in `profile` without a data profile's shipped state: an extra
    /// on only in OpenSH+, a pack option off (a data profile that carries the option gives
    /// its own default, [`Fidelity::default_of`]).
    pub fn default_in(self, profile: Profile) -> bool {
        match self {
            SwitchKind::Extra => profile == Profile::OpenShPlus,
            SwitchKind::PackOption => false,
        }
    }

    /// The kind's text name (`extra`, `pack option`).
    pub fn name(self) -> &'static str {
        match self {
            SwitchKind::Extra => "extra",
            SwitchKind::PackOption => "pack option",
        }
    }
}

/// The switches: one line each, `/// doc`, `Variant = "text_name", Kind;`.
macro_rules! switches {
    ($( $(#[doc = $doc:literal])* $variant:ident = $name:literal, $kind:ident; )*) => {
        /// One behaviour the fidelity setting turns on or off ([`Fidelity::on`]).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Switch {
            $( $(#[doc = $doc])* $variant, )*
        }

        impl Switch {
            /// Every switch, in declaration order.
            pub const ALL: &[Switch] = &[$(Switch::$variant),*];

            /// The switch's stable text name (snake case).
            pub fn name(self) -> &'static str {
                match self { $( Switch::$variant => $name, )* }
            }

            /// What the switch is.
            pub fn kind(self) -> SwitchKind {
                match self { $( Switch::$variant => SwitchKind::$kind, )* }
            }

            /// The switch's one-line description.
            pub fn doc(self) -> &'static str {
                match self { $( Switch::$variant => concat!($($doc),*).trim_ascii(), )* }
            }
        }
    };
}

switches! {
    /// The realistic-vulnerability and realistic-sinking realism switches also scale the damage taken and the sinking time.
    RealisticDamageFactors = "realistic_damage_factors", Extra;
    /// Every depth-charge burst deafens the sonars and hydrophones near it for a while.
    ChargeDeafening = "charge_deafening", Extra;
    /// The command room's crew efficiency scales diving and steering.
    CrewEfficiencyDivingSteering = "crew_efficiency_diving_steering", Extra;
    /// The crew pumps the trim tanks against flood water and follows the silent-running pump rules.
    CrewTrimCompensation = "crew_trim_compensation", Extra;
    /// Torpedo launches and diesel starts use compressed air, and the compressor leaks.
    AirCosts = "air_costs", Extra;
    /// The weather keeps campaign aircraft on the ground or shortens their patrols.
    CampaignAirWeather = "campaign_air_weather", Extra;
    /// Campaign aircraft take off after a delay.
    CampaignAirTakeoffDelay = "campaign_air_takeoff_delay", Extra;
    /// Direction-finding fixes on the boat's radio messages send campaign aircraft to her.
    CampaignAirDirectionFinding = "campaign_air_direction_finding", Extra;
    /// AI gunners range in with a growing accuracy, with an extra vertical error and the sea's share on the laying.
    AiGunneryWarmup = "ai_gunnery_warmup", Extra;
    /// A damaged aircraft breaks off its attack.
    AircraftDamageAbort = "aircraft_damage_abort", Extra;
    /// The repair team goes to the worst damage without an order.
    AutoRepairTeam = "auto_repair_team", Extra;
    /// The echo sounding and the boat's own active sonar pings make enemy hydrophones detect her.
    PingBetrayal = "ping_betrayal", Extra;
    /// Merchants flee from a threat.
    MerchantFlight = "merchant_flight", Extra;
    /// A convoy turns away from the side a torpedo hit.
    ConvoyEmergencyTurns = "convoy_emergency_turns", Extra;
    /// A convoy scatters after repeated hits.
    ConvoyScatter = "convoy_scatter", Extra;
    /// At night the player's lookouts see less by the data set's night factor (never the enemy's eyes).
    PackNightVisionCut = "pack_night_vision_cut", PackOption;
    /// Aircraft carry homing torpedoes from the data set's date.
    PackAirHomingTorpedoes = "pack_air_homing_torpedoes", PackOption;
    /// Headquarters radios a line on each sinking: a new tonnage category of the patrol, a large single sinking, a wrong ship.
    HqSinkingReplies = "hq_sinking_replies", Extra;
    /// Under the packs' deck-reload rule an enemy held near the boat stops the deck transfer and the crew secures the deck.
    DeckWorkEnemyWatch = "deck_work_enemy_watch", Extra;
    /// Ports, foreign ports and supply ships alongside refit the boat in full (torpedoes, fuel, repairs, guns) and the patrol goes on.
    MidPatrolRefit = "mid_patrol_refit", Extra;
    /// Crew life: men walk to and from their seats, tired men move slower and faces show the crew's morale and fatigue.
    CrewLife = "crew_life", Extra;
    /// The player hears the pings of two enemy ships at a time, not one.
    TwoPingersHeard = "two_pingers_heard", Extra;
    /// Generated battles take OpenSH's own composition: a template's leg in six months, the seats in a line at the chosen range.
    GeneratedMissionPreset = "generated_mission_preset", Extra;
    /// A single mission's weather follows its own change interval and drift limits instead of the seasonal rule.
    MissionWeatherAsWritten = "mission_weather_as_written", Extra;
    /// Time compression may go above the data's maximum on the navigation map while nothing calls for attention.
    TransitCompression = "transit_compression", Extra;
    /// A convoy that was attacked turns onto another route the data gives it.
    ConvoyReroute = "convoy_reroute", Extra;
    /// Air patrols over an area grow after the boat is sighted there.
    ReactiveAirCover = "reactive_air_cover", Extra;
    /// Escort groups pass a held contact to other escort groups nearby, which send help.
    EscortGroupSharing = "escort_group_sharing", Extra;
    /// Equipment repairs take the data set's longer times.
    PackRepairTime = "pack_repair_time", PackOption;
    /// The weapons officer's range for the TDC is rounded to steps that grow with the distance.
    PackRangeRounding = "pack_range_rounding", PackOption;
    /// On the snorkel the telegraph is capped, lower in a wind and closed in a gale.
    PackSnorkelRule = "pack_snorkel_rule", PackOption;
    /// Above the data set's speeds the periscope view blurs and the periscopes are lowered.
    PackPeriscopeSpeed = "pack_periscope_speed", PackOption;
    /// The player's hydrophone hears nothing near the surface or while the diesels drive the boat.
    PackHydrophoneBlock = "pack_hydrophone_block", PackOption;
    /// Tube reloads stop near the surface in a wind above the boat's storm limit.
    PackStormReload = "pack_storm_reload", PackOption;
    /// The watch warns of the heaviest fog setting in or lifting near the surface, and time compression drops.
    PackFogWarning = "pack_fog_warning", PackOption;
    /// Diesels run hard may be damaged.
    PackDieselOverload = "pack_diesel_overload", PackOption;
    /// A collision with a ship does the data set's larger hull damage to the boat.
    PackCollisionDamage = "pack_collision_damage", PackOption;
    /// The crew breathes renewable air and then bottled oxygen instead of the CO2 model.
    PackOxygen = "pack_oxygen", PackOption;
    /// The weather changes by the data set's own rules: its interval, first change, winds past the most, storm end and least winds.
    PackWeatherRules = "pack_weather_rules", PackOption;
    /// A torpedo set shallow in a seaway fails at firing, with the data set's failure rates.
    PackTorpedoLaunchFailure = "pack_torpedo_launch_failure", PackOption;
    /// Deck-container reloads hold the speed down, keep the boat from diving and take time to secure after a crash dive.
    PackDeckReload = "pack_deck_reload", PackOption;
    /// Rigged for silent running deep, the ordered depth slowly creeps down.
    PackSilentDepthCreep = "pack_silent_depth_creep", PackOption;
    /// The electric motors draw a least power from the battery while the screws turn.
    PackElectricFloor = "pack_electric_floor", PackOption;
    /// A campaign patrol starts in a random weather of its region.
    PackRandomStartWeather = "pack_random_start_weather", PackOption;
    /// The enemy's sonar and hydrophone ranges and the thermal layer's depth vary per patrol.
    PackRandomSensors = "pack_random_sensors", PackOption;
    /// A near depth charge pushes the boat off her depth.
    PackChargePush = "pack_charge_push", PackOption;
    /// The wind cuts the ordered speed of computer-controlled ships and boats.
    PackWindCutsOrders = "pack_wind_cuts_orders", PackOption;
}

impl Switch {
    /// The switch a text name gives (case ignored, `-` read as `_`).
    pub fn parse(text: &str) -> Option<Switch> {
        let t = text.trim().to_ascii_lowercase().replace('-', "_");
        Switch::ALL.iter().copied().find(|s| s.name() == t)
    }

    /// Every switch's name, comma-separated (for messages).
    pub fn names() -> String {
        Switch::ALL
            .iter()
            .map(|s| s.name())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl fmt::Display for Switch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Switch {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Switch::parse(s).ok_or_else(|| format!("unknown switch `{s}` (one of {})", Switch::names()))
    }
}

impl Serialize for Switch {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for Switch {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = String::deserialize(d)?;
        name.parse().map_err(serde::de::Error::custom)
    }
}

/// One switch set on or off: the text `<name>=on|off` (`--switch`, the scenario file's
/// `switch` lines).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SwitchSetting {
    /// The switch.
    pub switch: Switch,
    /// On or off.
    pub on: bool,
}

impl FromStr for SwitchSetting {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (name, value) = s
            .split_once('=')
            .ok_or_else(|| format!("switch `{s}`: expected <name>=on|off"))?;
        let on = match value.trim().to_ascii_lowercase().as_str() {
            "on" | "true" | "1" => true,
            "off" | "false" | "0" => false,
            v => return Err(format!("switch `{s}`: `{v}` is neither on nor off")),
        };
        Ok(SwitchSetting {
            switch: name.parse()?,
            on,
        })
    }
}

/// The fidelity setting: a profile, the escort doctrine and the switches set apart from
/// their defaults.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Fidelity {
    /// The profile whose defaults the extras take.
    pub profile: Profile,
    /// How escorts hunt.
    pub escorts: EscortDoctrine,
    /// Switches set apart from their defaults, by name.
    pub overrides: BTreeMap<Switch, bool>,
    /// The pack options the data profile carries, with the state it ships them in: their
    /// defaults (`crate::tuning::Tuning::pack_defaults`; a pack option not listed is off).
    /// Filled from the data set's tuning when a game starts or loads; never saved (the same
    /// data gives the same defaults) and not part of the setting's equality.
    #[serde(skip)]
    pub pack_defaults: BTreeMap<Switch, bool>,
}

impl PartialEq for Fidelity {
    fn eq(&self, other: &Self) -> bool {
        self.profile == other.profile
            && self.escorts == other.escorts
            && self.overrides == other.overrides
    }
}

impl Eq for Fidelity {}

impl Fidelity {
    /// The profile's defaults, the faithful escort doctrine and no overrides.
    pub fn new(profile: Profile) -> Self {
        Fidelity {
            profile,
            ..Fidelity::default()
        }
    }

    /// The default of `switch`: an extra's by the profile, a pack option's by the data
    /// profile's shipped state ([`Fidelity::pack_defaults`]; off where it is not carried).
    pub fn default_of(&self, switch: Switch) -> bool {
        match switch.kind() {
            SwitchKind::Extra => SwitchKind::Extra.default_in(self.profile),
            SwitchKind::PackOption => self.pack_defaults.get(&switch).copied().unwrap_or(false),
        }
    }

    /// Whether `switch` is on: its override, else its default ([`Fidelity::default_of`]).
    pub fn on(&self, switch: Switch) -> bool {
        if self.overrides.is_empty() {
            return self.default_of(switch);
        }
        self.overrides
            .get(&switch)
            .copied()
            .unwrap_or_else(|| self.default_of(switch))
    }

    /// Sets `switch` on or off whatever the profile says.
    pub fn set(&mut self, switch: Switch, on: bool) {
        self.overrides.insert(switch, on);
    }

    /// Applies a switch setting ([`Fidelity::set`]).
    pub fn apply(&mut self, setting: SwitchSetting) {
        self.set(setting.switch, setting.on);
    }

    /// Drops the override of `switch`: it follows its default again.
    pub fn clear(&mut self, switch: Switch) {
        self.overrides.remove(&switch);
    }

    /// The setting with the data profile's pack defaults `defaults`
    /// ([`Fidelity::pack_defaults`]).
    pub fn with_pack_defaults(mut self, defaults: BTreeMap<Switch, bool>) -> Self {
        self.pack_defaults = defaults;
        self
    }

    /// Every switch with whether it is on, in declaration order.
    pub fn switches(&self) -> impl Iterator<Item = (Switch, bool)> + '_ {
        Switch::ALL.iter().map(|&s| (s, self.on(s)))
    }

    /// The setting in one line: `<profile>, escorts <doctrine>[, <switch>=on|off ...]`.
    pub fn describe(&self) -> String {
        let mut text = format!("{}, escorts {}", self.profile, self.escorts);
        for (s, on) in &self.overrides {
            text.push_str(&format!(", {s}={}", if *on { "on" } else { "off" }));
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_has_its_default_in_both_profiles() {
        let cases = [
            (SwitchKind::Extra, Profile::Faithful, false),
            (SwitchKind::Extra, Profile::OpenShPlus, true),
            (SwitchKind::PackOption, Profile::Faithful, false),
            (SwitchKind::PackOption, Profile::OpenShPlus, false),
        ];
        for (kind, profile, on) in cases {
            assert_eq!(kind.default_in(profile), on, "{} in {profile}", kind.name());
        }
        assert_eq!(Profile::default(), Profile::Faithful);
        assert_eq!(EscortDoctrine::default(), EscortDoctrine::Faithful);
    }

    #[test]
    fn profiles_set_each_switch_and_overrides_win() {
        let faithful = Fidelity::default();
        assert!(Switch::ALL.iter().all(|&s| !faithful.on(s)), "all off");
        let mut plus = Fidelity::new(Profile::OpenShPlus);
        for &s in Switch::ALL {
            assert_eq!(plus.on(s), s.kind() == SwitchKind::Extra, "{s}");
        }
        assert!(plus.on(Switch::ChargeDeafening) && plus.on(Switch::ConvoyScatter));
        assert!(
            !plus.on(Switch::PackNightVisionCut),
            "pack options stay off"
        );
        plus.set(Switch::ChargeDeafening, false);
        plus.set(Switch::PackNightVisionCut, true);
        assert!(!plus.on(Switch::ChargeDeafening) && plus.on(Switch::PackNightVisionCut));
        plus.clear(Switch::ChargeDeafening);
        assert!(plus.on(Switch::ChargeDeafening));
    }

    #[test]
    fn names_parse_back_and_every_switch_has_a_doc() {
        for &s in Switch::ALL {
            assert_eq!(Switch::parse(s.name()), Some(s));
            assert_eq!(s.to_string(), s.name());
            assert!(!s.doc().is_empty() && !s.doc().starts_with(' '), "{s}");
        }
        for p in Profile::ALL {
            assert_eq!(p.name().parse::<Profile>(), Ok(p));
        }
        assert_eq!(Profile::parse("OpenSH+"), Some(Profile::OpenShPlus));
        assert_eq!("hard".parse::<EscortDoctrine>(), Ok(EscortDoctrine::Hard));
        let s: SwitchSetting = "charge-deafening=on".parse().unwrap();
        assert_eq!((s.switch, s.on), (Switch::ChargeDeafening, true));
        assert!("charge_deafening".parse::<SwitchSetting>().is_err());
        assert!("no_such_switch=on".parse::<SwitchSetting>().is_err());
        assert!("air_costs=maybe".parse::<SwitchSetting>().is_err());
    }

    #[test]
    fn the_new_extras_parse_and_print() {
        for (name, switch) in [
            ("ping_betrayal", Switch::PingBetrayal),
            ("merchant_flight", Switch::MerchantFlight),
            ("convoy_emergency_turns", Switch::ConvoyEmergencyTurns),
            ("convoy_scatter", Switch::ConvoyScatter),
            ("hq_sinking_replies", Switch::HqSinkingReplies),
            ("deck_work_enemy_watch", Switch::DeckWorkEnemyWatch),
            ("mid_patrol_refit", Switch::MidPatrolRefit),
            ("crew_life", Switch::CrewLife),
            ("two_pingers_heard", Switch::TwoPingersHeard),
            ("generated_mission_preset", Switch::GeneratedMissionPreset),
            (
                "mission_weather_as_written",
                Switch::MissionWeatherAsWritten,
            ),
            ("transit_compression", Switch::TransitCompression),
            ("convoy_reroute", Switch::ConvoyReroute),
            ("reactive_air_cover", Switch::ReactiveAirCover),
            ("escort_group_sharing", Switch::EscortGroupSharing),
        ] {
            assert_eq!(name.parse::<Switch>(), Ok(switch));
            assert_eq!(switch.to_string(), name);
            assert_eq!(switch.kind(), SwitchKind::Extra);
            let s: SwitchSetting = format!("{name}=on").parse().unwrap();
            assert_eq!((s.switch, s.on), (switch, true));
        }
    }

    #[test]
    fn pack_options_follow_the_data_profiles_shipped_state() {
        let shipped = BTreeMap::from([
            (Switch::PackRepairTime, true),
            (Switch::PackSnorkelRule, false),
        ]);
        for profile in Profile::ALL {
            let mut f = Fidelity::new(profile).with_pack_defaults(shipped.clone());
            assert!(f.on(Switch::PackRepairTime), "{profile}: shipped on");
            assert!(!f.on(Switch::PackSnorkelRule), "{profile}: shipped off");
            assert!(!f.on(Switch::PackOxygen), "{profile}: not carried");
            f.set(Switch::PackRepairTime, false);
            f.set(Switch::PackSnorkelRule, true);
            assert!(!f.on(Switch::PackRepairTime) && f.on(Switch::PackSnorkelRule));
            f.clear(Switch::PackRepairTime);
            assert!(
                f.on(Switch::PackRepairTime),
                "{profile}: back to the shipped state"
            );
        }
        // The defaults are no part of the setting: equal, and never saved.
        let plain = Fidelity::default();
        let filled = Fidelity::default().with_pack_defaults(shipped);
        assert_eq!(plain, filled);
        let value = opensh_save::to_value(&filled);
        assert_eq!(
            opensh_save::from_value::<Fidelity>(&value)
                .unwrap()
                .pack_defaults,
            BTreeMap::new()
        );
        for &s in Switch::ALL {
            assert_eq!(
                s.name().starts_with("pack_"),
                s.kind() == SwitchKind::PackOption
            );
        }
    }

    #[test]
    fn unknown_profile_and_switch_names_are_refused() {
        for name in ["corrected", "best", ""] {
            assert!(name.parse::<Profile>().is_err(), "{name}");
        }
        assert!("easy".parse::<EscortDoctrine>().is_err());
        for name in [
            "sensor_flags_as_written",
            "room_flood_condition_fixed",
            "nope",
        ] {
            assert!(name.parse::<Switch>().is_err(), "{name}");
            assert!(format!("{name}=on").parse::<SwitchSetting>().is_err());
        }
    }

    #[test]
    fn the_setting_saves_by_name_and_a_missing_member_is_the_default() {
        use opensh_save::{from_value, json, parse_value, to_value};
        let mut f = Fidelity::new(Profile::OpenShPlus);
        f.escorts = EscortDoctrine::Hard;
        f.set(Switch::AirCosts, false);
        let value = to_value(&f);
        assert_eq!(
            value,
            json!({"profile": "opensh+", "escorts": "hard", "overrides": {"air_costs": false}})
        );
        assert_eq!(from_value::<Fidelity>(&value).unwrap(), f);
        let empty = parse_value("{}").unwrap();
        assert_eq!(from_value::<Fidelity>(&empty).unwrap(), Fidelity::default());
        let bad = json!({"overrides": {"nope": true}});
        assert!(from_value::<Fidelity>(&bad).is_err());
        let old = json!({"overrides": {"sensor_flags_as_written": true}});
        assert!(from_value::<Fidelity>(&old).is_err());
        assert!(from_value::<Fidelity>(&json!({"profile": "corrected"})).is_err());
    }
}
