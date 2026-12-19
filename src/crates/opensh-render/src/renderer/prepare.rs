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

mod groups;
mod uniforms;

/// Per-frame working lists, kept between frames so a steady scene allocates nothing.
#[derive(Debug, Default)]
pub(super) struct FrameScratch {
    /// The instances with resolved pipelines.
    pub(super) items: Vec<DrawItem>,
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
    /// The stations throwing spray as they cross the surface ([`crate::hullwater::throws`]).
    throws: Vec<crate::hullwater::Throw>,
    /// The wake curves' working buffers.
    wakes: wake::TrailScratch,
}

/// What the preparation steps of one frame share.
#[derive(Debug, Clone, Copy)]
pub(super) struct FrameView<'a> {
    /// The main view (else the secondary view).
    pub main: bool,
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
            // The calm band behind the hulls goes with the lingering foam (both what a wake
            // leaves on the water beyond the original's; `ocean/lingering-foam.md`).
            let wind = glam::Vec2::new(self.effects.wind.x, self.effects.wind.z).length();
            let look = wake::WakeLook {
                kelvin: fx.kelvin_waves,
                calm_wind: self.graphics.lingering_foam.then_some(wind),
            };
            wake::pack(
                &self.effects.wakes,
                camera.position,
                self.effects.time,
                look,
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
        // Hulls in the water: the height and foam maps round the nearest hulls.
        let field = &mut scratch.hull_field;
        let hull_map = if v.ocean && fx.wakes && !self.hull_water.is_empty() {
            let maps = self.graphics.hull_maps as usize;
            field.update(&self.hull_water, camera.position, maps)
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
    /// data's sky once the cloud textures are set (flat, or as the volumetric clouds'
    /// coverage and hue, `clouds.wgsl` `cl_layer_cover`); the weather type from the data
    /// sky's look. None with the clouds off (`CloudQuality::Off`: no clouds in the sky, its
    /// reflection or the shadows).
    pub(super) fn cloud_layer_uniform(&self, indoor: bool) -> [f32; 4] {
        if !self.weather.settings.clouds.on() {
            return [0.0; 4];
        }
        let Some(means) = self.weather.layer_means else {
            return [0.0; 4];
        };
        let Some(look) = self.data_sky.look.filter(|_| !indoor) else {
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
}
