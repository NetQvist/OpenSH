//! Command-line arguments (`documentation/game/running.md`, "Running").

use std::path::PathBuf;

use clap::Parser;
use opensh_render::BackendChoice;
use opensh_sim::fidelity::{EscortDoctrine, Fidelity, Profile, SwitchSetting};
use opensh_sim::realism::{KEYS, Preset, Realism, RealismSettings};

/// `--view`'s default: the external camera (headless, or without the original's HUD).
pub const DEFAULT_VIEW: &str = "external";

/// OpenSH: plays the vertical slice in a window, or runs it headless.
#[derive(Debug, Clone, Parser)]
#[command(about = "OpenSH: play a mission in a window, or run it headless")]
pub struct Args {
    /// Data root(s) (the folder containing `data/`); later ones overlay earlier ones.
    /// Defaults to `OPENSH_DATA`.
    #[arg(long)]
    pub data: Vec<PathBuf>,
    /// Mod layer over the data (a folder laid out like a root, `<layer>/data/...`);
    /// repeatable, later layers win. Defaults to `OPENSH_MODS` when neither `--data` nor
    /// `--mod` is given.
    #[arg(long = "mod")]
    pub mods: Vec<PathBuf>,
    /// Data profile: `stock`, `oae` or `gwx` (default: `OPENSH_PROFILE`, else detected
    /// from the data).
    #[arg(long)]
    pub profile: Option<String>,
    /// Mission to play (virtual path of a `.mis` file). Default: the built-in slice scenario.
    #[arg(long)]
    pub mission: Option<String>,
    /// Built-in scenario when no mission is given: `slice` (the boat and a merchant, the
    /// default of headless runs), `escort` (the slice plus an escort that hunts the boat
    /// with sonar and depth charges) or `air` (the slice plus a patrol aircraft with depth
    /// charges coming in on the surfaced boat).
    #[arg(long, conflicts_with = "mission")]
    pub scenario: Option<String>,
    /// Window: start in the main menu (the default when no mission, scenario or campaign
    /// is given).
    #[arg(long, conflicts_with_all = ["mission", "scenario", "campaign"])]
    pub menu: bool,
    /// Headless: drive the menus first, e.g. "click:4; click:1941; click:0x66000002"
    /// (`documentation/game/front-end.md`, "Front end"); a launched mission then runs for
    /// `--seconds`/`--ticks`.
    #[arg(long, conflicts_with_all = ["mission", "scenario", "campaign"])]
    pub menu_script: Option<String>,
    /// User settings file (default: `OPENSH_CONFIG`, else the user's configuration
    /// folder; headless runs read one only when given here).
    #[arg(long)]
    pub config: Option<PathBuf>,
    /// Campaign patrol: the boat at `--at` on `--date` among the campaign's traffic
    /// (`documentation/game/patrols.md`, "Campaign patrol").
    #[arg(long, conflicts_with = "mission")]
    pub campaign: bool,
    /// Campaign start, UTC: `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM`.
    #[arg(long, default_value = "1941-06-01T12:00", requires = "campaign")]
    pub date: String,
    /// Campaign start position: `<lat>N|S,<lon>E|W` (e.g. `47.5N,5W`) or signed degrees.
    #[arg(long, default_value = "47.5N,5W", requires = "campaign")]
    pub at: String,
    /// Campaign boat class (a unit folder name, e.g. `SSTypeVIIC`).
    #[arg(long, default_value = "SSTypeVIIC", requires = "campaign")]
    pub boat: String,
    /// Campaign traffic radius around the boat, km.
    #[arg(long, default_value_t = 200.0, requires = "campaign")]
    pub radius_km: f64,
    /// Draw the debug marker poles over submerged boats and running torpedoes (window:
    /// Shift+F12 toggles them).
    #[arg(long)]
    pub markers: bool,
    /// Window: allow the debug panel of weather and time (Ctrl+F9 opens it;
    /// `documentation/game/debug-panel.md`) and the units' debug views (Ctrl+F10,
    /// Ctrl+Shift+F10, Ctrl+Shift+F9; `documentation/game/debug.md`).
    #[arg(long)]
    pub debug: bool,
    /// Headless: the units' debug labels over the `--screenshot` (`compact` or
    /// `detailed`; `documentation/game/debug.md`).
    #[arg(long)]
    pub unit_labels: Option<String>,
    /// Headless: the unit list over the `--screenshot`.
    #[arg(long)]
    pub unit_list: bool,
    /// Headless: the map reveal on a map station's `--screenshot`; with a unit number
    /// (`--map-reveal 3`) the mouse is on that unit (its state and sensor ranges show).
    #[arg(long, num_args = 0..=1, default_missing_value = "")]
    pub map_reveal: Option<String>,
    /// Headless: the range of the units' debug labels and list (km).
    #[arg(long, default_value_t = 20.0)]
    pub unit_range_km: f64,
    /// Seed for all simulation randomness.
    #[arg(long, default_value_t = 1)]
    pub seed: u64,
    /// Play a replay file back (`documentation/game/replays.md`): in the window with free
    /// cameras and time compression and no orders taken; with `--verify` headless at full
    /// speed.
    #[arg(long, conflicts_with_all = ["mission", "scenario", "campaign", "menu", "menu_script", "record"])]
    pub replay: Option<PathBuf>,
    /// With `--replay`: play it headless at full speed and report whether it stays in step
    /// with the recording (the tick of the first difference; exit code 1 when not).
    #[arg(long, requires = "replay")]
    pub verify: bool,
    /// Headless: record the run as a replay into this file (window games record
    /// themselves into the replays folder).
    #[arg(long, conflicts_with = "menu_script")]
    pub record: Option<PathBuf>,
    /// Import a career of the original game from its career folder (the captain's folder
    /// of the original's user data; `documentation/campaign/career-import.md`) into the
    /// careers folder next to the settings file, print what was not carried over, and exit.
    #[arg(long, conflicts_with_all = ["mission", "scenario", "campaign", "menu", "menu_script", "replay", "record"])]
    pub import_career: Option<PathBuf>,
    /// Wind speed in m/s (0–15), overriding the mission's (sea state; a testing aid).
    #[arg(long)]
    pub wind: Option<f64>,
    /// Headless: the wind's direction in compass degrees, overriding the scenario's (a
    /// testing aid; with `--wind`, or alone).
    #[arg(long, allow_negative_numbers = true)]
    pub wind_heading: Option<f64>,
    /// Headless: the fidelity profile, `faithful` (the default) or `opensh+`
    /// (`documentation/simulation/fidelity.md`).
    #[arg(long, value_name = "PROFILE")]
    pub fidelity: Option<Profile>,
    /// Headless: how escorts hunt, `faithful` (the default) or `hard`.
    #[arg(long, visible_alias = "escort-profile", value_name = "DOCTRINE")]
    pub escorts: Option<EscortDoctrine>,
    /// Headless: a fidelity switch on or off whatever the profile says, `<name>=on|off`
    /// (repeatable; `documentation/simulation/fidelity.md` lists the switches).
    #[arg(long = "switch", value_name = "NAME=on|off")]
    pub switches: Vec<SwitchSetting>,
    /// Headless: the realism switches, comma-separated items applied in order: a preset of
    /// the data (`easy`, `normal`, `hard`, `realistic`) or `<Key>=on|off` with a key of the
    /// data's realism presets (e.g. `realistic,DudTorpedoes=off`); the rest from the data's
    /// `normal` preset.
    #[arg(long, value_name = "SPEC")]
    pub realism: Option<String>,
    /// Headless: tunable overrides from this file (`key = value` lines;
    /// `documentation/simulation/tuning.md`, "Tunables"); the window never reads one.
    #[arg(long, value_name = "FILE")]
    pub tune: Option<PathBuf>,
    /// Print the registry of tunables (key, default, bounds, unit, marker, meaning) and exit.
    #[arg(long)]
    pub list_tunables: bool,
    /// Headless: write a typed trace of the run to this file (JSON Lines: a header, unit
    /// samples and events; `documentation/game/running.md`, "Trace").
    #[arg(long, value_name = "FILE")]
    pub trace: Option<PathBuf>,
    /// Headless: the trace's sample interval in simulated seconds (default 0.5).
    #[arg(long, value_name = "SECONDS")]
    pub trace_every: Option<f64>,
    /// Start the scenario at this hour of the day (0–23, the mission's clock) instead of
    /// its own (a testing aid: night scenes, night profiling).
    #[arg(long)]
    pub start_hour: Option<u32>,
    /// Headless: an escort's star shell over the point `<bearing>,<range>` (degrees from
    /// north, metres) from the player's boat at the start (a testing aid for its look).
    #[arg(long)]
    pub star_shell: Option<String>,
    /// Headless: give ship `<unit>` a searchlight at the start (it burns by the usual rule:
    /// in the dark, on a contact the ship holds within reach; a testing aid for its look).
    #[arg(long)]
    pub searchlight: Option<u32>,
    /// Weather changes forced on simulation time, e.g. "t=0:calm; t=600:fog;
    /// t=3600:storm" (presets calm, clear, partly, overcast, fog, rain, storm, or
    /// `fog,clouds,precip,wind[,heading]` levels); the conditions still follow at their
    /// rates (`documentation/game/README.md`, a testing aid).
    #[arg(long)]
    pub weather_at: Option<String>,
    /// Headless: start with a settled weather preset or levels as in --weather-at.
    #[arg(long, conflicts_with = "wind")]
    pub start_weather: Option<String>,
    /// Headless screenshot: show the next lightning flash of the schedule in front of the
    /// camera this many seconds into it (a storm only; `documentation/rendering/storm.md`,
    /// "Lightning"; a testing aid).
    #[arg(long)]
    pub flash_age: Option<f32>,
    /// Headless: simulate this many ticks (20 per second) without a window, then print the
    /// final state (and render `--screenshot` if given).
    #[arg(long)]
    pub ticks: Option<u64>,
    /// Headless: like `--ticks`, in simulated seconds.
    #[arg(long, conflicts_with = "ticks")]
    pub seconds: Option<f64>,
    /// A scenario file (`tools/scenarios/*.scn`; `documentation/game/running.md`, "Scenario
    /// files"): data roots, mission or scenario, length, seed and the script with its
    /// `expect` checks in one text file. Flags on the command line win over the file; a
    /// `--script` is appended to its entries. The run exits 1 if a check fails.
    #[arg(long, value_name = "FILE", conflicts_with_all = ["menu_script", "campaign", "replay"])]
    pub scenario_file: Option<PathBuf>,
    /// Scripted orders, e.g. "t=0:telegraph full; t=5:fire 0", headless and in the window
    /// (on simulation time; see `documentation/game/README.md`).
    #[arg(long)]
    pub script: Option<String>,
    /// Headless: render the final state to this image (.png or .jpg) and exit.
    #[arg(long)]
    pub screenshot: Option<PathBuf>,
    /// Headless, with `--screenshot`: also write the buffers behind the picture (radiance,
    /// depth, normals, bloom, reflection, shadow maps, motion) as images and the frame in
    /// numbers (`frame.json`) into this folder; exit 1 if a buffer holds a NaN, an infinity
    /// or a negative radiance (`documentation/rendering/frame-capture.md`).
    #[arg(long, value_name = "DIR", requires = "screenshot")]
    pub frame_dump: Option<PathBuf>,
    /// Headless: graphics settings for the `--screenshot` over the settings file's, as
    /// comma-separated `[Video]` keys (`AntiAliasing=TAA,Shadows=Off`; `default`: the
    /// game's own defaults). Without it and `--config` a still uses the renderer's.
    #[arg(long, value_name = "KEY=VALUE,...")]
    pub video: Option<String>,
    /// Headless: draw the still's frame this many times before the picture is taken, for
    /// what builds up over frames (default: 32 under temporal anti-aliasing, else 0).
    #[arg(long, value_name = "N")]
    pub settle_frames: Option<u32>,
    /// Headless: write the final state dump to this file instead of stdout.
    #[arg(long)]
    pub dump: Option<PathBuf>,
    /// Headless: also write the dump every N simulated seconds (a time series), not only at
    /// the end.
    #[arg(long, value_name = "SECONDS")]
    pub dump_every: Option<f64>,
    /// Headless: the dump's format: `text` (the state dump with the AI's inner state) or
    /// `json` (one JSON object per sample, JSON Lines).
    #[arg(long, value_enum, default_value_t)]
    pub dump_format: crate::dump::Format,
    /// Headless: after the run, end the mission (the player leaving it, unless the boat
    /// was lost), print its debriefing and render the debriefing page to this image.
    #[arg(long)]
    pub debrief: Option<PathBuf>,
    /// Use OpenSH's interim text HUD instead of the original's HUD and station pages (a
    /// debugging aid).
    #[arg(long)]
    pub overlay_hud: bool,
    /// Draws the player's boat's cut against the sea over the `--screenshot` still (a
    /// diagnostic; `documentation/rendering/hulls-in-water.md`, "The cut"): each slice's
    /// deck along the hull coloured by how far it stands out or lies under, its keel, the
    /// sea along it, the waterline's ends, and a side elevation from stem (left) to stern.
    #[arg(long)]
    pub hull_cut: bool,
    /// Start station of the original HUD (overrides `--view`; without either a mission
    /// starts in the command room, as the original's does): command-room,
    /// attack-periscope, obs-periscope, bridge, uzo, binoculars, nav-map, attack-map, crew,
    /// orders, captains-log, radio-messages, radio-room, deck-gun, flak-gun, free-camera.
    #[arg(long)]
    pub station: Option<String>,
    /// Start camera: external, bridge or periscope.
    #[arg(long, default_value = DEFAULT_VIEW)]
    pub view: String,
    /// First-person view direction relative to the bow in degrees (positive = starboard).
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    pub look: f64,
    /// First-person view elevation in degrees (positive = up).
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    pub look_pitch: f64,
    /// Start with the high magnification (periscope 6x, bridge binoculars).
    #[arg(long)]
    pub zoom: bool,
    /// External camera azimuth in degrees (0 = south of the unit looking north, 90 = east of
    /// it looking west).
    #[arg(long, default_value_t = 35.0, allow_negative_numbers = true)]
    pub yaw: f32,
    /// External camera elevation in degrees.
    #[arg(long, default_value_t = 14.0, allow_negative_numbers = true)]
    pub pitch: f32,
    /// External camera distance in metres.
    #[arg(long, default_value_t = 160.0)]
    pub distance: f32,
    /// External camera focus: unit id (default: the player's boat).
    #[arg(long)]
    pub focus: Option<u32>,
    /// Starting time compression (1, 2, 4 ... 1024).
    #[arg(long, default_value_t = 1)]
    pub compression: u32,
    /// Output / initial window width in pixels.
    #[arg(long, default_value_t = 1280)]
    pub width: u32,
    /// Output / initial window height in pixels.
    #[arg(long, default_value_t = 720)]
    pub height: u32,
    /// `--width` or `--height` was given on the command line ([`Args::from_command_line`]):
    /// the size wins over the settings file's `[Video] Resolution`.
    #[arg(skip)]
    pub size_given: bool,
    /// Graphics backend: auto (WGPU_BACKEND, else Vulkan), vulkan, dx12, gl, metal.
    #[arg(long, default_value = "auto")]
    pub backend: BackendChoice,
    /// MSAA samples (1, 2, 4 or 8). In window mode, given on the command line it wins over
    /// the settings file's `[Video] AntiAliasing`.
    #[arg(long, default_value_t = 4)]
    pub msaa: u32,
    /// `--msaa` was given on the command line ([`Args::from_command_line`]).
    #[arg(skip)]
    pub msaa_given: bool,
    /// Quiet mode for automated runs (also `OPENSH_QUIET=1`): the window is invisible and
    /// unfocused, never full screen, and the sound goes to a null output
    /// (`documentation/game/running.md`, "Quiet mode").
    #[arg(long)]
    pub quiet: bool,
    /// Window mode: close after this many presented frames (smoke tests).
    #[arg(long)]
    pub exit_after_frames: Option<u32>,
    /// Window: the load benchmark, steps separated by `|` (`launch:<menu script>`,
    /// `play:<frames>`, `idle:<frames>`, `save:<name>`, `menu`, `load:<name>`, `mem`,
    /// `exit`); results as `bench-…` lines on stdout (`documentation/game/load-benchmark/README.md`).
    #[arg(long)]
    pub bench: Option<String>,
    /// No land: no terrain tiles and no harbours (open sea everywhere; a testing aid).
    #[arg(long)]
    pub no_land: bool,
    /// Headless: after the screenshot, render this many more frames and print the mean
    /// frame time (with readback), with the land and without it.
    #[arg(long, requires = "screenshot")]
    pub time_frames: Option<u32>,
    /// Show the crew and damage screen (F7) at start (window) or in the screenshot.
    #[arg(long)]
    pub crew: bool,
    /// Show the F1 controls list at start (window) or in the screenshot.
    #[arg(long)]
    pub show_controls: bool,
    /// Sound output: `device` (the window's default), `null` (the mixer runs, nothing is
    /// heard; quiet mode's), `off` (the headless default) or `offline:<file.wav>`
    /// (headless: render the run's sound into a WAV file).
    #[arg(long)]
    pub audio: Option<String>,
    /// No sound (master volume 0; the sound still runs).
    #[arg(long)]
    pub mute: bool,
    /// Master volume 0..1 (default 1, or the settings file's in the menus).
    #[arg(long)]
    pub volume: Option<f32>,
    /// Effects volume 0..1 (engines, weapons, explosions, interior sounds; default as
    /// `--volume`).
    #[arg(long)]
    pub sfx_volume: Option<f32>,
    /// Ambience volume 0..1 (sea, wind, rain, interior hum; default as `--volume`).
    #[arg(long)]
    pub ambience_volume: Option<f32>,
    /// Officers' voice volume 0..1 (default 1, or the settings file's in the menus).
    #[arg(long)]
    pub speech_volume: Option<f32>,
    /// Music volume 0..1 (default 1, or the settings file's in the menus).
    #[arg(long)]
    pub music_volume: Option<f32>,
    /// Show the performance overlay (window: Ctrl+Shift+F12 toggles it; headless: drawn
    /// over the `--screenshot` after timing 30 frames of it).
    #[arg(long)]
    pub perf_overlay: bool,
    /// Window: write one CSV row of frame timings per frame to this file (a path outside
    /// the repository; `documentation/game/performance-overlay.md`, "Performance overlay").
    #[arg(long)]
    pub perf_log: Option<PathBuf>,
    /// Headless: show the contact dialog in the screenshot, for a kind (`warship`,
    /// `merchant`, `submarine`, `aircraft`); `<kind>:hover` with the pointer on its first
    /// line, `<kind>:ticked` with "Set as default action" ticked.
    #[arg(long)]
    pub spotting: Option<String>,
    /// Headless: fly victory pennants on the player's boat in the screenshot, e.g.
    /// `cargo:6850,tanker:9490,war:1250,troop:5760,plane` (a testing aid; the game raises
    /// them in base, `documentation/rendering/moving-parts.md`, "Pennants").
    #[arg(long)]
    pub pennants: Option<String>,
    /// Headless multiplayer (`documentation/game/multiplayer.md`): host a battle on this
    /// port (default 47624, *our choice*) for `--mp-players`, run `--seconds` and print the
    /// end state's hashes.
    #[arg(long, num_args = 0..=1, conflicts_with_all = ["join", "mission", "scenario", "campaign", "replay", "menu_script"])]
    pub host: Option<Option<u16>>,
    /// Headless multiplayer: join the battle hosted at `<address>[:port]`, follow it for
    /// `--seconds` and print the end state's hashes.
    #[arg(long, conflicts_with_all = ["mission", "scenario", "campaign", "replay", "menu_script"])]
    pub join: Option<String>,
    /// With `--host`: the multiplayer mission (its folder name under the language's
    /// `data/MultiMissions` folder).
    #[arg(long, requires = "host")]
    pub mp_mission: Option<String>,
    /// With `--host`: a generated battle (the generator's default choices with `--seed`;
    /// the default without `--mp-mission`).
    #[arg(long, requires = "host", conflicts_with = "mp_mission")]
    pub mp_generated: bool,
    /// With `--host`: the players of the battle, the host included (it waits for the
    /// others).
    #[arg(long, default_value_t = 2)]
    pub mp_players: u8,
    /// The player's name in a headless battle.
    #[arg(long, default_value = "Captain")]
    pub mp_name: String,
    /// Window: the port the multiplayer Create game listens on.
    #[arg(long, default_value_t = opensh_net::DEFAULT_PORT)]
    pub port: u16,
}

/// The sound output the flags ask for (`headless` picks the default: off headless, the
/// device in a window). Headless runs never open a device; quiet mode turns a device into
/// the null output.
pub fn audio_output(
    args: &Args,
    headless: bool,
) -> anyhow::Result<opensh_gamesound::audio::Output> {
    use opensh_gamesound::audio::Output;
    let output = match args.audio.as_deref() {
        Some(s) => Output::parse(s)?,
        None if headless => Output::Off,
        None => Output::Device,
    };
    match (&output, headless) {
        (Output::Offline { .. }, false) => {
            anyhow::bail!("--audio offline:<file> needs a headless run (--seconds or --ticks)")
        }
        // Headless runs have no real-time clock: a device would play nothing sensible.
        (Output::Device | Output::Null, true) => Ok(Output::Off),
        (Output::Device, false) if args.quiet() => Ok(Output::Null),
        _ => Ok(output),
    }
}

/// Bus volumes from the flags (1 where not given).
pub fn audio_options(args: &Args) -> opensh_gamesound::audio::AudioOptions {
    audio_options_over(args, opensh_gamesound::audio::AudioOptions::default())
}

/// Bus volumes: `base` (e.g. the settings file's) with the flags given on top.
pub fn audio_options_over(
    args: &Args,
    base: opensh_gamesound::audio::AudioOptions,
) -> opensh_gamesound::audio::AudioOptions {
    let v = |flag: Option<f32>, base: f32| flag.unwrap_or(base).clamp(0.0, 1.0);
    opensh_gamesound::audio::AudioOptions {
        master: if args.mute {
            0.0
        } else {
            v(args.volume, base.master)
        },
        effects: v(args.sfx_volume, base.effects),
        ambience: v(args.ambience_volume, base.ambience),
        speech: v(args.speech_volume, base.speech),
        music: v(args.music_volume, base.music),
    }
}

impl Args {
    /// The process's arguments, noting whether the window size came from them.
    pub fn from_command_line() -> Self {
        use clap::{CommandFactory, FromArgMatches, parser::ValueSource};
        let matches = Self::command().get_matches();
        let mut args = match Self::from_arg_matches(&matches) {
            Ok(a) => a,
            Err(e) => e.exit(),
        };
        if args.list_tunables {
            print!("{}", opensh_sim::tunables::listing());
            std::process::exit(0);
        }
        args.size_given = ["width", "height"]
            .iter()
            .any(|k| matches.value_source(k) == Some(ValueSource::CommandLine));
        args.msaa_given = matches.value_source("msaa") == Some(ValueSource::CommandLine);
        if let Some(path) = args.scenario_file.clone() {
            let given = |k: &str| matches.value_source(k) == Some(ValueSource::CommandLine);
            if let Err(e) = crate::scenario_file::load(&path, &mut args, &given) {
                eprintln!("error: {e:#}");
                std::process::exit(2);
            }
        }
        args
    }

    /// The window's starting size: the command line's, else the settings' `resolution`,
    /// else the command line's defaults.
    pub fn window_size(&self, resolution: Option<(u32, u32)>) -> (u32, u32) {
        match resolution {
            Some(r) if !self.size_given => r,
            _ => (self.width, self.height),
        }
    }

    /// Quiet mode: `--quiet` or `OPENSH_QUIET` (`opensh_core::quiet`).
    pub fn quiet(&self) -> bool {
        self.quiet || opensh_core::quiet::from_env()
    }

    /// Headless run length in ticks, if headless.
    pub fn headless_ticks(&self) -> Option<u64> {
        self.ticks
            .or_else(|| self.seconds.map(crate::session::seconds_to_ticks))
            .or_else(|| {
                (self.screenshot.is_some() || self.menu_script.is_some() || self.debrief.is_some())
                    .then_some(0)
            })
    }

    /// Window mode starts in the main menu: asked for, or nothing else to play given.
    pub fn starts_in_menu(&self) -> bool {
        self.menu
            || (self.mission.is_none()
                && self.scenario.is_none()
                && !self.campaign
                && self.replay.is_none())
    }

    /// The built-in scenario (`--scenario`, default `slice`).
    pub fn builtin(&self) -> &str {
        self.scenario.as_deref().unwrap_or("slice")
    }

    /// Whether any fidelity flag is given (`--fidelity`, `--escorts`, `--switch`).
    pub fn fidelity_flags(&self) -> bool {
        self.fidelity.is_some() || self.escorts.is_some() || !self.switches.is_empty()
    }

    /// The fidelity setting the flags ask for (`--fidelity`, `--escorts`, `--switch`).
    pub fn fidelity_setting(&self) -> Fidelity {
        let mut f = Fidelity::new(self.fidelity.unwrap_or_default());
        f.escorts = self.escorts.unwrap_or_default();
        for &s in &self.switches {
            f.apply(s);
        }
        f
    }

    /// The trace's sample interval in seconds (`--trace-every`, default 0.5).
    pub fn trace_interval(&self) -> f64 {
        self.trace_every.unwrap_or(DEFAULT_TRACE_EVERY)
    }
}

/// `--trace-every`'s default: a sample every half second of game time (*ours*).
pub const DEFAULT_TRACE_EVERY: f64 = 0.5;

/// The realism switches a `--realism` spec gives: comma-separated items applied in order
/// over the data's `[Normal]` preset; an item is a preset name (`easy`, `normal`, `hard`,
/// `realistic`) or `<Key>=on|off` with a key of the presets ([`KEYS`]; case and `_`
/// ignored, so `dud_torpedoes=off` works too).
pub fn parse_realism(spec: &str, settings: &RealismSettings) -> anyhow::Result<Realism> {
    let squash = |s: &str| s.trim().to_ascii_lowercase().replace('_', "");
    let mut flags = settings.preset(Preset::Normal).flags();
    for item in spec.split(',').map(str::trim).filter(|i| !i.is_empty()) {
        if let Some((key, value)) = item.split_once('=') {
            let i = KEYS
                .iter()
                .position(|k| squash(k) == squash(key))
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "--realism: unknown key `{key}` (one of {})",
                        KEYS.join(", ")
                    )
                })?;
            flags[i] = match squash(value).as_str() {
                "on" | "true" | "1" => true,
                "off" | "false" | "0" => false,
                v => anyhow::bail!("--realism: `{key}={v}` is neither on nor off"),
            };
        } else {
            let preset = [
                Preset::Easy,
                Preset::Normal,
                Preset::Hard,
                Preset::Realistic,
            ]
            .into_iter()
            .find(|p| squash(p.section()) == squash(item))
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "--realism: unknown preset `{item}` (easy, normal, hard, realistic)"
                )
            })?;
            flags = settings.preset(preset).flags();
        }
    }
    Ok(Realism::from_flags(flags))
}

/// The start camera the flags ask for, with the data set's optics and station cameras.
pub fn start_view(
    args: &Args,
    rules: &crate::profile::SetRules,
) -> anyhow::Result<crate::view::View> {
    use crate::view::{View, ViewMode};
    let mode = ViewMode::parse(&args.view).ok_or_else(|| {
        anyhow::anyhow!(
            "unknown view `{}` (external, bridge or periscope)",
            args.view
        )
    })?;
    Ok(View {
        mode,
        yaw: args.yaw.to_radians(),
        pitch: args.pitch.to_radians(),
        distance: args.distance.max(1.0),
        look: args.look.to_radians().rem_euclid(std::f64::consts::TAU),
        look_pitch: args.look_pitch.to_radians(),
        zoomed: args.zoom,
        focus: args.focus.map(opensh_sim::UnitId),
        optics: std::sync::Arc::clone(&rules.optics),
        cameras: std::sync::Arc::clone(&rules.cameras),
        ..View::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::fidelity::Switch;

    #[test]
    fn realism_specs_apply_presets_and_keys_in_order() {
        let s = RealismSettings::default();
        assert_eq!(parse_realism("", &s).unwrap(), s.preset(Preset::Normal));
        let r = parse_realism("realistic, DudTorpedoes=off,limited_fuel=on", &s).unwrap();
        assert!(r.manual_targeting && !r.dud_torpedoes && r.limited_fuel);
        let r = parse_realism("ManualTargetingSystem=on", &s).unwrap();
        assert!(
            r.manual_targeting && r.limited_batteries,
            "over the normal preset"
        );
        assert!(parse_realism("nightmare", &s).is_err());
        assert!(parse_realism("NoSuchKey=on", &s).is_err());
        assert!(parse_realism("DudTorpedoes=maybe", &s).is_err());
    }

    #[test]
    fn fidelity_flags_make_the_setting() {
        let args = Args::parse_from([
            "opensh",
            "--fidelity",
            "opensh+",
            "--escorts",
            "hard",
            "--switch",
            "air_costs=off",
            "--switch",
            "convoy_scatter=on",
        ]);
        let f = args.fidelity_setting();
        assert_eq!(
            (f.profile, f.escorts),
            (Profile::OpenShPlus, EscortDoctrine::Hard)
        );
        assert!(!f.on(Switch::AirCosts) && f.on(Switch::ConvoyScatter));
        assert!(f.on(Switch::ChargeDeafening), "the profile's default");
        assert_eq!(
            Args::parse_from(["opensh"]).fidelity_setting(),
            Fidelity::default()
        );
        for bad in [
            ["--fidelity", "best"],
            ["--fidelity", "corrected"],
            ["--switch", "nope=on"],
            ["--switch", "sensor_flags_as_written=on"],
            ["--switch", "room_flood_condition_fixed=off"],
        ] {
            let args = ["opensh", bad[0], bad[1]];
            assert!(Args::try_parse_from(args).is_err(), "{bad:?}");
        }
    }
}
