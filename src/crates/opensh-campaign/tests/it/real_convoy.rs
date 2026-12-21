//! Real-data group `real_convoy`: a convoy of the stock campaign layers with its escorts
//! (formation from the data, dated fits, crew ratings) against a scripted boat that
//! attacks submerged from ahead and then goes deep and silent; detection, attack and
//! escape over seeds, 1940 against 1943. Run: `OPENSH_DATA=../assets/stock cargo test -p
//! opensh-campaign --release --test real_convoy -- --ignored --nocapture`.

use std::time::Instant;

use glam::DVec2;
use opensh_campaign::{
    Area, Campaign, CampaignTime, GroupCategory, Layer, SpawnGroup, StraggleRule, UnitInPlay,
    stragglers, to_mis_file,
};
use opensh_core::coords::WorldPos;
use opensh_sim::asw::EscortMode;
use opensh_sim::data::UnitCatalog;
use opensh_sim::mission::mis::{MisHeader, MisUnit};
use opensh_sim::mission::{self, SLICE_PLAYER_CLASS};
use opensh_sim::physics::KNOT;
use opensh_sim::{Command, Order, SimEventKind, SimState, UnitId, UnitKind, step};
use opensh_testkit::{data_sets, par_map};
use opensh_vfs::Vfs;

const NORTH_ATLANTIC: Area = Area::Box {
    west: -45.0,
    east: -10.0,
    south: 40.0,
    north: 62.0,
};

/// The largest convoy (merchants, escorts ≥ 2) in the North Atlantic on one of the first
/// days of the month.
fn find_convoy(c: &Campaign, year: i32, month: u32) -> Option<(SpawnGroup, u32)> {
    (1..=28).step_by(3).find_map(|day| {
        let date = year as u32 * 10_000 + month * 100 + day;
        let t = CampaignTime::from_codes(i64::from(date), 1200)?;
        c.spawns_in(t, &NORTH_ATLANTIC, 1)
            .into_iter()
            .filter(|g| g.key.layer == Layer::Random && g.category == GroupCategory::Sea)
            .filter(|g| {
                let (m, e) = g.count_escorts();
                m >= 5 && e >= 2 && g.speed_kn > 3.0
            })
            .max_by_key(|g| g.units.len())
            .map(|g| (g, date))
    })
}

#[derive(Debug, Default, Clone, Copy)]
struct Outcome {
    detected: bool,
    attacked: bool,
    patterns: u32,
    hedgehog: u32,
    hits: u32,
    damaged: bool,
    sunk: bool,
    escaped: bool,
    first_detection: Option<f64>,
    fired_at: Option<f64>,
    sonar_contact: bool,
    hydrophone_contact: bool,
    closest_escort: f64,
}

/// One run: the boat ahead of the convoy guide, off its track, at periscope depth,
/// waiting at 2 kt; fires a fan of four torpedoes at the nearest merchant inside 1200 m,
/// then dives to 120 m, rigs for silent running and creeps away abeam; 3 hours.
fn run(vfs: &Vfs, catalog: &UnitCatalog, group: &SpawnGroup, date: u32, seed: u64) -> Outcome {
    let course = group.course_deg.to_radians();
    let fwd = DVec2::new(course.sin(), course.cos());
    let side = DVec2::new(course.cos(), -course.sin());
    let p = group.position.to_mission();
    // The boat's start varies with the seed: 5..9 km ahead, 600..2400 m off the track on
    // either side.
    let r = |k: u64| ((seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (k * 8)) & 0xFF) as f64 / 255.0;
    let off = (600.0 + 1800.0 * r(1)) * if r(2) < 0.5 { -1.0 } else { 1.0 };
    let at = DVec2::new(p[0], p[1]) + fwd * (5000.0 + 4000.0 * r(3)) + side * off;
    let header = MisHeader {
        year: (date / 10_000) as i32,
        month: date / 100 % 100,
        day: date % 100,
        hour: 12,
        ..MisHeader::default()
    };
    let year = header.year;
    let mut file = to_mis_file(std::slice::from_ref(group), header);
    file.units.push(MisUnit {
        section: "Unit 1".into(),
        name: "Boat".into(),
        class: SLICE_PLAYER_CLASS.into(),
        type_code: 200,
        side: 2,
        commander: true,
        long: at.x,
        lat: at.y,
        height: -10.0,
        heading_deg: (group.course_deg + 180.0).rem_euclid(360.0),
        crew_rating: 3,
        ..MisUnit::default()
    });
    let mut scenario = mission::build_scenario(
        &file,
        seed,
        |n| catalog.load(vfs, n),
        |n| mission::submarine_fit(vfs, n, year),
    );
    mission::finish_scenario(vfs, &mut scenario.state, date, 3);
    let state = &mut scenario.state;
    let boat = state.player().expect("boat");
    let escorts: Vec<UnitId> = state
        .ids()
        .filter(|&u| {
            u != boat && state.asw.escort(u).is_some() && !state.asw.launchers(u).is_empty()
        })
        .collect();
    let mut events = Vec::new();
    let order = |command| Order {
        unit: boat,
        command,
    };
    step(
        state,
        &[
            order(Command::Depth(13.0)),
            order(Command::Speed(2.0 * KNOT)),
        ],
        &mut events,
    );
    let mut out = Outcome {
        closest_escort: f64::INFINITY,
        ..Outcome::default()
    };
    let mut fired = false;
    let mut last_hunt = 0.0;
    let ticks = 3 * 3600 * 20;
    for k in 0..ticks {
        let t = k as f64 * 0.05;
        let mut orders = Vec::new();
        if !fired && k % 20 == 0 && state.units[boat.index()].alive {
            let bp = state.bodies[boat.index()].position;
            let target = state
                .ids()
                .filter(|&u| {
                    let i = &state.units[u.index()];
                    i.alive && i.kind == UnitKind::Ship && !escorts.contains(&u)
                })
                .map(|u| (u, (state.bodies[u.index()].position - bp).length()))
                .filter(|(_, d)| *d < 1200.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((u, _)) = target {
                let tb = state.bodies[u.index()];
                let d = tb.position - bp;
                let v = tb.forward() * tb.speed;
                let c = opensh_sim::ram::intercept_course(
                    DVec2::new(d.x, d.z),
                    DVec2::new(v.x, v.z),
                    20.0,
                );
                for (tube, off) in [-4.0f64, -1.5, 1.5, 4.0].into_iter().enumerate() {
                    orders.push(order(Command::Fire {
                        tube: tube as u8,
                        course: c + off.to_radians(),
                        depth: 4.0,
                        speed_setting: 1,
                    }));
                }
                fired = true;
                out.fired_at = Some(t);
            }
        }
        if fired && k % (60 * 20) == 0 {
            orders.push(order(Command::Depth(120.0)));
            orders.push(order(Command::SilentRunning(true)));
            let away = (group.course_deg + 90.0).to_radians();
            orders.push(order(Command::Course(away)));
        }
        let first = events.len();
        step(state, &orders, &mut events);
        for e in &events[first..] {
            match &e.kind {
                SimEventKind::DepthChargesInWater { .. } => {
                    out.attacked = true;
                    out.patterns += 1;
                }
                SimEventKind::HedgehogFired { .. } => {
                    out.attacked = true;
                    out.hedgehog += 1;
                }
                SimEventKind::TorpedoHit { .. } => out.hits += 1,
                SimEventKind::Sunk { unit } if *unit == boat => out.sunk = true,
                _ => {}
            }
        }
        if k % 20 == 0 {
            let bp = state.bodies[boat.index()].position;
            for &e in &escorts {
                let a = &state.sensors.acoustic;
                out.sonar_contact |= a.sonar_fix(e, boat).is_some();
                out.hydrophone_contact |= a.hydrophone_fix(e, boat).is_some();
                if state.units[e.index()].alive {
                    let d = (state.bodies[e.index()].position - bp).with_y(0.0).length();
                    out.closest_escort = out.closest_escort.min(d);
                }
            }
            let hunting = escorts.iter().any(|&e| {
                state
                    .asw
                    .escort(e)
                    .is_some_and(|v| v.mode != EscortMode::Patrol && v.target == Some(boat))
            });
            if hunting {
                last_hunt = t;
                if !out.detected {
                    out.detected = true;
                    out.first_detection = Some(t);
                }
            }
        }
        if !state.units[boat.index()].alive {
            out.sunk = true;
            break;
        }
    }
    out.damaged = state.damage.integrity(boat) < 0.999;
    out.escaped = !out.sunk && (3.0 * 3600.0 - last_hunt) > 900.0;
    check_escorts(state, &escorts);
    out
}

/// No escort is left hunting without a contact for hours, or far off its convoy.
fn check_escorts(state: &SimState, escorts: &[UnitId]) {
    for &e in escorts {
        if !state.units[e.index()].alive {
            continue;
        }
        if let Some(s) = state.convoy.station_position(e) {
            let d = (s - state.bodies[e.index()].position).with_y(0.0).length();
            let v = state.asw.escort(e).unwrap();
            assert!(
                d < 40_000.0,
                "escort {e:?} {d:.0} m from its station in mode {:?}",
                v.mode
            );
        }
    }
}

#[test]
#[ignore]
fn real_convoy_slow_escorts_by_year() {
    let Some((_, vfs)) = data_sets().into_iter().find(|(label, _)| *label == "stock") else {
        eprintln!("skipped: set OPENSH_DATA");
        return;
    };
    let campaign = Campaign::load(&vfs).expect("campaign");
    let catalog = UnitCatalog::build(&vfs);
    let seeds: u64 = std::env::var("OPENSH_CONVOY_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(6);
    // The two years (and their seeds) are independent: all at once, printed in year order.
    let outs = par_map(&[(1940, 9), (1943, 5)], |&(year, month)| {
        use std::fmt::Write as _;
        let mut out = String::new();
        let (group, date) = find_convoy(&campaign, year, month).expect("a convoy");
        let (m, e) = group.count_escorts();
        let g = group.geo();
        writeln!(
            out,
            "{date}: `{}` {m} merchants + {e} escorts at {:.1}N {:.1}W, {:.0}° {:.1} kt",
            group.name, g.lat, -g.lon, group.course_deg, group.speed_kn
        )
        .unwrap();
        let started = Instant::now();
        // The seeds run in parallel; their outcomes print in seed order.
        let seed_list: Vec<u64> = (1..=seeds).collect();
        let all = par_map(&seed_list, |&seed| run(&vfs, &catalog, &group, date, seed));
        for (seed, o) in seed_list.iter().zip(&all) {
            writeln!(out, "  seed {seed}: {o:?}").unwrap();
        }
        let n = all.len() as f64;
        let share = |f: fn(&Outcome) -> bool| all.iter().filter(|o| f(o)).count() as f64 / n;
        writeln!(
            out,
            "  {year}: detected {:.0} %, attacked {:.0} %, damaged {:.0} %, sunk {:.0} %, escaped {:.0} %; patterns {:.1}, hedgehog {:.1}, torpedo hits {:.1} per run ({:.1?})",
            100.0 * share(|o| o.detected),
            100.0 * share(|o| o.attacked),
            100.0 * share(|o| o.damaged),
            100.0 * share(|o| o.sunk),
            100.0 * share(|o| o.escaped),
            all.iter().map(|o| f64::from(o.patterns)).sum::<f64>() / n,
            all.iter().map(|o| f64::from(o.hedgehog)).sum::<f64>() / n,
            all.iter().map(|o| f64::from(o.hits)).sum::<f64>() / n,
            started.elapsed()
        )
        .unwrap();
        out
    });
    for out in outs {
        eprint!("{out}");
    }
}

/// The ships of `state` (not the boat) as the streaming's straggler rule judges them, with
/// their ids.
fn ships_in_play(state: &SimState) -> (Vec<UnitId>, Vec<UnitInPlay>) {
    use opensh_sim::convoy::MemberState;
    state
        .ids()
        .filter(|&u| {
            let i = &state.units[u.index()];
            i.kind == UnitKind::Ship && !i.player && !i.removed
        })
        .map(|u| {
            let b = &state.bodies[u.index()];
            let unit = UnitInPlay {
                position: WorldPos(b.position),
                alive: state.units[u.index()].alive,
                fallen_out: matches!(
                    state.convoy.member_state(u),
                    Some(MemberState::Straggling | MemberState::Scattered)
                ),
                speed: b.speed.abs(),
                station: state.convoy.station_position(u).map(WorldPos),
            };
            (u, unit)
        })
        .unzip()
}

/// A convoy of the data formed in the simulation streams as one group: after ten minutes
/// under way its merchants and its escort screen split nothing off; a merchant taken out
/// of the formation (as at her first damage) then falls out alone
/// (`documentation/campaign/layers.md`, "Streaming").
#[test]
#[ignore]
fn real_convoy_formation_streams_as_one_group() {
    use opensh_sim::state::ShipCategory;
    let Some((_, vfs)) = data_sets().into_iter().find(|(label, _)| *label == "stock") else {
        eprintln!("skipped: set OPENSH_DATA");
        return;
    };
    let campaign = Campaign::load(&vfs).expect("campaign");
    let catalog = UnitCatalog::build(&vfs);
    let rule = StraggleRule::default();
    for (year, month) in [(1940, 9), (1943, 5)] {
        let (group, date) = find_convoy(&campaign, year, month).expect("a convoy");
        let header = MisHeader {
            year: (date / 10_000) as i32,
            month: date / 100 % 100,
            day: date % 100,
            hour: 12,
            ..MisHeader::default()
        };
        let mut file = to_mis_file(std::slice::from_ref(&group), header);
        let p = group.position.to_mission();
        // The boat 60 km off, out of the way.
        file.units.push(MisUnit {
            section: "Unit 1".into(),
            name: "Boat".into(),
            class: SLICE_PLAYER_CLASS.into(),
            type_code: 200,
            side: 2,
            commander: true,
            long: p[0] + 60_000.0,
            lat: p[1],
            crew_rating: 3,
            ..MisUnit::default()
        });
        let mut scenario = mission::build_scenario(
            &file,
            1,
            |n| catalog.load(&vfs, n),
            |n| mission::submarine_fit(&vfs, n, year),
        );
        mission::finish_scenario(&vfs, &mut scenario.state, date, 3);
        let state = &mut scenario.state;
        let mut events = Vec::new();
        for _ in 0..10 * 60 * 20 {
            events.clear();
            step(state, &[], &mut events);
        }
        let (ids, units) = ships_in_play(state);
        assert!(units.len() >= 7, "{year}: {} ships", units.len());
        let split = stragglers(&units, &rule);
        assert!(
            split.is_empty(),
            "{year}: `{}` splits {split:?} of {} ships",
            group.name,
            units.len()
        );
        let merchant = (0..ids.len())
            .find(|&k| {
                state.class_of(ids[k]).category() == ShipCategory::Merchant
                    && state.convoy.station_position(ids[k]).is_some()
            })
            .expect("a merchant on station");
        assert!(opensh_sim::convoy::leave(state, ids[merchant], &mut events));
        let (_, units) = ships_in_play(state);
        assert_eq!(stragglers(&units, &rule), vec![merchant], "{year}");
        eprintln!(
            "{year}: `{}` {} ships stream as one; a merchant out of the formation falls out",
            group.name,
            units.len()
        );
    }
}

/// A hash of every group's placement in the North Atlantic every 30 minutes over a day
/// (key, place to the metre, the remaining route's jump chances), leaving out `skip`.
fn day_hash(c: &Campaign, day: CampaignTime, skip: &[opensh_campaign::GroupKey]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for half in 0..48 {
        let t = day.plus_minutes(30.0 * f64::from(half));
        for g in c.spawns_in(t, &NORTH_ATLANTIC, 1) {
            if skip.contains(&g.key) {
                continue;
            }
            g.key.hash(&mut h);
            (
                g.position.east().round() as i64,
                g.position.north().round() as i64,
            )
                .hash(&mut h);
            for w in &g.route {
                w.loop_probability.hash(&mut h);
            }
        }
    }
    h.finish()
}

/// The extra `convoy_reroute` on the real layers: how many sea routes of each set have a
/// branch to take (printed); an attacked convoy keeps the way chosen on the route it sails;
/// the other groups and, with no reroute (the extra off), every group are placed as the data's
/// rolls place them over a day.
#[test]
#[ignore]
fn real_convoy_reroutes_after_attacks() {
    opensh_testkit::par_sets(|label, vfs| {
        let started = Instant::now();
        let campaign = Campaign::load(vfs).expect("campaign");
        let b = campaign.route_branches();
        println!(
            "{label}: {} sea routes, {} with a branch, {} of them of two or more ships",
            b.routes, b.branched, b.convoys
        );
        assert!(b.convoys > 0, "{label}: no convoy route with a branch");
        let day = CampaignTime::parse("1941-06-01T00:00").unwrap();
        let reference = day_hash(&campaign, day, &[]);
        let rerouted = Campaign::load(vfs).expect("campaign");
        let mut done = Vec::new();
        for g in rerouted.spawns_in(day, &NORTH_ATLANTIC, 1) {
            if g.units.len() < 2 || g.category != GroupCategory::Sea {
                continue;
            }
            if let Some(r) = rerouted.reroute(g.key, day, 1, None) {
                done.push(r);
            }
        }
        println!("{label}: {} convoys rerouted at sea on {day:?}", done.len());
        assert!(!done.is_empty(), "{label}: no convoy with a branch ahead");
        let keys: Vec<_> = done.iter().map(|r| r.key).collect();
        // The groups not attacked are placed as before.
        assert_eq!(
            day_hash(&rerouted, day, &keys),
            day_hash(&campaign, day, &keys),
            "{label}"
        );
        // Each attacked convoy's route ahead keeps the way chosen.
        let now = rerouted.spawns_in(day, &NORTH_ATLANTIC, 1);
        for r in &done {
            let g = now.iter().find(|g| g.key == r.key).expect("still at sea");
            let i = g.route.len() + r.waypoint - r.route_len;
            assert_eq!(
                g.route[i].loop_probability,
                if r.take { 100 } else { 0 },
                "{label}: {}",
                g.name
            );
        }
        // Without reroutes every group is placed by the data's rolls.
        rerouted.set_reroutes(Default::default());
        assert_eq!(day_hash(&rerouted, day, &[]), reference, "{label}");
        println!("{label}: {:.1} s", started.elapsed().as_secs_f64());
    });
}
