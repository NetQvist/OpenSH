//! Shells in flight landing: hits on units, aircraft and crews (part of [`super`]).

use super::*;

/// Applies the rounds that arrive this tick.
pub(super) fn land_shells(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    // The rounds arriving, in firing order; the rest stay in flight in their order.
    let mut now = std::mem::take(&mut state.scratch.guns.landing);
    now.clear();
    now.extend(state.guns.shells.extract_if(.., |s| s.impact.0 <= tick.0));
    for (k, s) in now.drain(..).enumerate() {
        match (s.outcome, s.target) {
            (ShellOutcome::Hull { local }, Some(t)) if state.units[t.index()].alive => {
                let tb = state.bodies[t.index()];
                let fwd = tb.forward();
                let right = DVec3::new(tb.heading.cos(), 0.0, tb.heading.sin());
                let p = tb.position + fwd * local.x + right * local.z;
                let point = DVec3::new(p.x, local.y, p.z);
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ShellHit {
                        shooter: s.shooter,
                        target: t,
                        position: point,
                    },
                });
                let charge = state.damage.scale.charge(s.effect);
                let calibre = state
                    .guns
                    .mounts(s.shooter)
                    .get(usize::from(s.mount))
                    .and_then(|m| m.gun.calibre());
                let d = hole_diameter(calibre, s.ammo, &s.damage);
                let area = std::f64::consts::PI * d * d / 4.0;
                let struck = crate::damage::shell_hit(
                    state,
                    t,
                    point,
                    charge,
                    s.damage.penetration,
                    area,
                    events,
                );
                wound_crew(state, t, struck, s.effect, k as u64);
                hit_mount(state, s.shooter, t, charge, k as u64);
            }
            (ShellOutcome::Aircraft, Some(t)) if state.units[t.index()].alive => {
                let position = state.bodies[t.index()].position;
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ShellHit {
                        shooter: s.shooter,
                        target: t,
                        position,
                    },
                });
                crate::air::hit(state, t, s.effect, Some(s.shooter), events);
            }
            (ShellOutcome::Site { site, hit: true }, _) => crate::land::shell_on_site(
                state,
                site as usize,
                s.shooter,
                s.end,
                s.effect,
                &s.damage,
                events,
            ),
            // On the ground beside the site: a burst where it falls, which wears the
            // sites within the round's reach (`land::near_miss`).
            (ShellOutcome::Site { hit: false, .. }, _) => {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ShellBurst {
                        position: s.end,
                        air: false,
                    },
                });
                crate::land::near_miss(state, s.end, s.effect, &s.damage, events);
            }
            (ShellOutcome::Air, _) => events.push(SimEvent {
                tick,
                kind: SimEventKind::ShellBurst {
                    position: s.end,
                    air: true,
                },
            }),
            _ => events.push(SimEvent {
                tick,
                kind: SimEventKind::ShellBurst {
                    position: DVec3::new(s.end.x, 0.0, s.end.z),
                    air: false,
                },
            }),
        }
    }
    state.scratch.guns.landing = now;
}

/// The guns' per-tick buffer (`scratch`): the rounds landing this tick.
#[derive(Default)]
pub(crate) struct ShellScratch {
    landing: Vec<Shell>,
}

/// A hit on a surfaced boat may wound a man where it strikes (`at`, the location
/// `damage::shell_hit` reports): on the tower the bridge watch, at the flak its crew, on
/// the deck casing the deck-gun crew and the men on deck (`crew::Crew::on_deck`), through
/// the pressure hull the men in that
/// compartment; nobody where the round was held off (`None`).
pub(crate) fn wound_crew(
    state: &mut SimState,
    t: UnitId,
    at: Option<Compartment>,
    effect: f64,
    salt: u64,
) {
    if state.units[t.index()].kind != UnitKind::Submarine
        || !SubmarineParams::surfaced(&state.bodies[t.index()])
    {
        return;
    }
    let Some(place) = at else {
        return;
    };
    let tick = state.tick;
    let seed = state.seed;
    let Some(crew) = state.crew.get_mut(t) else {
        return;
    };
    let chance = (WOUND_CHANCE * effect / 5.0).min(WOUND_CHANCE_MAX);
    if unit_random(seed, tick, t, Stream::Wound.salt() + salt) >= chance {
        return;
    }
    let mut men = crew.members_in(place);
    if place == Compartment::DeckGun {
        men.extend_from_slice(crew.on_deck());
    }
    if men.is_empty() {
        return;
    }
    let pick =
        (unit_random(seed, tick, t, Stream::WoundPick.salt() + salt) * men.len() as f64) as usize;
    let _ = crew.wound(men[pick.min(men.len() - 1)], WOUND_DAMAGE);
}
