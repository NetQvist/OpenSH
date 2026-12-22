use std::collections::BTreeSet;

use opensh_sim::fidelity::Switch;

use super::*;

/// The profile section of OpenSH's compression rules the data cannot express (radio, fog,
/// the minimum key, the contact dialog, fatigue).
pub(super) const RULES: &str = "COMPRESSION RULES";

/// Key of the depth-charge disturbance time in a data set's global tuning file
/// (`opensh_app::profile::GlobalTuning`; the OAE data, `notes/content/rules/misc.md`).
pub(super) const DATA_DISTURBANCE_TIME: &str =
    "Duration water disturbance of hydrophone and sonar after DC (sec)";
/// Its on/off switch in the same file.
pub(super) const DATA_DISTURBANCE_SWITCH: &str = "Switch impact DC Explosions on sensors on or off";
/// The switch of the time-compression damping for fast units in the same file (OAE: off).
pub(super) const DATA_FAST_UNIT_DAMPING_SWITCH: &str = "Switch TC fix on or off";

/// The global tuning file's time-compression damping for fast units (`simulation/
/// attention.md`): OAE's data switches it off, so nothing is damped. Switched on (by a mod
/// layer), it is still not applied: the damping keeps fast units from stepping past the
/// detection checks at high compression, and OpenSH's sensors check every tick at any
/// compression (the simulation is the same at every compression level), so there is
/// nothing to step past. Logged so the choice is visible.
pub(super) fn check_fast_unit_damping(global: Option<&GlobalTuning>) {
    if let Some(r) = global.and_then(|g| g.get_switch(DATA_FAST_UNIT_DAMPING_SWITCH))
        && r.value
    {
        tracing::info!(
            source = ?r.source,
            "the data switches on the damping of fast units at high compression; not applied \
             (sensors run every tick at any compression)"
        );
    }
}

/// The breathing-air model (`opensh_sim::supplies::AirModel`): the data has no answer.
/// `[AIR] OxygenModel=true` selects the packs' oxygen model with its
/// duration factors `RenewableFactor` and `BottledFactor` (mod-pack documentation,
/// clean-room rewrite, `oae/hsie-patch-v16b1`, `oae/oae-1.5-readme`, `gwx/kc-manual`;
/// `notes/content/mods/oae-behaviour.md`, `notes/content/mods/gwx-behaviour.md`); otherwise stock's CO2 model.
pub fn air_model(settings: &ProfileSettings) -> AirModel {
    let oxygen = settings
        .get_bool("AIR", "OxygenModel")
        .inspect(|r| log_value("OxygenModel", r))
        .is_some_and(|r| r.value);
    if !oxygen {
        return AirModel::default();
    }
    let factor = |key: &str| {
        settings
            .get_f64("AIR", key)
            .filter(|r| r.value > 0.0)
            .inspect(|r| log_value(key, r))
            .map_or(1.0, |r| r.value)
    };
    AirModel::oxygen(factor("RenewableFactor"), factor("BottledFactor"))
}

/// The simulation's tuning for a data set (`opensh_sim::tuning`): each value from
/// the data where the data holds it, else the profile's key (`profiles/<id>.ini`, sections
/// `[TIME COMPRESSION]`, `[SENSORS]`, `[REPAIR]`, `[TORPEDOES]`, `[AIR]`), else the stock default;
/// each logged with its source. `limits` gives the attention caps the data names.
///
/// The data set's optional rules are pack options (`opensh_sim::fidelity::SwitchKind::
/// PackOption`): the tuning keeps the values of every option the data profile carries and
/// the state it ships each in (`Tuning::ship`); the options a data profile ships off (the
/// profile's `SnorkelRule`, `PeriscopeRule`, `DieselOverload`, `WaveDepthFailure` and the
/// older `HydrophoneDeafOnSnorkel` keys; the night-vision cut and the aircraft's homing
/// torpedoes in every set) take their neutral values. A game applies the player's choices
/// with [`install_tuning`].
pub fn load_tuning(vfs: &Vfs, settings: &ProfileSettings, limits: &CompressionLimits) -> Tuning {
    let mut t = Tuning::default();
    let mut off = BTreeSet::new();
    tuning_attention_crew(&mut t, vfs, settings, limits);
    let global = GlobalTuning::find(vfs);
    check_fast_unit_damping(global.as_ref());
    // The packs' patch settings file (data) comes before the profile's stand-ins.
    let patch = PatchSettings::find(vfs);
    tuning_sensors(&mut t, &mut off, settings, global.as_ref(), patch.as_ref());
    tuning_repair(&mut t, settings, patch.as_ref());
    tuning_torpedoes(&mut t, &mut off, settings, patch.as_ref());
    tuning_patch_limits(&mut t, &mut off, settings, patch.as_ref());
    // The patch's snorkel rule as the set ships it: GWX's file holds the winds but the rule
    // is off; the winds stay for the option.
    if let Some(r) = settings.get_bool("DIVING", "SnorkelRule") {
        log_value("SnorkelRule", &r);
        if !r.value {
            off.insert(Switch::PackSnorkelRule);
        }
    }
    if let Some(r) = settings.get_bool("SENSORS", "RadarResumesAfterWaves") {
        log_value("RadarResumesAfterWaves", &r);
        t.radar_resumes_after_waves = r.value;
    }
    if let Some(r) = settings.get_list("SENSORS", "PackTypeDepth") {
        t.pack_type_depth = parse_type_depths(&r.value);
        if t.pack_type_depth.is_none() && !r.value.is_empty() {
            tracing::warn!(
                "profile PackTypeDepth: needs II, VII, IX and XXI: {:?}",
                r.value
            );
        }
        log_value("PackTypeDepth", &r);
    }
    t.pack_eye = pack_eye(settings);
    if let Some(g) = global.as_ref() {
        t.sensor_factors = sensor_factors(g);
        if let Some(d) = t.sensor_factors.night_fog_distance.as_mut() {
            d.day = day_fog_distances(vfs);
        }
    }
    load_random_options(&mut t, settings);
    // How fast the weather follows a change: the environment data's rates, the fog no faster
    // than GWX's (stock's and OAE's would turn it within a second).
    let read = opensh_world::environment::ChangeSpeeds::load(vfs);
    let built_in = opensh_sim::tuning::ChangeRates::default();
    t.weather.rates = opensh_sim::tuning::ChangeRates {
        wind: read.wind.unwrap_or(built_in.wind),
        heading: read.heading.unwrap_or(built_in.heading),
        fog: read.fog.map_or(built_in.fog, |f| f.min(built_in.fog)),
        rain: read.rain.unwrap_or(built_in.rain),
    };
    if [read.wind, read.heading, read.fog, read.rain].contains(&None) {
        tracing::info!("weather change rates missing in the environment data: {read:?}");
    }
    t.air = air_model(settings);
    load_combat_rules(&mut t, global.as_ref(), settings);
    t.fixed_front_radar &= front_radar_mod_applied(vfs, settings);
    // Both packs ship the night-vision cut and the aircraft's homing torpedoes off (the
    // night-vision cut: OAE's own night fog does the night work; GWX's shipped state is
    // taken as off, A?).
    off.extend([Switch::PackNightVisionCut, Switch::PackAirHomingTorpedoes]);
    let t = Tuning::ship(t, &off);
    tracing::info!("simulation tuning: {t:?}");
    t
}

/// Hands the data set's `tuning` to a game when it starts or loads: the state's fidelity
/// takes the data profile's pack defaults (`Tuning::pack_defaults`) and the tuning the
/// pack options as that fidelity sets them (`Tuning::with_pack_options`). Once per start
/// or load, never per tick; a save carries only the overrides, so a load derives the same
/// defaults from the same data.
pub fn install_tuning(state: &mut SimState, tuning: &Tuning) {
    state.fidelity.pack_defaults = tuning.pack_defaults();
    let applied = tuning.with_pack_options(&state.fidelity);
    if applied != *tuning {
        tracing::info!(
            "pack options set apart from the data profile's: {}",
            state.fidelity.describe()
        );
    }
    state.set_tuning(applied);
}

/// The packs' wolfpack eye (`opensh_sim::sensors::pack_eye`): `[SENSORS] PackEyeNear`,
/// `PackEyeFar` (m) and `PackEyeCertain` (the certain level), all three or none (*reference*,
/// no data key; stock: none, an ordinary eye).
fn pack_eye(settings: &ProfileSettings) -> Option<opensh_sim::sensors::pack_eye::PackEye> {
    let value = |key: &str| {
        settings
            .get_f64("SENSORS", key)
            .inspect(|r| log_value(key, r))
            .map(|r| r.value)
    };
    let (near, far, certain) = (
        value("PackEyeNear"),
        value("PackEyeFar"),
        value("PackEyeCertain"),
    );
    let eye = opensh_sim::sensors::pack_eye::PackEye::new(near, far, certain);
    if eye.is_none() && (near.is_some() || far.is_some() || certain.is_some()) {
        tracing::warn!(
            "profile PackEyeNear/PackEyeFar/PackEyeCertain: needs all three, 0 <= near <= \
             far: {near:?} {far:?} {certain:?}; an ordinary eye"
        );
    }
    eye
}

/// The packs' hydrophone block (`opensh_sim::tuning::Tuning::hydrophone_block_depth`):
/// `[SENSORS] HydrophoneBlockDepth`, the depth by boat type as [`parse_type_depths`] reads it
/// (empty: none). The older on/off key `HydrophoneDeafOnSnorkel` (a user's profile file)
/// still loads: true turns the block on (with the new key's depths, else
/// `opensh_sim::sensors::acoustic::BLOCK_DEPTHS`), false ships it off (the depths kept for
/// the pack option `pack_hydrophone_block`); noted in the log.
fn hydrophone_block(t: &mut Tuning, off: &mut BTreeSet<Switch>, settings: &ProfileSettings) {
    if let Some(r) = settings.get_list("SENSORS", "HydrophoneBlockDepth") {
        t.hydrophone_block_depth = parse_type_depths(&r.value);
        if t.hydrophone_block_depth.is_none() && !r.value.is_empty() {
            tracing::warn!(
                "profile HydrophoneBlockDepth: needs II, VII, IX and XXI: {:?}",
                r.value
            );
        }
        log_value("HydrophoneBlockDepth", &r);
    }
    if let Some(r) = settings.get_bool("SENSORS", "HydrophoneDeafOnSnorkel") {
        log_value("HydrophoneDeafOnSnorkel", &r);
        tracing::info!(
            "profile HydrophoneDeafOnSnorkel is the older key of HydrophoneBlockDepth: the \
             hydrophone block {}",
            if r.value { "on" } else { "off" }
        );
        if r.value {
            t.hydrophone_block_depth = t
                .hydrophone_block_depth
                .or(Some(opensh_sim::sensors::acoustic::BLOCK_DEPTHS));
        } else {
            off.insert(Switch::PackHydrophoneBlock);
        }
    }
}

/// The packs' depth by boat type from `[SENSORS] PackTypeDepth` entries `<type>:<metres>`
/// (`II`, `VII`, `IX`, `XXI`, any case, any order; `opensh_sim::tuning::Tuning::
/// pack_type_depth`): `None` unless all four types are given with a depth above 0.
pub fn parse_type_depths(entries: &[String]) -> Option<[f64; 4]> {
    let mut out = [None; 4];
    for e in entries {
        let (ty, depth) = e.split_once(':')?;
        let row = match ty.trim().to_ascii_uppercase().as_str() {
            "II" => 0,
            "VII" => 1,
            "IX" => 2,
            "XXI" => 3,
            _ => return None,
        };
        let depth: f64 = depth.trim().parse().ok().filter(|d: &f64| *d > 0.0)?;
        out[row] = Some(depth);
    }
    Some([out[0]?, out[1]?, out[2]?, out[3]?])
}

/// A value the packs' patch settings file (data) holds, as a resolved value.
fn from_patch(v: f64) -> Resolved<f64> {
    Resolved {
        value: v,
        source: Source::Data(PATCH_SETTINGS_FILE.to_string()),
    }
}

/// The attention caps and the crew's rules.
fn tuning_attention_crew(
    t: &mut Tuning,
    vfs: &Vfs,
    settings: &ProfileSettings,
    limits: &CompressionLimits,
) {
    t.attention.enemy_detected = limits.enemy_detected;
    t.attention.damaged = limits.critical_damage;
    if let Some(r) =
        profile::time_compression_limit(vfs, settings, "RadioReport").filter(|r| r.value >= 1)
    {
        log_value("RadioReport", &r);
        t.attention.order_completed = r.value;
        t.attention.radio_report = r.value;
    }
    if let Some(r) = settings
        .get_i64(RULES, "FogChange")
        .filter(|r| r.value >= 1)
    {
        log_value("FogChange", &r);
        t.attention.fog_change = u32::try_from(r.value).ok();
        t.attention.fog_change_near_surface = settings
            .get_bool(RULES, "FogChangeNearSurface")
            .is_some_and(|r| r.value);
    }
}

/// The sensors' disturbance, deafness and periscope and night limits.
fn tuning_sensors(
    t: &mut Tuning,
    off: &mut BTreeSet<Switch>,
    settings: &ProfileSettings,
    global: Option<&GlobalTuning>,
    patch: Option<&PatchSettings>,
) {
    // Depth-charge disturbance: the data's tuning file (off by its switch = no
    // disturbance), else the profile (stock and GWX: 0, none).
    let data_time = global.and_then(|g| {
        let on = g
            .get_switch(DATA_DISTURBANCE_SWITCH)
            .is_none_or(|r| r.value);
        g.get_f64(DATA_DISTURBANCE_TIME).map(|r| Resolved {
            value: if on { r.value.max(0.0) } else { 0.0 },
            source: r.source,
        })
    });
    if let Some(r) = data_time.or_else(|| settings.get_f64("SENSORS", "DisturbanceTime")) {
        log_value("DisturbanceTime", &r);
        t.disturbance_time = r.value.max(0.0);
    }
    hydrophone_block(t, off, settings);
    if let Some(r) = patch
        .as_ref()
        .and_then(|h| h.periscope_lower_speed_kn)
        .map(from_patch)
        .or_else(|| settings.get_f64("SENSORS", "PeriscopeMaxSpeed"))
        .filter(|r| r.value > 0.0)
    {
        log_value("PeriscopeMaxSpeed", &r);
        t.periscope_max_speed = Some(r.value * KNOT);
    }
    if let Some(r) = patch
        .as_ref()
        .and_then(|h| h.periscope_blur_speed_kn)
        .map(from_patch)
        .or_else(|| settings.get_f64("SENSORS", "PeriscopeBlurSpeed"))
        .filter(|r| r.value > 0.0)
    {
        log_value("PeriscopeBlurSpeed", &r);
        t.periscope_blur_speed = Some(r.value * KNOT);
    }
    // GWX ships the patch's periscope rule off although its file holds the speeds; the speeds stay
    // for the option.
    if let Some(r) = settings.get_bool("SENSORS", "PeriscopeRule") {
        log_value("PeriscopeRule", &r);
        if !r.value {
            off.insert(Switch::PackPeriscopeSpeed);
        }
    }
    // The night-vision factor: kept whatever the pack option says; the simulation applies
    // it only with `pack_night_vision_cut` on, to the player's lookouts alone.
    if let Some(r) = patch
        .as_ref()
        .and_then(|h| h.night_visibility)
        .map(from_patch)
        .or_else(|| settings.get_f64("SENSORS", "NightVisibility"))
        .filter(|r| r.value > 0.0)
    {
        log_value("NightVisibility", &r);
        t.night_visibility = r.value;
    }
}

/// `[REPAIR]` keys a profile may still name that OpenSH no longer reads.
const RETIRED_REPAIR_KEYS: [&str; 2] = ["SilentSeepageDepth", "SilentSeepageRate"];

/// The repair factors and estimate step. The retired silent-seepage keys
/// (`[REPAIR] SilentSeepageDepth`, `SilentSeepageRate`) are only noted in the log: silent
/// running lets no water in.
fn tuning_repair(t: &mut Tuning, settings: &ProfileSettings, patch: Option<&PatchSettings>) {
    if let Some(r) = patch
        .as_ref()
        .and_then(|h| h.repair_factor)
        .map(from_patch)
        .or_else(|| settings.get_f64("REPAIR", "EquipmentFactor"))
        .filter(|r| r.value > 0.0)
    {
        log_value("EquipmentFactor", &r);
        t.equipment_repair_factor = r.value;
    }
    if let Some(r) = patch
        .as_ref()
        .and_then(|h| h.collision_hull_factor)
        .map(from_patch)
        .or_else(|| settings.get_f64("REPAIR", "BoatCollisionFactor"))
        .filter(|r| r.value > 0.0)
    {
        log_value("BoatCollisionFactor", &r);
        t.boat_collision_factor = r.value;
    }
    if let Some(r) = settings
        .get_f64("REPAIR", "RealisticFactor")
        .filter(|r| r.value > 0.0)
    {
        log_value("RealisticFactor", &r);
        t.realistic_repair_factor = r.value;
    }
    if let Some(r) = settings
        .get_f64("REPAIR", "EstimateStep")
        .filter(|r| r.value > 0.0)
    {
        log_value("EstimateStep", &r);
        t.repair_estimate_step = Some(r.value);
    }
    for key in RETIRED_REPAIR_KEYS {
        if let Some(r) = settings
            .get("REPAIR", key)
            .filter(|r| !r.value.trim().is_empty())
        {
            tracing::info!(
                "profile [REPAIR] {key} = {} ({}) is no longer read: silent running lets no \
                 water in",
                r.value,
                source(&r.source)
            );
        }
    }
}

/// The torpedoes' failure periods, wave-depth failure, transfer wait and storm reloading.
/// The failure at firing is carried wherever the data has failure periods or the profile
/// turns it on, and shipped on only where `[TORPEDOES] WaveDepthFailure` is true.
fn tuning_torpedoes(
    t: &mut Tuning,
    off: &mut BTreeSet<Switch>,
    settings: &ProfileSettings,
    patch: Option<&PatchSettings>,
) {
    if let Some(rows) = patch.and_then(PatchSettings::failure_periods) {
        let periods: Vec<FailurePeriod> = rows
            .iter()
            .map(|&(from, impact_dud, magnetic_failure)| FailurePeriod {
                from,
                impact_dud,
                magnetic_failure,
            })
            .collect();
        log_value("FailurePeriods", &from_patch(periods.len() as f64));
        t.torpedo.failure_periods = periods;
    } else if let Some(r) = settings.get_list("TORPEDOES", "FailurePeriods") {
        let periods = parse_failure_periods(&r.value);
        if periods.len() != r.value.len() {
            tracing::warn!(
                "profile FailurePeriods: unreadable entries ignored: {:?}",
                r.value
            );
        }
        log_value(
            "FailurePeriods",
            &Resolved {
                value: periods.len(),
                source: r.source,
            },
        );
        t.torpedo.failure_periods = periods;
    }
    let shipped_on = settings
        .get_bool("TORPEDOES", "WaveDepthFailure")
        .inspect(|r| log_value("WaveDepthFailure", r))
        .is_some_and(|r| r.value);
    t.torpedo.wave_depth_failure = shipped_on || !t.torpedo.failure_periods.is_empty();
    if !shipped_on {
        off.insert(Switch::PackTorpedoLaunchFailure);
    }
    if let Some(r) = settings.get_bool("TORPEDOES", "DiveWaitsForTransfer") {
        log_value("DiveWaitsForTransfer", &r);
        t.dive_waits_for_transfer = r.value;
    }
    // The storm hold of the tube work: each boat's own `StormConditions` wind (read with
    // her guns, `opensh_sim::guns::storm_limit`) and this depth; a boat without that wind
    // is never held (her storm limit's reader logs it).
    let depth = patch
        .as_ref()
        .and_then(|h| h.storm_reload_depth)
        .map(from_patch)
        .or_else(|| settings.get_f64("TORPEDOES", "StormReloadDepth"));
    if let Some(d) = depth {
        log_value("StormReloadDepth", &d);
        t.storm_reload = Some(StormReload { depth: d.value });
    }
}

/// The patch settings file's snorkel and diesel limits. Its `Val22` / `Val23` (fog and
/// storm intervals) are read but not used: no rule of the original reads them
/// (A?); the packs' weather rules are the profile's `[WEATHER]` ([`load_random_options`]).
fn tuning_patch_limits(
    t: &mut Tuning,
    off: &mut BTreeSet<Switch>,
    settings: &ProfileSettings,
    patch: Option<&PatchSettings>,
) {
    // Snorkel wind limits and diesel overload: the packs' patch settings file (data) only;
    // stock has none of them. The packs ship the overload off and no data file carries the
    // switch, so it is shipped on only where the profile's `[DAMAGE] DieselOverload` is on; the
    // values stay for the option.
    let overload_on = settings
        .get_bool("DAMAGE", "DieselOverload")
        .is_some_and(|r| {
            log_value("DieselOverload", &r);
            r.value
        });
    if let Some(h) = patch {
        if let (Some(slow), Some(max)) = (h.snorkel_slow_wind, h.snorkel_max_wind) {
            log_value("SnorkelSlowWind", &from_patch(slow));
            log_value("SnorkelMaxWind", &from_patch(max));
            t.snorkel_wind = Some(SnorkelWind { slow, max });
        }
        if !overload_on {
            off.insert(Switch::PackDieselOverload);
        }
        if let Some(d) = h.diesel_damage {
            log_value("DieselDamageBase", &from_patch(d.p0));
            t.diesel_overload = Some(DieselOverload {
                base: d.p0,
                factor: d.factors,
                exponent: d.exponents,
                floor: d.threshold,
            });
        }
    }
}

/// Key of the least water under the keel a crash dive leaves, in a data set's global
/// tuning file (OAE: 4 m; `notes/content/rules/misc.md`).
pub(super) const DATA_CRASH_DIVE_KEEL: &str = "Minimum depth under keel crash dive";
/// Its on/off switch in the same file.
pub(super) const DATA_CRASH_DIVE_SWITCH: &str = "Switch crash depth correction on or off";
/// The share of the crush depth spread at random once per mission, in the data's global
/// tuning file (OAE: 0.05).
pub(super) const DATA_CRUSH_RANDOM_SHARE: &str =
    "Percentage of the crush depth that is randomized at start of mission";
/// Its on/off switch in the same file.
pub(super) const DATA_CRUSH_RANDOM_SWITCH: &str = "Switch randomize crush depth on or off";

/// The packs' combat rules (`documentation/simulation/tuning.md`): deck-container
/// reloads (`[TORPEDOES] ExternalReloadSpeedCap` = the telegraph's largest share of flank
/// while the work or the securing runs, `ExternalReloadSecure` = shortest, longest
/// seconds), the crash dive's least water under the keel (the data's global
/// tuning file first, then `[DIVING] CrashDiveKeel`), the silent-running depth creep
/// (`[DIVING] SilentDepthCreep`, below `SilentCreepDepth` m keel), the packs' crash-dive
/// tank fix (`[DIVING] CrashDiveTankFix`), the random crush depth (the data's global tuning file), the push of near charges (`[DIVING] ChargePush`, m),
/// the aircraft's homing torpedoes (`[AIRCRAFT] HomingTorpedoFrom` = `YYYYMMDD`,
/// `HomingTorpedoSearch` s, `HomingTorpedoHullShare`; they act only with the pack option
/// `pack_air_homing_torpedoes`) and the fixed forward radar beside
/// a rotating one (`[SENSORS] FixedFrontRadar`). Stock: none of them.
pub(super) fn load_combat_rules(
    t: &mut Tuning,
    global: Option<&GlobalTuning>,
    settings: &ProfileSettings,
) {
    let cap = settings
        .get_f64("TORPEDOES", "ExternalReloadSpeedCap")
        .filter(|r| (0.0..=1.0).contains(&r.value));
    let secure = settings
        .get_list("TORPEDOES", "ExternalReloadSecure")
        .filter(|r| !r.value.is_empty());
    if cap.is_some() || secure.is_some() {
        let secs: Vec<f64> = secure
            .as_ref()
            .map(|r| {
                r.value
                    .iter()
                    .filter_map(|v| v.trim().parse().ok())
                    .collect()
            })
            .unwrap_or_default();
        let lo = secs.first().copied().unwrap_or(0.0).max(0.0);
        let hi = secs.get(1).copied().unwrap_or(lo).max(lo);
        if let Some(r) = &cap {
            log_value("ExternalReloadSpeedCap", r);
        }
        if let Some(r) = &secure {
            log_value("ExternalReloadSecure", r);
        }
        t.external_reload = Some(opensh_sim::tuning::ExternalReload {
            speed_cap: cap.map(|r| r.value),
            secure: (lo, hi),
        });
    }
    let data_keel = global.and_then(|g| {
        let on = g.get_switch(DATA_CRASH_DIVE_SWITCH).is_none_or(|r| r.value);
        g.get_f64(DATA_CRASH_DIVE_KEEL).filter(|_| on)
    });
    if let Some(r) = data_keel
        .or_else(|| settings.get_f64("DIVING", "CrashDiveKeel"))
        .filter(|r| r.value >= 0.0)
    {
        log_value("CrashDiveKeel", &r);
        t.crash_dive_keel = Some(r.value);
    }
    if let Some(r) = settings
        .get_f64("BATTERY", "ElectricFloorKw")
        .filter(|r| r.value >= 0.0)
    {
        log_value("ElectricFloorKw", &r);
        t.electric_floor_kw = r.value;
    }
    // The weapons officer's range for the TDC is rounded like the officers' reports.
    let rules = range_rules(settings);
    t.estimate_range = opensh_sim::tuning::RangeRounding {
        steps: rules.range_steps,
        beyond: rules.range_step_beyond,
    };
    if let Some(r) = settings.get_bool("DIVING", "SilentDepthCreep") {
        log_value("SilentDepthCreep", &r);
        t.silent_depth_creep = r.value;
    }
    if let Some(r) = settings
        .get_f64("DIVING", "SilentCreepDepth")
        .filter(|r| r.value >= 0.0)
    {
        log_value("SilentCreepDepth", &r);
        t.silent_creep_depth = r.value;
    }
    if let Some(r) = settings.get_bool("DIVING", "CrashDiveTankFix") {
        log_value("CrashDiveTankFix", &r);
        t.crash_tank_fix = r.value;
    }
    // OAE's random crush depth: the player boat's crush depth spread once per mission
    // (the data's global tuning file).
    if let Some(g) = global
        && g.get_switch(DATA_CRUSH_RANDOM_SWITCH)
            .is_some_and(|r| r.value)
        && let Some(r) = g.get_f64(DATA_CRUSH_RANDOM_SHARE).filter(|r| r.value > 0.0)
    {
        log_value("CrushDepthSpread", &r);
        t.crush_depth_spread = Some(r.value.min(1.0));
    }
    if let Some(r) = settings
        .get_f64("DIVING", "ChargePush")
        .filter(|r| r.value > 0.0)
    {
        log_value("ChargePush", &r);
        t.charge_push = r.value;
    }
    if let Some(from) = settings
        .get_i64("AIRCRAFT", "HomingTorpedoFrom")
        .filter(|r| r.value > 0)
    {
        log_value("HomingTorpedoFrom", &from);
        let num = |key: &str, default: f64| {
            settings
                .get_f64("AIRCRAFT", key)
                .inspect(|r| log_value(key, r))
                .map_or(default, |r| r.value)
        };
        t.air_homing = Some(opensh_sim::tuning::AirHoming {
            from: u32::try_from(from.value).unwrap_or(u32::MAX),
            search: num("HomingTorpedoSearch", 600.0).max(0.0),
            hull_share: num("HomingTorpedoHullShare", 0.75).clamp(0.0, 1.0),
        });
    }
    if let Some(r) = settings.get_bool("SENSORS", "FixedFrontRadar") {
        log_value("FixedFrontRadar", &r);
        t.fixed_front_radar = r.value;
    }
}

/// Whether the optional mod that carries the fixed forward radar (`[SENSORS]
/// FixedFrontRadarMod`, OAE's tower option) is laid over the data
/// (`opensh_app::mod_options::applied`); true when the profile names none.
fn front_radar_mod_applied(vfs: &Vfs, settings: &ProfileSettings) -> bool {
    let Some(r) = settings
        .get("SENSORS", "FixedFrontRadarMod")
        .filter(|r| !r.value.trim().is_empty())
    else {
        return true;
    };
    let on = opensh_app::mod_options::applied(settings, vfs, r.value.trim());
    tracing::debug!(
        "tuning FixedFrontRadarMod = {} (applied: {on})",
        r.value.trim()
    );
    on
}

/// The packs' weather rules (`opensh_sim::tuning::WeatherRule`) and GWX's wind cut of
/// computer-controlled ships' orders (`Tuning::wind_cuts_orders`): fixed in their patches
/// with no data key, so the profile's `[WEATHER]` keys; absent keys keep stock's.
fn load_weather_rule(t: &mut Tuning, settings: &ProfileSettings) {
    use opensh_sim::tuning::WindPastMax;
    let w = &mut t.weather;
    if let Some(r) = settings
        .get_f64("WEATHER", "FixedIntervalHours")
        .filter(|r| r.value > 0.0)
    {
        log_value("FixedIntervalHours", &r);
        w.fixed_interval_h = Some(r.value);
    }
    if let Some(r) = settings.get_bool("WEATHER", "RandomFirstChange") {
        log_value("RandomFirstChange", &r);
        w.random_first = r.value;
    }
    if let Some(r) = settings.get_bool("WEATHER", "ChangeAtStart") {
        log_value("ChangeAtStart", &r);
        w.change_at_start = r.value;
    }
    if let Some(r) = settings.get("WEATHER", "WindPastMax") {
        log_value("WindPastMax", &r);
        w.past_max = match r.value.trim().to_ascii_lowercase().as_str() {
            "redraw" => WindPastMax::Redraw,
            "fold" => WindPastMax::Fold,
            _ => WindPastMax::Clamp,
        };
    }
    if let Some(r) = settings.get_bool("WEATHER", "StormEnd") {
        log_value("StormEnd", &r);
        w.storm_end = r.value;
    }
    if let Some(r) = settings
        .get_f64("WEATHER", "LeastWind")
        .filter(|r| r.value >= 0.0)
    {
        log_value("LeastWind", &r);
        w.least_wind = Some(r.value.min(opensh_sim::weather::MAX_WIND));
    }
    if let Some(r) = settings.get_bool("WEATHER", "WindCutsOrders") {
        log_value("WindCutsOrders", &r);
        t.wind_cuts_orders = r.value;
    }
}

/// The pack launcher's random options (OAE, mod-pack documentation; the forms are *our
/// choice*): a patrol's random starting weather (`[WEATHER] RandomStart`), the weather's
/// rules (`[WEATHER] PolarWindFloor`, `FixedIntervalHours`, `RandomFirstChange`,
/// `ChangeAtStart`, `WindPastMax`, `StormEnd`, `LeastWind`: the packs' patch;
/// `documentation/game/data-profile.md`), the enemy's sonar and hydrophone ranges × 1 ± `[SENSORS]
/// RandomSonar` and the thermal layer's depth × 1 ± `RandomThermocline` per patrol. Stock and GWX:
/// none.
pub(super) fn load_random_options(t: &mut Tuning, settings: &ProfileSettings) {
    if let Some(r) = settings.get_bool("WEATHER", "RandomStart") {
        log_value("RandomStart", &r);
        t.random_start_weather = r.value;
    }
    if let Some(r) = settings.get_f64("WEATHER", "PolarWindFloor") {
        log_value("PolarWindFloor", &r);
        t.polar_wind_floor = r.value.clamp(0.0, opensh_sim::weather::MAX_WIND);
    }
    load_weather_rule(t, settings);
    if let Some(r) = settings.get_f64("SENSORS", "RandomSonar") {
        log_value("RandomSonar", &r);
        t.sensor_factors.random_sonar = r.value.clamp(0.0, 0.9);
    }
    if let Some(r) = settings.get_f64("SENSORS", "RandomThermocline") {
        log_value("RandomThermocline", &r);
        t.sensor_factors.random_thermocline = r.value.clamp(0.0, 0.9);
    }
}

#[cfg(test)]
mod type_depth_tests {
    use super::parse_type_depths;

    #[test]
    fn type_depths_need_every_type() {
        let e = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_type_depths(&e(&["II:12", "VII:13", "IX:13.6", "XXI:16"])),
            Some([12.0, 13.0, 13.6, 16.0])
        );
        assert_eq!(
            parse_type_depths(&e(&["xxi: 16", "ix:13.6", "ii:12", "vii:13"])),
            Some([12.0, 13.0, 13.6, 16.0])
        );
        assert_eq!(parse_type_depths(&e(&["II:12", "VII:13", "IX:13.6"])), None);
        assert_eq!(
            parse_type_depths(&e(&["II:12", "VII:x", "IX:13.6", "XXI:16"])),
            None
        );
        assert_eq!(
            parse_type_depths(&e(&["II:12", "VII:13", "IX:13.6", "XXIII:16"])),
            None
        );
    }
}
