use super::*;

impl Renderer {
    /// The classes' spray generators (stem spray, stern churn, diesel exhaust), the water the
    /// stream sets pour out of the hulls and the bubbles rising off the boats' hulls, as
    /// particle groups; `surface` is the sea with the hull map's heave and `sprays` the
    /// working list of hulls that draw.
    fn hull_groups(
        &self,
        v: &FrameView<'_>,
        surface: &dyn Fn(f32, f32) -> f32,
        groups: &mut ParticleGroups,
        sprays: &mut Vec<(usize, f32)>,
    ) {
        let camera = v.camera;
        let fx = v.fx;
        // The classes' spray generators: the stem's spray, the stern's churn, the diesels'
        // exhaust (`effects/particles.md`, "Hull spray").
        if fx.particles
            && !v.indoor
            && !self.effects.wakes.is_empty()
            && !self.effects.hull.sprays.is_empty()
        {
            let hue = self.ocean.look().wake_chroma();
            let frame = crate::effects::hull_spray::SprayFrame {
                time: self.effects.time,
                density: fx.particle_density,
                tint: hue / hue.max_element().max(1.0),
                wind: self.effects.wind,
                camera: camera.position,
                per_px: 2.0 * (0.5 * camera.fov_y).tan() / v.height.max(1) as f32,
                sea: v.ocean && fx.wakes,
                surface,
            };
            let count = crate::effects::hull_spray::sprays(
                &self.effects.wakes,
                &self.effects.hull,
                frame,
                groups,
                sprays,
            );
            tracing::trace!(
                "hull spray: {} hulls, {} particles",
                count.hulls,
                count.particles
            );
        }
        // The water the data's stream sets pour out of the hulls after their nodes crossed
        // the sea surface (`hulls-in-water.md`, "Streams from the hull").
        if fx.particles && !v.indoor && v.ocean && !self.hull_water.streams.is_empty() {
            let hue = self.ocean.look().wake_chroma();
            let frame = crate::effects::hull_spray::SprayFrame {
                time: self.effects.time,
                density: fx.particle_density,
                tint: hue / hue.max_element().max(1.0),
                wind: self.effects.wind,
                camera: camera.position,
                per_px: 2.0 * (0.5 * camera.fov_y).tan() / v.height.max(1) as f32,
                sea: true,
                surface,
            };
            let count = crate::effects::hull_streams::streams(
                &self.hull_water.streams,
                &self.effects.hull,
                frame,
                groups,
                sprays,
            );
            tracing::trace!(
                "hull streams: {} running, {} particles",
                count.streams,
                count.particles
            );
        }
        // The bubbles rising off the boats' hulls under water (`propeller-wash.md`, "Hull
        // bubbles").
        if fx.particles && !v.indoor && v.ocean && !self.hull_water.bubbles.is_empty() {
            let frame = crate::effects::hull_spray::SprayFrame {
                time: self.effects.time,
                density: fx.particle_density,
                tint: glam::Vec3::ONE,
                wind: self.effects.wind,
                camera: camera.position,
                per_px: 2.0 * (0.5 * camera.fov_y).tan() / v.height.max(1) as f32,
                sea: true,
                surface,
            };
            let count = crate::effects::hull_bubbles::bubbles(
                &self.hull_water.bubbles,
                &self.effects.hull,
                frame,
                groups,
                sprays,
            );
            tracing::trace!(
                "hull bubbles: {} nodes, {} particles",
                count.nodes,
                count.particles
            );
        }
    }

    /// The gunfire and air combat of the frame as particle groups and lights (empty when
    /// particles are off or there is none).
    fn derive_combat(&self, v: &FrameView<'_>) -> combat::Derived {
        let camera = v.camera;
        let fx = v.fx;
        if fx.particles && !self.combat.is_empty() {
            let view = combat::View {
                camera: camera.position,
                per_px: 2.0 * (0.5 * camera.fov_y).tan() / v.height as f32,
                splash: self.effects.splash,
                data: self.effects.data.clone(),
                sea_level: self.ocean.sea_level().unwrap_or(0.0),
            };
            combat::derive(&self.combat, fx.particle_density, &view)
        } else {
            combat::Derived::default()
        }
    }

    /// Gunfire and air combat, screws, launches, draining decks and bow wash as particle
    /// groups; the flashes join the ships' lights; all particles into the effects pass.
    pub(in super::super) fn prepare_particles(
        &mut self,
        v: &FrameView<'_>,
        sea: &mut SeaEffects,
        scratch: &mut FrameScratch,
    ) {
        let camera = v.camera;
        let fx = v.fx;
        let combat = self.derive_combat(v);
        let groups = &mut scratch.groups;
        groups.clear();
        if fx.particles {
            groups.extend_from(&combat.groups);
            groups.extend_from(&sea.screws.groups);
            if !v.indoor && !self.launches.is_empty() {
                let density = fx.particle_density;
                groups.extend_from(&launch::particles(
                    &self.launches,
                    &self.effects.data,
                    density,
                ));
            }
        }
        // The sea surface with the hull map's heave, for water pouring and heaping.
        let ocean = &self.ocean;
        let level = ocean.sea_level().unwrap_or(0.0);
        let map = sea.hull_map.then_some(&scratch.hull_field);
        let sea_surface = move |x: f32, z: f32| {
            ocean.surface_height(x, z).unwrap_or(level) + map.map_or(0.0, |m| m.height(x, z))
        };
        // Water pouring off the decks of hulls that have just surfaced, and the spray
        // thrown where decks break the surface or the sea closes over them at speed.
        if v.ocean && fx.wakes && fx.particles && !self.hull_water.is_empty() {
            hullwater::drain(
                &self.hull_water,
                self.effects.time,
                fx.particle_density,
                camera.position,
                &sea_surface,
                groups,
            );
            hullwater::crossing_spray(
                &self.hull_water,
                fx.particle_density,
                camera.position,
                &sea_surface,
                &mut scratch.throws,
                groups,
            );
        }
        // White water heaped along surface hulls and spray at their stems ("Wakes").
        if v.ocean && fx.wakes && fx.particles && !v.indoor && !self.effects.wakes.is_empty() {
            // The spray takes the wake's colour (`UseShipWakeColor`), never brighter.
            let hue = self.ocean.look().wake_chroma();
            let frame = wake::WashFrame {
                time: self.effects.time,
                wind: self.effects.wind,
                density: fx.particle_density,
                tint: hue / hue.max_element().max(1.0),
                surface: &sea_surface,
            };
            wake::wash(
                &self.effects.wakes,
                frame,
                camera.position,
                groups,
                &mut scratch.wash,
            );
        }
        self.hull_groups(v, &sea_surface, groups, &mut scratch.sprays);
        // Spray blown off the crests in a storm (`effects/particles.md`, "Storm spray").
        if v.ocean && fx.particles && !v.indoor {
            crest_spray(
                ocean,
                &self.effects,
                fx.particle_density,
                camera.position,
                groups,
            );
        }
        // The marks over dived boats: an aid, so drawn with the particles switched off too.
        let marks = if v.ocean && !v.indoor && self.hull_water.mark_picture {
            crate::effects::surface_mark::marks(
                &self.hull_water.marks,
                camera.position,
                &sea_surface,
                groups,
            )
        } else {
            0
        };
        let lights = &mut sea.ships.lights;
        add_combat_lights(lights, &combat.lights, camera.position);
        // With the particles off only the marks are in the groups; nothing else is drawn.
        let none = (!fx.particles && marks > 0).then(crate::effects::EffectsState::default);
        let particles: &[ParticleRaw] = if fx.particles || marks > 0 {
            // One clock: the ships' when set (the game passes the same time to both).
            let time = if self.ships.is_empty() {
                self.effects.time
            } else {
                self.ships.time
            };
            // Groups out of this view are left out (presentation only).
            let frustum = self.cull.frustum.then(|| {
                let aspect = v.width as f32 / v.height.max(1) as f32;
                crate::cull::Frustum::from_matrix(camera.view_projection(aspect))
            });
            particles::build_into(
                &mut scratch.particles,
                &ParticleSources {
                    state: none.as_ref().unwrap_or(&self.effects),
                    time,
                    ship_smoke: if fx.particles { &sea.ships.smoke } else { &[] },
                    ships: if fx.particles {
                        &sea.ships.particles
                    } else {
                        &[]
                    },
                    extra: scratch.groups.as_slice(),
                    density: fx.particle_density,
                    camera: camera.position,
                    lighting: v.lighting,
                    sea_level: v.ocean.then(|| self.ocean.sea_level()).flatten(),
                    view: frustum.as_ref(),
                    lens_reach: self.storm.lens_reach,
                },
            )
        } else {
            &[]
        };
        self.effects_pass.prepare(
            &self.ctx.device,
            &self.ctx.queue,
            particles,
            &EffectsUniforms::new(camera, v.width, v.height).with_exposure(
                // As `write_post_uniforms` (the data's sky shows at its own exposure).
                self.display_exposure.map_or(v.lighting.exposure, |_| 1.0),
                self.exposure.is_auto(),
            ),
        );
    }
}

/// Joins the combat flashes to the ships' lights: the nearest to `eye` of the
/// [`sinking::MAX_SHIP_LIGHTS`] are kept.
fn add_combat_lights(
    lights: &mut Vec<crate::sinking::FireLight>,
    flashes: &[crate::sinking::FireLight],
    eye: glam::Vec3,
) {
    if !flashes.is_empty() {
        lights.extend(flashes.iter().copied());
        lights.sort_by(|a, b| {
            a.position
                .distance(eye)
                .total_cmp(&b.position.distance(eye))
        });
        lights.truncate(sinking::MAX_SHIP_LIGHTS);
    }
}
