//! Real-data tests of the weapons' effects from the data (`opensh_fxdata::data_effects`;
//! group `real_data_effects`).

use opensh_assets::AssetCache;
use opensh_assets::particle_gen;
use opensh_fxdata::data_effects::{self, DataEffectSet, LaunchShape};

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

/// The packs' effect launchers (OAE 12, GWX 9: on the fires, smoke, foam, burning oil and the
/// crewmen's debris; stock none): every one nests its position in its direction and links a
/// node of the particle or material library; every linked node but OAE's empty
/// `#Fire_small2` has generators. The fires' launchers come with the ships' fire effects,
/// GWX's burning oil's with its effect.
#[test]
#[ignore]
fn real_data_effects_launchers_link_effects_that_load() {
    let counts = opensh_testkit::par_sets(|label, vfs| {
        let mut cache = AssetCache::new();
        let all = data_effects::library_launchers(vfs, &mut cache);
        let mut empty = Vec::new();
        for l in &all {
            let file = data_effects::effect_library(vfs, &mut cache, l.record.object);
            let Some(file) = file else {
                panic!("{label} {}: the link resolves in a library", l.node);
            };
            let scene = cache.scene(vfs, file).unwrap();
            let linked = scene.name(l.record.object).unwrap_or("-").to_string();
            let generators = particle_gen::effect(&scene, l.record.object).len();
            println!(
                "{label}: {} {} delay {} s -> {file} {linked} ({generators} generators)",
                l.file, l.node, l.record.delay
            );
            if generators == 0 {
                empty.push(linked);
            }
            assert_eq!(l.record.shape, LaunchShape::Nested, "{label} {}", l.node);
            assert!(!l.record.guarded, "{label} {}", l.node);
        }
        assert!(
            empty.iter().all(|n| n == "#Fire_small2"),
            "{label}: linked effects without generators {empty:?}"
        );
        let set = DataEffectSet::load(vfs, &mut cache);
        let fire = |id: Option<opensh_render::DataEffectId>| {
            id.and_then(|i| set.launchers.get(&i)).map_or(0, Vec::len)
        };
        println!(
            "{label}: {} launchers ({} linking an empty node); the big fire's {}, the small fire's {}, burning oil {:?}",
            all.len(),
            empty.len(),
            fire(set.ship_fire.big),
            fire(set.ship_fire.small),
            set.burning_oil.map(|i| fire(Some(i)))
        );
        match label {
            "stock" => {
                assert!(all.is_empty() && set.launchers.is_empty(), "{label}");
            }
            "oae" | "gwx" => {
                assert_eq!(all.len(), if label == "oae" { 12 } else { 9 }, "{label}");
                assert!(fire(set.ship_fire.big) >= 3, "{label}: the big fire's");
                assert!(fire(set.ship_fire.small) >= 3, "{label}: the small fire's");
                assert_eq!(set.burning_oil.is_some(), label == "gwx", "{label}");
            }
            _ => {}
        }
        (label, all.len())
    });
    println!("effect launchers per set: {counts:?}");
}

/// The effects' choices and strength records (`EffectChoices`, `ScalableParticleEffect`):
/// every one sits in the effect libraries (stock 9 and 6, OAE 14 and 7, GWX 13 and 13),
/// every choice's height is 0 or 5 and its link, where it has one, names an effect that
/// draws; the loaded effects carry them (the zone effects' splinter blasts swap for the
/// depth charge's blast under water, the ships' fires play nothing there).
#[test]
#[ignore]
fn real_data_effects_choices_and_strength_records() {
    let counts = opensh_testkit::par_sets(|label, vfs| {
        let mut cache = AssetCache::new();
        let mut files: Vec<String> = vfs
            .files_in("data/Library")
            .into_iter()
            .map(|e| e.path.clone())
            .filter(|p| p.to_ascii_lowercase().ends_with(".dat"))
            .collect();
        files.sort();
        let (mut choices, mut linked, mut scalable) = (0, 0, 0);
        for f in &files {
            let Ok(scene) = cache.scene(vfs, f) else {
                continue;
            };
            for c in &scene.controllers {
                let node = scene.name(c.target).unwrap_or("?").to_string();
                if c.class == "EffectChoices" {
                    let r = particle_gen::choice(&scene, c.target)
                        .unwrap_or_else(|| panic!("{label} {node}: the choice reads"));
                    choices += 1;
                    assert!(
                        r.height == 0.0 || r.height == 5.0,
                        "{label} {node}: {}",
                        r.height
                    );
                    let alt = r.alternative.map(|id| {
                        let file = data_effects::effect_library(vfs, &mut cache, id)
                            .unwrap_or_else(|| panic!("{label} {node}: the link resolves"));
                        let lib = cache.scene(vfs, file).unwrap();
                        assert!(
                            !particle_gen::effect(&lib, id).is_empty(),
                            "{label} {node}: the alternative draws"
                        );
                        lib.name(id).unwrap_or("?").to_string()
                    });
                    linked += usize::from(alt.is_some());
                    println!(
                        "{label}: {f} {node}: under {} height {} -> {}",
                        r.under,
                        r.height,
                        alt.as_deref().unwrap_or("nothing")
                    );
                } else if c.class == "ScalableParticleEffect" {
                    let r = particle_gen::scalable(&scene, c.target)
                        .unwrap_or_else(|| panic!("{label} {node}: the record reads"));
                    scalable += 1;
                    println!(
                        "{label}: {f} {node}: scale {} area {:?} {:?} move {:?}",
                        r.scale,
                        r.emission_area,
                        r.global,
                        r.move_to.and_then(|id| scene.name(id))
                    );
                }
            }
        }
        let set = DataEffectSet::load(vfs, &mut cache);
        let root = |id: Option<opensh_render::DataEffectId>| {
            id.and_then(|i| set.effects[usize::from(i.0)].1.root_choice())
        };
        // The ships' fires: under the sea, nothing.
        for fire in [set.ship_fire.small, set.ship_fire.big] {
            let c = root(fire).unwrap_or_else(|| panic!("{label}: the fire's choice"));
            assert!(
                c.under && c.height == 0.0 && c.alternative.is_none(),
                "{label}"
            );
        }
        // The zone effects' splinter blasts: under the sea, the alternative blast.
        let blast = set
            .zone_effect("#Small_splinter_explosion")
            .or_else(|| set.zone_effect("#Splinter_explosion"));
        if let Some(c) = root(blast) {
            let alt = c.alternative.expect("the splinter blast's alternative");
            println!(
                "{label}: the splinter blast under water plays {}",
                set.effects[usize::from(alt.0)].0
            );
            assert!(c.under && c.height == 0.0, "{label}");
        }
        // Every loaded choice with a link in the data has its alternative registered.
        let loaded = set
            .effects
            .iter()
            .flat_map(|(_, e)| e.emitters.iter().flat_map(|g| &g.choices))
            .filter(|c| c.choice.alternative.is_some())
            .count();
        let scaled = set
            .effects
            .iter()
            .filter(|(_, e)| e.emitters.iter().any(|g| g.scaling.is_some()))
            .map(|(n, _)| n.as_str())
            .collect::<Vec<_>>();
        println!(
            "{label}: {choices} choices ({linked} linked), {scalable} strength records; \
             loaded: {loaded} emitter choices linked, scaled effects {scaled:?}"
        );
        let expected = match label {
            "stock" => (9, 6),
            "oae" => (14, 7),
            _ => (13, 13),
        };
        assert_eq!((choices, scalable), expected, "{label}");
        (label, choices, linked, scalable)
    });
    println!("choices, linked, strength records per set: {counts:?}");
}

/// The last birth (s after the start) of a generator bitmap's particles: where the summed
/// rate over the generator's life passes its last half particle (64 steps).
fn last_birth(life: f32, b: &particle_gen::GenBitmap, s: &particle_gen::GlobalScale) -> f32 {
    let steps = 64;
    let dt = life / steps as f32;
    let (mut sum, mut last) = (0.0, 0.0);
    for k in 0..steps {
        let t = k as f32 * dt;
        let r = b.rate * s.density * b.rate_curve.at(t / life).max(0.0);
        if r > 0.0 {
            sum += r * dt;
            if sum >= 0.5 {
                last = t + dt;
            }
        }
    }
    last
}

/// The torpedo's procedural hit against the data generators it links (report only): the
/// white curtain (about 3.2-4 s, *our fit*) against the generators of its water explosion
/// (`amun_Torpedo` `Detonating.water_explosion`), the fireball and smoke (4-5.5 s, *our
/// fit*) against its blast above the water (`Detonating.above_explosion`). Each generator
/// removes itself once its run is over and no particle lives: `LifeTime` plus its longest
/// particle life (run mode 0); its visible life ends with the last particle born. The
/// standing parts are compared (the patches lying flat on the sea and the additive
/// flashes left out); "differs" marks a life under half or over twice ours.
#[test]
#[ignore]
fn real_data_effects_torpedo_lives_against_procedural() {
    use opensh_formats::controllers::{self, Value};
    opensh_testkit::par_sets(|label, vfs| {
        let mut cache = AssetCache::new();
        let library = cache.scene(vfs, particle_gen::PARTICLE_LIBRARY).unwrap();
        let sim = cache.scene(vfs, "data/Library/Torpedo.sim").unwrap();
        let link = |key: &str| {
            sim.controllers
                .iter()
                .filter(|c| c.class == "amun_Torpedo")
                .filter_map(|c| controllers::decode(c).ok()?.tree().cloned())
                .find_map(|t| t.get(key).and_then(Value::as_id).filter(|i| !i.is_none()))
        };
        for (key, ours, procedural) in [
            ("Detonating.water_explosion", "curtain", [3.2, 4.0]),
            (
                "Detonating.above_explosion",
                "fireball and smoke",
                [4.0, 5.5],
            ),
        ] {
            let Some(root) = link(key) else {
                println!("{label}: no {key}");
                continue;
            };
            let name = library.name(root).unwrap_or("?");
            let (mut removed, mut visible, mut standing) = (0.0f32, 0.0f32, 0.0f32);
            for g in particle_gen::effect(&library, root) {
                let p = &g.generator;
                let life = if p.life_time > 0.0 { p.life_time } else { 1.0 };
                let particle = |b: &particle_gen::GenBitmap| {
                    (b.life[0] + b.life[1].abs()) * p.global.life + b.time_to_start[0]
                };
                let longest = p.bitmaps.iter().map(particle).fold(0.0, f32::max);
                let seen = p
                    .bitmaps
                    .iter()
                    .map(|b| last_birth(life, b, &p.global) + particle(b))
                    .fold(0.0, f32::max);
                println!(
                    "{label}: {name} / {}: run mode {}, life {life} s; removed at {:.1} s, \
                     last particle gone {seen:.1} s",
                    g.node_name,
                    p.run_mode,
                    life + longest
                );
                if p.run_mode == 0 && !p.bitmaps.is_empty() {
                    removed = removed.max(life + longest);
                    visible = visible.max(seen);
                    let stands = |b: &&particle_gen::GenBitmap| {
                        b.alignment != 2 && b.blending != particle_gen::Blending::Additive
                    };
                    let seen = p
                        .bitmaps
                        .iter()
                        .filter(stands)
                        .map(|b| last_birth(life, b, &p.global) + particle(b))
                        .fold(0.0, f32::max);
                    standing = standing.max(seen);
                }
            }
            let differs = standing < 0.5 * procedural[0] || standing > 2.0 * procedural[1];
            println!(
                "{label}: {ours} {:.1}-{:.1} s (ours) against {name}: standing parts gone by \
                 {standing:.1} s{}, every particle by {visible:.1} s, removed at {removed:.1} s",
                procedural[0],
                procedural[1],
                if differs { " (differs)" } else { "" }
            );
            assert!(visible.is_finite() && removed >= visible, "{label} {name}");
        }
    });
}
