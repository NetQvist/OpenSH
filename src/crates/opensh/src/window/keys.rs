//! The game's keys: the key → order tables, the attack station's keys and
//! [`Game::key_pressed`], a table of stages ([`KEY_STAGES`]) a key press goes through.

use super::*;
use opensh_sim::orders::HARD_RUDDER_DEG;

/// The gun orders of a key at a gun station (F10 deck gun, F11 flak): with the player's
/// hand on the gun (`manual`, `crate::gun_hand`) Space fires it (the data's `Fire_gun`;
/// held, it repeats from the frame, `Game::gun_hand_frame`); with the crew laying it Space
/// engages the locked contact (else the one in view) and fires at will, again holds fire
/// (the data's `Lock_guns_target`); Shift+G man the gun / crew below; V next ammunition.
/// `holding`: the station holds fire now.
pub(super) fn gun_keys(
    station: Station,
    code: KeyCode,
    shift: bool,
    holding: bool,
    manual: bool,
) -> Vec<opensh_hud::guns_ui::GunAction> {
    use opensh_hud::guns_ui::GunAction as G;
    use opensh_sim::guns::{FireMode, GunStation};
    let s = match station {
        Station::DeckGun => GunStation::Deck,
        Station::FlakGun => GunStation::Flak,
        _ => return Vec::new(),
    };
    match code {
        KeyCode::Space if manual => vec![G::Fire(s)],
        KeyCode::Space if holding => vec![G::Target(s), G::Mode(s, FireMode::FireAtWill)],
        KeyCode::Space => vec![G::Mode(s, FireMode::Hold)],
        KeyCode::KeyG if shift => vec![G::Man(s, None)],
        KeyCode::KeyV => vec![G::NextAmmo(s)],
        _ => Vec::new(),
    }
}

/// The flak gun position a key picks (the original's `Flakgun_camera`, `A01gun_camera`,
/// `A02gun_camera`: F, T, G).
pub(super) fn flak_seat_key(code: KeyCode) -> Option<crate::station_eye::FlakSeat> {
    use crate::station_eye::FlakSeat;
    Some(match code {
        KeyCode::KeyF => FlakSeat::Main,
        KeyCode::KeyT => FlakSeat::A01,
        KeyCode::KeyG => FlakSeat::A02,
        _ => return None,
    })
}

/// The gun station of a gun page (`flak`: the flak page).
pub(super) fn gun_station(flak: bool) -> opensh_sim::guns::GunStation {
    if flak {
        opensh_sim::guns::GunStation::Flak
    } else {
        opensh_sim::guns::GunStation::Deck
    }
}

/// Why a gun order did nothing (for the log).
pub(super) fn gun_refusal(
    g: opensh_hud::guns_ui::GunAction,
    stations: &[opensh_sim::guns::StationView],
    m: &opensh_gamesound::messages::Messages,
) -> String {
    use crate::text_ids as tx;
    use opensh_hud::guns_ui::GunAction as G;
    if !stations.iter().any(|v| v.station == g.station()) {
        // The data's "No deck gun available!" / "No flak gun available!" (4522, 4523).
        return m.refusal(opensh_hud::officer_gate::no_gun(g.station()));
    }
    match g {
        G::Target(_) => m.text(tx::NO_TARGET_IN_VIEW).into(),
        G::NextAmmo(_) => m.text(tx::NO_MORE_AMMUNITION).into(),
        _ => {
            tracing::debug!("gun order refused: {g:?}");
            m.text(tx::CANNOT_DO).into()
        }
    }
}

/// The periscope keys' order for the station's periscope `scope`: PgUp / PgDn set it going
/// up / down at its own rate (the data's `Rise_periscope` / `Lower_periscope`, flag `R`:
/// while held, the key's release stops it, `Input::periscope_hold`; with Ctrl the data's
/// `Rise_whole_periscope` / `Lower_whole_periscope`: all the way, no holding), Delete
/// stops it where it is (the data's `Stop_periscope`, which no set binds to a key: OpenSH's
/// choice, only where the set's file leaves Delete unbound; the data's `Lower_obs_periscope`
/// takes Delete otherwise, `KeyOp::ObsPeriscope`).
pub(super) fn periscope_key(code: KeyCode, scope: Scope) -> Option<Action> {
    let step = 1.0;
    Some(match code {
        KeyCode::PageUp => Action::Periscope { scope, step },
        KeyCode::PageDown => Action::Periscope { scope, step: -step },
        KeyCode::Delete => Action::PeriscopeStop(scope),
        _ => return None,
    })
}

/// The order a key gives, if any.
pub(super) fn key_action(code: KeyCode, shift: bool) -> Option<Action> {
    let course_step = if shift { 1.0 } else { 10.0 };
    Some(match code {
        KeyCode::Backquote => Action::Telegraph(EngineOrder::Stop),
        KeyCode::Digit1 => Action::Telegraph(EngineOrder::Slow),
        KeyCode::Digit2 => Action::Telegraph(EngineOrder::OneThird),
        KeyCode::Digit3 => Action::Telegraph(EngineOrder::Standard),
        KeyCode::Digit4 => Action::Telegraph(EngineOrder::Full),
        KeyCode::Digit5 => Action::Telegraph(EngineOrder::Flank),
        KeyCode::Digit6 => Action::Telegraph(EngineOrder::SlowAstern),
        KeyCode::Digit7 => Action::Telegraph(EngineOrder::HalfAstern),
        KeyCode::Digit8 => Action::Telegraph(EngineOrder::FullAstern),
        KeyCode::Digit9 => Action::Telegraph(EngineOrder::EmergencyAstern),
        KeyCode::ArrowUp => Action::TelegraphStep(1),
        KeyCode::ArrowDown => Action::TelegraphStep(-1),
        KeyCode::BracketLeft => Action::Rudder(-HARD_RUDDER_DEG),
        KeyCode::BracketRight => Action::Rudder(HARD_RUDDER_DEG),
        KeyCode::Quote => Action::Rudder(0.0),
        KeyCode::ArrowLeft => Action::CourseStep(-course_step),
        KeyCode::ArrowRight => Action::CourseStep(course_step),
        KeyCode::KeyS => Action::Surface,
        // E: "Emergency Surface" in the game's key help (blow ballast).
        KeyCode::KeyE => Action::BlowBallast,
        KeyCode::KeyP => Action::PeriscopeDepth,
        KeyCode::KeyD if shift => Action::DepthStep(-DEPTH_STEP),
        KeyCode::KeyD => Action::DepthStep(DEPTH_STEP),
        KeyCode::KeyA => Action::MaintainDepth,
        KeyCode::KeyC => Action::CrashDive,
        KeyCode::Enter | KeyCode::NumpadEnter => Action::Fire(FireSpec::default()),
        _ => return None,
    })
}

/// One stage of [`Game::key_pressed`]: `Some(signal)` when it took the key (no later stage
/// sees it), `None` to pass it on.
type KeyStage = fn(&mut Game, KeyCode, &mut Option<&mut GameAudio>) -> Option<GameSignal>;

/// The stages a key press goes through, in order (the first that takes it wins).
const KEY_STAGES: [KeyStage; 11] = [
    Game::modal_key,
    Game::shell_key,
    Game::station_key,
    Game::crew_stage_key,
    Game::camera_key,
    Game::map_key,
    Game::attack_stage_key,
    Game::gun_key,
    Game::hydrophone_key,
    Game::order_key,
    Game::plain_key,
];

impl Game {
    /// Attack-station keys (optic views, recognition manual, stadimeter); true if used.
    pub(super) fn attack_key(&mut self, code: KeyCode) -> bool {
        if self.attack.stadimeter.is_some() {
            let step = 0.05f64.to_radians() / f64::from(self.view.magnification());
            match code {
                KeyCode::Escape => self.attack_action(AttackAction::StadimeterCancel),
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    let alpha = self.attack.stadimeter;
                    self.attack_action(AttackAction::Stadimeter(alpha));
                }
                KeyCode::ArrowUp => {
                    self.attack.stadimeter = self.attack.stadimeter.map(|a| a + step)
                }
                KeyCode::ArrowDown => {
                    self.attack.stadimeter = self.attack.stadimeter.map(|a| (a - step).max(0.0))
                }
                _ => return false,
            }
            return true;
        }
        if self.attack.book.open {
            match code {
                KeyCode::Escape | KeyCode::KeyN => {
                    self.attack_action(AttackAction::BookOpen(false))
                }
                KeyCode::ArrowLeft => self.attack_action(AttackAction::BookTurn(-1)),
                KeyCode::ArrowRight => self.attack_action(AttackAction::BookTurn(1)),
                KeyCode::Space => self.attack_action(AttackAction::Identify),
                _ => return false,
            }
            return true;
        }
        match code {
            KeyCode::KeyN => self.attack_action(AttackAction::BookToggle),
            KeyCode::KeyL => self.attack_action(AttackAction::ToggleLock),
            KeyCode::KeyO => self.view.set_mode(ViewMode::ObsPeriscope),
            KeyCode::KeyU => self.view.set_mode(ViewMode::Uzo),
            KeyCode::KeyB => {
                self.view.set_mode(ViewMode::Bridge);
                self.view.zoomed = true;
            }
            _ => return false,
        }
        true
    }

    /// A key press after the key table: `code` with the modifiers in `self.input.shift` /
    /// `self.input.ctrl`, through [`KEY_STAGES`].
    pub(super) fn key_pressed(
        &mut self,
        code: KeyCode,
        mut sound: Option<&mut GameAudio>,
    ) -> GameSignal {
        self.hud.dirty = true;
        for stage in KEY_STAGES {
            if let Some(signal) = stage(self, code, &mut sound) {
                return signal;
            }
        }
        GameSignal::None
    }

    /// The contact dialog is modal: no key works until a line is clicked (observed).
    fn modal_key(&mut self, _: KeyCode, _: &mut Option<&mut GameAudio>) -> Option<GameSignal> {
        self.hud
            .ghud
            .as_ref()
            .is_some_and(|h| h.hud.spotting().is_some())
            .then_some(GameSignal::None)
    }

    /// Debug markers (Shift+F12), quick save and quick load.
    fn shell_key(&mut self, code: KeyCode, _: &mut Option<&mut GameAudio>) -> Option<GameSignal> {
        if code == KeyCode::F12 && self.input.shift {
            self.scene.markers = !self.scene.markers;
            return Some(GameSignal::None);
        }
        // Quick save and load (ours; Shift+F5 and Shift+F9 are free in the command tables
        // of all three data sets).
        if self.input.shift && !self.input.ctrl && code == KeyCode::F5 {
            return Some(GameSignal::QuickSave);
        }
        if self.input.shift && !self.input.ctrl && code == KeyCode::F9 {
            return Some(GameSignal::QuickLoad);
        }
        None
    }

    /// The original HUD's station keys.
    fn station_key(&mut self, code: KeyCode, _: &mut Option<&mut GameAudio>) -> Option<GameSignal> {
        // Shift+F2: the command room's free camera, from the periscope column.
        if self.hud.ghud.is_some() && !self.input.ctrl && self.input.shift && code == KeyCode::F2 {
            self.set_station(Station::CommandRoom);
            self.scene.want_interior = Some(Some(crate::interior::Place::CommandFree));
            return Some(GameSignal::None);
        }
        if self.hud.ghud.is_some()
            && !self.input.ctrl
            && let Some(s) = opensh_hud::game_hud::station_key(code)
        {
            // F11 again: the next flak gun (the original's "cycle flak cameras").
            if s == Station::FlakGun && self.station() == Station::FlakGun {
                let next = self.view.flak_index + 1;
                self.view.enter_gun(ViewMode::Flak, Some(next));
                return Some(GameSignal::None);
            }
            // The bridge and the guns cannot be manned submerged: the view stays (observed).
            self.pick_station(s);
            return Some(GameSignal::None);
        }
        None
    }

    /// The crew screen's keys ([`Game::crew_key`]).
    fn crew_stage_key(
        &mut self,
        code: KeyCode,
        _: &mut Option<&mut GameAudio>,
    ) -> Option<GameSignal> {
        self.crew_key(code).then_some(GameSignal::None)
    }

    /// Keys the ship and free cameras keep for themselves.
    fn camera_key(&mut self, code: KeyCode, _: &mut Option<&mut GameAudio>) -> Option<GameSignal> {
        // The ship camera takes Home and End (away / closer) and ignores the keys the
        // original does nothing with there (the observer, 2026-12-13).
        if self.view.mode == ViewMode::Ship
            && !self.map.is_open()
            && !self.input.shift
            && matches!(
                code,
                KeyCode::Home
                    | KeyCode::End
                    | KeyCode::PageUp
                    | KeyCode::PageDown
                    | KeyCode::Insert
                    | KeyCode::Delete
            )
        {
            return Some(GameSignal::None);
        }
        // (The free camera's movement keys never get here: `Game::key` keeps them.)
        None
    }

    /// The maps' keys and every Ctrl chord; F2, F3, F4 and F12 also close an open map (and
    /// go on to their views).
    fn map_key(&mut self, code: KeyCode, _: &mut Option<&mut GameAudio>) -> Option<GameSignal> {
        if let Some(out) = self.map.key(code, self.input.ctrl, self.input.shift) {
            self.apply_map(out);
            self.limit_compression_off_map();
            return Some(GameSignal::None);
        }
        if self.input.ctrl {
            // The data's `Deploy_decoys` (Ctrl+J), on every view.
            if code == KeyCode::KeyJ {
                self.order(Action::LaunchDecoy);
            }
            // The data's `Radar_toggle_range` (no set binds a key; ours).
            if code == KeyCode::KeyR
                && let Some(scale) = self.hud.radar_page
            {
                self.hud.radar_page = Some(opensh_hud::radar_page::next_scale(scale));
                self.hud.dirty = true;
            }
            // Ctrl+key belongs to the maps; never fall through to the plain-key orders.
            return Some(GameSignal::None);
        }
        if self.map.is_open()
            && matches!(code, KeyCode::F2 | KeyCode::F3 | KeyCode::F4 | KeyCode::F12)
        {
            let out = self.map.close();
            self.apply_map(out);
            self.limit_compression_off_map();
        }
        None
    }

    /// The attack station's keys ([`Game::attack_key`]) while no map is open.
    fn attack_stage_key(
        &mut self,
        code: KeyCode,
        _: &mut Option<&mut GameAudio>,
    ) -> Option<GameSignal> {
        (!self.map.is_open() && self.attack_key(code)).then_some(GameSignal::None)
    }

    /// The gun stations' keys and the flak gun positions.
    fn gun_key(&mut self, code: KeyCode, _: &mut Option<&mut GameAudio>) -> Option<GameSignal> {
        let holding = |s: Station| {
            let gs = match s {
                Station::DeckGun => opensh_sim::guns::GunStation::Deck,
                _ => opensh_sim::guns::GunStation::Flak,
            };
            self.scene
                .combat_view
                .stations
                .iter()
                .find(|v| v.station == gs)
                .is_none_or(|v| v.mode == opensh_sim::guns::FireMode::Hold)
        };
        let station = self.station();
        let guns = gun_keys(
            station,
            code,
            self.input.shift,
            holding(station),
            self.gun_hand.manual,
        );
        // The player's shot needs the gun's crew (the data's refusal line).
        if let [opensh_hud::guns_ui::GunAction::Fire(s)] = guns[..]
            && self.gun_hand_refused(s)
        {
            return Some(GameSignal::None);
        }
        if !guns.is_empty() {
            for g in guns {
                self.order(Action::Gun(g));
            }
            return Some(GameSignal::None);
        }
        if !self.input.shift
            && let Some(seat) = flak_seat_key(code)
            && let Some(i) = self.view.stations.flak_index(seat)
        {
            if self.station_available(Station::FlakGun) {
                self.set_station(Station::FlakGun);
                self.view.enter_gun(ViewMode::Flak, Some(i));
            }
            return Some(GameSignal::None);
        }
        None
    }

    /// The plain keys' orders ([`key_action`]).
    fn order_key(&mut self, code: KeyCode, _: &mut Option<&mut GameAudio>) -> Option<GameSignal> {
        let action = key_action(code, self.input.shift)?;
        self.order(action);
        Some(GameSignal::None)
    }

    /// The remaining keys: views and pages, else [`Game::boat_key`]; Escape with nothing
    /// to close opens the menu.
    fn plain_key(
        &mut self,
        code: KeyCode,
        sound: &mut Option<&mut GameAudio>,
    ) -> Option<GameSignal> {
        match code {
            KeyCode::F1 => self.toggle_help(),
            // The data's `Toggle_hydrophone_view`: the sound station (`crate::hydrophone`).
            KeyCode::KeyH if !self.input.shift && !self.input.ctrl => self.toggle_hydrophone(),
            // Radar on/off: the data binds no key (`Radar_toggle_on_off`); ours.
            KeyCode::KeyR if self.input.shift => self.order(Action::Radar(None)),
            // The data's `Radar_view` / `Toggle_radar_view`: the radar page.
            KeyCode::KeyR => {
                self.hud.radar_page = self.hud.radar_page.is_none().then_some(0);
                self.hud.dirty = true;
            }
            KeyCode::Escape => {
                if self.help_page_open() {
                    self.toggle_help();
                } else if self.hud.help {
                    self.hud.help = false;
                } else if self.hud.radar_page.take().is_some() {
                    self.hud.dirty = true;
                } else if self.attack.weapons_screen {
                    self.attack.weapons_screen = false;
                } else if self.hud.page.is_some() {
                    self.hud.page = None;
                } else {
                    return Some(GameSignal::Menu);
                }
            }
            KeyCode::F2 => self.view.set_mode(ViewMode::External),
            // Closes the event camera (`notes/manual/controls.md`).
            KeyCode::Slash => self.scene.event_cam.close(),
            // The data's `Focus_on_event_cam`: its window to the whole screen and back (at
            // the guns V is the next ammunition, taken before).
            KeyCode::KeyV if !self.input.shift && !self.input.ctrl => {
                self.scene.event_cam.toggle_focus();
            }
            KeyCode::F12 => self.enter_free_camera(),
            KeyCode::F3 => self.view.set_mode(ViewMode::Periscope),
            KeyCode::F4 => self.view.set_mode(ViewMode::Bridge),
            // `Cam_zoom_cycle` in a room: its fixed zoom steps.
            KeyCode::Tab if self.scene.interiors.place().is_some() => {
                self.scene.interiors.cycle_zoom();
            }
            KeyCode::Tab => self.view.cycle_zoom(),
            // F12 then `,`: the ship camera, fixed on the boat (the observer, 2026-12-13).
            KeyCode::Comma if self.view.mode == ViewMode::Free => self.view.enter_ship(),
            // "No external view": the cameras stay on the boat (`enter_free_camera`).
            KeyCode::Comma | KeyCode::Period if self.external_view_restricted() => {}
            // In the remote camera: the previous / next of the player's weapons in flight.
            KeyCode::Comma | KeyCode::Period if self.view.mode == ViewMode::Remote => {
                let (time, player) = (self.link.shown_time(), self.link.player_id());
                self.scene.remote_cam.cycle(
                    &self.scene.combat_view,
                    player,
                    time,
                    code == KeyCode::Period,
                );
            }
            // In the ship camera `,` steps it to the next ship (observed: it stays the ship
            // camera, on the next ship's starboard side).
            KeyCode::Comma if self.view.mode == ViewMode::Ship => {
                if let Some(snap) = self.link.latest() {
                    let ids: Vec<_> = snap
                        .units
                        .iter()
                        .filter(|u| {
                            u.alive && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine)
                        })
                        .map(|u| u.id)
                        .collect();
                    let current = self.view.ship_focus.or(self.link.player_id());
                    let next = cycle(&ids, current, true);
                    self.view
                        .ship_on(next.filter(|&n| Some(n) != self.link.player_id()));
                }
            }
            KeyCode::Comma | KeyCode::Period => {
                if let Some(snap) = self.link.latest() {
                    // Own boat and ships; torpedoes are not picked (observed: `>` cycles
                    // the boat and the ships only; the event camera follows torpedoes).
                    let ids: Vec<_> = snap
                        .units
                        .iter()
                        .filter(|u| u.kind != UnitKind::Torpedo)
                        .map(|u| u.id)
                        .collect();
                    let current = self.view.focus.or(self.link.player_id());
                    self.view.focus = cycle(&ids, current, code == KeyCode::Period);
                    self.view.set_mode(ViewMode::External);
                }
            }
            _ => self.boat_key(code, sound.as_deref_mut()),
        }
        Some(GameSignal::None)
    }

    /// The boat's keys: tubes, torpedo settings, time, sound, periscope; any other key
    /// leaves the HUD as it was.
    fn boat_key(&mut self, code: KeyCode, sound: Option<&mut GameAudio>) {
        match code {
            KeyCode::KeyZ => self.order(Action::SilentRunning(None)),
            KeyCode::KeyH if self.input.shift => self.order(Action::SonarPing),
            KeyCode::KeyY => {
                let sterns: Vec<bool> = self
                    .link
                    .latest()
                    .and_then(|s| {
                        s.player
                            .as_ref()
                            .map(|p| p.tubes.iter().map(|t| t.stern).collect())
                    })
                    .unwrap_or_default();
                // Y: every tube; Shift+Y: bow tubes; Ctrl+Y: stern tubes.
                let only = if self.input.ctrl {
                    Some(true)
                } else if self.input.shift {
                    Some(false)
                } else {
                    None
                };
                self.fire.cycle_tube(&sterns, only);
                self.sync_tdc();
            }
            KeyCode::KeyQ => self.attack_action(AttackAction::TubeDoor(true)),
            KeyCode::KeyW => self.attack_action(AttackAction::TubeDoor(false)),
            KeyCode::KeyI => self.attack_action(AttackAction::WeaponsScreen(None)),
            KeyCode::Home => {
                self.fire.change_depth(1.0);
                self.sync_tdc();
            }
            KeyCode::End => {
                self.fire.change_depth(-1.0);
                self.sync_tdc();
            }
            KeyCode::Insert => {
                self.fire.next_speed(SPEED_SETTINGS);
                self.sync_tdc();
            }
            KeyCode::NumpadAdd => self.set_compression(true),
            KeyCode::NumpadSubtract => self.set_compression(false),
            KeyCode::Backspace | KeyCode::Pause => self.link.toggle_pause(),
            KeyCode::Backslash | KeyCode::NumpadMultiply => self.sound_key(None, sound),
            KeyCode::PageUp if self.input.shift => self.sound_key(Some(VOLUME_STEP), sound),
            KeyCode::PageDown if self.input.shift => self.sound_key(Some(-VOLUME_STEP), sound),
            KeyCode::KeyX => self.order(Action::Snorkel(None)),
            KeyCode::PageUp => self.move_periscope(Some(true)),
            KeyCode::PageDown => self.move_periscope(Some(false)),
            KeyCode::Delete => self.stop_periscope(),
            _ => self.hud.dirty = false,
        }
    }
}
