//! Hazard models from the data (`#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX`, each skipped when unset): every set has the mine and the net panel;
//! the sets with lifeboats have both rafts, their crews (with their figures' morph loops)
//! and both men in the water
//! (`opensh::hazards`; the sizes are printed), and some debris pieces put out men in the
//! water (stock's none).

use std::path::PathBuf;

use opensh::hazards::{
    LIFEBOAT_CREWS, LIFEBOAT_NODES, MINE_NODE, NET_NODE, SWIMMER_NODES, file_model,
};
use opensh::world::weapons::library_model;
use opensh_assets::{AssetCache, Model};
use opensh_vfs::Vfs;

fn root(var: &str) -> Option<PathBuf> {
    opensh_testkit::data_root(var)
}

fn size(label: &str, m: &Model) -> glam::Vec3 {
    let opensh_core::bounds::Aabb { min: lo, max: hi } =
        m.bounds().unwrap_or_else(|| panic!("{label}: no bounds"));
    let s = hi - lo;
    println!("  {label}: {:.2} x {:.2} x {:.2} m", s.x, s.y, s.z);
    s
}

fn check_set(var: &str) {
    let Some(root) = root(var) else {
        eprintln!("{var} not set; skipped");
        return;
    };
    let vfs = Vfs::new([root]).expect("data root");
    let mut cache = AssetCache::new();
    println!("{var}:");
    let mine = library_model(&vfs, &mut cache, MINE_NODE).expect("mine model");
    let s = size(MINE_NODE, &mine);
    assert!(s.x > 1.0 && s.x < 6.0, "{var}: mine {s}");
    let net = library_model(&vfs, &mut cache, NET_NODE).expect("net model");
    let s = size(NET_NODE, &net);
    assert!(s.x > 50.0 && s.y > 20.0, "{var}: net panel {s}");
    let sets_lifeboats = vfs.exists(opensh_sim::hazards::LIFEBOAT_MODEL.0);
    let men = opensh_fxdata::sinking::debris_swimmers(&vfs, &mut cache, &SWIMMER_NODES);
    let kinds = opensh_fxdata::sinking::debris_models(&vfs, &mut cache).len();
    println!("  debris men per kind: {men:?}");
    assert_eq!(men.len(), kinds, "{var}: one list per debris kind");
    let linked = men.iter().flatten().count();
    if !sets_lifeboats {
        println!("  no lifeboat models");
        assert_eq!(linked, 0, "{var}: no men in the water without the library");
        return;
    }
    assert!(
        linked >= 3,
        "{var}: {linked} men in the water on the debris"
    );
    for m in men.iter().flatten() {
        assert!(m.offset.length() < 50.0 && m.variant < 2, "{var}: {m:?}");
    }
    for n in LIFEBOAT_NODES {
        let m = library_model(&vfs, &mut cache, n).unwrap_or_else(|e| panic!("{var} {n}: {e:#}"));
        let s = size(n, &m);
        assert!(s.x.max(s.z) > 3.0 && s.x.max(s.z) < 15.0, "{var}: {n} {s}");
    }
    for n in SWIMMER_NODES {
        let m = library_model(&vfs, &mut cache, n).unwrap_or_else(|e| panic!("{var} {n}: {e:#}"));
        let s = size(n, &m);
        assert!(s.max_element() < 3.0, "{var}: {n} {s}");
    }
    let crews: Vec<Model> = LIFEBOAT_CREWS
        .iter()
        .filter(|p| vfs.exists(p))
        .map(|p| file_model(&vfs, &mut cache, p).unwrap_or_else(|e| panic!("{var} {p}: {e:#}")))
        .collect();
    println!("  {} lifeboat crew files", crews.len());
    assert!(!crews.is_empty(), "{var}: no lifeboat crew");
    // The waving and weeping figures loop their file's own morph (played on game time,
    // `HazardModels::pose_morphs`).
    for crew in &crews {
        let loops: Vec<f64> = crew
            .morphs
            .iter()
            .filter_map(|m| m.own.as_ref().map(|o| o.duration()))
            .collect();
        println!("  crew morph loops: {loops:.1?} s");
        assert!(
            loops.len() >= 3 && loops.iter().all(|&d| d > 1.0),
            "{var}: crew morphs {loops:?}"
        );
    }
    // The lifeboats' own loop: in the sound table, looping, and its file decodes.
    let files: std::sync::Arc<dyn opensh_audio::SoundFiles> = std::sync::Arc::new(vfs);
    let bank = opensh_audio::SoundBank::open(files.clone()).expect("sound table");
    let def = bank
        .get(opensh_gamesound::audio::LIFEBOAT_SOUND)
        .unwrap_or_else(|| panic!("{var}: no lifeboat sound"));
    let path = def.path.clone().expect("lifeboat sound file");
    let mut source = opensh_audio::stream::open_source(files.read(&path).expect("file"), &path)
        .expect("lifeboat sound decodes");
    let mut pcm = Vec::new();
    while source.next_chunk(&mut pcm).expect("decodes") {}
    println!(
        "  lifeboat sound: looping {}, heard within {} m, {:.1} s",
        def.looping,
        def.max_radius,
        pcm.len() as f64 / 2.0 / f64::from(source.sample_rate())
    );
    assert!(def.looping && !pcm.is_empty(), "{var}");
}

#[test]
#[ignore = "needs OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX"]
fn real_hazards_models_load() {
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        check_set(var);
    }
}

/// The simulation's burning oil lasts the particle library's `#Burnning_oil` `LifeTime`
/// of each set, handed over at load (`opensh::session::hand_over_data`).
#[test]
#[ignore]
fn real_hazards_burning_oil_life_from_the_particle_library() {
    for (label, vfs) in opensh_testkit::data_sets() {
        let mut cache = AssetCache::default();
        let life = opensh_fxdata::sinking::generator_life(
            &vfs,
            &mut cache,
            opensh_fxdata::sinking::BURNING_OIL,
        )
        .unwrap_or_else(|| panic!("{label}: no burning-oil life"));
        let mut state = opensh_sim::SimState::new(1);
        opensh::session::hand_over_data(&vfs, &mut state);
        println!("{label}: burning oil lasts {life} s");
        assert_eq!(state.fire.oil_life(), life, "{label}");
        assert!((30.0..600.0).contains(&life), "{label}: {life}");
    }
}

/// The lifeboats' sound comes from the lifeboat library's `.dsd`: its source names the
/// table's lifeboat loop and its `AmbientVolume` silences it inside the hull (the packs;
/// stock has no lifeboats).
#[test]
#[ignore]
fn real_hazards_lifeboat_sound_from_its_dsd() {
    use opensh_gamesound::unit_sounds::{Listening, dsd_path, parse_dsd};
    for (label, vfs) in opensh_testkit::data_sets() {
        let path = dsd_path(opensh_sim::hazards::LIFEBOAT_MODEL.0).expect("dsd path");
        let Ok(bytes) = vfs.read(&path) else {
            println!("{label}: no lifeboat sound file");
            continue;
        };
        let sounds = parse_dsd(&bytes).expect("dsd parses");
        let s = sounds.sources.first().expect("a source");
        println!("{label}: lifeboat sound {} gains {:?}", s.name, s.gains);
        assert_eq!(s.name, opensh_gamesound::audio::LIFEBOAT_SOUND, "{label}");
        assert_eq!(s.gains.gain(false, Listening::Interior), 0.0, "{label}");
        assert!(s.gains.gain(false, Listening::AboveWater) > 0.5, "{label}");
    }
}

/// Distance (m) from `p` to the line of `f` (mission frame, x and z).
fn line_distance(f: &opensh_sim::hazards::Field, p: glam::DVec2) -> f64 {
    f.segments()
        .map(|(_, a, b)| {
            let (a, b) = (
                glam::DVec2::new(a.position.x, a.position.z),
                glam::DVec2::new(b.position.x, b.position.z),
            );
            let ab = b - a;
            let t = if ab.length_squared() > 0.0 {
                ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
            } else {
                0.0
            };
            p.distance(a + ab * t)
        })
        .fold(f64::INFINITY, f64::min)
}

/// The OAE minefields that sank boats leaving Brest in the soak (near 48.6N 5.9W and
/// 47.3N 5.2W, April 1943) are the Allies' in the data (`Side=1`, `Origin=British`): they
/// threaten the Axis boats and not Allied ones; the German fields in the harbour approach
/// are the Axis' and leave Axis boats alone.
#[test]
#[ignore = "needs OPENSH_DATA_OAE"]
fn real_hazards_brest_fields_by_owner() {
    use opensh_core::coords::{GeoPos, WorldPos};
    use opensh_sim::hazards::{FieldKind, FieldOwner};
    use opensh_sim::{Side, SimState};
    let Some(root) = root("OPENSH_DATA_OAE") else {
        eprintln!("OPENSH_DATA_OAE not set; skipped");
        return;
    };
    let vfs = Vfs::new([root]).expect("data root");
    let campaign = opensh_campaign::Campaign::load(&vfs).expect("campaign");
    let mut state = SimState::new(1);
    let brest = GeoPos::new(-4.45, 48.38, 0.0);
    state.mission_origin = Some(WorldPos::from_geo(brest));
    let time = opensh_campaign::time::CampaignTime::from_ymd_hm(1943, 4, 1, 22, 26).unwrap();
    opensh::hazards::add_campaign_fields(&mut state, &campaign, time);
    let at = |lon: f64, lat: f64| {
        let d = WorldPos::from_geo(brest).delta_to(WorldPos::from_geo(GeoPos::new(lon, lat, 0.0)));
        glam::DVec2::new(d.x, d.z)
    };
    let near = |p: glam::DVec2, km: f64| {
        state
            .hazards
            .fields()
            .iter()
            .filter(|f| f.kind == FieldKind::Mines && f.active_at(0.0))
            .filter(|f| line_distance(f, p) < km * 1000.0)
            .map(|f| {
                (
                    f.name.clone(),
                    f.owner,
                    f.density,
                    f.depth_top,
                    f.depth_bottom,
                )
            })
            .collect::<Vec<_>>()
    };
    for (lon, lat) in [(-5.9, 48.6), (-5.2, 47.3)] {
        let fields = near(at(lon, lat), 5.0);
        println!("near {lat}N {lon}E: {fields:?}");
        assert!(!fields.is_empty());
        for (name, owner, ..) in &fields {
            assert_eq!(*owner, FieldOwner::Allies, "{name}");
            assert!(owner.threatens(Side::Axis) && !owner.threatens(Side::Allies));
        }
    }
    let harbour = near(at(-4.69, 48.33), 1.0);
    println!("harbour approach: {harbour:?}");
    assert!(harbour.iter().any(|(_, o, ..)| *o == FieldOwner::Axis));
    for (name, owner, ..) in harbour.iter().filter(|(_, o, ..)| *o == FieldOwner::Axis) {
        assert!(!owner.threatens(Side::Axis), "{name}");
    }
}

/// Mines set off by an OAE Type VIIC crossing the Allied fields west of Brest (and one
/// small shallow field of the harbour approach) straight across, surfaced, at periscope
/// depth and with its keel at 30 m: the mean over many crossings at different places and
/// scenario seeds, by the hit rule of the simulation (`opensh_sim::hazards::update` with
/// the boat moved along the track). Expected: a VIIC leaving Brest surfaced crosses these
/// fields almost every time, about 0.07 mines a crossing of `Minefield#23` and 0.10 of
/// `#26`; at periscope depth about 0.7-0.9; at 30 m under them all; a small 1 km field at
/// 1-3 m well under 0.1 a pass.
#[test]
#[ignore = "needs OPENSH_DATA_OAE"]
fn real_hazards_brest_field_crossings() {
    use glam::DVec2;
    use opensh_core::coords::{GeoPos, WorldPos};
    use opensh_sim::hazards::{Field, HazardConfig};
    use opensh_sim::physics::SubmarineParams;
    use opensh_sim::state::ClassParams;
    use opensh_sim::{Body, SimEventKind, SimState, UnitKind};
    let Some(root) = root("OPENSH_DATA_OAE") else {
        eprintln!("OPENSH_DATA_OAE not set; skipped");
        return;
    };
    let vfs = Vfs::new([root]).expect("data root");
    let campaign = opensh_campaign::Campaign::load(&vfs).expect("campaign");
    let mut fields_state = SimState::new(1);
    let brest = GeoPos::new(-4.45, 48.38, 0.0);
    fields_state.mission_origin = Some(WorldPos::from_geo(brest));
    let time = opensh_campaign::time::CampaignTime::from_ymd_hm(1943, 6, 1, 12, 0).unwrap();
    opensh::hazards::add_campaign_fields(&mut fields_state, &campaign, time);
    let field = |name: &str| -> Field {
        fields_state
            .hazards
            .fields()
            .iter()
            .find(|f| f.name == name && f.active_at(0.0))
            .unwrap_or_else(|| panic!("no {name}"))
            .clone()
    };
    let slice = opensh_sim::mission::slice_scenario(&vfs, 1)
        .expect("slice scenario")
        .state;
    let class = slice.class_of(slice.player().expect("player boat")).clone();
    let ClassParams::Submarine(p) = &class.params else {
        panic!("the slice's boat is a submarine");
    };
    let p: SubmarineParams = p.clone();
    let config = HazardConfig::load(&vfs);
    println!(
        "VIIC beam {:.1} m, length {:.1} m, keel {:.2} m below the reference, top {:.2} m \
         above; mine {:.2} m across",
        p.ship.hull.beam,
        p.ship.hull.length,
        p.depths.datum(),
        p.tower_height(),
        config.mine_radius * 2.0
    );
    // Mean mines set off a crossing of `f` with the reference point at `y` (m, up).
    let crossings = |f: &Field, y: f64, n: u32| -> f64 {
        let mut hits = 0usize;
        for k in 0..n {
            let mut state = SimState::new(u64::from(k) + 1);
            state.hazards.config = config.clone();
            state.hazards.add_field(f.clone());
            let c = state.add_class(class.clone());
            // A place along one of the segments (away from the waypoints), across it.
            let segs: Vec<_> = f.segments().collect();
            let (_, a, b) = segs[k as usize % segs.len()];
            let (a2, b2) = (
                DVec2::new(a.position.x, a.position.z),
                DVec2::new(b.position.x, b.position.z),
            );
            let t = 0.25 + 0.5 * ((f64::from(k) * 0.618_034) % 1.0);
            let dir = (b2 - a2).normalize_or(DVec2::X);
            let across = dir.perp();
            let at = a2 + (b2 - a2) * t;
            let half = a.half_width + (b.half_width - a.half_width) * t + 200.0;
            let heading = across.x.atan2(-across.y);
            let boat = state.spawn(
                "boat",
                UnitKind::Submarine,
                opensh_sim::Side::Axis,
                c,
                true,
                Body {
                    heading,
                    ..Body::default()
                },
            );
            let stride = p.ship.hull.length / 2.0;
            let mut events = Vec::new();
            let mut s = -half;
            while s <= half {
                let h = at + across * s;
                state.bodies[boat.index()].position = glam::DVec3::new(h.x, y, h.y);
                opensh_sim::hazards::update(&mut state, &mut events);
                s += stride;
            }
            hits += events
                .iter()
                .filter(|e| matches!(e.kind, SimEventKind::MineDetonated { .. }))
                .count();
        }
        hits as f64 / f64::from(n)
    };
    let surfaced = 0.0;
    let periscope = -(p.depths.periscope - p.depths.datum());
    let deep = -(30.0 - p.depths.datum());
    let (f23, f26, f36) = (
        field("Minefield#23"),
        field("Minefield#26"),
        field("Minefield#36"),
    );
    for f in [&f23, &f26, &f36] {
        println!(
            "{}: density {}, half width {:.0} m, {:.0}-{:.0} m deep",
            f.name, f.density, f.points[0].half_width, f.depth_top, f.depth_bottom
        );
    }
    let results = [
        // The mines lie across the mission's stated range, `HeightIntervalMax` to
        // `HeightIntervalMin` (printed above, 4-15 m for #23 and #26; `hazards::field`). A
        // mine counts when its depth lies between keel and tower top, so each figure is
        // about density x swept width x the share of the band the hull covers. Surfaced,
        // the keel (4.80 m) reaches the shallowest 0.8 m of the band (7 %); at periscope
        // depth (keel 12 m) the hull covers 8 of its 11 m; at 30 m the tower top (about
        // 19.25 m) clears the band's 15 m bottom, so none. *our fit*: measured on OAE
        // 0.072 / 0.099 surfaced, 0.690 / 0.937 at periscope depth, 0 at 30 m (#23 / #26),
        // and 0.091 for #36 surfaced; ranges about +-35 % round them.
        ("#23 surfaced", crossings(&f23, surfaced, 1500), 0.04..0.11),
        ("#26 surfaced", crossings(&f26, surfaced, 1500), 0.06..0.15),
        ("#23 periscope", crossings(&f23, periscope, 300), 0.5..0.9),
        ("#26 periscope", crossings(&f26, periscope, 300), 0.7..1.2),
        ("#23 at 30 m", crossings(&f23, deep, 200), 0.0..1e-9),
        ("#26 at 30 m", crossings(&f26, deep, 200), 0.0..1e-9),
        // The data's beam and mine (9.1 m swept) against the observer's 7 m: 0.09.
        ("#36 surfaced", crossings(&f36, surfaced, 1500), 0.0..0.11),
    ];
    for (case, mean, _) in &results {
        println!("{case}: {mean:.3} mines a crossing");
    }
    for (case, mean, range) in results {
        assert!(range.contains(&mean), "{case}: {mean:.3} not in {range:?}");
    }
}
