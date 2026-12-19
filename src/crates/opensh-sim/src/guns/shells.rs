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
                let _ = crate::damage::shell_hit(
                    state,
                    t,
                    point,
                    charge,
                    s.damage.penetration,
                    area,
                    events,
                );
                hit_mount(state, s.shooter, t, charge, k as u64);
            }
            // A round on a dived boat's raised mast: the periscope alone takes it.
            (ShellOutcome::Mast { scope }, Some(t)) if state.units[t.index()].alive => {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ShellHit {
                        shooter: s.shooter,
                        target: t,
                        position: s.end,
                    },
                });
                let charge = state.damage.scale.charge(s.effect);
                crate::damage::mast_hit(state, t, u16::from(scope), charge, events);
            }
            // A round that met an aircraft in flight (`flak`): it bursts on it, its burst
            // reaching any other aircraft close by.
            (ShellOutcome::Aircraft, Some(t)) if state.units[t.index()].alive => {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ShellHit {
                        shooter: s.shooter,
                        target: t,
                        position: s.end,
                    },
                });
                flak::burst_on_aircraft(state, &s, Some(t), events);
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
            // An air burst (its fuse or the end of its range): the burst reaches the
            // aircraft within its radius.
            (ShellOutcome::Air | ShellOutcome::Flak, _) => {
                let mut s = s;
                if let Some(f) = s.flight.filter(|_| s.outcome == ShellOutcome::Flak) {
                    s.end = f.at;
                }
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ShellBurst {
                        position: s.end,
                        air: true,
                    },
                });
                flak::burst_on_aircraft(state, &s, None, events);
            }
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

/// The guns' per-tick buffers (`scratch`): the rounds landing this tick; the player boats
/// and whether each one's deck and flak guns fired, and one unit's flak mounts' crew
/// factors (`firing::update`).
#[derive(Default)]
pub(crate) struct ShellScratch {
    landing: Vec<Shell>,
    pub(super) players: Vec<UnitId>,
    pub(super) firing: Vec<[bool; 2]>,
    pub(super) flak: Vec<Option<f64>>,
}
