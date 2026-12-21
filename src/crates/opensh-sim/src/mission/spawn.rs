//! Spawning units as the mission brings them in: groups, places, routes; removing them.

use super::*;

impl Spawner {
    /// Spawns a group's `units` (with its command unit index, or one single unit); returns
    /// the new ids in order.
    pub(super) fn spawn(
        &mut self,
        state: &mut SimState,
        group: SpawnGroup,
        report: &mut LoadReport,
        load_class: &mut impl FnMut(&str) -> Result<UnitClass, DataError>,
        load_fit: &mut impl FnMut(&str) -> Option<SubmarineFit>,
    ) -> Vec<UnitId> {
        let SpawnGroup {
            units,
            command,
            category,
            event_spawned,
        } = group;
        let origin = self.origin;
        let leader = command.and_then(|i| units.get(i));
        // A group waits with its command unit: in the data only the command unit of a
        // group carries `DelayMin` (27/27 delayed groups, `notes/formats/mis/README.md`).
        let entry = GroupEntry {
            delay: leader.map(|l| l.delay_min.max(self.entry_wait(l))),
            event_spawned,
        };
        let mut spawned = Vec::new();
        let mut held: Vec<(UnitId, i64)> = Vec::new();
        // The command unit and the members that keep station on it (`convoy::form`).
        let mut formation: (Option<UnitId>, Vec<UnitId>) = (None, Vec::new());
        for unit in units {
            let Some(admitted) = self.admit(state, unit, entry, report, load_class, load_fit)
            else {
                continue;
            };
            let Admitted {
                class_id,
                kind,
                delay,
                player,
            } = admitted;
            let position = mission_frame_position(origin, unit.long, unit.lat, unit.height);
            let id = place_unit(state, unit, class_id, kind, player, position);
            if !unit.name.is_empty() {
                self.named.push((unit.name.clone(), id));
            }
            if unit.route_ended {
                // Gone before the start: it keeps its place in the unit list (a save's units
                // are matched by it) and never plays.
                state.units[id.index()].alive = false;
                state.units[id.index()].removed = true;
                report.out_of_service += 1;
                continue;
            }
            if delay > 0 {
                report.delayed += 1;
                held.push((id, delay));
            } else {
                report.spawned += 1;
            }
            spawned.push(id);
            if leader.is_none()
                && !player
                && self.hold_delayed
                && let Some(minutes) = self.exit_wait(unit)
            {
                self.exits.push(script::ExitAt {
                    units: vec![id],
                    at: minutes_to_tick(minutes),
                });
            }
            if player {
                // Not followed: the player's course, shown on the navigation map (the first
                // player boat's when several are seated).
                if state.player() == Some(id) {
                    let route = route_from(&unit.waypoints, origin, DVec3::ZERO, 0.0);
                    state.player_course = route.waypoints.iter().map(|w| w.position).collect();
                }
                continue;
            }
            let air_leader = leader.filter(|_| category == mis::AIR_CATEGORY);
            let end = if kind == UnitKind::Aircraft {
                fly_unit(state, unit, id, air_leader, origin);
                None
            } else {
                route_unit(state, unit, id, kind, leader, origin, &mut formation)
            };
            if self.hold_delayed
                && unit.delete_on_last_waypoint
                && let Some(last) = end
            {
                self.leave_at_end
                    .push(script::LeaveAtEnd { unit: id, last });
            }
        }
        // A group leaves whole on its command unit's exit date and time.
        if self.hold_delayed
            && let Some(minutes) = leader.and_then(|l| self.exit_wait(l))
        {
            let units: Vec<UnitId> = spawned
                .iter()
                .copied()
                .filter(|id| !state.units[id.index()].player)
                .collect();
            if !units.is_empty() {
                self.exits.push(script::ExitAt {
                    units,
                    at: minutes_to_tick(minutes),
                });
            }
        }
        self.hold_back(state, leader, held, formation);
        spawned
    }

    /// Minutes after the start at which `unit` leaves the mission by its `GameExitDate`
    /// and `GameExitTime`, when that falls during play: at the first minute later than the
    /// exit date and time; with no exit time (0) midnight is the time, so the unit is gone
    /// from 00:01 of its exit date, at the start of it
    /// (`documentation/simulation/mission-script.md`). `None` without an exit date or when it lies
    /// at or before the start (such a unit is not loaded, [`Self::admit`]).
    pub(super) fn exit_wait(&self, unit: &MisUnit) -> Option<i64> {
        if unit.exit_date <= 0 {
            return None;
        }
        let day = |date: i64| {
            opensh_core::calendar::days_from_civil(
                date / 10_000,
                u32::try_from(date / 100 % 100).unwrap_or(1),
                u32::try_from(date % 100).unwrap_or(1),
            )
        };
        let minutes = |hhmm: i64| (hhmm / 100) * 60 + hhmm % 100;
        let wait = (day(unit.exit_date) - day(self.date)) * 24 * 60 + minutes(unit.exit_time) + 1
            - minutes(self.start_hhmm);
        (wait > 0).then_some(wait)
    }

    /// Minutes `unit` waits for its `GameEntryTime` on the start date: an entry later in the
    /// start day than the start holds it back until then (*ours*: the entry window read to
    /// the minute; a later entry date skips the unit, as before). 0 otherwise.
    pub(super) fn entry_wait(&self, unit: &MisUnit) -> i64 {
        let minutes = |hhmm: i64| (hhmm / 100) * 60 + hhmm % 100;
        if unit.entry_date == self.date && unit.entry_time > self.start_hhmm {
            minutes(unit.entry_time) - minutes(self.start_hhmm)
        } else {
            0
        }
    }

    /// Decides whether `unit` enters: the type, date, delay and class filters (counting
    /// what is dropped in `report`), the class cache, and who the player is.
    pub(super) fn admit(
        &mut self,
        state: &mut SimState,
        unit: &MisUnit,
        entry: GroupEntry,
        report: &mut LoadReport,
        load_class: &mut impl FnMut(&str) -> Result<UnitClass, DataError>,
        load_fit: &mut impl FnMut(&str) -> Option<SubmarineFit>,
    ) -> Option<Admitted> {
        let Some(type_kind) = kind_of_type(unit.type_code) else {
            // Land units become land sites or air bases after the spawn (`land`).
            if !land::is_land_type(unit.type_code) {
                report.unsupported += 1;
            }
            return None;
        };
        if (unit.entry_date > 0 && unit.entry_date > self.date)
            || (unit.exit_date > 0 && unit.exit_date < self.date)
            || (unit.exit_date == self.date && self.start_hhmm > unit.exit_time)
        {
            report.out_of_service += 1;
            return None;
        }
        // The player's boat never waits.
        let mut delay = if unit.commander {
            0
        } else {
            entry
                .delay
                .unwrap_or_else(|| unit.delay_min.max(self.entry_wait(unit)))
                .max(0)
        };
        // The "until spawned" marker with no event to spawn it: in at the start.
        if delay >= UNTIL_SPAWNED_MIN && !entry.event_spawned {
            delay = 0;
        }
        if delay > 0 && !self.hold_delayed {
            report.delayed += 1;
            return None;
        }
        let class_id = *self.classes.entry(unit.class.clone()).or_insert_with(|| {
            match load_class(&unit.class) {
                Ok(class) => Some(add_class_with_fit(state, class, load_fit)),
                Err(e) => {
                    tracing::warn!(class = %unit.class, error = %e, "unit class not loaded; its units are skipped");
                    None
                }
            }
        });
        let Some(class_id) = class_id else {
            *report
                .missing_classes
                .entry(unit.class.clone())
                .or_default() += 1;
            return None;
        };
        // The class decides; the mission's type code only filters.
        let kind = match &state.classes[class_id.0 as usize].params {
            ClassParams::Ship(_) => UnitKind::Ship,
            ClassParams::Submarine(_) => UnitKind::Submarine,
            ClassParams::Aircraft(_) => UnitKind::Aircraft,
            ClassParams::Torpedo(_) => {
                report.unsupported += 1;
                return None;
            }
        };
        if kind != type_kind {
            tracing::debug!(class = %unit.class, ?kind, ?type_kind, "class kind differs from the mission type code");
        }
        let player =
            unit.commander && kind == UnitKind::Submarine && (self.seated || !self.player_taken);
        self.player_taken |= player;
        Some(Admitted {
            class_id,
            kind,
            delay,
            player,
        })
    }

    /// Holds back the units that wait for their start delay. A held-back group forms its
    /// convoy when it enters (a formation of units out of play would count them lost at
    /// once).
    pub(super) fn hold_back(
        &mut self,
        state: &mut SimState,
        leader: Option<&MisUnit>,
        held: Vec<(UnitId, i64)>,
        formation: (Option<UnitId>, Vec<UnitId>),
    ) {
        let date = u32::try_from(self.date).unwrap_or(0);
        let convoy = match formation {
            (Some(l), ids) if held.is_empty() => {
                crate::convoy::form(state, &ids, l, date);
                None
            }
            (Some(l), ids) => Some((ids, l, date)),
            _ => None,
        };
        let at = |minutes: i64| {
            Tick(
                u64::try_from(minutes)
                    .unwrap_or(0)
                    .saturating_mul(60 * u64::from(TICKS_PER_SECOND)),
            )
        };
        if leader.is_some() {
            if let Some(&(_, delay)) = held.first() {
                self.dormant.push(script::Dormant {
                    units: held.iter().map(|(id, _)| *id).collect(),
                    at: at(delay),
                    woken: false,
                    convoy,
                });
            }
        } else {
            for (id, delay) in held {
                self.dormant.push(script::Dormant {
                    units: vec![id],
                    at: at(delay),
                    woken: false,
                    convoy: None,
                });
            }
        }
    }
}

/// Spawns one admitted unit in the state with its loadout, cargo and crew rating.
pub(super) fn place_unit(
    state: &mut SimState,
    unit: &MisUnit,
    class_id: ClassId,
    kind: UnitKind,
    player: bool,
    position: DVec3,
) -> UnitId {
    // A submarine's negative `Height` is her depth on the gauge (the keel): the stock
    // single mission with `Height=-12` starts the boat at about 12 m on the gauge,
    // the depth a `Depth(12)` order holds.
    let mut position = position;
    if unit.height < 0.0
        && let crate::state::ClassParams::Submarine(p) = &state.classes[class_id.0 as usize].params
    {
        position.y = -p.depths.reference_depth(-unit.height).max(0.0);
    }
    // A docked ship or boat lies stopped at its berth.
    let docked = unit.docked && matches!(kind, UnitKind::Ship | UnitKind::Submarine);
    let body = Body {
        position,
        heading: unit
            .heading_deg
            .to_radians()
            .rem_euclid(std::f64::consts::TAU),
        speed: if docked { 0.0 } else { unit.speed_kn * KNOT },
        ..Body::default()
    };
    let name = if unit.name.is_empty() {
        unit.class.clone()
    } else {
        unit.name.clone()
    };
    let id = state.spawn(name, kind, side_of(unit.side), class_id, player, body);
    state.units[id.index()].country =
        (!unit.origin.is_empty()).then(|| unit.origin.as_str().into());
    state.units[id.index()].loadout = unit.loadout.clone();
    state.units[id.index()].cargo = unit.cargo_int;
    state.units[id.index()].cargo_ext = unit.cargo_ext;
    state.units[id.index()].docked = docked;
    // An AI unit carries the fit of its `CfgDate`; the player's boat the mission's (or the
    // boat list's) year.
    state.units[id.index()].fit_date = (!player).then_some(unit.cfg_date).flatten();
    crate::asw::set_crew_rating(state, id, unit.crew_rating);
    id
}

/// Gives a spawned aircraft its air route: its own waypoints, or, a member of an air group
/// (`leader`: the command unit of a [`mis::AIR_CATEGORY`] group) without waypoints, the
/// command unit's route shifted by its start offset, so the group flies together (the
/// data gives waypoints to the command unit only: stock 20 of 30 air-group aircraft, GWX
/// 149 of 204, have none).
pub(super) fn fly_unit(
    state: &mut SimState,
    unit: &MisUnit,
    id: UnitId,
    leader: Option<&MisUnit>,
    origin: WorldPos,
) {
    let next = match leader {
        Some(l) if unit.waypoints.is_empty() && !std::ptr::eq(l, unit) => {
            usable_index(&l.waypoints, l.next_wp)
        }
        _ => usable_index(&unit.waypoints, unit.next_wp),
    };
    let route = match leader {
        Some(l) if unit.waypoints.is_empty() && !std::ptr::eq(l, unit) => {
            let offset = mission_frame_position(origin, unit.long, unit.lat, 0.0)
                - mission_frame_position(origin, l.long, l.lat, 0.0);
            let mut route = air_route_from(l, origin, unit.height);
            for w in &mut route.waypoints {
                w.position.x += offset.x;
                w.position.z += offset.z;
            }
            route.remove_at_end = unit.delete_on_last_waypoint;
            route
        }
        _ => air_route_from(unit, origin, unit.height),
    };
    state.air.set_route_at(id, route, next);
}

/// Gives a spawned non-player ship or boat its route and notes it in the group's
/// `formation` when it keeps station on the command unit. Returns the last waypoint of
/// its route (`None`: docked, no waypoints).
pub(super) fn route_unit(
    state: &mut SimState,
    unit: &MisUnit,
    id: UnitId,
    kind: UnitKind,
    leader: Option<&MisUnit>,
    origin: WorldPos,
    formation: &mut (Option<UnitId>, Vec<UnitId>),
) -> Option<DVec3> {
    // A docked ship or boat stays at its berth: no route (the data's single waypoint a
    // few hundred metres off at speed 0 marks its heading), stopped.
    if state.units[id.index()].docked {
        state.ai.set_route(id, Route::new(Vec::new(), 0.0));
        return None;
    }
    let position = mission_frame_position(origin, unit.long, unit.lat, unit.height);
    // Group members without their own path follow the command unit's path, keeping
    // their station (start offset from the command unit).
    let (path, offset, next) = match leader {
        Some(l) if unit.waypoints.is_empty() && !std::ptr::eq(l, unit) => (
            &l.waypoints,
            position - mission_frame_position(origin, l.long, l.lat, l.height),
            l.next_wp,
        ),
        _ => (&unit.waypoints, DVec3::ZERO, unit.next_wp),
    };
    if leader.is_some_and(|l| std::ptr::eq(l, unit)) {
        formation.0 = Some(id);
        formation.1.push(id);
    } else if leader.is_some() && unit.waypoints.is_empty() {
        formation.1.push(id);
    }
    let mut route = route_from(path, origin, offset, unit.speed_kn * KNOT);
    if kind == UnitKind::Submarine && unit.height < 0.0 {
        route.depth = Some(-unit.height);
    }
    let last = route.waypoints.last().map(|w| w.position);
    state.ai.set_route_at(id, route, usable_index(path, next));
    last
}

/// The index among the usable (finite) `waypoints` of the routes of waypoint `next`.
fn usable_index(waypoints: &[mis::MisWaypoint], next: usize) -> usize {
    waypoints[..next.min(waypoints.len())]
        .iter()
        .filter(|w| w.long.is_finite() && w.lat.is_finite())
        .count()
}

/// Adds a mission group to a running scenario (campaign traffic streaming in;
/// `documentation/campaign/README.md`): the same filters, routes and station keeping as
/// [`build_scenario`], positions in the scenario's mission frame
/// ([`SimState::mission_origin`]; the map origin if unset), classes through `catalog`
/// (reusing classes already in the state), escort fits for `date` (`YYYYMMDD`,
/// [`crate::asw::equip_units`]). Never makes a player unit. Returns the new ids (existing
/// ids are unchanged; the spawn is deterministic for the same state and group).
pub fn spawn_group(
    state: &mut SimState,
    vfs: &Vfs,
    catalog: &UnitCatalog,
    group: &mis::MisGroup,
    date: u32,
) -> (Vec<UnitId>, LoadReport) {
    let mut spawner = Spawner {
        origin: state.mission_origin.unwrap_or(WorldPos::ORIGIN),
        date: i64::from(date),
        start_hhmm: 0,
        classes: state
            .classes
            .iter()
            .enumerate()
            .map(|(i, c)| (c.name.clone(), Some(ClassId(i as u32))))
            .collect(),
        player_taken: true,
        seated: false,
        hold_delayed: false,
        dormant: Vec::new(),
        named: Vec::new(),
        leave_at_end: Vec::new(),
        exits: Vec::new(),
    };
    let year = i32::try_from(date / 10_000).unwrap_or(0);
    let mut report = LoadReport::default();
    let ids = spawner.spawn(
        state,
        SpawnGroup {
            units: &group.units,
            command: Some(group.command_index()),
            category: group.category,
            event_spawned: true,
        },
        &mut report,
        &mut |name| catalog.load(vfs, name),
        &mut |name| submarine_fit(vfs, name, year),
    );
    // A mission's script counts the newcomers by their classes' figures.
    script_class_figures(vfs, catalog, state);
    // They join on their countries' sides of the scenario's day, as a save restores them.
    crate::sides::settle(state);
    // A unit without a `CfgDate` carries the fit of the date it joined on; a save restores it
    // into a scenario of the patrol's start date, so the date goes into the unit (saved).
    for &id in &ids {
        let u = &mut state.units[id.index()];
        if !u.player && u.fit_date.is_none() {
            u.fit_date = Some(date);
        }
    }
    if state.guns.library.is_none() || state.air.library.is_none() {
        let (guns, air) = catalog.combat_libraries(vfs);
        state.guns.library.get_or_insert(guns);
        state.air.library.get_or_insert(air);
    }
    crate::guns::equip_units(vfs, state, date, &ids);
    crate::asw::equip_units(vfs, state, date, &ids);
    crate::air::equip_units(vfs, state, date, &ids);
    crate::weapons::dated::equip_units(vfs, state, date, &ids);
    crate::sensors::periscope::equip_snorkels(vfs, state, date, &ids);
    crate::fire::equip_units(vfs, state, &ids);
    crate::damage::keel::equip_units(vfs, state, &ids);
    crate::collision::hull::equip_units(vfs, state, &ids);
    crate::deck_cargo::equip_units_with(vfs, Some(&catalog.cargo_def(vfs)), state, date, &ids);
    // Bases come with their groups (campaign air patrols carry their base); each once.
    for b in air_bases(spawner.origin, group.units.iter()) {
        if !state
            .air
            .bases
            .iter()
            .any(|(s, p)| *s == b.0 && p.distance(b.1) < 1.0)
        {
            state.air.bases.push(b);
        }
    }
    tracing::debug!(group = %group.name, spawned = ids.len(), skipped = report.skipped(), "group spawned");
    (ids, report)
}

/// Removes units from a running scenario (campaign traffic streaming out): they stop
/// taking part (marked not alive and [`crate::state::UnitInfo::removed`], left out of the
/// snapshot) without a `Sunk` event. Ids stay stable: the slots are never reused. A unit
/// the mission script can still bring back (held back and not yet entered,
/// [`script::MissionScript::may_return`]) keeps its rows; every other one is released for
/// good ([`SimState::release_units`]: the systems free what they keep for it).
pub fn remove_units(state: &mut SimState, ids: &[UnitId]) {
    let script = state.mission.take();
    remove_units_unless(state, ids, |id| {
        script.as_ref().is_some_and(|s| s.may_return(id))
    });
    state.mission = script;
}

/// [`remove_units`], with `may_return` telling the units a script can bring back (kept
/// whole); the others are released for good ([`SimState::release_units`]).
pub(crate) fn remove_units_unless(
    state: &mut SimState,
    ids: &[UnitId],
    may_return: impl Fn(UnitId) -> bool,
) {
    let mut gone = Vec::new();
    for &id in ids {
        if let Some(u) = state.units.get_mut(id.index())
            && !u.player
        {
            u.alive = false;
            u.removed = true;
            if !may_return(id) {
                gone.push(id);
            }
        }
    }
    state.release_units(&gone);
}

/// An AI route from mission waypoints. A waypoint `Speed` of 0 stops the unit there
/// (`documentation/campaign/layers.md`); a missing one keeps the speed; `Loop` (a 0-based waypoint
/// index) becomes a jump; the route holds course after the last waypoint.
pub(super) fn route_from(
    waypoints: &[mis::MisWaypoint],
    origin: WorldPos,
    offset: DVec3,
    initial_speed: f64,
) -> Route {
    let usable: Vec<&mis::MisWaypoint> = waypoints
        .iter()
        .filter(|w| w.long.is_finite() && w.lat.is_finite())
        .collect();
    let count = usable.len();
    let points = usable
        .iter()
        .map(|w| {
            let mut position = mission_frame_position(origin, w.long, w.lat, 0.0) + offset;
            position.y = 0.0;
            Waypoint {
                position,
                speed: w.speed_kn.is_finite().then(|| w.speed_kn.max(0.0) * KNOT),
                jump: w.loop_to.and_then(|to| {
                    let to = usize::try_from(to).ok()?;
                    (to < count).then_some(Jump {
                        to,
                        probability: w.loop_probability.clamp(0, 100) as u8,
                    })
                }),
            }
        })
        .collect();
    let mut route = Route::new(points, initial_speed);
    route.end = PathEnd::Hold;
    route
}

/// An aircraft's route from its mission waypoints: positions at the waypoint `Height`
/// (the unit's own height when a waypoint gives 0 or less), `Speed` in knots (0 keeps the
/// speed), `Loop` jumps; `DeleteOnLastWaypoint` lands it there.
pub(super) fn air_route_from(
    unit: &MisUnit,
    origin: WorldPos,
    height: f64,
) -> crate::air::AirRoute {
    let usable: Vec<&mis::MisWaypoint> = unit
        .waypoints
        .iter()
        .filter(|w| w.long.is_finite() && w.lat.is_finite())
        .collect();
    let count = usable.len();
    crate::air::AirRoute {
        waypoints: usable
            .iter()
            .map(|w| {
                let mut position = mission_frame_position(origin, w.long, w.lat, 0.0);
                position.y = if w.height > 0.0 { w.height } else { height };
                crate::air::AirWaypoint {
                    position,
                    speed: (w.speed_kn > 0.0).then_some(w.speed_kn * KNOT),
                    jump: w.loop_to.and_then(|to| {
                        let to = usize::try_from(to).ok()?;
                        (to < count).then_some(Jump {
                            to,
                            probability: w.loop_probability.clamp(0, 100) as u8,
                        })
                    }),
                }
            })
            .collect(),
        remove_at_end: unit.delete_on_last_waypoint,
    }
}

/// The tick `minutes` of game time after the start.
fn minutes_to_tick(minutes: i64) -> Tick {
    Tick(
        u64::try_from(minutes)
            .unwrap_or(0)
            .saturating_mul(60 * u64::from(TICKS_PER_SECOND)),
    )
}
