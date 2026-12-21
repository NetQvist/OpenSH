use super::*;

/// What a still shows: the session, its snapshot and the view.
#[derive(Clone, Copy)]
pub(super) struct Shown<'a> {
    pub(super) session: &'a Session,
    pub(super) snap: &'a Snapshot,
    pub(super) view: &'a View,
}

/// Mean time (ms) of `n` headless frames of `desc`.
pub(super) fn time_frames(
    renderer: &mut Renderer,
    desc: &FrameDesc<'_>,
    n: u32,
    args: &Args,
) -> Result<f64> {
    let start = Instant::now();
    for _ in 0..n {
        renderer.render_image(desc, args.width, args.height)?;
    }
    Ok(start.elapsed().as_secs_f64() * 1e3 / f64::from(n))
}

/// Where the next in-game screenshot goes: `$OPENSH_BUILD/screenshots/`, else
/// `tools/local/screenshots/`, named by the time.
pub fn screenshot_path() -> PathBuf {
    let dir = opensh_core::env::path("OPENSH_BUILD").map_or_else(
        || PathBuf::from("tools/local/screenshots"),
        |b| b.join("screenshots"),
    );
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    dir.join(format!("screenshot-{secs}.png"))
}

pub use opensh_app::image_io::save_image;

/// Fails on a still's frame with `faults` (GPU errors; the bad texels `--frame-dump`
/// found), so an automated run does not pass on a picture that happens to look right.
pub(super) fn check_frame(faults: &[String]) -> Result<()> {
    anyhow::ensure!(
        faults.is_empty(),
        "the frame is faulty: {}",
        faults.join("; ")
    );
    Ok(())
}

/// The pennants `--pennants` asks for (`kind:tonnage` or `plane`, comma-separated),
/// loaded.
pub(super) fn flown_pennants(
    world: &mut World,
    renderer: &mut Renderer,
    vfs: &opensh_vfs::Vfs,
    spec: Option<&str>,
) -> Result<Vec<String>> {
    use opensh_assets::pennants::PennantKind;
    let mut names = Vec::new();
    for item in spec.unwrap_or_default().split(',').map(str::trim) {
        if item.is_empty() {
            continue;
        }
        let (kind, tons) = item.split_once(':').unwrap_or((item, "0"));
        let kind = match kind {
            "cargo" => PennantKind::Cargo,
            "tanker" => PennantKind::Tanker,
            "troop" => PennantKind::Troop,
            "war" => PennantKind::War,
            "plane" => PennantKind::Plane,
            other => anyhow::bail!("--pennants: unknown kind `{other}`"),
        };
        let tons: f64 = tons
            .parse()
            .with_context(|| format!("--pennants: bad tonnage `{tons}`"))?;
        match world.pennant_for(vfs, kind, tons) {
            Some(n) => names.push(n),
            None => tracing::warn!("--pennants: the data has no pennant for {item}"),
        }
    }
    world.prepare_pennants(renderer, vfs, &names);
    Ok(names)
}

/// The units' debug labels (`--unit-labels`, where the 3D view `shown`) and list
/// (`--unit-list`) blended over the still `image`, for the frame's camera
/// (`documentation/game/debug.md`).
pub(super) fn unit_debug_overlay(
    image: &mut RgbaImage,
    args: &Args,
    (session, snap): (&Session, &Snapshot),
    frame: &crate::view::ViewFrame,
    shown: bool,
) {
    use opensh_hud::unit_debug as ud;
    use opensh_player::unit_debug::Detail;
    let detail = args
        .unit_labels
        .as_deref()
        .and_then(Detail::parse)
        .filter(|_| shown)
        .unwrap_or(Detail::Off);
    let banner = !shown && args.map_reveal.is_some();
    if detail == Detail::Off && !args.unit_list && !banner {
        return;
    }
    let view = opensh_sim::debug_view::DebugView::capture(&session.state);
    let (w, h) = (image.width, image.height);
    let scale = if h >= 1000 { 2 } else { 1 };
    let mut c = opensh_render::overlay::OverlayCanvas::new(w, h);
    let eye = frame.origin + frame.camera.position.as_dvec3();
    let range = args.unit_range_km.max(0.1) * 1000.0;
    if detail != Detail::Off {
        let input = ud::UnitInput {
            snap,
            view: &view,
            position_of: &|_| None,
            from: eye,
            range,
        };
        let units = ud::label_units(&input, detail);
        let proj = ud::Projector::new(&frame.camera, frame.origin, (w, h));
        let ls = ud::label_scale(h);
        let placed = ud::layout(&units, &proj, ls);
        ud::draw_labels(&mut c, &units, &placed, &proj, ls);
    }
    let s = scale as i32;
    let mut top = 8 * s;
    if banner {
        top = ud::draw_banner(&mut c, (8 * s, top), scale) + 2 * s;
    }
    if args.unit_list {
        let from = snap
            .player
            .as_ref()
            .and_then(|p| snap.unit(p.id))
            .map_or(eye, |u| u.position);
        let input = ud::UnitInput {
            snap,
            view: &view,
            position_of: &|_| None,
            from,
            range,
        };
        let rows = ud::list_rows(h, top, scale);
        ud::draw_unit_list(&mut c, &ud::list_lines(&input, rows), (8 * s, top), scale);
    }
    for (d, s) in image
        .pixels
        .chunks_exact_mut(4)
        .zip(c.image().pixels.chunks_exact(4))
    {
        let a = u32::from(s[3]);
        if a == 0 {
            continue;
        }
        for (dc, sc) in d.iter_mut().zip(s).take(3) {
            *dc = ((u32::from(*sc) * a + u32::from(*dc) * (255 - a)) / 255) as u8;
        }
    }
}
