//! One game frame ([`Game::redraw`]), stage by stage: the simulation's news, the cameras,
//! the scene moved to the shown time, the maps' navigator, the original HUD (before the
//! camera: its optic opening sets the camera's field and aim), the guns and the camera,
//! the sound, the 3D scene, the HUD layer, lighting and the render.

use super::scene::SceneInput;
use super::*;
use crate::view::ViewFrame;
use opensh_sim::pose::UnitPose;

/// The original HUD's frame: its draw list, the optic's opening and the map page's view.
type HudFrame = (
    opensh_ui::draw::DrawList,
    Option<opensh_ui::hud::ViewArea>,
    Option<opensh_ui::hud::MapView>,
);

impl Game {
    /// Draws a frame of the game into `surface` (`None`: offscreen, for tests).
    pub(super) fn redraw(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        surface: Option<&mut WindowSurface>,
        mut sound: Option<&mut GameAudio>,
    ) -> Result<()> {
        let perf = crate::perf::scope(crate::perf::Stage::Sim);
        self.drain(sound.as_deref_mut());
        self.run_script();
        drop(perf);
        if self.memory.tick(|| renderer.gpu_memory()) {
            crate::memory::log_gpu_allocations(renderer.gpu_allocations());
        }
        let now = Instant::now();
        let dt = self.last_frame.map(|t| (now - t).as_secs_f32().min(0.25));
        self.last_frame = Some(now);
        self.move_cameras(dt);
        let Some(snap) = self.link.latest() else {
            return Ok(());
        };
        self.apply_interior(renderer, vfs, &snap);
        self.place_periscope_eye(&snap);
        // The display clock: smooth simulation time for poses, sea and effects.
        self.link.interp.advance(now);
        let mut poses = self.link.interp.poses();
        let at = self.link.shown_time();
        let rate = self.link.interp.rate();
        let scene_sound = sound.as_deref_mut();
        // Docked in a career port: the bridge watch's harbour states (`InHarbor` at a home
        // base, `InHarborNeutral` at a foreign port), no contacts.
        let docked = self.board.as_ref().and_then(|b| b.docked());
        self.scene
            .crews
            .set_harbour(crate::world::crew::cues::Harbour::of_port(docked));
        self.scene
            .advance(vfs, &snap, &mut poses, at, rate, dt, scene_sound);
        self.map
            .set_attack_plot(self.scene.combat_view.attack.clone());
        // The navigator follows the plotted course whether or not a map is shown.
        let out = self.map.update(&snap);
        self.apply_map(out);
        self.follow_lock(&snap, &poses);
        let player = snap.player.as_ref().map(|p| p.id);
        let size = self.size;
        let time = self.link.shown_time();
        let (w, h) = (size.width.max(1), size.height.max(1));
        // The original HUD first: its optic opening sets the camera's field and aim.
        let hud_frame = self.build_hud_frame(&snap, time, dt, (w, h));
        // The original map page brings its own tool buttons (their clicks come as
        // `MapTool` commands): the chart then drops OpenSH's strip, panel and scale bar.
        self.map
            .set_page(hud_frame.as_ref().and_then(|f| f.2.as_ref()));
        let optic_area = hud_frame
            .as_ref()
            .and_then(|f| f.1)
            .filter(|_| self.view.optic().is_some() && self.station_is_optic());
        self.view.optic_radius = match &optic_area {
            Some(a) => crate::game_hud::optic_radius_of(a, h),
            None => crate::periscope::optic_radius(size.width, size.height),
        };
        self.scene.lay_guns(&mut self.view, &snap, &poses, time, dt);
        let mut frame = self.view.frame(&poses, player);
        if let Some(a) = &optic_area
            && frame.mode.first_person()
        {
            crate::game_hud::aim_camera(&mut frame.camera, a.rect, w, h);
        }
        if let Some(sound) = sound {
            self.update_sound(sound, &snap, &poses, &frame, time, dt);
        }
        let built = self.scene.build(
            renderer,
            vfs,
            &SceneInput {
                snap: &snap,
                poses: &poses,
                frame: &frame,
                view: &self.view,
                info: &self.info,
                time,
                dt,
            },
        );
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        self.update_event_cam(renderer, &poses, &frame, time);
        if let Some((list, _, _)) = hud_frame {
            let _tag = crate::memory::scope(crate::memory::Tag::HUD);
            let _perf = crate::perf::scope(crate::perf::Stage::HudUpload);
            self.present_hud(renderer, vfs, &snap, &list, optic_area, now)?;
        } else if self.hud.due(now) {
            self.draw_text_hud(renderer, vfs, &snap, frame.bearing, now);
        }
        let blur = self.link.latest().map_or(0.0, |s| {
            crate::periscope::scene_blur(&self.view, &s, size.height as f32)
        });
        renderer.set_scene_blur(blur);
        let input = SceneInput {
            snap: &snap,
            poses: &poses,
            frame: &frame,
            view: &self.view,
            info: &self.info,
            time,
            dt,
        };
        let desc = self.scene.compose(renderer, &input, built);
        let _perf = crate::perf::scope(crate::perf::Stage::Render);
        match surface {
            Some(s) => renderer.render_to_surface(s, &desc)?,
            None => drop(renderer.render_image(&desc, w, h)?),
        }
        if std::mem::take(&mut self.input.screenshot) {
            save_screenshot(renderer, &desc, w, h);
        }
        self.frame_stats.record(now.elapsed().as_secs_f32() * 1e3);
        Ok(())
    }

    /// The free, ship and interior free cameras move with the held keys (every frame: an
    /// idle frame resets the held-key ramps).
    fn move_cameras(&mut self, dt: Option<f32>) {
        let input = &self.input;
        if self.view.mode == ViewMode::Free && !self.map.is_open() {
            let m = input
                .keymap
                .free_move(&input.held, input.shift, input.ctrl, input.dragging);
            // Every frame: an idle frame resets the held-key ramps.
            self.view.fly(m, f64::from(dt.unwrap_or(0.0)).max(1e-6));
        }
        if self.view.mode == ViewMode::Ship && !self.map.is_open() {
            let m = input
                .keymap
                .free_move(&input.held, input.shift, input.ctrl, input.dragging);
            self.view.ship_move(m.rise, f64::from(dt.unwrap_or(0.0)));
        }
        // The command room's free camera (Shift+F2) flies through the room.
        if self.scene.interiors.is_free() && !self.map.is_open() {
            let m = input
                .keymap
                .free_move(&input.held, input.shift, input.ctrl, input.dragging);
            self.scene.interiors.fly(m, dt.unwrap_or(0.0));
        }
    }

    /// The periscope camera's height, and the optic's eye at its scope's drawn head
    /// (`World::mast_head`).
    fn place_periscope_eye(&mut self, snap: &Snapshot) {
        if let Some(p) = &snap.player {
            self.view.periscope_height = crate::session::periscope_camera_height(p, self.view.mode);
            // The optic looks from its scope's drawn head (`World::mast_head`).
            let scope = crate::session::periscope_scope(self.view.mode);
            self.view.periscope_eye = snap
                .units
                .get(p.id.index())
                .and_then(|u| self.scene.world.mast_head(u, scope))
                .map(|h| h.as_dvec3());
        }
    }

    /// The original HUD's frame for `snap` at `time` (`None`: the text HUD).
    fn build_hud_frame(
        &mut self,
        snap: &Snapshot,
        time: f64,
        dt: Option<f32>,
        (w, h): (u32, u32),
    ) -> Option<HudFrame> {
        let log_lines = self
            .hud
            .ghud
            .as_mut()?
            .log_lines
            .of(&self.log, &self.info)
            .clone();
        let model = self.hud_model(snap, time, &log_lines);
        let eyepiece =
            crate::eyepiece::EyepieceInput::of(self.station(), snap.player.as_ref(), time);
        self.hud.ghud.as_mut().map(|g| {
            g.eyepiece.observe(eyepiece);
            g.tick(dt.unwrap_or(0.0));
            let _perf = crate::perf::scope(crate::perf::Stage::HudBuild);
            let list = crate::memory::with_tag(crate::memory::Tag::HUD, || g.frame(model, w, h));
            (list, g.view_area(), g.map_view())
        })
    }

    /// The sound of the frame, heard from the camera (inside the hull at a station screen).
    fn update_sound(
        &self,
        sound: &mut GameAudio,
        snap: &Snapshot,
        poses: &[UnitPose],
        frame: &ViewFrame,
        time: f64,
        dt: Option<f32>,
    ) {
        let _perf = crate::perf::scope(crate::perf::Stage::Audio);
        // Station screens put the listener inside the hull.
        let station = self.map.is_open() || self.crew.open || self.attack.book.open;
        let audio = AudioFrame {
            snapshot: snap,
            poses,
            ears: frame.ears(station),
            compression: self.link.compression,
            paused: self.link.paused,
            time,
        };
        crate::memory::with_tag(crate::memory::Tag::SOUND, || {
            sound.update(&audio, dt.unwrap_or(0.0))
        });
    }
}

/// The frame `desc` again, offscreen (one extra render), written as a PNG (the Print
/// Screen key).
fn save_screenshot(renderer: &mut Renderer, desc: &FrameDesc<'_>, w: u32, h: u32) {
    match renderer.render_image(desc, w, h) {
        Ok(img) => {
            let path = crate::headless::screenshot_path();
            match crate::headless::save_image(&path, &img) {
                Ok(()) => tracing::info!("screenshot: {}", path.display()),
                Err(e) => tracing::warn!("screenshot: {e:#}"),
            }
        }
        Err(e) => tracing::warn!("screenshot: {e}"),
    }
}
