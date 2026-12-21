use super::berths::base_key;
use super::*;
use crate::flotilla::tests::table;
use crate::radio::RadioSchedule;
use crate::radio::parse_messages;
use crate::time::{CampaignTime, MINUTES_PER_DAY};
use opensh_core::coords::GeoPos;
use opensh_formats::ini::{Comments, Ini};

pub(crate) const BASIC: &str = "[RENOWN]\r\nRenownReachGridObjCompleted=500\r\n\
    RenownPatrolGridObjCompleted=200\r\nCompletedPatrol=100\r\nNEUTRAL=-1\r\nALLIED=1\r\n\
    AXIS=-10\r\nEndCampaign=-5000\r\n[PLAYER_RENOWN]\r\nRankLevel0=0\r\nRankLevel1=5000\r\n\
    RankLevel2=15000\r\nRankLevel3=25000\r\n[TIME]\r\nNbDaysInBase=28\r\n[SUBMARINE0]\r\nName0=IIA\r\nName1=IID\r\nNrMaxOff=4\r\n\
    NrMaxPO=9\r\nNrMaxSeamen=14\r\nDaysSpentInBase=28\r\n[SUBMARINE1]\r\nName0=VIIB\r\n\
    Name1=VIIC\r\nNrMaxOff=5\r\nNrMaxPO=16\r\nNrMaxSeamen=30\r\n[SUBMARINE_AMMO0]; IIA\r\n\
    Type=0\r\nVersion=0\r\nYear0=1939\r\nForeTube00=0;T1\r\nForeTube01=0\r\nForeTube02=0\r\n\
    ForeResIntern00=0\r\nForeResIntern01=0\r\nYear1=1940\r\nForeTube10=2\r\nForeTube11=2\r\n\
    ForeTube12=0\r\nForeResIntern10=2\r\nForeResIntern11=-1\r\n";

pub(crate) fn data() -> CareerData {
    CareerData {
        flotillas: table(),
        rules: CareerRules::parse(&Ini::parse(BASIC.as_bytes(), Comments::Inline)),
        berths: vec![
            Berth {
                name: "Home".into(),
                origin: "British".into(),
                position: (1.0, 2.0),
                heading: 10.0,
            },
            Berth {
                name: "home".into(),
                origin: "German".into(),
                position: (979_000.0, 6_420_000.0),
                heading: 160.0,
            },
        ],
        ..CareerData::default()
    }
}

#[test]
fn rules_parse() {
    let r = data().rules;
    assert_eq!(
        (r.reach_grid, r.patrol_grid, r.completed_patrol),
        (500.0, 200.0, 100.0)
    );
    assert_eq!(r.side_multiplier, [-1.0, 1.0, -10.0]);
    assert_eq!(r.rank_levels, vec![0.0, 5000.0, 15000.0, 25000.0]);
    assert_eq!(r.boat_name((1, 1)), "VIIC");
    assert_eq!(r.base_days(), 28);
    // A boat type without its own days takes the base time.
    assert_eq!((r.new_boat_days(0), r.new_boat_days(1)), (28, 28));
    assert_eq!(CareerRules::repair_days(1.0), 0);
    assert_eq!(CareerRules::repair_days(0.9), 10);
    assert_eq!(CareerRules::repair_days(0.674), 33);
    // A part-percent of damage costs a full day.
    assert_eq!(CareerRules::repair_days(0.796), 21);
    assert_eq!(CareerRules::repair_days(0.29), 71);
    assert_eq!(CareerRules::repair_days(0.0), 100);
    assert_eq!(
        r.boats[0].crew_max,
        CrewCount {
            officers: 4,
            petty: 9,
            seamen: 14
        }
    );
    assert_eq!(r.default_load((0, 0), 1939), vec![(0, 5)]);
    assert_eq!(r.default_load((0, 0), 1942), vec![(0, 1), (2, 3)]);
    // The ladder: lower bounds strict, the top rank above `RankLevel3`, never lower.
    assert_eq!(r.rank_after(0, 4999.0), 0);
    assert_eq!(r.rank_after(0, 5000.0), 0);
    assert_eq!(r.rank_after(0, 5001.0), 1);
    assert_eq!(r.rank_after(1, 15000.0), 1);
    assert_eq!(r.rank_after(1, 15001.0), 2);
    assert_eq!(r.rank_after(2, 25000.0), 2);
    assert_eq!(r.rank_after(2, 25001.0), TOP_RANK);
    assert_eq!(
        r.rank_after(0, 25001.0),
        TOP_RANK,
        "a jump promotes to the highest band"
    );
    assert_eq!(r.rank_after(2, 9000.0), 2, "a lower renown never sets back");
    assert_eq!(r.rank_after(2, 100.0), 2);
    assert_eq!(r.rank_after(TOP_RANK, 100.0), TOP_RANK);
    assert_eq!(class_of("VIIC/41"), "SSTypeVIIC");
}

#[test]
fn a_patrol_cycle() {
    let d = data();
    let mut c = d.new_career("Kapitan", 0, 0, vec![true; 17], 5).unwrap();
    let o = c.orders.clone().unwrap();
    assert_eq!((o.number, o.base_name.as_str()), (1, "Home"));
    assert!(["AN47", "AN56"].contains(&o.grid.as_str()), "{}", o.grid);
    let grid = o.grid.clone();
    let (y, mo, dd, h, mi) = o.start.ymd_hm();
    assert_eq!((y, mo, dd), (1939, 9, 1));
    assert_eq!(i64::from(h * 60 + mi), departure_minute(5, 1));
    // Deterministic per seed; the seeds spread over the day and night.
    let minutes: Vec<i64> = (0..64).map(|s| departure_minute(s, 1)).collect();
    assert_eq!(minutes[5], departure_minute(5, 1));
    assert!(minutes.iter().all(|m| (0..MINUTES_PER_DAY).contains(m)));
    assert!(minutes.iter().any(|m| *m < 5 * 60) && minutes.iter().any(|m| *m > 12 * 60));
    assert_eq!((c.renown, c.boat_name.as_str()), (500.0, "IIA"));
    let radio = parse_messages(b"19390901\t1200\t19390905\t1200\t1\t100\t20\t@HQ@^...^Hello\r\n");
    let mut t = PatrolTracker::new(o.clone(), RadioSchedule::new(&radio, o.start, c.seed));
    t.arrival_ends = true;
    let base = o.departure_geo();
    let sq = o.square().unwrap();
    let mut now = o.start;
    // At the base at the start: nothing ends.
    assert!(t.update(now, base, true, true).is_empty());
    now = now.plus_minutes(26.0 * 60.0);
    let ev = t.update(now, sq.centre(), true, true);
    assert!(ev.contains(&PatrolEvent::ReachedGrid(grid.clone())));
    assert!(ev.iter().any(|e| matches!(e, PatrolEvent::Radio(_))));
    for _ in 0..24 {
        now = now.plus_minutes(60.0);
        t.update(now, sq.centre(), false, false);
    }
    assert_eq!(t.phase, PatrolPhase::Returning);
    assert!(
        t.objectives(&crate::world::WorldTexts::default())
            .iter()
            .all(|(_, d)| *d)
    );
    t.add_kill(Kill {
        class: "NKLC".into(),
        name: "SS Test".into(),
        tonnage: 5000.0,
        renown_awarded: 300.0,
        ..Kill::default()
    });
    // A mid-patrol save brings the tracker back into one rebuilt from the orders.
    {
        let saved = opensh_save::to_value(&t.saved());
        let mut back = PatrolTracker::new(o.clone(), RadioSchedule::new(&radio, o.start, c.seed));
        back.arrival_ends = true;
        back.load_saved(opensh_save::from_value(&saved).unwrap());
        assert_eq!(format!("{back:?}"), format!("{t:?}"));
    }
    // Submerged at the base does not end the patrol; surfaced does.
    now = now.plus_minutes(30.0 * 60.0);
    assert!(t.update(now, base, false, true).is_empty());
    assert_eq!(
        t.update(now, base, true, true),
        vec![PatrolEvent::EnteredBase]
    );
    let rec = d.finish_patrol(&mut c, &t, now, 0.9, false);
    assert_eq!(rec.renown, 500.0 + 200.0 + 100.0 + 300.0);
    assert_eq!(c.renown, 1600.0);
    assert_eq!(rec.merchants(), (1, 5000.0));
    assert!(
        rec.report()
            .contains(&format!("Reach grid {grid}: Complete"))
    );
    // 28 days in base: the 10 days for the 10 % of hull lost run inside them; then the
    // second patrol's orders.
    let next = c.orders.clone().unwrap();
    assert_eq!(next.number, 2);
    assert_eq!(
        next.start.0.div_euclid(MINUTES_PER_DAY) - now.0.div_euclid(MINUTES_PER_DAY),
        28
    );
    assert_eq!(c.totals(), (1, 1, 5000.0));
}

#[test]
fn berths_by_base_name() {
    let d = data();
    let b = d.berth("HOME").unwrap();
    assert_eq!((b.origin.as_str(), b.heading), ("German", 160.0));
    assert!(d.berth("Away").is_none());
    assert!(d.berth("").is_none());
    assert_eq!(base_key("St. Nazaire"), base_key("St Nazaire"));
}

#[test]
fn neutral_and_own_kills_cost_renown_and_end_careers() {
    let d = data();
    let mut c = d.new_career("K", 0, 0, vec![true; 17], 1).unwrap();
    let o = c.orders.clone().unwrap();
    let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default());
    t.add_kill(Kill {
        side: KillSide::Axis,
        renown_awarded: 600.0,
        ..Kill::default()
    });
    let rec = d.finish_patrol(&mut c, &t, o.start.plus_minutes(600.0), 1.0, false);
    // AXIS × 600 (`WrongShipSunk` has no effect), CompletedPatrol: the one patrol is below
    // `EndCampaign` (stock -5000).
    assert_eq!(rec.renown, -6000.0 + 100.0);
    assert_eq!(c.ended, Some(CareerEnd::Dismissed));
    assert!(c.orders.is_none());
    // Only the positive items count for the decorations.
    assert_eq!(c.renown_earned, 100.0);
}

/// The career ends on a single patrol below `EndCampaign`, not on the balance; a balance
/// below the first band leaves the rank.
#[test]
fn a_patrol_ends_the_career_and_a_low_balance_leaves_the_rank() {
    let d = data();
    let mut c = d.new_career("K", 0, 0, vec![true; 17], 1).unwrap();
    c.renown = -4000.0;
    c.rank = 1;
    let o = c.orders.clone().unwrap();
    let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default());
    t.add_kill(Kill {
        side: KillSide::Axis,
        renown_awarded: 300.0,
        ..Kill::default()
    });
    // -3000 + 100: the balance is below `EndCampaign` after it, the patrol is not.
    let rec = d.finish_patrol(&mut c, &t, o.start.plus_minutes(600.0), 1.0, false);
    assert_eq!(rec.renown, -2900.0);
    assert_eq!(c.renown, -6900.0);
    assert_eq!(c.ended, None);
    assert_eq!(c.rank, 1);
    assert_eq!(c.rank_level(), 1);
}

/// `CompletedPatrol` needs a kill (a ship or an aircraft) and a boat docked at the end.
#[test]
fn completed_patrol_needs_a_kill_and_docking() {
    let r = CareerRules::parse(&Ini::parse(BASIC.as_bytes(), Comments::Inline));
    let none = RenownAccount::of(&r, &[], 0, (false, false), false);
    assert_eq!(none.completed, 0.0);
    let flak = RenownAccount::of(&r, &[], 1, (false, false), false);
    assert_eq!(flak.completed, 100.0);
    let k = [kill(KillKind::Merchant, KillSide::Allied, 5000.0, 300.0)];
    assert_eq!(
        RenownAccount::of(&r, &k, 0, (false, false), true).completed,
        0.0
    );
    // A submarine or another kill alone does not qualify.
    for kind in [KillKind::Submarine, KillKind::Other] {
        let alone = [kill(kind, KillSide::Allied, 800.0, 300.0)];
        assert_eq!(
            RenownAccount::of(&r, &alone, 0, (false, false), false).completed,
            0.0,
            "{kind:?}"
        );
    }
    assert_eq!(
        RenownAccount::of(&r, &k, 0, (false, false), false).completed,
        100.0
    );
}

fn kill(kind: KillKind, side: KillSide, tonnage: f64, renown: f64) -> Kill {
    Kill {
        kind,
        side,
        tonnage,
        renown_awarded: renown,
        ..Kill::default()
    }
}

/// The renown account of a patrol (the observer, 2026-12-13): sunk ships by kind with the
/// data's side multipliers, the wrong-ship deduction, the orders carried out and the
/// completed patrol; a lost boat gets no `CompletedPatrol`.
#[test]
fn the_renown_account() {
    let r = CareerRules::parse(&Ini::parse(BASIC.as_bytes(), Comments::Inline));
    let kills = [
        kill(KillKind::Merchant, KillSide::Allied, 5000.0, 300.0),
        kill(KillKind::Merchant, KillSide::Neutral, 2000.0, 150.0),
        kill(KillKind::Warship, KillSide::Allied, 1300.0, 600.0),
        kill(KillKind::Submarine, KillSide::Axis, 700.0, 50.0),
    ];
    let a = RenownAccount::of(&r, &kills, 0, (true, false), false);
    assert_eq!(a.merchants, (2, 7000.0, 300.0 - 150.0));
    // The submarine pays its renown on its own line, with no tonnage.
    assert_eq!(a.warships, (1, 1300.0, 600.0));
    assert_eq!(a.submarines, (1, -500.0));
    assert_eq!(a.wrong, (1, -500.0));
    assert_eq!((a.orders, a.completed), (500.0, 100.0));
    assert_eq!(a.total, 150.0 + 100.0 + 500.0 + 100.0);
    // The decorations' sum has the positive items only.
    assert_eq!(a.positive, 300.0 + 600.0 + 500.0 + 100.0);
    let lost = RenownAccount::of(&r, &kills, 0, (true, true), true);
    assert_eq!((lost.orders, lost.completed), (700.0, 0.0));
    assert_eq!(lost.total, 150.0 + 100.0 + 700.0);
    // A patrol that never reached its grid earns only the completed patrol.
    assert_eq!(
        RenownAccount::of(&r, &[], 0, (false, false), false).total,
        0.0
    );
}

/// Renown is paid in proportion to the realism:
/// a quarter at 0 %, all at 100 %, the stock weights of "normal" (29 %) about half.
#[test]
fn renown_is_scaled_by_realism() {
    let r = CareerRules::default();
    assert_eq!(r.realism_scale(&[]), 0.25);
    assert_eq!(r.realism_scale(&[true; 17]), 1.0);
    let mut normal = [false; 17];
    for i in [0, 2, 3, 4, 5, 6, 10, 11] {
        normal[i] = true; // weights 5+6+6+5+8+2+4+6 = 42: only the sum matters
    }
    assert!((r.realism_scale(&normal) - (0.25 + 0.75 * 0.42)).abs() < 1e-12);
    let kills = [kill(KillKind::Merchant, KillSide::Allied, 5000.0, 300.0)];
    let a = RenownAccount::of(&r, &kills, 0, (true, false), false).scaled(0.5);
    assert_eq!((a.merchants.2, a.orders, a.completed), (150.0, 250.0, 50.0));
    assert_eq!(a.total, 450.0);
}

/// Getting home (the observer, 2026-12-13): the orders' grid reached or not feeds the
/// renown, and a flotilla that moves while the boat is at sea gives it the new base, while
/// the old one still ends the patrol (the observer, 2026-12-14), with no message of ours.
#[test]
fn a_moved_flotilla_sends_the_boat_to_its_new_base() {
    let d = data();
    let start = CampaignTime::parse("1940-07-10T08:00").unwrap();
    let o = d.orders(0, 2, start, (0, 0), 3).unwrap();
    assert_eq!(o.base_name, "Home");
    let bases = d.flotillas.get(0).unwrap().bases.clone();
    let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default()).with_bases(bases);
    t.arrival_ends = true;
    let home = o.departure_geo();
    let away_at = |t: &PatrolTracker| t.orders.departure_geo();
    let sea = GeoPos::new(home.lon - 3.0, home.lat, 0.0);
    assert!(t.update(start, home, true, true).is_empty());
    let mut now = start.plus_minutes(60.0 * 24.0);
    t.update(now, sea, true, true);
    assert!(t.left_base);
    assert_eq!(t.orders.base_name, "Home");
    // August: the flotilla is at Away.
    now = CampaignTime::parse("1940-08-03T08:00").unwrap();
    let log = t.radio_log.len();
    let ev = t.update(now, sea, true, true);
    assert!(
        ev.iter()
            .any(|e| matches!(e, PatrolEvent::SentHome(m) if m.contains("Away"))),
        "{ev:?}"
    );
    assert_eq!(t.radio_log.len(), log, "no flotilla-moved message of ours");
    assert_eq!(t.orders.base_name, "Away");
    assert_ne!(away_at(&t), home);
    // The old base still ends it.
    let mut back = t.clone();
    let ev = back.update(now.plus_minutes(60.0), home, true, true);
    assert!(ev.contains(&PatrolEvent::EnteredBase), "{ev:?}");
    let ev = t.update(now.plus_minutes(120.0), away_at(&t), true, true);
    assert!(ev.contains(&PatrolEvent::EnteredBase), "{ev:?}");
    let mut c = d.new_career("K", 0, 0, vec![true; 17], 3).unwrap();
    let rec = d.finish_patrol(&mut c, &t, now.plus_minutes(120.0), 1.0, false);
    assert_eq!(rec.base, "Away");
    assert_eq!(rec.objectives, (false, false));
    assert_eq!(rec.renown, 0.0);
}

/// The boat stays the captain's when his flotilla goes over to another type: the boat, her
/// name, what he fitted and her crew come through the stay, and she still gets her orders.
#[test]
fn the_boat_changes_only_when_he_buys_one() {
    let d = data();
    let mut c = d.new_career("K", 0, 0, vec![true; 17], 1).unwrap();
    let o = c.orders.clone().unwrap();
    c.hull = "U-2".into();
    c.fit.tower = Some(4);
    c.fit.equipment.insert(crate::refit::Slot::Hydrophone, 1271);
    let (fit, crew) = (c.fit.clone(), c.crew);
    let t = PatrolTracker::new(o, RadioSchedule::default());
    // A return in early 1941: the 1941-03 entry (VIIC) applies after 28 days.
    let end = CampaignTime::parse("1941-02-20T12:00").unwrap();
    d.finish_patrol(&mut c, &t, end, 1.0, false);
    assert_eq!((c.boat, c.boat_name.as_str()), ((0, 0), "IIA"));
    assert_eq!((c.hull.as_str(), c.crew), ("U-2", crew));
    assert_eq!(c.fit, fit);
    assert!(
        !c.log
            .iter()
            .any(|e| matches!(e.event, LogEvent::NewBoat { .. }))
    );
    let o = c.orders.unwrap();
    assert_eq!((o.base_name.as_str(), o.grid.as_str()), ("Away", "BE55"));
    assert_eq!(o.boat, (0, 0));
}

/// A patrol that would leave on the war's last day or later is not given: the career ends
/// with the war. One that leaves the day before still goes.
#[test]
fn the_war_ends_careers_from_its_last_day() {
    let d = data();
    let finish = |end: &str| {
        let mut c = d.new_career("K", 0, 0, vec![true; 17], 1).unwrap();
        let o = c.orders.clone().unwrap();
        let t = PatrolTracker::new(o, RadioSchedule::default());
        // 28 days in base for an undamaged boat.
        d.finish_patrol(&mut c, &t, CampaignTime::parse(end).unwrap(), 1.0, false);
        c
    };
    let last_day = finish("1945-04-10T12:00");
    let (y, m, dd, ..) = last_day.date.ymd_hm();
    assert_eq!((y, m, dd), WAR_END);
    assert_eq!(last_day.ended, Some(CareerEnd::WarOver));
    assert!(last_day.orders.is_none());
    let day_before = finish("1945-04-09T12:00");
    let (y, m, dd, ..) = day_before.date.ymd_hm();
    assert_eq!((y, m, dd), (1945, 5, 7));
    assert_ne!(day_before.ended, Some(CareerEnd::WarOver));
}

#[test]
fn a_rescued_captain_starts_a_new_career_from_the_loss_date() {
    let d = data();
    let old = d.new_career("Otto", 0, 0, vec![true], 5).unwrap();
    let lost = CampaignTime::parse("1941-04-10T13:00").unwrap();
    let c = d.new_career_from(&old, lost).unwrap();
    assert_eq!((c.captain.as_str(), c.flotilla), ("Otto", 0));
    assert_eq!(c.realism, vec![true]);
    assert_eq!(c.boat, (1, 1), "the dated entry in effect in 1941");
    assert!(c.started.0 >= lost.0 + MINUTES_PER_DAY - 13 * 60);
    assert!(c.started.0 < lost.0 + 2 * MINUTES_PER_DAY);
    assert!(c.patrols.is_empty() && c.ended.is_none());
    assert_eq!(c.orders.as_ref().map(|o| o.number), Some(1));
}

/// The pack-like values (zeros included) are used as the data says, and a key a file
/// lacks comes from the base layer's copy, not from a constant.
#[test]
fn rules_read_every_key_zeros_and_the_base_layer() {
    let pack = "[RENOWN]\r\nCompletedPatrol=0\r\nWrongShipSunk=-100\r\nFirstRankRenown=0\r\n\
        SecondRankRenown=0\r\nEndCampaign=-50000\r\n[PLAYER_RENOWN]\r\nRankLevel0=0\r\n\
        RankLevel1=3999\r\nRankLevel2=9999\r\nRankLevel3=17999\r\n[TIME]\r\nTransferFlotilla=5\r\n\
        NbDaysInBase=0\r\nNbPatrolsInFlotilla=1\r\nNbMonthsInFlotilla=0\r\n";
    let r = CareerRules::parse(&Ini::parse(pack.as_bytes(), Comments::Inline));
    assert_eq!(r.completed_patrol, 0.0);
    assert_eq!((r.wrong_ship, r.end_campaign), (-100.0, -50000.0));
    assert_eq!((r.first_rank_renown, r.second_rank_renown), (0.0, 0.0));
    assert_eq!(r.transfer_flotilla, 5.0);
    assert_eq!(r.rank_levels, vec![0.0, 3999.0, 9999.0, 17999.0]);
    assert_eq!(r.rank_after(0, 4000.0), 1);
    assert_eq!(r.rank_after(0, 9998.0), 1);
    assert_eq!(r.rank_after(1, 17999.0), 2);
    assert_eq!(r.rank_after(1, 18000.0), TOP_RANK);
    assert_eq!(r.days_in_base, 0, "a zero stay is the data's value");
    assert_eq!((r.patrols_in_flotilla, r.months_in_flotilla), (1, 0));

    // A file without the keys: the base layer's copy answers before any constant.
    let base = "[RENOWN]\r\nCompletedPatrol=77\r\nFirstRankRenown=11\r\n[TIME]\r\n\
        NbDaysInBase=9\r\nNbMonthsInFlotilla=4\r\n";
    let base = Ini::parse(base.as_bytes(), Comments::Inline);
    let top = Ini::parse(b"[TIME]\r\nNbDaysInBase=0\r\n", Comments::Inline);
    let l = CareerRules::parse_layered(&top, Some(&base));
    assert_eq!(l.completed_patrol, 77.0);
    assert_eq!(l.first_rank_renown, 11.0);
    assert_eq!(l.days_in_base, 0);
    assert_eq!(l.months_in_flotilla, 4);
    assert_eq!(
        l.second_rank_renown,
        CareerRules::default().second_rank_renown
    );
}

#[test]
fn ammo_limits_layered() {
    let own = Ini::parse(
        b"[SUBMARINE_AMMOLIMITS2]\r\nMaxAmmoPerSlot=220\r\n",
        Comments::Inline,
    );
    let base = Ini::parse(
        b"[SUBMARINE_AMMOLIMITS1]\r\nMaxAmmoPerSlot=20\r\n[SUBMARINE_AMMOLIMITS2]\r\nMaxAmmoPerSlot=40\r\n",
        Comments::Inline,
    );
    let r = CareerRules::parse_layered(&own, Some(&base));
    assert_eq!(r.ammo_limits, [Some(20), Some(220), None, None]);
    assert_eq!(r.max_ammo_per_slot(0.088), Some(220));
    assert_eq!(r.shell_slots_for(160, 0.088), 1);
    assert_eq!(r.shell_slots_for(40, 0.105), 2);
    assert_eq!(r.shell_slots_for(5, 0.037), 0);
}

/// A merchant's logged tonnage is the displacement plus 0 to just under 5 % in whole tons,
/// fixed by its name: the sum of its characters' codes and 71 % of the range, modulo the
/// range; a warship is logged exactly.
#[test]
fn logged_tonnage_adds_up_to_five_percent_per_merchant() {
    let mut seen = std::collections::BTreeSet::new();
    for n in 0..50 {
        let name = format!("Ship {}", ["Alma", "Bruno", "Cäsar", "Dora", "Emil"][n % 5]);
        let t = logged_tonnage(&name, 8000.0, true);
        assert!((8000.0..8400.0).contains(&t), "{t}");
        assert_eq!(t, logged_tonnage(&name, 8000.0, true));
        seen.insert(t.to_bits());
    }
    assert!(seen.len() > 1, "ships differ");
    // 5 000 t: range 250, steps of one ton; "A" is 65, 71 % of 250 is 177: (65 + 177) % 250.
    assert_eq!(logged_tonnage("A", 5000.0, true), 5000.0 + 242.0);
    // Digits and spaces count by code too, and case matters.
    assert_ne!(
        logged_tonnage("a 1", 5000.0, true),
        logged_tonnage("A 1", 5000.0, true)
    );
    // Under 20 t: no share.
    assert_eq!(logged_tonnage("Ship", 19.0, true), 19.0);
    assert_eq!(logged_tonnage("Ship", 0.0, true), 0.0);
    assert_eq!(logged_tonnage("Ship Alma", 8000.0, false), 8000.0);
}

/// A granted grid orders the patrol there: both objectives start again (reach, then patrol
/// it for the day on station); a tracker made anew from the career (a loaded save) gets the
/// grid back with its progress.
#[test]
fn a_granted_grid_resets_both_objectives() {
    use super::requests::{reset_objectives, restore_granted};
    let d = data();
    let c = d.new_career("Kapitan", 0, 0, vec![true; 17], 5).unwrap();
    let o = c.orders.clone().unwrap();
    let radio = parse_messages(b"");
    let mut t = PatrolTracker::new(o.clone(), RadioSchedule::new(&radio, o.start, c.seed));
    let first = o.square().unwrap();
    let mut now = o.start.plus_minutes(60.0);
    t.update(now, first.centre(), true, true);
    for _ in 0..25 {
        now = now.plus_minutes(60.0);
        t.update(now, first.centre(), true, true);
    }
    assert!(t.station_done.is_some() && t.phase == PatrolPhase::Returning);
    let new = if o.grid == "BE12" { "BE13" } else { "BE12" };
    reset_objectives(&mut t, new);
    assert_eq!(t.orders.grid, new);
    assert_eq!(t.phase, PatrolPhase::Outbound);
    let texts = crate::world::WorldTexts::default();
    assert!(t.objectives(&texts).iter().all(|(_, done)| !done));
    // Still in the old grid: nothing done.
    now = now.plus_minutes(60.0);
    assert!(t.update(now, first.centre(), true, true).is_empty());
    // The new grid reached is not yet patrolled.
    let sq = crate::grid::GridSquare::parse(new).unwrap();
    now = now.plus_minutes(600.0);
    let ev = t.update(now, sq.centre(), true, true);
    assert!(ev.contains(&PatrolEvent::ReachedGrid(new.to_string())));
    assert!(t.station_done.is_none() && t.phase == PatrolPhase::OnStation);
    for _ in 0..24 {
        now = now.plus_minutes(60.0);
        t.update(now, sq.centre(), true, true);
    }
    assert!(t.objectives(&texts).iter().all(|(_, done)| *done));
    // A loaded patrol: the tracker made anew with the first grid gets the granted one back
    // before any check, so the first check after the load tests the new square.
    let mut back = PatrolTracker::new(o.clone(), RadioSchedule::new(&radio, o.start, c.seed));
    assert!(restore_granted(&mut back, new));
    assert_eq!(back.square.as_ref().map(|s| s.name.as_str()), Some(new));
    assert!(!restore_granted(&mut back, new), "once");
    let loaded = o.start.plus_minutes(3000.0);
    assert!(back.update(loaded, first.centre(), true, true).is_empty());
    assert_eq!((back.reached, back.phase), (None, PatrolPhase::Outbound));
}

/// A submarine sunk pays its renown but is no ship sunk: not in the counts, the logged
/// tonnage, the crew's tally or the badge's big patrol, and alone it earns no
/// `CompletedPatrol`.
#[test]
fn a_submarine_kill_pays_renown_only() {
    let d = data();
    let mut c = d.new_career("K", 0, 0, vec![true; 17], 1).unwrap();
    let o = c.orders.clone().unwrap();
    let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default());
    t.add_kill(kill(KillKind::Submarine, KillSide::Allied, 12_000.0, 400.0));
    let rec = d.finish_patrol(&mut c, &t, o.start.plus_minutes(600.0), 1.0, false);
    assert_eq!(rec.renown, 400.0, "the kill only: no CompletedPatrol");
    assert_eq!(rec.warships(), (0, 0.0));
    assert_eq!(rec.counted(), (0, 0.0));
    assert_eq!(c.totals(), (1, 0, 0.0));
    assert_eq!(c.renown_earned, 400.0);
    // With a merchant the patrol completes; the submarine's tonnage still stays out.
    let mut t = PatrolTracker::new(c.orders.clone().unwrap(), RadioSchedule::default());
    t.add_kill(kill(KillKind::Submarine, KillSide::Allied, 12_000.0, 400.0));
    t.add_kill(kill(KillKind::Merchant, KillSide::Allied, 3000.0, 100.0));
    let end = c.date.plus_minutes(600.0);
    let rec = d.finish_patrol(&mut c, &t, end, 1.0, false);
    assert_eq!(rec.renown, 400.0 + 100.0 + 100.0);
    assert_eq!(rec.counted(), (1, 3000.0));
    assert_eq!(c.totals(), (2, 1, 3000.0));
    // Three completed patrols, but 12 000 t of submarine is not the badge's 10 000 t patrol.
    c.patrols.push(PatrolRecord {
        completed: true,
        ..PatrolRecord::default()
    });
    assert!(c.patrols.iter().all(|p| p.completed));
    let badge = |c: &Career| {
        c.decorations
            .iter()
            .any(|a| a.index == crate::awards::BADGE)
    };
    c.further_awards(end);
    assert!(!badge(&c));
    c.patrols[2]
        .kills
        .push(kill(KillKind::Warship, KillSide::Allied, 10_000.0, 0.0));
    c.further_awards(end);
    assert!(badge(&c));
}

/// The history counts the warships by class: each kill in the row of its `UnitType`, in the
/// order of the data's rows; a kill without a type (imported) and a merchant count in none.
#[test]
fn warship_classes_count_by_unit_type() {
    let typed = |kind: KillKind, t: Option<i32>| Kill {
        kind,
        unit_type: t,
        ..Kill::default()
    };
    let rec = PatrolRecord {
        kills: vec![
            typed(KillKind::Warship, Some(4)),  // destroyer
            typed(KillKind::Warship, Some(4)),  // destroyer
            typed(KillKind::Warship, Some(11)), // battleship
            typed(KillKind::Warship, Some(0)),  // patrol craft
            typed(KillKind::Warship, None),     // imported
            typed(KillKind::Merchant, Some(102)),
        ],
        ..PatrolRecord::default()
    };
    let rows = rec.warship_types();
    assert_eq!(rows[0], 1, "battleship first");
    assert_eq!(rows[7], 2, "destroyer");
    assert_eq!(rows[13], 1, "patrol craft last");
    assert_eq!(rows.iter().sum::<u32>(), 4);
    // Every warship type 0..13 has exactly one row.
    let mut seen = WARSHIP_TYPE_ROWS.to_vec();
    seen.sort_unstable();
    assert_eq!(seen, (0..14).collect::<Vec<_>>());
}

/// The stay in base after a patrol is the larger of `NbDaysInBase` and the repairs (hull
/// days plus the yard days of the equipment still damaged); purchases add their days after.
#[test]
fn the_stay_is_the_larger_of_base_days_and_repairs() {
    let r = data().rules;
    assert_eq!(r.base_days(), 28);
    // 15 hull days run inside the 28; 40 make the stay.
    assert_eq!(r.stay_days(0.85, 0), 28);
    assert_eq!(r.stay_days(0.60, 0), 40);
    assert_eq!(r.stay_days(0.85, 13), 28);
    assert_eq!(r.stay_days(0.85, 14), 29);
    let d = CareerData {
        catalogue: crate::refit::tests::yard().0,
        ..data()
    };
    let c = d.new_career("K", 0, 0, vec![true; 17], 1).unwrap();
    // The data's day costs: radar `[EQUIP4]` 1, deck gun `[M01]` 2, flak `[A01]` 2,
    // batteries `[EQUIP1]` 3, a diesel `[EQUIP0]` 3; a periscope has no refit table.
    let days = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        d.equipment_yard_days(&c, &names)
    };
    assert_eq!(days(&["Radar"]), 1);
    assert_eq!(days(&["DeckGun", "FlakGun1"]), 4);
    assert_eq!(days(&["ForwardBatteries", "AftBatteries"]), 6);
    assert_eq!(days(&["PortDieselEngine"]), 3);
    assert_eq!(days(&["AttackPeriscope", "MainPump"]), 0);
    // A patrol back with 25 % of the hull lost and the radar and deck gun damaged: 25 + 3
    // days of repairs, the same as the base time; the flak too makes 30.
    let stay = |damaged: &[&str]| {
        let mut c = c.clone();
        let o = c.orders.clone().unwrap();
        let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default());
        t.damaged = damaged.iter().map(|n| n.to_string()).collect();
        let end = o.start.plus_minutes(10.0 * 1440.0);
        d.finish_patrol(&mut c, &t, end, 0.75, false);
        let next = c.orders.unwrap().start;
        next.0.div_euclid(MINUTES_PER_DAY) - end.0.div_euclid(MINUTES_PER_DAY)
    };
    assert_eq!(stay(&[]), 28);
    assert_eq!(stay(&["Radar", "DeckGun"]), 28);
    assert_eq!(stay(&["Radar", "DeckGun", "FlakGun1"]), 30);
}

/// A dockyard purchase whose days would move the departure to the war's last day (8 May 1945)
/// or later is refused with the data's "The war ended!"; one that still leaves the day before
/// is sold, and a torpedo (no yard days) always.
#[test]
fn a_late_april_purchase_past_the_war_is_refused() {
    use crate::refit::{Item, Refusal};
    let (cat, ini) = crate::refit::tests::yard();
    let d = data();
    let rules = d.rules.clone();
    let at = |planned: &str| {
        let mut c = d.new_career("K", 0, 0, vec![true; 17], 1).unwrap();
        c.date = CampaignTime::parse(planned).unwrap();
        (c.arrived, c.planned) = (c.date, c.date);
        c.orders.as_mut().unwrap().start = c.date;
        c.renown = 10_000.0;
        c
    };
    // The tower costs 21 days in the yard.
    assert_eq!(cat.days_for(&rules, Item::Tower(0)), 21);
    let mut c = at("1945-04-17T08:00");
    assert!(c.refit_passes_war_end(21));
    let r = cat.check(&c, &rules, Item::Tower(0)).unwrap_err();
    assert_eq!((r.clone(), r.string()), (Refusal::WarOver, Some(1949)));
    assert_eq!(
        cat.buy(&mut c, &rules, Some(&ini), Item::Tower(0)),
        Err(Refusal::WarOver)
    );
    assert_eq!((c.renown, c.refit_days, c.fit.tower), (10_000.0, 0, None));
    assert_eq!(
        cat.check(&c, &rules, Item::Torpedo(2)),
        Ok(()),
        "no yard days"
    );
    // A day earlier the boat still sails on 7 May.
    let mut c = at("1945-04-16T08:00");
    assert_eq!(cat.buy(&mut c, &rules, Some(&ini), Item::Tower(0)), Ok(0.0));
    let (y, m, dd, ..) = c.date.ymd_hm();
    assert_eq!((y, m, dd), (1945, 5, 7));
    assert!(c.ended.is_none());
}

/// A patrol of `renown` (one allied ship of that renown; no `CompletedPatrol`, left at sea)
/// ended for `c`; the patrol's account is paid in full (every realism switch on).
fn patrol_of(d: &CareerData, c: &mut Career, renown: f64) {
    let o = c.orders.clone().unwrap();
    let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default());
    t.add_kill(Kill {
        side: KillSide::Allied,
        renown_awarded: renown,
        ..Kill::default()
    });
    d.finish_patrol_as(c, &t, o.start.plus_minutes(600.0), 1.0, false, false);
}

/// Spending renown never lowers the rank: the rank goes by the renown earned.
#[test]
fn spending_renown_never_lowers_the_rank() {
    let d = data();
    let mut c = d.new_career("K", 0, 0, vec![true; 17], 1).unwrap();
    c.renown = 0.0;
    patrol_of(&d, &mut c, 16_000.0);
    assert_eq!((c.renown, c.renown_earned), (16_000.0, 16_000.0));
    assert_eq!(c.rank, 2);
    // Spent into the first band, then below it: the rank holds.
    c.renown = 6_000.0;
    assert_eq!(c.test_rank(&d.rules), 2);
    assert_eq!(c.rank, 2);
    c.renown = 0.0;
    patrol_of(&d, &mut c, 100.0);
    assert_eq!(c.rank, 2, "a small patrol after spending keeps the rank");
    assert!(
        !c.log
            .iter()
            .any(|e| matches!(e.event, LogEvent::Rank { level } if level < 2)),
        "no demotion is logged"
    );
}

/// Earned renown past `RankLevel3` gives the top rank, even when spent below it.
#[test]
fn earned_renown_past_the_third_level_gives_the_top_rank() {
    let d = data();
    let mut c = d.new_career("K", 0, 0, vec![true; 17], 1).unwrap();
    c.renown = 0.0;
    patrol_of(&d, &mut c, 14_000.0);
    assert_eq!(c.rank, 1);
    c.renown = 0.0;
    patrol_of(&d, &mut c, 11_001.0);
    assert_eq!(c.renown, 11_001.0, "the balance is far below the level");
    assert_eq!(c.renown_earned, 25_001.0);
    assert_eq!(c.rank, TOP_RANK);
    assert!(c.may_always_transfer());
}

/// A patrol whose renown jumps from below `RankLevel2` past `RankLevel3` promotes straight
/// to the top rank, with one rank entry in the log.
#[test]
fn a_jump_past_the_third_level_in_one_patrol_gives_the_top_rank() {
    let d = data();
    let mut c = d.new_career("K", 0, 0, vec![true; 17], 1).unwrap();
    c.renown = 0.0;
    patrol_of(&d, &mut c, 10_000.0);
    assert_eq!(c.rank, 1);
    patrol_of(&d, &mut c, 16_000.0);
    assert_eq!(c.rank, TOP_RANK);
    let ranks: Vec<usize> = c
        .log
        .iter()
        .filter_map(|e| match e.event {
            LogEvent::Rank { level } => Some(level),
            _ => None,
        })
        .collect();
    assert_eq!(ranks, vec![1, TOP_RANK]);
}

/// The starting renown counts while it is unspent: a career that starts above
/// `RankLevel1` starts promoted.
#[test]
fn the_starting_renown_counts_at_the_start() {
    let d = data();
    let mut c = d.new_career("K", 0, 0, vec![true; 17], 1).unwrap();
    c.renown = 5_500.0;
    c.test_rank(&d.rules);
    assert_eq!(c.rank, 1);
    c.renown = 0.0;
    c.test_rank(&d.rules);
    assert_eq!(c.rank, 1);
}

/// A set without `RankLevel3` gives no top rank by renown (the second band is the highest).
#[test]
fn without_the_third_level_renown_gives_no_top_rank() {
    let basic = "[PLAYER_RENOWN]\r\nRankLevel0=0\r\nRankLevel1=10\r\nRankLevel2=20\r\n";
    let r = CareerRules::parse(&Ini::parse(basic.as_bytes(), Comments::Inline));
    assert_eq!(r.rank_levels, vec![0.0, 10.0, 20.0]);
    assert_eq!(r.rank_band(1e9), 2);
    assert_eq!(r.rank_after(0, 1e9), 2);
    assert_eq!(r.rank_after(TOP_RANK, 0.0), TOP_RANK);
}

/// An import keeps the higher of the file's rank level and the band of its renown; a
/// `PlayerRank` outside the levels is no rank.
#[test]
fn an_import_keeps_the_higher_rank() {
    use crate::import::{imported_rank, rank_level};
    let r = data().rules;
    assert_eq!(rank_level("2"), Some(2));
    assert_eq!(rank_level(" 3.0 "), Some(TOP_RANK));
    assert_eq!(rank_level("10"), None);
    assert_eq!(rank_level("1.5"), None);
    assert_eq!(rank_level("-1"), None);
    // The file's rank above the renown's band stays.
    assert_eq!(imported_rank(&r, Some(2), 700.0, 1500.0), 2);
    // The renown's band above the file's rank wins: earned, or the balance where higher.
    assert_eq!(imported_rank(&r, Some(1), 25_001.0, 300.0), TOP_RANK);
    assert_eq!(imported_rank(&r, None, 700.0, 5_001.0), 1);
    assert_eq!(imported_rank(&r, None, 700.0, 1500.0), 0);
}
