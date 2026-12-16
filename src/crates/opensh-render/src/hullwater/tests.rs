use super::*;

fn boat() -> HullWater {
    HullWater {
        position: Vec3::new(30.0, 0.0, -20.0),
        heading: 0.0,
        speed: 5.7,
        length: 67.0,
        beam: 6.2,
        deck: 1.8,
        rise_rate: 0.0,
        crossing_age: f32::INFINITY,
        tower: 4.0,
        tower_height: 4.5,
        seed: 7,
        wash: 0.0,
    }
}

fn map_of(hulls: &[HullWater]) -> HullMap {
    let state = HullWaterState::from_frame(&HullWaterFrame { hulls });
    build_map(&state, hulls[0].position + Vec3::new(40.0, 20.0, 0.0)).expect("a map")
}

/// Hull-frame (x behind the stem, y to the side) → render frame (x, z).
fn world(h: &HullWater, x: f32, y: f32) -> Vec2 {
    let fwd = heading_forward(h.heading);
    let side = Vec2::new(-fwd.y, fwd.x);
    Vec2::new(h.position.x, h.position.z) + fwd * (0.5 * h.length - x) + side * y
}

#[test]
fn bow_wave_sits_at_the_stem_trough_along_the_sides() {
    for heading in [0.0, 0.7, 2.9] {
        let h = HullWater { heading, ..boat() };
        let map = map_of(&[h]);
        // The highest water beside the hull is on the fore body, near the stem.
        let mut best = (f32::MIN, 0.0);
        for k in 0..140 {
            let x = -0.2 * h.length + k as f32;
            for y in [-0.6 * h.beam, 0.6 * h.beam] {
                let p = world(&h, x, y);
                let v = map.height(p.x, p.y);
                if v > best.0 {
                    best = (v, x);
                }
            }
        }
        assert!(best.0 > 0.1, "bow wave {best:?}");
        // (heaped along the fore body, highest near the stem)
        assert!(
            best.1 > 0.0 && best.1 < 0.25 * h.length,
            "crest at {} m",
            best.1
        );
        // A trough beside the hull amidships.
        let p = world(&h, 0.5 * h.length, 0.5 * h.beam + 1.0);
        assert!(map.height(p.x, p.y) < -0.05, "{}", map.height(p.x, p.y));
    }
}

#[test]
fn nothing_ahead_of_the_bow_beyond_its_wave() {
    let h = HullWater {
        heading: 1.3,
        speed: 7.7,
        ..boat()
    };
    let map = map_of(&[h]);
    for i in 0..60 {
        for j in 0..41 {
            let x = -0.15 * h.length - i as f32;
            let y = -40.0 + 2.0 * j as f32;
            let p = world(&h, x, y);
            let s = map.sample(p.x, p.y);
            assert!(s[0].abs() < 0.01 && s[1] < 0.01, "{s:?} at {x}, {y}");
        }
    }
}

#[test]
fn waves_wash_a_white_rim_along_a_stopped_hull() {
    let still = HullWater {
        speed: 0.0,
        ..boat()
    };
    let washed = HullWater { wash: 0.8, ..still };
    let (calm, rough) = (map_of(&[still]), map_of(&[washed]));
    // Abeam, just outside the waterline: white and aerated water in waves, none in a calm
    // sea; gone some metres out; the water's height unchanged.
    let beside = |m: &HullMap, out: f32| {
        let p = world(&still, 0.5 * still.length, 0.5 * still.beam + out);
        m.sample(p.x, p.y)
    };
    assert_eq!(beside(&calm, 0.5)[1], 0.0);
    let near = beside(&rough, 0.5);
    assert!(near[1] > 0.3 && near[2] > 0.4, "{near:?}");
    assert!(beside(&rough, 8.0)[1] < 0.05);
    assert!((near[0] - beside(&calm, 0.5)[0]).abs() < 1e-6);
}

#[test]
fn settles_to_flat() {
    // Stopped and long surfaced: nothing.
    let still = HullWater {
        speed: 0.0,
        ..boat()
    };
    let state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[still] });
    let flat = build_map(&state, still.position).unwrap();
    assert!(
        flat.data
            .iter()
            .all(|c| c[0] == 0.0 && c[1] == 0.0 && c[2] == 0.0)
    );
    // Just surfaced: rings and foam, dying away; nothing left after SETTLE_TIME.
    let peak = |t: f32| {
        let h = HullWater {
            speed: 0.0,
            crossing_age: t,
            ..boat()
        };
        let m = map_of(&[h]);
        m.data.iter().fold((0.0f32, 0.0f32), |a, c| {
            (a.0.max(c[0].abs()), a.1.max(c[1]))
        })
    };
    let (h0, f0) = peak(1.0);
    let (h5, _) = peak(5.0);
    let (h20, _) = peak(20.0);
    assert!(h0 > 0.2 && f0 > 0.5, "{h0} {f0}");
    assert!(h0 > h5 && h5 > h20, "{h0} {h5} {h20}");
    assert_eq!(peak(SETTLE_TIME), (0.0, 0.0));
    // Diving: foam over the hull while shallow, gone once settled deep.
    let diving = |t: f32, deck: f32| {
        let h = HullWater {
            speed: 3.0,
            deck,
            rise_rate: -1.1,
            crossing_age: t,
            ..boat()
        };
        let m = map_of(&[h]);
        let p = world(&h, 0.5 * h.length, 0.0);
        m.sample(p.x, p.y)[1]
    };
    assert!(diving(2.0, -0.5) > 0.5);
    assert!(diving(SETTLE_TIME, -20.0) < 1e-3);
}

#[test]
fn water_never_heaps_over_a_surfaced_deck() {
    // A boat long surfaced (riding a storm's waves does not make her surface again:
    // the caller gives the calm-water deck) at any speed: inside her outline the map
    // never lifts the water to her deck (the observer, 2026-12-13: no hump of water over
    // the whole casing).
    for speed in [0.0, 2.0, 4.0, 6.0, 8.7] {
        let h = HullWater { speed, ..boat() };
        let map = map_of(&[h]);
        for i in 0..=67 {
            for j in -2..=2 {
                let p = world(&h, i as f32, 0.15 * h.beam * j as f32);
                let v = map.height(p.x, p.y);
                assert!(v < 0.75 * h.deck, "{v} m at {i} m, speed {speed}");
            }
        }
    }
}

#[test]
fn surfacing_wells_up_over_the_hull() {
    let h = HullWater {
        speed: 2.0,
        deck: -1.0,
        rise_rate: 1.0,
        crossing_age: f32::INFINITY,
        ..boat()
    };
    let map = map_of(&[h]);
    let p = world(&h, 0.5 * h.length, 0.0);
    let s = map.sample(p.x, p.y);
    assert!(s[0] > 0.2 && s[2] > 0.1, "{s:?}");
}

#[test]
fn map_follows_the_nearest_hull_and_fades_at_its_edge() {
    let a = boat();
    let b = HullWater {
        position: Vec3::new(500.0, 0.0, 600.0),
        ..boat()
    };
    let state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[b, a] });
    let m = build_map(&state, a.position).unwrap();
    let c = m.origin + Vec2::splat(0.5 * m.extent());
    assert!(c.distance(Vec2::new(a.position.x, a.position.z)) < 2.0 * m.texel);
    let edge = MAP_SIZE - 1;
    for i in 0..MAP_SIZE {
        for c in [
            m.data[i],
            m.data[edge * MAP_SIZE + i],
            m.data[i * MAP_SIZE],
            m.data[i * MAP_SIZE + edge],
        ] {
            assert_eq!(c[0], 0.0);
        }
    }
    let empty = HullWaterState::default();
    assert!(build_map(&empty, Vec3::ZERO).is_none());
    let bad = HullWater {
        length: f32::NAN,
        ..boat()
    };
    assert!(HullWaterState::from_frame(&HullWaterFrame { hulls: &[bad] }).is_empty());
}

#[test]
fn map_texels_follow_the_hull_not_the_camera_or_origin() {
    // The same hull a fraction of a texel elsewhere in the render frame (another
    // render origin), seen from different cameras: the same texels round it.
    let a = boat();
    let b = HullWater {
        position: a.position + Vec3::new(0.37, 0.0, -0.81),
        ..boat()
    };
    let map = |h: HullWater, camera: Vec3| {
        build_map(
            &HullWaterState::from_frame(&HullWaterFrame { hulls: &[h] }),
            camera,
        )
        .unwrap()
    };
    let m = map(a, a.position + Vec3::new(30.0, 8.0, 5.0));
    let n = map(b, b.position + Vec3::new(-120.0, 40.0, 210.0));
    let shift = n.origin - m.origin;
    assert!((shift - Vec2::new(0.37, -0.81)).length() < 1e-3, "{shift}");
    let worst = m
        .data
        .iter()
        .zip(&n.data)
        .map(|(p, q)| (p[0] - q[0]).abs().max((p[1] - q[1]).abs()))
        .fold(0.0f32, f32::max);
    let at = (0..m.data.len())
        .max_by(|&i, &j| {
            let d = |k: usize| (m.data[k][0] - n.data[k][0]).abs();
            d(i).total_cmp(&d(j))
        })
        .unwrap();
    assert!(
        worst < 1e-3,
        "{worst} at {} {}: {:?} {:?}",
        at % MAP_SIZE,
        at / MAP_SIZE,
        m.data[at],
        n.data[at]
    );
}

/// Hulls of the classes the observer compared: (length m, beam m).
const SMALL_FAST: (f32, f32) = (33.0, 5.1);
const DESTROYER: (f32, f32) = (114.0, 12.0);
const MERCHANT: (f32, f32) = (150.0, 21.0);
const BOAT: (f32, f32) = (67.0, 6.2);
const KNOT: f32 = 0.514_444;

fn class(dims: (f32, f32), knots: f32) -> HullWater {
    HullWater {
        position: Vec3::new(12.0, 0.0, -7.0),
        heading: 0.6,
        speed: knots * KNOT,
        length: dims.0,
        beam: dims.1,
        deck: 2.0,
        tower: 0.0,
        tower_height: 0.0,
        ..boat()
    }
}

/// Highest and lowest water in a hull's map.
fn extremes(h: HullWater) -> (f32, f32) {
    let m = map_of(&[h]);
    m.data
        .iter()
        .fold((f32::MIN, f32::MAX), |a, c| (a.0.max(c[0]), a.1.min(c[0])))
}

#[test]
fn bow_wave_height_stays_within_its_froude_bounds() {
    // Peak of the water heaped round the hull (m) by length Froude number F_L: low
    // below 0.3 (merchants, boats cruising), up to about a metre near hull speed
    // (destroyers at 30 kn) and a little past it, and lower again once planing (a fast light craft rides over its
    // waves): the bounds of `documentation/rendering/hulls-in-water.md`, "Hulls in the water".
    let bound = |f: f32| {
        if f < 0.3 {
            1.0
        } else if f < 0.8 {
            1.2
        } else {
            0.7
        }
    };
    for (dims, top) in [
        (SMALL_FAST, 42.0),
        (DESTROYER, 36.0),
        (MERCHANT, 16.0),
        (BOAT, 18.0),
    ] {
        let mut k = 2.0;
        while k <= top {
            let h = class(dims, k);
            let froude = h.speed / (G * h.length).sqrt();
            let (high, low) = extremes(h);
            assert!(
                high <= bound(froude) && -low <= bound(froude),
                "{dims:?} at {k} kn (F_L {froude:.2}): {high:.2} / {low:.2} m"
            );
            k += 2.0;
        }
    }
    // Visible at speed: a few tenths of a metre for every class.
    for (dims, k) in [
        (SMALL_FAST, 35.0),
        (DESTROYER, 30.0),
        (MERCHANT, 10.0),
        (BOAT, 17.0),
    ] {
        let (high, _) = extremes(class(dims, k));
        assert!(high > 0.15, "{dims:?} at {k} kn: {high:.2} m");
    }
    // The fast small craft heaps up less than the destroyer, and no more at 42 kn
    // than at 30 kn.
    let small = |k| extremes(class(SMALL_FAST, k)).0;
    assert!(small(35.0) < extremes(class(DESTROYER, 30.0)).0);
    assert!(
        small(42.0) <= small(30.0) * 1.05,
        "{} {}",
        small(42.0),
        small(30.0)
    );
    // The law itself: zero at rest, rising with speed below hull speed.
    assert_eq!(bow_wave_height(0.0, 67.0, 6.2), 0.0);
    assert!(bow_wave_height(4.0, 67.0, 6.2) < bow_wave_height(8.0, 67.0, 6.2));
}

/// The height the ocean mesh draws at render-frame point `p` with the camera at
/// `camera` (x, z): the grid's triangle round `p`, each vertex reading the map at its
/// own mip level (`ocean.wgsl`, `vs_main`; no sea waves).
fn drawn(map: &HullMap, radii: &[f32], segments: usize, camera: Vec2, p: Vec2) -> f32 {
    let rel = p - camera;
    let r = rel.length();
    let i = radii.partition_point(|&x| x <= r) - 1;
    let step = TAU / segments as f32;
    let angle = rel.y.atan2(rel.x).rem_euclid(TAU);
    let j = ((angle / step).floor() as usize).min(segments - 1);
    let a = (r - radii[i]) / (radii[i + 1] - radii[i]);
    let b = angle / step - j as f32;
    let vertex = |ri: usize, aj: usize| {
        let (s, c) = (aj as f32 * step).sin_cos();
        let v = Vec2::new(c, s) * radii[ri];
        let spacing = (v.length() * 3.0 * TAU / segments as f32).max(1e-3);
        let w = camera + v;
        map.sample_lod(w.x, w.y, mesh_lod(spacing, map.texel))[0]
    };
    let (vp, vq) = (vertex(i, j), vertex(i, j + 1));
    let (vr, vs) = (vertex(i + 1, j), vertex(i + 1, j + 1));
    if a + b <= 1.0 {
        vp + b * (vq - vp) + a * (vr - vp)
    } else {
        vs + (1.0 - a) * (vq - vs) + (1.0 - b) * (vr - vs)
    }
}

#[test]
fn hull_water_height_is_the_same_from_any_camera_distance() {
    let segments = 512;
    let (vertices, _) = crate::ocean::polar_grid(segments as u32, 3000.0);
    let radii: Vec<f32> = (0..(vertices.len() - 1) / segments)
        .map(|i| vertices[1 + i * segments][0])
        .collect();
    for (dims, knots) in [
        (SMALL_FAST, 35.0),
        (DESTROYER, 30.0),
        (MERCHANT, 10.0),
        (BOAT, 17.0),
    ] {
        let h = class(dims, knots);
        let (l, b) = (h.length, h.beam);
        let centre = Vec2::new(h.position.x, h.position.z);
        // The camera off the beam, 20, 80 and 300 m from the hull's centre, in a few
        // directions and nudged by fractions of the mesh's spacing there.
        let cameras = |d: f32| {
            (0..6).map(move |k| {
                let a = 0.4 + 0.9 * k as f32;
                centre + Vec2::new(a.cos(), a.sin()) * (d + 0.37 * k as f32)
            })
        };
        // The map does not depend on where the camera is.
        let state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[h] });
        let maps: Vec<HullMap> = [20.0, 80.0, 300.0]
            .iter()
            .map(|&d| {
                let c = cameras(d).next().unwrap();
                build_map(&state, Vec3::new(c.x, 15.0, c.y)).unwrap()
            })
            .collect();
        assert!(maps.iter().all(|m| *m == maps[0]), "{dims:?}");
        let map = &maps[0];
        let (high, low) = extremes(h);
        let peak = high.max(-low);
        // Fixed points: the bow crest beside the stem, the trough amidships, the stern
        // wave, a diverging crest and open water well off the hull.
        let points = [
            (0.04 * l, 0.6 * b),
            (0.5 * l, 0.5 * b + 1.5),
            (l + (0.07 * l).max(MIN_FEATURE), 0.0),
            (0.6 * l, 0.5 * b + 0.2 * l),
            (0.5 * l, 0.7 * l),
        ];
        for &(x, y) in &points {
            let p = world(&h, x, y);
            let truth = map.height(p.x, p.y);
            let at = |d: f32| -> Vec<f32> {
                cameras(d)
                    .map(|c| drawn(map, &radii, segments, c, p))
                    .collect()
            };
            for d in [20.0f32, 80.0, 300.0] {
                // About a pixel and a half on a 1080-line screen at 60° field of view
                // (1.5 mm per metre of distance): the mesh far away draws the water
                // low-passed, never so that it shows.
                let tolerance = 0.0015 * d + 0.02 * peak;
                for v in at(d) {
                    // Never higher or deeper than the water itself (no spikes), and the
                    // same water from wherever the camera is.
                    assert!(
                        v.abs() <= peak + 1e-3,
                        "{dims:?} ({x:.0}, {y:.0}) from {d} m: {v:.3} beyond {peak:.3}"
                    );
                    assert!(
                        (v - truth).abs() <= tolerance,
                        "{dims:?} ({x:.0}, {y:.0}) from {d} m: {v:.3}, the water {truth:.3}"
                    );
                }
            }
        }
    }
}

#[test]
fn mip_chain_keeps_the_mean_and_matches_the_shader() {
    let m = map_of(&[class(SMALL_FAST, 35.0)]);
    assert_eq!(m.mips.len(), MAP_LEVELS - 1);
    let mean =
        |data: &[[f32; 4]]| data.iter().map(|c| f64::from(c[0])).sum::<f64>() / data.len() as f64;
    let base = mean(&m.data);
    for level in &m.mips {
        assert!((mean(level) - base).abs() < 1e-6, "{} {base}", mean(level));
    }
    assert_eq!(m.mips.last().unwrap().len(), 1);
    let shader = include_str!("../../shaders/ocean.wgsl");
    assert!(shader.contains(&format!("const HULL_MAP_LEVELS: f32 = {}.0;", MAP_LEVELS)));
    assert!(shader.contains(&format!("const HULL_MAP_SIZE: f32 = {}.0;", MAP_SIZE)));
    assert!(shader.contains(&format!(
        "const HULL_MESH_LOD_BIAS: f32 = {:.1};",
        MESH_LOD_BIAS
    )));
}

#[test]
fn deck_drains_after_surfacing() {
    let flat = |_: f32, _: f32| 0.0;
    let h = HullWater {
        crossing_age: 1.0,
        ..boat()
    };
    let state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[h] });
    let mut g = ParticleGroups::default();
    drain(&state, 1.0, h.position, &flat, &mut g);
    let g = g.as_slice();
    assert_eq!(g.len(), 1);
    assert!(g[0].len() > 10);
    let late = HullWater {
        crossing_age: 12.0,
        ..boat()
    };
    let state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[late] });
    let mut g = ParticleGroups::default();
    drain(&state, 1.0, h.position, &flat, &mut g);
    assert!(g.as_slice().is_empty());
    // A hull whose stream set draws its water: none of ours.
    let mut state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[h] });
    state.streamed.push(h.position);
    let mut g = ParticleGroups::default();
    drain(&state, 1.0, h.position, &flat, &mut g);
    assert!(g.as_slice().is_empty());
}
