//! The gun crews' orders.

use super::*;

/// Applies a gun order.
pub fn apply_order(state: &mut SimState, order: Order, events: &mut Vec<SimEvent>) {
    let Command::Guns(cmd) = order.command else {
        return;
    };
    let id = order.unit;
    if state.player() == Some(id) {
        state.guns.set_player(id);
    }
    let _ = events;
    match cmd {
        GunCommand::Man { station, manned } => {
            if state.crew.get(id).is_some() {
                let c = station.compartment();
                let command = if manned {
                    CrewCommand::Man(c)
                } else {
                    CrewCommand::ToQuarters(c)
                };
                let _ = crate::crew::apply_command(state, id, command);
            }
            let surfaced = state
                .bodies
                .get(id.index())
                .is_some_and(SubmarineParams::surfaced);
            // Above the boat's storm limit the crew will not man the guns (one cutoff, no
            // gradual penalty; the observer, 2026-12-12, from play); men already at the guns
            // stay ([`usable`]).
            let rough = manned && guns_too_rough(state, id);
            if rough {
                tracing::debug!(?id, ?station, "too rough to man the guns");
            }
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                let was = r.manned[station.index()];
                r.manned[station.index()] = manned && surfaced && (!rough || was);
            }
        }
        GunCommand::Target { station, target } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.ordered[station.index()] = target;
                if target.is_some() {
                    r.site[station.index()] = None;
                }
            }
        }
        GunCommand::TargetSite { station, site } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.site[station.index()] = site;
                if site.is_some() {
                    r.ordered[station.index()] = None;
                }
            }
        }
        GunCommand::Mode { station, mode } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.mode[station.index()] = mode;
            }
        }
        GunCommand::Range { station, range } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.laid[station.index()] = range.map(|m| m.clamp(0.0, 20_000.0));
            }
        }
        GunCommand::Engage { station, range } => {
            let crew = state.guns.crew;
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.engage[station.index()] =
                    range.map(|m| crew.engage_range(station, m).clamp(0.0, 20_000.0));
            }
        }
        GunCommand::Aim { station, aim } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.aim[station.index()] = aim;
            }
        }
        GunCommand::AirTargets { priority } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.air = priority;
            }
        }
        GunCommand::Lay { station, lay } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                let h = &mut r.hand[station.index()];
                *h = lay.map(|lay| match *h {
                    // The same mount keeps its present elevation and trigger.
                    Some(was) if was.lay.mount == lay.mount => hand::Hand { lay, ..was },
                    _ => hand::Hand {
                        lay,
                        elevation: 0.0,
                        trigger: Tick(0),
                    },
                });
            }
        }
        GunCommand::Fire { station } => {
            let until = Tick(state.tick.0 + (TRIGGER_HOLD / DT).round() as u64);
            if let Some(r) = state.guns.rows.get_mut(id.index())
                && let Some(h) = r.hand[station.index()].as_mut()
            {
                h.trigger = until;
            }
        }
        GunCommand::Ammo { station, ammo } => {
            if let Some(r) = state.guns.rows.get_mut(id.index()) {
                r.ammo[station.index()] = Some(ammo);
                for m in r.mounts.iter_mut().filter(|m| m.station == station) {
                    let has = m
                        .gun
                        .ammo
                        .iter()
                        .zip(&m.ammo)
                        .any(|(a, &n)| a.kind == ammo && n > 0);
                    if has {
                        m.change_ammo(ammo);
                    }
                }
            }
        }
    }
}
