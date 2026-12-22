use super::*;
use opensh_formats::menu::StringTable;

fn open_sea_orders() -> WorldOrders {
    let mut o = WorldOrders::new(1);
    // The pack gate reads the boat's sea area: here the open North Atlantic (80 %,
    // *reference*), the gate's own tests cover the rest.
    o.conditions.at = GeoPos::new(-30.0, 50.0, 0.0);
    // Six boats wait at the reserve spot.
    o.reserve = (1..=6)
        .map(|k| ReserveBoat {
            name: format!("Wolf{k}"),
            class: "SSTypeVIIF".into(),
        })
        .collect();
    o
}

/// The pack lines in our own words (the packs' ids); other lines show their id.
fn pack_texts() -> WorldTexts {
    WorldTexts::from_table(StringTable::parse(
        b"[STRINGS]\n4863=Alone.\n4867=Hold on.\n4871=Keep sending.\n4879=Boats coming.\n4881=Gathered.\n4885=No fuel.\n4886=Fog.\n4887=Storm.\n4888=Unreachable.\n4889=Reinforcements.\n4890=Disbanded.\n4891=Enemy activity.\n4892=Contact lost.\n",
    ))
}

fn report(at: CampaignTime, east_km: f64, kind: ContactKind) -> ContactReport {
    ContactReport {
        group: 42,
        at,
        position: WorldPos::from_geo(GeoPos::new(0.0, 50.0, 0.0)).offset(glam::DVec3::new(
            east_km * 1000.0,
            0.0,
            0.0,
        )),
        grid: "AN 1234".into(),
        course_deg: 90.0,
        speed_kn: 8.0,
        kind,
        ships: 12,
        size: super::super::ContactSize::Medium,
        standing: Default::default(),
        reporter: super::super::Reporter::Headquarters,
        warship: false,
    }
}

fn pack_lines(ev: &[OrderEvent]) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match e {
            OrderEvent::Pack(s) | OrderEvent::Reply(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

/// Headquarters answers the report in the packs' words (a line held for its reply).
fn answered(ev: &[OrderEvent]) -> bool {
    ev.iter().any(|e| matches!(e, OrderEvent::Reply(_)))
}

/// A pack episode that opens (the gate's chance made certain by a seed search) and takes
/// `needed` reports, never failing at the end, never called off.
fn certain_episode(o: &mut WorldOrders, t: CampaignTime, needed: u32) {
    o.episode = Some(super::super::pack_episode::Episode {
        last_report: t,
        reports: 1,
        needed,
        will_fail: false,
    });
}

#[test]
fn an_order_is_given_and_carried_out_without_a_pack_for_other_reporters() {
    let t0 = CampaignTime::from_codes(19410601, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let r = report(t0, 100.0, ContactKind::Convoy);
    let texts = pack_texts();
    let mut o = open_sea_orders();
    let ev = o.on_report(&r, boat, &texts);
    assert!(matches!(&ev[0], OrderEvent::Issued(s) if s.contains("convoy")));
    assert_eq!(
        ev.len(),
        1,
        "only the player's reports bring a pack: {ev:?}"
    );
    assert_eq!(
        o.objectives(&texts),
        vec![(
            "Intercept the convoy reported in grid AN 1234".into(),
            false
        )]
    );
    // A second report while the order is open gives no new one.
    assert!(o.on_report(&r, boat, &texts).is_empty());
    let p = r.position;
    let far = WorldPos::from_geo(boat);
    assert!(
        o.update(t0.plus_minutes(60.0), far, |_| Some(p), &texts)
            .is_empty()
    );
    let ev = o.update(t0.plus_minutes(700.0), p, |_| Some(p), &texts);
    assert!(matches!(&ev[0], OrderEvent::Done(_)));
    assert!(o.open().is_none() && o.objectives(&texts)[0].1);
}

#[test]
fn far_or_small_contacts_get_no_order_and_orders_lapse() {
    let t0 = CampaignTime::from_codes(19410601, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let mut o = open_sea_orders();
    assert!(
        o.on_report(&report(t0, 900.0, ContactKind::Convoy), boat, &texts)
            .is_empty()
    );
    assert!(
        o.on_report(&report(t0, 10.0, ContactKind::Ships), boat, &texts)
            .is_empty()
    );
    let ev = o.on_report(&report(t0, 100.0, ContactKind::TaskForce), boat, &texts);
    assert!(matches!(&ev[0], OrderEvent::Issued(_)));
    // It stands as long as the contact: stock's 48 h, again from a new report of it.
    assert_eq!(o.orders[0].expires, t0.plus_minutes(2880.0));
    let again = report(t0.plus_minutes(60.0), 120.0, ContactKind::TaskForce);
    assert!(o.on_report(&again, boat, &texts).is_empty());
    assert_eq!(o.orders[0].expires, t0.plus_minutes(2940.0));
    assert_eq!(o.orders.len(), 1);
    let far = WorldPos::from_geo(boat);
    let p = far.offset(glam::DVec3::new(300_000.0, 0.0, 0.0));
    let ev = o.update(t0.plus_minutes(49.0 * 60.0), far, |_| Some(p), &texts);
    assert!(matches!(&ev[0], OrderEvent::Failed(_)));
    assert!(o.open().is_none() && !o.objectives(&texts)[0].1);
}

#[test]
fn switched_off_there_are_no_orders_or_pack_lines() {
    let t0 = CampaignTime::from_codes(19410601, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let r = report(t0, 100.0, ContactKind::Convoy);
    let texts = pack_texts();
    let mut o = open_sea_orders();
    o.intercept = false;
    assert!(o.on_report(&r, boat, &texts).is_empty());
    assert!(o.orders.is_empty());
    let mut o = open_sea_orders();
    o.packs = false;
    let ev = o.on_player_report(&r, boat, &texts);
    assert_eq!(ev.len(), 1, "{ev:?}");
    assert!(o.orders[0].pack.boats.is_empty() && o.episode.is_none());
}

#[test]
fn a_pack_forms_whole_over_several_reports_and_takes_up_to_four_reserve_boats_last_listed_first() {
    // Midnight UTC, night in the boat's sea area at 30 W (packs are placed only at night).
    let t0 = CampaignTime::from_codes(19420301, 0).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let r = report(t0, 10.0, ContactKind::Convoy);
    let mut o = open_sea_orders();
    // The opening report gives the order (and the opening roll, here forced to be won).
    o.on_report(&r, boat, &texts);
    certain_episode(&mut o, t0, 3);
    // A second report: "keep shadowing", the order's contact held by the player; no boats yet.
    let r2 = report(t0.plus_minutes(60.0), 12.0, ContactKind::Convoy);
    let ev = o.on_player_report(&r2, boat, &texts);
    assert_eq!(ev, vec![OrderEvent::Reply("Keep sending.".into())]);
    assert!(o.orders[0].pack.boats.is_empty() && o.orders[0].player_holds);
    // The third reaches the number: every waiting boat is placed at once, with no loss.
    let mut o2 = o.clone();
    let calm = |o: &mut WorldOrders| {
        let r3 = report(t0.plus_minutes(120.0), 14.0, ContactKind::Convoy);
        o.on_player_report(&r3, boat, &texts)
    };
    // (A call-off at 2 % is possible for a seed: the seeded draws are searched.)
    let mut placed = None;
    for seed in 0..40u64 {
        let mut c = o.clone();
        c.seed = seed;
        let ev = calm(&mut c);
        if !pack_lines(&ev).contains(&"Gathered.".to_string()) {
            continue;
        }
        placed = Some((c, ev));
        break;
    }
    let (c, _) = placed.expect("a seed that is not called off");
    // Up to four leave the reserve, the last listed first; two stay.
    let names: Vec<&str> = c.orders[0]
        .pack
        .boats
        .iter()
        .map(|b| b.name.as_str())
        .collect();
    assert_eq!(names, ["Wolf6", "Wolf5", "Wolf4", "Wolf3"]);
    assert_eq!(c.reserve.len(), 2);
    assert!(c.orders[0].pack.assembled && c.episode.is_none());
    assert!(c.episode_end.is_some(), "the three-day wait starts");
    assert_eq!(
        super::super::attacks::pack_at(&c, t0.plus_minutes(120.0)).len(),
        4
    );
    // In the heaviest fog the episode goes on instead.
    o2.conditions.fog = super::super::pack_gate::PLACE_FOG_LEVEL;
    let ev = calm(&mut o2);
    assert!(o2.orders[0].pack.boats.is_empty());
    assert!(pack_lines(&ev).iter().all(|l| l != "Gathered."));
}

#[test]
fn a_pack_marked_to_fail_places_nothing_and_a_called_off_one_ends() {
    let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let r = report(t0, 10.0, ContactKind::Convoy);
    // Marked to fail: at the number the "disbanded" family answers and no boat is placed.
    let mut o = open_sea_orders();
    o.on_report(&r, boat, &texts);
    certain_episode(&mut o, t0, 2);
    o.episode.as_mut().unwrap().will_fail = true;
    let r2 = report(t0.plus_minutes(60.0), 12.0, ContactKind::Convoy);
    let mut ended = None;
    for seed in 0..40u64 {
        let mut c = o.clone();
        c.seed = seed;
        let ev = c.on_player_report(&r2, boat, &texts);
        if pack_lines(&ev).iter().any(|l| {
            l == "Reinforcements."
                || l == "Disbanded."
                || l == "Enemy activity."
                || l == "Contact lost."
        }) {
            ended = Some(c);
            break;
        }
    }
    let c = ended.expect("a failing pack answers");
    assert!(c.orders[0].pack.boats.is_empty() && c.episode.is_none());
    assert!(c.episode_end.is_some());
    // A long gap makes a call-off nearly certain (80 points and more): the episode ends with
    // one of the call-off lines.
    let mut o = open_sea_orders();
    o.on_report(&r, boat, &texts);
    certain_episode(&mut o, t0, 9);
    let late = report(t0.plus_minutes(13.0 * 60.0), 12.0, ContactKind::Convoy);
    let called = (0..40u64).any(|seed| {
        let mut c = o.clone();
        c.seed = seed;
        let ev = c.on_player_report(&late, boat, &texts);
        c.episode.is_none()
            && pack_lines(&ev)
                .iter()
                .any(|l| ["No fuel.", "Fog.", "Storm.", "Unreachable."].contains(&l.as_str()))
    });
    assert!(called);
}

#[test]
fn the_never_rules_start_nothing_and_a_failed_opening_starts_the_wait() {
    let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    // A convoy estimated faster than 13 kt: nothing starts, no wait, ordinary answer.
    let mut fast = report(t0, 10.0, ContactKind::Convoy);
    fast.speed_kn = 14.0;
    let mut o = open_sea_orders();
    let ev = o.on_player_report(&fast, boat, &texts);
    assert!(pack_lines(&ev).is_empty() && !answered(&ev));
    assert!(o.episode.is_none() && o.episode_end.is_none());
    // A storm at the boat refuses nothing: the report is answered.
    let r = report(t0, 10.0, ContactKind::Convoy);
    let mut o = open_sea_orders();
    o.conditions.wind = 20.0;
    let ev = o.on_player_report(&r, boat, &texts);
    assert!(answered(&ev));
    // Before the window opens the roll cannot be won: the "attack alone" line, and the
    // three-day wait starts; a report inside it starts nothing.
    let early = CampaignTime::from_codes(19400101, 1200).unwrap();
    let r = report(early, 10.0, ContactKind::Convoy);
    let mut o = open_sea_orders();
    let ev = o.on_player_report(&r, boat, &texts);
    assert!(answered(&ev));
    assert_eq!(o.episode_end, Some(early));
    assert!(o.episode.is_none());
    let next = report(early.plus_minutes(60.0), 11.0, ContactKind::Convoy);
    let ev = o.on_player_report(&next, boat, &texts);
    assert!(!answered(&ev), "within the wait: {ev:?}");
}

#[test]
fn the_packs_line_is_chosen_at_the_report_and_reports_are_lost_deterministically() {
    let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let r = report(t0, 10.0, ContactKind::Convoy);
    let mut o = open_sea_orders();
    o.on_report(&r, boat, &texts);
    certain_episode(&mut o, t0, 5);
    // The line comes back with the report, for the game to hold until headquarters replies;
    // nothing is queued.
    let r2 = report(t0.plus_minutes(60.0), 12.0, ContactKind::Convoy);
    let mut c = o.clone();
    c.seed = (0..64u64)
        .find(|&s| {
            let mut t = o.clone();
            t.seed = s;
            t.on_player_report(&r2, boat, &texts);
            t.episode.is_some()
        })
        .unwrap();
    let ev = c.on_player_report(&r2, boat, &texts);
    assert_eq!(ev, vec![OrderEvent::Reply("Keep sending.".into())]);
    assert!(c.pending.is_empty());
    // The player's reports always arrive: each one sent at any time is taken up.
    for k in 0..200 {
        let mut o = open_sea_orders();
        o.seed = k;
        let r = report(
            t0.plus_minutes(f64::from(k as u32)),
            10.0,
            ContactKind::Convoy,
        );
        let ev = o.on_player_report(&r, boat, &texts);
        assert!(
            ev.iter().any(|e| matches!(e, OrderEvent::Issued(_))),
            "report {k}: {ev:?}"
        );
    }
}

/// Orders whose pack formed on the third report: four of the six reserve boats placed, two
/// left waiting.
fn formed_pack() -> WorldOrders {
    let t0 = CampaignTime::from_codes(19420301, 0).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let mut o = open_sea_orders();
    o.on_report(&report(t0, 10.0, ContactKind::Convoy), boat, &texts);
    certain_episode(&mut o, t0, 3);
    o.on_player_report(
        &report(t0.plus_minutes(60.0), 12.0, ContactKind::Convoy),
        boat,
        &texts,
    );
    let r3 = report(t0.plus_minutes(120.0), 14.0, ContactKind::Convoy);
    (0..40u64)
        .find_map(|seed| {
            let mut c = o.clone();
            c.seed = seed;
            let ev = c.on_player_report(&r3, boat, &texts);
            pack_lines(&ev)
                .contains(&"Gathered.".to_string())
                .then_some(c)
        })
        .expect("a seed that is not called off")
}

fn saved_text(o: &WorldOrders) -> String {
    opensh_save::json::to_text(&opensh_save::to_value(o))
}

#[test]
fn the_reserve_list_is_saved_and_a_load_neither_refills_it_nor_adds_boats() {
    let formed = formed_pack();
    assert_eq!(formed.orders[0].pack.boats.len(), 4);
    assert_eq!(formed.reserve.len(), 2);
    let saved = opensh_save::to_value(&formed);
    // The world built again at the load lists every parked boat; the saved list wins.
    let mut loaded = open_sea_orders();
    assert_eq!(loaded.reserve.len(), 6);
    loaded.load_saved(&saved).unwrap();
    assert_eq!(loaded.reserve, formed.reserve);
    assert_eq!(loaded.orders, formed.orders);
    for b in &formed.orders[0].pack.boats {
        assert!(
            loaded.reserve.iter().all(|r| r.name != b.name),
            "{}",
            b.name
        );
    }
    // Saved and loaded over and over: the same list, the same text.
    let text = saved_text(&formed);
    let mut again = loaded;
    for _ in 0..3 {
        assert_eq!(saved_text(&again), text);
        let value = opensh_save::to_value(&again);
        again = open_sea_orders();
        again.load_saved(&value).unwrap();
    }
    assert_eq!(again.reserve, formed.reserve);
}

#[test]
fn an_emptied_reserve_list_stays_empty_after_a_load() {
    let mut o = open_sea_orders();
    o.reserve.clear();
    let saved = opensh_save::to_value(&o);
    let mut loaded = open_sea_orders();
    loaded.load_saved(&saved).unwrap();
    assert!(loaded.reserve.is_empty());
}

#[test]
fn a_save_without_the_reserve_list_keeps_the_rebuilt_one_less_the_boats_a_pack_took() {
    let formed = formed_pack();
    let mut saved = opensh_save::to_value(&formed);
    assert!(
        saved.as_object_mut().unwrap().remove("reserve").is_some(),
        "the list is saved"
    );
    let mut loaded = open_sea_orders();
    loaded.load_saved(&saved).unwrap();
    let names: Vec<&str> = loaded.reserve.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Wolf1", "Wolf2"]);
}

#[test]
fn packs_gather_only_in_the_open_sea() {
    let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let r = report(t0, 10.0, ContactKind::Convoy);
    // A one-degree world, sea everywhere but the squares east of 1 E at 50 N (about
    // 60 km east of the contact).
    let mut data = vec![0u8; 360 * 180];
    data[(90 - 51) * 360 + 181] = 200;
    data[(90 - 50) * 360 + 181] = 200;
    let bits = LandBits::from_raster(
        &opensh_formats::raw::Raster::new(data, 360, 180).unwrap(),
        opensh_world::relief::SEA_LEVEL,
    );
    let sea = OpenSea::from_bits(bits);
    assert!(!sea.is_open(r.position, 150_000.0));
    assert!(sea.is_open(r.position, 30_000.0));
    let mut o = open_sea_orders();
    o.sea = sea;
    let ev = o.on_player_report(&r, boat, &texts);
    assert!(o.episode.is_none() && o.orders[0].pack.boats.is_empty());
    assert_eq!(pack_lines(&ev).len(), 1);
}

#[test]
fn with_no_reserve_boat_left_the_opening_roll_answers_attack_alone() {
    let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let r = report(t0, 10.0, ContactKind::Convoy);
    let mut o = open_sea_orders();
    o.reserve.clear();
    o.on_report(&r, boat, &texts);
    let ev = o.on_player_report(&r, boat, &texts);
    assert!(o.episode.is_none() && o.episode_end.is_some(), "{ev:?}");
    assert!(o.orders[0].pack.boats.is_empty());
}
