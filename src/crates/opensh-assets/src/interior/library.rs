//! The camera library (`Cameras.dat`): the eyes and free cameras of the rooms.

use super::build::*;
use super::*;

/// The camera library (`Cameras.dat`): camera index → dummy chain and parameters.
#[derive(Debug, Default)]
pub(super) struct CameraLibrary {
    cameras: HashMap<i32, LibraryCamera>,
}

#[derive(Debug, Clone, Default)]
struct LibraryCamera {
    name: String,
    chain: Mat4,
    fov_deg: Option<f32>,
    clip: Option<Vec2>,
    free: bool,
    yaw: Option<Vec2>,
    pitch: Option<Vec2>,
    links: Vec<i32>,
    /// `FreeMove`: move speed, run factor, rotation speed, rotation run factor, max angle.
    motion: Option<[f32; 5]>,
}

impl CameraLibrary {
    pub(super) fn load(vfs: &Vfs, cache: &mut AssetCache) -> CameraLibrary {
        let Some(scene) = optional_scene(vfs, cache, CAMERA_LIBRARY) else {
            return CameraLibrary::default();
        };
        let mut index_of: HashMap<ObjectId, i32> = HashMap::new();
        for c in scene
            .controllers
            .iter()
            .filter(|c| c.class == "CamUserData")
        {
            if let Some(i) = tree_of(c).and_then(|t| t.get("Camera").and_then(Value::as_i32)) {
                index_of.entry(c.target).or_insert(i);
            }
        }
        let mut cameras = HashMap::new();
        for (&root, &index) in &index_of {
            cameras
                .entry(index)
                .or_insert_with(|| library_camera(&scene, root, &index_of));
        }
        CameraLibrary { cameras }
    }

    /// The free camera `camera`, if the library has it with a `FreeMove`.
    /// The index of the camera whose dummy is named `name` (without `_Dummy_Cam_`).
    pub(super) fn index_named(&self, name: &str) -> Option<i32> {
        self.cameras
            .iter()
            .filter(|(_, c)| c.name.eq_ignore_ascii_case(name))
            .map(|(i, _)| *i)
            .min()
    }

    pub(super) fn free_camera(&self, camera: i32) -> Option<FreeCamera> {
        let c = self.cameras.get(&camera)?;
        let [
            move_speed,
            move_run,
            rotation_speed_deg,
            rotation_run,
            max_angle_deg,
        ] = c.motion?;
        Some(FreeCamera {
            camera,
            chain: c.chain,
            fov_deg: c.fov_deg.unwrap_or(75.0),
            move_speed,
            move_run,
            rotation_speed_deg,
            rotation_run,
            max_angle_deg,
        })
    }

    pub(super) fn eye(&self, camera: i32, node: usize, node_world: Mat4) -> Eye {
        let c = self.cameras.get(&camera).cloned().unwrap_or_default();
        Eye {
            camera,
            name: if c.name.is_empty() {
                format!("camera {camera}")
            } else {
                c.name
            },
            node,
            transform: node_world * c.chain,
            mount: node_world,
            fov_deg: c.fov_deg.unwrap_or(75.0),
            clip: c.clip.unwrap_or(Vec2::new(0.1, 20.0)),
            free: c.free,
            yaw_limits: c.yaw,
            pitch_limits: c.pitch,
            links: c.links,
        }
    }
}

/// A library camera: the dummy, its single-child chain and their controllers.
fn library_camera(
    scene: &Scene,
    root: ObjectId,
    index_of: &HashMap<ObjectId, i32>,
) -> LibraryCamera {
    let mut cam = LibraryCamera {
        name: scene
            .name(root)
            .unwrap_or("")
            .trim_start_matches('_')
            .trim_start_matches("Dummy_Cam_")
            .to_string(),
        chain: Mat4::IDENTITY,
        ..LibraryCamera::default()
    };
    let mut id = root;
    for _ in 0..8 {
        let Some(node) = scene.node(id) else { break };
        cam.chain *= frame::local_transform(node.translation, node.rotation);
        for c in scene.controllers_of(id) {
            let Some(t) = tree_of(c) else { continue };
            match c.class.as_str() {
                "CameraParams" => {
                    let f = |k: &str| t.get(k).and_then(Value::as_f32);
                    cam.fov_deg = cam.fov_deg.or(f("AngularAngle").filter(|a| *a > 1.0));
                    if let (Some(near), Some(far)) = (f("ClipDistance"), f("FarDistance"))
                        && near > 0.0
                        && far > near
                    {
                        cam.clip.get_or_insert(Vec2::new(near, far));
                    }
                    if t.get("FreeMode").and_then(Value::as_bool) == Some(true) {
                        cam.free = true;
                    }
                }
                "FreeMove" => {
                    cam.free = true;
                    let f = |k: &str, default: f32| t.number(k).map_or(default, |v| v as f32);
                    cam.motion.get_or_insert([
                        f("MoveSpeed", 0.1),
                        f("MoveRun", 2.0),
                        f("RotationSpeed", 120.0),
                        f("RotationRun", 2.0),
                        f("MaxAngle", 90.0),
                    ]);
                }
                "AxisRotation" => {
                    let range = range_of(&t, "Angles");
                    match t.get("Axe").and_then(Value::as_i32) {
                        Some(0) => cam.pitch = cam.pitch.or(range),
                        Some(1) => cam.yaw = cam.yaw.or(range),
                        _ => {}
                    }
                }
                "RestrictedRotation" => {
                    cam.yaw = cam.yaw.or(range_of(&t, "Azimunth"));
                    cam.pitch = cam.pitch.or(range_of(&t, "Elevation"));
                }
                "CameraPositioner" => {
                    if let Some(items) = t.get("VirtualCameras").and_then(Value::as_array) {
                        cam.links.extend(items.iter().filter_map(|v| {
                            v.get("Object")
                                .and_then(Value::as_id)
                                .and_then(|o| index_of.get(&o).copied())
                        }));
                    }
                }
                _ => {}
            }
        }
        let mut children = scene.children(id);
        match (children.next(), children.next()) {
            (Some(child), None) => id = child.id,
            _ => break,
        }
    }
    // A full turn means no limit.
    cam.yaw = cam.yaw.filter(|r| r.y - r.x < 359.0);
    cam
}
