//! One game frame ([`Game::redraw`]), stage by stage: the simulation's news, the cameras,
//! the scene moved to the shown time, the maps' navigator, the original HUD (before the
//! camera: its optic opening sets the camera's field and aim), the guns and the camera,
//! the sound, the 3D scene, the HUD layer, lighting and the render. The frame beats the
//! crash report's watchdog while it runs (`crate::crash::frame_begun`).

use super::scene::{SceneClock, SceneInput};
use super::*;
use crate::view::ViewFrame;
use opensh_gamesound::sound_map::DataCamera;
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
        // A frame that runs past the watchdog's time is reported as a freeze.
        let _beat = crate::crash::frame_begun();
        let (now, dt) = self.frame_start(renderer, sound.as_deref_mut());
        let Some(snap) = self.link.latest() else {
            return Ok(());
        };
        self.apply_interior(renderer, vfs, &snap);
        // The station shown, for `Go_back_to_prev_cam`.
        let shown = self.station();
        self.stations.observe(shown);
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
        // The officers' menu opened or closed: its orders for the crew and the rooms'
        // props (the sound man's periscope well).
        let officer = self.hud.ghud.as_ref().and_then(|g| g.hud.officer());
        self.scene.crews.set_officer(officer);
        let clock = SceneClock { at, rate, dt };
        self.apply_compression_switches(renderer, at);
        self.scene
            .advance(vfs, &snap, &mut poses, clock, scene_sound);
        self.map
            .set_attack_plot(self.scene.combat_view.attack.clone());
        // The career's radio contact plot, when it changed: the reported contacts on the
        // navigation map (`documentation/game/maps.md`, "Radio contacts").
        if let Some(plot) = self.board.as_mut().and_then(|b| b.take_radio_plot()) {
            self.map.set_radio_reports(&plot);
            // A group known by radio counts for the smoke report as a sighted one
            // (twoteam/crew_reports_spec_two_team.md 10.1 (A)).
            self.log
                .set_radio_groups(plot.iter().map(|r| r.ships).collect());
        }
        // The attack notepad's identified class of the TDC's locked target is the map's
        // identification of that contact (her sensor shapes, `opensh-map/src/sensor_rings.rs`).
        if let Some(id) = snap
            .player
            .as_ref()
            .and_then(|p| p.tdc)
            .and_then(|t| t.tdc.lock)
            && let Some(page) = self
                .attack
                .notepad
                .ship
                .and_then(|i| self.attack.book.get(i))
            && let Some(u) = snap.unit(id)
        {
            let true_class = page.class.eq_ignore_ascii_case(&u.class);
            self.map.set_identification(id, true_class);
        }
        // The navigator follows the plotted course whether or not a map is shown.
        let out = self.map.update(&snap);
        self.apply_map(out);
        self.follow_lock(&snap, &poses);
        let player = snap.player.as_ref().map(|p| p.id);
        let size = self.size;
        let time = self.link.shown_time();
        let (w, h) = (size.width.max(1), size.height.max(1));
        let (hud_frame, optic_area) = self.hud_stage(&snap, time, dt, (w, h));
        self.scene.lay_guns(&mut self.view, &snap, &poses, time, dt);
        self.update_remote_camera(&poses, time);
        self.view.fit_ship_distance(&snap);
        self.view.advance_sway(&poses, player, time);
        let mut frame = self.view.frame(&poses, player);
        if let Some(a) = &optic_area
            && frame.mode.first_person()
        {
            opensh_hud::game_hud::aim_camera(&mut frame.camera, a.rect, w, h);
        }
        self.update_hover(&poses, &frame);
        self.place_unit_labels(&snap, &poses, &frame, (w, h));
        // The interface sounds asked for since the last frame (clicks, dial turns).
        let ui_sounds = self
            .hud
            .ghud
            .as_mut()
            .map_or_else(Vec::new, |g| g.hud.take_sounds());
        if let Some(sound) = sound {
            for s in &ui_sounds {
                play_ui_sound(sound, s);
            }
            self.update_sound(sound, &snap, &poses, &frame, time, dt);
        }
        self.fly_pennants(vfs, time);
        // An open map's opaque full-screen image hides the 3D view: only the interface is
        // drawn (the world, sea and effects still advance; `documentation/rendering/frame.md`).
        let world_hidden = self.hud.ghud.is_some() && self.map.covers_view(w, h);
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
                hydrophone: &self.hydrophone,
                world_shown: !world_hidden,
            },
        );
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        self.update_event_cam(renderer, &poses, &frame, time);
        if self.input.hide_interface {
            // NumPad Del: the interface is off; the world alone shows.
            renderer.set_ui(None)?;
        } else if let Some((list, _, _)) = hud_frame {
            let _tag = crate::memory::scope(crate::memory::Tag::HUD);
            let _perf = crate::perf::scope(crate::perf::Stage::HudUpload);
            self.present_hud(renderer, vfs, &snap, &list, optic_area, now)?;
        } else if !self.behind_page && self.hud.due(now) {
            self.draw_text_hud(renderer, vfs, &snap, frame.bearing, now);
        }
        super::scene::set_view_filters(
            renderer,
            &self.view,
            &snap,
            size.height,
            world_hidden,
            time,
        );
        let input = SceneInput {
            snap: &snap,
            poses: &poses,
            frame: &frame,
            view: &self.view,
            info: &self.info,
            time,
            dt,
            hydrophone: &self.hydrophone,
            world_shown: !world_hidden,
        };
        let desc = self.scene.compose(renderer, &input, built);
        // The temporal history (TAA, upscaling, motion blur) follows the render origin and
        // starts again when the station changes (`documentation/rendering/temporal.md`).
        renderer.set_view_origin(frame.origin);
        if self.last_view_mode.replace(frame.mode) != Some(frame.mode) {
            renderer.reset_temporal();
        }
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

    /// The frame's start: the simulation's news, the script, the memory report and the
    /// cameras moved by the held keys. Returns the frame's time and the time since the last.
    fn frame_start(
        &mut self,
        renderer: &mut Renderer,
        mut sound: Option<&mut GameAudio>,
    ) -> (Instant, Option<f32>) {
        let perf = crate::perf::scope(crate::perf::Stage::Sim);
        if let Some(s) = sound.as_deref_mut() {
            // No one-shot effects above the data's `SoundEffects` (the events' sounds
            // start in the drain).
            s.set_one_shot_max(Some(self.link.limits.sound_effects));
        }
        self.drain(sound);
        self.run_script();
        drop(perf);
        if self.memory.tick(|| renderer.gpu_memory()) {
            self.log_memory_details(renderer);
        }
        let now = Instant::now();
        let dt = self.last_frame.map(|t| (now - t).as_secs_f32().min(0.25));
        self.last_frame = Some(now);
        self.move_cameras(dt);
        self.input.frame_read();
        // Behind the boat-lost results page the camera circles the wreck.
        if self.behind_page {
            self.view.ship_yaw += crate::loss::WRECK_ORBIT_RATE * dt.unwrap_or(0.0);
        }
        (now, dt)
    }

    /// The original HUD first: its draw list and the optic's opening; the map page and the
    /// optic's radius follow it.
    fn hud_stage(
        &mut self,
        snap: &Snapshot,
        time: f64,
        dt: Option<f32>,
        (w, h): (u32, u32),
    ) -> (Option<HudFrame>, Option<opensh_ui::hud::ViewArea>) {
        let size = self.size;
        // The original HUD first: its optic opening sets the camera's field and aim.
        // None behind the results page: the page is the interface then.
        let hud_frame = if self.behind_page {
            None
        } else {
            self.build_hud_frame(snap, time, dt, (w, h))
        };
        // The original map page brings its own tool buttons (their clicks come as
        // `MapTool` commands): the chart then drops OpenSH's strip, panel and scale bar.
        self.map
            .set_page(hud_frame.as_ref().and_then(|f| f.2.as_ref()));
        let optic_area = hud_frame
            .as_ref()
            .and_then(|f| f.1)
            .filter(|_| self.view.optic().is_some() && self.station_is_optic());
        self.view.optic_radius = match &optic_area {
            Some(a) => opensh_hud::game_hud::optic_radius_of(a, h),
            None => opensh_hud::periscope::optic_radius(size.width, size.height),
        };
        (hud_frame, optic_area)
    }

    /// The free, ship and interior free cameras move with the held keys (every frame: an
    /// idle frame resets the held-key ramps).
    /// What the data's `[TIME COMPRESSION]` switches off above its levels, at shown time
    /// `at`: the crew's animations above `CharacterAnim` (they stand still), the particle
    /// effects above `Particles` (none drawn). The sound's one-shots (`SoundEffects`) are
    /// gated in the sound itself.
    fn apply_compression_switches(&mut self, renderer: &mut Renderer, at: f64) {
        let (c, limits) = (self.link.compression, self.link.limits);
        self.scene.crews.freeze(c > limits.character_anim, at);
        let mut fx = renderer.effects_settings();
        let particles = c <= limits.particles;
        if fx.particles != particles {
            fx.particles = particles;
            renderer.set_effects_settings(fx);
        }
    }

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
        // An optic turns with the held arrows (the data's `To_*` commands).
        if self.optic_turning() {
            let (yaw, pitch) = input
                .keymap
                .optic_turn(&input.held, input.shift, input.ctrl);
            let step = crate::keymap::OPTIC_TURN_RATE * f64::from(dt.unwrap_or(0.0));
            if yaw != 0.0 || pitch != 0.0 {
                self.view.turn_optic(yaw * step, pitch * step);
            }
        }
        // The command room's free camera (Shift+F2) flies through the room.
        if self.scene.interiors.is_free() && !self.map.is_open() {
            let m = input
                .keymap
                .free_move(&input.held, input.shift, input.ctrl, input.dragging);
            self.scene.interiors.fly(m, dt.unwrap_or(0.0));
        }
        // At a gun laid by hand: its keys, the view on the gun, the lay and the trigger.
        self.gun_hand_frame(f64::from(dt.unwrap_or(0.0)));
    }

    /// The periscope camera's height, and the optic's eye at its scope's drawn head
    /// (`World::mast_head`).
    fn place_periscope_eye(&mut self, snap: &Snapshot) {
        self.scene.place_periscope_eye(&mut self.view, snap);
    }

    /// Logs the memory now (`label`) with the details behind it
    /// (`documentation/game/memory.md`).
    pub(super) fn log_memory(&self, renderer: &Renderer, label: &str) {
        crate::memory::log_report(label, renderer.gpu_memory());
        self.log_memory_details(renderer);
    }

    /// The largest GPU allocations (debug) and the interface textures (trace).
    fn log_memory_details(&self, renderer: &Renderer) {
        crate::memory::log_gpu_allocations(renderer.gpu_allocations());
        if let Some(g) = &self.hud.ghud {
            crate::memory::log_hud_textures(|| g.texture_list());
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
            opensh_hud::eyepiece::EyepieceInput::of(self.station(), snap.player.as_ref(), time);
        self.hud.ghud.as_mut().map(|g| {
            g.eyepiece.observe(eyepiece);
            g.tick(dt.unwrap_or(0.0));
            let _perf = crate::perf::scope(crate::perf::Stage::HudBuild);
            let list = crate::memory::with_tag(crate::memory::Tag::HUD, || g.frame(model, w, h));
            (list, g.view_area(), g.map_view())
        })
    }

    /// The sound of the frame, heard from the camera (inside the hull at a station screen,
    /// a 2D page or in a room: [`heard_inside`]).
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
        let screen = self.map.is_open() || self.crew.open || self.attack.book.open;
        let station = heard_inside(screen, self.hud.page, self.scene.interiors.place());
        sound.set_radio_room(
            !screen && self.hud.page.is_none() && in_radio_room(self.scene.interiors.place()),
        );
        let in_room = !screen && self.hud.page.is_none() && self.scene.interiors.place().is_some();
        let interiors = &self.scene.interiors;
        let clock = in_room
            .then(|| {
                let at = interiors.room_sound(opensh_gamesound::interface::ROOM_CLOCK)?;
                Some(interiors.eye_position()?.distance(at))
            })
            .flatten();
        sound.set_room_clock(clock);
        let stopwatch = self
            .hud
            .chronometer_start
            .is_some_and(|t| time - t < f64::from(super::hud_layer::STOPWATCH_LIMIT))
            && self.station_is_optic();
        sound.update_interface(&opensh_gamesound::interface::InterfaceFrame {
            periscope_moving: snap
                .player
                .as_ref()
                .is_some_and(|p| opensh_gamesound::interface::periscope_moving(&p.periscopes)),
            stopwatch_running: stopwatch,
            live: !self.link.paused,
        });
        sound.set_headphones(
            self.hydrophone_manned()
                .then(|| self.hydrophone.headphones()),
        );
        if let (serial, Some(order)) = self.gramophone {
            sound.gramophone(serial, order);
        }
        // The listening place: the active camera's `Environment` in the camera library
        // (none behind a screen or page: the view's own place).
        let covered = screen || self.hud.page.is_some();
        let camera = match self.scene.interiors.place() {
            _ if covered => None,
            Some(place) => Some(room_camera(place)),
            None => view_camera(frame.mode).map(DataCamera::Named),
        };
        let environment = camera.and_then(|c| sound.camera_environment(c));
        let mut ears = frame.ears(station);
        ears.listening = opensh_gamesound::sound_map::listening_at(
            frame.mode.vantage(station),
            environment,
            ears.position.y,
        );
        let audio = AudioFrame {
            snapshot: snap,
            poses,
            ears,
            compression: self.link.compression,
            paused: self.link.paused,
            time,
        };
        crate::memory::with_tag(crate::memory::Tag::SOUND, || {
            sound.update(&audio, dt.unwrap_or(0.0))
        });
        // The thunder of each new flash around the boat, after the sound's travel.
        if !self.link.paused {
            let ears = audio.ears.position;
            let boat = snap
                .player
                .as_ref()
                .and_then(|p| poses.iter().find(|u| u.id == p.id))
                .map_or(ears, |p| p.position);
            let anchor = glam::DVec3::new(boat.x, 0.0, boat.z);
            for t in self.scene.sky.thunders(time, anchor, ears) {
                sound.thunder(&t.effect, t.at, t.delay);
            }
        }
    }
}

/// Plays an interface sound the menus or the HUD asked for: a click, a check box, or the
/// sound a dial's `SndList` names.
pub(in crate::window) fn play_ui_sound(sound: &mut GameAudio, s: &opensh_ui::sound::UiSound) {
    use opensh_gamesound::interface;
    use opensh_ui::sound::UiSound;
    match s {
        UiSound::Click => sound.ui_sound(interface::CLICK),
        UiSound::Check(on) => sound.ui_sound(interface::check(*on)),
        UiSound::Dial(name) => sound.ui_sound(name),
    }
}

/// The camera library's camera (its dummy's name without `_Dummy_Cam_`) behind a view, for
/// the listening place; `None` for OpenSH's own cameras (the orbit, the free camera, the
/// remote camera), which keep the views' own places. The flak guns' cameras all carry the
/// same `Environment` (every set), so the 2 cm port gun's stands for them.
fn view_camera(mode: ViewMode) -> Option<&'static str> {
    match mode {
        ViewMode::Bridge => Some("ConningDeck"),
        ViewMode::Periscope => Some("Periscope"),
        ViewMode::ObsPeriscope => Some("Obs_Periscope"),
        ViewMode::Uzo => Some("UZO"),
        ViewMode::DeckGun => Some("DeckGun"),
        ViewMode::Flak => Some("AA20mmPortGun"),
        ViewMode::Ship => Some("ObjectView"),
        ViewMode::External | ViewMode::Free | ViewMode::Remote => None,
    }
}

/// The camera library's camera of a room's place: the fixed eyes by their camera index
/// (the command room's forward view 3, the radio room 8, the clicked eye points), the free
/// cameras by name.
fn room_camera(place: crate::interior::Place) -> DataCamera<'static> {
    use crate::interior::Place;
    match place {
        Place::CommandRoom => DataCamera::Index(3),
        Place::CommandFree => DataCamera::Named("FreeCommandRoom"),
        Place::RadioRoom => DataCamera::Index(8),
        Place::RadioFree => DataCamera::Named("FreeRadioRoom"),
        Place::TowerFree => DataCamera::Named("FreeConningTower"),
        Place::Camera(i) => DataCamera::Index(i),
    }
}

/// Whether the frame is heard inside the hull ([`ViewMode::vantage`]'s `station_open`):
/// a station screen (`screen`: maps, crew screen, recognition manual), a 2D page (`page`:
/// the mission orders, i.e. the briefing, the captain's log, the radio messages) or one of
/// the boat's rooms (`room`: command room, radio room, the room's free camera). Inside,
/// the beds are the data's interior ambience only: no outside wind, rain or sea.
fn heard_inside(screen: bool, page: Option<Station>, room: Option<crate::interior::Place>) -> bool {
    screen || page.is_some() || room.is_some()
}

/// Whether the boat's room shown is the radio room (its main view or one of its eye
/// points: `crate::room_pick::RADIO_ROOM_CAMERAS`), where its own bed plays.
fn in_radio_room(room: Option<crate::interior::Place>) -> bool {
    use crate::interior::Place;
    match room {
        Some(Place::RadioRoom | Place::RadioFree) => true,
        Some(Place::Camera(c)) => crate::room_pick::RADIO_ROOM_CAMERAS.contains(&c),
        _ => false,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interior::Place;
    use opensh_gamesound::sound_map;
    use opensh_gamesound::unit_sounds::Listening;

    const MODES: [ViewMode; 9] = [
        ViewMode::External,
        ViewMode::Bridge,
        ViewMode::Periscope,
        ViewMode::ObsPeriscope,
        ViewMode::Uzo,
        ViewMode::DeckGun,
        ViewMode::Flak,
        ViewMode::Free,
        ViewMode::Ship,
    ];

    /// The beds heard with camera `mode` in a storm (wind 20 m/s, heavy rain).
    fn beds(mode: ViewMode, inside: bool) -> Vec<&'static str> {
        let listening = sound_map::listening(mode.vantage(inside), 5.0);
        sound_map::beds(listening, 20.0, true)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    }

    #[test]
    fn rooms_and_pages_are_heard_inside_the_hull() {
        let inside = [
            heard_inside(false, None, Some(Place::CommandRoom)),
            heard_inside(false, None, Some(Place::CommandFree)),
            heard_inside(false, None, Some(Place::RadioRoom)),
            heard_inside(false, Some(Station::MissionOrders), None),
            heard_inside(false, Some(Station::RadioMessages), None),
            heard_inside(false, Some(Station::CaptainsLog), None),
            heard_inside(true, None, None),
        ];
        assert!(inside.iter().all(|&i| i));
        // The camera behind a room or page (whatever it was) does not matter.
        for mode in MODES {
            assert_eq!(
                sound_map::listening(mode.vantage(true), 5.0),
                Listening::Interior,
                "{mode:?}"
            );
        }
        // Nothing open: the camera's own place (the bridge is on deck).
        assert!(!heard_inside(false, None, None));
        assert_eq!(
            sound_map::listening(ViewMode::Bridge.vantage(false), 5.0),
            Listening::Deck
        );
    }

    #[test]
    fn the_radio_room_and_its_eye_points_are_the_radio_room() {
        assert!(in_radio_room(Some(Place::RadioRoom)));
        assert!(in_radio_room(Some(Place::Camera(22))));
        assert!(!in_radio_room(Some(Place::CommandRoom)));
        assert!(!in_radio_room(Some(Place::Camera(4))));
        assert!(!in_radio_room(None));
    }

    #[test]
    fn the_briefing_and_the_rooms_play_no_weather_beds() {
        for mode in MODES {
            let briefing = heard_inside(false, Some(Station::MissionOrders), None);
            let room = heard_inside(false, None, Some(Place::RadioRoom));
            for inside in [briefing, room] {
                assert_eq!(beds(mode, inside), ["Ambient.Interior"], "{mode:?}");
            }
        }
        // On the bridge the storm's rain is heard (the wind comes in gusts, not as a bed).
        let deck = beds(ViewMode::Bridge, false);
        assert!(deck.contains(&"Ambient.RainLocal") && !deck.contains(&"Ambient.Wind"));
    }

    #[test]
    fn the_views_and_rooms_name_their_library_cameras() {
        // The periscopes (data Environment 2) are heard inside, the bridge (3) on deck
        // above the water and under it when dived; OpenSH's own cameras have none.
        assert_eq!(view_camera(ViewMode::Periscope), Some("Periscope"));
        assert_eq!(view_camera(ViewMode::Bridge), Some("ConningDeck"));
        assert_eq!(view_camera(ViewMode::External), None);
        assert_eq!(view_camera(ViewMode::Free), None);
        assert_eq!(view_camera(ViewMode::Remote), None);
        let at = |mode: ViewMode, env, y| sound_map::listening_at(mode.vantage(false), env, y);
        assert_eq!(at(ViewMode::Periscope, Some(2), 9.0), Listening::Interior);
        assert_eq!(at(ViewMode::Bridge, Some(3), 5.0), Listening::Deck);
        assert_eq!(at(ViewMode::Bridge, Some(3), -0.5), Listening::BelowWater);
        assert_eq!(at(ViewMode::External, None, 5.0), Listening::AboveWater);
        assert_eq!(at(ViewMode::External, None, -5.0), Listening::BelowWater);
        // The rooms: the fixed eyes by index, the free cameras by name.
        assert_eq!(room_camera(Place::CommandRoom), DataCamera::Index(3));
        assert_eq!(room_camera(Place::RadioRoom), DataCamera::Index(8));
        assert_eq!(room_camera(Place::Camera(24)), DataCamera::Index(24));
        assert_eq!(
            room_camera(Place::CommandFree),
            DataCamera::Named("FreeCommandRoom")
        );
    }
}
