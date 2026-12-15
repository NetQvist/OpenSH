//! Saving the running game and loading a patrol save (`crate::saves`).

use super::*;

/// Longest wait for the simulation's capture (it answers between two batches).
const SAVE_ANSWER: Duration = Duration::from_secs(5);

impl Shell {
    /// Saves the running game as `name` in the saves folder (`crate::saves`); the result
    /// goes to the game's message log (the data's saved / save-failed
    /// failed!") and the log file. Refused in danger unless `--save-anywhere`.
    pub(in crate::window) fn save_game(
        &mut self,
        name: &str,
    ) -> Result<std::path::PathBuf, String> {
        /// Saved, save failed (menu strings).
        const SAVED: u32 = 3022;
        const FAILED: u32 = 3023;
        let result = self.write_save(name);
        let text = match &result {
            Ok(path) => {
                tracing::info!("game saved: {}", path.display());
                self.menu_string(SAVED)
            }
            Err(e) => {
                tracing::warn!("save: {e}");
                format!("{} {e}", self.menu_string(FAILED))
            }
        };
        if let Some(g) = self.game.as_mut()
            && let Some(tick) = g.link.latest().map(|s| s.tick)
        {
            g.log.push(tick, text);
            g.hud.dirty = true;
        }
        result
    }

    pub(in crate::window) fn write_save(
        &mut self,
        name: &str,
    ) -> Result<std::path::PathBuf, String> {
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
        let t = Instant::now();
        let (tx, rx) = mpsc::channel();
        // The thread carries out the orders it holds, publishes up to the captured tick
        // and holds still until `captured` is released (`crate::sim_thread::Captured`).
        game.link.sim.send(SimControl::Capture {
            anywhere: self.args.save_anywhere,
            reply: tx,
        });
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
        let mut body = captured.release();
        game.save_parts(&mut body);
        let profile = crate::campaign::career::save_profile(&self.vfs, self.rules.profile);
        let text = crate::saves::compose(&source, "", &body, &profile);
        crate::bench::time("save compose", t.elapsed());
        let path = crate::saves::save_path(&dir, name);
        crate::bench::timed("save write", || crate::saves::write(&path, &text))
            .map_err(|e| format!("{e:#}"))?;
        Ok(path)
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
    /// rebuilt on the loader thread, and the game plays it as `--replay` does.
    pub(in crate::window) fn play_replay(&mut self, path: &std::path::Path) {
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
        let playback =
            crate::replay::Playback::new(replay, crate::replay::data_fingerprint(&self.vfs));
        let launch = crate::menu::Launch::Replay(path.to_path_buf(), source);
        tracing::info!("loading {}", launch.describe());
        if let Err(e) = self.start_loading(Some(launch), None) {
            tracing::error!("{e:#}");
            self.load = None;
            let _ = self.open_menu();
            return;
        }
        // Taken by the game made at the load's end (`replay_mode`).
        self.replay = Some(Box::new(playback));
    }

    /// Loads the quick save, if there is one (the running game ends).
    pub(in crate::window) fn quick_load(&mut self) {
        let Some(dir) = crate::saves::saves_dir(self.config.as_deref()) else {
            return;
        };
        self.load_saved(&crate::saves::save_path(&dir, crate::saves::QUICK_SAVE));
    }

    /// Loads a patrol save: its header is read here (a broken file is reported in the
    /// game's log and the game goes on), the scenario on the loader thread.
    pub(in crate::window) fn load_saved(&mut self, path: &std::path::Path) {
        /// The load error (menu string).
        const LOAD_ERROR: u32 = 3026;
        let profile = crate::campaign::career::save_profile(&self.vfs, self.rules.profile);
        let file =
            match crate::bench::timed("save file read", || crate::saves::read(path, &profile)) {
                Ok(f) => f,
                Err(e) => {
                    tracing::warn!("{e:#}");
                    let text = format!("{} {e:#}", self.menu_string(LOAD_ERROR));
                    if let Some(g) = self.game.as_mut()
                        && let Some(tick) = g.link.latest().map(|s| s.tick)
                    {
                        g.log.push(tick, text);
                        g.hud.dirty = true;
                    }
                    return;
                }
            };
        let mut parts = opensh_save::SaveDoc::new();
        for s in file.doc.sections() {
            if s.name.starts_with("game ") {
                parts.push_section(s.clone());
            }
        }
        let launch = crate::menu::Launch::Saved(path.to_path_buf(), file.source);
        tracing::info!("loading {}", launch.describe());
        if let Err(e) = self.start_loading(Some(launch), None) {
            tracing::error!("{e:#}");
            self.load = None;
            let _ = self.open_menu();
            return;
        }
        self.pending_game = Some(parts);
    }
}
