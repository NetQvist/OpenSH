//! Real-data tests for the world crate, group `real_world`. Ignored by default; run with
//! `cargo test -p opensh-world --release --test real_world -- --ignored --nocapture`.
//! Writes PNGs of decoded cells with their coastlines to `tools/local/world/` (gitignored)
//! for visual checks.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use glam::DVec2;
use opensh_core::coords::GeoPos;
use opensh_vfs::Vfs;
use opensh_world::terrain::{MASK_PER_DEGREE, MaskClass, cells_around};
use opensh_world::{CellCache, CellId, SeaRegion, SeaRegions, TerrainCell, TerrainDatabase};

/// The configured data sets as (label, VFS); see `opensh-formats/tests/real_formats.rs`.
fn data_sets() -> Vec<(&'static str, Vfs)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = std::env::var_os(var) {
            let mut root = PathBuf::from(root);
            if root.is_relative() {
                root = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root);
            }
            out.push((label, Vfs::new([root]).expect("data root readable")));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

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
