use super::*;

impl WorldRun {
    /// Docking: the end page's base (the first naval base of the world's list within 25 km,
    /// [`Self::offer_end`]) and, when it is a U-tanker, its supply when the player continues
    /// the patrol ([`Self::continue_mission`]); the dock prompt at a port the boat lies in,
    /// and with the extra `mid_patrol_refit` the refit at a port or beside a supply ship,
    /// handed over after [`world::resupply::SUPPLY_MINUTES`] unless she moves off, dives or
    /// the enemy has her detected (the data's crew lines 4607-4611, 4615;
    /// `documentation/campaign/living-world.md`, "Resupply").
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
        let base = self.offer_end(&points, boat, surfaced);
        self.end_tanker = base.filter(|p| p.kind.tanker());
        if self.end_tanker.is_none() {
            // Out of the U-tanker's reach: the next reach supplies again.
            self.end_page_tanker(state, vfs, player, None, t);
        }
    }

    /// The end page's "Continue mission" (`PatrolRequest::ContinueMission`) at `t`: a
    /// U-tanker that is the end page's base supplies the boat, once in each reach, or says
    /// why not (each time the player continues; [`Self::end_page_tanker`]).
    pub fn continue_mission(&mut self, state: &mut SimState, vfs: &Vfs, t: CampaignTime) {
        let (Some(player), Some(tanker)) = (state.player(), self.end_tanker.clone()) else {
            return;
        };
        if matches!(self.resupply.tanker, Some((_, Some(_)))) {
            self.resupply.tanker = None;
        }
        self.end_page_tanker(state, vfs, player, Some(&tanker), t);
    }

    /// The port docking of [`Self::dock`] (stopped in a harbour: the dock prompt) and the
    /// extra `mid_patrol_refit`'s refit at a port or beside a supply ship.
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
        let refit = mid_patrol_refit(state);
        // The ports always (the dock prompt); the supply ships only for the extra's refit;
        // never the U-tanker submarines (their supply comes from the end page).
        let mut points = self.supply_points_near(state, campaign, t, centre, surfaced, false);
        points.retain(|p| p.kind.docks(refit));
        let distance = |p: &SupplyPoint| p.position.horizontal_distance(boat);
        let near = points
            .iter()
            .filter(|p| distance(p) <= p.kind.range_m())
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .cloned();
        let stopped = body.speed.abs() <= self.rules.max_speed_kn * KNOT;
        let beside = near.as_ref().filter(|_| stopped).map(|p| p.name.as_str());
        // Near a supply ship but not lying beside it: the crew says so, once.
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
            self.begin_docking(&point, t, refit);
        }
    }

    /// The naval base the end page offers "Dock at" (twoteam/behaviour_spec_two_team.md 4.4
    /// "Which base" (A), round 9): the first of the world's list within [`END_REACH_M`] of
    /// the surfaced boat, not the nearest (`world::end_page_base`): a land base of the
    /// player's side, the home base included, or in the packs a scripted U-tanker or supply
    /// ship of class `NavalBase`, or a U-tanker submarine, at any speed. Returned: a U-tanker
    /// supplies the boat ([`Self::continue_mission`]). The career's `LeaveAtSea` ("Dock at")
    /// keeps the first base in reach that is no U-tanker: a patrol never ends at one (*ours*).
    fn offer_end(
        &mut self,
        points: &[SupplyPoint],
        boat: WorldPos,
        surfaced: bool,
    ) -> Option<SupplyPoint> {
        let base = world::end_page_base(points, boat, END_REACH_M)
            .filter(|_| surfaced)
            .cloned();
        let docks: Vec<SupplyPoint> = points
            .iter()
            .filter(|p| !p.kind.tanker())
            .cloned()
            .collect();
        self.reach = world::end_page_base(&docks, boat, END_REACH_M)
            .filter(|_| surfaced)
            .map(|p| (p.name.clone(), p.kind == DockKind::ForeignPort));
        base
    }

    /// The end page's base is the U-tanker `tanker` (`None`: no U-tanker is): when the player
    /// continues the patrol (the end page's "Continue mission") it supplies the boat at once,
    /// once in each reach, or says why not (`ResupplyState::end_page_tanker`: the boat's
    /// type, the days since the last supply, the weather at the boat). Known by class and
    /// type alone (`DockKind::tanker`), never by the dock line's text.
    pub(super) fn end_page_tanker(
        &mut self,
        state: &mut SimState,
        vfs: &Vfs,
        player: UnitId,
        tanker: Option<&SupplyPoint>,
        t: CampaignTime,
    ) {
        let boat_type = opensh_sim::supplies::boat_type(state, player);
        let outcome = self.resupply.end_page_tanker(
            &self.rules,
            tanker.map(|p| p.name.as_str()),
            t,
            (self.wind, self.fog),
            boat_type,
        );
        let got = match outcome {
            world::TankerOutcome::Quiet => return,
            world::TankerOutcome::Refused(why) => {
                let text = why.text(&self.texts);
                self.say(t, text);
                return;
            }
            world::TankerOutcome::Supplied(got) => got,
        };
        let Some(point) = tanker else {
            return;
        };
        let text = match got.torpedoes {
            // The packs' U-tanker.
            Some(n) => {
                let kind = tanker_torpedo_kind(state, &point.name);
                if kind.is_none() {
                    tracing::info!(
                        "U-tanker {}: no torpedo type in its data; the boat's most common",
                        point.name
                    );
                }
                let loaded = opensh_sim::supplies::top_up(
                    state,
                    player,
                    got.fuel,
                    n as usize,
                    kind.as_deref(),
                    got.hull,
                ) as u32;
                got.text(&self.texts, loaded)
            }
            // Stock's rule: everything back to the loadout but repairs.
            None => {
                let loaded = opensh_sim::supplies::tanker_refill(state, player);
                if got.ammunition {
                    opensh_sim::supplies::rearm_guns(vfs, state, player, t.date_code());
                }
                world::fill(
                    &self.texts.text(world::text_ids::OWN_SUPPLIED),
                    &[point.name.clone(), loaded.to_string()],
                )
            }
        };
        self.say(t, text);
        self.stats.supplies += 1;
    }

    /// The supply points the boat may dock at (none while she is not `surfaced`): the
    /// ports and supply units of the campaign around `centre`, and the U-tanker submarines
    /// of the simulation.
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

    /// Docking at port or supply ship `point` begins: the dock prompt, the port the patrol
    /// may end in; with the extra `mid_patrol_refit` (`refit`) the crew's lines and the refit
    /// started. Without it a port offers only the end ("Dock at") or going on, unrefitted.
    pub(super) fn begin_docking(&mut self, point: &SupplyPoint, t: CampaignTime, refit: bool) {
        self.resupply.docked_at = Some(point.name.clone());
        if point.kind.ends_patrol() {
            self.port = Some(point.name.clone());
            self.port_foreign = point.kind == DockKind::ForeignPort;
        }
        let prompt = world::resupply::dock_prompt(&self.texts, &point.name);
        self.say(t, prompt);
        if !point.kind.refits(refit) {
            return;
        }
        let docking = self.texts.text(world::text_ids::DOCKING);
        self.say(t, docking);
        let transferring = self.texts.text(world::text_ids::TRANSFERRING);
        self.say(t, transferring);
        self.resupply.start_operation(&point.name, t);
    }

    /// The extra's refit at `point` is complete: a full refit goes aboard.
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
        self.resupply.take_port();
        let loaded = opensh_sim::supplies::refit(state, player);
        opensh_sim::supplies::rearm_guns(vfs, state, player, t.date_code());
        let line = world::fill(
            &self.texts.text(world::text_ids::OWN_REFIT),
            &[point.name.clone(), loaded.to_string()],
        );
        self.say(t, line);
        self.stats.supplies += 1;
    }
}

/// OpenSH's own extra `mid_patrol_refit` (off in Faithful): a port or a supply ship
/// alongside refits the boat in full and the patrol goes on. Off, a port only ends the
/// patrol ("Dock at") or lets it go on unrefitted.
pub(super) fn mid_patrol_refit(state: &SimState) -> bool {
    state
        .fidelity
        .on(opensh_sim::fidelity::Switch::MidPatrolRefit)
}

/// The torpedo type a U-tanker of the simulation named `name` hands over: the kind most
/// loaded in its tubes (the data's loadout of the unit); `None` when it carries none (every
/// set's U-tanker classes: no torpedo loadout) or is no unit of the simulation (a scripted
/// supply unit), and the boat's most common kind goes aboard.
fn tanker_torpedo_kind(state: &SimState, name: &str) -> Option<String> {
    let i = state
        .units
        .iter()
        .position(|u| u.alive && !u.player && u.name == name)?;
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for t in state.weapons.tubes(UnitId(i as u32)) {
        if let Some(k) = t.loaded {
            *count.entry(k).or_default() += 1;
        }
    }
    count
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
        .map(|(k, _)| k)
}
