use super::*;
use crate::crew::{BoatLayout, CrewMember, CrewRules, RankParams};

const ALL_ROOMS: [Compartment; 5] = [
    C::CommandRoom,
    C::RadioRoom,
    C::ElectricEngines,
    C::BowTorpedo,
    C::DamageControl,
];

/// A Type VII-sized layout (optionally without the stern room and guns) with one man
/// per slot of the quarters and every man in the bow quarters at first.
fn crew(stern: bool) -> Crew {
    let mut layout = BoatLayout::full(1);
    if !stern {
        for c in [C::SternTorpedo, C::DeckGun, C::Flak] {
            layout.capacity[c.id()] = 0;
        }
    }
    let mut c = Crew::new(CrewRules::default(), layout, Vec::new());
    for i in 0..20 {
        let mut m = CrewMember::new(format!("m{i}"), CrewType::Sailor, 0, &RankParams::default());
        m.compartment = Some(C::BowQuarters);
        c.members.push(m);
    }
    c.recount();
    c.recompute();
    c
}

fn env(surfaced: bool) -> Env {
    Env {
        surfaced,
        ..Env::default()
    }
}

fn men(c: &Crew, room: Compartment) -> usize {
    c.members_in(room).len()
}

#[test]
fn string_ids_map_both_ways() {
    for (k, a) in Arrangement::ALL.into_iter().enumerate() {
        assert_eq!(a.string_id(), 423 + k as u32);
        assert_eq!(Arrangement::from_string_id(423 + k as u32), Some(a));
    }
    assert_eq!(Arrangement::from_string_id(422), None);
    assert_eq!(Arrangement::from_string_id(429), None);
}

#[test]
fn the_wrong_state_does_nothing() {
    for (a, surfaced) in [
        (Arrangement::SubmergedAttack, true),
        (Arrangement::SubmergedCruise, true),
        (Arrangement::SurfaceAttack, false),
        (Arrangement::SurfaceCruise, false),
        (Arrangement::SurfaceAntiAir, false),
    ] {
        let mut c = crew(true);
        let before = c.clone();
        assert_eq!(
            c.command(crate::crew::CrewCommand::Arrange(a), &env(surfaced)),
            Ok(())
        );
        assert_eq!(c, before, "{a:?}");
    }
}

#[test]
fn damage_control_mans_team_control_and_sound_at_any_time() {
    for surfaced in [false, true] {
        let mut c = crew(true);
        c.arrange(Arrangement::DamageControl, &env(surfaced), &[]);
        assert_eq!(men(&c, C::DamageControl), 11);
        assert!(men(&c, C::CommandRoom) > 0 && men(&c, C::RadioRoom) > 0);
        let engine = if surfaced {
            C::DieselEngines
        } else {
            C::ElectricEngines
        };
        assert!(men(&c, engine) > 0);
        assert_eq!(men(&c, C::Bridge) > 0, surfaced);
    }
}

#[test]
fn submerged_attack_mans_the_torpedo_rooms_and_motors() {
    let mut c = crew(true);
    c.members[0].compartment = Some(C::Bridge);
    c.recount();
    c.arrange(Arrangement::SubmergedAttack, &env(false), &[]);
    for room in ALL_ROOMS.into_iter().chain([C::SternTorpedo]) {
        assert!(men(&c, room) > 0, "{room:?}");
    }
    assert_eq!(men(&c, C::DieselEngines), 0);
}

#[test]
fn submerged_cruise_leaves_three_rooms_manned() {
    let mut c = crew(true);
    for (k, room) in [
        C::BowTorpedo,
        C::SternTorpedo,
        C::DamageControl,
        C::DieselEngines,
    ]
    .into_iter()
    .enumerate()
    {
        c.members[k].compartment = Some(room);
    }
    c.recount();
    c.arrange(Arrangement::SubmergedCruise, &env(false), &[]);
    for room in [
        C::BowTorpedo,
        C::SternTorpedo,
        C::DamageControl,
        C::DieselEngines,
    ] {
        assert_eq!(men(&c, room), 0, "{room:?}");
    }
    for room in [C::CommandRoom, C::RadioRoom, C::ElectricEngines] {
        assert!(men(&c, room) > 0, "{room:?}");
    }
    assert_eq!(
        c.members.iter().filter(|m| m.compartment.is_none()).count(),
        0
    );
}

#[test]
fn surface_attack_mans_the_gun_and_empties_the_bridge() {
    let mut c = crew(true);
    c.members[0].compartment = Some(C::ElectricEngines);
    c.members[1].compartment = Some(C::SternTorpedo);
    c.members[2].compartment = Some(C::Bridge);
    c.recount();
    c.arrange(Arrangement::SurfaceAttack, &env(true), &[]);
    for room in [
        C::CommandRoom,
        C::RadioRoom,
        C::BowTorpedo,
        C::DeckGun,
        C::DieselEngines,
    ] {
        assert!(men(&c, room) > 0, "{room:?}");
    }
    assert_eq!(men(&c, C::Bridge), 0);
}

#[test]
fn surface_cruise_mans_the_bridge_and_pulls_the_guns() {
    let mut c = crew(true);
    for (k, room) in [C::DeckGun, C::Flak].into_iter().enumerate() {
        c.members[k].compartment = Some(room);
    }
    c.recount();
    c.arrange(Arrangement::SurfaceCruise, &env(true), &[]);
    assert_eq!(men(&c, C::DeckGun) + men(&c, C::Flak), 0);
    assert!(men(&c, C::Bridge) > 0);
}

#[test]
fn anti_air_mans_the_flak_and_empties_the_bridge() {
    let mut c = crew(true);
    c.members[0].compartment = Some(C::Bridge);
    c.recount();
    c.arrange(Arrangement::SurfaceAntiAir, &env(true), &[]);
    assert!(men(&c, C::Flak) > 0);
    assert_eq!(men(&c, C::Bridge), 0);
    assert_eq!(men(&c, C::DeckGun), 0);
    let mut c = crew(true);
    let rough = Env {
        guns_rough: true,
        ..env(true)
    };
    c.arrange(Arrangement::SurfaceAntiAir, &rough, &[]);
    assert_eq!(men(&c, C::Flak), 0);
}

#[test]
fn missing_and_destroyed_rooms_are_skipped() {
    let mut c = crew(false);
    c.arrange(Arrangement::SurfaceAttack, &env(true), &[]);
    assert_eq!(men(&c, C::SternTorpedo) + men(&c, C::DeckGun), 0);
    assert!(men(&c, C::BowTorpedo) > 0);
    c.arrange(Arrangement::SurfaceAntiAir, &env(true), &[]);
    assert_eq!(men(&c, C::Flak), 0);
    let mut c = crew(true);
    c.arrange(Arrangement::SubmergedAttack, &env(false), &[C::BowTorpedo]);
    assert_eq!(men(&c, C::BowTorpedo), 0);
    assert!(men(&c, C::SternTorpedo) > 0);
}

#[test]
fn the_bridge_officer_is_not_drawn_away() {
    let mut c = crew(true);
    c.members[0].crew_type = CrewType::Officer;
    c.members[0].compartment = Some(C::Bridge);
    c.recount();
    c.arrange(Arrangement::DamageControl, &env(true), &[]);
    assert_eq!(c.members[0].compartment, Some(C::Bridge));
}
