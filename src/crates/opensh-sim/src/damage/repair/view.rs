//! What the damage screen shows of a boat.

use super::*;

/// The damage page of a boat (`None` for ships and units without a hull).
pub fn view(state: &SimState, id: UnitId) -> Option<BoatDamageView> {
    let row = state.damage.rows.get(id.index())?;
    let hull = row.hull.filter(|h| h.submarine)?;
    let env = Env::of(state, id);
    let pf = pressure_factor(env.keel);
    let at = row.repair.at;
    let locations = locations(row)
        .into_iter()
        .map(|place| location_view(row, &env, pf, at, place))
        .collect();
    let equipment = row
        .equipment
        .iter()
        .enumerate()
        .map(|(k, e)| {
            let share = item_share(row, k);
            let health = 1.0 - share;
            let destroyed = row.item_destroyed[k];
            let speed = env.speed(row, e.location, at == Some(e.location));
            EquipmentView {
                slot: e.slot,
                name: e.name.clone(),
                name_string: e.name_string(),
                location: e.location,
                health,
                status: SystemStatus::of(health, destroyed),
                system: e.system,
                repair_time: if !item_repairable(row, k) || share <= 0.0 {
                    None
                } else {
                    env.time(share, 0.0, true, speed)
                },
            }
        })
        .collect();
    let inflow = (0..row.flooded.len())
        .filter(|&c| row.flooded[c] < row.capacity[c])
        .map(|c| row.sea_inflow(c, pf))
        .sum();
    Some(BoatDamageView {
        hull: (1.0 - row.damage / hull.hit_points).clamp(0.0, 1.0),
        integrity: row.integrity(),
        flooding: state.damage.flooding(id),
        crush_depth: state.damage.crush_depth(id),
        locations,
        equipment,
        team_at: at,
        team_order: row.repair.order,
        team_power: if env.silent { 0.0 } else { env.team },
        pumping: row.pumping,
        pump_capacity: pump_capacity(env.keel, pump_health(state, id)),
        inflow,
        uncontrolled: row.repair.uncontrolled,
        estimate_step: env.estimate_step,
    })
}

/// One location of the damage page (a step of [`view`]).
fn location_view(
    row: &Row,
    env: &Env,
    pf: f64,
    at: Option<Compartment>,
    place: Compartment,
) -> LocationView {
    let leak_time = |leak: f64, p: f64| {
        (p > 0.0).then(|| (leak / LEAK_STOPPED).ln().max(0.0) * LEAK_REPAIR_TIME / p)
    };
    let hull_index = equipment::hull_index(place);
    let team_here = at == Some(place);
    let (local, team) = env.power(row, place, team_here);
    let items: Vec<usize> = (0..row.equipment.len())
        .filter(|&k| row.equipment[k].location == place)
        .collect();
    // The page colours a location by its structure or, if worse, the mean damage
    // of its equipment.
    let items_share = if items.is_empty() {
        0.0
    } else {
        items.iter().map(|&k| item_share(row, k)).sum::<f64>() / items.len() as f64
    };
    let (damage, flooding, inflow, leak, destroyed) = match hull_index {
        Some(c) => (
            structure_share(row, c).max(items_share),
            row.fill(c),
            row.sea_inflow(c, pf),
            row.leak[c],
            row.destroyed[c],
        ),
        None => (
            place_structure(row, place).max(items_share),
            0.0,
            0.0,
            0.0,
            false,
        ),
    };
    let accessible = env.accessible(row, place);
    let speed = env.speed(row, place, team_here);
    let structure = place_structure(row, place);
    // The info text's time: the leaks sealed and the place's own damage down to nothing,
    // all at once at the present pace (twoteam/damage_control_spec_two_team.md 4.6, 5.7
    // (A)); blank with too few men.
    let repair_time = if destroyed {
        None
    } else {
        let sealing = match leak > 0.0 {
            true if speed > 0.0 => leak_time(leak, local.max(team)),
            true => None,
            false => Some(0.0),
        };
        match (sealing, env.time(structure, 0.0, false, speed)) {
            (Some(a), Some(b)) if a.max(b) > 0.0 => Some(a.max(b)),
            _ => None,
        }
    };
    // The room's clock on the page: until its damage is down to its `Critic Flotation`
    // (the leak stops), hidden below that; the rooms inside the hull only (spec 5.7 (A)).
    let clock = hull_index.filter(|_| !destroyed).and_then(|c| {
        let limit = row.zone(c).critic_flotation;
        (structure > limit)
            .then(|| env.time(structure, limit, false, speed))
            .flatten()
            .filter(|t| *t > 0.0)
    });
    let flood_time = (hull_index.is_some() && inflow > 0.0 && flooding < 1.0).then(|| {
        let c = hull_index.unwrap_or(0);
        (row.capacity[c] - row.flooded[c]).max(0.0) / inflow
    });
    // The men in the room clear the water at the repairs' work speed (the
    // observer's account: no depth term, the water still coming in not allowed
    // for, realistic repair time doubling it); none in a room 99 % flooded.
    let clear = speed;
    let recovery_time = hull_index.and_then(|c| {
        (row.flooded[c] > 0.0 && clear > 0.0 && row.capacity[c] > 0.0)
            .then(|| row.fill(c) * FLOOD_CLEAR_PACE / clear * env.slow)
    });
    LocationView {
        location: place,
        hull_index,
        damage,
        structure: hull_index
            .map_or_else(|| place_structure(row, place), |c| structure_share(row, c)),
        level: DamageLevel::of(damage),
        flooding,
        flood_level: FloodLevel::of(flooding, inflow > 0.0),
        leaking: inflow > 0.0,
        destroyed,
        accessible,
        repair_time,
        estimate: repair_time.map(|t| shown_estimate(t, env.estimate_step)),
        clock,
        flood_time,
        recovery_time,
        team: team_here,
    }
}
