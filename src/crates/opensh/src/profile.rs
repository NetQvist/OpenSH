//! The data set the game runs and the values it takes from it (ADR 0019): the profile
//! (`--profile`, `OPENSH_PROFILE`, else detected), the time-compression limits
//! (`data/Cfg/Main.cfg [TIME COMPRESSION]` in the mod packs, the profile's stand-ins for
//! stock), the optics' zoom levels and field angles (`data/Library/Cameras.dat`) and the
//! simulation's tuning ([`load_tuning`]: the data first, then the profile's keys).
//! Lower parts of the game take the plain values ([`CompressionLimits`],
//! [`crate::periscope::OpticSet`], [`Tuning`]); nothing asks which set is running.

use std::path::Path;

use opensh_app::hsie::{HSIE_INI, Hsie};
use opensh_app::profile::{self, GlobalTuning, Profile, ProfileSettings, Resolved, Source};
use opensh_formats::controllers::{self, ControllerBody, Value};
use opensh_formats::scene::Scene;
use opensh_sim::sensors::factors::{
    DepthEffect, Moonlight, SensorFactors, ThermalLayers, ThermalRegion,
};
use opensh_sim::supplies::AirModel;
use opensh_sim::tuning::{
    BadWeatherLimit, DieselOverload, FailurePeriod, SilentSeepage, SnorkelWind, StormReload, Tuning,
};
use opensh_sim::weapons::KNOT;
use opensh_sim::{AttentionReason, SimEvent, SimEventKind, SimState, UnitKind};
use opensh_vfs::Vfs;

use crate::periscope::{Optic, OpticSet};

/// The profile of a data set and its settings.
#[derive(Debug, Clone)]
pub struct GameProfile {
    /// Which set (detected or forced).
    pub profile: Profile,
    /// OpenSH's settings for it (built in, then the user's override file).
    pub settings: ProfileSettings,
}

impl GameProfile {
    /// The profile `forced` names (a `--profile` value), else `OPENSH_PROFILE`, else the one
    /// detected from `vfs`; its settings with the user's overrides next to `settings_file`.
    pub fn choose(vfs: &Vfs, forced: Option<&str>, settings_file: Option<&Path>) -> GameProfile {
        let env = std::env::var(profile::PROFILE_VAR).ok();
        let profile = profile::choose(vfs, forced.or(env.as_deref()));
        let user = settings_file.map(profile::user_dir);
        let settings = ProfileSettings::load(profile.id, user.as_deref());
        GameProfile { profile, settings }
    }
}

/// The largest time compressions by situation (`Main.cfg [TIME COMPRESSION]` keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompressionLimits {
    /// `EnemyDetected`: a contact on an enemy ship or submarine.
    pub enemy_detected: u32,
    /// `AirEnemyDetected`: a contact on an enemy aircraft.
    pub air_enemy_detected: u32,
    /// `CriticalDamage`: the boat damaged (any hull damage, *guess*).
    pub critical_damage: u32,
    /// `3DRender`: while a 3D view shows (Likely: the original allows more only on the
    /// navigation map; `notes/manual/player-interface.md`).
    pub render_3d: u32,
    /// `Maximum`: the highest compression at all.
    pub maximum: u32,
}

impl Default for CompressionLimits {
    /// The simulation's own values and the original's range (×32 off the map, ×1024).
    fn default() -> Self {
        CompressionLimits {
            enemy_detected: opensh_sim::attention::ENEMY_DETECTED,
            air_enemy_detected: opensh_sim::attention::UNDER_ATTACK,
            critical_damage: opensh_sim::attention::DAMAGED,
            render_3d: 32,
            maximum: 1024,
        }
    }
}

impl CompressionLimits {
    /// The limits of a data set: the data first, then the profile's stand-ins, else the
    /// defaults ([`profile::time_compression_limit`]); each logged with its source.
    pub fn load(vfs: &Vfs, settings: &ProfileSettings) -> CompressionLimits {
        let d = CompressionLimits::default();
        let get =
            |key: &str, default: u32| match profile::time_compression_limit(vfs, settings, key) {
                Some(r) if r.value >= 1 => {
                    tracing::debug!(
                        "time compression {key} = {} ({})",
                        r.value,
                        source(&r.source)
                    );
                    r.value
                }
                _ => default,
            };
        let limits = CompressionLimits {
            enemy_detected: get("EnemyDetected", d.enemy_detected),
            air_enemy_detected: get("AirEnemyDetected", d.air_enemy_detected),
            critical_damage: get("CriticalDamage", d.critical_damage),
            render_3d: get("3DRender", d.render_3d),
            maximum: get("Maximum", d.maximum),
        };
        tracing::info!("time compression limits: {limits:?}");
        limits
    }

    /// The largest compression `events` allow (`None`: no attention event): the
    /// simulation's value for each attention event, with the data's limit where it names
    /// the situation (an enemy contact, an aircraft contact, damage).
    pub fn limit(&self, events: &[SimEvent], state: &SimState) -> Option<u32> {
        events
            .iter()
            .filter_map(|e| match e.kind {
                SimEventKind::Attention {
                    reason,
                    max_compression,
                } => Some(self.attention(&reason, max_compression, |id| {
                    state
                        .units
                        .get(id.index())
                        .is_some_and(|u| u.kind == UnitKind::Aircraft)
                })),
                _ => None,
            })
            .min()
    }

    /// The cap of one attention event (`sim`: the simulation's own).
    pub fn attention(
        &self,
        reason: &AttentionReason,
        sim: u32,
        is_aircraft: impl Fn(opensh_sim::UnitId) -> bool,
    ) -> u32 {
        match reason {
            AttentionReason::EnemyContact { target } if is_aircraft(*target) => {
                self.air_enemy_detected
            }
            AttentionReason::EnemyContact { .. } => self.enemy_detected,
            AttentionReason::Damaged | AttentionReason::Collision { .. } => self.critical_damage,
            _ => sim,
        }
        .max(1)
    }
}

/// Key of the depth-charge disturbance time in a data set's global tuning file
/// (`opensh_app::profile::GlobalTuning`; the OAE data, `notes/content/rules/misc.md`).
const DATA_DISTURBANCE_TIME: &str =
    "Duration water disturbance of hydrophone and sonar after DC (sec)";
/// Its on/off switch in the same file.
const DATA_DISTURBANCE_SWITCH: &str = "Switch impact DC Explosions on sensors on or off";

/// The breathing-air model (`opensh_sim::supplies::AirModel`): the data has no answer
/// (ADR 0019 step 3). `[AIR] OxygenModel=true` selects the packs' oxygen model with its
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

/// The simulation's tuning for a data set (`opensh_sim::tuning`, ADR 0019): each value from
/// the data where the data holds it, else the profile's key (`profiles/<id>.ini`, sections
/// `[TIME COMPRESSION]`, `[SENSORS]`, `[REPAIR]`, `[TORPEDOES]`, `[AIR]`), else the stock default;
/// each logged with its source. `limits` gives the attention caps the data names.
pub fn load_tuning(vfs: &Vfs, settings: &ProfileSettings, limits: &CompressionLimits) -> Tuning {
    let mut t = Tuning::default();
    t.attention.enemy_detected = limits.enemy_detected;
    t.attention.damaged = limits.critical_damage;
    if let Some(r) =
        profile::time_compression_limit(vfs, settings, "RadioReport").filter(|r| r.value >= 1)
    {
        log_value("RadioReport", &r);
        t.attention.order_completed = r.value;
        t.attention.radio_report = r.value;
    }
    let global = GlobalTuning::find(vfs);
    // The pack's `hsie.ini` (data) comes before the profile's stand-ins.
    let hsie = Hsie::find(vfs);
    let from_hsie = |v: f64| Resolved {
        value: v,
        source: Source::Data(HSIE_INI.to_string()),
    };
    // Depth-charge disturbance: the data's tuning file (off by its switch = no
    // disturbance), else the profile.
    let data_time = global.as_ref().and_then(|g| {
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
    if let Some(r) = settings.get_bool("SENSORS", "HydrophoneDeafOnSnorkel") {
        log_value("HydrophoneDeafOnSnorkel", &r);
        t.hydrophone_deaf_on_snorkel = r.value;
    }
    if let Some(r) = hsie
        .as_ref()
        .and_then(|h| h.periscope_lower_speed_kn)
        .map(from_hsie)
        .or_else(|| settings.get_f64("SENSORS", "PeriscopeMaxSpeed"))
        .filter(|r| r.value > 0.0)
    {
        log_value("PeriscopeMaxSpeed", &r);
        t.periscope_max_speed = Some(r.value * KNOT);
    }
    if let Some(r) = hsie
        .as_ref()
        .and_then(|h| h.periscope_blur_speed_kn)
        .map(from_hsie)
        .or_else(|| settings.get_f64("SENSORS", "PeriscopeBlurSpeed"))
        .filter(|r| r.value > 0.0)
    {
        log_value("PeriscopeBlurSpeed", &r);
        t.periscope_blur_speed = Some(r.value * KNOT);
    }
    if let Some(r) = hsie
        .as_ref()
        .and_then(|h| h.night_visibility)
        .map(from_hsie)
        .or_else(|| settings.get_f64("SENSORS", "NightVisibility"))
        .filter(|r| r.value > 0.0)
    {
        log_value("NightVisibility", &r);
        t.night_visibility = r.value;
    }
    if let Some(r) = hsie
        .as_ref()
        .and_then(|h| h.repair_factor)
        .map(from_hsie)
        .or_else(|| settings.get_f64("REPAIR", "EquipmentFactor"))
        .filter(|r| r.value > 0.0)
    {
        log_value("EquipmentFactor", &r);
        t.equipment_repair_factor = r.value;
    }
    if let Some(r) = hsie
        .as_ref()
        .and_then(|h| h.collision_hull_factor)
        .map(from_hsie)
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
    let seep_depth = settings.get_f64("REPAIR", "SilentSeepageDepth");
    let seep_rate = settings.get_f64("REPAIR", "SilentSeepageRate");
    if let (Some(d), Some(r)) = (seep_depth, seep_rate)
        && d.value > 0.0
        && r.value > 0.0
    {
        log_value("SilentSeepageDepth", &d);
        log_value("SilentSeepageRate", &r);
        t.silent_seepage = Some(SilentSeepage {
            depth: d.value,
            rate: r.value,
        });
    }
    if let Some(rows) = hsie.as_ref().and_then(Hsie::failure_periods) {
        let periods: Vec<FailurePeriod> = rows
            .iter()
            .map(|&(from, impact_dud, magnetic_failure)| FailurePeriod {
                from,
                impact_dud,
                magnetic_failure,
            })
            .collect();
        log_value("FailurePeriods", &from_hsie(periods.len() as f64));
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
    if let Some(r) = settings.get_bool("TORPEDOES", "WaveDepthFailure") {
        log_value("WaveDepthFailure", &r);
        t.torpedo.wave_depth_failure = r.value;
    }
    if let Some(r) = settings.get_bool("TORPEDOES", "DiveWaitsForTransfer") {
        log_value("DiveWaitsForTransfer", &r);
        t.dive_waits_for_transfer = r.value;
    }
    let wind = settings.get_f64("TORPEDOES", "StormReloadWind");
    let depth = hsie
        .as_ref()
        .and_then(|h| h.storm_reload_depth)
        .map(from_hsie)
        .or_else(|| settings.get_f64("TORPEDOES", "StormReloadDepth"));
    if let (Some(w), Some(d)) = (wind, depth) {
        log_value("StormReloadWind", &w);
        t.storm_reload = Some(StormReload {
            wind: w.value,
            depth: d.value,
        });
    }
    // Snorkel wind limits, diesel overload and bad-weather lengths: the pack's `hsie.ini`
    // (data) only; stock has none of them.
    if let Some(h) = hsie.as_ref() {
        if let (Some(slow), Some(max)) = (h.snorkel_slow_wind, h.snorkel_max_wind) {
            log_value("SnorkelSlowWind", &from_hsie(slow));
            log_value("SnorkelMaxWind", &from_hsie(max));
            t.snorkel_wind = Some(SnorkelWind { slow, max });
        }
        if let Some(d) = h.diesel_damage {
            log_value("DieselDamageBase", &from_hsie(d.p0));
            t.diesel_overload = Some(DieselOverload {
                base: d.p0,
                factor: d.factors,
                exponent: d.exponents,
                floor: d.threshold,
            });
        }
        if let (Some(fog), Some(storm)) = (h.max_fog_intervals, h.max_storm_intervals) {
            log_value("MaxFogIntervals", &from_hsie(fog));
            log_value("MaxStormIntervals", &from_hsie(storm));
            t.bad_weather = Some(BadWeatherLimit {
                fog_intervals: fog.max(0.0).round() as u32,
                storm_intervals: storm.max(0.0).round() as u32,
            });
        }
    }
    if let Some(r) = settings.get_bool("SENSORS", "RadarResumesAfterWaves") {
        log_value("RadarResumesAfterWaves", &r);
        t.radar_resumes_after_waves = r.value;
    }
    if let Some(g) = global.as_ref() {
        t.sensor_factors = sensor_factors(g);
    }
    t.air = air_model(settings);
    tracing::info!("simulation tuning: {t:?}");
    t
}

/// The data set's sensor factors from its global tuning file (OAE's; `notes/content/rules/misc.md`,
/// "OAE-only global tuning file"; `opensh_sim::sensors::factors`): each group only when
/// its switch is on and its keys are there.
pub fn sensor_factors(g: &GlobalTuning) -> SensorFactors {
    let num = |k: &str| g.get_f64(k).map(|r| r.value);
    let on = |k: &str| g.get_switch(k).is_some_and(|r| r.value);
    let mut f = SensorFactors::default();
    if on("Switch year of the war impacts sensors on or off") {
        f.year_effect = (1939..=1945)
            .filter_map(|y| num(&format!("Effect year on sensors {y}")).map(|v| (y, v)))
            .collect();
    }
    if on("Switch impact U-boot near surface on sensors on or off") {
        f.near_surface = depth_effect(
            num("Effect of disturbance of Hydrophone when the u-boat is near the surface"),
            num("Effect of disturbance of Sonar when the u-boat is near the surface"),
            num("Maximum depth impact sensors when uboat is near the surface"),
        );
    }
    if on("Switch impact Shallow water on sensors on or off") {
        f.shallow_water = depth_effect(
            num("Effect of disturbance of Hydrophone in shallow water"),
            num("Effect of disturbance of Sonar in shallow water"),
            num("Maximum depth impact of sensors in shallow water"),
        );
    }
    if on("Switch Thermal layers or off") {
        let region = |name: &str| -> Option<ThermalRegion> {
            Some(ThermalRegion {
                hydrophone: num(&format!(
                    "Max impact on Hydrophone from thermal layers in {name} region"
                ))?,
                sonar: num(&format!(
                    "Max impact on Sonar from thermal layers in {name} region"
                ))?,
                amplitude: num(&format!(
                    "Amplitude (m) of thermal layer in the {name} region"
                ))?,
                offset: num(&format!(
                    "Offset depth (m) of thermal layer in the {name} region"
                ))?,
                k: num(&format!(
                    "{name} sharpness factor sound deflection thermal (k-factor)"
                ))?,
            })
        };
        if let (Some(polar), Some(season), Some(tropical), Some(p), Some(s)) = (
            region("Polar"),
            region("Season"),
            region("Tropical"),
            num("Start lattitude of the Polar region in meter"),
            num("Start lattitude of the Season region in meter"),
        ) {
            f.thermal = Some(ThermalLayers {
                polar_start_m: p,
                season_start_m: s,
                transition: num("Gradient * start lattitude is size of the transition zone")
                    .unwrap_or(0.0),
                move_days: num(
                    "Avarage number of days between a random movement of the thermal layer (spread)",
                )
                .unwrap_or(1.0),
                wind_depth: num("Max depth impact wind on thermal layers").unwrap_or(0.0),
                polar,
                season,
                tropical,
            });
        }
    }
    if on("Switch crew visuals correction on or off")
        && let Some(impact) = num("Impact full moon on light factor")
    {
        f.moonlight = Some(Moonlight {
            full_moon_impact: impact,
            cloudy_share: num("Moon light intensity cloudy as % from clear wheather")
                .unwrap_or(0.0),
            fade_elevation_deg: num("Start fading Moonlight degree above horizon").unwrap_or(0.0),
        });
    }
    tracing::info!(?f, "sensor factors from the data's global tuning file");
    f
}

fn depth_effect(h: Option<f64>, s: Option<f64>, max: Option<f64>) -> Option<DepthEffect> {
    Some(DepthEffect {
        hydrophone: h?,
        sonar: s?,
        max_depth: max?,
    })
}

/// `from:impact:magnetic` entries (`from` = `YYYYMMDD`, rates 0..1), sorted by date;
/// unreadable entries are dropped.
pub fn parse_failure_periods(entries: &[String]) -> Vec<FailurePeriod> {
    let mut periods: Vec<FailurePeriod> = entries
        .iter()
        .filter_map(|e| {
            let mut parts = e.split(':').map(str::trim);
            let from = parts.next()?.parse::<u32>().ok()?;
            let impact = parts.next()?.parse::<f64>().ok()?;
            let magnetic = parts.next()?.parse::<f64>().ok()?;
            let rate = |x: f64| (0.0..=1.0).contains(&x).then_some(x);
            parts.next().is_none().then_some(())?;
            Some(FailurePeriod {
                from,
                impact_dud: rate(impact)?,
                magnetic_failure: rate(magnetic)?,
            })
        })
        .collect();
    periods.sort_by_key(|p| p.from);
    periods
}

fn log_value<T: std::fmt::Debug>(key: &str, r: &Resolved<T>) {
    tracing::debug!("tuning {key} = {:?} ({})", r.value, source(&r.source));
}

fn source(s: &Source) -> String {
    match s {
        Source::Data(p) => format!("data {p}"),
        other => format!("{other:?}"),
    }
}

/// Optic camera nodes of the camera library.
const OPTIC_NODES: [&str; 4] = [
    "_Dummy_Cam_Periscope",
    "_Dummy_Cam_Obs_Periscope",
    "_Dummy_Cam_UZO",
    "_Dummy_Cam_Binocular",
];

/// The optics of a data set: zoom levels (`Optical.ZoomLevels`) and field angle
/// (`CameraParams.AngularAngle`) of the optic camera nodes of `data/Library/Cameras.dat`
/// (`notes/formats/controllers/dat-cameras.md`, `Optical`), each over the stock values it replaces;
/// the stock values where the data has none.
pub fn read_optics(vfs: &Vfs) -> OpticSet {
    let mut set = OpticSet::default();
    let Ok(bytes) = vfs.read(opensh_assets::interior::CAMERA_LIBRARY) else {
        tracing::warn!("no camera library: optics keep the stock values");
        return set;
    };
    let scene = match Scene::parse(&bytes) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("camera library: {e}; optics keep the stock values");
            return set;
        }
    };
    let slots: [&mut Optic; 4] = [
        &mut set.attack,
        &mut set.observation,
        &mut set.uzo,
        &mut set.binoculars,
    ];
    for (name, optic) in OPTIC_NODES.iter().zip(slots) {
        let (zoom, angle) = optic_values(&scene, name);
        if let Some(z) = zoom.filter(|z| !z.is_empty()) {
            optic.zoom_levels = Box::leak(z.into_boxed_slice());
        }
        if let Some(a) = angle {
            optic.field_deg = f64::from(a);
        }
        tracing::debug!(
            "optic {}: zoom {:?}, field {} deg",
            optic.name,
            optic.zoom_levels,
            optic.field_deg
        );
    }
    set
}

/// `Optical.ZoomLevels` and `CameraParams.AngularAngle` along the node `name` and its
/// single-child chain.
fn optic_values(scene: &Scene, name: &str) -> (Option<Vec<f32>>, Option<f32>) {
    let (mut zoom, mut angle) = (None, None);
    let Some(mut node) = scene.node_by_name(name) else {
        return (None, None);
    };
    for _ in 0..8 {
        for c in scene.controllers_of(node.id) {
            let Ok(ControllerBody::Tree(t)) = controllers::decode(c) else {
                continue;
            };
            match c.class.as_str() {
                "Optical" if zoom.is_none() => {
                    zoom = t.get("ZoomLevels").and_then(|v| match v {
                        Value::Floats(f) => Some(f.clone()),
                        Value::Array(a) => a.iter().map(Value::as_f32).collect(),
                        _ => None,
                    });
                    zoom = zoom.map(|z| z.into_iter().filter(|x| *x > 0.0).collect());
                }
                "CameraParams" if angle.is_none() => {
                    angle = t
                        .get("AngularAngle")
                        .and_then(Value::as_f32)
                        .filter(|a| *a > 1.0 && *a < 180.0);
                }
                _ => {}
            }
        }
        let mut children = scene.children(node.id);
        match (children.next(), children.next()) {
            (Some(child), None) => node = child,
            _ => break,
        }
    }
    (zoom, angle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::UnitId;

    /// The built-in profiles' tuning without data: stock stays at the simulation's
    /// defaults, OAE and GWX take their keys.
    #[test]
    fn tuning_from_the_built_in_profiles() {
        use opensh_app::profile::ProfileId;
        let dir = std::env::temp_dir().join(format!("opensh-tuning-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let vfs = Vfs::new([&dir]).unwrap();
        let limits = CompressionLimits::default();
        let stock = load_tuning(&vfs, &ProfileSettings::built_in(ProfileId::Stock), &limits);
        assert_eq!(stock, Tuning::default());
        let oae = load_tuning(&vfs, &ProfileSettings::built_in(ProfileId::Oae), &limits);
        // The repair factor, failure periods and storm reload depth come from the pack's
        // `hsie.ini` (data; `real_profile_tuning`), not from the built-in profile.
        assert!(oae.hydrophone_deaf_on_snorkel && oae.torpedo.wave_depth_failure);
        assert!(oae.dive_waits_for_transfer && !stock.dive_waits_for_transfer);
        assert_eq!(oae.silent_seepage.unwrap().depth, 100.0);
        assert!((oae.periscope_max_speed.unwrap() - 7.5 * KNOT).abs() < 1e-12);
        assert!((oae.periscope_blur_speed.unwrap() - 5.0 * KNOT).abs() < 1e-12);
        assert_eq!(oae.night_visibility, 0.5);
        assert_eq!(oae.boat_collision_factor, 16.0);
        assert_eq!(oae.repair_estimate_step, Some(3600.0));
        assert_eq!(oae.air, AirModel::oxygen(3.5, 1.0));
        let gwx = load_tuning(&vfs, &ProfileSettings::built_in(ProfileId::Gwx), &limits);
        assert!(!gwx.torpedo.wave_depth_failure);
        assert!(gwx.dive_waits_for_transfer);
        assert!(gwx.silent_seepage.is_none());
        assert!((gwx.periscope_max_speed.unwrap() - 7.0 * KNOT).abs() < 1e-12);
        assert!((gwx.periscope_blur_speed.unwrap() - 4.5 * KNOT).abs() < 1e-12);
        assert_eq!(gwx.night_visibility, 0.5);
        assert_eq!(gwx.boat_collision_factor, 8.0);
        assert_eq!(gwx.repair_estimate_step, Some(3600.0));
        assert_eq!(gwx.air, AirModel::oxygen(2.0, 2.5));
        let unknown = load_tuning(
            &vfs,
            &ProfileSettings::built_in(ProfileId::Unknown),
            &limits,
        );
        assert_eq!(unknown, Tuning::default());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failure_periods_parse() {
        let e = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let p = parse_failure_periods(&e(&["19420701:0.03:0.02", "0:0.25:0.15", "x:1:1", "1:2:0"]));
        assert_eq!(p.len(), 2);
        assert_eq!((p[0].from, p[0].impact_dud), (0, 0.25));
        assert_eq!(p[1].magnetic_failure, 0.02);
    }

    #[test]
    fn attention_takes_the_data_limits() {
        let l = CompressionLimits {
            enemy_detected: 16,
            air_enemy_detected: 2,
            critical_damage: 4,
            render_3d: 32,
            maximum: 1024,
        };
        let ship = AttentionReason::EnemyContact { target: UnitId(1) };
        assert_eq!(l.attention(&ship, 8, |_| false), 16);
        assert_eq!(l.attention(&ship, 8, |_| true), 2);
        assert_eq!(l.attention(&AttentionReason::Damaged, 1, |_| false), 4);
        let depth = AttentionReason::DepthReached { depth: 30.0 };
        assert_eq!(l.attention(&depth, 8, |_| false), 8);
        assert_eq!(CompressionLimits::default().render_3d, 32);
    }
}
