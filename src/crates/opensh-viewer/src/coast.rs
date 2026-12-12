//! Coast view (`--terrain`): the land seen from the sea at a place given as `--at lat,lon`
//! or `--place <harbour>`, from the terrain database (`opensh_world`), the ground textures of
//! the season, the harbours' library pieces and the sea; headless screenshot with timings,
//! and an optional top-down map (`--map`) to check placement against the land mask.
//!
//! The glue here (streamer → renderer tiles, land cover → terrain look) is what the game
//! needs each frame; see `documentation/world.md`, "Using the terrain in a frame".

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use glam::{DVec3, Vec3};
use opensh_app::image_io::save_image;
use opensh_assets::AssetCache;
use opensh_core::coords::{GeoPos, WorldPos, bearing_vector};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::import::SceneImporter;
use opensh_render::{
    ColorSpace, FrameDesc, Renderer, RgbaImage, TerrainFrame, TerrainLook, TerrainTileDesc,
    TerrainTypeLook, TextureData,
};
use opensh_vfs::Vfs;
use opensh_world::tiles::{self, DbCells, LodSettings, TileMesh};
use opensh_world::{
    CellCache, LandCover, Locations, StreamEvents, TerrainDatabase, TerrainStreamer,
};

use crate::Args;
use crate::harbour::{self, Ground};

/// Default distance from the camera to the place (metres).
const DEFAULT_DISTANCE: f64 = 3_000.0;
/// Harbours within this distance of the place are built (metres).
const HARBOUR_RADIUS: f64 = 25_000.0;
/// Tiles that stay this far below sea level are not uploaded while the eye is above the
/// sea (the ocean covers them).
const HIDDEN_BELOW: f32 = -40.0;

/// Terrain heights for placing pieces: the tiles' own rule, on a private cell cache.
struct CellGround<'a> {
    db: &'a TerrainDatabase,
    cache: CellCache,
}

impl Ground for CellGround<'_> {
    fn height(&mut self, x: f64, z: f64) -> f64 {
        let mut src = DbCells {
            db: self.db,
            cache: &mut self.cache,
        };
        f64::from(tiles::height_at(&mut src, x, z))
    }
}

/// Parses `lat,lon` in degrees.
pub fn parse_lat_lon(s: &str) -> Result<GeoPos> {
    let (a, b) = s
        .split_once(',')
        .context("--at expects latitude,longitude in degrees")?;
    let lat: f64 = a.trim().parse().context("latitude")?;
    let lon: f64 = b.trim().parse().context("longitude")?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        bail!("--at {s}: out of range");
    }
    Ok(GeoPos::new(lon, lat, 0.0))
}

/// The ground textures of every terrain type for day `mmdd` (`Terrain.cfg`), deduplicated
/// into layers. Unreadable textures fall back to a flat tint.
pub fn terrain_look(vfs: &Vfs, cover: &LandCover, mmdd: u16) -> TerrainLook {
    let mut look = TerrainLook {
        layers: Vec::new(),
        types: Vec::new(),
        detail: None,
        tiles_per_km: cover.texturing.tiles_per_km,
        detail_factor: cover.texturing.detail_factor,
        low_max_height: cover.texturing.low_max_height,
        slope_start: cover.texturing.slope_start,
        slope_end: cover.texturing.slope_end,
    };
    let fallback = TerrainLook::default();
    let mut index: HashMap<String, Option<u32>> = HashMap::new();
    let mut layer = |path: &str, look: &mut TerrainLook| -> Option<u32> {
        let key = opensh_vfs::normalise(path);
        *index.entry(key).or_insert_with(|| {
            let img = vfs
                .read(path)
                .ok()
                .and_then(|b| opensh_formats::tga::decode(&b).ok());
            match img {
                Some(img) => {
                    look.layers.push(TextureData {
                        label: path.to_string(),
                        width: img.width,
                        height: img.height,
                        pixels: img.rgba,
                        color_space: ColorSpace::Srgb,
                    });
                    Some(look.layers.len() as u32 - 1)
                }
                None => {
                    tracing::warn!("terrain texture {path} missing or unreadable");
                    None
                }
            }
        })
    };
    let max = cover.max_type().min(15);
    for t in 0..=max {
        let Some(def) = cover.def_for(t, mmdd) else {
            look.types.push(fallback.types[0]);
            continue;
        };
        let ids = [
            layer(&def.textures[0], &mut look),
            layer(&def.textures[1], &mut look),
            layer(&def.textures[2], &mut look),
        ];
        if look.detail.is_none() {
            look.detail = layer(&def.textures[3], &mut look);
        }
        let mut ty = TerrainTypeLook::default();
        for (slot, id) in ids.iter().enumerate() {
            match id {
                Some(i) => match slot {
                    0 => ty.low = *i,
                    1 => ty.plain = *i,
                    _ => ty.slope = *i,
                },
                None => ty.tints[slot] = fallback.types[0].tints[slot],
            }
        }
        look.types.push(ty);
    }
    if look.layers.is_empty() {
        return fallback;
    }
    look
}

/// Uploads newly built tiles and frees evicted ones; returns how many were uploaded.
pub fn apply_events(
    renderer: &mut Renderer,
    events: &StreamEvents,
    lod: &LodSettings,
    eye_above_sea: bool,
) -> Result<usize> {
    let mut n = 0;
    for t in &events.loaded {
        if eye_above_sea && t.below(HIDDEN_BELOW) {
            continue;
        }
        renderer.add_terrain_tile(&tile_desc(t, lod))?;
        n += 1;
    }
    for k in &events.evicted {
        renderer.remove_terrain_tile(k.id());
    }
    Ok(n)
}

/// The renderer's view of a built tile.
pub fn tile_desc<'a>(t: &'a TileMesh, lod: &LodSettings) -> TerrainTileDesc<'a> {
    TerrainTileDesc {
        id: t.key.id(),
        origin: t.origin,
        spacing: t.spacing,
        side: t.side,
        heights: &t.heights,
        coarse: &t.coarse,
        normals: &t.normals,
        attributes: &t.attributes,
        types: t.types,
        morph: lod.morph_range(t.key.level),
    }
}

/// Where the camera stands: `distance` from the place towards `bearing` (from the camera to
/// the place), or, without a bearing, in the direction with the most open water.
fn camera_position(
    ground: &mut dyn Ground,
    target: DVec3,
    distance: f64,
    bearing: Option<f64>,
) -> (DVec3, f64) {
    let at = |b: f64, d: f64| target - bearing_vector(b) * d;
    if let Some(b) = bearing {
        return (at(b, distance), b);
    }
    let mut best = (f64::MIN, 180.0);
    for k in 0..24 {
        let b = 180.0 + f64::from(k) * 15.0;
        let mut score = 0.0;
        for (f, w) in [(1.0, 4.0), (0.85, 2.0), (0.7, 1.0), (0.5, 1.0), (1.3, 1.0)] {
            let p = at(b, distance * f);
            if ground.height(p.x, p.z) < -1.0 {
                score += w;
            }
        }
        if score > best.0 {
            best = (score, b);
        }
    }
    (at(best.1, distance), best.1.rem_euclid(360.0))
}

/// Renders the coast view to `out`.
pub fn screenshot(args: &Args, out: &Path) -> Result<()> {
    let t0 = Instant::now();
    let vfs = opensh_app::data::open_vfs(&args.data)?;
    let db = Arc::new(TerrainDatabase::open(&vfs)?);
    let cover = LandCover::open(&vfs)
        .map_err(|e| tracing::warn!("land cover: {e}"))
        .ok()
        .map(Arc::new);
    let locations = Locations::open(&vfs).unwrap_or_default();
    let (target_geo, label) = match (&args.at, &args.place) {
        (Some(at), _) => (parse_lat_lon(at)?, format!("lat/lon {at}")),
        (None, Some(name)) => {
            let l = locations
                .find(name)
                .with_context(|| format!("no harbour named like {name:?} in Locations.cfg"))?;
            (l.pos, l.name.clone().unwrap_or_default())
        }
        (None, None) => bail!("--terrain needs --at <lat,lon> or --place <harbour name>"),
    };
    let mut ground = CellGround {
        db: &db,
        cache: CellCache::new(16),
    };
    let target = WorldPos::from_geo(target_geo).0;
    let target_h = ground.height(target.x, target.z);
    let distance = args.distance.map_or(DEFAULT_DISTANCE, f64::from);
    let (eye_xz, bearing) = camera_position(&mut ground, target, distance, args.bearing);
    let eye = DVec3::new(eye_xz.x, args.eye_height, eye_xz.z);
    let origin = DVec3::new(eye.x, 0.0, eye.z);
    let setup = t0.elapsed();
    println!(
        "coast view: {label}, ground at the place {target_h:.1} m; camera {distance:.0} m away looking along bearing {bearing:.0} deg, eye {:.1} m, ground under the eye {:.1} m",
        args.eye_height,
        ground.height(eye.x, eye.z)
    );

    // Terrain tiles.
    let lod = LodSettings {
        range: args.terrain_range,
        ..LodSettings::default()
    };
    let workers = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 8));
    let mut streamer = TerrainStreamer::spawn(db.clone(), cover.clone(), lod, workers);
    let t1 = Instant::now();
    let mut events = streamer.update(eye);
    let more = streamer.wait(Duration::from_secs(120));
    events.loaded.extend(more.loaded);
    events.evicted.extend(more.evicted);
    let stream_time = t1.elapsed();
    let st = streamer.stats();

    let mut renderer = Renderer::new(crate::renderer_options(args))?;
    renderer.set_exposure_settings(args.exposure_settings());
    let lod = *streamer.settings();
    let uploaded_start = Instant::now();
    let uploaded = apply_events(&mut renderer, &events, &lod, eye.y > 0.0)?;
    let upload_time = uploaded_start.elapsed();
    let mmdd = args.date.map_or(701, |d| (d % 10_000) as u16);
    if let Some(cover) = &cover {
        renderer.set_terrain_look(&terrain_look(&vfs, cover, mmdd))?;
    }
    let ids: Vec<u64> = streamer.draw_list().iter().map(|k| k.id()).collect();
    renderer.set_terrain(Some(&TerrainFrame {
        origin,
        tiles: &ids,
    }));
    let vertex_bytes: usize = events
        .loaded
        .iter()
        .filter(|t| !(eye.y > 0.0 && t.below(HIDDEN_BELOW)))
        .map(|t| (t.side as usize).pow(2) * 36)
        .sum();

    // Harbours.
    let t2 = Instant::now();
    let mut cache = AssetCache::new();
    let mut importer = SceneImporter::new();
    let mut harbours = harbour::Harbours::default();
    if !args.no_harbours {
        harbours = harbour::build(
            &vfs,
            &mut cache,
            &locations,
            target,
            HARBOUR_RADIUS,
            origin,
            &mut ground,
        )?;
        for m in &harbours.models {
            importer.add_model(m, glam::Mat4::IDENTITY);
        }
    }
    let scene_desc = importer.finish();
    let scene = renderer.upload_scene(&scene_desc)?;
    let harbour_time = t2.elapsed();
    println!(
        "harbours: {} locations ({}), {} pieces placed, {} settlement pieces dropped, {} unresolved; {} models, {} instances; {:.0} ms",
        harbours.used.len(),
        harbours.used.join(", "),
        harbours.placements.len(),
        harbours.dropped,
        harbours.unresolved,
        harbours.models.len(),
        scene.instances.len(),
        harbour_time.as_secs_f64() * 1e3
    );

    // The sea.
    if !args.no_sea {
        let sea = crate::seascape::SeaSettings {
            ocean: true,
            wind: args.wind.clamp(0.0, crate::seascape::MAX_WIND),
            wind_heading: args.wind_heading,
            seed: args.sea_seed,
            under_way: false,
            speed_kn: 0.0,
            smoke: false,
            fire: false,
        };
        let grids = opensh_app::sea::evaluate(sea.sea_state(), args.sea_seed, args.time)?;
        renderer.set_ocean(Some(&grids.ocean_frame(origin)))?;
    }

    // Camera: at the eye, looking at the place (a little above its ground).
    let look_at = DVec3::new(target.x, target_h.max(0.0) + 10.0, target.z) - origin;
    let eye_local = (eye - origin).as_vec3();
    let mut camera = Camera::look_at(
        eye_local,
        look_at.as_vec3(),
        DEFAULT_FOV_Y,
        0.5,
        (lod.range * 1.6) as f32,
    );
    if let Some(p) = args.look_pitch {
        let fwd = (look_at.as_vec3() - eye_local) * Vec3::new(1.0, 0.0, 1.0);
        let dir =
            fwd.normalize_or(Vec3::NEG_Z) * p.to_radians().cos() + Vec3::Y * p.to_radians().sin();
        camera = Camera::look_at(
            eye_local,
            eye_local + dir,
            camera.fov_y,
            camera.near,
            camera.far,
        );
    }
    let frame = FrameDesc {
        lighting: args.sun().lighting(),
        ..scene.frame(camera)
    };
    let t3 = Instant::now();
    let image = renderer.render_image(&frame, args.width, args.height)?;
    let first = t3.elapsed();
    let stats = renderer.last_frame_stats();
    // Steady state with and without the terrain (frame + readback).
    let time_frames = |r: &mut Renderer| -> Result<f64> {
        let n = 8;
        let t = Instant::now();
        for _ in 0..n {
            r.render_image(&frame, args.width, args.height)?;
        }
        Ok(t.elapsed().as_secs_f64() * 1e3 / f64::from(n))
    };
    let with_terrain = time_frames(&mut renderer)?;
    renderer.set_terrain(None);
    let without = time_frames(&mut renderer)?;
    save_image(out, &image)?;
    println!(
        "terrain: {} tiles wanted, {} drawn ({} uploaded, {} hidden under the sea), {:.2} ms per tile on {workers} workers, streaming {:.0} ms, upload {:.0} ms, vertex data {:.1} MB",
        st.wanted,
        stats.terrain_tiles,
        uploaded,
        events.loaded.len() - uploaded,
        st.mean_build_ms,
        stream_time.as_secs_f64() * 1e3,
        upload_time.as_secs_f64() * 1e3,
        vertex_bytes as f64 / 1e6
    );
    println!(
        "frame: {} draw calls, {} triangles ({} terrain, {} ocean), {} instances; first frame {:.1} ms; {}x{}: {:.2} ms per frame with terrain, {:.2} ms without (incl. readback); setup {:.0} ms",
        stats.draw_calls,
        stats.triangles,
        stats.terrain_triangles,
        stats.ocean_triangles,
        stats.instances,
        first.as_secs_f64() * 1e3,
        args.width,
        args.height,
        with_terrain,
        without,
        setup.as_secs_f64() * 1e3
    );
    if let Some(map) = &args.map {
        let img = overview_map(&mut ground, target, eye, &harbours, args.map_radius);
        save_image(map, &img)?;
        println!("wrote {}", map.display());
    }
    println!("wrote {}", out.display());
    Ok(())
}

/// A top-down map around `target` (north up, `radius` metres each way, 512 px): terrain
/// height as colour (sea blue by depth, land green to brown, the 0 m line white), harbour
/// pieces red (settlement pieces orange), the camera yellow with its view line.
fn overview_map(
    ground: &mut dyn Ground,
    target: DVec3,
    eye: DVec3,
    harbours: &harbour::Harbours,
    radius: f64,
) -> RgbaImage {
    let n = 512u32;
    let scale = 2.0 * radius / f64::from(n);
    let mut px = vec![0u8; (n * n * 4) as usize];
    let mut heights = vec![0.0f64; (n * n) as usize];
    for y in 0..n {
        for x in 0..n {
            let wx = target.x - radius + (f64::from(x) + 0.5) * scale;
            let wz = target.z - radius + (f64::from(y) + 0.5) * scale;
            heights[(y * n + x) as usize] = ground.height(wx, wz);
        }
    }
    for y in 0..n {
        for x in 0..n {
            let h = heights[(y * n + x) as usize];
            let c = if h < 0.0 {
                let t = (-h / 60.0).clamp(0.0, 1.0);
                [
                    (60.0 - 40.0 * t) as u8,
                    (110.0 - 70.0 * t) as u8,
                    (180.0 - 70.0 * t) as u8,
                ]
            } else {
                let t = (h / 300.0).clamp(0.0, 1.0);
                [
                    (80.0 + 110.0 * t) as u8,
                    (150.0 - 30.0 * t) as u8,
                    (70.0 + 20.0 * t) as u8,
                ]
            };
            // The waterline.
            let right = heights[(y * n + (x + 1).min(n - 1)) as usize];
            let down = heights[((y + 1).min(n - 1) * n + x) as usize];
            let c = if (h >= 0.0) != (right >= 0.0) || (h >= 0.0) != (down >= 0.0) {
                [255, 255, 255]
            } else {
                c
            };
            let i = ((y * n + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    let mut dot = |wx: f64, wz: f64, c: [u8; 3], r: i32| {
        let fx = ((wx - target.x + radius) / scale) as i32;
        let fy = ((wz - target.z + radius) / scale) as i32;
        for dy in -r..=r {
            for dx in -r..=r {
                let (x, y) = (fx + dx, fy + dy);
                if x >= 0 && y >= 0 && (x as u32) < n && (y as u32) < n {
                    let i = ((y as u32 * n + x as u32) * 4) as usize;
                    px[i..i + 3].copy_from_slice(&c);
                }
            }
        }
    };
    for p in &harbours.placements {
        let c = if p.on_land {
            [255, 150, 0]
        } else {
            [220, 20, 20]
        };
        dot(p.world.x, p.world.z, c, 0);
    }
    for k in 0..=40 {
        let t = f64::from(k) / 40.0;
        dot(
            eye.x + (target.x - eye.x) * t,
            eye.z + (target.z - eye.z) * t,
            [255, 240, 0],
            0,
        );
    }
    dot(eye.x, eye.z, [255, 240, 0], 3);
    dot(target.x, target.z, [255, 255, 255], 2);
    RgbaImage {
        width: n,
        height: n,
        pixels: px,
    }
}
