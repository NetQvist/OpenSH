//! The crew by unit: the player's crew loaded, efficiency and reload speeds, commands, the tick.

use super::*;

/// Loads the player's crew from the roster of its boat type and the tier of its mission
/// `CrewRating` ([`tier_for_crew_rating`]) and assigns it; with several player boats
/// (multiplayer seats, ADR 0025) each gets the crew of its own type, in id order. Returns
/// the first player boat crewed (`state.player()` in single play); `Ok(None)` if there is
/// no player submarine. The first error stops the loading.
pub fn load_player_crew(
    vfs: &Vfs,
    state: &mut SimState,
    crew_rating: i64,
) -> Result<Option<UnitId>, DataError> {
    let players: Vec<UnitId> = state.players().collect();
    let mut first = None;
    for player in players {
        if load_boat_crew(vfs, state, player, crew_rating)? {
            first = first.or(Some(player));
        }
    }
    Ok(first)
}

/// [`load_player_crew`] of one player boat; `Ok(false)` if it is not a submarine.
pub fn load_boat_crew(
    vfs: &Vfs,
    state: &mut SimState,
    player: UnitId,
    crew_rating: i64,
) -> Result<bool, DataError> {
    let class = state.class_of(player);
    if !matches!(class.params, ClassParams::Submarine(_)) {
        return Ok(false);
    }
    // The boat's equipment comes from the same `[SUBMARINEn]` section (damage control).
    if let Err(e) = crate::damage::load_equipment(vfs, state, player) {
        tracing::warn!(error = %e, "boat equipment not loaded; stock Type VII table");
    }
    let class = state.class_of(player);
    let crew = load_crew(vfs, &class.name.clone(), tier_for_crew_rating(crew_rating))?;
    state.crew.assign(player, crew);
    Ok(true)
}

/// Efficiency of the unit's crew for a system: 1.0 = normal; 0 = not manned; 1.0 for a
/// unit without a crew. Multiply the system's rate by it (see `documentation/simulation/crew.md`, "Crew").
pub fn efficiency(state: &SimState, unit: UnitId, system: System) -> f64 {
    let Some(crew) = state.crew.get(unit) else {
        return 1.0;
    };
    let surfaced = state
        .bodies
        .get(unit.index())
        .is_none_or(SubmarineParams::surfaced);
    let c = system.compartment(surfaced);
    if !crew.layout.has(c) {
        return 1.0;
    }
    crew.factor(c)
}

/// Speed of a torpedo-room system (reload) of the unit's crew: see
/// [`EfficiencyLevel::reload_speed`] and [`under_manned_reload_speed`]; 1.0 for a unit
/// without a crew.
pub fn reload_speed(state: &SimState, unit: UnitId, system: System) -> f64 {
    let Some(crew) = state.crew.get(unit) else {
        return 1.0;
    };
    let surfaced = state
        .bodies
        .get(unit.index())
        .is_none_or(SubmarineParams::surfaced);
    let c = system.compartment(surfaced);
    if !crew.layout.has(c) {
        return 1.0;
    }
    let status = crew.status(c);
    match status.level {
        EfficiencyLevel::None => {
            under_manned_reload_speed(status.effect, crew.row(c).map(|r| r.intervals[0]))
        }
        level => level.reload_speed(),
    }
}

/// Reload speed of a torpedo room below the data's `Interval1` (the None state) but with
/// men in it: the Minimal speed scaled by the room's effect over `Interval1`, so the time
/// grows with how many men are short; 0 with nobody working there (or no threshold).
/// *Our choice*: the data gives the thresholds of the four states, no minimum crew for a
/// reload; the original's Type IIA starts its careers with 5 men in an 11-place bow room
/// (effect about 5 against `Interval1` 6.1, `notes/observed/crew/crew-screen.md`), which
/// a game where None stopped the reload would leave unable to reload at all.
pub fn under_manned_reload_speed(effect: f64, interval1: Option<f64>) -> f64 {
    match interval1 {
        Some(a) if a > 0.0 && effect > 0.0 => {
            EfficiencyLevel::Minimal.reload_speed() * (effect / a).min(1.0)
        }
        _ => 0.0,
    }
}

/// Applies a crew order to a unit's crew, between ticks (the refusal is also kept for the
/// view). Crew orders are not yet a [`crate::Command`] variant: that needs a no-op arm in
/// the physics order match (`documentation/simulation/crew.md`, "Crew", integration).
pub fn apply_command(
    state: &mut SimState,
    unit: UnitId,
    command: CrewCommand,
) -> Result<(), CrewRefusal> {
    if let CrewCommand::Repair(target) = command {
        let result = crate::damage::repair::assign(state, unit, target);
        if let Some(crew) = state.crew.get_mut(unit) {
            crew.last_refusal = result.err();
        }
        return result;
    }
    let env = model::Env::of(state, unit);
    // An arrangement skips a room practically destroyed or full of water (silently).
    if let CrewCommand::Arrange(a) = command {
        let skip = arrange::ruined_rooms(state, unit);
        if let Some(crew) = state.crew.get_mut(unit) {
            crew.arrange(a, &env, &skip);
            crew.last_refusal = None;
        }
        return Ok(());
    }
    // Men are not sent into a destroyed or flooded compartment (`damage::repair::blocked`).
    let into = match command {
        CrewCommand::Man(c) | CrewCommand::Station(c) => Some(c),
        CrewCommand::MoveCompartment { to, .. } | CrewCommand::MoveMember { to, .. } => Some(to),
        _ => None,
    };
    let blocked = into.and_then(|c| crate::damage::repair::blocked(state, unit, c));
    let Some(crew) = state.crew.get_mut(unit) else {
        return Err(CrewRefusal::NotAccessible);
    };
    let result = match blocked {
        Some(r) => Err(r),
        None => crew.command(command, &env),
    };
    if let Err(r) = result {
        tracing::debug!(?command, refusal = ?r, "crew order refused");
    }
    crew.last_refusal = result.err();
    result
}

/// Automatic moves, fatigue, recovery and morale for every crew (after physics and
/// weapons: reads the boat's depth and the tick's torpedo events from `first` on).
pub fn update(state: &mut SimState, first: usize, events: &[SimEvent]) {
    for unit in state.live_ids() {
        if state.crew.get(unit).is_none() || !state.units[unit.index()].alive {
            continue;
        }
        let env = model::Env::of(state, unit);
        let fittings = state.fittings.get(unit);
        let deck = fittings.crew_on_deck.then(|| {
            fittings.changed[crate::fittings::Fitting::CrewOnDeck.index()]
                .unwrap_or(crate::time::Tick(0))
        });
        let men = match &state.class_of(unit).params {
            crate::state::ClassParams::Submarine(p) => p.fittings.deck_men(),
            _ => [0, 0],
        };
        if let Some(crew) = state.crew.get_mut(unit) {
            crew.tick(&env, unit, events.get(first..).unwrap_or(&[]));
            crew.follow_deck(deck, men);
        }
    }
}
