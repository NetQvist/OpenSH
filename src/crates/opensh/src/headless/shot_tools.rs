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
    let dir = std::env::var_os("OPENSH_BUILD")
        .filter(|v| !v.is_empty())
        .map_or_else(
            || PathBuf::from("tools/local/screenshots"),
            |b| PathBuf::from(b).join("screenshots"),
        );
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    dir.join(format!("screenshot-{secs}.png"))
}

pub use opensh_app::image_io::save_image;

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
