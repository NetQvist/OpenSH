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
                let scope = crate::game_hud::station_scope(self.station());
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
            GameOp::DepthUnderKeel => {
                if let Some(snap) = self.link.latest()
                    && let Some(d) = snap.player.as_ref().and_then(|p| p.depth_under_keel)
                {
                    let r =
                        opensh_gamesound::speech::Report::DepthUnderKeel(d.max(0.0).round() as u32);
                    self.log.report(snap.tick, r);
                    self.hud.dirty = true;
                }
            }
            GameOp::WeatherReport => {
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
                    b.request(crate::campaign::career::PatrolRequest::WeatherReport);
                });
                if let Some(snap) = self.link.latest()
                    && let Some(w) = snap.weather.as_ref()
                {
                    let l = opensh_sim::weather::levels_of(&w.conditions);
                    let lv = |v: i64| v.clamp(0, 3) as u8;
                    let r = opensh_gamesound::speech::Report::WeatherSummary {
                        fog: lv(l.fog),
                        clouds: lv(l.clouds),
                        precip: lv(l.precip),
                        wind: l.wind_speed.max(0.0).round() as u32,
                        heading: l.wind_heading_deg.rem_euclid(360.0).round() as u32 % 360,
                    };
                    if on_board.is_none() {
                        let t = self.info.time_at(snap.tick.seconds());
                        let text = "Weather report sent to headquarters.".to_string();
                        self.hud.radio.push(opensh_ui::hud::LogLine {
                            time: (t.hour, t.minute),
                            role: String::new(),
                            text: text.clone(),
                        });
                        self.log.push(snap.tick, text);
                    }
                    self.log.report(snap.tick, r);
                    self.hud.dirty = true;
                }
            }
            GameOp::EngineerReport(ask) => {
                if let Some(snap) = self.link.latest() {
                    self.log.engineer_report(&snap, ask);
                    self.hud.dirty = true;
                }
            }
            GameOp::Request { request, order } => self.patrol_request(request, &order),
            GameOp::OfficerSolution => {
                let refused = self.link.latest().is_some_and(|s| {
                    s.player
                        .as_ref()
                        .is_some_and(|p| p.realism.no_weapon_officer_assist)
                });
                if refused {
                    if let Some(snap) = self.link.latest() {
                        self.log.push(
                            snap.tick,
                            "Weapons officer: no assistance at this realism setting.".into(),
                        );
                    }
                } else {
                    self.attack_action(AttackAction::Lock);
                    self.attack_action(AttackAction::Send);
                }
            }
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
            GameOp::Unavailable(name) => self.unavailable(&name),
        }
    }

    /// A request from the radio man's menu: posted on the career board where the data set
    /// offers it (`CareerSwitches`), else the menu entry is done as itself.
    pub(super) fn patrol_request(
        &mut self,
        request: crate::campaign::career::PatrolRequest,
        order: &str,
    ) {
        use crate::campaign::career::PatrolRequest as R;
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
                R::ContactReport | R::StatusReport | R::WeatherReport | R::NearestContact => true,
            }
        });
        // No career patrol: no radio contact can have been heard (stock's 4810).
        if request == R::NearestContact
            && !offered
            && let Some(snap) = self.link.latest()
        {
            self.log
                .push(snap.tick, "No radio messages received!".into());
            self.hud.dirty = true;
            return;
        }
        match self.board.as_ref() {
            Some(b) if offered => b.request(request),
            _ => self.unavailable(order),
        }
        self.hud.dirty = true;
    }

    /// Logs an order or button OpenSH does not carry out yet.
    pub(super) fn unavailable(&mut self, name: &str) {
        if let Some(snap) = self.link.latest() {
            self.log
                .push(snap.tick, format!("Not available in OpenSH yet: {name}"));
        }
    }
}
