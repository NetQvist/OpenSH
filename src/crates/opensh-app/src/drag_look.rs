//! Mouse-look drags with a held cursor ([`DragLook`]): while a button drags a view the
//! cursor is hidden and held where the drag started, the view turns by the mouse's raw
//! motion (not limited by the screen edge), and at the end the cursor shows again at the
//! start. A press and release without movement stays a click.
//!
//! The state machine is free of the window; [`DragLook::apply`] does its cursor changes on
//! a winit window: [`CursorGrabMode::Locked`] where the platform has it, else
//! [`CursorGrabMode::Confined`] with the cursor put back at the start after each move
//! (Windows). Turned off (quiet mode) it never touches the cursor and the drag turns by
//! the cursor's own moves, as before.
//!
//! The turn is the mouse's motion times the data set's mouse-look factor (profile
//! `[CONTROLS] MouseLookFactor`, [`DragLook::set_turn_factor`]): a speed, never a
//! direction, so the view still turns the way the mouse moves
//! (`documentation/game/controls.md`).

use winit::dpi::PhysicalPosition;
use winit::window::{CursorGrabMode, Window};

/// A window point (physical pixels).
pub type Point = (f64, f64);

/// What the window should do with the cursor ([`DragLook::take_ops`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CursorOp {
    /// Hide the cursor and hold it (lock, else confine) at the start point if known.
    Capture { at: Option<Point> },
    /// The cursor moved under a confining grab: put it back at the start point.
    Hold { at: Point },
    /// Free and show the cursor, at the start point if known.
    Release { at: Option<Point> },
}

/// A drag in progress.
#[derive(Debug, Clone, Copy)]
struct Press {
    /// Where the button went down (unknown before the first cursor event).
    start: Option<Point>,
    /// The cursor is hidden and held.
    captured: bool,
    /// The cursor's last point (uncaptured drags turn by its moves).
    last: Option<Point>,
    /// The distance moved since the press (raw motion or cursor), pixels.
    travel: f64,
}

/// The end of a drag ([`DragLook::release`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Released {
    /// Where the button went down.
    pub start: Option<Point>,
    /// How far the mouse moved meanwhile, pixels (a click if within the caller's slop).
    pub travel: f64,
}

/// The cursor handling of one window's mouse-look drags.
#[derive(Debug, Default)]
pub struct DragLook {
    /// Holding the cursor is allowed (off in quiet mode).
    enabled: bool,
    /// Raw mouse motion has been seen: it drives the drags from then on (a device that
    /// gives none, such as a pen tablet or a remote desktop, keeps the cursor's moves).
    raw_seen: bool,
    press: Option<Press>,
    ops: Vec<CursorOp>,
    /// The window's grab is a lock (`None`: no capture applied yet).
    locked: Option<bool>,
    /// The turn per pixel of motion ([`Self::set_turn_factor`]; `None`: 1).
    factor: Option<f32>,
}

impl DragLook {
    /// No drag; `enabled` false (quiet mode) never touches the cursor.
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Self::default()
        }
    }

    /// Sets the turn per pixel of mouse motion (profile `[CONTROLS] MouseLookFactor`): a
    /// positive speed; anything else (zero, negative, not a number) keeps 1, so the
    /// direction never inverts.
    pub fn set_turn_factor(&mut self, factor: f32) {
        self.factor = (factor.is_finite() && factor > 0.0).then_some(factor);
    }

    /// The turn per pixel of mouse motion.
    pub fn turn_factor(&self) -> f32 {
        self.factor.unwrap_or(1.0)
    }

    /// The turn for a motion of `(dx, dy)` pixels.
    fn turn(&self, dx: f64, dy: f64) -> (f32, f32) {
        let k = self.turn_factor();
        (dx as f32 * k, dy as f32 * k)
    }

    /// Whether a drag is held.
    pub fn active(&self) -> bool {
        self.press.is_some()
    }

    /// Whether the cursor is hidden and held now.
    pub fn captured(&self) -> bool {
        self.press.is_some_and(|p| p.captured)
    }

    /// A button went down to drag the view, the cursor at `at` if known.
    pub fn press(&mut self, at: Option<Point>) {
        self.end();
        self.press = Some(Press {
            start: at,
            captured: false,
            last: at,
            travel: 0.0,
        });
    }

    /// Raw mouse motion (`DeviceEvent::MouseMotion`, counts that match pixels at the
    /// system's normal pointer speed): the turn to apply, in pixels times the turn factor,
    /// while a drag is held. The first motion hides and holds the cursor (a click without
    /// movement never does).
    pub fn raw_motion(&mut self, dx: f64, dy: f64) -> Option<(f32, f32)> {
        if !self.enabled {
            return None;
        }
        self.raw_seen = true;
        let p = self.press.as_mut()?;
        p.travel += dx.hypot(dy);
        if !p.captured {
            p.captured = true;
            self.ops.push(CursorOp::Capture { at: p.start });
        } else if let Some(at) = p.start {
            self.ops.push(CursorOp::Hold { at });
        }
        Some(self.turn(dx, dy))
    }

    /// The cursor moved to `at`: the turn to apply, in pixels times the turn factor, if the
    /// drag turns by the cursor (quiet mode, or no raw motion from this mouse); none while
    /// raw motion drives it or no drag is held.
    pub fn cursor_moved(&mut self, at: Point) -> Option<(f32, f32)> {
        let raw = self.enabled && self.raw_seen;
        let p = self.press.as_mut()?;
        if p.start.is_none() {
            p.start = Some(at);
        }
        let last = p.last.replace(at);
        if raw || p.captured {
            return None;
        }
        let (lx, ly) = last?;
        let (dx, dy) = (at.0 - lx, at.1 - ly);
        p.travel += dx.hypot(dy);
        Some(self.turn(dx, dy))
    }

    /// The button came up: the drag ends, the cursor shows again where it started.
    pub fn release(&mut self) -> Option<Released> {
        let p = self.end()?;
        Some(Released {
            start: p.start,
            travel: p.travel,
        })
    }

    /// The drag stops without a click (focus lost, Escape, the cursor left the window, a
    /// menu opened): the cursor shows again where it started.
    pub fn cancel(&mut self) {
        self.end();
    }

    /// Ends the drag held, giving the cursor back if it was held.
    fn end(&mut self) -> Option<Press> {
        let p = self.press.take()?;
        if p.captured {
            self.ops.push(CursorOp::Release { at: p.start });
        }
        Some(p)
    }

    /// The cursor changes due, oldest first.
    pub fn take_ops(&mut self) -> Vec<CursorOp> {
        std::mem::take(&mut self.ops)
    }

    /// Does the cursor changes due on `window`.
    pub fn apply(&mut self, window: &Window) {
        if self.ops.is_empty() {
            return;
        }
        for op in std::mem::take(&mut self.ops) {
            match op {
                CursorOp::Capture { at } => {
                    let locked = window.set_cursor_grab(CursorGrabMode::Locked).is_ok();
                    if !locked {
                        let _ = window.set_cursor_grab(CursorGrabMode::Confined);
                    }
                    self.locked = Some(locked);
                    window.set_cursor_visible(false);
                    if let (false, Some(at)) = (locked, at) {
                        put(window, at);
                    }
                }
                CursorOp::Hold { at } => {
                    if self.locked == Some(false) {
                        put(window, at);
                    }
                }
                CursorOp::Release { at } => {
                    let _ = window.set_cursor_grab(CursorGrabMode::None);
                    if let Some(at) = at {
                        put(window, at);
                    }
                    window.set_cursor_visible(true);
                    self.locked = None;
                }
            }
        }
    }
}

/// Puts the cursor at the window point `at` (ignored where the platform cannot).
fn put(window: &Window, at: Point) {
    let _ = window.set_cursor_position(PhysicalPosition::new(at.0, at.1));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_hides_and_holds_the_cursor_and_gives_it_back_at_the_start() {
        let mut d = DragLook::new(true);
        d.press(Some((100.0, 80.0)));
        assert!(d.take_ops().is_empty(), "a press alone keeps the cursor");
        assert_eq!(d.raw_motion(5.0, -3.0), Some((5.0, -3.0)));
        assert!(d.captured());
        assert_eq!(
            d.take_ops(),
            vec![CursorOp::Capture {
                at: Some((100.0, 80.0))
            }]
        );
        d.raw_motion(2.0, 0.0);
        assert_eq!(d.take_ops(), vec![CursorOp::Hold { at: (100.0, 80.0) }]);
        // The cursor's own moves (the warps back) turn nothing.
        assert_eq!(d.cursor_moved((300.0, 80.0)), None);
        let r = d.release().unwrap();
        assert_eq!(r.start, Some((100.0, 80.0)));
        assert!(r.travel > 6.0);
        assert_eq!(
            d.take_ops(),
            vec![CursorOp::Release {
                at: Some((100.0, 80.0))
            }]
        );
        assert!(!d.active());
    }

    #[test]
    fn raw_motion_turns_the_view_the_way_the_mouse_moves() {
        let mut d = DragLook::new(true);
        d.press(Some((0.0, 0.0)));
        // Right and up: +x, −y, as the cursor's deltas; `view::drag_turn` makes them
        // a turn right and a look up.
        let (dx, dy) = d.raw_motion(10.0, -4.0).unwrap();
        assert!(dx > 0.0 && dy < 0.0);
        let mut c = DragLook::new(false);
        c.press(Some((0.0, 0.0)));
        assert_eq!(c.cursor_moved((10.0, -4.0)), Some((dx, dy)));
    }

    /// A data set's mouse-look factor of 0.5: a drag of 100 px turns half as far, the same
    /// way, by raw motion and by the cursor; the click slop still counts real pixels.
    #[test]
    fn the_turn_factor_scales_the_turn_never_its_direction() {
        let mut d = DragLook::new(true);
        d.set_turn_factor(0.5);
        d.press(Some((0.0, 0.0)));
        assert_eq!(d.raw_motion(100.0, -40.0), Some((50.0, -20.0)));
        assert!((d.release().unwrap().travel - 100f64.hypot(40.0)).abs() < 1e-9);
        let mut c = DragLook::new(false);
        c.set_turn_factor(0.5);
        c.press(Some((0.0, 0.0)));
        assert_eq!(c.cursor_moved((-100.0, 0.0)), Some((-50.0, 0.0)));
        // A factor that would stop or invert the turn keeps 1.
        for bad in [0.0, -0.5, f32::NAN, f32::INFINITY] {
            c.set_turn_factor(bad);
            assert_eq!(c.turn_factor(), 1.0, "{bad}");
        }
        assert_eq!(c.cursor_moved((-90.0, 0.0)), Some((10.0, 0.0)));
        assert_eq!(DragLook::default().turn_factor(), 1.0);
    }

    #[test]
    fn a_click_without_movement_never_hides_the_cursor() {
        let mut d = DragLook::new(true);
        d.press(Some((50.0, 50.0)));
        let r = d.release().unwrap();
        assert_eq!(r.travel, 0.0);
        assert!(d.take_ops().is_empty());
    }

    #[test]
    fn focus_loss_gives_the_cursor_back() {
        let mut d = DragLook::new(true);
        d.press(Some((7.0, 9.0)));
        d.raw_motion(1.0, 1.0);
        d.take_ops();
        d.cancel();
        assert_eq!(
            d.take_ops(),
            vec![CursorOp::Release {
                at: Some((7.0, 9.0))
            }]
        );
        assert!(!d.active() && !d.captured());
        assert_eq!(d.raw_motion(1.0, 1.0), None, "no drag after the cancel");
        assert!(d.take_ops().is_empty());
    }

    #[test]
    fn quiet_mode_never_touches_the_cursor_and_turns_by_its_moves() {
        let mut d = DragLook::new(false);
        d.press(Some((10.0, 10.0)));
        assert_eq!(d.raw_motion(3.0, 3.0), None);
        assert_eq!(d.cursor_moved((13.0, 8.0)), Some((3.0, -2.0)));
        let r = d.release().unwrap();
        assert!((r.travel - 13f64.sqrt()).abs() < 1e-9);
        assert!(d.take_ops().is_empty());
    }

    #[test]
    fn without_raw_motion_the_cursor_drives_the_drag() {
        let mut d = DragLook::new(true);
        d.press(None);
        assert_eq!(
            d.cursor_moved((20.0, 20.0)),
            None,
            "the first point is the start"
        );
        assert_eq!(d.cursor_moved((25.0, 20.0)), Some((5.0, 0.0)));
        assert_eq!(d.release().unwrap().start, Some((20.0, 20.0)));
    }
}
