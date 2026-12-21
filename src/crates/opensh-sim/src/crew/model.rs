//! The crew model: compartment effect sums and states, crew moves (orders and the manual's
//! automatic moves), fatigue, wound recovery and morale events.

use super::{
    COMPARTMENTS, Compartment, CompartmentStatus, Crew, CrewCommand, CrewRefusal, EfficiencyLevel,
    EfficiencyRow, Health,
};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::SubmarineParams;
use crate::state::{SimState, UnitId};
use crate::time::DT;

/// The most leader seats any compartment has ([`super::data::SEATS`]).
const MAX_SEATS: usize = {
    let mut max = 0;
    let mut i = 0;
    while i < COMPARTMENTS {
        if super::data::SEATS[i] as usize > max {
            max = super::data::SEATS[i] as usize;
        }
        i += 1;
    }
    max
};

/// Seconds per unit of the `[FATIGUE_COEF]` rates: the rates are per 10 minutes. *(the observer,
/// 2026-12-12; consistent with the data: a hard station at 0.05 wears a man out, `FatigueMax`
/// 0.5, in 100 min, a quiet one at 0.01 in 8.3 h.)*
pub const FATIGUE_RATE_SECONDS: f64 = 600.0;

/// Hit points a wounded man regains per 10 minutes in a quarters with a medic
/// (twoteam/crew_spec_two_team.md 8.2 (A)).
pub const WOUND_RECOVERY_HP: f64 = 1.0;

/// Hit points a healthy man regains per 10 minutes in a quarters with a medic, up to his
/// rank's `Hp` (twoteam/crew_spec_two_team.md 8.2 (A)).
pub const HEALTHY_RECOVERY_HP: f64 = 2.0;

/// Douglas (WMO) sea state from which the sea counts as rough for the guns
/// (`guns::GUN_SEA_LIMIT`). *(guess: the menu says "rough waters"; WMO 4 = rough,
/// significant height 2.5 m and more.)*
pub const ROUGH_SEA_STATE: f64 = 4.0;

/// Wind (m/s) above which a surfaced boat's stations take the `BadWeather` fatigue
/// (twoteam/crew_spec_two_team.md 4.3 (A): the wind speed in m/s, strictly above 6; 6 itself
/// is calm). Submerged the term always applies (*reference*).
pub const BAD_WEATHER_WIND: f64 = 6.0;

/// A station's men gain no fatigue while its damage share plus its `RegularFactor<c><k>`
/// is above this (*reference*; the data carries the factor, not the limit).
pub const FATIGUE_DAMAGE_LIMIT: f64 = 0.5;

/// What the crew needs to know about its boat this tick.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Env {
    /// On the surface.
    pub surfaced: bool,
    /// The wind is above [`BAD_WEATHER_WIND`] (surfaced, the `BadWeather` fatigue; submerged
    /// the term applies whatever the wind).
    pub rough: bool,
    /// Too rough to man the guns (`guns::guns_too_rough`: the boat's storm limit).
    pub guns_rough: bool,
    /// A bow / stern tube is being reloaded.
    pub reloading: [bool; 2],
    /// Fatigue is held (`CrewState::fatigue_held`).
    pub fatigue_held: bool,
    /// Each station's damage share 0..1 by compartment id
    /// (`damage::repair::station_damage`): the fatigue's damage limit
    /// ([`FATIGUE_DAMAGE_LIMIT`]).
    pub station_damage: [f64; COMPARTMENTS],
}

impl Env {
    /// Reads the boat's state.
    pub fn of(state: &SimState, unit: UnitId) -> Self {
        let surfaced = state
            .bodies
            .get(unit.index())
            .is_none_or(SubmarineParams::surfaced);
        let mut reloading = [false; 2];
        for t in state.weapons.tubes(unit) {
            if t.reload_seconds > 0.0 {
                reloading[usize::from(t.stern)] = true;
            }
        }
        Self {
            surfaced,
            rough: crate::weather::wind_speed(state).is_some_and(|w| w > BAD_WEATHER_WIND),
            guns_rough: crate::guns::guns_too_rough(state, unit),
            reloading,
            fatigue_held: state.crew.fatigue_held,
            station_damage: crate::damage::repair::station_damage(state, unit),
        }
    }
}

/// A man's fatigue ceiling: his rank's `FatigueMax` × (1 − the Wound Badge's share), at least
/// the rank's `FatigueMin`.
pub fn fatigue_ceiling(rank: &super::RankParams, m: &super::CrewMember) -> f64 {
    (rank.fatigue_max * (1.0 - m.fatigue_ceiling_cut)).max(rank.fatigue_min)
}

/// The state of an effect sum against a row's thresholds.
pub fn level(effect: f64, row: Option<EfficiencyRow>) -> EfficiencyLevel {
    let Some(row) = row else {
        return if effect > 0.0 {
            EfficiencyLevel::Normal
        } else {
            EfficiencyLevel::None
        };
    };
    let [a, b, c] = row.intervals;
    if effect <= 0.0 || effect < a {
        EfficiencyLevel::None
    } else if effect < b {
        EfficiencyLevel::Minimal
    } else if effect < c {
        EfficiencyLevel::Normal
    } else {
        EfficiencyLevel::High
    }
}

impl Crew {
    /// Recounts the men per compartment (no effect sums).
    pub(super) fn recount(&mut self) {
        let mut men = [0u32; COMPARTMENTS];
        for m in &self.members {
            if let Some(c) = m.compartment {
                men[c.id()] += 1;
            }
        }
        for (s, n) in self.status.iter_mut().zip(men) {
            s.men = n;
        }
    }

    /// Sets the rooms that are fully flooded or wrecked (`damage::ruined_rooms`): their
    /// efficiency is zero until they are fit again. Recomputes when the set changes.
    pub(crate) fn set_ruined(&mut self, rooms: &[Compartment]) {
        let mut now = [false; COMPARTMENTS];
        for c in rooms {
            now[c.id()] = true;
        }
        if now != self.ruined {
            self.ruined = now;
            self.recompute();
        }
    }

    /// Recomputes men, effect sums and states of every compartment.
    pub(super) fn recompute(&mut self) {
        let mut status = [CompartmentStatus::default(); COMPARTMENTS];
        // One pass over the men: the sums in roster order, the living men and each room's
        // leader seats ([`Self::seat_holders`]: its first living officers in roster order).
        let mut living = [0u32; COMPARTMENTS];
        let mut seats = [[0usize; MAX_SEATS]; COMPARTMENTS];
        let mut seated = [0usize; COMPARTMENTS];
        for (i, m) in self.members.iter().enumerate() {
            if let Some(c) = m.compartment {
                let s = &mut status[c.id()];
                s.men += 1;
                s.effect += self.effect(m, c);
                if m.alive() {
                    living[c.id()] += 1;
                    let n = &mut seated[c.id()];
                    if m.crew_type == super::CrewType::Officer
                        && *n < super::data::SEATS[c.id()] as usize
                    {
                        seats[c.id()][*n] = i;
                        *n += 1;
                    }
                }
            }
        }
        // The bridge's leader seat counts for the deck gun and the flak too: its holder's
        // worth is added there in full (twoteam/crew_spec_two_team.md 2.2 (A); it is the
        // observed bars' 0.84 of a stock watch officer at morale 0.8).
        let bridge = &seats[Compartment::Bridge.id()][..seated[Compartment::Bridge.id()]];
        for c in [Compartment::DeckGun, Compartment::Flak] {
            if self.layout.has(c) {
                status[c.id()].effect += bridge
                    .iter()
                    .map(|&i| self.worth(&self.members[i]))
                    .sum::<f64>();
            }
        }
        // A qualified officer in a leader seat multiplies the room's sum by his `QualEffect`;
        // one multiplier only, the best above 1 (3.3 (A)).
        for c in Compartment::ALL {
            let at = if c.is_gun() { Compartment::Bridge } else { c };
            let mut held = seats[at.id()];
            status[c.id()].effect *= self.multiplier_of(c, &mut held[..seated[at.id()]]);
        }
        for c in Compartment::ALL {
            let living = living[c.id()];
            let s = &mut status[c.id()];
            // A fully flooded or wrecked room has zero efficiency (twoteam/
            // behaviour_spec_two_team.md 1.4 (A)): its level reads None whatever men stand
            // in it. The effect sum stays (nobody works in such a room:
            // `damage::repair::WRECKED_ROOM`, `INACCESSIBLE_FLOODING`).
            if self.ruined[c.id()] {
                s.level = EfficiencyLevel::None;
                continue;
            }
            // A gun works only with a man at its own places (the observer, 2026-12-13,
            // confirmed in play: the officer's share alone fills the bar, not the gun).
            s.level = if c.is_gun() && living == 0 {
                EfficiencyLevel::None
            } else {
                level(s.effect, self.row(c))
            };
        }
        self.status = status;
    }

    /// The men in a compartment's leader seats (indices into the members): its first
    /// living officers in roster order, as many as it has seats ([`super::data::SEATS`]);
    /// the deck gun's and the flak's are the bridge's (twoteam/crew_spec_two_team.md 2.2, 3.3
    /// (A); only officers take the seats, one man to a seat: any further officer stands in
    /// a place at his plain worth).
    pub fn seat_holders(&self, c: Compartment) -> Vec<usize> {
        let at = if c.is_gun() { Compartment::Bridge } else { c };
        self.members
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                m.compartment == Some(at) && m.alive() && m.crew_type == super::CrewType::Officer
            })
            .map(|(i, _)| i)
            .take(super::data::SEATS[at.id()] as usize)
            .collect()
    }

    /// The multiplier of a compartment's sum: the seats are checked from the highest rank
    /// down and the first healthy seat holder holding the station's qualification whose
    /// `QualEffect` is above 1 decides (the bridge seat: watchman, gunner or flak gunner;
    /// the deck gun: gunner; the flak: flak gunner), else 1. Only officers hold seats
    /// ([`Self::seat_holders`]); a petty officer or seaman is never in one
    /// (twoteam/crew_spec_two_team.md 2.3, 3.3 (A)).
    pub fn seat_multiplier(&self, c: Compartment) -> f64 {
        let mut holders = self.seat_holders(c);
        self.multiplier_of(c, &mut holders)
    }

    /// [`Self::seat_multiplier`] of `c` with its seat holders given (member indices in
    /// roster order; sorted here by rank, highest first, ties in roster order).
    fn multiplier_of(&self, c: Compartment, holders: &mut [usize]) -> f64 {
        use super::Qualification as Q;
        let wanted: &[Q] = match c {
            Compartment::Bridge => &[Q::Watch, Q::Gunner, Q::FlakGunner],
            Compartment::DeckGun => &[Q::Gunner],
            Compartment::Flak => &[Q::FlakGunner],
            _ => &[],
        };
        let qualified = |m: &super::CrewMember| {
            if wanted.is_empty() {
                m.has(c.qualification())
            } else {
                wanted.iter().any(|q| m.has(*q))
            }
        };
        holders.sort_by_key(|&i| std::cmp::Reverse(self.members[i].grade));
        holders
            .iter()
            .map(|&i| &self.members[i])
            .filter(|m| m.health == Health::Healthy && qualified(m))
            .map(|m| self.rules.rank(m.grade).qual_effect)
            .find(|&q| q > 1.0)
            .unwrap_or(1.0)
    }

    /// The places of flak mount `k` (0-based, in fitted order): one each for the first two,
    /// two for each further one (twoteam/crew_spec_two_team.md 2.4 (A): the flak's places
    /// "1, +1, +2 each further").
    pub fn flak_mount_places(k: usize) -> u32 {
        if k < 2 { 1 } else { 2 }
    }

    /// The level of each of `mounts` flak mounts (twoteam/crew_spec_two_team.md 3.5 (A)):
    /// from its own men only, without the bridge officer, against the row of its places
    /// ([`Crew::flak_mount_places`]); the men at the flak fill the mounts in roster order.
    /// A mount without a man is at None, whatever the station's bar (which counts every
    /// mount's men and the bridge officer).
    pub fn flak_mount_levels(&self, mounts: usize) -> Vec<EfficiencyLevel> {
        let ruined = self.ruined[Compartment::Flak.id()];
        let men = self.members_in(Compartment::Flak);
        let mut next = men.iter();
        (0..mounts)
            .map(|k| {
                let places = Self::flak_mount_places(k);
                let sum: f64 = next
                    .by_ref()
                    .take(places as usize)
                    .map(|&i| self.effect(&self.members[usize::from(i)], Compartment::Flak))
                    .sum();
                if ruined {
                    EfficiencyLevel::None
                } else {
                    level(sum, self.rules.row(places))
                }
            })
            .collect()
    }

    /// Sets the places of the deck casing and the flak from the boat's fit
    /// (`guns::fitted::gun_places`); men beyond a station's new places go to the quarters.
    pub fn set_gun_places(&mut self, deck: u32, flak: u32) {
        for (c, n) in [(Compartment::DeckGun, deck), (Compartment::Flak, flak)] {
            let listed = self.layout.capacity[c.id()] > 0 || self.layout.labels.contains(&c);
            self.layout.capacity[c.id()] = n;
            self.layout.labels.retain(|&l| l != c);
            if listed && n == 0 {
                self.layout.labels.push(c);
            }
            let mut over = self.members_in(c).len().saturating_sub(n as usize);
            for k in (0..self.members.len()).rev() {
                if over == 0 {
                    break;
                }
                if self.members[k].compartment == Some(c) {
                    self.members[k].compartment = None;
                    self.recount();
                    let to = self.free_quarters().unwrap_or(Compartment::BowQuarters);
                    self.members[k].compartment = Some(to);
                    over -= 1;
                }
            }
        }
        self.recount();
        self.recompute();
    }

    /// A quarters with a free slot (bow first).
    pub(super) fn free_quarters(&self) -> Option<Compartment> {
        [Compartment::BowQuarters, Compartment::SternQuarters]
            .into_iter()
            .find(|q| self.free(*q) > 0)
    }

    /// A living man at the deck gun or the flak.
    fn guns_living(&self) -> bool {
        self.members.iter().any(|m| {
            m.alive()
                && matches!(
                    m.compartment,
                    Some(Compartment::DeckGun | Compartment::Flak)
                )
        })
    }

    fn living_in(&self, c: Compartment) -> u32 {
        self.members
            .iter()
            .filter(|m| m.alive() && m.compartment == Some(c))
            .count() as u32
    }

    /// Moves a man into `c`. A healthy man moved into a station from elsewhere gains that
    /// station's first `RegularFactor<c>0` of fatigue once, up to his ceiling
    /// ([`fatigue_ceiling`]; *reference*); a man put where he already is gains nothing, nor
    /// does one going to the quarters, a wounded man or a holder of the German Cross or
    /// the Knight's Cross.
    pub(super) fn put(&mut self, member: u16, c: Compartment) {
        if let Some(m) = self.members.get_mut(usize::from(member)) {
            let moved = m.compartment != Some(c);
            m.compartment = Some(c);
            if moved && !c.is_quarters() && m.health == Health::Healthy && !m.fatigue_immune {
                let rank = self.rules.rank(m.grade);
                let gain = self.rules.fatigue[c.id()].regular(0).max(0.0);
                m.fatigue = m
                    .fatigue
                    .max((m.fatigue + gain).min(fatigue_ceiling(&rank, m)));
            }
        }
        // Bridge and guns can be manned together by hand: a watch put on the bridge while
        // the guns are manned is not the "guns just manned" move (it would send it below).
        if c == Compartment::Bridge && self.guns_living() {
            self.guns_manned = true;
        }
        self.recompute();
    }

    /// The best healthy man in a source compartment for `to`: qualified first, then the
    /// larger effect, the lower fatigue, the lower index.
    fn best_for(&self, to: Compartment, from: impl Fn(Compartment) -> bool) -> Option<u16> {
        self.best_man(to, from, false)
    }

    /// As [`Self::best_for`]; `keep_leader` leaves the bridge officer where he is.
    pub(super) fn best_man(
        &self,
        to: Compartment,
        from: impl Fn(Compartment) -> bool,
        keep_leader: bool,
    ) -> Option<u16> {
        self.members
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                m.health == Health::Healthy
                    && m.compartment.is_some_and(&from)
                    && !(keep_leader && super::arrange::is_leader(m))
            })
            .map(|(i, m)| (i, m.has(to.qualification()), self.effect(m, to), m.fatigue))
            .max_by(|a, b| {
                a.1.cmp(&b.1)
                    .then(a.2.total_cmp(&b.2))
                    .then(b.3.total_cmp(&a.3))
                    .then(b.0.cmp(&a.0))
            })
            .map(|(i, ..)| i as u16)
    }

    /// The best healthy man below the officers in the quarters for `to` (as [`Self::best_for`]).
    fn best_rating_for(&self, to: Compartment) -> Option<u16> {
        self.members
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                m.health == Health::Healthy
                    && m.crew_type != super::CrewType::Officer
                    && m.compartment.is_some_and(Compartment::is_quarters)
            })
            .map(|(i, m)| (i, m.has(to.qualification()), self.effect(m, to), m.fatigue))
            .max_by(|a, b| {
                a.1.cmp(&b.1)
                    .then(a.2.total_cmp(&b.2))
                    .then(b.3.total_cmp(&a.3))
                    .then(b.0.cmp(&a.0))
            })
            .map(|(i, ..)| i as u16)
    }

    /// Mans the damage-control team: every place (an officer and ten men, the observer,
    /// 2026-12-13), the best men first from the quarters, then from the bridge watch (its
    /// officer stays) and the gun crews: surfaced and dived alike (dived the deck men are
    /// in the quarters already). Filling only to Normal left the surfaced team at 3-4 men
    /// in stock and GWX (the deck crews held the rest).
    fn fill_team(&mut self) -> Result<(), CrewRefusal> {
        let to = Compartment::DamageControl;
        let mut moved = 0;
        while self.free(to) > 0 {
            let next = self.best_for(to, Compartment::is_quarters).or_else(|| {
                self.members
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| {
                        m.health == Health::Healthy
                            && m.compartment.is_some_and(Compartment::is_outside)
                            && !(m.compartment == Some(Compartment::Bridge)
                                && m.crew_type == super::CrewType::Officer)
                    })
                    .max_by(|a, b| {
                        let e = |m| self.effect(m, to);
                        e(a.1).total_cmp(&e(b.1)).then(b.0.cmp(&a.0))
                    })
                    .map(|(i, _)| i as u16)
            });
            let Some(i) = next else {
                break;
            };
            self.put(i, to);
            moved += 1;
        }
        if moved == 0 && self.status(to).men == 0 {
            return Err(CrewRefusal::NoCrewAvailable);
        }
        Ok(())
    }

    /// A deck station can be manned: the boat has it, surfaced, a gun not in rough water.
    fn check_station(&self, c: Compartment, env: &Env) -> Result<(), CrewRefusal> {
        if !self.layout.has(c) {
            return Err(CrewRefusal::NotAccessible);
        }
        if !env.surfaced {
            return Err(CrewRefusal::Submerged);
        }
        if c.is_gun() && env.guns_rough {
            return Err(CrewRefusal::RoughWater);
        }
        Ok(())
    }

    /// Moves men from the sources into `to` until it works at Normal or is full; returns
    /// how many moved.
    fn fill(&mut self, to: Compartment, from: impl Fn(Compartment) -> bool + Copy) -> u32 {
        let mut moved = 0;
        while self.status(to).level < EfficiencyLevel::Normal && self.free(to) > 0 {
            let Some(i) = self.best_for(to, from) else {
                break;
            };
            self.put(i, to);
            moved += 1;
        }
        moved
    }

    /// Sends men to the quarters (bow first); `force` puts them in the bow quarters even
    /// when full (men who cannot stay where they are).
    fn send_below(&mut self, members: &[u16], force: bool) -> Result<(), CrewRefusal> {
        for &i in members {
            match self.free_quarters() {
                Some(q) => self.put(i, q),
                None if force => self.put(i, Compartment::BowQuarters),
                None => return Err(CrewRefusal::QuartersFull),
            }
        }
        Ok(())
    }

    fn check_destination(&self, to: Compartment, env: &Env) -> Result<(), CrewRefusal> {
        if !self.layout.has(to) {
            return Err(CrewRefusal::NotAccessible);
        }
        if to.is_outside() && !env.surfaced {
            return Err(CrewRefusal::Submerged);
        }
        if to.is_gun() && env.guns_rough {
            return Err(CrewRefusal::RoughWater);
        }
        if self.free(to) == 0 {
            return Err(if to.is_quarters() {
                CrewRefusal::QuartersFull
            } else {
                CrewRefusal::CompartmentFull
            });
        }
        Ok(())
    }

    /// Carries out a crew order.
    pub fn command(&mut self, command: CrewCommand, env: &Env) -> Result<(), CrewRefusal> {
        match command {
            CrewCommand::Man(c) => self.man(c, env),
            CrewCommand::Station(c) if c.is_outside() => self.man_outside(c, env),
            CrewCommand::Station(c) => self.command(CrewCommand::Man(c), env),
            CrewCommand::ToQuarters(c) => {
                if c.is_quarters() {
                    return Err(CrewRefusal::AlreadyInQuarters);
                }
                if !self.layout.has(c) {
                    return Err(CrewRefusal::NotAccessible);
                }
                let men: Vec<u16> = self
                    .members_in(c)
                    .into_iter()
                    .filter(|&i| self.members[usize::from(i)].alive())
                    .collect();
                if men.is_empty() {
                    return Err(CrewRefusal::NoCrewAvailable);
                }
                self.send_below(&men, false)
            }
            CrewCommand::MoveCompartment { from, to } => self.move_compartment(from, to, env),
            CrewCommand::MoveMember { member, to } => {
                let Some(m) = self.members.get(usize::from(member)) else {
                    return Err(CrewRefusal::NotAccessible);
                };
                // The team takes no dead or wounded men (strings 409 / 410).
                if to == Compartment::DamageControl && m.compartment.is_some() {
                    match m.health {
                        Health::Dead => return Err(CrewRefusal::DeadToRepairTeam),
                        Health::Wounded => return Err(CrewRefusal::WoundedToRepairTeam),
                        Health::Healthy => {}
                    }
                }
                if !m.alive() || m.compartment.is_none() {
                    return Err(CrewRefusal::NotAccessible);
                }
                if m.compartment == Some(to) {
                    return Err(CrewRefusal::SameCompartment);
                }
                self.check_destination(to, env)?;
                self.put(member, to);
                Ok(())
            }
            CrewCommand::BuryDead => {
                if !env.surfaced {
                    return Err(CrewRefusal::BuryWhileSubmerged);
                }
                for m in &mut self.members {
                    if !m.alive() {
                        m.compartment = None;
                    }
                }
                self.recompute();
                Ok(())
            }
            CrewCommand::Arrange(a) => {
                self.arrange(a, env, &[]);
                Ok(())
            }
            // Handled by `crew::apply_command` (damage control); nothing to do on the crew.
            CrewCommand::Repair(_) => Ok(()),
        }
    }

    /// [`CrewCommand::Man`]: men to compartment `c` (a step of [`Self::command`]).
    fn man(&mut self, c: Compartment, env: &Env) -> Result<(), CrewRefusal> {
        if c.is_quarters() {
            return Err(CrewRefusal::AlreadyInQuarters);
        }
        // A gun station already fully manned (the crew config's men at the guns,
        // the gun page's "man the gun"): done, not "Compartment full!" (kept for
        // other rooms).
        if c.is_gun()
            && self.layout.has(c)
            && self.free(c) == 0
            && self.living_in(c) > 0
            && (!c.is_outside() || env.surfaced)
        {
            return Ok(());
        }
        // The order "man the deck gun / flak" in a sea above the boat's limit: the
        // gunner's own refusal (strings 712 / 713), not the crew page's (404).
        if c.is_gun() && env.guns_rough && env.surfaced && self.layout.has(c) {
            return Err(if c == Compartment::DeckGun {
                CrewRefusal::DeckGunRoughSea
            } else {
                CrewRefusal::FlakRoughSea
            });
        }
        self.check_destination(c, env)?;
        if c == Compartment::DamageControl {
            return self.fill_team();
        }
        if self.fill(c, Compartment::is_quarters) == 0
            && self.status(c).level < EfficiencyLevel::Normal
        {
            return Err(CrewRefusal::NoCrewAvailable);
        }
        Ok(())
    }

    /// [`CrewCommand::Station`] for a station outside the hull (a step of [`Self::command`]).
    fn man_outside(&mut self, c: Compartment, env: &Env) -> Result<(), CrewRefusal> {
        self.check_station(c, env)?;
        // The other deck stations' men go below: the watch for a gun (its officer
        // stays and leads), the gun crews for the bridge.
        let others: Vec<u16> = if c == Compartment::Bridge {
            [Compartment::DeckGun, Compartment::Flak]
                .into_iter()
                .flat_map(|g| self.members_in(g))
                .filter(|&i| self.members[usize::from(i)].alive())
                .collect()
        } else {
            self.members_in(Compartment::Bridge)
                .into_iter()
                .filter(|&i| {
                    let m = &self.members[usize::from(i)];
                    m.alive() && m.crew_type != super::CrewType::Officer
                })
                .collect()
        };
        self.send_below(&others, true)?;
        let mut moved = 0;
        while self.free(c) > 0 {
            let Some(i) = self.best_rating_for(c) else {
                break;
            };
            self.put(i, c);
            moved += 1;
        }
        if moved == 0 && self.living_in(c) == 0 {
            return Err(CrewRefusal::NoCrewAvailable);
        }
        Ok(())
    }

    /// [`CrewCommand::MoveCompartment`] (a step of [`Self::command`]).
    fn move_compartment(
        &mut self,
        from: Compartment,
        to: Compartment,
        env: &Env,
    ) -> Result<(), CrewRefusal> {
        if from == to {
            return Err(CrewRefusal::SameCompartment);
        }
        if !self.layout.has(from) {
            return Err(CrewRefusal::NotAccessible);
        }
        self.check_destination(to, env)?;
        if to.is_quarters() {
            let men: Vec<u16> = self
                .members_in(from)
                .into_iter()
                .filter(|&i| self.members[usize::from(i)].alive())
                .collect();
            for i in men {
                if self.free(to) == 0 {
                    return Err(CrewRefusal::QuartersFull);
                }
                self.put(i, to);
            }
            return Ok(());
        }
        if self.fill(to, |c| c == from) == 0 {
            return Err(CrewRefusal::NoCrewAvailable);
        }
        Ok(())
    }

    /// The boat went below (or starts submerged): the engine crew moves from the diesel to
    /// the electric room (manual), the bridge and gun crews go to the quarters (menu: no
    /// crew outside when submerged).
    fn on_dive(&mut self) {
        self.engine_moved.clear();
        for i in self.members_in(Compartment::DieselEngines) {
            if self.free(Compartment::ElectricEngines) == 0 {
                break;
            }
            if self.members[usize::from(i)].alive() {
                self.put(i, Compartment::ElectricEngines);
                self.engine_moved.push(i);
            }
        }
        let outside: Vec<u16> = [Compartment::Bridge, Compartment::DeckGun, Compartment::Flak]
            .into_iter()
            .flat_map(|c| self.members_in(c))
            .collect();
        let _ = self.send_below(&outside, true);
        self.watch_below.clear();
        self.guns_manned = false;
    }

    /// The boat surfaced: the men moved to the electric room go back to the diesels
    /// *(guess: the manual names the dive move only; without the return the diesels would
    /// stay unmanned)*, and if the bridge is empty the watch officer goes up to it first,
    /// then a watch from the quarters (manual), in every data set.
    fn on_surface(&mut self) {
        for i in std::mem::take(&mut self.engine_moved) {
            let m = &self.members[usize::from(i)];
            if m.alive()
                && m.compartment == Some(Compartment::ElectricEngines)
                && self.free(Compartment::DieselEngines) > 0
            {
                self.put(i, Compartment::DieselEngines);
            }
        }
        if self.status(Compartment::Bridge).men == 0 && self.layout.has(Compartment::Bridge) {
            // The watch officer goes back up to his post first (the dive sent him below
            // with the watch; without this the watch the quarters send up could leave him
            // there and his portrait dark).
            let post = super::Post::Watch.index();
            let officer = self.members.iter().position(|m| {
                m.crew_type == super::CrewType::Officer
                    && Some(m.post) == post
                    && m.health == Health::Healthy
                    && m.compartment.is_some_and(Compartment::is_quarters)
            });
            if let Some(i) = officer.map(|i| i as u16)
                && self.free(Compartment::Bridge) > 0
            {
                self.put(i, Compartment::Bridge);
            }
            self.fill(Compartment::Bridge, Compartment::is_quarters);
        }
    }

    /// One tick: morale events, automatic moves, fatigue and wound recovery.
    pub(super) fn tick(&mut self, env: &Env, unit: UnitId, events: &[SimEvent]) {
        self.morale_events(unit, events);

        match self.surfaced {
            None if !env.surfaced => self.on_dive(),
            Some(was) if was != env.surfaced => {
                if env.surfaced {
                    self.on_surface();
                } else {
                    self.on_dive();
                }
            }
            _ => {}
        }
        self.surfaced = Some(env.surfaced);

        let guns = self.guns_living();
        if env.surfaced && guns && !self.guns_manned {
            // Manual: when the guns are used the watch goes to the quarters; the officer
            // stays and leads the guns (observed: the bridge with only its officer while
            // the casing is manned; the observer, 2026-12-13).
            let watch: Vec<u16> = self
                .members_in(Compartment::Bridge)
                .into_iter()
                .filter(|&i| {
                    let m = &self.members[usize::from(i)];
                    m.alive() && m.crew_type != super::CrewType::Officer
                })
                .collect();
            let mut below = Vec::new();
            for i in watch {
                if self.send_below(&[i], false).is_err() {
                    break;
                }
                below.push(i);
            }
            self.watch_below = below;
        } else if env.surfaced && !guns && self.guns_manned {
            // Manual: when the gun crew is sent below the watch returns.
            for i in std::mem::take(&mut self.watch_below) {
                let m = &self.members[usize::from(i)];
                if m.health == Health::Healthy
                    && m.compartment.is_some_and(Compartment::is_quarters)
                    && self.free(Compartment::Bridge) > 0
                {
                    self.put(i, Compartment::Bridge);
                }
            }
            if self.status(Compartment::Bridge).men == 0 {
                self.fill(Compartment::Bridge, Compartment::is_quarters);
            }
        }
        self.guns_manned = guns;

        self.fatigue(env);
        self.recompute();
    }

    /// Fatigue, rest and healing per man (rates per 10 minutes, [`FATIGUE_RATE_SECONDS`];
    /// `k` = 0 surfaced, 1 submerged; twoteam/crew_spec_two_team.md 4.3, 4.4, 5.2, 8.2 (A)):
    /// - in every station but the quarters he tires by `SpecificFactor<c><k>`, whether the
    ///   station works or not, plus `BadWeather<c>` submerged, or surfaced with the wind
    ///   above [`BAD_WEATHER_WIND`] (*reference*); `RegularFactor` is not added per tick
    ///   (a man moved in gains it once, [`Crew::put`]); no gain while the station's damage
    ///   share plus `RegularFactor<c><k>` is above [`FATIGUE_DAMAGE_LIMIT`] (*reference*);
    ///   capped at his ceiling ([`fatigue_ceiling`]) and floored at `FatigueMin`;
    /// - only the quarters rest, in every data set (an idle engine room does not, 4.4 (A)):
    ///   there he recovers `FatigueStep`, and a healthy man regains `MoraleStep` of morale
    ///   up to `MoraleMax`;
    /// - the ceiling of the hit points is the man's own
    ///   ([`super::CrewMember::max_hit_points`]: the rank's `Hp` plus his decorations'
    ///   `HpStep`): in a quarters with a healthy medic (a petty officer or officer holding
    ///   the medic qualification) a wounded man regains [`WOUND_RECOVERY_HP`] and is
    ///   healthy again at that value; a healthy man in a quarters below it gains
    ///   [`HEALTHY_RECOVERY_HP`] up to it, medic or not (8.2 (A));
    /// - a holder of the German Cross or the Knight's Cross has fatigue 0 and morale 1.0
    ///   (5.3 (A)).
    ///
    /// Held fatigue (`Env::fatigue_held`, the compression above `3DRender`) stops the
    /// fatigue only; morale and wounds go on (whether compression stops the morale is not
    /// known, 5.2 (A?)).
    fn fatigue(&mut self, env: &Env) {
        let units = DT / FATIGUE_RATE_SECONDS;
        let k = usize::from(!env.surfaced);
        let medic = [Compartment::BowQuarters, Compartment::SternQuarters].map(|q| {
            self.members.iter().any(|m| {
                m.compartment == Some(q)
                    && m.health == Health::Healthy
                    && m.crew_type != super::CrewType::Sailor
                    && m.has(super::Qualification::Medic)
            })
        });
        let rules = &self.rules;
        for m in &mut self.members {
            let (Some(c), true) = (m.compartment, m.alive()) else {
                continue;
            };
            let rank = rules.rank(m.grade);
            if c.is_quarters() {
                let with_medic = medic[usize::from(c == Compartment::SternQuarters)];
                let ceiling = m.max_hit_points(&rank);
                if with_medic && m.health == Health::Wounded {
                    m.hit_points += WOUND_RECOVERY_HP * units;
                    if m.hit_points >= ceiling {
                        m.hit_points = ceiling;
                        m.health = Health::Healthy;
                    }
                } else if m.health == Health::Healthy && m.hit_points < ceiling {
                    m.hit_points = (m.hit_points + HEALTHY_RECOVERY_HP * units).min(ceiling);
                }
                if m.health == Health::Healthy {
                    let top = rank.morale_max.max(rank.morale_min);
                    if m.morale < top {
                        m.morale = (m.morale + rank.morale_step.max(0.0) * units).min(top);
                    }
                }
            }
            if m.fatigue_immune {
                m.fatigue = 0.0;
                m.morale = 1.0;
                continue;
            }
            // The War Badge's floor: a share above the rank's, found below it, morale is
            // raised to it (5.3 (A)).
            if m.morale_floor_raise > 0.0 {
                m.morale = m.morale.max(rank.morale_min * (1.0 + m.morale_floor_raise));
            }
            if env.fatigue_held {
                continue;
            }
            let rate = if c.is_quarters() {
                // Resting recovers one `FatigueStep` per unit (4.4 (A); the observer,
                // 2026-12-12: seaman ~30 min, petty officer ~50 min, officer ~2 h).
                -rank.fatigue_step.max(0.0)
            } else {
                let rates = rules.fatigue[c.id()];
                if env.station_damage[c.id()] + rates.regular(k) > FATIGUE_DAMAGE_LIMIT {
                    0.0
                } else {
                    let weather = if env.rough || !env.surfaced {
                        rates.bad_weather
                    } else {
                        0.0
                    };
                    rates.specific(k) + weather
                }
            };
            let ceiling = fatigue_ceiling(&rank, m);
            m.fatigue = (m.fatigue + rate * units).clamp(rank.fatigue_min, ceiling);
        }
    }

    /// Morale from the tick's events: a hit by one of the boat's torpedoes (`TorpedoHit`),
    /// a ship it hit sinking (`SunkShips`).
    fn morale_events(&mut self, unit: UnitId, events: &[SimEvent]) {
        for e in events {
            match e.kind {
                SimEventKind::TorpedoFired {
                    shooter, torpedo, ..
                } if shooter == unit => self.torpedoes.push(torpedo),
                SimEventKind::TorpedoHit {
                    torpedo, target, ..
                } if self.torpedoes.contains(&torpedo) => {
                    self.torpedoes.retain(|t| *t != torpedo);
                    if !self.hit.contains(&target) {
                        self.hit.push(target);
                    }
                    self.change_morale(|r| r.torpedo_hit);
                }
                SimEventKind::TorpedoDud { torpedo, .. }
                | SimEventKind::TorpedoRanOut { torpedo } => {
                    self.torpedoes.retain(|t| *t != torpedo);
                }
                SimEventKind::Sunk { unit: sunk } if self.hit.contains(&sunk) => {
                    self.hit.retain(|t| *t != sunk);
                    self.change_morale(|r| r.sunk_ships);
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod surfacing_tests {
    use super::*;
    use crate::crew::{BoatLayout, CrewMember, CrewRules, CrewType, Post, RankParams};

    /// Stock rules (the defaults): a bridge with one place, six seamen and then the watch
    /// officer in the bow quarters, in roster order.
    fn crew() -> Crew {
        let rank = RankParams::default();
        let rules = CrewRules {
            ranks: vec![rank],
            ..CrewRules::default()
        };
        let mut capacity = [6; COMPARTMENTS];
        capacity[Compartment::Bridge.id()] = 1;
        capacity[Compartment::BowQuarters.id()] = 10;
        let layout = BoatLayout {
            type_index: 1,
            label: "test".into(),
            capacity,
            labels: Vec::new(),
        };
        let mut crew = Crew::new(rules, layout, Vec::new());
        for _ in 0..6 {
            let mut m = CrewMember::new("s", CrewType::Sailor, 0, &rank);
            m.compartment = Some(Compartment::BowQuarters);
            crew.members.push(m);
        }
        let mut wo = CrewMember::new("wo", CrewType::Officer, 0, &rank);
        wo.post = Post::Watch.index().unwrap();
        wo.compartment = Some(Compartment::BowQuarters);
        crew.members.push(wo);
        crew.recompute();
        crew
    }

    #[test]
    fn the_watch_officer_reaches_the_bridge_first_on_surfacing() {
        let mut crew = crew();
        let dived = Env::default();
        let up = Env {
            surfaced: true,
            ..Env::default()
        };
        crew.tick(&dived, UnitId(0), &[]);
        assert_eq!(crew.status(Compartment::Bridge).men, 0);
        crew.tick(&up, UnitId(0), &[]);
        // The bridge's one place is his, although six men stand before him on the roster.
        assert_eq!(crew.members_in(Compartment::Bridge), vec![6]);
        // A wounded watch officer stays below: a watch goes up instead.
        let mut crew = self::crew();
        crew.members[6].health = Health::Wounded;
        crew.tick(&dived, UnitId(0), &[]);
        crew.tick(&up, UnitId(0), &[]);
        let up_there = crew.members_in(Compartment::Bridge);
        assert_eq!(up_there.len(), 1);
        assert_ne!(up_there, vec![6]);
    }
}
