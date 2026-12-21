use super::*;

impl Scene3d {
    /// Lights the frame (sky, flares) and picks what it shows: the boat's room when one is
    /// open (its camera, light and instances, its exposure), else the world; the event
    /// camera gets the world when the main frame does not show it.
    #[expect(clippy::float_cmp, reason = "any change of the setting applies")]
    pub(crate) fn compose(
        &mut self,
        renderer: &mut Renderer,
        input: &SceneInput<'_>,
        mut built: FrameInputs,
    ) -> FrameDesc<'_> {
        let SceneInput {
            frame, time, dt, ..
        } = *input;
        self.catch_up_world(renderer, input);
        let lighting = self.light(renderer, input);
        // Indoors: the room's camera, light and instances instead of the world's. The
        // room's crew runs on the game clock; above `CharacterAnim` its cues hold its clips
        // (`CrewCues::quick`).
        let compartments = input
            .snap
            .player
            .as_ref()
            .map_or(&[][..], |p| &p.compartments[..]);
        let room = match indoor_state(input) {
            Some((gauges, hull)) => {
                self.interiors
                    .frame(renderer, &gauges, hull, self.night, time, compartments)
            }
            None => None,
        };
        renderer.set_underwater_visibility(
            self.underwater_visibility
                && room.is_none()
                && frame.mode == crate::view::ViewMode::External,
        );
        // The event camera sees the world even when the main frame does not (a room, or
        // the own boat hidden in a first-person view).
        if let Some(mut view) = self.event_cam_view.take()
            && (room.is_some() || frame.hidden.is_some())
        {
            let world = match built.hidden_world.take() {
                Some(w) => w,
                None => self.instances.clone(),
            };
            view.world = Some(opensh_render::SecondaryWorld {
                lighting,
                instances: world,
            });
            if let Err(e) = renderer.set_secondary_view(Some(view)) {
                tracing::warn!("event camera: {e}");
            }
        }
        match room {
            Some((f, instances)) => {
                let mut e = renderer.exposure_settings();
                if self.outdoor_exposure.is_none() {
                    self.outdoor_exposure = Some(e);
                }
                if e.compensation_ev != f.exposure_compensation_ev {
                    e.compensation_ev = f.exposure_compensation_ev;
                    renderer.set_exposure_settings(e);
                }
                FrameDesc {
                    camera: f.camera,
                    lighting: f.lighting,
                    instances,
                    delta_time: dt,
                }
            }
            None => {
                if let Some(e) = self.outdoor_exposure.take() {
                    renderer.set_exposure_settings(e);
                }
                FrameDesc {
                    camera: frame.camera,
                    lighting,
                    instances: &self.instances,
                    delta_time: dt,
                }
            }
        }
    }

    /// The event camera opened after the build left the world's effects and land out:
    /// they are added now.
    pub(super) fn catch_up_world(&mut self, renderer: &mut Renderer, input: &SceneInput<'_>) {
        if !self.world_skipped || !self.world_seen(input) {
            return;
        }
        self.world_skipped = false;
        let wind = self.sea_state.wind.direction * self.sea_state.wind.speed;
        self.build_effects(renderer, input, wind);
        if let Some(land) = self.land.as_ref() {
            land.draw(input.frame.origin, &mut self.instances);
        }
    }

    /// The frame's light: the sky at the shown time, the storm's lightning and lens drops,
    /// the flares; whether it is night (the HUD's and the rooms' lamps).
    pub(super) fn light(
        &mut self,
        renderer: &mut Renderer,
        input: &SceneInput<'_>,
    ) -> opensh_render::Lighting {
        let origin = input.frame.origin;
        let mut lighting = self.sky.apply(renderer, input.time, origin);
        self.apply_storm(renderer, input);
        crate::combat::light_by_flares(&mut lighting, &self.combat_view, origin);
        self.night = self.sky.sun().sun_elevation_deg() < opensh_hud::game_hud::NIGHT_SUN_ELEVATION;
        lighting
    }

    /// The event camera of this frame: whether it may show (the `EventCamera` option and
    /// the realism's `barred`), its camera as the renderer's secondary view, and its window
    /// and icons on the original HUD `ghud` (`None`: the text HUD, which has no window for
    /// it) of a `size` screen, for the units' `poses` seen from `frame` at `time`.
    pub(crate) fn update_event_cam(
        &mut self,
        renderer: &mut Renderer,
        ghud: Option<&mut GameHud>,
        barred: bool,
        (poses, frame, time): (&[UnitPose], &ViewFrame, f64),
        (w, h): (u32, u32),
    ) {
        self.event_cam.set_enabled(self.event_cam_option && !barred);
        self.event_cam_view = None;
        let Some(g) = ghud else {
            let _ = renderer.set_secondary_view(None);
            return;
        };
        let sea = self.sea.latest();
        let height = |x: f64, z: f64| sea.map_or(0.0, |s| s.height(glam::DVec2::new(x, z)));
        let camera = self.event_cam.camera(time, poses, frame.origin, &height);
        let viewport = g.viewport(w, h);
        let window = camera.and_then(|camera| {
            let layout = self.event_cam.window(&mut g.ui, viewport)?;
            let (pw, ph) = layout.picture_size();
            let view = opensh_render::SecondaryView {
                camera,
                width: pw,
                height: ph,
                world: None,
                blur: self.event_cam.blur(time, pw),
            };
            match renderer.set_secondary_view(Some(view.clone())) {
                Ok(Some(picture)) => {
                    self.event_cam_view = Some(view);
                    Some((layout, picture, (pw, ph)))
                }
                Ok(None) => None,
                Err(e) => {
                    tracing::warn!("event camera: {e}");
                    None
                }
            }
        });
        if window.is_none() {
            let _ = renderer.set_secondary_view(None);
        }
        let icons = g.event_cam_icons(&self.event_cam.icon_kinds(), h);
        g.set_event_cam(Some(opensh_hud::game_hud::EventCamHud { window, icons }));
    }
}
