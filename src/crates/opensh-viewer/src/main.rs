//! `opensh-viewer`: renders a scene headless to an image (`--screenshot`) or in a window
//! with an orbit camera; `--terrain` shows a coast from the world data (`coast`),
//! `--interior` a room of a boat's interior (`interior`). Thin:
//! argument parsing and wiring; logic lives in `opensh-render` and `opensh-world`.
#![cfg_attr(test, allow(clippy::float_cmp))]

mod anim;
mod coast;
mod crew;
mod environment;
mod gunfire;
mod hull;
mod interior;
mod library;
mod light;
mod screws;
mod seascape;
mod sink;
mod ui;
mod wake_data;
mod window;

use anim::Animator;
use library::{LoadedModel, ModelLibrary};
use opensh_app::image_io::save_image;
use opensh_app::logging::init_logging;
use opensh_app::options::bloom_with_strength;
use seascape::{SeaSettings, SeaView};

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Result, bail};
use clap::Parser;
use opensh_render::camera::{DEFAULT_FOV_Y, Orbit};
use opensh_render::{
    BackendChoice, BloomSettings, ExposureSettings, FrameDesc, Renderer, RendererOptions,
    SceneDesc, ShadowSettings,
};

/// Command-line arguments.
#[derive(Debug, Parser)]
#[command(about = "OpenSH model/scene viewer (windowed or headless screenshot)")]
pub struct Args {
    /// Show the procedural demo scene.
    #[arg(long)]
    demo: bool,
    /// Data root(s), later ones overlay earlier ones. Defaults to `OPENSH_DATA`.
    #[arg(long)]
    data: Vec<PathBuf>,
    /// Unit or model to show: a virtual `.dat` path, e.g. `data/Submarine/<unit>/<unit>.dat`.
    /// Equipment from the unit's `.eqp` is mounted. In window mode with data roots but no
    /// unit, the demo scene is shown and the model search opens (Ctrl+F).
    #[arg(long)]
    unit: Option<String>,
    /// Equipment date as YYYYMMDD (default: everything without a date limit).
    #[arg(long)]
    date: Option<u32>,
    /// Equipment loadout name from the `.eqp`.
    #[arg(long)]
    loadout: Option<String>,
    /// Render headless to this image (.png or .jpg/.jpeg) and exit.
    #[arg(long)]
    screenshot: Option<PathBuf>,
    /// Output / initial window width in pixels.
    #[arg(long, default_value_t = 1280)]
    width: u32,
    /// Output / initial window height in pixels.
    #[arg(long, default_value_t = 720)]
    height: u32,
    /// Orbit azimuth in degrees (0 = looking towards −Z, positive turns the camera towards +X).
    #[arg(long, default_value_t = 20.0, allow_negative_numbers = true)]
    yaw: f32,
    /// Orbit elevation in degrees (positive = above, looking down).
    #[arg(long, default_value_t = 28.0, allow_negative_numbers = true)]
    pitch: f32,
    /// Orbit distance in metres (default: frame the whole scene).
    #[arg(long)]
    distance: Option<f32>,
    /// Graphics backend: auto (WGPU_BACKEND, else Vulkan), vulkan, dx12, gl, metal.
    #[arg(long, default_value = "auto")]
    backend: BackendChoice,
    /// MSAA samples (1 or 4).
    #[arg(long, default_value_t = 4)]
    msaa: u32,
    /// Window mode: close after this many presented frames (smoke tests).
    #[arg(long)]
    exit_after_frames: Option<u32>,
    /// Quiet mode for automated runs (also `OPENSH_QUIET=1`): the window is invisible and
    /// unfocused, and the cursor is never grabbed.
    #[arg(long)]
    quiet: bool,
    /// Draw the F1 controls list (window: open at start; screenshot: into the image).
    #[arg(long)]
    show_controls: bool,
    /// Window mode: start in the first-person fly camera (Tab switches).
    #[arg(long)]
    fly: bool,
    /// Sun compass azimuth in degrees (0 = towards −Z, 90 = towards +X).
    #[arg(long, default_value_t = 150.0, allow_negative_numbers = true)]
    sun_azimuth: f32,
    /// Sun elevation in degrees above the horizon (negative: twilight or night).
    #[arg(long, default_value_t = 40.0, allow_negative_numbers = true)]
    sun_elevation: f32,
    /// Flat background colour instead of the atmosphere.
    #[arg(long)]
    no_sky: bool,
    /// Exposure multiplier on top of auto-exposure (the whole exposure with --manual-exposure).
    #[arg(long, default_value_t = 1.0)]
    exposure: f32,
    /// Fixed exposure (`--exposure` alone) instead of metering the frame.
    #[arg(long)]
    manual_exposure: bool,
    /// Auto-exposure compensation in EV (default: the renderer's, see `ExposureSettings::AUTO`).
    #[arg(long, allow_negative_numbers = true)]
    exposure_comp: Option<f32>,
    /// Apparent sun disc radius in degrees (the real sun: 0.27).
    #[arg(long, default_value_t = opensh_render::sky::DEFAULT_SUN_RADIUS_DEG)]
    sun_radius: f32,
    /// Bloom (glare) strength, 0 = off.
    #[arg(long, default_value_t = BloomSettings::default().strength)]
    bloom: f32,
    /// Sharpening of the 3D image, 0 (off) to 1 (`GraphicsSettings::sharpen`).
    #[arg(long, default_value_t = 0.0)]
    sharpen: f32,
    /// Surface detail close up, 0 (off) to 1 (`GraphicsSettings::surface_detail`).
    #[arg(long, default_value_t = 0.0)]
    surface_detail: f32,
    /// Sun shadow cascades (0 = shadows off, at most 4).
    #[arg(long, default_value_t = 4)]
    shadows: u32,
    /// Shadow map size per cascade in texels.
    #[arg(long, default_value_t = 2048)]
    shadow_resolution: u32,
    /// Shadows end at this distance from the camera in metres.
    #[arg(long, default_value_t = 400.0)]
    shadow_distance: f32,
    /// Animation clip to show (window: starts playing; `,`/`.` switch clips, `P` pauses).
    #[arg(long)]
    anim: Option<String>,
    /// Pose at this many seconds into the clip (the first clip without `--anim`); the window
    /// starts paused there.
    #[arg(long)]
    anim_time: Option<f64>,
    /// Show the sea (it replaces the demo's ground plane); the model rides its waves.
    #[arg(long)]
    ocean: bool,
    /// Wind speed in m/s (wave height, whitecaps, smoke drift, rain slant; default 5, or
    /// the `--weather` preset's).
    #[arg(long)]
    wind: Option<f64>,
    /// Compass heading the wind blows towards, in degrees (the model heads north, 0).
    #[arg(long, default_value_t = 60.0, allow_negative_numbers = true)]
    wind_heading: f64,
    /// Wave field seed (the same seed and time give the same sea).
    #[arg(long, default_value_t = 1)]
    sea_seed: u64,
    /// Under way: the model moves through the water at --speed and leaves a wake.
    #[arg(long)]
    wake: bool,
    /// With `--wake`: keep the renderer's procedural wake foam instead of the data's foam
    /// texture.
    #[arg(long)]
    procedural_foam: bool,
    /// Speed in knots when under way.
    #[arg(long, default_value_t = 10.0)]
    speed: f64,
    /// With `--ocean`: the model surfaces; seconds since its deck broke the surface on the
    /// sea clock's `--time` (negative: still rising towards it). Shows the hull in the
    /// water ("Hulls in the water").
    #[arg(long, allow_negative_numbers = true, conflicts_with = "diving")]
    surfacing: Option<f32>,
    /// With `--ocean`: no hull in the water (the sea is cut flat by the hull, as before
    /// "Hulls in the water"; for comparisons).
    #[arg(long)]
    no_hull_water: bool,
    /// With `--ocean`: the model dives; seconds since its deck went under (negative: not
    /// yet).
    #[arg(long, allow_negative_numbers = true)]
    diving: Option<f32>,
    /// Funnel smoke (from the funnel nodes found in the model, else above the hull).
    #[arg(long)]
    smoke: bool,
    /// A fire on deck, forward of midships.
    #[arg(long)]
    fire: bool,
    /// A torpedo hit (water column and explosion at the hull side facing the camera) at
    /// this time on the sea clock, in seconds; repeatable.
    #[arg(long, allow_negative_numbers = true)]
    hit: Vec<f64>,
    /// The sea, effects and animated textures' clock in seconds: the moment a screenshot shows; the window
    /// starts there and runs on.
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    time: f64,
    /// Coast view: the land, harbours and sea at `--at` or `--place` from the world data
    /// (screenshot only). `--distance` is the camera's distance from the place, `--date`
    /// picks the season of the ground textures.
    #[arg(long)]
    terrain: bool,
    /// Coast view: the place as latitude,longitude in degrees (e.g. `48.38,-4.49`).
    #[arg(long, allow_hyphen_values = true)]
    at: Option<String>,
    /// Coast view: the place as a harbour name from `Locations.cfg` (e.g. `Brest`).
    #[arg(long)]
    place: Option<String>,
    /// Coast view: eye height above sea level in metres.
    #[arg(long, default_value_t = 12.0)]
    eye_height: f64,
    /// Coast view: compass bearing the camera looks along to the place (default: from the
    /// most open water).
    #[arg(long, allow_negative_numbers = true)]
    bearing: Option<f64>,
    /// Coast view: look this many degrees above (negative: below) the horizon instead of
    /// at the place. Interior view: look up (positive) from the eye's rest direction.
    #[arg(long, allow_negative_numbers = true)]
    look_pitch: Option<f32>,
    /// Coast view: terrain tiles out to this distance in metres.
    #[arg(long, default_value_t = 120_000.0)]
    terrain_range: f64,
    /// Coast view: no harbour models.
    #[arg(long)]
    no_harbours: bool,
    /// Coast view: no sea.
    #[arg(long)]
    no_sea: bool,
    /// Coast view: also write a top-down map of the place (terrain, waterline, harbour
    /// pieces, camera) to this image.
    #[arg(long)]
    map: Option<std::path::PathBuf>,
    /// Coast view: half the width of `--map` in metres.
    #[arg(long, default_value_t = 4_000.0)]
    map_radius: f64,
    /// Weather: clear, partly, overcast, fog, rain, storm or snow (fog, clouds, rain and
    /// snow; `documentation/rendering/weather.md`, "Weather and night").
    #[arg(long)]
    weather: Option<opensh_render::WeatherPreset>,
    /// Override the weather's fog visibility in metres.
    #[arg(long)]
    visibility: Option<f32>,
    /// How the clouds are drawn: off, flat (the 2.5D deck) or volumetric (default;
    /// `documentation/rendering/clouds.md`).
    #[arg(long)]
    clouds: Option<opensh_render::CloudQuality>,
    /// Time of day as HH:MM UTC: the sun, moon and stars from the date (`--date`, default
    /// 19410601) and place (`--lat`, `--lon`), instead of `--sun-azimuth/--sun-elevation`.
    #[arg(long)]
    clock: Option<String>,
    /// Latitude in degrees (north positive) for `--clock` and the stars.
    #[arg(long, default_value_t = 50.0, allow_negative_numbers = true)]
    lat: f64,
    /// Longitude in degrees (east positive) for `--clock`.
    #[arg(long, default_value_t = -20.0, allow_negative_numbers = true)]
    lon: f64,
    /// The unit sinks this way (founder, bow, stern, capsize, break): hull halves, foam,
    /// bubbles, oil, debris, fires with `--fire`; the clock (`--time`) is the time since
    /// the loss began (scrub it; negative: still afloat, damaged).
    #[arg(long)]
    sink: Option<sink::SinkMode>,
    /// Clock time at which the loss begins (seconds).
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    sink_at: f64,
    /// Oil leaking from the sinking ship: 0 none, 0.3 a merchant's bunkers, 1 a tanker.
    #[arg(long, default_value_t = 0.3)]
    oil: f32,
    /// A gun action: the unit's deck gun and flak firing (muzzle flashes, tracers, splashes,
    /// flak bursts), an aircraft shot down into the sea and a bomber's stick; `--time`
    /// scrubs the 30 s script (`gunfire.rs`). Use with `--ocean`.
    #[arg(long)]
    gunfire: bool,
    /// A depth charge set to this depth (metres) goes off at clock 0, 40 m off the hull's
    /// side facing the camera: the blast under water and the sea's answer
    /// (`documentation/rendering/effects/particles.md`, "Effects from the data"); `--time`
    /// is the seconds since. Use with `--ocean`.
    #[arg(long)]
    charge: Option<f64>,
    /// With `--gunfire` and `--charge`: OpenSH's own weapon effects instead of the data's
    /// generators (for comparisons).
    #[arg(long)]
    own_effects: bool,
    /// Propeller wash: two screws at the stern (cavitation bubbles, a spiral trail, a foam
    /// boil when shallow) at `--speed` knots, also without `--wake`. Use with `--ocean`;
    /// look from below with a negative `--pitch`.
    #[arg(long)]
    screws: bool,
    /// With `--screws`: the hull is this many metres deeper than it floats (a submerged boat).
    #[arg(long, default_value_t = 0.0)]
    screws_depth: f32,
    /// With `--screws`: revolutions per minute (negative: backing); default follows the speed.
    #[arg(long, allow_negative_numbers = true)]
    screws_rpm: Option<f32>,
    /// With `--screws`: how hard the screws work, 0 … 1 (accelerating or backing: high).
    #[arg(long, default_value_t = 0.3)]
    screws_load: f32,
    /// Orbit target as `x,y,z` metres (render frame, the model at the origin): aims stills
    /// at the action of `--gunfire`.
    #[arg(long, value_parser = parse_vec3, allow_negative_numbers = true)]
    look_at: Option<glam::Vec3>,
    /// Interior view: a room of this boat type's interior (`7`, `9`, `2`, `21`; screenshot
    /// only).
    #[arg(long)]
    interior: Option<String>,
    /// Interior view: the room, `cr` (command room, default), `ct` (conning tower) or `rr`
    /// (radio room).
    #[arg(long)]
    room: Option<String>,
    /// Interior view: night lighting.
    #[arg(long)]
    night: bool,
    /// Interior view: eye point as a camera index (`3`) or part of its name (`Helmsman`);
    /// default the room's first fixed eye.
    #[arg(long)]
    eye: Option<String>,
    /// Interior view: look left (positive) of the eye's rest direction, degrees.
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    look_yaw: f32,
    /// Interior view: zoom factor (1 = the eye's field of view).
    #[arg(long, default_value_t = 1.0)]
    zoom: f32,
    /// Interior view: hull roll in degrees (positive: heeling to starboard).
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    roll: f32,
    /// Interior view: hull pitch in degrees (positive: bow up).
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    hull_pitch: f32,
    /// Interior view: depth shown on the gauges, metres.
    #[arg(long, default_value_t = 4.0)]
    depth: f32,
    /// Interior view: an indicator bulb's state, `variable=state` (the data's `SelfColor`
    /// variable and the index of its colour; repeatable; `documentation/rendering/state-materials.md`).
    #[arg(long, value_parser = parse_lamp)]
    lamp: Vec<(i32, usize)>,
    /// Interior view: the gauge glass cracked (`TextureChanger`).
    #[arg(long)]
    cracked_glass: bool,
    /// Interior view: the room's compartment flooded to this share of its volume, 0..1
    /// (`documentation/rendering/interiors.md`, "Flood water").
    #[arg(long, default_value_t = 0.0)]
    flood: f32,
    /// Interior view: water coming in (drops fall from the ceiling).
    #[arg(long)]
    leaking: bool,
    /// Crew figures at their stations (`documentation/rendering/animation-crew.md`, "Crew figures"): in a
    /// room (`--interior`) every station; on a boat (`--unit`) the bridge watch and the gun
    /// crews. The men come from the type's first roster.
    #[arg(long)]
    crew: bool,
    /// With `--crew`: seconds the crew runs (from the start of the cue).
    #[arg(long, default_value_t = 0.0)]
    crew_time: f64,
    /// With `--crew`: what the crew reacts to: calm, alarm, shake, order, speak, fire,
    /// surface (shaken surfaced), hit (own torpedo hit) or tired (worn out, low morale).
    #[arg(long)]
    crew_cue: Option<String>,
}

impl Args {
    /// The sun and background the flags ask for (`(azimuth, elevation)` from `--clock`
    /// when given).
    fn sun_at(&self, clock_sun: Option<(f32, f32)>) -> light::Sun {
        let (azimuth, elevation) = clock_sun.unwrap_or((self.sun_azimuth, self.sun_elevation));
        light::Sun::new(
            azimuth,
            elevation,
            !self.no_sky,
            self.exposure,
            self.sun_radius,
        )
    }

    /// Wind speed (m/s): `--wind`, else the weather preset's.
    fn wind_speed(&self) -> f64 {
        self.wind
            .unwrap_or_else(|| environment::preset_wind(self.weather))
    }

    /// The exposure control the flags ask for.
    fn exposure_settings(&self) -> ExposureSettings {
        let mut settings = if self.manual_exposure {
            ExposureSettings::MANUAL
        } else {
            ExposureSettings::AUTO
        };
        if let Some(ev) = self.exposure_comp {
            settings.compensation_ev = ev;
        }
        settings
    }

    /// The sea and effects the flags ask for.
    fn sea_settings(&self) -> SeaSettings {
        SeaSettings {
            ocean: self.ocean,
            wind: self.wind_speed().clamp(0.0, seascape::MAX_WIND),
            wind_heading: self.wind_heading,
            seed: self.sea_seed,
            under_way: self.wake || self.screws,
            speed_kn: self.speed.clamp(0.0, seascape::MAX_SPEED_KN),
            smoke: self.smoke,
            // A sinking ship's fires are its own (`sink`).
            fire: self.fire && self.sink.is_none(),
        }
    }

    /// The sea view for a freshly loaded model; hits on the side facing `eye`.
    fn sea_view(&self, loaded: &LoadedModel, eye: glam::Vec3) -> SeaView {
        let mut sea = SeaView::new(
            self.sea_settings(),
            loaded.hull.clone(),
            loaded.ground,
            self.time,
        );
        if let (Some(mode), Some(parts)) = (self.sink, loaded.sink.clone()) {
            sea.sink = Some(seascape::Sinking {
                mode,
                parts,
                at: self.sink_at,
                oil: self.oil.clamp(0.0, 1.0),
                fire: self.fire,
                fire_anchor: loaded.hull.fire,
            });
        }
        sea.hull_water = !self.no_hull_water;
        sea.transit = match (self.surfacing, self.diving) {
            (Some(t), _) => Some(seascape::Transit { surfacing: true, t }),
            (None, Some(t)) => Some(seascape::Transit {
                surfacing: false,
                t,
            }),
            _ => None,
        };
        let side = eye.x - loaded.hull.centre.x;
        for &t in &self.hit {
            sea.clock = t;
            sea.hit(side);
        }
        if self.gunfire {
            let w = sea.settings.wind_vector();
            sea.gunfire = Some(gunfire::Gunfire::new(
                loaded.gun_sprites.clone(),
                &loaded.hull,
                w,
            ));
        }
        sea.data_effects = loaded.data_effects.clone();
        if let (Some(g), Some(set)) = (sea.gunfire.as_mut(), &loaded.data_effects) {
            g.roles = Some(set.roles.clone());
        }
        if let Some(depth) = self.charge {
            sea.charge = Some(seascape::ChargeDemo {
                depth: depth.max(0.0),
                side: if side < 0.0 { -1.0 } else { 1.0 },
            });
        }
        if self.screws {
            sea.screws = Some(screws::ScrewsDemo {
                depth: self.screws_depth.clamp(0.0, 300.0),
                rpm: self.screws_rpm,
                load: self.screws_load.clamp(0.0, 1.0),
            });
        }
        sea.wake_foam = Some(loaded.wake_foam.clone());
        sea.wake_strip = loaded.wake_strip;
        sea.bow_spray = loaded.bow_spray;
        sea.hull_spray = loaded.hull_spray.clone();
        sea.clock = self.time;
        sea
    }

    fn shadow_settings(&self) -> ShadowSettings {
        ShadowSettings {
            cascades: self.shadows,
            resolution: self.shadow_resolution,
            distance: self.shadow_distance,
            ..ShadowSettings::default()
        }
    }
}

/// Builds the starting scene (posed as `--anim`/`--anim-time` ask) and, when data roots are
/// given, the model library used to load it (and, in window mode, to search and swap
/// models).
fn build_scene(args: &Args) -> Result<(LoadedModel, Option<ModelLibrary>)> {
    let mut library = ModelLibrary::open(args)?;
    let demo = LoadedModel::demo;
    let mut loaded = match (&args.unit, library.as_mut()) {
        _ if args.demo => demo(),
        (Some(unit), Some(lib)) => lib.loader.load(unit)?,
        (Some(_), None) => bail!("no data root: pass --data <dir> or set OPENSH_DATA"),
        (None, Some(_)) if args.screenshot.is_none() => demo(),
        (None, _) => bail!("nothing to show: pass --demo or --unit <data/.../name.dat>"),
    };
    start_animation(args, &mut loaded)?;
    Ok((loaded, library))
}

/// Applies `--anim` and `--anim-time` to a freshly loaded model.
fn start_animation(args: &Args, loaded: &mut LoadedModel) -> Result<()> {
    if args.anim.is_none() && args.anim_time.is_none() {
        return Ok(());
    }
    let Some(anim) = loaded.anim.as_mut() else {
        bail!("--anim/--anim-time: the model has no animation clips");
    };
    if let Some(name) = &args.anim {
        anim.select(name)?;
    }
    match args.anim_time {
        Some(t) => anim.set_time(t),
        None => anim.playing = true,
    }
    pose(anim, &mut loaded.scene);
    Ok(())
}

/// Writes the animator's current pose into the scene before upload.
fn pose(anim: &mut Animator, scene: &mut SceneDesc) {
    anim.apply_desc(&mut scene.instances);
    println!("animation: {}", anim.describe());
}

/// Initial orbit for a scene and aspect ratio.
fn initial_orbit(args: &Args, scene: &SceneDesc, aspect: f32) -> Orbit {
    let mut orbit = Orbit::frame(
        scene.bounds(),
        args.yaw.to_radians(),
        args.pitch.to_radians(),
        DEFAULT_FOV_Y,
        aspect,
    );
    if let Some(d) = args.distance {
        orbit.distance = d;
    }
    if let Some(t) = args.look_at {
        orbit.target = t;
    }
    orbit
}

/// Parses `x,y,z`.
fn parse_vec3(s: &str) -> Result<glam::Vec3, String> {
    let v: Vec<f32> = s
        .split(',')
        .map(|p| p.trim().parse::<f32>().map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    match v[..] {
        [x, y, z] => Ok(glam::Vec3::new(x, y, z)),
        _ => Err("expected x,y,z".into()),
    }
}

fn renderer_options(args: &Args) -> RendererOptions {
    RendererOptions {
        shadows: args.shadow_settings(),
        bloom: bloom_with_strength(args.bloom),
        graphics: opensh_render::GraphicsSettings {
            sharpen: args.sharpen,
            surface_detail: args.surface_detail,
            ..Default::default()
        },
        ..opensh_app::options::renderer_options(args.backend, args.msaa)
    }
}

fn screenshot(args: &Args, out: &Path) -> Result<()> {
    let t0 = Instant::now();
    let (loaded, mut library) = build_scene(args)?;
    let mut unit_crew = match (args.crew, &args.unit, library.as_mut()) {
        (true, Some(unit), Some(lib)) => Some(lib.loader.unit_crew(unit)?),
        _ => None,
    };
    let built = t0.elapsed();
    let mut renderer = Renderer::new(renderer_options(args))?;
    renderer.set_exposure_settings(args.exposure_settings());
    let clock_sky = environment::sky_at_clock(args)?;
    environment::apply(args, &mut renderer, clock_sky)?;
    let init = t0.elapsed() - built;
    println!(
        "adapter: {} | MSAA {}x",
        renderer.adapter_summary(),
        renderer.msaa_samples()
    );
    let t1 = Instant::now();
    let scene = renderer.upload_scene(&loaded.scene)?;
    let upload = t1.elapsed();
    let aspect = args.width as f32 / args.height as f32;
    let camera = initial_orbit(args, &loaded.scene, aspect).camera(scene.bounds.radius());
    let anim = loaded.anim.as_ref();
    let mut sea = args.sea_view(&loaded, camera.position);
    if sea.active() {
        report_sea(args, &mut sea, &mut renderer, &scene)?;
    }

    if args.show_controls {
        let mut ui = ui::Ui {
            help: true,
            model: args.unit.clone().unwrap_or_else(|| "demo scene".into()),
            anim: anim.map(Animator::describe),
            exposure: light::describe_exposure(&renderer.exposure_settings()),
            sea: sea.settings.describe(),
            ..ui::Ui::default()
        };
        renderer.set_overlay(Some(&ui.draw(args.width, args.height)));
    }
    let mut instances = if sea.active() {
        sea.instances().to_vec()
    } else {
        scene.instances.clone()
    };
    if let Some(c) = unit_crew.as_mut() {
        let uploaded = renderer.upload_scene(&c.scene)?;
        let cue = crew::Cue::parse(args.crew_cue.as_deref())?;
        let run = match library.as_ref() {
            Some(lib) => crew::CueRun::new(lib.loader.vfs(), cue, c.crew()),
            None => crew::CueRun { cue, speaker: None },
        };
        instances.extend(c.pose(&mut renderer, &uploaded, args.crew_time, &run));
    }
    let instances = &instances[..];
    let frame = FrameDesc {
        lighting: args.sun_at(clock_sky.map(|c| c.0)).lighting(),
        instances,
        ..scene.frame(camera)
    };
    let t2 = Instant::now();
    let image = renderer.render_image(&frame, args.width, args.height)?;
    let first = t2.elapsed();
    // A second frame shows steady-state cost (targets and pipelines already exist).
    let t3 = Instant::now();
    let again = renderer.render_image(&frame, args.width, args.height)?;
    let second = t3.elapsed();
    if again != image {
        tracing::warn!("two renders of the same frame differ (non-deterministic output)");
    }
    log_exposure(&renderer);
    let stats = renderer.last_frame_stats();
    save_image(out, &image)?;
    println!(
        "timing: scene build {:.1} ms, GPU init {:.1} ms, upload {:.1} ms, \
         first frame+readback {:.1} ms, second frame+readback {:.1} ms (record {:.2} ms)",
        built.as_secs_f64() * 1e3,
        init.as_secs_f64() * 1e3,
        upload.as_secs_f64() * 1e3,
        first.as_secs_f64() * 1e3,
        second.as_secs_f64() * 1e3,
        stats.cpu_micros as f64 / 1e3,
    );
    println!(
        "frame: {} draw calls, {} instances, {} triangles ({} ocean), {} wakes, {} particles, {} rain/snow, {}x{}; shadows: {} cascades, {} draw calls; bloom: {} levels",
        stats.draw_calls,
        stats.instances,
        stats.triangles,
        stats.ocean_triangles,
        stats.wakes,
        stats.effect_particles,
        stats.precipitation_particles,
        image.width,
        image.height,
        stats.shadow_cascades,
        stats.shadow_draw_calls,
        stats.bloom_levels
    );
    println!("wrote {}", out.display());
    Ok(())
}

/// Evaluates the waves, poses the model on them and prints the sea timings.
fn report_sea(
    args: &Args,
    sea: &mut SeaView,
    renderer: &mut Renderer,
    scene: &opensh_render::UploadedScene,
) -> Result<()> {
    let t = Instant::now();
    let grids = if args.ocean {
        Some(opensh_app::sea::evaluate(
            sea.settings.sea_state(),
            args.sea_seed,
            args.time,
        )?)
    } else {
        None
    };
    let fft = t.elapsed();
    let done = sea.prepare(
        renderer,
        &scene.instances,
        scene.bounds.max.y,
        grids.as_ref(),
    )?;
    println!(
        "sea: {} at t {:.1} s; wave grids {:.1} ms, set_ocean {:.2} ms, prepare total {:.1} ms",
        sea.settings.describe(),
        args.time,
        fft.as_secs_f64() * 1e3,
        done.ocean_upload.as_secs_f64() * 1e3,
        t.elapsed().as_secs_f64() * 1e3,
    );

    Ok(())
}

/// Logs the exposure after the second frame.
fn log_exposure(renderer: &Renderer) {
    match renderer.read_exposure() {
        Ok(Some(r)) => tracing::info!(
            "exposure after the second frame: {:.2} EV (target {:.2} EV), {}",
            r.exposure_ev,
            r.target_ev,
            light::describe_exposure(&renderer.exposure_settings())
        ),
        Ok(None) => tracing::info!(
            "exposure: {} (no metering)",
            light::describe_exposure(&renderer.exposure_settings())
        ),
        Err(e) => tracing::warn!("reading the exposure failed: {e}"),
    }
}

fn main() -> Result<()> {
    init_logging(false);
    let args = Args::parse();
    if args.width == 0 || args.height == 0 {
        bail!("--width and --height must be positive");
    }
    if args.terrain {
        let Some(out) = &args.screenshot else {
            bail!("--terrain renders headless: pass --screenshot <file>");
        };
        return coast::screenshot(&args, out);
    }
    if args.interior.is_some() {
        let Some(out) = &args.screenshot else {
            bail!("--interior renders headless: pass --screenshot <file>");
        };
        return interior::screenshot(&args, out);
    }
    match &args.screenshot {
        Some(out) => screenshot(&args, out),
        None => {
            let (loaded, library) = build_scene(&args)?;
            let mut renderer = Renderer::new(renderer_options(&args))?;
            renderer.set_exposure_settings(args.exposure_settings());
            println!("adapter: {}", renderer.adapter_summary());
            window::run(&args, renderer, loaded, library)
        }
    }
}

/// `variable=state` for `--lamp`.
fn parse_lamp(s: &str) -> Result<(i32, usize), String> {
    let (v, st) = s
        .split_once('=')
        .ok_or_else(|| format!("{s}: variable=state"))?;
    Ok((
        v.trim().parse().map_err(|e| format!("{v}: {e}"))?,
        st.trim().parse().map_err(|e| format!("{st}: {e}"))?,
    ))
}
