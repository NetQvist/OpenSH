use super::*;

/// Optional dark-water aid. Ramp in over the first metre after the entire
/// near plane is under water. Work on this view's display copy so switching
/// cameras never carries the lift into the exposure meter or the inset.
fn lift_dark_water(post: &mut TonemapUniforms, near: f32, luminance: f32) {
    const MAX_LIFT_EV: f32 = 1.5;
    const MAX_TINT: f32 = 0.55;
    const FADE_DEPTH_M: f32 = 1.0;
    const DARK_RANGE: (f32, f32) = (0.01, 0.06);
    use opensh_core::color::{luminance_rgb, srgb_to_linear};
    use opensh_core::math::smoothstep;
    let [a, b, c, _] = post.water_cut;
    let depth = (c - a.abs() - b.abs()) * near;
    let submerged = smoothstep(0.0, FADE_DEPTH_M, depth);
    let dark = 1.0 - smoothstep(DARK_RANGE.0, DARK_RANGE.1, luminance);
    post.post[2] += submerged * dark * MAX_LIFT_EV;
    for tint in &mut post.water_tint {
        // Even a moderately lit scene can have an opaque black down-tint.
        let [r, g, b, _] = *tint;
        let light = luminance_rgb([r, g, b].map(srgb_to_linear));
        let shade = 1.0 - smoothstep(DARK_RANGE.0, DARK_RANGE.1, light);
        tint[3] -= submerged * shade * (tint[3] - MAX_TINT).max(0.0);
    }
}

impl Renderer {
    /// The frame uniform block (camera, light, shadows, weather, the point lights or lamps, the
    /// water at the camera), the precipitation and the shadow cascades; with `reflection`
    /// also the reflection pass's block for the mirrored view.
    #[allow(clippy::too_many_arguments)]
    pub(in super::super) fn write_frame_uniforms(
        &mut self,
        v: &FrameView<'_>,
        cascades: &[Cascade],
        weather: WeatherUniforms,
        ships: &sinking::Derived,
        reflection: Option<&ReflectionView>,
        scratch: &mut FrameScratch,
    ) {
        let camera = v.camera;
        let mut frame_uniforms = FrameUniforms::new(
            camera,
            v.width as f32 / v.height as f32,
            v.lighting,
            cascades,
            self.shadow.settings().resolution,
        );
        frame_uniforms.weather = weather;
        self.apply_data_sky(&mut frame_uniforms, &weather, v.indoor);
        self.glare.prepare(
            &self.ctx.queue,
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
            frame_uniforms.set_lamps(&scratch.lamps);
            frame_uniforms.set_interior(room.glow, room.fog.as_ref(), room.fill);
            self.room_water.prepare(
                &self.ctx.queue,
                room.water.as_ref(),
                glam::Mat4::from_cols_array_2d(&frame_uniforms.view_proj),
                (v.width, v.height),
            );
        } else {
            self.room_water
                .prepare(&self.ctx.queue, None, glam::Mat4::IDENTITY, (1, 1));
            frame_uniforms.set_ships(&ships.lights, &ships.wet);
            let first = frame_uniforms.wet_params[0] as usize * 5;
            frame_uniforms.wet_params[1] = scratch.hull_field.paint_films(
                camera.position,
                |x, z| self.ocean.surface_height(x, z),
                &mut frame_uniforms.wet[first..],
                &mut frame_uniforms.waterlines,
            ) as f32;
            frame_uniforms.marks = self.hull_marks.uniforms(camera.position);
        }
        self.prepare_precipitation(v);
        // The sea covers the ground: the sky shows the horizon at the sea's edge samples.
        frame_uniforms.sun_disc[2] = if v.ocean { 1.0 } else { 0.0 };
        // The water volume under the sea, and where its surface is at the camera.
        let aspect = v.width as f32 / v.height.max(1) as f32;
        if v.ocean
            && let (Some(surface), Some(level)) = (
                self.ocean
                    .surface_height(camera.position.x, camera.position.z),
                self.ocean.sea_level(),
            )
        {
            let field = &scratch.hull_field;
            let eye = camera.position;
            let height = surface + field.height(eye.x, eye.z);
            frame_uniforms.water[0] = height;
            frame_uniforms.water_lens = water_lens(camera, aspect, height, |x, z| {
                self.ocean.surface_height(x, z).unwrap_or(level) + field.height(x, z)
            });
            frame_uniforms.water[1] = 1.0;
            frame_uniforms.water[2] = level;
        }
        if let Some(origin) = self.ocean.origin() {
            frame_uniforms.anchor = crate::gpu::pattern_anchor(origin);
        }
        // Heights over the sea (fog, cloud deck, air): the render origin's own height moves
        // with the view.
        let origin_height = match self.ocean.sea_level() {
            Some(level) => -level,
            None => self.render_origin.y as f32,
        };
        frame_uniforms.anchor[1] = origin_height;
        frame_uniforms.ground_albedo[3] = camera.position.y + origin_height;
        self.camera_under_water =
            frame_uniforms.water[1] > 0.5 && camera.position.y < frame_uniforms.water[0];
        self.eye_depth = if self.camera_under_water {
            frame_uniforms.water[0] - camera.position.y
        } else {
            0.0
        };
        frame_uniforms.cloud_volume = self.prepare_clouds(v, &frame_uniforms);
        // What an eye under water sees is stored pre-exposed by the daylight's fade to its
        // depth (`UnderwaterLook::eye_gain`): the 16-bit float targets hold the glow of
        // any depth, and the meter sees it in its range.
        let underwater = self.ocean.look().underwater;
        (self.water_eye_gain, self.water_store_gain) = if self.camera_under_water {
            // (And a dim water's glow, a night's or a dark pack's, lifted to a fixed level.)
            let store = underwater.store_gain(frame_uniforms.water_downwelling());
            (underwater.eye_gain(self.eye_depth) * store, store)
        } else {
            (1.0, 1.0)
        };
        frame_uniforms.set_water_optics(&underwater, self.water_eye_gain);
        // The tint over the under-water picture, by the depth of a point out along the
        // lines of sight of its top and bottom edges (`UnderwaterLook::tint_along`), laid only
        // on the part of the picture whose near-plane point is below the surface above the
        // camera (`waterline_cut`; `documentation/rendering/under-water/exposure-and-tint.md`).
        let cut = (frame_uniforms.water[1] > 0.5)
            .then(|| {
                waterline_cut(
                    camera,
                    aspect,
                    frame_uniforms.water[0],
                    frame_uniforms.water_lens,
                )
            })
            .flatten();
        self.water_cut = cut.unwrap_or([0.0; 4]);
        self.water_tint = if cut.is_some() {
            let depth = frame_uniforms.water[0] - camera.position.y;
            let (forward, up) = (camera.forward(), camera.rotation * glam::Vec3::Y);
            let half = 0.5 * camera.fov_y;
            let edge = |s: f32| {
                (forward * half.cos() + up * (s * half.sin()))
                    .normalize_or_zero()
                    .y
            };
            [
                underwater.tint_along(depth, edge(1.0)).to_array(),
                underwater.tint_along(depth, edge(-1.0)).to_array(),
            ]
        } else {
            [[0.0; 4]; 2]
        };
        // Sun shafts while the camera is under water in daylight (`pass::sun_shafts`).
        let shafts = self.camera_under_water && v.lighting.direction_to_sun.y > 0.0;
        self.sun_shafts.prepare(
            &self.ctx.queue,
            shafts.then(|| crate::pass::sun_shafts::ShaftInput {
                view_proj: glam::Mat4::from_cols_array_2d(&frame_uniforms.view_proj),
                size: (v.width, v.height),
                anchor: frame_uniforms.anchor,
                time: self.effects.time,
            }),
        );
        self.ctx
            .queue
            .write_uniform(&self.frame_buffer, 0, bytemuck::bytes_of(&frame_uniforms));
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
            self.ctx
                .queue
                .write_uniform(self.reflection.frame_buffer(), 0, bytemuck::bytes_of(&u));
        }
        self.shadow.write_cascades(&self.ctx.queue, cascades);
    }

    /// The data's sky (`data_sky`) and the cloud layer in the frame block: the sky's brightness
    /// from the horizon the sky pass draws; the halo dimmed by the deck, or under the data's
    /// cloud layer by the layer's own opacity towards the sun (the glare pass); undimmed with
    /// the clouds off.
    fn apply_data_sky(
        &mut self,
        frame_uniforms: &mut FrameUniforms,
        weather: &WeatherUniforms,
        indoor: bool,
    ) {
        let layer = self.cloud_layer_uniform(indoor);
        // The data's sky (`data_sky`): its brightness from the horizon the sky pass draws;
        // the halo dimmed by the deck, or under the data's cloud layer by the layer's own
        // opacity towards the sun (the glare pass); with the clouds off nothing dims it (no
        // deck and no layer is drawn).
        let sun_through = if layer[3] > 0.5 || !self.weather.settings.clouds.on() {
            1.0
        } else {
            weather.cloud_map2[2]
        };
        // The moon's picture: its phase tile and its fade with the sun's depression.
        let cycle = self.weather.night.map_or(0.5, |n| n.moon_cycle);
        let sun_elevation = frame_uniforms.sun_dir[1]
            .clamp(-1.0, 1.0)
            .asin()
            .to_degrees();
        self.data_sky.set_moon(cycle, sun_elevation);
        frame_uniforms.data_sky = if indoor {
            bytemuck::Zeroable::zeroed()
        } else {
            self.data_sky
                .uniforms(self.weather.sky_horizon, sun_through)
        };
        self.display_exposure = if indoor {
            None
        } else {
            let daylight = opensh_core::math::smoothstep(0.08, 0.45, frame_uniforms.sun_dir[1]);
            let deck = weather.clouds[0] * weather.clouds[3];
            self.data_sky
                .display_exposure(self.weather.sky_horizon, daylight * deck)
        };
        if self.display_exposure.is_some() {
            // The data's sky sets exposure: no extra dimming of the sky pass
            // (`weather::OVERCAST_SKY_SEEN` is the model sky's), and the fog is the tables'
            // colour without the sun's forward glow (the heavy fog and storm
            // haze are the `FogColor` as stored).
            frame_uniforms.weather.stars_y[3] = 0.0;
            frame_uniforms.weather.fog_light[3] = 0.0;
        }
        frame_uniforms.weather.layer = layer;
    }

    /// The precipitation and the storm's lens drops and flashes (indoors: none).
    fn prepare_precipitation(&mut self, v: &FrameView<'_>) {
        let camera = v.camera;
        let mut precip_uniforms = EffectsUniforms::new(camera, v.width, v.height);
        precip_uniforms.viewport[3] = 0.5 * v.height as f32 / (0.5 * camera.fov_y).tan();
        let (near, far) = if v.indoor {
            (0, 0)
        } else {
            (self.weather.particle_count(), self.weather.distant_drops())
        };
        let splashes = if v.indoor {
            (0, 0.0)
        } else {
            self.weather.splashes()
        };
        let flash: &[crate::storm::FlashSprite] = if v.indoor { &[] } else { &self.storm.sprites };
        let storm = crate::storm::StormUniforms::new(
            flash,
            splashes,
            near,
            self.render_origin,
            &self.weather.rain_drift,
        );
        self.precip
            .prepare(&self.ctx.queue, near + far, &precip_uniforms, &storm);
    }

    /// The exposure and tonemap uniforms; returns whether auto-exposure runs. `metering`:
    /// the luminance of the sky just above the horizon, the sun's glitter weight and the
    /// frame's aspect (`None`: no camera for the sky weighting).
    pub(in super::super) fn write_post_uniforms(
        &mut self,
        frame: &FrameDesc<'_>,
        view: Option<ViewTargets<'_>>,
        bloom_levels: u32,
        exposure: f32,
        (horizon, glitter, aspect): (f32, f32, Option<f32>),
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
        // A flash filling the view overexposes it (`effects/particles.md`, "White-out").
        let flash = if self.effects_settings.particles && !(main && self.interior.is_some()) {
            particles::flash_overexposure(&self.effects.points, &frame.camera)
        } else {
            0.0
        };
        let auto_exposure =
            fixed.is_none() && self.exposure.is_auto() && view.is_none_or(|v| v.metered);
        // An under-water frame is stored pre-exposed (`water_eye_gain`). The meter adapts
        // on the main view's frame as stored, so its exposure counts from there; every
        // other exposure (manual, a secondary view borrowing the main view's) is for the
        // scene's own radiance and takes the pre-exposure out again.
        let pre = self.water_eye_gain;
        // How much brighter this frame is stored than the last metered one by the dim
        // water's lift (EV): the meter's state is carried over, so the picture does not
        // jump when the camera passes the surface or the light changes. Not by the depth's
        // share: there the scene itself darkens as the frame is stored brighter, and the
        // state as it is keeps the picture (the exposure follows the depth at once).
        let mut rebase = 0.0;
        if auto_exposure && main {
            rebase = (self.water_store_gain / self.metered_store_gain).log2();
            self.metered_eye_gain = pre;
            self.metered_store_gain = self.water_store_gain;
        } else if auto_exposure {
            exposure *= self.metered_eye_gain / pre;
        } else {
            exposure /= pre;
        }
        if auto_exposure && main {
            // The meter's settings for where the camera is (`exposure::ExposureScene`).
            let scene = crate::exposure::ExposureScene::of(
                self.interior.is_some(),
                self.camera_under_water,
                frame.lighting.direction_to_sun.normalize_or_zero().y,
            );
            let mut settings = scene.settings(&self.exposure);
            if scene == crate::exposure::ExposureScene::UnderWater {
                // The metered frame is shown at the far water's own display brightness
                // (the data's fog colour), not at mid-grey.
                settings.compensation_ev += self.ocean.look().underwater.key_ev();
                // The limits are for the scene's own radiance: the lowest as it is, the
                // highest counted from the eye's depth (not from the lifted glow).
                settings.min_ev -= pre.log2();
                settings.max_ev -= self.water_store_gain.log2();
                if let Some(display) = self.display_exposure {
                    crate::exposure::scene::surface_meter(
                        &mut settings,
                        self.eye_depth,
                        display,
                        pre,
                    );
                }
            }
            let mut delta_time = frame.delta_time;
            let hold = (flash / particles::FLASH_EV).clamp(0.0, 1.0);
            if let Some(display) = self.display_exposure.filter(|_| !self.camera_under_water) {
                // Above water under the data's sky: the exposure that shows its colours as
                // stored, whatever the view (documentation/rendering/lighting.md,
                // "Exposure"), approached at the adaptation speeds; a jump of the sky
                // itself (a clock step) is a cut and snaps.
                settings = crate::exposure::scene::display_settings(&settings, display);
                let target = crate::exposure::target_ev(0.0, &settings);
                let flashing = hold > 0.0 || self.weather.flash.max_element() > 0.0;
                if crate::exposure::scene::display_snaps(self.display_target_ev, target, flashing) {
                    delta_time = None;
                }
                self.display_target_ev = Some(target);
            } else {
                self.display_target_ev = None;
            }
            let meter = crate::exposure::MeterFrame {
                horizon,
                glitter,
                view: aspect.map(|a| crate::exposure::MeterView::new(&frame.camera, a)),
                hold,
            };
            let mut uniforms = ExposureUniforms::new(&settings, delta_time, &meter);
            uniforms.anchor[2] = rebase;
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
        if main {
            tonemap_uniforms.hdr[3] = self.screen_fade;
        }
        // Interiors keep the textures' own colours: the filmic toe would crush the dim
        // rooms and double their saturation (`documentation/rendering/interiors.md`).
        tonemap_uniforms.post[1] = if main && self.interior.is_some() {
            1.0
        } else {
            0.0
        };
        tonemap_uniforms.post[2] = flash;
        tonemap_uniforms.post[3] = (0.5 * frame.camera.fov_y).tan();
        tonemap_uniforms.water_tint = self.water_tint;
        tonemap_uniforms.water_cut = self.water_cut;
        if main && self.underwater_visibility && self.camera_under_water {
            lift_dark_water(
                &mut tonemap_uniforms,
                frame.camera.near,
                self.ocean.look().underwater.display_luminance(),
            );
        }
        // The local tone step: the main view outdoors (or under water), with the bloom
        // chain's blur as the neighbourhood (`exposure::LocalTone`).
        let t = self.local_tone;
        tonemap_uniforms.local = if main
            && self.interior.is_none()
            && bloom_levels > 0
            && self.bloom.strength > 0.0
            && t.strength > 0.0
        {
            [t.strength, t.dark_dead_ev, t.bright_dead_ev, t.max_ev]
        } else {
            [0.0; 4]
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
        // The tint's upward-ray highlight follows the true horizon, even
        // when the wave cutting across the lens slopes the other way.
        let vertical = frame.camera.rotation.conjugate() * glam::Vec3::Y;
        tonemap_uniforms.lens2[2] = vertical.x;
        tonemap_uniforms.lens2[3] = vertical.y;
        self.tonemap.write_uniforms(queue, &tonemap_uniforms);
        auto_exposure
    }

    /// Writes the batches' instance transforms into the instance buffer (grown to the next
    /// power of two when too small).
    pub(in super::super) fn upload_instances(&mut self, scratch: &mut FrameScratch) {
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

/// Fit the wave across the near plane. Include the first polar ring in the
/// alignment so a single long triangle cannot clip through the split.
fn water_lens(
    camera: &Camera,
    aspect: f32,
    height: f32,
    sample: impl Fn(f32, f32) -> f32,
) -> [f32; 4] {
    let eye = camera.position;
    let ty = (0.5 * camera.fov_y).tan();
    let radius = camera.near * (1.0 + ty * ty * (1.0 + aspect * aspect)).sqrt();
    let reach = radius + crate::ocean::FIRST_RING;
    let weight = (2.0 - (eye.y - height).abs() / reach).clamp(0.0, 1.0);
    if weight == 0.0 {
        return [0.0; 4];
    }
    let slope =
        |dx, dz| (sample(eye.x + dx, eye.z + dz) - sample(eye.x - dx, eye.z - dz)) / (2.0 * radius);
    [slope(radius, 0.0), slope(0.0, radius), reach, weight]
}

/// The waterline across the picture: `(a, b, c, forward.y)` with a pixel at NDC `(x, y)` (y up)
/// under the water where `a·x + b·y + c > 0`, the depth (in near-plane units) below
/// the surface `surface` (local y) above the camera, the same test as `frame.wgsl`
/// `eye_underwater`; `None` when no part of the picture is under water. `aspect` is width
/// over height.
fn waterline_cut(camera: &Camera, aspect: f32, surface: f32, lens: [f32; 4]) -> Option<[f32; 4]> {
    let ty = (0.5 * camera.fov_y).tan();
    let tx = ty * aspect;
    let (forward, right, up) = (
        camera.rotation * -glam::Vec3::Z,
        camera.rotation * glam::Vec3::X,
        camera.rotation * glam::Vec3::Y,
    );
    let normal = glam::Vec3::new(-lens[0], 1.0, -lens[1]);
    let a = -tx * normal.dot(right);
    let b = -ty * normal.dot(up);
    let c = (surface - camera.position.y) / camera.near - normal.dot(forward);
    let below = |x: f32, y: f32| a * x + b * y + c > 0.0;
    [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
        .iter()
        .any(|&(x, y)| below(x, y))
        .then_some([a, b, c, forward.y])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_water_help_fades_in_only_below_the_last_dry_corner() {
        let adjusted = |cut, light, tint| {
            let mut u = TonemapUniforms::new(1.0, (0, 0), (0.0, 0), false);
            u.water_cut = [0.25, -0.75, cut, 0.0];
            u.water_tint = [tint, [0.0, 0.0, 0.0, 0.2]];
            lift_dark_water(&mut u, 0.5, light);
            (u.post[2], u.water_tint[0][3], u.water_tint[1][3])
        };
        let black = [0.0, 0.0, 0.0, 1.0];
        assert_eq!(adjusted(1.0, 0.0, black), (0.0, 1.0, 0.2));
        let (ev, alpha, _) = adjusted(2.0, 0.0, black);
        assert!((0.0..1.5).contains(&ev) && (0.55..1.0).contains(&alpha));
        assert_eq!(adjusted(3.0, 0.0, black), (1.5, 0.55, 0.2));
        assert_eq!(adjusted(3.0, 0.1, [1.0; 4]), (0.0, 1.0, 0.2));
    }

    #[test]
    fn the_waterline_cuts_the_picture_where_the_near_plane_crosses_the_surface() {
        let level = |y: f32| Camera {
            position: glam::Vec3::new(0.0, y, 0.0),
            rotation: glam::Quat::IDENTITY,
            fov_y: 1.0,
            near: 0.5,
            far: 1000.0,
        };
        // Deep: the whole picture; high: none.
        let deep = waterline_cut(&level(-10.0), 1.5, 0.0, [0.0; 4]).unwrap();
        assert!(deep[0] * 0.0 + deep[1] * 1.0 + deep[2] > 0.0);
        assert!(waterline_cut(&level(10.0), 1.5, 0.0, [0.0; 4]).is_none());
        // Looking level with the eye on the surface: the lower half under water only.
        let at = waterline_cut(&level(0.0), 1.5, 0.0, [0.0; 4]).unwrap();
        let under = |x: f32, y: f32| at[0] * x + at[1] * y + at[2] > 0.0;
        assert!(under(0.0, -0.5) && under(0.9, -0.1) && !under(0.0, 0.5));
        let lens = water_lens(&level(0.0), 1.5, 0.0, |x, z| 0.3 * x + 0.1 * z);
        let [a, _, c, _] = waterline_cut(&level(0.0), 1.5, 0.0, lens).unwrap();
        assert!(c < 0.0 && a + c > 0.0);
        assert_eq!(
            water_lens(&level(10.0), 1.5, 0.0, |_, _| unreachable!()),
            [0.0; 4]
        );
    }
}
