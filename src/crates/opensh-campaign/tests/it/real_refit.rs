//! Real-data tests of the dockyard and the barracks (`documentation/campaign/careers/dockyard.md`, "Between
//! patrols") over the configured data sets.

use opensh_campaign::barracks::Group;
use opensh_campaign::career::{BASIC_CFG, CareerData};
use opensh_campaign::refit::{BoatFit, Catalogue, Item, Slot};
use opensh_formats::ini::{Comments, Ini};
use opensh_sim::sensors::library::{Category, EquipmentTable};
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

fn basic(vfs: &Vfs) -> Ini {
    let bytes = vfs.read(BASIC_CFG).expect("Basic.cfg");
    Ini::parse(&bytes, Comments::Inline)
}

/// Every purchasable item exists in the data and fits the boats it claims: the boats an
/// item names are boat versions of the data, a tower's default guns are offered on its
/// positions, every mount choice is a gun of the data, every radar, warning receiver and
/// decoy has the sensors' set name for every boat it fits, and every year's standard fit
/// of every boat names items of the catalogue.
#[test]
#[ignore]
fn real_refit_items_exist_and_fit() {
    par_sets(|label, vfs| {
        let ini = basic(vfs);
        let cat = Catalogue::parse(&ini);
        let table = EquipmentTable::parse(&ini);
        assert!(!cat.boats.is_empty(), "{label}: no boats");
        assert!(!cat.equipment.is_empty(), "{label}: no equipment");
        let boat_exists = |t: usize, v: Option<usize>| {
            cat.boats
                .iter()
                .any(|b| b.boat.0 == t && v.is_none_or(|v| b.boat.1 == v))
        };
        for t in &cat.towers {
            for &(bt, bv) in &t.fits {
                assert!(
                    boat_exists(bt, Some(bv)),
                    "{label}: tower {} fits {bt}/{bv}",
                    t.index
                );
            }
            for &(pos, g) in &t.guns {
                assert!(
                    cat.mounts_of(pos).contains(&g),
                    "{label}: tower {} gun {g} not offered on {}",
                    t.index,
                    pos.key()
                );
            }
        }
        for (pos, guns) in &cat.mounts {
            for g in guns {
                assert!(
                    cat.gun(*g).is_some(),
                    "{label}: {} gun {g} unknown",
                    pos.key()
                );
            }
        }
        let mut electronics = 0;
        for e in &cat.equipment {
            assert!(!e.slots.is_empty(), "{label}: {} has no slot", e.string);
            for &(bt, bv) in &e.fits {
                assert!(
                    boat_exists(bt, bv),
                    "{label}: {} fits {bt}/{bv:?}",
                    e.string
                );
            }
            for c in Category::ALL {
                if !e.slots.contains(&c.slot()) {
                    continue;
                }
                let item = table
                    .item(c, e.string)
                    .unwrap_or_else(|| panic!("{label}: {} not a {c:?} set", e.string));
                for b in &cat.boats {
                    if e.fits(b.boat) {
                        assert!(
                            item.name_for(b.boat).is_some() || item.fallback_name.is_some(),
                            "{label}: {} has no set for boat {:?}",
                            e.string,
                            b.boat
                        );
                        electronics += 1;
                    }
                }
            }
        }
        let mut defaults = 0;
        for b in &cat.boats {
            let from = b.from.div_euclid(100);
            for year in from.max(1939)..=1945 {
                let Some(fit) = BoatFit::year_default(&ini, b.boat, year) else {
                    continue;
                };
                defaults += 1;
                if let Some(t) = fit.tower {
                    assert!(
                        cat.tower(t).is_some(),
                        "{label}: {year} {:?} tower {t}",
                        b.boat
                    );
                }
                for (slot, id) in &fit.equipment {
                    assert!(
                        cat.equip(*id).is_some(),
                        "{label}: {year} {:?} {} = {id} not in the catalogue",
                        b.boat,
                        slot.key()
                    );
                }
            }
        }
        assert!(defaults > 0, "{label}: no standard fits");
        eprintln!(
            "{label}: {} boats, {} towers, {} guns, {} torpedoes, {} systems ({electronics} electronics fits), {defaults} standard fits",
            cat.boats.len(),
            cat.towers.len(),
            cat.guns.len(),
            cat.torpedoes.len(),
            cat.equipment.len()
        );
    });
}

/// A new career at every starting flotilla can buy what its dockyard offers it (renown
/// given), the purchase lands on the boat's fit, and its barracks hold a crew within the
/// data's group sizes with recruits to enlist.
#[test]
#[ignore]
fn real_refit_new_careers_buy_and_crew() {
    par_sets(|label, vfs| {
        let data = CareerData::load(vfs);
        let mut careers = 0;
        for f in data
            .flotillas
            .flotillas
            .iter()
            .take(data.flotillas.starting)
        {
            let Some((entry, _)) = f.entries.iter().enumerate().find(|(_, e)| e.starting) else {
                continue;
            };
            let Some(mut c) = data.new_career("Test", f.index, entry, Vec::new(), 7) else {
                continue;
            };
            careers += 1;
            for g in [Group::Officer, Group::Petty, Group::Sailor] {
                let (min, max) = data.crew.size(c.boat.0, g);
                let n = c.barracks.count(g);
                assert!(
                    n > 0 && (max == 0 || n <= max),
                    "{label}: flotilla {} {g:?} {n} not in {min}..{max}",
                    f.index
                );
            }
            assert!(!c.barracks.recruits.is_empty(), "{label}: no recruits");
            c.renown = 1.0e6;
            let offers = data.offers(&c);
            let buy = offers
                .iter()
                .find(|o| matches!(o.item, Item::Equip(_)) && o.status.is_ok());
            if let Some(o) = buy {
                let item = o.item;
                data.buy(&mut c, item)
                    .expect("an offer that checked can be bought");
                let Item::Equip(s) = item else { unreachable!() };
                assert!(
                    Slot::ALL.iter().any(|sl| c.fit.get(*sl) == Some(s)),
                    "{label}: {s} bought but not fitted"
                );
            }
        }
        assert!(careers > 0, "{label}: no careers");
        eprintln!("{label}: {careers} new careers bought and crewed");
    });
}

/// Getting home and the renown account on the data (the observer, 2026-12-13): every set's
/// `[RENOWN]` values feed the account (a wrong ship costs the `AXIS` multiple and
/// `WrongShipSunk`; a lost boat gets no `CompletedPatrol`), and in every flotilla whose
/// base changes, a boat at sea across the change is sent to the new base and its patrol
/// ends there.
#[test]
#[ignore]
fn real_refit_renown_account_and_the_way_home() {
    use opensh_campaign::career::{
        Kill, KillKind, KillSide, PatrolEvent, PatrolTracker, RenownAccount,
    };
    use opensh_campaign::flotilla::year_month_of;
    use opensh_campaign::radio::RadioSchedule;
    use opensh_campaign::time::CampaignTime;
    par_sets(|label, vfs| {
        let data = CareerData::load(vfs);
        let r = &data.rules;
        let wrong = Kill {
            kind: KillKind::Merchant,
            side: KillSide::Axis,
            tonnage: 3000.0,
            renown_awarded: 100.0,
            ..Kill::default()
        };
        let a = RenownAccount::of(r, std::slice::from_ref(&wrong), 0, (true, true), false);
        assert_eq!(a.wrong, (1, 100.0 * r.side_multiplier[2]), "{label}");
        assert_eq!(
            a.total,
            a.wrong.1 + r.reach_grid + r.patrol_grid + r.completed_patrol,
            "{label}"
        );
        let lost = RenownAccount::of(r, &[], 0, (false, false), true);
        assert_eq!(lost.total, 0.0, "{label}");
        let mut moves = 0;
        for f in &data.flotillas.flotillas {
            for pair in f.bases.windows(2) {
                let (old, new) = (&pair[0], &pair[1]);
                if old.name == new.name || new.from != old.to + 1 {
                    continue;
                }
                // Out in the last month at the old base, home in the first at the new one.
                let (y, m) = (old.to.div_euclid(12), old.to.rem_euclid(12) as u32 + 1);
                let start = CampaignTime::from_ymd_hm(y, m, 10, 8, 0).unwrap();
                let Some(o) = data.orders(f.index, 2, start, f.entries[0].boat, 1) else {
                    continue;
                };
                if o.base_name != old.name {
                    continue;
                }
                let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default())
                    .with_bases(f.bases.clone());
                t.arrival_ends = true;
                let at_old = o.departure_geo();
                let sea = opensh_core::coords::GeoPos::new(at_old.lon, at_old.lat - 1.0, 0.0);
                t.update(start, at_old, true, true);
                t.update(start.plus_minutes(600.0), sea, true, true);
                let later = start.plus_minutes(40.0 * 24.0 * 60.0);
                assert!(year_month_of(later) >= new.from);
                let ev = t.update(later, sea, true, true);
                assert!(
                    ev.iter().any(|e| matches!(e, PatrolEvent::SentHome(_))),
                    "{label}: flotilla {} {} -> {}",
                    f.index,
                    old.name,
                    new.name
                );
                assert_eq!(t.orders.base_name, new.name);
                let ev = t.update(
                    later.plus_minutes(60.0),
                    t.orders.departure_geo(),
                    true,
                    true,
                );
                assert!(
                    ev.contains(&PatrolEvent::EnteredBase),
                    "{label}: {}",
                    new.name
                );
                moves += 1;
            }
        }
        eprintln!(
            "{label}: wrong ship {:.0}, {moves} base moves followed home",
            r.wrong_ship
        );
    });
}

/// The emblems of every set: personal pictures in `SubEmblems`, every flotilla's badge
/// that the data ships, and the renown gates of the offer by the earned renown (none below
/// `FirstRankRenown`, the current flotilla's badge from it, the personal pictures too from
/// `SecondRankRenown`; other flotillas' badges never).
#[test]
#[ignore]
fn real_refit_emblems_are_offered() {
    par_sets(|label, vfs| {
        let data = CareerData::load(vfs);
        let cat = &data.catalogue;
        let personal = cat.emblems.iter().filter(|e| e.flotilla.is_none()).count();
        let badges = cat.emblems.iter().filter(|e| e.flotilla.is_some()).count();
        println!("{label}: {personal} personal emblems, {badges} flotilla badges");
        assert!(personal >= 30, "{label}: {personal} personal emblems");
        assert!(badges >= 5, "{label}: {badges} badges");
        for e in &cat.emblems {
            assert!(vfs.entry(&e.path).is_some(), "{label}: {}", e.path);
            assert!(!e.name.is_empty(), "{label}: {}", e.path);
        }
        let c = data
            .new_career("K", 0, 0, Vec::new(), 1)
            .expect("a new career");
        let offers = data.offers(&c);
        let emblem = |i: &Item| matches!(i, Item::Emblem(_));
        let rows: Vec<_> = offers.iter().filter(|o| emblem(&o.item)).collect();
        // The renown gates (`documentation/open-values/career.md`): a new career's
        // earned renown against the set's `FirstRankRenown` and `SecondRankRenown`.
        let rules = &data.rules;
        let own_badge = cat
            .emblems
            .iter()
            .filter(|e| e.flotilla == Some(c.flotilla))
            .count();
        let expected = if c.renown_earned < rules.first_rank_renown {
            0
        } else if c.renown_earned < rules.second_rank_renown {
            own_badge
        } else {
            own_badge + personal
        };
        assert_eq!(
            rows.len(),
            expected,
            "{label}: emblem rows at {}",
            c.renown_earned
        );
        for o in &rows {
            assert!(o.status.is_ok(), "{label}: an offered emblem is refused");
        }
    });
}

/// The guns on sale follow the boat's type in every set: the deck guns apart for the Types VII
/// and IX, the turret for the Type XXI only and she gets no other light flak; every gun of a
/// standard fit suits the boat it is on.
#[test]
#[ignore]
fn real_refit_guns_by_boat_type() {
    use opensh_campaign::refit::GunPos;
    par_sets(|label, vfs| {
        let ini = basic(vfs);
        let cat = Catalogue::parse(&ini);
        for b in &cat.boats {
            let suits = |g: u32| cat.gun_suits(g, b.boat.0);
            for year in 1939..=1945 {
                let fit = BoatFit::year_default(&ini, b.boat, year).unwrap_or_default();
                for g in fit.guns.values() {
                    assert!(suits(*g), "{label}: {} {year}: gun {g}", b.name);
                }
            }
            let t = b.boat.0;
            assert_eq!(
                (suits(0), suits(1)),
                (t == 2, t == 1),
                "{label}: {}",
                b.name
            );
            for g in cat.mounts_of(GunPos::A01) {
                assert_eq!(
                    suits(*g),
                    (t == 3) == (*g == 9),
                    "{label}: {} gun {g}",
                    b.name
                );
            }
        }
    });
}

/// A captain of every starting flotilla: his start crew may sail; every boat on offer to him,
/// bought with his last renown, has a name of her class in service on the date and can be manned
/// for nothing; the torpedoes on sale stay within the flotilla's supply row.
#[test]
#[ignore]
fn real_refit_bought_boats_are_named_and_manned() {
    use opensh_campaign::career::class_of;
    use opensh_campaign::flotilla::year_month_of;
    par_sets(|label, vfs| {
        let data = CareerData::load(vfs);
        let (mut bought, mut stocks) = (0, 0);
        for f in &data.flotillas.flotillas {
            for entry in (0..f.entries.len()).filter(|&e| f.entries[e].starting) {
                let Some(start) = data.new_career("Test", f.index, entry, Vec::new(), 11) else {
                    continue;
                };
                let at = format!("{label}: F{} {entry}", f.index);
                assert_eq!(start.crew_can_sail(&data.crew), Ok(()), "{at}");
                let row = &f.entries[f.block_at(start.date)].torpedoes;
                for &(t, n) in &start.stock.left {
                    let (_, min, max) = row.iter().find(|r| r.0 == t).expect("a supply row");
                    assert!((*min..=*max).contains(&n), "{at}: type {t}: {n}");
                    stocks += 1;
                }
                let mut rich = start.clone();
                rich.renown = 1.0e6;
                for o in data.offers(&rich) {
                    if let Item::Torpedo(t) = o.item {
                        assert!(o.fitted || start.stock.of(t) > 0, "{at}: type {t}");
                    }
                    let (Item::Boat(b), Ok(())) = (o.item, o.status) else {
                        continue;
                    };
                    let mut c = start.clone();
                    c.renown = o.price;
                    data.buy(&mut c, o.item).expect("the offer can be bought");
                    assert_eq!((c.renown, c.boat), (0.0, b), "{at}");
                    let class = class_of(&c.boat_name);
                    let (y, m, d, ..) = c.date.ymd_hm();
                    let day = y as u32 * 10_000 + m * 100 + d;
                    let in_service = data
                        .boat_classes
                        .iter()
                        .filter(|k| k.class_name == class)
                        .flat_map(|k| k.hulls_on(day))
                        .any(|h| h.name == c.hull);
                    assert!(in_service, "{at}: {} {class} on {day}", c.hull);
                    assert_ne!(c.hull, start.hull, "{at}");
                    for g in Group::ALL {
                        let free: Vec<u32> = c
                            .barracks
                            .recruits
                            .iter()
                            .filter(|m| m.group() == g && m.value() <= 0.0)
                            .map(|m| m.id)
                            .collect();
                        for id in free {
                            if c.barracks.count(g) < data.crew.size(b.0, g).0 {
                                c.enlist(&data.crew, id).expect("a free man");
                            }
                        }
                    }
                    assert_eq!(c.crew_can_sail(&data.crew), Ok(()), "{at}: {class}");
                    let base = data.flotillas.flotillas[c.flotilla].base_at(year_month_of(c.date));
                    let o = c.orders.as_ref().expect("orders");
                    assert_eq!(Some(&o.base_name), base.map(|b| &b.name), "{at}");
                    assert_eq!((o.start, o.boat), (c.date, c.boat), "{at}");
                    bought += 1;
                }
            }
        }
        assert!(
            bought > 0 && stocks > 0,
            "{label}: {bought} boats, {stocks} stocks"
        );
        eprintln!("{label}: {bought} boats bought, named and manned; {stocks} stock counts");
    });
}

/// Days in the yard that end after a flotilla's base move or its end: the orders leave from the
/// base of the new date, from another flotilla when the captain's is disbanded by then.
#[test]
#[ignore]
fn real_refit_yard_days_across_a_base_move() {
    use opensh_campaign::flotilla::year_month_of;
    use opensh_campaign::office::active;
    use opensh_campaign::time::CampaignTime;
    par_sets(|label, vfs| {
        let data = CareerData::load(vfs);
        let (mut moved, mut ended) = (0, 0);
        for f in &data.flotillas.flotillas {
            let entry = f.entries.iter().position(|e| e.starting).unwrap_or(0);
            let Some(start) = data.new_career("Test", f.index, entry, Vec::new(), 5) else {
                continue;
            };
            for b in &f.bases {
                let (y, m) = (
                    (b.to + 1).div_euclid(12),
                    (b.to + 1).rem_euclid(12) as u32 + 1,
                );
                let Some(first) = CampaignTime::from_ymd_hm(y, m, 1, 6, 0) else {
                    continue;
                };
                // Ten days before the base's last month ends.
                let date = first.plus_minutes(-10.0 * 1440.0);
                if (y, m) >= (1945, 4) || date < start.date {
                    continue;
                }
                let mut c = start.clone();
                (c.date, c.arrived, c.planned, c.renown) = (date, date, date, 1.0e6);
                c.orders = data.orders_for(&c, 1, date);
                data.complete(&mut c);
                let offers = data.offers(&c);
                let long = offers.iter().find(|o| {
                    o.status.is_ok() && data.catalogue.days_for(&data.rules, o.item) >= 10
                });
                let Some(item) = long.map(|o| o.item) else {
                    continue;
                };
                data.buy(&mut c, item).expect("an offer");
                let at = format!("{label}: F{} {} to {y}-{m:02}", f.index, b.name);
                let ym = year_month_of(c.date);
                let now = &data.flotillas.flotillas[c.flotilla];
                let any = data.flotillas.flotillas.iter().any(|f| active(f, ym));
                assert!(active(now, ym) || !any, "{at}: a disbanded flotilla");
                let o = c.orders.as_ref().expect("orders");
                assert_eq!(o.start, c.date, "{at}");
                assert_eq!(o.base_name, now.base_at(ym).expect("a base").name, "{at}");
                if c.flotilla == f.index {
                    moved += 1;
                } else {
                    ended += 1;
                }
            }
        }
        assert!(
            moved + ended > 0,
            "{label}: no base ends while a boat is in the yard"
        );
        eprintln!("{label}: {moved} base moves and {ended} disbandings while in the yard");
    });
}
