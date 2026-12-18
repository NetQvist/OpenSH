//! A boat's crew: built from the roster, strength by compartment, the deck watch, wounds and morale.

use super::*;

impl Crew {
    /// Places roster men: each in his `NrComp` compartment while it has a free slot; men of
    /// a compartment the boat lacks, or of a full one, go to the quarters (bow first);
    /// `NrComp = -1` men stay ashore.
    pub fn new(rules: CrewRules, layout: BoatLayout, roster: Vec<data::RosterEntry>) -> Self {
        let mut crew = Self {
            rules,
            layout,
            members: Vec::new(),
            ashore: 0,
            status: [CompartmentStatus::default(); COMPARTMENTS],
            surfaced: None,
            guns_manned: false,
            watch_below: Vec::new(),
            engine_moved: Vec::new(),
            guns_firing: [false; 2],
            repairing: false,
            torpedoes: Vec::new(),
            hit: Vec::new(),
            last_refusal: None,
            full: [0.0; COMPARTMENTS],
            started: [0; COMPARTMENTS],
            on_deck: Vec::new(),
            deck_since: None,
            ruined: [false; COMPARTMENTS],
            sensor_switches: CrewSensorSwitches::default(),
            short_warned: [false; 2],
        };
        for entry in roster {
            if entry.compartment < 0 {
                crew.ashore += 1;
                continue;
            }
            let mut m = entry.member;
            let wanted = Compartment::from_id(entry.compartment)
                .filter(|c| crew.layout.has(*c) && crew.free(*c) > 0);
            let place = wanted.or_else(|| crew.free_quarters()).unwrap_or_else(|| {
                tracing::warn!(
                    slot = m.roster_slot,
                    "no free slot for a crewman: bow quarters"
                );
                Compartment::BowQuarters
            });
            m.compartment = Some(place);
            crew.members.push(m);
            crew.recount();
        }
        // Gun crews placed by the roster are the start state, not an order to man the guns:
        // the watch stays on the bridge (stock rosters man bridge and guns together).
        crew.guns_manned =
            crew.status(Compartment::DeckGun).men + crew.status(Compartment::Flak).men > 0;
        crew.recompute();
        for m in &crew.members {
            if let Some(c) = m.compartment {
                let fresh = CrewMember {
                    fatigue: crew.rules.rank(m.grade).fatigue_min,
                    health: Health::Healthy,
                    ..m.clone()
                };
                crew.full[c.id()] += crew.effect(&fresh, c);
                crew.started[c.id()] += 1;
            }
        }
        crew
    }

    /// Strength of a compartment's crew against its full fresh crew, for work that scales
    /// in proportion (repairs, `damage::repair`): the men's effect now (fatigue, morale,
    /// wounds, deaths and moves count) over the effect of the men placed there at the start,
    /// fresh and healthy; a compartment manned by nobody at the start is measured against
    /// its slots filled with unit-effect men. 0 = unmanned. Can exceed 1 with extra men.
    pub fn strength(&self, c: Compartment) -> f64 {
        let reference = if self.full[c.id()] > 0.0 {
            self.full[c.id()]
        } else {
            f64::from(self.layout.capacity(c))
        };
        if reference > 0.0 {
            (self.status(c).effect / reference).max(0.0)
        } else {
            0.0
        }
    }

    /// Men placed in a compartment at the start (a loaded older save: its slots), for the
    /// size of a repair crew against the work ([`Crew::working_men`]).
    pub fn started(&self, c: Compartment) -> u32 {
        match self.started[c.id()] {
            0 => self.layout.capacity(c),
            n => n,
        }
    }

    /// Healthy men in a compartment now (a wounded man counts for nothing; the dead are
    /// gone): the hands a repair there can use.
    pub fn working_men(&self, c: Compartment) -> u32 {
        self.members
            .iter()
            .filter(|m| m.compartment == Some(c) && m.health == Health::Healthy)
            .count() as u32
    }

    /// Whether a compartment is fully flooded or wrecked: zero efficiency ([`Crew::set_ruined`]).
    pub fn is_ruined(&self, c: Compartment) -> bool {
        self.ruined[c.id()]
    }

    /// Cached state of a compartment.
    pub fn status(&self, c: Compartment) -> CompartmentStatus {
        self.status[c.id()]
    }

    /// Efficiency multiplier of a compartment (1.0 = Normal).
    pub fn factor(&self, c: Compartment) -> f64 {
        self.status(c).level.factor()
    }

    /// Indices of the men in a compartment, in roster order.
    pub fn members_in(&self, c: Compartment) -> Vec<u16> {
        self.members
            .iter()
            .enumerate()
            .filter(|(_, m)| m.compartment == Some(c))
            .map(|(i, _)| i as u16)
            .collect()
    }

    /// Free slots of a compartment.
    pub fn free(&self, c: Compartment) -> u32 {
        self.layout.capacity(c).saturating_sub(self.status(c).men)
    }

    /// The reason the last crew order was refused, if it was.
    pub fn last_refusal(&self) -> Option<CrewRefusal> {
        self.last_refusal
    }

    /// The men up on deck with the crew on deck (`fittings`), indices into
    /// [`Crew::members`]: men of the quarters, who keep their places there.
    pub fn on_deck(&self) -> &[u16] {
        &self.on_deck
    }

    /// Follows the boat's crew on deck: `up` the tick they last came up (`None`: below).
    /// Coming up takes `men` (officers, men) healthy men from the quarters, in roster
    /// order, as many as are there; a man ordered out of the quarters leaves the deck; the
    /// wounded and the dead stay on it until the crew goes below.
    pub(crate) fn follow_deck(&mut self, up: Option<crate::time::Tick>, men: [u8; 2]) {
        let Some(since) = up else {
            self.on_deck.clear();
            self.deck_since = None;
            return;
        };
        if self.deck_since != Some(since) {
            self.deck_since = Some(since);
            self.on_deck.clear();
            for (want, officer) in [(men[0], true), (men[1], false)] {
                let picks: Vec<u16> = self
                    .members
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| {
                        m.compartment.is_some_and(Compartment::is_quarters)
                            && m.health == Health::Healthy
                            && (m.crew_type == CrewType::Officer) == officer
                    })
                    .map(|(i, _)| i as u16)
                    .take(usize::from(want))
                    .collect();
                self.on_deck.extend(picks);
            }
        }
        let members = &self.members;
        self.on_deck.retain(|&m| {
            members
                .get(usize::from(m))
                .and_then(|m| m.compartment)
                .is_some_and(Compartment::is_quarters)
        });
    }

    /// The thresholds of a compartment: the row of its men's places without the leader
    /// seats ([`BoatLayout::places`], twoteam/crew_spec_two_team.md 3.4 (D/A)); a box with no
    /// more slots than seats (synthetic layouts) by its slots; the quarters, which have no
    /// level, by their slots for the bar only ([`CrewRules::quarters_row`], *ours*).
    pub fn row(&self, c: Compartment) -> Option<EfficiencyRow> {
        let capacity = self.layout.capacity(c);
        if c.is_quarters() {
            return self.rules.quarters_row(capacity);
        }
        let places = self.layout.places(c);
        self.rules.row(if places > 0 { places } else { capacity })
    }

    /// One man's worth (twoteam/crew_spec_two_team.md 3.1 (A)):
    /// `(1 − (1 − CoefFatigue)·fatigue) · ((1 − CoefMorale)·morale + CoefMorale)`; fatigue
    /// and morale scale it down by factors (a stock seaman rested at full morale 0.6 is worth
    /// 0.76, at his ceilings about 0.35). A wounded man counts for nothing
    /// ([`WOUNDED_EFFECT`]), like a dead one (8.1 (A)).
    pub fn worth(&self, m: &CrewMember) -> f64 {
        let rank = self.rules.rank(m.grade);
        let health = match m.health {
            Health::Healthy => 1.0,
            Health::Wounded => WOUNDED_EFFECT,
            Health::Dead => 0.0,
        };
        let fatigue = (1.0 - (1.0 - rank.coef_fatigue) * m.fatigue).max(0.0);
        let morale = ((1.0 - rank.coef_morale) * m.morale + rank.coef_morale).max(0.0);
        health * fatigue * morale
    }

    /// A man's share of a compartment's sum: his [`Crew::worth`], times his rank's
    /// `QualEffect` when he is a petty officer holding the compartment's qualification
    /// (twoteam/crew_spec_two_team.md 3.2 (A)); a sailor's `QualEffect` is 1, and an officer
    /// counts his plain worth: a qualified officer in a leader seat multiplies the whole
    /// room instead ([`Crew::seat_multiplier`], 3.3). A petty officer's multiplier looks at
    /// the first qualification of his own list as stored, not the lowest id (3.2 (A): a petty
    /// officer with two counts double only in the station of his first).
    pub fn effect(&self, m: &CrewMember, c: Compartment) -> f64 {
        let worth = self.worth(m);
        if m.crew_type == CrewType::PettyOfficer
            && m.qualifications().first() == Some(&c.qualification())
        {
            worth * self.rules.rank(m.grade).qual_effect.max(0.0)
        } else {
            worth
        }
    }

    /// The bar of a compartment on the crew page and the strength the repairs follow: its
    /// effect sum over the row's `Interval3`, capped at 1; 0 for a room fully flooded or
    /// wrecked (twoteam/crew_spec_two_team.md 3.4 (A), 3.5 (A)).
    pub fn bar(&self, c: Compartment) -> f64 {
        if self.is_ruined(c) {
            return 0.0;
        }
        match self.row(c) {
            Some(r) if r.intervals[2] > 0.0 => {
                (self.status(c).effect / r.intervals[2]).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    /// The level of a radio-room post's man rated alone against the one-place row
    /// (twoteam/crew_spec_two_team.md 3.5 (A)): his effect in the radio room; None with
    /// nobody there or the room ruined.
    pub fn single_level(&self, post: Post) -> EfficiencyLevel {
        let c = post.compartment();
        if self.is_ruined(c) {
            return EfficiencyLevel::None;
        }
        match self.post_holder(post) {
            Some(m) => super::model::level(self.effect(m, c), self.rules.row(1)),
            None => EfficiencyLevel::None,
        }
    }

    /// Sets whether the guns are firing (fatigue of the gun crews; the gun system's hook).
    pub fn set_guns_firing(&mut self, deck: bool, flak: bool) {
        self.guns_firing = [deck, flak];
    }

    /// Sets whether the damage-control team is repairing (its fatigue; the damage hook).
    pub fn set_repairing(&mut self, repairing: bool) {
        self.repairing = repairing;
    }

    /// Hurts a man by `damage` hit points. A first hit that would take all his hit points
    /// wounds him instead (he keeps [`WOUNDED_HIT_POINTS`], twoteam/
    /// behaviour_spec_two_team.md 1.5 (A)); a hit on a wounded man that takes what he has
    /// left kills him. The crew's morale changes by the rank's `Wounded` / `Dead`. Returns
    /// his health afterwards (`None`: no such man).
    pub fn wound(&mut self, member: u16, damage: f64) -> Option<Health> {
        let m = self.members.get_mut(usize::from(member))?;
        if !m.alive() {
            return Some(Health::Dead);
        }
        let damage = damage.max(0.0);
        if damage >= m.hit_points && m.health == Health::Healthy {
            m.hit_points = WOUNDED_HIT_POINTS.min(m.hit_points);
            m.health = Health::Wounded;
        } else {
            m.hit_points = (m.hit_points - damage).max(0.0);
            m.health = if m.hit_points <= 0.0 {
                Health::Dead
            } else {
                Health::Wounded
            };
        }
        let health = m.health;
        let dead = health == Health::Dead;
        self.change_morale(|r| if dead { r.dead } else { r.wounded });
        self.recompute();
        Some(health)
    }

    /// Kills a man (a hit point loss of all he has).
    pub fn kill(&mut self, member: u16) -> Option<Health> {
        let m = self.members.get_mut(usize::from(member))?;
        if m.alive() {
            m.hit_points = 0.0;
            m.health = Health::Dead;
            self.change_morale(|r| r.dead);
            self.recompute();
        }
        Some(Health::Dead)
    }

    /// Every man aboard is lost at once, the healthy and the wounded alike: each is taken off
    /// the crew as dead and his place is freed (the air spent, twoteam/crew_spec_two_team.md
    /// 7.8 (A)). Returns the men lost.
    pub fn lose_all(&mut self) -> u32 {
        let mut lost = 0;
        for k in 0..self.members.len() {
            if !self.members[k].alive() || self.members[k].compartment.is_none() {
                continue;
            }
            if let Ok(i) = u16::try_from(k) {
                self.kill(i);
                self.members[k].compartment = None;
                lost += 1;
            }
        }
        self.recompute();
        lost
    }

    /// Damage to compartment `c` (`share`: the part of its hit points it lost) hits the men
    /// in it: each is hit with the chance `share` times the compartment's exposure
    /// (`[DAMAGE]`: the share of his compartment's damage that reaches a man), so a room
    /// wrecked from whole costs about one man in ten and an exposed gun crew nearly all.
    /// `draw(k)` is a uniform number in [0, 1) for the k-th man. A first hit wounds, a second
    /// kills ([`Crew::wound`], twoteam/behaviour_spec_two_team.md 1.5 (A)). Returns the men
    /// hit.
    pub fn hit_by_damage(
        &mut self,
        c: Compartment,
        share: f64,
        mut draw: impl FnMut(u16) -> f64,
    ) -> u32 {
        let chance = (self.rules.exposure.of(c) * share).clamp(0.0, 1.0);
        if chance <= 0.0 {
            return 0;
        }
        let mut hit = 0;
        let mut men = self.members_in(c);
        if c == Compartment::DeckGun {
            // The men up on deck from the quarters stand with the gun crew.
            men.extend_from_slice(self.on_deck());
        }
        for k in men {
            if self.members[usize::from(k)].alive() && draw(k) < chance {
                self.wound(k, f64::INFINITY);
                hit += 1;
            }
        }
        hit
    }

    /// Changes every living man's morale by his rank's value, clamped to the rank.
    pub(super) fn change_morale(&mut self, by: impl Fn(&RankParams) -> f64) {
        for m in &mut self.members {
            if m.alive() && m.compartment.is_some() {
                let r = self.rules.rank(m.grade);
                m.morale = (m.morale + by(&r)).clamp(r.morale_min, r.morale_max.max(r.morale_min));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use data::{EfficiencyRow, RosterEntry};

    /// The observed bars of a stock VIIC's top stations with only the watch officer
    /// (`notes/observed/crew/crew-screen.md`: bridge 0.27, deck casing 0.36, flak 0.76)
    /// follow from his worth (3.1) and the seat rules (2.2, 3.3) with the stock rank values.
    #[test]
    fn the_watch_officer_alone_gives_the_observed_bars() {
        let officer = RankParams {
            morale_min: 0.5,
            morale_max: 0.8,
            coef_morale: 0.2,
            coef_fatigue: 0.4,
            fatigue_max: 0.6,
            qual_effect: 2.0,
            ..RankParams::default()
        };
        let row = |crew, a, b, c| EfficiencyRow {
            crew,
            intervals: [a, b, c],
        };
        let rules = CrewRules {
            ranks: vec![RankParams::default(); 7]
                .into_iter()
                .chain([officer])
                .collect(),
            efficiency: vec![
                row(5, 2.7, 3.5, 7.3),
                row(3, 1.6, 2.3, 4.65),
                row(4, 2.2, 2.9, 6.1),
                row(1, 0.5, 0.7, 1.1),
            ],
            ..CrewRules::default()
        };
        let mut m = CrewMember::new("wo", CrewType::Officer, 7, &rules.rank(7));
        m.add_qualification(Qualification::Watch);
        m.add_qualification(Qualification::Gunner);
        let roster = vec![RosterEntry {
            member: m,
            compartment: Compartment::Bridge.id() as i64,
        }];
        let crew = Crew::new(rules, BoatLayout::full(1), roster);
        assert!((crew.worth(&crew.members[0]) - 0.84).abs() < 1e-9);
        let bar = |c| crew.bar(c);
        assert!((bar(Compartment::Bridge) - 1.68 / 6.1).abs() < 1e-9);
        assert!((bar(Compartment::DeckGun) - 1.68 / 4.65).abs() < 1e-9);
        assert!((bar(Compartment::Flak) - 0.84 / 1.1).abs() < 1e-9);
        // The guns still need a man of their own (observed).
        assert_eq!(crew.status(Compartment::Flak).level, EfficiencyLevel::None);
    }

    /// A petty officer's `QualEffect` counts at the station of the first entry of his own
    /// list as stored, not of the lowest id (twoteam/crew_spec_two_team.md 3.2 (A)).
    #[test]
    fn the_first_stored_qualification_counts() {
        let petty = RankParams {
            qual_effect: 3.0,
            morale_min: 0.4,
            morale_max: 0.9,
            fatigue_max: 0.5,
            ..RankParams::default()
        };
        let rules = CrewRules {
            ranks: vec![petty; 6],
            ..CrewRules::default()
        };
        let mut m = CrewMember::new("po", CrewType::PettyOfficer, 4, &rules.rank(4));
        m.morale = 0.7;
        m.add_qualification(Qualification::Radio);
        m.add_qualification(Qualification::Watch);
        assert_eq!(
            m.qualifications(),
            vec![Qualification::Radio, Qualification::Watch],
            "stored order, not id order"
        );
        let crew = Crew::new(rules, BoatLayout::full(1), Vec::new());
        let plain = crew.worth(&m);
        assert!((crew.effect(&m, Compartment::RadioRoom) - 3.0 * plain).abs() < 1e-9);
        assert!((crew.effect(&m, Compartment::Bridge) - plain).abs() < 1e-9);
    }
}
