//! The settings the front-end option pages edit (Options, Sound settings, Video settings,
//! Difficulty settings). Plain
//! data: the game applies them (renderer, audio buses, simulation realism) and stores
//! them; the screens only read and write this struct.
//!
//! The realism switches are those of `data/Cfg/GameplaySettings.cfg` in the order the
//! simulation reads them (`opensh_sim::realism::KEYS`); the game hands the data set's
//! presets and weights over as a [`RealismModel`] (this crate does not depend on the
//! simulation).

/// Number of realism switches (`GameplaySettings.cfg`, `opensh_sim::realism::KEYS`).
pub const REALISM_OPTIONS: usize = 17;

/// Menu string id of the first realism option label (`2310 + k`), in switch order.
pub const REALISM_LABEL: u32 = 2310;
/// Menu string id of the first realism option description (`2340 + k`).
pub const REALISM_HELP: u32 = 2340;

/// The realism presets and weights of a data set, in switch order. Fill it from
/// `opensh_sim::realism::RealismSettings` (`presets[i].flags()`, `weights`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RealismModel {
    /// Easy, Normal, Hard, Realistic.
    pub presets: [[bool; REALISM_OPTIONS]; 4],
    /// Percent per switch; the realism percentage is the sum over the switches that are on.
    pub weights: [u32; REALISM_OPTIONS],
}

impl Default for RealismModel {
    /// No presets and no weights (every percentage 0) until the game provides the data.
    fn default() -> Self {
        RealismModel {
            presets: [[false; REALISM_OPTIONS]; 4],
            weights: [0; REALISM_OPTIONS],
        }
    }
}

/// A realism preset button of the difficulty page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// EASY.
    Easy = 0,
    /// NORMAL (the default).
    Normal = 1,
    /// HARD.
    Hard = 2,
    /// REALISTIC.
    Realistic = 3,
}

impl RealismModel {
    /// The percentage the menus show for a set of switches.
    pub fn percentage(&self, switches: &[bool; REALISM_OPTIONS]) -> u32 {
        switches
            .iter()
            .zip(&self.weights)
            .filter(|(on, _)| **on)
            .map(|(_, w)| w)
            .sum()
    }

    /// A preset's switches.
    pub fn preset(&self, p: Preset) -> [bool; REALISM_OPTIONS] {
        self.presets[p as usize]
    }
}

/// Languages, as menu file codes (`en`, `de`, `fr`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Languages {
    /// Menu texts (`data/Menu/<code>_menu.txt`).
    pub text: String,
    /// Speech.
    pub voice: String,
    /// Keyboard layout.
    pub keyboard: String,
}

impl Default for Languages {
    fn default() -> Self {
        Languages {
            text: "en".into(),
            voice: "en".into(),
            keyboard: "en".into(),
        }
    }
}

/// The language codes in the data's order, with the menu strings of their names
/// (`English; voices` ... in the string table: 1871+, 1881+, 1901+); the selectors offer
/// those the set has (`opensh_formats::language`).
pub const LANGUAGE_CODES: [&str; 3] = opensh_formats::language::CODES;

/// Video settings page.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoSettings {
    /// Event camera (picture-in-picture of events).
    pub event_camera: bool,
    /// Full screen.
    pub full_screen: bool,
    /// "Synchronized" (our reading: vertical sync).
    pub vsync: bool,
    /// Texture quality high.
    pub high_textures: bool,
    /// Particle density 0..=100.
    pub particle_density: u32,
    /// The window's size in pixels, or the exclusive full-screen mode's (OpenSH's own
    /// setting, `[Video] Resolution`; `None`: the command line's size; `--width`/`--height`
    /// given on the command line win at start).
    pub resolution: Option<(u32, u32)>,
    /// OpenSH's own graphics options (the Graphics page, [`crate::screens::graphics`]).
    pub graphics: GraphicsOptions,
    /// "Crew look at you" (OpenSH's own view setting, `[Video] CrewLook`; on by default):
    /// the crew's eyes turn to the view and a man looked at turns to it where his graph
    /// says so. Presentation only; not a game rule.
    pub crew_look: bool,
}

impl Default for VideoSettings {
    /// The observed state (event camera, full screen and high textures on, vsync off,
    /// particle density 100); the crew looking at the view on.
    fn default() -> Self {
        VideoSettings {
            event_camera: true,
            full_screen: true,
            vsync: false,
            high_textures: true,
            particle_density: 100,
            resolution: None,
            graphics: GraphicsOptions::default(),
            crew_look: true,
        }
    }
}

/// Full screen without a frame over the desktop, or the display switched to the chosen
/// resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FullScreenMode {
    /// A borderless window the size of the monitor (the desktop's resolution).
    #[default]
    Borderless,
    /// Exclusive full screen in [`VideoSettings::resolution`] (the monitor's nearest mode).
    Exclusive,
}

/// Anti-aliasing: none, a post pass, or multisampling of the 3D passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AntiAliasing {
    /// None.
    Off,
    /// FXAA on the finished image (cheap; also smooths texture and foliage edges).
    Fxaa,
    /// Temporal anti-aliasing (jittered frames and a history; smooths every edge, the
    /// textures and the foliage alike).
    Taa,
    /// MSAA with 2 samples.
    Msaa2,
    /// MSAA with 4 samples (the default).
    #[default]
    Msaa4,
    /// MSAA with 8 samples.
    Msaa8,
}

impl AntiAliasing {
    /// Every choice, in the page's order.
    pub const ALL: [AntiAliasing; 6] = [
        AntiAliasing::Off,
        AntiAliasing::Fxaa,
        AntiAliasing::Taa,
        AntiAliasing::Msaa2,
        AntiAliasing::Msaa4,
        AntiAliasing::Msaa8,
    ];

    /// MSAA samples per pixel (1 without MSAA).
    pub fn samples(self) -> u32 {
        match self {
            AntiAliasing::Off | AntiAliasing::Fxaa | AntiAliasing::Taa => 1,
            AntiAliasing::Msaa2 => 2,
            AntiAliasing::Msaa4 => 4,
            AntiAliasing::Msaa8 => 8,
        }
    }

    /// The settings file's word (`Off`, `FXAA`, `MSAA2` ...).
    pub fn key(self) -> &'static str {
        match self {
            AntiAliasing::Off => "Off",
            AntiAliasing::Fxaa => "FXAA",
            AntiAliasing::Taa => "TAA",
            AntiAliasing::Msaa2 => "MSAA2",
            AntiAliasing::Msaa4 => "MSAA4",
            AntiAliasing::Msaa8 => "MSAA8",
        }
    }

    /// The choice for a settings file word (any case).
    pub fn from_key(key: &str) -> Option<AntiAliasing> {
        Self::ALL
            .into_iter()
            .find(|a| a.key().eq_ignore_ascii_case(key.trim()))
    }
}

/// Sun shadow quality.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShadowQuality {
    /// No sun shadows.
    Off,
    /// Small maps, a short distance.
    Low,
    /// Medium maps and distance.
    Medium,
    /// The renderer's full cascades (the default).
    #[default]
    High,
}

impl ShadowQuality {
    /// Every choice, in the page's order.
    pub const ALL: [ShadowQuality; 4] = [
        ShadowQuality::Off,
        ShadowQuality::Low,
        ShadowQuality::Medium,
        ShadowQuality::High,
    ];

    /// The settings file's and the page's word.
    pub fn key(self) -> &'static str {
        match self {
            ShadowQuality::Off => "Off",
            ShadowQuality::Low => "Low",
            ShadowQuality::Medium => "Medium",
            ShadowQuality::High => "High",
        }
    }

    /// The choice for a settings file word (any case).
    pub fn from_key(key: &str) -> Option<ShadowQuality> {
        Self::ALL
            .into_iter()
            .find(|q| q.key().eq_ignore_ascii_case(key.trim()))
    }
}

/// Field of view of the outside cameras, degrees vertical: default, limits.
pub const FOV_DEFAULT: u32 = 50;
/// Narrowest outside field of view (degrees vertical).
pub const FOV_MIN: u32 = 30;
/// Widest outside field of view (degrees vertical).
pub const FOV_MAX: u32 = 90;
/// Render scale limits in percent of the output size per axis.
pub const RENDER_SCALE_RANGE: (u32, u32) = (50, 200);
/// Display gamma limits.
pub const GAMMA_RANGE: (f32, f32) = (0.5, 2.0);
/// Sharpening of the 3D image at most, percent.
pub const SHARPEN_MAX: u32 = 100;

/// The interface images' magnifying filter (`documentation/rendering/ui-scaling.md`).
pub use opensh_gfx::options::UiFilter;

/// The settings file's word for an interface filter (`Smooth`, `Edges`, `Pixels`).
pub fn ui_filter_key(f: UiFilter) -> &'static str {
    match f {
        UiFilter::Smooth => "Smooth",
        UiFilter::Edges => "Edges",
        UiFilter::Pixels => "Pixels",
    }
}

/// The interface filter for a settings file word (any case).
pub fn ui_filter_from_key(word: &str) -> Option<UiFilter> {
    [UiFilter::Smooth, UiFilter::Edges, UiFilter::Pixels]
        .into_iter()
        .find(|f| ui_filter_key(*f).eq_ignore_ascii_case(word))
}

/// Reflections of hulls and the coast in the sea (`documentation/rendering/reflections.md`).
pub use opensh_gfx::options::Reflections;

/// Temporal upscaling (`documentation/rendering/temporal.md`).
pub use opensh_gfx::options::Upscaling;

/// The weather's clouds: off, the flat deck or the volumetric layer
/// (`documentation/rendering/clouds.md`).
pub use opensh_gfx::options::CloudQuality;

/// Every clouds choice, in the page's order.
pub const CLOUDS: [CloudQuality; 3] = [
    CloudQuality::Off,
    CloudQuality::Flat,
    CloudQuality::Volumetric,
];

/// The settings file's word for a clouds quality (`Off`, `Flat`, `Volumetric`).
pub fn clouds_key(c: CloudQuality) -> &'static str {
    match c {
        CloudQuality::Off => "Off",
        CloudQuality::Flat => "Flat",
        CloudQuality::Volumetric => "Volumetric",
    }
}

/// The clouds quality for a settings file word (any case).
pub fn clouds_from_key(word: &str) -> Option<CloudQuality> {
    CLOUDS
        .into_iter()
        .find(|c| clouds_key(*c).eq_ignore_ascii_case(word.trim()))
}

/// Every upscaling choice, in the page's order.
pub const UPSCALING: [Upscaling; 4] = [
    Upscaling::Off,
    Upscaling::Quality,
    Upscaling::Balanced,
    Upscaling::Performance,
];

/// The settings file's word for an upscaling mode (`Off`, `Quality`, `Balanced`,
/// `Performance`).
pub fn upscaling_key(u: Upscaling) -> &'static str {
    match u {
        Upscaling::Off => "Off",
        Upscaling::Quality => "Quality",
        Upscaling::Balanced => "Balanced",
        Upscaling::Performance => "Performance",
    }
}

/// The upscaling mode for a settings file word (any case).
pub fn upscaling_from_key(word: &str) -> Option<Upscaling> {
    UPSCALING
        .into_iter()
        .find(|u| upscaling_key(*u).eq_ignore_ascii_case(word.trim()))
}

/// Paper white of an HDR display in nits: default and limits.
pub const PAPER_WHITE_DEFAULT: u32 = 200;
/// Paper white limits (nits).
pub const PAPER_WHITE_RANGE: (u32, u32) = (80, 500);
/// Hull maps: the default and the most (the renderer's `hullwater::DEFAULT_MAPS` and
/// `MAX_MAPS`); 1 is the nearest hull's alone, as the original.
pub const HULL_MAPS_DEFAULT: u32 = 4;
pub const HULL_MAPS_MAX: u32 = 8;

/// The settings file's word for a reflection quality (`Off`, `Low`, `High`).
pub fn reflections_key(r: Reflections) -> &'static str {
    match r {
        Reflections::Off => "Off",
        Reflections::Low => "Low",
        Reflections::High => "High",
    }
}

/// The reflection quality for a settings file word (any case).
pub fn reflections_from_key(word: &str) -> Option<Reflections> {
    [Reflections::Off, Reflections::Low, Reflections::High]
        .into_iter()
        .find(|r| reflections_key(*r).eq_ignore_ascii_case(word.trim()))
}

/// OpenSH's own graphics options (ours: graphics settings do not follow the original's;
/// the assets always load at full quality, so there is no texture option). Saved in
/// `[Video]` beside the original page's switches; full screen and vertical sync are the
/// original page's `full_screen` and `vsync`, refined here.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphicsOptions {
    /// What full screen means.
    pub full_screen_mode: FullScreenMode,
    /// With vertical sync on: adaptive (late frames shown at once, no stall), where the
    /// display allows.
    pub adaptive_vsync: bool,
    /// Frames per second at most (0 = no cap).
    pub frame_cap: u32,
    /// The 3D image's size in percent of the window per axis (the interface stays sharp).
    pub render_scale: u32,
    /// Display gamma (1 = as rendered; above 1 brighter dark tones).
    pub gamma: f32,
    /// Anti-aliasing.
    pub anti_aliasing: AntiAliasing,
    /// Anisotropic filtering of the models' textures: 1 (off), 2, 4, 8, 16.
    pub anisotropy: u32,
    /// Sun shadows.
    pub shadows: ShadowQuality,
    /// Glare around bright light.
    pub bloom: bool,
    /// Field of view of the outside cameras (free, orbit, ship), degrees vertical; the
    /// optics and the rooms keep the data's.
    pub fov: u32,
    /// Contrast-adaptive sharpening of the 3D image, percent (0 = off).
    pub sharpen: u32,
    /// How the interface's images are magnified.
    pub ui_filter: UiFilter,
    /// Crisp text: the interface fonts magnified with sharp edges.
    pub crisp_text: bool,
    /// Surface detail: relief from the models' textures close up.
    pub surface_detail: bool,
    /// Flood water in the rooms: the compartment's water drawn, lamps flickering as it
    /// reaches them (an enhancement beyond the original; `documentation/rendering/interiors.md`).
    pub flood_water: bool,
    /// Reflections of hulls, buildings and the coast in the sea.
    pub reflections: Reflections,
    /// The weather's clouds.
    pub clouds: CloudQuality,
    /// Temporal upscaling (replaces the render scale).
    pub upscaling: Upscaling,
    /// Motion blur of the camera and moving objects (a taste option).
    pub motion_blur: bool,
    /// Foam left on the sea after crests, wakes, splashes and sinkings (an enhancement
    /// beyond the original; on by default).
    pub lingering_foam: bool,
    /// Lift very dark water in the external orbit view.
    pub underwater_visibility: bool,
    /// How many of the hulls nearest the camera raise their own bow and stern waves in the
    /// sea, 1 ..= [`HULL_MAPS_MAX`] (more than 1: an enhancement beyond the original).
    pub hull_maps: u32,
    /// HDR output where the display offers it.
    pub hdr: bool,
    /// HDR paper white in nits (the interface's and the standard range's white).
    pub paper_white: u32,
}

impl Default for GraphicsOptions {
    fn default() -> Self {
        GraphicsOptions {
            full_screen_mode: FullScreenMode::Borderless,
            adaptive_vsync: false,
            frame_cap: 0,
            render_scale: 100,
            gamma: 1.0,
            anti_aliasing: AntiAliasing::Msaa4,
            anisotropy: 16,
            shadows: ShadowQuality::High,
            bloom: true,
            fov: FOV_DEFAULT,
            sharpen: 0,
            // Edges and crisp text: the same art, cleaner lines and letters on large
            // screens, no dearer than Smooth (`documentation/rendering/ui-scaling.md`).
            ui_filter: UiFilter::Edges,
            crisp_text: true,
            surface_detail: false,
            flood_water: true,
            // Full size: the pass costs a few hundredths of a millisecond on a current GPU
            // (`documentation/rendering/reflections.md`, "Cost").
            reflections: Reflections::High,
            clouds: CloudQuality::default(),
            upscaling: Upscaling::Off,
            motion_blur: false,
            lingering_foam: true,
            underwater_visibility: false,
            hull_maps: HULL_MAPS_DEFAULT,
            hdr: false,
            paper_white: PAPER_WHITE_DEFAULT,
        }
    }
}

impl GraphicsOptions {
    /// The options in range: scale, gamma, field of view clamped, anisotropy a power of two
    /// in 1..=16, a frame cap of 0 or 10..=1000, sharpening at most [`SHARPEN_MAX`], paper
    /// white within [`PAPER_WHITE_RANGE`], hull maps within 1 ..= [`HULL_MAPS_MAX`].
    pub fn sanitized(mut self) -> Self {
        let (lo, hi) = RENDER_SCALE_RANGE;
        self.render_scale = self.render_scale.clamp(lo, hi);
        self.gamma = if self.gamma.is_finite() {
            self.gamma.clamp(GAMMA_RANGE.0, GAMMA_RANGE.1)
        } else {
            1.0
        };
        self.fov = self.fov.clamp(FOV_MIN, FOV_MAX);
        let a = self.anisotropy.clamp(1, 16);
        self.anisotropy = 1 << (31 - a.leading_zeros());
        if self.frame_cap != 0 {
            self.frame_cap = self.frame_cap.clamp(10, 1000);
        }
        self.sharpen = self.sharpen.min(SHARPEN_MAX);
        self.paper_white = self
            .paper_white
            .clamp(PAPER_WHITE_RANGE.0, PAPER_WHITE_RANGE.1);
        self.hull_maps = self.hull_maps.clamp(1, HULL_MAPS_MAX);
        self
    }
}

/// Sound settings page. Volumes are fractions 0..=1 of full level (shown as dB, 0 dB =
/// full; the observed defaults are all 0 dB).
#[derive(Debug, Clone, PartialEq)]
pub struct AudioSettings {
    /// Music on.
    pub music: bool,
    /// General (master) volume.
    pub general: f32,
    /// Music volume.
    pub music_volume: f32,
    /// Effects volume.
    pub fx: f32,
    /// Speech volume.
    pub speech: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        AudioSettings {
            music: true,
            general: 1.0,
            music_volume: 1.0,
            fx: 1.0,
            speech: 1.0,
        }
    }
}

impl AudioSettings {
    /// A volume fraction in whole decibels as the page shows it (`0db` at full level;
    /// -60 dB stands for silence; ours).
    pub fn db(fraction: f32) -> i32 {
        if fraction <= 0.001 {
            -60
        } else {
            (20.0 * fraction.log10()).round().max(-60.0) as i32
        }
    }
}

/// The player's profile: the line of the top bar and the profiles list (observed PROFILES
/// page: a list of names, delete, a new name with Accept).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Profile {
    /// Rank (shown before the name; empty: the data's first rank).
    pub rank: String,
    /// Name of the current profile.
    pub name: String,
    /// The profiles' names, in the order they were made.
    pub names: Vec<String>,
}

/// The name of a new profile folder in the original (observed: "Player").
pub const DEFAULT_PROFILE: &str = "Player";

/// Everything the option pages edit.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    /// Languages.
    pub languages: Languages,
    /// Video.
    pub video: VideoSettings,
    /// Sound.
    pub audio: AudioSettings,
    /// Realism switches in `GameplaySettings.cfg` order.
    pub realism: [bool; REALISM_OPTIONS],
    /// Top-bar profile.
    pub profile: Profile,
    /// The contact dialog's default answers ("Set as default action").
    pub spotting: SpottingDefaults,
    /// The academy certificates by profile.
    pub academy: crate::screens::academy::AcademyRecords,
    /// OpenSH's map options (`[Maps]`).
    pub maps: MapOptions,
    /// OpenSH's replay options (`[Replays]`).
    pub replays: ReplayOptions,
    /// OpenSH's debug views (`[Debug]`).
    pub debug: DebugOptions,
    /// The chosen optional mods (`[ModOptions]`, the mod options page).
    pub mod_options: ModSelection,
    /// The fidelity setting new games start with (`[Fidelity]`, the game rules page).
    pub fidelity: FidelityOptions,
}

/// The fidelity profile the player chooses (the simulation's `fidelity::Profile`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FidelityProfile {
    /// The intended behaviour and numbers, without OpenSH's own extras (the default).
    #[default]
    Faithful,
    /// Faithful with OpenSH's own extras on.
    OpenShPlus,
}

impl FidelityProfile {
    /// Both profiles, from the most faithful.
    pub const ALL: [FidelityProfile; 2] = [FidelityProfile::Faithful, FidelityProfile::OpenShPlus];

    /// The settings file's and the simulation's word (`faithful`, `opensh+`).
    pub fn key(self) -> &'static str {
        match self {
            FidelityProfile::Faithful => "faithful",
            FidelityProfile::OpenShPlus => "opensh+",
        }
    }
}

/// How escorts hunt the boat (the simulation's `fidelity::EscortDoctrine`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EscortChoice {
    /// The intended hunt (the default).
    #[default]
    Faithful,
    /// A harder hunt (OpenSH's own).
    Hard,
}

impl EscortChoice {
    /// Both doctrines.
    pub const ALL: [EscortChoice; 2] = [EscortChoice::Faithful, EscortChoice::Hard];

    /// The settings file's and the simulation's word (`faithful`, `hard`).
    pub fn key(self) -> &'static str {
        match self {
            EscortChoice::Faithful => "faithful",
            EscortChoice::Hard => "hard",
        }
    }
}

/// The fidelity setting the player chooses (`[Fidelity]` of the settings file; the game
/// rules page, [`crate::screens::fidelity`]): the profile, the escort doctrine and the
/// switches set apart from the profile. New missions, patrols and careers start with it; a
/// loaded save or replay keeps its own.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FidelityOptions {
    /// The profile whose defaults the switches take.
    pub profile: FidelityProfile,
    /// How escorts hunt.
    pub escorts: EscortChoice,
    /// Switches set apart from the profile (OpenSH's extras and the data set's pack
    /// options), by the switch's name (`charge_deafening`).
    pub overrides: std::collections::BTreeMap<String, bool>,
}

/// The chosen optional mods (`[ModOptions]` of the settings file; the mod options page,
/// [`crate::screens::mod_options`]), applied as mod layers at the next start.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModSelection {
    /// The folder of optional-mod folders (`Folder=`; `None`: the profile's folder inside
    /// the data root).
    pub folder: Option<String>,
    /// The chosen options' names by data profile id (`gwx=A|B`), bottom layer first.
    pub chosen: std::collections::BTreeMap<String, Vec<String>>,
}

/// OpenSH's own replay options (`[Replays]` of the settings file; the graphics page's
/// "Record replays" row, [`crate::screens::graphics::Row::RecordReplays`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReplayOptions {
    /// Record every game the window plays as a replay (`Record`, off by default;
    /// `documentation/game/replays.md`).
    pub record: bool,
}

/// How much the units' debug labels say (`[Debug] UnitLabels`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DebugLabels {
    /// No labels.
    #[default]
    Off,
    /// Who, and what it does.
    Compact,
    /// Every line.
    Detailed,
}

/// OpenSH's own debug views (`[Debug]` of the settings file, no page edits them;
/// `documentation/game/debug.md`): the units' labels in the 3D views, the unit list and the
/// map reveal. All off by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebugOptions {
    /// The debug keys work without `--debug` (`Enabled`, off by default); the other
    /// entries take effect only then.
    pub enabled: bool,
    /// The labels at the start of a game (`UnitLabels` = `Off`, `Compact`, `Detailed`).
    pub labels: DebugLabels,
    /// The unit list at the start of a game (`UnitList` 0/1).
    pub list: bool,
    /// The map reveal at the start of a game (`MapReveal` 0/1).
    pub map_reveal: bool,
    /// The labels' and the list's range in km (`UnitRange`, 1..=500; default 20).
    pub range_km: u32,
}

impl Default for DebugOptions {
    fn default() -> Self {
        Self {
            enabled: false,
            labels: DebugLabels::Off,
            list: false,
            map_reveal: false,
            range_km: 20,
        }
    }
}

/// OpenSH's own map options (`[Maps]` of the settings file; no page edits them yet).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MapOptions {
    /// The attack map's plotting aids, which the original does not draw: range rings and
    /// bearing fan, the TDC's bearing line and target, the solution paths with the hit
    /// cross and its gyro/run text, the torpedoes' run times and paths ahead, the heading
    /// line and the contacts' labels (`AttackAids`, off by default).
    pub attack_aids: bool,
}

/// The contact dialog's default answer per kind (`None`: ask;
/// [`crate::hud::spotting`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpottingDefaults(pub [Option<crate::hud::SpottingChoice>; 5]);

impl SpottingDefaults {
    /// The default for a kind.
    pub fn get(&self, kind: crate::hud::SpottedKind) -> Option<crate::hud::SpottingChoice> {
        self.0[kind.index()]
    }

    /// Sets (or clears) the default for a kind.
    pub fn set(
        &mut self,
        kind: crate::hud::SpottedKind,
        choice: Option<crate::hud::SpottingChoice>,
    ) {
        self.0[kind.index()] = choice;
    }
}

impl Settings {
    /// Settings with the realism of the data's Normal preset.
    pub fn with_realism(model: &RealismModel) -> Settings {
        Settings {
            realism: model.preset(Preset::Normal),
            ..Settings::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_and_db() {
        let mut m = RealismModel::default();
        m.weights[0] = 5;
        m.weights[3] = 6;
        m.presets[1][0] = true;
        let s = Settings::with_realism(&m);
        assert_eq!(m.percentage(&s.realism), 5);
        assert_eq!(m.percentage(&[true; REALISM_OPTIONS]), 11);
        assert_eq!(AudioSettings::db(1.0), 0);
        assert_eq!(AudioSettings::db(0.5), -6);
        assert_eq!(AudioSettings::db(0.0), -60);
    }
}
