//! What the captain does with the crew between patrols: enlist, dismiss, move, qualify,
//! promote, award, and the crew after a patrol (the barracks' rules are in
//! [`crate::barracks`]).

use opensh_sim::crew::data::BoatLayout;
use opensh_sim::crew::{Compartment, Health, Qualification};

use super::{Career, LogEvent};
use crate::barracks::{
    BarracksRules, CrewRefusal, Group, Medal, PatrolTally, free_place, patrol_experience,
};

impl Career {
    /// Enlists a recruit for his value in renown.
    pub fn enlist(&mut self, rules: &BarracksRules, id: u32) -> Result<f64, CrewRefusal> {
        let i = self
            .barracks
            .recruits
            .iter()
            .position(|m| m.id == id)
            .ok_or(CrewRefusal::NoMan)?;
        let g = self.barracks.recruits[i].group();
        if self.barracks.count(g) >= rules.size(self.boat.0, g).1 {
            return Err(CrewRefusal::GroupFull(g));
        }
        let price = self.barracks.recruits[i].value();
        if self.renown < price {
            return Err(CrewRefusal::NotEnoughRenown);
        }
        let mut man = self.barracks.recruits.remove(i);
        man.compartment = free_place(&self.barracks, self.boat.0, None);
        self.renown -= price;
        self.log(LogEvent::Enlisted {
            name: man.name.clone(),
            price,
        });
        self.barracks.men.push(man);
        self.sync_crew_count();
        Ok(price)
    }

    /// Whether the boat may put to sea with the men she has (*reference*): in each group no
    /// fewer than `NrMin*` and no more than `NrMax*` of her type (*data*); the shortages are
    /// told first, officers before petty officers before seamen.
    pub fn crew_can_sail(&self, rules: &BarracksRules) -> Result<(), CrewRefusal> {
        let men = |g: Group| match g {
            Group::Officer => self.crew.officers,
            Group::Petty => self.crew.petty,
            Group::Sailor => self.crew.seamen,
        };
        let size = |g: Group| rules.size(self.boat.0, g);
        let first = |bad: &dyn Fn(Group) -> bool| Group::ALL.into_iter().find(|&g| bad(g));
        if let Some(g) = first(&|g| men(g) < size(g).0) {
            return Err(CrewRefusal::TooFewToSail(g));
        }
        first(&|g| men(g) > size(g).1).map_or(Ok(()), |g| Err(CrewRefusal::TooManyToSail(g)))
    }

    /// Dismisses a man (he stays in base, among the recruits).
    pub fn dismiss(&mut self, rules: &BarracksRules, id: u32) -> Result<(), CrewRefusal> {
        let i = self
            .barracks
            .men
            .iter()
            .position(|m| m.id == id)
            .ok_or(CrewRefusal::NoMan)?;
        let g = self.barracks.men[i].group();
        if self.barracks.count(g) <= rules.size(self.boat.0, g).0 {
            return Err(CrewRefusal::GroupMinimum(g));
        }
        let mut man = self.barracks.men.remove(i);
        self.log(LogEvent::Dismissed {
            name: man.name.clone(),
        });
        man.compartment = -1;
        self.barracks.recruits.push(man);
        self.sync_crew_count();
        Ok(())
    }

    /// Moves a man to a compartment (the barracks' arrangement).
    pub fn assign(&mut self, id: u32, compartment: Compartment) -> Result<(), CrewRefusal> {
        let layout = BoatLayout::full(self.boat.0);
        let used = self
            .barracks
            .men
            .iter()
            .filter(|m| m.id != id && m.compartment == compartment.id() as i64)
            .count() as u32;
        if !layout.has(compartment) || used >= layout.capacity(compartment) {
            return Err(CrewRefusal::CompartmentFull);
        }
        let m = self
            .barracks
            .men
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(CrewRefusal::NoMan)?;
        m.compartment = compartment.id() as i64;
        Ok(())
    }

    /// Qualifies a man (training ashore; free, one per man and patrol).
    pub fn qualify(&mut self, id: u32, q: Qualification) -> Result<(), CrewRefusal> {
        let patrols = self.patrols.len() as u32;
        let m = self
            .barracks
            .men
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(CrewRefusal::NoMan)?;
        let q_id = q as u8;
        // An officer who already holds three is refused before anything else is asked
        // (three for every officer rank).
        if m.group() == Group::Officer && m.qualifications.len() >= m.max_qualifications() {
            return Err(CrewRefusal::MaxQualifications);
        }
        if m.group() == Group::Sailor {
            return Err(CrewRefusal::QualificationRank);
        }
        if m.qualifications.contains(&q_id) {
            return Err(CrewRefusal::AlreadyHas);
        }
        if m.group() == Group::Petty && !m.qualifications.is_empty() {
            return Err(CrewRefusal::PettyOneQualification);
        }
        if m.group() == Group::Officer && q == Qualification::Radio {
            return Err(CrewRefusal::RadioOfficer);
        }
        if m.patrols == 0 {
            return Err(CrewRefusal::NeedPatrol);
        }
        if m.qualified_at == Some(patrols) {
            return Err(CrewRefusal::OnePerPatrol);
        }
        m.qualifications.push(q_id);
        m.qualified_at = Some(patrols);
        let name = m.name.clone();
        self.log(LogEvent::Qualified {
            name,
            qualification: q_id,
        });
        Ok(())
    }

    /// Promotes a man by one grade, using one earned promotion.
    pub fn promote(&mut self, rules: &BarracksRules, id: u32) -> Result<(), CrewRefusal> {
        let m = self.barracks.man(id).ok_or(CrewRefusal::NoMan)?;
        if m.grade >= 8 {
            return Err(CrewRefusal::HighestRank);
        }
        let need = rules.experience_of(m.grade + 1);
        if m.experience + 1e-9 < need {
            return Err(CrewRefusal::NeedExperience(need));
        }
        let (from, to) = (m.group(), Group::of_grade(m.grade + 1));
        if from != to {
            let t = self.boat.0;
            if self.barracks.count(to) >= rules.size(t, to).1 {
                return Err(CrewRefusal::TooManyAfter(to));
            }
            if self.barracks.count(from) <= rules.size(t, from).0 {
                return Err(CrewRefusal::TooFewAfter(from));
            }
        }
        if self.barracks.tokens.promotions == 0 {
            return Err(CrewRefusal::NoneToAward);
        }
        self.barracks.tokens.promotions -= 1;
        let m = self
            .barracks
            .men
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(CrewRefusal::NoMan)?;
        m.grade += 1;
        // Promotion changes only the rank: the list of qualifications is kept as it was.
        let (name, grade) = (m.name.clone(), m.grade);
        self.sync_crew_count();
        self.log(LogEvent::Promoted { name, grade });
        Ok(())
    }

    /// Awards an earned medal to a man.
    pub fn award(
        &mut self,
        rules: &BarracksRules,
        id: u32,
        medal: Medal,
    ) -> Result<(), CrewRefusal> {
        let m = self.barracks.man(id).ok_or(CrewRefusal::NoMan)?;
        if m.patrols == 0 {
            return Err(CrewRefusal::NeedPatrol);
        }
        if m.medals.contains(&medal) {
            return Err(CrewRefusal::AlreadyHas);
        }
        if let Some(r) = medal.requires()
            && !m.medals.contains(&r)
        {
            return Err(CrewRefusal::NeedMedal(r));
        }
        if medal == Medal::Wound && m.wounded_at != Some(self.patrols.len() as u32) {
            return Err(CrewRefusal::NotWounded);
        }
        if !self.barracks.tokens.take_medal(medal) {
            return Err(CrewRefusal::NoneToAward);
        }
        let mr = &rules.medals;
        let m = self
            .barracks
            .men
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(CrewRefusal::NoMan)?;
        m.medals.push(medal);
        m.medals.sort_unstable();
        m.add_medal_bonuses(medal, mr);
        if medal == Medal::IronCross2 {
            // `[MEDALS_CREW] Experience`: once, on what he has (*reference*).
            m.experience *= mr.experience;
        }
        let name = m.name.clone();
        self.log(LogEvent::Medal {
            name,
            medal: medal.code(),
        });
        Ok(())
    }

    /// The crew counts from the men aboard.
    pub fn sync_crew_count(&mut self) {
        self.crew = crate::career::CrewCount {
            officers: self.barracks.count(Group::Officer),
            petty: self.barracks.count(Group::Petty),
            seamen: self.barracks.count(Group::Sailor),
        };
    }

    /// Records how the men came back: `health` by man id (the simulation's roster slot);
    /// the dead leave the crew, the wounded heal in base (*ours*).
    pub fn crew_returned(&mut self, health: &[(u32, Health)]) {
        let mut lost = Vec::new();
        for m in &mut self.barracks.men {
            match health.iter().find(|(id, _)| *id == m.id).map(|(_, h)| *h) {
                Some(Health::Dead) => lost.push(m.id),
                Some(Health::Wounded) => m.wounded = true,
                _ => m.wounded = false,
            }
        }
        for id in lost {
            if let Some(i) = self.barracks.men.iter().position(|m| m.id == id) {
                let m = self.barracks.men.remove(i);
                self.patrol_deaths += 1;
                self.log(LogEvent::Lost { name: m.name });
            }
        }
        self.sync_crew_count();
    }

    /// The crew's part of the end of a patrol: patrols and experience for the men aboard
    /// (the same for every man), the promotions and medals earned,
    /// a wound badge for each man wounded (*ours*), the wounded healed for the next patrol
    /// (*ours*: the stay in base is weeks long) and marked as wounded on it.
    pub fn crew_after_patrol(&mut self, rules: &BarracksRules, tally: &PatrolTally) {
        let (renown, tonnage) = (tally.renown, tally.tonnage);
        let gain = patrol_experience(tally);
        let patrol = self.patrols.len() as u32;
        // The wound badge goes to the wounded men who do not hold it yet.
        let wounded = Medal::Wound.eligible(&self.barracks.men);
        for m in &mut self.barracks.men {
            if m.wounded {
                m.wounded_at = Some(patrol);
            }
            m.patrols += 1;
            m.experience += gain;
            m.wounded = false;
        }
        let promotions = rules.promotions_for(renown);
        self.barracks.tokens.promotions += promotions;
        let mut earned = rules.medals_for(renown, tonnage, &self.barracks.men);
        if wounded > 0 {
            earned.push((Medal::Wound, wounded));
        }
        for &(m, n) in &earned {
            self.barracks.tokens.add_medals(m, n);
        }
        if promotions > 0 || !earned.is_empty() {
            self.log(LogEvent::CrewEarned {
                promotions,
                medals: earned.iter().map(|(_, n)| n).sum(),
            });
        }
    }
}
