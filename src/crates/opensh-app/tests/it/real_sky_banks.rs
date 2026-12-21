//! Real-data test for the sky scene's cloud banks (`documentation/rendering/sky-banks.md`;
//! `notes/formats/sky-scene.md`, "Cloud banks"): GWX's sky simulation file carries cloud
//! emitters, stock's and OAE's none; OAE's carries the northern lights' object, the others
//! none. Ignored by default; run with
//! `cargo test -p opensh-app --release --test it real_sky_banks:: -- --ignored --nocapture`.

use opensh_app::sky_banks;

#[test]
#[ignore]
fn real_sky_banks_only_where_the_data_has_them() {
    for (label, vfs) in opensh_testkit::data_sets() {
        let mut cache = opensh_assets::AssetCache::default();
        let all = sky_banks::read(&vfs, &mut cache);
        for b in &all {
            let g = &b.generator;
            println!(
                "[{label}] {} at {:.1?} (dist {:.0}, elev {:.1} deg) sphere {} drift {:.3?} wake {} dens {} reflected {} kind {:?} life {} run {} area {:?} global {:?}",
                b.name,
                b.position,
                b.position.length(),
                b.position
                    .y
                    .atan2(b.position.x.hypot(b.position.z))
                    .to_degrees(),
                b.sphere_radius,
                b.drift,
                b.ship_wake_color,
                b.density_modifier,
                b.water_reflection,
                g.kind,
                g.life_time,
                g.run_mode,
                g.emission_area,
                g.global,
            );
            for p in &g.bitmaps {
                println!(
                    "    {:?} mat {:?} max {} life {:?} rate {} var {} size {} var {} curve {:?} dir {:?} speed {} var {} drag {} weight {} op {} var {} curve {:?} cols {:?} colop {:?} scale {} spin {} {} wind {} start {:?} align {}",
                    p.name,
                    p.material.is_some(),
                    p.max_particles,
                    p.life,
                    p.rate,
                    p.rate_variation,
                    p.size,
                    p.size_variation,
                    p.size_curve.0,
                    p.direction,
                    p.speed,
                    p.speed_variation,
                    p.drag,
                    p.weight,
                    p.opacity,
                    p.opacity_variation,
                    p.opacity_curve.0,
                    p.colours,
                    p.colour_opacity.0,
                    p.colour_scale,
                    p.spin_angle,
                    p.spin_variation,
                    p.wind_coef,
                    p.time_to_start,
                    p.alignment
                );
            }
        }
        if let Some(sb) = sky_banks::load(&vfs, &mut cache) {
            for t in &sb.textures {
                let n = (t.width * t.height) as f64;
                let mut s = [0f64; 4];
                for p in t.pixels.chunks_exact(4) {
                    for c in 0..4 {
                        s[c] += f64::from(p[c]);
                    }
                }
                let amax = t.pixels.chunks_exact(4).map(|p| p[3]).max().unwrap_or(0);
                let border = (0..t.width)
                    .map(|x| t.pixels[(x * 4 + 3) as usize])
                    .max()
                    .unwrap_or(0);
                println!(
                    "[{label}] texture {} {}x{}: mean rgba {:.0?} alpha max {amax} top-row alpha max {border}",
                    t.label,
                    t.width,
                    t.height,
                    s.map(|v| v / n)
                );
            }
        }
        let banks = all.iter().filter(|b| sky_banks::is_bank(b)).count();
        let auroras = all.iter().filter(|b| sky_banks::is_aurora(b)).count();
        println!(
            "[{label}] {} emitters, {banks} cloud banks, {auroras} northern lights",
            all.len()
        );
        if label == "oae" {
            // Exactly the northern lights' object, with its own texture, hidden until driven.
            assert_eq!(auroras, 1, "[oae]");
            let r = sky_banks::load(&vfs, &mut cache).expect("[oae] the northern lights");
            assert_eq!(r.banks.len(), 1, "[oae]");
            let b = &r.banks[0];
            assert_eq!(b.aurora, Some(Default::default()), "[oae]");
            assert!(!b.layers.is_empty(), "[oae] no layer with a texture");
            assert!(!r.textures.is_empty(), "[oae] no texture");
            for t in &r.textures {
                assert!(t.width > 0 && t.height > 0, "[oae] {}", t.label);
                assert_eq!(t.pixels.len(), (t.width * t.height * 4) as usize);
            }
        } else {
            assert_eq!(auroras, 0, "[{label}]");
        }
        if label == "gwx" {
            assert_eq!(banks, 18, "[gwx]");
            // Every GWX bank: `SphereRadius` 3000 and reflected in the sea
            // (`WaterReflection` `Reflection` 1).
            for b in all.iter().filter(|b| sky_banks::is_bank(b)) {
                assert_eq!(b.sphere_radius, 3000.0, "[gwx] {}", b.name);
                assert!(b.water_reflection, "[gwx] {}", b.name);
            }
            let r = sky_banks::load(&vfs, &mut cache).expect("[gwx] banks");
            assert!(
                r.banks
                    .iter()
                    .all(|b| b.reflected && b.sphere_radius == 3000.0)
            );
        } else {
            assert_eq!(banks, 0, "[{label}]");
        }
    }
}
