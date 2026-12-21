use super::*;
use crate::crew::{BoatLayout, CrewMember, CrewRules, CrewType, FatigueRates, RankParams};

/// The bow torpedo room's rates: our own, stock-like numbers.
const RATES: FatigueRates = FatigueRates {
    regular: [Some(0.01), Some(0.01)],
    specific: [Some(0.03), Some(0.04)],
    bad_weather: 0.02,
};

/// A crew of our own: one seaman in the bow torpedo room, one in the bow quarters; every
/// station with the bow room's rates, one rank (fatigue 0..0.5).
fn crew() -> Crew {
    let rank = RankParams {
        fatigue_max: 0.5,
        fatigue_min: 0.0,
        fatigue_step: 0.1,
        ..RankParams::default()
    };
    let mut fatigue = [RATES; COMPARTMENTS];
    for q in [Compartment::BowQuarters, Compartment::SternQuarters] {
        fatigue[q.id()] = FatigueRates::default();
    }
    let rules = CrewRules {
        ranks: vec![rank],
        fatigue,
        ..CrewRules::default()
    };
    let layout = BoatLayout {
        type_index: 1,
        label: "test".into(),
        capacity: [4; COMPARTMENTS],
        labels: Vec::new(),
    };
    let mut crew = Crew::new(rules, layout, Vec::new());
    for c in [Compartment::BowTorpedo, Compartment::BowQuarters] {
        let mut m = CrewMember::new("m", CrewType::Sailor, 0, &rank);
        m.compartment = Some(c);
        crew.members.push(m);
    }
    crew.recompute();
    crew
}

/// The bow room's man's fatigue after ten minutes in `env`.
fn ten_minutes(env: &Env) -> f64 {
    let mut crew = crew();
    for _ in 0..(FATIGUE_RATE_SECONDS / DT).round() as u32 {
        crew.fatigue(env);
    }
    crew.members[0].fatigue
}

#[test]
fn a_submerged_boat_takes_the_bad_weather_term_in_calm_weather() {
    let calm_dived = ten_minutes(&Env::default());
    assert!((calm_dived - (0.04 + 0.02)).abs() < 1e-9, "{calm_dived}");
    let rough_dived = ten_minutes(&Env {
        rough: true,
        ..Env::default()
    });
    assert!((rough_dived - calm_dived).abs() < 1e-12);
    // Surfaced only in a wind above the limit.
    let calm_up = ten_minutes(&Env {
        surfaced: true,
        ..Env::default()
    });
    assert!((calm_up - 0.03).abs() < 1e-9, "{calm_up}");
    let rough_up = ten_minutes(&Env {
        surfaced: true,
        rough: true,
        ..Env::default()
    });
    assert!((rough_up - 0.05).abs() < 1e-9, "{rough_up}");
}

#[test]
fn no_fatigue_gain_past_the_damage_limit() {
    let at = |damage: f64, surfaced: bool| {
        let mut station_damage = [0.0; COMPARTMENTS];
        station_damage[Compartment::BowTorpedo.id()] = damage;
        ten_minutes(&Env {
            surfaced,
            station_damage,
            ..Env::default()
        })
    };
    // Damage + RegularFactor (0.01) above 0.5: nothing gained, dived or surfaced.
    assert_eq!(at(0.495, false), 0.0);
    assert_eq!(at(0.6, true), 0.0);
    // At or below it the man tires as usual.
    assert!((at(0.49, false) - 0.06).abs() < 1e-9);
    assert!((at(0.3, true) - 0.03).abs() < 1e-9);
    // Another station's damage does not stop him.
    let mut station_damage = [0.0; COMPARTMENTS];
    station_damage[Compartment::SternTorpedo.id()] = 1.0;
    let other = ten_minutes(&Env {
        station_damage,
        ..Env::default()
    });
    assert!((other - 0.06).abs() < 1e-9);
    // The quarters rest whatever their damage.
    let mut crew = crew();
    crew.members[1].fatigue = 0.3;
    let mut station_damage = [0.0; COMPARTMENTS];
    station_damage[Compartment::BowQuarters.id()] = 0.9;
    crew.fatigue(&Env {
        station_damage,
        ..Env::default()
    });
    assert!(crew.members[1].fatigue < 0.3);
}

#[test]
fn a_fit_man_moved_into_a_station_gains_its_first_regular_factor_once() {
    let env = Env {
        surfaced: true,
        ..Env::default()
    };
    let mut crew = crew();
    let man = 1u16;
    let to = Compartment::CommandRoom;
    assert_eq!(
        crew.command(CrewCommand::MoveMember { member: man, to }, &env),
        Ok(())
    );
    assert!((crew.members[1].fatigue - 0.01).abs() < 1e-12);
    // A second move into the same station: refused, nothing gained; put there again
    // directly, nothing either.
    assert_eq!(
        crew.command(CrewCommand::MoveMember { member: man, to }, &env),
        Err(CrewRefusal::SameCompartment)
    );
    crew.put(man, to);
    assert!((crew.members[1].fatigue - 0.01).abs() < 1e-12);
    // To the quarters: no gain.
    crew.put(man, Compartment::BowQuarters);
    assert!((crew.members[1].fatigue - 0.01).abs() < 1e-12);
    // Capped at the ceiling (0.5).
    crew.members[1].fatigue = 0.495;
    crew.put(man, Compartment::RadioRoom);
    assert_eq!(crew.members[1].fatigue, 0.5);
    // A wounded man and a holder of the high decorations gain nothing.
    let mut crew = self::crew();
    crew.members[1].health = Health::Wounded;
    crew.put(man, to);
    assert_eq!(crew.members[1].fatigue, 0.0);
    let mut crew = self::crew();
    crew.members[1].fatigue_immune = true;
    crew.put(man, to);
    assert_eq!(crew.members[1].fatigue, 0.0);
}
