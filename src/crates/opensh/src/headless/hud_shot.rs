use super::*;

/// The original HUD of a headless still.
pub(super) struct HudShot {
    pub(super) ghud: GameHud,
    pub(super) station: Station,
    pub(super) orders: Option<OrdersModel>,
    pub(super) list: opensh_ui::draw::DrawList,
    /// The attack map's scale bar (`MapState::attack_scale_bar`), once a map is drawn.
    pub(super) attack_scale: Option<(f64, f64)>,
    /// The TDC's target on the attack map (`MapState::attack_target_on_screen`), once
    /// the chart is drawn.
    pub(super) attack_target: Option<(f64, f64, f64)>,
}

impl HudShot {
    /// Loads the HUD, picks the station (`--station`, else the one of `--view`) and sets
    /// the camera for it; draws the HUD once for its optic opening.
    pub(super) fn new(
        args: &Args,
        vfs: &opensh_vfs::Vfs,
        session: &Session,
        snap: &Snapshot,
        view: &mut View,
    ) -> Result<HudShot> {
        let station = match &args.station {
            Some(name) => opensh_hud::game_hud::parse_station(name)
                .with_context(|| format!("unknown station `{name}`"))?,
            None => opensh_hud::game_hud::station_of_view(view, Station::FreeCamera),
        };
        if let Some((mode, zoomed)) = opensh_hud::game_hud::station_view(station) {
            let zoomed = zoomed || (args.zoom && mode != crate::view::ViewMode::Bridge);
            set_camera(view, mode, zoomed, snap);
            // At a gun `--zoom` takes its next zoom step (the deck gun's sight).
            if mode.gun() {
                view.zoomed = false;
                view.gun_zoom = usize::from(args.zoom);
            }
        }
        let lang = crate::config::text_language(args.config.as_deref(), vfs);
        let start = Instant::now();
        let mut ghud = GameHud::load(vfs.roots(), &lang)?;
        // The pages the profile puts back on the stock canvas, as the game's HUD load does.
        let settings_file = crate::config::path(args.config.as_deref());
        let profile = crate::profile::GameProfile::choose(
            vfs,
            args.profile.as_deref(),
            settings_file.as_deref(),
        );
        ghud.ui
            .tree
            .recentre_stock_pages(&crate::profile::ui_stock_pages(&profile.settings));
        ghud.hud.bind_stopwatch_items(
            &ghud.ui,
            &crate::profile::stopwatch_items(&profile.settings),
        );
        ghud.hud
            .set_engine_reticle(crate::profile::engine_reticle(&profile.settings));
        tracing::info!("HUD loaded in {:.2?}", start.elapsed());
        let orders = args
            .mission
            .as_deref()
            .and_then(|m| opensh_hud::game_hud::orders_for(vfs, &lang, m));
        let mut shot = HudShot {
            ghud,
            station,
            orders,
            list: Default::default(),
            attack_scale: None,
            attack_target: None,
        };
        shot.draw(args, session, snap, view, false);
        // The station was taken at the start of the run: its title has been up as long
        // (`opensh_ui::hud::TITLE_SECONDS`).
        shot.ghud.tick(snap.tick.seconds() as f32);
        if let Some(spec) = args.spotting.as_deref() {
            let (kind, extra) = spec.split_once(':').unwrap_or((spec, ""));
            let kind = crate::spotting::parse_kind(kind)
                .with_context(|| format!("unknown contact kind `{kind}`"))?;
            shot.ghud.hud.show_spotting(&shot.ghud.ui, kind);
            shot.draw(args, session, snap, view, false);
            let line = match extra {
                "hover" => Some("Engage"),
                "ticked" => Some("Always"),
                _ => None,
            };
            let rect = line.and_then(|n| {
                let id = shot.ghud.hud.item_named(&shot.ghud.ui, n)?;
                shot.ghud.hud.item_rect(&shot.ghud.ui, id)
            });
            if let Some(r) = rect {
                use opensh_ui::screens::Input;
                let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
                let hud = &mut shot.ghud.hud;
                hud.handle(&shot.ghud.ui, &Input::PointerMoved { x, y });
                if extra == "ticked" {
                    hud.handle(&shot.ghud.ui, &Input::PointerDown { x, y });
                    hud.handle(&shot.ghud.ui, &Input::PointerUp { x, y });
                    // Pointer off the box again: the layout's highlighted-and-ticked
                    // picture is the empty box (`Mat 7`).
                    let (x, y) = (r.x + r.w * 2.0, r.y - r.h * 4.0);
                    hud.handle(&shot.ghud.ui, &Input::PointerMoved { x, y });
                }
            }
        }
        Ok(shot)
    }

    pub(super) fn draw(
        &mut self,
        args: &Args,
        session: &Session,
        snap: &Snapshot,
        view: &View,
        night: bool,
    ) {
        let guns = snap.player.as_ref().map_or_else(Vec::new, |p| {
            opensh_sim::guns::station_views(&session.state, p.id)
        });
        let log_lines = self.ghud.log_lines.of(&session.log, &session.info).clone();
        let model = opensh_hud::game_hud::model(&HudContext {
            snapshot: snap,
            info: &session.info,
            station: self.station,
            compression: args.compression.max(1),
            effective: f64::from(args.compression.max(1)),
            paused: false,
            view,
            fire: &session.fire,
            attack: &session.attack,
            log: &session.log,
            log_lines: &log_lines,
            night,
            chronometer: 0.0,
            orders: self.orders.as_ref(),
            book: &self.ghud.book,
            captains_log: &opensh_ui::hud::SharedList::default(),
            radio: &opensh_ui::hud::SharedList::default(),
            guns: &guns,
            attack_scale: self.attack_scale,
            attack_target: self.attack_target,
        });
        let time = snap.tick.seconds();
        let eyepiece =
            opensh_hud::eyepiece::EyepieceInput::of(self.station, snap.player.as_ref(), time);
        self.ghud.eyepiece.observe(eyepiece);
        self.list = self
            .ghud
            .frame(model, args.width.max(1), args.height.max(1));
    }

    /// Whether the station's page hides the 3D view: a map's opaque chart over the whole
    /// screen (the window's `MapState::covers_view`).
    pub(super) fn covers_view(&self) -> bool {
        matches!(self.station, Station::NavigationMap | Station::AttackMap)
    }

    /// The optic opening, if the station looks through one.
    pub(super) fn optic(&self, view: &View) -> Option<opensh_ui::hud::ViewArea> {
        let optic = matches!(
            self.station,
            Station::AttackPeriscope | Station::ObsPeriscope | Station::Uzo | Station::Binoculars
        );
        (optic && view.optic().is_some())
            .then(|| self.ghud.view_area())
            .flatten()
    }

    /// Draws the HUD again (night lighting known now) and sets it with the map or crew
    /// screen under it.
    pub(super) fn present(
        &mut self,
        renderer: &mut Renderer,
        args: &Args,
        vfs: &opensh_vfs::Vfs,
        shown: Shown,
        night: bool,
        optic: Option<opensh_ui::hud::ViewArea>,
    ) -> Result<()> {
        let Shown {
            session,
            snap,
            view,
        } = shown;
        let (w, h) = (args.width.max(1), args.height.max(1));
        let screen = match self.station {
            Station::NavigationMap => Some(MapScreen::Navigation),
            Station::AttackMap => Some(MapScreen::Attack),
            _ => None,
        };
        let mut map = screen.map(|_| {
            let mut m = MapState::new(&session.info, Some(vfs), session.log.messages().clone());
            m.seed_course(&session.state.player_course);
            m
        });
        self.attack_scale = map.as_ref().map(MapState::attack_scale_bar);
        self.draw(args, session, snap, view, night);
        let under = if let (Some(screen), Some(map)) = (screen, map.as_mut()) {
            map.open(screen);
            map.set_page(self.ghud.map_view().as_ref());
            map.set_attack_plot(
                session
                    .state
                    .player()
                    .and_then(|p| opensh_sim::tdc::plot::attack_plot(&session.state, p)),
            );
            let _ = map.update(snap);
            // `--map-reveal [unit]`: the debug reveal, the mouse on that unit.
            if let Some(hover) = args.map_reveal.as_deref() {
                let mut view = opensh_sim::debug_view::DebugView::capture(&session.state);
                if let Some(p) = &session.patrol {
                    view.offstage = std::sync::Arc::new(
                        p.offstage(&session.state, crate::sim_thread::OFFSTAGE_RANGE_M),
                    );
                }
                map.set_reveal(Some(std::sync::Arc::new(view)));
                if let Ok(id) = hover.trim().parse::<u32>()
                    && let Some(u) = snap.unit(opensh_sim::UnitId(id))
                {
                    let _ = map.draw(snap, &session.info, w, h, None);
                    if let Some(at) = map.screen_position(u.position) {
                        map.mouse_move(at);
                    }
                }
            }
            let img = map
                .draw(snap, &session.info, w, h, None)
                .map(|(img, _)| img);
            // The page's target symbol needs the drawn chart: the HUD again with it.
            self.attack_target = map.attack_target_on_screen();
            if self.attack_target.is_some() {
                self.draw(args, session, snap, view, night);
            }
            img
        } else if self.station == Station::Crew
            && let Some(p) = snap.player.as_ref()
            && p.crew.is_none()
        {
            let integrity = snap.unit(p.id).map_or(1.0, |u| u.integrity);
            let screen = CrewScreen {
                open: true,
                selected: None,
            };
            let messages = session.log.messages();
            Some(opensh_hud::game_hud::crew_image(p, integrity, &screen, messages, w, h).0)
        } else {
            None
        };
        self.ghud.set_under(renderer, under.as_ref());
        if args.show_controls {
            let mut c = opensh_render::overlay::OverlayCanvas::new(w, h);
            hud::draw_help(
                &mut c,
                session.log.messages(),
                2,
                (f64::from(h) * 0.83) as i32,
            );
            renderer.set_overlay(Some(c.image()));
        }
        let layer = match optic {
            _ if under.is_some() => Under::Image,
            Some(a) => Under::Optic(a),
            None => Under::Scene,
        };
        self.ghud.present(renderer, &self.list, layer, w, h)
    }
}
