//! Saving the running game and loading a patrol save (`crate::saves`).

use super::*;

/// Longest wait for the simulation's capture (it answers between two batches).
const SAVE_ANSWER: Duration = Duration::from_secs(5);

impl Shell {
    /// Saves the running game as `name` in the saves folder (`crate::saves`; an ironman
    /// career's save goes to its one save); the result goes to the game's message log and
    /// the log file (`Shell::save_to`). Never refused for danger.
    pub(in crate::window) fn save_game(
        &mut self,
        name: &str,
    ) -> Result<std::path::PathBuf, String> {
        self.save_to(&crate::saves::SaveTarget::Named(name.to_string()))
    }

    /// Captures the running game and writes it where `target` says
    /// (`crate::saves::SaveTarget::place`; `Ok(None)`: nothing to write).
    pub(in crate::window) fn write_save(
        &mut self,
        target: &crate::saves::SaveTarget,
    ) -> Result<Option<crate::saves::Placement>, String> {
        let source = self
            .source
            .clone()
            .ok_or_else(|| "this game cannot be saved".to_string())?;
        let dir = crate::saves::saves_dir(self.config.as_deref())
            .ok_or_else(|| "no settings folder to keep saves in".to_string())?;
        let game = self
            .game
            .as_mut()
            .ok_or_else(|| "no game running".to_string())?;
        // A save during a playback takes command there (`crate::replay::take_command`):
        // named with the game time, never from a multiplayer battle's replay.
        let playing = game.link.sim.is_playing();
        if playing && matches!(source, crate::saves::Source::Multiplayer(_)) {
            return Err(crate::replay::CommandRefused::Multiplayer.to_string());
        }
        let t = Instant::now();
        let (tx, rx) = mpsc::channel();
        // The thread carries out the orders it holds, publishes up to the captured tick
        // and holds still until `captured` is released (`crate::sim_thread::Captured`).
        game.link.sim.send(SimControl::Capture { reply: tx });
        let captured = rx
            .recv_timeout(SAVE_ANSWER)
            .map_err(|_| "the simulation did not answer".to_string())?
            .map_err(|e| e.to_string())?;
        crate::bench::time("save capture", t.elapsed());
        let t = Instant::now();
        // The game's part (hull marks, map, log) from the same tick.
        game.drain(self.sound.as_mut());
        let shown = game.link.latest().map(|s| s.tick);
        if shown != Some(captured.tick) {
            tracing::warn!(?shown, captured = ?captured.tick, "save: game part at another tick");
        }
        // The game's state only changes at the next drain: the simulation may go on.
        let captured_tick = captured.tick;
        let mut body = captured.release();
        game.save_parts(&mut body, self.sound.as_ref());
        let profile = crate::campaign::career::save_profile(&self.vfs, self.rules.profile);
        let mut owner = crate::saves::SaveOwner::of(&source, &body);
        if playing {
            // Taking command branches off the replay: never over an ironman career's one
            // save (that would put the career back to the replay's moment).
            owner.ironman = None;
        }
        // A named save during a playback is named with the game time.
        let commanded;
        let target = match target {
            crate::saves::SaveTarget::Named(n) if playing => {
                commanded =
                    crate::saves::SaveTarget::Named(crate::replay::command_name(n, captured_tick));
                &commanded
            }
            t => t,
        };
        let Some(placed) = target.place(&dir, &owner) else {
            return Ok(None);
        };
        let text = crate::saves::compose(&source, "", &body, &profile);
        crate::bench::time("save compose", t.elapsed());
        crate::bench::timed("save write", || crate::saves::write(&placed.path, &text))
            .map_err(|e| format!("{e:#}"))?;
        Ok(Some(placed))
    }

    /// Keeps the running game's replay as `name` in the replays folder (`crate::replay`):
    /// the recording so far, or the replay played back. The result goes to the game's
    /// message log (the data's saved / failed lines) and the log file.
    pub(in crate::window) fn save_replay(&mut self, name: &str) {
        let result = self.write_replay(name);
        let text = match &result {
            Ok(path) => {
                tracing::info!("replay saved: {}", path.display());
                self.menu_string(opensh_ui::screens::replays::strings::SAVED)
            }
            Err(e) => {
                tracing::warn!("saving the replay: {e}");
                format!(
                    "{} {e}",
                    self.menu_string(opensh_ui::screens::replays::strings::FAILED)
                )
            }
        };
        if let Some(g) = self.game.as_mut()
            && let Some(tick) = g.link.latest().map(|s| s.tick)
        {
            g.log.push(tick, text);
            g.hud.dirty = true;
        }
    }

    fn write_replay(&mut self, name: &str) -> Result<std::path::PathBuf, String> {
        let dir = crate::replay::replays_dir(self.config.as_deref())
            .ok_or_else(|| "no settings folder to keep replays in".to_string())?;
        let game = self
            .game
            .as_ref()
            .ok_or_else(|| "no game running".to_string())?;
        let (tx, rx) = mpsc::channel();
        game.link.sim.send(SimControl::ReplayCopy { reply: tx });
        let replay = rx
            .recv_timeout(SAVE_ANSWER)
            .map_err(|_| "the simulation did not answer".to_string())?
            .ok_or_else(|| "this game is not recorded".to_string())?;
        let profile = crate::campaign::career::save_profile(&self.vfs, self.rules.profile);
        let path = crate::replay::named_path(&dir, name);
        replay
            .write(&path, &profile)
            .map_err(|e| format!("{e:#}"))?;
        Ok(path)
    }

    /// Plays a replay back from the menus (the replay list's Start): its header and data
    /// are checked here (a refused file is reported and the menus stay), its start is
    /// rebuilt on the loader thread, and the game plays it as `--replay` does. A place
    /// `from` seconds after the start is sought here first (`crate::replay::seek`: the
    /// last snapshot before it rebuilt and run forward; the menus wait for it).
    pub(in crate::window) fn play_replay(&mut self, path: &std::path::Path, from: f64) {
        let profile = crate::campaign::career::save_profile(&self.vfs, self.rules.profile);
        let replay = match crate::replay::Replay::read(path, &profile) {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("{e:#}");
                eprintln!("error: {e:#}");
                return;
            }
        };
        let source = replay.source.clone();
        let launch = crate::menu::Launch::Replay(path.to_path_buf(), source);
        tracing::info!("loading {}", launch.describe());
        let (ready, playback) = if from > 0.0 {
            let target = replay.tick_after(from);
            let floor = self.land_data();
            let sought = crate::replay::seek(
                &self.vfs,
                &self.rules,
                replay,
                target,
                &self.tuning,
                floor.as_ref(),
            );
            match sought {
                Ok((loaded, playback)) => (Some(loaded), playback),
                Err(e) => {
                    tracing::warn!("{e:#}");
                    eprintln!("error: {e:#}");
                    return;
                }
            }
        } else {
            let data = crate::replay::data_fingerprint(&self.vfs);
            (None, crate::replay::Playback::new(replay, data))
        };
        if let Err(e) = self.start_loading(Some(launch), ready) {
            tracing::error!("{e:#}");
            self.load = None;
            let _ = self.open_menu();
            return;
        }
        // Taken by the game made at the load's end (`replay_mode`).
        self.replay = Some(Box::new(playback));
    }

    /// Loads a patrol save: its header and check value are read here (a refused file, of a
    /// newer format, other data or damaged, gives the reason, and the running game goes
    /// on), the scenario on the loader thread. The later saves of its run in `discard` wait
    /// in `save_load` until the loaded game runs (`menu.rs`).
    pub(in crate::window) fn load_saved(
        &mut self,
        path: &std::path::Path,
        discard: Vec<std::path::PathBuf>,
    ) -> Result<(), String> {
        self.save_load = None;
        // A running ironman career is saved first, so its one save is its newest state.
        self.ironman_exit_save();
        // An ironman career's older save never loads (it stays on disk).
        if crate::saves::ironman_superseded(path) {
            let reason = self.menu_string(opensh_ui::screens::own::IRONMAN_OLDER);
            tracing::warn!("{}: {reason}", path.display());
            return Err(reason);
        }
        let profile = crate::campaign::career::save_profile(&self.vfs, self.rules.profile);
        let file =
            match crate::bench::timed("save file read", || crate::saves::read(path, &profile)) {
                Ok(f) => f,
                Err(e) => {
                    tracing::warn!("{e:#}");
                    return Err(format!("{e:#}"));
                }
            };
        // The window's parts (`Game::load_parts`).
        let mut parts = opensh_save::SaveDoc::new();
        for name in crate::saves::WINDOW_SECTIONS {
            if let Some(v) = file.doc.get(name) {
                parts.put_value(name, v.clone());
            }
        }
        let launch = crate::menu::Launch::Saved(path.to_path_buf(), file.source);
        tracing::info!("loading {}", launch.describe());
        if let Err(e) = self.start_loading(Some(launch), None) {
            tracing::error!("{e:#}");
            self.load = None;
            let _ = self.open_menu();
            return Err(format!("{e:#}"));
        }
        self.pending_game = Some(parts);
        self.save_load = Some(crate::saves::PendingLoad {
            path: path.to_path_buf(),
            discard,
        });
        Ok(())
    }
}
