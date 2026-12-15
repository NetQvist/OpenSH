//! The free camera's and the optics' movement commands (the data's `Move_*`, `Strafe_*`,
//! `Rot_*`, `To_*`), and the stock keys without a table.

use winit::keyboard::KeyCode as K;

use opensh_player::view::FreeMove;

/// A free-camera axis of the data's movement commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Axis {
    Forward,
    Strafe,
    Rise,
    Turn,
    Tilt,
}

/// The free-camera movement of a command: axis, direction, fast (Shift's variants).
pub(super) fn free_axis(name: &str) -> Option<(Axis, f64, bool)> {
    let (base, fast) = match name.strip_suffix("_fast") {
        Some(b) => (b, true),
        None => (name, false),
    };
    let (axis, sign) = match base {
        "move_forward" => (Axis::Forward, 1.0),
        "move_backward" => (Axis::Forward, -1.0),
        "strafe_right" => (Axis::Strafe, 1.0),
        "strafe_left" => (Axis::Strafe, -1.0),
        "strafe_up" => (Axis::Rise, 1.0),
        "strafe_down" => (Axis::Rise, -1.0),
        "rot_right" => (Axis::Turn, 1.0),
        "rot_left" => (Axis::Turn, -1.0),
        "rot_up" => (Axis::Tilt, 1.0),
        "rot_down" => (Axis::Tilt, -1.0),
        _ => return None,
    };
    Some((axis, sign, fast))
}

/// The optics' turn of a command (the data's `To_left`, `To_right`, `To_up`, `To_down`
/// and their `_fast` / `_slow` variants on the arrows, plain / Shift / Ctrl, repeat while
/// held; *our reading*: at an optic they turn the view): yaw, pitch (signs) and the speed
/// factor ([`OPTIC_FAST`], [`OPTIC_SLOW`]).
pub(super) fn optic_axis(name: &str) -> Option<(f64, f64, f64)> {
    let (base, speed) = if let Some(b) = name.strip_suffix("_fast") {
        (b, OPTIC_FAST)
    } else if let Some(b) = name.strip_suffix("_slow") {
        (b, OPTIC_SLOW)
    } else {
        (name, 1.0)
    };
    let (yaw, pitch) = match base {
        "to_left" => (-1.0, 0.0),
        "to_right" => (1.0, 0.0),
        "to_up" => (0.0, 1.0),
        "to_down" => (0.0, -1.0),
        _ => return None,
    };
    Some((yaw, pitch, speed))
}

/// The optics' turn rate of the plain arrows (radians per second of the unmagnified field;
/// *ours*: the data has the commands only, no rates).
pub const OPTIC_TURN_RATE: f64 = 0.175;
/// Shift's turn (the `_fast` commands) as a multiple of the plain one (*ours*).
pub const OPTIC_FAST: f64 = 4.0;
/// Ctrl's turn (the `_slow` commands) as a share of the plain one (*ours*).
pub const OPTIC_SLOW: f64 = 0.2;

/// The stock arrows' optic turn without a table (`To_*`: plain, Shift fast, Ctrl slow).
pub(super) fn default_optic(code: K, shift: bool, ctrl: bool) -> Option<(f64, f64, f64)> {
    let (yaw, pitch) = match code {
        K::ArrowLeft => (-1.0, 0.0),
        K::ArrowRight => (1.0, 0.0),
        K::ArrowUp => (0.0, 1.0),
        K::ArrowDown => (0.0, -1.0),
        _ => return None,
    };
    let speed = match (shift, ctrl) {
        (false, false) => 1.0,
        (true, false) => OPTIC_FAST,
        (false, true) => OPTIC_SLOW,
        (true, true) => return None,
    };
    Some((yaw, pitch, speed))
}

/// A key the free camera uses while it is active (arrows, Home/End, the numpad's
/// 1–4 and 6–9; `notes/content/rules/commands.md`, "Free camera"): it moves the camera
/// instead of giving its usual order.
pub fn is_free_camera_key(code: K) -> bool {
    matches!(
        code,
        K::ArrowUp
            | K::ArrowDown
            | K::ArrowLeft
            | K::ArrowRight
            | K::Home
            | K::End
            | K::Numpad1
            | K::Numpad2
            | K::Numpad3
            | K::Numpad4
            | K::Numpad6
            | K::Numpad7
            | K::Numpad8
            | K::Numpad9
    )
}

/// The free camera's movement from the keys held (the original's defaults: Up/Down and
/// numpad 8/2 forward/back, Left/Right and numpad 4/6 turn, Home/End and numpad 7/1
/// raise/lower, numpad 9/3 look up/down; Shift fast, Ctrl slow).
pub fn free_camera_move(held: &std::collections::HashSet<K>, shift: bool, ctrl: bool) -> FreeMove {
    let axis = |plus: [K; 2], minus: [K; 2]| {
        let on = |ks: [K; 2]| ks.iter().any(|k| held.contains(k));
        f64::from(i8::from(on(plus)) - i8::from(on(minus)))
    };
    FreeMove {
        forward: axis([K::ArrowUp, K::Numpad8], [K::ArrowDown, K::Numpad2]),
        strafe: 0.0,
        rise: axis([K::Home, K::Numpad7], [K::End, K::Numpad1]),
        turn: axis([K::ArrowRight, K::Numpad6], [K::ArrowLeft, K::Numpad4]),
        tilt: axis([K::Numpad9, K::Numpad9], [K::Numpad3, K::Numpad3]),
        speed: if shift {
            5.0
        } else if ctrl {
            0.2
        } else {
            1.0
        },
    }
}
