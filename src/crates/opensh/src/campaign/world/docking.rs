use super::*;

impl WorldRun {
    /// Docking: the boat surfaced and stopped within reach of a supply point gets the dock
    /// prompt, then the supply runs [`world::resupply::SUPPLY_MINUTES`] and is handed over
    /// unless she moves off, dives or the enemy has her detected (the data's crew lines
    /// 4607–4611, 4615; `documentation/campaign/living-world.md`, "Resupply").
    pub(super) fn dock(
        &mut self,
        state: &mut SimState,
        campaign: &Campaign,
        vfs: &Vfs,
        t: CampaignTime,
        centre: GeoPos,
    ) {
        self.dock_supply(state, campaign, vfs, t, centre);
        // The end page's "Dock at": the first naval base of the world's list within 25 km,
        // the home base too, whatever the speed (twoteam/behaviour_spec_two_team.md 4.4 (A)).
        let Some(player) = state.player() else {
            return;
        };
        let body = state.bodies[player.index()];
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let boat = origin.offset(body.position);
        let surfaced = opensh_sim::physics::SubmarineParams::surfaced(&body);
        let points = self.supply_points_near(state, campaign, t, centre, surfaced, true);
        self.offer_end(&points, boat, surfaced);
    }

    /// The supply operation of [`Self::dock`] (the observed docking at a harbour or beside
    /// a tanker or supply ship).
    fn dock_supply(
        &mut self,
        state: &mut SimState,
        campaign: &Campaign,
        vfs: &Vfs,
        t: CampaignTime,
        centre: GeoPos,
    ) {
        let Some(player) = state.player() else {
            return;
        };
        let body = state.bodies[player.index()];
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let boat = origin.offset(body.position);
        let start = *self.start_at.get_or_insert(boat);
        if boat.horizontal_distance(start) > LEFT_START_M {
            self.left_start = true;
        }
        let surfaced = opensh_sim::physics::SubmarineParams::surfaced(&body);
        let points = self.supply_points_near(state, campaign, t, centre, surfaced, false);
        let distance = |p: &SupplyPoint| p.position.horizontal_distance(boat);
        let near = points
            .iter()
            .filter(|p| distance(p) <= p.kind.range_m())
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .cloned();
        let stopped = body.speed.abs() <= self.rules.max_speed_kn * KNOT;
        let beside = near.as_ref().filter(|_| stopped).map(|p| p.name.as_str());
        // Near a supply point at sea but not lying beside it: the crew says so, once.
        let approaching = points
            .iter()
            .filter(|p| p.kind.at_sea() && distance(p) <= world::resupply::APPROACH_M)
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .map(|p| p.name.clone());
        if self
            .resupply
            .ask_beside(approaching.as_deref(), beside.is_some())
        {
            let line = self.texts.text(world::text_ids::MOVE_BESIDE);
            self.say(t, line);
        }
        match self.resupply.operation_step(beside, self.detected, t) {
            world::OperationStep::Going => return,
            world::OperationStep::Interrupted => {
                let line = self.texts.text(world::text_ids::SUPPLY_INTERRUPTED);
                self.say(t, line);
                self.port = None;
                return;
            }
            world::OperationStep::Completed(name) => {
                if let Some(point) = points.iter().find(|p| p.name == name).cloned() {
                    self.hand_over(state, vfs, player, &point, t);
                }
                return;
            }
            world::OperationStep::Idle => {}
        }
        // The enemy near: no docking begins.
        let due = self.resupply.beside(beside.filter(|_| !self.detected), t);
        if !due {
            return;
        }
        if let Some(point) = near {
            self.begin_docking(state, player, &point, t);
        }
    }

    /// The naval base the end page offers "Dock at" (twoteam/behaviour_spec_two_team.md 4.4
    /// "Which base" (A), round 9): the first of the world's list within [`END_REACH_M`] of
    /// the surfaced boat, not the nearest (`world::end_page_base`): a land base of the
    /// player's side, the home base included, or in the packs a scripted U-tanker or supply
    /// ship of class `NavalBase`, at any speed. Kept for the career's `LeaveAtSea`; no prompt
    /// of its own (the end page opens only from the pause page's Exit Patrol).
    fn offer_end(&mut self, points: &[SupplyPoint], boat: WorldPos, surfaced: bool) {
        self.reach = world::end_page_base(points, boat, END_REACH_M)
            .filter(|_| surfaced)
            .map(|p| (p.name.clone(), p.kind == DockKind::ForeignPort));
    }

    /// The supply points the boat may dock at (none while she is not `surfaced`): the
    /// ports and tenders of the campaign around `centre`, and the U-tankers of the
    /// simulation.
    pub(super) fn supply_points_near(
        &self,
        state: &SimState,
        campaign: &Campaign,
        t: CampaignTime,
        centre: GeoPos,
        surfaced: bool,
        home_at_start: bool,
    ) -> Vec<SupplyPoint> {
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let mut points: Vec<SupplyPoint> = if surfaced {
            supply_points(
                &campaign.spawns_in(t, &Area::around(centre, PORT_SCAN_M), self.seed),
                PLAYER_SIDE,
                PLAYER_ORIGIN,
            )
            .into_iter()
            .filter(|p| p.kind != DockKind::Tanker)
            // No prompt in the port the patrol starts from before the boat has left it.
            .filter(|p| home_at_start || self.left_start || !p.kind.ends_patrol())
            .collect()
        } else {
            Vec::new()
        };
        // U-tankers are units of the simulation.
        for (i, u) in state.units.iter().enumerate() {
            if surfaced
                && u.alive
                && !u.player
                && u.kind == UnitKind::Submarine
                && u.side == Side::Axis
                && world::is_tanker(&state.classes[u.class.0 as usize].name)
            {
                points.push(SupplyPoint {
                    name: u.name.clone(),
                    kind: DockKind::Tanker,
                    position: origin.offset(state.bodies[i].position),
                    origin: PLAYER_ORIGIN.into(),
                    own_side: true,
                    // Units of the simulation come after every layer's units.
                    order: (true, u8::MAX, u32::MAX, u32::MAX, i),
                });
            }
        }
        points
    }

    /// Docking at `point` begins: the dock prompt, the port the patrol ends in, a
    /// tanker's refusal, else the crew's lines and the supply operation started.
    pub(super) fn begin_docking(
        &mut self,
        state: &SimState,
        player: UnitId,
        point: &SupplyPoint,
        t: CampaignTime,
    ) {
        self.resupply.docked_at = Some(point.name.clone());
        if point.kind.ends_patrol() {
            self.port = Some(point.name.clone());
            self.port_foreign = point.kind == DockKind::ForeignPort;
        }
        let prompt = world::resupply::dock_prompt(&self.texts, &point.name);
        self.say(t, prompt);
        if point.kind == DockKind::Tanker {
            let boat_class = state.class_of(player).name.clone();
            let wind = opensh_sim::weather::wind_speed(state).unwrap_or(0.0);
            if let Err(why) =
                self.resupply
                    .tanker_check(&self.rules, t, wind, self.fog, &boat_class)
            {
                let text = why.text(&self.texts);
                self.say(t, text);
                return;
            }
        }
        let docking = self.texts.text(world::text_ids::DOCKING);
        self.say(t, docking);
        let transferring = self.texts.text(world::text_ids::TRANSFERRING);
        self.say(t, transferring);
        self.resupply.start_operation(&point.name, t);
    }

    /// The supply at `point` is complete: what it gives goes aboard.
    pub(super) fn hand_over(
        &mut self,
        state: &mut SimState,
        vfs: &Vfs,
        player: UnitId,
        point: &SupplyPoint,
        t: CampaignTime,
    ) {
        let done = self.texts.text(world::text_ids::SUPPLY_COMPLETED);
        self.say(t, done);
        let date = t.date_code();
        if point.kind == DockKind::Tanker {
            let got = self.resupply.take_tanker(&self.rules, t);
            let text = match got.torpedoes {
                // The packs' U-tanker.
                Some(n) => {
                    let loaded = opensh_sim::supplies::top_up(
                        state, player, got.fuel, n as usize, got.repair,
                    ) as u32;
                    got.text(&self.texts, loaded)
                }
                // Stock's rule: everything back to the loadout but repairs.
                None => {
                    let loaded = opensh_sim::supplies::tanker_refill(state, player);
                    if got.ammunition {
                        opensh_sim::supplies::rearm_guns(vfs, state, player, date);
                    }
                    world::fill(
                        &self.texts.text(world::text_ids::OWN_SUPPLIED),
                        &[point.name.clone(), loaded.to_string()],
                    )
                }
            };
            self.say(t, text);
        } else {
            self.resupply.take_port();
            let loaded = opensh_sim::supplies::refit(state, player);
            opensh_sim::supplies::rearm_guns(vfs, state, player, date);
            let line = world::fill(
                &self.texts.text(world::text_ids::OWN_REFIT),
                &[point.name.clone(), loaded.to_string()],
            );
            self.say(t, line);
        }
        self.stats.supplies += 1;
    }
}
