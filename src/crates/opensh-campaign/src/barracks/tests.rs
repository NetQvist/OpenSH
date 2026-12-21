use super::*;
use crate::career::tests::data;
use crate::career::{Career, LogEvent};
use opensh_formats::ini::Comments;

const RULES: &str = "[CREW_0]\nExperience=0\nHp=10\n[CREW_1]\nExperience=20\nHp=11\n\
    [CREW_2]\nExperience=50\nHp=12\n[CREW_3]\nExperience=100\nHp=12\n[CREW_4]\nExperience=150\n\
    [CREW_5]\nExperience=200\n[CREW_6]\nExperience=300\n[CREW_7]\nExperience=400\n\
    [CREW_8]\nExperience=500\n[PROMOTIONS]\nRenownStep0=500\nRenownStep1=1000\n\
    RenownStep2=1500\nRenownStep3=2000\n[MEDALS_CREW]\nRenownStep=500\nSunkInPatrol=5000\n\
    RenownStep2ndClass=20000\nSunkInPatrol1stClass=30000\nHpStep=5\nHpStep1stClass=10\n\
    [SUBMARINE0]\nNrMinOff=2\nNrMaxOff=3\nNrMinPO=1\nNrMaxPO=2\nNrMinSeamen=1\nNrMaxSeamen=3\n";

fn man(id: u32, grade: u8, experience: f64, compartment: i64) -> Crewman {
    Crewman {
        id,
        name: format!("Man {id}"),
        grade,
        experience,
        patrols: 1,
        qualifications: Vec::new(),
        medals: Vec::new(),
        compartment,
        wounded: false,
        wounded_at: None,
        hp_bonus: 0.0,
        morale_bonus: 0.0,
        fatigue_bonus: 0.0,
        qualified_at: None,
        head: 0,
    }
}

/// A patrol of 1100 renown, 2 ships (6000 t) and 3 aircraft.
fn tally() -> PatrolTally {
    PatrolTally {
        renown: 1100.0,
        tonnage: 6000.0,
        ships: 2,
        aircraft: 3,
        completed: true,
    }
}

fn setup() -> (Career, BarracksRules) {
    let rules = BarracksRules::parse(&Ini::parse_str(RULES, Comments::Inline));
    let mut c = data().new_career("K", 0, 0, Vec::new(), 1).unwrap();
    c.barracks.men = vec![
        man(1, 6, 300.0, 2),
        man(2, 7, 400.0, 2),
        man(3, 3, 120.0, 5),
        man(4, 0, 25.0, 6),
        man(5, 2, 120.0, 6),
    ];
    c.barracks.recruits = vec![man(10, 7, 400.0, -1), man(11, 1, 20.0, -1)];
    c.barracks.next_id = 20;
    c.renown = 500.0;
    c.sync_crew_count();
    (c, rules)
}

#[test]
fn rules_read_the_sections() {
    let r = BarracksRules::parse(&Ini::parse_str(RULES, Comments::Inline));
    assert_eq!(r.experience_of(7), 400.0);
    assert_eq!(r.size(0, Group::Officer), (2, 3));
    assert_eq!(r.size(5, Group::Officer), (0, u32::MAX));
    assert_eq!((r.promotions_for(499.0), r.promotions_for(1200.0)), (0, 2));
    // Two men without a medal: each count is capped at them (the clasp needs no badge).
    let mut men = vec![man(1, 0, 0.0, 1), man(2, 0, 0.0, 1)];
    let m = r.medals_for(1600.0, 21000.0, &men);
    assert_eq!(
        m,
        vec![
            (Medal::Badge, 2),
            (Medal::FrontClasp, 2),
            (Medal::IronCross2, 1)
        ]
    );
    // Several of one medal in a patrol: the value divided by each threshold, rounded down,
    // among the men who hold the grade below (a ladder medal) and not the medal itself.
    men.extend((3..13).map(|i| man(i, 0, 0.0, 1)));
    for m in men.iter_mut().take(5) {
        m.medals.push(Medal::Badge);
    }
    let m = r.medals_for(1600.0, 21000.0, &men);
    assert_eq!(
        m,
        vec![
            (Medal::Badge, 3),
            (Medal::FrontClasp, 4),
            (Medal::IronCross2, 1)
        ]
    );
    for m in men.iter_mut().take(3) {
        m.medals.push(Medal::FrontClasp);
    }
    // Everyone without a clasp is left for it, the badge or not.
    assert_eq!(Medal::FrontClasp.eligible(&men), 9);
    assert_eq!(Medal::IronCross1.string(), 1992);
}

#[test]
fn enlist_and_dismiss_keep_the_crew_size() {
    let (mut c, r) = setup();
    assert_eq!(c.enlist(&r, 10), Ok(400.0));
    assert_eq!(c.renown, 100.0);
    assert_eq!(c.crew.officers, 3);
    assert!(c.barracks.man(10).unwrap().compartment >= 0);
    assert_eq!(c.dismiss(&r, 99), Err(CrewRefusal::NoMan));
    c.renown = 10.0;
    let e = c.enlist(&r, 11).unwrap_err();
    assert_eq!(e, CrewRefusal::NotEnoughRenown);
    assert_eq!(e.string(), Some(105));
    c.renown = 1000.0;
    assert_eq!(c.enlist(&r, 11), Ok(20.0));
    // Sailors at their maximum of 3 now.
    assert_eq!(c.crew.seamen, 3);
    assert_eq!(
        c.dismiss(&r, 3),
        Err(CrewRefusal::GroupMinimum(Group::Petty))
    );
    assert_eq!(c.dismiss(&r, 1), Ok(()));
    assert_eq!(
        c.dismiss(&r, 2),
        Err(CrewRefusal::GroupMinimum(Group::Officer))
    );
    assert!(c.barracks.recruits.iter().any(|m| m.id == 1));
    assert!(
        c.log
            .iter()
            .any(|e| matches!(&e.event, LogEvent::Enlisted { .. }))
    );
}

#[test]
fn qualifications_follow_the_menu_rules() {
    let (mut c, _) = setup();
    assert_eq!(
        c.qualify(4, Qualification::Watch),
        Err(CrewRefusal::QualificationRank)
    );
    assert_eq!(
        c.qualify(1, Qualification::Radio),
        Err(CrewRefusal::RadioOfficer)
    );
    assert_eq!(c.qualify(3, Qualification::Torpedoman), Ok(()));
    assert_eq!(
        c.qualify(3, Qualification::Gunner),
        Err(CrewRefusal::PettyOneQualification)
    );
    assert_eq!(c.qualify(2, Qualification::Helmsman), Ok(()));
    assert_eq!(
        c.qualify(2, Qualification::Watch),
        Err(CrewRefusal::OnePerPatrol)
    );
    assert_eq!(
        c.qualify(2, Qualification::Helmsman),
        Err(CrewRefusal::AlreadyHas)
    );
    assert_eq!(c.qualify(1, Qualification::Watch), Ok(()));
    // An officer gets up to three in all, each added at the end of the list.
    c.barracks.men[0].qualified_at = None;
    assert_eq!(c.qualify(1, Qualification::Medic), Ok(()));
    c.barracks.men[0].qualified_at = None;
    assert_eq!(c.qualify(1, Qualification::Repair), Ok(()));
    c.barracks.men[0].qualified_at = None;
    assert_eq!(
        c.qualify(1, Qualification::Helmsman),
        Err(CrewRefusal::MaxQualifications)
    );
    // Holding three, he is refused for the limit before anything else is asked: one he holds, the
    // radio.
    for q in [Qualification::Repair, Qualification::Radio] {
        assert_eq!(c.qualify(1, q), Err(CrewRefusal::MaxQualifications));
    }
    let list = &c.barracks.man(1).unwrap().qualifications;
    assert_eq!(list.last(), Some(&(Qualification::Repair as u8)));
    c.barracks.men[2].patrols = 0;
    c.barracks.men[2].qualifications.clear();
    assert_eq!(
        c.qualify(3, Qualification::Gunner),
        Err(CrewRefusal::NeedPatrol)
    );
}

#[test]
fn promotions_need_tokens_experience_and_room() {
    let (mut c, r) = setup();
    assert_eq!(c.promote(&r, 4), Err(CrewRefusal::NoneToAward));
    c.crew_after_patrol(&r, &tally());
    assert_eq!(c.barracks.tokens.promotions, 2);
    assert_eq!(c.barracks.tokens.medals_of(Medal::Badge), 2);
    // The clasp needs no badge first: the patrol's count is no longer cut to the badge's holders.
    assert_eq!(c.barracks.tokens.medals_of(Medal::FrontClasp), 1);
    // 1 patrol + 2 ships + 3 aircraft / 3 + (6000 t: nothing, not above 10 000) = 4 each.
    assert!((c.barracks.man(4).unwrap().experience - 29.0).abs() < 1e-9);
    assert_eq!(c.promote(&r, 4), Ok(()));
    assert_eq!(c.barracks.man(4).unwrap().grade, 1);
    assert_eq!(c.promote(&r, 4), Err(CrewRefusal::NeedExperience(50.0)));
    // A leading seaman to petty officer: the petty officers have room (1 of 2), the
    // sailors would fall to 1 (the minimum is 1): allowed.
    assert_eq!(c.promote(&r, 5), Ok(()));
    assert_eq!((c.crew.petty, c.crew.seamen), (2, 1));
    assert_eq!(c.barracks.tokens.promotions, 0);
    c.barracks.tokens.promotions = 1;
    c.barracks.men.iter_mut().find(|m| m.id == 2).unwrap().grade = 8;
    assert_eq!(c.promote(&r, 2), Err(CrewRefusal::HighestRank));
}

#[test]
fn medals_in_order_with_their_effects() {
    let (mut c, r) = setup();
    c.crew_after_patrol(&r, &tally());
    c.barracks.tokens.add_medals(Medal::FrontClasp, 1);
    // The clasp and the badge can each be given once, in any order.
    assert_eq!(c.award(&r, 3, Medal::FrontClasp), Ok(()));
    assert_eq!(
        c.award(&r, 3, Medal::FrontClasp),
        Err(CrewRefusal::AlreadyHas)
    );
    c.barracks.tokens.add_medals(Medal::Badge, 1);
    assert_eq!(c.award(&r, 3, Medal::Badge), Ok(()));
    assert_eq!(c.award(&r, 3, Medal::Badge), Err(CrewRefusal::AlreadyHas));
    c.barracks.tokens.add_medals(Medal::IronCross1, 1);
    assert_eq!(
        c.award(&r, 4, Medal::IronCross1),
        Err(CrewRefusal::NeedMedal(Medal::IronCross2))
    );
    let m = c.barracks.man(3).unwrap();
    // The clasp's `HpStep`; the badge gives no hit points.
    assert_eq!(m.hp_bonus, 5.0);
    assert_eq!(
        c.award(&r, 4, Medal::IronCross2),
        Err(CrewRefusal::NoneToAward)
    );
    // The Iron Cross second class: `Experience` times what he has, once; no hit points.
    let before = c.barracks.man(3).unwrap().experience;
    c.barracks.tokens.add_medals(Medal::IronCross2, 1);
    assert_eq!(c.award(&r, 3, Medal::IronCross2), Ok(()));
    let m = c.barracks.man(3).unwrap();
    assert!(before > 0.0);
    assert!((m.experience - 1.25 * before).abs() < 1e-9);
    assert_eq!(m.hp_bonus, 5.0);
    // The first class: `HpStep1stClass`; the German Cross above it none.
    for medal in [Medal::IronCross1, Medal::GermanCross] {
        c.barracks.tokens.add_medals(medal, 1);
        assert_eq!(c.award(&r, 3, medal), Ok(()));
        assert_eq!(c.barracks.man(3).unwrap().hp_bonus, 15.0);
    }
    // A decorated man gains what every man gains.
    let before = c.barracks.man(3).unwrap().experience;
    c.crew_after_patrol(
        &r,
        &PatrolTally {
            completed: true,
            ..PatrolTally::default()
        },
    );
    assert!((c.barracks.man(3).unwrap().experience - before - 1.0).abs() < 1e-9);
}

#[test]
fn the_wound_badge_goes_to_the_men_wounded_on_the_last_patrol() {
    let (mut c, r) = setup();
    c.crew_returned(&[(3, Health::Wounded), (4, Health::Wounded)]);
    c.crew_after_patrol(
        &r,
        &PatrolTally {
            completed: true,
            ..PatrolTally::default()
        },
    );
    assert_eq!(c.barracks.tokens.medals_of(Medal::Wound), 2);
    let m = c.barracks.man(3).unwrap();
    assert!(!m.wounded, "healed in base");
    assert_eq!(m.wounded_at, Some(c.patrols.len() as u32));
    assert_eq!(c.award(&r, 5, Medal::Wound), Err(CrewRefusal::NotWounded));
    assert_eq!(CrewRefusal::NotWounded.string(), Some(1760));
    assert_eq!(c.award(&r, 3, Medal::Wound), Ok(()));
    assert_eq!(c.award(&r, 3, Medal::Wound), Err(CrewRefusal::AlreadyHas));
    assert_eq!(c.barracks.tokens.medals_of(Medal::Wound), 1);
    assert_eq!(Medal::Wound.string(), 338);
    assert_eq!(Medal::from_code(Medal::Wound.code()), Some(Medal::Wound));
}

#[test]
fn the_dead_leave_the_wounded_heal() {
    let (mut c, _) = setup();
    c.crew_returned(&[(4, Health::Dead), (5, Health::Wounded)]);
    assert!(c.barracks.man(4).is_none());
    assert!(c.barracks.man(5).unwrap().wounded);
    assert_eq!(c.crew.seamen, 1);
    let e = c
        .barracks
        .man(5)
        .unwrap()
        .roster_entry(&CrewRules::from_ini(&Ini::default()));
    assert_eq!(e.member.health, Health::Wounded);
    assert_eq!(e.member.roster_slot, 5);
}

#[test]
fn fully_qualified_by_rank() {
    let mut lt = man(1, 7, 400.0, 2);
    // The rosters give a lieutenant jr two; training adds up to three in all.
    assert_eq!((lt.rank_qualifications(), lt.max_qualifications()), (2, 3));
    lt.qualifications = vec![1];
    assert!(!lt.fully_qualified());
    lt.qualifications.push(4);
    assert!(!lt.fully_qualified());
    lt.qualifications.push(5);
    assert!(lt.fully_qualified());
    let mut po = man(2, 3, 100.0, 5);
    assert!(!po.fully_qualified());
    po.qualifications = vec![4];
    assert!(po.fully_qualified());
    assert_eq!(man(3, 0, 0.0, 6).max_qualifications(), 0);
}

/// Whole points only: aircraft in threes rounded down, tonnage strictly above 10 000 t and rounded
/// down.
#[test]
fn patrol_experience_is_whole_points() {
    let t = |tonnage, ships, aircraft| {
        patrol_experience(&PatrolTally {
            renown: 0.0,
            tonnage,
            ships,
            aircraft,
            completed: true,
        })
    };
    assert_eq!(t(0.0, 0, 0), 1.0);
    // The patrol's own point needs a patrol ended at "Dock at".
    let left = PatrolTally {
        ships: 1,
        ..PatrolTally::default()
    };
    assert_eq!(
        patrol_experience(&left),
        1.0,
        "the ship counts, the patrol does not"
    );
    assert_eq!(t(0.0, 0, 2), 1.0, "one or two aircraft give nothing");
    assert_eq!(t(0.0, 0, 5), 2.0);
    assert_eq!(t(0.0, 0, 6), 3.0);
    assert_eq!(t(10_000.0, 0, 0), 1.0, "exactly 10 000 t gives nothing");
    assert_eq!(t(10_001.0, 0, 0), 2.0);
    assert_eq!(t(19_999.0, 0, 0), 2.0);
    assert_eq!(t(20_000.0, 1, 0), 4.0);
}

/// A man's medal hit points stay his: through a placement change, a patrol's return and
/// the barracks after it, a save round trip, and into the patrol crew, where they are his
/// hit points and his ceiling.
#[test]
fn medal_hit_points_reach_the_patrol_crew() {
    let (mut c, r) = setup();
    let id = 4;
    c.barracks
        .men
        .iter_mut()
        .find(|m| m.id == id)
        .unwrap()
        .hp_bonus = 10.0;
    assert_eq!(c.assign(id, Compartment::BowTorpedo), Ok(()));
    c.crew_returned(&[(id, Health::Wounded)]);
    c.crew_after_patrol(&r, &tally());
    let man = c.barracks.man(id).unwrap().clone();
    assert_eq!(man.hp_bonus, 10.0);
    let saved = opensh_save::to_value(&man);
    let man: Crewman = opensh_save::from_value(&saved).unwrap();
    assert_eq!(man.hp_bonus, 10.0);
    // Patrol start: the seaman's `Hp` 10 and his 10.
    let entry = man.roster_entry(&r.crew);
    assert_eq!(
        (entry.member.hit_points, entry.member.hp_bonus),
        (20.0, 10.0)
    );
    let crew = opensh_sim::crew::Crew::new(r.crew.clone(), BoatLayout::full(1), vec![entry]);
    let m = &crew.members[0];
    assert_eq!(m.hit_points, 20.0);
    assert_eq!(m.max_hit_points(&r.crew.rank(m.grade)), 20.0);
}

/// [`RULES`] with a Type VII's crew sizes.
pub(crate) fn rules_with_sizes() -> BarracksRules {
    let text = format!(
        "{RULES}[SUBMARINE1]\nNrMinOff=3\nNrMaxOff=5\nNrMinPO=9\nNrMaxPO=16\n\
         NrMinSeamen=20\nNrMaxSeamen=30\n"
    );
    BarracksRules::parse(&Ini::parse_str(&text, Comments::Inline))
}

/// Rosters of our own: for each boat type, in tiers 1 and 2, two men of each group aboard
/// (grades 0, 1, 3, 4, 6, 7).
pub(crate) fn rosters() -> Rosters {
    let crew = rules_with_sizes().crew;
    let entries: Vec<RosterEntry> = [0u8, 1, 3, 4, 6, 7]
        .into_iter()
        .enumerate()
        .map(|(k, grade)| {
            let mut member = opensh_sim::crew::CrewMember::new(
                format!("First{k} Last{k}"),
                Group::of_grade(grade).crew_type(),
                grade,
                &crew.rank(grade),
            );
            member.roster_slot = k as u32;
            RosterEntry {
                member,
                compartment: Compartment::BowQuarters.id() as i64,
            }
        })
        .collect();
    Rosters {
        files: ["II", "VII", "IX", "XXI"]
            .into_iter()
            .flat_map(|l| [1, 2].map(|tier| (l.to_string(), tier, entries.clone())))
            .collect(),
        rank_experience: (0..9).map(|g| crew.rank(g).experience).collect(),
    }
}

/// The men in base: 4 to 7 officers, 10 to 19 petty officers, 10 to 19 seamen, most of them of
/// their group's lowest rank and free, the others at their rank's experience.
#[test]
fn the_men_in_base_by_group_and_rank() {
    let (rules, rosters) = (rules_with_sizes(), rosters());
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..300 {
        // A full crew: nobody has to be added.
        let men = (0..60).map(|i| man(i, [0, 3, 6][i as usize % 3], 0.0, 6));
        let mut b = Barracks {
            men: men.collect(),
            next_id: 60,
            ..Barracks::default()
        };
        b.refresh_recruits(&rosters, &rules, 1, seed);
        let of = |g: Group| b.recruits.iter().filter(move |m| m.group() == g);
        let n = Group::ALL.map(|g| of(g).count());
        assert!((4..=7).contains(&n[0]), "{n:?}");
        assert!(
            (10..=19).contains(&n[1]) && (10..=19).contains(&n[2]),
            "{n:?}"
        );
        seen.insert(n[1]);
        let grades = |g: Group| of(g).map(|m| m.grade).collect::<Vec<_>>();
        let officers = grades(Group::Officer);
        assert!([7, 8].contains(&officers[0]) && officers[1..3] == [7, 7]);
        assert_eq!(officers.last(), Some(&6));
        assert_eq!(grades(Group::Petty)[..4], [5, 5, 4, 4]);
        for g in Group::ALL {
            let free = of(g).filter(|m| m.value() <= 0.0).count();
            assert_eq!(free, of(g).filter(|m| m.grade == g.lowest_grade()).count());
            assert!(free > 0);
        }
        for m in &b.recruits {
            assert_eq!(m.experience, rules.experience_of(m.grade));
            assert!(m.value() <= 0.0 || m.value() == m.experience);
        }
        let officers = of(Group::Officer);
        assert!(
            officers
                .clone()
                .all(|m| m.qualifications.len() == m.rank_qualifications())
        );
        let mut ids: Vec<u32> = b.recruits.iter().map(|m| m.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), b.recruits.len());
    }
    assert_eq!(seen.len(), 10, "{seen:?}");
}

/// However many men are lost, those who come for nothing can bring the crew to the least the
/// boat sails with.
#[test]
fn a_lost_crew_can_be_replaced_for_nothing() {
    let (rules, rosters) = (rules_with_sizes(), rosters());
    for seed in 0..50 {
        let mut b = Barracks::default();
        assert!(!b.can_be_manned(&rules, 1));
        b.refresh_recruits(&rosters, &rules, 1, seed);
        assert!(b.can_be_manned(&rules, 1), "seed {seed}");
    }
}

/// The boat leaves base only with a crew of her type's size: the shortages first, officers
/// before petty officers before seamen (menu strings 417 to 422).
#[test]
fn a_boat_sails_only_with_a_crew_of_her_size() {
    let (mut c, r) = setup();
    let mut told = |officers: u32, petty: u32, seamen: u32| {
        (c.crew.officers, c.crew.petty, c.crew.seamen) = (officers, petty, seamen);
        c.crew_can_sail(&r).err().and_then(|e| e.string())
    };
    // Two or three officers, one or two petty officers, one to three seamen.
    assert_eq!(told(2, 1, 1), None);
    assert_eq!(told(3, 2, 3), None);
    assert_eq!(told(1, 0, 0), Some(417));
    assert_eq!(told(4, 0, 0), Some(418));
    assert_eq!(told(4, 3, 0), Some(419));
    assert_eq!(told(4, 3, 4), Some(420));
    assert_eq!(told(3, 3, 4), Some(421));
    assert_eq!(told(3, 2, 4), Some(422));
}
