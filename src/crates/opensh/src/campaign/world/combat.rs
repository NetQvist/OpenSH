use opensh_sim::{SimEvent, SimEventKind};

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

    /// Follows the AI boats' torpedoes (call after every tick with the tick's `events`): a
    /// shot that waited for its tube's door is followed from its launch (its
    /// `TorpedoFired`), and one that ended beside a ship struck it. A waiting shot the
    /// simulation no longer holds (the door shut first, the tube emptied, the boat gone) is
    /// forgotten. The first call after a load drops what the restored simulation no longer
    /// holds (`drop_gone`).
    pub fn track_torpedoes(&mut self, state: &SimState, events: &[SimEvent]) {
        if std::mem::take(&mut self.check_loaded) {
            self.drop_gone(state);
        }
        if !self.waiting_shots.is_empty() {
            for e in events {
                let SimEventKind::TorpedoFired {
                    shooter,
                    torpedo,
                    tube,
                    ..
                } = e.kind
                else {
                    continue;
                };
                let Some(i) = self
                    .waiting_shots
                    .iter()
                    .position(|&w| w == (shooter, tube))
                else {
                    continue;
                };
                self.waiting_shots.remove(i);
                if let Some(body) = state.bodies.get(torpedo.index()) {
                    self.ai_torpedoes.push(AiTorpedo {
                        torpedo,
                        boat: shooter,
                        last: body.position,
                    });
                }
            }
            self.waiting_shots
                .retain(|&(boat, tube)| shot_waiting(state, boat, tube));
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
            match opensh_sim::weapons::fire(state, boat, &shot, &mut events) {
                Some(torpedo) => self.ai_torpedoes.push(AiTorpedo {
                    torpedo,
                    boat,
                    last: state.bodies[torpedo.index()].position,
                }),
                // The tube's door opens first and the torpedo leaves once it is open
                // (`Self::track_torpedoes` follows it from its launch).
                None if shot_waiting(state, boat, shot.tube) => {
                    if !self.waiting_shots.contains(&(boat, shot.tube)) {
                        self.waiting_shots.push((boat, shot.tube));
                    }
                }
                None => continue,
            }
            self.last_shot.insert(boat, now);
            tracing::info!(
                "campaign: {} fires at {}",
                state.units[boat.index()].name,
                state.units[target.index()].name
            );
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

/// A shot of boat `boat`'s tube `tube` waits for the tube's door to open.
fn shot_waiting(state: &SimState, boat: UnitId, tube: u8) -> bool {
    state
        .weapons
        .tubes(boat)
        .get(usize::from(tube))
        .is_some_and(|t| t.shot_waiting)
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::physics::{ShipParams, SubmarineParams};
    use opensh_sim::state::{Body, UnitClass};
    use opensh_sim::weapons::{DOOR_SECONDS, KNOT, SubmarineFit, TorpedoParams};

    /// An empty data set's world.
    fn world() -> WorldRun {
        let vfs = opensh_vfs::Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap();
        let campaign =
            Campaign::from_layers(Vec::new(), opensh_campaign::roster::Roster::default());
        WorldRun::new(&vfs, &campaign, 1, "en", Default::default())
    }

    /// The player's boat, an AI boat with loaded tubes whose doors are shut, and a merchant
    /// 2 km off her.
    fn state() -> (SimState, UnitId) {
        let mut state = SimState::new(1);
        let eel = UnitClass {
            name: "eel".into(),
            model: String::new(),
            params: ClassParams::Torpedo(TorpedoParams {
                speeds: vec![(30.0 * KNOT, 12_500.0)],
                ..TorpedoParams::default()
            }),
        };
        state.weapons.register_fit(
            "boat",
            SubmarineFit {
                unit: "boat".into(),
                class_name: "boat".into(),
                fore_tubes: 4,
                aft_tubes: 1,
                kinds: vec![eel],
                tubes: vec![Some(0); 5],
                fore_reserve: Vec::new(),
                aft_reserve: Vec::new(),
                fore_external: Vec::new(),
                aft_external: Vec::new(),
                fore_reload_seconds: 600.0,
                aft_reload_seconds: 600.0,
                transfer_seconds: 396.0,
                eject_seconds: opensh_sim::weapons::EJECT_SECONDS,
                salvos: Vec::new(),
                slots: Default::default(),
            },
        );
        let boat = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let cargo = state.add_class(UnitClass {
            name: "cargo".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams {
                unit_type: 102,
                ..ShipParams::default()
            }),
        });
        let at = |x: f64, z: f64| Body {
            position: DVec3::new(x, 0.0, z),
            ..Body::default()
        };
        state.spawn(
            "U",
            UnitKind::Submarine,
            Side::Axis,
            boat,
            true,
            at(0.0, -20_000.0),
        );
        let ai = state.spawn(
            "U-Ahead",
            UnitKind::Submarine,
            Side::Axis,
            boat,
            false,
            at(0.0, 0.0),
        );
        state.spawn(
            "Merchant",
            UnitKind::Ship,
            Side::Allies,
            cargo,
            false,
            at(0.0, 2000.0),
        );
        (state, ai)
    }

    /// The doors start shut: the shot waits for its door, the torpedo is followed from its
    /// launch about [`DOOR_SECONDS`] later, and the boat fires once in its interval.
    #[test]
    fn an_ai_shot_from_a_shut_tube_is_followed_from_its_launch() {
        let (mut state, ai) = state();
        let mut w = world();
        let fired_at = state.tick.seconds();
        w.ai_fire(&mut state);
        assert_eq!(w.ai_torpedoes().count(), 0, "the door opens first");
        assert_eq!(w.last_shot.get(&ai), Some(&fired_at));
        assert_eq!(w.waiting_shots.len(), 1);
        let mut seen = None;
        let mut launches = 0;
        let mut events = Vec::new();
        while state.tick.seconds() < fired_at + 60.0 {
            events.clear();
            opensh_sim::step(&mut state, &[], &mut events);
            launches += events
                .iter()
                .filter(|e| {
                    matches!(e.kind, SimEventKind::TorpedoFired { shooter, .. } if shooter == ai)
                })
                .count();
            w.track_torpedoes(&state, &events);
            if seen.is_none()
                && let Some((torpedo, boat)) = w.ai_torpedoes().next()
            {
                assert_eq!(boat, ai);
                assert_eq!(state.units[torpedo.index()].kind, UnitKind::Torpedo);
                seen = Some(state.tick.seconds());
            }
            // Asked every tick: the interval holds her to the one shot.
            w.ai_fire(&mut state);
        }
        let seen = seen.expect("the torpedo is followed");
        assert!(
            (seen - fired_at - DOOR_SECONDS).abs() <= 0.5,
            "launched {:.2} s after the order",
            seen - fired_at
        );
        assert_eq!(launches, 1, "one shot per interval");
        assert_eq!(w.ai_torpedoes().count(), 1);
        assert!(w.waiting_shots.is_empty());
        assert_eq!(w.last_shot.get(&ai), Some(&fired_at));
    }
}
