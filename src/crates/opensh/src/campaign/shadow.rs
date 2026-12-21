use super::*;

impl PatrolStreamer {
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

    /// The player's contact report: every enemy group in play of the small size or more
    /// whose plot entry the boat's own sensors fixed in the last five minutes
    /// (`world::player_reports`), nearest first. A group's ships are those in play with it
    /// and its stragglers (`world::report_units`).
    pub(super) fn contact_report(&mut self, state: &SimState) {
        use opensh_campaign::world::{Reporter, pack_key, player_reports};
        let Some(player) = state.player() else {
            return;
        };
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let me = state.bodies[player.index()].position;
        let centre = origin.offset(me).wrapped().to_geo();
        let t = self.time_at(state.tick.seconds());
        let now = state.tick.seconds();
        let side = state.units[player.index()].side;
        let sizes = self.world.orders.contacts.sizes;
        let keys = world::groups_with_units(&self.groups, self.world.stragglers());
        let mut near: Vec<_> = keys
            .into_iter()
            .filter_map(|key| {
                let ids = &world::report_units(state, &self.groups, self.world.stragglers(), key);
                let mean = group_mean(state, ids)?;
                let d = (mean - me).x.hypot((mean - me).z);
                let hostile = ids.iter().any(|id| {
                    let u = &state.units[id.index()];
                    u.alive
                        && u.kind == opensh_sim::state::UnitKind::Ship
                        && opensh_sim::sensors::acoustic::hostile(side, u.side)
                });
                let report = group_report(
                    state,
                    key,
                    ids,
                    t,
                    Reporter::Boat("own boat".into()),
                    &sizes,
                )?;
                let since = self.world.plot_since_fix(pack_key(key), now);
                Some((d, (report, hostile, since)))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut reports = player_reports(near.into_iter().map(|(_, c)| c));
        // With the packs' wolfpacks, a merchant group's report carries the target course and
        // speed the player entered in the targeting data, rounded to whole numbers (no crew
        // or range error); the true values play no part (twoteam/behaviour_spec_two_team.md
        // 4.14 (A)). Only the nearest merchant group; a warship group's lines and the sets
        // without packs keep the group's own.
        if self.world.orders.packs
            && let (Some(r), Some(tdc)) = (
                reports.iter_mut().find(|r| !r.warship),
                state.tdc.get(player),
            )
        {
            r.speed_kn = (tdc.target_speed * opensh_core::units::MS_TO_KNOTS).round();
            r.course_deg = tdc.target_course.to_degrees().rem_euclid(360.0).round() % 360.0;
        }
        let boat = state.units[player.index()].name.clone();
        self.world
            .player_report(t, centre, &boat, &reports, player_surfaced(state));
    }

    /// The AI boats' shadowing reports (`opensh_sim::ai::boats`): each names the group of
    /// the ship it holds (a straggler's too, `world::group_of`), reported by the boat (as
    /// the other boats' radio reports).
    pub(super) fn shadow_reports(&mut self, state: &mut SimState, t: CampaignTime, centre: GeoPos) {
        use opensh_campaign::world::Reporter;
        for r in state.ai.boats.take_reports() {
            let Some(key) = world::group_of(&self.groups, self.world.stragglers(), r.target) else {
                continue;
            };
            let ids = world::report_units(state, &self.groups, self.world.stragglers(), key);
            let boat = state.units[r.boat.index()].name.clone();
            let sizes = self.world.orders.contacts.sizes;
            if let Some(report) = group_report(state, key, &ids, t, Reporter::Boat(boat), &sizes) {
                self.world.boat_report(t, centre, &report);
            }
        }
    }
}
