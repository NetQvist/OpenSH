//! The crew model: compartment effect sums and states, crew moves (orders and the manual's
//! automatic moves), fatigue, wound recovery and morale events.

use super::{
    COMPARTMENTS, Compartment, CompartmentStatus, Crew, CrewCommand, CrewRefusal, EfficiencyLevel,
    EfficiencyRow, Health,
};
use crate::command::EngineOrder;
use crate::event::{SimEvent, SimEventKind};
use crate::physics::SubmarineParams;
use crate::state::{SimState, UnitId};
use crate::time::DT;

/// Seconds per unit of the `[FATIGUE_COEF]` rates: the rates are per 10 minutes. *(the observer,
/// 2026-12-12; consistent with the data: a hard station at 0.05 wears a man out, `FatigueMax`
/// 0.5, in 100 min, a quiet one at 0.01 in 8.3 h.)*
pub const FATIGUE_RATE_SECONDS: f64 = 600.0;

/// Hit points a wounded man regains per hour in the quarters. *(guess)*
pub const WOUND_RECOVERY_HP_PER_HOUR: f64 = 1.0;

/// Douglas (WMO) sea state from which the sea counts as rough: guns cannot be manned and
/// the `BadWeather` fatigue applies. *(guess: the menu says "rough waters"; WMO 4 = rough,
/// significant height 2.5 m and more.)*
pub const ROUGH_SEA_STATE: f64 = 4.0;

/// Share of the bridge officer's effect the deck stations (deck gun, flak) gain from him:
/// he leads all three top stations (the observer, 2026-12-13: the bridge officer's bonus fills
/// the empty flak's bar about three-quarters and the casing's about a third, and with him
/// one man works the deck gun, confirmed in play). *(Fitted, 0.84: the observer's screenshots
/// of a stock VIIC give 0.76 of the flak's `Interval3` 1.1 and 0.36 of the casing's 4.65,
/// i.e. 0.84 × 1 and 0.84 × 2 — the officer's effect for the casing counted with his
/// `QualEffect` 2, read as a gunnery qualification; the factor's source is not in the data,
/// it may be his morale or fatigue.)*
pub const BRIDGE_OFFICER_SHARE: f64 = 0.84;

/// What the crew needs to know about its boat this tick.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Env {
    /// On the surface.
    pub surfaced: bool,
    /// Engines ordered to turn (telegraph not at stop).
    pub engines_running: bool,
    /// Rough sea (see [`ROUGH_SEA_STATE`]): the `BadWeather` fatigue.
    pub rough: bool,
    /// Too rough to man the guns (`guns::guns_too_rough`: the boat's storm limit).
    pub guns_rough: bool,
    /// A bow / stern tube is being reloaded.
    pub reloading: [bool; 2],
    /// Men in an idle engine room rest (`tuning::CrewTuning::idle_engines_rest`).
    pub idle_engines_rest: bool,
    /// Fatigue is held (`CrewState::fatigue_held`).
    pub fatigue_held: bool,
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
            engines_running: state.physics.helm(unit).telegraph != EngineOrder::Stop,
            rough: state
                .sea
                .douglas_sea_state()
                .is_some_and(|s| s >= ROUGH_SEA_STATE),
            guns_rough: crate::guns::guns_too_rough(state, unit),
            reloading,
            idle_engines_rest: state.tuning.crew.idle_engines_rest,
            fatigue_held: state.crew.fatigue_held,
        }
    }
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

    /// Recomputes men, effect sums and states of every compartment.
    pub(super) fn recompute(&mut self) {
        let mut status = [CompartmentStatus::default(); COMPARTMENTS];
        let mut boost = [0.0f64; COMPARTMENTS];
        for m in &self.members {
            if let Some(c) = m.compartment {
                let s = &mut status[c.id()];
                s.men += 1;
                s.effect += self.effect(m, c);
                if m.alive() {
                    boost[c.id()] = boost[c.id()].max(m.compartment_boost);
                }
            }
        }
        // A decorated man raises his compartment's effect (GWX's Knight's Cross).
        for (s, b) in status.iter_mut().zip(boost) {
            s.effect *= 1.0 + b.max(0.0);
        }
        // The bridge officer leads the deck stations too: his effect (for each station, with
        // its qualification) adds his share there.
        let officer = |c: Compartment| {
            self.members
                .iter()
                .filter(|m| {
                    m.compartment == Some(Compartment::Bridge)
                        && m.crew_type == super::CrewType::Officer
                })
                .map(|m| self.effect(m, c))
                .fold(0.0, f64::max)
        };
        for c in [Compartment::DeckGun, Compartment::Flak] {
            if self.layout.has(c) {
                status[c.id()].effect += BRIDGE_OFFICER_SHARE * officer(c);
            }
        }
        for c in Compartment::ALL {
            let living = self.living_in(c);
            let s = &mut status[c.id()];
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

    fn living_in(&self, c: Compartment) -> u32 {
        self.members
            .iter()
            .filter(|m| m.alive() && m.compartment == Some(c))
            .count() as u32
    }

    pub(super) fn put(&mut self, member: u16, c: Compartment) {
        if let Some(m) = self.members.get_mut(usize::from(member)) {
            m.compartment = Some(c);
        }
        // Bridge and guns can be manned together by hand: a watch put on the bridge while
        // the guns are manned is not the "guns just manned" move (it would send it below).
        if c == Compartment::Bridge
            && self.living_in(Compartment::DeckGun) + self.living_in(Compartment::Flak) > 0
        {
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
            CrewCommand::Man(c) => {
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
            CrewCommand::Station(c) if c.is_outside() => {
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
            CrewCommand::MoveCompartment { from, to } => {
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
    /// stay unmanned)*, and a watch goes up from the quarters if the bridge is empty
    /// (manual).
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

        let guns = self.living_in(Compartment::DeckGun) + self.living_in(Compartment::Flak) > 0;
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

    /// Fatigue per man from `[FATIGUE_COEF]` (rates per [`FATIGUE_RATE_SECONDS`]): the
    /// regular rate of his compartment, plus the specific rate while it works, plus the
    /// bad-weather rate in rough sea when surfaced; in the quarters he recovers one rank
    /// `FatigueStep` per unit (the quarters' specific rate if the rank has no step); `k` = 0 surfaced, 1 submerged. Wounded men in the
    /// quarters regain hit points.
    fn fatigue(&mut self, env: &Env) {
        let units = DT / FATIGUE_RATE_SECONDS;
        let k = usize::from(!env.surfaced);
        let working = |c: Compartment| match c {
            Compartment::Bridge
            | Compartment::RadioRoom
            | Compartment::CommandRoom
            | Compartment::BowQuarters
            | Compartment::SternQuarters => true,
            Compartment::DieselEngines => env.surfaced && env.engines_running,
            Compartment::ElectricEngines => !env.surfaced && env.engines_running,
            Compartment::BowTorpedo => env.reloading[0],
            Compartment::SternTorpedo => env.reloading[1],
            Compartment::DeckGun => self.guns_firing[0],
            Compartment::Flak => self.guns_firing[1],
            Compartment::DamageControl => self.repairing,
        };
        let working: [bool; COMPARTMENTS] = Compartment::ALL.map(working);
        let rules = &self.rules;
        let engines =
            |c: Compartment| matches!(c, Compartment::DieselEngines | Compartment::ElectricEngines);
        for m in &mut self.members {
            let (Some(c), true) = (m.compartment, m.alive()) else {
                continue;
            };
            let rank = rules.rank(m.grade);
            if m.health == Health::Wounded && c.is_quarters() {
                m.hit_points += WOUND_RECOVERY_HP_PER_HOUR * DT / 3600.0;
                if m.hit_points >= rank.hit_points {
                    m.hit_points = rank.hit_points;
                    m.health = Health::Healthy;
                }
            }
            if env.fatigue_held {
                continue;
            }
            // An idle engine room is rest space where the data set says so.
            let resting =
                c.is_quarters() || (env.idle_engines_rest && engines(c) && !working[c.id()]);
            let rates = rules.fatigue[c.id()];
            let mut rate = rates.regular(k);
            if working[c.id()] {
                rate += rates.specific(k);
            }
            if env.rough && env.surfaced && !c.is_quarters() {
                rate += rates.bad_weather;
            }
            if resting && rank.fatigue_step > 0.0 {
                // Resting recovers one `FatigueStep` per unit (the observer, 2026-12-12: seaman
                // ~30 min, petty officer ~50 min, officer ~2 h).
                rate = -rank.fatigue_step;
            } else if resting && !c.is_quarters() {
                // The engine room as rest space: the quarters' rates.
                let q = rules.fatigue[Compartment::BowQuarters.id()];
                rate = q.regular(k) + q.specific(k);
            }
            if m.fatigue_immune {
                rate = rate.min(0.0);
            }
            let ceiling = (rank.fatigue_max - m.fatigue_ceiling_cut).max(rank.fatigue_min);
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
