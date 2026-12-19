use super::*;

/// Everything derived from the ships for one frame.
#[derive(Debug, Clone, Default)]
pub(crate) struct Derived {
    pub smoke: Vec<SmokeEmitter>,
    pub particles: Vec<ShipParticles>,
    pub patches: Vec<Patch>,
    pub lights: Vec<FireLight>,
    pub wet: Vec<WetBox>,
}

/// Oriented footprint of a box (model corners under `pose`) on the plane `y = level`: its
/// centre, unit long axis, half length and half width; `None` if the box does not cross
/// the plane.
pub(crate) fn waterline_footprint(
    pose: Mat4,
    corners: &[Vec3; 8],
    level: f32,
) -> Option<(Vec2, Vec2, f32, f32)> {
    let world: Vec<Vec3> = corners.iter().map(|&c| pose.transform_point3(c)).collect();
    let mut hits: Vec<Vec2> = Vec::new();
    for a in 0..8 {
        for bit in [1, 2, 4] {
            let b = a | bit;
            if b == a {
                continue;
            }
            let (p, q) = (world[a], world[b]);
            if (p.y - level) * (q.y - level) <= 0.0 && (p.y - q.y).abs() > 1e-6 {
                let t = (level - p.y) / (q.y - p.y);
                let x = p.lerp(q, t);
                hits.push(Vec2::new(x.x, x.z));
            }
        }
    }
    if hits.len() < 3 {
        return None;
    }
    // Long axis: the hull's forward projected on the plane (or its side when it stands
    // nearly upright).
    let fwd = pose.transform_vector3(Vec3::NEG_Z);
    let side = pose.transform_vector3(Vec3::X);
    let axis = Vec2::new(fwd.x, fwd.z)
        .try_normalize()
        .or_else(|| Vec2::new(side.x, side.z).try_normalize())
        .unwrap_or(Vec2::Y);
    let perp = Vec2::new(-axis.y, axis.x);
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for h in &hits {
        let p = Vec2::new(h.dot(axis), h.dot(perp));
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let mid = 0.5 * (lo + hi);
    let centre = axis * mid.x + perp * mid.y;
    let half = 0.5 * (hi - lo);
    Some((centre, axis, half.x.max(0.5), half.y.max(0.5)))
}

/// Derives the frame's fires, smoke, bubbles, sea patches and wet boxes from the ships;
/// `sea_level` is the mean sea level (render y), `camera` decides which are kept when
/// there are more than the limits.
pub(crate) fn derive(state: &ShipsState, sea_level: f32, camera: Vec3) -> Derived {
    let mut d = Derived::default();
    let mut order: Vec<(f32, usize)> = state
        .ships
        .iter()
        .enumerate()
        .map(|(i, s)| (s.pose.w_axis.truncate().distance(camera), i))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let wind = Vec3::new(state.wind.x, 0.0, state.wind.z);
    for &(_, i) in &order {
        let ship = &state.ships[i];
        let v = ship.view();
        derive_boxes(&mut d, ship, &v, sea_level);
        let burning = derive_fires(&mut d, state, ship, &v, sea_level);
        derive_oil(&mut d, state, ship, (sea_level, wind), burning);
    }
    d.patches.truncate(MAX_PATCHES);
    d.wet.truncate(MAX_WET_BOXES);
    d.lights.sort_by(|a, b| {
        a.position
            .distance(camera)
            .total_cmp(&b.position.distance(camera))
    });
    d.lights.truncate(MAX_SHIP_LIGHTS);
    d
}

/// The wet boxes of a ship's parts and, for a sinking ship, the waterline foam, the boil
/// where a part went under and the bubble streams of its submerged hull.
fn derive_boxes(d: &mut Derived, ship: &OwnedShip, v: &ShipVisual<'_>, sea_level: f32) {
    let sinking = ship.loss.is_some();
    let t_loss = ship.since_loss;
    for (k, (pose, corners, part_len)) in v.boxes().into_iter().enumerate() {
        let seed = ship.seed.wrapping_add(k as u32 * 7919);
        let world: Vec<Vec3> = corners.iter().map(|&c| pose.transform_point3(c)).collect();
        let top = world.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        let bottom = world.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        let centre = world.iter().copied().sum::<Vec3>() / 8.0;
        // Wetness box (model space of this pose).
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for c in &corners {
            lo = lo.min(*c);
            hi = hi.max(*c);
        }
        d.wet.push(WetBox {
            world_to_model: pose.inverse(),
            min: lo - Vec3::splat(1.0),
            max: hi + Vec3::splat(1.0),
            wet: if sinking { 1.0 } else { 0.6 },
        });
        if !sinking {
            continue;
        }
        // Escaping air: strong while the hull goes down, *guess*.
        let air = (0.6 + 0.4 * (-t_loss / 120.0).exp()).min(1.0);
        match waterline_footprint(pose, &corners, sea_level) {
            Some((c, axis, hl, hw)) => {
                d.patches.push(Patch {
                    kind: PatchKind::Waterline,
                    centre: c,
                    axis,
                    half_length: hl,
                    half_width: hw,
                    strength: air,
                    seed,
                });
                d.particles.push(ShipParticles::Burst {
                    centre: Vec3::new(c.x, sea_level, c.y),
                    axis,
                    half_length: hl,
                    half_width: hw,
                    rate: air,
                    seed,
                });
            }
            None if top < sea_level => {
                // Gone under: a boil over where it went down, fading as it sinks
                // deeper (about 40 m), *guess*.
                let depth = sea_level - top;
                let strength = (-depth / 15.0).exp();
                if strength > 0.05 {
                    d.patches.push(Patch {
                        kind: PatchKind::Boil,
                        centre: Vec2::new(centre.x, centre.z),
                        axis: Vec2::Y,
                        half_length: 0.35 * part_len + 0.5 * depth,
                        half_width: 0.35 * part_len + 0.5 * depth,
                        strength,
                        seed,
                    });
                    d.particles.push(ShipParticles::Burst {
                        centre: Vec3::new(centre.x, sea_level, centre.z),
                        axis: Vec2::Y,
                        half_length: 0.25 * part_len,
                        half_width: 0.25 * part_len,
                        rate: strength,
                        seed,
                    });
                }
            }
            None => {}
        }
        // Bubble streams from the submerged hull: the deck edge where it is under,
        // else halfway up the side (a few points along each side).
        if bottom < sea_level {
            let n = 5;
            for j in 0..n {
                let f = (j as f32 + 0.5) / n as f32;
                let (lo, hi) = if j % 2 == 0 { (0, 2) } else { (1, 3) };
                let deck = corners[hi].lerp(corners[hi + 4], f);
                let keel = corners[lo].lerp(corners[lo + 4], f);
                let deck_w = pose.transform_point3(deck);
                let p = if deck_w.y < sea_level - 0.5 {
                    deck_w
                } else {
                    pose.transform_point3(deck.lerp(keel, 0.5))
                };
                if p.y < sea_level - 0.5 && p.y > sea_level - 60.0 {
                    d.particles.push(ShipParticles::Bubbles {
                        origin: p,
                        spread: 0.15 * part_len / n as f32 + 1.0,
                        surface: sea_level,
                        rate: air,
                        seed: seed.wrapping_add(j * 31),
                    });
                }
            }
        }
    }
}

/// A ship's fires above the water (and just under it while it sinks): particles, lights and
/// soot; the strongest intensity that burns.
fn derive_fires(
    d: &mut Derived,
    state: &ShipsState,
    ship: &OwnedShip,
    v: &ShipVisual<'_>,
    sea_level: f32,
) -> f32 {
    let sinking = ship.loss.is_some();
    // Fires: above the water they burn, light and soot; under it they go out.
    let mut burning = 0.0f32;
    for f in &ship.fires {
        let mut pos = v.part_pose(f.position.z).transform_point3(f.position);
        let height = pos.y - sea_level;
        if height < 0.3 {
            // A sinking hull's fire just gone under burns on at the waterline beside
            // it (*guess*: a C2's fire on the water by her overturned half); deeper it
            // is out.
            if !sinking || height < -FIRE_AT_WATERLINE {
                continue;
            }
            pos.y = sea_level + 0.3;
        }
        burning = burning.max(f.intensity);
        let size = f.size * f.intensity.clamp(0.0, 1.0).sqrt();
        // The list is sorted by intensity every frame. Keep the flicker and
        // particle stream with their model-space source when two zones swap.
        let seed = f.position.to_array().into_iter().fold(ship.seed, |key, x| {
            (key ^ x.to_bits())
                .wrapping_mul(0x0100_0193)
                .rotate_left(11)
        });
        d.particles.push(ShipParticles::Fire {
            position: pos,
            velocity: ship.velocity,
            size: f.size,
            intensity: f.intensity.clamp(0.0, 1.0),
            big: f.big,
            damaged_for: ship.damaged_for,
            seed,
        });
        d.lights.push(FireLight {
            position: pos + Vec3::Y * (0.6 * size),
            color: fire_light(size, f.intensity, state.time, (seed % 1000) as f32),
            soot_radius: 1.2 * f.size,
        });
    }
    burning
}

/// A ship's oil slick, its spots and, while a fire burns above the water, the oil's fire;
/// `burning` is the strongest fire intensity of the ship.
fn derive_oil(
    d: &mut Derived,
    state: &ShipsState,
    ship: &OwnedShip,
    (sea_level, wind): (f32, Vec3),
    burning: f32,
) {
    let sinking = ship.loss.is_some();
    // Oil slick: spreads with √t from the hull, elongated and carried downwind; a
    // tanker's burns near the hull while the ship burns (*guesses*; history: slicks of
    // hundreds of metres within the hour).
    if ship.oil > 0.0 && ship.damaged_for > 0.0 {
        let t = ship.damaged_for;
        let radius = ((0.5 * ship.hull.beam + 2.5 * t.sqrt()) * ship.oil.cbrt()).min(500.0);
        let here = ship.pose.w_axis.truncate();
        let wind_dir = Vec2::new(wind.x, wind.z).try_normalize().unwrap_or(Vec2::Y);
        let drift = Vec2::new(wind.x, wind.z) * OIL_DRIFT * t.min(3600.0);
        let centre = Vec2::new(here.x, here.z) + 0.5 * drift;
        d.patches.push(Patch {
            kind: PatchKind::Oil,
            centre,
            axis: wind_dir,
            half_length: 1.4 * radius + 0.5 * drift.length(),
            half_width: radius,
            // Fresh oil while she sinks, then the slick thins out where she went down.
            strength: (0.5 + 0.5 * ship.oil)
                * smoothstep(0.0, 20.0, t)
                * (1.0
                    - if sinking {
                        smoothstep(OIL_FRESH, AFTERMATH, ship.since_loss)
                    } else {
                        0.0
                    }),
            seed: ship.seed ^ 0x6f69_6c00,
        });
        // The data's dark oil spots on it while she leaks fresh oil (until
        // `OIL_FRESH` after her loss); they drift with the slick.
        d.particles.push(ShipParticles::OilSpots {
            origin: Vec3::new(here.x, sea_level, here.z),
            age: t,
            fed: if sinking {
                t - ship.since_loss + OIL_FRESH
            } else {
                f32::INFINITY
            },
            drift: Vec3::new(wind.x, 0.0, wind.z) * OIL_DRIFT,
            scale: ship.oil.cbrt(),
            seed: ship.seed ^ 0x7370_6f74,
        });
        // Only while a fire still burns above the water: a hull gone under feeds no
        // flames here (the simulation's burning oil on the sea is drawn on its own).
        if burning > 0.0 && ship.oil >= 0.5 {
            let r = radius.min(0.6 * ship.hull.length);
            d.particles.push(ShipParticles::OilFire {
                centre: Vec3::new(here.x, sea_level, here.z),
                radius: r,
                intensity: burning * ship.oil,
                seed: ship.seed ^ 0x6275_726e,
            });
            d.smoke.push(SmokeEmitter {
                position: Vec3::new(here.x, sea_level + 2.0, here.z),
                velocity: Vec3::ZERO,
                size: (0.3 * r).clamp(4.0, 25.0),
                density: burning * ship.oil,
                kind: SmokeKind::Fire,
                seed: ship.seed ^ 0x6f73_6d6b,
                out_for: 0.0,
            });
            let size = (0.3 * r).clamp(4.0, 25.0);
            d.lights.push(FireLight {
                position: Vec3::new(here.x, sea_level + 0.6 * size, here.z),
                color: fire_light(size, burning * ship.oil, state.time, 0.0),
                soot_radius: 0.0,
            });
        }
    }
}
