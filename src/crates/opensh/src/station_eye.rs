//! The surfaced stations' eyes: the bridge (F4), the deck gun (F10) and the flak guns
//! (F11), from the data (`documentation/game/README.md`, "Cameras"; `notes/observed/ui/stations.md`,
//! "Surfaced stations").
//!
//! - **Where**: the camera dummies of the boat's assembled model. The conning tower's
//!   `…conning_deck…` dummy carries the bridge cameras (library cameras 5 and 6), the guns'
//!   `DMY_…_Camera` / `…_ZoomCamera` dummies the gun cameras (deck gun 7 and its sight 17,
//!   flak 9–11; `data/Library/GUNS_SUB.cam`). They ride with the hull; the view stays level.
//! - **How**: the library cameras of `data/Library/Cameras.dat` (field angle, zoom levels,
//!   elevation limits, near plane), read per data set ([`read_cameras`]); the stock values
//!   are the fallback.
//! - **Which flak gun**: the mount the gun hangs on: `cfg#A01…` (title "SECONDARY FLAK GUN",
//!   string 3710, library camera 10), `cfg#A02…` (3711, camera 11), any other (the heavy
//!   flak positions: "FLAK GUN", 3709). F11 cycles through them.

use std::f64::consts::TAU;

use glam::Vec3;
use opensh_assets::model::Model;
use opensh_formats::controllers::{self, ControllerBody, PropertyTree, Value};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

/// A fixed eye point of a station in the boat's model space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StationEye {
    /// Eye position (model space, engine frame; metres above the reference point in y).
    pub position: Vec3,
    /// The rest direction relative to the bow (radians, positive to starboard): the
    /// dummy's forward axis turned into the waterplane.
    pub yaw: f64,
    /// The model node it is on (a gun's camera dummy moves with the gun,
    /// `world::guns`).
    pub node: usize,
}

impl StationEye {
    fn from_transform(m: glam::Mat4, node: usize) -> Self {
        let (_, r, t) = m.to_scale_rotation_translation();
        let fwd = r * Vec3::NEG_Z;
        let yaw = if fwd.x.abs() + fwd.z.abs() < 1e-4 {
            0.0
        } else {
            f64::from(fwd.x).atan2(-f64::from(fwd.z)).rem_euclid(TAU)
        };
        Self {
            position: t,
            yaw,
            node,
        }
    }
}

/// The flak mount a flak camera sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlakSeat {
    /// A heavy-flak position (`S01`..) or a mount the data does not name.
    Main,
    /// The first light-flak position (`A01`).
    A01,
    /// The second light-flak position (`A02`).
    A02,
}

impl FlakSeat {
    /// The page title's string id (`Menu/en_menu.txt` 3709–3711: FLAK GUN, SECONDARY FLAK
    /// GUN twice).
    pub fn title(self) -> u32 {
        match self {
            Self::Main => 3709,
            Self::A01 => 3710,
            Self::A02 => 3711,
        }
    }
}

/// A flak gun's eye.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlakEye {
    /// Its mount.
    pub seat: FlakSeat,
    /// The eye.
    pub eye: StationEye,
    /// A 3.7 cm gun (`Page 37mm gun`, the 37 mm library camera); else 2 cm.
    pub heavy: bool,
}

/// The bridge eye relative to the conning-deck dummy, in the dummy's frame (metres: x to
/// starboard, y up, z aft). *Fitted to the observation* (type VIIC, stock): the original's
/// bridge view has the UZO with its binoculars straight ahead and the tower's front edge
/// and the bow at the same places; from the dummy itself the UZO stands 18° to the left.
/// Fitted from the UZO and the two lamps at the front edge (same field of view): 0.3 m to
/// port, the same height and distance, i.e. right behind the UZO.
pub const BRIDGE_EYE_FIT: Vec3 = Vec3::new(-0.3, 0.0, 0.0);

/// Most flak eyes kept per boat (the stock towers have up to three heavy or two light
/// positions).
pub const MAX_FLAK: usize = 4;

/// The surfaced stations' eyes of a boat model.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StationEyes {
    /// The bridge (the tower's conning-deck dummy).
    pub bridge: Option<StationEye>,
    /// The deck gun, behind the breech.
    pub deck_gun: Option<StationEye>,
    /// The deck gun's sight (zoom camera).
    pub deck_sight: Option<StationEye>,
    /// The flak guns, main positions first, then A01, A02 (bow to stern within a seat).
    pub flak: [Option<FlakEye>; MAX_FLAK],
}

impl StationEyes {
    /// The eyes of an assembled boat model (its mount points).
    pub fn of(model: &Model) -> Self {
        let mut eyes = StationEyes::default();
        let mut flak: Vec<FlakEye> = Vec::new();
        for m in &model.mount_points {
            let name = m.name.to_ascii_lowercase();
            if name.starts_with("shd_") || name.starts_with("reflect_") {
                continue;
            }
            if name.contains("conning_deck") {
                let fitted = m.transform * glam::Mat4::from_translation(BRIDGE_EYE_FIT);
                eyes.bridge
                    .get_or_insert(StationEye::from_transform(fitted, m.node));
                continue;
            }
            if !name.starts_with("dmy") {
                continue;
            }
            // The gun is named by the dummy (`DMY_88mm_UDeck_Gun_High_Camera`) or, where
            // the dummy is plain (`DMY_Camera`, a GWX deck gun), by the gun above it.
            let gun = gun_of(model, m.node, &name);
            let eye = StationEye::from_transform(m.transform, m.node);
            if gun.contains("deck_gun") && name.ends_with("_zoomcamera") {
                eyes.deck_sight.get_or_insert(eye);
            } else if gun.contains("deck_gun") && name.ends_with("_camera") {
                eyes.deck_gun.get_or_insert(eye);
            } else if gun.contains("flak") && name.ends_with("_camera") {
                flak.push(FlakEye {
                    seat: seat_of(model, m.node),
                    eye,
                    heavy: gun.contains("37mm"),
                });
            }
        }
        flak.sort_by(|a, b| {
            a.seat
                .cmp(&b.seat)
                .then(a.eye.position.z.total_cmp(&b.eye.position.z))
        });
        for (slot, f) in eyes.flak.iter_mut().zip(flak) {
            *slot = Some(f);
        }
        eyes
    }

    /// The flak eyes present.
    pub fn flak_eyes(&self) -> impl Iterator<Item = &FlakEye> {
        self.flak.iter().flatten()
    }

    /// The flak eye `index` (wrapping), if the boat has any.
    pub fn flak_at(&self, index: usize) -> Option<&FlakEye> {
        let n = self.flak_eyes().count();
        (n > 0).then(|| self.flak_eyes().nth(index % n)).flatten()
    }

    /// The index of the first flak eye on `seat`.
    pub fn flak_index(&self, seat: FlakSeat) -> Option<usize> {
        self.flak_eyes().position(|f| f.seat == seat)
    }
}

/// The lower-case name that tells a camera dummy's gun: the dummy's own name when it names
/// a deck or flak gun, else the nearest ancestor's that does (below the `cfg#` slot).
fn gun_of(model: &Model, node: usize, own: &str) -> String {
    let names = |n: &str| n.contains("deck_gun") || n.contains("flak");
    if names(own) {
        return own.to_string();
    }
    let mut at = model.nodes.get(node).and_then(|n| n.parent);
    while let Some(i) = at {
        let name = model.nodes[i].name.to_ascii_lowercase();
        if name.starts_with("cfg#") {
            break;
        }
        if names(&name) {
            return name;
        }
        at = model.nodes[i].parent.filter(|&p| p < i);
    }
    own.to_string()
}

/// The flak mount above a camera node: the nearest `cfg#A01…` / `cfg#A02…` ancestor.
fn seat_of(model: &Model, node: usize) -> FlakSeat {
    let mut at = Some(node);
    while let Some(i) = at {
        let name = model.nodes[i].name.to_ascii_lowercase();
        if name.starts_with("cfg#a01") {
            return FlakSeat::A01;
        }
        if name.starts_with("cfg#a02") {
            return FlakSeat::A02;
        }
        if name.starts_with("cfg#") {
            return FlakSeat::Main;
        }
        at = model.nodes[i].parent.filter(|&p| p < i);
    }
    FlakSeat::Main
}

/// One library camera of a surfaced station.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StationCamera {
    /// `CameraParams.AngularAngle` (degrees; the horizontal field at 4:3, unlike the rooms'
    /// vertical one: the original's unzoomed bridge and deck gun frames match this reading,
    /// `notes/formats/interior.md`, "Cameras"; Likely).
    pub field_deg: f64,
    /// `Optical.ZoomLevels` (1 = no optic).
    pub zoom_levels: &'static [f32],
    /// Elevation limits (degrees; `RestrictedRotation.Elevation` or the pitch
    /// `AxisRotation`).
    pub pitch_deg: (f64, f64),
    /// Near plane (`CameraParams.ClipDistance`, metres).
    pub near: f32,
}

impl StationCamera {
    /// The zoom at `step` (clamped to the levels).
    pub fn zoom(&self, step: usize) -> f32 {
        self.zoom_levels
            .get(step.min(self.zoom_levels.len().saturating_sub(1)))
            .copied()
            .unwrap_or(1.0)
            .max(1.0)
    }

    /// The vertical field of view (radians) at a zoom: the field angle read as the
    /// horizontal field of a 4:3 screen, narrowed by the zoom.
    pub fn fov_y(&self, zoom: f32) -> f32 {
        let half = (self.field_deg.clamp(5.0, 150.0) * 0.5).to_radians();
        (2.0 * (half.tan() * 0.75 / f64::from(zoom.max(1.0))).atan()) as f32
    }

    /// Clamps an elevation (radians) to the limits.
    pub fn clamp_pitch(&self, pitch: f64) -> f64 {
        let (lo, hi) = self.pitch_deg;
        pitch.clamp(lo.to_radians().max(-1.5), hi.to_radians().min(1.5))
    }
}

/// The surfaced stations' library cameras of a data set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StationCameras {
    /// The bridge (`_Dummy_Cam_ConningDeck`, camera 5).
    pub bridge: StationCamera,
    /// The deck gun (`_Dummy_Cam_DeckGun`, camera 7).
    pub deck_gun: StationCamera,
    /// The deck gun's sight (`_Dummy_Cam_DeckGunZoom`, camera 17).
    pub deck_sight: StationCamera,
    /// A 2 cm flak gun (`_Dummy_Cam_AA20mmPortGun`, cameras 10/11).
    pub flak: StationCamera,
    /// A 3.7 cm flak gun (`_Dummy_Cam_AA37mmGun`, camera 9).
    pub heavy_flak: StationCamera,
    /// The ship camera (`_Dummy_Cam_ObjectView`, camera 14: it follows a unit and orbits
    /// it, our reading of its `FollowParent` and `SphericalMove`); only its zoom levels are
    /// used (the packs' 1, 2, 3, 4; stock none), the field is the Graphics page's.
    pub ship: StationCamera,
}

/// The stock values (`data/Library/Cameras.dat`, decoded 2026-12-12).
pub const STOCK_CAMERAS: StationCameras = StationCameras {
    bridge: StationCamera {
        field_deg: 75.0,
        zoom_levels: &[1.0],
        pitch_deg: (-30.0, 90.0),
        near: 0.1,
    },
    deck_gun: StationCamera {
        field_deg: 75.0,
        zoom_levels: &[1.0, 2.0, 4.0],
        pitch_deg: (-10.0, 70.0),
        near: 0.1,
    },
    deck_sight: StationCamera {
        field_deg: 75.0,
        zoom_levels: &[1.0, 2.0, 4.0],
        pitch_deg: (-10.0, 70.0),
        near: 0.1,
    },
    flak: StationCamera {
        field_deg: 75.0,
        zoom_levels: &[1.0, 2.0],
        pitch_deg: (-10.0, 60.0),
        near: 0.1,
    },
    heavy_flak: StationCamera {
        field_deg: 75.0,
        zoom_levels: &[1.0, 2.0, 4.0],
        pitch_deg: (-10.0, 70.0),
        near: 0.1,
    },
    ship: StationCamera {
        field_deg: 75.0,
        zoom_levels: &[1.0],
        pitch_deg: (-90.0, 90.0),
        near: 0.1,
    },
};

static CAMERAS: std::sync::RwLock<&'static StationCameras> = std::sync::RwLock::new(&STOCK_CAMERAS);

/// Uses `set` from now on (once per data set opened; kept for the rest of the process).
pub fn set_cameras(set: StationCameras) {
    if *cameras() == set {
        return;
    }
    let leaked: &'static StationCameras = Box::leak(Box::new(set));
    if let Ok(mut c) = CAMERAS.write() {
        *c = leaked;
    }
}

/// The station cameras in use.
pub fn cameras() -> &'static StationCameras {
    CAMERAS.read().map_or(&STOCK_CAMERAS, |c| *c)
}

/// The surfaced stations' cameras of the data set's camera library, each over its stock
/// value; the stock values where the library lacks them.
pub fn read_cameras(vfs: &Vfs) -> StationCameras {
    let mut set = STOCK_CAMERAS;
    let Some(scene) = vfs
        .read(opensh_assets::interior::CAMERA_LIBRARY)
        .ok()
        .and_then(|b| Scene::parse(&b).ok())
    else {
        tracing::warn!("camera library unreadable: station cameras keep the stock values");
        return set;
    };
    for (name, cam) in [
        ("_Dummy_Cam_ConningDeck", &mut set.bridge),
        ("_Dummy_Cam_DeckGun", &mut set.deck_gun),
        ("_Dummy_Cam_DeckGunZoom", &mut set.deck_sight),
        ("_Dummy_Cam_AA20mmPortGun", &mut set.flak),
        ("_Dummy_Cam_AA37mmGun", &mut set.heavy_flak),
        ("_Dummy_Cam_ObjectView", &mut set.ship),
    ] {
        apply_library(&scene, name, cam);
        tracing::debug!("station camera {name}: {cam:?}");
    }
    set
}

/// Overwrites `cam` with what the library node `name` (and its single-child chain) gives.
fn apply_library(scene: &Scene, name: &str, cam: &mut StationCamera) {
    let Some(mut node) = scene.node_by_name(name) else {
        return;
    };
    let (mut field, mut zoom, mut pitch, mut near) = (None, None, None, None);
    for _ in 0..8 {
        for c in scene.controllers_of(node.id) {
            let Ok(ControllerBody::Tree(t)) = controllers::decode(c) else {
                continue;
            };
            match c.class.as_str() {
                "CameraParams" => {
                    field = field.or(f(&t, "AngularAngle").filter(|a| *a > 1.0));
                    near = near.or(f(&t, "ClipDistance").filter(|n| *n > 0.0));
                }
                "Optical" => {
                    zoom = zoom.or_else(|| {
                        let v = match t.get("ZoomLevels")? {
                            Value::Floats(f) => f.clone(),
                            Value::Array(a) => a.iter().filter_map(Value::as_f32).collect(),
                            _ => return None,
                        };
                        let v: Vec<f32> = v.into_iter().filter(|z| *z >= 1.0).collect();
                        (!v.is_empty()).then_some(v)
                    });
                }
                "RestrictedRotation" => pitch = pitch.or(range(&t, "Elevation")),
                "AxisRotation" if t.get("Axe").and_then(Value::as_i32) == Some(0) => {
                    pitch = pitch.or(range(&t, "Angles"));
                }
                _ => {}
            }
        }
        let mut children = scene.children(node.id);
        match (children.next(), children.next()) {
            (Some(child), None) => node = child,
            _ => break,
        }
    }
    if let Some(a) = field {
        cam.field_deg = f64::from(a);
    }
    if let Some(z) = zoom {
        cam.zoom_levels = Box::leak(z.into_boxed_slice());
    }
    if let Some(p) = pitch {
        cam.pitch_deg = p;
    }
    if let Some(n) = near {
        cam.near = n;
    }
}

fn f(t: &PropertyTree, key: &str) -> Option<f32> {
    t.get(key).and_then(Value::as_f32)
}

/// `Min`/`Max` of a struct property in degrees; `None` when both are 0 (no limit).
fn range(t: &PropertyTree, key: &str) -> Option<(f64, f64)> {
    let v = t.get(key)?;
    let g = |k: &str| v.get(k).and_then(Value::as_f32).map(f64::from);
    let (lo, hi) = (g("Min")?, g("Max")?);
    (lo != 0.0 || hi != 0.0).then_some((lo.min(hi), lo.max(hi)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;
    use opensh_assets::model::{ModelNode, MountPoint};

    fn node(name: &str, parent: Option<usize>) -> ModelNode {
        ModelNode {
            name: name.into(),
            parent,
            local: Mat4::IDENTITY,
        }
    }

    fn mount(name: &str, node: usize, t: Mat4) -> MountPoint {
        MountPoint {
            name: name.into(),
            node,
            transform: t,
        }
    }

    #[test]
    fn eyes_from_the_mount_points() {
        let aft = Mat4::from_rotation_translation(
            glam::Quat::from_rotation_y(std::f32::consts::PI),
            Vec3::new(-0.35, 5.2, 0.0),
        );
        let model = Model {
            nodes: vec![
                node("Boat", None),
                node("Dummy_Tower_conning_deck_High", Some(0)),
                node("cfg#A01_Tower", Some(0)),
                node("DMY_20mmSingle_UFlak_High_Camera", Some(2)),
                node("DMY_88mm_UDeck_Gun_High_Camera", Some(0)),
                node("DMY_88mm_UDeck_Gun_High_ZoomCamera", Some(0)),
                node("cfg#S01_Tower", Some(0)),
                node("DMY_37mmSA_UFlak_High_camera", Some(6)),
            ],
            mount_points: vec![
                mount(
                    "Dummy_Tower_conning_deck_High",
                    1,
                    Mat4::from_translation(Vec3::new(0.2, 5.5, -2.1)),
                ),
                mount("DMY_20mmSingle_UFlak_High_Camera", 3, aft),
                mount(
                    "DMY_88mm_UDeck_Gun_High_Camera",
                    4,
                    Mat4::from_translation(Vec3::new(0.8, 2.9, -6.0)),
                ),
                mount("DMY_88mm_UDeck_Gun_High_ZoomCamera", 5, Mat4::IDENTITY),
                mount(
                    "DMY_37mmSA_UFlak_High_camera",
                    7,
                    Mat4::from_translation(Vec3::new(0.0, 4.0, 3.0)),
                ),
            ],
            ..Model::default()
        };
        let e = StationEyes::of(&model);
        // The fitted offset from the conning-deck dummy (identity rotation here).
        let bridge = e.bridge.unwrap().position - BRIDGE_EYE_FIT;
        assert!(bridge.distance(Vec3::new(0.2, 5.5, -2.1)) < 1e-5);
        assert_eq!(e.bridge.unwrap().yaw, 0.0);
        assert_eq!(e.deck_gun.unwrap().position, Vec3::new(0.8, 2.9, -6.0));
        assert!(e.deck_sight.is_some());
        let flak: Vec<&FlakEye> = e.flak_eyes().collect();
        assert_eq!(flak.len(), 2);
        assert_eq!((flak[0].seat, flak[0].heavy), (FlakSeat::Main, true));
        assert_eq!((flak[1].seat, flak[1].heavy), (FlakSeat::A01, false));
        // The A01 gun rests looking aft.
        assert!((flak[1].eye.yaw - std::f64::consts::PI).abs() < 1e-5);
        assert_eq!(e.flak_index(FlakSeat::A01), Some(1));
        assert_eq!(e.flak_at(3).map(|f| f.seat), Some(FlakSeat::A01));
        assert_eq!(FlakSeat::A01.title(), 3710);
    }

    #[test]
    fn plain_camera_dummies_take_the_gun_above_them() {
        // A deck gun whose dummies are plain `DMY_Camera` / `DMY_ZoomCamera` under its body.
        let model = Model {
            nodes: vec![
                node("Boat", None),
                node("cfg#M01_Boat", Some(0)),
                node("88mm_UDeck_Gun_High", Some(1)),
                node("<DG_Body>88", Some(2)),
                node("DMY_Camera", Some(3)),
                node("DMY_ZoomCamera", Some(3)),
                node("DMY_Camera", Some(0)),
            ],
            mount_points: vec![
                mount("DMY_Camera", 4, Mat4::from_translation(Vec3::Y)),
                mount("DMY_ZoomCamera", 5, Mat4::IDENTITY),
                // A plain camera on no gun is no station.
                mount("DMY_Camera", 6, Mat4::IDENTITY),
            ],
            ..Model::default()
        };
        let e = StationEyes::of(&model);
        assert_eq!(e.deck_gun.map(|d| (d.node, d.position)), Some((4, Vec3::Y)));
        assert_eq!(e.deck_sight.map(|d| d.node), Some(5));
        assert_eq!(e.flak_eyes().count(), 0);
    }

    #[test]
    fn camera_fields_and_limits() {
        let c = STOCK_CAMERAS.deck_gun;
        // 75° across a 4:3 screen: about 59.8° high.
        assert!((f64::from(c.fov_y(1.0)).to_degrees() - 59.8).abs() < 0.1);
        assert!(c.fov_y(4.0) < c.fov_y(2.0));
        assert_eq!(c.zoom(7), 4.0);
        assert!((c.clamp_pitch(-1.0) - (-10f64).to_radians()).abs() < 1e-12);
    }
}
