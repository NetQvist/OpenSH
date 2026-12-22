//! The game's link to the simulation thread ([`SimLink`]: the thread, the interpolated
//! display clock, time compression and the `--script` orders), and the game's orders
//! through it: keys and buttons to commands, the map's orders, what the simulation
//! publishes each frame ([`Game::drain`]).

use super::*;
use crate::text_ids as tx;

/// The simulation thread and what the window keeps of its time.
pub(super) struct SimLink {
    pub(super) sim: SimThread,
    pub(super) interp: Interpolator,
    pub(super) compression: u32,
    pub(super) effective: f64,
    pub(super) paused: bool,
    /// The simulation was paused when the menu opened.
    pub(super) paused_before_menu: bool,
    /// The data set's time-compression limits (`crate::profile`).
    pub(super) limits: crate::profile::CompressionLimits,
    /// `--script` orders, given when the simulation reaches their time.
    script: Vec<crate::script::ScriptEntry>,
    /// The first script entry not given yet.
    script_next: usize,
}

impl SimLink {
    /// The link to a started simulation thread at `compression`.
    pub(super) fn new(
        sim: SimThread,
        compression: u32,
        script: Vec<crate::script::ScriptEntry>,
    ) -> Self {
        Self {
            sim,
            interp: Interpolator::default(),
            compression,
            effective: f64::from(compression),
            paused: false,
            paused_before_menu: false,
            limits: crate::profile::CompressionLimits::default(),
            script,
            script_next: 0,
        }
    }

    /// The newest snapshot.
    pub(super) fn latest(&self) -> Option<Arc<Snapshot>> {
        self.interp.latest().cloned()
    }

    /// The player's boat in the newest snapshot.
    pub(super) fn player_id(&self) -> Option<opensh_sim::UnitId> {
        self.interp
            .latest()
            .and_then(|s| s.player.as_ref())
            .map(|p| p.id)
    }

    /// Simulation time of what is shown: the interpolator's display clock (`interp.rs`).
    pub(super) fn shown_time(&self) -> f64 {
        self.interp.time()
    }

    /// Sends one command for `unit`.
    pub(super) fn order(&self, unit: opensh_sim::UnitId, command: opensh_sim::Command) {
        self.sim.send(SimControl::Order(Order { unit, command }));
    }

    /// Pauses or runs the simulation.
    pub(super) fn pause(&self, paused: bool) {
        self.sim.send(SimControl::Pause(paused));
    }

    /// Pause on, pause off (the pause keys and button).
    pub(super) fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        if !self.paused {
            // Unpausing returns to real time, not the factor before (the observer).
            self.set_compression(1);
        }
        self.pause(self.paused);
    }

    /// Sets time compression to `level`.
    pub(super) fn set_compression(&mut self, level: u32) {
        self.compression = level;
        self.sim.send(SimControl::Compression(level));
    }

    /// Takes the data set's time-compression limits (also for the simulation thread's
    /// attention checks).
    pub(super) fn set_limits(&mut self, limits: crate::profile::CompressionLimits) {
        self.limits = limits;
        self.sim.send(SimControl::Limits(limits));
        if self.compression > limits.top() {
            self.set_compression(limits.top());
        }
    }

    /// The next `--script` entry due at `tick`, taken.
    fn next_script(&mut self, tick: opensh_sim::Tick) -> Option<crate::script::ScriptEntry> {
        let e = self.script.get(self.script_next).cloned()?;
        if e.at > tick {
            return None;
        }
        self.script_next += 1;
        Some(e)
    }
}

impl Game {
    /// Gives an order as a key would.
    pub(super) fn order(&mut self, action: Action) {
        self.order_as(action);
    }

    /// Gives the `--script` entries whose time the newest snapshot has reached, as the
    /// headless run does ([`crate::session::Session::run`]): attack-station orders through
    /// the attack station, `fire` straight to the tube (bypassing the TDC), the rest as
    /// keys would. An order is given with the first snapshot at or after its time, so at
    /// high time compression it can come up to one snapshot late.
    pub(super) fn run_script(&mut self) {
        let Some(tick) = self.link.latest().map(|s| s.tick) else {
            return;
        };
        while let Some(e) = self.link.next_script(tick) {
            tracing::info!("script at {:.1} s: {:?}", tick.seconds(), e.action);
            match e.action.player() {
                Some(Action::Attack(a)) => self.attack_action(a),
                Some(action) => self.order_as(action),
                None => tracing::warn!(
                    "script: world orders and `fire at=` run in headless runs only: {:?}",
                    e.action
                ),
            }
        }
    }

    /// [`Game::order`] and the script's orders (a fire order goes through the TDC unless it
    /// sets a course, [`crate::controls::fire_through_tdc`]).
    pub(super) fn order_as(&mut self, action: Action) {
        let Some(snap) = self.link.latest() else {
            return;
        };
        let Some(player) = snap.player.as_ref() else {
            let line = self.log.messages().text(tx::NO_BOAT_TO_COMMAND);
            self.log.push(snap.tick, line.into());
            return;
        };
        let Some(boat) = snap.unit(player.id) else {
            return;
        };
        if !boat.alive {
            return;
        }
        // A radar order on a boat without a radar does nothing, silently (the observer,
        // 2026-12-14).
        if player.radar.is_none()
            && matches!(
                action,
                Action::Radar(_)
                    | Action::RadarFocus(_)
                    | Action::RadarFocusToggle
                    | Action::RadarTurn(_)
            )
        {
            return;
        }
        // A ping without an active sonar: the sound man's "sonar off" line, as his menu's
        // sonar orders get (`officer_gate`), and nothing is sent.
        if !player.sonar_fitted && matches!(action, Action::SonarPing) {
            self.log.report_asked(
                snap.tick,
                opensh_gamesound::speech::Report::Refusal(opensh_sim::crew::CrewRefusal::SonarOff),
            );
            return;
        }
        let helm_held = player
            .crew
            .as_ref()
            .is_none_or(|c| !c.away.contains(&opensh_sim::crew::Post::Helm));
        if helm_held
            && matches!(
                action,
                Action::Course(_)
                    | Action::CourseStep(_)
                    | Action::CourseToView
                    | Action::Rudder(_)
            )
        {
            // The player takes the helm: the navigator stops following the plotted course.
            self.map.course.take_helm();
        }
        let at = Instruments {
            player,
            heading: boat.heading,
            depth: player.keel_depth,
            periscope_depth: opensh_sim::orders::periscope_depth(player),
            view_bearing: self.view_bearing(&snap),
        };
        if let Action::Gun(g) = action {
            match opensh_hud::guns_ui::command(
                g,
                &self.scene.combat_view.stations,
                &snap,
                at.view_bearing,
            ) {
                Some(command) => {
                    if let Some(r) =
                        opensh_hud::guns_ui::reply(&command, &self.scene.combat_view.stations)
                    {
                        self.log.report(snap.tick, r);
                    }
                    self.link.order(player.id, command);
                }
                None => {
                    let line =
                        gun_refusal(g, &self.scene.combat_view.stations, self.log.messages());
                    self.log.push(snap.tick, line);
                }
            }
            return;
        }
        if let Action::Fire(spec) = action
            && let Some(commands) = crate::controls::fire_through_tdc(&spec, &at, &self.fire)
        {
            for command in commands {
                self.link.order(player.id, command);
            }
            return;
        }
        let commands = to_commands(action, &at, &self.fire);
        if commands.is_empty() {
            tracing::debug!("order refused: {action:?}");
            let line = self.log.messages().text(tx::CANNOT_DO);
            self.log.push(snap.tick, line.into());
        }
        for command in commands {
            self.link.order(player.id, command);
        }
    }

    /// Sends the fire control's tube, depth and speed setting to the TDC (so its solution
    /// on the HUD is for the selected tube).
    pub(super) fn sync_tdc(&mut self) {
        let Some(id) = self
            .link
            .latest()
            .and_then(|s| s.player.as_ref().filter(|p| p.tdc.is_some()).map(|p| p.id))
        else {
            return;
        };
        for command in [
            TdcCommand::Tube(self.fire.tube),
            TdcCommand::Depth(self.fire.depth),
            TdcCommand::SpeedSetting(self.fire.speed),
        ] {
            self.link.order(id, opensh_sim::Command::Tdc(command));
        }
    }

    /// Sends one command for the player's boat.
    pub(super) fn send_command(&mut self, command: opensh_sim::Command) {
        if let Some(id) = self.link.player_id() {
            self.link.order(id, command);
        }
    }

    /// One step of time compression up or down, within the data set's limits (and the
    /// transit levels above them with the `transit_compression` switch).
    pub(super) fn set_compression(&mut self, up: bool) {
        let next = step_compression(self.link.compression, up);
        if next > self.link.limits.top() {
            return;
        }
        if self.link.limits.map_only(next) && self.map.screen != Some(MapScreen::Navigation) {
            if let Some(snap) = self.link.latest() {
                let line = self.log.messages().line(
                    tx::COMPRESSION_MAP_ONLY,
                    &[&self.link.limits.render_3d.to_string()],
                );
                self.log.push(snap.tick, line);
            }
            return;
        }
        self.link.set_compression(next);
    }

    /// The packs' minimum key (Shift+N): contacts no longer drop compression below the
    /// data set's minimum (×128) while it runs at it or above (`CompressionLimits::minimum`).
    /// The line is the set's own (4997 / 4998), else OpenSH's (`Messages::minimum_compression`).
    pub(super) fn toggle_minimum(&mut self) {
        let Some(m) = self.link.limits.minimum else {
            return;
        };
        let mut limits = self.link.limits;
        limits.minimum_on = !limits.minimum_on;
        self.link.set_limits(limits);
        if let Some(snap) = self.link.latest() {
            let line = self
                .log
                .messages()
                .minimum_compression(limits.minimum_on, m);
            self.log.push(snap.tick, line);
        }
    }

    /// Raises or lowers the victory pennants: only docked in a home base on a career
    /// patrol (OAE's "only works in base"; `world::pennants`).
    pub(super) fn toggle_pennants(&mut self) {
        let Some(tick) = self.link.latest().map(|s| s.tick) else {
            return;
        };
        let home = self.board.as_ref().and_then(|b| b.docked()) == Some(false);
        if self.scene.pennants_up || home {
            self.scene.pennants_changed = Some(tick.seconds());
        }
        let id = if self.scene.pennants_up {
            self.scene.pennants_up = false;
            tx::PENNANTS_LOWERED
        } else if home {
            self.scene.pennants_up = true;
            tx::PENNANTS_RAISED
        } else {
            tx::PENNANTS_IN_BASE
        };
        let line = self.log.messages().text(id);
        self.log.push(tick, line.into());
    }

    /// The pennants to fly this frame: one per kill of the patrol while they are up, taken
    /// in when the boat leaves the base.
    pub(super) fn fly_pennants(&mut self, vfs: &Vfs, time: f64) {
        let home = self.board.as_ref().and_then(|b| b.docked()) == Some(false);
        if self.scene.pennants_up && !home {
            self.scene.pennants_up = false;
            self.scene.pennants_changed = Some(time);
        }
        self.scene.pennants.clear();
        if !self.scene.pennants_up {
            return;
        }
        let kills = self
            .board
            .as_ref()
            .map(|b| b.pennants())
            .unwrap_or_default();
        for (kind, tonnage) in kills {
            if self.scene.pennants.len() >= opensh_assets::pennants::MAX_PENNANTS {
                break;
            }
            if let Some(name) = self.scene.world.pennant_for(vfs, kind, tonnage) {
                self.scene.pennants.push(name);
            }
        }
    }

    /// Leaving the navigation map drops a compression above the 3D limit (×32) to it.
    pub(super) fn limit_compression_off_map(&mut self) {
        let cap = self.link.limits.render_3d.max(1);
        if self.map.screen != Some(MapScreen::Navigation) && self.link.compression > cap {
            self.link.set_compression(cap);
        }
    }

    /// Sends a map action's orders for the player's boat and logs its reports.
    pub(super) fn apply_map(&mut self, out: MapOutput) {
        if out == MapOutput::default() {
            return;
        }
        let Some(snap) = self.link.latest() else {
            return;
        };
        if let Some(player) = snap.player.as_ref() {
            for command in out.commands {
                self.link.order(player.id, command);
            }
        }
        for text in out.reports {
            self.log.push(snap.tick, text);
        }
        self.hud.dirty = true;
    }

    /// Takes everything the simulation published.
    pub(super) fn drain(&mut self, mut sound: Option<&mut GameAudio>) {
        let now = Instant::now();
        let mut spotted = Vec::new();
        // The sun clock of the last frame: the smoke report is by day only.
        self.log.set_night(self.scene.night);
        // The player at the sound station listens himself: the sound man's automatic
        // reports pause (`EventLog::set_player_listening`).
        let listening = self.hydrophone_manned();
        self.log.set_player_listening(listening);
        if let Some(p) = self.link.sim.drain() {
            let gate = crate::spotting::GunGate::of(&p.snapshot, &p.combat);
            spotted.extend(self.spotting.on_events(&p.events, &p.snapshot, gate));
            let player = p.snapshot.player.as_ref().map(|pl| pl.id);
            self.loss.on_events(&p.events, player);
            self.log.observe(&p.snapshot);
            if !listening && let Some(r) = self.sonar.observe(&p.snapshot) {
                self.log.report(p.snapshot.tick, r);
            }
            self.scene.effects.on_events(&p.events);
            self.scene.effects.observe(&p.snapshot);
            self.scene.ships.on_events(&p.events);
            self.scene.ships.observe(&p.snapshot);
            self.scene.marks.on_events(&p.events, &p.snapshot);
            self.scene.marks.observe(&p.snapshot);
            self.scene.event_cam.on_events(&p.events, &p.snapshot);
            self.scene.remote_cam.on_events(&p.events, &p.snapshot);
            self.scene.crews.on_events(&p.events, &p.snapshot);
            self.scene.interiors.on_events(&p.events, &p.snapshot);
            // Near blasts and collisions jolt the first-person camera and fade the screen.
            self.view.on_events(&p.events, &p.snapshot);
            self.scene
                .combat
                .observe(&p.combat, p.snapshot.tick.seconds());
            self.scene.combat.on_events(&p.events, &p.snapshot);
            self.scene.combat_view = p.combat.clone();
            if let Some(m) = &p.mission {
                self.log_kills(m, &p.snapshot);
                self.mission = p.mission.clone();
            }
            self.detected = p.player_detected;
            self.take_debug_view(p.debug.clone());
            self.mission_radio(&p.events);
            if !p.events.is_empty() {
                self.log.extend(&p.events, Some(&p.snapshot));
                self.hud.dirty = true;
                // A torpedo of the player's leaves: the red needle times it from the TDC's
                // estimate of the run at that moment (the manual: "computed from the range
                // known ... at the moment of firing").
                let player = p.snapshot.player.as_ref().map(|q| q.id);
                let now = p.snapshot.tick.seconds();
                let estimate = p
                    .snapshot
                    .player
                    .as_ref()
                    .and_then(|q| q.tdc.as_ref())
                    .and_then(|t| t.solution)
                    .map(|s| s.run_time as f32);
                for e in &p.events {
                    if let opensh_sim::SimEventKind::TorpedoFired {
                        shooter, torpedo, ..
                    } = e.kind
                        && Some(shooter) == player
                    {
                        self.hud.torpedo_estimates.retain(|t| now - t.1 < 3600.0);
                        self.hud.torpedo_estimates.push((torpedo, now, estimate));
                    }
                }
            }
            if let Some(sound) = sound.as_deref_mut() {
                sound.observe_guns(&p.combat.gun_reports);
                sound.on_events(&p.events, &p.snapshot);
                sound.concussion_events(&p.events, &p.snapshot);
                sound.speak(&self.log.take_spoken(), &p.snapshot);
            }
            // The picture, the sea and the ambience follow the simulation's weather.
            if let Some(w) = &p.snapshot.weather {
                if let Some(sea) = w.sea {
                    self.scene.sea_state = sea;
                }
                self.scene.sky.follow(w);
                if let Some(sound) = sound {
                    let (wind, rain) = crate::sky::sound_weather(w);
                    sound.set_weather(wind, rain);
                }
            }
            self.follow_debug_clock(&p.snapshot);
            self.link.compression = p.compression;
            self.link.effective = p.effective;
            self.link.paused = p.paused;
            let rate = if p.paused { 0.0 } else { p.effective };
            self.link.interp.push(p.snapshot, now, rate);
        }
        for r in spotted {
            self.spotting_reaction(r);
        }
        // A replay's playback: started, out of step, ended (`crate::replay`).
        for news in self.link.sim.replay_news() {
            let tick = self.link.latest().map_or(opensh_sim::Tick(0), |s| s.tick);
            let text = news.text(self.log.messages());
            self.log.push(tick, text);
            self.hud.dirty = true;
        }
        self.leave_flooded_station();
        if let Some(b) = self.board.as_mut() {
            let messages = self.log.messages();
            let words = |id: u32| messages.text(id).to_string();
            let s = b.sync(&words, &mut self.hud.orders, &mut self.hud.radio);
            for entry in s.new_log {
                self.hud.captains_log.push(entry);
            }
            self.hud.dirty |= s.changed;
            if let Some(snap) = self.link.interp.latest() {
                let tick = snap.tick;
                for (text, own) in s.new_radio {
                    let line =
                        own.unwrap_or_else(|| self.log.messages().line(tx::RADIO_LINE, &[&text]));
                    self.log.push(tick, line);
                }
            }
            if s.ended.is_some() {
                self.patrol_end = s.ended;
            }
        }
        self.world_radio();
    }

    /// The radio lines of the campaign's world around a single mission: to the radio
    /// messages page and the message log.
    fn world_radio(&mut self) {
        let (Some(radio), Some(snap)) = (self.radio.as_ref(), self.link.interp.latest()) else {
            return;
        };
        let tick = snap.tick;
        for (time, text) in radio.take_lines() {
            let line = self.log.messages().line(tx::RADIO_LINE, &[&text]);
            self.log.push(tick, line);
            self.hud.radio.push(opensh_ui::hud::LogLine {
                time,
                role: "RA".to_string(),
                text,
                category: opensh_ui::hud::model::RadioCategory::Received,
            });
            self.hud.dirty = true;
        }
    }

    /// Mission messages also go to the radio messages page (`F10`/`radio-messages`) with
    /// the radio man's code, in the received list.
    pub(super) fn mission_radio(&mut self, events: &[opensh_sim::SimEvent]) {
        for e in events {
            if let opensh_sim::SimEventKind::MissionMessage { text, .. } = &e.kind {
                let t = self.info.time_at(e.tick.seconds());
                self.hud.radio.push(opensh_ui::hud::LogLine {
                    time: (t.hour, t.minute),
                    role: "RA".to_string(),
                    text: text.trim().to_string(),
                    category: opensh_ui::hud::model::RadioCategory::Received,
                });
                self.hud.dirty = true;
            }
        }
    }
}
