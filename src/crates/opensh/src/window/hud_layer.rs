//! The HUD layer ([`HudLayer`]): the instruments' model, the 2D pages' and HUD's commands,
//! the contact dialog, pointer input to the HUD and presenting the layer each frame.

use super::*;
use opensh_hud::crew_ui::CrewButton;
use opensh_hud::tdc_panel::Button;
use opensh_hud::teach::{LessonSet, Observed, Teacher, panel};

/// The HUD over the 3D view: the original's HUD and station pages (or the interim text
/// HUD), the 2D pages without a screen of their own and what they show.
pub(super) struct HudLayer {
    /// The original's HUD and station pages (`None`: the interim text HUD,
    /// `--overlay-hud`).
    pub(super) ghud: Option<GameHud>,
    /// A 2D page without a screen of its own (mission orders, captain's log, radio
    /// messages).
    pub(super) page: Option<Station>,
    /// The last camera station chosen (shown while the camera is the one it set: the
    /// command room's or the free camera, the deck gun's or the binoculars').
    pub(super) external_station: Station,
    /// Simulation time the stopwatch was started at (`None`: stopped or reset; the player
    /// starts, stops and resets it with clicks on the chronometer).
    pub(super) chronometer_start: Option<f64>,
    /// The stopwatch's reading while stopped (0: reset).
    pub(super) chronometer_held: f32,
    /// The launched torpedo whose time the chronometer's red needle shows.
    pub(super) torpedo_selected: Option<opensh_sim::UnitId>,
    /// Each torpedo the player launched: when, and the TDC's run-time estimate then
    /// (`None`: no solution); the red needle counts it down.
    pub(super) torpedo_estimates: Vec<(opensh_sim::UnitId, f64, Option<f32>)>,
    /// Mission orders for the orders page.
    pub(super) orders: Option<OrdersModel>,
    /// The left button went down on the HUD (its release goes there too).
    pub(super) pressed: bool,
    /// The captain's log entries the player wrote.
    pub(super) captains_log: opensh_ui::hud::SharedList<String>,
    /// Radio messages (the reports sent), newest last.
    pub(super) radio: opensh_ui::hud::SharedList<opensh_ui::hud::LogLine>,
    /// When the HUD layer was last redrawn.
    pub(super) drawn: Option<Instant>,
    /// The HUD layer needs a redraw.
    pub(super) dirty: bool,
    /// Panel buttons as last drawn.
    pub(super) buttons: Vec<Button>,
    /// The crew screen's buttons as last drawn.
    pub(super) crew_buttons: Vec<CrewButton>,
    /// The list of controls (F1) shows.
    pub(super) help: bool,
    /// The radar page (R) open, at this range scale (`Radar_toggle_range`).
    pub(super) radar_page: Option<usize>,
    /// The window-sized canvas of the panels drawn over the HUD (manual, F1 list, debug
    /// panels), kept across redraws so each clears and uploads only what changed
    /// (`documentation/rendering/ui-backend.md`, "Overlay").
    pub(super) overlay: Option<opensh_render::overlay::OverlayCanvas>,
    /// OpenSH's teaching overlays (`documentation/game/teaching.md`).
    pub(super) teach: TeachLayer,
}

/// OpenSH's teaching overlays in the game: the lesson panel and the "what is this" line
/// (`opensh_hud::teach`). Presentation only: they read the snapshot and the interface and
/// never give an order.
#[derive(Debug, Default)]
pub(super) struct TeachLayer {
    /// The overlays are on (`[Academy] Teaching`; follows the setting while playing).
    pub(super) on: bool,
    /// The lesson taught (`None`: none offered, or the overlays were off at the start).
    pub(super) teacher: Option<Teacher>,
    /// Where the panel was drawn last (its close mark takes a click).
    panel: Option<panel::PanelPlace>,
    /// The hovered station control's wait before its "what is this" line shows (the data
    /// tooltip's own timing).
    tip: opensh_ui::tooltip::PointerTip,
    /// When the overlays were last drawn (the tooltip's clock).
    drawn: Option<Instant>,
}

/// The lesson a launch offers with the teaching overlays on: an academy course's (training
/// or exam), or the guided first patrol when a new career starts; nothing for a saved game,
/// a replay or any other mission.
pub(super) fn lesson_set(launch: Option<&crate::menu::Launch>) -> Option<LessonSet> {
    match launch? {
        crate::menu::Launch::Mission(l) => l.course.map(LessonSet::Course),
        crate::menu::Launch::Career(c) if c.career.is_none() => Some(LessonSet::FirstPatrol),
        _ => None,
    }
}

impl HudLayer {
    /// The HUD of a mission start.
    pub(super) fn new(ghud: Option<GameHud>, orders: Option<OrdersModel>, help: bool) -> Self {
        Self {
            ghud,
            page: None,
            external_station: Station::CommandRoom,
            chronometer_start: None,
            chronometer_held: 0.0,
            torpedo_selected: None,
            torpedo_estimates: Vec::new(),
            orders,
            pressed: false,
            captains_log: Default::default(),
            radio: Default::default(),
            drawn: None,
            dirty: true,
            buttons: Vec::new(),
            crew_buttons: Vec::new(),
            help,
            radar_page: None,
            overlay: None,
            teach: TeachLayer::default(),
        }
    }

    /// The HUD layer is due for a redraw at `now` (changed, or the refresh interval passed).
    pub(super) fn due(&self, now: Instant) -> bool {
        self.dirty || self.drawn.is_none_or(|t| now - t >= HUD_INTERVAL)
    }
}
/// The stopwatch stops counting at this many seconds (59:59).
pub(super) const STOPWATCH_LIMIT: f32 = 3599.0;

/// The player's launched torpedoes still running, in the order of the HUD's icons.
fn running_torpedoes(snap: &Snapshot) -> Vec<opensh_sim::UnitId> {
    let own = snap.player.as_ref().map(|p| p.id);
    snap.units
        .iter()
        .filter(|u| u.kind == opensh_sim::UnitKind::Torpedo && u.alive && u.launcher == own)
        .map(|u| u.id)
        .collect()
}

impl Game {
    /// The original HUD's instruments for `snap`, with the message log's `log_lines`.
    pub(super) fn hud_model(
        &self,
        snap: &Snapshot,
        now: f64,
        log_lines: &opensh_ui::hud::SharedList<opensh_ui::hud::LogLine>,
    ) -> opensh_ui::hud::HudModel {
        let chronometer = self
            .hud
            .chronometer_start
            .map_or(self.hud.chronometer_held, |t| {
                (now - t).clamp(0.0, f64::from(STOPWATCH_LIMIT)) as f32
            });
        let mut model = opensh_hud::game_hud::model(&HudContext {
            snapshot: snap,
            info: &self.info,
            station: self.station(),
            compression: self.link.compression,
            effective: self.link.effective,
            paused: self.link.paused,
            view: &self.view,
            fire: &self.fire,
            attack: &self.attack,
            log: &self.log,
            log_lines,
            night: self.scene.night,
            chronometer,
            orders: self.hud.orders.as_ref(),
            book: self.hud.ghud.as_ref().map_or(&[], |g| g.book.as_slice()),
            captains_log: &self.hud.captains_log,
            radio: &self.hud.radio,
            guns: &self.scene.combat_view.stations,
            attack_scale: Some(self.map.attack_scale_bar()),
            attack_target: self.map.attack_target_on_screen(),
        });
        model.compression_at_max = self.link.compression >= self.link.limits.maximum;
        model.stopwatch_running = self.hud.chronometer_start.is_some();
        model.expert_targeting = snap
            .player
            .as_ref()
            .is_some_and(|p| p.realism.manual_targeting);
        // The launched-torpedo icons: the selected one (if it still runs) puts its time left
        // on the chronometer's red needle.
        let selected = self
            .hud
            .torpedo_selected
            .and_then(|id| running_torpedoes(snap).iter().position(|&t| t == id));
        model.torpedo_selected = selected;
        if let (Some(i), Some(tdc)) = (selected, model.tdc.as_mut()) {
            let id = running_torpedoes(snap)[i];
            tdc.run_time = self
                .hud
                .torpedo_estimates
                .iter()
                .find(|t| t.0 == id)
                .and_then(|&(_, launched, estimate)| {
                    estimate.map(|e| (e - (now - launched) as f32).max(0.0))
                });
        }
        model.hydrophone = self.hydrophone_manned().then(|| self.hydrophone.notes());
        model
    }

    /// The crew page of the original HUD shows the crew model (else OpenSH's screen).
    pub(super) fn crew_page_bound(&self, snap: &Snapshot) -> bool {
        self.hud.ghud.is_some() && snap.player.as_ref().is_some_and(|p| p.crew.is_some())
    }

    /// The original manual page shows the open book page (else OpenSH's manual on top).
    pub(super) fn book_page_bound(&self) -> bool {
        self.attack.book.current().is_some_and(|page| {
            self.hud.ghud.as_ref().is_some_and(|g| {
                g.book
                    .iter()
                    .any(|b| b.class.eq_ignore_ascii_case(&page.class))
            })
        })
    }

    /// Carries out the 2D pages' commands (manual, notepad, captain's log, radio).
    pub(super) fn apply_pages(&mut self, commands: Vec<opensh_ui::hud::PageCommand>) {
        use opensh_ui::hud::PageCommand as P;
        for c in commands {
            match c {
                P::RecognitionPage(d) => self.attack_action(AttackAction::BookTurn(d)),
                P::RecognitionSelect => self.attack_action(AttackAction::Identify),
                P::Stadimeter => self.attack_action(AttackAction::StadimeterStart),
                P::ExpertTargeting => {
                    let on = self
                        .link
                        .latest()
                        .and_then(|s| s.player.as_ref().map(|p| p.realism.manual_targeting));
                    if let Some(on) = on {
                        self.send_command(opensh_sim::Command::Tdc(
                            opensh_sim::tdc::TdcCommand::ManualTargeting(!on),
                        ));
                    }
                }
                // First click starts the stopwatch, the second stops it, the third resets.
                P::Chronometer => {
                    let now = self.link.latest().map(|s| s.tick.seconds());
                    if let (Some(start), Some(now)) = (self.hud.chronometer_start, now) {
                        self.hud.chronometer_held =
                            (now - start).clamp(0.0, f64::from(STOPWATCH_LIMIT)) as f32;
                        self.hud.chronometer_start = None;
                    } else if self.hud.chronometer_held > 0.0 {
                        self.hud.chronometer_held = 0.0;
                    } else {
                        self.hud.chronometer_start = now;
                    }
                }
                P::SelectTorpedo(i) => {
                    let id = self
                        .link
                        .latest()
                        .and_then(|s| running_torpedoes(&s).get(i).copied());
                    self.hud.torpedo_selected =
                        id.filter(|&t| Some(t) != self.hud.torpedo_selected);
                }
                P::TorpedoCard(t) => self.attack_action(AttackAction::TorpedoCard(t)),
                P::ToggleAutoLoading => {
                    let on = self
                        .link
                        .latest()
                        .and_then(|s| s.player.as_ref().map(|p| p.stores.auto_loading));
                    if let Some(on) = on {
                        self.order(Action::Weapons(
                            opensh_sim::weapons::WeaponsCommand::AutoLoading(!on),
                        ));
                    }
                }
                P::MoveTorpedo { from, to } => {
                    let command = self.link.latest().and_then(|s| {
                        s.player
                            .as_ref()
                            .map(|p| opensh_hud::game_hud::move_command(p, from, to))
                    });
                    if let Some(opensh_sim::Command::Weapons(c)) = command {
                        self.order(Action::Weapons(c));
                    }
                }
                P::MoveCrewman { member, to } => {
                    match opensh_hud::game_hud::compartment_named(self.log.messages(), &to) {
                        Some(to) => {
                            self.order(Action::Crew(opensh_sim::crew::CrewCommand::MoveMember {
                                member,
                                to,
                            }))
                        }
                        None => tracing::debug!("crew page: no compartment {to:?}"),
                    }
                }
                P::FreeSlot { member, to } => {
                    if let Some(to) =
                        opensh_hud::game_hud::compartment_named(self.log.messages(), &to)
                    {
                        self.order(Action::Crew(opensh_sim::crew::CrewCommand::MoveMember {
                            member,
                            to,
                        }));
                    }
                }
                P::CrewToQuarters(name) => {
                    if let Some(c) =
                        opensh_hud::game_hud::compartment_named(self.log.messages(), &name)
                    {
                        self.order(Action::Crew(opensh_sim::crew::CrewCommand::ToQuarters(c)));
                    }
                }
                P::CrewMoveRoom { from, to } => {
                    let m = self.log.messages();
                    if let (Some(from), Some(to)) = (
                        opensh_hud::game_hud::compartment_named(m, &from),
                        opensh_hud::game_hud::compartment_named(m, &to),
                    ) {
                        self.order(Action::Crew(
                            opensh_sim::crew::CrewCommand::MoveCompartment { from, to },
                        ));
                    }
                }
                P::HydrophoneNextType => self.hydrophone_next_type(),
                P::HydrophoneAccept => self.hydrophone_accept(),
                P::BuryDead => {
                    self.order(Action::Crew(opensh_sim::crew::CrewCommand::BuryDead));
                }
                P::ManStation(name) => {
                    if let Some(c) =
                        opensh_hud::game_hud::compartment_named(self.log.messages(), &name)
                    {
                        self.order(Action::Crew(opensh_sim::crew::CrewCommand::Station(c)));
                    }
                }
                P::ArrangeCrew(tip) => {
                    if let Some(a) = opensh_sim::crew::Arrangement::from_string_id(tip) {
                        self.order(Action::Crew(opensh_sim::crew::CrewCommand::Arrange(a)));
                    }
                }
                P::GunShell { flak, shell } => {
                    let station = gun_station(flak);
                    if let Some(&ammo) = opensh_hud::guns_ui::PAGE_SHELLS.get(usize::from(shell)) {
                        self.order(Action::Gun(opensh_hud::guns_ui::GunAction::Ammo(
                            station, ammo,
                        )));
                    }
                }
                P::GunRange { flak, range } => {
                    self.order(Action::Gun(opensh_hud::guns_ui::GunAction::Range(
                        gun_station(flak),
                        Some(f64::from(range)),
                    )))
                }
                P::LogEntry(text) => self.hud.captains_log.push(text),
                P::SendStatusReport | P::SendContactReport => {
                    let Some(snap) = self.link.latest() else {
                        continue;
                    };
                    let t = self.info.time_at(snap.tick.seconds());
                    // The boat's fittings react to the report (OAE's aerial goes up).
                    if let Some(me) = self.link.player_id() {
                        use opensh_sim::command::RadioReport;
                        let report = if c == P::SendStatusReport {
                            RadioReport::Patrol
                        } else {
                            RadioReport::Contact
                        };
                        self.link.order(me, opensh_sim::Command::Report(report));
                    }
                    // On a career patrol headquarters answers a status report on the radio
                    // (sent or not sent, the packs' reply).
                    if c == P::SendStatusReport
                        && let Some(b) = self.board.as_ref()
                    {
                        b.request(opensh_hud::game_hud::PatrolRequest::StatusReport);
                        continue;
                    }
                    let m = self.log.messages();
                    let text = if c == P::SendStatusReport {
                        m.text(crate::text_ids::STATUS_SENT).to_string()
                    } else {
                        let n = snap.contacts.len().to_string();
                        m.line(crate::text_ids::CONTACT_SENT, &[&n])
                    };
                    self.hud.radio.push(opensh_ui::hud::LogLine {
                        time: (t.hour, t.minute),
                        role: String::new(),
                        text: text.clone(),
                        category: opensh_ui::hud::model::RadioCategory::Sent,
                    });
                    self.log.push(snap.tick, text);
                    if c == P::SendContactReport
                        && let Some(b) = self.board.as_ref()
                    {
                        b.request(opensh_hud::game_hud::PatrolRequest::ContactReport);
                    }
                }
            }
            self.hud.dirty = true;
        }
    }

    /// Carries out the HUD's commands.
    pub(super) fn apply_hud(&mut self, commands: Vec<HudCommand>) {
        for c in commands {
            tracing::debug!("hud: {c:?}");
            if let HudCommand::OfficerOrder { officer, order } = &c
                && self.officer_refused(*officer, order)
            {
                self.hud.dirty = true;
                continue;
            }
            let officer = matches!(c, HudCommand::OfficerOrder { .. });
            for op in opensh_hud::game_hud::ops(&c) {
                match op {
                    // An officer's order to both guns goes to the one fitted
                    // (`crate::officer_gate` refuses it when neither is).
                    HudOp::Order(Action::Gun(g))
                        if officer
                            && !self
                                .scene
                                .combat_view
                                .stations
                                .iter()
                                .any(|v| v.station == g.station()) => {}
                    HudOp::Order(Action::Attack(a)) => self.attack_action(a),
                    HudOp::Order(a) => self.order(a),
                    HudOp::Game(g) => self.game_op(g),
                }
            }
            self.hud.dirty = true;
        }
    }

    /// One pointer input to the original HUD; true if it used it.
    pub(super) fn hud_input(&mut self, input: opensh_ui::screens::Input) -> bool {
        let Some(h) = self.hud.ghud.as_mut() else {
            return false;
        };
        let (used, commands, pages) = h.input(&input);
        let (attack, damage) = h.take_extra();
        let answers = h.hud.take_spotting_answers();
        if !commands.is_empty() {
            self.apply_hud(commands);
        }
        if !pages.is_empty() {
            self.apply_pages(pages);
        }
        for c in attack {
            self.send_command(opensh_sim::Command::Tdc(
                opensh_hud::game_hud::attack_command(c),
            ));
            self.hud.dirty = true;
        }
        for c in damage {
            self.damage_command(c);
        }
        for a in answers {
            self.spotting_answer(a);
        }
        used
    }

    /// A new contact: open the contact dialog (time compression to ×1; ticked when the
    /// kind has a saved answer) and give the kind's saved answer; or close the dialog whose
    /// contact was lost.
    pub(super) fn spotting_reaction(&mut self, r: crate::spotting::Reaction) {
        use crate::spotting::Reaction;
        match r {
            Reaction::Act { unit, kind, choice } => self.spotting_choice(unit, kind, choice),
            Reaction::Close => {
                if let Some(h) = self.hud.ghud.as_mut() {
                    h.hud.close_spotting(&h.ui);
                }
                self.hud.dirty = true;
            }
            Reaction::Ask { kind, ticked, .. } => {
                let Some(h) = self.hud.ghud.as_mut().filter(|h| h.hud.spotting_bound()) else {
                    self.spotting.dismiss();
                    return;
                };
                h.hud.show_spotting(&h.ui, kind);
                h.hud.set_spotting_ticked(&h.ui, ticked);
                self.input.dragging = false;
                // ×1, or the data set's dialog rule and the player's minimum.
                let now = self.link.latest().map_or(0.0, |s| s.tick.seconds());
                let rule = self.link.limits.dialog;
                let mut cap = self.spotting.dialog_cap(kind, now, rule);
                if let Some(m) = self.link.limits.active_minimum(self.link.compression) {
                    cap = cap.max(m);
                }
                if self.link.compression > cap {
                    self.link.set_compression(cap);
                }
                self.hud.dirty = true;
            }
        }
    }

    /// The player answered the contact dialog.
    pub(super) fn spotting_answer(&mut self, a: opensh_ui::hud::SpottingAnswer) {
        if let Some(unit) = self.spotting.answer(&a) {
            self.spotting_choice(unit, a.kind, a.choice);
        }
    }

    /// Carries out a contact-dialog answer about `unit`.
    pub(super) fn spotting_choice(
        &mut self,
        unit: opensh_sim::UnitId,
        kind: opensh_ui::hud::SpottedKind,
        c: opensh_ui::hud::SpottingChoice,
    ) {
        use opensh_ui::hud::SpottingChoice;
        match c {
            SpottingChoice::Engage => {
                for g in crate::spotting::engage_commands(kind, unit) {
                    self.send_command(opensh_sim::Command::Guns(g));
                }
            }
            SpottingChoice::Maintain => {}
            SpottingChoice::Dive => self.order(Action::PeriscopeDepth),
        }
        self.hud.dirty = true;
    }

    /// A damage-page order: the damage-control team to a location (or automatic), unless
    /// it cannot be done (no team: string 504; outside the hull while submerged: 109).
    pub(super) fn damage_command(&mut self, c: opensh_ui::hud::DamageCommand) {
        use opensh_sim::crew::{Compartment, CrewCommand};
        let opensh_ui::hud::DamageCommand::AssignTeam(id) = c;
        let Some(snap) = self.link.latest() else {
            return;
        };
        let Some(p) = snap.player.as_ref() else {
            return;
        };
        let target = id.and_then(|i| Compartment::from_id(i64::from(i)));
        if let Some(sid) = opensh_hud::game_hud::repair_refusal(p, target) {
            let line = self.log.messages().text(sid);
            if !line.is_empty() {
                let text = format!("CE: {line}");
                self.log.push(snap.tick, text);
            }
        } else {
            self.send_command(opensh_sim::Command::Crew(CrewCommand::Repair(target)));
        }
        self.hud.dirty = true;
    }

    /// Mouse input to the original HUD first, and the keys while one of its edit boxes holds
    /// the keyboard: a TDC dial's typed value (`opensh_ui::hud` `dial_entry`) or the captain's
    /// log entry (`Hud::log_entry_open`); true if it took the event (then the camera, map,
    /// screens and key table do not see it).
    pub(super) fn hud_pointer(&mut self, event: &WindowEvent) -> bool {
        use opensh_ui::screens::Input;
        if let WindowEvent::KeyboardInput { event: key, .. } = event
            && self
                .hud
                .ghud
                .as_ref()
                .is_some_and(|g| g.hud.dial_entry_open() || g.hud.log_entry_open())
        {
            if key.state == ElementState::Pressed {
                // The edit box holds the keyboard: every key goes to it.
                let input =
                    super::input::key_to_interface(true, &key.logical_key, key.text.as_deref());
                if let Some(input) = input {
                    self.hud_input(input);
                }
                self.hud.dirty = true;
                return true;
            }
            // Releases go on to the held-key tracking.
            return false;
        }
        let at =
            |p: Option<PhysicalPosition<f64>>| p.map_or((0.0, 0.0), |p| (p.x as f32, p.y as f32));
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x as f32, position.y as f32);
                let used = self.hud_input(Input::PointerMoved { x, y });
                // A camera drag that started off the HUD goes on over it.
                if used && !self.input.dragging {
                    self.input.last_cursor = Some(*position);
                    return true;
                }
                false
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let (x, y) = at(self.input.last_cursor);
                if let Some(r) = self.hud.ghud.as_ref().and_then(|g| g.event_cam_close())
                    && r.contains(x, y)
                {
                    if *state == ElementState::Released {
                        self.scene.event_cam.close();
                    }
                    return true;
                }
                // The lesson panel's close mark (the rest of the panel lets clicks through).
                if let Some(p) = self.hud.teach.panel
                    && p.close.contains(x, y)
                {
                    if *state == ElementState::Released {
                        self.close_lesson();
                    }
                    return true;
                }
                match state {
                    ElementState::Pressed => {
                        self.hud.pressed = self.hud_input(Input::PointerDown { x, y });
                        self.hud.pressed
                    }
                    ElementState::Released => {
                        let used = self.hud_input(Input::PointerUp { x, y });
                        let was = std::mem::take(&mut self.hud.pressed);
                        was || (used && !self.input.dragging)
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                let (x, y) = at(self.input.last_cursor);
                self.hud_input(Input::SecondaryDown { x, y })
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y) = at(self.input.last_cursor);
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y.round() as i32,
                    MouseScrollDelta::PixelDelta(p) => -(p.y / 40.0).round() as i32,
                };
                self.hud_input(Input::Wheel { x, y, lines })
            }
            _ => false,
        }
    }

    /// Sets the original HUD's layer: the map or crew screen under it (redrawn at the HUD
    /// interval), the optic's opening, and the overlay for the recognition manual and the
    /// controls list.
    pub(super) fn present_hud(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        snap: &Snapshot,
        list: &opensh_ui::draw::DrawList,
        optic: Option<opensh_ui::hud::ViewArea>,
        now: Instant,
    ) -> Result<()> {
        let (w, h) = (self.size.width.max(1), self.size.height.max(1));
        let crew_bound = self.crew_page_bound(snap);
        let screen = self.map.is_open() || (self.crew.open && !crew_bound);
        if self.hud.due(now) {
            let mut chart_loading = false;
            // The crew screen and the radar page draw a new image; the map draws into its
            // own buffer, borrowed here (no full-screen copy).
            let drawn;
            let under = if self.map.is_open() {
                let _perf = crate::perf::scope(crate::perf::Stage::Map);
                self.map
                    .render(snap, &self.info, w, h, Some(MAP_LOAD_BUDGET))
                    .map(|(img, complete)| {
                        chart_loading = !complete;
                        img
                    })
            } else if self.crew.open
                && !crew_bound
                && let Some(p) = snap.player.as_ref()
            {
                let integrity = snap.unit(p.id).map_or(1.0, |u| u.integrity);
                let (img, buttons) = opensh_hud::game_hud::crew_image(
                    p,
                    integrity,
                    &self.crew,
                    self.log.messages(),
                    w,
                    h,
                );
                self.hud.crew_buttons = buttons;
                drawn = img;
                Some(&drawn)
            } else if let Some(scale) = self.hud.radar_page
                && let Some(img) =
                    opensh_hud::radar_page::draw(snap, self.log.messages(), scale, w, h)
            {
                drawn = img;
                Some(&drawn)
            } else {
                None
            };
            if let Some(g) = self.hud.ghud.as_mut() {
                g.set_under(renderer, under);
            }
            // On top: the recognition manual (OpenSH's pages; the original's manual page
            // is not bound beyond its frame) and the F1 list.
            self.hud.buttons.clear();
            let own_book = self.attack.book.open && !self.book_page_bound();
            if own_book || self.hud.help || self.debug.open || self.unit_debug_shown() {
                // The canvas kept from the last redraw (a new one at another size): only
                // what was drawn last time is cleared, and only that and what is drawn now
                // is uploaded.
                let mut c = self
                    .hud
                    .overlay
                    .take()
                    .filter(|c| (c.width(), c.height()) == (w, h))
                    .unwrap_or_else(|| opensh_render::overlay::OverlayCanvas::new(w, h));
                c.restart();
                if own_book {
                    self.attack.book.prepare(vfs);
                    let bw = ((f64::from(h) * 0.8) as i32).min(w as i32 - 8);
                    let bh = (f64::from(h) * 0.42) as i32;
                    let rect = (
                        (w as i32 - bw) / 2,
                        (f64::from(h) * 0.38) as i32 - bh / 2,
                        bw,
                        bh,
                    );
                    let scale = if h >= 700 { 2 } else { 1 };
                    self.hud.buttons = opensh_hud::recognition_ui::draw_book(
                        &mut c,
                        self.log.messages(),
                        &self.attack.book,
                        self.attack.notepad.ship,
                        rect,
                        scale,
                    );
                }
                if self.hud.help {
                    hud::draw_help(&mut c, self.log.messages(), 2, (f64::from(h) * 0.83) as i32);
                }
                // The labels under the panels, the list below the weather panel.
                let top = self.draw_debug_panel(&mut c, snap);
                self.draw_unit_debug(&mut c, snap, top);
                let changed = c.take_changed();
                renderer.update_overlay(c.image(), changed);
                self.hud.overlay = Some(c);
            } else {
                renderer.set_overlay(None);
            }
            self.hud.drawn = Some(now);
            self.hud.dirty = chart_loading;
        }
        let under = match optic {
            _ if screen => Under::Image,
            Some(a) => Under::Optic(a),
            None => Under::Scene,
        };
        // The teaching overlays on top of the HUD's own draw list.
        let extra = self.teach_frame(snap, list, now);
        let with_extra;
        let list = if extra.is_empty() {
            list
        } else {
            let mut l = list.clone();
            l.cmds.extend(extra);
            with_extra = l;
            &with_extra
        };
        if let Some(g) = self.hud.ghud.as_mut() {
            g.present(renderer, list, under, w, h)?;
        }
        Ok(())
    }

    /// Starts the teaching overlays of a new game: on or off (`[Academy] Teaching`), and the
    /// lesson its launch offers ([`lesson_set`]), taught only when they are on.
    pub(super) fn start_teaching(&mut self, on: bool, lessons: Option<LessonSet>) {
        self.hud.teach.on = on;
        self.hud.teach.teacher = lessons.filter(|_| on).and_then(Teacher::new);
        self.hud.teach.panel = None;
    }

    /// The player closed the lesson panel: nothing more of the lesson shows.
    fn close_lesson(&mut self) {
        if let Some(t) = self.hud.teach.teacher.as_mut() {
            t.dismiss();
        }
        self.hud.teach.panel = None;
        self.hud.dirty = true;
    }

    /// What the lesson reads of this frame: the snapshot's part, the station shown, the
    /// maps' course and drawings, the notepad.
    fn teach_look(&self, snap: &Snapshot) -> Observed {
        let mut o = Observed::of_snapshot(snap, &self.scene.combat_view.stations);
        o.station = Some(self.station());
        o.waypoints = self.map.course.waypoints.len();
        o.count_drawings(&self.map.drawings);
        o.identified = self.attack.notepad.ship.is_some();
        o.notepad_range = self.attack.notepad.range;
        o
    }

    /// The teaching overlays' draw commands for this frame (empty when they are off): the
    /// lesson moves on by what the frame shows, then its panel and highlight and the
    /// hovered station control's "what is this" line are drawn.
    fn teach_frame(
        &mut self,
        snap: &Snapshot,
        list: &opensh_ui::draw::DrawList,
        now: Instant,
    ) -> Vec<opensh_ui::draw::DrawCmd> {
        let mut out = Vec::new();
        let dt = self
            .hud
            .teach
            .drawn
            .replace(now)
            .map_or(0.0, |t| (now - t).as_secs_f32());
        if !self.hud.teach.on || self.behind_page {
            self.hud.teach.panel = None;
            return out;
        }
        let look = self
            .hud
            .teach
            .teacher
            .as_ref()
            .is_some_and(|t| !t.dismissed())
            .then(|| self.teach_look(snap));
        if let (Some(look), Some(t)) = (look, self.hud.teach.teacher.as_mut())
            && t.observe(look)
        {
            self.hud.dirty = true;
        }
        let screen = (
            self.size.width.max(1) as f32,
            self.size.height.max(1) as f32,
        );
        let scale = list.placed.first().map_or(screen.1 / 768.0, |p| p.scale);
        let station = self.station();
        let pointer = self.input.last_cursor.map(|p| (p.x as f32, p.y as f32));
        let keymap = &self.input.keymap;
        let Some(g) = self.hud.ghud.as_mut() else {
            return out;
        };
        let teach = &mut self.hud.teach;
        teach.panel = None;
        if let Some(t) = teach.teacher.as_ref().filter(|t| !t.dismissed()) {
            if let Some(h) = t.step().highlight
                && !t.complete()
                && let Some(r) = opensh_hud::teach::highlight_rect(h, &g.ui, &g.hud)
            {
                panel::draw_frame(r, scale, &mut out);
            }
            let text = {
                let ui = &g.ui;
                panel::panel_text(t, &|id| ui.menu_string(id), &|c| keymap.key_names(c))
            };
            teach.panel = panel::draw_panel(&mut g.ui, &text, screen, scale, &mut out);
        }
        // "What is this": the hovered station control's line under its data tooltip.
        let note = opensh_hud::teach::hovered_note(&g.ui, &g.hud, station);
        teach.tip.hover(note.map(|n| n.0));
        teach.tip.tick(dt);
        if let (Some((id, line)), Some(pointer)) = (note, pointer)
            && let Some((at, alpha)) = teach.tip.show(pointer)
        {
            let tip_scale = list
                .placed
                .iter()
                .rev()
                .find(|p| g.ui.tree.layout.items[p.node].id == id)
                .map_or(scale, |p| p.scale);
            let text = g.ui.menu_string(line);
            panel::draw_note(&mut g.ui, &text, at, tip_scale, screen, alpha, &mut out);
        }
        out
    }

    /// The interim text HUD (`--overlay-hud`): the instruments, the map under it when one
    /// is open, else the attack panels and crew screen; `bearing` is the view's.
    pub(super) fn draw_text_hud(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        snap: &Snapshot,
        bearing: f64,
        now: Instant,
    ) {
        let hud = HudInput {
            snapshot: Some(snap),
            info: &self.info,
            compression: self.link.compression,
            effective: self.link.effective,
            paused: self.link.paused,
            fire: &self.fire,
            view: &self.view,
            view_bearing: bearing,
            log: &self.log,
        };
        let mut chart_loading = false;
        let image = if self.map.is_open() {
            // The map covers the 3D view; the HUD (without the optics' reticle) on top.
            let mut view = self.view.clone();
            view.mode = ViewMode::External;
            let (hud_w, hud_h) = crate::map::hud_size(self.size.width, self.size.height);
            let hud_image = hud::draw(
                &HudInput { view: &view, ..hud },
                self.hud.help,
                hud_w,
                hud_h,
            );
            let map_tag = crate::memory::scope(crate::memory::Tag::MAP);
            let map_perf = crate::perf::scope(crate::perf::Stage::Map);
            let drawn = self.map.draw(
                snap,
                &self.info,
                self.size.width,
                self.size.height,
                Some(MAP_LOAD_BUDGET),
            );
            drop(map_tag);
            drop(map_perf);
            match drawn {
                Some((map, complete)) => {
                    chart_loading = !complete;
                    crate::map::compose(map, &hud_image)
                }
                None => hud_image,
            }
        } else {
            self.attack.book.prepare(vfs);
            let drawn = hud::draw_with(
                &hud,
                Some(&self.attack),
                Some(&self.crew),
                self.hud.help,
                self.size.width,
                self.size.height,
            );
            self.hud.buttons = drawn.buttons;
            self.hud.crew_buttons = drawn.crew_buttons;
            drawn.image
        };
        let image = self.with_debug_panel(image, snap);
        renderer.set_overlay(Some(&image));
        self.hud.drawn = Some(now);
        // Chart cells still loading: draw again on the next frame.
        self.hud.dirty = chart_loading;
    }
}
