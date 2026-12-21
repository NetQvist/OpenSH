//! The crew page's six arrangement squares: one click moves the whole crew into the
//! rooms a situation needs (`documentation/simulation/crew.md`, "Arrangements").
//!
//! The per-arrangement room lists are `Arrangement::plan`, *our choices*; the places,
//! qualifications and effects they work on are the data's.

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

/// Flooding share from which an arrangement leaves a room alone ("practically full of
/// water": the observer, 2026-12-15, about 99 %; a badly hurt or half-flooded room still
/// gets men). Not the repair work's limit (`damage::repair::INACCESSIBLE_FLOODING`).
pub const SKIPPED_FLOODING: f64 = 0.99;

/// The rooms an arrangement skips: destroyed, or flooded to [`SKIPPED_FLOODING`].
pub(super) fn ruined_rooms(
    state: &crate::state::SimState,
    unit: crate::state::UnitId,
) -> Vec<Compartment> {
    state.damage.ruined_rooms(unit, SKIPPED_FLOODING)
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
                    (C::CommandRoom, Always),
                    (C::RadioRoom, Always),
                    (C::BowTorpedo, Always),
                    (C::DeckGun, Always),
                    (C::DieselEngines, Always),
                ],
                from: &[C::ElectricEngines, C::SternTorpedo],
                rest: &[C::Bridge],
            },
            Arrangement::SurfaceCruise => Plan {
                fill: &[(C::Bridge, Always)],
                from: &[],
                rest: &[C::DeckGun, C::Flak],
            },
            Arrangement::SurfaceAntiAir => Plan {
                fill: &[(C::Flak, Always)],
                from: &[],
                rest: &[C::Bridge],
            },
        }
    }
}

impl Crew {
    /// Carries out an arrangement: an arrangement of the other state does nothing (no
    /// message); rooms the boat lacks are skipped; the guns are skipped in a sea too rough
    /// to man them.
    pub(super) fn arrange(&mut self, a: Arrangement, env: &Env, skip: &[Compartment]) {
        if !a.available(env.surfaced) {
            return;
        }
        let plan = a.plan();
        let targets: Vec<(Compartment, bool)> = plan
            .fill
            .iter()
            .filter(|(c, when)| {
                self.layout.has(*c)
                    && !skip.contains(c)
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

impl Crew {
    /// Moves every wounded man outside the quarters to a free bunk (`crew::update` runs it
    /// while fatigue is held: the time compression above the data's `3DRender`, *ours* for
    /// the trigger): in roster order, each to a quarters with a free slot that is not
    /// `skip` (destroyed or flooded), the one with a healthy medic first, else bow first
    /// (*ours*); while no bunk is free the rest stay. A wounded man holding a post (an
    /// officer's, or a radio-room place: [`Crew::post_holder`]) stays at it, since a wounded
    /// man still holds his post and his orders would otherwise be refused (*ours*). A moved
    /// man leaves the watch's and the engine crew's return lists. Returns the men moved.
    pub fn wounded_to_bunks(&mut self, skip: &[Compartment]) -> u32 {
        let holders: Vec<usize> = super::posts::Post::ALL
            .into_iter()
            .filter_map(|p| self.post_holder(p))
            .filter_map(|h| self.members.iter().position(|m| std::ptr::eq(m, h)))
            .collect();
        let wounded: Vec<u16> = self
            .members
            .iter()
            .enumerate()
            .filter(|(i, m)| {
                m.health == super::Health::Wounded
                    && m.compartment.is_some_and(|c| !c.is_quarters())
                    && !holders.contains(i)
            })
            .filter_map(|(i, _)| u16::try_from(i).ok())
            .collect();
        let mut moved = 0;
        for i in wounded {
            let Some(q) = self.free_bunk(skip) else {
                break;
            };
            self.put(i, q);
            self.watch_below.retain(|&k| k != i);
            self.engine_moved.retain(|&k| k != i);
            moved += 1;
        }
        moved
    }

    /// A quarters with a free slot that is not `skip`: one with a healthy medic (a petty
    /// officer or officer holding the qualification) first, else bow first.
    fn free_bunk(&self, skip: &[Compartment]) -> Option<Compartment> {
        let open: Vec<Compartment> = [C::BowQuarters, C::SternQuarters]
            .into_iter()
            .filter(|q| self.layout.has(*q) && !skip.contains(q) && self.free(*q) > 0)
            .collect();
        let medic = |q: Compartment| {
            self.members.iter().any(|m| {
                m.compartment == Some(q)
                    && m.health == super::Health::Healthy
                    && m.crew_type != CrewType::Sailor
                    && m.has(super::Qualification::Medic)
            })
        };
        open.iter()
            .copied()
            .find(|q| medic(*q))
            .or(open.first().copied())
    }
}

/// The bridge officer leads the watch and is not drawn away.
pub(super) fn is_leader(m: &super::CrewMember) -> bool {
    m.compartment == Some(C::Bridge) && m.crew_type == CrewType::Officer
}

#[cfg(test)]
mod tests;
