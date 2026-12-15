//! The crew page's six arrangement squares: one click moves the whole crew into the
//! rooms a situation needs (`documentation/simulation/crew.md`, "Arrangements").
//!
//! The per-arrangement room lists are [`Arrangement::plan`], *our choices* from the
//! observer's account (`notes/observed/crew/crew-screen.md`); the places, qualifications and
//! effects they work on are the data's.

use super::model::Env;
use super::{Compartment, CrewType, EfficiencyLevel};
use crate::crew::Crew;

use Compartment as C;

/// One of the six squares at the crew page's bottom right (menu strings 423..428).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arrangement {
    /// 423: the damage-control team and the posts a damaged boat needs; any time.
    DamageControl,
    /// 424: torpedo rooms and sensors manned; submerged only.
    SubmergedAttack,
    /// 425: a skeleton crew, the rest in the bunks; submerged only.
    SubmergedCruise,
    /// 426: the watch, the guns and the bow room; surfaced only.
    SurfaceAttack,
    /// 427: a light watch, more men resting; surfaced only.
    SurfaceCruise,
    /// 428: the gun crews first; surfaced only.
    SurfaceAntiAir,
}

/// When a room is wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    Always,
    Surfaced,
    Dived,
}

/// The rooms of one arrangement.
struct Plan {
    /// Rooms to man, most needed first (men are drawn best-suited first).
    fill: &'static [(Compartment, When)],
    /// Rooms whose men may be drawn into the `fill` rooms (the quarters always may).
    from: &'static [Compartment],
    /// Rooms emptied to the quarters first.
    rest: &'static [Compartment],
}

impl Arrangement {
    /// The six squares in menu-string order (423..428).
    pub const ALL: [Arrangement; 6] = [
        Arrangement::DamageControl,
        Arrangement::SubmergedAttack,
        Arrangement::SubmergedCruise,
        Arrangement::SurfaceAttack,
        Arrangement::SurfaceCruise,
        Arrangement::SurfaceAntiAir,
    ];

    /// The arrangement of a square's menu string (423..428).
    pub fn from_string_id(id: u32) -> Option<Self> {
        let k = usize::try_from(id.checked_sub(423)?).ok()?;
        Self::ALL.get(k).copied()
    }

    /// The square's menu string.
    pub fn string_id(self) -> u32 {
        423 + Self::ALL.iter().position(|&a| a == self).unwrap_or(0) as u32
    }

    /// The square works in this state (damage control: always; the submerged ones only
    /// dived, the surface ones only surfaced).
    pub fn available(self, surfaced: bool) -> bool {
        match self {
            Arrangement::DamageControl => true,
            Arrangement::SubmergedAttack | Arrangement::SubmergedCruise => !surfaced,
            _ => surfaced,
        }
    }

    /// The room lists (our reading of the observer's account).
    fn plan(self) -> Plan {
        use When::{Always, Dived, Surfaced};
        match self {
            Arrangement::DamageControl => Plan {
                fill: &[
                    (C::CommandRoom, Always),
                    (C::DamageControl, Always),
                    (C::RadioRoom, Always),
                    (C::DieselEngines, Surfaced),
                    (C::ElectricEngines, Dived),
                    (C::Bridge, Surfaced),
                ],
                from: &[C::BowTorpedo, C::SternTorpedo, C::DeckGun, C::Flak],
                rest: &[],
            },
            Arrangement::SubmergedAttack => Plan {
                fill: &[
                    (C::CommandRoom, Always),
                    (C::RadioRoom, Always),
                    (C::ElectricEngines, Always),
                    (C::BowTorpedo, Always),
                    (C::SternTorpedo, Always),
                    (C::DamageControl, Always),
                ],
                from: &[C::DieselEngines, C::Bridge, C::DeckGun, C::Flak],
                rest: &[],
            },
            Arrangement::SubmergedCruise => Plan {
                fill: &[
                    (C::CommandRoom, Always),
                    (C::RadioRoom, Always),
                    (C::ElectricEngines, Always),
                ],
                from: &[],
                rest: &[
                    C::BowTorpedo,
                    C::SternTorpedo,
                    C::DamageControl,
                    C::DieselEngines,
                    C::Bridge,
                    C::DeckGun,
                    C::Flak,
                ],
            },
            Arrangement::SurfaceAttack => Plan {
                fill: &[
                    (C::Bridge, Always),
                    (C::CommandRoom, Always),
                    (C::RadioRoom, Always),
                    (C::BowTorpedo, Always),
                    (C::DeckGun, Always),
                    (C::DieselEngines, Always),
                ],
                from: &[C::ElectricEngines, C::SternTorpedo],
                rest: &[],
            },
            Arrangement::SurfaceCruise => Plan {
                fill: &[
                    (C::Bridge, Always),
                    (C::DieselEngines, Always),
                    (C::CommandRoom, Always),
                    (C::RadioRoom, Always),
                ],
                from: &[],
                rest: &[
                    C::DeckGun,
                    C::Flak,
                    C::BowTorpedo,
                    C::SternTorpedo,
                    C::DamageControl,
                    C::ElectricEngines,
                ],
            },
            Arrangement::SurfaceAntiAir => Plan {
                fill: &[
                    (C::Flak, Always),
                    (C::DeckGun, Always),
                    (C::Bridge, Always),
                    (C::DieselEngines, Always),
                ],
                from: &[
                    C::BowTorpedo,
                    C::SternTorpedo,
                    C::ElectricEngines,
                    C::DamageControl,
                ],
                rest: &[],
            },
        }
    }
}

impl Crew {
    /// Carries out an arrangement: an arrangement of the other state does nothing (no
    /// message); rooms the boat lacks are skipped; the guns are skipped in a sea too rough
    /// to man them.
    pub(super) fn arrange(&mut self, a: Arrangement, env: &Env) {
        if !a.available(env.surfaced) {
            return;
        }
        let plan = a.plan();
        let targets: Vec<(Compartment, bool)> = plan
            .fill
            .iter()
            .filter(|(c, when)| {
                self.layout.has(*c)
                    && match when {
                        When::Always => true,
                        When::Surfaced => env.surfaced,
                        When::Dived => !env.surfaced,
                    }
                    && (!c.is_outside() || env.surfaced)
                    && !(c.is_gun() && env.guns_rough)
            })
            .map(|(c, _)| (*c, *c == C::DamageControl))
            .collect();
        let wanted = |c: Compartment| targets.iter().any(|t| t.0 == c);
        // The rooms to empty: men go to the quarters while there is room there.
        for &room in plan.rest.iter().filter(|c| !wanted(**c)) {
            for i in self.members_in(room) {
                if !self.members[usize::from(i)].alive() {
                    continue;
                }
                let Some(q) = self.free_quarters() else {
                    break;
                };
                self.put(i, q);
            }
        }
        let from = |c: Compartment| c.is_quarters() || (plan.from.contains(&c) && !wanted(c));
        for &(room, full) in &targets {
            while self.free(room) > 0 && (full || self.status(room).level < EfficiencyLevel::Normal)
            {
                let Some(i) = self.best_man(room, from, true) else {
                    break;
                };
                self.put(i, room);
            }
        }
    }
}

/// The bridge officer leads the watch and is not drawn away.
pub(super) fn is_leader(m: &super::CrewMember) -> bool {
    m.compartment == Some(C::Bridge) && m.crew_type == CrewType::Officer
}

#[cfg(test)]
mod tests {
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
            let mut m =
                CrewMember::new(format!("m{i}"), CrewType::Sailor, 0, &RankParams::default());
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
            c.arrange(Arrangement::DamageControl, &env(surfaced));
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
        c.arrange(Arrangement::SubmergedAttack, &env(false));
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
        c.arrange(Arrangement::SubmergedCruise, &env(false));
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
    fn surface_attack_mans_watch_guns_and_bow_room_from_the_idle_rooms() {
        let mut c = crew(true);
        c.members[0].compartment = Some(C::ElectricEngines);
        c.members[1].compartment = Some(C::SternTorpedo);
        c.recount();
        c.arrange(Arrangement::SurfaceAttack, &env(true));
        for room in [
            C::Bridge,
            C::CommandRoom,
            C::RadioRoom,
            C::BowTorpedo,
            C::DeckGun,
            C::DieselEngines,
        ] {
            assert!(men(&c, room) > 0, "{room:?}");
        }
    }

    #[test]
    fn surface_cruise_keeps_a_light_watch_and_rests_the_rest() {
        let mut c = crew(true);
        for (k, room) in [C::DeckGun, C::Flak, C::BowTorpedo, C::DamageControl]
            .into_iter()
            .enumerate()
        {
            c.members[k].compartment = Some(room);
        }
        c.recount();
        c.arrange(Arrangement::SurfaceCruise, &env(true));
        for room in [C::DeckGun, C::Flak, C::BowTorpedo, C::DamageControl] {
            assert_eq!(men(&c, room), 0, "{room:?}");
        }
        for room in [C::Bridge, C::DieselEngines, C::CommandRoom] {
            assert!(men(&c, room) > 0, "{room:?}");
        }
    }

    #[test]
    fn anti_air_mans_the_guns_first_and_skips_them_in_rough_water() {
        let mut c = crew(true);
        c.arrange(Arrangement::SurfaceAntiAir, &env(true));
        assert!(men(&c, C::Flak) > 0 && men(&c, C::DeckGun) > 0 && men(&c, C::Bridge) > 0);
        let mut c = crew(true);
        let rough = Env {
            guns_rough: true,
            ..env(true)
        };
        c.arrange(Arrangement::SurfaceAntiAir, &rough);
        assert_eq!(men(&c, C::Flak) + men(&c, C::DeckGun), 0);
        assert!(men(&c, C::Bridge) > 0);
    }

    #[test]
    fn missing_rooms_are_skipped() {
        let mut c = crew(false);
        c.arrange(Arrangement::SurfaceAttack, &env(true));
        assert_eq!(men(&c, C::SternTorpedo) + men(&c, C::DeckGun), 0);
        assert!(men(&c, C::Bridge) > 0 && men(&c, C::BowTorpedo) > 0);
        c.arrange(Arrangement::SurfaceAntiAir, &env(true));
        assert_eq!(men(&c, C::Flak), 0);
    }

    #[test]
    fn the_bridge_officer_is_not_drawn_away() {
        let mut c = crew(true);
        c.members[0].crew_type = CrewType::Officer;
        c.members[0].compartment = Some(C::Bridge);
        c.recount();
        c.arrange(Arrangement::DamageControl, &env(true));
        assert_eq!(c.members[0].compartment, Some(C::Bridge));
    }
}
