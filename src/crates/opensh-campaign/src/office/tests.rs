use super::*;
use crate::career::PatrolTracker;
use crate::career::tests::data;
use crate::radio::RadioSchedule;

/// The fixture with a second flotilla like the first.
fn two_flotillas() -> crate::career::CareerData {
    let mut d = data();
    let mut f = d.flotillas.flotillas[0].clone();
    f.index = 1;
    f.string += 1;
    d.flotillas.flotillas.push(f);
    d
}

/// A career of `d` that has finished one patrol (so only the other tests can refuse).
fn with_a_patrol(d: &crate::career::CareerData) -> Career {
    let mut c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
    let o = c.orders.clone().unwrap();
    let t = PatrolTracker::new(o.clone(), RadioSchedule::default());
    d.finish_patrol(&mut c, &t, o.start.plus_minutes(3000.0), 1.0, false);
    c
}

#[test]
fn transfers_ask_for_no_renown_and_no_boat_type_only_the_list() {
    let mut d = two_flotillas();
    d.rules.patrols_in_flotilla = 1;
    let c = with_a_patrol(&d);
    assert_eq!(d.transfer_targets(&c), vec![1]);
    assert_eq!(d.check_transfer(&c, 1), Ok(()));
    assert_eq!(d.check_transfer(&c, 0), Err(TransferRefusal::NotPossible));
    // No renown test: the new flotilla's entry starts a richer captain.
    let mut rich = d.clone();
    for e in &mut rich.flotillas.flotillas[1].entries {
        e.renown = c.renown + 1.0;
    }
    assert_eq!(rich.check_transfer(&c, 1), Ok(()));
    // No boat test: a flotilla without the captain's boat type still takes him.
    let mut other = d.clone();
    for e in &mut other.flotillas.flotillas[1].entries {
        e.boat.0 = 7;
    }
    assert_eq!(other.check_transfer(&c, 1), Ok(()));
    // Not on the list: not founded four weeks ahead.
    let mut later = d;
    for b in &mut later.flotillas.flotillas[1].bases {
        b.from += 1200;
        b.to += 1200;
    }
    assert_eq!(
        later.check_transfer(&c, 1),
        Err(TransferRefusal::NotPossible)
    );
    assert!(later.transfer_targets(&c).is_empty());
}

#[test]
fn a_transfer_needs_a_patrol_and_stops_three_weeks_before_the_war_ends() {
    let mut d = two_flotillas();
    d.rules.patrols_in_flotilla = 0;
    d.rules.months_in_flotilla = 0;
    let c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
    let no_patrol = Err(TransferRefusal::NoPatrol);
    assert_eq!(d.check_transfer(&c, 1), no_patrol);
    assert_eq!(TransferRefusal::NoPatrol.string(), 1776);
    // The war-end cut: 19 April 1945 is the first refused day, 18 April the last allowed.
    let mut late = with_a_patrol(&d);
    for (day, ok) in [(18, true), (19, false)] {
        late.date = CampaignTime::from_ymd_hm(1945, 4, day, 12, 0).unwrap();
        let want = if ok {
            Ok(())
        } else {
            Err(TransferRefusal::WarOver)
        };
        // The flotillas of the fixture end earlier: widen them to the cut.
        for f in &mut d.flotillas.flotillas {
            for b in &mut f.bases {
                b.to = year_month_of(late.date) + 3;
            }
        }
        assert_eq!(d.check_transfer(&late, 1), want, "April {day}");
    }
    assert_eq!(TransferRefusal::WarOver.string(), 1949);
}

#[test]
fn the_top_rank_and_the_swords_transfer_at_once_but_not_near_the_war_end() {
    let mut d = two_flotillas();
    d.rules.patrols_in_flotilla = 9;
    d.rules.months_in_flotilla = 99;
    let mut c = with_a_patrol(&d);
    assert!(matches!(
        d.check_transfer(&c, 1),
        Err(TransferRefusal::TooSoon { .. })
    ));
    c.rank = crate::career::TOP_RANK;
    assert_eq!(d.check_transfer(&c, 1), Ok(()));
    c.rank = 0;
    c.decorations.push(crate::awards::Decoration {
        index: crate::awards::SWORDS,
        at: c.date,
    });
    assert_eq!(d.check_transfer(&c, 1), Ok(()));
    c.decorations.clear();
    // The first patrol is still asked for only in the "other tests"; with none, the
    // top rank passes.
    let mut fresh = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
    fresh.rank = crate::career::TOP_RANK;
    assert_eq!(d.check_transfer(&fresh, 1), Ok(()));
}

/// The top rank reached by renown is the saved top rank: the waiting period is skipped.
#[test]
fn the_top_rank_reached_by_renown_transfers_at_once() {
    let mut d = two_flotillas();
    d.rules.patrols_in_flotilla = 9;
    d.rules.months_in_flotilla = 99;
    let mut c = with_a_patrol(&d);
    c.renown_earned = d.rules.rank_levels[3] + 1.0;
    c.renown = 0.0;
    c.test_rank(&d.rules);
    assert_eq!(c.rank, crate::career::TOP_RANK);
    assert!(c.may_always_transfer());
    assert_eq!(d.check_transfer(&c, 1), Ok(()));
}

#[test]
fn a_transfer_moves_the_calendar_by_transfer_flotilla_days() {
    let mut d = two_flotillas();
    d.rules.patrols_in_flotilla = 1;
    d.rules.transfer_flotilla = 5.0;
    let mut c = with_a_patrol(&d);
    let before = (c.date, c.planned);
    assert_eq!(d.request_transfer(&mut c, 1), Ok(()));
    assert_eq!(c.date.minutes_since(before.0), 5 * 1440);
    assert_eq!(c.planned.minutes_since(before.1), 5 * 1440);
    assert_eq!(c.orders.as_ref().map(|o| o.start), Some(c.date));
}

#[test]
fn transfers_wait_for_patrols_or_months() {
    let mut d = two_flotillas();
    d.rules.patrols_in_flotilla = 2;
    d.rules.months_in_flotilla = 2;
    let mut c = with_a_patrol(&d);
    let too_soon = Err(TransferRefusal::TooSoon {
        patrols: 2,
        months: 2,
    });
    assert_eq!(d.check_transfer(&c, 1), too_soon);
    assert_eq!(
        TransferRefusal::TooSoon {
            patrols: 2,
            months: 2
        }
        .string(),
        92
    );
    // Months: 2 x 31 days from the first patrol in the flotilla.
    let first = c.patrols[0].start;
    let mut waited = c.clone();
    waited.date = first.plus_minutes(61.0 * 1440.0);
    assert_eq!(d.check_transfer(&waited, 1), too_soon);
    waited.date = first.plus_minutes(62.0 * 1440.0);
    assert_eq!(d.check_transfer(&waited, 1), Ok(()));
    // Patrols: the second one is enough.
    let o = c.orders.clone().unwrap();
    let t = PatrolTracker::new(o.clone(), RadioSchedule::default());
    d.finish_patrol(&mut c, &t, o.start.plus_minutes(3000.0), 1.0, false);
    assert_eq!(d.request_transfer(&mut c, 1), Ok(()));
    assert_eq!(c.flotilla, 1);
    assert!(
        c.log
            .iter()
            .any(|e| matches!(e.event, LogEvent::Transferred { .. }))
    );
    // Both counts restart.
    assert_eq!(
        d.service(&c),
        Service {
            patrols: 0,
            days: 0
        }
    );
    assert_eq!(d.check_transfer(&c, 0), too_soon);
    // The further awards (badge, clasp, cross) are no Swords.
    assert!(!c.decorations.is_empty() && !c.may_always_transfer());
}

#[test]
fn a_flotilla_file_ending_before_the_date_keeps_the_career_where_it_is() {
    // Both flotillas' last base period ends in September 1944 (the fixture's).
    let mut d = two_flotillas();
    d.rules.patrols_in_flotilla = 1;
    let mut c = with_a_patrol(&d);
    c.date = CampaignTime::from_ymd_hm(1945, 2, 1, 6, 0).unwrap();
    // No flotilla is active: nothing to transfer to (the page lists the current one
    // alone), a request is refused, and the career is not moved.
    assert!(d.transfer_targets(&c).is_empty());
    assert_eq!(d.check_transfer(&c, 1), Err(TransferRefusal::NotPossible));
    assert_eq!(d.disbanded_to(&c), None);
    // A patrol ending after the last period: the flotilla, its nearest base and a grid
    // still give the next orders.
    let o = d
        .orders_for(&c, 2, c.date)
        .expect("orders after the last period");
    let t = PatrolTracker::new(o.clone(), RadioSchedule::default());
    d.finish_patrol(&mut c, &t, o.start.plus_minutes(3000.0), 1.0, false);
    assert_eq!((c.flotilla, c.ended.is_none()), (0, true));
    let next = c.orders.as_ref().expect("next orders");
    assert_eq!(next.base_name, "Away");
    assert!(!next.grid.is_empty());
    assert!(d.transfer_targets(&c).is_empty());
}

#[test]
fn boats_by_flotilla() {
    let d = data();
    let c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
    let types = d.flotilla_types(&c);
    assert!(types.contains(&c.boat.0));
    assert!(d.flotilla_check(&c, Item::Boat((7, 0))).is_err());
    assert_eq!(TransferRefusal::NotPossible.string(), 92);
    assert_eq!(TransferRefusal::NoCareer.string(), 92);
    let soon = TransferRefusal::TooSoon {
        patrols: 3,
        months: 6,
    };
    assert_eq!(soon.string(), 92);
}

/// [`two_flotillas`] with the dockyard, crew rules (at least 3, 9 and 20 men on a Type VII),
/// rosters and two VIIC of our own: one in service in 1942, one lost in 1941.
fn yard_data() -> CareerData {
    let mut d = two_flotillas();
    let (catalogue, basic) = crate::refit::tests::yard();
    d.rules = crate::career::CareerRules::parse(&basic);
    d.catalogue = catalogue;
    d.basic = basic;
    d.crew = crate::barracks::tests::rules_with_sizes();
    d.rosters = crate::barracks::tests::rosters();
    d.boat_classes = crate::roster::parse_class(
        b"[UnitClass]\r\nClassName=SSTypeVIIC\r\nUnitType=200\r\n[Unit 1]\r\nName=U-901\r\n\
          DOC=19400601\r\nDOD=19410101\r\n[Unit 2]\r\nName=U-902\r\nDOC=19410601\r\n\
          DOD=19441001\r\n",
        "German",
        "Submarine",
    )
    .into_iter()
    .collect();
    d
}

/// A career of `d` in base on `date` with the boat `boat` and `renown`.
fn in_base(d: &CareerData, date: &str, boat: (usize, usize), renown: f64) -> Career {
    let mut c = d.new_career("K", 0, 0, Vec::new(), 3).unwrap();
    c.date = CampaignTime::parse(date).unwrap();
    (c.arrived, c.planned) = (c.date, c.date);
    c.boat = boat;
    c.boat_name = d.rules.boat_name(boat);
    c.fit = d.year_fit(boat, c.date.ymd_hm().0);
    c.torpedoes = d.rules.default_load(boat, 1942);
    c.renown = renown;
    c.orders = d.orders_for(&c, 1, c.date);
    d.restock(&mut c);
    c
}

/// A bought boat has a name of her class in service on the date, and a captain left without
/// renown can still man her: she stays in base until he has.
#[test]
fn a_bought_boat_has_her_own_name_and_can_be_manned() {
    let d = yard_data();
    let mut c = in_base(&d, "1942-02-10T08:00", (0, 0), 2500.0);
    c.hull = "U-2".into();
    assert_eq!(c.crew_can_sail(&d.crew), Ok(()));
    d.buy(&mut c, Item::Boat((1, 1))).unwrap();
    assert_eq!((c.hull.as_str(), c.renown), ("U-902", 0.0));
    let short = c.crew_can_sail(&d.crew).unwrap_err();
    assert_eq!(short.string(), Some(417), "{short:?}");
    let free: Vec<u32> = c
        .barracks
        .recruits
        .iter()
        .filter(|m| m.value() <= 0.0)
        .map(|m| m.id)
        .collect();
    for id in free {
        let g = c.barracks.recruits.iter().find(|m| m.id == id).unwrap();
        let g = g.group();
        if c.barracks.count(g) < d.crew.size(1, g).0 {
            assert_eq!(c.enlist(&d.crew, id), Ok(0.0));
        }
    }
    assert_eq!(c.crew_can_sail(&d.crew), Ok(()));
    // A class without a boat in service on the date leaves the name.
    let mut late = in_base(&d, "1944-11-10T08:00", (0, 0), 2500.0);
    late.hull = "U-2".into();
    d.buy(&mut late, Item::Boat((1, 1))).unwrap();
    assert_eq!(late.hull, "U-2");
}

/// Days in the yard that end in the month the flotilla has moved give the orders of that
/// month: the new base, a grid of its pool, the torpedoes on sale then. Within the month the
/// orders stay as the captain read them.
#[test]
fn yard_days_across_a_base_move_give_the_new_months_orders() {
    let mut d = yard_data();
    let april = crate::flotilla::year_month(1942, 4);
    let bases = &mut d.flotillas.flotillas[0].bases;
    (bases[0].to, bases[1].from) = (april - 1, april);
    let mut c = in_base(&d, "1942-03-20T08:00", (1, 1), 5000.0);
    c.fit.tower = Some(5);
    let o = c.orders.as_mut().unwrap();
    assert_eq!(o.base_name, "Home");
    o.grid = "AN16".into();
    let drawn = c.stock.drawn;
    d.buy(&mut c, Item::Equip(1275)).unwrap();
    let o = c.orders.clone().unwrap();
    assert_eq!((o.grid.as_str(), o.base_name.as_str()), ("AN16", "Home"));
    assert_eq!((o.start, c.stock.drawn), (c.date, drawn));
    // The tower's 21 days: 11 April.
    d.buy(&mut c, Item::Tower(6)).unwrap();
    assert_eq!(c.date, CampaignTime::parse("1942-04-11T08:00").unwrap());
    let o = c.orders.clone().unwrap();
    assert_eq!((o.start, o.base_name.as_str()), (c.date, "Away"));
    assert_ne!(o.grid, "AN16", "a grid of the new month's pool");
    assert_eq!((o.number, o.boat, c.flotilla), (1, (1, 1), 0));
    assert_eq!(c.stock.drawn.map(|k| k.month), Some(april));
}

/// A flotilla disbanded while the boat is in the yard sends the captain to another one.
#[test]
fn yard_days_past_the_flotillas_end_transfer_the_captain() {
    let mut d = yard_data();
    let april = crate::flotilla::year_month(1942, 4);
    for b in &mut d.flotillas.flotillas[0].bases {
        b.to = b.to.min(april - 1);
    }
    let mut c = in_base(&d, "1942-03-20T08:00", (1, 1), 5000.0);
    c.fit.tower = Some(5);
    assert_eq!(d.disbanded_to(&c), None);
    d.buy(&mut c, Item::Tower(6)).unwrap();
    assert_eq!((c.flotilla, c.flotilla_since), (1, c.date));
    assert_eq!(c.stock.drawn.map(|k| k.flotilla), Some(1));
    assert_eq!(c.orders.as_ref().map(|o| o.start), Some(c.date));
    let moved = |e: &crate::career::LogEntry| matches!(e.event, LogEvent::Transferred { .. });
    assert_eq!(c.log.iter().filter(|e| moved(e)).count(), 1);
}

/// The torpedoes on sale: within the supply row's bounds, the same however often the career
/// is opened, others for another stay.
#[test]
fn the_torpedoes_on_sale_are_drawn_once_for_a_stay() {
    let d = yard_data();
    let counts: Vec<(u32, u32)> = (0..200)
        .map(|seed| {
            let c = d.new_career("K", 0, 0, Vec::new(), seed).unwrap();
            (c.stock.of(0), c.stock.of(2))
        })
        .collect();
    assert!(
        counts
            .iter()
            .all(|(a, b)| (60..=80).contains(a) && (15..=20).contains(b))
    );
    for n in [15, 20] {
        assert!(counts.iter().any(|(_, b)| *b == n), "{n} never drawn");
    }
    let mut c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
    let mut left = c.stock.clone();
    left.left[0].1 -= 1;
    c.stock = left.clone();
    d.complete(&mut c);
    assert_eq!(c.stock, left, "what was bought stays bought");
    let o = c.orders.clone().unwrap();
    let t = PatrolTracker::new(o.clone(), RadioSchedule::default());
    d.finish_patrol(&mut c, &t, o.start.plus_minutes(3000.0), 1.0, false);
    assert_eq!(c.stock.drawn.map(|k| k.patrols), Some(1));
}
