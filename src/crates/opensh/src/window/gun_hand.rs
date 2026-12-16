//! The player's hand on a gun in the window (`crate::gun_hand`): at the deck gun (F10) or a
//! flak gun (F11, F / T / G) the player lays the gun with the mouse and the optic keys and
//! fires it with the data's `Fire_gun` key (Space, held to repeat); the view shows where
//! the gun points.

use super::*;
use crate::gun_hand::{DRAG_RATE, view_look};
use opensh_hud::guns_ui::GunAction as G;
use opensh_sim::guns::{GunStation, MountPose};

impl Game {
    /// The gun station shown whose gun the player lays now, with the mount: the deck gun's
    /// first, at the flak the seat's (`View::flak_index`, held to the station's mounts).
    fn hand_mount(&self) -> Option<(GunStation, u8, MountPose)> {
        if !self.gun_hand.manual || self.map.is_open() || self.crew.open {
            return None;
        }
        let station = match self.station() {
            Station::DeckGun => GunStation::Deck,
            Station::FlakGun => GunStation::Flak,
            _ => return None,
        };
        let view = self
            .scene
            .combat_view
            .stations
            .iter()
            .find(|v| v.station == station)?;
        let seat = match station {
            GunStation::Deck => 0,
            GunStation::Flak => self.view.flak_index,
        };
        let mount = seat.min(view.mounts.len().checked_sub(1)?);
        Some((station, mount as u8, view.mounts[mount]))
    }

    /// The gun view's rest direction (rad from the bow): the eye's on the gun model.
    fn gun_rest_yaw(&self) -> f64 {
        match self.view.mode {
            ViewMode::DeckGun => self.view.stations.deck_gun.map_or(0.0, |e| e.yaw),
            ViewMode::Flak => self.view.flak().map_or(0.0, |f| f.eye.yaw),
            _ => 0.0,
        }
    }

    /// Each frame (`dt` s): at a gun laid by hand, the optic keys turn the wanted lay, the
    /// view follows the mount, and the lay and the trigger (the fire key held) go to the
    /// simulation; elsewhere the gun goes back to its crew.
    pub(super) fn gun_hand_frame(&mut self, dt: f64) {
        let firing = match self.hand_mount() {
            Some((station, mount, pose)) => {
                self.gun_hand.take(station, mount, &pose);
                let (yaw, pitch) = self.input.keymap.optic_turn(
                    &self.input.held,
                    self.input.shift,
                    self.input.ctrl,
                );
                if yaw != 0.0 || pitch != 0.0 {
                    let k = crate::keymap::OPTIC_TURN_RATE * dt
                        / f64::from(self.view.magnification()).max(1.0);
                    self.gun_hand.turn(yaw * k, pitch * k, &pose);
                    self.hud.dirty = true;
                }
                let (look, pitch) = view_look(&pose, self.gun_rest_yaw());
                self.view.look = look;
                self.view.look_pitch = match self.view.gun_camera() {
                    Some(c) => c.clamp_pitch(pitch),
                    None => pitch,
                };
                // The data's `Fire_gun`: Space, repeating while held (flag `R`).
                self.input.held.contains(&KeyCode::Space)
            }
            None => {
                self.gun_hand.release();
                false
            }
        };
        for command in self.gun_hand.orders(dt, firing) {
            let action = match command {
                opensh_sim::guns::GunCommand::Lay { station, lay } => G::Lay(station, lay),
                opensh_sim::guns::GunCommand::Fire { station } => G::Fire(station),
                _ => continue,
            };
            self.order(Action::Gun(action));
        }
    }

    /// A mouse drag at a gun laid by hand turns the wanted lay (true), as the view's drag
    /// turns the view elsewhere.
    pub(super) fn gun_hand_drag(&mut self, dx: f32, dy: f32) -> bool {
        let Some((_, _, pose)) = self.hand_mount() else {
            return false;
        };
        let k = DRAG_RATE / f64::from(self.view.magnification()).max(1.0);
        // As the view's drag, never inverted: right turns right, up raises.
        let (yaw, pitch) = crate::view::drag_turn(dx, dy, k);
        self.gun_hand.turn(yaw, pitch, &pose);
        true
    }

    /// The gun station's crew is not at the gun: the refusal line of the data (the deck gun
    /// not crewed, string 654; the flak not active, 655), true if refused.
    pub(super) fn gun_hand_refused(&mut self, station: GunStation) -> bool {
        let manned = self
            .scene
            .combat_view
            .stations
            .iter()
            .any(|v| v.station == station && v.manned);
        if manned {
            return false;
        }
        if let Some(t) = self.link.latest().map(|s| s.tick) {
            let refusal = match station {
                GunStation::Deck => opensh_sim::crew::CrewRefusal::DeckGunNotCrewed,
                GunStation::Flak => opensh_sim::crew::CrewRefusal::FlakNotActive,
            };
            self.log
                .report_asked(t, opensh_gamesound::speech::Report::Refusal(refusal));
        }
        true
    }
}
