//! Clicking the clickable objects of the boat's rooms (`.cam` `Focusable3DObj`,
//! `notes/formats/cam.md`, "Rooms"): what each object's command leads to (a station, another
//! eye point of the rooms, an officer's orders, or the command itself as its key gives it),
//! the objects active at the eye shown, and the pick by a ray from the room's camera through
//! the mouse. Hovering shows the data's highlight cursor as on the bridge
//! ([`crate::bridge_pick`]) and the object's tooltip (also over the objects with a tooltip
//! only, the gauges); a click acts.
//! `documentation/game/interiors.md`, "Clickable objects".
//!
//! Picking reads the camera; it changes nothing but by the click's own command.

use glam::{Mat4, Vec3};
use opensh_assets::Focusable;
use opensh_assets::interior::{Clickable, HullAttitude, Interior};
use opensh_render::{Aabb, Camera};
use opensh_ui::hud::{Officer, Station};

/// What a click on a clickable object does.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Target {
    /// Switches to a station.
    Station(Station),
    /// Moves to a fixed eye point of the boat's rooms, by its camera library index (the
    /// command room's aft spot 4, the conning tower 15 and its periscope 16, the captain's
    /// bunk 24).
    Camera(i32),
    /// Opens an officer's orders (as a click on his portrait does).
    Officer(Officer),
    /// Gives a command of the key table as its key does (`crate::keymap::command_resolved`;
    /// the lower-case command name): the TDC auto-update switch, the echo sounder's depth
    /// under the keel, the firing lever, the periscope's up and down, the radio room's radar
    /// and sonar switches.
    Command(String),
    /// Opens the recognition manual (the type 2 conning tower's book; `N` toggles it).
    RecognitionManual,
    /// Opens or closes this tube's outer door (`Toggle_open_close_torpedo_tube`, the tube
    /// its `Param`; tooltip 1845 "OPEN/CLOSE TUBE").
    TubeDoor(u8),
    /// A part of the sound station the player turns by dragging it (a `.sim` dial with a
    /// command: the bearing dial `Rotate hydrophone`, its hand wheel `Sonar_rotate`, the
    /// knob `Change_hydrophone_volume`; `crate::hydrophone`). A click alone does nothing.
    Hydrophone(crate::hydrophone::Grip),
}

/// What the mouse is over: what a click does (`None`: an object with a tooltip only, a
/// gauge) and the object's tooltip (a string id of `Menu/<lang>_menu.txt`; 0: none).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Hover {
    /// What a click does.
    pub target: Option<Target>,
    /// The tooltip's string id (0: none).
    pub tooltip: u32,
}

/// The library camera of the conning tower's main eye.
pub const CAMERA_CONNING_TOWER: i32 = 15;
/// The library camera at the conning tower's attack periscope.
pub const CAMERA_CONNING_PERISCOPE: i32 = 16;
/// The library camera of the command room's aft spot.
pub const CAMERA_INTERIOR_AFT: i32 = 4;
/// The library camera at the captain's bunk.
pub const CAMERA_CAPTAINS_BED: i32 = 24;
/// The library cameras of the radio room's eyes (its main view, the hydrophone, the radar
/// and the captain's bunk): a click to one is the radio room's station.
pub const RADIO_ROOM_CAMERAS: [i32; 4] = [8, 22, 23, CAMERA_CAPTAINS_BED];

/// The tooltips of the sound station's grips (*ours*: the dials carry none): "HYDROPHONE"
/// on the dial and its wheel (1839, the type 2 room's turning buttons' tooltip), "AMBIENT
/// VOLUME" on the knob (1843).
const GRIP_TOOLTIPS: [(crate::hydrophone::Grip, u32); 2] = [
    (crate::hydrophone::Grip::Bearing, 1839),
    (crate::hydrophone::Grip::Volume, 1843),
];

/// What a clickable object leads to: a tube switch its tube's door (the tube its `Param`),
/// else what its command leads to ([`target_of_command`]).
pub fn target_of(f: &Focusable) -> Option<Target> {
    let name = f.command.trim().to_ascii_lowercase();
    if name.replace(' ', "_") == "toggle_open_close_torpedo_tube" {
        return u8::try_from(f.param).ok().map(Target::TubeDoor);
    }
    target_of_command(&name)
}

/// The fixed eye point of the boat's rooms a command goes to, by its library camera
/// (the command room's aft spot, the conning tower and its periscope, the captain's bunk,
/// the packs' station views; `_` and ` ` alike, any case). The packs' `Radar_view` is not
/// here: its key is the radar page (`crate::keymap`); a click on its object goes to the
/// radar's eye point ([`target_of_command`]).
pub fn eye_point_of_command(command: &str) -> Option<i32> {
    let name = command.trim().to_ascii_lowercase().replace('_', " ");
    Some(match name.as_str() {
        "interior aft camera" => CAMERA_INTERIOR_AFT,
        "conning tower camera" => CAMERA_CONNING_TOWER,
        "conning tower periscope" => CAMERA_CONNING_PERISCOPE,
        "captains bed view" => CAMERA_CAPTAINS_BED,
        // The packs' station views (the library's camera names).
        "navigator view" => 12,
        "weapons officer view" => 13,
        "helmsman view" => 21,
        "hydrophone view" => 22,
        _ => return None,
    })
}

/// What a clickable object's data command leads to (stock and both packs, `_` and ` `
/// alike; the tooltip text of the same object, `Menu/en_menu.txt`, names the same place:
/// `notes/formats/cam.md`, "Rooms"), else the command as its key gives it if the key table
/// implements it (`crate::keymap::command_resolved`). The tube switches need their `Param`
/// ([`target_of`]); the tooltip-only objects give `None`.
pub fn target_of_command(command: &str) -> Option<Target> {
    use Target::{Camera, Officer as O, Station as S};
    let name = command.trim().to_ascii_lowercase();
    if let Some(c) = eye_point_of_command(&name) {
        return Some(Camera(c));
    }
    Some(match name.replace('_', " ").as_str() {
        "uzo camera" => S(Station::Uzo),
        "navigation map" => S(Station::NavigationMap),
        "attack map" => S(Station::AttackMap),
        "crew control" => S(Station::Crew),
        "captain log" | "captains log" => S(Station::CaptainsLog),
        "obs periscope camera" => S(Station::ObsPeriscope),
        "periscope camera" => S(Station::AttackPeriscope),
        "conning deck camera" => S(Station::Bridge),
        "interior fore camera" => S(Station::CommandRoom),
        "interior radio camera" => S(Station::RadioRoom),
        "radar view" => Camera(23),
        "recognition manual" => Target::RecognitionManual,
        "maneuver officer" => O(Officer::ChiefEngineer),
        "navigation officer" => O(Officer::Navigator),
        "weapons officer" => O(Officer::Weapons),
        "radio operator" => O(Officer::Radio),
        "sonar operator" => O(Officer::Sonar),
        "watch officer" => O(Officer::Watch),
        _ if crate::keymap::command_resolved(&name).is_some() => Target::Command(name),
        _ => return None,
    })
}

/// The box clicked on an officer: his crew socket is mesh-less (on the floor where he
/// stands, 1.56 m below the stock command room's eye), so a standing man's room round its
/// origin (*ours*): this much to each side (his facing is not used), from the floor to head
/// height.
const FIGURE_HALF_WIDTH: f32 = 0.2;
/// Head height above the socket (metres; *ours*).
const FIGURE_HEIGHT: f32 = 1.8;
/// Boxes a ray meets this close behind the nearest count as at the same depth: the smallest
/// is picked (metres; *ours*).
pub const SAME_DEPTH: f32 = 0.05;

/// A clickable object of a room with a target or a tooltip.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomClick {
    /// What a click does (`None`: a tooltip only).
    pub target: Option<Target>,
    /// The tooltip's string id (0: none).
    pub tooltip: u32,
    /// Room-space bounds at rest.
    pub bounds: Aabb,
    /// The library cameras it is active in (empty: all).
    pub cameras: Vec<i32>,
    /// The box is a man's at a mesh-less socket ([`FIGURE_HEIGHT`], a guess): it never
    /// hides an object of the data behind it.
    pub figure: bool,
}

impl RoomClick {
    /// Whether the object answers at the eye of library camera `camera` (`None`: the free
    /// camera, which is no one's seat: every object answers).
    pub fn active_at(&self, camera: Option<i32>) -> bool {
        match camera {
            Some(c) => self.cameras.is_empty() || self.cameras.contains(&c),
            None => true,
        }
    }
}

/// The clickable object of a room's clickable data with a target or a tooltip, if it has
/// either: its geometry's bounds, or (with a target) a standing man's at a mesh-less
/// socket ([`FIGURE_HEIGHT`]).
pub fn room_click(c: &Clickable) -> Option<RoomClick> {
    let target = target_of(&c.focusable);
    let tooltip = u32::try_from(c.focusable.tooltip).unwrap_or(0);
    let bounds = match (c.bounds, &target) {
        (Some((min, max)), _) => Aabb::new(min, max),
        (None, Some(_)) => {
            let h = Vec3::new(FIGURE_HALF_WIDTH, 0.0, FIGURE_HALF_WIDTH);
            Aabb::new(c.position - h, c.position + h + Vec3::Y * FIGURE_HEIGHT)
        }
        (None, None) => return None,
    };
    if target.is_none() && tooltip == 0 {
        return None;
    }
    Some(RoomClick {
        target,
        tooltip,
        bounds,
        cameras: c.focusable.cameras.clone(),
        figure: c.bounds.is_none(),
    })
}

/// The room's clickable objects that lead somewhere or have a tooltip, then the sound
/// station's grips ([`dial_grips`]).
pub fn room_clicks(room: &Interior) -> Vec<RoomClick> {
    let mut clicks: Vec<RoomClick> = room.clickables.iter().filter_map(room_click).collect();
    clicks.extend(dial_grips(room));
    clicks
}

/// The room's dials the player turns at the sound station (a `.sim` dial with a hydrophone
/// command and geometry), active at the hydrophone's eye point.
pub fn dial_grips(room: &Interior) -> Vec<RoomClick> {
    use crate::hydrophone::{CAMERA_HYDROPHONE, Grip};
    room.dials
        .iter()
        .filter_map(|d| {
            let grip = Grip::of_command(&d.command)?;
            let (min, max) = d.bounds?;
            Some(RoomClick {
                target: Some(Target::Hydrophone(grip)),
                tooltip: GRIP_TOOLTIPS
                    .iter()
                    .find(|(g, _)| *g == grip)
                    .map_or(0, |t| t.1),
                bounds: Aabb::new(min, max),
                cameras: vec![CAMERA_HYDROPHONE],
                figure: false,
            })
        })
        .collect()
}

/// The nearest object with a target active at `eye_camera` (`None`: the free camera) under
/// the mouse, an officer only where no object of the data is (his box is a guess: in the
/// type 2 command room the weapons officer's would hide both chart tables and the log from
/// the main eye), else the nearest with a tooltip only (a gauge never hides a target); a box
/// holding the eye is not seen; of boxes met within [`SAME_DEPTH`] of the nearest, the
/// smallest (the log book lying on the chart table); at `cursor` (window pixels) in a window
/// of `size`, seen by `camera` (world space: the room tilted by `hull` about its origin, as
/// the renderer draws it).
pub fn pick(
    clicks: &[RoomClick],
    camera: &Camera,
    hull: HullAttitude,
    eye_camera: Option<i32>,
    cursor: (f64, f64),
    size: (u32, u32),
) -> Option<Hover> {
    let (ndc_x, ndc_y, aspect) = crate::bridge_pick::cursor_ndc(cursor, size);
    let to_room = Mat4::from_quat(hull.rotation()).inverse();
    let origin = to_room.transform_point3(camera.position);
    let dir = to_room.transform_vector3(camera.ray(ndc_x, ndc_y, aspect));
    let volume = |b: &Aabb| (b.max - b.min).max(Vec3::ZERO).element_product();
    let nearest = |figure: bool, target: bool| {
        let hits: Vec<(f32, &RoomClick)> = clicks
            .iter()
            .filter(|c| {
                c.figure == figure && c.target.is_some() == target && c.active_at(eye_camera)
            })
            .filter_map(|c| {
                c.bounds
                    .ray_hit(origin, dir)
                    .filter(|&t| t > 0.0)
                    .map(|t| (t, c))
            })
            .collect();
        let first = hits.iter().map(|h| h.0).min_by(f32::total_cmp)?;
        hits.into_iter()
            .filter(|h| h.0 <= first + SAME_DEPTH)
            .min_by(|a, b| volume(&a.1.bounds).total_cmp(&volume(&b.1.bounds)))
            .map(|(_, c)| Hover {
                target: c.target.clone(),
                tooltip: c.tooltip,
            })
    };
    nearest(false, true)
        .or_else(|| nearest(true, true))
        .or_else(|| nearest(false, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_assets::Focusable;
    use std::f32::consts::FRAC_PI_2;

    fn clickable(command: &str, cameras: Vec<i32>, bounds: Option<(Vec3, Vec3)>) -> Clickable {
        Clickable {
            focusable: Focusable {
                node: 0,
                command: command.into(),
                tooltip: 0,
                param: 0,
                cameras,
            },
            bounds,
            position: Vec3::new(0.0, -1.0, -3.0),
        }
    }

    fn target(h: Option<Hover>) -> Option<Target> {
        h.and_then(|h| h.target)
    }

    /// The eye at the room's origin looking along −Z.
    fn camera() -> Camera {
        Camera {
            position: Vec3::ZERO,
            rotation: glam::Quat::IDENTITY,
            fov_y: 1.0,
            near: 0.05,
            far: 100.0,
        }
    }

    #[test]
    fn commands_name_their_targets() {
        assert_eq!(
            target_of_command("Navigation_map"),
            Some(Target::Station(Station::NavigationMap))
        );
        assert_eq!(
            target_of_command(" Conning tower camera "),
            Some(Target::Camera(CAMERA_CONNING_TOWER))
        );
        assert_eq!(
            target_of_command("Weapons officer"),
            Some(Target::Officer(Officer::Weapons))
        );
        assert_eq!(
            target_of_command("Navigation_officer"),
            Some(Target::Officer(Officer::Navigator))
        );
        assert_eq!(
            target_of_command("Toggle_TDC_autoupdate"),
            Some(Target::Command("toggle_tdc_autoupdate".into()))
        );
        assert_eq!(
            target_of_command("Toggle_open_close_torpedo_tube"),
            Some(Target::Command("toggle_open_close_torpedo_tube".into()))
        );
        assert_eq!(
            target_of_command("Recognition_manual"),
            Some(Target::RecognitionManual)
        );
        assert_eq!(
            target_of_command("Radar_toggle_sweep_focus"),
            Some(Target::Command("radar_toggle_sweep_focus".into()))
        );
        let mut tube = clickable("Toggle_open_close_torpedo_tube", vec![13], None).focusable;
        tube.param = 4;
        assert_eq!(target_of(&tube), Some(Target::TubeDoor(4)));
        tube.param = -1;
        assert_eq!(target_of(&tube), None);
        // The sound station's turning buttons turn its dial (`crate::hydrophone`).
        for c in ["Sonar_rotate_left", "Sonar_rotate_right", "Sonar_rotate"] {
            assert!(target_of_command(c).is_some(), "{c}");
        }
        assert_eq!(target_of_command(""), None);
    }

    #[test]
    fn a_ray_picks_the_nearest_active_object() {
        let hull = HullAttitude::default();
        let ahead = (Vec3::new(-0.2, -0.2, -2.2), Vec3::new(0.2, 0.2, -1.8));
        let behind = (Vec3::new(-0.5, -0.5, -4.5), Vec3::new(0.5, 0.5, -3.5));
        let clicks: Vec<RoomClick> = [
            clickable("Attack_map", vec![3], Some(ahead)),
            clickable("Navigation_map", vec![3, 12], Some(behind)),
        ]
        .iter()
        .filter_map(room_click)
        .collect();
        let at = |eye| {
            target(pick(
                &clicks,
                &camera(),
                hull,
                eye,
                (400.0, 300.0),
                (800, 600),
            ))
        };
        assert_eq!(at(Some(3)), Some(Target::Station(Station::AttackMap)));
        // The attack map is not active at camera 12: the one behind it answers.
        assert_eq!(at(Some(12)), Some(Target::Station(Station::NavigationMap)));
        assert_eq!(at(Some(4)), None);
        // The free camera: every object.
        assert_eq!(at(None), Some(Target::Station(Station::AttackMap)));
        // A box round the eye hides nothing.
        let mut round = clicks.clone();
        round.push(
            room_click(&clickable(
                "Crew_control",
                vec![],
                Some((Vec3::splat(-0.5), Vec3::splat(0.5))),
            ))
            .unwrap(),
        );
        assert_eq!(
            target(pick(
                &round,
                &camera(),
                hull,
                Some(3),
                (400.0, 300.0),
                (800, 600)
            )),
            Some(Target::Station(Station::AttackMap))
        );
        // Off to the side: nothing.
        assert_eq!(
            pick(&clicks, &camera(), hull, Some(3), (20.0, 300.0), (800, 600)),
            None
        );
    }

    #[test]
    fn an_officer_is_a_standing_man_at_his_socket() {
        let c = room_click(&clickable("Navigation officer", vec![3], None)).unwrap();
        assert_eq!(c.target, Some(Target::Officer(Officer::Navigator)));
        assert!(c.figure);
        // The socket 1 m below and 3 m ahead of the eye: the man's chest is straight ahead.
        assert!(c.bounds.ray_hit(Vec3::ZERO, Vec3::NEG_Z).is_some());
        // He is picked, but a chart table behind him wins.
        let hull = HullAttitude::default();
        let mut clicks = vec![c];
        let at = |clicks: &[RoomClick]| {
            target(pick(
                clicks,
                &camera(),
                hull,
                Some(3),
                (400.0, 300.0),
                (800, 600),
            ))
        };
        assert_eq!(at(&clicks), Some(Target::Officer(Officer::Navigator)));
        let table = (Vec3::new(-0.5, -0.5, -4.5), Vec3::new(0.5, 0.5, -3.5));
        clicks.push(room_click(&clickable("Navigation_map", vec![3], Some(table))).unwrap());
        assert_eq!(at(&clicks), Some(Target::Station(Station::NavigationMap)));
        // A book lying on the table (just inside its box) is the book.
        let book = (Vec3::new(-0.1, -0.05, -3.7), Vec3::new(0.1, 0.05, -3.52));
        clicks.push(room_click(&clickable("Captain log", vec![3], Some(book))).unwrap());
        assert_eq!(at(&clicks), Some(Target::Station(Station::CaptainsLog)));
    }

    #[test]
    fn the_pick_follows_the_tilted_room() {
        // The room rolled 90° about the eye's view axis: an object to the room's right is
        // drawn above the eye.
        let hull = HullAttitude {
            roll: FRAC_PI_2,
            pitch: 0.0,
        };
        let right = (Vec3::new(0.8, -0.2, -2.2), Vec3::new(1.2, 0.2, -1.8));
        let clicks = vec![room_click(&clickable("Crew_control", vec![], Some(right))).unwrap()];
        let world = Mat4::from_quat(hull.rotation()).transform_point3(Vec3::new(1.0, 0.0, -2.0));
        // Where the box's centre is drawn, in window pixels (the camera does not follow).
        let cam = camera();
        let view = cam.rotation.inverse() * world;
        let f = (cam.fov_y * 0.5).tan();
        let (aspect, w, h) = (800.0 / 600.0, 800.0, 600.0);
        let x = (view.x / -view.z / (f * aspect) + 1.0) * 0.5 * w;
        let y = (1.0 - view.y / -view.z / f) * 0.5 * h;
        assert_eq!(
            target(pick(
                &clicks,
                &cam,
                hull,
                None,
                (f64::from(x), f64::from(y)),
                (800, 600)
            )),
            Some(Target::Station(Station::Crew))
        );
    }

    #[test]
    fn a_gauge_shows_its_tooltip_but_hides_no_target() {
        let hull = HullAttitude::default();
        let near = (Vec3::new(-0.2, -0.2, -2.2), Vec3::new(0.2, 0.2, -1.8));
        let far = (Vec3::new(-0.5, -0.5, -4.5), Vec3::new(0.5, 0.5, -3.5));
        let mut gauge = clickable("", vec![3], Some(near));
        gauge.focusable.tooltip = 1834;
        let mut map = clickable("Attack_map", vec![3], Some(far));
        map.focusable.tooltip = 2154;
        // No command, no tooltip: nothing.
        assert!(room_click(&clickable("", vec![3], Some(near))).is_none());
        let at = |clicks: &[RoomClick]| {
            pick(clicks, &camera(), hull, Some(3), (400.0, 300.0), (800, 600))
        };
        let gauge = room_click(&gauge).unwrap();
        assert_eq!(
            at(std::slice::from_ref(&gauge)),
            Some(Hover {
                target: None,
                tooltip: 1834
            })
        );
        let clicks = vec![gauge, room_click(&map).unwrap()];
        assert_eq!(
            at(&clicks),
            Some(Hover {
                target: Some(Target::Station(Station::AttackMap)),
                tooltip: 2154
            })
        );
    }
}
