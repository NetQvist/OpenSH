use super::*;
use crate::layers::{Layer, parse_layer};
use crate::roster::Roster;
use opensh_formats::menu::StringTable;

/// One British convoy template (5 merchants, 1 escort) reported every 6 hours at 100 %,
/// and a German U-boat group about 11 km off it (within stock's 20 km long contact range).
pub(crate) const LAYER: &str = "\r\n[Mission]\r\nMissionType=0\r\nMissionDataType=1\r\n\r\n\
    [RndGroup 1]\r\nGroupName=HX\r\nCategory=0\r\nCommandEntry=0\r\nLong=0.000000\r\nLat=6000000.000000\r\n\
    Height=0.000000\r\nDelayMin=60\r\nDelayMinInterv=0\r\nSpawnProbability=100\r\nRandStartRadius=0.000000\r\n\
    ReportPosMin=360\r\nReportPosProbability=100\r\nHeading=90.000000\r\nSpeed=8.000000\r\nColumnsNo=2\r\nSpacing=600\r\n\
    DeleteOnLastWaypoint=true\r\nCurrentInstanceID=0\r\nGameEntryDate=19410101\r\nGameEntryTime=0\r\n\
    GameExitDate=19411231\r\nGameExitTime=0\r\nNextWP=0\r\n\r\n\
    [RndGroup 1.RndUnit 1]\r\nClass=NKD\r\nType=102\r\nOrigin=British\r\nSide=1\r\nCargoExt=-1\r\nCargoInt=-1\r\n\
    CfgDate=19390101\r\nNo=5\r\nEscort=false\r\nSpawnProbability=100\r\nCrewRating=2\r\n\r\n\
    [RndGroup 1.RndUnit 2]\r\nClass=NFL\r\nType=2\r\nOrigin=British\r\nSide=1\r\nCargoExt=-1\r\nCargoInt=-1\r\n\
    CfgDate=19390101\r\nNo=1\r\nEscort=true\r\nSpawnProbability=100\r\nCrewRating=2\r\n\r\n\
    [RndGroup 1.Waypoint 1]\r\nSpeed=8.000000\r\nRadius=0.000000\r\nLoop=-1\r\nLoopProbability=100\r\n\
    Long=2000000.000000\r\nLat=6000000.000000\r\nHeight=0.000000\r\n\r\n\
    [RndGroup 2]\r\nGroupName=GE Subs\r\nCategory=0\r\nCommandEntry=0\r\nLong=10000.000000\r\nLat=6005000.000000\r\n\
    Height=0.000000\r\nDelayMin=60\r\nDelayMinInterv=0\r\nSpawnProbability=100\r\nRandStartRadius=0.000000\r\n\
    ReportPosMin=0\r\nReportPosProbability=0\r\nHeading=90.000000\r\nSpeed=8.000000\r\nColumnsNo=1\r\nSpacing=600\r\n\
    DeleteOnLastWaypoint=true\r\nCurrentInstanceID=0\r\nGameEntryDate=19410101\r\nGameEntryTime=0\r\n\
    GameExitDate=19411231\r\nGameExitTime=0\r\nNextWP=0\r\n\r\n\
    [RndGroup 2.RndUnit 1]\r\nClass=SSTypeVIIC\r\nType=200\r\nOrigin=German\r\nSide=2\r\nCargoExt=-1\r\nCargoInt=-1\r\n\
    CfgDate=19390101\r\nNo=1\r\nEscort=false\r\nSpawnProbability=100\r\nCrewRating=2\r\n\r\n\
    [RndGroup 2.Waypoint 1]\r\nSpeed=8.000000\r\nRadius=0.000000\r\nLoop=-1\r\nLoopProbability=100\r\n\
    Long=2010000.000000\r\nLat=6005000.000000\r\nHeight=0.000000\r\n";

fn campaign() -> Campaign {
    let file = parse_layer(LAYER.as_bytes(), Layer::Random).unwrap();
    Campaign::from_layers(vec![(Layer::Random, file)], Roster::default())
}

#[test]
fn a_group_is_reported_once_per_slot_by_the_boat_near_it() {
    let c = campaign();
    let mut r = ContactReports::new(1);
    let boat = GeoPos::new(1.0, 50.0, 0.0);
    let mut t = CampaignTime::from_codes(19410101, 600).unwrap();
    let mut all = Vec::new();
    let mut friends = 0;
    for _ in 0..48 {
        let scan = r.update(&c, t, boat, 2);
        friends = friends.max(scan.friends.len());
        all.extend(scan.reports);
        t = t.plus_minutes(30.0);
    }
    // 24 hours at one report per 6-hour slot, from the next slot on: 3 or 4.
    assert!((3..=4).contains(&all.len()), "{}", all.len());
    assert_eq!(friends, 1);
    let first = &all[0];
    assert_eq!(first.kind, ContactKind::Convoy);
    assert_eq!(first.ships, 6);
    assert_eq!(first.size, ContactSize::Small);
    assert_eq!(
        first.reporter,
        Reporter::Boat(
            c.spawns_in(t, &Area::World, 1)
                .into_iter()
                .find(|g| g.name == "GE Subs")
                .unwrap()
                .units[0]
                .name
                .clone()
        )
    );
    assert!(first.grid.len() >= 4, "{}", first.grid);
    let texts = WorldTexts::from_table(StringTable::parse(
        b"[STRINGS]\n2114=east\n4251=our\n4252=enemy\n4256=small group\n\
        816=heard %s %s, %s, heading %s, %s kn\n",
    ));
    let text = first.text(&texts);
    assert!(
        text.contains("heard enemy small group, ") && text.contains("heading east, "),
        "{text}"
    );
    // An Allied player hears of the Allied convoy too, as his own side's, from headquarters.
    let mut r = ContactReports::new(1);
    let start = CampaignTime::from_codes(19410101, 600).unwrap();
    let mut at = start;
    let own = loop {
        if let Some(own) = r.update(&c, at, boat, 1).reports.pop() {
            break own;
        }
        at = at.plus_minutes(30.0);
        assert!(at.minutes_since(start) < 24 * 60, "never reported");
    };
    assert_eq!(own.standing, Standing::Friendly);
    assert_eq!(own.reporter, Reporter::Headquarters);
    assert!(own.text(&texts).contains("our small group"));
}

/// The sighting lines are about enemies; a neutral convoy is named as one.
#[test]
fn a_neutral_convoy_is_reported_as_neutral() {
    let texts = WorldTexts::from_table(StringTable::parse(
        b"[STRINGS]\n2125=NNW\n4202=Sighted, %d kn, %d\n4250=neutral\n4257=convoy\n\
        4260=lone warship\n816=heard %s %s, %s, heading %s, %d kn\n",
    ));
    let mut r = ContactReport {
        kind: ContactKind::Convoy,
        size: ContactSize::Medium,
        course_deg: 348.0,
        speed_kn: 7.9,
        ..ContactReport::default()
    };
    assert!(r.text(&texts).contains("Sighted"));
    r.standing = Standing::Neutral;
    let text = r.text(&texts);
    assert!(text.contains("heard neutral convoy, "), "{text}");
    assert!(text.contains("heading NNW, 7 kn"), "{text}");
    r.kind = ContactKind::Ships;
    r.warship = true;
    assert_eq!(r.kind_word(&texts), "lone warship");
    assert_eq!(compass_text_id(0.0), 2110);
    assert_eq!(compass_text_id(359.0), 2110);
    assert_eq!(compass_text_id(90.0), 2114);
}

#[test]
fn the_nearest_standing_radio_contact() {
    let t0 = CampaignTime::parse("1941-03-01T00:00").unwrap();
    let report = |group: u64, x: f64, z: f64, minutes: i64, warship: bool| ContactReport {
        group,
        at: CampaignTime(t0.0 + minutes),
        position: WorldPos::new(x, 0.0, z),
        warship,
        ..ContactReport::default()
    };
    let heard = vec![
        // 10 km north, a warship group (the important decay, 2880 min): still standing,
        // whoever sent it.
        report(1, 0.0, -10_000.0, 0, true),
        // 5 km east, a merchant group: gone after the opportunity decay (540 min).
        report(2, 5_000.0, 0.0, 0, false),
        // 30 km east, just heard.
        report(3, 30_000.0, 0.0, 590, false),
    ];
    let now = CampaignTime(t0.0 + 600);
    let rc = RadioContacts::default();
    let (bearing, km) = nearest_radio_contact(&heard, now, WorldPos::ORIGIN, &rc).unwrap();
    assert!(bearing.abs() < 1e-6 && (km - 10.0).abs() < 1e-9);
    let early = CampaignTime(t0.0 + 10);
    let (b, km) = nearest_radio_contact(&heard, early, WorldPos::ORIGIN, &rc).unwrap();
    assert!((b - 90.0).abs() < 1e-6 && (km - 5.0).abs() < 1e-9);
    let stock = WorldTexts::from_table(StringTable::parse(
        b"[STRINGS]\r\n4809=Closest at %03.0f, %.1f km\r\n4810=Nothing heard\r\n",
    ));
    assert_eq!(
        nearest_contact_line(&stock, Some((5.0, 12.34))).as_deref(),
        Some("Closest at 005, 12.3 km")
    );
    assert_eq!(
        nearest_contact_line(&stock, None).as_deref(),
        Some("Nothing heard")
    );
    let pack = WorldTexts::from_table(StringTable::parse(
        b"[STRINGS]\r\n4809=Get ready to leave!\r\n",
    ));
    assert!(nearest_contact_line(&pack, None).is_none());
}

/// The plot keeps one entry a group, refreshed by its latest report, until it decays by the
/// group's kind (warships the important decay, others the opportunity decay).
#[test]
fn the_radio_plot_keeps_the_latest_standing_report_of_each_group() {
    let t0 = CampaignTime::parse("1941-03-01T00:00").unwrap();
    let report = |group: u64, x: f64, minutes: i64, warship: bool| ContactReport {
        group,
        at: CampaignTime(t0.0 + minutes),
        position: WorldPos::new(x, 0.0, 0.0),
        warship,
        ..ContactReport::default()
    };
    let heard = vec![
        report(1, 0.0, 0, false),
        report(2, 1_000.0, 0, true),
        report(1, 5_000.0, 100, false),
    ];
    let rc = RadioContacts::default();
    let plot = radio_plot(&heard, CampaignTime(t0.0 + 200), &rc);
    assert_eq!(plot.len(), 2);
    assert_eq!((plot[0].group, plot[0].position.0.x), (1, 5_000.0));
    assert_eq!(plot[1].group, 2);
    // Past the opportunity decay (540 min) of the refreshed merchant entry: only the
    // warship's (2880 min) stands.
    let late = radio_plot(&heard, CampaignTime(t0.0 + 700), &rc);
    assert_eq!(late.len(), 1);
    assert_eq!(late[0].group, 2);
}

#[test]
fn groups_are_sized_and_named_by_the_data() {
    let stock = ContactSizes::default();
    let packs = ContactSizes {
        single: 1,
        small: 4,
        medium: 8,
        large: 16,
    };
    assert_eq!(
        stock.classify(2, 2),
        (ContactKind::Ships, ContactSize::Single)
    );
    assert_eq!(
        stock.classify(3, 0),
        (ContactKind::Convoy, ContactSize::Small)
    );
    assert_eq!(
        packs.classify(3, 0),
        (ContactKind::Ships, ContactSize::Single)
    );
    assert_eq!(
        stock.classify(7, 1),
        (ContactKind::Convoy, ContactSize::Medium)
    );
    assert_eq!(
        packs.classify(16, 3),
        (ContactKind::Convoy, ContactSize::Large)
    );
    assert_eq!(
        stock.classify(4, 4),
        (ContactKind::TaskForce, ContactSize::Small)
    );
    let named = |kind, size| {
        ContactReport {
            kind,
            size,
            ..ContactReport::default()
        }
        .kind_word(&WorldTexts::from_table(StringTable::default()))
    };
    assert_eq!(named(ContactKind::Convoy, ContactSize::Large), "#4258");
    assert_eq!(named(ContactKind::Convoy, ContactSize::Medium), "#4257");
    assert_eq!(named(ContactKind::TaskForce, ContactSize::Small), "#4261");
}

#[test]
fn contacts_cfg_text_gives_decay_times_ranges_and_sizes_with_stock_fallbacks() {
    let text = b"[ContactSettings]\r\nDisplay Range To Important Radio Contacts=500\t;[>0] kilometers\r\n\
        Decay Time For Precise Sensor Contacts=90\r\nDecay Time For Imprecise Sensor Contacts=300\r\n\
        Decay Time For Opportunity Radio Contacts=21600\r\nLarge Contact Min Size=16\r\n\
        [ContactSpeeds]\r\nConvoy=0.1,5,9,12 ;[kts]\r\n";
    let rc = RadioContacts::parse(text);
    assert_eq!(rc.important_range_m, 500_000.0);
    assert_eq!(rc.precise_decay_s, 90.0);
    assert_eq!(rc.imprecise_decay_s, 300.0);
    assert_eq!(rc.opportunity_decay_min, 360.0);
    assert_eq!(rc.sizes.large, 16);
    let class = |kn| rc.speed_class(kn);
    assert_eq!(
        [class(0.0), class(4.9), class(5.0), class(12.0)],
        [0, 1, 2, 4]
    );
    // Keys the file lacks keep stock's values.
    let stock = RadioContacts::default();
    assert_eq!(rc.opportunity_range_m, stock.opportunity_range_m);
    assert_eq!(rc.important_decay_min, stock.important_decay_min);
    assert_eq!(rc.sizes.medium, stock.sizes.medium);
    assert_eq!(RadioContacts::parse(b""), stock);
}

#[test]
fn a_report_is_heard_in_the_range_of_what_was_sighted() {
    let rc = RadioContacts::default();
    // Ordinary ships and convoys: the opportunity range; warships: the important range.
    assert_eq!(rc.range_m(false), rc.opportunity_range_m);
    assert_eq!(rc.range_m(true), rc.important_range_m);
    // The convoy of the test layer, 400 km off, is beyond stock's 300 km.
    let c = campaign();
    let mut r = ContactReports::new(1);
    let t = CampaignTime::from_codes(19410101, 600).unwrap();
    let far = GeoPos::new(-5.0, 50.0, 0.0);
    let mut all = Vec::new();
    let mut t = t;
    for _ in 0..48 {
        all.extend(r.update(&c, t, far, 2).reports);
        t = t.plus_minutes(30.0);
    }
    assert!(all.is_empty(), "{}", all.len());
}

/// Radio news of a group the boat's own sensors held within 90 s is dropped.
#[test]
fn news_of_a_group_held_in_the_last_90_seconds_is_ignored() {
    let report = |group| ContactReport {
        group,
        ..ContactReport::default()
    };
    let mut held = HeldGroups::default();
    // The entry stands 10 minutes without a sensor, so it has not decayed by 190 s.
    held.note(7, 100.0, true, 600.0);
    let mut reports = vec![report(7), report(8)];
    held.filter(&mut reports, 190.0);
    assert_eq!(reports, vec![report(8)], "held 90 s ago: ignored");
    let mut reports = vec![report(7)];
    held.filter(&mut reports, 190.5);
    assert_eq!(reports.len(), 1, "held longer ago: heard");
    assert!(!held.recent(7, 190.5));
}

/// A ship's sensor mark follows the sensors; a group's stays from the sighting that made
/// its entry until the entry decays.
#[test]
fn a_groups_mark_is_not_renewed_by_later_sightings() {
    let mut held = HeldGroups::default();
    // A lone ship held every 10 s for a minute: its news is dropped throughout.
    for k in 0..7 {
        held.note(1, 100.0 + 10.0 * f64::from(k), true, 60.0);
    }
    assert!(held.recent(1, 160.0 + 80.0));
    // A group sighted at 100 s and again every 10 s: its mark stays at 100 s.
    for k in 0..7 {
        held.note(2, 100.0 + 10.0 * f64::from(k), false, 60.0);
    }
    assert!(held.recent(2, 190.0));
    assert!(!held.recent(2, 191.0), "its news gets through after 90 s");
    // Lost for longer than the entry stands, then sighted again: a new entry, a new mark.
    held.note(2, 300.0, false, 60.0);
    assert!(held.recent(2, 350.0));
}

/// The radio log's heading is the data's string 4193, not a literal.
#[test]
fn headquarters_lines_carry_the_sender_of_the_data() {
    let named = WorldTexts::from_table(StringTable::parse(b"[STRINGS]\r\n4193=Command\r\n"));
    assert_eq!(named.hq_line("Convoy sighted."), "Command: Convoy sighted.");
    assert_eq!(WorldTexts::default().hq_line("Hi."), "Hi.");
}

fn player_report(group: u64, ships: usize, warship: bool) -> ContactReport {
    let sizes = ContactSizes::default();
    let (kind, size) = sizes.classify(ships, if warship { ships } else { 0 });
    ContactReport {
        group,
        ships,
        kind,
        size,
        warship,
        speed_kn: 7.9,
        course_deg: 245.7,
        ..ContactReport::default()
    }
}

#[test]
fn only_enemy_groups_fixed_in_the_last_five_minutes_are_named() {
    let picked = player_reports([
        (player_report(1, 12, false), true, Some(10.0)),
        (player_report(2, 1, false), true, Some(10.0)),
        (player_report(3, 5, true), true, Some(300.0)),
        (player_report(4, 5, false), true, Some(301.0)),
        (player_report(5, 5, false), false, Some(5.0)),
        (player_report(6, 5, false), true, None),
    ]);
    let groups: Vec<u64> = picked.iter().map(|r| r.group).collect();
    // The convoy and the task force; not the lone ship, the stale entry, the neutral
    // group or a group the plot does not hold.
    assert_eq!(groups, [1, 3]);
}

#[test]
fn the_entry_holds_the_heading_the_place_and_one_line_per_contact() {
    let texts = WorldTexts::from_table(StringTable::parse(
        b"[STRINGS]\r\n691=January\r\n699=September\r\n4200=  Contact report\r\n\
          4201=%s. Position %s\r\n\
          4202=Convoy sighted.|Estimated speed %d knots.|Estimated course %d degrees.\r\n\
          4203=Task Force sighted.|Estimated speed %d knots.|Estimated course %d degrees.\r\n",
    ));
    let t = CampaignTime::parse("1942-09-15T12:30").unwrap();
    let entry = player_report_entry(
        &texts,
        t,
        "U-99",
        "AK6213",
        &[player_report(1, 12, false), player_report(3, 5, true)],
    );
    assert_eq!(
        entry,
        "Contact report|September 15, 1942, U-99. Position AK6213|\
         Convoy sighted. Estimated speed 7 knots. Estimated course 245 degrees.|\
         Task Force sighted. Estimated speed 7 knots. Estimated course 245 degrees."
    );
}

#[test]
fn the_plot_entry_counts_from_its_last_fix_while_it_stands() {
    let mut held = HeldGroups::default();
    held.note(7, 100.0, false, 600.0);
    held.note(7, 250.0, false, 600.0);
    assert_eq!(held.since_fix(7, 400.0), Some(150.0));
    assert_eq!(held.since_fix(7, 900.0), None, "decayed");
    assert_eq!(held.since_fix(8, 400.0), None);
}

/// The reports of the test layer's convoy, made 9 merchants and its escort, over a day with
/// the units `sunk` (by their place in the group).
fn reports_with_sunk(sunk: &[usize]) -> Vec<ContactReport> {
    let layer = LAYER.replacen("No=5", "No=9", 1);
    let file = parse_layer(layer.as_bytes(), Layer::Random).unwrap();
    let c = Campaign::from_layers(vec![(Layer::Random, file)], Roster::default());
    let boat = WorldPos::from_geo(GeoPos::new(1.0, 50.0, 0.0));
    let mut r = ContactReports::new(1);
    let mut t = CampaignTime::from_codes(19410101, 600).unwrap();
    let mut all = Vec::new();
    for _ in 0..48 {
        let groups = c.spawns_in(t, &Area::World, 1);
        let convoy = groups.iter().find(|g| g.name == "HX").unwrap();
        assert_eq!(convoy.units.len(), 10);
        let gone: Vec<(u64, String)> = sunk
            .iter()
            .map(|&k| (pack_key(convoy.key), convoy.units[k].name.clone()))
            .collect();
        let scan = r.scan(&groups, t, boat, 2, |g, n| {
            gone.iter().any(|(k, name)| *k == g && name == n)
        });
        all.extend(scan.reports);
        t = t.plus_minutes(30.0);
    }
    all
}

/// A report counts the living ships only; a group with every ship sunk is not reported.
#[test]
fn reports_count_only_the_living_ships() {
    let intact = reports_with_sunk(&[]);
    assert!(!intact.is_empty());
    assert!(intact.iter().all(|r| r.ships == 10), "{intact:?}");
    // Three of the ten sunk (the command ship among them): seven, a convoy of the medium
    // size.
    let hit = reports_with_sunk(&[0, 3, 9]);
    assert_eq!(hit.len(), intact.len());
    for r in &hit {
        assert_eq!(
            (r.ships, r.kind, r.size),
            (7, ContactKind::Convoy, ContactSize::Medium)
        );
    }
    // The merchants sunk, the escort left: a single warship.
    let escort = reports_with_sunk(&(0..9).collect::<Vec<_>>());
    assert!(escort.iter().all(|r| r.ships == 1 && r.warship));
    // Every ship sunk: never reported again.
    assert!(reports_with_sunk(&(0..10).collect::<Vec<_>>()).is_empty());
}

#[test]
fn the_living_group_keeps_its_command_unit_or_passes_it_on() {
    let c = campaign();
    let t = CampaignTime::from_codes(19410102, 0).unwrap();
    let g = c
        .spawns_in(t, &Area::World, 1)
        .into_iter()
        .find(|g| g.name == "HX")
        .unwrap();
    assert!(matches!(
        living(&g, |_| false),
        std::borrow::Cow::Borrowed(_)
    ));
    let command = g.units[g.command].name.clone();
    let other = g
        .units
        .iter()
        .find(|u| u.name != command)
        .unwrap()
        .name
        .clone();
    let kept = living(&g, |n| n == other);
    assert_eq!(kept.units.len(), g.units.len() - 1);
    assert_eq!(kept.units[kept.command].name, command);
    let passed = living(&g, |n| n == command);
    assert_eq!(passed.command, 0);
    assert!(passed.units.iter().all(|u| u.name != command));
}
