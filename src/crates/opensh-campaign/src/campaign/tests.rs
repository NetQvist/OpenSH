use super::*;
use crate::layers::tests::RND;
use crate::roster::RosterClass;
use opensh_core::coords::GeoPos;
use opensh_core::units::MISSION_KNOT;

fn campaign() -> Campaign {
    let file = parse_layer(RND.as_bytes(), Layer::Random).unwrap();
    let mut roster = Roster::default();
    roster.add(RosterClass {
        class_name: "DDTest".into(),
        origin: "British".into(),
        category: "Sea".into(),
        type_code: 4,
        appearance: 19380101,
        disappearance: 19460101,
        display_name: "Test DD".into(),
        hulls: Vec::new(),
    });
    Campaign::from_layers(vec![(Layer::Random, file)], roster)
}

#[test]
fn daily_convoy_instances() {
    let c = campaign();
    // Route: 1200 km east at 10 knots = 64.8 h; a spawn every 24 h from 01:00 on
    // 1 January 1941, so on 10 January 12:00 three instances are under way.
    let t = CampaignTime::from_codes(19410110, 1200).unwrap();
    let groups = c.spawns_in(t, &Area::World, 1);
    assert_eq!(groups.len(), 3, "{groups:#?}");
    for g in &groups {
        assert_eq!(g.units.len(), 6);
        assert_eq!(g.count_escorts(), (4, 2));
        assert!(
            g.units
                .iter()
                .filter(|u| u.escort)
                .all(|u| u.class == "DDTest")
        );
        assert!((g.course_deg - 90.0).abs() < 1e-6);
        assert_eq!(g.state, MotionState::Moving);
        let age_min = t.minutes_since(g.started) as f64;
        let expected = age_min * 10.0 * MISSION_KNOT * 60.0;
        assert!((g.position.east() - expected).abs() < 1.0);
    }
    // Same seed, same answer; the area only filters.
    let again = c.spawns_in(t, &Area::World, 1);
    assert_eq!(groups, again);
    let first = &groups[0];
    let near = c.spawns_in(t, &Area::around(first.geo(), 10_000.0), 1);
    assert_eq!(near.len(), 1);
    assert_eq!(near[0], *first);
    // After the window plus the route time, nothing is left.
    let late = CampaignTime::from_codes(19410301, 0).unwrap();
    assert!(c.spawns_in(late, &Area::World, 1).is_empty());
}

/// The fixture's convoy changed by `edit` (its template is the only one).
fn campaign_with(edit: impl FnOnce(&mut RandomGroup)) -> Campaign {
    let mut file = parse_layer(RND.as_bytes(), Layer::Random).unwrap();
    edit(&mut file.random[0]);
    let roster = campaign().roster;
    Campaign::from_layers(vec![(Layer::Random, file)], roster)
}

#[test]
fn head_start_places_a_convoy_mid_route() {
    // One attempt (no repeat; `DelayMin` has no effect) at the entry, 1941-01-01 00:00; 4000 km due east at 10 knots.
    let c = campaign_with(|g| {
        g.interval_min = 0;
        g.waypoints[1].long = 4_000_000.0;
    });
    let set_out = CampaignTime::from_codes(19410101, 0).unwrap();
    let patrol = set_out.plus_minutes(5.0 * 1440.0);
    let groups = c.spawns_in(patrol, &Area::World, 3);
    assert_eq!(groups.len(), 1, "{groups:#?}");
    let g = &groups[0];
    assert_eq!(g.started, set_out);
    let run = 5.0 * 86_400.0 * 10.0 * MISSION_KNOT;
    assert!(
        (g.position.east() - run).abs() < 1.0,
        "{}",
        g.position.east()
    );
    assert!((g.position.north() - 6_000_000.0).abs() < 1e-6);
    assert!((g.course_deg - 90.0).abs() < 1e-9 && g.speed_kn == 10.0);
    assert_eq!(g.state, MotionState::Moving);
    // Past the first waypoint: the rest of the route is the last waypoint only.
    assert_eq!(g.route.len(), 1);
    // The members in formation about it, turned to its course.
    for u in &g.units {
        let (de, dn) = rotate(u.station, g.course_deg);
        assert!((u.position.east() - g.position.east() - de).abs() < 1e-6);
        assert!((u.position.north() - g.position.north() - dn).abs() < 1e-6);
        assert_eq!(u.heading_deg, g.course_deg);
    }
    // Deterministic: the same seed gives the same group, in any area holding it.
    assert_eq!(c.spawns_in(patrol, &Area::World, 3), groups);
    assert_eq!(
        c.spawns_in(patrol, &Area::around(g.geo(), 20_000.0), 3),
        groups
    );
    // Nothing beyond the route's end: still short of it just before, gone after.
    let end_min = 4_000_000.0 / (10.0 * MISSION_KNOT * 60.0);
    let before = c.spawns_in(set_out.plus_minutes(end_min - 30.0), &Area::World, 3);
    assert_eq!(before.len(), 1);
    assert!(before[0].position.east() < 4_000_000.0);
    assert!(
        c.spawns_in(set_out.plus_minutes(end_min + 30.0), &Area::World, 3)
            .is_empty()
    );
}

/// The fixture's convoy on a chance loop: a back jump of `percent` from its last waypoint to
/// the first (one lap 1200 km, about 2.7 days at 10 knots), a roll a day until the year's end.
fn chance_loop(percent: i64) -> Campaign {
    campaign_with(|g| {
        g.waypoints[1].loop_to = Some(0);
        g.waypoints[1].loop_probability = percent;
        g.window.exit = CampaignTime::from_codes(19420101, 0).unwrap();
    })
}

/// The ages (minutes) of the instances at sea at `t`.
fn ages(c: &Campaign, t: CampaignTime) -> Vec<f64> {
    c.spawns_in(t, &Area::World, 1)
        .iter()
        .map(|g| t.minutes_since(g.started) as f64)
        .collect()
}

#[test]
fn chance_loops_without_a_patrol_start_count_back_from_the_time_asked() {
    // A 50 % jump back to the start: daily attempts all year; asked without a patrol start,
    // the instances are those set out within the head start before the time asked.
    let c = chance_loop(50);
    let t = CampaignTime::from_codes(19410320, 1200).unwrap();
    let a = ages(&c, t);
    assert!(a.len() > 2, "{}", a.len());
    assert!(
        a.iter().all(|age| (0.0..=HEAD_START_CAP_MIN).contains(age)),
        "{a:?}"
    );
    assert_eq!(
        c.spawns_in(t, &Area::World, 1),
        c.spawns_in(t, &Area::World, 1)
    );
}

#[test]
fn the_head_start_of_chance_loops_stays_three_weeks() {
    // At the patrol's start only the rolls of the head start are at sea: three weeks, as one
    // pass of this route is shorter.
    let start = CampaignTime::from_codes(19410320, 1200).unwrap();
    let c = chance_loop(99).with_head_start(start);
    let a = ages(&c, start);
    assert!(a.len() > 10, "{}", a.len());
    assert!(a.iter().all(|age| *age <= HEAD_START_CAP_MIN), "{a:?}");
    assert!(
        a.iter().any(|age| *age > HEAD_START_CAP_MIN - 1440.0),
        "{a:?}"
    );
}

#[test]
fn the_head_start_of_a_slow_chance_loop_is_one_pass() {
    // At 1 knot one pass of the route (1200 km) takes about 27 days, longer than three
    // weeks: the head start is that pass (with its margin), not the three weeks.
    let start = CampaignTime::from_codes(19410320, 1200).unwrap();
    let c = campaign_with(|g| {
        g.speed_kn = 1.0;
        for wp in &mut g.waypoints {
            wp.speed_kn = 1.0;
        }
        g.waypoints[1].loop_to = Some(0);
        g.waypoints[1].loop_probability = 99;
        g.window.exit = CampaignTime::from_codes(19420101, 0).unwrap();
    })
    .with_head_start(start);
    let pass = 1_200_000.0 / (MISSION_KNOT * 60.0);
    assert!(pass > HEAD_START_CAP_MIN);
    let a = ages(&c, start);
    assert!(a.iter().all(|age| *age <= pass * 1.05 + 1.0), "{a:?}");
    assert!(a.iter().any(|age| *age > pass - 1440.0), "{a:?}");
}

#[test]
fn chance_loop_instances_sail_on_after_three_weeks() {
    // A 99 % jump back: an instance whose rolls keep it looping is still at sea a month and
    // three months after it set out; no lifetime cap but the walk's safety bound.
    let start = CampaignTime::from_codes(19410201, 0).unwrap();
    let c = chance_loop(99).with_head_start(start);
    for days in [30.0, 90.0] {
        let t = start.plus_minutes(days * 1440.0);
        let a = ages(&c, t);
        let oldest = a.iter().copied().fold(0.0, f64::max);
        assert!(oldest >= days * 1440.0, "{days} days: {oldest}");
        // Nothing set out before the head start of the patrol's start.
        assert!(oldest <= t.minutes_since(start) as f64 + HEAD_START_CAP_MIN);
        // Deterministic: the same answer asked again.
        assert_eq!(ages(&c, t), a);
    }
}

#[test]
fn a_chance_loop_instance_ends_at_its_last_waypoint() {
    // A 50 % jump back: an instance whose first roll at the last waypoint fails ends there
    // after one pass (64.8 h at mission-layer knots), however young.
    let start = CampaignTime::from_codes(19410201, 0).unwrap();
    let c = chance_loop(50).with_head_start(start);
    let e = &c.random[0];
    let first = e.group.window.entry.0;
    let pass_min = 1_200_000.0 / (10.0 * MISSION_KNOT * 60.0);
    let fails = |k: i64| {
        !Roll::new(1, Purpose::Jump, &[Layer::Random.id(), 0, k as u64, 1, 0]).chance(50, 0)
    };
    let k = (40..80).find(|&k| fails(k)).expect("a failed roll");
    let spawned = first + k * e.group.interval_min;
    let at = |m: f64| CampaignTime(spawned).plus_minutes(m);
    let alive = |t: CampaignTime| {
        c.spawns_in(t, &Area::World, 1)
            .iter()
            .any(|g| g.started == CampaignTime(spawned))
    };
    assert!(alive(at(pass_min - 30.0)));
    assert!(!alive(at(pass_min + 30.0)));
    // And one whose roll took the jump is still at sea then.
    let looped = (40..80).find(|&k| !fails(k)).expect("a taken roll");
    let t = CampaignTime(first + looped * e.group.interval_min).plus_minutes(pass_min + 30.0);
    assert!(
        c.spawns_in(t, &Area::World, 1)
            .iter()
            .any(|g| g.started.0 == first + looped * e.group.interval_min)
    );
}

#[test]
fn the_safety_cap_bounds_the_oldest_chance_loop_instance() {
    // A 99 % jump back, asked eight months into a patrol: about half of the instances are
    // still looping at 180 days, none older is placed.
    let start = CampaignTime::from_codes(19410105, 0).unwrap();
    let c = chance_loop(99).with_head_start(start);
    let t = start.plus_minutes(240.0 * 1440.0);
    let a = ages(&c, t);
    let oldest = a.iter().copied().fold(0.0, f64::max);
    assert!(oldest <= CHANCE_LOOP_SAFETY_CAP_MIN, "{oldest}");
    assert!(
        oldest > CHANCE_LOOP_SAFETY_CAP_MIN - 10.0 * 1440.0,
        "{oldest}"
    );
}

#[test]
fn mission_group_conversion() {
    let c = campaign();
    let t = CampaignTime::from_codes(19410110, 1200).unwrap();
    let g = &c.spawns_in(t, &Area::World, 1)[0];
    let m = g.to_mis_group();
    assert_eq!(m.units.len(), 6);
    assert_eq!(m.command_index(), g.command);
    assert_eq!(m.units[m.command_index()].waypoints.len(), g.route.len());
    assert!(
        m.units
            .iter()
            .enumerate()
            .all(|(i, u)| i == m.command_index() || u.waypoints.is_empty())
    );
    let _ = GeoPos::default();
}

#[test]
fn endless_routes_stack_up_from_the_head_start() {
    // A route that never ends (a 100 % jump back to the start), a roll every 24 h at
    // 100 %: every roll keeps its instance (9.1), the head start counts one route pass back
    // from the patrol's start and later rolls add instances.
    let start = CampaignTime::from_codes(19410120, 0).unwrap();
    let c = campaign_with(|g| {
        g.waypoints[1].loop_to = Some(0);
        g.waypoints[1].loop_probability = 100;
        g.window.exit = CampaignTime::from_codes(19410301, 0).unwrap();
    })
    .with_head_start(start);
    // The head start is one pass of the route (1200 km at 10 knots, 64.8 h): the daily rolls
    // of 18, 19 and 20 January.
    let at_start = c.spawns_in(start, &Area::World, 1).len();
    assert_eq!(at_start, 3);
    let ten_days_on = c.spawns_in(start.plus_minutes(10.0 * 1440.0), &Area::World, 1);
    assert_eq!(
        ten_days_on.len(),
        at_start + 10,
        "ten more rolls, none gone"
    );
    // Without a start the head start counts back from the time asked, by the same pass.
    let plain = campaign_with(|g| {
        g.waypoints[1].loop_to = Some(0);
        g.waypoints[1].loop_probability = 100;
        g.window.exit = CampaignTime::from_codes(19410301, 0).unwrap();
    });
    let late = CampaignTime::from_codes(19410220, 0).unwrap();
    assert_eq!(plain.spawns_in(late, &Area::World, 1).len(), 3);
}

#[test]
fn the_leader_always_comes() {
    // The command entry's single copy has a 0 % chance: it is raised to one and leads.
    let c = campaign_with(|g| {
        g.command_entry = 0;
        g.units[0].count = 1;
        g.units[0].spawn_probability = 0;
        g.units[1].spawn_probability = 0;
    });
    let t = CampaignTime::from_codes(19410102, 1200).unwrap();
    let groups = c.spawns_in(t, &Area::World, 1);
    assert!(!groups.is_empty());
    for g in &groups {
        assert_eq!(g.units.len(), 1, "only the leader");
        assert_eq!(g.units[g.command].class, "TestFreighter");
    }
}

#[test]
fn after_the_last_waypoint_an_instance_without_delete_sails_on() {
    let c = campaign_with(|g| {
        g.delete_on_last_waypoint = false;
        g.interval_min = 0;
        g.waypoints[1].long = 100_000.0;
    });
    let set_out = CampaignTime::from_codes(19410101, 0).unwrap();
    // The route is 100 km at 10 knots (about 5.4 h); a day on it is far past the end.
    let groups = c.spawns_in(set_out.plus_minutes(1440.0), &Area::World, 1);
    assert_eq!(groups.len(), 1);
    let g = &groups[0];
    assert_eq!(g.state, MotionState::Moving);
    assert!(g.position.east() > 150_000.0, "{}", g.position.east());
    assert_eq!(g.speed_kn, 10.0);
}
