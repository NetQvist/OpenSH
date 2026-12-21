//! The HUD's game operations ([`GameOp`]): station and time buttons, reports, the radio
//! man's requests, map tools.

use super::*;

impl Game {
    /// Carries out one of the HUD's game operations.
    pub(super) fn game_op(&mut self, op: GameOp) {
        match op {
            GameOp::Station(s) => self.pick_station(s),
            GameOp::Compression(d) => self.set_compression(d > 0),
            GameOp::TogglePause => self.link.toggle_pause(),
            GameOp::TogglePeriscope => self.move_periscope(None),
            GameOp::PeriscopeLever(dir) => {
                let scope = opensh_hud::game_hud::station_scope(self.station());
                self.order(match dir.signum() {
                    0 => Action::PeriscopeStop(scope),
                    d => Action::Periscope {
                        scope,
                        step: f64::from(d),
                    },
                });
            }
            GameOp::ReturnToCourse => {
                let out = self.map.resume_course();
                self.apply_map(out);
            }
            GameOp::DepthUnderKeel => self.depth_under_keel(),
            GameOp::WeatherReport => self.weather_report(),
            GameOp::ReportWeather => self.report_weather(),
            GameOp::NearestVisual => {
                if let Some(snap) = self.link.latest() {
                    let r = nearest_visual(&snap, self.log.rules());
                    self.log.report(snap.tick, r);
                    self.hud.dirty = true;
                }
            }
            GameOp::Propulsion(recharge) => {
                if let Some(me) = self.link.player_id() {
                    self.link
                        .order(me, opensh_sim::Command::Propulsion { recharge });
                    if let Some(snap) = self.link.latest() {
                        let r = opensh_gamesound::speech::Report::Propulsion { recharge };
                        self.log.report(snap.tick, r);
                    }
                    self.hud.dirty = true;
                }
            }
            GameOp::IdentifyTarget => self.identify_target(),
            GameOp::EngineerReport(ask) => {
                if let Some(snap) = self.link.latest() {
                    self.log.engineer_report(&snap, ask);
                    self.hud.dirty = true;
                }
            }
            GameOp::Request { request, order } => self.patrol_request(request, &order),
            GameOp::OfficerSolution => self.officer_solution(),
            GameOp::TorpedoTarget(order) => self.torpedo_target(order),
            GameOp::GunTarget(order) => self.gun_target(order),
            GameOp::MapTool(tool) => {
                let out = self.map.press_tool(tool);
                self.apply_map(out);
            }
            GameOp::SpeedSetting(i) => {
                self.fire.speed = i;
                self.sync_tdc();
            }
            GameOp::Sonar(order) => {
                if let Some(snap) = self.link.latest() {
                    let r = self.sonar.order(order, &snap);
                    self.log.report(snap.tick, r);
                    self.hud.dirty = true;
                }
            }
            GameOp::Command(name) => match crate::keymap::command_resolved(name) {
                Some(r) => {
                    self.resolved_key(r, None);
                }
                None => self.unavailable(name),
            },
            GameOp::Navigator(ask) => {
                let range = self
                    .link
                    .latest()
                    .and_then(|s| s.player.as_ref()?.supplies?.range);
                let out = self.map.navigator_report(ask, range);
                self.apply_map(out);
            }
            GameOp::SearchPattern(n) => {
                let out = self.map.search_pattern(n);
                self.apply_map(out);
            }
            GameOp::PlotCourse => {
                if self.station() != Station::NavigationMap {
                    self.pick_station(Station::NavigationMap);
                }
                let out = self.map.plot_course();
                self.apply_map(out);
            }
            GameOp::SonarRange { precise } => self.sonar_range(precise),
            GameOp::Gramophone(order) => self.gramophone(order),
            GameOp::Unavailable(name) => self.unavailable(&name),
        }
    }

    fn depth_under_keel(&mut self) {
        // The echo sounder pings (heard by no enemy unless the extra `ping_betrayal` is on).
        if let Some(me) = self.link.player_id() {
            self.link.order(me, opensh_sim::Command::EchoSounding);
        }
        // The navigator's sounding, with his error (`sounded_depth_under_keel`).
        if let Some(snap) = self.link.latest()
            && let Some(d) = snap
                .player
                .as_ref()
                .and_then(|p| p.sounded_depth_under_keel)
        {
            let r = opensh_gamesound::speech::Report::DepthUnderKeel(d.max(0.0).round() as u32);
            self.log.report(snap.tick, r);
            self.hud
                .sounds
                .push(opensh_gamesound::interface::ECHO_SOUNDER);
            self.hud.dirty = true;
        }
    }

    fn weather_report(&mut self) {
        // The radio man sends the weather here to headquarters; the log shows what
        // went out (the data's weather summary, string 4128). On a career patrol
        // the board sends it and headquarters acknowledges it on the radio
        // (`PatrolRequest::WeatherReport`; "Report sent!" and the packs' reply).
        // The boat's fittings react to the report (OAE's aerial goes up).
        if let Some(me) = self.link.player_id() {
            self.link.order(
                me,
                opensh_sim::Command::Report(opensh_sim::command::RadioReport::Weather),
            );
        }
        let on_board = self.board.as_ref().inspect(|b| {
            b.request(opensh_hud::game_hud::PatrolRequest::WeatherReport);
        });
        if let Some(snap) = self.link.latest()
            && let Some(r) = weather_summary(&snap)
        {
            if on_board.is_none() {
                let t = self.info.time_at(snap.tick.seconds());
                let text = self
                    .log
                    .messages()
                    .text(crate::text_ids::WEATHER_SENT)
                    .to_string();
                self.hud.radio.push(opensh_ui::hud::LogLine {
                    time: (t.hour, t.minute),
                    role: String::new(),
                    text: text.clone(),
                    category: opensh_ui::hud::model::RadioCategory::Sent,
                });
                self.log.push(snap.tick, text);
            }
            self.log.report(snap.tick, r);
            self.hud.dirty = true;
        }
    }

    fn report_weather(&mut self) {
        // The officer's weather report (the navigator's line, text only: no set
        // has a voice line). The graphs' `Report_weather` order goes to the
        // simulation too (OAE's aerial reacts to it).
        if let Some(me) = self.link.player_id() {
            self.link.order(
                me,
                opensh_sim::Command::Report(opensh_sim::command::RadioReport::Weather),
            );
        }
        if let Some(snap) = self.link.latest()
            && let Some(r) = weather_summary(&snap)
        {
            self.log.report(snap.tick, r);
            self.hud.dirty = true;
        }
    }

    fn identify_target(&mut self) {
        let Some(snap) = self.link.latest() else {
            return;
        };
        let refused = snap
            .player
            .as_ref()
            .is_some_and(|p| p.realism.no_weapon_officer_assist);
        if refused {
            let line = self.log.messages().text(crate::text_ids::NO_OFFICER_ASSIST);
            self.log.push(snap.tick, line.into());
        } else {
            self.log.report(
                snap.tick,
                opensh_gamesound::speech::Report::IdentifyingTarget,
            );
            self.attack_action(AttackAction::IdentifyTarget);
        }
    }

    fn officer_solution(&mut self) {
        let refused = self.link.latest().is_some_and(|s| {
            s.player
                .as_ref()
                .is_some_and(|p| p.realism.no_weapon_officer_assist)
        });
        if refused {
            if let Some(snap) = self.link.latest() {
                let line = self.log.messages().text(crate::text_ids::NO_OFFICER_ASSIST);
                self.log.push(snap.tick, line.into());
            }
        } else {
            self.attack_action(AttackAction::Lock);
            self.attack_action(AttackAction::Send);
        }
    }

    /// The weapons officer locks the TDC on the target he finds; with assisted targeting
    /// his estimate goes to the TDC with it.
    fn torpedo_target(&mut self, order: opensh_hud::officer_targets::TargetOrder) {
        let Some(snap) = self.link.latest() else {
            return;
        };
        let range = self.scene.combat_view.crew.torpedo_recommended;
        let found = opensh_hud::officer_targets::torpedo_target(&snap, order, range);
        self.target_answer(order, found.is_some());
        let Some(target) = found else {
            return;
        };
        let pick = opensh_hud::tdc_panel::TargetPick::Unit(target);
        self.attack_action_on(AttackAction::Lock, pick);
        let assisted = snap
            .player
            .as_ref()
            .is_some_and(|p| !p.realism.manual_targeting);
        if assisted {
            self.attack_action_on(AttackAction::Send, pick);
        }
    }

    /// The watch officer gives the deck gun the target he finds.
    fn gun_target(&mut self, order: opensh_hud::officer_targets::TargetOrder) {
        use opensh_sim::guns::{GunCommand, GunStation};
        let Some(snap) = self.link.latest() else {
            return;
        };
        let combat = &self.scene.combat_view;
        let found = opensh_hud::officer_targets::gun_target(
            &snap,
            order,
            combat.crew.deck_recommended,
            &combat.stations,
        );
        self.target_answer(order, found.is_some());
        if let (Some(target), Some(me)) = (found, self.link.player_id()) {
            self.link.order(
                me,
                opensh_sim::Command::Guns(GunCommand::Target {
                    station: GunStation::Deck,
                    target: Some(target),
                }),
            );
        }
    }

    fn target_answer(&mut self, order: opensh_hud::officer_targets::TargetOrder, found: bool) {
        let Some(snap) = self.link.latest() else {
            return;
        };
        let id = if found {
            order.answer()
        } else {
            order.none_found()
        };
        let line = self.log.messages().text(id).to_string();
        self.log.push(snap.tick, line);
        self.hud.dirty = true;
    }

    fn gramophone(&mut self, order: opensh_gamesound::gramophone::GramophoneOrder) {
        use opensh_gamesound::gramophone::GramophoneOrder as G;
        self.gramophone = (self.gramophone.0.wrapping_add(1), Some(order));
        if let Some(snap) = self.link.latest() {
            use crate::text_ids as tx;
            let k = match order {
                G::Play => 0,
                G::Stop => 1,
                G::Next => 2,
                G::Prev => 3,
            };
            let m = self.log.messages();
            let text = format!(
                "RA: {}: {}",
                m.text(tx::GRAMOPHONE),
                m.text(tx::GRAMOPHONE_ORDERS + k)
            );
            self.log.push(snap.tick, text);
            self.hud.dirty = true;
        }
    }

    /// The sound man's range to the locked target by an active ping along its bearing
    /// (his "Sonar" menu): the range in metres (4915; rounded to
    /// 10 m) or, estimated, its range word (4916–4918, the data's `Contacts.cfg` ranges);
    /// the no-target line (4914) without a lock or a contact on it. The ping goes out
    /// as any ping does (heard by the escorts; the simulation ignores it on a boat without
    /// a sonar). *Ours*: the answer comes at once from the contact's range.
    fn sonar_range(&mut self, precise: bool) {
        let Some(snap) = self.link.latest() else {
            return;
        };
        let Some(p) = snap.player.as_ref() else {
            return;
        };
        let m = self.log.messages();
        let lock = p.tdc.as_ref().and_then(|t| t.tdc.lock);
        let contact = lock.and_then(|t| opensh_hud::periscope::lockable_view(&snap, t));
        let (text, ping) = match contact {
            None => (m.text(4914).to_string(), None),
            Some(c) if precise => {
                let r = ((c.range / 10.0).round() * 10.0) as i64;
                (m.line(4915, &[&r.to_string()]), Some(c.bearing))
            }
            Some(c) => {
                use opensh_sim::sensors::acoustic::RangeClass;
                let k = match m.range_class(c.range) {
                    RangeClass::Short => 0,
                    RangeClass::Medium => 1,
                    RangeClass::Long => 2,
                };
                (m.text(4916 + k as u32).to_string(), Some(c.bearing))
            }
        };
        let tick = snap.tick;
        if let Some(bearing) = ping
            && let Some(me) = self.link.player_id()
        {
            self.link
                .order(me, opensh_sim::Command::SonarPing { bearing });
        }
        self.log.push(tick, format!("SO: {text}"));
        self.hud.dirty = true;
    }

    /// A request from the radio man's menu: posted on the career board where the data set
    /// offers it (`CareerSwitches`), else the menu entry is done as itself.
    pub(super) fn patrol_request(
        &mut self,
        request: opensh_hud::game_hud::PatrolRequest,
        order: &str,
    ) {
        use opensh_hud::game_hud::PatrolRequest as R;
        // The radio page's buttons (its line, and the board's request on a career patrol).
        match request {
            R::ContactReport => {
                self.apply_pages(vec![opensh_ui::hud::PageCommand::SendContactReport]);
                return;
            }
            R::StatusReport => {
                self.apply_pages(vec![opensh_ui::hud::PageCommand::SendStatusReport]);
                return;
            }
            _ => {}
        }
        // Stock's "Report contacts" button (2905) names the nearest radio contact heard; the
        // packs relabel it "Abandon" and offer the abandon-ship request instead.
        let request = if request == R::AbandonShip
            && order.eq_ignore_ascii_case("report contacts")
            && !self
                .board
                .as_ref()
                .is_some_and(|b| b.switches().abandon_ship)
        {
            R::NearestContact
        } else {
            request
        };
        let offered = self.board.as_ref().is_some_and(|b| {
            let s = b.switches();
            match request {
                R::NewGrid => s.grid_change,
                R::AbandonShip => s.abandon_ship,
                R::EndAtPort => b.port().is_some(),
                R::LeaveAtSea | R::ContinueMission => false,
                R::ContactReport | R::StatusReport | R::WeatherReport | R::NearestContact => true,
            }
        });
        // A single mission in the campaign's world hears radio contacts too.
        if request == R::NearestContact
            && let Some(r) = self.radio.as_ref()
        {
            r.request(request);
            self.hud.dirty = true;
            return;
        }
        // No campaign around the boat: no radio contact can have been heard (stock's 4810).
        if request == R::NearestContact
            && !offered
            && let Some(snap) = self.link.latest()
        {
            // Only where the set has stock's pair (the packs reuse the ids for abandoning).
            use opensh_campaign::world::text_ids::{NEAREST_CONTACT, NO_RADIO_CONTACT};
            let m = self.log.messages();
            let text = if m.text(NEAREST_CONTACT).contains('%') {
                m.text(NO_RADIO_CONTACT).to_string()
            } else {
                String::new()
            };
            self.log.push(snap.tick, text);
            self.hud.dirty = true;
            return;
        }
        match self.board.as_ref() {
            Some(b) if offered => b.request(request),
            _ => self.unavailable(order),
        }
        self.hud.dirty = true;
    }

    /// Refuses an officer's order the boat cannot carry out now (`crate::officer_gate`):
    /// reports the refusal (the crew's through the report path: speaker and voice where
    /// the data has them; a silent one says nothing) and returns true.
    pub(super) fn officer_refused(
        &mut self,
        officer: opensh_ui::hud::Officer,
        order: &str,
    ) -> bool {
        let Some(snap) = self.link.latest() else {
            return false;
        };
        let Some(player) = snap.player.as_ref() else {
            return false;
        };
        let boat = opensh_hud::officer_gate::Boat {
            player,
            guns: &self.scene.combat_view.stations,
        };
        let Some(refusal) = opensh_hud::officer_gate::refusal(officer, order, boat) else {
            return false;
        };
        use opensh_hud::officer_gate::Refusal;
        match refusal {
            Refusal::Crew(r) => self
                .log
                .report_asked(snap.tick, opensh_gamesound::speech::Report::Refusal(r)),
            Refusal::Line(line) => {
                let text = self.log.messages().text(line).to_string();
                self.log.push(snap.tick, text);
            }
            Refusal::Silent => {}
        }
        true
    }

    /// Logs an order or button OpenSH does not carry out yet.
    pub(super) fn unavailable(&mut self, name: &str) {
        if let Some(snap) = self.link.latest() {
            let line = self
                .log
                .messages()
                .line(crate::text_ids::NOT_AVAILABLE, &[name]);
            self.log.push(snap.tick, line);
        }
    }
}

/// The weather summary of the snapshot's weather (string 4128), if it has one.
fn weather_summary(snap: &Snapshot) -> Option<opensh_gamesound::speech::Report> {
    let w = snap.weather.as_ref()?;
    let l = opensh_sim::weather::levels_of(&w.conditions);
    let lv = |v: i64| v.clamp(0, 3) as u8;
    Some(opensh_gamesound::speech::Report::WeatherSummary {
        fog: lv(l.fog),
        clouds: lv(l.clouds),
        precip: lv(l.precip),
        wind: l.wind_speed.max(0.0).round() as u32,
        heading: l.wind_heading_deg.rem_euclid(360.0).round() as u32 % 360,
    })
}

/// The watch officer's nearest visual contact (the data's `Report_nearest_visual_contact`):
/// the nearest ship or boat the boat holds in sight, its bearing off the bow and range (rounded
/// as the set's officers round them, `ReportRules::round_range`); none while dived (the watch
/// is below; the packs' documents: on the surface) or with nothing in sight.
pub(super) fn nearest_visual(
    snap: &Snapshot,
    rules: &opensh_gamesound::events::ReportRules,
) -> opensh_gamesound::speech::Report {
    use opensh_gamesound::speech::{off_bow, whole_degrees};
    let surfaced = snap.player.as_ref().is_some_and(|p| p.surfaced);
    let seen = snap
        .contacts
        .iter()
        .filter(|c| {
            snap.unit(c.target)
                .is_some_and(|u| u.alive && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine))
        })
        .min_by(|a, b| a.range.total_cmp(&b.range))
        .filter(|_| surfaced);
    opensh_gamesound::speech::Report::NearestVisual(seen.map(|c| {
        (
            whole_degrees(off_bow(snap, c.bearing)),
            rules.round_range(c.range),
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::nearest_visual;
    use opensh_gamesound::events::ReportRules;
    use opensh_gamesound::speech::Report;
    use opensh_sim::sensors::ContactView;
    use opensh_sim::snapshot::{PlayerView, UnitView};
    use opensh_sim::{Snapshot, UnitId, UnitKind};

    #[test]
    fn the_nearest_ship_in_sight_rounded_and_none_dived() {
        let unit = |i: u32, kind| UnitView {
            id: UnitId(i),
            kind,
            ..UnitView::default()
        };
        let contact = |i: u32, bearing: f64, range: f64| ContactView {
            target: UnitId(i),
            bearing,
            range,
        };
        let mut snap = Snapshot {
            player: Some(PlayerView {
                surfaced: true,
                ..PlayerView::default()
            }),
            units: vec![
                unit(0, UnitKind::Submarine),
                unit(1, UnitKind::Ship),
                unit(2, UnitKind::Aircraft),
                unit(3, UnitKind::Ship),
            ],
            contacts: vec![
                contact(1, 1.0, 5_230.0),
                contact(2, 2.0, 300.0),
                contact(3, std::f64::consts::FRAC_PI_2, 2_345.0),
            ],
            ..Snapshot::capture(&opensh_sim::SimState::new(0))
        };
        let rules = ReportRules {
            range_steps: vec![(10_000.0, 100.0)],
            range_step_beyond: 1_000.0,
            ..ReportRules::default()
        };
        // The aircraft is nearer but not a surface contact.
        assert_eq!(
            nearest_visual(&snap, &rules),
            Report::NearestVisual(Some((90, 2_300)))
        );
        assert_eq!(
            nearest_visual(&snap, &ReportRules::default()),
            Report::NearestVisual(Some((90, 2_345)))
        );
        if let Some(p) = snap.player.as_mut() {
            p.surfaced = false;
        }
        // Off the bow of a boat on another course.
        snap.units[0].heading = std::f64::consts::PI;
        assert_eq!(
            nearest_visual(&snap, &ReportRules::default()),
            Report::NearestVisual(Some((270, 2_345)))
        );
        snap.player.as_mut().unwrap().surfaced = false;
        assert_eq!(nearest_visual(&snap, &rules), Report::NearestVisual(None));
    }
}
