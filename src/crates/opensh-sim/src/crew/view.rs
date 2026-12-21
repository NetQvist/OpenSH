//! What the crew screens show of a boat's crew.

use super::*;

/// A man is marked as needing rest while his morale is below his rank's `MoraleMin` times
/// this (*reference*: 0.33 / 0.44 / 0.55 for the data's sailors, petty officers and
/// officers).
pub const NEEDS_REST_MORALE: f64 = 1.1;

/// ... or while his fatigue has reached this share of his rank's `FatigueMax`
/// (*reference*).
pub const NEEDS_REST_FATIGUE: f64 = 0.9;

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
    /// The crew page's needs-rest mark ([`needs_rest`]).
    pub needs_rest: bool,
    /// What his file shows besides ([`MemberFile`]).
    pub file: MemberFile,
}

/// The rest of a man's file on the crew page (the barracks file's values at sea).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MemberFile {
    /// Experience points.
    pub experience: f64,
    /// Patrols made.
    pub patrols: u32,
    /// His morale value, 0..1 (the file's morale bar, as the barracks file shows it: the
    /// value itself, not a share of the rank's `MoraleMax`).
    pub morale: f64,
    /// His hit points now over the highest rank's `Hp`, 0..1 (the file's resilience bar:
    /// wounds lower it, medal hit points raise it).
    pub resilience: f64,
    /// His experience toward the next rank's `Experience`, 0..1 (at the top rank toward
    /// its own).
    pub advancement: f64,
}

/// Slack on the fatigue limit, so a man exactly at it counts though the product rounds
/// above (0.8 × 0.9 is a hair over 0.72 in floating point).
const LIMIT_TOLERANCE: f64 = 1e-9;

/// Whether a man needs rest: alive, and his morale below his rank's `MoraleMin` ×
/// [`NEEDS_REST_MORALE`] or his fatigue at [`NEEDS_REST_FATIGUE`] of its `FatigueMax`.
/// Every rank can be marked: the limit is a morale value, compared with his morale.
pub fn needs_rest(m: &CrewMember, rank: &RankParams) -> bool {
    m.health != Health::Dead
        && (m.morale < rank.morale_min * NEEDS_REST_MORALE
            || (rank.fatigue_max > 0.0
                && m.fatigue >= rank.fatigue_max * NEEDS_REST_FATIGUE - LIMIT_TOLERANCE))
}

/// The share `v / max`, 0..1 (0 without a maximum).
fn share(v: f64, max: f64) -> f64 {
    if max > 0.0 {
        (v / max).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The file values of man `m` under `rules`.
fn member_file(m: &CrewMember, rules: &CrewRules) -> MemberFile {
    let top = rules.rank(u8::MAX).hit_points;
    let next = rules.rank(m.grade.saturating_add(1)).experience;
    MemberFile {
        experience: m.experience,
        patrols: m.patrols,
        morale: m.morale.clamp(0.0, 1.0),
        resilience: if top > 0.0 {
            share(m.hit_points, top)
        } else {
            1.0
        },
        advancement: if next > 0.0 {
            share(m.experience, next)
        } else {
            1.0
        },
    }
}

/// The crew view of a unit (`None` without a crew).
pub fn view(state: &SimState, unit: UnitId) -> Option<CrewView> {
    let crew = state.crew.get(unit)?;
    let frac = share;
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
                needs_rest: needs_rest(m, &r),
                file: member_file(m, &crew.rules),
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A rank row with the data's morale floor and ceiling and a fatigue ceiling.
    fn rank(morale_min: f64, morale_max: f64, fatigue_max: f64) -> RankParams {
        RankParams {
            morale_min,
            morale_max,
            fatigue_max,
            ..RankParams::default()
        }
    }

    #[test]
    fn every_rank_group_is_marked_below_its_morale_limit() {
        // The data's rank groups: sailors 0.30..0.60, petty officers 0.40..0.70, officers
        // 0.50..0.80; the limits are 0.33, 0.44 and 0.55.
        for (t, grade, min, max) in [
            (CrewType::Sailor, 0, 0.30, 0.60),
            (CrewType::PettyOfficer, 3, 0.40, 0.70),
            (CrewType::Officer, 6, 0.50, 0.80),
        ] {
            let r = rank(min, max, 0.5);
            let mut m = CrewMember::new("", t, grade, &r);
            assert!(!needs_rest(&m, &r), "{t:?} rested");
            let limit = min * NEEDS_REST_MORALE;
            m.morale = limit + 0.005;
            assert!(!needs_rest(&m, &r), "{t:?} just above {limit}");
            m.morale = limit - 0.005;
            assert!(needs_rest(&m, &r), "{t:?} just below {limit}");
        }
    }

    #[test]
    fn a_man_is_marked_at_nine_tenths_of_his_fatigue_ceiling() {
        for (t, grade) in [
            (CrewType::Sailor, 1),
            (CrewType::PettyOfficer, 4),
            (CrewType::Officer, 7),
        ] {
            let r = rank(0.3, 0.6, 0.8);
            let mut m = CrewMember::new("", t, grade, &r);
            m.fatigue = 0.71;
            assert!(!needs_rest(&m, &r), "{t:?}");
            m.fatigue = 0.72;
            assert!(needs_rest(&m, &r), "{t:?}");
            // The dead need none.
            m.health = Health::Dead;
            assert!(!needs_rest(&m, &r), "{t:?}");
        }
    }

    #[test]
    fn the_file_values_follow_hit_points_and_experience() {
        let rules = CrewRules {
            ranks: vec![
                RankParams {
                    hit_points: 10.0,
                    experience: 0.0,
                    ..RankParams::default()
                },
                RankParams {
                    hit_points: 20.0,
                    experience: 100.0,
                    ..RankParams::default()
                },
            ],
            ..CrewRules::default()
        };
        let mut m = CrewMember::new("", CrewType::Sailor, 0, &rules.rank(0));
        m.experience = 25.0;
        m.patrols = 3;
        m.morale = 0.45;
        let f = member_file(&m, &rules);
        assert_eq!(f.patrols, 3);
        assert_eq!(f.morale, 0.45);
        assert!((f.resilience - 0.5).abs() < 1e-9);
        assert!((f.advancement - 0.25).abs() < 1e-9);
        // A wounded man's resilience drops with his hit points; medal hit points raise it.
        m.hit_points = 0.0;
        assert_eq!(member_file(&m, &rules).resilience, 0.0);
        m.hit_points = 15.0;
        assert!((member_file(&m, &rules).resilience - 0.75).abs() < 1e-9);
    }
}
