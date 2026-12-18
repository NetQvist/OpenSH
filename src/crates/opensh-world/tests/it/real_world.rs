//! Real-data tests for the world crate, group `real_world`. Ignored by default; run with
//! `cargo test -p opensh-world --release --test real_world -- --ignored --nocapture`.
//! Writes PNGs of decoded cells with their coastlines to `tools/local/world/` (gitignored)
//! for visual checks.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use glam::DVec2;
use opensh_core::coords::GeoPos;
use opensh_testkit::data_sets;
use opensh_world::terrain::{MASK_PER_DEGREE, MaskClass, cells_around};
use opensh_world::{CellCache, CellId, SeaRegion, SeaRegions, TerrainCell, TerrainDatabase};

fn out_dir() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/local/world");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const SCALE: usize = 2;

/// Mask and relief as colours (sea blue by depth, land green to brown by height, unknown
/// mask values magenta), coastlines in red; north up.
fn render(cell: &TerrainCell, path: &Path) {
    let side = MASK_PER_DEGREE + 1;
    let n = side * SCALE;
    let mut img = image::RgbImage::new(n as u32, n as u32);
    let (sw, ne) = cell.bounds();
    for py in 0..n {
        for px in 0..n {
            let (x, y) = (px / SCALE, py / SCALE);
            let lon = sw.x + x as f64 / MASK_PER_DEGREE as f64;
            let lat = ne.y - y as f64 / MASK_PER_DEGREE as f64;
            let h = cell.height_at(GeoPos::new(lon, lat, 0.0));
            let c = match cell.mask_class(x, y) {
                MaskClass::Sea => {
                    let t = (-h / 200.0).clamp(0.0, 1.0);
                    [
                        (40.0 - 30.0 * t) as u8,
                        (90.0 - 60.0 * t) as u8,
                        (170.0 - 80.0 * t) as u8,
                    ]
                }
                MaskClass::Land => {
                    let t = (h / 400.0).clamp(0.0, 1.0);
                    [
                        (70.0 + 120.0 * t) as u8,
                        (140.0 - 20.0 * t) as u8,
                        (60.0 + 20.0 * t) as u8,
                    ]
                }
                MaskClass::Other(_) => [200, 150, 60], // OAE's 255 land
            };
            img.put_pixel(px as u32, py as u32, image::Rgb(c));
        }
    }
    let to_px = |p: DVec2| {
        DVec2::new(
            (p.x - sw.x) * MASK_PER_DEGREE as f64 * SCALE as f64,
            (ne.y - p.y) * MASK_PER_DEGREE as f64 * SCALE as f64,
        ) + DVec2::splat(SCALE as f64 * 0.5)
    };
    for line in cell.coastlines() {
        let mut pts: Vec<DVec2> = line.points.iter().map(|&p| to_px(p)).collect();
        if line.closed {
            pts.push(pts[0]);
        }
        for w in pts.windows(2) {
            let steps = (w[1] - w[0]).abs().max_element().ceil().max(1.0) as usize;
            for s in 0..=steps {
                let p = w[0].lerp(w[1], s as f64 / steps as f64);
                if p.x >= 0.0 && p.y >= 0.0 && (p.x as usize) < n && (p.y as usize) < n {
                    img.put_pixel(p.x as u32, p.y as u32, image::Rgb([255, 30, 30]));
                }
            }
        }
    }
    img.save(path).unwrap();
}

/// Opens each set, decodes the Brittany and Kiel cells (plus OAE's marked Ontario cell),
/// writes PNGs, checks coastline continuity across a cell edge and prints timings.
#[test]
#[ignore]
fn real_world_cells_and_coastlines() {
    let dir = out_dir();
    for (label, vfs) in data_sets() {
        let t = Instant::now();
        let db = TerrainDatabase::open(&vfs).unwrap();
        let t_open = t.elapsed();
        let names = ["W005N049", "E010N055", "W004N049", "W080N044"];
        let mut cells = Vec::new();
        for name in names {
            let id = CellId::parse(name).unwrap();
            let t = Instant::now();
            let cell = db.load_cell(id).unwrap();
            let t_load = t.elapsed();
            let t = Instant::now();
            let lines = cell.coastlines();
            let t_coast = t.elapsed();
            let points: usize = lines.iter().map(|l| l.points.len()).sum();
            let closed = lines.iter().filter(|l| l.closed).count();
            println!(
                "[{label}] {name}: load {:.2} ms, coastlines {:.2} ms: {} lines ({closed} closed, {points} points), land {:.1} %",
                t_load.as_secs_f64() * 1e3,
                t_coast.as_secs_f64() * 1e3,
                lines.len(),
                cell.land_fraction() * 100.0
            );
            render(&cell, &dir.join(format!("{label}_{name}.png")));
            cells.push(cell);
        }
        println!(
            "[{label}] open (index parse) {:.1} ms",
            t_open.as_secs_f64() * 1e3
        );
        // OAE turned western Lake Ontario from land into water; 255 counts as land.
        let ontario = &cells[3];
        println!(
            "[{label}] W080N044 land {:.1} %",
            ontario.land_fraction() * 100.0
        );
        // Brest is on land in its cell; the cell mixes land and sea.
        let brest = &cells[0];
        assert!((0.2..0.8).contains(&brest.land_fraction()));
        assert!(
            brest
                .height_at(GeoPos::new(-4.0 - 0.5, 48.6, 0.0))
                .is_finite()
        );
        // Open coastline ends on the shared edge lon = -4 agree between the two cells.
        let on_edge = |cell: &TerrainCell| -> BTreeSet<i64> {
            cell.coastlines()
                .iter()
                .filter(|l| !l.closed)
                .flat_map(|l| [l.points[0], *l.points.last().unwrap()])
                .filter(|p| (p.x + 4.0).abs() < 1e-9)
                .map(|p| (p.y * 1e6).round() as i64)
                .collect()
        };
        let (a, b) = (on_edge(&cells[0]), on_edge(&cells[2]));
        println!(
            "[{label}] coastline ends on lon -4: {} / {}",
            a.len(),
            b.len()
        );
        assert_eq!(a, b, "{label}");
    }
}

/// Every stock cell decodes through the database; cache and streaming order behave.
#[test]
#[ignore]
fn real_world_streaming() {
    for (label, vfs) in data_sets() {
        let db = TerrainDatabase::open(&vfs).unwrap();
        let mut cache = CellCache::new(25);
        let t = Instant::now();
        let around = cells_around(GeoPos::new(-4.49, 48.38, 0.0), 2);
        for &id in &around {
            cache.get_or_load(&db, id).unwrap();
        }
        let cold = t.elapsed();
        let t = Instant::now();
        for &id in &around {
            cache.get_or_load(&db, id).unwrap();
        }
        let warm = t.elapsed();
        // Decoding on several threads at once (positional reads).
        let t = Instant::now();
        let ids: Vec<CellId> = cells_around(GeoPos::new(10.15, 54.34, 0.0), 3);
        std::thread::scope(|s| {
            for chunk in ids.chunks(ids.len().div_ceil(4)) {
                let db = &db;
                s.spawn(move || {
                    for &id in chunk {
                        db.load_cell(id).unwrap();
                    }
                });
            }
        });
        let parallel = t.elapsed();
        println!(
            "[{label}] 25 cells around Brest: cold {:.1} ms ({:.2} ms/cell), cached {:.3} ms; \
             49 cells around Kiel on 4 threads {:.1} ms",
            cold.as_secs_f64() * 1e3,
            cold.as_secs_f64() * 1e3 / 25.0,
            warm.as_secs_f64() * 1e3,
            parallel.as_secs_f64() * 1e3
        );
        assert_eq!(cache.len(), 25);
    }
}

/// Sea regions at known places agree with `env.md`.
#[test]
#[ignore]
fn real_world_sea_regions() {
    for (label, vfs) in data_sets() {
        let regions = SeaRegions::open(&vfs).unwrap();
        let at = |lon, lat| regions.region_at(GeoPos::new(lon, lat, 0.0));
        assert_eq!(at(-20.0, 45.0), SeaRegion::Atlantic, "{label}");
        assert_eq!(at(5.0, 40.0), SeaRegion::Mediterranean, "{label}");
        assert_eq!(at(0.0, 75.0), SeaRegion::Arctic, "{label}");
        assert_eq!(at(10.0, 50.0), SeaRegion::Land, "{label}");
        assert_eq!(
            at(34.0, 43.0),
            SeaRegion::Atlantic,
            "{label}: the Black Sea is type 0"
        );
        assert_eq!(at(-150.0, 10.0), SeaRegion::Atlantic, "{label}: Pacific");
        println!("[{label}] sea regions ok");
    }
}

/// Survey for the relief → metres scale: every land unit (types 400..499) of every mission
/// and campaign layer with its `Height` (metres, written by the mission editor) and the raw
/// relief bytes around its position. Writes `tools/local/analysis/relief/<set>_units.csv`
/// (one row per unit: set, file, type, lon, lat, height, mask, the fractional raw-grid
/// coordinates for sample offset 2, then the 4 x 4 raw bytes around the point, row-major,
/// starting at floor - 1), for offline fitting.
#[test]
#[ignore]
fn real_world_relief_survey() {
    use opensh_formats::ini::{Comments, Ini};
    use std::fmt::Write as _;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/local/analysis/relief");
    std::fs::create_dir_all(&dir).unwrap();
    for (label, vfs) in data_sets() {
        let db = TerrainDatabase::open(&vfs).unwrap();
        let mut cache = CellCache::new(64);
        let mut csv = String::new();
        let mut rows = 0;
        for entry in vfs.files_with_extension("mis") {
            let Ok(bytes) = vfs.read(&entry.path) else {
                continue;
            };
            let ini = Ini::parse(&bytes, Comments::Inline);
            let file = entry.path.rsplit('/').next().unwrap_or("").to_string();
            for s in &ini.sections {
                let (Some(t), Some(x), Some(z), Some(h)) = (
                    s.get_i64("Type"),
                    s.get_f64("Long"),
                    s.get_f64("Lat"),
                    s.get_f64("Height"),
                ) else {
                    continue;
                };
                if !(400..500).contains(&t) {
                    continue;
                }
                let (lon, lat) = (x / 120_000.0, z / 120_000.0);
                if !(-180.0..180.0).contains(&lon) || !(-89.0..89.0).contains(&lat) {
                    continue;
                }
                let id = CellId::containing(lon, lat);
                let Ok(cell) = cache.get_or_load(&db, id) else {
                    continue;
                };
                let fx = 2.0 + (lon - f64::from(id.west)) * 120.0;
                let fy = 2.0 + (f64::from(id.north) - lat) * 120.0;
                let mask = cell.mask_at(GeoPos::new(lon, lat, 0.0));
                let m = match mask {
                    MaskClass::Sea => 0,
                    MaskClass::Land => 1,
                    MaskClass::Other(v) => i32::from(v),
                };
                let _ = write!(
                    csv,
                    "{label},{file},{t},{lon:.6},{lat:.6},{h:.3},{m},{fx:.4},{fy:.4}"
                );
                let (x0, y0) = (fx.floor() as usize - 1, fy.floor() as usize - 1);
                let raw = cell.relief();
                for yy in y0..y0 + 4 {
                    for xx in x0..x0 + 4 {
                        let _ = write!(csv, ",{}", raw[yy.min(125) * 126 + xx.min(125)]);
                    }
                }
                csv.push('\n');
                rows += 1;
            }
        }
        std::fs::write(dir.join(format!("{label}_units.csv")), csv).unwrap();
        // Lake surfaces (flat, so one byte each): the most common relief byte in a 7 x 7
        // block of samples around a point inside the lake (positions: general geography).
        let lakes: [(&str, f64, f64); 36] = [
            ("sea:DoggerBank", 2.0, 54.8),
            ("sea:NorthSeaCentral", 3.0, 56.5),
            ("sea:NorwegianTrench", 4.5, 58.6),
            ("sea:ChannelWest", -3.0, 49.9),
            ("sea:CelticSea", -7.0, 50.0),
            ("sea:BiscayAbyssal", -6.0, 45.5),
            ("sea:MidAtlanticRidge", -29.0, 45.0),
            ("sea:AtlanticAbyssal", -40.0, 35.0),
            ("sea:GotlandDeep", 20.0, 57.3),
            ("sea:AdriaticNorth", 13.0, 45.0),
            ("sea:PersianGulf", 51.5, 27.0),
            ("sea:IonianAbyssal", 19.0, 36.0),
            ("Ladoga", 31.5, 61.0),
            ("Onega", 35.5, 61.7),
            ("Vanern", 13.2, 58.9),
            ("Neagh", -6.42, 54.62),
            ("Garda", 10.68, 45.62),
            ("Balaton", 17.75, 46.85),
            ("Geneva", 6.55, 46.45),
            ("Constance", 9.4, 47.6),
            ("Ontario", -77.8, 43.6),
            ("Erie", -81.2, 42.2),
            ("Michigan", -87.0, 43.5),
            ("Superior", -87.5, 47.7),
            ("Winnipeg", -97.8, 52.5),
            ("Baikal", 108.0, 53.2),
            ("Malawi", 34.6, -12.0),
            ("Victoria", 33.0, -1.0),
            ("Kivu", 29.2, -2.0),
            ("GreatSalt", -112.5, 41.1),
            ("IssykKul", 77.3, 42.4),
            ("Van", 42.9, 38.6),
            ("Tana", 37.3, 12.0),
            ("Sevan", 45.3, 40.35),
            ("Tahoe", -120.03, 39.1),
            ("Titicaca", -69.4, -15.8),
        ];
        for (name, lon, lat) in lakes {
            let id = CellId::containing(lon, lat);
            let Ok(cell) = cache.get_or_load(&db, id) else {
                continue;
            };
            let fx = 3.0 + (lon - f64::from(id.west)) * 120.0;
            let fy = 3.0 + (f64::from(id.north) - lat) * 120.0;
            let mut counts = [0u32; 256];
            for dy in -3i32..=3 {
                for dx in -3i32..=3 {
                    let x = (fx.round() as i32 + dx).clamp(0, 125) as usize;
                    let y = (fy.round() as i32 + dy).clamp(0, 125) as usize;
                    counts[usize::from(cell.relief()[y * 126 + x])] += 1;
                }
            }
            let (mode, n) = counts.iter().enumerate().max_by_key(|(_, n)| **n).unwrap();
            println!("[{label}] lake {name}: byte {mode} ({n}/49)");
        }
        println!("[{label}] {rows} land units written");
    }
}

/// The environment colour tables of every region and the sky scene's sea constants
/// (`notes/formats/env.md`; `documentation/rendering/ocean/water-look.md`, "Ocean", "Water colours").
#[test]
#[ignore]
fn real_world_environment_colours() {
    use opensh_world::{EnvColors, SeaConstants};
    let byte = |v: glam::Vec3| {
        let c = (v * 255.0).round();
        format!("{:3},{:3},{:3}", c.x, c.y, c.z)
    };
    for (label, vfs) in data_sets() {
        for region in [
            SeaRegion::Atlantic,
            SeaRegion::Mediterranean,
            SeaRegion::Arctic,
        ] {
            let t = EnvColors::load(&vfs, region).expect("colour table");
            assert_eq!(t.weathers.len(), 3, "[{label}] {region:?}");
            for (w, sets) in t.weathers.iter().enumerate() {
                assert!(sets.len() >= 6, "[{label}] {region:?} weather {w}");
                for s in sets {
                    println!(
                        "[{label}] {region:?} w{w} {:6.1}: fog {} water light {} dark {} \
                         sun light {} reflect {} ambient {} wake {} mult {}",
                        s.sun_altitude_deg,
                        byte(s.fog),
                        byte(s.water_light),
                        byte(s.water_dark),
                        byte(s.sun_light),
                        byte(s.sun_reflect),
                        byte(s.ambient_light),
                        byte(s.wake_above),
                        s.sun_light_multiplication
                    );
                    println!(
                        "[{label}] {region:?} w{w} {:6.1}: under water fog {} up {} x{} \
                         down {} x{} wake {}",
                        s.sun_altitude_deg,
                        byte(s.underwater_fog),
                        byte(s.underwater_up.0),
                        s.underwater_up.1,
                        byte(s.underwater_down.0),
                        s.underwater_down.1,
                        byte(s.wake_under)
                    );
                }
            }
        }
        let foam = opensh_world::SeaFoam::load(&vfs).expect("sea foam");
        println!("[{label}] EnvSim.SeaFoam {foam:?}");
        assert!(
            foam.increase_angle_min <= foam.increase_angle_max,
            "[{label}]"
        );
        let sea = SeaConstants::load(&vfs).expect("sea constants");
        println!(
            "[{label}] EnvData light {} dark {} opacity {} fresnel {} refl {} bias {} fog {:?}",
            byte(sea.light_color),
            byte(sea.dark_color),
            sea.water_opacity,
            sea.fresnel_coef,
            sea.refl_intensity,
            sea.refl_bias,
            sea.fog
        );
        let u = sea.underwater;
        println!(
            "[{label}] EnvData.Underwater fresnel {} fog {:?} up {} x{} down {} x{}; \
             FogDistances under water (z min, z max) {:?}",
            u.fresnel_coef,
            u.fog,
            byte(u.up_light.0),
            u.up_light.1,
            byte(u.down_light.0),
            u.down_light.1,
            sea.underwater_fog_z
        );
        for (i, d) in sea.fog_distances.iter().enumerate() {
            println!(
                "[{label}] FogDistances[{i}] objects {:?} sea {:?} sky {:?}",
                d.objects, d.sea, d.sky
            );
        }
        assert!(!sea.wave_bands.is_empty(), "[{label}] wave bands");
        for b in &sea.wave_bands {
            println!("[{label}] band {b:?}");
        }
    }
}

/// The data's sky in every set: `EnvSim.Sky[]` (sun size and picture tile by sun height),
/// the sun quad and texture, the haze band, the cloud layers and each region's sky dome
/// (`notes/formats/env.md`, "Sky scene", "Sky dome"; `documentation/rendering/sky.md`).
#[test]
#[ignore]
fn real_world_sky_data() {
    use opensh_world::{SkyDome, SkyScene};
    for (label, vfs) in data_sets() {
        let s = SkyScene::load(&vfs).expect("sky scene");
        assert!(s.keys.len() >= 10, "[{label}] {} sky keys", s.keys.len());
        assert!(
            s.keys
                .windows(2)
                .all(|w| w[0].sun_altitude_deg <= w[1].sun_altitude_deg),
            "[{label}] keys sorted"
        );
        let max_tile = s
            .keys
            .iter()
            .filter_map(|k| k.texture)
            .max()
            .expect("tiles");
        assert!((5..8).contains(&max_tile), "[{label}] max tile {max_tile}");
        assert!(
            s.sun_radius > 900.0,
            "[{label}] sun radius {}",
            s.sun_radius
        );
        assert!(
            s.sun_quad_half > 30.0,
            "[{label}] sun quad {}",
            s.sun_quad_half
        );
        let sun = s.sun_texture.as_ref().expect("sun texture");
        assert!(sun.width >= 16, "[{label}] sun texture");
        assert!(s.camera[1] >= 1000.0, "[{label}] far {:?}", s.camera);
        assert_eq!(s.halo_fade_deg, (0.0, -1.0), "[{label}] halo fade");
        // The haze band: opaque at the horizon, gone a few degrees up.
        assert!(
            s.band_alpha(0.0) > 0.95,
            "[{label}] band {:?}",
            s.horizon_band
        );
        assert!(
            (1.0..8.0).contains(&s.band_top_deg()),
            "[{label}] band top {:?}",
            s.horizon_band
        );
        assert_eq!(s.band_alpha(s.band_top_deg() + 0.1), 0.0);
        let c = &s.clouds;
        assert_eq!(
            c.textures.len(),
            3,
            "[{label}] cloud textures {:?}",
            c.textures
        );
        assert_eq!(c.scene_parameters.len(), 3, "[{label}]");
        assert!(!c.transition_texture.is_empty(), "[{label}]");
        let repeat = c.repeat_units().expect("cloud repeat");
        // The clouds' fog ends per fog level and the cloud dome's distance by elevation
        // relative to the far distance (`notes/formats/sky-scene.md`, "Fog distances").
        assert_eq!(
            s.cloud_fog.len(),
            4,
            "[{label}] cloud fog {:?}",
            s.cloud_fog
        );
        let dome = c.dome.as_ref().expect("cloud dome");
        let rel: Vec<(f32, f32)> = dome
            .distances
            .iter()
            .map(|&(el, d)| (el, d / s.camera[1]))
            .collect();
        assert!(
            rel.iter().all(|r| (0.5..1.0).contains(&r.1)),
            "[{label}] {rel:?}"
        );
        println!("[{label}] cloud fog {:?}; dome / far {rel:?}", s.cloud_fog);
        assert!(
            (300.0..10_000.0).contains(&repeat),
            "[{label}] cloud repeat {repeat}"
        );
        println!(
            "[{label}] sun radius {} quad ±{} far {:?} halo fade {:?}/{:?}; band {:?}",
            s.sun_radius,
            s.sun_quad_half,
            s.camera,
            s.halo_fade_deg,
            s.halo_reflection_fade_deg,
            s.horizon_band
        );
        for alt in [
            90.0, 45.0, 20.0, 10.0, 4.0, 1.0, 0.0, -2.0, -6.0, -9.0, -15.0, -30.0,
        ] {
            let size = s.sun_relative_size(alt);
            let half = s.sun_half_angle(alt).expect("sun angle").to_degrees();
            println!(
                "[{label}] sun {alt:6.1}°: size {size:.3} (half {half:.2}°), tiles {:?}, halo {:.2}",
                s.sky_tiles(alt),
                s.halo_strength(alt)
            );
        }
        println!(
            "[{label}] clouds: textures {:?} transition {} tiling {} repeat {repeat:.0} units, \
             sun light scale {}, weather {} -> {}, scene parameters {:?}",
            c.textures,
            c.transition_texture,
            c.tiling,
            c.sun_light_scale,
            c.current,
            c.change_to,
            c.scene_parameters
        );
        for region in [
            SeaRegion::Atlantic,
            SeaRegion::Mediterranean,
            SeaRegion::Arctic,
        ] {
            let d = SkyDome::load(&vfs, region, max_tile).expect("sky dome");
            assert_eq!((d.columns, d.rows), (4, 2), "[{label}] {region:?} grid");
            assert!(d.rings.len() >= 10, "[{label}] {region:?} rings");
            // Zenith in the tile's middle, the horizon near its rim.
            assert!(d.ring_radius(90.0) < 0.01, "[{label}] {region:?}");
            let rim = d.ring_radius(0.0);
            assert!((0.4..0.5).contains(&rim), "[{label}] {region:?} rim {rim}");
            // The day tile is brighter towards the sun than away from it at 10° up.
            let toward = d.sample(4, 10.0, 0.0);
            let away = d.sample(4, 10.0, std::f32::consts::PI);
            let lum = |c: [f32; 4]| c[0] + c[1] + c[2];
            assert!(lum(toward) > lum(away), "[{label}] {region:?} sun side");
            // The sea's reflection map: the picture's tiles, darker (`reflex_*`).
            let refl = d.reflection.as_ref().expect("reflection map");
            assert_eq!(
                (refl.width, refl.height),
                (d.picture.width, d.picture.height)
            );
            let mean = |img: &[u8], tile: u32| {
                let (tw, th) = (d.picture.width / 4, d.picture.height / 2);
                let (x0, y0) = ((tile % 4) * tw, (tile / 4) * th);
                let mut sum = [0.0f64; 4];
                for y in y0..y0 + th {
                    for x in x0..x0 + tw {
                        let i = ((y * d.picture.width + x) * 4) as usize;
                        for (c, s) in sum.iter_mut().enumerate() {
                            *s += f64::from(img[i + c]);
                        }
                    }
                }
                sum.map(|v| (v / f64::from(tw * th)).round())
            };
            for tile in 0..=max_tile {
                println!(
                    "[{label}] {region:?} tile {tile}: picture mean {:?}, reflection mean {:?}",
                    mean(&d.picture.rgba, tile),
                    mean(&refl.rgba, tile)
                );
            }
            let day = d
                .sample_reflection(4, 10.0, std::f32::consts::PI)
                .expect("sample");
            assert!(lum(day) > 0.0, "[{label}] {region:?} reflection day tile");
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/local/skydata");
            std::fs::create_dir_all(&dir).unwrap();
            for (name, img) in [("picture", &d.picture), ("reflection", refl)] {
                image::RgbaImage::from_raw(img.width, img.height, img.rgba.clone())
                    .expect("image")
                    .save(dir.join(format!("dome_{label}_{region:?}_{name}.png")))
                    .unwrap();
            }
            println!(
                "[{label}] {region:?} dome {}x{} tiles {}x{}, rings {}, azimuth sign {}, rim {rim:.3}; \
                 tile 4 at 10° toward/away {:?} / {:?}",
                d.picture.width,
                d.picture.height,
                d.columns,
                d.rows,
                d.rings.len(),
                d.azimuth_sign,
                toward.map(|c| (c * 255.0).round()),
                away.map(|c| (c * 255.0).round())
            );
        }
    }
}
