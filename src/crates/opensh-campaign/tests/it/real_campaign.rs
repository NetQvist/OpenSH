//! Real-data tests of the campaign layers over the data sets named by `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative roots resolve against `src/`). Ignored by
//! default; run with
//! `cargo test --release -p opensh-campaign -- --ignored --nocapture`.

use std::collections::BTreeMap;
use std::time::Instant;

use opensh_campaign::{Area, Campaign, CampaignTime, GroupCategory, Layer, SpawnGroup};
use opensh_core::coords::GeoPos;
use opensh_testkit::{data_sets, par_sets};
use opensh_vfs::Vfs;

fn load(label: &str, vfs: &Vfs) -> Campaign {
    let started = Instant::now();
    let c = Campaign::load(vfs).expect("campaign loads");
    eprintln!(
        "{label}: loaded in {:.2?}: {:?}",
        started.elapsed(),
        c.report()
    );
    c
}

/// North Atlantic box used for the statistics: 35..65 N, 70 W..5 W.
const NORTH_ATLANTIC: Area = Area::Box {
    west: -70.0,
    east: -5.0,
    south: 35.0,
    north: 65.0,
};

/// A convoy for the statistics: a random-layer sea group with at least five non-escort
/// ships and at least one escort.
fn is_convoy(g: &SpawnGroup) -> bool {
    let (ships, escorts) = g.count_escorts();
    g.key.layer == Layer::Random && g.category == GroupCategory::Sea && ships >= 5 && escorts >= 1
}

#[test]
#[ignore]
fn real_campaign_load_counts() {
    for (label, vfs) in data_sets() {
        let c = load(label, &vfs);
        let r = c.report();
        assert_eq!(r.layers.len(), 3, "{label}");
        // Template counts from notes/formats/mis/README.md (RndGroup sections; groups plus
        // stand-alone units of the scripted and land layers).
        let (rnd, scr, lnd) = match label {
            "stock" => (1716, 10 + 1942, 37 + 129),
            "oae" => (2651, 505 + 6588, 86 + 1702),
            _ => (2849, 662 + 7763, 86 + 2202),
        };
        assert_eq!(r.random_groups, rnd, "{label}");
        assert_eq!(r.scripted_groups, scr, "{label}");
        assert_eq!(r.land_groups, lnd, "{label}");
        assert!(r.roster_classes > 300, "{label}");
        let ordnance = c.ordnance_in(CampaignTime::parse("1941-06-01").unwrap(), &Area::World);
        eprintln!("{label}: ordnance active 1941-06-01: {}", ordnance.len());
    }
}

#[test]
#[ignore]
fn real_campaign_deterministic() {
    for (label, vfs) in data_sets() {
        let c = load(label, &vfs);
        let t = CampaignTime::parse("1942-03-15T06:00").unwrap();
        let a = c.spawns_in(t, &NORTH_ATLANTIC, 7);
        let b = c.spawns_in(t, &NORTH_ATLANTIC, 7);
        assert_eq!(a, b, "{label}");
        // Each group found in the box is found again around its own position.
        for g in a.iter().filter(|g| g.key.layer == Layer::Random).take(20) {
            let near = c.spawns_in(t, &Area::around(g.geo(), 1000.0), 7);
            assert!(near.iter().any(|n| n == g), "{label}: {}", g.name);
        }
        let other = c.spawns_in(t, &NORTH_ATLANTIC, 8);
        eprintln!(
            "{label}: 1942-03-15 North Atlantic: {} groups (seed 7), {} (seed 8)",
            a.len(),
            other.len()
        );
    }
}

#[test]
#[ignore]
fn real_campaign_monthly_north_atlantic() {
    par_sets(|label, vfs| {
        let c = load(label, vfs);
        let started = Instant::now();
        eprintln!(
            "{label}: month    | random sea air | scripted sea air | land | convoys ships/convoy escorts/convoy | unresolved"
        );
        let mut by_year: BTreeMap<i32, (usize, usize, usize)> = BTreeMap::new();
        let mut months = 0;
        let mut queries_s = 0.0;
        for year in 1939..=1945 {
            for month in 1..=12 {
                if (year == 1939 && month < 9) || (year == 1945 && month > 5) {
                    continue;
                }
                let t = CampaignTime::from_ymd_hm(year, month, 1, 12, 0).unwrap();
                let q = Instant::now();
                let groups = c.spawns_in(t, &NORTH_ATLANTIC, 1);
                queries_s += q.elapsed().as_secs_f64();
                months += 1;
                let count = |layer: Layer, cat: GroupCategory| {
                    groups
                        .iter()
                        .filter(|g| g.key.layer == layer && g.category == cat)
                        .count()
                };
                let convoys: Vec<&SpawnGroup> = groups.iter().filter(|g| is_convoy(g)).collect();
                let ships: usize = convoys.iter().map(|g| g.count_escorts().0).sum();
                let escorts: usize = convoys.iter().map(|g| g.count_escorts().1).sum();
                let unresolved: usize = groups.iter().map(|g| g.unresolved_units).sum();
                let e = by_year.entry(year).or_default();
                e.0 += convoys.len();
                e.1 += ships;
                e.2 += escorts;
                let per = |n: usize| {
                    if convoys.is_empty() {
                        0.0
                    } else {
                        n as f64 / convoys.len() as f64
                    }
                };
                eprintln!(
                    "{label}: {year}-{month:02}  | {:>6} {:>3} | {:>8} {:>3} | {:>4} | {:>7} {:>12.1} {:>14.1} | {unresolved}",
                    count(Layer::Random, GroupCategory::Sea),
                    count(Layer::Random, GroupCategory::Air),
                    count(Layer::Scripted, GroupCategory::Sea),
                    count(Layer::Scripted, GroupCategory::Air),
                    groups.iter().filter(|g| g.key.layer == Layer::Land).count(),
                    convoys.len(),
                    per(ships),
                    per(escorts),
                );
            }
        }
        for (year, (n, ships, escorts)) in &by_year {
            let n1 = (*n).max(1) as f64;
            eprintln!(
                "{label}: {year}: convoy snapshots {n}, mean {:.1} ships, {:.1} escorts",
                *ships as f64 / n1,
                *escorts as f64 / n1
            );
        }
        let total: usize = by_year.values().map(|v| v.0).sum();
        assert!(total > 0, "{label}: no convoys in the North Atlantic");
        eprintln!(
            "{label}: {months} monthly world queries over the box in {:.2?} total ({:.1} ms each)",
            started.elapsed(),
            queries_s * 1000.0 / months as f64
        );
    });
}

#[test]
#[ignore]
fn real_campaign_templates() {
    for (label, vfs) in data_sets() {
        let c = load(label, &vfs);
        // Convoy templates: nominal size (sum of No) and expected size (No x probability).
        let mut n = 0;
        let (mut ships, mut escorts, mut exp_ships, mut exp_escorts) = (0u32, 0u32, 0.0, 0.0);
        let mut interval_days = Vec::new();
        for g in c.random_groups() {
            let s: u32 = g.units.iter().filter(|u| !u.escort).map(|u| u.count).sum();
            let e: u32 = g.units.iter().filter(|u| u.escort).map(|u| u.count).sum();
            if s < 5 || e < 1 || g.category != GroupCategory::Sea {
                continue;
            }
            n += 1;
            ships += s;
            escorts += e;
            for u in &g.units {
                let x = f64::from(u.count) * u.spawn_probability as f64 / 100.0;
                if u.escort {
                    exp_escorts += x;
                } else {
                    exp_ships += x;
                }
            }
            interval_days.push(g.interval_min as f64 / 1440.0);
        }
        interval_days.sort_by(f64::total_cmp);
        let n1 = f64::from(n.max(1));
        eprintln!(
            "{label}: {n} convoy templates: nominal {:.1} ships + {:.1} escorts, expected {:.1} + {:.1}; spawn interval median {:.1} d",
            f64::from(ships) / n1,
            f64::from(escorts) / n1,
            exp_ships / n1,
            exp_escorts / n1,
            interval_days
                .get(interval_days.len() / 2)
                .copied()
                .unwrap_or(0.0)
        );
        // Unresolved class choice over a world snapshot.
        let t = CampaignTime::parse("1942-06-01").unwrap();
        let all = c.spawns_in(t, &Area::World, 1);
        let units: usize = all.iter().map(|g| g.units.len()).sum();
        let unresolved: usize = all.iter().map(|g| g.unresolved_units).sum();
        let random = all.iter().filter(|g| g.key.layer == Layer::Random).count();
        eprintln!(
            "{label}: world 1942-06-01: {} groups ({random} random instances), {units} units, {unresolved} random units without a roster class",
            all.len()
        );
        assert!(units > 0, "{label}");
        let _ = GeoPos::default();
    }
}

/// A day over the Bay of Biscay (46 N 8 W) on 1943-06-01: the air bases and squadrons,
/// the patrols the air sessions launch at a boat there, the mods' own air groups nearby,
/// and one launched aircraft flown in the sim to the boat and home.
#[test]
#[ignore]
fn real_campaign_air_biscay_1943() {
    use opensh_campaign::air::is_night;
    use opensh_campaign::{AirCover, AirPatrols};
    use opensh_core::coords::WorldPos;
    use opensh_sim::mission::{self, mis};

    let at = GeoPos::new(-8.0, 46.0, 0.0);
    let target = WorldPos::from_geo(at);
    let t0 = CampaignTime::parse("1943-06-01T00:00").unwrap();
    par_sets(|label, vfs| {
        let campaign = load(label, vfs);
        let started = Instant::now();
        let cover = AirCover::load(vfs, &campaign);
        let date = t0.date_code();
        let alive: Vec<_> = cover
            .bases
            .iter()
            .filter(|b| b.window.contains(t0))
            .collect();
        let allied = alive.iter().filter(|b| cover.side_of(b, date) == 1).count();
        let in_range: Vec<String> = alive
            .iter()
            .filter(|b| cover.side_of(b, date) == 1)
            .filter_map(|b| {
                let d = b.position.horizontal_distance(target);
                let s = cover.strikers(b, date, d);
                (!s.is_empty()).then(|| {
                    format!(
                        "{} ({}, rating {}) {:.0} km: {}",
                        b.name,
                        b.class,
                        b.rating,
                        d / 1000.0,
                        s.iter()
                            .map(|(t, n)| format!("{} {n}", t.class))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                })
            })
            .collect();
        println!(
            "{label}: {} air bases ({} alive on {t0}, {allied} Allied), {} aircraft types, sessions every {:.0} min, default {} %, night x{}; loaded in {:.2} s",
            cover.bases.len(),
            alive.len(),
            cover.types.len(),
            cover.settings.session_seconds / 60.0,
            cover.settings.default_percent,
            cover.settings.night,
            started.elapsed().as_secs_f64()
        );
        for b in &in_range {
            println!("  {label} in range: {b}");
        }
        let mut patrols = AirPatrols::new(1);
        patrols.update(&cover, t0, target, 2);
        let mut launches = Vec::new();
        for m in (15..=24 * 60).step_by(15) {
            launches.extend(patrols.update(&cover, t0.plus_minutes(f64::from(m)), target, 2));
        }
        let night = launches.iter().filter(|l| is_night(l.at, at)).count();
        let mut by: BTreeMap<String, usize> = BTreeMap::new();
        for l in &launches {
            *by.entry(format!("{} from {}", l.class, l.base.name))
                .or_default() += 1;
        }
        println!(
            "{label}: 24 h at 46N 8W: {} patrols launched ({night} at night): {by:?}",
            launches.len()
        );
        // The same day in medium fog: in every set the bases send nothing in that weather;
        // with a radio message every hour and the boat detected at the start the enemy's
        // probability is higher (*data*: the file's increases), never lower.
        let run = |fog: i64, radio: bool| {
            let mut p = AirPatrols::new(1);
            p.fog_level = fog;
            // The profile's grounding level: GWX's manual only.
            p.grounding_fog_level = (label == "gwx").then_some(2);
            p.update(&cover, t0, target, 2);
            if radio {
                p.player_detected(&cover, 2);
            }
            let mut n = 0;
            for m in (15..=24 * 60).step_by(15) {
                if radio && m % 60 == 0 {
                    p.radio_message_sent(&cover, 2);
                }
                n += p
                    .update(&cover, t0.plus_minutes(f64::from(m)), target, 2)
                    .len();
            }
            n
        };
        let (fog, loud) = (run(2, false), run(0, true));
        println!("{label}: in medium fog {fog} patrols; radioing hourly {loud}");
        if label == "gwx" {
            assert_eq!(fog, 0, "{label}: no air base launches in medium fog");
        }
        assert!(
            loud >= launches.len(),
            "{label}: radio messages raise the sessions"
        );
        // Direction finding (an option, the stock readme, 5.6): a message sent at 46N 8W,
        // the boat 60 km north afterwards; the enemy's sessions search where it was sent for
        // the file's radio increase over its attenuation (stock 30 / 10 and GWX 25 / 10:
        // three sessions, OAE 20 / 10: two), then at the boat. A sure chance shows every
        // session (the per-pair scores are small: about 1e-4 of the raw percentage).
        let mut sure = cover.clone();
        sure.settings.default_percent = 1.0e9;
        let boat = WorldPos::from_geo(GeoPos::new(-8.0, 46.54, 0.0));
        let mut p = AirPatrols::new(1);
        p.options.direction_finding = true;
        let start = CampaignTime::parse("1943-06-01T10:00").unwrap();
        p.update(&sure, start, boat, 2);
        p.radio_message_sent_at(&sure, 2, target);
        let sessions = p.radio_fix_sessions;
        let want = if label == "oae" { 2 } else { 3 };
        assert_eq!(sessions, want, "{label}: sessions the fix stands");
        let every = sure.settings.session_seconds / 60.0;
        let mut df = Vec::new();
        for q in 1..=(sessions + 4) {
            df.extend(p.update(&sure, start.plus_minutes(every * f64::from(q)), boat, 2));
        }
        df.extend(p.update(
            &sure,
            start.plus_minutes(every * f64::from(sessions + 8)),
            boat,
            2,
        ));
        let first = df.iter().map(|l| l.key.0).min().expect("launches");
        let at_fix = |l: &opensh_campaign::AirLaunch| {
            l.search_at.horizontal_distance(target) <= opensh_campaign::air::DETECTION_RADIUS + 1.0
        };
        for l in &df {
            assert_eq!(
                at_fix(l),
                l.key.0 - first < i64::from(sessions),
                "{label}: session {} of {}",
                l.key.0 - first,
                l.class
            );
        }
        println!(
            "{label}: radio fix stands {sessions} sessions; {} launches, {} at the fix",
            df.len(),
            df.iter().filter(|l| at_fix(l)).count()
        );
        let mods_air = (0..24)
            .flat_map(|h| {
                campaign.spawns_in(
                    t0.plus_minutes(60.0 * f64::from(h)),
                    &Area::around(at, 500_000.0),
                    1,
                )
            })
            .filter(|g| g.category == GroupCategory::Air)
            .map(|g| g.key)
            .collect::<std::collections::BTreeSet<opensh_campaign::GroupKey>>();
        println!(
            "{label}: the layers' own air groups within 500 km during the day: {}",
            mods_air.len()
        );
        // Air over the bay comes from the bases' sessions, the layers' own air groups or both.
        assert!(
            !launches.is_empty() || !mods_air.is_empty(),
            "{label}: aircraft over Biscay in 1943"
        );
        if launches.is_empty() {
            return;
        }

        // Fly the first launch in the sim against a surfaced boat at the target.
        let first = &launches[0];
        let (y, mo, d, h, mi) = first.at.ymd_hm();
        let [long, lat, _] = target.to_mission();
        let file = mis::MisFile {
            header: mis::MisHeader {
                year: y,
                month: mo,
                day: d,
                hour: h,
                minute: mi,
                ..mis::MisHeader::default()
            },
            units: vec![mis::MisUnit {
                section: "player".into(),
                name: "Player".into(),
                class: "SSTypeVIIC".into(),
                type_code: 200,
                side: 2,
                commander: true,
                long,
                lat,
                crew_rating: 3,
                ..mis::MisUnit::default()
            }],
            ..mis::MisFile::default()
        };
        let catalog = opensh_sim::data::UnitCatalog::build(vfs);
        let mut s = mission::build_scenario(
            &file,
            1,
            |n| catalog.load(vfs, n),
            |n| mission::submarine_fit(vfs, n, y),
        );
        let state = &mut s.state;
        mission::finish_scenario(vfs, state, first.at.date_code(), 3);
        let (ids, report) = mission::spawn_group(
            state,
            vfs,
            &catalog,
            &first.to_mis_group(),
            first.at.date_code(),
        );
        // The flight's aircraft (a raid may be several, `AirLaunch::count`).
        assert_eq!(ids.len(), first.count.max(1) as usize, "{report:?}");
        assert_eq!(state.air.bases.len(), 1);
        let plane = ids[0];
        let player = state.player().unwrap();
        let start = state.bodies[plane.index()].position;
        let dist0 = (start - state.bodies[player.index()].position).length();
        let mut events = Vec::new();
        let (mut arrived, mut attacked, mut landed) = (None, None, None);
        for k in 0..(12 * 3600 * 20u64) {
            opensh_sim::step(state, &[], &mut events);
            let t = k as f64 / 20.0;
            let p = state.bodies[plane.index()].position;
            let b = state.bodies[player.index()].position;
            if arrived.is_none() && ((p - b).x.hypot((p - b).z)) < 15_000.0 {
                arrived = Some(t);
            }
            for e in events.drain(..) {
                match e.kind {
                    opensh_sim::SimEventKind::AircraftAttacking { .. } if attacked.is_none() => {
                        attacked = Some(t)
                    }
                    opensh_sim::SimEventKind::AircraftLanded { ditched, .. } => {
                        landed = Some((t, ditched))
                    }
                    _ => {}
                }
            }
            if landed.is_some() {
                break;
            }
        }
        println!(
            "{label}: first patrol {} from {} ({:.0} km out) at {}: within 15 km of the boat after {:?} s, attacking after {:?} s, landed (time, ditched) {:?}; boat alive {}",
            first.class,
            first.base.name,
            dist0 / 1000.0,
            first.at,
            arrived.map(|t| t.round()),
            attacked.map(|t| t.round()),
            landed.map(|(t, d)| (t.round(), d)),
            state.units[player.index()].alive
        );
        assert!(
            arrived.is_some(),
            "{label}: the patrol reaches the boat's area"
        );
    });
}

/// Air sessions by place and year, no radio and no detection, a surfaced boat, the mean
/// over five seeds of the patrols launched per day, against the observer's estimates from play
/// (2026-12-14, stock): the Bay of Biscay rare in 1939–41 (0–2 a day) and busy in 1943
/// (about 3–6), the mid-Atlantic almost none in 1940–42, the Channel, the approaches to
/// Britain and Gibraltar busy from the start. The bounds predate the sessions' scoring rule
/// (`AirCover::air_session`) and are to be measured again against the stock game.
#[test]
#[ignore]
fn real_campaign_air_by_place_and_year() {
    use opensh_campaign::{AirCover, AirPatrols};
    use opensh_core::coords::WorldPos;

    let places = [
        ("Biscay", -8.0, 46.0),
        ("mid-Atlantic", -30.0, 50.0),
        ("Channel", -1.5, 50.0),
        ("NW approaches", -9.0, 56.5),
        ("Gibraltar", -7.0, 36.0),
    ];
    let days = ["1939-10-01", "1941-06-01", "1943-06-01"];
    par_sets(|label, vfs| {
        let campaign = load(label, vfs);
        let cover = AirCover::load(vfs, &campaign);
        let mut table: BTreeMap<(&str, &str), f64> = BTreeMap::new();
        for (name, lon, lat) in places {
            let target = WorldPos::from_geo(GeoPos::new(lon, lat, 0.0));
            for day in days {
                let t0 = CampaignTime::parse(&format!("{day}T00:00")).unwrap();
                let mut n = 0usize;
                for seed in 1..=5u64 {
                    let mut p = AirPatrols::new(seed);
                    p.update(&cover, t0, target, 2);
                    for m in (15..=24 * 60).step_by(15) {
                        n += p
                            .update(&cover, t0.plus_minutes(f64::from(m)), target, 2)
                            .len();
                    }
                }
                table.insert((name, day), n as f64 / 5.0);
            }
        }
        for (name, ..) in places {
            println!(
                "{label}: {name:14} {}",
                days.iter()
                    .map(|d| format!("{d}: {:4.1}/day", table[&(name, *d)]))
                    .collect::<Vec<_>>()
                    .join("  ")
            );
        }
        if label != "stock" {
            return;
        }
        // The observer's estimates are stock's (close enough: within half an aircraft).
        let at = |p: &str, d: &str| table[&(p, d)];
        assert!(at("Biscay", "1939-10-01") <= 2.5 && at("Biscay", "1941-06-01") <= 2.5);
        assert!((2.5..=6.5).contains(&at("Biscay", "1943-06-01")));
        assert!(at("mid-Atlantic", "1939-10-01") <= 0.5 && at("mid-Atlantic", "1941-06-01") <= 0.5);
        for p in ["Channel", "NW approaches", "Gibraltar"] {
            assert!(at(p, "1939-10-01") >= 1.0, "{p} busy from the start");
        }
    });
}

/// The traffic's head start (`documentation/campaign/layers.md`, "Head start"): at a patrol
/// start the sea already holds the random groups that set out earlier, at their place along
/// their route. Prints the route kinds of the templates and, for four patrol starts, the
/// random sea groups at sea world-wide by how long ago they set out (those on routes with
/// chance back jumps apart), and the groups in a 200 km patrol bubble at five places with
/// the time of those queries.
#[test]
#[ignore]
fn real_campaign_head_start() {
    let starts = [
        "1939-10-01T12:00",
        "1941-06-01T12:00",
        "1942-09-15T12:00",
        "1943-06-01T12:00",
    ];
    // Off New York, off Norfolk, west of Gibraltar, the Biscay default, off Batum.
    let places = [
        (40.3, -73.0),
        (36.8, -75.2),
        (36.0, -7.5),
        (47.5, -5.0),
        (41.7, 41.3),
    ];
    par_sets(|label, vfs| {
        let c = load(label, vfs);
        let (mut finite, mut endless, mut kept) = (0, 0, 0);
        let mut chancy = std::collections::BTreeSet::new();
        for (i, g) in c.random_groups().enumerate() {
            let back = |p: fn(i64) -> bool| {
                g.waypoints.iter().enumerate().any(|(k, w)| {
                    w.loop_to
                        .is_some_and(|l| l >= 0 && (l as usize) <= k && p(w.loop_probability))
                })
            };
            if !g.delete_on_last_waypoint {
                kept += 1;
            } else if back(|p| p >= 100) {
                endless += 1;
            } else if back(|p| p > 0) {
                chancy.insert(i as u32);
            } else {
                finite += 1;
            }
        }
        eprintln!(
            "{label}: random templates: {finite} finite, {} with a chance back jump, {endless} endless, {kept} kept at the end",
            chancy.len()
        );
        for s in starts {
            let t = CampaignTime::parse(s).unwrap();
            let groups = c.spawns_in(t, &Area::World, 1);
            let sea: Vec<&SpawnGroup> = groups
                .iter()
                .filter(|g| g.key.layer == Layer::Random && g.category == GroupCategory::Sea)
                .collect();
            let mut buckets = [0usize; 5];
            for g in &sea {
                let days = t.minutes_since(g.started) as f64 / 1440.0;
                let b = match days {
                    d if d < 1.0 => 0,
                    d if d < 7.0 => 1,
                    d if d < 14.0 => 2,
                    d if d < 21.0 => 3,
                    _ => 4,
                };
                buckets[b] += 1;
                assert!(g.started <= t, "{label}: {} starts after {s}", g.name);
            }
            let chance = sea.iter().filter(|g| chancy.contains(&g.key.index)).count();
            let q = Instant::now();
            let bubble: usize = places
                .iter()
                .map(|&(lat, lon)| {
                    c.spawns_in(t, &Area::around(GeoPos::new(lon, lat, 0.0), 200_000.0), 1)
                        .len()
                })
                .sum();
            let ms = q.elapsed().as_secs_f64() * 1000.0;
            eprintln!(
                "{label}: {s}: {} random sea groups at sea ({chance} on chance loops), set out <1 d {} | 1-7 d {} | 7-14 d {} | 14-21 d {} | >21 d {} ago; {bubble} groups in the 5 bubbles ({ms:.1} ms)",
                sea.len(),
                buckets[0],
                buckets[1],
                buckets[2],
                buckets[3],
                buckets[4]
            );
            assert!(
                buckets[1] + buckets[2] + buckets[3] > 0,
                "{label}: no head start at {s}"
            );
        }
    });
}
