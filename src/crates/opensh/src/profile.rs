//! The data set the game runs and the values it takes from it: the profile
//! (`--profile`, `OPENSH_PROFILE`, else detected), the time-compression limits
//! (`data/Cfg/Main.cfg [TIME COMPRESSION]` in the mod packs, the profile's stand-ins for
//! stock), the optics' zoom levels and field angles (`data/Library/Cameras.dat`) and the
//! simulation's tuning ([`load_tuning`]: the data first, then the profile's keys) and the
//! interface pages put back on the stock canvas ([`ui_stock_pages`]).
//! Lower parts of the game take the plain values ([`CompressionLimits`],
//! [`opensh_hud::periscope::OpticSet`], [`Tuning`]); nothing asks which set is running.

use std::path::Path;

use anyhow::Result;
use opensh_app::mod_options::Catalogue;
use opensh_app::patch_settings::{PATCH_SETTINGS_FILE, PatchSettings};
use opensh_app::profile::{
    self, GlobalTuning, Profile, ProfileId, ProfileSettings, Resolved, Source,
};
use opensh_formats::controllers::{self, ControllerBody, Value};
use opensh_formats::scene::Scene;
use opensh_sim::sensors::factors::{DepthEffect, SensorFactors, ThermalLayers, ThermalRegion};
use opensh_sim::supplies::AirModel;
use opensh_sim::tuning::{DieselOverload, FailurePeriod, SnorkelWind, StormReload, Tuning};
use opensh_sim::weapons::KNOT;
use opensh_sim::{AttentionReason, SimEvent, SimEventKind, SimState, UnitKind};
use opensh_ui::screens::mod_options::{
    self as mod_page, InspectorRef, LayerConflict, LayerInspector, LayerReport, ModOptionRow,
    ModOptionsData,
};
use opensh_vfs::Vfs;

use opensh_hud::periscope::{EngineReticle, Optic, OpticSet};

mod compression;
mod readers;
mod tuning;
pub use compression::*;
pub use readers::*;
pub use tuning::*;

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
    /// profile (`[ModOptions]`) over `vfs` as mod layers in the player's layer order
    /// (`Order.<profile>`, made valid by [`mod_page::layer_order`];
    /// `documentation/game/front-end.md`, "Mod options").
    pub fn apply_mod_options(&mut self, vfs: &mut Vfs, settings_file: Option<&Path>) -> Result<()> {
        let selection = crate::config::mod_selection(settings_file);
        let roots = vfs.roots().to_vec();
        let folder = selection.folder.as_deref().map(Path::new);
        self.mod_options = Catalogue::load(&self.settings, &roots, folder);
        let id = self.profile.id.as_str();
        let chosen = selection.chosen.get(id).cloned().unwrap_or_default();
        let saved = selection.order.get(id).cloned().unwrap_or_default();
        let order = mod_page::layer_order(&self.mod_option_rows(), &saved);
        self.mod_applied = self.mod_options.apply(vfs, &chosen, &order)?;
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

    /// The data set's optional mods as the mod options page lists them (catalogue order).
    fn mod_option_rows(&self) -> Vec<ModOptionRow> {
        self.mod_options
            .options
            .iter()
            .map(|o| ModOptionRow {
                name: o.name.clone(),
                description: o.description.clone(),
                group: o.group.clone(),
                after: o.after.clone(),
                installed: o.folder.is_some(),
            })
            .collect()
    }

    /// The mod options page's data, with the inspector that works out a choice's
    /// conflicts, replaced files and data fingerprint ([`ModLayers`]).
    pub fn mod_options_page(&self) -> ModOptionsData {
        ModOptionsData {
            profile: self.profile.id.as_str().to_string(),
            options: self.mod_option_rows(),
            applied: self.mod_applied.clone(),
            inspector: Some(InspectorRef(std::sync::Arc::new(ModLayers(
                self.mod_options.clone(),
            )))),
        }
    }
}

/// The mod options page's [`LayerInspector`]: the data roots below the options (the data
/// set and its `--mod` layers) with the options laid over them in the order given, in a
/// VFS of its own (`Catalogue::layered`; nothing is written); per option the files it
/// replaces, the files more than one option supplies (`mod_options::conflicts`) and the
/// fingerprint the multiplayer hello and replays would carry
/// ([`crate::replay::data_fingerprint`]).
#[derive(Debug)]
struct ModLayers(Catalogue);

impl LayerInspector for ModLayers {
    fn inspect(&self, layers: &[String]) -> Result<LayerReport, String> {
        let (vfs, applied) = self.0.layered(layers).map_err(|e| format!("{e:#}"))?;
        let first = vfs.layer_count() - applied.len();
        let name = |layer: usize| {
            layer
                .checked_sub(first)
                .and_then(|i| applied.get(i))
                .cloned()
                .unwrap_or_default()
        };
        let overrides = applied
            .iter()
            .enumerate()
            .map(|(i, n)| (n.clone(), vfs.overrides_of_layer(first + i).len()))
            .collect();
        let conflicts = opensh_app::mod_options::conflicts(&vfs, first)
            .into_iter()
            .map(|c| LayerConflict {
                path: c.path,
                winner: name(c.winner),
                hidden: c.hidden.into_iter().map(name).collect(),
            })
            .collect();
        Ok(LayerReport {
            overrides,
            conflicts,
            fingerprint: crate::replay::data_fingerprint(&vfs),
        })
    }
}

/// The running data set's per-set values, chosen once when the data is opened
/// ([`crate::session::open_data`]) and handed down to their owners: the world run, the event
/// log, the views, the saves. Never kept in process globals: two data sets open
/// in one process (the real-data tests) each see their own.
#[derive(Debug, Clone, PartialEq)]
pub struct SetRules {
    /// The profile the game runs (saves are made with it and must match on load).
    pub profile: ProfileId,
    /// The living world's switches ([`world_rules`]).
    pub world: opensh_campaign::world::WorldRules,
    /// The officers' report rules ([`report_rules`]).
    pub reports: opensh_gamesound::events::ReportRules,
    /// The plotting tools' digits and marks ([`tool_style`]).
    pub map_tools: opensh_map::ToolStyle,
    /// The optics ([`read_optics`]) with the profile's engine-drawn marks
    /// ([`engine_reticle`]).
    pub optics: std::sync::Arc<OpticSet>,
    /// The surfaced stations' cameras ([`crate::station_eye::read_cameras`]).
    pub cameras: std::sync::Arc<crate::station_eye::StationCameras>,
    /// The interface pages put back on the stock canvas ([`ui_stock_pages`]).
    pub ui_stock_pages: Vec<String>,
    /// The optic pages' stopwatch items ([`stopwatch_items`]).
    pub stopwatch_items: Vec<opensh_formats::menu::ItemId>,
    /// The engine-drawn reticle parts ([`engine_reticle`]), for the layout HUD's optic
    /// pages (`opensh_ui::hud::Hud::set_engine_reticle`); the optics carry them too.
    pub engine_reticle: EngineReticle,
    /// The mouse-look turn per pixel ([`mouse_look_factor`]).
    pub mouse_look_factor: f32,
}

impl SetRules {
    /// The values of the data in `vfs` under the chosen `profile`.
    pub fn of(vfs: &Vfs, profile: &GameProfile) -> SetRules {
        let marks = engine_reticle(&profile.settings);
        SetRules {
            profile: profile.profile.id,
            world: world_rules(&profile.settings),
            reports: report_rules(vfs, &profile.settings),
            map_tools: tool_style(&profile.settings),
            optics: std::sync::Arc::new(read_optics(vfs).with_engine_reticle(marks)),
            cameras: std::sync::Arc::new(crate::station_eye::read_cameras(vfs)),
            ui_stock_pages: ui_stock_pages(&profile.settings),
            stopwatch_items: stopwatch_items(&profile.settings),
            engine_reticle: marks,
            mouse_look_factor: mouse_look_factor(&profile.settings),
        }
    }

    /// The values of the data in `vfs` under the profile `OPENSH_PROFILE` names, else the
    /// one detected (no settings file): for runs and tests that open data on their own.
    pub fn detect(vfs: &Vfs) -> SetRules {
        SetRules::of(vfs, &GameProfile::choose(vfs, None, None))
    }
}

/// The report rules the profile alone gives: `[REPORTS] RangeSteps`.
pub fn range_rules(settings: &ProfileSettings) -> opensh_gamesound::events::ReportRules {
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
    rules
}

/// The officers' report rules of a data set (`opensh_gamesound::events::ReportRules`): profile
/// `[REPORTS]` `RangeSteps` ("bound:step" pairs in metres, ascending, then the step beyond
/// the last bound), `SmokeInterval` (hours between smoke reports; empty: none; the group
/// size is the data's `Small Contact Min Size`, `Contacts.cfg`, read from `vfs`),
/// `IncomingTorpedo` (the aircraft homing-torpedo warning) and the
/// visibility report's depths `VisibilityHiddenBelow` / `VisibilityClearBelow` (m). The
/// data has no answer; stock: none.
pub fn report_rules(
    vfs: &Vfs,
    settings: &ProfileSettings,
) -> opensh_gamesound::events::ReportRules {
    let mut rules = range_rules(settings);
    for (key, slot) in [
        ("VisibilityHiddenBelow", &mut rules.visibility_hidden_below),
        ("VisibilityClearBelow", &mut rules.visibility_clear_below),
    ] {
        if let Some(r) = settings.get_f64("REPORTS", key).filter(|r| r.value > 0.0) {
            log_value(key, &r);
            *slot = Some(r.value);
        }
    }
    let interval = settings
        .get_f64("REPORTS", "SmokeInterval")
        .filter(|r| r.value > 0.0);
    if let Some(r) = interval {
        log_value("SmokeInterval", &r);
        // A group of at least `Small Contact Min Size` ships (stock 3, the packs 4;
        // twoteam/crew_reports_spec_two_team.md 10.1, 9.1 (A)): the data's.
        let group = opensh_campaign::world::RadioContacts::load(vfs)
            .sizes
            .small
            .max(1);
        rules.smoke = Some(opensh_gamesound::events::SmokeRule {
            group,
            interval: r.value * 3600.0,
        });
    }
    if let Some(r) = settings.get_bool("REPORTS", "IncomingTorpedo") {
        log_value("IncomingTorpedo", &r);
        rules.incoming_torpedo = r.value;
    }
    rules
}

/// The living world's per-set switches (`opensh_campaign::world::WorldRules`): profile
/// `[CAMPAIGN WORLD]` `InterceptOrders`, `Wolfpacks`, `PackReports`, `BoatKillReports`,
/// `GroundingFogLevel`, `CamOneFlight`, `[REPORTS] ContactReportInterval`, `[RESUPPLY]`
/// `PackTanker` and the U-tanker's values ([`tanker_rules`]), `[HQ REPLIES]`
/// ([`hq_reply_rules`]) and `[GRID CHANGE] Areas` (the new-grid table; missing keys:
/// stock's, off).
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
        pack_reports: settings.get_list(WORLD, "PackReports").and_then(|r| {
            let range = opensh_campaign::world::pack_gate::parse_reports(&r.value)?;
            log_value("PackReports", &r);
            Some(range)
        }),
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
        cam_one_flight: flag(WORLD, "CamOneFlight"),
        pack_tanker: flag("RESUPPLY", "PackTanker"),
        tanker: tanker_rules(settings),
        hq: hq_reply_rules(settings),
        grid_areas: settings
            .get("GRID CHANGE", "Areas")
            .map(|r| {
                log_value("Areas", &r);
                opensh_campaign::career::requests::GridAreas::parse(r.value)
            })
            .unwrap_or_default(),
    }
}

/// The U-tanker's amounts and limits (`opensh_campaign::world::ResupplyRules`): profile
/// `[RESUPPLY]` `TankerMinDays` (calendar days), `TankerFuelShare` (0..1 of the tanks),
/// `TankerMaxTorpedoes` (at least 1), `TankerMaxWind` (m/s), `TankerHull` (fewest, most whole
/// percent of the hull's hit points); missing or out-of-range keys keep the defaults.
pub fn tanker_rules(settings: &ProfileSettings) -> opensh_campaign::world::ResupplyRules {
    const RESUPPLY: &str = "RESUPPLY";
    let mut rules = opensh_campaign::world::ResupplyRules::default();
    let value = |key: &str, ok: &dyn Fn(f64) -> bool| {
        settings
            .get_f64(RESUPPLY, key)
            .filter(|r| ok(r.value))
            .map(|r| {
                log_value(key, &r);
                r.value
            })
    };
    if let Some(v) = value("TankerMinDays", &|v| v >= 0.0) {
        rules.tanker_min_days = v;
    }
    if let Some(v) = value("TankerFuelShare", &|v| (0.0..=1.0).contains(&v)) {
        rules.tanker_fuel_share = v;
    }
    if let Some(v) = value("TankerMaxWind", &|v| v >= 0.0) {
        rules.max_wind = v;
    }
    if let Some(r) = settings
        .get_i64(RESUPPLY, "TankerMaxTorpedoes")
        .filter(|r| r.value >= 1)
    {
        log_value("TankerMaxTorpedoes", &r);
        rules.tanker_torpedoes.1 = u32::try_from(r.value).unwrap_or(u32::MAX);
    }
    if let Some(r) = settings.get_list(RESUPPLY, "TankerHull") {
        let p: Vec<u32> = r
            .value
            .iter()
            .filter_map(|v| v.trim().parse().ok())
            .collect();
        if let [lo, hi] = p[..]
            && lo <= hi
            && hi <= 100
        {
            log_value("TankerHull", &r);
            rules.tanker_hull = (lo, hi);
        }
    }
    rules
}

/// The packs' status-answer rules (`opensh_campaign::career::hq::HqReplyRules`): profile
/// `[HQ REPLIES]` `AcknowledgementOneIn`, `SmallBandShare`, `HullTrouble`, `FuelTrouble`
/// (missing or out-of-range keys keep the defaults; the limits then the tunables').
pub fn hq_reply_rules(settings: &ProfileSettings) -> opensh_campaign::career::hq::HqReplyRules {
    const HQ: &str = "HQ REPLIES";
    let mut rules = opensh_campaign::career::hq::HqReplyRules::default();
    if let Some(r) = settings
        .get_i64(HQ, "AcknowledgementOneIn")
        .filter(|r| r.value >= 1)
    {
        log_value("AcknowledgementOneIn", &r);
        rules.acknowledgement_one_in = u32::try_from(r.value).unwrap_or(u32::MAX);
    }
    let share = |key: &str| {
        settings
            .get_f64(HQ, key)
            .filter(|r| (0.0..=1.0).contains(&r.value))
            .map(|r| {
                log_value(key, &r);
                r.value
            })
    };
    if let Some(v) = share("SmallBandShare") {
        rules.small_band_share = v;
    }
    rules.hull_trouble = share("HullTrouble");
    rules.fuel_trouble = share("FuelTrouble");
    rules
}

/// The layout pages a data set left at stock coordinates that OpenSH places on the stock
/// 1024x768 canvas of their own (centred) instead of the lower-left corner of the layout's
/// larger canvas: profile `[UI] StockPages`, page names as listed in the layout (*ours*;
/// `opensh_ui::tree::UiTree::recentre_stock_pages` checks each fits 1024x768). Missing
/// key: none (every page on the layout's canvas).
pub fn ui_stock_pages(settings: &ProfileSettings) -> Vec<String> {
    settings
        .get_list("UI", "StockPages")
        .map(|r| {
            log_value("StockPages", &r);
            r.value
        })
        .unwrap_or_default()
}

/// [`ui_stock_pages`] of the built-in settings of `profile` (for loads that have no
/// settings at hand, e.g. the front end's interface; the game HUD takes
/// [`SetRules::ui_stock_pages`], which a user's override file can change).
pub fn ui_stock_pages_of(profile: ProfileId) -> Vec<String> {
    ui_stock_pages(&ProfileSettings::load(profile, None))
}

/// The marks the engine draws over the optics' view (`opensh_hud::periscope::EngineReticle`):
/// profile `[OPTICS] EngineReticle`, `all`, `none` or a list of the parts `centre`,
/// `graduations`, `bearing`, `lock`, `stadimeter` (the key is *ours*; the built-in
/// profiles' values are *reference*: a set whose optic pages carry their own reticle art
/// hides the engine's marks). Missing key: all; an unknown part: all, with a warning.
pub fn engine_reticle(settings: &ProfileSettings) -> EngineReticle {
    let Some(r) = settings.get_list("OPTICS", "EngineReticle") else {
        return EngineReticle::ALL;
    };
    match EngineReticle::from_names(r.value.iter().map(String::as_str)) {
        Ok(marks) => {
            log_value("EngineReticle", &r);
            marks
        }
        Err(part) => {
            tracing::warn!("profile [OPTICS] EngineReticle: unknown part {part:?}; all marks");
            EngineReticle::ALL
        }
    }
}

/// The optic pages' stopwatch items: profile `[OPTICS] StopwatchItem`, the layout's item
/// ids (`0x` hexadecimal or decimal, comma-separated) whose click works the chronometer's
/// stopwatch as its face does (`opensh_ui::hud::Hud::bind_stopwatch_items`). Missing key:
/// none; an id that does not read is skipped with a warning.
pub fn stopwatch_items(settings: &ProfileSettings) -> Vec<opensh_formats::menu::ItemId> {
    let Some(r) = settings.get_list("OPTICS", "StopwatchItem") else {
        return Vec::new();
    };
    log_value("StopwatchItem", &r);
    r.value
        .iter()
        .filter_map(|v| {
            let v = v.trim();
            let id = match v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => v.parse().ok(),
            };
            if id.is_none() {
                tracing::warn!("profile [OPTICS] StopwatchItem: {v:?} is not an item id");
            }
            id.map(opensh_formats::menu::ItemId)
        })
        .collect()
}

/// The mouse-look turn per pixel of mouse motion: profile `[CONTROLS] MouseLookFactor`
/// (a positive number; missing: 1; not positive: 1 with a warning). A speed only: the view
/// still turns the way the mouse moves (`opensh_app::drag_look::DragLook::set_turn_factor`).
pub fn mouse_look_factor(settings: &ProfileSettings) -> f32 {
    let Some(r) = settings.get_f64("CONTROLS", "MouseLookFactor") else {
        return 1.0;
    };
    if !(r.value.is_finite() && r.value > 0.0) {
        tracing::warn!(
            "profile [CONTROLS] MouseLookFactor {} is not a positive speed; 1",
            r.value
        );
        return 1.0;
    }
    log_value("MouseLookFactor", &r);
    r.value as f32
}

/// The plotting tools' digits and ruler marks: profile `[MAP]` `ToolDecimals` (five whole
/// numbers: ruler start, ruler marks, ruler length, dividers' radius, protractor angle) and
/// `RulerMarks` (missing keys: the defaults of [`opensh_map::ToolStyle`]).
pub fn tool_style(settings: &ProfileSettings) -> opensh_map::ToolStyle {
    let mut style = opensh_map::ToolStyle::default();
    if let Some(r) = settings.get_list("MAP", "ToolDecimals") {
        log_value("ToolDecimals", &r);
        let digits: Vec<usize> = r
            .value
            .iter()
            .filter_map(|s| s.trim().parse::<usize>().ok())
            .map(|d| d.min(6))
            .collect();
        if digits.len() == style.decimals.len() {
            style.decimals.copy_from_slice(&digits);
        }
    }
    if let Some(r) = settings.get_bool("MAP", "RulerMarks") {
        log_value("RulerMarks", &r);
        style.ruler_marks = r.value;
    }
    style.colours = map_colours(settings);
    style
}

/// The chart's inks: profile `[MAP]` `ToolColour`, `DrawnColour`, `CourseColour`,
/// `EquatorColour`, `MeridianColour`, `DegreeLabelColour` (`r,g,b` or `r,g,b,a`; a missing or
/// unreadable key keeps the default of [`opensh_map::MapColours`], no degree labels without
/// `DegreeLabelColour`) and `DegreeLabelInset` (layout pixels, 0..=200).
pub fn map_colours(settings: &ProfileSettings) -> opensh_map::MapColours {
    let mut ink = opensh_map::MapColours::default();
    let colour = |key: &str| {
        let r = settings.get_list("MAP", key)?;
        log_value(key, &r);
        let c = opensh_map::parse_colour(&r.value);
        if c.is_none() {
            tracing::warn!("profile [MAP] {key}: {:?} is not r,g,b or r,g,b,a", r.value);
        }
        c
    };
    for (key, slot) in [
        ("ToolColour", &mut ink.tool),
        ("DrawnColour", &mut ink.drawn),
        ("CourseColour", &mut ink.course),
        ("EquatorColour", &mut ink.equator),
        ("MeridianColour", &mut ink.meridian),
    ] {
        if let Some(c) = colour(key) {
            *slot = c;
        }
    }
    ink.degree_labels = colour("DegreeLabelColour");
    if let Some(r) = settings.get_f64("MAP", "DegreeLabelInset") {
        log_value("DegreeLabelInset", &r);
        ink.degree_inset = r.value.clamp(0.0, 200.0).round() as u32;
    }
    ink
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod ui_tests {
    use super::*;

    /// The packs list the pages they left at stock coordinates; stock lists none.
    #[test]
    fn stock_pages_of_the_built_in_profiles() {
        assert!(ui_stock_pages_of(ProfileId::Stock).is_empty());
        for id in [ProfileId::Oae, ProfileId::Gwx] {
            let pages = ui_stock_pages_of(id);
            assert!(
                pages.iter().any(|p| p == "Page Console"),
                "{id:?}: {pages:?}"
            );
            assert!(
                !pages
                    .iter()
                    .any(|p| p.contains("recognition") || p.contains("Pause")),
                "{id:?}: the pages a pack moved stay on its canvas"
            );
        }
    }

    /// The optics and mouse-look keys of the built-in profiles: stock draws every engine
    /// mark, OAE none, GWX the centre cross and the stadimeter line; the packs bind a
    /// stopwatch item on both periscope pages; GWX looks round at half speed.
    #[test]
    fn optics_and_mouse_look_of_the_built_in_profiles() {
        let s = |id| ProfileSettings::load(id, None);
        assert_eq!(engine_reticle(&s(ProfileId::Stock)), EngineReticle::ALL);
        assert_eq!(engine_reticle(&s(ProfileId::Oae)), EngineReticle::NONE);
        assert_eq!(
            engine_reticle(&s(ProfileId::Gwx)),
            EngineReticle {
                centre: true,
                stadimeter: true,
                ..EngineReticle::NONE
            }
        );
        assert!(stopwatch_items(&s(ProfileId::Stock)).is_empty());
        for id in [ProfileId::Oae, ProfileId::Gwx] {
            let items = stopwatch_items(&s(id));
            let pages: Vec<u8> = items.iter().map(|i| i.page()).collect();
            assert_eq!(pages, vec![0x26, 0x2B], "{id:?}: {items:?}");
        }
        assert_eq!(mouse_look_factor(&s(ProfileId::Stock)), 1.0);
        assert_eq!(mouse_look_factor(&s(ProfileId::Oae)), 1.0);
        assert_eq!(mouse_look_factor(&s(ProfileId::Gwx)), 0.5);
    }

    #[test]
    fn optics_keys_read_and_fall_back() {
        let mut s = ProfileSettings::load(ProfileId::Stock, None);
        s.add_user_layer(
            "user.ini".into(),
            b"[OPTICS]\r\nEngineReticle=lock, bearing\r\nStopwatchItem=0x260D0004, 42, nope\r\n\
              [CONTROLS]\r\nMouseLookFactor=-2\r\n",
        );
        assert_eq!(
            engine_reticle(&s),
            EngineReticle {
                lock: true,
                bearing_scale: true,
                ..EngineReticle::NONE
            }
        );
        assert_eq!(
            stopwatch_items(&s),
            vec![
                opensh_formats::menu::ItemId(0x260D_0004),
                opensh_formats::menu::ItemId(42)
            ]
        );
        assert_eq!(mouse_look_factor(&s), 1.0, "never inverted or stopped");
        s.add_user_layer(
            "typo.ini".into(),
            b"[OPTICS]\r\nEngineReticle=centre,crosshair\r\n",
        );
        assert_eq!(engine_reticle(&s), EngineReticle::ALL);
    }
}
