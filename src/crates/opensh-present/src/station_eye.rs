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
//! - **Turning, lens and free movement** ([`TurnLimits`], [`CameraEffects`], [`FreeCaps`]):
//!   each chain's `RestrictedRotation` (or what its `FollowParent` follows), `CameraEffects`
//!   and `FreeMove` caps.

use std::borrow::Cow;
use std::f64::consts::TAU;

use glam::Vec3;
use opensh_assets::model::Model;
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

mod camera_rules;
mod chain;
mod sway;
pub use camera_rules::*;
use chain::{BLUR_EFFECT_FILE, Chain, blur_effect_px};
pub use sway::*;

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
    /// How it turns relative to the unit it rides (`RestrictedRotation`, else
    /// [`TurnLimits::following`] its `FollowParent`).
    pub turn: TurnLimits,
    /// The chain's lens effects (`CameraEffects`); `None`: no drops or dip blur.
    pub effects: Option<CameraEffects>,
    /// A `SphericalMove` orbit's keyed turn rate (radians per second,
    /// [`spherical_turn_rate`]); `None` without one.
    pub turn_rate: Option<f64>,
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
    /// The optics' lens effects (their other values are the optic set's,
    /// `opensh_hud::periscope::OpticSet`).
    pub optic_effects: OpticEffects,
    /// The external free camera (`_Dummy_Cam_FreeCamera`).
    pub free: FreeCamera,
    /// The main blur effect at full strength as a blur radius (pixels), which a camera's dip
    /// blur reaches: 2^`MaxBlurMipMap` of `data/Cfg/Effects.cfg [BlurEffect]` (*data*: 4 in
    /// every set, so 16 px; the reading as a radius is *ours*, as the event camera's impact
    /// blur); 0 without the record.
    pub blur_px: f32,
}

/// The optics' lens effects (`CameraEffects` of their library cameras, *data*).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OpticEffects {
    /// The attack periscope (`_Dummy_Cam_Periscope`).
    pub periscope: Option<CameraEffects>,
    /// The observation periscope (`_Dummy_Cam_Obs_Periscope`).
    pub obs_periscope: Option<CameraEffects>,
    /// The UZO (`_Dummy_Cam_UZO`).
    pub uzo: Option<CameraEffects>,
    /// The bridge binoculars (`_Dummy_Cam_Binocular`).
    pub binocular: Option<CameraEffects>,
}

/// The external free camera's data (`_Dummy_Cam_FreeCamera`): only the caps and the lens are
/// read; its speeds, inertias and bank wait on its key-input path
/// (`documentation/game/controls.md`, "Free camera").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreeCamera {
    /// Its `FreeMove` caps.
    pub caps: FreeCaps,
    /// Its `CameraEffects` (GWX's only).
    pub effects: Option<CameraEffects>,
}

/// The stock periscopes' lens (`CameraEffects` of both, *data*).
const STOCK_PERISCOPE_LENS: CameraEffects = CameraEffects {
    drops_s: 4.0,
    blur_s: 3.0,
    radius_m: 0.3,
};

/// A stock gun camera's turning (`RestrictedRotation`, *data*: all round, `Tight` as given).
const fn gun_turn(tight: bool) -> TurnLimits {
    TurnLimits {
        azimuth_deg: (-180.0, 180.0),
        tight,
        targetable: false,
    }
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
        turn: TurnLimits::FREE,
        effects: None,
        turn_rate: None,
    },
    deck_gun: StationCamera {
        field_deg: 75.0,
        zoom_levels: Cow::Borrowed(&[1.0, 2.0, 4.0]),
        pitch_deg: (-10.0, 70.0),
        near: 0.1,
        sway: CameraSway::shock(Pendulum::new(50.0, 0.9, 45.0, 0.2)),
        turn: gun_turn(false),
        effects: None,
        turn_rate: None,
    },
    deck_sight: StationCamera {
        field_deg: 75.0,
        zoom_levels: Cow::Borrowed(&[1.0, 2.0, 4.0]),
        pitch_deg: (-10.0, 70.0),
        near: 0.1,
        sway: CameraSway::shock(Pendulum::new(50.0, 0.9, 45.0, 0.2)),
        turn: TurnLimits::FREE,
        effects: None,
        turn_rate: None,
    },
    flak: StationCamera {
        field_deg: 75.0,
        zoom_levels: Cow::Borrowed(&[1.0, 2.0]),
        pitch_deg: (-10.0, 60.0),
        near: 0.1,
        sway: CameraSway::shock(Pendulum::new(35.0, 0.95, 15.0, 0.2)),
        turn: gun_turn(true),
        effects: None,
        turn_rate: None,
    },
    heavy_flak: StationCamera {
        field_deg: 75.0,
        zoom_levels: Cow::Borrowed(&[1.0, 2.0, 4.0]),
        pitch_deg: (-10.0, 70.0),
        near: 0.1,
        sway: CameraSway::shock(Pendulum::new(45.0, 1.0, 45.0, 0.03)),
        turn: gun_turn(true),
        effects: None,
        turn_rate: None,
    },
    ship: StationCamera {
        field_deg: 75.0,
        zoom_levels: Cow::Borrowed(&[1.0]),
        pitch_deg: (-90.0, 90.0),
        near: 0.1,
        sway: CameraSway::NONE,
        // `FollowParent` `Rotation` 0, 1, 0: the heading only, a level horizon.
        turn: TurnLimits::FREE,
        effects: None,
        // `SphericalMove` `FreeMove.RotationSpeed` 120°/s.
        turn_rate: Some(120.0 * std::f64::consts::PI / 180.0),
    },
    optic_effects: OpticEffects {
        periscope: Some(STOCK_PERISCOPE_LENS),
        obs_periscope: Some(STOCK_PERISCOPE_LENS),
        uzo: None,
        binocular: None,
    },
    free: FreeCamera {
        // `FreeMove` `MaxAngle` 89, `MaxHeight` 70 (700 m).
        caps: FreeCaps {
            max_angle_deg: 89.0,
            max_height_m: 700.0,
        },
        effects: None,
    },
    blur_px: 16.0,
};

/// The surfaced stations' cameras of the data set's camera library, each over its stock
/// value; the stock values where the library lacks them. The optics' and the free camera's
/// lens and caps come from their chains, the dip blur's strength from `Effects.cfg`.
pub fn read_cameras(vfs: &Vfs) -> StationCameras {
    let mut set = STOCK_CAMERAS;
    if let Some(px) = vfs.read(BLUR_EFFECT_FILE).ok().map(|b| blur_effect_px(&b)) {
        set.blur_px = px;
    }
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
        if let Some(chain) = Chain::read(&scene, name) {
            chain.apply(cam);
        }
        tracing::debug!("station camera {name}: {cam:?}");
    }
    let o = &mut set.optic_effects;
    for (name, lens) in [
        ("_Dummy_Cam_Periscope", &mut o.periscope),
        ("_Dummy_Cam_Obs_Periscope", &mut o.obs_periscope),
        ("_Dummy_Cam_UZO", &mut o.uzo),
        ("_Dummy_Cam_Binocular", &mut o.binocular),
    ] {
        if let Some(chain) = Chain::read(&scene, name) {
            *lens = chain.effects;
        }
    }
    if let Some(chain) = Chain::read(&scene, "_Dummy_Cam_FreeCamera") {
        set.free.effects = chain.effects;
        if let Some(caps) = chain.free_caps {
            set.free.caps = caps;
        }
    }
    tracing::debug!(
        "lens and free camera: {:?} {:?}",
        set.optic_effects,
        set.free
    );
    set
}

/// The pendulums of the library camera chain `name` (any camera: a room's as well as a
/// station's); `None` when the library has no such chain.
pub fn library_sway(scene: &Scene, name: &str) -> Option<CameraSway> {
    Chain::read(scene, name).map(|c| CameraSway {
        mech: c.mech,
        shock: c.shock,
    })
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
        use opensh_formats::controllers::{Property, PropertyTree, Value};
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
