use super::*;

impl WorldRun {
    /// Writes the world's patrol state under `key`.
    pub fn save(&self, s: &mut opensh_save::DocSection, key: &str) {
        use opensh_save::Persist;
        use opensh_save::persist::join;
        self.patrols.save(s, &join(key, "air"));
        self.last_player_report
            .save(s, &join(key, "last_player_report"));
        self.report_reply.save(s, &join(key, "report_reply"));
        self.reply_id.save(s, &join(key, "reply_id"));
        self.left_start.save(s, &join(key, "left_start"));
        let ids: Vec<(u32, f64)> = self.aircraft.iter().map(|(id, d)| (id.0, *d)).collect();
        ids.save(s, &join(key, "aircraft"));
        self.reports.save(s, &join(key, "reports"));
        self.orders.save(s, &join(key, "orders"));
        self.resupply.save(s, &join(key, "resupply"));
        self.attacks.save(s, &join(key, "attacks"));
        self.port.save(s, &join(key, "port"));
        self.pack_spawned.save(s, &join(key, "pack_spawned"));
        self.log.save(s, &join(key, "log"));
        let st = self.stats;
        [
            st.aircraft,
            st.land_sites,
            st.reports,
            st.orders,
            st.supplies,
        ]
        .save(s, &join(key, "stats"));
        self.next_report.save(s, &join(key, "next_report"));
    }

    /// Reads what [`Self::save`] wrote.
    pub fn load(
        &mut self,
        s: &opensh_save::DocSection,
        key: &str,
    ) -> Result<(), opensh_save::SaveError> {
        use opensh_save::Persist;
        use opensh_save::persist::join;
        self.patrols.load(s, &join(key, "air"))?;
        // Older saves have none.
        let _ = self
            .last_player_report
            .load(s, &join(key, "last_player_report"));
        let _ = self.report_reply.load(s, &join(key, "report_reply"));
        let _ = self.reply_id.load(s, &join(key, "reply_id"));
        let _ = self.left_start.load(s, &join(key, "left_start"));
        let mut ids: Vec<(u32, f64)> = Vec::new();
        ids.load(s, &join(key, "aircraft"))?;
        self.aircraft = ids.into_iter().map(|(id, d)| (UnitId(id), d)).collect();
        self.reports.load(s, &join(key, "reports"))?;
        self.orders.load(s, &join(key, "orders"))?;
        self.resupply.load(s, &join(key, "resupply"))?;
        self.attacks.load(s, &join(key, "attacks"))?;
        self.port.load(s, &join(key, "port"))?;
        self.pack_spawned.load(s, &join(key, "pack_spawned"))?;
        self.log.load(s, &join(key, "log"))?;
        let mut c = [0usize; 5];
        c.load(s, &join(key, "stats"))?;
        self.stats = WorldStats {
            aircraft: c[0],
            land_sites: c[1],
            reports: c[2],
            orders: c[3],
            supplies: c[4],
        };
        self.next_report.load(s, &join(key, "next_report"))
    }
}
