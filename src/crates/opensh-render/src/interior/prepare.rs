use super::*;

impl InteriorView {
    /// Poses the room for a frame and writes its instances (the uploaded scene's, in
    /// scene order); returns the camera, lighting, lamps and fog of the frame.
    pub fn prepare(
        &mut self,
        input: &InteriorInput<'_>,
        instances: &mut [DrawInstance],
    ) -> PreparedInterior {
        self.pose.record_hull(input.time, input.hull);
        self.flood.slosh.record(input.time, input.hull);
        self.pose.update(&self.interior, input.state, input.time);
        self.catch_up_crew(input.time);
        let world = Self::room_to_world(input.hull);
        let light = &self.interior.light;
        let ambient = if input.night { light.night } else { light.day }
            * light.intensity
            * self.look.ambient
            * if input.light_level.is_finite() {
                input.light_level.max(0.0)
            } else {
                1.0
            };
        let flood = self.flood.frame(
            input.flood,
            (input.time, world),
            &self.interior.lamps,
            ambient,
        );
        let camera = self.camera(input.camera, input.hull);
        self.instances.world = world;
        self.instances
            .update(self.pose.part_transforms(&self.interior.model), instances);
        let view = input
            .crew_attention
            .then(|| (camera.position, camera.forward()));
        self.attend_crew(input.time, world, view);
        self.place_crew(input.camera, world, instances);
        self.switch_materials(input.state, instances);
        // Glows turn their face to the eye.
        let parts = self.pose.world();
        for &(p, normal) in &self.billboards {
            let (Some(range), Some(part)) = (
                self.instances.parts.get(p),
                self.interior.model.parts.get(p),
            ) else {
                continue;
            };
            let w = world * parts.get(part.node).copied().unwrap_or(part.transform);
            let at = w.w_axis.truncate();
            let (Some(n), Some(to_eye)) = (
                w.transform_vector3(normal).try_normalize(),
                (camera.position - at).try_normalize(),
            ) else {
                continue;
            };
            let turned = Mat4::from_translation(at)
                * Mat4::from_quat(Quat::from_rotation_arc(n, to_eye))
                * Mat4::from_translation(-at)
                * w;
            for i in range.clone() {
                if let Some(d) = instances.get_mut(i) {
                    d.transform = turned;
                }
            }
        }
        self.place_halos(world, &camera, (input, &flood.lamps), instances);
        let mut prepared = self.lighting(input, (world, &flood), camera);
        prepared.water = flood.water;
        prepared
    }

    /// Turns each lamp's glow to the eye, a little in front of the lamp (so the cage and
    /// glass do not cut it), sized by [`InteriorLook::halo_size`]; hidden when the room's
    /// light or the lamp (`lamps`: each lamp's light under the flood) is out.
    fn place_halos(
        &self,
        world: Mat4,
        camera: &Camera,
        (input, lamps): (&InteriorInput<'_>, &[f32]),
        instances: &mut [DrawInstance],
    ) {
        let level = if input.light_level.is_finite() {
            input.light_level.clamp(0.0, 2.0)
        } else {
            1.0
        };
        for h in &self.halos {
            let width = h.width.unwrap_or(self.look.halo_size);
            let lamp = lamps.get(h.lamp).copied().unwrap_or(1.0);
            let size = width * (level * lamp).sqrt();
            let (Some(d), Some(l)) = (
                instances.get_mut(h.instance),
                self.interior.lamps.get(h.lamp),
            ) else {
                continue;
            };
            let at = world.transform_point3(l.position);
            let Some(to_eye) = (camera.position - at).try_normalize() else {
                continue;
            };
            // The smaller sprites a centimetre nearer each, so they sort over the larger.
            let toward = (camera.position - at).length().min(0.5) * 0.4 + 0.01 * h.rank as f32;
            d.transform = Mat4::from_scale_rotation_translation(
                Vec3::splat(size.max(0.0)),
                Quat::from_rotation_arc(Vec3::Z, to_eye),
                at + to_eye * toward,
            );
        }
    }

    /// Brings the crew up to game time `time` from the recorded cues and poses it there
    /// (only for a room drawn).
    fn catch_up_crew(&mut self, time: f64) {
        if self.crew.figures.is_empty() {
            return;
        }
        let nodes = self.pose.world();
        let seat = |f: &CrewFigure| nodes.get(f.node).map(|m| m.w_axis.truncate());
        self.timeline
            .catch_up(&mut self.crew, time, seat, None, |_| None);
        self.timeline.pose(&mut self.crew, time, &self.crew_cues);
    }

    /// The crew's viewer attention for the frame (after [`Self::catch_up_crew`]): `view` the
    /// camera's eye and direction in the world (`None`: the setting off), the figures'
    /// sockets room → `world`.
    fn attend_crew(&mut self, time: f64, world: Mat4, view: Option<(Vec3, Vec3)>) {
        if self.crew.figures.is_empty() {
            return;
        }
        let nodes = self.pose.world();
        self.crew.attend(time, |f| {
            let (eye, forward) = view?;
            let at_seat = *nodes.get(f.node)?;
            let p = at_seat.w_axis.truncate();
            let socket = world * Mat4::from_translation(f.position(p) - p) * at_seat;
            opensh_assets::crew::eyes::Viewer::in_socket(socket, eye, forward)
        });
    }

    /// Places the crew figures, posed by [`Self::catch_up_crew`], at their sockets (room →
    /// `world`), hiding those whose socket the eye's camera hides. Pure rendering: the
    /// camera decides only which figures are drawn, never a pose or a place.
    fn place_crew(&mut self, camera: &InteriorCamera, world: Mat4, instances: &mut [DrawInstance]) {
        if self.crew.figures.is_empty() {
            return;
        }
        let nodes = self.pose.world();
        let seat = |f: &CrewFigure| nodes.get(f.node).copied().unwrap_or(Mat4::IDENTITY);
        // The free camera is no one's seat: nobody is hidden from it.
        let camera = (!camera.is_free())
            .then(|| self.eye(camera).map(|e| e.camera))
            .flatten();
        let hidden = &self.interior.hidden;
        let place = |f: &CrewFigure| {
            let hide = !f.walk.shown()
                || hidden
                    .iter()
                    .any(|(n, cams)| *n == f.node && camera.is_some_and(|c| cams.contains(&c)));
            let at_seat = seat(f);
            let p = at_seat.w_axis.truncate();
            (!hide).then(|| world * Mat4::from_translation(f.position(p) - p) * at_seat)
        };
        self.crew_instances.update(&self.crew, place, instances);
    }

    fn lighting(
        &self,
        input: &InteriorInput<'_>,
        (world, flood): (Mat4, &flood::FloodFrame),
        camera: Camera,
    ) -> PreparedInterior {
        let light = &self.interior.light;
        let level = if input.light_level.is_finite() {
            input.light_level.max(0.0)
        } else {
            1.0
        } * flood.room;
        let colour = if input.night { light.night } else { light.day } * light.intensity * level;
        let ambient = colour * self.look.ambient;
        let lamps = self
            .interior
            .lamps
            .iter()
            .enumerate()
            .map(|(i, l)| InteriorLamp {
                position: world.transform_point3(l.position),
                intensity: colour * self.look.lamp * flood.lamps.get(i).copied().unwrap_or(1.0),
            })
            .collect();
        let peak = colour.max_element();
        let glow = if peak > 0.0 {
            colour / peak * self.look.glow * level.min(2.0)
        } else {
            Vec3::ZERO
        };
        let fog = self.interior.fog.map(|f| InteriorFog {
            color: f.color * colour / light.day.max_element().max(1e-3) * self.look.fog_level,
            near: f.near_m.max(0.0),
            far: f.far_m,
            max: self.look.fog_max,
        });
        PreparedInterior {
            camera,
            lighting: Lighting {
                direction_to_sun: Vec3::Y,
                sun_color: Vec3::ZERO,
                sky_color: ambient,
                ground_color: ambient * 0.8,
                background: Background::Color(fog.map_or(Vec3::ZERO, |f| f.color * 0.5)),
                ambient_fill: 0.0,
                object_sun: 1.0,
                exposure: 1.0,
            },
            lamps,
            glow,
            fog,
            fill: self.look.fill,
            exposure: self.look.exposure,
            exposure_compensation_ev: self.look.exposure_compensation_ev,
            water: None,
        }
    }
}
