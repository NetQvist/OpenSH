//! The crew by unit: the player's crew loaded, efficiency and reload speeds, commands, the tick.

use super::*;

/// Loads the player's crew from the roster of its boat type and the tier of a `CrewRating`
/// ([`tier_for_crew_rating`]) and assigns it; with several player boats (multiplayer
/// seats) each gets the crew of its own type, in id order. Returns the first
/// player boat crewed (`state.player()` in single play); `Ok(None)` if there is no player
/// submarine. The first error stops the loading. Missions use
/// [`load_player_crew_for_date`].
pub fn load_player_crew(
    vfs: &Vfs,
    state: &mut SimState,
    crew_rating: i64,
) -> Result<Option<UnitId>, DataError> {
    load_players(vfs, state, |vfs, class| {
        load_crew(vfs, class, tier_for_crew_rating(crew_rating))
    })
}

/// [`load_player_crew`] with the roster tier of the scenario's year (`date` `YYYYMMDD`,
/// [`tier_for_year`]): the original picks the starting crew by the year, not by the
/// mission's `CrewRating` (twoteam/crew_spec_two_team.md 1.4, 9.1 (A)).
pub fn load_player_crew_for_date(
    vfs: &Vfs,
    state: &mut SimState,
    date: u32,
) -> Result<Option<UnitId>, DataError> {
    let year = i32::try_from(date / 10_000).unwrap_or(1939);
    load_players(vfs, state, |vfs, class| {
        load_crew_for_year(vfs, class, year)
    })
}

/// The player boats' crew from one named roster file: the boat family `family_class` (a class
/// name of the family, "Type VII": its layout) and the roster tier `tier`, whatever the
/// boat the scenario names and whatever its year. The naval academy's crew: every course
/// loads `data/Cfg/crew_config_VII_1.cfg` directly (twoteam/behaviour_spec_two_team.md 10.3
/// (A)), exactly that file's entries.
pub fn load_player_crew_roster(
    vfs: &Vfs,
    state: &mut SimState,
    family_class: &str,
    tier: u8,
) -> Result<Option<UnitId>, DataError> {
    load_players(vfs, state, |vfs, _| load_crew(vfs, family_class, tier))
}

fn load_players(
    vfs: &Vfs,
    state: &mut SimState,
    load: impl Fn(&Vfs, &str) -> Result<Crew, DataError>,
) -> Result<Option<UnitId>, DataError> {
    let players: Vec<UnitId> = state.players().collect();
    let mut first = None;
    for player in players {
        if load_boat_crew_with(vfs, state, player, &load)? {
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
    load_boat_crew_with(vfs, state, player, &|vfs, class| {
        load_crew(vfs, class, tier_for_crew_rating(crew_rating))
    })
}

fn load_boat_crew_with(
    vfs: &Vfs,
    state: &mut SimState,
    player: UnitId,
    load: &dyn Fn(&Vfs, &str) -> Result<Crew, DataError>,
) -> Result<bool, DataError> {
    let class = state.class_of(player);
    if !matches!(class.params, ClassParams::Submarine(_)) {
        return Ok(false);
    }
    // The boat's equipment comes from the same `[SUBMARINEn]` section (damage control).
    if let Err(e) = crate::damage::load_equipment(vfs, state, player) {
        tracing::warn!(error = %e, "boat equipment not loaded; stock Type VII table");
    }
    let class = state.class_of(player).name.clone();
    let crew = load(vfs, &class)?;
    state.crew.assign(player, crew);
    Ok(true)
}

/// Efficiency of the unit's crew for a system; 1.0 for a unit without a crew (or a boat
/// without the system's compartment), 0 = the system does not work. By system
/// (twoteam/crew_spec_two_team.md 7 (A)):
/// - propulsion (the diesel room surfaced, the electric room submerged) and each engine
///   room: on or off, 0 at level None, else 1 (7.2);
/// - the torpedo rooms: the level's value (7.1; the reload pace is [`reload_speed`]);
/// - the lookouts: the largest of the command room's bar × 0.5 and the bridge's, deck
///   gun's and flak's bars; the hydrophone and sonar: the radio room's sound man's level
///   value, the radio sets (radar, warning receiver): the radioman's (each rated alone
///   against the one-place row, 3.5); a factor above 0 is raised to at least
///   [`SENSOR_FLOOR`]; where `Sensors.cfg` switches the sense's crew efficiency off the
///   factor is 1 unless it is 0 (7.3; the radar's and the receiver's switches are the
///   sensors' own);
/// - the deck gun and the flak: the station's bar, at least [`SENSOR_FLOOR`] (7.4); 0
///   without a man at its own places (observed);
/// - diving and steering (command room): 1, the command room's crew does not scale them
///   (7.6 (A?) finds no command-room effect); with the extra
///   `crew_efficiency_diving_steering` the older [`EfficiencyLevel::factor`] (*guess*);
/// - the damage-control team: the older [`EfficiencyLevel::factor`] (*guess*).
pub fn efficiency(state: &SimState, unit: UnitId, system: System) -> f64 {
    let Some(crew) = state.crew.get(unit) else {
        return 1.0;
    };
    if matches!(system, System::Diving | System::Steering)
        && !state
            .fidelity
            .on(crate::fidelity::Switch::CrewEfficiencyDivingSteering)
    {
        return 1.0;
    }
    let surfaced = state
        .bodies
        .get(unit.index())
        .is_none_or(SubmarineParams::surfaced);
    let c = system.compartment(surfaced);
    if !crew.layout.has(c) {
        return 1.0;
    }
    let floored = |f: f64| if f > 0.0 { f.max(SENSOR_FLOOR) } else { 0.0 };
    match system {
        System::Propulsion | System::DieselEngines | System::ElectricEngines => {
            if crew.status(c).level == EfficiencyLevel::None {
                0.0
            } else {
                1.0
            }
        }
        System::BowReload | System::SternReload => crew.status(c).level.value(),
        System::Lookouts => {
            let bar = |c: Compartment| if crew.layout.has(c) { crew.bar(c) } else { 0.0 };
            let f = floored(
                (bar(Compartment::CommandRoom) * COMMAND_LOOKOUT_SHARE)
                    .max(bar(Compartment::Bridge))
                    .max(bar(Compartment::DeckGun))
                    .max(bar(Compartment::Flak)),
            );
            switched(f, crew.sensor_switches.visual)
        }
        System::Hydrophone => switched(
            floored(crew.single_level(Post::Sonar).value()),
            crew.sensor_switches.hydrophone,
        ),
        System::Radio => floored(crew.single_level(Post::Radio).value()),
        System::DeckGun | System::Flak => {
            if crew.status(c).level == EfficiencyLevel::None {
                0.0
            } else {
                floored(crew.bar(c))
            }
        }
        System::Diving | System::Steering | System::Repair => crew.factor(c),
    }
}

/// The least positive crew factor of a sensor or a gun (twoteam/crew_spec_two_team.md 7.3,
/// 7.4 (A)).
pub const SENSOR_FLOOR: f64 = 0.5;

/// The command room's share of the lookouts' factor: its bar × 0.5 (twoteam/
/// crew_spec_two_team.md 7.3 (A)).
pub const COMMAND_LOOKOUT_SHARE: f64 = 0.5;

/// The crew factor of a radio set (the radar, the warning receiver) whose own
/// `uses crew efficiency` switch is `uses_crew`: the radio room's second man's factor where
/// the switch is true; where it is false 1, but 0 still turns the set off (twoteam/
/// crew_spec_two_team.md 7.3 (A)).
pub fn radio_set_factor(state: &SimState, unit: UnitId, uses_crew: bool) -> f64 {
    switched(efficiency(state, unit, System::Radio), uses_crew)
}

/// A crew factor where the data switches the sense's crew efficiency off: 1, unless the
/// factor is 0 (no crew: the sense finds nothing; twoteam/crew_spec_two_team.md 7.3 (A)).
fn switched(factor: f64, uses_crew: bool) -> f64 {
    if uses_crew || factor <= 0.0 {
        factor
    } else {
        1.0
    }
}

/// Speed of a torpedo-room system (reload) of the unit's crew: see
/// [`EfficiencyLevel::reload_speed`]: 0 below the row's `Interval1` (level None: the room
/// reloads nothing until men are added or a qualified officer takes the seat, no reduced
/// pace; twoteam/crew_spec_two_team.md 7.1 (A)); 1.0 for a unit without a crew.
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
    if crew.is_ruined(c) {
        return 0.0;
    }
    let status = crew.status(c);
    status.level.reload_speed()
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
    // Filling a room from its own box on the crew page has no flooding test: only a room 99 %
    // damaged is refused (416); a room that is only flooded is not (twoteam/
    // damage_control_spec_two_team.md 4.1 (A)).
    let blocked = blocked.filter(|r| {
        !(matches!(command, CrewCommand::Man(_) | CrewCommand::Station(_))
            && matches!(
                r,
                CrewRefusal::CompartmentFlooded | CrewRefusal::QuartersFlooded
            ))
    });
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
pub fn update(state: &mut SimState, first: usize, events: &mut Vec<SimEvent>) {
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
        let ruined = arrange::ruined_rooms(state, unit);
        let team_at = state.damage.repair_state(unit).at;
        let room_points = super::roster::room_hit_points_of(
            state.damage.compartment_zones(unit),
            &state.damage.outer_zones(unit),
        );
        let driving = state.physics.helm(unit).telegraph != crate::command::EngineOrder::Stop;
        let tick = state.tick;
        let mut short = Vec::new();
        if let Some(crew) = state.crew.get_mut(unit) {
            // A room reaching 99 % damage or flooding takes every man in it, and the repair
            // team's men when the team works there (twoteam/crew_spec_two_team.md 3.5 (A),
            // twoteam/damage_control_spec_two_team.md 4.1 (A)).
            let newly: Vec<Compartment> = ruined
                .iter()
                .copied()
                .filter(|&c| !crew.is_ruined(c))
                .collect();
            for c in newly {
                let mut lost = crew.members_in(c);
                if team_at == Some(c) {
                    lost.extend(crew.members_in(Compartment::DamageControl));
                }
                for m in lost {
                    crew.kill(m);
                }
            }
            crew.set_ruined(&ruined);
            // The next damage hits the men by these (`Crew::hit_by_damage`).
            crew.set_room_hit_points(room_points);
            crew.set_team_at(team_at);
            // Above the compression that holds fatigue the wounded go to free bunks.
            if env.fatigue_held {
                crew.wounded_to_bunks(&ruined);
            }
            crew.tick(&env, unit, events.get(first..).unwrap_or(&[]));
            crew.follow_deck(deck, men);
            // "Not enough crew in %s compartment, sir!" (716; twoteam/crew_spec_two_team.md
            // 3.6 (A)): the diesel room at level None while the diesels drive the boat, the
            // electric room at None while it runs on the motors; once, and again only after
            // the level has recovered.
            let drives = [
                (Compartment::DieselEngines, driving && env.surfaced),
                (Compartment::ElectricEngines, driving && !env.surfaced),
            ];
            for (k, (c, on)) in drives.into_iter().enumerate() {
                let none = crew.layout.has(c) && crew.status(c).level == EfficiencyLevel::None;
                if on && none && !crew.short_warned[k] {
                    short.push(c);
                    crew.short_warned[k] = true;
                } else if !none {
                    crew.short_warned[k] = false;
                }
            }
        }
        for compartment in short {
            events.push(SimEvent {
                tick,
                kind: crate::event::SimEventKind::CrewShort { unit, compartment },
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fidelity::{Fidelity, Switch};
    use crate::physics::params::LONG_TON;
    use crate::physics::{HullDims, KNOT, Propulsion, ShipParams};
    use crate::state::{Body, ClassParams, UnitClass, UnitKind};

    /// A crew of our own with only a command room: four men at full morale and `fatigue`
    /// (the neutral rank rows: a man at fatigue 1 is worth nothing, so the room falls to
    /// level None).
    fn command_crew(fatigue: f64) -> Crew {
        let mut capacity = [0; COMPARTMENTS];
        capacity[Compartment::CommandRoom.id()] = 4;
        let layout = BoatLayout {
            type_index: 1,
            label: "test".into(),
            capacity,
            labels: Vec::new(),
        };
        let mut crew = Crew::new(CrewRules::default(), layout, Vec::new());
        for i in 0..4 {
            let mut m = CrewMember::blank();
            m.name = format!("man {i}");
            m.compartment = Some(Compartment::CommandRoom);
            m.fatigue = fatigue;
            m.morale = 1.0;
            crew.members.push(m);
        }
        crew.recompute();
        crew
    }

    /// Seconds until a surfaced Type VIIC-sized boat at 8 kt ordered to crash dive has her
    /// keel at 20 m (`None` within two minutes), with a command room at `fatigue` and the
    /// extra `crew_efficiency_diving_steering` set to `scaled`; also the command room's
    /// diving factor.
    fn crash_dive(fatigue: f64, scaled: bool) -> (Option<f64>, f64) {
        let mut state = SimState::new(7);
        let params = SubmarineParams {
            ship: ShipParams {
                hull: HullDims {
                    length: 67.1,
                    beam: 6.2,
                    draught: 4.8,
                },
                mass: 761.0 * LONG_TON,
                propulsion: Propulsion {
                    max_speed: 17.0 * KNOT,
                    ..Propulsion::default()
                },
                ..ShipParams::default()
            },
            electric: Propulsion {
                max_speed: 7.6 * KNOT,
                ..Propulsion::default()
            },
            submerged_mass: 865.0 * LONG_TON,
            plane_places: [Some([24.5, -2.52]), Some([-28.9, -2.23])],
            ..SubmarineParams::default()
        };
        let class = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(params.clone()),
        });
        let id = state.spawn(
            "boat",
            UnitKind::Submarine,
            crate::state::Side::Axis,
            class,
            false,
            Body {
                speed: 8.0 * KNOT,
                ..Body::default()
            },
        );
        state.physics.set_crew_orders(false);
        state.crew.assign(id, command_crew(fatigue));
        let mut fidelity = Fidelity::default();
        fidelity.set(Switch::CrewEfficiencyDivingSteering, scaled);
        state.set_fidelity(fidelity);
        let factor = efficiency(&state, id, System::Diving);
        let mut events = Vec::new();
        let orders = [
            crate::Order {
                unit: id,
                command: crate::Command::Telegraph(crate::EngineOrder::Standard),
            },
            crate::Order {
                unit: id,
                command: crate::Command::CrashDive,
            },
        ];
        crate::step(&mut state, &orders, &mut events);
        let ticks = 120 * crate::time::TICKS_PER_SECOND as usize;
        for k in 1..ticks {
            crate::step(&mut state, &[], &mut events);
            if params.keel_depth(&state.bodies[id.index()]) >= 20.0 {
                return (
                    Some(k as f64 / crate::time::TICKS_PER_SECOND as f64),
                    factor,
                );
            }
        }
        (None, factor)
    }

    /// The crash-dive time does not depend on the command room's fatigue; with the extra
    /// the tired room (level None) cannot dive at all.
    #[test]
    fn the_crash_dive_time_does_not_depend_on_command_room_fatigue() {
        let (rested, f_rested) = crash_dive(0.0, false);
        let (tired, f_tired) = crash_dive(1.0, false);
        eprintln!("crash dive to 20 m: rested {rested:?} s, tired {tired:?} s");
        assert_eq!((f_rested, f_tired), (1.0, 1.0));
        assert!(rested.is_some());
        assert_eq!(rested, tired);
        let (rested, f_rested) = crash_dive(0.0, true);
        let (tired, f_tired) = crash_dive(1.0, true);
        eprintln!("with the extra: rested {rested:?} s, tired {tired:?} s");
        assert_eq!((f_rested, f_tired), (1.0, 0.0));
        assert!(rested.is_some() && tired.is_none());
    }
}
