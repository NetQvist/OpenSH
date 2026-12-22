use super::*;

impl CareerRun {
    /// Carries out a request at simulation state `state` (patrol start `start`); true when
    /// a message went out by radio (a status or weather report at radio depth, a grid
    /// request the set takes at that depth-gauge reading), which the caller counts for the
    /// enemy's air strike chance. [`PatrolRequest::ContactReport`] and
    /// [`PatrolRequest::NearestContact`] belong to the world (`super::PatrolStreamer`).
    pub fn request(&mut self, req: PatrolRequest, state: &SimState, start: CampaignTime) -> bool {
        if self.tracker.phase == PatrolPhase::InBase {
            return false;
        }
        let mut sent = false;
        let t = start.plus_minutes(state.tick.seconds() / 60.0);
        let player = state.player().filter(|p| state.units[p.index()].alive);
        // The radio sends surfaced or about periscope or snorkel depth (`Depths::radio_depth`).
        let surfaced = player.is_some_and(|p| {
            let body = &state.bodies[p.index()];
            match &state.class_of(p).params {
                ClassParams::Submarine(s) => s.depths.radio_depth(s.keel_depth(body)),
                _ => opensh_sim::physics::SubmarineParams::surfaced(body),
            }
        });
        let hull = player.map_or(0.0, |p| state.damage.integrity(p));
        let no = || self.texts.text(world_ids::OWN_NO_REQUEST);
        match req {
            PatrolRequest::NewGrid => {
                let line = if self.switches.grid_change {
                    let fuel = player.map_or(0.0, |p| state.supplies.fuel(p));
                    let done = self.tracker.station_done.is_some();
                    // The depth gauge: the keel depth (a boat without depths: 0 surfaced).
                    let gauge = player.map_or(f64::NAN, |p| {
                        let body = &state.bodies[p.index()];
                        match &state.class_of(p).params {
                            ClassParams::Submarine(s) => s.keel_depth(body),
                            _ if opensh_sim::physics::SubmarineParams::surfaced(body) => 0.0,
                            _ => f64::NAN,
                        }
                    });
                    let seed = self.career.seed ^ u64::from(self.tracker.orders.number);
                    sent = self.grid_rules.takes(gauge);
                    self.grid_change.request(
                        &self.grid_rules,
                        t,
                        gauge,
                        done,
                        fuel,
                        seed,
                        &self.texts,
                    )
                } else {
                    self.texts.get(91).unwrap_or_else(no)
                };
                self.radio(t, hq_line(&self.texts, &line));
            }
            PatrolRequest::AbandonShip => {
                if self.switches.abandon_ship
                    && let Some(line) = self.abandon.order(t, &self.texts)
                {
                    self.radio(t, line);
                }
            }
            PatrolRequest::EndAtPort => {
                if let Some(port) = self.port.clone() {
                    tracing::info!("career: the patrol ends at {port}");
                    self.tracker.orders.base_name = port;
                    self.tracker.ended = Some(t);
                    self.end_as(t, hull, false, None);
                }
            }
            PatrolRequest::LeaveAtSea => {
                // Leaving a patrol with no base to dock at: below 100 % realism the boat simply
                // returns home, the patrol not completed; at 100 % realism the career is abandoned.
                // Only while surfaced (refused while submerged). The page offers "Dock at" the
                // first base within 25 km (the patrol is completed); else Return to base below 100
                // % realism, "Abandon Career" at 100 %. The patrol is booked in full either way;
                // only the completed-patrol items need the dock.
                let afloat = player.is_some_and(|p| state.on_surface(p));
                if !afloat {
                    return false;
                }
                if let Some(base) = self.reach.clone() {
                    tracing::info!("career: the patrol ends at {base} (Dock at)");
                    self.tracker.orders.base_name = base;
                    self.tracker.ended = Some(t);
                    self.end_as(t, hull, false, None);
                } else {
                    let full = self.data.rules.realism_scale(&self.career.realism) >= 1.0;
                    tracing::info!(full, "career: the patrol is left at sea");
                    let ends = full.then_some(CareerEnd::Abandoned);
                    self.end_with(t, hull, false, ends, false);
                }
            }
            PatrolRequest::StatusReport => {
                use opensh_campaign::world::text_ids::{REPORT_FAILED, REPORT_SENT};
                // Sent at radio depth only (*ours*, as the grid request).
                if !surfaced {
                    let line = self.texts.text(REPORT_FAILED);
                    self.radio(t, sent_line(line));
                } else {
                    let torpedoes = player.map_or(0, |p| state.weapons.torpedoes_aboard(p));
                    if let Some(p) = player {
                        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
                        let pos = origin.offset(state.bodies[p.index()].position);
                        let report = sea_log::status_report(
                            &|id: u32| self.texts.text(id),
                            t,
                            self.career.boat(),
                            pos.wrapped().to_geo(),
                            torpedoes,
                            &self.tracker.kills,
                        );
                        self.radio(t, sent_line(report));
                    }
                    let line = self.texts.text(REPORT_SENT);
                    self.radio(t, sent_line(line));
                    sent = true;
                    // One answer, late (from 10 minutes, by the hour; one report answered
                    // per two hours): `hq::StatusReplies`; stock's is fixed now, the packs'
                    // chosen when due (`kills.rs`).
                    let seed = self.career.seed ^ u64::from(self.tracker.orders.number);
                    let tonnage = kills::enemy_tonnage_sunk(&self.tracker.kills);
                    let stock = opensh_campaign::career::hq::StockAnswer::of(torpedoes, tonnage);
                    self.status_replies.sent(t, seed, stock);
                }
            }
            PatrolRequest::WeatherReport => {
                use opensh_campaign::world::text_ids::{REPORT_FAILED, REPORT_SENT};
                // Sent at radio depth only (*ours*, as the status report).
                if !surfaced {
                    let line = self.texts.text(REPORT_FAILED);
                    self.radio(t, sent_line(line));
                } else {
                    let line = self.texts.text(REPORT_SENT);
                    self.radio(t, sent_line(line));
                    sent = true;
                    if let Some(l) = opensh_campaign::career::hq::weather_reply(&self.texts) {
                        self.radio(t, l);
                    }
                }
            }
            PatrolRequest::ContactReport
            | PatrolRequest::NearestContact
            | PatrolRequest::ContinueMission => {}
        }
        self.post();
        sent
    }

    /// The data set's status-answer rules (`crate::profile::SetRules::world`, the profile's
    /// `[HQ REPLIES]`): the game sets them on the run before each check.
    pub fn set_hq_rules(&mut self, rules: opensh_campaign::career::hq::HqReplyRules) {
        self.status_replies.rules = rules;
    }

    /// The data set's new-grid table for grid requests (`crate::profile::SetRules::world`,
    /// the loaded profile's `[GRID CHANGE] Areas`, the user's override included; empty: the
    /// flotilla's patrol pool): the game sets it on the run before each check.
    pub fn set_grid_areas(&mut self, areas: &opensh_campaign::career::requests::GridAreas) {
        if self.grid_rules.areas != *areas {
            self.grid_rules.areas = areas.clone();
        }
    }

    /// Whether the scuttling charges went off since the last call: the game then leaves
    /// the boat's hull at [`opensh_campaign::career::requests::SCUTTLE_HIT_POINTS`].
    pub fn take_scuttled(&mut self) -> bool {
        std::mem::take(&mut self.scuttled)
    }

    /// Headquarters' answers to grid requests (a grant orders the patrol to the new grid:
    /// both objectives start again), abandoning the boat. `_surfaced` is not needed: the
    /// charges are set at a patrol report whatever the depth.
    pub(super) fn requests_update(
        &mut self,
        t: CampaignTime,
        _pos: opensh_core::coords::GeoPos,
        _surfaced: bool,
        hull: f64,
    ) {
        use opensh_campaign::career::requests::reset_objectives;
        let seed = self.career.seed ^ u64::from(self.tracker.orders.number);
        if !self.grid_change.pending.is_empty() {
            let rules = &self.grid_rules;
            let fl = self.data.flotillas.get(self.career.flotilla);
            let number = self.tracker.orders.number;
            let current = self.tracker.orders.grid.clone();
            let family = self.career.boat.0;
            let news = self.grid_change.update(
                rules,
                t,
                &current,
                seed,
                |salt| {
                    let fl = fl?;
                    (0..4)
                        .filter_map(|k| fl.patrol_grid(t, number + 1 + k, seed ^ salt, family))
                        .find(|g| !g.eq_ignore_ascii_case(&current))
                },
                &self.texts,
            );
            for line in news.lines {
                self.radio(t, hq_line(&self.texts, &line));
            }
            if let Some(g) = news.granted {
                tracing::info!("career: new patrol grid {g}");
                reset_objectives(&mut self.tracker, &g);
                self.post();
            }
        }
        let departure = self.tracker.orders.start;
        let (lines, fate) = self.abandon.update(
            &AbandonRules::default(),
            t,
            departure,
            hull,
            seed,
            &self.texts,
        );
        for l in lines {
            self.radio(t, l);
        }
        if let Some(fate) = fate {
            self.scuttled = true;
            // The living men only; the dead are never counted again.
            for id in
                opensh_campaign::career::requests::men_lost(&self.crew_health, fate.lost(), seed)
            {
                if let Some(h) = self.crew_health.iter_mut().find(|(i, _)| *i == id) {
                    h.1 = opensh_sim::crew::Health::Dead;
                }
            }
            // The men lost go into the career; the patrol ends as boat lost either way.
            self.career.crew_returned(&self.crew_health);
            match fate {
                AbandonFate::RescuedByUboat { .. } => {
                    let line = self.texts.text(world_ids::OWN_CREW_RESCUED);
                    self.radio(t, line);
                    self.end_as(t, 0.0, true, Some(CareerEnd::Rescued));
                    // The patrol has ended above; this writes the new career's save.
                    self.rescued(t);
                }
                AbandonFate::Captured { .. } => {
                    let line = self.texts.text(world_ids::OWN_CREW_CAPTURED);
                    self.radio(t, line);
                    self.end_as(t, 0.0, true, Some(CareerEnd::Captured));
                }
            }
        }
    }
}
