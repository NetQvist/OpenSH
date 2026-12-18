use super::*;
use crate::layers::tests::RND;
use crate::roster::RosterClass;
use opensh_core::coords::GeoPos;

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
        let expected = age_min * 10.0 * opensh_sim::physics::KNOT * 60.0;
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
    let run = 5.0 * 86_400.0 * 10.0 * opensh_sim::physics::KNOT;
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
    let end_min = 4_000_000.0 / (10.0 * opensh_sim::physics::KNOT * 60.0);
    let before = c.spawns_in(set_out.plus_minutes(end_min - 30.0), &Area::World, 3);
    assert_eq!(before.len(), 1);
    assert!(before[0].position.east() < 4_000_000.0);
    assert!(
        c.spawns_in(set_out.plus_minutes(end_min + 30.0), &Area::World, 3)
            .is_empty()
    );
}

#[test]
fn chance_loops_repeat_within_the_cap() {
    // A 50 % jump back to the start at the last waypoint: daily attempts all month,
    // each instance at most the cap old.
    let c = campaign_with(|g| {
        g.waypoints[1].loop_to = Some(0);
        g.waypoints[1].loop_probability = 50;
        g.window.exit = CampaignTime::from_codes(19410401, 0).unwrap();
    });
    let t = CampaignTime::from_codes(19410320, 1200).unwrap();
    let groups = c.spawns_in(t, &Area::World, 1);
    assert!(groups.len() > 2, "{}", groups.len());
    for g in &groups {
        let age = t.minutes_since(g.started) as f64;
        assert!((0.0..=HEAD_START_CAP_MIN).contains(&age), "{age}");
    }
    assert_eq!(c.spawns_in(t, &Area::World, 1), groups);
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
