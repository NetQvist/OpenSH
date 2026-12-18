use super::*;

impl CareerRun {
    /// Carries out a request at simulation state `state` (patrol start `start`).
    /// [`PatrolRequest::ContactReport`] and [`PatrolRequest::NearestContact`] belong to the
    /// world (`super::PatrolStreamer`).
    pub fn request(&mut self, req: PatrolRequest, state: &SimState, start: CampaignTime) {
        if self.tracker.phase == PatrolPhase::InBase {
            return;
        }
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
                    match self.grid_change.request(
                        &GridRules::default(),
                        t,
                        done,
                        fuel,
                        surfaced,
                        &self.texts,
                    ) {
                        Ok(l) | Err(l) => l,
                    }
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
                // Leaving a patrol with no base to dock at (twoteam/behaviour_spec_two_team.md
                // 4.4 (A)): below 100 % realism the boat simply returns home, the patrol not
                // completed (4.10); at 100 % realism the career is abandoned.
                // Only while surfaced (4.4: refused while submerged). The page offers "Dock at"
                // the first base within 25 km (the patrol is completed); else Return to base
                // below 100 % realism, "Abandon Career" at 100 %. The patrol is booked in full
                // either way; only the completed-patrol items need the dock.
                let afloat = player.is_some_and(|p| {
                    opensh_sim::physics::SubmarineParams::surfaced(&state.bodies[p.index()])
                });
                if !afloat {
                    return;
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
                    self.radio(t, line);
                } else {
                    let line = self.texts.text(REPORT_SENT);
                    self.radio(t, line);
                    // The answer (4197 / 4198) comes 10-60 min later, one per two hours.
                    let seed = self.career.seed ^ u64::from(self.tracker.orders.number);
                    self.status_replies.sent(t, seed);
                    if self.switches.hq_replies {
                        let tonnage: f64 = self
                            .tracker
                            .kills
                            .iter()
                            .filter(|k| k.side == KillSide::Allied)
                            .map(|k| k.tonnage)
                            .sum();
                        let seed = self.career.seed ^ u64::from(self.tracker.orders.number);
                        if let Some(l) = opensh_campaign::career::hq::status_reply(
                            &self.texts,
                            seed,
                            t.0 as u64,
                            tonnage,
                        ) {
                            self.radio(t, l);
                        }
                    }
                }
            }
            PatrolRequest::WeatherReport => {
                use opensh_campaign::world::text_ids::{REPORT_FAILED, REPORT_SENT};
                // Sent at radio depth only (*ours*, as the status report).
                if !surfaced {
                    let line = self.texts.text(REPORT_FAILED);
                    self.radio(t, line);
                } else {
                    let line = self.texts.text(REPORT_SENT);
                    self.radio(t, line);
                    if let Some(l) = opensh_campaign::career::hq::weather_reply(&self.texts) {
                        self.radio(t, l);
                    }
                }
            }
            PatrolRequest::ContactReport | PatrolRequest::NearestContact => {}
        }
        self.post();
    }

    /// Headquarters' answer to a grid request, the new grid reached, abandoning the boat.
    pub(super) fn requests_update(
        &mut self,
        t: CampaignTime,
        pos: opensh_core::coords::GeoPos,
        surfaced: bool,
        hull: f64,
    ) {
        let seed = self.career.seed ^ u64::from(self.tracker.orders.number);
        let fl = self.data.flotillas.get(self.career.flotilla);
        let number = self.tracker.orders.number;
        let current = self.tracker.orders.grid.clone();
        let family = self.career.boat.0;
        let answer = self.grid_change.update(
            &GridRules::default(),
            t,
            seed,
            |salt| {
                let fl = fl?;
                (0..4)
                    .filter_map(|k| fl.patrol_grid(t, number + 1 + k, seed ^ salt, family))
                    .find(|g| *g != current)
            },
            &self.texts,
        );
        if let Some(line) = answer {
            self.radio(t, hq_line(&self.texts, &line));
        }
        if let Some(sq) = self
            .grid_change
            .granted
            .as_deref()
            .and_then(GridSquare::parse)
            && self.grid_change.arrive(t, sq.contains(pos))
        {
            let line = self
                .texts
                .get(opensh_campaign::career::requests::text_ids::RETURN_HOME)
                .unwrap_or_else(|| self.texts.text(patrol_ids::PATROL_DONE));
            self.radio(t, hq_line(&self.texts, &line));
        }
        let (lines, fate) = self.abandon.update(
            &AbandonRules::default(),
            t,
            surfaced,
            hull,
            seed,
            &self.texts,
        );
        for l in lines {
            self.radio(t, l);
        }
        if let Some(fate) = fate {
            let lost = match fate {
                AbandonFate::RescuedByUboat { lost } | AbandonFate::Captured { lost } => lost,
            };
            let ids: Vec<u32> = self.crew_health.iter().map(|(id, _)| *id).collect();
            for id in opensh_campaign::career::requests::men_lost(&ids, lost, seed) {
                if let Some(h) = self.crew_health.iter_mut().find(|(i, _)| *i == id) {
                    h.1 = opensh_sim::crew::Health::Dead;
                }
            }
            match fate {
                AbandonFate::RescuedByUboat { .. } => {
                    let line = self.texts.text(world_ids::OWN_CREW_RESCUED);
                    self.radio(t, line);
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
