//! The sound station (the data's `Hydrophone_view`, key H: the radio room's eye point at
//! the hydrophone, library camera 22, with the interior page's notepad): the bearing the
//! player listens on, the volume knob and the notepad's contact type
//! (`documentation/game/controls.md`, "Hydrophone station").
//!
//! The station is presentation only: it turns the room's dials (`Rotate hydrophone`,
//! `Sonar_rotate`, `Change_hydrophone_volume`), sets the headphones
//! (`opensh_gamesound::audio::Headphones`) and the notepad; the world changes only by the
//! player's commands (a plotted bearing is a map drawing).

use std::collections::HashMap;
use std::f64::consts::TAU;

use glam::DVec2;
use opensh_assets::interior::command_key;
use opensh_gamesound::audio::Headphones;
use opensh_ui::hud::HydrophoneNotes;

/// The library camera of the hydrophone's eye point (`_Dummy_Cam_RadioRoom_Hydrophone`).
pub const CAMERA_HYDROPHONE: i32 = 22;
/// The menu strings of the notepad's contact types, in `Next type` order: Unknown,
/// Warship, Merchant, Submarine (strings 820–823, the sighting reports' type words).
pub const TYPES: [u32; 4] = [820, 821, 822, 823];
/// Degrees one press of a turning key or button turns the dial (Shift: [`FINE_STEP_DEG`]).
/// *Our choice* (the type 2 room's buttons and the keys have no step in the data).
pub const TURN_STEP_DEG: f64 = 10.0;
/// Degrees of a fine turn (Shift with the keys). *Our choice.*
pub const FINE_STEP_DEG: f64 = 1.0;
/// Degrees one mouse-wheel notch turns the dial (OAE binds `Sonar_rotate` to the wheel).
/// *Our choice.*
pub const WHEEL_STEP_DEG: f64 = 2.0;
/// Degrees per pixel of a drag on the dial or its hand wheel. *Our choice.*
pub const DRAG_DEG_PER_PIXEL: f64 = 0.5;
/// Volume change per wheel notch with Shift (OAE's `Change_hydrophone_volume`) and per
/// pixel of a drag on the knob. *Our choice.*
pub const VOLUME_STEP: f32 = 0.05;
/// Volume change per pixel of a drag on the knob. *Our choice.*
pub const VOLUME_PER_PIXEL: f32 = 0.005;
/// The knob's volume when the patrol starts. *Our choice.*
pub const START_VOLUME: f32 = 0.8;
/// Length of a plotted bearing line on the map (m). *Our choice* (beyond the stock
/// hydrophone's 6 km reach at its best).
pub const PLOT_LENGTH: f64 = 10_000.0;

/// What a drag on a room part of the station turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Grip {
    /// The bearing dial itself (`Rotate hydrophone`) or its hand wheel (`Sonar_rotate`).
    Bearing,
    /// The volume knob (`Change_hydrophone_volume`).
    Volume,
}

impl Grip {
    /// The grip of a room dial's command (any case, `_` or ` `).
    pub fn of_command(command: &str) -> Option<Grip> {
        match command_key(command).as_str() {
            "rotate_hydrophone" | "sonar_rotate" => Some(Grip::Bearing),
            "change_hydrophone_volume" => Some(Grip::Volume),
            _ => None,
        }
    }
}

/// The station's state (not saved: a loaded patrol starts at the bow with the knob at
/// [`START_VOLUME`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HydrophoneStation {
    /// The dial's bearing relative to the bow (radians, 0..2π, clockwise).
    pub bearing: f64,
    /// The volume knob, 0..1.
    pub volume: f32,
    /// The notepad's contact type (an index of [`TYPES`]).
    pub kind: usize,
}

impl Default for HydrophoneStation {
    fn default() -> Self {
        Self {
            bearing: 0.0,
            volume: START_VOLUME,
            kind: 0,
        }
    }
}

impl HydrophoneStation {
    /// Turns the dial by `degrees` (clockwise positive).
    pub fn turn(&mut self, degrees: f64) {
        self.bearing = (self.bearing + degrees.to_radians()).rem_euclid(TAU);
    }

    /// Changes the volume by `delta` (kept in 0..1).
    pub fn change_volume(&mut self, delta: f32) {
        self.volume = (self.volume + delta).clamp(0.0, 1.0);
    }

    /// A drag of `dx`, `dy` pixels on a grip: right and up turn clockwise / louder.
    pub fn drag(&mut self, grip: Grip, dx: f64, dy: f64) {
        match grip {
            Grip::Bearing => self.turn((dx - dy) * DRAG_DEG_PER_PIXEL),
            Grip::Volume => self.change_volume(((dx - dy) as f32) * VOLUME_PER_PIXEL),
        }
    }

    /// The notepad's next contact type.
    pub fn next_type(&mut self) {
        self.kind = (self.kind + 1) % TYPES.len();
    }

    /// The dial's bearing in whole degrees (0..359).
    pub fn bearing_deg(&self) -> i64 {
        (self.bearing.to_degrees().round() as i64).rem_euclid(360)
    }

    /// The headphones for the sound.
    pub fn headphones(&self) -> Headphones {
        Headphones {
            bearing: self.bearing,
            volume: self.volume,
        }
    }

    /// The notepad's content.
    pub fn notes(&self) -> HydrophoneNotes {
        HydrophoneNotes {
            bearing_deg: self.bearing_deg(),
            type_string: TYPES[self.kind % TYPES.len()],
        }
    }

    /// The room dials' values (`opensh_assets::interior::InteriorState::by_type` and
    /// `by_command`): the bearing dials (type 47, the needle and the fine scale) the
    /// bearing in degrees, the hand wheel (`Sonar_rotate`, −180..180) the bearing as a
    /// signed angle, the knob (`Change_hydrophone_volume`, −1..1) the volume.
    pub fn dial_values(&self) -> (HashMap<i32, f32>, HashMap<String, f32>) {
        let deg = self.bearing.to_degrees();
        let signed = if deg > 180.0 { deg - 360.0 } else { deg };
        let by_type = HashMap::from([(DIAL_BEARING, deg as f32)]);
        let by_command = HashMap::from([
            ("rotate_hydrophone".to_string(), deg as f32),
            ("sonar_rotate".to_string(), signed as f32),
            (
                "change_hydrophone_volume".to_string(),
                self.volume * 2.0 - 1.0,
            ),
        ]);
        (by_type, by_command)
    }

    /// The bearing line `Accept` plots: from the boat at `own` (map plane, metres) along
    /// the dial's bearing turned by the boat's `heading` (compass radians), with the
    /// notepad's type.
    pub fn plot(&self, own: DVec2, heading: f64) -> crate::map::tools::Drawing {
        let b = heading + self.bearing;
        crate::map::tools::Drawing::Bearing {
            from: own,
            to: own + DVec2::new(b.sin(), b.cos()) * PLOT_LENGTH,
            label: self.notes().type_string,
        }
    }
}

/// The `Dial.Type` of the hydrophone's bearing dials (the needle, 0..360, and its fine
/// scale, 0..3600 for 0..360: `notes/formats/interior.md`, "Dials").
pub const DIAL_BEARING: i32 = 47;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dial_turns_and_wraps() {
        let mut s = HydrophoneStation::default();
        s.turn(-10.0);
        assert_eq!(s.bearing_deg(), 350);
        s.drag(Grip::Bearing, 40.0, 0.0);
        assert_eq!(s.bearing_deg(), 10);
        let (by_type, by_command) = s.dial_values();
        assert!((by_type[&DIAL_BEARING] - 10.0).abs() < 1e-3);
        s.turn(180.0);
        assert!((s.dial_values().1["sonar_rotate"] + 170.0).abs() < 1e-3);
        assert!((by_command["change_hydrophone_volume"] - 0.6).abs() < 1e-6);
        s.change_volume(5.0);
        assert_eq!(s.volume, 1.0);
        assert_eq!(s.notes().type_string, 820);
        s.next_type();
        assert_eq!(s.notes().type_string, 821);
        assert_eq!(Grip::of_command("Rotate hydrophone"), Some(Grip::Bearing));
        assert_eq!(
            Grip::of_command("Change_hydrophone_volume"),
            Some(Grip::Volume)
        );
        assert_eq!(Grip::of_command("Radar_rotate"), None);
    }
}
