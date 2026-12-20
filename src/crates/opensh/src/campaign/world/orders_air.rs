use super::*;

impl WorldRun {
    /// The open order at `t` with the boat at `centre`: `group_at` gives the ordered
    /// group's position now (`None`: gone).
    pub fn update_orders(
        &mut self,
        t: CampaignTime,
        centre: GeoPos,
        group_at: impl Fn(u64) -> Option<WorldPos>,
    ) {
        let boat = WorldPos::from_geo(centre);
        let events = self.orders.update(t, boat, &group_at, &self.texts);
        for e in events {
            self.order_event(t, e);
        }
    }

    pub(super) fn order_event(&mut self, t: CampaignTime, e: world::OrderEvent) {
        use world::OrderEvent;
        let text = match e {
            // Held for headquarters' reply (`player_report`).
            OrderEvent::Reply(s) => crate::campaign::career::hq_line(&self.texts, &s),
            OrderEvent::Issued(s) => {
                self.stats.orders += 1;
                s
            }
            OrderEvent::Pack(s) => crate::campaign::career::hq_line(&self.texts, &s),
            OrderEvent::Done(s) => {
                world::fill(&self.texts.text(world::text_ids::OWN_OBJECTIVE_DONE), &[s])
            }
            OrderEvent::Failed(s) => world::fill(
                &self.texts.text(world::text_ids::OWN_OBJECTIVE_FAILED),
                &[s],
            ),
        };
        self.say(t, text);
    }

    /// Air sessions: launches at the boat; aircraft far away or gone are taken out.
    pub(super) fn air(
        &mut self,
        state: &mut SimState,
        vfs: &Vfs,
        catalog: &UnitCatalog,
        t: CampaignTime,
        boat: WorldPos,
        radius_m: f64,
    ) {
        let carriers = carriers_at_sea(state, &self.cover);
        self.patrols.fog_level = self.fog;
        self.patrols.weather = self.air_weather;
        let launches =
            self.patrols
                .update_with_carriers(&self.cover, t, boat, PLAYER_SIDE, &carriers);
        for launch in launches {
            let (ids, _) =
                mission::spawn_group(state, vfs, catalog, &launch.to_mis_group(), t.date_code());
            let planes: Vec<UnitId> = ids
                .into_iter()
                .filter(|id| state.units[id.index()].kind == UnitKind::Aircraft)
                .collect();
            if planes.is_empty() {
                continue;
            }
            if let Some(c) = launch.carrier {
                for &p in &planes {
                    state.air.set_carrier(p, UnitId(c));
                }
            }
            for &p in &planes {
                state
                    .air
                    .set_leave_height(p, opensh_campaign::air::LEAVE_HEIGHT_M);
            }
            tracing::info!(
                "campaign air patrol: {} from {} ({:.0} km)",
                launch.class,
                launch.base.name,
                launch.base.position.horizontal_distance(boat) / 1000.0
            );
            self.stats.aircraft += planes.len();
            self.aircraft
                .extend(planes.into_iter().map(|id| (id, f64::INFINITY)));
        }
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let leave = radius_m * opensh_campaign::LEAVE_FACTOR;
        // An aircraft flies in from its base far away: it goes only when it is beyond the
        // leave radius and flying away (home, or searching elsewhere).
        let mut far = Vec::new();
        self.aircraft.retain_mut(|(id, last)| {
            let u = &state.units[id.index()];
            if !u.alive || u.removed {
                return false;
            }
            let d = origin
                .offset(state.bodies[id.index()].position)
                .horizontal_distance(boat);
            let receding = d > *last;
            *last = d;
            if d > leave && receding {
                far.push(*id);
                return false;
            }
            true
        });
        mission::remove_units(state, &far);
    }
}
