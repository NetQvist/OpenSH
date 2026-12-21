use super::*;

impl InteriorView {
    /// The view and the room's scene (upload it with [`crate::Renderer::upload_scene`] and
    /// pass the uploaded instances to [`InteriorView::prepare`]).
    pub fn new(interior: Interior) -> (Self, SceneDesc) {
        Self::with_crew(interior, CrewSet::default())
    }

    /// Like [`InteriorView::new`], with crew figures standing at the room's sockets
    /// (`opensh_assets::crew::CrewKit::crew_for` on the room's model). After the upload,
    /// pass the uploaded scene to [`InteriorView::bind`]. A figure is hidden from the
    /// cameras the room's `HideObj` lists give its socket (the player's own station).
    pub fn with_crew(mut interior: Interior, crew: CrewSet) -> (Self, SceneDesc) {
        // The room's repeated pieces (equal meshes of their own in the data) are drawn
        // instanced.
        let mut importer = SceneImporter::sharing_geometry();
        // The room's materials come first: scene material `i` is the model's material `i`.
        let instances = importer.add_model(&interior.model, Mat4::IDENTITY);
        let first_crew_material = importer.material_count();
        let crew_instances = CrewInstances::add(&mut importer, &crew);
        let billboards = interior
            .billboards
            .iter()
            .filter_map(|&p| {
                let mesh = &interior.model.parts.get(p)?.mesh;
                let n = mesh.normals.iter().copied().sum::<Vec3>().try_normalize()?;
                Some((p, n))
            })
            .collect();
        let pose = InteriorPose::new(&interior);
        let interior_light = room_light_level(&interior.model);
        let mut scene = importer.finish();
        light_crew_like_room(&mut scene, first_crew_material, &interior_light);
        let halos = add_halos(&mut scene, &interior.lamps);
        let switched = switched_instances(&interior, &instances, &scene);
        let flood = flood::FloodState {
            shape: flood::RoomShape::of(&interior),
            slosh: flood::Slosh::default(),
            baked: opensh_core::color::luminance(interior_light),
        };
        // The room's images went into `scene` (for the GPU); nothing reads the decoded
        // copies afterwards, so the room does not keep them (`documentation/game/memory.md`,
        // "Rules").
        for m in &mut interior.model.materials {
            m.base_texture = None;
            m.light_map = None;
        }
        (
            InteriorView {
                interior,
                pose,
                instances,
                billboards,
                look: InteriorLook::default(),
                crew,
                crew_instances,
                timeline: CrewTimeline::default(),
                crew_cues: CrewCues::default(),
                halos,
                switched,
                flood,
            },
            scene,
        )
    }

    /// The room.
    pub fn interior(&self) -> &Interior {
        &self.interior
    }

    /// The crew figures.
    pub fn crew(&self) -> &CrewSet {
        &self.crew
    }

    /// Takes the uploaded scene's handles: the meshes of the crew's bodies and faces, the
    /// materials of the switched parts' states (call once after the upload).
    pub fn bind(&mut self, uploaded: &crate::UploadedScene) {
        self.crew_instances.bind(&uploaded.meshes);
        for s in &mut self.switched {
            s.handles = s
                .materials
                .iter()
                .filter_map(|&m| uploaded.materials.get(m).copied())
                .collect();
            if s.handles.len() != s.materials.len() {
                s.handles.clear();
            }
        }
    }

    /// Records the game at game time `time`, every frame whether the room is shown or
    /// not: what the crew reacts to (the boat's state, orders, shocks, who speaks, the
    /// living men; events are recorded once) and the hull's attitude. Cheap: no animation;
    /// [`InteriorView::prepare`] brings the room up to the game's time when it is drawn.
    pub fn record(&mut self, time: f64, cues: &CrewCues, hull: HullAttitude) {
        self.pose.record_hull(time, hull);
        self.flood.slosh.record(time, hull);
        self.pose.record_cues(&self.interior, time, cues);
        if !self.crew.figures.is_empty() {
            let wanted = self.crew.manned(cues);
            self.timeline.record(time, cues, &wanted);
            self.crew_cues = cues.clone();
        }
    }

    /// Records the hull's place at game time `time` (each simulation snapshot, shown or
    /// not): its position in the world (metres) and compass heading (radians). The hanging
    /// items swing with the hull's acceleration from these records
    /// (`InteriorPose::record_motion`).
    pub fn record_motion(&mut self, time: f64, position: glam::DVec3, heading: f64) {
        self.pose.record_motion(time, position, heading);
    }

    /// Records a blast's push on the hull at game time `time` (shown or not): an
    /// acceleration in the hull's level frame (m/s², −Z ahead, +X to starboard, +Y up) that
    /// swings the hanging items (`InteriorPose::record_blast`; capped at 1 g with the hull's
    /// own acceleration).
    pub fn record_blast(&mut self, time: f64, push: Vec3) {
        self.pose.record_blast(time, push);
    }

    /// Animation work done so far: the crew's ticks and poses, the pendulum steps.
    pub fn work(&self) -> (CrewWork, u64) {
        (self.timeline.work(), self.pose.pendulum_steps())
    }

    /// Writes the crew's posed bodies and faces into their meshes (after `prepare`, before
    /// the frame is drawn). Returns the number of meshes written.
    pub fn flush_crew(&mut self, renderer: &mut crate::Renderer) -> usize {
        self.crew_instances.flush(&self.crew, renderer)
    }

    /// Draws the switched parts (bulbs, gauge glass) with their state's material.
    pub(super) fn switch_materials(&self, state: &InteriorState, instances: &mut [DrawInstance]) {
        for s in &self.switched {
            let (Some(switch), Some(d)) = (
                self.interior.switches.get(s.switch),
                instances.get_mut(s.instance),
            ) else {
                continue;
            };
            if let Some(&h) = s.handles.get(switch.state(state)) {
                d.material = h;
            }
        }
    }

    /// Takes the voice lines the crew's graphs said (`PlayPhrase`: the planesman's cheer),
    /// with their stations.
    pub fn take_crew_phrases(&mut self) -> Vec<(opensh_assets::crew::Station, String)> {
        self.crew.take_phrases()
    }

    /// The eye of a camera, falling back to the first.
    pub(super) fn eye(&self, camera: &InteriorCamera) -> Option<&Eye> {
        self.interior
            .eyes
            .get(camera.eye)
            .or(self.interior.eyes.first())
    }

    /// Room → world: the hull's tilt about the room's origin. A fixed pivot, not the eye:
    /// the room and its crew stand where the hull puts them wherever the camera is (the
    /// eye rides along, [`Self::camera`]).
    pub(super) fn room_to_world(hull: HullAttitude) -> Mat4 {
        Mat4::from_quat(hull.rotation())
    }

    /// The camera for an eye and look direction, the hull tilted by `hull`.
    pub fn camera(&self, camera: &InteriorCamera, hull: HullAttitude) -> Camera {
        let (mut position, mut base, mut fov_y) = match self.eye(camera) {
            Some(e) => (e.position(), e.rotation(), e.fov_y()),
            None => (Vec3::ZERO, Quat::IDENTITY, 60f32.to_radians()),
        };
        if let Some(p) = camera.position {
            position = p;
            base = Quat::IDENTITY;
            if let Some(f) = &self.interior.free_camera {
                fov_y = f.fov_y();
            }
        }
        let look = Quat::from_rotation_y(camera.yaw) * base * Quat::from_rotation_x(camera.pitch);
        let follow = Quat::IDENTITY.slerp(hull.rotation(), camera.hull_follow.clamp(0.0, 1.0));
        let swing = HullAttitude {
            pitch: camera.swing[0],
            roll: camera.swing[1],
        }
        .rotation();
        let zoom = camera
            .zoom
            .clamp(InteriorCamera::MIN_ZOOM, InteriorCamera::MAX_ZOOM);
        Camera {
            position: Self::room_to_world(hull).transform_point3(position),
            rotation: (follow * swing * look).normalize(),
            fov_y: 2.0 * ((fov_y * 0.5).tan() / zoom).atan(),
            near: self.look.near,
            far: self.look.far,
        }
    }
}
