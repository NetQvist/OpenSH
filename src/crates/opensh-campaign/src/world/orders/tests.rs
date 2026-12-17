use super::*;
use opensh_formats::menu::StringTable;

fn reliable() -> WorldOrders {
    let mut o = WorldOrders::new(1);
    o.rules = PackRules::reliable();
    // The pack gate reads the boat's sea area: here the open North Atlantic (80 %;
    // twoteam/behaviour_spec_two_team.md 4.14 (A)), the gate's own tests cover the rest.
    o.conditions.at = GeoPos::new(-30.0, 50.0, 0.0);
    o
}

fn fog(level: i64) -> AtBoat {
    AtBoat {
        fog_level: level,
        wind: 5.0,
    }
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
        reporter: super::super::Reporter::Headquarters,
        warship: false,
    }
}

#[test]
fn an_order_is_given_carried_out_and_the_pack_assembles() {
    let t0 = CampaignTime::from_codes(19410601, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let r = report(t0, 100.0, ContactKind::Convoy);
    let friend = FriendlyBoat {
        group: 7,
        name: "U-99".into(),
        class: "SSTypeVIIC".into(),
        position: r.position.offset(glam::DVec3::new(0.0, 0.0, 44_448.0)),
    };
    let texts = pack_texts();
    let mut o = reliable();
    // Here the convoy is held throughout (the contact rule has its own test).
    o.rules.contact_lost_min = f64::INFINITY;
    let ev = o.on_report(&r, boat, std::slice::from_ref(&friend), &texts);
    assert!(matches!(&ev[0], OrderEvent::Issued(s) if s.contains("convoy")));
    assert!(matches!(&ev[1], OrderEvent::Pack(s) if s.contains("U-99")));
    assert_eq!(
        o.objectives(&texts),
        vec![(
            "Intercept the convoy reported in grid AN 1234".into(),
            false
        )]
    );
    // A second report while the order is open gives no new one.
    assert!(o.on_report(&r, boat, &[], &texts).is_empty());
    // 24 nautical miles at 12 kn: there after 2 hours; headquarters orders the attack
    // in the dark without fog (the June night at 50 N falls after 21:30 UTC).
    let p = r.position;
    let far = WorldPos::from_geo(boat);
    assert!(
        o.update(t0.plus_minutes(60.0), far, |_| Some(p), fog(0), &texts)
            .is_empty()
    );
    assert!(
        o.update(t0.plus_minutes(121.0), far, |_| Some(p), fog(0), &texts)
            .is_empty(),
        "no attack order by day"
    );
    assert!(super::super::attacks::pack_at(&o, t0.plus_minutes(121.0)).is_empty());
    assert!(
        o.update(t0.plus_minutes(660.0), far, |_| Some(p), fog(2), &texts)
            .is_empty(),
        "no attack order in fog"
    );
    let ev = o.update(t0.plus_minutes(661.0), far, |_| Some(p), fog(0), &texts);
    assert!(matches!(&ev[0], OrderEvent::Pack(_)), "{ev:?}");
    assert_eq!(
        super::super::attacks::pack_at(&o, t0.plus_minutes(661.0)).len(),
        1
    );
    let ev = o.update(t0.plus_minutes(700.0), p, |_| Some(p), fog(0), &texts);
    assert!(matches!(&ev[0], OrderEvent::Done(_)));
    assert!(o.open().is_none() && o.objectives(&texts)[0].1);
}

#[test]
fn far_or_small_contacts_get_no_order_and_orders_lapse() {
    let t0 = CampaignTime::from_codes(19410601, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let mut o = reliable();
    assert!(
        o.on_report(&report(t0, 900.0, ContactKind::Convoy), boat, &[], &texts)
            .is_empty()
    );
    assert!(
        o.on_report(&report(t0, 10.0, ContactKind::Ships), boat, &[], &texts)
            .is_empty()
    );
    let ev = o.on_report(
        &report(t0, 100.0, ContactKind::TaskForce),
        boat,
        &[],
        &texts,
    );
    assert!(matches!(&ev[1], OrderEvent::Pack(s) if s.contains("Alone")));
    // It stands as long as the contact: stock's 48 h, again from a new report of it.
    assert_eq!(o.orders[0].expires, t0.plus_minutes(2880.0));
    let again = report(t0.plus_minutes(60.0), 120.0, ContactKind::TaskForce);
    assert!(o.on_report(&again, boat, &[], &texts).is_empty());
    assert_eq!(o.orders[0].expires, t0.plus_minutes(2940.0));
    assert_eq!(o.orders.len(), 1);
    let far = WorldPos::from_geo(boat);
    let p = far.offset(glam::DVec3::new(300_000.0, 0.0, 0.0));
    let ev = o.update(
        t0.plus_minutes(49.0 * 60.0),
        far,
        |_| Some(p),
        fog(0),
        &texts,
    );
    assert!(matches!(&ev[0], OrderEvent::Failed(_)));
    assert!(o.open().is_none() && !o.objectives(&texts)[0].1);
}

#[test]
fn switched_off_there_are_no_orders_or_pack_lines() {
    let t0 = CampaignTime::from_codes(19410601, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let r = report(t0, 100.0, ContactKind::Convoy);
    let texts = pack_texts();
    let mut o = reliable();
    o.intercept = false;
    assert!(o.on_report(&r, boat, &[], &texts).is_empty());
    assert!(o.orders.is_empty());
    let mut o = reliable();
    o.packs = false;
    let ev = o.on_report(&r, boat, &[], &texts);
    assert_eq!(ev.len(), 1, "{ev:?}");
    assert!(o.orders[0].pack.boats.is_empty());
}

#[test]
fn there_are_no_pack_boats_in_1939() {
    let t0 = CampaignTime::from_codes(19391101, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let r = report(t0, 100.0, ContactKind::Convoy);
    let friend = FriendlyBoat {
        group: 7,
        name: "U-99".into(),
        class: "SSTypeVIIC".into(),
        position: r.position,
    };
    let mut o = reliable();
    let ev = o.on_report(&r, boat, &[friend], &pack_texts());
    assert!(o.orders[0].pack.boats.is_empty());
    assert!(matches!(&ev[1], OrderEvent::Pack(s) if s.contains("Alone")));
}

fn friend_at(r: &ContactReport, name: &str, north_m: f64) -> FriendlyBoat {
    FriendlyBoat {
        group: 7,
        name: name.into(),
        class: "SSTypeVIIC".into(),
        position: r.position.offset(glam::DVec3::new(0.0, 0.0, north_m)),
    }
}

fn pack_lines(ev: &[OrderEvent]) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match e {
            OrderEvent::Pack(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_contact_holder_reports_hourly_or_the_pack_loses_the_convoy() {
    let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let r = report(t0, 10.0, ContactKind::Convoy);
    let f = friend_at(&r, "U-99", 200_000.0);
    let mut o = reliable();
    let ev = o.on_player_report(&r, boat, std::slice::from_ref(&f), &texts);
    assert_eq!(pack_lines(&ev), vec!["Hold on. (U-99)".to_string()]);
    assert!(o.orders[0].player_holds);
    // An hour later her next report: headquarters asks her to keep transmitting.
    let r2 = report(t0.plus_minutes(60.0), 12.0, ContactKind::Convoy);
    let ev = o.on_player_report(&r2, boat, &[f], &texts);
    assert_eq!(ev[0], OrderEvent::Answered);
    assert_eq!(pack_lines(&ev), vec!["Keep sending.".to_string()]);
    let p = r2.position;
    let far = WorldPos::from_geo(boat).offset(glam::DVec3::new(0.0, 0.0, -100_000.0));
    assert!(
        pack_lines(&o.update(t0.plus_minutes(200.0), far, |_| Some(p), fog(0), &texts)).is_empty()
    );
    // Three hours without a report: the pack loses the convoy; the order stands.
    let ev = o.update(t0.plus_minutes(241.0), far, |_| Some(p), fog(0), &texts);
    assert_eq!(pack_lines(&ev), vec!["Contact lost.".to_string()]);
    assert!(o.orders[0].pack.failed && o.orders[0].open());
    let ev = o.update(t0.plus_minutes(900.0), far, |_| Some(p), fog(0), &texts);
    assert!(
        pack_lines(&ev).is_empty(),
        "no assembly after the pack failed"
    );
    assert!(super::super::attacks::pack_at(&o, t0.plus_minutes(900.0)).is_empty());
}

#[test]
fn pack_boats_lost_on_the_way_never_come() {
    let t0 = CampaignTime::from_codes(19430601, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let r = report(t0, 10.0, ContactKind::Convoy);
    let mut o = reliable();
    o.rules.loss_share = [0.0, 1.0, 1.0];
    o.rules.contact_lost_min = f64::INFINITY;
    o.on_report(&r, boat, &[friend_at(&r, "U-99", 44_448.0)], &texts);
    assert!(o.orders[0].pack.boats[0].lost);
    let p = r.position;
    let far = WorldPos::from_geo(boat).offset(glam::DVec3::new(0.0, 0.0, -100_000.0));
    // No travel (twoteam/behaviour_spec_two_team.md 4.14 (A)): the boat would stand at its
    // place at once, so the loss is known at the first update.
    let ev = o.update(t0.plus_minutes(60.0), far, |_| Some(p), fog(0), &texts);
    assert_eq!(pack_lines(&ev), vec!["Unreachable.".to_string()]);
    // The year's shares: few before 1943, more after.
    let d = PackRules::default();
    assert!(d.loss_in(1941) < d.loss_in(1943) && d.loss_in(1943) < d.loss_in(1944));
}

#[test]
fn a_pack_losing_half_its_boats_reports_enemy_activity() {
    let t0 = CampaignTime::from_codes(19430601, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let r = report(t0, 10.0, ContactKind::Convoy);
    let mut o = reliable();
    o.rules.contact_lost_min = f64::INFINITY;
    let friends = [
        friend_at(&r, "U-98", 22_224.0),
        friend_at(&r, "U-99", 44_448.0),
    ];
    o.on_report(&r, boat, &friends, &texts);
    // One boat is sunk, the other comes; with no travel (twoteam/behaviour_spec_two_team.md
    // 4.14 (A)) the loss is known at the first update.
    o.orders[0].pack.boats[0].lost = true;
    let p = r.position;
    let far = WorldPos::from_geo(boat).offset(glam::DVec3::new(0.0, 0.0, -100_000.0));
    let ev = o.update(t0.plus_minutes(30.0), far, |_| Some(p), fog(0), &texts);
    assert_eq!(pack_lines(&ev), vec!["Enemy activity.".to_string()]);
    assert!(o.orders[0].pack.failed && o.orders[0].open());
    // A smaller loss keeps the pack together.
    let mut o = reliable();
    o.rules.contact_lost_min = f64::INFINITY;
    o.rules.enemy_activity_share = 0.75;
    o.on_report(&r, boat, &friends, &texts);
    o.orders[0].pack.boats[0].lost = true;
    let ev = o.update(t0.plus_minutes(61.0), far, |_| Some(p), fog(0), &texts);
    assert!(pack_lines(&ev).is_empty());
    assert!(o.orders[0].pack.gathering());
}

#[test]
fn a_pack_at_its_place_gathers_at_night_not_by_day() {
    // 22:00 in June at 50 N, 0 E: dark at the contact. The pack's boats stand at their
    // places at once (no travel, twoteam/behaviour_spec_two_team.md 4.14 (A)), so even a
    // boat 300 km off is there and nothing is left for "tomorrow".
    let t0 = CampaignTime::from_codes(19420601, 2200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let r = report(t0, 10.0, ContactKind::Convoy);
    let mut o = reliable();
    o.rules.contact_lost_min = f64::INFINITY;
    o.rules.reinforce_after_min = 600.0;
    o.on_report(&r, boat, &[friend_at(&r, "U-99", 300_000.0)], &texts);
    let p = r.position;
    let far = WorldPos::from_geo(boat).offset(glam::DVec3::new(0.0, 0.0, -100_000.0));
    let ev = o.update(t0.plus_minutes(10.0), far, |_| Some(p), fog(0), &texts);
    assert_eq!(pack_lines(&ev), vec!["Gathered.".to_string()]);
    // By day the pack keeps gathering.
    let t1 = CampaignTime::from_codes(19420601, 1200).unwrap();
    let r = report(t1, 10.0, ContactKind::Convoy);
    let mut o = reliable();
    o.rules.contact_lost_min = f64::INFINITY;
    o.rules.reinforce_after_min = 600.0;
    o.on_report(&r, boat, &[friend_at(&r, "U-99", 300_000.0)], &texts);
    let ev = o.update(t1.plus_minutes(10.0), far, |_| Some(p), fog(0), &texts);
    assert!(pack_lines(&ev).is_empty());
}

#[test]
fn no_pack_forms_in_a_storm_and_a_later_storm_does_not_hold_it() {
    let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let r = report(t0, 10.0, ContactKind::Convoy);
    let mut o = reliable();
    o.rules.contact_lost_min = f64::INFINITY;
    // The contact stands longer than the pack waits.
    o.contacts.important_decay_min = 6000.0;
    // A storm at the boat when the report goes out: no pack (twoteam/
    // behaviour_spec_two_team.md 4.14 (A)).
    let mut stormy = reliable();
    stormy.conditions.wind = 20.0;
    stormy.on_report(&r, boat, &[friend_at(&r, "U-99", 44_448.0)], &texts);
    assert!(stormy.orders[0].pack.boats.is_empty());
    o.on_report(&r, boat, &[friend_at(&r, "U-99", 44_448.0)], &texts);
    // No travel: the boat stands at its place at once (4.14 (A)).
    assert_eq!(o.orders[0].pack.boats[0].arrives, t0);
    let storm = AtBoat {
        fog_level: 0,
        wind: 20.0,
    };
    let p = r.position;
    let far = WorldPos::from_geo(boat).offset(glam::DVec3::new(0.0, 0.0, -100_000.0));
    // A storm after the pack formed does not hold it: it gathers at the first dark.
    let mut t = t0.plus_minutes(60.0);
    let mut lines = Vec::new();
    while t < t0.plus_minutes(2900.0) {
        t = t.plus_minutes(60.0);
        lines.extend(pack_lines(&o.update(t, far, |_| Some(p), storm, &texts)));
    }
    assert_eq!(lines, vec!["Gathered.".to_string()]);
}

#[test]
fn a_lapsing_contact_disbands_the_pack() {
    let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let r = report(t0, 10.0, ContactKind::Convoy);
    let mut o = reliable();
    o.on_report(&r, boat, &[friend_at(&r, "U-99", 300_000.0)], &texts);
    let far = WorldPos::from_geo(boat);
    let ev = o.update(t0.plus_minutes(30.0), far, |_| None, fog(0), &texts);
    assert_eq!(pack_lines(&ev), vec!["Disbanded.".to_string()]);
    assert!(ev.iter().any(|e| matches!(e, OrderEvent::Failed(_))));
}

#[test]
fn headquarters_messages_come_late_or_not_at_all_and_deterministically() {
    let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
    let boat = GeoPos::new(0.0, 50.0, 0.0);
    let texts = pack_texts();
    let r = report(t0, 10.0, ContactKind::Convoy);
    let f = friend_at(&r, "U-99", 44_448.0);
    let mut o = reliable();
    o.rules.late_max_min = 30.0;
    let ev = o.on_report(&r, boat, std::slice::from_ref(&f), &texts);
    let due = o.pending.first().map(|l| l.due);
    assert_eq!(pack_lines(&ev).len() + o.pending.len(), 1);
    if let Some(due) = due {
        assert!(due > t0 && due <= t0.plus_minutes(30.0));
        assert_eq!(
            pack_lines(&o.due(due)),
            vec!["Boats coming. (U-99)".to_string()]
        );
    }
    // All lost: no line at all.
    let mut o = reliable();
    o.rules.lost_share = 1.0;
    let ev = o.on_report(&r, boat, &[f], &texts);
    assert!(pack_lines(&ev).is_empty() && o.pending.is_empty());
    assert!(o.report_lost(t0));
    o.packs = false;
    assert!(!o.report_lost(t0), "stock loses no reports");
    let d = WorldOrders::new(3);
    let lost: Vec<bool> = (0..200)
        .map(|k| d.report_lost(t0.plus_minutes(f64::from(k))))
        .collect();
    let again: Vec<bool> = (0..200)
        .map(|k| d.report_lost(t0.plus_minutes(f64::from(k))))
        .collect();
    assert_eq!(lost, again);
    let n = lost.iter().filter(|&&l| l).count();
    assert!((1..40).contains(&n), "{n} of 200 lost");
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
    let mut o = reliable();
    o.sea = sea;
    let ev = o.on_report(&r, boat, &[friend_at(&r, "U-99", 44_448.0)], &texts);
    assert!(o.orders[0].pack.boats.is_empty());
    assert_eq!(pack_lines(&ev), vec!["Alone.".to_string()]);
}
