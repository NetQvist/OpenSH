//! Real-data tests of the particle-generator reader (`opensh_assets::particle_gen`; group
//! `real_particle_gen`). `OPENSH_EFFECTS=name,name` prints those effects of the particle
//! library in full (a reading aid for `notes/formats/controllers/dat-effects.md`).

use opensh_assets::AssetCache;
use opensh_assets::particle_gen::{self, EffectGen, MATERIAL_LIBRARY, PARTICLE_LIBRARY};
use opensh_vfs::Vfs;

fn texture_name(
    vfs: &Vfs,
    cache: &mut AssetCache,
    id: opensh_formats::container::ObjectId,
) -> String {
    for path in [PARTICLE_LIBRARY, MATERIAL_LIBRARY] {
        if let Ok(s) = cache.scene(vfs, path)
            && let Some(t) = s.material(id).and_then(|m| m.texture.as_ref())
        {
            return t.name.clone();
        }
    }
    "?".into()
}

fn print_effect(label: &str, vfs: &Vfs, cache: &mut AssetCache, name: &str, gens: &[EffectGen]) {
    println!("[{label}] {name}: {} generators", gens.len());
    for g in gens {
        let p = &g.generator;
        let s = p.global;
        println!(
            "  {}{} {:?} life_time {} run {} area {:?} scale life {} dens {} vel {} wt {} size {} op {} far {:?} at {:.2}",
            "  ".repeat(g.depth as usize),
            g.node_name,
            p.kind,
            p.life_time,
            p.run_mode,
            p.emission_area,
            s.life,
            s.density,
            s.velocity,
            s.weight,
            s.size,
            s.opacity,
            p.far,
            g.offset
        );
        for b in &p.bitmaps {
            let tex = b
                .material
                .map_or("-".into(), |m| texture_name(vfs, cache, m));
            println!(
                "      '{}' {:?} tex {tex} max {} life {:?} rate {} ({:?}) size {} ±{} {:?} dir {:.2} v {} ±{} {:?} drag {} wt {} {:?} op {} ±{} {:?} col {:?} cs {} wind {} inertia {} start {:?} seq {:?} align {}",
                b.name,
                b.blending,
                b.max_particles,
                b.life,
                b.rate,
                b.rate_curve.0,
                b.size,
                b.size_variation,
                b.size_curve.0,
                b.direction,
                b.speed,
                b.speed_variation,
                b.speed_curve.0,
                b.drag,
                b.weight,
                b.weight_curve.0,
                b.opacity,
                b.opacity_variation,
                b.opacity_curve.0,
                b.colours,
                b.colour_scale,
                b.wind_coef,
                b.inertia_coef,
                b.time_to_start,
                b.sequence,
                b.alignment
            );
        }
    }
}

/// Every generator of the particle library reads, in every set; the named effects print.
#[test]
#[ignore]
fn real_particle_gen_library_reads() {
    let wanted: Vec<String> = std::env::var("OPENSH_EFFECTS")
        .unwrap_or_default()
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    for (label, vfs) in opensh_testkit::data_sets() {
        let mut cache = AssetCache::new();
        let scene = cache
            .scene(&vfs, PARTICLE_LIBRARY)
            .expect("particle library");
        let (mut gens, mut bitmaps, mut textured) = (0, 0, 0);
        let roots: Vec<_> = scene
            .nodes
            .iter()
            .filter(|n| n.parent.is_none())
            .map(|n| n.id)
            .collect();
        for root in &roots {
            for g in particle_gen::effect(&scene, *root) {
                gens += 1;
                for b in &g.generator.bitmaps {
                    bitmaps += 1;
                    if b.material.is_some() {
                        textured += 1;
                    }
                    assert!(b.life[0].is_finite() && b.rate.is_finite() && b.size.is_finite());
                }
            }
        }
        println!(
            "{label}: {} roots, {gens} generators, {bitmaps} bitmaps ({textured} with a material)",
            roots.len()
        );
        assert!(gens > 100 && bitmaps > gens && textured * 10 > bitmaps * 9);
        // The splash generator every set carries (`$Splash_water`, life 0.8 s).
        let splash = particle_gen::effect_by_name(&scene, "$Splash_water");
        assert!(!splash.is_empty(), "{label}: $Splash_water");
        assert!((splash[0].generator.bitmaps[0].life[0] - 0.8).abs() < 1e-3);
        for name in &wanted {
            let gens = particle_gen::effect_by_name(&scene, name);
            print_effect(label, &vfs, &mut cache, name, &gens);
        }
    }
}
