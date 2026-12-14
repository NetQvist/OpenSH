//! The sound station in the window (`crate::hydrophone`): manning it (the hydrophone's eye
//! point), its keys, the wheel, drags on the room's dials and the notepad's orders.

use super::*;
use crate::hydrophone::{CAMERA_HYDROPHONE, FINE_STEP_DEG, Grip, TURN_STEP_DEG, WHEEL_STEP_DEG};
use crate::interior::Place;
use crate::keymap::HydrophoneTurn;

impl Game {
    /// The player mans the hydrophone: the radio room's eye point at the hydrophone is shown
    /// and no screen or page covers it.
    pub(super) fn hydrophone_manned(&self) -> bool {
        self.scene.interiors.place() == Some(Place::Camera(CAMERA_HYDROPHONE))
            && !self.map.is_open()
            && !self.crew.open
            && self.hud.page.is_none()
    }

    /// H (`Toggle_hydrophone_view`): to the hydrophone's eye point, or back to the radio
    /// room's view if there (the data's `GoBack=Interior_radio_camera`).
    pub(super) fn toggle_hydrophone(&mut self) {
        if self.scene.interiors.place() == Some(Place::Camera(CAMERA_HYDROPHONE)) {
            self.set_station(Station::RadioRoom);
            self.scene.want_interior = Some(Some(Place::RadioRoom));
        } else {
            self.go_to_eye_point(CAMERA_HYDROPHONE);
        }
        self.hud.dirty = true;
    }

    /// The station manned (`Some(true)`), left (`Some(false)`) or either (`None`): the
    /// data's `Activate_hydrophone`, `Deactivate_hydrophone`, `Toggle_hydrophone` (*our
    /// reading*: the player at the hydrophone listens; OpenSH's set is always on).
    pub(super) fn hydrophone_station(&mut self, want: Option<bool>) {
        let at = self.scene.interiors.place() == Some(Place::Camera(CAMERA_HYDROPHONE));
        if want.is_none_or(|w| w != at) {
            self.toggle_hydrophone();
        }
    }

    /// A turn of the station's controls by a key, a button of the room or a command.
    pub(super) fn hydrophone_turn(&mut self, turn: HydrophoneTurn) {
        match turn {
            HydrophoneTurn::Bearing(d) => self.hydrophone.turn(d),
            HydrophoneTurn::Volume(v) => self.hydrophone.change_volume(v),
        }
        self.hud.dirty = true;
    }

    /// The station's keys while it is manned: Left / Right turn the dial (Shift: by
    /// [`TURN_STEP_DEG`], else [`FINE_STEP_DEG`], as the optics turn; *ours*).
    pub(super) fn hydrophone_key(
        &mut self,
        code: KeyCode,
        _: &mut Option<&mut GameAudio>,
    ) -> Option<GameSignal> {
        if !self.hydrophone_manned() {
            return None;
        }
        let step = if self.input.shift {
            TURN_STEP_DEG
        } else {
            FINE_STEP_DEG
        };
        let sign = match code {
            KeyCode::ArrowLeft => -1.0,
            KeyCode::ArrowRight => 1.0,
            _ => return None,
        };
        self.hydrophone_turn(HydrophoneTurn::Bearing(sign * step));
        Some(GameSignal::None)
    }

    /// The mouse wheel at the manned station: turns the dial (OAE's `Sonar_rotate`), with
    /// Shift the volume (OAE's `Change_hydrophone_volume`); true if taken.
    pub(super) fn hydrophone_wheel(&mut self, notches: f32) -> bool {
        if !self.hydrophone_manned() {
            return false;
        }
        let turn = if self.input.shift {
            HydrophoneTurn::Volume(notches * crate::hydrophone::VOLUME_STEP)
        } else {
            HydrophoneTurn::Bearing(f64::from(notches) * WHEEL_STEP_DEG)
        };
        self.hydrophone_turn(turn);
        true
    }

    /// A drag of `dx`, `dy` pixels on a grip of the station.
    pub(super) fn hydrophone_drag(&mut self, grip: Grip, dx: f64, dy: f64) {
        self.hydrophone.drag(grip, dx, dy);
        self.hud.dirty = true;
    }

    /// The notepad's `Next type`.
    pub(super) fn hydrophone_next_type(&mut self) {
        self.hydrophone.next_type();
        self.hud.dirty = true;
    }

    /// The notepad's `Accept`: the dial's bearing with its type as a line on the maps,
    /// from where the boat is.
    pub(super) fn hydrophone_accept(&mut self) {
        let Some(snap) = self.link.latest() else {
            return;
        };
        let Some(boat) = snap
            .player
            .as_ref()
            .and_then(|p| snap.units.get(p.id.index()).filter(|u| u.id == p.id))
        else {
            return;
        };
        let own = opensh_sim::tdc::solve::plane(boat.position);
        let drawing = self.hydrophone.plot(own, boat.heading);
        self.map.drawings.push(drawing);
        self.hud.dirty = true;
    }
}
