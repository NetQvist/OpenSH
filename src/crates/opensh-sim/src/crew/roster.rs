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
            on_deck: Vec::new(),
            deck_since: None,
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

    /// The thresholds of a compartment.
    pub fn row(&self, c: Compartment) -> Option<EfficiencyRow> {
        self.rules.row(self.layout.capacity(c))
    }

    /// Effect of one man in a compartment. A man holding the compartment's qualification
    /// counts with his rank's `QualEffect`, any other man 1 *(guess: the name; the manual:
    /// specialists raise the efficiency)*; times `1 − CoefFatigue·fatigue` and
    /// `1 − CoefMorale·(MoraleMax − morale)` *(guess: the keys' names)*; a wounded man
    /// counts half *(guess)*, a dead one not at all.
    pub fn effect(&self, m: &CrewMember, c: Compartment) -> f64 {
        let rank = self.rules.rank(m.grade);
        let base = if m.has(c.qualification()) {
            rank.qual_effect.max(0.0)
        } else {
            1.0
        };
        let health = match m.health {
            Health::Healthy => 1.0,
            Health::Wounded => WOUNDED_EFFECT,
            Health::Dead => 0.0,
        };
        let fatigue = (1.0 - rank.coef_fatigue * m.fatigue).max(0.0);
        let morale = (1.0 - rank.coef_morale * (rank.morale_max - m.morale).max(0.0)).max(0.0);
        base * health * fatigue * morale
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
