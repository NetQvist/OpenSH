use super::*;

impl PatrolStreamer {
    /// The player's contact report: the group in play nearest the boat within the data's
    /// long contact range, as headquarters would hear it from her.
    /// Stock's "Report contacts": the nearest radio contact heard, from the boat.
    pub(super) fn nearest_contact(&mut self, state: &SimState) {
        let Some(player) = state.player() else {
            return;
        };
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let me = state.bodies[player.index()].position;
        let centre = origin.offset(me).wrapped().to_geo();
        let t = self.time_at(state.tick.seconds());
        self.world.nearest_contact(t, centre);
    }

    pub(super) fn contact_report(&mut self, state: &SimState) {
        use opensh_campaign::world::Reporter;
        let Some(player) = state.player() else {
            return;
        };
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let me = state.bodies[player.index()].position;
        let centre = origin.offset(me).wrapped().to_geo();
        let t = self.time_at(state.tick.seconds());
        let reach = self.world.orders.contacts.long_range_m;
        let near = self
            .groups
            .iter()
            .filter_map(|(key, (_, ids))| {
                let mean = group_mean(state, ids)?;
                let d = (mean - me).x.hypot((mean - me).z);
                (d <= reach).then_some((*key, ids, d))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2));
        let sizes = self.world.orders.contacts.sizes;
        let report = near.and_then(|(key, ids, _)| {
            group_report(
                state,
                key,
                ids,
                t,
                Reporter::Boat("own boat".into()),
                &sizes,
            )
        });
        self.world
            .player_report(t, centre, report.as_ref(), player_surfaced(state));
    }

    /// The AI boats' shadowing reports (`opensh_sim::ai::boats`): each names the group of
    /// the ship it holds, reported by the boat (as the other boats' radio reports).
    pub(super) fn shadow_reports(&mut self, state: &mut SimState, t: CampaignTime, centre: GeoPos) {
        use opensh_campaign::world::Reporter;
        for r in state.ai.boats.take_reports() {
            let Some((key, ids)) = self
                .groups
                .iter()
                .find(|(_, (_, ids))| ids.contains(&r.target))
                .map(|(k, (_, ids))| (*k, ids))
            else {
                continue;
            };
            let boat = state.units[r.boat.index()].name.clone();
            let sizes = self.world.orders.contacts.sizes;
            if let Some(report) = group_report(state, key, ids, t, Reporter::Boat(boat), &sizes) {
                self.world.boat_report(t, centre, &report);
            }
        }
    }
}
