use super::*;

impl Shell {
    /// Shows the main menu (with GO TO GAME over a running game) and plays the menu track.
    pub(in crate::window) fn open_menu(&mut self) -> Result<()> {
        // A load abandoned for the menus keeps no shared data.
        self.load_hold = None;
        let running = self.game.is_some();
        let summary = self.game.as_ref().and_then(Game::mission_summary);
        let detected = self.game.as_ref().is_some_and(|g| g.detected);
        if let Some(g) = self.game.as_mut() {
            g.pause_for_menu();
            if let Some(r) = self.running.as_ref() {
                g.input.look.apply(&r.window);
            }
        }
        if running && self.source.is_some() {
            // The original's pause page over a game that can be saved; its Exit Patrol
            // abandons the mission, or surrenders the boat the enemy has detected. Its
            // "Save Replay" keeps the game's recording, if it is recorded.
            let recorded = self
                .game
                .as_ref()
                .is_some_and(|g| g.link.sim.keeps_replay());
            // A career patrol's end page has its own headline and question form.
            let career = self.game.as_ref().is_some_and(|g| g.board.is_some());
            let front = self.front()?;
            front.stack.data.replay_recorded = recorded;
            front.stack.data.career_patrol = career;
            front.pause_menu(summary, detected);
        } else {
            self.front()?.main_menu(running, summary);
        }
        // The museum's scene loads meanwhile, so its page opens on it at once (not under
        // a paused game: its threads keep the CPU).
        if !running {
            self.modes.preload_museum(&self.vfs);
        }
        if let Some(s) = self.sound.as_mut() {
            s.enter_menu();
        }
        self.renderer.set_overlay(None);
        self.mode = Mode::Menu;
        Ok(())
    }

    /// The debriefing page over the paused game (the boat lost: no "Continue mission"; the
    /// game then runs on behind it, the camera circling the wreck, [`Game::show_wreck`]).
    pub(in crate::window) fn open_debrief(
        &mut self,
        model: opensh_ui::screens::debrief::DebriefModel,
    ) -> Result<()> {
        if let Some(g) = self.game.as_mut() {
            if !g.behind_page {
                g.pause_for_menu();
            }
            if let Some(r) = self.running.as_ref() {
                g.input.look.apply(&r.window);
            }
        }
        self.front()?.debrief(model);
        if let Some(s) = self.sound.as_mut() {
            s.enter_menu();
        }
        self.renderer.set_overlay(None);
        self.mode = Mode::Menu;
        Ok(())
    }

    /// The player left the mission (the debriefing's Exit To Menu, also after the boat's
    /// loss): the game ends; its debriefing goes to the log.
    pub(in crate::window) fn end_mission(&mut self) {
        if let Some(mut d) = self.game.as_ref().and_then(|g| g.debriefing()) {
            d.end = d.end.or(Some(opensh_sim::mission::script::EndReason::Quit));
            tracing::info!("mission ended:\n{}", d.to_text());
            // An academy exam: scored and kept on the profile's certificate.
            if let Some(course) = self.modes.exam.take() {
                let mut s = self.settings.clone();
                crate::modes::record_exam(&self.vfs, &mut s, course, &d);
                self.apply_settings(s);
            }
        }
        self.leave_game();
    }

    /// A career patrol left through the pause page's Exit Patrol while it is still going:
    /// the patrol ends at sea, below 100 % realism the boat returning home with the patrol
    /// not completed, at 100 % realism the career abandoned
    /// (`documentation/campaign/careers/requests-at-sea.md`; `CareerRun::request`). The request is
    /// carried out on the simulation thread after its next tick, so the sim runs a moment first.
    /// False when the patrol did not end (submerged: the button cannot be pressed).
    pub(in crate::window) fn leave_patrol_at_sea(&mut self) -> bool {
        let Some(g) = self.game.as_ref() else {
            return true;
        };
        let Some(b) = g.board.as_ref().filter(|b| b.ongoing()) else {
            return true;
        };
        b.request(opensh_hud::game_hud::PatrolRequest::LeaveAtSea);
        g.link.sim.send(crate::sim_thread::SimControl::Pause(false));
        let done = b.wait_ended(std::time::Duration::from_millis(2_000));
        if !done {
            tracing::info!("the patrol was not left (submerged, or not recorded in time)");
        }
        done
    }

    /// Ends the running game, if any: everything mission-scoped is in [`Game`] and goes
    /// with it (the simulation thread is stopped and joined, the sea thread too, the
    /// mission's GPU resources are freed); what outlives missions is reset: the HUD
    /// (kept loaded for the next mission, its state fresh) and the sound (every mission
    /// sound stopped, the menu track playing: [`GameAudio::stop_mission`]), and the crash
    /// reports' emergency save and fidelity (no game). Every way out
    /// of a mission comes through here (Exit To Menu, the boat lost, another mission
    /// started, the career patrol over, a failed load).
    pub(in crate::window) fn leave_game(&mut self) {
        let Some(mut g) = self.game.take() else {
            return;
        };
        // No game left for a crash report to save or name.
        crate::crash::set_emergency_save(None);
        crate::crash::set_fidelity("none");
        // A multiplayer battle: its results from the state before it goes (`net.rs`).
        self.net_left_game(&g);
        // A drag held to the end gives the cursor back.
        g.input.end_drag();
        if let Some(r) = self.running.as_ref() {
            g.input.look.apply(&r.window);
        }
        self.spare_hud = g.release(&mut self.renderer).or(self.spare_hud.take());
        if let Some(s) = self.sound.as_mut() {
            s.stop_mission();
        }
    }

    /// The save source of a game started from the flags.
    pub(in crate::window) fn args_source(&self) -> Option<crate::saves::Source> {
        crate::saves::Source::of_args(&self.args)
    }

    /// A menu line of the data over OpenSH's own (`opensh_formats::lines`; rare: save and
    /// load messages).
    pub(in crate::window) fn menu_string(&self, id: u32) -> String {
        let (table, own) = self
            .front
            .as_ref()
            .map(|f| (f.ui.strings.clone(), f.ui.own.clone()))
            .unwrap_or_default();
        opensh_formats::lines::LineTable::new(table, own)
            .text(id)
            .to_string()
    }

    /// Back to the game from the menu.
    pub(in crate::window) fn resume_game(&mut self) {
        let Some(g) = self.game.as_mut() else {
            return;
        };
        g.resume();
        g.size = self.size;
        self.mode = Mode::Game;
        if let Err(e) = self.renderer.set_ui(None) {
            tracing::warn!("clearing the menu layer: {e}");
        }
        self.drop_menu_art();
    }

    /// Frees the front end's pictures and fonts (GPU and CPU) while a game runs; the menus
    /// load what they draw again when they open (`documentation/game/memory.md`).
    pub(in crate::window) fn drop_menu_art(&mut self) {
        if let Some(f) = self.front.as_mut() {
            f.ui.unload_textures();
        }
        self.gpu.release_all(&mut self.renderer);
    }
}
