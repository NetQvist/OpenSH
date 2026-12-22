//! Real-data tests of the career tables (`real_career` group) over the data sets named by
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative roots resolve against
//! `src/`). Ignored by default; run with
//! `cargo test --release -p opensh-campaign --test real_career -- --ignored --nocapture`.

use std::collections::BTreeMap;

use opensh_campaign::barracks::{Barracks, BarracksRules, Group, Rosters, start_tier};
use opensh_campaign::career::{CareerData, PatrolTracker};
use opensh_campaign::flotilla::year_month;
use opensh_campaign::grid::GridSquare;
use opensh_campaign::radio::{RadioSchedule, load_messages};
use opensh_campaign::save;
use opensh_campaign::time::CampaignTime;
use opensh_formats::ini::{Comments, Ini};
use opensh_sim::crew::data::{BASIC_CFG, BoatLayout, CrewRules};
use opensh_sim::crew::{Compartment, Crew, Qualification};
use opensh_testkit::{data_sets, first_set};
use opensh_world::overview::ReliefOverview;

/// Sea level in the relief byte scale (`notes/formats/raw.md`).
const SEA_LEVEL: u8 = 46;

/// Share of a square's 5 × 5 sample points that are at sea.
fn sea_share(relief: &ReliefOverview, sq: &GridSquare) -> f64 {
    let mut sea = 0;
    for i in 0..5 {
        for j in 0..5 {
            let lat = sq.north - (sq.north - sq.south) * (f64::from(i) + 0.5) / 5.0;
            let lon = sq.west + (sq.east - sq.west) * (f64::from(j) + 0.5) / 5.0;
            if relief.relief_at(opensh_core::coords::GeoPos::new(lon, lat, 0.0)) < SEA_LEVEL {
                sea += 1;
            }
        }
    }
    f64::from(sea) / 25.0
}

/// Every flotilla has a base and a patrol grid at every month of its dated entries; the
/// pool grids that the grid table places lie mostly at sea; the starting entries give a
/// career whose orders, radio and save work.
#[test]
#[ignore]
fn every_flotilla_has_bases_and_patrol_grids() {
    for (label, vfs) in data_sets() {
        let data = CareerData::load(&vfs);
        let relief = ReliefOverview::open_map1(&vfs).expect("Map1");
        let radio = load_messages(&vfs, "en");
        assert!(!radio.is_empty(), "{label}: radio messages");
        assert!(!data.flotillas.flotillas.is_empty(), "{label}: flotillas");
        let mut unplaced: BTreeMap<String, usize> = BTreeMap::new();
        let mut placed = 0usize;
        let mut land_squares: BTreeMap<String, f64> = BTreeMap::new();
        let mut months = 0;
        for f in &data.flotillas.flotillas {
            assert!(
                !f.bases.is_empty(),
                "{label}: flotilla {} has no base",
                f.index
            );
            // Every month from the first entry to the last entry + 11 months.
            let first = f.entries.iter().map(|e| e.from).min().unwrap_or(0);
            let last = f.entries.iter().map(|e| e.from).max().unwrap_or(0) + 11;
            for ym in first..=last.min(year_month(1945, 5)) {
                let (y, m) = (ym.div_euclid(12), ym.rem_euclid(12) as u32 + 1);
                let t = CampaignTime::from_ymd_hm(y, m, 15, 8, 0).unwrap();
                months += 1;
                assert!(
                    f.base_at(ym).is_some(),
                    "{label}: F{} {y}-{m}: no base",
                    f.index
                );
                let grid = f.patrol_grid(t, 3, 1, 0);
                assert!(
                    grid.is_some(),
                    "{label}: F{} {y}-{m:02}: no placeable patrol grid in {:?}",
                    f.index,
                    f.pool_at(t)
                );
            }
            for e in &f.entries {
                for g in e.pools.iter().flatten().flatten() {
                    match GridSquare::parse(g) {
                        Some(sq) => {
                            placed += 1;
                            let share = sea_share(&relief, &sq);
                            if share < 0.5 {
                                land_squares.insert(g.clone(), share);
                            }
                        }
                        None => *unplaced.entry(g.clone()).or_default() += 1,
                    }
                }
            }
        }
        eprintln!(
            "{label}: {} flotillas, {months} flotilla-months with a base and a grid; {placed} pool \
             grids placed, unplaced names {unplaced:?}",
            data.flotillas.flotillas.len()
        );
        eprintln!(
            "{label}: {} distinct placed pool squares less than half at sea: {:?}",
            land_squares.len(),
            land_squares
        );
        // Starting entries: a career, its orders, the radio and a save round trip.
        let mut starts = 0;
        for f in data
            .flotillas
            .flotillas
            .iter()
            .take(data.flotillas.starting)
        {
            for (i, e) in f.entries.iter().enumerate().filter(|(_, e)| e.starting) {
                let c = data
                    .new_career("Test", f.index, i, Vec::new(), 1)
                    .unwrap_or_else(|| panic!("{label}: F{} entry {i}: no career", f.index));
                let o = c.orders.clone().expect("orders");
                assert!(o.square().is_some());
                assert_ne!(c.boat_name, "?", "{label}: F{} entry {i}: boat", f.index);
                assert!(
                    !c.torpedoes.is_empty(),
                    "{label}: F{} {i}: torpedo load",
                    f.index
                );
                let _ = e;
                let mut t = PatrolTracker::new(o.clone(), RadioSchedule::new(&radio, o.start, 1));
                t.update(o.start, o.departure_geo(), true, true);
                let profile = save::SaveProfile::new(label);
                let back =
                    save::from_text(&save::to_text(&c, &profile), &profile).expect("save loads");
                assert_eq!(back, c);
                starts += 1;
            }
        }
        eprintln!("{label}: {starts} starting entries give careers");
        assert!(starts > 0);
    }
}

/// Share of a square's 7 × 7 sample points at sea (finer than [`sea_share`], for the survey).
fn sea_share_fine(relief: &ReliefOverview, sq: &GridSquare) -> f64 {
    let n = 7;
    let mut sea = 0;
    for i in 0..n {
        for j in 0..n {
            let lat = sq.north - (sq.north - sq.south) * (f64::from(i) + 0.5) / f64::from(n);
            let lon = sq.west + (sq.east - sq.west) * (f64::from(j) + 0.5) / f64::from(n);
            if relief.relief_at(opensh_core::coords::GeoPos::new(lon, lat, 0.0)) < SEA_LEVEL {
                sea += 1;
            }
        }
    }
    f64::from(sea) / f64::from(n * n)
}

/// The patrol pool squares of every flotilla lie mostly at sea (`notes/content/world/naval-grid.md`):
/// prints, per data set, the distribution of the sea share of the distinct pool squares that
/// the grid places (and the use-weighted mean), and the squares less than half at sea.
#[test]
#[ignore]
fn real_campaign_grid_pool_sea() {
    for (label, vfs) in data_sets() {
        let data = CareerData::load(&vfs);
        let relief = ReliefOverview::open_map1(&vfs).expect("Map1");
        let mut uses: BTreeMap<String, usize> = BTreeMap::new();
        for f in &data.flotillas.flotillas {
            for e in &f.entries {
                for g in e.pools.iter().flatten().flatten() {
                    *uses.entry(g.trim().to_ascii_uppercase()).or_default() += 1;
                }
            }
        }
        let mut buckets = [0usize; 4];
        let (mut weighted, mut weight) = (0.0, 0.0);
        let mut low: Vec<(String, f64)> = Vec::new();
        let mut unplaced = Vec::new();
        for (name, n) in &uses {
            let Some(sq) = GridSquare::parse(name) else {
                unplaced.push(name.clone());
                continue;
            };
            let s = sea_share_fine(&relief, &sq);
            buckets[((s * 4.0) as usize).min(3)] += 1;
            weighted += s * *n as f64;
            weight += *n as f64;
            if s < 0.5 {
                low.push((name.clone(), s));
            }
        }
        let placed: usize = buckets.iter().sum();
        eprintln!(
            "{label}: {placed} distinct pool squares placed, {} unplaced {unplaced:?}; sea share \
             <25% {} | 25-50% {} | 50-75% {} | >=75% {}; use-weighted mean {:.3}",
            unplaced.len(),
            buckets[0],
            buckets[1],
            buckets[2],
            buckets[3],
            weighted / weight.max(1.0)
        );
        eprintln!(
            "{label}: less than half at sea: {}",
            low.iter()
                .map(|(n, s)| format!("{n} {:.0}%", s * 100.0))
                .collect::<Vec<_>>()
                .join(", ")
        );
        assert!(placed > 0, "{label}: no pool square placed");
        assert!(unplaced.is_empty(), "{label}: {unplaced:?} not in the grid");
        // Stock 10 of 581, OAE 24 of 1139, GWX 17 of 1146 below half (the pools hold
        // coastal squares too).
        assert!(
            low.len() * 40 <= placed,
            "{label}: {} of {placed} pool squares less than half at sea",
            low.len()
        );
    }
}

/// Rooms of a boat's crew as (compartment id → officers, petty officers, sailors).
type Rooms = BTreeMap<i64, (u32, u32, u32)>;

fn rooms(pairs: &[(i64, (u32, u32, u32))]) -> Rooms {
    pairs.iter().copied().collect()
}

/// The crew rules and rosters of the stock set, or `None` (skipped) without it.
fn stock_crew_data() -> Option<(BarracksRules, CrewRules, Rosters)> {
    let (label, vfs) = first_set()?;
    if label != "stock" {
        eprintln!("skipped: OPENSH_DATA is not the stock set");
        return None;
    }
    let bytes = vfs.read(BASIC_CFG).expect("Basic.cfg");
    let basic = Ini::parse(&bytes, Comments::for_extension("cfg"));
    let crew = CrewRules::from_ini(&basic);
    let rosters = Rosters::load(&vfs, &crew);
    Some((BarracksRules::parse(&basic), crew, rosters))
}

/// The four career starts of the barracks page: (boat, `[SUBMARINEn]`
/// index, start year, men per room: 0 bridge, 1 sonar/radio, 2 command room, 3 diesel,
/// 5 bow torpedo, 6 bow quarters, 7 stern quarters, 8 stern torpedo; every other room
/// empty).
fn observed_starts() -> [(&'static str, usize, i32, Rooms); 4] {
    [
        (
            "IIA 1939",
            0,
            1939,
            rooms(&[
                (0, (1, 1, 3)),
                (1, (0, 1, 1)),
                (2, (3, 0, 3)),
                (3, (0, 2, 3)),
                (5, (0, 2, 3)),
            ]),
        ),
        (
            "VIIB 1939",
            1,
            1939,
            rooms(&[
                (0, (1, 1, 3)),
                (1, (0, 0, 2)),
                (2, (3, 0, 3)),
                (3, (0, 4, 4)),
                (5, (0, 4, 6)),
                (6, (0, 1, 4)),
                (8, (0, 2, 4)),
            ]),
        ),
        (
            "IXC 1943",
            2,
            1943,
            rooms(&[
                (0, (1, 1, 3)),
                (1, (0, 2, 0)),
                (2, (3, 0, 3)),
                (3, (1, 4, 4)),
                (5, (0, 6, 8)),
                (6, (0, 3, 9)),
                (8, (0, 2, 4)),
            ]),
        ),
        (
            "XXI 1939",
            3,
            1939,
            rooms(&[
                (0, (1, 1, 3)),
                (1, (0, 1, 1)),
                (2, (3, 0, 3)),
                (3, (0, 4, 4)),
                (5, (0, 4, 6)),
                (6, (0, 1, 10)),
                (7, (0, 3, 0)),
            ]),
        ),
    ]
}

/// A new career's crew sits room by room as on the four observed barracks pages (stock).
#[test]
#[ignore]
fn real_career_start_crew_placement() {
    let Some((rules, _, rosters)) = stock_crew_data() else {
        return;
    };
    for (name, t, year, want) in observed_starts() {
        let b = Barracks::new_crew(&rosters, &rules, t, start_tier(year));
        let mut got = Rooms::new();
        for m in &b.men {
            let e = got.entry(m.compartment).or_default();
            match m.group() {
                Group::Officer => e.0 += 1,
                Group::Petty => e.1 += 1,
                Group::Sailor => e.2 += 1,
            }
        }
        assert_eq!(got, want, "{name}: start crew by room");
    }
}

/// The first patrol's simulation crew (the barracks' men placed by `Crew::new`, as the
/// patrol builds it) has men in the bow torpedo room (stock). Prints the room's efficiency
/// state: the IIA's five men (effect 6) stay under the 12-man row's `Interval1` 6.1 of its
/// 11-place room (None, no reloads in our model); the original's bar there is about a third
/// full, under that row's `Interval1` share as well.
#[test]
#[ignore]
fn real_career_first_patrol_mans_bow_torpedo_room() {
    let Some((rules, crew_rules, rosters)) = stock_crew_data() else {
        return;
    };
    for (name, t, year, _) in observed_starts() {
        let b = Barracks::new_crew(&rosters, &rules, t, start_tier(year));
        let roster = b.men.iter().map(|m| m.roster_entry(&crew_rules)).collect();
        let crew = Crew::new(crew_rules.clone(), BoatLayout::full(t), roster);
        assert!(
            !crew.members_in(Compartment::BowTorpedo).is_empty(),
            "{name}: nobody in the bow torpedo room"
        );
        let status = crew.status(Compartment::BowTorpedo);
        eprintln!(
            "{name}: bow torpedo room {} men, level {:?}, reload speed {:.2}",
            status.men,
            status.level,
            status.level.reload_speed()
        );
    }
}

/// The figures' qualification badges at career start as on the four observed barracks
/// pages (stock): sailors none, a petty officer's (when he has one) his room's where he
/// holds it (the watchman's star on the bridge, the engine and torpedo rooms' badges); the
/// IIA shows one star, one gear, one torpedo badge and one radio badge; the IXC's bow
/// quarters a gunner's and a flak gunner's badge.
#[test]
#[ignore]
fn real_career_start_figure_badges() {
    let Some((rules, _, rosters)) = stock_crew_data() else {
        return;
    };
    for (name, t, year, _) in observed_starts() {
        let b = Barracks::new_crew(&rosters, &rules, t, start_tier(year));
        let badge = |m: &opensh_campaign::barracks::Crewman| {
            let held: Vec<Qualification> = m
                .qualifications
                .iter()
                .filter_map(|q| Qualification::from_id(i64::from(*q)))
                .collect();
            Qualification::badge(&held, Compartment::from_id(m.compartment))
        };
        let mut shown: BTreeMap<i64, Vec<Qualification>> = BTreeMap::new();
        for m in b.men.iter().filter(|m| m.group() != Group::Officer) {
            let q = badge(m);
            if m.group() == Group::Sailor {
                assert_eq!(q, None, "{name}: a sailor's badge");
                continue;
            }
            let Some(q) = q else { continue };
            shown.entry(m.compartment).or_default().push(q);
            let room = Compartment::from_id(m.compartment);
            if matches!(
                room,
                Some(
                    Compartment::Bridge
                        | Compartment::DieselEngines
                        | Compartment::BowTorpedo
                        | Compartment::SternTorpedo
                )
            ) {
                assert_eq!(
                    Some(q),
                    room.map(Compartment::qualification),
                    "{name}: {room:?}"
                );
            }
        }
        println!("{name}: petty officers' badges by room {shown:?}");
        let room = |c: Compartment| shown.get(&(c.id() as i64)).cloned().unwrap_or_default();
        if name.starts_with("IIA") {
            assert_eq!(room(Compartment::Bridge), [Qualification::Watch], "{name}");
            assert_eq!(
                room(Compartment::DieselEngines),
                [Qualification::Machinist],
                "{name}"
            );
            assert_eq!(
                room(Compartment::BowTorpedo),
                [Qualification::Torpedoman],
                "{name}"
            );
            assert_eq!(
                room(Compartment::RadioRoom),
                [Qualification::Radio],
                "{name}"
            );
        }
        if name.starts_with("IXC") {
            let quarters = room(Compartment::BowQuarters);
            for q in [Qualification::Gunner, Qualification::FlakGunner] {
                assert!(quarters.contains(&q), "{name}: bow quarters {quarters:?}");
            }
        }
    }
}

/// Recruits at career start: 4 to 7 officers, 10 to 19 petty officers and seamen; officers
/// holding every qualification their rank gives; the price their rank's experience, nothing for
/// the lowest rank of a group (stock).
#[test]
#[ignore]
fn real_career_start_recruits() {
    let Some((rules, _, rosters)) = stock_crew_data() else {
        return;
    };
    for (name, t, year, _) in observed_starts() {
        let mut b = Barracks::new_crew(&rosters, &rules, t, start_tier(year));
        b.refresh_recruits(&rosters, &rules, t, 7);
        for g in Group::ALL {
            let n = b.recruits.iter().filter(|m| m.group() == g).count();
            let bounds = if g == Group::Officer { 4..=7 } else { 10..=19 };
            assert!(bounds.contains(&n), "{name}: {n} {g:?} recruits");
        }
        let mut names: Vec<&str> = b.recruits.iter().map(|m| m.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), b.recruits.len(), "{name}: a name twice");
        for m in &b.recruits {
            let lowest = m.grade == m.group().lowest_grade();
            let price = if lowest {
                0.0
            } else {
                rules.experience_of(m.grade)
            };
            assert_eq!(m.value(), price, "{name}: price of grade {}", m.grade);
        }
        for m in b.recruits.iter().filter(|m| m.group() == Group::Officer) {
            assert_eq!(m.qualifications.len(), m.rank_qualifications(), "{name}");
            assert!(!m.qualifications.contains(&3), "{name}: radioman officer");
        }
    }
}

/// Transfers on the data, by the conformance rules: every flotilla on the page (active four weeks
/// ahead) refuses a new captain with `1776=You must complete a patrol`; after one finished patrol,
/// the waiting period waived, every one takes him, with no renown test and no boat test (`721` and
/// `48` are never transfer answers). `real_career_transfer_waiting` covers the waiting period.
#[test]
#[ignore]
fn real_career_transfers() {
    use opensh_campaign::office::TransferRefusal;
    const DAY: f64 = 1440.0;
    for (label, vfs) in data_sets() {
        let mut data = CareerData::load(&vfs);
        data.rules.patrols_in_flotilla = 0;
        // A new career from every starting entry of the starting flotillas.
        let mut by: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        let mut careers = 0;
        let mut key = |data: &CareerData, c: &opensh_campaign::career::Career, when: &str| {
            for to in data.transfer_targets(c) {
                let k = match data.check_transfer(c, to) {
                    Ok(()) => format!("{when}: approved"),
                    Err(r) => format!("{when}: {} {r:?}", r.string()),
                };
                by.entry(k).or_default().push((c.flotilla, to));
            }
        };
        for f in data
            .flotillas
            .flotillas
            .iter()
            .take(data.flotillas.starting)
        {
            for (i, _) in f.entries.iter().enumerate().filter(|(_, e)| e.starting) {
                let Some(mut c) = data.new_career("Test", f.index, i, Vec::new(), 1) else {
                    continue;
                };
                careers += 1;
                // No renown test: a captain without any is let go as readily.
                c.renown = 0.0;
                key(&data, &c, "new");
                let o = c.orders.clone().expect("orders");
                let t = PatrolTracker::new(o.clone(), RadioSchedule::default());
                data.finish_patrol(&mut c, &t, o.start.plus_minutes(3.0 * DAY), 1.0, false);
                c.renown = 0.0;
                key(&data, &c, "after a patrol");
            }
        }
        println!(
            "{label}: transfers asked from {careers} new careers: {:?}",
            by.iter().map(|(k, v)| (k, v.len())).collect::<Vec<_>>()
        );
        assert_eq!(TransferRefusal::NoPatrol.string(), 1776);
        assert!(
            by.contains_key("after a patrol: approved"),
            "{label}: no flotilla takes anyone"
        );
        assert!(
            by.keys()
                .all(|k| k == "new: 1776 NoPatrol" || k == "after a patrol: approved"),
            "{label}: {by:?}"
        );
    }
}

/// The waiting period (`documentation/campaign/careers/awards-and-office.md`), each set with
/// its own `Basic.cfg [TIME] NbPatrolsInFlotilla` / `NbMonthsInFlotilla`: no transfer before
/// the first finished patrol (1776); then `92=Request denied` until that many patrols in
/// the present flotilla or that many 31-day months from the day the first of them set out,
/// whichever comes first; after a transfer one patrol in the new flotilla is needed again
/// (92); no transfer after the war's end; a disbanded flotilla moves the captain at once
/// whatever his service.
#[test]
#[ignore]
fn real_career_transfer_waiting() {
    use opensh_campaign::career::{Career, WAR_END};
    use opensh_campaign::flotilla::year_month_of;
    use opensh_campaign::office::{DAYS_PER_SERVICE_MONTH, Service, TransferRefusal};
    use opensh_campaign::time::CampaignTime;
    const DAY: f64 = 1440.0;
    // A waiting period not served is answered on the flotilla's row.
    assert_eq!(
        TransferRefusal::TooSoon {
            patrols: 3,
            months: 6
        }
        .string(),
        92
    );
    for (label, vfs) in data_sets() {
        let data = CareerData::load(&vfs);
        let ini = Ini::parse(&vfs.read(BASIC_CFG).unwrap(), Comments::Inline);
        let time = ini.section("TIME").expect("Basic.cfg [TIME]");
        let (patrols, months) = (
            time.num("NbPatrolsInFlotilla").unwrap() as u32,
            time.num("NbMonthsInFlotilla").unwrap() as u32,
        );
        println!("{label}: NbPatrolsInFlotilla={patrols} NbMonthsInFlotilla={months}");
        assert_eq!(
            (
                data.rules.patrols_in_flotilla,
                data.rules.months_in_flotilla
            ),
            (patrols, months),
            "{label}: read from the data"
        );
        // A flotilla on the page (active four weeks ahead).
        let open = |c: &Career| -> Option<usize> { data.transfer_targets(c).into_iter().next() };
        let wait_days = i64::from(months) * DAYS_PER_SERVICE_MONTH;
        let on = |c: &Career, date: CampaignTime| {
            let mut w = c.clone();
            w.date = date;
            w
        };
        let finish = |c: &mut Career| {
            let o = c.orders.clone().expect("orders");
            let t = PatrolTracker::new(o.clone(), RadioSchedule::default());
            data.finish_patrol(c, &t, o.start.plus_minutes(3.0 * DAY), 1.0, false);
            assert!(c.ended.is_none(), "{label}");
            o.start
        };
        // A new career in the first flotilla with somewhere to go now and after the wait.
        let mut c = (0..data.flotillas.flotillas[0].entries.len())
            .filter_map(|e| data.new_career("Test", 0, e, Vec::new(), 1))
            .find(|c| {
                open(c).is_some()
                    && open(&on(c, c.date.plus_minutes((wait_days + 60) as f64 * DAY))).is_some()
            })
            .expect("a career with a flotilla to go to");
        let too_soon = Err(TransferRefusal::TooSoon { patrols, months });
        // No patrol yet: refused (1776), however long he waits.
        let to = open(&c).unwrap();
        assert_eq!(
            data.check_transfer(&c, to),
            Err(TransferRefusal::NoPatrol),
            "{label}: at once"
        );
        // One patrol finished: enough where one patrol is the waiting period (the packs).
        let first = finish(&mut c);
        let to = open(&c).expect("a flotilla to go to after a patrol");
        if patrols <= 1 {
            assert_eq!(data.check_transfer(&c, to), Ok(()), "{label}: one patrol");
        } else {
            assert_eq!(data.check_transfer(&c, to), too_soon, "{label}: one patrol");
            if months > 0 {
                // Granted the months (31 days each) after the first patrol set out, with
                // fewer patrols; refused the day before.
                let waited = on(&c, first.plus_minutes(wait_days as f64 * DAY));
                assert_eq!(data.service(&waited).patrols, 1);
                assert_eq!(
                    data.check_transfer(&waited, open(&waited).unwrap()),
                    Ok(()),
                    "{label}: {wait_days} days after the first patrol"
                );
                let early = on(&c, first.plus_minutes((wait_days - 1) as f64 * DAY));
                if let Some(to) = open(&early) {
                    assert_eq!(data.check_transfer(&early, to), too_soon, "{label}");
                }
            }
            // Granted after the patrols, well inside the months.
            for _ in 1..patrols {
                finish(&mut c);
            }
        }
        let s = data.service(&c);
        assert_eq!(s.patrols, patrols.max(1), "{label}: {s:?}");
        assert!(
            months == 0 || c.date.minutes_since(first) / (DAY as i64) < wait_days,
            "{label}: {s:?}"
        );
        let to = open(&c).expect("a flotilla to go to after the patrols");
        assert_eq!(data.check_transfer(&c, to), Ok(()), "{label}: {s:?}");
        // The transfer restarts both counts, and a patrol in the new flotilla is needed
        // before the next (92, not 1776: the career has finished patrols).
        let from = c.flotilla;
        assert_eq!(data.request_transfer(&mut c, to), Ok(()));
        assert_eq!(
            data.service(&c),
            Service {
                patrols: 0,
                days: 0
            }
        );
        if let Some(back) = open(&c) {
            assert_eq!(
                data.check_transfer(&c, back),
                too_soon,
                "{label}: back to {from}"
            );
        }
        // No transfer after the war's end.
        let mut late = c.clone();
        let (y, m, d) = WAR_END;
        late.date = CampaignTime::from_ymd_hm(y, m, d + 1, 12, 0).unwrap();
        for to in data.transfer_targets(&late) {
            assert_eq!(
                data.check_transfer(&late, to),
                Err(TransferRefusal::WarOver),
                "{label}"
            );
        }
        // A disbanded flotilla moves the captain at once (string 57), whatever his service.
        let end_of_war = year_month(y, m);
        let (fi, last) = data
            .flotillas
            .flotillas
            .iter()
            .filter(|f| !f.entries.is_empty())
            .filter_map(|f| Some((f.index, f.bases.iter().map(|b| b.to).max()?)))
            .find(|&(_, last)| last + 1 < end_of_war)
            .expect("a flotilla disbanded before the war's end");
        let mut d = (0..data.flotillas.flotillas[fi].entries.len())
            .filter_map(|e| data.new_career("Test", fi, e, Vec::new(), 1))
            .find(|c| year_month_of(c.date) <= last)
            .expect("a career in the disbanded flotilla");
        let o = d.orders.clone().unwrap();
        let t = PatrolTracker::new(o.clone(), RadioSchedule::default());
        let (ny, nm) = (
            (last + 1).div_euclid(12),
            (last + 1).rem_euclid(12) as u32 + 1,
        );
        let end = CampaignTime::from_ymd_hm(ny, nm, 1, 12, 0).unwrap();
        data.finish_patrol(&mut d, &t, end, 1.0, false);
        assert!(d.ended.is_none(), "{label}");
        assert_ne!(d.flotilla, fi, "{label}: still in the disbanded flotilla");
        assert_eq!(d.flotilla_since, d.date, "{label}");
        println!(
            "{label}: flotilla {fi} disbanded after {}/{}: moved to {}",
            last.div_euclid(12),
            last.rem_euclid(12) + 1,
            d.flotilla
        );
    }
}

/// The stay in base after a patrol is the larger of `[TIME] NbDaysInBase` (stock 28, the
/// packs 21 and 20) and the repairs: 100 less the whole percent of hull left, plus the yard
/// days of the equipment still damaged (each item its refit section's `DaysSpent`: the radar
/// `[EQUIP4]` stock 1, OAE 5, GWX 1; the deck gun `[M01]` 2 in every set); a new boat adds
/// its type's days.
#[test]
#[ignore]
fn real_career_time_in_base() {
    for (label, vfs) in data_sets() {
        let data = CareerData::load(&vfs);
        // (NbDaysInBase, the stay at 75 % hull, the stay with the radar and deck gun too).
        let expected = match label {
            "stock" => (28, 28, 28),
            "oae" => (21, 25, 32),
            "gwx" => (20, 25, 28),
            _ => continue,
        };
        assert_eq!(data.rules.base_days(), expected.0, "{label}");
        let c0 = data
            .new_career("Test", 0, 0, Vec::new(), 1)
            .expect("a career");
        assert!(data.rules.new_boat_days(c0.boat.0) > 0, "{label}");
        let stay = |damaged: &[&str]| {
            let mut c = c0.clone();
            let o = c.orders.clone().unwrap();
            let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default());
            t.damaged = damaged.iter().map(|n| n.to_string()).collect();
            let end = o.start.plus_minutes(10.0 * 1440.0);
            data.finish_patrol(&mut c, &t, end, 0.75, false);
            let next = c.orders.as_ref().expect("next orders").start;
            next.0.div_euclid(1440) - end.0.div_euclid(1440)
        };
        assert_eq!(stay(&[]), expected.1, "{label}");
        assert_eq!(stay(&["Radar", "DeckGun"]), expected.2, "{label}");
        println!(
            "{label}: base {} days; 75 % hull {} days; with radar and deck gun {} days",
            expected.0, expected.1, expected.2
        );
    }
}

/// The captain's decorations come at the data's `[PLAYER_RENOWN] MedalScore0..6` on the
/// renown earned, each patrol counted once (never a sum of the running totals), in every set:
/// patrols paying a fixed earned renown give the k-th decoration on the first patrol whose
/// earned total reaches `MedalScore<k>`.
#[test]
#[ignore]
fn real_career_medals_on_earned_renown() {
    use opensh_campaign::awards::MEDAL_COUNT;
    use opensh_campaign::career::{Kill, RenownAccount};
    for (label, vfs) in data_sets() {
        let data = CareerData::load(&vfs);
        let want: [f64; 7] = match label {
            "stock" => [3000.0, 6000.0, 10000.0, 15000.0, 20000.0, 25000.0, 30000.0],
            "oae" => [
                8000.0, 15000.0, 30000.0, 50000.0, 80000.0, 100000.0, 150000.0,
            ],
            "gwx" => [3000.0, 7000.0, 15000.0, 25000.0, 37000.0, 50000.0, 80000.0],
            _ => continue,
        };
        assert_eq!(data.medal_scores, want.to_vec(), "{label}");
        let mut c = data
            .new_career("Test", 0, 0, vec![true; 17], 1)
            .expect("a career");
        // About fifteen patrols to the top decoration.
        let kill = Kill {
            renown_awarded: (want[6] / 15.0).round(),
            ..Kill::default()
        };
        let per_patrol = RenownAccount::of(
            &data.rules,
            std::slice::from_ref(&kill),
            0,
            (false, false),
            false,
        )
        .positive;
        assert!(per_patrol > 0.0, "{label}");
        let (mut running_sum, mut patrols) = (0.0, 0);
        while c.renown_earned < want[6] {
            let Some(o) = c.orders.clone() else {
                panic!("{label}: the career ended after {patrols} patrols");
            };
            let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default());
            t.add_kill(kill.clone());
            data.finish_patrol(&mut c, &t, o.start.plus_minutes(10.0 * 1440.0), 1.0, false);
            patrols += 1;
            running_sum += c.renown_earned;
            assert_eq!(c.renown_earned, per_patrol * f64::from(patrols), "{label}");
            let held = c
                .decorations
                .iter()
                .filter(|d| usize::from(d.index) < MEDAL_COUNT)
                .count();
            let due = want.iter().filter(|s| c.renown_earned >= **s).count();
            assert_eq!(held, due, "{label}: patrol {patrols}");
        }
        let by_running_sum = want.iter().filter(|s| running_sum >= **s).count();
        println!(
            "{label}: {per_patrol:.0} earned a patrol: the top decoration ({:.0}) after {patrols} \
             patrols (a sum of the running totals, {running_sum:.0}, would have given \
             {by_running_sum} of 7)",
            want[6]
        );
    }
}

/// The patrol history's "Warship Types Sunk" rows (menu string 141) are the 14 warship
/// `UnitType`s in the order `WARSHIP_TYPE_ROWS` gives: each row's name is the roster's
/// `[ClassNames] Type<n>` name of its type (a pack may rename one type in the roster).
#[test]
#[ignore]
fn real_career_warship_type_rows() {
    use opensh_campaign::career::WARSHIP_TYPE_ROWS;
    use opensh_campaign::world::WorldTexts;
    let norm = |s: &str| {
        let k: String = s
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_lowercase();
        k.strip_suffix('s').map_or(k.clone(), str::to_string)
    };
    for (label, vfs) in data_sets() {
        let template = WorldTexts::load(&vfs, "en").text(141);
        let parts: Vec<&str> = template.split('|').collect();
        let head = parts
            .iter()
            .position(|p| norm(p) == "warshiptypessunk")
            .unwrap_or_else(|| panic!("{label}: no warship types heading in {template:?}"));
        let rows: Vec<String> = parts[head + 1..]
            .iter()
            .filter(|p| p.contains("%d"))
            .map(|p| norm(p.split(':').next().unwrap_or("")))
            .collect();
        assert_eq!(rows.len(), 14, "{label}: {rows:?}");
        let roster = vfs.read("data/Roster/English.cfg").expect("roster");
        let roster = Ini::parse(&roster, Comments::Inline);
        let name = |t: i32| norm(roster.get("ClassNames", &format!("Type{t}")).unwrap_or(""));
        let mut matched = 0;
        for (i, row) in rows.iter().enumerate() {
            if *row == name(WARSHIP_TYPE_ROWS[i]) {
                matched += 1;
            } else {
                // A renamed type matches no other type either.
                assert!(
                    (0..14).all(|t| name(t) != *row),
                    "{label}: row {i} {row:?} is another type's name"
                );
                println!(
                    "{label}: row {i} {row:?} against the roster's {:?}",
                    name(WARSHIP_TYPE_ROWS[i])
                );
            }
        }
        assert!(
            matched >= 13,
            "{label}: {matched} of 14 rows match the roster"
        );
        println!("{label}: {matched} of 14 warship rows match the roster's names");
    }
}

/// The career rules of every set (`[RENOWN]`, `[PLAYER_RENOWN]`, `[TIME]` of its `Basic.cfg`;
/// `notes/content/rules/career.md`): each pack's own values, zeros included.
#[test]
#[ignore]
fn real_career_rules_per_set() {
    for (label, vfs) in data_sets() {
        let r = CareerData::load(&vfs).rules;
        println!(
            "{label}: patrol {} wrong {} end {} ranks {:?} first/second {}/{} transfer {} days {} patrols {} months {}",
            r.completed_patrol,
            r.wrong_ship,
            r.end_campaign,
            r.rank_levels,
            r.first_rank_renown,
            r.second_rank_renown,
            r.transfer_flotilla,
            r.days_in_base,
            r.patrols_in_flotilla,
            r.months_in_flotilla
        );
        type Want = (f64, f64, f64, [f64; 4], (f64, f64), f64, u32, u32, u32);
        let want: Want = match label {
            "stock" => (
                100.0,
                -5000.0,
                -5000.0,
                [0.0, 5000.0, 15000.0, 25000.0],
                (1000.0, 3500.0),
                1.0,
                28,
                3,
                6,
            ),
            "oae" => (
                100.0,
                -100.0,
                -50000.0,
                [0.0, 3999.0, 9999.0, 17999.0],
                (0.0, 0.0),
                5.0,
                21,
                1,
                0,
            ),
            "gwx" => (
                0.0,
                -5000.0,
                -5000.0,
                [0.0, 1499.0, 7999.0, 14999.0],
                (100.0, 350.0),
                1.0,
                20,
                1,
                0,
            ),
            _ => continue,
        };
        assert_eq!(
            (r.completed_patrol, r.wrong_ship, r.end_campaign),
            (want.0, want.1, want.2),
            "{label}"
        );
        assert_eq!(r.rank_levels, want.3.to_vec(), "{label}");
        assert_eq!(
            (r.first_rank_renown, r.second_rank_renown),
            want.4,
            "{label}"
        );
        assert_eq!(r.transfer_flotilla, want.5, "{label}");
        assert_eq!(
            (r.days_in_base, r.patrols_in_flotilla, r.months_in_flotilla),
            (want.6, want.7, want.8),
            "{label}"
        );
    }
}

/// The captain's rank ladder of every set reads that set's `[PLAYER_RENOWN] RankLevel1..3`
/// (stock 5000 / 15000 / 25000, OAE 3999 / 9999 / 17999, GWX 1499 / 7999 / 14999): strict
/// lower bounds, the top rank above `RankLevel3`, a one-patrol jump to it, and spending
/// that never lowers the rank.
#[test]
#[ignore]
fn real_career_rank_ladder_per_set() {
    use opensh_campaign::career::{Kill, KillSide, TOP_RANK};
    for (label, vfs) in data_sets() {
        let d = CareerData::load(&vfs);
        let r = &d.rules;
        let want: [f64; 3] = match label {
            "stock" => [5000.0, 15000.0, 25000.0],
            "oae" => [3999.0, 9999.0, 17999.0],
            "gwx" => [1499.0, 7999.0, 14999.0],
            _ => continue,
        };
        assert_eq!(&r.rank_levels[1..4], &want, "{label}");
        for (k, l) in want.iter().enumerate() {
            assert_eq!(r.rank_band(*l), k, "{label}: at RankLevel{}", k + 1);
            assert_eq!(
                r.rank_band(l + 1.0),
                k + 1,
                "{label}: above RankLevel{}",
                k + 1
            );
        }
        // A career: one patrol from nothing past `RankLevel3`, then everything spent.
        let mut c = d
            .new_career("K", 0, 0, vec![true; 17], 1)
            .unwrap_or_else(|| panic!("{label}: no career"));
        c.renown = 0.0;
        let o = c.orders.clone().unwrap();
        let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default());
        t.add_kill(Kill {
            side: KillSide::Allied,
            renown_awarded: 1.0e6,
            ..Kill::default()
        });
        d.finish_patrol_as(&mut c, &t, o.start.plus_minutes(600.0), 1.0, false, false);
        assert!(c.renown_earned > want[2], "{label}: {}", c.renown_earned);
        assert_eq!(c.rank, TOP_RANK, "{label}");
        c.renown = 0.0;
        c.test_rank(r);
        assert_eq!(c.rank, TOP_RANK, "{label}: spending keeps the rank");
    }
}

/// The requests' lines resolve per set: the packs carry every grid answer (2920–2925, the
/// grant with its `XXXX` grid) and the abandon lines, so both requests are offered; stock
/// offers neither.
#[test]
#[ignore]
fn real_career_request_lines_resolve() {
    use opensh_campaign::career::requests::{CareerSwitches, text_ids};
    use opensh_campaign::world::WorldTexts;
    for (label, vfs) in data_sets() {
        let texts = WorldTexts::load(&vfs, "en");
        let s = CareerSwitches::from_texts(&texts);
        let pack = label != "stock";
        assert_eq!((s.grid_change, s.abandon_ship), (pack, pack), "{label}");
        if pack {
            for id in text_ids::GRID_FIRST..=text_ids::GRID_WAIT {
                assert!(!texts.text(id).is_empty(), "{label}: {id}");
            }
            assert!(
                texts.text(text_ids::GRID_NEW).contains("XXXX"),
                "{label}: 2923"
            );
            assert!(!texts.text(text_ids::SCUTTLE).is_empty(), "{label}: 566");
        }
        println!(
            "{label}: grid change {}, abandon {}",
            s.grid_change, s.abandon_ship
        );
    }
}

/// A new career takes the boat of its flotilla's dated entry, whatever careers were made
/// before it: every starting entry of 1939, 1940 and 1945, made latest first, gives its
/// entry's type and version (`Flotilla.cfg` `TypeSub`/`VersionSub`), a boat `Basic.cfg`
/// names, the entry's year and orders. GWX by the flotillas' name strings (*data*): 1945
/// 905 a IXD2, 906 and 909 a VIIC/41; 1939 902 a IIA; 1940 903 a IXB.
#[test]
#[ignore]
fn real_career_new_career_boat_by_entry() {
    for (label, vfs) in data_sets() {
        let data = CareerData::load(&vfs);
        let mut starts: Vec<(usize, usize, i32)> = data
            .flotillas
            .flotillas
            .iter()
            .flat_map(|f| {
                f.entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.starting)
                    .map(move |(i, e)| (f.index, i, e.from.div_euclid(12)))
            })
            .filter(|&(.., y)| matches!(y, 1939 | 1940 | 1945))
            .collect();
        starts.sort_by_key(|&(f, i, y)| (std::cmp::Reverse(y), f, i));
        let mut names: BTreeMap<(u32, i32), Vec<String>> = BTreeMap::new();
        for &(f, i, year) in &starts {
            let fl = &data.flotillas.flotillas[f];
            let e = &fl.entries[i];
            let c = data
                .new_career("Test", f, i, Vec::new(), 7)
                .unwrap_or_else(|| panic!("{label}: F{f} entry {i}: no career"));
            assert_eq!(c.boat, e.boat, "{label}: F{f} {year}");
            let ty = &data.rules.boats[e.boat.0];
            assert!(
                ty.versions.get(e.boat.1).is_some(),
                "{label}: F{f} {year}: boat {:?} not in Basic.cfg",
                e.boat
            );
            assert_eq!(c.boat_name, data.rules.boat_name(e.boat), "{label}");
            assert_eq!(c.date.ymd_hm().0, year, "{label}: F{f}");
            assert!(c.orders.is_some(), "{label}: F{f} {year}: no orders");
            names
                .entry((fl.string, year))
                .or_default()
                .push(c.boat_name.clone());
        }
        println!("{label}: new-career boats {names:?}");
        if label == "gwx" {
            let has = |flotilla: u32, year: i32, boat: &str| {
                names
                    .get(&(flotilla, year))
                    .is_some_and(|b| b.iter().any(|n| n == boat))
            };
            assert!(has(905, 1945, "IXD2"), "{label}: {names:?}");
            assert!(has(906, 1945, "VIIC/41"), "{label}: {names:?}");
            assert!(has(909, 1945, "VIIC/41"), "{label}: {names:?}");
            assert!(has(902, 1939, "IIA"), "{label}: {names:?}");
            assert!(has(903, 1940, "IXB"), "{label}: {names:?}");
        }
    }
}
