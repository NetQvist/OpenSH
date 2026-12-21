//! The gull flock's data (`#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`,
//! each skipped when unset): the world scene carries the flock controller, the gull model
//! loads with a wing morph that moves (its size printed), the world sounds give the gulls'
//! playlist, and the terrain's land mask finds land off a coast and none in mid-ocean
//! (`opensh::world::gulls`, `opensh_present::gulls`).

use glam::DVec3;
use opensh::hazards::file_model;
use opensh::world::gulls::{GULL_FILE, LandCells, world_has_flock};
use opensh_assets::AssetCache;
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_gamesound::audio::GameAudio;
use opensh_vfs::Vfs;

fn check_set(var: &str) {
    let Some(root) = opensh_testkit::data_root(var) else {
        eprintln!("{var} not set; skipped");
        return;
    };
    let vfs = Vfs::new([root]).expect("data root");
    let mut cache = AssetCache::new();
    println!("{var}:");
    assert!(
        world_has_flock(&vfs, &mut cache),
        "{var}: no flock controller"
    );
    let model = file_model(&vfs, &mut cache, GULL_FILE).expect("gull model");
    let b = model.bounds().expect("gull bounds");
    println!(
        "  gull model: {:.3} m across, {} morph",
        b.max - b.min,
        model.morphs.len()
    );
    let morph = model
        .morphs
        .iter()
        .find_map(|m| m.own.as_ref())
        .expect("the gull's own morph");
    let (rest, _) = morph.sample(morph.rest());
    let mut lo = glam::Vec3::splat(f32::MAX);
    let mut hi = glam::Vec3::splat(f32::MIN);
    let mut moved = 0.0f32;
    for k in 0..12 {
        let (p, _) = morph.sample(morph.looped(morph.duration() * f64::from(k) / 12.0));
        for (a, r) in p.iter().zip(&rest) {
            lo = lo.min(*a);
            hi = hi.max(*a);
            moved = moved.max(a.distance(*r));
        }
    }
    println!(
        "  wing morph: {} frames over {:.2} s, frames span {:.3}, move up to {moved:.3}",
        morph.frame_count(),
        morph.duration(),
        hi - lo
    );
    assert!(moved > 1e-3, "{var}: the wings do not move");
    let playlist = GameAudio::gull_playlist(&vfs).expect("gull playlist");
    println!("  calls: {playlist:?}");
    assert!(playlist.delay.0 > 0.0 && playlist.delay.1 >= playlist.delay.0);
    assert!(playlist.gains.camera_above > 0.0 && playlist.gains.camera_interior == 0.0);
    let land = opensh::land::LandData::open(&vfs).expect("land data");
    let mut cells = LandCells::new(land.db.clone(), DVec3::ZERO);
    let at = |lon: f64, lat: f64| WorldPos::from_geo(GeoPos::new(lon, lat, 0.0)).0;
    // Off Brest, and in the middle of the North Atlantic.
    let near = cells.centre_near(at(-5.0, 48.3)).expect("land off Brest");
    let g = WorldPos(near).to_geo();
    println!("  land off Brest centred at {:.2} E {:.2} N", g.lon, g.lat);
    assert!(
        (g.lon - -5.0).abs() < 1.6 && (g.lat - 48.3).abs() < 1.6,
        "{g:?}"
    );
    assert!(
        cells.centre_near(at(-35.0, 45.0)).is_none(),
        "{var}: mid-ocean"
    );
}

#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_gulls_flock_data_loads() {
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        check_set(var);
    }
}
