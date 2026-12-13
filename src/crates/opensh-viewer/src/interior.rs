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
    let room = match &args.room {
        Some(r) => Room::parse(r).with_context(|| format!("--room {r}: cr, ct or rr"))?,
        None => Room::Command,
    };
    let rooms = interior::rooms_of(&vfs, boat);
    if !rooms.contains(&room) {
        bail!("type {boat} has no {room:?} room here (rooms: {rooms:?})");
    }
    let mut cache = AssetCache::new();
    let room_data = Interior::load(&vfs, &mut cache, boat, room)?;
    let eye = match &args.eye {
        Some(e) => match e.parse::<i32>() {
            Ok(i) => room_data.eye_by_camera(i),
            Err(_) => room_data.eye_by_name(e),
        }
        .with_context(|| format!("--eye {e}: no such eye"))?,
        None => room_data
            .default_eye()
            .context("the room has no eye points")?,
    };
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
    let crew = if args.crew {
        let roster = crew::roster_label(boat)
            .map(|l| crew::read_roster(&vfs, &crew::roster_path(l, 1)))
            .unwrap_or_default();
        let mut kit = CrewKit::new();
        let set = kit.crew_for(&vfs, &mut cache, &room_data.model, &roster, |s| {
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
    };
    let cue = crate::crew::CueRun::new(
        &vfs,
        crate::crew::Cue::parse(args.crew_cue.as_deref())?,
        &crew,
    );
    let (mut view, scene) = InteriorView::with_crew(room_data, crew);
    view.set_crew_time(0.0);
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
    view.bind_crew(&uploaded);
    let upload = t1.elapsed();

    let mut camera = InteriorCamera::new(eye);
    let eye_data = &view.interior().eyes[eye];
    camera.set_look(
        args.look_yaw.to_radians(),
        args.look_pitch.unwrap_or(0.0).to_radians(),
        eye_data,
    );
    camera.zoom_by(args.zoom);
    let hull = HullAttitude {
        roll: args.roll.to_radians(),
        pitch: args.hull_pitch.to_radians(),
    };
    let state = demo_state(args);
    let mut instances = uploaded.instances.clone();
    let input = InteriorInput {
        state: &state,
        hull,
        camera: &camera,
        night: args.night,
        dt: 1.0 / 60.0,
        light_level: 1.0,
    };
    // Let the hanging items settle under the hull's tilt (two simulated seconds) while
    // the crew runs to `--crew-time` under its cue.
    let crew_steps = (args.crew_time.max(0.0) / f64::from(input.dt)).round() as usize;
    let steps = crew_steps.max(119);
    for k in 0..steps {
        if k + crew_steps >= steps {
            let j = k + crew_steps - steps;
            view.set_crew_time(j as f64 * f64::from(input.dt));
            view.set_crew_cues(cue.at(j, j as f64 * f64::from(input.dt)));
        } else {
            view.set_crew_time(0.0);
        }
        view.prepare(&input, &mut instances);
    }
    view.set_crew_cues(cue.at(crew_steps, args.crew_time));
    let t2 = Instant::now();
    let prepared = view.prepare(&input, &mut instances);
    let prepare = t2.elapsed();
    let written = view.flush_crew(&mut renderer);
    if written > 0 {
        println!("crew: {written} body and face meshes written");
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
    let stats = renderer.last_frame_stats();
    save_image(out, &image)?;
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
        built.as_secs_f64() * 1e3,
        upload.as_secs_f64() * 1e3,
        prepare.as_secs_f64() * 1e3,
        first.as_secs_f64() * 1e3,
        second.as_secs_f64() * 1e3,
        stats.cpu_micros as f64 / 1e3,
    );
    println!(
        "frame: {} draw calls, {} instances, {} triangles, {}x{}",
        stats.draw_calls, stats.instances, stats.triangles, image.width, image.height
    );
    println!("wrote {}", out.display());
    Ok(())
}
