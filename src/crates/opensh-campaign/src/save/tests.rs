use super::*;
use crate::career::tests::data;
use crate::career::{Kill, KillKind, KillSide};
use crate::career::{PatrolTracker, STATION_HOURS};
use crate::radio::RadioSchedule;

fn stock() -> SaveProfile {
    SaveProfile::new("stock")
}

/// A career file of an earlier build (the INI-style text format).
const OLD_TEXT: &str = "; OpenSH career save
[save]
Format=1
Kind=career
[career]
Captain=Otto Line
Flotilla=0
Crew=4,10,30
";

#[test]
fn a_career_round_trips() {
    let d = data();
    let mut c = d
        .new_career("Otto | Line\nTwo", 0, 0, vec![true, false, true], 77)
        .unwrap();
    let o = c.orders.clone().unwrap();
    let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default());
    t.add_kill(Kill {
        class: "NKLC".into(),
        name: "SS A|B".into(),
        kind: KillKind::Warship,
        side: KillSide::Neutral,
        tonnage: 1234.0,
        renown_awarded: 50.0,
        time: o.start.plus_minutes(90.0),
        unit_type: None,
    });
    d.finish_patrol(&mut c, &t, o.start.plus_minutes(5000.0), 0.75, false);
    let text = to_text(&c, &stock());
    assert!(text.starts_with("{\n"));
    assert!(text.contains("\"kind\": \"career\""), "{text}");
    assert!(text.contains("\"profile\": \"stock\""), "{text}");
    let back = from_text(&text, &stock()).unwrap();
    // Every field round-trips, line breaks and bars in names too.
    assert_eq!(back.captain, "Otto | Line\nTwo");
    assert_eq!(back.patrols[0].kills[0].name, "SS A|B");
    assert_eq!(back, c);
    assert_eq!(back.orders.as_ref().unwrap().station_hours, STATION_HOURS);
    // A second save of the loaded career is the same text.
    assert_eq!(to_text(&back, &stock()), text);
}

/// The between-patrols state round-trips: fit, barracks, men, recruits, tokens,
/// decorations and the captain's log.
#[test]
fn the_stay_in_base_round_trips() {
    use crate::awards::Decoration;
    use crate::barracks::{Crewman, Medal};
    use crate::career::LogEvent;
    use crate::refit::{GunPos, Slot};
    let mut c = career();
    c.fit.tower = Some(4);
    c.fit.guns.insert(GunPos::M01, 1);
    c.fit.equipment.insert(Slot::Snorkel, 1262);
    c.fit.equipment.insert(Slot::Radar, 1277);
    c.fit.emblem = Some("data/Emblems/SubEmblems/Die Steigende Sonne .tga".into());
    c.refit_days = 12;
    let man = |id: u32, name: &str| Crewman {
        id,
        name: name.into(),
        grade: 3,
        experience: 57.5,
        patrols: 2,
        qualifications: vec![1, 4],
        medals: vec![Medal::Badge, Medal::IronCross2],
        compartment: 6,
        wounded: id == 2,
        wounded_at: (id == 2).then_some(2),
        hp_bonus: 10.0,
        morale_bonus: 0.5,
        fatigue_bonus: 0.0,
        qualified_at: Some(1),
        head: 3,
    };
    c.barracks.men = vec![man(1, "A B"), man(2, "C D")];
    c.barracks.recruits = vec![Crewman {
        qualified_at: None,
        ..man(3, "E F")
    }];
    c.barracks.tier = 2;
    c.barracks.next_id = 4;
    c.barracks.tokens.promotions = 2;
    c.barracks.tokens.medals = vec![(Medal::FrontClasp, 1), (Medal::Wound, 1)];
    c.decorations.push(Decoration {
        index: 0,
        at: c.date,
    });
    c.log_at(
        c.date,
        LogEvent::Bought {
            item: "equip 1262".into(),
            price: 500.0,
        },
    );
    c.log_at(
        c.date,
        LogEvent::Enlisted {
            name: "E F".into(),
            price: 400.0,
        },
    );
    let back = from_text(&to_text(&c, &stock()), &stock()).unwrap();
    assert_eq!(back.fit, c.fit);
    assert_eq!(back.barracks, c.barracks);
    assert_eq!(back.decorations, c.decorations);
    assert_eq!(back.log, c.log);
    assert_eq!(back, c);
}

/// A save without the torpedoes on sale gets the ones of its stay when it is completed; they
/// are kept from then on.
#[test]
fn an_older_save_gets_its_torpedoes_on_sale() {
    let c = career();
    assert!(!c.stock.left.is_empty());
    let mut doc = to_doc(&c);
    let saved = doc.get_mut(CAREER_SECTION).unwrap();
    assert!(saved.as_object_mut().unwrap().remove("stock").is_some());
    let mut back = from_doc(&doc).unwrap();
    assert_eq!(back.stock, Default::default());
    data().complete(&mut back);
    assert_eq!(back.stock, c.stock);
}

/// A small career that has done one patrol.
fn career() -> Career {
    let d = data();
    let mut c = d.new_career("Otto", 0, 0, vec![true], 7).unwrap();
    let o = c.orders.clone().unwrap();
    let t = PatrolTracker::new(o.clone(), RadioSchedule::default());
    d.finish_patrol(&mut c, &t, o.start.plus_minutes(5000.0), 0.9, false);
    c
}

#[test]
fn bad_saves_are_refused() {
    let s = stock();
    assert!(matches!(
        from_text("x=1", &s),
        Err(SaveError::NotASave(Kind::Career))
    ));
    let e = from_text(OLD_TEXT, &s).unwrap_err();
    assert!(matches!(e, SaveError::OldFormat(Kind::Career)), "{e}");
    let c = career();
    let full = to_text(&c, &s);
    // Newer than the build.
    let newer = opensh_save::compose_with(
        &opensh_save::Header {
            format: SAVE_FORMAT + 1,
            kind: Kind::Career,
            profile: s.clone(),
            build: String::new(),
            written: String::new(),
        },
        &to_doc(&c),
    );
    assert!(matches!(
        from_text(&newer, &s),
        Err(SaveError::TooNew { .. })
    ));
    // A required field missing.
    let mut doc = to_doc(&c);
    let career = doc
        .get_mut(CAREER_SECTION)
        .unwrap()
        .as_object_mut()
        .unwrap();
    assert!(career.remove("crew").is_some());
    let e = from_doc(&doc).unwrap_err().to_string();
    assert!(e.contains("career") && e.contains("crew"), "{e}");
    // Another profile.
    let oae = to_text(&c, &SaveProfile::new("oae"));
    assert!(matches!(
        from_text(&oae, &s),
        Err(SaveError::ProfileMismatch { .. })
    ));
    // Cut off.
    assert!(matches!(
        from_text(&full[..full.len() / 2], &s),
        Err(SaveError::Truncated)
    ));
    let t = CampaignTime::parse("1940-02-03T08:00").unwrap();
    assert_eq!(file_stem("Herr K.-9", t), "HerrK9-19400203");
    assert_eq!(file_stem("", t), "Captain-19400203");
}

#[test]
fn files_are_written_and_read() {
    let c = career();
    let dir = std::env::temp_dir().join(format!("opensh-career-save-{}", std::process::id()));
    let path = dir.join(format!(
        "{}.{SAVE_EXTENSION}",
        file_stem(&c.captain, c.started)
    ));
    write(&path, &c, &stock()).unwrap();
    assert_eq!(read(&path, &stock()).unwrap(), c);
    assert!(matches!(
        read(&path, &SaveProfile::new("oae")),
        Err(SaveError::ProfileMismatch { .. })
    ));
    std::fs::remove_dir_all(&dir).unwrap();
}
