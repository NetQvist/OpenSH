//! Where the groups are: routes, instances and the placement of scripted units.

use super::*;

/// Makes unit names unique inside a group (the sim finds the command unit by name).
pub(super) fn unique_names(units: &mut [SpawnUnit]) {
    let mut seen: HashMap<String, u32> = HashMap::new();
    for u in units.iter_mut() {
        let n = seen.entry(u.name.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            u.name = format!("{} ({})", u.name, n);
        }
    }
}

/// The oldest an instance on a route that ends only after chance back jumps is placed
/// (minutes): 180 days (*ours*). Such an instance sails its rolled route until a roll lets
/// it reach its last waypoint; this only bounds the walk of one whose rolls keep it looping.
pub(super) const CHANCE_LOOP_SAFETY_CAP_MIN: f64 = 180.0 * 1440.0;

pub(super) fn random_entry(group: RandomGroup) -> RandomEntry {
    let mut bounds = Bounds::EMPTY;
    bounds.add(
        group.long,
        group.lat,
        group.start_radius * RADIUS_UNIT_M + FORMATION_MARGIN_M,
    );
    for w in &group.waypoints {
        bounds.add(
            w.long,
            w.lat,
            w.radius.max(0.0) * RADIUS_UNIT_M + FORMATION_MARGIN_M,
        );
    }
    let nominal = path_points(&group.waypoints, |_| Roll::new(0, Purpose::Waypoint, &[]));
    let slack: Vec<f64> = group
        .waypoints
        .iter()
        .enumerate()
        .map(|(k, w)| {
            let prev = if k == 0 {
                group.start_radius
            } else {
                group.waypoints[k - 1].radius
            };
            (w.radius.max(0.0) + prev.max(0.0)) * RADIUS_UNIT_M
        })
        .collect();
    // Placement draws are zero-radius here, so `nominal` is the unrandomised route.
    let bound = route::route_bound((group.long, group.lat), group.speed_kn, &nominal, &slack);
    // One pass of the route with a margin for the waypoint radii.
    let pass = |m: f64| m * 1.05 + 1.0;
    let running = || {
        route::running_time((group.long, group.lat), group.speed_kn, &nominal)
            .unwrap_or(HEAD_START_CAP_MIN)
    };
    let (lifetime, head_min) = match bound {
        _ if !group.delete_on_last_waypoint => (None, running()),
        RouteBound::Finite(m) => (Some(pass(m)), pass(m)),
        RouteBound::Chance(m) => {
            let head = pass(m).max(HEAD_START_CAP_MIN);
            (Some(CHANCE_LOOP_SAFETY_CAP_MIN.max(head)), head)
        }
        RouteBound::Endless => (None, running()),
    };
    RandomEntry {
        group,
        bounds,
        lifetime,
        head_min,
    }
}

pub(super) fn scripted_entry(group: ScriptedGroup) -> ScriptedEntry {
    let mut bounds = Bounds::EMPTY;
    for su in &group.units {
        let u = &su.unit;
        bounds.add(
            u.long,
            u.lat,
            su.extras.start_radius * RADIUS_UNIT_M + 1000.0,
        );
        for w in &u.waypoints {
            bounds.add(w.long, w.lat, w.radius.max(0.0) * RADIUS_UNIT_M + 1000.0);
        }
    }
    // Followers keep their offset from the leader along the whole route.
    let leader = group.leader().unit.clone();
    let (mut max_de, mut max_dn) = (0.0f64, 0.0f64);
    for su in &group.units {
        max_de = max_de.max((su.unit.long - leader.long).abs());
        max_dn = max_dn.max((su.unit.lat - leader.lat).abs());
    }
    bounds.min_e -= max_de;
    bounds.max_e += max_de;
    bounds.min_n -= max_dn;
    bounds.max_n += max_dn;
    ScriptedEntry { group, bounds }
}

/// Instances of a random group alive at `t`.
///
/// Spawn attempt `k` (from 1: the first roll is one interval after the start) happens at
/// `entry + k * DelayMinInterv` while inside the
/// group's window and succeeds with `SpawnProbability` percent (Likely). An instance
/// starts at the group's position (within `RandStartRadius`), runs its route at the
/// group's speed and is removed at its last waypoint with `DeleteOnLastWaypoint`.
/// Groups whose route never ends (a back jump of 100 %, a leg without speed, or no
/// `DeleteOnLastWaypoint`) keep every instance a successful roll made: each roll makes a
/// new one, and none goes (twoteam/behaviour_spec_two_team.md 9.1 (A)). Of the rolls
/// before a patrol's start only those of the last running time of the route (one pass of
/// it; [`HEAD_START_CAP_MIN`], three weeks, when none can be worked out) are placed; `origin` is the patrol's start (the asked time itself
/// when the campaign has none), and every later roll up to `t` adds an instance. Routes
/// that end only after chance back jumps repeat like finite ones: of the rolls before
/// `origin` those of the last [`HEAD_START_CAP_MIN`] (never less than one pass of the
/// route) are placed, every later roll adds an instance, and each sails its rolled route
/// until it reaches its last waypoint, at most [`CHANCE_LOOP_SAFETY_CAP_MIN`].
///
/// This is the traffic's head start: every instance that set out before `t` and is still
/// on its route is placed where its route has taken it by `t`, computed directly.
pub(super) fn random_instances(
    e: &RandomEntry,
    index: u32,
    t: CampaignTime,
    seed: u64,
    origin: CampaignTime,
    reroutes: &Reroutes,
) -> Vec<Placed> {
    let g = &e.group;
    // A random group's `DelayMin` has no effect (twoteam/behaviour_spec_two_team.md 9.1
    // (A?), corrected: the rolls count from the group's own entry date and time).
    let first = g.window.entry.0;
    let last_time = t.0.min(g.window.exit.0.saturating_sub(1));
    let interval = g.interval_min;
    // The first roll is one interval after the start (twoteam/behaviour_spec_two_team.md
    // 9.1a (A)); without an interval there is the one attempt at the start.
    let k_first = i64::from(interval > 0);
    if last_time < first + k_first * interval {
        return Vec::new();
    }
    let k_max = if interval > 0 {
        (last_time - first) / interval
    } else {
        0
    };
    let spawn_ok = |k: i64| {
        Roll::new(
            seed,
            Purpose::Spawn,
            &[Layer::Random.id(), u64::from(index), k as u64],
        )
        .chance(g.spawn_probability, 0)
    };
    let mut out = Vec::new();
    match e.lifetime {
        None => {
            // Every successful roll adds an instance, none goes (9.1): from the head
            // start before the patrol's start to `t`.
            let k_lo = if interval > 0 {
                ((origin.0 as f64 - e.head_min - first as f64) / interval as f64)
                    .ceil()
                    .max(0.0) as i64
            } else {
                0
            }
            .max(k_first);
            for k in k_lo..=k_max.min(k_lo.saturating_add(MAX_ATTEMPTS)) {
                if spawn_ok(k)
                    && let Some(p) =
                        place_random(g, index, k, first + k * interval, t, seed, reroutes)
                {
                    out.push(p);
                }
            }
        }
        Some(life) => {
            // The earliest set-out placed: no older than the instance's lifetime, nor before
            // the head start ahead of the patrol's start (a finite route's head start is its
            // lifetime, so only a chance loop's is the nearer bound).
            let oldest = (t.0 as f64 - life).max(origin.0.min(t.0) as f64 - e.head_min);
            let k_min = if interval > 0 {
                ((oldest - first as f64) / interval as f64).ceil().max(0.0) as i64
            } else {
                0
            };
            for k in k_min.max(k_first).max(k_max - MAX_ATTEMPTS)..=k_max {
                let spawned = first + k * interval;
                if (spawned as f64) < oldest {
                    continue;
                }
                if spawn_ok(k)
                    && let Some(p) = place_random(g, index, k, spawned, t, seed, reroutes)
                {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// One instance spawned at `spawned` (attempt `k`) walked to `t`; `None` once removed. A
/// branch the group was rerouted at takes the way chosen ([`Reroutes`]), else its roll.
pub(super) fn place_random(
    g: &RandomGroup,
    index: u32,
    k: i64,
    spawned: i64,
    t: CampaignTime,
    seed: u64,
    reroutes: &Reroutes,
) -> Option<Placed> {
    let ids = [Layer::Random.id(), u64::from(index), k as u64];
    let key = GroupKey {
        layer: Layer::Random,
        index,
        instance: u32::try_from(k).unwrap_or(u32::MAX),
    };
    let (se, sn) = Roll::new(seed, Purpose::Start, &ids).in_disc(g.start_radius * RADIUS_UNIT_M);
    let start = (g.long + se, g.lat + sn);
    let mut points = path_points(&g.waypoints, |wp| {
        Roll::new(
            seed,
            Purpose::Waypoint,
            &[ids[0], ids[1], ids[2], wp as u64],
        )
    });
    let end = if g.delete_on_last_waypoint {
        PathEnd::Delete
    } else {
        // Without `DeleteOnLastWaypoint` an instance sails straight on at the last
        // waypoint's speed (twoteam/behaviour_spec_two_team.md 9.1 (A)).
        PathEnd::Continue
    };
    let motion = route::walk(
        start,
        g.speed_kn,
        g.heading_deg,
        &points,
        end,
        (t.0 - spawned) as f64,
        |wp, visit| {
            reroutes.jump_or(key, wp, || {
                Roll::new(
                    seed,
                    Purpose::Jump,
                    &[ids[0], ids[1], ids[2], wp as u64, visit],
                )
                .chance(g.waypoints[wp].loop_probability, 0)
            })
        },
    );
    reroutes.settle(key, &mut points, motion.next);
    (motion.state != MotionState::Finished).then_some(Placed {
        key,
        started: CampaignTime(spawned),
        points,
        motion,
        start,
    })
}

/// A scripted or land group at `t`: active while its command unit's window contains `t`,
/// dead-reckoned along the command unit's route from its entry time.
pub(super) fn scripted_placement(
    e: &ScriptedEntry,
    layer: Layer,
    index: u32,
    t: CampaignTime,
    seed: u64,
    reroutes: &Reroutes,
) -> Option<Placed> {
    let g = &e.group;
    let leader = g.leader();
    let w = leader.extras.window;
    if !w.contains(t) {
        return None;
    }
    let u = &leader.unit;
    let ids = [layer.id(), u64::from(index), 0];
    let (se, sn) =
        Roll::new(seed, Purpose::Start, &ids).in_disc(leader.extras.start_radius * RADIUS_UNIT_M);
    let start = (u.long + se, u.lat + sn);
    let key = GroupKey {
        layer,
        index,
        instance: 0,
    };
    let mut points = path_points(&u.waypoints, |wp| {
        Roll::new(seed, Purpose::Waypoint, &[ids[0], ids[1], 0, wp as u64])
    });
    let started = w.entry.plus_minutes(u.delay_min.max(0) as f64);
    let static_unit = matches!(g.category, GroupCategory::Land)
        || u.speed_kn <= 0.0
            && points
                .iter()
                .all(|p| p.speed_kn.is_nan() || p.speed_kn <= 0.0);
    let motion = if static_unit {
        route::Motion {
            east: start.0,
            north: start.1,
            course_deg: u.heading_deg,
            speed_kn: 0.0,
            next: None,
            state: MotionState::Stopped,
        }
    } else {
        route::walk(
            start,
            u.speed_kn,
            u.heading_deg,
            &points,
            if u.delete_on_last_waypoint {
                PathEnd::Delete
            } else {
                PathEnd::Stop
            },
            t.minutes_since(started).max(0) as f64,
            |wp, visit| {
                reroutes.jump_or(key, wp, || {
                    Roll::new(seed, Purpose::Jump, &[ids[0], ids[1], 0, wp as u64, visit])
                        .chance(u.waypoints[wp].loop_probability, 0)
                })
            },
        )
    };
    reroutes.settle(key, &mut points, motion.next);
    (motion.state != MotionState::Finished).then_some(Placed {
        key,
        started,
        points: if static_unit { Vec::new() } else { points },
        motion,
        start: (u.long, u.lat),
    })
}
