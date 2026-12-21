//! What the menus ask for, and the window's input to them; a patrol save's load from the
//! menus to the running game (the later saves it discards go only once the game runs, a
//! refused load keeps them and says why) and what the crash report learns of a game.

use super::*;

impl Shell {
    /// Acts on what the menus asked for.
    pub(in crate::window) fn menu_actions(
        &mut self,
        event_loop: &ActiveEventLoop,
        actions: Vec<UiAction>,
    ) {
        for action in actions {
            let result = match action {
                UiAction::StartMission(_) | UiAction::StartCareer(_) => {
                    match crate::menu::Launch::of(&action) {
                        Some(launch) => {
                            tracing::info!(
                                "starting {}, realism {} %",
                                launch.describe(),
                                self.realism.percentage(launch.realism())
                            );
                            self.start_loading(Some(launch), None)
                        }
                        None => Ok(()),
                    }
                }
                // Multiplayer pages: `crate::net_game`, `net.rs`.
                UiAction::Net(a) => self.net_action(a),
                UiAction::ResumeGame => {
                    self.resume_game();
                    Ok(())
                }
                UiAction::EndMission => {
                    // Refused while submerged: the page stays closed, the game goes on.
                    if self.leave_patrol_at_sea() {
                        self.end_mission();
                    } else {
                        self.resume_game();
                    }
                    Ok(())
                }
                UiAction::SettingsChanged(s) => {
                    self.apply_settings(s);
                    Ok(())
                }
                UiAction::Quit => {
                    event_loop.exit();
                    Ok(())
                }
                UiAction::Entered(name) => {
                    tracing::debug!("menu: {name}");
                    Ok(())
                }
                UiAction::SaveGame { name, exit } => {
                    let saved = self.save_game(&name).is_ok();
                    if exit && saved {
                        self.end_mission();
                    } else {
                        // Back to the game, the result in its message log.
                        self.resume_game();
                    }
                    Ok(())
                }
                UiAction::LoadGame { path, discard } => {
                    if let Err(reason) = self.load_saved(&path, discard) {
                        self.tell_load_refused(reason);
                    }
                    Ok(())
                }
                UiAction::SaveReplay { name } => {
                    self.save_replay(&name);
                    // Back to the game, the result in its message log.
                    self.resume_game();
                    Ok(())
                }
                UiAction::PlayReplay { path, from } => {
                    self.play_replay(&path, from);
                    Ok(())
                }
                UiAction::ContinueMission => {
                    // Carried out with the next tick, as the game resumes (`ResumeGame`).
                    if let Some(b) = self.game.as_ref().and_then(|g| g.board.as_ref()) {
                        b.request(opensh_hud::game_hud::PatrolRequest::ContinueMission);
                    }
                    Ok(())
                }
                UiAction::EndPatrolAtPort => {
                    if let Some(b) = self.game.as_ref().and_then(|g| g.board.as_ref()) {
                        b.request(opensh_hud::game_hud::PatrolRequest::EndAtPort);
                    }
                    self.resume_game();
                    Ok(())
                }
                UiAction::KeysChanged(changed) => {
                    self.save_keys(changed);
                    Ok(())
                }
                UiAction::OpenVideo(path) => {
                    open_in_system_player(&path);
                    Ok(())
                }
                UiAction::NotAvailable(name) => {
                    tracing::info!("menu: {name} is not available in OpenSH yet");
                    Ok(())
                }
            };
            if let Err(e) = result {
                tracing::error!("{e:#}");
                eprintln!("error: {e:#}");
                self.load = None;
                let _ = self.open_menu();
            }
        }
    }
    /// The game made at a load's end runs (`loading.rs`): a loaded patrol save's later
    /// saves move to the discarded saves (`crate::saves::PendingLoad`), and the crash
    /// report learns the data profile and how to write the game's emergency save
    /// (`crate::crash`).
    pub(in crate::window) fn game_started(&mut self) {
        if let Some(load) = self.save_load.take() {
            load.succeeded();
        }
        let profile = crate::campaign::career::save_profile(&self.vfs, self.rules.profile);
        crate::crash::set_profile(&profile.describe());
        let dir = crate::saves::saves_dir(self.config.as_deref());
        let saver: Option<crate::crash::EmergencySave> = match (&self.game, &self.source, dir) {
            (Some(game), Some(source), Some(dir)) => {
                let control = game.link.sim.control();
                let source = source.clone();
                Some(Box::new(move || {
                    crate::saves::emergency_save(
                        &control,
                        &source,
                        &profile,
                        &dir,
                        crate::saves::EMERGENCY_WAIT,
                    )
                }))
            }
            _ => None,
        };
        crate::crash::set_emergency_save(saver);
    }

    /// A load failed on the loader or while the game was made (`frames.rs`), for `reason`:
    /// a patrol save's load keeps every save and says why over the menus.
    pub(in crate::window) fn load_failed(&mut self, reason: &str) {
        if let Some(load) = self.save_load.take() {
            load.refused(reason);
            self.tell_load_refused(reason.to_string());
        }
    }

    /// The data's load error line (menu string 3026) with `reason`, in a message box over
    /// the menus.
    fn tell_load_refused(&mut self, reason: String) {
        /// "Error while loading the saved game!" (menu string).
        const LOAD_ERROR: u32 = 3026;
        let title = self.menu_string(LOAD_ERROR);
        match self.front() {
            Ok(front) => front.stack.tell(&front.ui, title, reason),
            Err(e) => tracing::warn!("{title} {reason} ({e:#})"),
        }
    }

    pub(in crate::window) fn menu_input(&mut self, event_loop: &ActiveEventLoop, input: Input) {
        if self.mode != Mode::Menu {
            return;
        }
        let Some(front) = self.front.as_mut() else {
            return;
        };
        // Escape on the main menu over a running game goes back to it (ours; the main
        // menu itself has no back).
        if input == Input::Key(UiKey::Escape)
            && self.game.is_some()
            && front.stack.dialog().is_none()
            && front.stack.current() == MainMenu.name()
        {
            self.resume_game();
            return;
        }
        // The museum's 3D view takes the camera key, and drags and the wheel over its area.
        if front.stack.current() == "museum"
            && let Some(view) = self.modes.museum.as_mut()
            && view.camera_key(&input, &self.modes.museum_keys)
        {
            return;
        }
        if front.stack.current() == "museum"
            && let (Some(view), Some(rect)) = (
                self.modes.museum.as_mut(),
                front
                    .stack
                    .item_rect(opensh_ui::screens::museum::view_item(), &front.ui),
            )
            && view.input(&input, rect)
        {
            return;
        }
        let actions = front.handle(input);
        // Button clicks and check boxes of the menus sound.
        let sounds = front.stack.take_sounds();
        if let Some(audio) = self.sound.as_mut() {
            for s in &sounds {
                crate::window::frame::play_ui_sound(audio, s);
            }
        }
        self.menu_actions(event_loop, actions);
    }
}

/// Opens a data video in the system's own player (the academy's View Tutorial; OpenSH
/// does not play videos). Nothing starts in quiet mode (`OPENSH_QUIET`: no visible
/// windows, no sound). The player is the system's default for the file type.
fn open_in_system_player(path: &std::path::Path) {
    if opensh_core::quiet::from_env() {
        tracing::info!(path = %path.display(), "video player not started (quiet mode)");
        return;
    }
    let mut cmd = if cfg!(windows) {
        std::process::Command::new("explorer.exe")
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else {
        std::process::Command::new("xdg-open")
    };
    match cmd.arg(path).spawn() {
        Ok(_) => tracing::info!(path = %path.display(), "video opened in the system player"),
        Err(e) => tracing::warn!(path = %path.display(), %e, "video player not started"),
    }
}
