//! The CPU preparation of a frame, one step each: draw order and instancing, sea effects,
//! particles, the frame's uniform blocks and the instance upload. The steps fill the
//! lists of [`FrameScratch`], kept between frames (cleared, not reallocated).

use super::*;
use crate::batch::Batches;
use crate::effects::EffectsState;
use crate::effects::particles::{ParticleBuffers, ParticleGroups, ParticleRaw, ParticleSources};
use crate::effects::spray;
use crate::effects::wake::WashScratch;
use crate::hullwater::HullField;
use crate::pass::ocean::OceanPass;
use crate::reflection::ReflectionView;
use crate::shadow::Cascade;

/// Per-frame working lists, kept between frames so a steady scene allocates nothing.
#[derive(Debug, Default)]
pub(super) struct FrameScratch {
    /// The instances with resolved pipelines.
    items: Vec<DrawItem>,
    /// Draw order and instanced draws.
    pub(super) batches: Batches,
    /// Particle building.
    pub(super) particles: ParticleBuffers,
    /// The frame's ready-made particle groups (gunfire, screws, launches, draining decks,
    /// bow wash) and the bow wash's lists.
    groups: ParticleGroups,
    wash: WashScratch,
    /// The hulls whose spray generators draw ([`crate::effects::hull_spray::sprays`]).
    sprays: Vec<(usize, f32)>,
    /// Interior lamps as point lights.
    lamps: Vec<sinking::FireLight>,
    /// The instance buffer's contents.
    instances: Vec<InstanceRaw>,
    /// The hull map's layout and the CPU's queries of it.
    hull_field: HullField,
    /// The wake curves' working buffers.
    wakes: wake::TrailScratch,
}

/// What the preparation steps of one frame share.
#[derive(Debug, Clone, Copy)]
pub(super) struct FrameView<'a> {
    pub camera: &'a Camera,
    pub width: u32,
    pub height: u32,
    /// Interior mode (main view only): no sky, sea, weather or effects.
    pub indoor: bool,
    /// The sea is drawn.
    pub ocean: bool,
    /// The light under the weather and by the moon.
    pub lighting: &'a Lighting,
    /// The effects settings, with everything off indoors.
    pub fx: EffectsSettings,
}

/// The spray off the crests round `eye` ([`spray::crest_spray`]) from the sea set on
/// `ocean`, the effects' wind and clock.
fn crest_spray(
    ocean: &OceanPass,
    effects: &EffectsState,
    density: f32,
    eye: glam::Vec3,
    groups: &mut ParticleGroups,
) {
    let u = glam::Vec2::new(effects.wind.x, effects.wind.z).length();
    let (Some(origin), Some(level), Some(height_std)) =
        (ocean.origin(), ocean.sea_level(), ocean.height_std())
    else {
        return;
    };
    if spray::spray_strength(u) <= 0.0 {
        return;
    }
    let displacement = |w: glam::DVec2| ocean.displacement_at(w).unwrap_or([0.0; 3]);
    // The waves' peak phase speed `√(g λ / 2π)`, the peak wavelength about 19 H_s = 76 σ
    // (the observed sea at 10 and 15 m/s: 65 m at 3.0 m, 95 m at 5.0 m;
    // `documentation/ocean.md`, "Spectrum").
    let wavelength = 76.0 * height_std;
    let sea = spray::CrestSea {
        displacement: &displacement,
        origin,
        level,
        height_std,
        crest_speed: (particles::G * wavelength / std::f32::consts::TAU).sqrt(),
    };
    spray::crest_spray(&sea, effects.wind, effects.time, density, eye, groups);
}

/// What the sea effects step hands on: the damaged ships' and screws' derived effects
/// and whether there is a hull map (`FrameScratch::hull_field`), which the particles step
/// reads.
#[derive(Debug, Default)]
pub(super) struct SeaEffects {
    /// Wakes packed into the ocean's uniforms.
    pub wakes: u32,
    pub ships: sinking::Derived,
    pub screws: screws::Derived,
    pub hull_map: bool,
}

impl Renderer {
    /// Resolves the instances' handles, culls them for the view (`cull`; frame.md,
    /// "Culling"), orders the draws in view into instanced batches (`scratch.batches`) and
    /// returns the shadow casters' extent (all opaque and masked instances, culled or not,
    /// so the cascades fit as without culling).
    pub(super) fn prepare_draws(
        &self,
        frame: &FrameDesc<'_>,
        cull: &crate::cull::ViewCull,
        scratch: &mut FrameScratch,
    ) -> Result<Aabb, RenderError> {
        scratch.items.clear();
        let mut casters = Aabb::EMPTY;
        for inst in frame.instances {
            let mat = self
                .materials
                .get(inst.material)
                .ok_or_else(|| RenderError::StaleHandle(format!("{:?}", inst.material)))?;
            let mesh = self
                .meshes
                .get(inst.mesh)
                .ok_or_else(|| RenderError::StaleHandle(format!("{:?}", inst.mesh)))?;
            let bounds = mesh.bounds.transformed(inst.transform);
            if mat.pass != PassKind::Blend {
                casters = casters.union(bounds);
            }
            let small = cull.too_small(&bounds);
            let in_view = !small && cull.in_view(&bounds);
            let casts = !small && mat.pass != PassKind::Blend;
            if !in_view && !casts {
                continue;
            }
            scratch.items.push(DrawItem {
                key: PipelineKey {
                    pass: mat.pass,
                    double_sided: mat.double_sided,
                },
                material: inst.material,
                mesh: inst.mesh,
                transform: inst.transform,
                bounds,
                in_view,
                casts,
            });
        }
        scratch.batches.build(&scratch.items, frame.camera.position);
        Ok(casters)
    }

    /// Groups each cascade's casters after the view's batches: those whose bounds meet the
    /// cascade's volume (which reaches up to the highest caster towards the sun, so
    /// casters out of the camera's view that shade it are kept). Returns the instances
    /// drawn into all cascades.
    pub(super) fn prepare_shadow_draws(
        &self,
        cascades: &[Cascade],
        scratch: &mut FrameScratch,
    ) -> u32 {
        use crate::cull::Frustum;
        let frustum = self.cull.frustum;
        let volumes: Vec<Frustum> = cascades
            .iter()
            .map(|c| Frustum::from_matrix(c.view_proj))
            .collect();
        scratch
            .batches
            .build_shadows(&scratch.items, cascades.len(), |c, it| {
                !frustum || volumes[c].intersects(&it.bounds)
            })
    }

    /// Wakes, damaged ships' and screws' sea patches into the ocean's uniforms, and the
    /// height and foam map round the nearest hull in the water (laid out here, built by a
    /// compute pass recorded into `encoder`).
    pub(super) fn prepare_sea_effects(
        &mut self,
        v: &FrameView<'_>,
        scratch: &mut FrameScratch,
        encoder: &mut wgpu::CommandEncoder,
    ) -> SeaEffects {
        let camera = v.camera;
        let fx = v.fx;
        let queue = &self.ctx.queue;
        let (mut wake_uniforms, wakes) = if v.ocean && fx.wakes && !self.effects.wakes.is_empty() {
            wake::pack(
                &self.effects.wakes,
                camera.position,
                self.ocean.origin().unwrap_or_default(),
                self.effects.time,
                fx.kelvin_waves,
                &mut scratch.wakes,
            )
        } else {
            (WakeUniforms::default(), 0)
        };
        // Damaged ships: their fires, bubbles, sea patches, lights and wet hulls.
        let mut ships = if v.indoor || self.ships.is_empty() {
            sinking::Derived::default()
        } else {
            let level = if v.ocean {
                self.ocean.sea_level().unwrap_or(0.0)
            } else {
                0.0
            };
            sinking::derive(&self.ships, level, camera.position)
        };
        // Fires on the sea (burning oil among the effects' smoke sources) light it too, while
        // their flames are drawn (particles on: effects off leave the frame unchanged).
        if !v.indoor && fx.particles && !self.effects.smoke.is_empty() {
            sinking::smoke_lights(
                &self.effects.smoke,
                self.effects.time,
                camera.position,
                &mut ships.lights,
            );
        }
        // Propeller wash: bubbles and spray as particle groups, foam boils as sea patches.
        let screws = if v.indoor || self.screws.is_empty() {
            screws::Derived::default()
        } else {
            let sea = &self.ocean;
            let level = sea.sea_level().unwrap_or(0.0);
            let surface = |x: f32, z: f32| sea.surface_height(x, z).unwrap_or(level);
            screws::derive(&self.screws, fx.particle_density, camera.position, &surface)
        };
        if fx.wakes {
            ships.patches.extend(screws.patches.iter().copied());
        }
        let mut patches = 0;
        if v.ocean && fx.wakes && !ships.patches.is_empty() {
            wake::pack_patches(&mut wake_uniforms, &ships.patches, camera.position);
            patches = ships.patches.len().min(sinking::MAX_PATCHES) as u32;
        }
        self.ocean
            .write_wakes(queue, &wake_uniforms, wakes + patches);
        // Hulls in the water: the height and foam map round the nearest hull.
        let field = &mut scratch.hull_field;
        let hull_map = if v.ocean && fx.wakes && !self.hull_water.is_empty() {
            field.update(&self.hull_water, camera.position)
        } else {
            field.clear();
            false
        };
        self.ocean
            .write_hull_map(queue, hull_map.then_some(&field.layout), camera.position);
        self.ocean.record_hull_map(encoder);
        SeaEffects {
            wakes,
            ships,
            screws,
            hull_map,
        }
    }

    /// Gunfire and air combat, screws, launches, draining decks and bow wash as particle
    /// groups; the flashes join the ships' lights; all particles into the effects pass.
    pub(super) fn prepare_particles(
        &mut self,
        v: &FrameView<'_>,
        sea: &mut SeaEffects,
        scratch: &mut FrameScratch,
    ) {
        let camera = v.camera;
        let fx = v.fx;
        let combat = if fx.particles && !self.combat.is_empty() {
            let view = combat::View {
                camera: camera.position,
                per_px: 2.0 * (0.5 * camera.fov_y).tan() / v.height as f32,
                splash: self.effects.splash,
                data: self.effects.data.clone(),
            };
            combat::derive(&self.combat, fx.particle_density, &view)
        } else {
            combat::Derived::default()
        };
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
        // Water pouring off the decks of hulls that have just surfaced.
        if v.ocean && fx.wakes && fx.particles && !self.hull_water.is_empty() {
            hullwater::drain(
                &self.hull_water,
                fx.particle_density,
                camera.position,
                &sea_surface,
                groups,
            );
        }
        // White water heaped along surface hulls and spray at their stems ("Wakes").
        if v.ocean && fx.wakes && fx.particles && !v.indoor && !self.effects.wakes.is_empty() {
            // The spray takes the wake's colour (`UseShipWakeColor`), never brighter.
            let hue = self.ocean.look().wake_chroma();
            let frame = wake::WashFrame {
                time: self.effects.time,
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
                surface: &sea_surface,
            };
            let count = crate::effects::hull_spray::sprays(
                &self.effects.wakes,
                &self.effects.hull,
                frame,
                groups,
                &mut scratch.sprays,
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
                surface: &sea_surface,
            };
            let count = crate::effects::hull_streams::streams(
                &self.hull_water.streams,
                &self.effects.hull,
                frame,
                groups,
                &mut scratch.sprays,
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
                surface: &sea_surface,
            };
            let count = crate::effects::hull_bubbles::bubbles(
                &self.hull_water.bubbles,
                &self.effects.hull,
                frame,
                groups,
                &mut scratch.sprays,
            );
            tracing::trace!(
                "hull bubbles: {} nodes, {} particles",
                count.nodes,
                count.particles
            );
        }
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
        let lights = &mut sea.ships.lights;
        if !combat.lights.is_empty() {
            lights.extend(combat.lights.iter().copied());
            lights.sort_by(|a, b| {
                a.position
                    .distance(camera.position)
                    .total_cmp(&b.position.distance(camera.position))
            });
            lights.truncate(sinking::MAX_SHIP_LIGHTS);
        }
        let particles: &[ParticleRaw] = if fx.particles {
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
                    state: &self.effects,
                    time,
                    ship_smoke: &sea.ships.smoke,
                    ships: &sea.ships.particles,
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
            &EffectsUniforms::new(camera, v.width, v.height),
        );
    }

    /// The mirrored view of the reflection pass for a view of `camera` drawing a
    /// `width`×`height` 3D image over the sea (`documentation/rendering/reflections.md`),
    /// its draws (`scratch.batches.reflection`: opaque and masked instances above the sea
    /// in its frustum) and its picture (`slot`). `None` (and no picture work) when
    /// reflections are off, without a sea or with the camera under the waves.
    pub(super) fn prepare_reflection(
        &mut self,
        camera: &Camera,
        (width, height): (u32, u32),
        slot: crate::pass::reflection::ReflectionSlot,
        scratch: &mut FrameScratch,
    ) -> Option<ReflectionView> {
        let Some(size) = self.graphics.reflections.size(width, height) else {
            self.reflection.release(slot);
            return None;
        };
        let level = self.ocean.sea_level()?;
        let p = camera.position;
        let surface = self.ocean.surface_height(p.x, p.z).unwrap_or(level);
        if p.y <= surface {
            return None;
        }
        let view = ReflectionView::new(camera, width as f32 / height as f32, level)?;
        let frustum = self
            .cull
            .frustum
            .then(|| crate::cull::Frustum::from_matrix(view.view_proj));
        scratch.batches.build_reflection(&scratch.items, |it| {
            view.above(&it.bounds) && frustum.as_ref().is_none_or(|f| f.intersects(&it.bounds))
        });
        self.reflection.prepare(
            &self.ctx.device,
            &self.ctx.queue,
            slot,
            size,
            &view,
            (width, height),
        );
        Some(view)
    }

    /// The data's cloud layer on the cloud dome (`WeatherUniforms::layer`): drawn under the
    /// data's sky with the flat clouds (the volumetric clouds keep the deck's map) once the
    /// cloud textures are set; the weather type from the data sky's look.
    fn cloud_layer_uniform(&self, indoor: bool) -> [f32; 4] {
        let Some(means) = self.weather.layer_means else {
            return [0.0; 4];
        };
        let volumetric = self.weather.settings.clouds == crate::weather::CloudQuality::Volumetric;
        let Some(look) = self.data_sky.look.filter(|_| !indoor && !volumetric) else {
            return [0.0; 4];
        };
        if !self.data_sky.has_cloud_dome() {
            return [0.0; 4];
        }
        let x = look.weather_type.clamp(0.0, 2.0);
        let a = x.floor().min(1.0);
        let share = x - a;
        let (i, j) = (a as usize, (a as usize + 1).min(2));
        let mean = means[i] + (means[j] - means[i]) * share;
        [a, share, mean, 1.0]
    }

    /// The frame uniform block (camera, light, shadows, weather, ship or lamp lights, the
    /// water at the camera), the precipitation and the shadow cascades; with `reflection`
    /// also the reflection pass's block for the mirrored view.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn write_frame_uniforms(
        &mut self,
        v: &FrameView<'_>,
        cascades: &[Cascade],
        weather: WeatherUniforms,
        ships: &sinking::Derived,
        reflection: Option<&ReflectionView>,
        scratch: &mut FrameScratch,
    ) {
        let camera = v.camera;
        let queue = &self.ctx.queue;
        let mut frame_uniforms = FrameUniforms::new(
            camera,
            v.width as f32 / v.height as f32,
            v.lighting,
            cascades,
            self.shadow.settings().resolution,
        );
        frame_uniforms.weather = weather;
        let layer = self.cloud_layer_uniform(v.indoor);
        // The data's sky (`data_sky`): its brightness from the horizon the sky pass draws;
        // the halo dimmed by the deck, or under the data's cloud layer by the layer's own
        // opacity towards the sun (the glare pass).
        let sun_through = if layer[3] > 0.5 {
            1.0
        } else {
            weather.cloud_map2[2]
        };
        frame_uniforms.data_sky = if v.indoor {
            bytemuck::Zeroable::zeroed()
        } else {
            self.data_sky
                .uniforms(self.weather.sky_horizon, sun_through)
        };
        self.display_exposure = if v.indoor {
            None
        } else {
            self.data_sky.display_exposure(self.weather.sky_horizon)
        };
        if self.display_exposure.is_some() {
            // The data's sky is shown as stored: no overcast dimming of the sky pass
            // (`weather::OVERCAST_SKY_SEEN` is the model sky's), and the fog is the tables'
            // colour without the sun's forward glow (the original's heavy fog and storm
            // haze are its `FogColor` as stored: notes/observed/presentation/clouds.md).
            frame_uniforms.weather.stars_y[3] = 0.0;
            frame_uniforms.weather.fog_light[3] = 0.0;
        }
        frame_uniforms.weather.layer = layer;
        // The fog patches (`fog_patch_grid`): outdoors, under a weather with patches.
        if let Some(w) = self.weather.weather.filter(|_| !v.indoor) {
            let camera_world = w.origin
                + glam::DVec2::new(f64::from(camera.position.x), f64::from(camera.position.z));
            let on = self.weather.settings.fog_patches;
            frame_uniforms.fog_patches = self.weather.fog_patch_grid.uniforms(
                &w.fog_patches,
                w.fog_reference,
                w.origin,
                camera_world,
                on,
            );
        }
        self.glare.prepare(
            queue,
            frame_uniforms.data_sky.tiles[3] > 0.5 && frame_uniforms.data_sky.sun[1] > 0.0,
            (v.width, v.height),
        );
        frame_uniforms.shadow_params[3] = self.graphics.surface_detail;
        // Temporal anti-aliasing: the 3D passes draw through the jittered projection.
        if let Some(vp) = self.jittered.take() {
            frame_uniforms.view_proj = vp.to_cols_array_2d();
        }
        frame_uniforms.camera_forward[3] = std::mem::take(&mut self.lod_bias);
        if let Some(room) = self.interior.as_ref().filter(|_| v.indoor) {
            scratch.lamps.clear();
            scratch
                .lamps
                .extend(
                    room.nearest_lamps(camera.position)
                        .iter()
                        .map(|l| sinking::FireLight {
                            position: l.position,
                            color: l.intensity,
                            soot_radius: 0.0,
                        }),
                );
            frame_uniforms.set_ships(&scratch.lamps, &[]);
            frame_uniforms.set_interior(room.glow, room.fog.as_ref(), room.fill);
        } else {
            frame_uniforms.set_ships(&ships.lights, &ships.wet);
            frame_uniforms.marks = self.hull_marks.uniforms(camera.position);
        }
        let mut precip_uniforms = EffectsUniforms::new(camera, v.width, v.height);
        precip_uniforms.viewport[3] = 0.5 * v.height as f32 / (0.5 * camera.fov_y).tan();
        let precip = if v.indoor {
            0
        } else {
            self.weather.particle_count()
        };
        let (splashes, splash_strength) = if v.indoor {
            (0, 0.0)
        } else {
            self.weather.splashes()
        };
        let flash: &[crate::storm::FlashSprite] = if v.indoor { &[] } else { &self.storm.sprites };
        let storm = crate::storm::StormUniforms::new(flash, splashes, splash_strength);
        self.precip.prepare(queue, precip, &precip_uniforms, &storm);
        // The sea covers the ground: the sky shows the horizon at the sea's edge samples.
        frame_uniforms.sun_disc[2] = if v.ocean { 1.0 } else { 0.0 };
        // The water volume under the sea, and where its surface is at the camera.
        if v.ocean
            && let (Some(surface), Some(level)) = (
                self.ocean
                    .surface_height(camera.position.x, camera.position.z),
                self.ocean.sea_level(),
            )
        {
            frame_uniforms.water[0] = surface;
            frame_uniforms.water[1] = 1.0;
            frame_uniforms.water[2] = level;
        }
        frame_uniforms.set_water_optics(&self.ocean.look().underwater);
        if let Some(origin) = self.ocean.origin() {
            frame_uniforms.anchor = crate::gpu::pattern_anchor(origin);
        }
        self.camera_under_water =
            frame_uniforms.water[1] > 0.5 && camera.position.y < frame_uniforms.water[0];
        queue.write_uniform(&self.frame_buffer, 0, bytemuck::bytes_of(&frame_uniforms));
        if let Some(r) = reflection {
            // The mirrored view (`documentation/rendering/reflections.md`): its eye below the
            // sea, no sun shadows (the cascades are fitted to the camera's view), the water
            // volume's surface far below the eye (it is never "under water") with the mean
            // sea level kept for the cut and the wet hulls.
            let mut u = frame_uniforms;
            u.view_proj = r.view_proj.to_cols_array_2d();
            u.camera_pos = r.eye.extend(1.0).to_array();
            u.camera_forward = r.forward.extend(0.0).to_array();
            u.shadow_params[0] = 0.0;
            u.water = [-1.0e30, 1.0, r.level, u.water[3]];
            queue.write_uniform(self.reflection.frame_buffer(), 0, bytemuck::bytes_of(&u));
        }
        self.shadow.write_cascades(queue, cascades);
    }

    /// The exposure and tonemap uniforms; returns whether auto-exposure runs.
    pub(super) fn write_post_uniforms(
        &mut self,
        frame: &FrameDesc<'_>,
        view: Option<ViewTargets<'_>>,
        bloom_levels: u32,
        exposure: f32,
        (horizon, glitter): (f32, f32),
    ) -> bool {
        let main = view.is_none();
        let queue = &self.ctx.queue;
        // A room shows its baked light as stored (no eye adaptation): a fixed exposure.
        let fixed = self
            .interior
            .as_ref()
            .and_then(|i| i.exposure)
            .filter(|_| main);
        // Under the data's sky the metered fits on top (`Lighting::exposure`) give way to the
        // exposure that shows the data's colours as stored.
        let exposure = if self.display_exposure.is_some() && !self.camera_under_water {
            1.0
        } else {
            exposure
        };
        let mut exposure = exposure * fixed.unwrap_or(1.0);
        // A secondary view under water (the event camera after a torpedo) has no metering
        // of its own and borrows the main view's, usually above water: lift it so the water
        // shows about its fog colour as in the original's inset instead of near black.
        if !main && self.camera_under_water {
            exposure *= crate::ocean::SECONDARY_UNDERWATER_EV.exp2();
        }
        let auto_exposure =
            fixed.is_none() && self.exposure.is_auto() && view.is_none_or(|v| v.metered);
        if auto_exposure && main {
            // Under water the water shows its fog colour whatever the daylight (the
            // original's look; documentation/rendering/under-water.md, "Exposure").
            let mut settings = self.exposure;
            if let Some(display) = self.display_exposure.filter(|_| !self.camera_under_water) {
                // Above water under the data's sky: the exposure that shows its colours as
                // stored, whatever the view (documentation/rendering/lighting.md,
                // "Exposure"), approached at the adaptation speeds.
                settings.adaptation_strength = 0.0;
                settings.compensation_ev = display.log2();
                settings.horizon_ceiling_ev = None;
            }
            if self.camera_under_water {
                settings.adaptation_strength = 1.0;
                settings.compensation_ev = crate::ocean::UNDERWATER_EXPOSURE_EV;
                settings.max_ev += crate::ocean::UNDERWATER_MAX_EV_RAISE;
                settings.horizon_ceiling_ev = None;
            }
            let uniforms = ExposureUniforms::new(&settings, frame.delta_time, horizon, glitter);
            self.exposure_pass.write_uniforms(queue, &uniforms);
        }
        // The compose pass, when it runs, lays the interface and overlay at full size.
        let layers = main && !self.graphics.needs_compose();
        let mut tonemap_uniforms = TonemapUniforms::new(
            exposure,
            if layers { self.overlay_size } else { (0, 0) },
            (self.bloom.strength, bloom_levels),
            auto_exposure,
        );
        let ui_size = if layers { self.ui.layer_size() } else { (0, 0) };
        tonemap_uniforms.bloom[2] = ui_size.0 as f32;
        tonemap_uniforms.bloom[3] = ui_size.1 as f32;
        tonemap_uniforms.post[0] = if main {
            self.scene_blur
        } else {
            self.secondary
                .as_ref()
                .map_or(0.0, |s| s.view.blur.max(0.0))
        };
        tonemap_uniforms.hdr = if main {
            self.hdr_frame
        } else {
            [0.0, 1.0, 1.0, 0.0]
        };
        // Interiors keep the textures' own colours: the filmic toe would crush the dim
        // rooms and double their saturation (`documentation/rendering/interiors.md`).
        tonemap_uniforms.post[1] = if main && self.interior.is_some() {
            1.0
        } else {
            0.0
        };
        // A flash filling the view overexposes it (`effects/particles.md`, "White-out").
        tonemap_uniforms.post[2] =
            if self.effects_settings.particles && !(main && self.interior.is_some()) {
                particles::flash_overexposure(&self.effects.points, &frame.camera)
            } else {
                0.0
            };
        // Drops on the lens: the main view only, not in a room; the rain's or the sea's
        // water and the spray's that came near the eye this frame.
        if main {
            let lens = self.storm.lens.filter(|_| self.interior.is_none());
            let spray = lens.map(|_| self.storm.frame_spray);
            let clock = lens.map_or(self.storm.spray.clock(), |l| l.time_s);
            let wet = self
                .storm
                .spray
                .wetness(spray, clock, self.storm.lens_reach.dry_s);
            let lens = lens.map(|mut l| {
                l.wetness = l.wetness.max(wet);
                l
            });
            (tonemap_uniforms.lens, tonemap_uniforms.lens2) =
                crate::storm::lens_params(lens.as_ref(), self.storm.lens_reach.drop_scale);
        } else {
            (tonemap_uniforms.lens, tonemap_uniforms.lens2) = crate::storm::lens_params(None, 1.0);
        }
        self.tonemap.write_uniforms(queue, &tonemap_uniforms);
        auto_exposure
    }

    /// Writes the batches' instance transforms into the instance buffer (grown to the next
    /// power of two when too small).
    pub(super) fn upload_instances(&mut self, scratch: &mut FrameScratch) {
        let raw = &mut scratch.instances;
        raw.clear();
        raw.extend(
            scratch
                .batches
                .transforms
                .iter()
                .map(|&t| InstanceRaw::new(t)),
        );
        let needed = (raw.len() * std::mem::size_of::<InstanceRaw>()) as u64;
        if needed > self.instance_buffer.size() {
            let capacity = (raw.len() as u64).next_power_of_two();
            self.instance_buffer = Self::create_instance_buffer(&self.ctx.device, capacity);
        }
        if !raw.is_empty() {
            self.ctx
                .queue
                .write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(raw));
        }
    }
}
