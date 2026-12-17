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
        let Some(&(_, boat)) = self.struck.iter().find(|(s, _)| *s == id) else {
            self.attacks.mark_gone(group, &u.name);
            return;
        };
        let class = state.class_of(id).name.clone();
        let tonnage = self.class_tonnage(vfs, catalog, &class);
        let ship = SunkShip {
            boat: state.units[boat.index()].name.clone(),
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

    /// Follows the AI boats' torpedoes (call after every tick): one that ended beside a
    /// ship struck it.
    pub fn track_torpedoes(&mut self, state: &SimState) {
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
        for (n, p) in pack.iter().enumerate() {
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
            let a = std::f64::consts::FRAC_PI_4
                + n as f64 * std::f64::consts::TAU / world::pack_gate::MAX_BOATS as f64;
            let start = origin.offset(at + heading_vector(a) * PACK_SPAWN_M);
            let goal = origin.offset(at);
            let [long, lat, _] = start.to_mission();
            let [glong, glat, _] = goal.to_mission();
            let heading = (a.to_degrees() + 180.0).rem_euclid(360.0);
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
