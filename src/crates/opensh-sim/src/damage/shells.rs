//! Shell hits: structure, holes at the waterline, compartments, items and fire damage (part
//! of [`super`]).

use super::*;

/// Share of a shell's charge that counts against a surface ship's hull girder: a shell
/// bursts in the side plating or the superstructure, not under the keel as a torpedo does.
/// *Guess.*
pub const SHELL_STRUCTURE: f64 = 0.1;

/// Share of a shell's charge one exposed item takes (the bridge's and the guns' equipment
/// on the tower or the casing, struck directly). *Guess*, fitted to the observation (by an
/// agent playing the original stock game, 2026-12-12) of a boat shelled for ten minutes
/// at 900 m: the deck gun and the bridge items were damaged, not destroyed, and repaired.
pub const SHELL_EXPOSED_ITEM: f64 = 0.25;
/// Share of a shell's charge the one item inside a boat's compartment takes from a round
/// that strikes it at or below the water line. *Guess* (the compartment itself takes the
/// round's effect, [`shell_compartment_damage`]).
pub const SHELL_BELOW_WATER: f64 = 0.1;

/// The damage (charge units) a shell that passes the hull's armour by `share` does to the
/// boat compartment it strikes (the strip at the waterline or below): its effect on the
/// zone's `HitPoints` scale (*data*: the zones' `Multiplier` is 1 for every boat
/// compartment in all three sets and no other hole or flooding factor exists), so an
/// effect of 40 takes a fifth of a stock compartment (200 points).
pub(super) fn shell_compartment_damage(scale: &EffectScale, charge: f64, share: f64) -> f64 {
    share * scale.effect(charge) * ZONE_HP_SCALE
}
/// Height above a boat's waterline (m) under which a shell hit counts as at the waterline
/// (it can open the compartment to the sea, [`shell_hole`]). *Guess* (the plating at the
/// waterline, the swell's few decimetres).
pub const SHELL_WATERLINE_HOLE: f64 = 0.2;
/// **Stopgap, not a value**: shells wear a boat's hull by at most this share of its hit
/// points per minute since the first hit (plus one minute). With the armour rule and the
/// data's effects OAE's merchant guns still sank the boat in 4–9 min on three seeds of four
/// where the observer (2026-12-12) has OAE badly hurt in 3–5 min next to an armed merchant;
/// this holds the hull to about 0.6 at 3 min and 0.4 at 5 min. To be replaced once an OAE
/// shelling run is observed (`open-values.md`).
pub const SHELL_WEAR_STOPGAP: f64 = 0.1;
/// Height above a boat's water line (m) below which a round reaches the pressure hull
/// (holes it and its compartment, as below the water). *Guess*, fitted (with the AI
/// guns' ranging, `guns::AI_RANGING_START`) to the observation of a stock merchant
/// shelling a surfaced boat at 900 m (by an agent playing the original stock game,
/// 2026-12-12): 10–17 % of the hull lost in ten minutes (was 0.5 m: 0–9 %).
pub const SHELL_WATERLINE_BAND: f64 = 0.8;

/// A shell hit (`guns`, `land`): `charge` on the damage model's scale (the `AmmoDamageInfo`
/// effect through the data's [`EffectScale`]), `penetration` its `AP`
/// (a boat's hull counts it only when that reaches the hull's armour), a hole of `hole_area` m² at
/// `position` if it is within [`BREACH_MAX_HEIGHT`] of the sea, no critical roll and no
/// girder rule. Ships take [`SHELL_STRUCTURE`] of the charge as structural damage; so do
/// submarines. A boat's round strikes one place ([`boat_shell_hit`]): below the water line
/// the compartment and one item in it take [`SHELL_BELOW_WATER`] of the charge and the
/// hole becomes a leak
/// (`DISCHARGE · A · √(2g·max(depth, 1 m))`, *Torricelli; the 1 m floor a guess*); above
/// it the round bursts in the casing or the tower: one exposed item there (the tower's
/// bridge and flak items, the casing's deck gun) takes [`SHELL_EXPOSED_ITEM`] of the
/// charge, or one item inside [`SHELL_STRUCTURE`], and the compartment under it
/// [`SHELL_STRUCTURE`], never past destruction (a hole above the water does not flood
/// it). Emits `Damaged`.
pub(crate) fn shell_hit(
    state: &mut SimState,
    unit: UnitId,
    position: DVec3,
    charge: f64,
    penetration: f64,
    hole_area: f64,
    events: &mut Vec<SimEvent>,
) {
    let i = unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) || charge <= 0.0 {
        return;
    }
    let Some(hull) = state.damage.rows[i].hull else {
        return;
    };
    // Shells start no fires on a boat (*guess*: none in the observed ten minutes of
    // shelling; a boat carries little that burns above the pressure hull).
    if !hull.submarine {
        crate::fire::hit(state, unit, position, charge);
    }
    let tick = state.tick;
    let body = state.bodies[i];
    let (_, along, across) = hull_relation(&body, &hull.dims, position);
    let row = &mut state.damage.rows[i];
    if let (Some(m), Some(flood)) = (hull.ship, row.flood.as_mut()) {
        row.damage += charge * SHELL_STRUCTURE;
        if position.y <= BREACH_MAX_HEIGHT && hole_area > 0.0 {
            let half = (hole_area / std::f64::consts::PI).sqrt();
            let height = position.y - body.position.y + m.draft;
            flood.breach(&m, along, half, hole_area, height, across);
        }
        if row.damage >= hull.hit_points && !row.broken {
            row.broken = true;
            row.damage = hull.hit_points;
            flood.break_hull(&m, along);
        }
    } else {
        // A boat's hull worn to its hit points by shells is holed beyond saving: every
        // compartment floods (below, as a broken hull).
        // How much of a shell gets through a boat's hull: its penetration against the
        // hull's armour × the factor, the equipment rule (`equipment::Penetration::share`;
        // *data*: the round's `AmmoDamageInfo` `AP`, the hull's `ColisionableObject`
        // `ArmorLevel`, `Zones.cfg` "armour compared with the projectile's penetration",
        // `Armor Level Factor` 4, `Penetration Threshold` 0.2). Stock VIIC 25 × 4 = 100:
        // 20 mm (AP 9) nothing, the 4.7-inch (25) a quarter, the 8-inch (50) half; the
        // packs' 10 × 4 = 40. Short of the threshold only what stands outside the pressure
        // hull is hurt (the observer, 2026-12-12; 2026-12-13: stock shore batteries hurt the
        // hull, which the damage effect against 100 never allowed).
        let share = state.damage.hull_share(unit, penetration);
        let scale = state.damage.scale;
        let row = &mut state.damage.rows[i];
        let pierced = share > 0.0;
        // A hit on the tower or the deck casing hurts the gear and the men there, not the
        // hull: only a round in the strip of upper hull at the waterline
        // (`SHELL_WATERLINE_BAND`) or below lands in a hull compartment (the observer,
        // 2026-12-13: hull integrity falls only when a round that passes the armour lands
        // in a hull compartment).
        let in_hull = position.y < SHELL_WATERLINE_BAND;
        if pierced && hull.submarine && in_hull {
            // On the data's scale: the round's effect against the hull's points
            // (`HULL_POINT_HIT_POINTS`), held to the stopgap wear rate.
            let effect = scale.effect(charge);
            let wear = share * effect * HULL_POINT_HIT_POINTS;
            let start = *row.shell_start.get_or_insert(tick);
            let minutes = (tick.0 - start.0) as f64 * DT / 60.0 + 1.0;
            let allowed = SHELL_WEAR_STOPGAP * hull.hit_points * minutes - row.shell_wear;
            let wear = wear.min(allowed.max(0.0));
            row.shell_wear += wear;
            row.damage += wear;
        } else if pierced && !hull.submarine {
            row.damage += charge * SHELL_STRUCTURE;
        }
        let c = row
            .compartment_at(along)
            .unwrap_or_else(|| compartment_along(&hull, along));
        if hull.submarine {
            let roll = unit_random(
                state.seed,
                tick,
                unit,
                Stream::BoatShellHit.salt()
                    ^ position.x.to_bits()
                    ^ position.z.to_bits().rotate_left(21),
            );
            let row = &mut state.damage.rows[i];
            let shell = BoatShell {
                c,
                height: position.y,
                charge,
                share,
                roll,
                scale: state.damage.scale,
            };
            boat_shell_hit(row, unit, shell, tick, events);
        }
        let row = &mut state.damage.rows[i];
        // A boat: a hole by the zones' flooding rule ([`shell_hole`]); otherwise a plain
        // leak under the water.
        let opened = if hull.submarine {
            pierced
                && position.y < SHELL_WATERLINE_HOLE
                && shell_hole(row, c, shell_compartment_damage(&scale, charge, share))
        } else if position.y < 0.0 && pierced && hole_area > 0.0 {
            let head = (-position.y).max(1.0);
            let pf = repair::pressure_factor(keel_of(row, &body));
            row.leak[c] += ship::DISCHARGE * hole_area * (2.0 * 9.81 * head).sqrt() / pf;
            true
        } else {
            false
        };
        if opened {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::Leak {
                    unit,
                    compartment: c as u8,
                },
            });
        }
        if row.damage >= hull.hit_points && !row.broken {
            row.broken = true;
            row.damage = hull.hit_points;
            for k in 0..hull.compartments {
                row.inflow[k] += row.capacity[k] / BROKEN_FILL_TIME;
            }
        }
    }
    events.push(SimEvent {
        tick,
        kind: SimEventKind::Damaged {
            unit,
            integrity: state.damage.integrity(unit),
        },
    });
}

/// Index of the compartment (stern first) `along` metres forward of midships.
pub(super) fn compartment_along(hull: &Hull, along: f64) -> usize {
    let seg = hull.dims.length / hull.compartments as f64;
    (((along + hull.dims.length / 2.0) / seg).floor() as isize)
        .clamp(0, hull.compartments as isize - 1) as usize
}

/// The pressure-hull compartment (stern first) of a boat under `position` (mission frame),
/// `None` for other units.
pub(crate) fn boat_compartment(state: &SimState, unit: UnitId, position: DVec3) -> Option<usize> {
    let row = state.damage.rows.get(unit.index())?;
    let hull = row.hull?;
    if !hull.submarine {
        return None;
    }
    let (_, along, _) = hull_relation(&state.bodies[unit.index()], &hull.dims, position);
    row.compartment_at(along)
}

/// A shell hit at the waterline on boat compartment `c` (the observer, 2026-12-13): the
/// compartment damage it did (`structure`, charge units) adds to the compartment's
/// waterline damage, its hole ([`Row::open_to_sea`], shared with the depth-charge shock;
/// hits higher up never add to it); water comes in by the zones' rule
/// ([`Row::hole_inflow`]: once the waterline damage's share passes `Critic Flotation`, at
/// that share × the volume / `FloodingTime`; a wrecked compartment floods anyway). True
/// when water starts coming in.
pub(super) fn shell_hole(row: &mut Row, c: usize, structure: f64) -> bool {
    if c >= row.zone_damage.len() {
        return false;
    }
    let before = row.hole_inflow(c) > 0.0;
    row.open_to_sea(c, structure);
    !before && row.hole_inflow(c) > 0.0
}

/// Damage `inside` (charge units) to boat compartment `c` and the equipment in it, and
/// `outside` to the equipment of the locations over it (bridge, guns:
/// [`equipment::host_index`]); destroys the compartment past its hit points (it floods in
/// its flooding time). `SystemDamaged` once per aggregate system hit, `EquipmentDamaged`
/// when an item's status changes.
pub(super) fn compartment_hit(
    row: &mut Row,
    unit: UnitId,
    c: usize,
    inside: f64,
    outside: f64,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    if c >= row.zone_damage.len() {
        return;
    }
    let was = row.zone_damage[c];
    row.zone_damage[c] += inside;
    report_compartment(row, unit, c, was, tick, events);
    let zone = *row.zone(c);
    if !row.destroyed[c] && row.zone_damage[c] >= zone.hit_points * ZONE_HP_SCALE {
        row.destroyed[c] = true;
        row.inflow[c] += row.capacity[c] / zone.flooding_time.max(1.0);
        events.push(SimEvent {
            tick,
            kind: SimEventKind::CompartmentDestroyed {
                unit,
                compartment: c as u8,
            },
        });
    }
    let mut hit_systems: Vec<BoatSystem> = Vec::new();
    for k in 0..row.equipment.len() {
        let loc = row.equipment[k].location;
        if equipment::host_index(loc) != Some(c) || row.item_destroyed[k] {
            continue;
        }
        let e = if equipment::hull_index(loc).is_some() {
            inside
        } else {
            outside
        };
        let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
        if e <= 0.0 || row.item_damage[k] >= cap {
            continue;
        }
        row.item_damage[k] = (row.item_damage[k] + e).min(cap);
        if row.item_damage[k] >= cap && row.equipment[k].destructible {
            row.item_destroyed[k] = true;
        }
        if let Some(s) = row.equipment[k].system
            && !hit_systems.contains(&s)
        {
            hit_systems.push(s);
        }
        report_item(row, unit, k, tick, events);
    }
    for system in hit_systems {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::SystemDamaged {
                unit,
                system,
                health: row.system_health(system),
            },
        });
    }
}

/// One shell on a boat for [`boat_shell_hit`]: compartment `c`, `height` above the sea,
/// effective `charge`, the `share` through the hull's armour (0: none), the item `roll`
/// and the data's effect `scale`.
#[derive(Debug, Clone, Copy)]
pub(super) struct BoatShell {
    c: usize,
    height: f64,
    charge: f64,
    share: f64,
    roll: f64,
    scale: EffectScale,
}

/// One shell on boat compartment `c` (see [`shell_hit`]) at `height` above the sea:
/// the structure share and one item, picked by `roll` (0..1) among the places the round
/// can reach: on the tower (above the casing) the bridge and flak items, on the casing
/// the deck gun over `c` and the items inside, below the water the items inside.
pub(super) fn boat_shell_hit(
    row: &mut Row,
    unit: UnitId,
    shell: BoatShell,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    use crate::crew::Compartment;
    let BoatShell {
        c,
        height,
        charge,
        share,
        roll,
        scale,
    } = shell;
    // `share`: what gets through the hull's armour (0: nothing).
    let pierced = share > 0.0;
    if c >= row.zone_damage.len() {
        return;
    }
    // Rounds at or near the water line reach the pressure hull (`SHELL_WATERLINE_BAND`).
    let below = height < SHELL_WATERLINE_BAND;
    let tower = height > crate::guns::BOAT_DECK;
    let exposed = |loc: Compartment| {
        matches!(
            loc,
            Compartment::Bridge | Compartment::Flak | Compartment::DeckGun
        )
    };
    // What stands on the casing itself: the deck gun. The bridge's and the flak's gear sit
    // on the tower, out of reach of a round striking the casing or the hull's side under
    // it (the observation of a stock merchant shelling a surfaced boat, by an agent
    // playing the original stock game: the reports were mostly rooms and their machinery).
    let on_casing = |loc: Compartment| loc == Compartment::DeckGun;
    let candidates: Vec<usize> = (0..row.equipment.len())
        .filter(|&k| !row.item_destroyed[k])
        .filter(|&k| {
            let loc = row.equipment[k].location;
            if tower {
                matches!(loc, Compartment::Bridge | Compartment::Flak)
            } else if !pierced {
                // Short of the armour: only what stands on the casing.
                equipment::host_index(loc) == Some(c) && on_casing(loc)
            } else if below {
                equipment::hull_index(loc) == Some(c)
            } else {
                equipment::host_index(loc) == Some(c)
                    && (on_casing(loc) || equipment::hull_index(loc) == Some(c))
            }
        })
        .collect();
    // Structure: the pressure hull under the burst; a tower hit leaves it whole (the
    // observer, 2026-12-13).
    let zone = *row.zone(c);
    let limit = zone.hit_points * ZONE_HP_SCALE;
    if pierced && below {
        let was = row.zone_damage[c];
        row.zone_damage[c] += shell_compartment_damage(&scale, charge, share);
        report_compartment(row, unit, c, was, tick, events);
    }
    // Otherwise the pressure hull holds, or the round burst on the tower or the casing:
    // no structure damage (the observer, 2026-12-13).
    if !row.destroyed[c] && row.zone_damage[c] >= limit {
        row.destroyed[c] = true;
        row.inflow[c] += row.capacity[c] / zone.flooding_time.max(1.0);
        events.push(SimEvent {
            tick,
            kind: SimEventKind::CompartmentDestroyed {
                unit,
                compartment: c as u8,
            },
        });
    }
    if candidates.is_empty() {
        return;
    }
    let k = candidates[((roll * candidates.len() as f64) as usize).min(candidates.len() - 1)];
    let amount = if below {
        charge * SHELL_BELOW_WATER
    } else if exposed(row.equipment[k].location) {
        charge * SHELL_EXPOSED_ITEM
    } else {
        charge * SHELL_STRUCTURE
    };
    // The item's own armour (the zone's `Armor Level`) holds off light rounds.
    let effect = scale.effect(charge);
    let amount = amount * row.penetration.share(row.equipment[k].armour, effect);
    if amount <= 0.0 {
        return;
    }
    let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
    row.item_damage[k] = (row.item_damage[k] + amount).min(cap);
    if row.item_damage[k] >= cap && row.equipment[k].destructible {
        row.item_destroyed[k] = true;
    }
    report_item(row, unit, k, tick, events);
    if let Some(system) = row.equipment[k].system {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::SystemDamaged {
                unit,
                system,
                health: row.system_health(system),
            },
        });
    }
}

/// `CompartmentDamaged` when boat compartment `c`'s structure, whole at `was`, took
/// damage (not once it is destroyed: `CompartmentDestroyed` says that).
pub(super) fn report_compartment(
    row: &Row,
    unit: UnitId,
    c: usize,
    was: f64,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    if was <= 0.0 && row.zone_damage[c] > 0.0 && !row.destroyed[c] {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::CompartmentDamaged {
                unit,
                compartment: c as u8,
            },
        });
    }
}

/// Reports a change of item `k`'s status: `EquipmentDamaged` when it got worse,
/// `EquipmentRepaired` when it is whole again.
pub(super) fn report_item(
    row: &mut Row,
    unit: UnitId,
    k: usize,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    let health =
        (1.0 - row.item_damage[k] / (row.equipment[k].hit_points * ZONE_HP_SCALE)).clamp(0.0, 1.0);
    let status = SystemStatus::of(health, row.item_destroyed[k]);
    let last = row.item_status[k];
    if status == last {
        return;
    }
    row.item_status[k] = status;
    let slot = row.equipment[k].slot;
    let kind = if status > last {
        SimEventKind::EquipmentDamaged {
            unit,
            slot,
            status,
            health,
        }
    } else if status == SystemStatus::Functional {
        SimEventKind::EquipmentRepaired { unit, slot }
    } else {
        return;
    };
    events.push(SimEvent { tick, kind });
}

/// Damage from a fire (`fire`): `amount` charge units against the hull girder (at
/// `along`, metres forward of midships, where it would break), and for a boat
/// compartment `compartment` also against that compartment and its systems. A girder
/// past its hit points breaks as under explosions, except a ship with keel data (her keel
/// decides, [`keel`]). Live units only.
pub(crate) fn fire_damage(
    state: &mut SimState,
    unit: UnitId,
    amount: f64,
    along: f64,
    compartment: Option<usize>,
    events: &mut Vec<SimEvent>,
) {
    let i = unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) || amount <= 0.0 {
        return;
    }
    let tick = state.tick;
    let keeled = state.damage.keel.of(unit).is_some();
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull else { return };
    if let Some(c) = compartment
        && hull.submarine
    {
        let c = row.nearest_present(c);
        compartment_hit(row, unit, c, amount, 0.0, tick, events);
    }
    row.damage += amount;
    if !keeled && row.damage >= hull.hit_points && !row.broken {
        row.broken = true;
        row.damage = hull.hit_points;
        if let (Some(m), Some(flood)) = (hull.ship, row.flood.as_mut()) {
            flood.break_hull(&m, along);
        } else {
            for k in 0..hull.compartments {
                row.inflow[k] += row.capacity[k] / BROKEN_FILL_TIME;
            }
        }
    }
}
