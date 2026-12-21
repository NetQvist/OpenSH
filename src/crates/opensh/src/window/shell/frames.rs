use super::*;

impl Shell {
    /// Draws the front end (menus or loading screen) over a blank frame.
    pub(in crate::window) fn draw_front(&mut self, dt: f32) -> Result<()> {
        let (w, h) = (self.size.width.max(1), self.size.height.max(1));
        self.front()?;
        let Some(front) = self.front.as_mut() else {
            return Ok(());
        };
        let _ = front.handle(Input::Tick(dt));
        let mut list = front.draw(w, h);
        // The boat-lost results page lies over the live game (`crate::loss`).
        let wreck = front.stack.current() == "debriefing"
            && front.loading.is_none()
            && self.game.as_ref().is_some_and(|g| g.behind_page);
        let shown = front.stack.data.museum_view.clone();
        // The museum's model under its page (`crate::modes`).
        let museum = (front.stack.current() == "museum" && front.loading.is_none())
            .then(|| {
                front
                    .stack
                    .item_rect(opensh_ui::screens::museum::view_item(), &front.ui)
            })
            .flatten();
        match museum {
            Some(rect) => opensh_ui::screens::museum::cut_hole(&mut list, rect),
            None if self.modes.museum.is_some() => {
                self.modes.close_museum(&mut self.renderer);
                // A game paused under the menu uploads its sea again.
                if let Some(g) = self.game.as_mut() {
                    g.scene.sea_upload.reset();
                }
                // Ready again for the next visit (the scene was freed with the page).
                if self.game.is_none() && self.mode == Mode::Menu {
                    self.modes.preload_museum(&self.vfs);
                }
            }
            None => {}
        }
        self.gpu.set_over(
            &mut self.renderer,
            &list,
            &front.ui.textures,
            w,
            h,
            (museum.is_none() && !wreck).then_some([0, 0, 0]),
        )?;
        // On the GPU now: the CPU copies go (nothing reads them again).
        let gpu = &self.gpu;
        front.ui.textures.release_pixels(|id| gpu.is_uploaded(id));
        let Some(run) = self.running.as_mut() else {
            return Ok(());
        };
        if wreck && let Some(game) = self.game.as_mut() {
            return game.redraw(&mut self.renderer, &self.vfs, Some(&mut run.surface), None);
        }
        let view = museum.and_then(|rect| {
            let aspect = rect.w / rect.h.max(1.0);
            self.modes
                .museum_view(&mut self.renderer, &self.vfs, shown, aspect, None)
                .map(|v| (v, rect))
        });
        match view {
            Some((v, rect)) => {
                let frame = v.frame(&mut self.renderer, &self.vfs, rect, (w, h), dt);
                self.renderer.render_to_surface(&mut run.surface, &frame)?;
            }
            None => self
                .renderer
                .render_to_surface(&mut run.surface, &opensh_render::ui2d::blank_frame())?,
        }
        Ok(())
    }

    /// One loading step and, with `draw`, the loading screen showing its progress.
    pub(super) fn loading_frame(&mut self, dt: f32, draw: bool) -> Result<()> {
        if let Some(s) = self.sound.as_mut() {
            s.update_menu(dt);
        }
        let progress = match self.load_step() {
            Ok(p) => p,
            Err(e) => {
                // Back to the menus with the reason in the log.
                tracing::error!("loading failed: {e:#}");
                eprintln!("error: loading failed: {e:#}");
                self.load = None;
                self.leave_game();
                self.open_menu()?;
                // A refused patrol save keeps every save and says why.
                self.load_failed(&format!("{e:#}"));
                return Ok(());
            }
        };
        if self.mode == Mode::Loading {
            if let Some(l) = self.front.as_mut().and_then(|f| f.loading.as_mut()) {
                l.progress = l.progress.max(progress);
            }
            if draw {
                self.draw_front(dt)?;
            }
        }
        Ok(())
    }

    pub(in crate::window) fn redraw(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        // Frame work not tagged by a subsystem counts as rendering.
        let _tag = crate::memory::scope(crate::memory::Tag::RENDER);
        self.perf.begin_frame();
        let now = Instant::now();
        let dt = self
            .last_frame
            .map_or(0.0, |t| (now - t).as_secs_f32().min(0.25));
        self.last_frame = Some(now);
        self.frame_drawn(now);
        if self.size.width == 0 || self.size.height == 0 {
            return Ok(());
        }
        self.refresh_cursors(event_loop);
        self.net_poll();
        self.hot_reload_frame();
        match self.mode {
            Mode::Menu => {
                if let Some(s) = self.sound.as_mut() {
                    s.update_menu(dt);
                }
                self.draw_front(dt)?;
            }
            Mode::Loading => self.loading_frame(dt, true)?,
            Mode::Game => {
                let (Some(game), Some(run)) = (self.game.as_mut(), self.running.as_mut()) else {
                    return Ok(());
                };
                game.redraw(
                    &mut self.renderer,
                    &self.vfs,
                    Some(&mut run.surface),
                    self.sound.as_mut(),
                )?;
                set_pointer(game, run);
                // A mission whose boat was lost: its debriefing (Exit To Menu only).
                if let Some(model) = game.lost_debrief() {
                    // A battle's boat: observer or return to base (`net.rs`).
                    if self.net_boat_lost()? {
                        return Ok(());
                    }
                    let Some(game) = self.game.as_mut() else {
                        return Ok(());
                    };
                    game.show_wreck();
                    self.open_debrief(model)?;
                    return Ok(());
                }
                // Leaving port, at sea and before docking: the autosaves.
                self.autosave_frame();
                let (Some(game), Some(run)) = (self.game.as_mut(), self.running.as_ref()) else {
                    return Ok(());
                };
                // Docked at a port where a career patrol may end: the dock prompt.
                if let Some(port) = game.board.as_mut().and_then(|b| b.take_dock_prompt()) {
                    let model = game.mission_summary().unwrap_or_default();
                    game.pause_for_menu();
                    game.input.look.apply(&run.window);
                    self.front()?.dock_prompt(model, &port);
                    if let Some(s) = self.sound.as_mut() {
                        s.enter_menu();
                    }
                    self.renderer.set_overlay(None);
                    self.mode = Mode::Menu;
                    return Ok(());
                }
                // A career patrol back in base: the report, then the office.
                if let Some(end) = game.patrol_end.take() {
                    self.leave_game();
                    self.front()?.after_patrol(end.save.as_deref());
                    self.renderer.set_overlay(None);
                    self.mode = Mode::Menu;
                }
            }
        }
        let perf = self
            .game
            .as_ref()
            .map(Game::perf_context)
            .unwrap_or_default();
        self.perf.end_frame(
            &mut self.renderer,
            perf,
            (self.size.width, self.size.height),
        );
        self.frames += 1;
        self.bench_tick(event_loop);
        if self.exit_after.is_some_and(|n| self.frames >= n) {
            println!("presented {} frames", self.frames);
            if let Some(game) = &self.game {
                game.log_memory(&self.renderer, "at exit");
            }
            event_loop.exit();
        }
        Ok(())
    }
}
