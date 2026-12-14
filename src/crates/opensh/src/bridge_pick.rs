//! Clicking the boat's own instruments in the bridge view: the clickable objects of the
//! fitted tower (`Focusable3DObj` of its `.cam`, `notes/formats/cam.md`) whose command
//! names a station, picked by a ray from the eye through the mouse against the object's
//! bounds on the hull's current pose; and the data's hover cursor (`Highlight` of
//! `Menu/MouseCurs/Mouse.cfg`). `documentation/game/controls.md`, "Mouse".

use glam::{Mat4, Vec3};
use opensh_assets::Model;
use opensh_formats::ini::{Comments, Ini};
use opensh_render::Aabb;
use opensh_sim::pose::UnitPose;
use opensh_ui::hud::Station;
use opensh_vfs::Vfs;

use crate::view::ViewFrame;

/// A press and release this many pixels apart or closer is a click, farther a drag of the
/// view (*our choice*).
pub const CLICK_SLOP: f64 = 4.0;

/// A clickable object of a unit model that switches to a station.
#[derive(Debug, Clone, PartialEq)]
pub struct ClickBox {
    /// The station a click switches to.
    pub station: Station,
    /// The object's geometry bounds (model space, at rest).
    pub bounds: Aabb,
    /// The tooltip's string id (`Menu/<lang>_menu.txt`, 2166 "UZO"; 0: none).
    pub tooltip: u32,
}

/// The station a clickable object's data command switches to (the tower's `UZO camera`:
/// the UZO; [`crate::room_pick::target_of_command`]).
pub fn station_of_command(command: &str) -> Option<Station> {
    match crate::room_pick::target_of_command(command)? {
        crate::room_pick::Target::Station(s) => Some(s),
        _ => None,
    }
}

/// The model's clickable objects that switch to a station and have geometry (the tower's
/// `Watch officer` sockets are mesh-less and have none). A model with a drawn UZO but no
/// clickable one in its data (OAE's type IIB towers have no `.cam`; a target missing from
/// its tower file) gets the UZO's own bounds ([`crate::world::uzo_bounds`]; *ours*, for
/// the observer's "click the UZO" on every boat).
pub fn click_boxes(model: &Model) -> Vec<ClickBox> {
    let mut boxes: Vec<ClickBox> = model
        .focusables
        .iter()
        .filter_map(|f| {
            let station = station_of_command(&f.command)?;
            let (min, max) = model.subtree_bounds(f.node)?;
            Some(ClickBox {
                station,
                bounds: Aabb::new(min, max),
                tooltip: u32::try_from(f.tooltip).unwrap_or(0),
            })
        })
        .collect();
    if !boxes.iter().any(|b| b.station == Station::Uzo)
        && let Some((min, max)) = crate::world::uzo_bounds(model)
    {
        boxes.push(ClickBox {
            station: Station::Uzo,
            bounds: Aabb::new(min, max),
            tooltip: 0,
        });
    }
    boxes
}

/// The nearest click box under the mouse at `cursor` (window pixels) in a window of
/// `size`, for the view `frame` and the boat's `pose` (the hull's current pose: the boxes
/// ride the waves with it): its station and tooltip.
pub fn pick(
    boxes: &[ClickBox],
    frame: &ViewFrame,
    pose: &UnitPose,
    cursor: (f64, f64),
    size: (u32, u32),
) -> Option<crate::room_pick::Hover> {
    let (ndc_x, ndc_y, aspect) = cursor_ndc(cursor, size);
    let dir = frame.camera.ray(ndc_x, ndc_y, aspect);
    let to_model: Mat4 = crate::world::pose_transform(pose, frame.origin).inverse();
    let origin = to_model.transform_point3(frame.camera.position);
    let dir: Vec3 = to_model.transform_vector3(dir);
    boxes
        .iter()
        .filter_map(|b| b.bounds.ray_hit(origin, dir).map(|t| (t, b)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, b)| crate::room_pick::Hover {
            target: Some(crate::room_pick::Target::Station(b.station)),
            tooltip: b.tooltip,
        })
}

/// The mouse at `cursor` (window pixels) in a window of `size` in normalised device
/// coordinates (x right, y up), with the window's aspect ratio, for [`opensh_render::Camera::ray`].
pub fn cursor_ndc(cursor: (f64, f64), size: (u32, u32)) -> (f32, f32, f32) {
    let (w, h) = (f64::from(size.0.max(1)), f64::from(size.1.max(1)));
    (
        (2.0 * cursor.0 / w - 1.0) as f32,
        (1.0 - 2.0 * cursor.1 / h) as f32,
        (w / h) as f32,
    )
}

/// The mouse picture shown over a clickable object: `Highlight` of the data's
/// `Menu/MouseCurs/Mouse.cfg` with its hot spot (`XO`, `YO`), if the data has it.
pub fn highlight_cursor(vfs: &Vfs) -> Option<winit::window::CustomCursorSource> {
    const DIR: &str = "data/Menu/MouseCurs";
    let cfg = Ini::parse(
        &vfs.read(&format!("{DIR}/Mouse.cfg")).ok()?,
        Comments::Inline,
    );
    let section = (1..=64).map(|k| format!("Cursor {k}")).find(|s| {
        cfg.get(s, "Name")
            .is_some_and(|n| n.trim().eq_ignore_ascii_case("Highlight"))
    })?;
    let num = |key: &str| {
        cfg.get(&section, key)
            .and_then(|v| v.trim().parse::<u16>().ok())
            .unwrap_or(0)
    };
    let img = opensh_formats::tga::decode(&vfs.read(&format!("{DIR}/Highlight.tga")).ok()?)
        .inspect_err(|e| tracing::warn!("Highlight.tga: {e}"))
        .ok()?;
    let (w, h) = (
        u16::try_from(img.width).ok()?,
        u16::try_from(img.height).ok()?,
    );
    winit::window::CustomCursor::from_rgba(
        img.rgba,
        w,
        h,
        num("XO").min(w.saturating_sub(1)),
        num("YO").min(h.saturating_sub(1)),
    )
    .inspect_err(|e| tracing::warn!("Highlight cursor: {e}"))
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::ViewMode;
    use glam::DVec3;
    use opensh_render::Camera;
    use opensh_sim::UnitId;

    /// A boat heading east, rolled a little, with a UZO box on its tower; the eye 3 m aft
    /// of the box looking along the hull.
    fn scene() -> (Vec<ClickBox>, UnitPose, ViewFrame) {
        let boxes = vec![ClickBox {
            station: Station::Uzo,
            // Model space: bow towards −Z; the UZO 1 m forward of the eye, 5 m up.
            bounds: Aabb::new(Vec3::new(-0.2, 4.8, -2.2), Vec3::new(0.2, 5.2, -1.8)),
            tooltip: 2166,
        }];
        let pose = UnitPose {
            id: UnitId(0),
            position: DVec3::new(1000.0, 0.0, -500.0),
            heading: std::f64::consts::FRAC_PI_2,
            pitch: 0.0,
            roll: 0.05,
        };
        // The eye at model (0, 5, 1) in the world, looking along the hull's heading.
        let rot = opensh_sim::pose::pose_rotation(pose.heading, pose.pitch, pose.roll);
        let eye = pose.position + rot.as_dquat() * DVec3::new(0.0, 5.0, 1.0);
        let frame = ViewFrame {
            camera: Camera {
                position: Vec3::ZERO,
                rotation: rot,
                fov_y: 1.0,
                near: 0.1,
                far: 1000.0,
            },
            origin: eye,
            bearing: pose.heading,
            hidden: None,
            mode: ViewMode::Bridge,
        };
        (boxes, pose, frame)
    }

    #[test]
    fn a_ray_on_the_uzo_picks_the_uzo_station() {
        let (boxes, pose, frame) = scene();
        // The box straight ahead of the eye: the middle of the window.
        assert_eq!(
            pick(&boxes, &frame, &pose, (400.0, 300.0), (800, 600)),
            Some(crate::room_pick::Hover {
                target: Some(crate::room_pick::Target::Station(Station::Uzo)),
                tooltip: 2166
            })
        );
        // Off to the side: nothing.
        assert_eq!(pick(&boxes, &frame, &pose, (40.0, 300.0), (800, 600)), None);
        assert_eq!(pick(&[], &frame, &pose, (400.0, 300.0), (800, 600)), None);
    }

    #[test]
    fn the_uzo_command_names_the_uzo_station() {
        assert_eq!(station_of_command("UZO camera"), Some(Station::Uzo));
        assert_eq!(station_of_command("Watch officer"), None);
        assert_eq!(station_of_command(""), None);
    }
}
