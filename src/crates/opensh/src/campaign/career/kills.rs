use super::*;

impl CareerRun {
    pub(super) fn figures(
        &mut self,
        vfs: &Vfs,
        catalog: &UnitCatalog,
        class: &str,
    ) -> ClassFigures {
        if let Some(f) = self.figures.get(class) {
            return *f;
        }
        let f = class_figures(vfs, catalog, class);
        self.figures.insert(class.to_string(), f);
        f
    }

    /// Ships and boats the player sank since the last call: a death is the player's when
    /// the player's torpedo, shell or hull hit it (`opensh_sim::credit`); groundings,
    /// mines, collisions among others and other boats' torpedoes are not.
    pub(super) fn count_kills(
        &mut self,
        state: &SimState,
        vfs: &Vfs,
        catalog: &UnitCatalog,
        t: CampaignTime,
    ) {
        for (i, u) in state.units.iter().enumerate() {
            let id = UnitId(i as u32);
            if u.alive
                || u.removed
                || u.player
                || !matches!(
                    u.kind,
                    UnitKind::Ship | UnitKind::Submarine | UnitKind::Aircraft
                )
                || self.counted.contains(&id)
            {
                continue;
            }
            self.counted.insert(id);
            // An aircraft the player shot down counts for `CompletedPatrol` and crew
            // experience, and pays its own `RenownAwarded` times its side's factor like a
            // ship, but adds no tonnage and is not listed (twoteam/
            // behaviour_spec_two_team.md 4.22 (A), 4.3, 4.9).
            if u.kind == UnitKind::Aircraft {
                if self.credit.hit(id) {
                    let class = state.class_of(id);
                    let fig = self.figures(vfs, catalog, &class.name);
                    self.tracker.add_aircraft(AircraftKill {
                        side: match u.side {
                            Side::Neutral => KillSide::Neutral,
                            Side::Allies => KillSide::Allied,
                            Side::Axis => KillSide::Axis,
                        },
                        renown_awarded: fig.renown,
                    });
                }
                continue;
            }
            if !self.credit.hit(id) {
                tracing::debug!("career: {} lost, not the player's", u.name);
                continue;
            }
            let class = state.class_of(id);
            let kind = match class.category() {
                ShipCategory::Merchant => KillKind::Merchant,
                ShipCategory::Warship => KillKind::Warship,
                ShipCategory::Submarine => KillKind::Submarine,
                ShipCategory::Other => KillKind::Other,
            };
            let mut fig = self.figures(vfs, catalog, &class.name);
            if fig.tonnage <= 0.0
                && let ClassParams::Ship(p) = &class.params
            {
                fig.tonnage = p.mass / opensh_sim::physics::params::LONG_TON;
            }
            // The log books a warship at its displacement and a merchant with up to 5 % more,
            // fixed by its name.
            fig.tonnage = opensh_campaign::career::logged_tonnage(
                &u.name,
                fig.tonnage,
                kind == KillKind::Merchant,
            );
            let kill = Kill {
                class: class.name.clone(),
                name: u.name.clone(),
                kind,
                side: match u.side {
                    Side::Neutral => KillSide::Neutral,
                    Side::Allies => KillSide::Allied,
                    Side::Axis => KillSide::Axis,
                },
                tonnage: fig.tonnage,
                renown_awarded: fig.renown,
                time: t,
            };
            tracing::info!(
                "career: sunk {} ({}), {:.0} t, renown {:.0}",
                kill.name,
                kill.class,
                kill.tonnage,
                kill.renown(&self.data.rules) * self.data.rules.realism_scale(&self.career.realism)
            );
            if self.switches.hq_replies {
                let before: f64 = self.tracker.kills.iter().map(|k| k.tonnage).sum();
                let lines = opensh_campaign::career::hq::replies(
                    &self.texts,
                    self.career.seed,
                    self.tracker.kills.len() as u64,
                    kill.tonnage,
                    before,
                    before + kill.tonnage,
                    kill.side != KillSide::Allied,
                );
                for l in lines {
                    self.radio(t, l);
                }
            }
            self.tracker.add_kill(kill);
        }
    }

    /// Headquarters' delayed answer to a status report, when due: "Keep up the good work!"
    /// for a patrol with tonnage sunk, "Be more aggressive!" without.
    fn status_reply_due(&mut self, t: CampaignTime) {
        let tonnage = self
            .tracker
            .kills
            .iter()
            .any(|k| k.side == KillSide::Allied && k.tonnage > 0.0);
        if let Some(line) = self.status_replies.due(t, tonnage, &self.texts) {
            self.radio(t, line);
            self.post();
        }
    }

    /// One check at simulation time `now` (patrol start = 0 s); returns what happened.
    pub fn after_tick(
        &mut self,
        state: &SimState,
        start: CampaignTime,
        vfs: &Vfs,
        catalog: &UnitCatalog,
    ) -> Vec<PatrolEvent> {
        let now = state.tick.seconds();
        if now < self.next_check || self.tracker.phase == PatrolPhase::InBase {
            return Vec::new();
        }
        if let Some(p) = state.player() {
            self.crew_health = crate::campaign::outfit::crew_health(state, Some(p));
        }
        self.next_check = now + CHECK_INTERVAL;
        let t = start.plus_minutes(now / 60.0);
        self.count_kills(state, vfs, catalog, t);
        self.status_reply_due(t);
        let player = state.player().filter(|p| state.units[p.index()].alive);
        let Some(player) = player else {
            if self.had_player {
                self.end(t, 0.0, true);
                return vec![PatrolEvent::EnteredBase];
            }
            return Vec::new();
        };
        self.had_player = true;
        let body = &state.bodies[player.index()];
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let pos = origin.offset(body.position).wrapped().to_geo();
        let periscope = match &state.class_of(player).params {
            ClassParams::Submarine(p) => p.depths.reference_depth(p.depths.periscope),
            _ => 0.0,
        };
        let surfaced = opensh_sim::physics::SubmarineParams::surfaced(body);
        // The radio receives near the surface.
        let can_listen = surfaced || body.depth() <= periscope.max(0.0) + 1.0;
        let events = self.tracker.update(t, pos, surfaced, can_listen);
        let radio_before = self.tracker.radio_log.len();
        let hull = state.damage.integrity(player);
        self.requests_update(t, pos, surfaced, hull);
        if events.is_empty() {
            if self.tracker.radio_log.len() != radio_before {
                self.post();
            }
            return events;
        }
        for e in &events {
            match e {
                PatrolEvent::ReachedGrid(g) => tracing::info!("career: reached grid {g}"),
                PatrolEvent::StationComplete(grid) => {
                    tracing::info!("career: patrol of {grid} done");
                    let line = self.texts.text(patrol_ids::PATROL_DONE);
                    if !line.is_empty() {
                        self.radio(t, hq_line(&self.texts, &line));
                    }
                }
                PatrolEvent::Radio(m) => tracing::info!("career: radio: {}", m.text),
                PatrolEvent::EnteredBase => tracing::info!("career: entered the base"),
                PatrolEvent::SentHome(m) => tracing::info!("career: {m}"),
            }
        }
        if self.tracker.phase == PatrolPhase::InBase {
            let hull = state.damage.integrity(player);
            self.end(t, hull, false);
        } else {
            self.post();
        }
        events
    }
}
