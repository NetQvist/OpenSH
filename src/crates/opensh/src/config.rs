//! The user settings file (`documentation/game/settings.md`, "Settings file"): what the front end's
//! option pages edit (languages, video, sound, realism, game rules, profile), kept between runs in a
//! small INI file in the user's configuration folder, never in a data root.
//!
//! Location, first match: `--config <file>`, the `OPENSH_CONFIG` environment variable (a
//! file path), then `%APPDATA%\OpenSH\settings.ini` (Windows), `$XDG_CONFIG_HOME/opensh/
//! settings.ini`, `$HOME/.config/opensh/settings.ini`. A missing or partly unreadable file
//! gives the defaults for what is missing.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use opensh_formats::ini::{Comments, Ini};
use opensh_sim::fidelity::{EscortDoctrine, Fidelity, Profile, Switch, SwitchKind};
use opensh_sim::realism::KEYS;
use opensh_ui::hud::{SpottedKind, SpottingChoice};
use opensh_ui::screens::fidelity::{FidelityData, FidelitySwitch};
use opensh_ui::settings::{
    AntiAliasing, DebugLabels, DebugOptions, EscortChoice, FidelityOptions, FidelityProfile,
    FullScreenMode, GraphicsOptions, InterfaceOptions, ModSelection, RealismModel, SaveOptions,
    Settings, ShadowQuality, TextSize,
};

/// File name inside the configuration folder.
pub const FILE_NAME: &str = "settings.ini";

/// The settings file the flags and environment ask for (see the module docs); `None` when
/// no folder can be found.
pub fn path(flag: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = flag {
        return Some(p.to_path_buf());
    }
    let var = opensh_core::env::path;
    if let Some(p) = var("OPENSH_CONFIG") {
        return Some(p);
    }
    if cfg!(windows)
        && let Some(d) = var("APPDATA")
    {
        return Some(d.join("OpenSH").join(FILE_NAME));
    }
    if let Some(d) = var("XDG_CONFIG_HOME") {
        return Some(d.join("opensh").join(FILE_NAME));
    }
    var("HOME").map(|h| h.join(".config").join("opensh").join(FILE_NAME))
}

/// OpenSH's defaults: the menus' observed defaults, the data's Normal realism, and a
/// window rather than full screen (OpenSH starts in a window of `--width`×`--height`, or
/// the file's `[Video] Resolution`; ours).
pub fn defaults(model: &RealismModel) -> Settings {
    let mut s = Settings::with_realism(model);
    s.video.full_screen = false;
    s.profile.name = opensh_ui::settings::DEFAULT_PROFILE.into();
    s.profile.names = vec![s.profile.name.clone()];
    s
}

/// Reads the settings file; defaults (logged) when it is missing or unreadable.
pub fn load(path: Option<&Path>, model: &RealismModel) -> Settings {
    load_over(path, defaults(model))
}

/// [`load`] with the data set's defaults for what the file does not name: the data's text
/// language (`opensh_assets::language::data_text_language`), the profile's `[LANGUAGES]
/// DefaultVoice` (OAE: German, the pack's only speech), else the data's speech language,
/// and the data's keyboard language (`crate::keymap::data_language`).
pub fn load_for(
    path: Option<&Path>,
    model: &RealismModel,
    profile: &opensh_app::profile::ProfileSettings,
    vfs: &opensh_vfs::Vfs,
) -> Settings {
    let mut defaults = defaults(model);
    defaults.languages.text = opensh_assets::language::data_text_language(vfs).into();
    if let Some(v) = opensh_assets::language::data_voice_language(vfs) {
        defaults.languages.voice = v.into();
    }
    if let Some(k) = crate::keymap::data_language(vfs) {
        defaults.languages.keyboard = k.to_string();
    }
    if let Some(v) = profile.get("LANGUAGES", "DefaultVoice") {
        let v = v.value.trim();
        if !v.is_empty() {
            defaults.languages.voice = v.to_ascii_lowercase();
        }
    }
    defaults.fidelity.data_profile = profile.id().as_str().to_string();
    load_over(path, defaults)
}

/// [`load`] for the active data profile `profile` (`[Fidelity.<profile>]` joins the
/// overrides, as [`load_for`] does) without the data's language defaults: for a headless
/// menu script.
pub fn load_profiled(path: Option<&Path>, model: &RealismModel, profile: &str) -> Settings {
    let mut defaults = defaults(model);
    defaults.fidelity.data_profile = profile.to_string();
    load_over(path, defaults)
}

/// The text language of a run without the front end (headless): the settings file's
/// (`--config`), else the data's (`opensh_assets::language::data_text_language`).
pub fn text_language(path: Option<&Path>, vfs: &opensh_vfs::Vfs) -> String {
    let mut defaults = defaults(&crate::menu::realism_model(vfs));
    defaults.languages.text = opensh_assets::language::data_text_language(vfs).into();
    load_over(path, defaults).languages.text
}

fn load_over(path: Option<&Path>, defaults: Settings) -> Settings {
    let Some(path) = path else {
        return defaults;
    };
    match std::fs::read(path) {
        Ok(bytes) => {
            tracing::info!("settings from {}", path.display());
            from_text(&bytes, defaults)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            tracing::info!("no settings file at {}; defaults", path.display());
            defaults
        }
        Err(e) => {
            tracing::warn!("settings file {} not read: {e}; defaults", path.display());
            defaults
        }
    }
}

/// Writes the settings file atomically (creating its folder): the text goes to a temporary
/// file that is then renamed over the old one, so a failed write never leaves a cut file.
pub fn save(path: &Path, settings: &Settings) -> Result<()> {
    opensh_save::write_atomic(path, &to_text(settings))
        .with_context(|| format!("writing {}", path.display()))?;
    tracing::info!("settings saved to {}", path.display());
    Ok(())
}

fn flag(b: bool) -> u8 {
    u8::from(b)
}

/// The file text for `s`.
pub fn to_text(s: &Settings) -> String {
    let mut out = String::from("; OpenSH user settings (written by the game)\n");
    let l = &s.languages;
    out += &format!(
        "\n[Languages]\nText={}\nVoice={}\nKeyboard={}\n",
        l.text, l.voice, l.keyboard
    );
    let v = &s.video;
    out += &format!(
        "\n[Video]\nEventCamera={}\nFullScreen={}\nVSync={}\nHighTextures={}\nParticleDensity={}\n",
        flag(v.event_camera),
        flag(v.full_screen),
        flag(v.vsync),
        flag(v.high_textures),
        v.particle_density
    );
    if let Some((w, h)) = v.resolution {
        out += &format!("Resolution={w}x{h}\n");
    }
    out += &format!("CrewLook={}\n", flag(v.crew_look));
    out += &graphics_text(&v.graphics);
    let a = &s.audio;
    out += &format!(
        "\n[Sound]\nMusic={}\nGeneral={:.3}\nMusicVolume={:.3}\nEffects={:.3}\nSpeech={:.3}\n",
        flag(a.music),
        a.general,
        a.music_volume,
        a.fx,
        a.speech
    );
    out += "\n[Realism]\n";
    for (k, on) in KEYS.iter().zip(s.realism) {
        out += &format!("{k}={}\n", flag(on));
    }
    out += &fidelity_text(&s.fidelity);
    out += &format!(
        "\n[Profile]\nRank={}\nName={}\nNames={}\n",
        s.profile.rank,
        s.profile.name,
        s.profile.names.join("|")
    );
    let defaults: Vec<String> = SpottedKind::ALL
        .into_iter()
        .filter_map(|k| {
            Some(format!(
                "{}={}\n",
                kind_key(k),
                choice_key(s.spotting.get(k)?)
            ))
        })
        .collect();
    if !defaults.is_empty() {
        out += "\n[Spotting]\n";
        out += &defaults.concat();
    }
    // OpenSH's map options, written only when set.
    if s.maps.attack_aids {
        out += "\n[Maps]\nAttackAids=1\n";
    }
    // OpenSH's replay option, written only when set.
    if s.replays.record {
        out += "\n[Replays]\nRecord=1\n";
    }
    // OpenSH's interface scale and text size, written only when set.
    out += &interface_text(&s.interface);
    // OpenSH's autosaves, written only when set apart from the defaults.
    out += &saves_text(&s.saves);
    // OpenSH's debug views, written only when set.
    out += &debug_text(&s.debug);
    // The chosen optional mods: `Folder=`, `<data profile>=<name>|<name>`, the layer
    // orders `Order.<data profile>=...` and the named sets `Set.<name>=<profile>; ...; ...`.
    let m = &s.mod_options;
    if m.folder.is_some() || !m.chosen.is_empty() || !m.order.is_empty() || !m.sets.is_empty() {
        out += "\n[ModOptions]\n";
        if let Some(f) = &m.folder {
            out += &format!("Folder={f}\n");
        }
        for (profile, names) in &m.chosen {
            out += &format!("{profile}={}\n", names.join("|"));
        }
        for (profile, names) in &m.order {
            out += &format!("{ORDER_KEY}{profile}={}\n", names.join("|"));
        }
        for set in &m.sets {
            let value = format!(
                "{}; {}; {}",
                set.profile,
                set.chosen.join("|"),
                set.order.join("|")
            );
            out += &format!("{SET_KEY}{}={}\n", set.name, value.trim_end());
        }
    }
    // Academy certificates: `<profile>=<per course grade:score or ->`.
    if !s.academy.0.is_empty() {
        out += "\n[Academy]\n";
        for (name, c) in &s.academy.0 {
            out += &format!("{name}={}\n", c.to_value());
        }
    }
    out
}

/// The Graphics page's `[Video]` lines (OpenSH's own keys).
fn graphics_text(g: &GraphicsOptions) -> String {
    let mode = match g.full_screen_mode {
        FullScreenMode::Borderless => "Borderless",
        FullScreenMode::Exclusive => "Exclusive",
    };
    format!(
        "FullScreenMode={mode}\nAdaptiveVSync={}\nFrameCap={}\nRenderScale={}\nGamma={:.2}\n\
         AntiAliasing={}\nAnisotropy={}\nShadows={}\nBloom={}\nFieldOfView={}\nSharpen={}\n\
         UiFilter={}\nCrispText={}\nSurfaceDetail={}\nReflections={}\nClouds={}\nUpscaling={}\n\
         MotionBlur={}\nLingeringFoam={}\nUnderwaterVisibility={}\nHdrOutput={}\nPaperWhite={}\nFloodWater={}\n\
         HullMaps={}\nDistantRain={}\n",
        flag(g.adaptive_vsync),
        g.frame_cap,
        g.render_scale,
        g.gamma,
        g.anti_aliasing.key(),
        g.anisotropy,
        g.shadows.key(),
        flag(g.bloom),
        g.fov,
        g.sharpen,
        opensh_ui::settings::ui_filter_key(g.ui_filter),
        flag(g.crisp_text),
        flag(g.surface_detail),
        opensh_ui::settings::reflections_key(g.reflections),
        opensh_ui::settings::clouds_key(g.clouds),
        opensh_ui::settings::upscaling_key(g.upscaling),
        flag(g.motion_blur),
        flag(g.lingering_foam),
        flag(g.underwater_visibility),
        flag(g.hdr),
        g.paper_white,
        flag(g.flood_water),
        g.hull_maps,
        flag(g.distant_rain)
    )
}

/// The Graphics page's `[Video]` keys over `g`; missing or malformed ones keep its values.
fn read_graphics(ini: &Ini, g: &mut GraphicsOptions) {
    let Some(v) = ini.section("Video") else {
        return;
    };
    let word = |k: &str| v.get(k).map(str::trim).filter(|w| !w.is_empty());
    match word("FullScreenMode") {
        Some(w) if w.eq_ignore_ascii_case("Exclusive") => {
            g.full_screen_mode = FullScreenMode::Exclusive;
        }
        Some(w) if w.eq_ignore_ascii_case("Borderless") => {
            g.full_screen_mode = FullScreenMode::Borderless;
        }
        _ => {}
    }
    let uint = |k: &str| v.get_i64(k).and_then(|n| u32::try_from(n).ok());
    if let Some(b) = v.get_bool("AdaptiveVSync") {
        g.adaptive_vsync = b;
    }
    if let Some(n) = uint("FrameCap") {
        g.frame_cap = n;
    }
    if let Some(n) = uint("RenderScale") {
        g.render_scale = n;
    }
    if let Some(x) = v.get_f64("Gamma") {
        g.gamma = x as f32;
    }
    if let Some(a) = word("AntiAliasing").and_then(AntiAliasing::from_key) {
        g.anti_aliasing = a;
    }
    if let Some(n) = uint("Anisotropy") {
        g.anisotropy = n;
    }
    if let Some(q) = word("Shadows").and_then(ShadowQuality::from_key) {
        g.shadows = q;
    }
    if let Some(b) = v.get_bool("Bloom") {
        g.bloom = b;
    }
    if let Some(n) = uint("FieldOfView") {
        g.fov = n;
    }
    if let Some(n) = uint("Sharpen") {
        g.sharpen = n;
    }
    if let Some(f) = word("UiFilter").and_then(opensh_ui::settings::ui_filter_from_key) {
        g.ui_filter = f;
    }
    if let Some(b) = v.get_bool("CrispText") {
        g.crisp_text = b;
    }
    if let Some(b) = v.get_bool("SurfaceDetail") {
        g.surface_detail = b;
    }
    if let Some(r) = word("Reflections").and_then(opensh_ui::settings::reflections_from_key) {
        g.reflections = r;
    }
    if let Some(c) = word("Clouds").and_then(opensh_ui::settings::clouds_from_key) {
        g.clouds = c;
    }
    if let Some(u) = word("Upscaling").and_then(opensh_ui::settings::upscaling_from_key) {
        g.upscaling = u;
    }
    if let Some(b) = v.get_bool("MotionBlur") {
        g.motion_blur = b;
    }
    if let Some(b) = v.get_bool("DistantRain") {
        g.distant_rain = b;
    }
    if let Some(b) = v.get_bool("LingeringFoam") {
        g.lingering_foam = b;
    }
    if let Some(b) = v.get_bool("UnderwaterVisibility") {
        g.underwater_visibility = b;
    }
    if let Some(b) = v.get_bool("HdrOutput") {
        g.hdr = b;
    }
    if let Some(n) = uint("PaperWhite") {
        g.paper_white = n;
    }
    if let Some(b) = v.get_bool("FloodWater") {
        g.flood_water = b;
    }
    if let Some(n) = uint("HullMaps") {
        g.hull_maps = n;
    }
    *g = g.clone().sanitized();
}

/// Applies a `--video` list to `s`: comma-separated `[Video]` keys of the Graphics page
/// (`default` alone or first: the game's defaults). An unknown key or a value the page does
/// not take is an error, so a comparison never runs on settings it did not ask for.
pub fn apply_video(spec: &str, s: &mut Settings) -> Result<()> {
    for item in spec.split(',').map(str::trim).filter(|i| !i.is_empty()) {
        if item.eq_ignore_ascii_case("default") {
            s.video.graphics = GraphicsOptions::default();
            continue;
        }
        let (key, value) = item
            .split_once('=')
            .map(|(k, v)| (k.trim(), v.trim()))
            .with_context(|| format!("--video: `{item}` is not KEY=VALUE"))?;
        let line = Ini::parse(
            format!("[Video]\n{key}={value}\n").as_bytes(),
            Comments::LineOnly,
        );
        read_graphics(&line, &mut s.video.graphics);
        let text = graphics_text(&s.video.graphics);
        let (_, now) = text
            .lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .with_context(|| format!("--video: unknown key `{key}`"))?;
        let same = match (now.parse::<f64>(), value.parse::<f64>()) {
            (Ok(a), Ok(b)) => (a - b).abs() < 0.01,
            _ => now.eq_ignore_ascii_case(value),
        };
        anyhow::ensure!(
            same,
            "--video: `{item}` is not taken (it stays {key}={now})"
        );
    }
    Ok(())
}

/// Whether the switch named `name` is a pack option (its choice is kept per data profile).
fn is_pack_option(name: &str) -> bool {
    Switch::parse(name).is_some_and(|s| s.kind() == SwitchKind::PackOption)
}

/// The `[Fidelity]` section: the profile, the escort doctrine and one line per extra set
/// apart from the profile (`<switch>=1|0`); then one `[Fidelity.<data profile>]` section per
/// data profile with pack options set, the active one's from the overrides (without a
/// known data profile they stay in `[Fidelity]`).
fn fidelity_text(f: &FidelityOptions) -> String {
    let mut out = format!(
        "\n[Fidelity]\nProfile={}\nEscorts={}\n",
        f.profile.key(),
        f.escorts.key()
    );
    let active = f.data_profile.trim();
    let mut packs = f.other_packs.clone();
    for (name, on) in &f.overrides {
        if is_pack_option(name) && !active.is_empty() {
            packs
                .entry(active.to_string())
                .or_default()
                .insert(name.clone(), *on);
        } else {
            out += &format!("{name}={}\n", flag(*on));
        }
    }
    for (profile, set) in packs.iter().filter(|(_, set)| !set.is_empty()) {
        out += &format!("\n[{FIDELITY_PACKS}{profile}]\n");
        for (name, on) in set {
            out += &format!("{name}={}\n", flag(*on));
        }
    }
    out
}

/// The prefix of the per-data-profile pack option sections (`[Fidelity.oae]`).
const FIDELITY_PACKS: &str = "Fidelity.";

/// Reads `[Fidelity]` into `f`: a profile of the earlier three-profile setting
/// (`corrected`) reads as Faithful; an unknown word keeps the value, an unknown switch or
/// value is left out (each logged). Then the pack options of each `[Fidelity.<data
/// profile>]`: the active data profile's ([`FidelityOptions::data_profile`]) join the
/// overrides (over a pack option an older file kept in `[Fidelity]`), the others are kept
/// as read; an extra there is left out (logged).
fn read_fidelity(ini: &Ini, f: &mut FidelityOptions) {
    read_fidelity_main(ini, f);
    for sec in &ini.sections {
        let Some(profile) = sec
            .name
            .get(..FIDELITY_PACKS.len())
            .filter(|p| p.eq_ignore_ascii_case(FIDELITY_PACKS))
            .map(|_| sec.name[FIDELITY_PACKS.len()..].trim().to_ascii_lowercase())
            .filter(|p| !p.is_empty())
        else {
            continue;
        };
        let active = profile.eq_ignore_ascii_case(f.data_profile.trim());
        for (key, value) in sec.pairs() {
            let (key, value) = (key.trim(), value.trim());
            match (Switch::parse(key), opensh_formats::ini::parse_bool(value)) {
                (Some(s), Some(on)) if s.kind() == SwitchKind::PackOption => {
                    let name = s.name().to_string();
                    if active {
                        f.overrides.insert(name, on);
                    } else {
                        f.other_packs
                            .entry(profile.clone())
                            .or_default()
                            .insert(name, on);
                    }
                }
                _ => tracing::warn!(
                    "settings: [{}] `{key}={value}` is no pack option; kept out",
                    sec.name
                ),
            }
        }
    }
}

/// The `[Fidelity]` section itself ([`read_fidelity`]).
fn read_fidelity_main(ini: &Ini, f: &mut FidelityOptions) {
    let Some(sec) = ini.section("Fidelity") else {
        return;
    };
    for (key, value) in sec.pairs() {
        let (key, value) = (key.trim(), value.trim());
        if key.eq_ignore_ascii_case("Profile") {
            if value.eq_ignore_ascii_case("corrected") {
                tracing::info!("settings: fidelity `corrected` is no longer offered; Faithful");
                f.profile = FidelityProfile::Faithful;
            } else {
                match Profile::parse(value) {
                    Some(p) => f.profile = profile_choice(p),
                    None => tracing::warn!("settings: unknown fidelity `{value}` kept out"),
                }
            }
        } else if key.eq_ignore_ascii_case("Escorts") {
            match EscortDoctrine::parse(value) {
                Some(d) => f.escorts = escort_choice(d),
                None => tracing::warn!("settings: unknown escort doctrine `{value}` kept out"),
            }
        } else {
            let on = opensh_formats::ini::parse_bool(value);
            match (Switch::parse(key), on) {
                (Some(s), Some(on)) => {
                    f.overrides.insert(s.name().to_string(), on);
                }
                _ => tracing::warn!("settings: fidelity switch `{key}={value}` kept out"),
            }
        }
    }
}

fn profile_choice(p: Profile) -> FidelityProfile {
    match p {
        Profile::Faithful => FidelityProfile::Faithful,
        Profile::OpenShPlus => FidelityProfile::OpenShPlus,
    }
}

fn escort_choice(d: EscortDoctrine) -> EscortChoice {
    match d {
        EscortDoctrine::Faithful => EscortChoice::Faithful,
        EscortDoctrine::Hard => EscortChoice::Hard,
    }
}

/// The simulation's fidelity setting of the player's choice (what a new mission, patrol or
/// career starts with); a switch name the simulation does not know is left out.
pub fn fidelity(o: &FidelityOptions) -> Fidelity {
    let mut f = Fidelity::new(match o.profile {
        FidelityProfile::Faithful => Profile::Faithful,
        FidelityProfile::OpenShPlus => Profile::OpenShPlus,
    });
    f.escorts = match o.escorts {
        EscortChoice::Faithful => EscortDoctrine::Faithful,
        EscortChoice::Hard => EscortDoctrine::Hard,
    };
    for (name, &on) in &o.overrides {
        if let Some(s) = Switch::parse(name) {
            f.set(s, on);
        }
    }
    f
}

/// Whether the Advanced realism page offers `switch` with the data set's `tuning`: every
/// extra; a pack option only where the active data profile carries its values
/// (`Tuning::offers`).
pub fn offered(switch: Switch, tuning: &opensh_sim::tuning::Tuning) -> bool {
    match switch.kind() {
        SwitchKind::Extra => true,
        SwitchKind::PackOption => tuning.offers(switch),
    }
}

/// The pack options whose lines are in the Advanced realism page's block
/// (`opensh_ui::screens::own::PACK_OPTION_LABELS` and `PACK_OPTION_NOTES`, in this order);
/// every other switch has its lines by its place among the rest of the registry
/// (`SWITCH_LABELS`, `SWITCH_NOTES`).
const PACK_OPTION_LINES: [Switch; 19] = [
    Switch::PackRepairTime,
    Switch::PackRangeRounding,
    Switch::PackSnorkelRule,
    Switch::PackPeriscopeSpeed,
    Switch::PackHydrophoneBlock,
    Switch::PackStormReload,
    Switch::PackFogWarning,
    Switch::PackDieselOverload,
    Switch::PackCollisionDamage,
    Switch::PackOxygen,
    Switch::PackWeatherRules,
    Switch::PackTorpedoLaunchFailure,
    Switch::PackDeckReload,
    Switch::PackSilentDepthCreep,
    Switch::PackElectricFloor,
    Switch::PackRandomStartWeather,
    Switch::PackRandomSensors,
    Switch::PackChargePush,
    Switch::PackWindCutsOrders,
];

/// The menu lines (label, note) of `switch` (see [`PACK_OPTION_LINES`]).
pub fn switch_lines(switch: Switch) -> (u32, u32) {
    use opensh_ui::screens::own::{
        PACK_OPTION_LABELS, PACK_OPTION_NOTES, SWITCH_LABELS, SWITCH_NOTES,
    };
    if let Some(k) = PACK_OPTION_LINES.iter().position(|&s| s == switch) {
        return (PACK_OPTION_LABELS + k as u32, PACK_OPTION_NOTES + k as u32);
    }
    let i = Switch::ALL
        .iter()
        .filter(|s| !PACK_OPTION_LINES.contains(s))
        .position(|&s| s == switch)
        .unwrap_or(0) as u32;
    (SWITCH_LABELS + i, SWITCH_NOTES + i)
}

/// The Advanced realism page's switches with the data set's `tuning` ([`offered`]), in the
/// registry's order, with their lines ([`switch_lines`]) and their default in each profile:
/// an extra's by the profile, a pack option's the data profile's shipped state in both
/// (`Tuning::pack_defaults`).
pub fn fidelity_page(tuning: &opensh_sim::tuning::Tuning) -> FidelityData {
    let shipped = tuning.pack_defaults();
    let switches = Switch::ALL
        .iter()
        .filter(|&&s| offered(s, tuning))
        .map(|&s| {
            let (label, note) = switch_lines(s);
            let pack_option = s.kind() == SwitchKind::PackOption;
            FidelitySwitch {
                name: s.name().to_string(),
                label,
                note,
                pack_option,
                defaults: Profile::ALL.map(|p| {
                    if pack_option {
                        shipped.get(&s).copied().unwrap_or(false)
                    } else {
                        s.kind().default_in(p)
                    }
                }),
            }
        })
        .collect();
    FidelityData { switches }
}

/// The `[Interface]` section of `o` (empty when every entry is at its default, the data's
/// look).
fn interface_text(o: &InterfaceOptions) -> String {
    if *o == InterfaceOptions::default() {
        return String::new();
    }
    format!(
        "\n[Interface]\nHudScale={}\nMenuScale={}\nLogTextSize={}\n",
        o.hud_scale,
        o.menu_scale,
        o.log_text.key()
    )
}

/// Reads `[Interface]` into `o` (what is missing or malformed keeps its value; scales out
/// of range are clamped and rounded to their step).
fn read_interface(ini: &Ini, o: &mut InterfaceOptions) {
    let Some(sec) = ini.section("Interface") else {
        return;
    };
    let percent = |key: &str, into: &mut u32| {
        if let Some(v) = sec.get_i64(key) {
            *into = v.clamp(0, 1000) as u32;
        }
    };
    percent("HudScale", &mut o.hud_scale);
    percent("MenuScale", &mut o.menu_scale);
    if let Some(t) = sec.get("LogTextSize").and_then(TextSize::from_key) {
        o.log_text = t;
    }
    *o = o.sanitized();
}

/// The `[Saves]` section of `o` (empty when every entry is at its default: autosave on,
/// every 6 game hours, 3 kept).
fn saves_text(o: &SaveOptions) -> String {
    if *o == SaveOptions::default() {
        return String::new();
    }
    format!(
        "\n[Saves]\nAutosave={}\nAutosaveHours={}\nAutosaveSlots={}\n",
        flag(o.autosave),
        o.hours,
        o.slots
    )
}

/// Reads `[Saves]` into `o` (what is missing or malformed keeps its value; the hours and
/// slots out of range are clamped).
fn read_saves(ini: &Ini, o: &mut SaveOptions) {
    let Some(sec) = ini.section("Saves") else {
        return;
    };
    if let Some(v) = sec.get_bool("Autosave") {
        o.autosave = v;
    }
    if let Some(v) = sec.get_i64("AutosaveHours") {
        o.hours = v.clamp(0, 1000) as u32;
    }
    if let Some(v) = sec.get_i64("AutosaveSlots") {
        o.slots = v.clamp(0, 1000) as u32;
    }
    *o = o.sanitized();
}

/// The `[Debug]` section of `d` (empty when every entry is at its default).
fn debug_text(d: &DebugOptions) -> String {
    if *d == DebugOptions::default() {
        return String::new();
    }
    let labels = match d.labels {
        DebugLabels::Off => "Off",
        DebugLabels::Compact => "Compact",
        DebugLabels::Detailed => "Detailed",
    };
    format!(
        "\n[Debug]\nEnabled={}\nUnitLabels={labels}\nUnitList={}\nMapReveal={}\nUnitRange={}\n",
        flag(d.enabled),
        flag(d.list),
        flag(d.map_reveal),
        d.range_km
    )
}

/// Reads `[Debug]` into `d` (what is missing or malformed keeps its value).
fn read_debug(ini: &Ini, d: &mut DebugOptions) {
    let Some(sec) = ini.section("Debug") else {
        return;
    };
    let flag = |key: &str, into: &mut bool| {
        if let Some(v) = sec.get_bool(key) {
            *into = v;
        }
    };
    flag("Enabled", &mut d.enabled);
    flag("UnitList", &mut d.list);
    flag("MapReveal", &mut d.map_reveal);
    match sec.get("UnitLabels").map(|v| v.trim().to_ascii_lowercase()) {
        Some(v) if v == "off" || v == "0" => d.labels = DebugLabels::Off,
        Some(v) if v == "compact" || v == "1" => d.labels = DebugLabels::Compact,
        Some(v) if v == "detailed" || v == "2" => d.labels = DebugLabels::Detailed,
        _ => {}
    }
    if let Some(km) = sec.get_i64("UnitRange") {
        d.range_km = km.clamp(1, 500) as u32;
    }
}

/// A window size `1280x720` (also `1280 x 720`); `None` when malformed or zero.
pub fn parse_resolution(text: &str) -> Option<(u32, u32)> {
    let (w, h) = text
        .to_ascii_lowercase()
        .split_once('x')
        .map(|(w, h)| (w.trim().parse::<u32>().ok(), h.trim().parse::<u32>().ok()))?;
    let (w, h) = (w?, h?);
    (w > 0 && h > 0).then_some((w, h))
}

/// `[Spotting]` key of a contact kind.
fn kind_key(k: SpottedKind) -> &'static str {
    match k {
        SpottedKind::Warship => "Warship",
        SpottedKind::Merchant => "Merchant",
        SpottedKind::Submarine => "Submarine",
        SpottedKind::Aircraft => "Aircraft",
        SpottedKind::GroundUnit => "GroundUnit",
    }
}

/// `[Spotting]` value of a default answer.
fn choice_key(c: SpottingChoice) -> &'static str {
    match c {
        SpottingChoice::Engage => "Engage",
        SpottingChoice::Maintain => "Maintain",
        SpottingChoice::Dive => "Dive",
    }
}

/// Settings from file text; what is missing or malformed keeps its value in `defaults`.
pub fn from_text(bytes: &[u8], defaults: Settings) -> Settings {
    let ini = Ini::parse(bytes, Comments::LineOnly);
    let mut s = defaults;
    let text = |sec: &str, key: &str, into: &mut String| {
        if let Some(v) = ini.get(sec, key).map(str::trim).filter(|v| !v.is_empty()) {
            *into = v.to_string();
        }
    };
    let boolean = |sec: &str, key: &str, into: &mut bool| {
        if let Some(v) = ini.section(sec).and_then(|x| x.get_bool(key)) {
            *into = v;
        }
    };
    let volume = |sec: &str, key: &str, into: &mut f32| {
        if let Some(v) = ini.section(sec).and_then(|x| x.get_f64(key))
            && v.is_finite()
        {
            *into = v.clamp(0.0, 1.0) as f32;
        }
    };
    text("Languages", "Text", &mut s.languages.text);
    text("Languages", "Voice", &mut s.languages.voice);
    text("Languages", "Keyboard", &mut s.languages.keyboard);
    boolean("Video", "EventCamera", &mut s.video.event_camera);
    boolean("Video", "FullScreen", &mut s.video.full_screen);
    boolean("Video", "VSync", &mut s.video.vsync);
    boolean("Video", "HighTextures", &mut s.video.high_textures);
    boolean("Video", "CrewLook", &mut s.video.crew_look);
    if let Some(v) = ini
        .section("Video")
        .and_then(|x| x.get_i64("ParticleDensity"))
    {
        s.video.particle_density = v.clamp(0, 100) as u32;
    }
    if let Some(r) = ini.get("Video", "Resolution").and_then(parse_resolution) {
        s.video.resolution = Some(r);
    }
    read_graphics(&ini, &mut s.video.graphics);
    boolean("Maps", "AttackAids", &mut s.maps.attack_aids);
    boolean("Replays", "Record", &mut s.replays.record);
    read_interface(&ini, &mut s.interface);
    read_saves(&ini, &mut s.saves);
    read_debug(&ini, &mut s.debug);
    boolean("Sound", "Music", &mut s.audio.music);
    volume("Sound", "General", &mut s.audio.general);
    volume("Sound", "MusicVolume", &mut s.audio.music_volume);
    volume("Sound", "Effects", &mut s.audio.fx);
    volume("Sound", "Speech", &mut s.audio.speech);
    for (i, k) in KEYS.iter().enumerate() {
        boolean("Realism", k, &mut s.realism[i]);
    }
    read_fidelity(&ini, &mut s.fidelity);
    if let Some(p) = ini.section("Profile") {
        s.profile.rank = p.get("Rank").unwrap_or("").trim().to_string();
        // An empty name (files written before profiles) keeps the default profile.
        text("Profile", "Name", &mut s.profile.name);
        s.profile.names = p
            .get("Names")
            .unwrap_or("")
            .split('|')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .collect();
        // Files written before the list: the current name is the only profile.
        if s.profile.names.is_empty() && !s.profile.name.is_empty() {
            s.profile.names.push(s.profile.name.clone());
        }
    }
    if let Some(a) = ini.section("Academy") {
        for (name, v) in a.pairs() {
            let name = name.trim();
            if !name.is_empty() {
                s.academy.0.insert(
                    name.to_string(),
                    opensh_ui::screens::academy::Certificate::from_value(v),
                );
            }
        }
    }
    s.mod_options = mod_selection_of(&ini);
    for k in SpottedKind::ALL {
        if let Some(v) = ini.get("Spotting", kind_key(k)).map(str::trim) {
            let c = SpottingChoice::ALL
                .into_iter()
                .find(|&c| choice_key(c).eq_ignore_ascii_case(v));
            s.spotting.set(k, c);
        }
    }
    s
}

/// The `[ModOptions]` key prefix of a data profile's layer order (`Order.gwx`).
const ORDER_KEY: &str = "Order.";
/// The `[ModOptions]` key prefix of a named mod set (`Set.<name>`).
const SET_KEY: &str = "Set.";

/// `key` without `prefix` (any case), when it starts with it.
fn strip_prefix_any_case<'k>(key: &'k str, prefix: &str) -> Option<&'k str> {
    let head = key.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| key[prefix.len()..].trim())
}

/// The option names of a `|`-separated list (blanks dropped).
fn mod_names(v: &str) -> Vec<String> {
    v.split('|')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .collect()
}

/// The `[ModOptions]` section: the folder, the chosen optional mods and the layer order per
/// data profile, and the named mod sets.
fn mod_selection_of(ini: &Ini) -> ModSelection {
    let mut m = ModSelection::default();
    let Some(sec) = ini.section("ModOptions") else {
        return m;
    };
    for (k, v) in sec.pairs() {
        let (k, v) = (k.trim(), v.trim());
        if k.eq_ignore_ascii_case("Folder") {
            m.folder = (!v.is_empty()).then(|| v.to_string());
        } else if let Some(profile) = strip_prefix_any_case(k, ORDER_KEY) {
            let names = mod_names(v);
            if !profile.is_empty() && !names.is_empty() {
                m.order.insert(profile.to_ascii_lowercase(), names);
            }
        } else if let Some(name) = strip_prefix_any_case(k, SET_KEY) {
            let mut parts = v.splitn(3, ';');
            let profile = parts.next().unwrap_or("").trim().to_ascii_lowercase();
            let chosen = mod_names(parts.next().unwrap_or(""));
            let order = mod_names(parts.next().unwrap_or(""));
            if !name.is_empty() && !profile.is_empty() {
                m.sets.push(opensh_ui::settings::ModSet {
                    name: name.to_string(),
                    profile,
                    chosen,
                    order,
                });
            }
        } else if !k.is_empty() {
            let names = mod_names(v);
            if !names.is_empty() {
                m.chosen.insert(k.to_ascii_lowercase(), names);
            }
        }
    }
    m
}

/// The optional-mod choice of the settings file at `path` (empty when there is none), read
/// before the data is laid out (`crate::session::open_data`).
pub fn mod_selection(path: Option<&Path>) -> ModSelection {
    path.and_then(|p| std::fs::read(p).ok())
        .map(|b| mod_selection_of(&Ini::parse(&b, Comments::LineOnly)))
        .unwrap_or_default()
}

/// The sound bus volumes for the settings (`documentation/audio/mixing-rules.md`: General → master,
/// Music → music, FX → effects and ambience, Speech → speech; music off → 0).
pub fn audio_options(s: &Settings) -> opensh_gamesound::audio::AudioOptions {
    let a = &s.audio;
    let v = |x: f32| x.clamp(0.0, 1.0);
    opensh_gamesound::audio::AudioOptions {
        master: v(a.general),
        effects: v(a.fx),
        ambience: v(a.fx),
        speech: v(a.speech),
        music: if a.music { v(a.music_volume) } else { 0.0 },
    }
}

#[cfg(test)]
mod tests;
