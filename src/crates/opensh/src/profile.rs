//! The data set the game runs and the values it takes from it (ADR 0019): the profile
//! (`--profile`, `OPENSH_PROFILE`, else detected), the time-compression limits
//! (`data/Cfg/Main.cfg [TIME COMPRESSION]` in the mod packs, the profile's stand-ins for
//! stock), the optics' zoom levels and field angles (`data/Library/Cameras.dat`) and the
//! simulation's tuning ([`load_tuning`]: the data first, then the profile's keys).
//! Lower parts of the game take the plain values ([`CompressionLimits`],
//! [`crate::periscope::OpticSet`], [`Tuning`]); nothing asks which set is running.

use std::path::Path;

use anyhow::Result;
use opensh_app::mod_options::Catalogue;
use opensh_app::patch_settings::{PATCH_SETTINGS_FILE, PatchSettings};
use opensh_app::profile::{
    self, GlobalTuning, Profile, ProfileId, ProfileSettings, Resolved, Source,
};
use opensh_formats::controllers::{self, ControllerBody, Value};
use opensh_formats::scene::Scene;
use opensh_sim::sensors::factors::{
    DepthEffect, Moonlight, SensorFactors, ThermalLayers, ThermalRegion,
};
use opensh_sim::supplies::AirModel;
use opensh_sim::tuning::{
    BadWeatherLimit, DieselOverload, FailurePeriod, FatigueImmunity, SilentSeepage, SnorkelWind,
    StormReload, Tuning,
};
use opensh_sim::weapons::KNOT;
use opensh_sim::{AttentionReason, SimEvent, SimEventKind, SimState, UnitKind};
use opensh_ui::screens::mod_options::{ModOptionRow, ModOptionsData};
use opensh_vfs::Vfs;

use crate::periscope::{Optic, OpticSet};

/// The profile of a data set and its settings.
#[derive(Debug, Clone)]
pub struct GameProfile {
    /// Which set (detected or forced).
    pub profile: Profile,
    /// OpenSH's settings for it (built in, then the user's override file).
    pub settings: ProfileSettings,
    /// The data set's optional mods (`opensh_app::mod_options`; filled by
    /// [`GameProfile::apply_mod_options`]).
    pub mod_options: Catalogue,
    /// The optional mods laid over the data in this run, bottom first.
    pub mod_applied: Vec<String>,
}

impl GameProfile {
    /// The profile `forced` names (a `--profile` value), else `OPENSH_PROFILE`, else the one
    /// detected from `vfs`; its settings with the user's overrides next to `settings_file`.
    pub fn choose(vfs: &Vfs, forced: Option<&str>, settings_file: Option<&Path>) -> GameProfile {
        let env = std::env::var(profile::PROFILE_VAR).ok();
        let profile = profile::choose(vfs, forced.or(env.as_deref()));
        let user = settings_file.map(profile::user_dir);
        let settings = ProfileSettings::load(profile.id, user.as_deref());
        GameProfile {
            profile,
            settings,
            mod_options: Catalogue::default(),
            mod_applied: Vec::new(),
        }
    }

    /// Finds the data set's optional mods and lays those the settings file chooses for this
    /// profile (`[ModOptions]`) over `vfs` as mod layers (`documentation/game/front-end.md`,
    /// "Mod options").
    pub fn apply_mod_options(&mut self, vfs: &mut Vfs, settings_file: Option<&Path>) -> Result<()> {
        let selection = crate::config::mod_selection(settings_file);
        let roots = vfs.roots().to_vec();
        let folder = selection.folder.as_deref().map(Path::new);
        self.mod_options = Catalogue::load(&self.settings, &roots, folder);
        let chosen = selection
            .chosen
            .get(self.profile.id.as_str())
            .cloned()
            .unwrap_or_default();
        self.mod_applied = self.mod_options.apply(vfs, &chosen)?;
        if !self.mod_options.options.is_empty() {
            tracing::info!(
                "mod options: {} listed, {} installed, applied: {:?}",
                self.mod_options.options.len(),
                self.mod_options
                    .options
                    .iter()
                    .filter(|o| o.folder.is_some())
                    .count(),
                self.mod_applied
            );
        }
        Ok(())
    }

    /// The mod options page's data.
    pub fn mod_options_page(&self) -> ModOptionsData {
        ModOptionsData {
            profile: self.profile.id.as_str().to_string(),
            options: self
                .mod_options
                .options
                .iter()
                .map(|o| ModOptionRow {
                    name: o.name.clone(),
                    description: o.description.clone(),
                    group: o.group.clone(),
                    installed: o.folder.is_some(),
                })
                .collect(),
            applied: self.mod_applied.clone(),
        }
    }
}

/// The largest time compressions by situation (`Main.cfg [TIME COMPRESSION]` keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompressionLimits {
    /// `EnemyDetected`: a contact on an enemy ship or submarine.
    pub enemy_detected: u32,
    /// `AirEnemyDetected`: a contact on an enemy aircraft.
    pub air_enemy_detected: u32,
    /// `CriticalDamage`: the boat damaged (any hull damage, *guess*), held while damage
    /// goes on (`crate::compression_watch::critical_damage`).
    pub critical_damage: u32,
    /// `CrewEfficiency`: a station worn out (`crate::compression_watch::crew_exhausted`).
    pub crew_efficiency: u32,
    /// `LandProximity`: land or shallows close to the boat (`crate::compression_watch`).
    pub land_proximity: u32,
    /// `HunterState`: an enemy holds the boat on its sensors or hunts her
    /// (`crate::compression_watch`).
    pub hunter_state: u32,
    /// `PrayState`: read, not applied (the situation is not known;
    /// `documentation/open-values.md`).
    pub pray_state: u32,
    /// `SoundEffects`: above it no one-shot sound effect starts (loops go on).
    pub sound_effects: u32,
    /// `CharacterAnim`: above it the crew's animations stand still.
    pub character_anim: u32,
    /// `Particles`: above it no particle effect is drawn.
    pub particles: u32,
    /// `3DRender`: while a 3D view shows (Likely: the original allows more only on the
    /// navigation map; `notes/manual/player-interface.md`).
    pub render_3d: u32,
    /// `Maximum`: the highest compression at all.
    pub maximum: u32,
    /// A headquarters radio message drops compression to this (`None`: it does not, stock;
    /// OAE ×16). Profile `[COMPRESSION RULES] RadioMessage`.
    pub radio_message: Option<u32>,
    /// Fatigue builds and recovers only at or below this compression (`None`: always,
    /// stock; GWX: the data's `3DRender`). Profile `FatigueUpTo3DRender`.
    pub fatigue_max: Option<u32>,
    /// The minimum the player can switch on (the packs' Shift+N, ×128): contacts (ships and
    /// aircraft) and the contact dialog do not drop compression below it while it runs at
    /// or above it (so only on the navigation map). `None`: no such key, stock.
    pub minimum: Option<u32>,
    /// The minimum is switched on (the player's toggle, not a data value).
    pub minimum_on: bool,
    /// The contact dialog's compression rules (`None`: every dialog drops to ×1, stock).
    pub dialog: Option<DialogRule>,
}

/// OAE's contact-dialog rule: the first dialog drops compression to ×1; the following
/// ones only cap it at [`DialogRule::later_cap`], except the aircraft dialog (always ×1),
/// until [`DialogRule::reset_seconds`] after the first. Profile `[COMPRESSION RULES]`
/// `DialogLaterCap`, `DialogResetHours` (mod-pack documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialogRule {
    /// The cap of a later dialog (×128).
    pub later_cap: u32,
    /// Game seconds after the first dialog when the next drops to ×1 again (6 h).
    pub reset_seconds: u32,
}

/// `SoundEffects` when neither the data nor the profile gives it (stock's own settings
/// file, `[TIME COMPRESSION] SoundEffects=2`; the packs too).
pub const SOUND_EFFECTS: u32 = 2;
/// `CharacterAnim` when neither the data nor the profile gives it (stock's `CharacterAnim=4`;
/// the packs too).
pub const CHARACTER_ANIM: u32 = 4;
/// `Particles` when neither the data nor the profile gives it (stock's `Particles=8`; the
/// packs ship 32).
pub const PARTICLES: u32 = 8;

impl Default for CompressionLimits {
    /// The simulation's own values and the original's range (×32 off the map, ×1024).
    fn default() -> Self {
        CompressionLimits {
            enemy_detected: opensh_sim::attention::ENEMY_DETECTED,
            air_enemy_detected: opensh_sim::attention::UNDER_ATTACK,
            critical_damage: opensh_sim::attention::DAMAGED,
            crew_efficiency: crate::compression_watch::CREW_EFFICIENCY,
            land_proximity: crate::compression_watch::LAND_PROXIMITY,
            hunter_state: crate::compression_watch::HUNTER_STATE,
            pray_state: crate::compression_watch::PRAY_STATE,
            sound_effects: SOUND_EFFECTS,
            character_anim: CHARACTER_ANIM,
            particles: PARTICLES,
            render_3d: 32,
            maximum: 1024,
            radio_message: None,
            fatigue_max: None,
            minimum: None,
            minimum_on: false,
            dialog: None,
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
            crew_efficiency: get("CrewEfficiency", d.crew_efficiency),
            land_proximity: get("LandProximity", d.land_proximity),
            hunter_state: get("HunterState", d.hunter_state),
            pray_state: get("PrayState", d.pray_state),
            sound_effects: get("SoundEffects", d.sound_effects),
            character_anim: get("CharacterAnim", d.character_anim),
            particles: get("Particles", d.particles),
            render_3d: get("3DRender", d.render_3d),
            maximum: get("Maximum", d.maximum),
            ..d
        };
        let rule = |key: &str| {
            settings
                .get_i64(RULES, key)
                .filter(|r| r.value >= 1)
                .inspect(|r| log_value(key, r))
                .and_then(|r| u32::try_from(r.value).ok())
        };
        let limits = CompressionLimits {
            radio_message: rule("RadioMessage"),
            minimum: rule("MinimumKey"),
            fatigue_max: settings
                .get_bool(RULES, "FatigueUpTo3DRender")
                .inspect(|r| log_value("FatigueUpTo3DRender", r))
                .is_some_and(|r| r.value)
                .then_some(limits.render_3d),
            dialog: rule("DialogLaterCap").map(|later_cap| DialogRule {
                later_cap,
                reset_seconds: (settings
                    .get_f64(RULES, "DialogResetHours")
                    .map_or(6.0, |r| r.value.max(0.0))
                    * 3600.0)
                    .round() as u32,
            }),
            ..limits
        };
        tracing::info!("time compression limits: {limits:?}");
        limits
    }

    /// The largest compression `events` allow at compression `now` (`None`: no attention
    /// event): the simulation's value for each attention event, with the data's limit where
    /// it names the situation (an enemy contact, an aircraft contact, damage); a contact
    /// not below the player's [`Self::minimum`] when it is on and `now` is at it or above.
    pub fn limit(&self, events: &[SimEvent], state: &SimState, now: u32) -> Option<u32> {
        let floor = self.active_minimum(now);
        events
            .iter()
            .filter_map(|e| match e.kind {
                SimEventKind::Attention {
                    reason,
                    max_compression,
                } => {
                    let cap = self.attention(&reason, max_compression, |id| {
                        state
                            .units
                            .get(id.index())
                            .is_some_and(|u| u.kind == UnitKind::Aircraft)
                    });
                    Some(match (reason, floor) {
                        (AttentionReason::EnemyContact { .. }, Some(f)) => cap.max(f),
                        _ => cap,
                    })
                }
                _ => None,
            })
            .min()
    }

    /// The player's minimum, if switched on and `now` is at it or above.
    pub fn active_minimum(&self, now: u32) -> Option<u32> {
        self.minimum.filter(|&m| self.minimum_on && now >= m)
    }

    /// Fatigue is held at compression `now` ([`Self::fatigue_max`]).
    pub fn fatigue_held(&self, now: u32) -> bool {
        self.fatigue_max.is_some_and(|m| now > m)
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

/// The running data set's per-set values, chosen once when the data is opened
/// ([`crate::session::open_data`]) and handed down to their owners: the world run, the event
/// log, the views, the saves. Never kept in process globals (ADR 0010): two data sets open
/// in one process (the real-data tests) each see their own.
#[derive(Debug, Clone, PartialEq)]
pub struct SetRules {
    /// The profile the game runs (saves are made with it and must match on load).
    pub profile: ProfileId,
    /// The living world's switches ([`world_rules`]).
    pub world: opensh_campaign::world::WorldRules,
    /// The officers' report rules ([`report_rules`]).
    pub reports: opensh_gamesound::events::ReportRules,
    /// The optics ([`read_optics`]).
    pub optics: std::sync::Arc<OpticSet>,
    /// The surfaced stations' cameras ([`crate::station_eye::read_cameras`]).
    pub cameras: std::sync::Arc<crate::station_eye::StationCameras>,
}

impl SetRules {
    /// The values of the data in `vfs` under the chosen `profile`.
    pub fn of(vfs: &Vfs, profile: &GameProfile) -> SetRules {
        SetRules {
            profile: profile.profile.id,
            world: world_rules(&profile.settings),
            reports: report_rules(&profile.settings),
            optics: std::sync::Arc::new(read_optics(vfs)),
            cameras: std::sync::Arc::new(crate::station_eye::read_cameras(vfs)),
        }
    }

    /// The values of the data in `vfs` under the profile `OPENSH_PROFILE` names, else the
    /// one detected (no settings file): for runs and tests that open data on their own.
    pub fn detect(vfs: &Vfs) -> SetRules {
        SetRules::of(vfs, &GameProfile::choose(vfs, None, None))
    }
}

/// The officers' report rules of a data set (`opensh_gamesound::events::ReportRules`): profile
/// `[REPORTS]` `RangeSteps` ("bound:step" pairs in metres, ascending, then the step beyond
/// the last bound), `SmokeRange` (m), `SmokeGroup` (ships) and the visibility report's
/// depths `VisibilityHiddenBelow` / `VisibilityClearBelow` (m). The data has no answer;
/// stock: none.
pub fn report_rules(settings: &ProfileSettings) -> opensh_gamesound::events::ReportRules {
    let mut rules = opensh_gamesound::events::ReportRules::default();
    if let Some(r) = settings.get_list("REPORTS", "RangeSteps") {
        log_value("RangeSteps", &r);
        for item in &r.value {
            match item.split_once(':') {
                Some((bound, step)) => {
                    if let (Ok(b), Ok(s)) = (bound.trim().parse(), step.trim().parse()) {
                        rules.range_steps.push((b, s));
                    }
                }
                None => rules.range_step_beyond = item.trim().parse().unwrap_or(0.0),
            }
        }
    }
    for (key, slot) in [
        ("VisibilityHiddenBelow", &mut rules.visibility_hidden_below),
        ("VisibilityClearBelow", &mut rules.visibility_clear_below),
    ] {
        if let Some(r) = settings.get_f64("REPORTS", key).filter(|r| r.value > 0.0) {
            log_value(key, &r);
            *slot = Some(r.value);
        }
    }
    let range = settings
        .get_f64("REPORTS", "SmokeRange")
        .filter(|r| r.value > 0.0);
    if let Some(r) = range {
        log_value("SmokeRange", &r);
        let group = settings
            .get_i64("REPORTS", "SmokeGroup")
            .map_or(2, |g| g.value.max(1) as usize);
        rules.smoke = Some(opensh_gamesound::events::SmokeRule {
            range: r.value,
            group,
        });
    }
    rules
}

/// The living world's per-set switches (`opensh_campaign::world::WorldRules`): profile
/// `[CAMPAIGN WORLD]` `InterceptOrders`, `Wolfpacks`, `BoatKillReports`,
/// `GroundingFogLevel`, `[REPORTS] ContactReportInterval` and `[RESUPPLY] PackTanker`
/// (missing keys: stock's, off).
pub fn world_rules(settings: &ProfileSettings) -> opensh_campaign::world::WorldRules {
    let flag = |section: &str, key: &str| {
        settings.get_bool(section, key).is_some_and(|r| {
            log_value(key, &r);
            r.value
        })
    };
    const WORLD: &str = "CAMPAIGN WORLD";
    opensh_campaign::world::WorldRules {
        intercept_orders: flag(WORLD, "InterceptOrders"),
        wolfpacks: flag(WORLD, "Wolfpacks"),
        boat_kill_reports: flag(WORLD, "BoatKillReports"),
        contact_report_interval_min: settings
            .get_f64("REPORTS", "ContactReportInterval")
            .filter(|r| r.value > 0.0)
            .map(|r| {
                log_value("ContactReportInterval", &r);
                r.value
            }),
        grounding_fog_level: settings
            .get_i64(WORLD, "GroundingFogLevel")
            .filter(|r| r.value > 0)
            .map(|r| {
                log_value("GroundingFogLevel", &r);
                r.value
            }),
        pack_tanker: flag("RESUPPLY", "PackTanker"),
    }
}

/// The profile section of OpenSH's compression rules the data cannot express (radio, fog,
/// the minimum key, the contact dialog, fatigue).
const RULES: &str = "COMPRESSION RULES";

/// Key of the depth-charge disturbance time in a data set's global tuning file
/// (`opensh_app::profile::GlobalTuning`; the OAE data, `notes/content/rules/misc.md`).
const DATA_DISTURBANCE_TIME: &str =
    "Duration water disturbance of hydrophone and sonar after DC (sec)";
/// Its on/off switch in the same file.
const DATA_DISTURBANCE_SWITCH: &str = "Switch impact DC Explosions on sensors on or off";
/// The switch of the time-compression damping for fast units in the same file (OAE: off).
const DATA_FAST_UNIT_DAMPING_SWITCH: &str = "Switch TC fix on or off";

/// The global tuning file's time-compression damping for fast units (`simulation/
/// attention.md`): OAE's data switches it off, so nothing is damped. Switched on (by a mod
/// layer), it is still not applied: the damping keeps fast units from stepping past the
/// detection checks at high compression, and OpenSH's sensors check every tick at any
/// compression (the simulation is the same at every compression level), so there is
/// nothing to step past. Logged so the choice is visible.
fn check_fast_unit_damping(global: Option<&GlobalTuning>) {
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
    if let Some(r) = settings.get_bool("CREW", "IdleEnginesRest") {
        log_value("IdleEnginesRest", &r);
        t.crew.idle_engines_rest = r.value;
    }
    if let Some(r) = settings.get("CREW", "FatigueImmune") {
        log_value("FatigueImmune", &r);
        let qualified_only = settings
            .get_bool("CREW", "FatigueImmuneQualified")
            .inspect(|q| log_value("FatigueImmuneQualified", q))
            .is_some_and(|q| q.value);
        t.crew.fatigue_immunity = match r.value.trim() {
            "officers" => Some(FatigueImmunity {
                officers_only: true,
                qualified_only,
            }),
            "all" => Some(FatigueImmunity {
                officers_only: false,
                qualified_only,
            }),
            _ => None,
        };
    }
    if let Some(r) = settings
        .get_f64("CREW", "KnightsCrossBoost")
        .filter(|r| r.value > 0.0)
    {
        log_value("KnightsCrossBoost", &r);
        t.crew.knights_cross_boost = Some(r.value);
    }
    let global = GlobalTuning::find(vfs);
    check_fast_unit_damping(global.as_ref());
    // The packs' patch settings file (data) comes before the profile's stand-ins.
    let patch = PatchSettings::find(vfs);
    let from_patch = |v: f64| Resolved {
        value: v,
        source: Source::Data(PATCH_SETTINGS_FILE.to_string()),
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
    if let Some(rows) = patch.as_ref().and_then(PatchSettings::failure_periods) {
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
    if let Some(r) = settings.get_bool("TORPEDOES", "WaveDepthFailure") {
        log_value("WaveDepthFailure", &r);
        t.torpedo.wave_depth_failure = r.value;
    }
    if let Some(r) = settings.get_bool("TORPEDOES", "DiveWaitsForTransfer") {
        log_value("DiveWaitsForTransfer", &r);
        t.dive_waits_for_transfer = r.value;
    }
    let wind = settings.get_f64("TORPEDOES", "StormReloadWind");
    let depth = patch
        .as_ref()
        .and_then(|h| h.storm_reload_depth)
        .map(from_patch)
        .or_else(|| settings.get_f64("TORPEDOES", "StormReloadDepth"));
    if let (Some(w), Some(d)) = (wind, depth) {
        log_value("StormReloadWind", &w);
        t.storm_reload = Some(StormReload {
            wind: w.value,
            depth: d.value,
        });
    }
    // Snorkel wind limits, diesel overload and bad-weather lengths: the packs' patch settings file
    // (data) only; stock has none of them.
    if let Some(h) = patch.as_ref() {
        if let (Some(slow), Some(max)) = (h.snorkel_slow_wind, h.snorkel_max_wind) {
            log_value("SnorkelSlowWind", &from_patch(slow));
            log_value("SnorkelMaxWind", &from_patch(max));
            t.snorkel_wind = Some(SnorkelWind { slow, max });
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
        if let (Some(fog), Some(storm)) = (h.max_fog_intervals, h.max_storm_intervals) {
            log_value("MaxFogIntervals", &from_patch(fog));
            log_value("MaxStormIntervals", &from_patch(storm));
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
        if let Some(d) = t.sensor_factors.night_fog_distance.as_mut() {
            d.day = day_fog_distances(vfs);
        }
    }
    load_random_options(&mut t, settings);
    t.air = air_model(settings);
    load_combat_rules(&mut t, global.as_ref(), settings);
    tracing::info!("simulation tuning: {t:?}");
    t
}

/// Key of the least water under the keel a crash dive leaves, in a data set's global
/// tuning file (OAE: 4 m; `notes/content/rules/misc.md`).
const DATA_CRASH_DIVE_KEEL: &str = "Minimum depth under keel crash dive";
/// Its on/off switch in the same file.
const DATA_CRASH_DIVE_SWITCH: &str = "Switch crash depth correction on or off";

/// The packs' combat rules (`documentation/simulation/tuning.md`): deck-container
/// reloads (`[TORPEDOES] ExternalReloadSlowOnly`, `ExternalReloadSecure` = shortest,
/// longest seconds), the crash dive's least water under the keel (the data's global
/// tuning file first, then `[DIVING] CrashDiveKeel`), the silent-running depth creep
/// (`[DIVING] SilentDepthCreep`), the push of near charges (`[DIVING] ChargePush`, m),
/// the aircraft's homing torpedoes (`[AIRCRAFT] HomingTorpedoFrom` = `YYYYMMDD`,
/// `HomingTorpedoSearch` s, `HomingTorpedoHullShare`) and the fixed forward radar beside
/// a rotating one (`[SENSORS] FixedFrontRadar`). Stock: none of them.
fn load_combat_rules(t: &mut Tuning, global: Option<&GlobalTuning>, settings: &ProfileSettings) {
    let slow = settings.get_bool("TORPEDOES", "ExternalReloadSlowOnly");
    let secure = settings
        .get_list("TORPEDOES", "ExternalReloadSecure")
        .filter(|r| !r.value.is_empty());
    if slow.is_some() || secure.is_some() {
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
        if let Some(r) = &slow {
            log_value("ExternalReloadSlowOnly", r);
        }
        if let Some(r) = &secure {
            log_value("ExternalReloadSecure", r);
        }
        t.external_reload = Some(opensh_sim::tuning::ExternalReload {
            slow_only: slow.is_some_and(|r| r.value),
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
    if let Some(r) = settings.get_bool("DIVING", "SilentDepthCreep") {
        log_value("SilentDepthCreep", &r);
        t.silent_depth_creep = r.value;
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

/// The pack launcher's random options (OAE, mod-pack documentation; the forms are *our
/// choice*): a patrol's random starting weather (`[WEATHER] RandomStart`), the enemy's
/// sonar and hydrophone ranges × 1 ± `[SENSORS] RandomSonar` and the thermal layer's depth
/// × 1 ± `RandomThermocline` per patrol. Stock and GWX: none.
fn load_random_options(t: &mut Tuning, settings: &ProfileSettings) {
    if let Some(r) = settings.get_bool("WEATHER", "RandomStart") {
        log_value("RandomStart", &r);
        t.random_start_weather = r.value;
    }
    if let Some(r) = settings.get_f64("SENSORS", "RandomSonar") {
        log_value("RandomSonar", &r);
        t.sensor_factors.random_sonar = r.value.clamp(0.0, 0.9);
    }
    if let Some(r) = settings.get_f64("SENSORS", "RandomThermocline") {
        log_value("RandomThermocline", &r);
        t.sensor_factors.random_thermocline = r.value.clamp(0.0, 0.9);
    }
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
                spread: num(&format!(
                    "Maximum random spread (m) of thermal layer in the {name} region"
                ))
                .unwrap_or(0.0),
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
                // A whole percentage in the file.
                interior_attenuation: num(
                    "Max % interior ambiant sound attenuation when passing a thermal layer",
                )
                .map_or(0.0, |p| (p / 100.0).clamp(0.0, 1.0)),
                polar,
                season,
                tropical,
            });
        }
    }
    // The crew visuals switch: the moon on detection, the night's fog factors and fog
    // distances. The moon light multiplier (what is drawn, "not so much detection") stands
    // outside the switch in the file.
    let visuals = on("Switch crew visuals correction on or off");
    let impact = num("Impact full moon on light factor").filter(|_| visuals);
    let multiplier = num("Moon light multiplier");
    if impact.is_some() || multiplier.is_some() {
        f.moonlight = Some(Moonlight {
            full_moon_impact: impact.unwrap_or(0.0),
            cloudy_share: num("Moon light intensity cloudy as % from clear wheather")
                .unwrap_or(0.0),
            fade_elevation_deg: num("Start fading Moonlight degree above horizon").unwrap_or(0.0),
            light_multiplier: multiplier.unwrap_or(1.0),
        });
    }
    if impact.is_some() {
        let by_level = |key: &str, moon: &str| -> Vec<f64> {
            (0..4)
                .map_while(|i| num(&format!("{key} {moon} {i}")))
                .collect()
        };
        let fog = "Night visual fog factor";
        let (full_moon, new_moon) = (by_level(fog, "FM"), by_level(fog, "NM"));
        if !(full_moon.is_empty() && new_moon.is_empty()) {
            f.night_fog = Some(opensh_sim::sensors::factors::NightFog {
                full_moon,
                new_moon,
            });
        }
        let zmax = "Night ObjectsRelativeZMax";
        let (full_moon, new_moon) = (by_level(zmax, "FM"), by_level(zmax, "NM"));
        if !(full_moon.is_empty() && new_moon.is_empty()) {
            f.night_fog_distance = Some(opensh_sim::sensors::factors::NightFogDistance {
                full_moon,
                new_moon,
                new_moon_impact: num("Impact new moon on ObjectsRelativeZMax").unwrap_or(1.0),
                // The day's values come from the sky scene (`day_fog_distances`).
                day: Vec::new(),
            });
        }
    }
    tracing::info!(?f, "sensor factors from the data's global tuning file");
    f
}

/// The day's fog distances for objects by fog level (`ObjectsRelativeZMax` of the sky
/// scene's `EnvSim.FogDistances[]`, `notes/formats/env.md`), which the night's replace;
/// empty (logged) without the scene.
pub fn day_fog_distances(vfs: &Vfs) -> Vec<f64> {
    match opensh_world::SeaConstants::load(vfs) {
        Ok(sea) => sea
            .fog_distances
            .iter()
            .map(|d| f64::from(d.objects.1))
            .collect(),
        Err(e) => {
            tracing::warn!("night fog distances: no day fog distances: {e}");
            Vec::new()
        }
    }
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
            optic.zoom_levels = z.into();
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
        // the patch settings file (data; `real_profile_tuning`), not from the built-in profile.
        assert!(oae.hydrophone_deaf_on_snorkel && oae.torpedo.wave_depth_failure);
        assert!(oae.dive_waits_for_transfer && !stock.dive_waits_for_transfer);
        assert_eq!(oae.silent_seepage.unwrap().depth, 100.0);
        assert!((oae.periscope_max_speed.unwrap() - 7.5 * KNOT).abs() < 1e-12);
        assert!((oae.periscope_blur_speed.unwrap() - 5.0 * KNOT).abs() < 1e-12);
        assert_eq!(oae.night_visibility, 0.5);
        assert_eq!(oae.boat_collision_factor, 16.0);
        assert_eq!(oae.repair_estimate_step, Some(3600.0));
        assert_eq!(oae.air, AirModel::oxygen(3.5, 1.0));
        // The launcher's random options: OAE only.
        assert!(oae.random_start_weather && !stock.random_start_weather);
        assert_eq!(oae.sensor_factors.random_sonar, 0.15);
        assert_eq!(oae.sensor_factors.random_thermocline, 0.25);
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
        assert_eq!(gwx.crew.knights_cross_boost, Some(0.25));
        assert!(!gwx.random_start_weather && gwx.sensor_factors.random_sonar == 0.0);
        assert!(oae.crew.knights_cross_boost.is_none());
        // The visibility report's depths (`[REPORTS]`): GWX hides it, OAE's meter clears.
        let reports = |id| report_rules(&ProfileSettings::built_in(id));
        let (g, o) = (reports(ProfileId::Gwx), reports(ProfileId::Oae));
        assert_eq!(
            (g.visibility_hidden_below, g.visibility_clear_below),
            (Some(13.0), None)
        );
        assert_eq!(
            (o.visibility_hidden_below, o.visibility_clear_below),
            (None, Some(20.0))
        );
        assert_eq!(reports(ProfileId::Stock).visibility_hidden_below, None);
        // The living world: stock has no orders, packs, kill reports, fog grounding or
        // pack U-tanker rules (the observer, 2026-12-14); the packs as their documents say.
        let world = |id| world_rules(&ProfileSettings::built_in(id));
        assert_eq!(
            world(ProfileId::Stock),
            opensh_campaign::world::WorldRules::default()
        );
        let (o, g) = (world(ProfileId::Oae), world(ProfileId::Gwx));
        assert_eq!(o.contact_report_interval_min, Some(55.0));
        assert_eq!(g.contact_report_interval_min, Some(25.0));
        assert!(o.intercept_orders && o.wolfpacks && o.pack_tanker && !o.boat_kill_reports);
        assert!(g.intercept_orders && g.wolfpacks && g.pack_tanker && !g.boat_kill_reports);
        assert_eq!(
            (o.grounding_fog_level, g.grounding_fog_level),
            (None, Some(2))
        );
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
            ..CompressionLimits::default()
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
