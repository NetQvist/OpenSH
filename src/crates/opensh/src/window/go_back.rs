//! The right mouse button, "Return to Previous View" (the data's help page): the view shown
//! goes back to the view its command's `GoBack=` line names (each set's keyboard command
//! file, `KeyMap::go_back`); a view with no such line goes back to the station shown before
//! (`Go_back_to_prev_cam`).

use super::*;
use crate::interior::Place;

/// The command of the library camera a room's eye point is (the inverse of
/// `opensh_player::view::eye_point_of_command`, plus the radio room's own views).
fn camera_command(camera: i32) -> Option<&'static str> {
    Some(match camera {
        4 => "interior_aft_camera",
        8 => "interior_radio_camera",
        12 => "navigator_view",
        13 => "weapons_officer_view",
        15 => "conning_tower_camera",
        16 => "conning_tower_periscope",
        21 => "helmsman_view",
        22 => "hydrophone_view",
        23 => "radar_view",
        24 => "captains_bed_view",
        _ => return None,
    })
}

/// The command that shows a room place.
fn place_command(place: Place) -> Option<&'static str> {
    Some(match place {
        Place::CommandRoom => "interior_fore_camera",
        Place::CommandFree => "command_room_free_camera",
        Place::RadioRoom => "interior_radio_camera",
        Place::RadioFree => "radio_room_free_camera",
        Place::TowerFree => "conning_tower_free_camera",
        Place::Camera(c) => return camera_command(c),
    })
}

/// The command that shows a station's own view (the 3D and optic stations).
fn station_command(station: Station) -> Option<&'static str> {
    Some(match station {
        Station::AttackPeriscope => "periscope_camera",
        Station::ObsPeriscope => "obs_periscope_camera",
        Station::Bridge => "conning_deck_camera",
        Station::Uzo => "uzo_camera",
        Station::Binoculars => "binocular_camera",
        Station::DeckGun => "deckgun_camera",
        Station::FlakGun => "flakgun_camera",
        Station::CommandRoom => "interior_fore_camera",
        Station::RadioRoom => "interior_radio_camera",
        _ => return None,
    })
}

impl Game {
    /// The command of the view shown (a room's eye point, else the station).
    fn view_command(&self) -> Option<&'static str> {
        self.scene
            .interiors
            .place()
            .and_then(place_command)
            .or_else(|| station_command(self.station()))
    }

    /// The right mouse button: back to the `GoBack=` view of the view shown, else to the
    /// station shown before.
    pub(super) fn go_back_view(&mut self, sound: Option<&mut GameAudio>) {
        let target = self
            .view_command()
            .and_then(|c| self.input.keymap.go_back(c).map(|t| (c, t.to_string())))
            .filter(|(c, t)| c != t)
            .and_then(|(_, t)| crate::keymap::command_resolved(&t));
        match target {
            Some(resolved) => {
                self.resolved_key(resolved, sound);
            }
            None => self.previous_station(),
        }
        self.hud.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_room_camera_of_the_data_has_a_command() {
        // Each eye point a command names comes back to that command.
        for c in [4, 12, 13, 15, 16, 21, 22, 24] {
            let name = camera_command(c).unwrap();
            assert_eq!(
                opensh_player::view::eye_point_of_command(name),
                Some(c),
                "{name}"
            );
        }
        assert_eq!(place_command(Place::Camera(22)), Some("hydrophone_view"));
        assert_eq!(
            station_command(Station::Bridge),
            Some("conning_deck_camera")
        );
        assert_eq!(station_command(Station::Crew), None);
    }
}
