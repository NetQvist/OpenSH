use super::*;

impl ApplicationHandler for Shell {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_none()
            && let Err(e) = self.start(event_loop)
        {
            self.error = Some(e);
            event_loop.exit();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // A minimized window gets no redraws (and has no size to draw at): the loading
        // goes on without its screen, else it would wait until the window is restored.
        if self.mode == Mode::Loading && (self.size.width == 0 || self.size.height == 0) {
            let now = Instant::now();
            let dt = self
                .last_frame
                .map_or(0.0, |t| (now - t).as_secs_f32().min(0.25));
            self.last_frame = Some(now);
            if let Err(e) = self.loading_frame(dt, false) {
                self.error = Some(e);
                event_loop.exit();
                return;
            }
            event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);
            return;
        }
        // Nor does a running game: its news is still taken (log, effects and sound keep in
        // step; the simulation's mailbox and waiting events stay small,
        // `crate::sim_thread`).
        if self.mode == Mode::Game && (self.size.width == 0 || self.size.height == 0) {
            if let Some(g) = self.game.as_mut() {
                g.drain(self.sound.as_mut());
            }
            event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
                Instant::now() + MINIMISED_DRAIN,
            ));
            return;
        }
        self.pace_frames(event_loop);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if self.perf.key(&event) {
            return;
        }
        if let WindowEvent::ModifiersChanged(m) = &event {
            self.modifiers = (m.state().shift_key(), m.state().control_key());
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                self.size = size;
                if let Some(run) = self.running.as_mut() {
                    run.surface.resize(&self.renderer, size.width, size.height);
                }
                if let Some(g) = self.game.as_mut() {
                    g.size = size;
                    g.hud.dirty = true;
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.redraw(event_loop) {
                    self.redraw_failed(event_loop, e);
                }
            }
            event if self.mode == Mode::Menu => self.menu_window_event(event_loop, event),
            event if self.mode == Mode::Game => self.game_window_event(event),
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _: &ActiveEventLoop,
        _: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        // Raw mouse motion turns the view of a held drag (`opensh_app::drag_look`).
        if let winit::event::DeviceEvent::MouseMotion { delta: (dx, dy) } = event
            && self.mode == Mode::Game
            && let (Some(game), Some(r)) = (self.game.as_mut(), self.running.as_ref())
        {
            game.raw_motion(dx, dy);
            game.input.look.apply(&r.window);
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.leave_game();
    }
}

impl Shell {
    /// A window event while the menus are up: the pointer, wheel and keys go to the menus.
    fn menu_window_event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                let (x, y) = self.cursor;
                self.menu_input(event_loop, Input::PointerMoved { x, y });
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let (x, y) = self.cursor;
                let input = match state {
                    ElementState::Pressed => Input::PointerDown { x, y },
                    ElementState::Released => Input::PointerUp { x, y },
                };
                self.menu_input(event_loop, input);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y.round() as i32,
                    MouseScrollDelta::PixelDelta(p) => -(p.y / 40.0).round() as i32,
                };
                let (x, y) = self.cursor;
                self.menu_input(event_loop, Input::Wheel { x, y, lines });
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let Some(chord) = self.menu_chord(&event) {
                    self.menu_input(event_loop, chord);
                }
                if let Some(input) = menu_key(&event) {
                    self.menu_input(event_loop, input);
                }
            }
            // Modifier state stays current for the game underneath.
            e @ (WindowEvent::ModifiersChanged(_) | WindowEvent::Focused(_)) => {
                if let Some(g) = self.game.as_mut() {
                    g.window_event(e, None);
                    if let Some(r) = self.running.as_ref() {
                        g.input.look.apply(&r.window);
                    }
                }
            }
            _ => {}
        }
    }

    /// A window event while the game runs: the game takes it, then what it asks for.
    fn game_window_event(&mut self, event: WindowEvent) {
        // A battle's chat key (`net.rs`).
        if self.net_chat_key(&event) {
            return;
        }
        let Some(game) = self.game.as_mut() else {
            return;
        };
        let signal = game.window_event(event, self.sound.as_mut());
        // The menu, a load or the debriefing ends a drag (the cursor shown again).
        if signal != GameSignal::None {
            game.input.end_drag();
        }
        if let Some(r) = self.running.as_ref() {
            game.input.look.apply(&r.window);
        }
        // A map tool's picture stands in for the cursor (back for the menu).
        let cursor = if signal == GameSignal::Menu {
            game.map.reset_cursor();
            Some(true)
        } else {
            game.map.take_cursor_change()
        };
        if let (Some(visible), Some(r)) = (cursor, self.running.as_ref()) {
            r.window.set_cursor_visible(visible);
        }
        if let Some(r) = self.running.as_ref() {
            if signal == GameSignal::Menu {
                game.clear_hover();
            }
            set_pointer(game, r);
        }
        if let Some(d) = game.spotting.take_changed() {
            let mut s = self.settings.clone();
            s.spotting = d;
            self.apply_settings(s);
        }
        match signal {
            GameSignal::Menu => {
                if let Err(e) = self.open_menu() {
                    tracing::error!("opening the menu: {e:#}");
                }
            }
            GameSignal::Debrief => {
                let summary = self.game.as_ref().and_then(Game::mission_summary);
                if let Some(model) = summary
                    && let Err(e) = self.open_debrief(model)
                {
                    tracing::error!("opening the debriefing: {e:#}");
                }
            }
            GameSignal::NetFinal => self.net_final_key(),
            GameSignal::NetSpectator => self.net_spectator_key(),
            GameSignal::None => {}
        }
    }
}

impl Shell {
    /// Ends the run after a failed redraw. A lost graphics device leaves the simulation
    /// thread unharmed, so the running patrol is saved first (`crash::emergency_save_now`)
    /// and the log names the save next to the loss.
    pub(in crate::window) fn redraw_failed(
        &mut self,
        event_loop: &ActiveEventLoop,
        e: anyhow::Error,
    ) {
        let lost = e.chain().any(|c| {
            matches!(
                c.downcast_ref::<opensh_render::RenderError>(),
                Some(opensh_render::RenderError::DeviceLost(_))
            )
        });
        if lost {
            match crate::crash::emergency_save_now() {
                Some(Ok(path)) => {
                    tracing::error!("{e:#}; the patrol was saved to {}", path.display());
                }
                Some(Err(why)) => tracing::error!("{e:#}; the patrol was not saved: {why}"),
                None => tracing::error!("{e:#}"),
            }
        }
        self.error = Some(e);
        event_loop.exit();
    }
}
