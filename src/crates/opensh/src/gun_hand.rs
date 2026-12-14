//! The player's hand on a gun at the deck gun and flak stations (`documentation/game/
//! controls.md`, "Guns"): the player lays the gun himself and fires it
//! (`opensh_sim::guns::GunCommand::Lay` / `Fire`); the data's `Gun_manual_mode` gives the
//! gun back to its crew and takes it again.
//!
//! The mouse (a drag) and the optic keys move where the player wants the gun laid; the
//! simulation trains and elevates the mount there at its own speed within its limits, and
//! the gun view shows where the mount points ([`view_look`]): input feeds the order, the
//! camera follows the gun (`instructions/code-conventions.md`, "Camera state never feeds
//! world state").

use opensh_sim::guns::{GunCommand, GunLay, GunStation, MountPose};

/// A mouse drag turns the wanted lay by this much per pixel (rad) at the first zoom level,
/// divided by the magnification (*ours*: the view's own look speed).
pub const DRAG_RATE: f64 = 0.003;
/// The lay is sent again at least this often while unchanged (s), so a lay lost in a load
/// comes back (*ours*).
pub const RESEND: f64 = 0.5;
/// A held fire key pulls the trigger again this often (s): the data's `Fire_gun` repeats
/// while held (flag `R`); the simulation holds a pull for `TRIGGER_HOLD` (*ours*).
pub const PULL_EVERY: f64 = 0.1;

/// The player's hand on the guns.
#[derive(Debug, Clone, PartialEq)]
pub struct GunHand {
    /// At a gun station the player lays the gun (`true`, entering a station) or leaves it to
    /// the crew (the data's `Gun_manual_mode` toggles).
    pub manual: bool,
    /// The gun the player lays now and where he wants it.
    laid: Option<(GunStation, GunLay)>,
    /// The last lay sent, and seconds since.
    sent: Option<(GunStation, GunLay)>,
    since_sent: f64,
    since_pull: f64,
}

impl Default for GunHand {
    fn default() -> Self {
        Self {
            manual: true,
            laid: None,
            sent: None,
            since_sent: 0.0,
            since_pull: f64::INFINITY,
        }
    }
}

impl GunHand {
    /// The gun laid by hand, if any.
    pub fn laid(&self) -> Option<(GunStation, GunLay)> {
        self.laid
    }

    /// Takes mount `mount` of `station` from where it points now (`pose`), unless the
    /// player already holds it.
    pub fn take(&mut self, station: GunStation, mount: u8, pose: &MountPose) {
        if self
            .laid
            .is_some_and(|(s, l)| s == station && l.mount == mount)
        {
            return;
        }
        self.laid = Some((
            station,
            GunLay {
                mount,
                bearing: pose.train,
                elevation: pose.elevation,
            },
        ));
        self.since_pull = f64::INFINITY;
    }

    /// Lets go of the gun (the crew lays it again once [`GunHand::orders`] has sent it).
    pub fn release(&mut self) {
        self.laid = None;
    }

    /// Turns the wanted lay by `yaw` (rad, + right) and `pitch` (+ up), the elevation held
    /// within the mount's limits (`pose`, *data*); the bearing wraps (the simulation holds
    /// it within the traverse arc).
    pub fn turn(&mut self, yaw: f64, pitch: f64, pose: &MountPose) {
        let Some((_, lay)) = self.laid.as_mut() else {
            return;
        };
        lay.bearing = (lay.bearing + yaw).rem_euclid(std::f64::consts::TAU);
        let (lo, hi) = (pose.limits.0.to_radians(), pose.limits.1.to_radians());
        lay.elevation = (lay.elevation + pitch).clamp(lo, hi.max(lo));
    }

    /// The orders of this frame (`dt` s): the lay when it changed or [`RESEND`] passed, its
    /// release once let go, and a pull of the trigger while `firing` every [`PULL_EVERY`].
    pub fn orders(&mut self, dt: f64, firing: bool) -> Vec<GunCommand> {
        let mut out = Vec::new();
        self.since_sent += dt;
        self.since_pull += dt;
        match (self.laid, self.sent) {
            (None, Some((station, _))) => {
                out.push(GunCommand::Lay { station, lay: None });
                self.sent = None;
            }
            (Some((station, lay)), sent) => {
                // Another station: give the old one back first.
                if let Some((s, _)) = sent.filter(|(s, _)| *s != station) {
                    out.push(GunCommand::Lay {
                        station: s,
                        lay: None,
                    });
                }
                if sent != self.laid || self.since_sent >= RESEND {
                    out.push(GunCommand::Lay {
                        station,
                        lay: Some(lay),
                    });
                    self.sent = self.laid;
                    self.since_sent = 0.0;
                }
                if firing && self.since_pull >= PULL_EVERY {
                    out.push(GunCommand::Fire { station });
                    self.since_pull = 0.0;
                }
            }
            (None, None) => {}
        }
        if !firing {
            self.since_pull = f64::INFINITY;
        }
        out
    }
}

/// At a gun view, turns `view` to where the station's hand-laid mount points (headless
/// runs; the window does it in `Game::gun_hand_frame`); nothing elsewhere or without one.
pub fn look_at_hand(view: &mut crate::view::View, stations: &[opensh_sim::guns::StationView]) {
    use crate::view::ViewMode;
    let (station, rest) = match view.mode {
        ViewMode::DeckGun => (
            GunStation::Deck,
            view.stations.deck_gun.map_or(0.0, |e| e.yaw),
        ),
        ViewMode::Flak => (GunStation::Flak, view.flak().map_or(0.0, |f| f.eye.yaw)),
        _ => return,
    };
    let Some(pose) = stations
        .iter()
        .find(|v| v.station == station)
        .and_then(|v| v.mounts.iter().find(|m| m.hand))
    else {
        return;
    };
    let (look, pitch) = view_look(pose, rest);
    view.look = look;
    view.look_pitch = match view.gun_camera() {
        Some(c) => c.clamp_pitch(pitch),
        None => pitch,
    };
}

/// The gun view's look (rad from the eye's rest direction) and pitch for a mount's pose:
/// the view shows where the gun points.
pub fn view_look(pose: &MountPose, rest_yaw: f64) -> (f64, f64) {
    (
        (pose.train - rest_yaw).rem_euclid(std::f64::consts::TAU),
        pose.elevation,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose(train_deg: f64) -> MountPose {
        MountPose {
            train: train_deg.to_radians(),
            elevation: 0.0,
            traverse: (0.0, 360.0),
            limits: (-10.0, 30.0),
            hand: false,
        }
    }

    #[test]
    fn takes_the_gun_where_it_points_and_turns_within_its_elevation() {
        let mut h = GunHand::default();
        h.take(GunStation::Deck, 0, &pose(40.0));
        let (_, lay) = h.laid().unwrap();
        assert!((lay.bearing.to_degrees() - 40.0).abs() < 1e-9);
        h.turn(-1.0, 2.0, &pose(40.0));
        let (_, lay) = h.laid().unwrap();
        assert!(
            (lay.elevation.to_degrees() - 30.0).abs() < 1e-9,
            "held at the limit"
        );
        assert!(lay.bearing >= 0.0 && lay.bearing < std::f64::consts::TAU);
    }

    #[test]
    fn sends_the_lay_on_change_and_pulls_while_firing() {
        let mut h = GunHand::default();
        h.take(GunStation::Flak, 1, &pose(0.0));
        let o = h.orders(0.016, true);
        assert!(
            matches!(o[0], GunCommand::Lay { station: GunStation::Flak, lay: Some(l) } if l.mount == 1)
        );
        assert!(matches!(
            o[1],
            GunCommand::Fire {
                station: GunStation::Flak
            }
        ));
        // Unchanged and inside the pull interval: nothing.
        assert!(h.orders(0.016, true).is_empty());
        // The pull repeats while held.
        let o = h.orders(PULL_EVERY, true);
        assert_eq!(
            o,
            vec![GunCommand::Fire {
                station: GunStation::Flak
            }]
        );
        // Let go: the gun goes back to the crew.
        h.release();
        assert_eq!(
            h.orders(0.016, false),
            vec![GunCommand::Lay {
                station: GunStation::Flak,
                lay: None
            }]
        );
        assert!(h.orders(1.0, false).is_empty());
    }

    #[test]
    fn moving_to_the_other_station_gives_the_first_back() {
        let mut h = GunHand::default();
        h.take(GunStation::Deck, 0, &pose(0.0));
        h.orders(0.016, false);
        h.take(GunStation::Flak, 0, &pose(0.0));
        let o = h.orders(0.016, false);
        assert_eq!(
            o[0],
            GunCommand::Lay {
                station: GunStation::Deck,
                lay: None
            }
        );
        assert!(matches!(
            o[1],
            GunCommand::Lay {
                station: GunStation::Flak,
                lay: Some(_)
            }
        ));
    }

    #[test]
    fn the_view_looks_where_the_gun_points() {
        let (look, pitch) = view_look(
            &MountPose {
                elevation: 0.2,
                ..pose(100.0)
            },
            90f64.to_radians(),
        );
        assert!((look.to_degrees() - 10.0).abs() < 1e-9);
        assert_eq!(pitch, 0.2);
    }
}
