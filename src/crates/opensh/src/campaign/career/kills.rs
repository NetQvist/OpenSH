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

    /// The display name of a class in the messages' language.
    fn class_name(&mut self, vfs: &Vfs, class: &str) -> String {
        let lang = &self.lang;
        self.class_names
            .get_or_insert_with(|| ClassNames::load(vfs, lang))
            .name(class)
            .to_string()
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
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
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
            let place = origin.offset(state.bodies[i].position).wrapped().to_geo();
            // An aircraft the player shot down counts for `CompletedPatrol` and crew experience,
            // and pays its own `RenownAwarded` times its side's factor like a ship, but adds no
            // tonnage and is not listed (`documentation/open-values/career.md`).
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
                    let name = self.class_name(vfs, &class.name);
                    let words = |id: u32| self.texts.text(id);
                    let text = sea_log::aircraft_down(&words, place, &name);
                    self.log_entry(SeaEntry::dated(t, text));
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
                unit_type: fig.unit_type,
            };
            tracing::info!(
                "career: sunk {} ({}), {:.0} t, renown {:.0}",
                kill.name,
                kill.class,
                kill.tonnage,
                kill.renown(&self.data.rules) * self.data.rules.realism_scale(&self.career.realism)
            );
            let lines = sinking_lines(
                &self.texts,
                self.switches.hq_replies,
                &state.fidelity,
                self.career.seed,
                &self.tracker.kills,
                &kill,
            );
            for l in lines {
                self.radio(t, l);
            }
            if kill.kind != KillKind::Other {
                let name = self.class_name(vfs, &kill.class);
                let words = |id: u32| self.texts.text(id);
                let text = sea_log::ship_sunk(&words, place, &name, kill.tonnage);
                self.log_entry(SeaEntry::dated(t, text));
            }
            self.tracker.add_kill(kill);
        }
    }

    /// Headquarters' one answer to a status report, when due (`hq::StatusReplies`): in the
    /// packs the line their table chooses by the patrol's tonnage, the hull and the fuel now
    /// (`hq::status_answer`); in stock the line fixed as the report was sent
    /// (`hq::StockAnswer`). The tonnage is the counted kills'
    /// ([`Kill::counted`]: a submarine sunk counts in neither).
    fn status_reply_due(&mut self, t: CampaignTime, state: &SimState) {
        use opensh_campaign::career::hq;
        if !self.status_replies.take_due(t) {
            return;
        }
        let line = if self.switches.hq_replies {
            let player = state.player().filter(|p| state.units[p.index()].alive);
            let standing = hq::PatrolStanding {
                tonnage: standing_tonnage(&self.tracker.kills),
                hull: player.map_or(1.0, |p| state.damage.integrity(p)),
                fuel: player.map_or(1.0, |p| state.supplies.fuel(p)),
            };
            let rules = self.status_replies.rules;
            let seed = self.career.seed ^ u64::from(self.tracker.orders.number);
            let n = self.status_replies.last.map_or(t.0, |l| l.0) as u64;
            hq::status_answer(
                &self.texts,
                &rules,
                rules.trouble_limits(&state.tunables),
                standing,
                seed,
                n,
            )
        } else {
            hq::stock_status_answer(&self.texts, self.status_replies.stock)
        };
        if let Some(line) = line {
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
        self.status_reply_due(t, state);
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
        let surfaced = state.on_surface(player);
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

/// The patrol's tonnage for the packs' status answer: the counted kills' ([`Kill::counted`]),
/// a neutral or friendly ship's taken off (`hq::patrol_tonnage`).
fn standing_tonnage(kills: &[Kill]) -> f64 {
    opensh_campaign::career::hq::patrol_tonnage(
        kills
            .iter()
            .filter(|k| k.counted())
            .map(|k| (k.side, k.tonnage)),
    )
}

/// Whether the patrol sank enemy tonnage, for stock's status answer: a counted kill
/// ([`Kill::counted`]) of the enemy with tonnage.
pub(super) fn enemy_tonnage_sunk(kills: &[Kill]) -> bool {
    kills
        .iter()
        .any(|k| k.counted() && k.side == KillSide::Allied && k.tonnage > 0.0)
}

/// Headquarters' lines on the sinking `kill` after `earlier` kills of the patrol: only with
/// OpenSH's own extra `hq_sinking_replies` (off in Faithful) and the set's reply rules
/// (`hq_replies`, the packs); without either nothing is sent when a ship sinks
/// (`opensh_campaign::career::hq::replies`). Only counted kills ([`Kill::counted`]) carry
/// tonnage towards the lines: a submarine sunk crosses no tonnage line.
fn sinking_lines(
    texts: &WorldTexts,
    hq_replies: bool,
    fidelity: &opensh_sim::fidelity::Fidelity,
    seed: u64,
    earlier: &[Kill],
    kill: &Kill,
) -> Vec<String> {
    if !hq_replies || !fidelity.on(opensh_sim::fidelity::Switch::HqSinkingReplies) {
        return Vec::new();
    }
    let before: f64 = earlier
        .iter()
        .filter(|k| k.counted())
        .map(|k| k.tonnage)
        .sum();
    let tons = if kill.counted() { kill.tonnage } else { 0.0 };
    opensh_campaign::career::hq::replies(
        texts,
        seed,
        earlier.len() as u64,
        tons,
        before,
        before + tons,
        kill.side != KillSide::Allied,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::menu::StringTable;
    use opensh_sim::fidelity::{Fidelity, Profile, Switch};

    /// The packs' first tonnage-category line in our own words.
    fn pack_texts() -> WorldTexts {
        WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n4193=BdU\r\n4835=Wrong ship.\r\n4838=Twenty thousand.\r\n",
        ))
    }

    fn sunk(tonnage: f64) -> Kill {
        Kill {
            class: "c".into(),
            name: "n".into(),
            kind: KillKind::Merchant,
            side: KillSide::Allied,
            tonnage,
            renown_awarded: 0.0,
            time: CampaignTime::from_ymd_hm(1941, 6, 1, 12, 0).unwrap(),
            unit_type: None,
        }
    }

    #[test]
    fn a_sinking_sends_a_line_only_with_the_extra_and_the_packs_rules() {
        let texts = pack_texts();
        let kill = sunk(21_000.0);
        let mut on = Fidelity::new(Profile::Faithful);
        assert!(sinking_lines(&texts, true, &on, 7, &[], &kill).is_empty());
        on.set(Switch::HqSinkingReplies, true);
        assert_eq!(
            sinking_lines(&texts, true, &on, 7, &[], &kill),
            ["BdU: Twenty thousand."]
        );
        // A set without the reply rules (stock): nothing, the extra on or not.
        assert!(sinking_lines(&texts, false, &on, 7, &[], &kill).is_empty());
    }

    fn submarine(tonnage: f64) -> Kill {
        Kill {
            kind: KillKind::Submarine,
            ..sunk(tonnage)
        }
    }

    #[test]
    fn a_submarine_sunk_crosses_no_tonnage_line() {
        let texts = pack_texts();
        let mut on = Fidelity::new(Profile::Faithful);
        on.set(Switch::HqSinkingReplies, true);
        let earlier = [sunk(19_500.0)];
        assert!(sinking_lines(&texts, true, &on, 7, &earlier, &submarine(1_000.0)).is_empty());
        // An earlier submarine adds nothing to the patrol's tonnage either.
        let earlier = [submarine(19_500.0)];
        assert!(sinking_lines(&texts, true, &on, 7, &earlier, &sunk(1_000.0)).is_empty());
        let earlier = [sunk(19_500.0)];
        assert_eq!(
            sinking_lines(&texts, true, &on, 7, &earlier, &sunk(1_000.0)),
            ["BdU: Twenty thousand."]
        );
    }

    #[test]
    fn a_submarine_sunk_alone_is_no_tonnage_for_the_status_answer() {
        use opensh_campaign::career::hq;
        let only = [submarine(750.0)];
        assert_eq!(standing_tonnage(&only), 0.0);
        assert!(!enemy_tonnage_sunk(&only));
        let texts = WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n4193=BdU\r\n4197=More.\r\n4198=Good.\r\n",
        ));
        assert_eq!(
            hq::stock_status_answer(
                &texts,
                hq::StockAnswer::by_tonnage(enemy_tonnage_sunk(&only))
            )
            .as_deref(),
            Some("BdU: More.")
        );
        let both = [submarine(750.0), sunk(4_000.0)];
        assert_eq!(standing_tonnage(&both), 4_000.0);
        assert!(enemy_tonnage_sunk(&both));
    }
}
