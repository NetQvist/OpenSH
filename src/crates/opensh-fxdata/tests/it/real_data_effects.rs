//! Real-data tests of the weapons' effects from the data (`opensh_fxdata::data_effects`;
//! group `real_data_effects`).

use opensh_assets::AssetCache;
use opensh_fxdata::data_effects::DataEffectSet;

/// Every set links its charges, shells and guns to effects of the particle library, and
/// the effects keep their generators and textures.
#[test]
#[ignore]
fn real_data_effects_weapons_link_their_effects() {
    let sets = opensh_testkit::par_sets(|label, vfs| {
        let mut cache = AssetCache::new();
        let set = DataEffectSet::load(vfs, &mut cache);
        let name = |id: Option<opensh_render::DataEffectId>| {
            id.map_or("-", |i| set.effects[usize::from(i.0)].0.as_str())
                .to_string()
        };
        let r = &set.roles;
        let c = r.charges;
        if let Ok(names) = std::env::var("OPENSH_EFFECTS") {
            for (n, e) in set
                .effects
                .iter()
                .filter(|(n, _)| names.split(',').any(|q| q == n))
            {
                println!("{label} {n}: {e:#?}");
            }
        }
        println!(
            "{label}: {} effects, {} textures; charge splash {} bubbles {} water {} under {} above {}; shells {:?}; guns {:?}",
            set.effects.len(),
            set.sprites.len(),
            name(c.splash),
            name(c.bubbles),
            name(c.water_explosion),
            name(c.under_explosion),
            name(c.above_explosion),
            r.shells
                .iter()
                .map(|s| (s.calibre, name(s.splash), name(s.explosion)))
                .collect::<Vec<_>>(),
            r.guns
                .iter()
                .map(|(k, g)| (*k, name(Some(*g))))
                .collect::<Vec<_>>()
        );
        for (n, e) in &set.effects {
            println!(
                "{label}:   {n}: {} generators, {} bitmaps, {:.1} s",
                e.emitters.len(),
                e.emitters.iter().map(|g| g.bitmaps.len()).sum::<usize>(),
                e.duration()
            );
        }
        assert!(
            c.complete(),
            "{label}: the charges' blast and the sea's answer"
        );
        assert!(r.shells.len() > 10, "{label}: shells by bore");
        assert!(
            r.shells.iter().all(|s| s.splash.is_some()),
            "{label}: every shell splashes"
        );
        assert!(!r.guns.is_empty(), "{label}: the guns' fire");
        assert!(set.sprites.len() >= 5, "{label}: textures");
        // The deck gun's bore finds its shell and fire.
        assert!(
            r.shell(0.088)
                .is_some_and(|s| (s.calibre - 0.088).abs() < 1e-4)
        );
        assert!(r.gun_fire(0.088).is_some());
        // Every shell burns its trace: the guns from 76 mm `@Shell_trace_Fast` (stock 0.4 m,
        // the packs 1.8 m wide), the light flak `@Bulet_trace_Fast` (0.2 ± 0.1 m), 0.02 s of
        // flight long, brightest at the head.
        assert!(
            r.shells.iter().all(|s| s.trace.is_some()),
            "{label}: every shell's trace"
        );
        let heavy = r.shell(0.088).and_then(|s| s.trace).unwrap();
        let light = r.shell(0.02).and_then(|s| s.trace).unwrap();
        println!("{label}: deck gun trace {heavy:?}; light flak trace {light:?}");
        assert!((heavy.span - 0.02).abs() < 1e-4, "{label}: {}", heavy.span);
        assert!(
            heavy.width[0] > light.width[0],
            "{label}: the heavy trace is wider"
        );
        assert!(
            (0.3..2.0).contains(&heavy.width[0]),
            "{label}: {}",
            heavy.width[0]
        );
        assert!(heavy.radiance[0].x > heavy.radiance[0].z && heavy.radiance[0].x > 1.0);
        // The slicks' oil spots: flat dark `splash_donut` sheets, tens of metres wide, a
        // run of 90 s whose spots live 120 s.
        let slick = set.slick.expect("the oil spots");
        let fx = &set.effects[usize::from(slick.0)].1;
        let bitmaps: Vec<_> = fx.emitters.iter().flat_map(|e| &e.bitmaps).collect();
        assert_eq!(bitmaps.len(), 4, "{label}");
        assert!(
            bitmaps.iter().all(|b| b.flat
                && !b.additive
                && b.sprite.is_some()
                && (30.0..400.0).contains(&b.size)
                && (b.life - 120.0).abs() < 1e-3
                && b.colours.iter().all(|(_, c)| c.max_element() < 0.05)),
            "{label}: {bitmaps:#?}"
        );
        assert!((fx.full_duration() - 210.0).abs() < 1.0, "{label}");
        set.effects.len()
    });
    println!("effects per set: {sets:?}");
}

/// A pack's effects name materials another library file defines (the ring sprite of its
/// shell and bullet water splashes): every bitmap that names a material gets its sprite.
#[test]
#[ignore]
fn real_data_effects_water_splash_rings_resolve() {
    opensh_testkit::par_sets(|label, vfs| {
        let mut cache = AssetCache::new();
        let set = DataEffectSet::load(vfs, &mut cache);
        for (n, e) in set.effects.iter().filter(|(n, _)| {
            n.eq_ignore_ascii_case("&Shell_water_explosion")
                || n.eq_ignore_ascii_case("&Bullet_water_splash_deep")
        }) {
            let bitmaps = e.emitters.iter().flat_map(|g| g.bitmaps.iter());
            let missing = bitmaps.filter(|b| b.sprite.is_none()).count();
            println!("{label} {n}: {missing} bitmaps without a texture");
            assert_eq!(missing, 0, "{label} {n}: every bitmap has its texture");
        }
    });
}
