use super::*;

impl WorldRun {
    /// An AI boat's report of the convoy it shadows in the bubble
    /// (`opensh_sim::ai::boats`): heard as the other boats' radio reports, and headquarters'
    /// order and pack follow as for any report ([`WorldOrders::on_report`]).
    pub fn boat_report(&mut self, t: CampaignTime, centre: GeoPos, report: &world::ContactReport) {
        self.stats.reports += 1;
        self.note_radio_report(report, WorldPos::from_geo(centre));
        self.heard.push(report.clone());
        self.heard_revision += 1;
        let line = report.text(&self.texts);
        self.say(t, line);
        for e in self.orders.on_report(report, centre, &self.texts) {
            self.order_event(t, e);
        }
    }

    /// The player sent a radio message (a status, weather or grid request on the surface)
    /// from `centre`: the enemy's air strike probability rises (*data*: `AirStrike.cfg`
    /// `Enemy Air Strike Probability Increase on Radio Messages Sent`) and his direction
    /// finding sends the aircraft to where it was sent (the stock readme, §5.6;
    /// `AirPatrols::radio_fix`).
    pub fn radio_sent(&mut self, centre: GeoPos) {
        self.patrols
            .radio_message_sent_at(&self.cover, PLAYER_SIDE, WorldPos::from_geo(centre));
    }

    /// Seconds since the boat's own sensors last fixed the plot entry of `group` (a
    /// [`world::pack_key`]) at game second `now`, while it stands (`world::HeldGroups`):
    /// what the player's contact report may name (`world::player_reports`).
    pub fn plot_since_fix(&self, group: u64, now: f64) -> Option<f64> {
        self.held.since_fix(group, now)
    }

    /// The player's contact report of `contacts` (`world::player_reports`, nearest first;
    /// empty: nothing to report) from the boat `boat`, sent only `surfaced` and, in a set
    /// with a least interval between contact reports (the profile's), not sooner after the
    /// last one. It goes out as one log entry in the data's words
    /// (`world::player_report_entry`: "Contact report", the date, the boat and her grid,
    /// one line per contact), then "Report sent!" (4811); it always arrives. Headquarters'
    /// order and pack follow for the nearest contact as for any report
    /// ([`WorldOrders::on_player_report`]). Headquarters answers the reports sent since its
    /// last answer once, counted from the latest (`hq::contact_reply_delay`:
    /// from 10 minutes on, by six
    /// hours): in the packs with the pack's line chosen when the latest report was sent
    /// (`documentation/campaign/living-world.md`), else, and always at the six-hour limit, with its
    /// acknowledgement (4196). As a radio message it raises the enemy's air strike probability, as
    /// a contact report the friendly side's, whose aircraft then search at the nearest reported
    /// ships (*data*: `AirStrike.cfg`; the observer, 2026-12-14).
    pub fn player_report(
        &mut self,
        t: CampaignTime,
        centre: GeoPos,
        boat: &str,
        contacts: &[world::ContactReport],
        surfaced: bool,
    ) {
        let too_soon = self
            .world_rules
            .contact_report_interval_min
            .is_some_and(|m| {
                self.last_player_report
                    .is_some_and(|last| (t.minutes_since(last) as f64) < m)
            });
        let Some(report) = contacts.first().filter(|_| surfaced && !too_soon) else {
            let line = self.texts.text(world::text_ids::REPORT_FAILED);
            self.say(t, line);
            return;
        };
        self.patrols
            .radio_message_sent_at(&self.cover, PLAYER_SIDE, WorldPos::from_geo(centre));
        let grid = opensh_campaign::grid::GridSquare::name_at(centre, 4).unwrap_or_default();
        let entry = world::player_report_entry(&self.texts, t, boat, &grid, contacts);
        self.say(t, entry);
        let sent = self.texts.text(world::text_ids::REPORT_SENT);
        self.say(t, sent);
        self.last_player_report = Some(t);
        self.patrols
            .contact_report_sent(&self.cover, PLAYER_SIDE, report.position, report.ships);
        self.note_reported(report.group, report.position);
        let events = self.orders.on_player_report(report, centre, &self.texts);
        // The decision is taken now; its line waits for headquarters' reply, which counts
        // from this report and answers every report since the last reply.
        let (delay, forced) = opensh_campaign::career::hq::contact_reply_delay(self.seed, t);
        self.reply_id = world::text_ids::REPORT_ACKNOWLEDGED;
        self.reply_text = None;
        self.report_reply = Some(t.plus_minutes(delay));
        for e in events {
            match e {
                world::OrderEvent::Reply(line) => {
                    self.reply_text = (!forced).then_some(line);
                }
                e => self.order_event(t, e),
            }
        }
    }

    /// Stock's "Report contacts" (2905): the radio man names the nearest radio contact
    /// still standing, its bearing off the bow of the boat on `heading` (radians), or that none
    /// was heard (`world::nearest_contact_line`); in a set without those lines he says nothing.
    pub fn nearest_contact(&mut self, t: CampaignTime, centre: GeoPos, heading: f64) {
        let near = world::nearest_radio_contact(
            &self.heard,
            t,
            WorldPos::from_geo(centre),
            &self.reports.contacts,
        )
        .map(|(bearing, km)| ((bearing - heading.to_degrees()).rem_euclid(360.0), km));
        if let Some(line) = world::nearest_contact_line(&self.texts, near) {
            self.say(t, line);
        }
    }

    /// The other boats' attacks away from the player.
    pub(super) fn abstract_attacks(
        &mut self,
        vfs: &Vfs,
        catalog: &UnitCatalog,
        groups: &[SpawnGroup],
        t: CampaignTime,
        in_bubble: &BTreeSet<u64>,
    ) {
        let pack = world::attacks::pack_at(&self.orders, t);
        let mut attacks = std::mem::take(&mut self.attacks);
        let friends = std::mem::take(&mut self.friends);
        let boats = world::Attackers {
            friends: &friends,
            pack: &pack,
        };
        let done = attacks.scan(
            groups,
            t,
            boats,
            |k| in_bubble.contains(&k),
            PLAYER_SIDE,
            |c| self.class_tonnage(vfs, catalog, c),
        );
        self.attacks = attacks;
        self.friends = friends;
        if self.world_rules.boat_kill_reports {
            for a in done {
                let line = a.text(&self.texts);
                self.say(t, line);
            }
        }
    }
}
