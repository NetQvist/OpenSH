use super::*;

impl WorldRun {
    /// A ship of a campaign group (`group`, a [`pack_key`]) sank in the simulation: gone
    /// for good, and another boat's kill when its torpedo struck it.
    pub fn ship_sunk(
        &mut self,
        state: &SimState,
        vfs: &Vfs,
        catalog: &UnitCatalog,
        group: u64,
        id: UnitId,
        t: CampaignTime,
    ) {
        let u = &state.units[id.index()];
        let boat = self
            .struck_by(id)
            .and_then(|b| state.units.get(b.index()))
            .map(|b| b.name.clone());
        let Some(boat) = boat else {
            self.attacks.mark_gone(group, &u.name);
            return;
        };
        let class = state.class_of(id).name.clone();
        let tonnage = self.class_tonnage(vfs, catalog, &class);
        let ship = SunkShip {
            boat,
            group,
            name: u.name.clone(),
            class,
            tonnage,
            at: t,
        };
        let line = world::fill(
            &self.texts.text(world::text_ids::OWN_BOAT_KILL),
            &[
                ship.boat.clone(),
                ship.name.clone(),
                format!("{:.0}", ship.tonnage),
            ],
        );
        self.attacks.record(ship);
        if self.world_rules.boat_kill_reports {
            self.say(t, line);
        }
    }

    /// The AI boats' torpedoes running: (torpedo, the boat that fired it).
    pub fn ai_torpedoes(&self) -> impl Iterator<Item = (UnitId, UnitId)> + '_ {
        self.ai_torpedoes.iter().map(|r| (r.torpedo, r.boat))
    }

    /// The AI boat whose torpedo struck ship `ship` last, if any.
    pub fn struck_by(&self, ship: UnitId) -> Option<UnitId> {
        self.struck
            .iter()
            .find(|(s, _)| *s == ship)
            .map(|&(_, boat)| boat)
    }

    /// Follows the AI boats' torpedoes (call after every tick): one that ended beside a
    /// ship struck it. The first call after a load drops what the restored simulation no
    /// longer holds (`drop_gone`).
    pub fn track_torpedoes(&mut self, state: &SimState) {
        if std::mem::take(&mut self.check_loaded) {
            self.drop_gone(state);
        }
        if self.ai_torpedoes.is_empty() {
            return;
        }
        let mut ended = Vec::new();
        self.ai_torpedoes.retain_mut(|r| {
            let u = &state.units[r.torpedo.index()];
            if u.alive && !u.removed {
                r.last = state.bodies[r.torpedo.index()].position;
                return true;
            }
            ended.push(*r);
            false
        });
        for r in ended {
            let hit = state
                .units
                .iter()
                .enumerate()
                .filter(|(_, u)| u.kind == UnitKind::Ship && !u.removed)
                .map(|(i, _)| (i, horizontal_hypot(state.bodies[i].position - r.last)))
                .filter(|(_, d)| *d <= STRIKE_RADIUS_M)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = hit {
                let id = UnitId(i as u32);
                self.struck.retain(|(s, _)| *s != id);
                self.struck.push((id, r.boat));
            }
        }
    }

    /// After a load: drops each saved AI torpedo whose torpedo the restored simulation does
    /// not hold (no such unit, not a torpedo, or released for good) or whose boat it does
    /// not hold, and each struck pair whose ship (a ship unit) or boat it does not hold,
    /// each with a log line. A torpedo that ended in the first tick after the load is no
    /// such case: it ends as any other.
    fn drop_gone(&mut self, state: &SimState) {
        let of_kind =
            |id: UnitId, kind: UnitKind| state.units.get(id.index()).filter(|u| u.kind == kind);
        let is_unit = |id: UnitId| id.index() < state.units.len();
        self.ai_torpedoes.retain(|r| {
            let running = of_kind(r.torpedo, UnitKind::Torpedo).is_some_and(|u| !u.released);
            let keep = running && is_unit(r.boat);
            if !keep {
                tracing::warn!(
                    "campaign: a saved AI torpedo (unit {}, boat {}) is gone after the load; \
                     dropped",
                    r.torpedo.0,
                    r.boat.0
                );
            }
            keep
        });
        self.struck.retain(|&(ship, boat)| {
            let keep = of_kind(ship, UnitKind::Ship).is_some() && is_unit(boat);
            if !keep {
                tracing::warn!(
                    "campaign: a saved struck ship (unit {}, boat {}) is gone after the load; \
                     dropped",
                    ship.0,
                    boat.0
                );
            }
            keep
        });
    }

    /// The AI U-boats in the bubble fire at merchants in reach.
    pub(super) fn ai_fire(&mut self, state: &mut SimState) {
        let now = state.tick.seconds();
        let boats: Vec<UnitId> = state
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| {
                u.alive
                    && !u.removed
                    && !u.player
                    && u.kind == UnitKind::Submarine
                    && u.side == Side::Axis
            })
            .map(|(i, _)| UnitId(i as u32))
            .filter(|id| !world::is_tanker(&state.class_of(*id).name))
            .filter(|id| {
                self.last_shot
                    .get(id)
                    .is_none_or(|l| now - l >= AI_SHOT_INTERVAL)
            })
            .collect();
        let mut events = Vec::new();
        for boat in boats {
            let Some((target, shot)) = aim(state, boat) else {
                continue;
            };
            if let Some(torpedo) = opensh_sim::weapons::fire(state, boat, &shot, &mut events) {
                self.last_shot.insert(boat, now);
                self.ai_torpedoes.push(AiTorpedo {
                    torpedo,
                    boat,
                    last: state.bodies[torpedo.index()].position,
                });
                tracing::info!(
                    "campaign: {} fires at {}",
                    state.units[boat.index()].name,
                    state.units[target.index()].name
                );
            }
        }
    }

    /// The arrived pack boats of the open order whose convoy the simulation runs come into
    /// the bubble beside it (`convoy_at`: the convoy's position and course, mission frame).
    pub fn spawn_pack(
        &mut self,
        state: &mut SimState,
        vfs: &Vfs,
        catalog: &UnitCatalog,
        t: CampaignTime,
        in_bubble: &BTreeSet<u64>,
        convoy_at: impl Fn(u64) -> Option<DVec3>,
    ) {
        let pack = world::attacks::pack_at(&self.orders, t);
        for p in &pack {
            if self.pack_spawned.contains(&p.name) || !in_bubble.contains(&p.group) {
                continue;
            }
            let Some(at) = convoy_at(p.group) else {
                continue;
            };
            let Some(class) = self
                .friends
                .iter()
                .find(|f| f.name == p.name)
                .map(|f| f.class.clone())
            else {
                continue;
            };
            self.pack_spawned.push(p.name.clone());
            let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
            // The boat appears at its place 25 km from the player's boat as she reported
            // (`pack_gate::places`) and heads for the convoy.
            let start = WorldPos(p.place);
            let goal = origin.offset(at);
            let [long, lat, _] = start.to_mission();
            let [glong, glat, _] = goal.to_mission();
            let heading = start.bearing_to(goal);
            let unit = opensh_sim::mission::mis::MisUnit {
                section: format!("Campaign pack {}", p.name),
                name: p.name.clone(),
                class,
                type_code: 200,
                origin: PLAYER_ORIGIN.into(),
                side: PLAYER_SIDE,
                long,
                lat,
                heading_deg: heading,
                speed_kn: 8.0,
                crew_rating: opensh_sim::mission::mis::DEFAULT_CREW_RATING,
                waypoints: vec![opensh_sim::mission::mis::MisWaypoint {
                    long: glong,
                    lat: glat,
                    speed_kn: 8.0,
                    ..Default::default()
                }],
                ..Default::default()
            };
            let group = opensh_sim::mission::mis::MisGroup {
                name: format!("Pack {}", p.name),
                command_unit_name: p.name.clone(),
                units: vec![unit],
                start_radius_km: 0.0,
                category: 0,
            };
            let (ids, _) = mission::spawn_group(state, vfs, catalog, &group, t.date_code());
            if !ids.is_empty() {
                tracing::info!("campaign: pack boat {} joins at its convoy", p.name);
            }
        }
    }
}
