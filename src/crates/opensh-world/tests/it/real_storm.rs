//! Real-data tests of the rain, lightning and lens-droplet data (`opensh_world::storm`),
//! group `real_storm`. Ignored by default; run with
//! `cargo test -p opensh-world --release --test it -- --ignored real_storm --nocapture`.
//! Writes the lightning sprites, the droplet normal map and the cloud transition mask as
//! PNGs to `tools/local/rain/data/<set>/` (gitignored) for visual checks.

use std::path::{Path, PathBuf};

use opensh_testkit::data_sets;
use opensh_world::SkyScene;
use opensh_world::sky::RgbaImage;
use opensh_world::storm::{DropletData, LightningData, RainData, load_misc_image};

fn out_dir(label: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tools/local/rain/data")
        .join(label);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn save(img: &RgbaImage, path: &Path) {
    let i = image::RgbaImage::from_raw(img.width, img.height, img.rgba.clone()).unwrap();
    i.save(path).unwrap();
}

#[test]
#[ignore]
fn real_storm_data() {
    for (label, vfs) in data_sets() {
        // How fast the weather follows a change: in every set's sky scene.
        let s = opensh_world::environment::ChangeSpeeds::load(&vfs);
        println!("[{label}] change speeds {s:?}");
        let near = |v: Option<f64>, want: f64| v.is_some_and(|v| (v - want).abs() < 1e-6);
        let rain = if label == "stock" { 0.01 } else { 0.017 };
        let fog = if label == "gwx" { 0.001 } else { 1.0 };
        assert!(
            near(s.wind, 0.01) && near(s.heading, 0.01) && near(s.fog, fog),
            "[{label}] {s:?}"
        );
        assert!(near(s.rain, rain), "[{label}] {s:?}");
        let rain = RainData::load(&vfs).expect("rain");
        assert_eq!(rain.drops, Some(2000), "[{label}] {rain:?}");
        assert!(
            rain.size.0 > 0.0 && rain.size.1 >= rain.size.0,
            "[{label}] {rain:?}"
        );
        assert!(
            (0.005..0.05).contains(&rain.intensity_change_speed),
            "[{label}] {rain:?}"
        );
        println!("[{label}] rain {rain:?}");

        let l = LightningData::load(&vfs).expect("lightning");
        assert_eq!(l.effect_names.len(), 4, "[{label}]");
        assert_eq!(l.effects.len(), 4, "[{label}] effects found");
        assert_eq!(
            (l.height, l.distance, l.interval_s),
            (20.0, (120.0, 180.0), (10.0, 20.0))
        );
        let dir = out_dir(label);
        for e in &l.effects {
            assert!(e.life_s > 0.0, "[{label}] {} life", e.name);
            assert!(e.flicker.len() >= 2, "[{label}] {} flicker", e.name);
            let bolt = e.bolt.as_ref().expect("bolt");
            assert!(bolt.additive, "[{label}] {} bolt added", e.name);
            let tex = bolt.texture.as_ref().expect("bolt texture");
            assert!(tex.width >= 32, "[{label}] {}", bolt.texture_name);
            let sky = e.sky_glow.as_ref().expect("sky glow");
            let water = e.water_glow.as_ref().expect("water glow");
            assert!(sky.size > bolt.size, "[{label}] glow wider than the bolt");
            for s in [bolt, sky, water] {
                assert!(s.life_s > 0.0 && s.opacity > 0.0, "[{label}] {}", s.node);
                if let Some(t) = &s.texture {
                    save(
                        t,
                        &dir.join(format!(
                            "{}_{}.png",
                            e.name.trim_start_matches('@'),
                            s.node.trim_start_matches('@')
                        )),
                    );
                }
            }
            println!(
                "[{label}] {} life {} s, light {:?} × {} range {:?}, flicker {} keys {:.2}..{:.2}; bolt {} {}×{} size {} aspect {} life {} rate {} max {} ref {:?} opacity {} {:?}; sky {} size {} op {} {:?} size curve {:?} life {} additive {}; water {} size {} op {} {:?} life {} additive {}; flicker {:?}",
                e.name,
                e.life_s,
                e.light_color,
                e.light_intensity,
                e.light_range,
                e.flicker.len(),
                e.flicker.iter().map(|k| k.1).fold(f32::MAX, f32::min),
                e.flicker.iter().map(|k| k.1).fold(0.0, f32::max),
                bolt.texture_name,
                tex.width,
                tex.height,
                bolt.size,
                bolt.aspect,
                bolt.life_s,
                bolt.rate,
                bolt.max_particles,
                bolt.ref_point,
                bolt.opacity,
                bolt.opacity_curve,
                sky.texture_name,
                sky.size,
                sky.opacity,
                sky.opacity_curve,
                sky.size_curve,
                sky.life_s,
                sky.additive,
                water.texture_name,
                water.size,
                water.opacity,
                water.opacity_curve,
                water.life_s,
                water.additive,
                e.flicker,
            );
        }

        let d = DropletData::load(&vfs).expect("droplets");
        assert_eq!(
            (d.diffraction, d.water_speed, d.max_blur_mip),
            (0.03, 3.0, 4),
            "[{label}]"
        );
        let map = d.normal_map.as_ref().expect("droplet normal map");
        assert!(
            map.width >= 32 && map.height >= 32,
            "[{label}] droplets {}×{}",
            map.width,
            map.height
        );
        save(map, &dir.join("droplets.png"));
        if label == "stock" {
            assert!(d.proximity.is_empty());
        } else {
            assert!(!d.proximity.is_empty(), "[{label}] proximity droplets");
        }
        for p in &d.proximity {
            println!("[{label}] proximity {p:?}");
        }

        let scene = SkyScene::load(&vfs).expect("sky scene");
        let mask = load_misc_image(&vfs, &scene.clouds.transition_texture).expect("mask");
        assert_eq!((mask.width, mask.height), (64, 64), "[{label}]");
        save(&mask, &dir.join("clouds_transition.png"));
        let alpha: Vec<u8> = mask.rgba.chunks(4).map(|p| p[3]).collect();
        let (lo, hi) = (alpha.iter().min().unwrap(), alpha.iter().max().unwrap());
        println!("[{label}] transition mask alpha {lo}..{hi}");
    }
}
