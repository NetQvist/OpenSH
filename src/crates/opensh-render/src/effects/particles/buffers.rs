use super::*;

/// The working lists of [`build_into`], kept between frames so building allocates only
/// while the scene grows.
#[derive(Debug, Default)]
pub(crate) struct ParticleBuffers {
    particles: Vec<Particle>,
    /// Per particle: sun transmittance, sky visibility, air in-scattering and transmittance.
    lights: Vec<(f32, f32, Vec3, Vec3)>,
    group: Vec<Particle>,
    occluders: Occluders,
    /// The packed particles drawn and, by distance, their draw order.
    packed: Vec<ParticleRaw>,
    order: Vec<(f32, u32)>,
    /// The result of the last build.
    pub out: Vec<ParticleRaw>,
    /// The water reaching the eye in the last build ([`lens_spray`]).
    pub lens_spray: f32,
}

/// All particles of the frame, lit, with aerial perspective, sorted back to front and
/// packed for the GPU (at most [`MAX_PARTICLES`], the nearest kept), into `buffers.out`.
pub(crate) fn build_into<'b>(
    buffers: &'b mut ParticleBuffers,
    src: &ParticleSources<'_>,
) -> &'b [ParticleRaw] {
    let ParticleSources {
        state,
        time,
        ship_smoke,
        ships,
        extra,
        density,
        camera,
        lighting,
        sea_level,
        view,
        lens_reach,
    } = *src;
    let ParticleBuffers {
        particles,
        lights,
        group,
        occluders,
        packed,
        order,
        out,
        lens_spray: spray_at_lens,
    } = buffers;
    particles.clear();
    lights.clear();
    group.clear();
    *spray_at_lens = 0.0;
    let wind = horizontal(state.wind);
    let sun = lighting.direction_to_sun.try_normalize().unwrap_or(Vec3::Y);
    let sky = match lighting.background {
        Background::Sky(sky) => Some(sky),
        Background::Color(_) => None,
    };
    // `spray`: the lens reach of the group's spray.
    let mut flush = |group: &mut Vec<Particle>,
                     particles: &mut Vec<Particle>,
                     (spray, rate): (f32, f32)| {
        if group.is_empty() {
            return;
        }
        // Out of the view: not drawn, so not lit either (each group shadows only itself).
        if view.is_some_and(|v| !group_in_view(group, camera, v)) {
            group.clear();
            return;
        }
        *spray_at_lens += rate * lens_spray(group, camera, (lens_reach.droplets, spray), density);
        // Aerial perspective once per group, at its centre (a group spans far less than
        // its distance, where the haze matters).
        let centre = group.iter().map(|p| p.pos).sum::<Vec3>() / group.len() as f32;
        let rel = centre - camera;
        let dist = rel.length();
        let (inscatter, through) = match &sky {
            Some(sky) if dist > 1.0 && dist.is_finite() => crate::sky::aerial(
                camera.y - sea_level.unwrap_or(0.0),
                rel / dist,
                dist,
                sun,
                sky,
            ),
            _ => (Vec3::ZERO, Vec3::ONE),
        };
        group_light(group, sun, occluders, |sun_t, sky_v| {
            lights.push((sun_t, sky_v, inscatter, through));
        });
        particles.append(group);
    };
    for e in &state.points {
        if e.age > e.kind.duration() * e.strength.cbrt().max(1.0) {
            continue;
        }
        point_particles(e, state, (density, wind, sea_level), group);
        let r = &lens_reach;
        let reach = match e.kind {
            PointEffectKind::WaterColumn => (r.column, r.rate[1]),
            PointEffectKind::Dome => (r.dome, r.rate[2]),
            PointEffectKind::ShellSplash => (r.splash, r.rate[3]),
            _ => (r.spray, r.rate[4]),
        };
        flush(group, particles, reach);
    }
    // Fires close together share their smoke ([`smoke_shares`]): the burning oil's and
    // sites' first, then the ships' own, in the order drawn below.
    let shares = smoke_shares(&fire_positions(state, ship_smoke, ships));
    let mut share = shares.iter().copied();
    for s in state.smoke.iter().chain(ship_smoke) {
        // A fire (burning oil on the sea) plays the data's big fire where it has one.
        let data = s.kind == SmokeKind::Fire && {
            let k = share.next().unwrap_or(1.0);
            data_fire(
                s,
                s.size,
                true,
                (time, f32::INFINITY, &state.data),
                density,
                wind,
                k,
                group,
            )
        };
        if !data {
            smoke(
                s,
                &state.funnel,
                (time, f32::INFINITY),
                density,
                wind,
                group,
            );
        }
        flush(group, particles, (lens_reach.spray, lens_reach.rate[4]));
    }
    for src in ships {
        let k = match src {
            ShipParticles::Fire { .. } => share.next().unwrap_or(1.0),
            _ => 1.0,
        };
        let sea = sea_level.unwrap_or(0.0);
        ship_particles(src, (time, &state.data), density, (wind, sea), k, group);
        flush(group, particles, (lens_reach.spray, lens_reach.rate[4]));
    }
    for g in extra {
        group.extend_from_slice(g);
        flush(group, particles, (lens_reach.spray, lens_reach.rate[4]));
    }
    pack_nearest(particles, lights, (packed, order, out), camera);
    out
}

/// Where the fires burn: the effects' and ships' smoke fires, then the ships' own fires.
fn fire_positions(
    state: &EffectsState,
    ship_smoke: &[SmokeEmitter],
    ships: &[ShipParticles],
) -> Vec<Vec3> {
    state
        .smoke
        .iter()
        .chain(ship_smoke)
        .filter(|s| s.kind == SmokeKind::Fire)
        .map(|s| s.position)
        .chain(ships.iter().filter_map(|src| match *src {
            ShipParticles::Fire { position, .. } => Some(position),
            _ => None,
        }))
        .collect()
}

/// Packs the visible particles (with their light), keeps the nearest [`MAX_PARTICLES`] and
/// sorts them back to front into `out`.
fn pack_nearest(
    particles: &[Particle],
    lights: &[(f32, f32, Vec3, Vec3)],
    (packed, order, out): (
        &mut Vec<ParticleRaw>,
        &mut Vec<(f32, u32)>,
        &mut Vec<ParticleRaw>,
    ),
    camera: Vec3,
) {
    packed.clear();
    packed.extend(
        particles
            .iter()
            .zip(lights.iter())
            .filter(|(p, _)| p.opacity > 1e-3 && p.size > 0.0 && p.pos.is_finite())
            .map(|(p, &(sun_t, sky_v, inscatter, through))| ParticleRaw {
                center_size: p.pos.extend(p.size).to_array(),
                albedo_opacity: p.albedo.extend(p.opacity.min(1.0)).to_array(),
                emissive_rotation: p.emissive.extend(p.rotation).to_array(),
                through_layer: through.extend(p.layer.index()).to_array(),
                inscatter_soft: inscatter.extend(pack_horizontal(p.velocity)).to_array(),
                light: [sun_t, sky_v, p.forward, p.occlusion],
                streak: p.streak.extend(p.edge_fade).to_array(),
                sheet: p
                    .sheet
                    .extend(p.velocity.filter(|v| v.is_finite()).map_or(0.0, |v| v.y))
                    .to_array(),
            }),
    );
    order.clear();
    order.extend(packed.iter().enumerate().map(|(k, raw)| {
        let pos = Vec3::from_slice(&raw.center_size[..3]);
        (pos.distance(camera), k as u32)
    }));
    // (Equal distances keep their generation order.)
    let near_first = |a: &(f32, u32), b: &(f32, u32)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
    if order.len() > MAX_PARTICLES {
        order.select_nth_unstable_by(MAX_PARTICLES, near_first);
        order.truncate(MAX_PARTICLES);
    }
    // Back to front.
    order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    out.clear();
    out.extend(order.iter().map(|&(_, k)| packed[k as usize]));
}

/// The particles of one point effect `e`.
pub(super) fn point_particles(
    e: &PointEffect,
    state: &EffectsState,
    (density, wind, sea_level): (f32, Vec3, Option<f32>),
    group: &mut Vec<Particle>,
) {
    match e.kind {
        // A torpedo's column (strength above 1) is a dense white sheet: more spray the
        // stronger it is (the data's torpedo explosion throws 350 white spray puffs).
        PointEffectKind::WaterColumn => water_column(
            e,
            45.0,
            [
                scaled(80, density * e.strength.max(1.0).powf(0.66)),
                scaled(24, density),
                scaled(24, density),
            ],
            wind,
            &state.splash,
            group,
        ),
        PointEffectKind::ShellSplash => water_column(
            e,
            18.0,
            [scaled(32, density), scaled(8, density), scaled(10, density)],
            wind,
            &state.splash,
            group,
        ),
        PointEffectKind::Explosion => explosion(e, density, wind, group),
        PointEffectKind::UnderwaterBlast => {
            underwater_blast(e, density, sea_level, group);
        }
        PointEffectKind::Dome => dome(e, density, wind, group),
        PointEffectKind::ShockRing => crate::combat::shock_ring(
            e.position,
            (e.age, e.strength.cbrt()),
            e.seed,
            density,
            group,
        ),
        // No particles: it whites out the view (`flash_veil`).
        PointEffectKind::Flash => {}
        PointEffectKind::Data(id) | PointEffectKind::DataChosen(id) => {
            if let Some(fx) = state.data.get(id) {
                super::super::data_effect::emit(
                    &state.data,
                    fx,
                    super::super::data_effect::DataEmit {
                        origin: e.position,
                        age: e.age,
                        scale: e.strength,
                        rotation: glam::Quat::IDENTITY,
                        seed: e.seed,
                        density,
                        wind,
                        ceiling: sea_level,
                        sea: sea_level.unwrap_or(0.0),
                        root_chosen: matches!(e.kind, PointEffectKind::DataChosen(_)),
                    },
                    group,
                );
            }
        }
    }
}
