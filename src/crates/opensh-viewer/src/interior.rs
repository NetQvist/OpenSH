//! `--interior <type>`: a room of a boat's interior rendered headless from one of its fixed
//! eye points (`documentation/rendering/interiors.md`, "Interiors"). The gauges show a demo state
//! (periscope depth, slow ahead) unless overridden.

use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use opensh_app::data::open_vfs;
use opensh_app::image_io::save_image;
use opensh_assets::AssetCache;
use opensh_assets::crew::{self, CrewKit, CrewSet};
use opensh_assets::interior::{self, HullAttitude, Interior, InteriorState, Room};
use opensh_render::{FrameDesc, InteriorCamera, InteriorInput, InteriorView, Renderer};
use opensh_vfs::Vfs;

use crate::{Args, renderer_options};

/// The gauges of the demo: periscope depth, slow ahead, half a battery, mid-morning.
fn demo_state(args: &Args) -> InteriorState {
    InteriorState {
        depth_m: args.depth,
        speed_kn: 4.0,
        rpm: [180.0, 180.0],
        rudder_deg: 10.0,
        planes_deg: [-5.0, 5.0],
        course_deg: 45.0,
        telegraph: [6.0, 6.0],
        battery: 0.6,
        compressed_air: 150.0,
        co2: 0.2,
        fuel: 0.7,
        under_keel_m: 120.0,
        clock_hours: 10.25,
        lamps: args.lamp.iter().copied().collect(),
        glass_cracked: args.cracked_glass,
        ..InteriorState::default()
    }
}

/// Renders the room `--interior`/`--room` from `--eye` to `out`.
pub fn screenshot(args: &Args, out: &Path) -> Result<()> {
    let Some(boat) = &args.interior else {
        bail!("--interior <type> missing")
    };
    let t0 = Instant::now();
    let vfs = open_vfs(&args.data)?;
    let boats = interior::boat_types(&vfs);
    if !boats.contains(boat) {
        bail!(
            "no interior for type {boat}; the data has {}",
            boats.join(", ")
        );
    }
    let room = pick_room(args, &vfs, boat)?;
    let mut cache = AssetCache::new();
    let room_data = Interior::load(&vfs, &mut cache, boat, room)?;
    let eye = pick_eye(args, &room_data)?;
    describe_room(boat, room, &room_data);
    let crew = load_crew(args, &vfs, &mut cache, boat, &room_data);
    let cue = crate::crew::CueRun::new(
        &vfs,
        crate::crew::Cue::parse(args.crew_cue.as_deref())?,
        &crew,
    );
    let (mut view, scene) = InteriorView::with_crew(room_data, crew);
    let built = t0.elapsed();

    let mut renderer = Renderer::new(renderer_options(args))?;
    renderer.set_exposure_settings(args.exposure_settings());
    println!(
        "adapter: {} | MSAA {}x",
        renderer.adapter_summary(),
        renderer.msaa_samples()
    );
    let t1 = Instant::now();
    let uploaded = renderer.upload_scene(&scene)?;
    view.bind(&uploaded);
    let upload = t1.elapsed();

    let camera = place_camera(args, &view, eye);
    let rendered = render_room(args, &mut renderer, &mut view, &uploaded, &camera, &cue)?;
    save_image(out, &rendered.image)?;
    report(args, &view, eye, &camera, &rendered, [built, upload]);
    println!("wrote {}", out.display());
    Ok(())
}

/// The camera at the eye point, looking and zooming as `--look-yaw`, `--look-pitch` and
/// `--zoom` say.
fn place_camera(args: &Args, view: &InteriorView, eye: usize) -> InteriorCamera {
    let mut camera = InteriorCamera::new(eye);
    camera.set_look(
        args.look_yaw.to_radians(),
        args.look_pitch.unwrap_or(0.0).to_radians(),
        &view.interior().eyes[eye],
    );
    camera.zoom_by(args.zoom);
    camera
}

/// What [`render_room`] made and how long its steps took.
struct Rendered {
    image: opensh_render::RgbaImage,
    prepare: std::time::Duration,
    first: std::time::Duration,
    second: std::time::Duration,
    stats: opensh_render::FrameStats,
}

/// Runs the crew's cue, prepares the room's frame and renders it twice (the first frame
/// pays the one-off costs; the second is the steady state).
fn render_room(
    args: &Args,
    renderer: &mut Renderer,
    view: &mut InteriorView,
    uploaded: &opensh_render::UploadedScene,
    camera: &InteriorCamera,
    cue: &crate::crew::CueRun,
) -> Result<Rendered> {
    let hull = HullAttitude {
        roll: args.roll.to_radians(),
        pitch: args.hull_pitch.to_radians(),
    };
    let state = demo_state(args);
    let mut instances = uploaded.instances.clone();
    let dt = 1.0 / 60.0;
    let steps = record_frames(args, view, cue, hull, dt);
    let input = InteriorInput {
        state: &state,
        hull,
        camera,
        night: args.night,
        time: steps as f64 * dt,
        light_level: 1.0,
        flood: opensh_render::RoomFlood {
            share: args.flood,
            leaking: args.leaking,
        },
        crew_attention: true,
    };
    let t2 = Instant::now();
    let prepared = view.prepare(&input, &mut instances);
    let prepare = t2.elapsed();
    let written = view.flush_crew(renderer);
    if written > 0 {
        println!("crew: {written} body and face meshes written");
        print_crew(view);
    }
    renderer.set_interior(Some(&prepared.frame()));
    if args.exposure_comp.is_none() {
        let mut settings = renderer.exposure_settings();
        settings.compensation_ev = prepared.exposure_compensation_ev;
        renderer.set_exposure_settings(settings);
    }
    let mut lighting = prepared.lighting;
    lighting.exposure *= args.exposure;
    let frame = FrameDesc {
        camera: prepared.camera,
        lighting,
        instances: &instances,
        delta_time: None,
    };
    let t3 = Instant::now();
    let image = renderer.render_image(&frame, args.width, args.height)?;
    let first = t3.elapsed();
    let t4 = Instant::now();
    let _ = renderer.render_image(&frame, args.width, args.height)?;
    let second = t4.elapsed();
    Ok(Rendered {
        image,
        prepare,
        first,
        second,
        stats: renderer.last_frame_stats(),
    })
}

/// Prints the eye, the timings and the frame's counts; `load_upload` is the time to
/// build the room and to upload it.
fn report(
    args: &Args,
    view: &InteriorView,
    eye: usize,
    camera: &InteriorCamera,
    rendered: &Rendered,
    load_upload: [std::time::Duration; 2],
) {
    let Rendered {
        image,
        prepare,
        first,
        second,
        stats,
    } = rendered;
    println!(
        "eye {} (camera {}), look {:.0}/{:.0} deg, zoom {:.2}, hull roll {:.0} pitch {:.0} deg, {}",
        view.interior().eyes[eye].name,
        view.interior().eyes[eye].camera,
        camera.yaw.to_degrees(),
        camera.pitch.to_degrees(),
        camera.zoom,
        args.roll,
        args.hull_pitch,
        if args.night { "night" } else { "day" }
    );
    println!(
        "timing: load {:.1} ms, upload {:.1} ms, prepare {:.3} ms, first frame+readback {:.1} ms, \
         second frame+readback {:.1} ms (record {:.2} ms)",
        load_upload[0].as_secs_f64() * 1e3,
        load_upload[1].as_secs_f64() * 1e3,
        prepare.as_secs_f64() * 1e3,
        first.as_secs_f64() * 1e3,
        second.as_secs_f64() * 1e3,
        stats.cpu_micros as f64 / 1e3,
    );
    println!(
        "frame: {} draw calls, {} instances, {} triangles, {}x{}",
        stats.draw_calls, stats.instances, stats.triangles, image.width, image.height
    );
}

/// The room asked for by `--room` (default the command room), checked against the boat.
fn pick_room(args: &Args, vfs: &Vfs, boat: &str) -> Result<Room> {
    let room = match &args.room {
        Some(r) => Room::parse(r).with_context(|| format!("--room {r}: cr, ct or rr"))?,
        None => Room::Command,
    };
    let rooms = interior::rooms_of(vfs, boat);
    if !rooms.contains(&room) {
        bail!("type {boat} has no {room:?} room here (rooms: {rooms:?})");
    }
    Ok(room)
}

/// The eye point asked for by `--eye` (camera number or name), else the default.
fn pick_eye(args: &Args, room_data: &Interior) -> Result<usize> {
    Ok(match &args.eye {
        Some(e) => match e.parse::<i32>() {
            Ok(i) => room_data.eye_by_camera(i),
            Err(_) => room_data.eye_by_name(e),
        }
        .with_context(|| format!("--eye {e}: no such eye"))?,
        None => room_data
            .default_eye()
            .context("the room has no eye points")?,
    })
}

/// Prints the room's parts, dials, lamps and eyes.
fn describe_room(boat: &str, room: Room, room_data: &Interior) {
    println!(
        "interior: type {boat} {room:?}: {} parts, {} triangles, {} dials, {} pendulums, {} lamps; eyes: {}",
        room_data.model.parts.len(),
        room_data.model.triangle_count(),
        room_data.dials.len(),
        room_data.pendulums.len(),
        room_data.lamps.len(),
        room_data
            .eyes
            .iter()
            .map(|e| format!("{} ({})", e.name, e.camera))
            .collect::<Vec<_>>()
            .join(", ")
    );
}

/// The crew of the room with `--crew`, else none.
fn load_crew(
    args: &Args,
    vfs: &Vfs,
    cache: &mut AssetCache,
    boat: &str,
    room_data: &Interior,
) -> CrewSet {
    if args.crew {
        let roster = crew::roster_label(boat)
            .map(|l| crew::read_roster(vfs, &crew::roster_path(l, 1)))
            .unwrap_or_default();
        let mut kit = CrewKit::new();
        let set = kit.crew_for(vfs, cache, &room_data.model, &roster, |s| {
            s.station.interior()
        });
        println!(
            "crew: {} figures ({}) from {} roster men; {} baked clips, {:.1} MB",
            set.figures.len(),
            set.figures
                .iter()
                .map(|f| format!("{:?}", f.station))
                .collect::<Vec<_>>()
                .join(", "),
            roster.len(),
            set.baked_clips().len(),
            kit.bytes() as f64 / 1e6
        );
        set
    } else {
        CrewSet::default()
    }
}

/// The game recorded frame by frame (two seconds at least, the crew running to
/// `--crew-time` under its cue at the end) and the room brought up to it once; returns
/// the step count.
fn record_frames(
    args: &Args,
    view: &mut InteriorView,
    cue: &crate::crew::CueRun,
    hull: HullAttitude,
    dt: f64,
) -> usize {
    let crew_steps = (args.crew_time.max(0.0) / dt).round() as usize;
    let steps = crew_steps.max(120);
    for k in 0..=steps {
        let j = (k + crew_steps).saturating_sub(steps);
        let cues = if k + crew_steps >= steps {
            cue.at(j, j as f64 * dt)
        } else {
            crew::CrewCues::default()
        };
        view.record(k as f64 * dt, &cues, hull);
    }
    steps
}

/// Prints each crew figure's clip, fade and face.
fn print_crew(view: &InteriorView) {
    for f in &view.crew().figures {
        println!(
            "  {:?}: clip {:?}{}, face {:?}",
            f.station,
            f.playing(),
            f.fading()
                .map_or(String::new(), |w| format!(" (fade {w:.2})")),
            f.face_state()
                .map(|s| (&s.expression, s.closed, s.mouth.a, s.mouth.b, s.mouth.f))
        );
    }
}
