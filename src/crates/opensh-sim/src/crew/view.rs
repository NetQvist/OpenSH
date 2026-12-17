//! What the crew screens show of a boat's crew.

use super::*;

/// Snapshot of a crew for the crew-management (F7) screen.
#[derive(Debug, Clone, PartialEq)]
pub struct CrewView {
    /// Compartments of the boat, in id order.
    pub compartments: Vec<CompartmentView>,
    /// Every man aboard (indices as in [`CrewCommand::MoveMember`]).
    pub members: Vec<CrewMemberView>,
    /// Roster men not aboard.
    pub ashore: u32,
    /// The reason the last crew order was refused.
    pub refusal: Option<CrewRefusal>,
    /// Officers' posts not held (the officer moved elsewhere or dead; [`Crew::at_post`]).
    pub away: Vec<Post>,
    /// Compartments the boat lists without places (shown by their title alone;
    /// [`data::BoatLayout::labels`]).
    pub labels: Vec<Compartment>,
    /// The voice of each post's man ([`Crew::post_holder`], his roster `VoiceIdx`), in
    /// [`Post::ALL`] order (`None`: nobody, or no voice given).
    pub voices: [Option<u8>; 6],
}

/// One compartment on the F7 screen.
#[derive(Debug, Clone, PartialEq)]
pub struct CompartmentView {
    /// Which.
    pub compartment: Compartment,
    /// Slots.
    pub capacity: u32,
    /// Men in it (indices into [`CrewView::members`]).
    pub crew: Vec<u16>,
    /// Efficiency state.
    pub level: EfficiencyLevel,
    /// The level's value in play: None 0, Minimal 1/3, Normal 2/3, High 1
    /// (twoteam/crew_spec_two_team.md 3.4 (A)).
    pub efficiency: f64,
    /// The green bar: effect sum / `Interval3`, 0..1, continuous; 0 in a ruined room
    /// (`Crew::bar`, twoteam/crew_spec_two_team.md 3.4 (A)).
    pub bar: f64,
    /// Mean fatigue of the living men as a fraction of their maximum, 0..1.
    pub fatigue: f64,
}

/// One man on the F7 screen.
#[derive(Debug, Clone, PartialEq)]
pub struct CrewMemberView {
    /// Name.
    pub name: String,
    /// Rank group.
    pub crew_type: CrewType,
    /// Grade 0..8.
    pub grade: u8,
    /// Qualifications.
    pub qualifications: Vec<Qualification>,
    /// Morale as a fraction of the rank's maximum, 0..1 (blue bar).
    pub morale: f64,
    /// Fatigue as a fraction of the rank's maximum, 0..1 (yellow/red bar).
    pub fatigue: f64,
    /// Health.
    pub health: Health,
    /// Where he is (`None`: buried).
    pub compartment: Option<Compartment>,
}

/// The crew view of a unit (`None` without a crew).
pub fn view(state: &SimState, unit: UnitId) -> Option<CrewView> {
    let crew = state.crew.get(unit)?;
    let frac = |v: f64, max: f64| {
        if max > 0.0 {
            (v / max).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let members = crew
        .members
        .iter()
        .map(|m| {
            let r = crew.rules.rank(m.grade);
            CrewMemberView {
                name: m.name.clone(),
                crew_type: m.crew_type,
                grade: m.grade,
                qualifications: m.qualifications(),
                morale: frac(m.morale, r.morale_max),
                fatigue: frac(m.fatigue, r.fatigue_max),
                health: m.health,
                compartment: m.compartment,
            }
        })
        .collect::<Vec<_>>();
    let compartments = Compartment::ALL
        .into_iter()
        .filter(|c| crew.layout.has(*c))
        .map(|c| {
            let s = crew.status(c);
            let ids = crew.members_in(c);
            let living: Vec<&CrewMemberView> = ids
                .iter()
                .map(|&i| &members[usize::from(i)])
                .filter(|m| m.health != Health::Dead)
                .collect();
            let fatigue = if living.is_empty() {
                0.0
            } else {
                living.iter().map(|m| m.fatigue).sum::<f64>() / living.len() as f64
            };
            CompartmentView {
                compartment: c,
                capacity: crew.layout.capacity(c),
                crew: ids,
                level: s.level,
                efficiency: s.level.value(),
                bar: crew.bar(c),
                fatigue,
            }
        })
        .collect();
    Some(CrewView {
        compartments,
        members,
        ashore: crew.ashore,
        refusal: crew.last_refusal,
        away: Post::ALL
            .into_iter()
            .filter(|p| !crew.at_post(*p))
            .collect(),
        labels: crew.layout.labels.clone(),
        voices: crew.post_voices(),
    })
}
