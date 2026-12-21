//! The surfaced stations' eyes: the bridge (F4), the deck gun (F10) and the flak guns
//! (F11), from the data (`documentation/game/controls-stations.md`, "Deck stations").
//!
//! - **Where**: the camera dummies of the boat's assembled model. The conning tower's
//!   `…conning_deck…` dummy carries the bridge cameras (library cameras 5 and 6), the guns'
//!   `DMY_…_Camera` / `…_ZoomCamera` dummies the gun cameras (deck gun 7 and its sight 17,
//!   flak 9–11; `data/Library/GUNS_SUB.cam`). They ride with the hull.
//! - **How**: the library cameras of `data/Library/Cameras.dat` (field angle, zoom levels,
//!   elevation limits, near plane, pendulums), read per data set ([`read_cameras`]); the
//!   stock values are the fallback.
//! - **Sway and jolts**: a camera chain's two pendulums ([`CameraSway`]): the mechanical
//!   pendulum (`MechShocksPendulum`), which the mount's motion and gravity swing, and the
//!   shock pendulum (`ShocksCollision`), which blasts and collisions kick
//!   ([`SwayState`]: pitch and roll only, steps of at most [`MAX_STEP`]).
//! - **Which flak gun**: the mount the gun hangs on: `cfg#A01…` (title "SECONDARY FLAK GUN",
//!   string 3710, library camera 10), `cfg#A02…` (3711, camera 11), any other (the heavy
//!   flak positions: "FLAK GUN", 3709). F11 cycles through them.

use std::borrow::Cow;
use std::f64::consts::TAU;

use glam::{DQuat, DVec3, Vec3};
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

/// Most flak eyes kept per boat (the stock towers have up to three heavy or two light
/// positions).
pub const MAX_FLAK: usize = 4;

/// The surfaced stations' eyes of a boat model.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StationEyes {
    /// The bridge: the tower's conning-deck dummy itself (where a model has two, as the
    /// type II hulls' deck socket under their tower's, the higher: the tower's floor is
    /// above the hull's). The data agrees: the watch officer's "turn to the captain" clip
    /// (`UO_cs_c`) faces this point from his socket within a few degrees, and the UZO
    /// stands straight ahead of it, as in the original's bridge view
    /// (`notes/content/presentation/interior-and-crew.md`, "Bridge watch").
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
                let eye = StationEye::from_transform(m.transform, m.node);
                if eyes.bridge.is_none_or(|b| eye.position.y > b.position.y) {
                    eyes.bridge = Some(eye);
                }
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
#[derive(Debug, Clone, PartialEq)]
pub struct StationCamera {
    /// `CameraParams.AngularAngle` (degrees; the horizontal field at 4:3, unlike the rooms'
    /// vertical one: the original's unzoomed bridge and deck gun frames match this reading,
    /// `notes/formats/interior.md`, "Cameras"; Likely).
    pub field_deg: f64,
    /// `Optical.ZoomLevels` (1 = no optic).
    pub zoom_levels: Cow<'static, [f32]>,
    /// Elevation limits (degrees; `RestrictedRotation.Elevation` or the pitch
    /// `AxisRotation`).
    pub pitch_deg: (f64, f64),
    /// Near plane (`CameraParams.ClipDistance`, metres).
    pub near: f32,
    /// The chain's pendulums.
    pub sway: CameraSway,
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

/// The surfaced stations' library cameras of a data set (read once per data set,
/// [`read_cameras`]; each view holds the set of its data, the game's `opensh::view::View::cameras`).
#[derive(Debug, Clone, PartialEq)]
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

/// The stock values (`data/Library/Cameras.dat`, decoded 2026-12-12; the pendulums as the
/// stock, OAE and GWX libraries all carry them).
pub const STOCK_CAMERAS: StationCameras = StationCameras {
    bridge: StationCamera {
        field_deg: 75.0,
        zoom_levels: Cow::Borrowed(&[1.0]),
        pitch_deg: (-30.0, 90.0),
        near: 0.1,
        sway: CameraSway::NONE,
    },
    deck_gun: StationCamera {
        field_deg: 75.0,
        zoom_levels: Cow::Borrowed(&[1.0, 2.0, 4.0]),
        pitch_deg: (-10.0, 70.0),
        near: 0.1,
        sway: CameraSway::shock(Pendulum::new(50.0, 0.9, 45.0, 0.2)),
    },
    deck_sight: StationCamera {
        field_deg: 75.0,
        zoom_levels: Cow::Borrowed(&[1.0, 2.0, 4.0]),
        pitch_deg: (-10.0, 70.0),
        near: 0.1,
        sway: CameraSway::shock(Pendulum::new(50.0, 0.9, 45.0, 0.2)),
    },
    flak: StationCamera {
        field_deg: 75.0,
        zoom_levels: Cow::Borrowed(&[1.0, 2.0]),
        pitch_deg: (-10.0, 60.0),
        near: 0.1,
        sway: CameraSway::shock(Pendulum::new(35.0, 0.95, 15.0, 0.2)),
    },
    heavy_flak: StationCamera {
        field_deg: 75.0,
        zoom_levels: Cow::Borrowed(&[1.0, 2.0, 4.0]),
        pitch_deg: (-10.0, 70.0),
        near: 0.1,
        sway: CameraSway::shock(Pendulum::new(45.0, 1.0, 45.0, 0.03)),
    },
    ship: StationCamera {
        field_deg: 75.0,
        zoom_levels: Cow::Borrowed(&[1.0]),
        pitch_deg: (-90.0, 90.0),
        near: 0.1,
        sway: CameraSway::NONE,
    },
};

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
    let (mut mech, mut shock) = (None, None);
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
                "MechShocksPendulum" => {
                    mech = mech.or_else(|| Pendulum::read(&t, "CMechPendulum.CElasticPendulum"));
                }
                "ShocksCollision" => {
                    shock = shock.or_else(|| Pendulum::read(&t, "CElasticPendulum"))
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
        cam.zoom_levels = z.into();
    }
    if let Some(p) = pitch {
        cam.pitch_deg = p;
    }
    if let Some(n) = near {
        cam.near = n;
    }
    // The chain was read: a pendulum it lacks is absent.
    cam.sway = CameraSway { mech, shock };
}

/// The pendulums of the library camera chain `name` (any camera: a room's as well as a
/// station's); `None` when the library has no such chain.
pub fn library_sway(scene: &Scene, name: &str) -> Option<CameraSway> {
    scene.node_by_name(name)?;
    let mut cam = STOCK_CAMERAS.ship.clone();
    apply_library(scene, name, &mut cam);
    Some(cam.sway)
}

/// The pendulums of a room's camera from the camera library: the chain of the eye named
/// `eye` (`opensh_assets::interior::Eye::name`, the dummy's name without `_Dummy_Cam_`); a
/// chain without a shock pendulum borrows the deck gun's (*ours*, as the stations do:
/// [`StationCameras`]). [`CameraSway::NONE`] when the library is unreadable; only the deck
/// gun's shock pendulum when it has no such chain.
pub fn room_sway(vfs: &Vfs, eye: &str) -> CameraSway {
    let Some(scene) = vfs
        .read(opensh_assets::interior::CAMERA_LIBRARY)
        .ok()
        .and_then(|b| Scene::parse(&b).ok())
    else {
        return CameraSway::NONE;
    };
    let own = ["_Dummy_Cam_", "Dummy_Cam_"]
        .iter()
        .find_map(|prefix| library_sway(&scene, &format!("{prefix}{eye}")))
        .unwrap_or(CameraSway::NONE);
    let gun = library_sway(&scene, "_Dummy_Cam_DeckGun").and_then(|s| s.shock);
    CameraSway {
        mech: own.mech,
        shock: own.shock.or(gun),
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

/// Gravity in the pendulums' spring (m/s²): the spring is `Elasticity` × g (*reference*).
pub const G: f64 = 9.81;
/// The longest pendulum step (s; *reference*): a frame's time is cut into steps no longer.
pub const MAX_STEP: f64 = 1.0 / 30.0;
/// A push acts over one step of this length: a push `p` adds `p × PUSH_SECONDS` rad/s to
/// the swing's rate (*our reading*: the pushes' sizes are the reference's, their unit is
/// not given).
pub const PUSH_SECONDS: f64 = MAX_STEP;
/// The shock pendulum's push: `impact × Coef × SHOCK_PUSH_SHARE`, at most
/// [`SHOCK_PUSH_MAX`] (*reference*).
pub const SHOCK_PUSH_SHARE: f64 = 0.2;
/// The shock pendulum's largest push (*reference*).
pub const SHOCK_PUSH_MAX: f64 = 50.0;
/// The mechanical pendulum's largest push (*reference*).
pub const MECH_PUSH_MAX: f64 = 7.0;
/// A collision's push on the mechanical pendulum: `max(MECH_NEAR / distance, 1) ×
/// strength` (*reference*).
pub const MECH_NEAR: f64 = 0.1;
/// A hit pushes the mechanical pendulum only above this energy (*reference*).
pub const MECH_HIT_FLOOR: f64 = 10_000.0;
/// A hit's push on the mechanical pendulum per unit of energy (*reference*).
pub const MECH_HIT_SCALE: f64 = 1e-5;
/// Frames further apart than this (seconds of shown time) start the swing again at rest
/// (*ours*: a load, a jump of the clock, high time compression).
pub const MAX_FRAME: f64 = 0.25;
/// Jolts waiting to be felt, at most (*ours*).
const MAX_PENDING: usize = 32;

/// One pendulum of a camera chain (*data*: `CElasticPendulum` `Elasticity`, `Dumper` and
/// `MaxAngle`, and the controller's `Coef`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pendulum {
    /// `Elasticity`: the spring in units of g.
    pub elasticity: f64,
    /// `Dumper`: the damping ratio.
    pub dumper: f64,
    /// `MaxAngle` (degrees): the swing's limit either way.
    pub max_angle_deg: f64,
    /// `Coef`: the share of an impact that pushes it.
    pub coef: f64,
}

impl Pendulum {
    /// A pendulum of the given data values.
    pub const fn new(elasticity: f64, dumper: f64, max_angle_deg: f64, coef: f64) -> Self {
        Self {
            elasticity,
            dumper,
            max_angle_deg,
            coef,
        }
    }

    /// The pendulum under `at` (`CMechPendulum.CElasticPendulum` or `CElasticPendulum`) of a
    /// controller; `None` without a spring (nothing would bring the camera back; *ours*).
    fn read(t: &PropertyTree, at: &str) -> Option<Self> {
        let n = |key: &str| t.number(&format!("{at}.{key}"));
        let p = Self::new(
            n("Elasticity")?,
            n("Dumper").unwrap_or(0.0),
            n("MaxAngle").unwrap_or(0.0),
            t.number("Coef").unwrap_or(0.0),
        );
        (p.elasticity > 0.0).then_some(p)
    }

    /// The spring (1/s²): `Elasticity` × g (*reference*).
    pub fn spring(&self) -> f64 {
        self.elasticity.max(0.0) * G
    }

    /// The damping (1/s): 2 √spring × `Dumper` (*reference*).
    pub fn damping(&self) -> f64 {
        2.0 * self.spring().sqrt() * self.dumper.max(0.0)
    }

    /// The swing's limit (radians).
    pub fn max_angle(&self) -> f64 {
        self.max_angle_deg.max(0.0).to_radians()
    }

    /// The undamped period (s).
    pub fn period(&self) -> f64 {
        TAU / self.spring().sqrt().max(1e-9)
    }

    /// The push a blast or a collision of `impact` gives this pendulum as a shock pendulum:
    /// `min(impact × Coef × 0.2, 50)` (*reference*).
    pub fn shock_push(&self, impact: f64) -> f64 {
        (impact.max(0.0) * self.coef * SHOCK_PUSH_SHARE).min(SHOCK_PUSH_MAX)
    }
}

/// A collision's push on a mechanical pendulum: `min(max(0.1 / distance, 1) × strength, 7)`
/// (*reference*), `distance` from the contact (m).
pub fn collision_push(strength: f64, distance: f64) -> f64 {
    let near = (MECH_NEAR / distance.max(1e-3)).max(1.0);
    (near * strength.max(0.0)).min(MECH_PUSH_MAX)
}

/// A hit's push on a mechanical pendulum: `min(energy × 1e-5, 7)` above an energy of 10,000,
/// none below (*reference*).
pub fn hit_push(energy: f64) -> f64 {
    if energy > MECH_HIT_FLOOR {
        (energy * MECH_HIT_SCALE).min(MECH_PUSH_MAX)
    } else {
        0.0
    }
}

/// A camera chain's pendulums (`documentation/game/rendering.md`, "Cameras").
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CameraSway {
    /// The mechanical pendulum (`MechShocksPendulum`): gravity and the mount's acceleration
    /// swing it, collisions and hits push it. Without it the camera rides rigidly with the
    /// hull.
    pub mech: Option<Pendulum>,
    /// The shock pendulum (`ShocksCollision`): blasts and collisions push it.
    pub shock: Option<Pendulum>,
}

impl CameraSway {
    /// No pendulum.
    pub const NONE: Self = Self {
        mech: None,
        shock: None,
    };

    /// A shock pendulum alone.
    pub const fn shock(p: Pendulum) -> Self {
        Self {
            mech: None,
            shock: Some(p),
        }
    }
}

/// One pendulum's swing about the hull's axes: pitch (bow up) and roll (starboard down) in
/// radians, and their rates (rad/s).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Swing {
    /// Pitch and roll.
    pub angle: [f64; 2],
    /// Their rates.
    pub rate: [f64; 2],
}

impl Swing {
    /// Swings for `dt` seconds towards `rest` (pitch, roll) with the spring scaled by
    /// `drive` (0..1): steps of at most [`MAX_STEP`] (finer for a spring that needs it), the
    /// spring taken explicitly and the damping implicitly (stable at any damping), each angle
    /// held at ±`MaxAngle` (the rate stops there).
    pub fn advance(&mut self, p: &Pendulum, rest: [f64; 2], drive: f64, dt: f64) {
        if !(dt.is_finite() && dt > 0.0) {
            return;
        }
        let k = p.spring() * drive.clamp(0.0, 1.0);
        let c = p.damping();
        let limit = p.max_angle();
        let longest = MAX_STEP.min(1.0 / p.spring().sqrt().max(1e-9));
        let n = (dt / longest).ceil().clamp(1.0, 100_000.0) as usize;
        let h = dt / n as f64;
        for _ in 0..n {
            for ((angle, rate), rest) in self.angle.iter_mut().zip(&mut self.rate).zip(rest) {
                let r = (*rate + h * k * (rest - *angle)) / (1.0 + h * c);
                let a = *angle + h * r;
                if a.abs() > limit {
                    *angle = a.clamp(-limit, limit);
                    *rate = 0.0;
                } else {
                    *angle = a;
                    *rate = r;
                }
            }
        }
    }

    /// A push of size `push` along `dir` (pitch, roll shares).
    pub fn push(&mut self, dir: [f64; 2], push: f64) {
        for (rate, d) in self.rate.iter_mut().zip(dir) {
            *rate += d * push * PUSH_SECONDS;
        }
    }
}

/// The rest (pitch, roll) of a mechanical pendulum pulled by `force` (the hull's frame: the
/// up axis plus the mount's motion over g, capped at length 1, *reference*; the motion taken
/// as the mount's acceleration, *our reading*), and the share of its spring that pull gives
/// (its length, at most 1).
pub fn rest_angles(force: DVec3) -> ([f64; 2], f64) {
    let len = force.length();
    if len.is_nan() || len <= 1e-9 {
        return ([0.0; 2], 0.0);
    }
    let f = force / len;
    ([f.z.atan2(f.y), f.x.clamp(-1.0, 1.0).asin()], len.min(1.0))
}

/// What jolts a camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JoltKind {
    /// A blast whose effective charge at the boat is `impact`.
    Blast {
        /// The impact.
        impact: f64,
    },
    /// A collision of the boat with closing speed `strength` (m/s).
    Collision {
        /// The strength.
        strength: f64,
    },
}

/// A blast or a collision the camera feels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Jolt {
    /// When (simulation seconds).
    pub at: f64,
    /// Where it came from (mission frame).
    pub from: DVec3,
    /// What.
    pub kind: JoltKind,
}

/// The camera's mount at one moment of shown time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mount {
    /// Shown simulation time (s).
    pub at: f64,
    /// The mount's place (mission frame).
    pub position: DVec3,
    /// The hull's rotation (model to mission frame).
    pub hull: DQuat,
}

/// A camera's pendulums in motion: a function of the mount's track, the jolts and the
/// time steps alone ([`SwayState::advance`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SwayState {
    /// The mechanical pendulum's swing under gravity and the mount's motion.
    hull: Swing,
    /// The mechanical pendulum's swing from pushes (apart, so a stabilised view keeps it).
    kick: Swing,
    /// The shock pendulum's swing.
    shock: Swing,
    /// The mount's last places (time, mission frame), newest last.
    track: Vec<(f64, DVec3)>,
    /// Shown time of the last step.
    last: Option<f64>,
    /// Jolts not yet felt.
    pending: Vec<Jolt>,
}

impl SwayState {
    /// A jolt to be felt once the shown time reaches it.
    pub fn jolt(&mut self, j: Jolt) {
        if self.pending.len() >= MAX_PENDING {
            self.pending.remove(0);
        }
        self.pending.push(j);
    }

    /// Forgets the swing (another camera): the next step starts at rest. Waiting jolts stay.
    pub fn restart(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        *self = Self {
            pending,
            ..Self::default()
        };
    }

    /// Moves the pendulums of a camera with `sway` to the mount's moment: the jolts due by
    /// then push, gravity and the mount's acceleration pull the mechanical pendulum. A step
    /// back in time or longer than [`MAX_FRAME`] starts again at rest; no time passed, no
    /// change.
    pub fn advance(&mut self, sway: &CameraSway, mount: &Mount) {
        let dt = self.last.map_or(f64::INFINITY, |t| mount.at - t);
        if !(0.0..=MAX_FRAME).contains(&dt) {
            self.settle(sway, mount);
            return;
        }
        if dt <= 0.0 {
            return;
        }
        let accel = self.follow(mount);
        let to_hull = mount.hull.inverse();
        let (rest, drive) = rest_angles(to_hull * DVec3::Y + to_hull * accel / G);
        let (due, later): (Vec<Jolt>, Vec<Jolt>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|j| j.at <= mount.at);
        self.pending = later;
        for j in &due {
            self.feel(sway, mount, j);
        }
        match sway.mech {
            Some(m) => {
                self.hull.advance(&m, rest, drive, dt);
                self.kick.advance(&m, [0.0; 2], 1.0, dt);
            }
            None => {
                self.hull = Swing::default();
                self.kick = Swing::default();
            }
        }
        match sway.shock {
            Some(s) => self.shock.advance(&s, [0.0; 2], 1.0, dt),
            None => self.shock = Swing::default(),
        }
        self.last = Some(mount.at);
    }

    /// The swing the hull's motion gives (pitch, roll; radians about the hull's axes): none
    /// for a camera without a mechanical pendulum, which rides rigidly with the hull.
    pub fn hull_swing(&self) -> [f64; 2] {
        self.hull.angle
    }

    /// The swing the jolts give (both pendulums' pushes).
    pub fn kick_swing(&self) -> [f64; 2] {
        [
            self.kick.angle[0] + self.shock.angle[0],
            self.kick.angle[1] + self.shock.angle[1],
        ]
    }

    /// The jolts waiting.
    pub fn pending(&self) -> &[Jolt] {
        &self.pending
    }

    /// Starts at rest at the mount's moment: the mechanical pendulum hanging plumb (its rest
    /// under gravity alone), no kicks, the jolts before it dropped.
    fn settle(&mut self, sway: &CameraSway, mount: &Mount) {
        let (rest, _) = rest_angles(mount.hull.inverse() * DVec3::Y);
        self.hull = match sway.mech {
            Some(m) => {
                let limit = m.max_angle();
                Swing {
                    angle: rest.map(|a| a.clamp(-limit, limit)),
                    rate: [0.0; 2],
                }
            }
            None => Swing::default(),
        };
        self.kick = Swing::default();
        self.shock = Swing::default();
        self.track = vec![(mount.at, mount.position)];
        self.pending.retain(|j| j.at > mount.at);
        self.last = Some(mount.at);
    }

    /// Adds the mount's place to its track; its acceleration (mission frame, m/s²) from the
    /// last three places (zero until there are three).
    fn follow(&mut self, mount: &Mount) -> DVec3 {
        let accel = match self.track.as_slice() {
            [(t0, p0), (t1, p1)] if t1 > t0 && mount.at > *t1 => {
                let v1 = (*p1 - *p0) / (t1 - t0);
                let v2 = (mount.position - *p1) / (mount.at - t1);
                (v2 - v1) / (0.5 * (mount.at - t0))
            }
            _ => DVec3::ZERO,
        };
        self.track.push((mount.at, mount.position));
        if self.track.len() > 2 {
            self.track.remove(0);
        }
        accel
    }

    /// A jolt's pushes, away from where it came from (the hull's frame).
    fn feel(&mut self, sway: &CameraSway, mount: &Mount, j: &Jolt) {
        let away = mount.hull.inverse() * (mount.position - j.from);
        let distance = away.length();
        let dir = if distance > 1e-6 {
            let u = away / distance;
            [-u.z, -u.x]
        } else {
            [0.0; 2]
        };
        let (impact, mech) = match j.kind {
            JoltKind::Blast { impact } => (impact, hit_push(impact)),
            JoltKind::Collision { strength } => (strength, collision_push(strength, distance)),
        };
        if let Some(s) = sway.shock {
            self.shock.push(dir, s.shock_push(impact));
        }
        if sway.mech.is_some() {
            self.kick.push(dir, mech);
        }
    }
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
                node("Dummy_Boat_conning_deck", Some(0)),
            ],
            mount_points: vec![
                // The hull's socket for the tower (type II), below the tower's own deck.
                mount(
                    "Dummy_Boat_conning_deck",
                    8,
                    Mat4::from_translation(Vec3::new(0.2, 1.4, -1.4)),
                ),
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
        // At the tower's conning-deck dummy, not the hull's lower one.
        let bridge = e.bridge.unwrap().position;
        assert!(bridge.distance(Vec3::new(0.2, 5.5, -2.1)) < 1e-5);
        assert_eq!(e.bridge.unwrap().node, 1);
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
    fn pendulums_read_from_their_controllers() {
        use opensh_formats::controllers::Property;
        let prop = |name: &str, value: Value| Property {
            name: name.into(),
            value,
        };
        let elastic = |e: f32| {
            Value::Struct(vec![
                prop("Elasticity", Value::Float(e)),
                prop("Dumper", Value::Float(0.7)),
                prop("MaxAngle", Value::Float(45.0)),
            ])
        };
        let tree = |properties| PropertyTree {
            class: String::new(),
            properties,
            diagnostics: Vec::new(),
        };
        let mech = tree(vec![
            prop(
                "CMechPendulum",
                Value::Struct(vec![prop("CElasticPendulum", elastic(1.0))]),
            ),
            prop("Coef", Value::Float(0.5)),
        ]);
        let p = Pendulum::read(&mech, "CMechPendulum.CElasticPendulum").unwrap();
        assert_eq!(p, Pendulum::new(1.0, 0.699_999_988_079_071, 45.0, 0.5));
        assert!((p.spring() - 9.81).abs() < 1e-12);
        // No spring: no pendulum.
        let slack = tree(vec![prop("CElasticPendulum", elastic(0.0))]);
        assert_eq!(Pendulum::read(&slack, "CElasticPendulum"), None);
        // The stock gun cameras carry a shock pendulum, the bridge none.
        assert!(STOCK_CAMERAS.deck_gun.sway.shock.is_some());
        assert_eq!(STOCK_CAMERAS.bridge.sway, CameraSway::NONE);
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
