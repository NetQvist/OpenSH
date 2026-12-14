//! Stations: which one is shown, switching to one (its camera, map, page or room), the
//! attack station's actions and the periscope orders of the station.

use super::*;

impl Game {
    /// Current view bearing (from the newest snapshot, uninterpolated).
    pub(super) fn view_bearing(&self, snap: &Snapshot) -> f64 {
        crate::headless::view_bearing(&self.view, snap)
    }

    /// Applies an attack-station action (keys, panel buttons): sends its TDC orders and
    /// logs its report. A lock in the external view also turns the camera to the target.
    pub(super) fn attack_action(&mut self, action: AttackAction) {
        let Some(snap) = self.link.latest() else {
            return;
        };
        let Some(player) = snap.player.as_ref() else {
            return;
        };
        let ctx = AttackContext {
            snap: &snap,
            view_bearing: self.view_bearing(&snap),
            pick: TargetPick::of_view(&self.view),
        };
        let out = self.attack.apply(action, &ctx, &mut self.fire);
        for command in out.commands {
            self.link.order(player.id, command);
        }
        if let Some(text) = out.message {
            self.log.push(snap.tick, text);
        }
        for text in out.more {
            self.log.push(snap.tick, text);
        }
        if let Some(target) = out.locked
            && self.view.mode == ViewMode::External
            && let Some(c) = snap.contacts.iter().find(|c| c.target == target)
        {
            self.view.yaw = (-c.bearing) as f32;
        }
        self.hud.dirty = true;
    }

    /// While the TDC is locked, an optic follows the target (manual: "lock view to target"),
    /// from the interpolated poses.
    pub(super) fn follow_lock(&mut self, snap: &Snapshot, poses: &[opensh_sim::pose::UnitPose]) {
        if self.view.optic().is_none() {
            return;
        }
        let Some(p) = snap.player.as_ref() else {
            return;
        };
        let Some(target) = p.tdc.and_then(|t| t.tdc.lock) else {
            return;
        };
        let find = |id| poses.iter().find(|q| q.id == id);
        if let (Some(own), Some(t)) = (find(p.id), find(target)) {
            let d = t.position - own.position;
            let bearing = opensh_core::angle::bearing_of(d);
            let pitch = self.view.look_pitch;
            self.view.look_towards(bearing, own.heading);
            self.view.look_pitch = pitch;
        }
    }

    /// Whether a station can be manned now: the bridge and the guns only while the bridge
    /// is above water (`game_hud::station_available`; true without a snapshot yet).
    pub(super) fn station_available(&self, s: Station) -> bool {
        let snap = self.link.latest();
        crate::game_hud::station_available(s, snap.as_ref().and_then(|n| n.player.as_ref()))
    }

    /// Switches to a station the player asked for (key, HUD button): a deck station while
    /// the boat is dived does nothing, as observed (the view stays; no message in the data).
    pub(super) fn pick_station(&mut self, s: Station) {
        if self.station_available(s) {
            self.set_station(s);
        } else {
            tracing::info!("{s:?}: not while submerged");
        }
    }

    /// The boat dived (or a start station is on the dived boat's deck): off the bridge and
    /// the guns to the command room (`game_hud::available_station`).
    pub(super) fn leave_flooded_station(&mut self) {
        let s = self.station();
        if !self.station_available(s) {
            tracing::info!("{s:?}: the bridge is under water, to the command room");
            self.set_station(Station::CommandRoom);
        }
    }

    /// The station shown (from the open screen or the camera).
    pub(super) fn station(&self) -> Station {
        if self.crew.open {
            Station::Crew
        } else if let Some(m) = self.map.screen {
            match m {
                MapScreen::Navigation => Station::NavigationMap,
                MapScreen::Attack => Station::AttackMap,
            }
        } else if let Some(p) = self.hud.page {
            p
        } else {
            crate::game_hud::station_of_view(&self.view, self.hud.external_station)
        }
    }

    /// Switches to a station: its camera, map or screen.
    pub(super) fn set_station(&mut self, station: Station) {
        self.hud.page = None;
        self.attack.weapons_screen = false;
        // Any other station leaves the boat's rooms (the 3D stations below say otherwise).
        self.scene.want_interior = Some(None);
        self.crew.open = false;
        match station {
            Station::NavigationMap => self.map.open(MapScreen::Navigation),
            Station::AttackMap => self.map.open(MapScreen::Attack),
            Station::Crew => {
                let out = self.map.close();
                self.apply_map(out);
                self.crew.open = true;
            }
            Station::MissionOrders | Station::CaptainsLog | Station::RadioMessages => {
                let out = self.map.close();
                self.apply_map(out);
                self.hud.page = Some(station);
            }
            s => {
                let out = self.map.close();
                self.apply_map(out);

                if let Some((mode, zoomed)) = crate::game_hud::station_view(s) {
                    if mode == ViewMode::Free {
                        self.enter_free_camera();
                    } else if mode.gun() {
                        self.view.enter_gun(mode, None);
                    } else {
                        self.view.set_mode(mode);
                        // A periscope keeps the power it was left at (`View::scope_aims`).
                        if mode.scope().is_none() {
                            self.view.zoomed = zoomed;
                        }
                    }
                    self.hud.external_station = s;
                }
                self.scene.want_interior = Some(match s {
                    Station::CommandRoom => Some(crate::interior::Place::CommandRoom),
                    Station::RadioRoom => Some(crate::interior::Place::RadioRoom),
                    _ => None,
                });
            }
        }
        self.input.dragging = false;
        self.limit_compression_off_map();
        self.hud.dirty = true;
    }

    /// Shows or leaves the room asked for by the last station change (needs the
    /// renderer); a boat without the room keeps the outside view and says so once.
    pub(super) fn apply_interior(&mut self, renderer: &mut Renderer, vfs: &Vfs, snap: &Snapshot) {
        let Some(want) = self.scene.want_interior.take() else {
            return;
        };
        let Some(place) = want else {
            self.scene.interiors.leave(renderer);
            return;
        };
        let class = snap
            .player
            .as_ref()
            .and_then(|p| snap.units.get(p.id.index()))
            .map(|u| u.class.clone())
            .unwrap_or_default();
        if let Err(e) = self.scene.interiors.enter(renderer, vfs, &class, place) {
            tracing::warn!("interior: {e:#}");
            let station = if place == crate::interior::Place::RadioRoom {
                Station::RadioRoom
            } else {
                Station::CommandRoom
            };
            self.no_interior_notice(station);
        }
        self.hud.dirty = true;
    }

    /// Switches the camera to the free camera, starting at the current view.
    pub(super) fn enter_free_camera(&mut self) {
        // "No external view": "Only camera modes that are connected to the u-boat will be
        // available" (the option's text, data): the ship camera on the boat instead of the
        // free one (*ours*: the original's answer to F12 then is not observed).
        if self.external_view_restricted() {
            self.view.enter_ship();
            return;
        }
        let poses = self.link.interp.poses();
        let player = self.link.player_id();
        self.view.enter_free(&poses, player);
    }

    /// The remote camera on the newest of the player's weapons in flight (the data's
    /// `Remote_camera`, `crate::remote_cam`): nothing with none in flight or with "No
    /// external view" (a camera away from the boat).
    pub(super) fn enter_remote_camera(&mut self) {
        if self.external_view_restricted() {
            return;
        }
        let time = self.link.shown_time();
        let player = self.link.player_id();
        let from = self.view.mode;
        if self
            .scene
            .remote_cam
            .start(&self.scene.combat_view, player, time, from)
        {
            self.view.set_mode(ViewMode::Remote);
        }
    }

    /// The remote camera's shot for this frame into the view; back to the camera shown
    /// before when its weapons are gone or external views are barred.
    pub(super) fn update_remote_camera(&mut self, poses: &[opensh_sim::pose::UnitPose], time: f64) {
        if self.view.mode != ViewMode::Remote {
            self.view.remote_shot = None;
            self.scene.remote_cam.stop();
            return;
        }
        let shot = if self.external_view_restricted() {
            None
        } else {
            let player = self.link.player_id();
            let scene = &mut self.scene;
            let sea = scene.sea.latest();
            let height = |x: f64, z: f64| sea.map_or(0.0, |s| s.height(glam::DVec2::new(x, z)));
            scene
                .remote_cam
                .shot(time, poses, &scene.combat_view, player, &height)
        };
        match shot {
            Some(s) => self.view.remote_shot = Some(s),
            // A torpedo not in the shown frame yet: the last shot stays.
            None if self.scene.remote_cam.followed().is_some()
                && !self.external_view_restricted() => {}
            None => {
                self.view.remote_shot = None;
                self.scene.remote_cam.stop();
                self.view
                    .set_mode(self.scene.remote_cam.back().unwrap_or(ViewMode::External));
            }
        }
    }

    /// The realism option "No external view" is in effect: no camera away from the boat
    /// (free camera, ship camera or orbit on another unit).
    pub(super) fn external_view_restricted(&self) -> bool {
        self.link.latest().is_some_and(|s| {
            s.player
                .as_ref()
                .is_some_and(|p| p.realism.no_external_view)
        })
    }

    /// Says in the log that the boat's room cannot be shown (once per mission and room):
    /// the command room and radio room then show the external camera around the boat.
    pub(super) fn no_interior_notice(&mut self, s: Station) {
        let bit = if s == Station::CommandRoom { 1 } else { 2 };
        if self.scene.interior_notice & bit != 0 {
            return;
        }
        self.scene.interior_notice |= bit;
        if let Some(snap) = self.link.latest() {
            use crate::text_ids as tx;
            let m = self.log.messages();
            let room = m.text(if bit == 1 {
                tx::COMMAND_ROOM
            } else {
                tx::RADIO_ROOM
            });
            let line = m.line(tx::NO_INTERIOR, &[room]);
            self.log.push(snap.tick, line);
        }
    }

    /// Sets the current station's periscope going up (`Some(true)`) or down: all the way,
    /// unless the key that did it is let go first (`Input::periscope_hold`); `None`
    /// (`GameOp::TogglePeriscope`) raises it fully when it is down, else lowers it.
    pub(super) fn move_periscope(&mut self, up: Option<bool>) {
        let scope = crate::game_hud::station_scope(self.station());
        let step = match up {
            Some(up) => {
                let code = if up {
                    KeyCode::PageUp
                } else {
                    KeyCode::PageDown
                };
                if let Some(action) = periscope_key(code, scope) {
                    self.order(action);
                }
                return;
            }
            None => {
                let ordered = self
                    .link
                    .latest()
                    .and_then(|s| {
                        s.player
                            .as_ref()
                            .map(|p| p.periscopes[scope.index()].ordered)
                    })
                    .unwrap_or(0.0);
                if ordered >= opensh_sim::sensors::periscope::RAISED {
                    -1.0
                } else {
                    1.0
                }
            }
        };
        self.order(Action::Periscope { scope, step });
    }

    /// Stops the station's periscope where it is (Delete).
    pub(super) fn stop_periscope(&mut self) {
        let scope = crate::game_hud::station_scope(self.station());
        if let Some(action) = periscope_key(KeyCode::Delete, scope) {
            self.order(action);
        }
    }

    /// The view is an optic's with nothing over it that takes the arrows (a map, the
    /// recognition manual, the stadimeter, the crew screen): the held arrows turn it.
    pub(super) fn optic_turning(&self) -> bool {
        self.view.optic().is_some()
            && !self.map.is_open()
            && !self.attack.book.open
            && self.attack.stadimeter.is_none()
            && !self.crew.open
            && self.scene.interiors.place().is_none()
    }

    /// The current station looks through an optic page (periscopes, UZO, binoculars).
    pub(super) fn station_is_optic(&self) -> bool {
        matches!(
            self.station(),
            Station::AttackPeriscope | Station::ObsPeriscope | Station::Uzo | Station::Binoculars
        )
    }
}

/// The station shown and the one before it (the data's `Go_back_to_prev_cam`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct StationTrail {
    current: Option<Station>,
    previous: Option<Station>,
}

impl StationTrail {
    /// The station shown this frame: a change makes the last one the previous.
    pub(super) fn observe(&mut self, shown: Station) {
        if self.current != Some(shown) {
            self.previous = self.current;
            self.current = Some(shown);
        }
    }

    /// The station shown before the current one.
    pub(super) fn previous(&self) -> Option<Station> {
        self.previous
    }
}

impl Game {
    /// Back to the station shown before (`Go_back_to_prev_cam`, the packs' numpad 0);
    /// again: forward to the one left (the two swap). A deck station the dived boat cannot
    /// man stays as it is (`pick_station`).
    pub(super) fn previous_station(&mut self) {
        if let Some(s) = self.stations.previous() {
            self.pick_station(s);
        }
    }

    /// The mouse wheel on the radar page where the set puts `Radar_rotate` on it (OAE):
    /// the beam turns [`crate::controls::RADAR_TURN_STEP`] a notch, clockwise for a turn
    /// away (*ours*); true if taken.
    pub(super) fn radar_wheel(&mut self, notches: f32) -> bool {
        let (shift, ctrl) = (self.input.shift, self.input.ctrl);
        if self.hud.radar_page.is_none()
            || !self.input.keymap.wheel_bound("radar_rotate", shift, ctrl)
        {
            return false;
        }
        self.order(Action::RadarTurn(
            f64::from(notches) * crate::controls::RADAR_TURN_STEP,
        ));
        true
    }
}

#[cfg(test)]
mod trail_tests {
    use super::StationTrail;
    use opensh_ui::hud::Station;

    #[test]
    fn the_trail_keeps_the_station_before() {
        let mut t = StationTrail::default();
        assert_eq!(t.previous(), None);
        t.observe(Station::CommandRoom);
        t.observe(Station::CommandRoom);
        assert_eq!(t.previous(), None, "no change yet");
        t.observe(Station::NavigationMap);
        assert_eq!(t.previous(), Some(Station::CommandRoom));
        // Going back swaps them.
        t.observe(Station::CommandRoom);
        assert_eq!(t.previous(), Some(Station::NavigationMap));
    }
}
