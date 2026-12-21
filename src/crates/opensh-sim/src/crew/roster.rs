//! A boat's crew: built from the roster, strength by compartment, the deck watch, wounds and morale.

use super::*;
use crate::damage::{BOAT_COMPARTMENTS, CompartmentZone, OUTER_ZONES, OuterZone};

/// Draw numbers each pool of [`Crew::hit_by_damage`] may use (the fraction's and the picks').
const POOL_DRAWS: u16 = 0x200;

/// Most hits one location deals in one tick (a bound on a bad share; far more than any
/// crew can take).
const MAX_HITS: f64 = 1.0e6;

/// The zone hit points of each crew location (by compartment id): a pressure-hull room's
/// from `rooms` (stern first, `damage::BOAT_COMPARTMENTS` order), the bridge's, deck gun's
/// and flak's from `outer` (0 for an outer zone the boat lacks), 0 for the team; a room
/// `rooms` lacks takes the stock value.
pub(super) fn room_hit_points_of(
    rooms: &[CompartmentZone],
    outer: &[Option<OuterZone>; 3],
) -> [f64; COMPARTMENTS] {
    use crate::damage::equipment::{hull_index, outer_index};
    std::array::from_fn(|id| {
        let c = Compartment::ALL[id];
        if let Some(i) = hull_index(c) {
            rooms
                .get(i)
                .or(BOAT_COMPARTMENTS.get(i))
                .map_or(0.0, |z| z.hit_points)
        } else if let Some(k) = outer_index(c) {
            outer[k].map_or(0.0, |z| z.hit_points)
        } else {
            0.0
        }
    })
}

/// The stock zone hit points of every location (`damage::BOAT_COMPARTMENTS`,
/// `damage::OUTER_ZONES`: 200 each, *data*), for a crew whose boat has not been read yet.
pub(super) fn stock_room_hit_points() -> [f64; COMPARTMENTS] {
    room_hit_points_of(&BOAT_COMPARTMENTS, &OUTER_ZONES.map(Some))
}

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
            room_hit_points: stock_room_hit_points(),
            team_at: None,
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

    /// Strength of a compartment's crew against its full fresh crew: the men's effect now
    /// (fatigue, morale, wounds, deaths and moves count) over the effect of the men placed
    /// there at the start, fresh and healthy; a compartment manned by nobody at the start is
    /// measured against its slots filled with unit-effect men. 0 = unmanned. Can exceed 1
    /// with extra men. The repairs follow the crew page's bar instead ([`Self::bar`]).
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
            && m.first_qualification() == Some(c.qualification())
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

    /// Takes `damage` hit points from a man (one hit is one). At [`WOUNDED_AT`] or below he
    /// is wounded, at [`DEAD_AT`] or below dead (held there); above 0 his health stays as it
    /// was (a wounded man mends only in the quarters). When his health changes the crew's
    /// morale changes by the rank's `Wounded` / `Dead`. Returns his health afterwards
    /// (`None`: no such man).
    pub fn wound(&mut self, member: u16, damage: f64) -> Option<Health> {
        let m = self.members.get_mut(usize::from(member))?;
        if !m.alive() {
            return Some(Health::Dead);
        }
        let was = m.health;
        m.hit_points = (m.hit_points - damage.max(0.0)).max(DEAD_AT);
        if m.hit_points <= DEAD_AT {
            m.health = Health::Dead;
        } else if m.hit_points <= WOUNDED_AT {
            m.health = Health::Wounded;
        }
        let health = m.health;
        if health != was {
            let dead = health == Health::Dead;
            self.change_morale(|r| if dead { r.dead } else { r.wounded });
            self.recompute();
        }
        Some(health)
    }

    /// Kills a man (his hit points to [`DEAD_AT`]).
    pub fn kill(&mut self, member: u16) -> Option<Health> {
        let m = self.members.get_mut(usize::from(member))?;
        if m.alive() {
            m.hit_points = m.hit_points.min(DEAD_AT);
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

    /// Damage to location `c` (`share`: the rise in its damage, as a share of its hit
    /// points) hits the men in it (*reference*). The hits are the share × the place's
    /// exposure (`Basic.cfg [DAMAGE]`, [`Exposure::of`]) × the room's zone hit points
    /// ([`Crew::room_hit_points`], the per-room count), one hit point each ([`Crew::wound`]):
    /// a stock room (200) wrecked from whole deals 20 hits to its crew, a stock gun position
    /// 200. A fraction of a hit is one more with that chance. They are dealt round-robin over
    /// the men in roster order while they are at least as many as the men, the rest one
    /// each to men drawn at random; a man below [`WOUNDED_AT`] takes no more
    /// ([`CrewMember::takes_hits`]), and hits nobody can take are dropped. The men up on deck
    /// from the quarters stand with the deck-gun crew. The damage-control team's men share
    /// the hits of the room it works in, every one of them, at the enclosed exposure: with
    /// that room's men inside the pressure hull, as a pool of their own outside it.
    /// `draw(k)` is a uniform number in [0, 1) for draw number `k` (the same `k` gives the
    /// same number within one call). Returns the men hit.
    pub fn hit_by_damage(
        &mut self,
        c: Compartment,
        share: f64,
        mut draw: impl FnMut(u16) -> f64,
    ) -> u32 {
        if share.is_nan() || share <= 0.0 {
            return 0;
        }
        let exposure = self.rules.exposure.of(c);
        let enclosed = self.rules.exposure.enclosed;
        let points = self.room_hit_points[c.id()];
        let mut men = self.members_in(c);
        if c == Compartment::DeckGun {
            men.extend_from_slice(self.on_deck());
        }
        let team = if self.team_at == Some(c) && c != Compartment::DamageControl {
            self.members_in(Compartment::DamageControl)
        } else {
            Vec::new()
        };
        let mut pools = vec![(men, exposure)];
        if !c.is_outside() {
            pools[0].0.extend(team);
        } else {
            pools.push((team, enclosed));
        }
        let mut struck: Vec<u16> = Vec::new();
        for (k, (men, exposure)) in pools.into_iter().enumerate() {
            let hits = share * exposure.max(0.0) * points.max(0.0);
            if men.is_empty() || !hits.is_finite() || hits <= 0.0 {
                continue;
            }
            // Each pool draws from its own block of numbers, counted down from the top.
            let base = u16::MAX - (k as u16) * POOL_DRAWS;
            let whole = hits.floor();
            let extra = u64::from(draw(base) < hits - whole);
            let n = (whole.min(MAX_HITS) as u64) + extra;
            struck.extend(self.deal(&men, n, |j| draw(base - 1 - j.min(POOL_DRAWS - 2))));
        }
        struck.sort_unstable();
        struck.dedup();
        struck.len() as u32
    }

    /// Deals `hits` single hit points over `men` (indices into [`Crew::members`]): a round
    /// of one each to every man who still takes hits while the hits are at least as many,
    /// then the rest one each to distinct men picked with `draw(j)` (the j-th pick). Returns
    /// the men hit.
    fn deal(&mut self, men: &[u16], mut hits: u64, mut draw: impl FnMut(u16) -> f64) -> Vec<u16> {
        let mut struck = Vec::new();
        while hits > 0 {
            let mut open: Vec<u16> = men
                .iter()
                .copied()
                .filter(|&k| {
                    self.members
                        .get(usize::from(k))
                        .is_some_and(CrewMember::takes_hits)
                })
                .collect();
            if open.is_empty() {
                break;
            }
            if hits >= open.len() as u64 {
                hits -= open.len() as u64;
                for &k in &open {
                    self.wound(k, 1.0);
                }
                struck.extend(open);
                continue;
            }
            for j in 0..hits {
                let pick = (draw(j as u16) * open.len() as f64) as usize;
                let k = open.swap_remove(pick.min(open.len() - 1));
                self.wound(k, 1.0);
                struck.push(k);
            }
            hits = 0;
        }
        struck
    }

    /// The zone hit points of each location ([`Crew::hit_by_damage`]).
    pub fn room_hit_points(&self, c: Compartment) -> f64 {
        self.room_hit_points[c.id()]
    }

    /// Sets the zone hit points of each location (by compartment id; `crew::update` reads
    /// them from the boat's damage row).
    pub fn set_room_hit_points(&mut self, points: [f64; COMPARTMENTS]) {
        self.room_hit_points = points;
    }

    /// Where the damage-control team works, whose room's hits its men share.
    pub fn team_at(&self) -> Option<Compartment> {
        self.team_at
    }

    /// Sets where the damage-control team works (`crew::update` reads it from the damage
    /// state each tick).
    pub fn set_team_at(&mut self, at: Option<Compartment>) {
        self.team_at = at;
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

    /// The bars of a stock VIIC's top stations with only the watch officer
    /// (bridge 0.27, deck casing 0.36, flak 0.76)
    /// follow from his worth and the seat rules with the stock rank values.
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

    /// Rules of our own for the hit model: every rank 10 hit points, morale 0.1..0.9,
    /// `Wounded` −0.02, `Dead` −0.05, `TorpedoHit` 0.05; the exposures of every set's
    /// `[DAMAGE]` (1 / 0.5 / 0.1).
    fn hit_rules() -> CrewRules {
        let rank = RankParams {
            hit_points: 10.0,
            morale_min: 0.1,
            morale_max: 0.9,
            wounded: -0.02,
            dead: -0.05,
            torpedo_hit: 0.05,
            ..RankParams::default()
        };
        CrewRules {
            ranks: vec![rank; 9],
            ..CrewRules::default()
        }
    }

    /// A Type VII crew of [`hit_rules`] seamen, `n` in each listed place; every room has
    /// the stock 200 zone hit points.
    fn hit_crew(places: &[(Compartment, usize)]) -> Crew {
        let rules = hit_rules();
        let mut roster = Vec::new();
        for &(c, n) in places {
            for _ in 0..n {
                roster.push(RosterEntry {
                    member: CrewMember::new("m", CrewType::Sailor, 0, &rules.rank(0)),
                    compartment: c.id() as i64,
                });
            }
        }
        Crew::new(rules, BoatLayout::full(1), roster)
    }

    fn hp(crew: &Crew, m: u16) -> f64 {
        crew.members[usize::from(m)].hit_points
    }

    /// One hit is one hit point: a man is wounded at 0, dead at −1 and held there; the
    /// crew's morale changes once per change of health.
    #[test]
    fn wounded_at_zero_and_dead_at_minus_one() {
        let mut crew = hit_crew(&[(Compartment::RadioRoom, 2)]);
        let men = crew.members_in(Compartment::RadioRoom);
        let (m, other) = (men[0], usize::from(men[1]));
        let morale = crew.members[other].morale;
        for _ in 0..9 {
            assert_eq!(crew.wound(m, 1.0), Some(Health::Healthy));
        }
        assert_eq!(hp(&crew, m), 1.0);
        assert_eq!(crew.members[other].morale, morale);
        assert_eq!(crew.wound(m, 1.0), Some(Health::Wounded));
        assert_eq!(hp(&crew, m), 0.0);
        assert!((crew.members[other].morale - (morale - 0.02)).abs() < 1e-12);
        assert_eq!(crew.wound(m, 0.5), Some(Health::Wounded));
        assert!((crew.members[other].morale - (morale - 0.02)).abs() < 1e-12);
        assert_eq!(crew.wound(m, 0.5), Some(Health::Dead));
        assert_eq!(hp(&crew, m), DEAD_AT);
        assert!((crew.members[other].morale - (morale - 0.07)).abs() < 1e-12);
        assert_eq!(crew.wound(m, 5.0), Some(Health::Dead));
        assert_eq!(hp(&crew, m), DEAD_AT);
    }

    /// A stock seaman (`Hp` 10) in a stock room (200 zone hit points, enclosed 0.1) is
    /// wounded by his tenth hit: ten rises of a twentieth of the room's hit points.
    #[test]
    fn about_ten_hits_wound_a_stock_seaman() {
        let rules = CrewRules::from_ini(&opensh_formats::ini::Ini::parse_str(
            "[CREW_0]\nHp=10\n[DAMAGE]\nOpenComp=1\nPartiallyOpenComp=0.5\nEnclosedComp=0.1\n",
            opensh_formats::ini::Comments::Inline,
        ));
        let seaman = CrewMember::new("s", CrewType::Sailor, 0, &rules.rank(0));
        let roster = vec![RosterEntry {
            member: seaman,
            compartment: Compartment::DieselEngines.id() as i64,
        }];
        let mut crew = Crew::new(rules, BoatLayout::full(1), roster);
        let mut hits = 0;
        while crew.members[0].health == Health::Healthy && hits < 100 {
            crew.hit_by_damage(Compartment::DieselEngines, 0.05, |_| 0.99);
            hits += 1;
        }
        assert_eq!(hits, 10);
        assert_eq!(crew.members[0].health, Health::Wounded);
        crew.hit_by_damage(Compartment::DieselEngines, 0.05, |_| 0.99);
        assert_eq!(crew.members[0].health, Health::Dead);
    }

    /// Hits go round-robin while they are at least as many as the men, the rest one each to
    /// men drawn at random; a fraction of a hit is one more with its chance.
    #[test]
    fn hits_are_dealt_round_robin_then_at_random() {
        let mut crew = hit_crew(&[(Compartment::BowTorpedo, 3)]);
        let men = crew.members_in(Compartment::BowTorpedo);
        // 0.35 × 0.1 × 200 = 7 hits: two rounds of three, the seventh to the first man drawn.
        assert_eq!(
            crew.hit_by_damage(Compartment::BowTorpedo, 0.35, |k| if k == u16::MAX {
                0.5
            } else {
                0.0
            }),
            3
        );
        let lost: Vec<f64> = men.iter().map(|&m| 10.0 - hp(&crew, m)).collect();
        assert_eq!(lost, vec![3.0, 2.0, 2.0]);
        // Drawn last instead.
        let mut crew = hit_crew(&[(Compartment::BowTorpedo, 3)]);
        crew.hit_by_damage(Compartment::BowTorpedo, 0.35, |k| {
            if k == u16::MAX { 0.5 } else { 0.99 }
        });
        let lost: Vec<f64> = men.iter().map(|&m| 10.0 - hp(&crew, m)).collect();
        assert_eq!(lost, vec![2.0, 2.0, 3.0]);
        // Half a hit: one with a draw under 0.5, none above.
        let mut crew = hit_crew(&[(Compartment::BowTorpedo, 3)]);
        assert_eq!(
            crew.hit_by_damage(Compartment::BowTorpedo, 0.025, |_| 0.6),
            0
        );
        assert_eq!(
            crew.hit_by_damage(Compartment::BowTorpedo, 0.025, |_| 0.4),
            1
        );
        let lost: f64 = men.iter().map(|&m| 10.0 - hp(&crew, m)).sum();
        assert_eq!(lost, 1.0);
    }

    /// A man below 0 takes no more: the others take his share, and hits nobody can take
    /// are dropped.
    #[test]
    fn a_man_below_zero_takes_no_more_hits() {
        let mut crew = hit_crew(&[(Compartment::BowTorpedo, 2)]);
        let men = crew.members_in(Compartment::BowTorpedo);
        crew.wound(men[0], 10.5);
        assert_eq!(hp(&crew, men[0]), -0.5);
        // 0.25 × 0.1 × 200 = 5 hits, all to the second man.
        crew.hit_by_damage(Compartment::BowTorpedo, 0.25, |_| 0.99);
        assert_eq!((hp(&crew, men[0]), hp(&crew, men[1])), (-0.5, 5.0));
        // A wrecked gun position (200 hits) kills its crew and stops there.
        let mut crew = hit_crew(&[(Compartment::DeckGun, 3)]);
        assert_eq!(crew.hit_by_damage(Compartment::DeckGun, 1.0, |_| 0.5), 3);
        assert!(crew.members.iter().all(|m| m.health == Health::Dead));
    }

    /// The damage-control team's men, every one of them, share the hits of the room they
    /// work in at the enclosed exposure: with its men inside the pressure hull, on their own
    /// outside it.
    #[test]
    fn damage_control_men_share_their_rooms_hits() {
        let mut crew = hit_crew(&[
            (Compartment::BowTorpedo, 2),
            (Compartment::Bridge, 2),
            (Compartment::DamageControl, 3),
        ]);
        let team = crew.members_in(Compartment::DamageControl);
        let room = crew.members_in(Compartment::BowTorpedo);
        // Elsewhere the team is not hit.
        crew.hit_by_damage(Compartment::BowTorpedo, 1.0, |_| 0.99);
        assert!(team.iter().all(|&m| hp(&crew, m) == 10.0));
        let mut crew = hit_crew(&[
            (Compartment::BowTorpedo, 2),
            (Compartment::Bridge, 2),
            (Compartment::DamageControl, 3),
        ]);
        crew.set_team_at(Some(Compartment::BowTorpedo));
        // A room wrecked from whole: 20 hits over its two men and the team's three.
        assert_eq!(
            crew.hit_by_damage(Compartment::BowTorpedo, 1.0, |_| 0.99),
            5
        );
        assert!(room.iter().chain(&team).all(|&m| hp(&crew, m) == 6.0));
        // On the bridge (0.5) the team's men take their own 0.1: 0.2 × 0.1 × 200 = 4.
        crew.set_team_at(Some(Compartment::Bridge));
        let bridge = crew.members_in(Compartment::Bridge);
        crew.hit_by_damage(Compartment::Bridge, 0.2, |_| 0.99);
        assert!(bridge.iter().all(|&m| hp(&crew, m) == 0.0));
        let lost: f64 = team.iter().map(|&m| 6.0 - hp(&crew, m)).sum();
        assert_eq!(lost, 4.0);
    }

    /// The rooms' hit points are the boat's zones' (the per-room count of the hits).
    #[test]
    fn the_rooms_hit_points_follow_the_zones() {
        let mut rooms = BOAT_COMPARTMENTS;
        rooms[7].hit_points = 450.0;
        let mut outer = OUTER_ZONES.map(Some);
        outer[2] = None;
        let points = room_hit_points_of(&rooms, &outer);
        assert_eq!(points[Compartment::BowTorpedo.id()], 450.0);
        assert_eq!(points[Compartment::Bridge.id()], 200.0);
        assert_eq!(points[Compartment::Flak.id()], 0.0);
        assert_eq!(points[Compartment::DamageControl.id()], 0.0);
        let mut crew = hit_crew(&[(Compartment::BowTorpedo, 1)]);
        crew.set_room_hit_points(points);
        // 0.1 × 0.1 × 450 = 4.5 hits: four and the half drawn.
        crew.hit_by_damage(Compartment::BowTorpedo, 0.1, |_| 0.25);
        assert_eq!(crew.members[0].hit_points, 5.0);
    }

    /// A hit by one of the boat's torpedoes changes every man's morale by the rank's
    /// `TorpedoHit`, a dud does not.
    #[test]
    fn a_torpedo_hit_raises_morale_by_the_datas_torpedo_hit() {
        use crate::event::{SimEvent, SimEventKind};
        let mut crew = hit_crew(&[(Compartment::RadioRoom, 2)]);
        for m in &mut crew.members {
            m.morale = 0.5;
        }
        let env = model::Env {
            surfaced: true,
            rough: false,
            guns_rough: false,
            reloading: [false; 2],
            fatigue_held: false,
            station_damage: [0.0; COMPARTMENTS],
        };
        let at = |kind| SimEvent {
            tick: crate::time::Tick(0),
            kind,
        };
        let me = crate::state::UnitId(0);
        let events = [
            at(SimEventKind::TorpedoFired {
                shooter: me,
                torpedo: crate::state::UnitId(5),
                tube: 0,
                aimed: None,
            }),
            at(SimEventKind::TorpedoFired {
                shooter: me,
                torpedo: crate::state::UnitId(6),
                tube: 1,
                aimed: None,
            }),
            at(SimEventKind::TorpedoHit {
                torpedo: crate::state::UnitId(5),
                target: crate::state::UnitId(7),
                position: glam::DVec3::ZERO,
            }),
            at(SimEventKind::TorpedoDud {
                torpedo: crate::state::UnitId(6),
                target: crate::state::UnitId(7),
            }),
        ];
        crew.tick(&env, me, &events);
        assert!(crew.members.iter().all(|m| (m.morale - 0.55).abs() < 1e-12));
    }

    /// The decorations' hit points are the man's ceiling in the bunks: a whole man keeps
    /// them, a hurt one heals up to them, not to the rank's `Hp`.
    #[test]
    fn medal_hit_points_survive_a_bunk_watch() {
        let mut crew = hit_crew(&[(Compartment::BowQuarters, 2)]);
        for m in &mut crew.members {
            m.hp_bonus = 10.0;
        }
        crew.members[0].hit_points = 20.0;
        crew.members[1].hit_points = 15.0;
        let env = model::Env {
            surfaced: true,
            rough: false,
            guns_rough: false,
            reloading: [false; 2],
            fatigue_held: false,
            station_damage: [0.0; COMPARTMENTS],
        };
        // Ten minutes in the bunks: +2 for the hurt man.
        for _ in 0..(600 * crate::time::TICKS_PER_SECOND) {
            crew.tick(&env, crate::state::UnitId(0), &[]);
        }
        assert_eq!(crew.members[0].hit_points, 20.0);
        assert!((crew.members[1].hit_points - 17.0).abs() < 1e-6);
        assert_eq!(crew.members[0].max_hit_points(&crew.rules.rank(0)), 20.0);
    }

    /// Wounded men outside the quarters go to free bunks, a quarters with a medic first;
    /// a destroyed quarters is passed over and with no bunk free they stay.
    #[test]
    fn the_wounded_move_to_free_bunks() {
        let mut crew = hit_crew(&[
            (Compartment::DieselEngines, 3),
            (Compartment::SternQuarters, 1),
            (Compartment::DamageControl, 1),
        ]);
        let diesel = crew.members_in(Compartment::DieselEngines);
        let team = crew.members_in(Compartment::DamageControl)[0];
        let medic = crew.members_in(Compartment::SternQuarters)[0];
        let m = &mut crew.members[usize::from(medic)];
        m.crew_type = CrewType::PettyOfficer;
        m.add_qualification(Qualification::Medic);
        crew.wound(diesel[0], 10.0);
        crew.wound(team, 10.0);
        crew.wound(diesel[2], 11.0);
        assert_eq!(crew.wounded_to_bunks(&[]), 2);
        for k in [diesel[0], team] {
            assert_eq!(
                crew.members[usize::from(k)].compartment,
                Some(Compartment::SternQuarters)
            );
        }
        // The healthy and the dead stay.
        assert_eq!(
            crew.members[usize::from(diesel[1])].compartment,
            Some(Compartment::DieselEngines)
        );
        assert_eq!(
            crew.members[usize::from(diesel[2])].compartment,
            Some(Compartment::DieselEngines)
        );
        // The stern quarters destroyed: the bow's.
        crew.wound(diesel[1], 10.0);
        assert_eq!(crew.wounded_to_bunks(&[Compartment::SternQuarters]), 1);
        assert_eq!(
            crew.members[usize::from(diesel[1])].compartment,
            Some(Compartment::BowQuarters)
        );
        // A wounded officer at his post keeps it (the helm's orders stay his).
        let mut crew = hit_crew(&[(Compartment::CommandRoom, 2)]);
        let room = crew.members_in(Compartment::CommandRoom);
        let ce = &mut crew.members[usize::from(room[0])];
        ce.crew_type = CrewType::Officer;
        ce.post = 3;
        crew.wound(room[0], 10.0);
        crew.wound(room[1], 10.0);
        assert_eq!(crew.wounded_to_bunks(&[]), 1);
        assert_eq!(
            crew.members[usize::from(room[0])].compartment,
            Some(Compartment::CommandRoom)
        );
        assert!(crew.at_post(Post::Helm));
        // No free bunk: he stays.
        let mut crew = hit_crew(&[(Compartment::Bridge, 1)]);
        let m = crew.members_in(Compartment::Bridge)[0];
        crew.wound(m, 10.0);
        assert_eq!(
            crew.wounded_to_bunks(&[Compartment::BowQuarters, Compartment::SternQuarters]),
            0
        );
        assert_eq!(
            crew.members[usize::from(m)].compartment,
            Some(Compartment::Bridge)
        );
    }
}
