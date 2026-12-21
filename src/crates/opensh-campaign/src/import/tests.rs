//! Career import from synthetic files of the original's form (ours, written for the tests;
//! the keys as `notes/formats/career-files.md` records them).

use super::*;
use crate::career::tests::data;

/// A career file: renown 1500 in the flotilla of string 902, a VIIC, the date not yet set
/// (as the original leaves it before the first patrol ends).
const CAREER: &str = "[INIT]\r\nCareers=0\r\nSize=75\r\n\r\n[CAREER 000]\r\nCareerNumber=0\r\n\
    PlayerName=Hans Test\r\nPlayerRank=10\r\nCrtYear=0\r\nCrtMonth=0\r\nCrtDay=0\r\n\
    CrtFlotilla=-1\r\nNbFlot=1\r\nFlotilla0=0\r\nStartYearInFlotilla0=1940\r\n\
    StartMonthInFlotilla0=9\r\nStartDayInFlotilla0=1\r\nSubType=-1\r\nSubVersion=-1\r\n\
    Z01=5\r\nM01=1\r\nA01=7\r\nA02=-100\r\nBatteriesUpg=1265\r\nSonarUpg=-1\r\n\
    ForeTubes=2\r\nForeTube0=0\r\nForeTube1=2\r\nAftTubes0=2\r\nForeResIntern0=0\r\n\
    ForeResExtern0=0\r\nRenown=1500.000000\r\nFinished=false\r\nWarOver=false\r\n\
    Experience=500.000000\r\nMedal0=1\r\nMedal1=-1\r\nCompressor=0.25\r\n";

/// Patrol 1 finished (two merchants, 9000 t), patrol 2 open.
const PATROLS: &str = "[INIT]\r\nPatrols=1\r\n\r\n[PATROL 000]\r\nPatrolNumber=0\r\n\
    StartYear=1940\r\nStartMonth=9\r\nStartDay=1\r\nStartHour=3\r\nStartMin=0\r\n\
    EndYear=1940\r\nEndMonth=10\r\nEndDay=2\r\nEndHour=12\r\nEndMin=0\r\nStartLocation=751\r\n\
    EndLocation=751\r\nSubType=1\r\nSubVersion=1\r\nSubName=U-99\r\nPatrolArea=AM55\r\n\
    TonnageSunk=9000.0\r\nMerchantTonnageSunk=9000.0\r\nWarshipTonnageSunk=0.0\r\n\
    ShipsSunkNb=2\r\nWarShipsSunkNb=0\r\nMerchantShipsSunkNb=2\r\nPlanesDownNb=1\r\n\
    ReachGridObjCompleted=Yes\r\nPatrolGridObjCompleted=No\r\nFlotilla=902\r\n\
    HullIntegrity=80.0\r\nDeltaRenown=700.0\r\n\r\n[PATROL 001]\r\nPatrolNumber=1\r\n\
    StartYear=1941\r\nStartMonth=3\r\nStartDay=1\r\nStartHour=1\r\nStartMin=17\r\n\
    EndYear=0\r\nEndMonth=0\r\nEndDay=0\r\nSubType=1\r\nSubVersion=1\r\nSubName=U-99\r\n\
    PatrolArea=AM78\r\nFlotilla=902\r\n";

/// Two men: a wounded officer with a medal, a seaman not aboard.
const CREW: &str = "[CREW_MEMBER_0]\r\nName=Otto Erster \r\nIndex=5\r\nNrComp=0\r\nType=2\r\n\
    Grad=7\r\nExperience=400.000000\r\nPatrols=3\r\nNrQual=1\r\nQualification0=1\r\n\
    HealthStatus=0\r\nWasWounded=Yes\r\nMedalsInx0=-1\r\nMedalsInx1=7\r\nMedalsInx3=3\r\nMedalsInx7=7\r\nHeadIdx=2\r\n\
    Prom=Yes\r\n\r\n[CREW_MEMBER_1]\r\nName=\r\nType=0\r\n\r\n[CREW_MEMBER_2]\r\n\
    Name=Karl Zweiter\r\nNrComp=-1\r\nType=0\r\nGrad=1\r\nExperience=20\r\n";

fn old() -> OriginalCareer {
    OriginalCareer::from_bytes(
        "Folder Name",
        CAREER.as_bytes(),
        Some(PATROLS.as_bytes()),
        Some(CREW.as_bytes()),
    )
    .unwrap()
}

#[test]
fn a_career_with_an_open_patrol_sails_it_again() {
    let (c, report) = import(&data(), &old(), vec![true], 7).unwrap();
    assert_eq!(c.captain, "Hans Test");
    assert_eq!((c.flotilla, c.flotilla_string), (0, 902));
    assert_eq!((c.boat, c.boat_name.as_str()), ((1, 1), "VIIC"));
    assert_eq!(c.hull, "U-99");
    assert_eq!(c.renown, 1500.0);
    assert_eq!(
        c.started,
        CampaignTime::from_ymd_hm(1940, 9, 1, 3, 0).unwrap()
    );
    // The open patrol: its departure and grid are the next orders.
    let start = CampaignTime::from_ymd_hm(1941, 3, 1, 1, 17).unwrap();
    assert_eq!(c.date, start);
    let o = c.orders.as_ref().unwrap();
    assert_eq!((o.number, o.start, o.grid.as_str()), (2, start, "AM78"));
    assert_eq!(o.base_name, "Away");
    // The finished patrol: two merchants sharing the tonnage.
    assert_eq!(c.patrols.len(), 1);
    let p = &c.patrols[0];
    assert_eq!(
        (p.number, p.grid.as_str(), p.base.as_str()),
        (1, "AM55", "Away")
    );
    assert_eq!(
        (p.objectives, p.renown, p.hull),
        ((true, false), 700.0, 0.8)
    );
    assert_eq!(c.totals(), (1, 2, 9000.0));
    assert!(
        p.kills
            .iter()
            .all(|k| k.kind == KillKind::Merchant && k.tonnage == 4500.0)
    );
    // Renown earned: the finished patrols' renown.
    assert_eq!(c.renown_earned, 700.0);
    // Fit, load and decorations.
    assert_eq!(c.fit.tower, Some(5));
    assert_eq!(c.fit.guns.get(&GunPos::M01), Some(&1));
    assert!(!c.fit.guns.contains_key(&GunPos::A02));
    assert_eq!(c.fit.get(Slot::Batteries), Some(1265));
    assert!(!c.fit.has(Slot::Sonar));
    // The stale aft tube place is dropped (the file's bow reserve has no third place).
    assert_eq!(c.torpedoes, vec![(0, 2), (2, 1)]);
    // The supply of the flotilla's entry on the date (the 1941 entry has none).
    assert!(c.supply.is_empty());
    assert_eq!(c.decorations.len(), 1);
    assert_eq!(c.decorations[0].index, 1);
    assert_eq!(
        c.flotilla_since,
        CampaignTime::from_ymd_hm(1940, 9, 1, 0, 0).unwrap()
    );
    assert_eq!(c.realism, vec![true]);
    assert!(c.ended.is_none());
    assert_eq!(c.log.len(), 2, "started and one patrol ended");
    // The report names what stayed behind.
    let text = report.lines().join("\n");
    for needle in [
        "patrol 2",
        "PlayerRank=10",
        "ForeResExtern",
        "AftTubes: 1 places",
        "PlanesDownNb=1",
        "Compressor=0.25",
        "pending",
        "not aboard",
        "Medal0=1",
    ] {
        assert!(text.contains(needle), "{needle} missing in:\n{text}");
    }
}

#[test]
fn the_crew_file_gives_the_men() {
    let d = data();
    let (c, _) = import(&d, &old(), Vec::new(), 1).unwrap();
    // Without the data's rosters the crew is the file's: the officer aboard; the seaman
    // without a compartment stays ashore.
    let names: Vec<&str> = c.barracks.men.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, vec!["Otto Erster"]);
    let m = &c.barracks.men[0];
    assert_eq!((m.grade, m.patrols, m.head), (7, 3, 2));
    assert_eq!(m.qualifications, vec![1]);
    assert_eq!(m.medals, vec![Medal::KnightsCross, Medal::Badge]);
    // Each medal gives what an award gives: the Knight's Cross the first-class hit points,
    // the badge the plain step and the morale floor.
    let mr = &d.crew.medals;
    assert_eq!(m.hp_bonus, mr.hp_step_first + mr.hp_step);
    assert_eq!(m.morale_bonus, mr.morale);
    assert_eq!(m.fatigue_bonus, 0.0);
    assert!(m.wounded);
    assert_eq!(m.wounded_at, Some(1));
    assert_eq!(c.crew.officers, 1);
}

#[test]
fn a_career_in_base_leaves_on_its_date() {
    let career = CAREER
        .replace("CrtYear=0", "CrtYear=1940")
        .replace("CrtMonth=0", "CrtMonth=11")
        .replace("CrtDay=0", "CrtDay=5")
        .replace(
            "WarOver=false",
            "WarOver=false\r\nSubType=1\r\nSubVersion=1",
        );
    let patrols = PATROLS.split("[PATROL 001]").next().unwrap();
    let old =
        OriginalCareer::from_bytes("x", career.as_bytes(), Some(patrols.as_bytes()), None).unwrap();
    let (c, report) = import(&data(), &old, Vec::new(), 3).unwrap();
    let (y, m, d, ..) = c.date.ymd_hm();
    assert_eq!((y, m, d), (1940, 11, 5));
    let o = c.orders.as_ref().unwrap();
    assert_eq!((o.number, o.start), (2, c.date));
    assert_eq!(c.boat, (1, 1));
    assert!(report.lines().iter().any(|l| l.contains("no crew file")));
}

/// The test data with default loads for a VIIC (`Type=1 Version=1`) and a IXB (`Type=2
/// Version=0`) after the fixture's IIA: the bow reserve's third and fourth places of the
/// later year hold type 3.
fn data_with_loads() -> CareerData {
    use crate::career::CareerRules;
    use crate::career::tests::BASIC;
    use opensh_formats::ini::Comments;
    let text = format!(
        "{BASIC}[SUBMARINE2]\r\nName0=IXB\r\nNrMaxOff=5\r\nNrMaxPO=16\r\nNrMaxSeamen=30\r\n\
         [SUBMARINE_AMMO1]; VIIC\r\nType=1\r\nVersion=1\r\nYear0=1940\r\nForeTube00=0\r\n\
         ForeResIntern00=0\r\nForeResIntern01=0\r\nForeResIntern02=1\r\nForeResIntern03=0\r\n\
         Year1=1941\r\nForeTube10=2\r\nForeResIntern10=0\r\nForeResIntern11=0\r\n\
         ForeResIntern12=3\r\nForeResIntern13=0\r\n\
         [SUBMARINE_AMMO2]; IXB\r\nType=2\r\nVersion=0\r\nYear0=1940\r\nForeTube00=2\r\n\
         ForeResIntern00=0\r\nForeResIntern01=0\r\nForeResIntern02=3\r\nForeResIntern03=3\r\n"
    );
    let ini = Ini::parse(text.as_bytes(), Comments::Inline);
    CareerData {
        rules: CareerRules::parse(&ini),
        basic: ini,
        ..data()
    }
}

/// The fixture's career with `load` as its torpedo keys and `boat` as `SubType`/`SubVersion`.
fn with_load(boat: &str, load: &str) -> OriginalCareer {
    let career = CAREER
        .replace(
            "ForeTubes=2\r\nForeTube0=0\r\nForeTube1=2\r\nAftTubes0=2\r\nForeResIntern0=0\r\n",
            load,
        )
        .replace("SubType=-1\r\nSubVersion=-1", boat);
    OriginalCareer::from_bytes("x", career.as_bytes(), Some(PATROLS.as_bytes()), None).unwrap()
}

#[test]
fn stale_aft_tube_places_are_dropped_and_the_bow_reserve_refilled() {
    let d = data_with_loads();
    // A VIIC in 1941: four bow tubes of type 2, the stale aft tube of type 1, the aft tube's
    // torpedo (type 2) in the bow reserve's third place.
    let vii = with_load(
        "SubType=1\r\nSubVersion=1",
        "ForeTube0=2\r\nForeTube1=2\r\nForeTube2=2\r\nForeTube3=2\r\nAftTubes=1\r\n\
         AftTubes0=1\r\nForeResIntern0=0\r\nForeResIntern1=0\r\nForeResIntern2=2\r\n\
         ForeResIntern3=0\r\nAftResIntern0=0\r\n",
    );
    let (c, report) = import(&d, &vii, Vec::new(), 1).unwrap();
    assert_eq!(c.boat, (1, 1));
    // Type 1 (the stale key) is gone; the third bow reserve place's own torpedo is the 1941
    // default's type 3.
    assert_eq!(c.torpedoes, vec![(0, 4), (2, 5), (3, 1)]);
    let text = report.lines().join("\n");
    assert!(text.contains("AftTubes: 1 places"), "{text}");
    assert!(
        text.contains("ForeResIntern2 as an aft tube's torpedo"),
        "{text}"
    );
    // A IXB (1940 row): two stale aft tubes, the aft torpedoes in the third and fourth places.
    let ix = with_load(
        "SubType=2\r\nSubVersion=0",
        "ForeTube0=2\r\nForeTube1=2\r\nForeTube2=2\r\nForeTube3=2\r\nAftTubes0=1\r\n\
         AftTubes1=1\r\nForeResIntern0=0\r\nForeResIntern1=0\r\nForeResIntern2=2\r\n\
         ForeResIntern3=2\r\nAftResIntern0=0\r\nAftResIntern1=0\r\n",
    );
    let (c, report) = import(&d, &ix, Vec::new(), 1).unwrap();
    assert_eq!(c.boat, (2, 0));
    assert_eq!(c.torpedoes, vec![(0, 4), (2, 6), (3, 2)]);
    assert!(
        report
            .lines()
            .iter()
            .any(|l| l.contains("AftTubes: 2 places"))
    );
    // A file without the bow reserve's third place loses nothing: no refill.
    let short = with_load(
        "SubType=1\r\nSubVersion=1",
        "ForeTube0=2\r\nAftTubes0=1\r\nForeResIntern0=0\r\n",
    );
    let (c, _) = import(&d, &short, Vec::new(), 1).unwrap();
    assert_eq!(c.torpedoes, vec![(0, 1), (2, 1)]);
}

#[test]
fn kill_counts_near_two_billion_are_clamped_and_reported() {
    let patrols = PATROLS
        .replace("\nShipsSunkNb=2\r\n", "\nShipsSunkNb=2147483647\r\n")
        .replace("WarShipsSunkNb=0", "WarShipsSunkNb=100000000")
        .replace(
            "MerchantShipsSunkNb=2\r\n",
            "MerchantShipsSunkNb=1999999999\r\n",
        )
        .replace("WarshipTonnageSunk=0.0", "WarshipTonnageSunk=5000.0")
        .replace("\nTonnageSunk=9000.0", "\nTonnageSunk=15000.0");
    let old =
        OriginalCareer::from_bytes("x", CAREER.as_bytes(), Some(patrols.as_bytes()), None).unwrap();
    let (c, report) = import(&data(), &old, Vec::new(), 1).unwrap();
    let p = &c.patrols[0];
    let count = |k: KillKind| p.kills.iter().filter(|x| x.kind == k).count();
    assert_eq!(count(KillKind::Merchant), KILL_COUNT_CAP);
    assert_eq!(count(KillKind::Warship), KILL_COUNT_CAP);
    // The other ships (the total less merchants and warships as written: 47,483,648).
    assert_eq!(count(KillKind::Other), KILL_COUNT_CAP);
    // The kinds' tonnage is kept, shared by the ships kept (other ships stay out of the
    // counted totals).
    assert_eq!(c.totals(), (1, 2 * KILL_COUNT_CAP, 14000.0));
    let other: f64 = p
        .kills
        .iter()
        .filter(|x| x.kind == KillKind::Other)
        .map(|x| x.tonnage)
        .sum();
    assert!((other - 1000.0).abs() < 1e-6, "{other}");
    let text = report.lines().join("\n");
    for key in [
        "MerchantShipsSunkNb=1999999999 (clamped to 500)",
        "WarShipsSunkNb=100000000 (clamped to 500)",
        "ShipsSunkNb=2147483647 (clamped to 500)",
    ] {
        assert!(
            text.contains(&format!("patrol 1: {key}")),
            "{key} in:\n{text}"
        );
    }
    // A total below merchants and warships as written gives no other ship and no clamp.
    let patrols = PATROLS
        .replace("\nShipsSunkNb=2\r\n", "\nShipsSunkNb=600\r\n")
        .replace("MerchantShipsSunkNb=2\r\n", "MerchantShipsSunkNb=600\r\n");
    let old =
        OriginalCareer::from_bytes("x", CAREER.as_bytes(), Some(patrols.as_bytes()), None).unwrap();
    let (c, report) = import(&data(), &old, Vec::new(), 1).unwrap();
    assert_eq!(c.totals().1, KILL_COUNT_CAP);
    let clamps: Vec<_> = report
        .lines()
        .iter()
        .filter(|l| l.contains("clamped"))
        .cloned()
        .collect();
    assert_eq!(clamps.len(), 1, "{clamps:?}");
    assert!(clamps[0].contains("MerchantShipsSunkNb=600"), "{clamps:?}");
}

/// A crew file whose record 1 holds a pack's career state: a grid as its name, tonnage and
/// counters in the man's fields.
const PACK_CREW: &str = "[CREW_MEMBER_0]\r\nName=Otto Erster \r\nIndex=5\r\nNrComp=0\r\nType=2\r\n\
    Grad=7\r\nExperience=400.000000\r\n\r\n[CREW_MEMBER_1]\r\nName=AM55\r\nIndex=0\r\n\
    NrComp=0\r\nType=2\r\nGrad=7\r\nRenown=125000.000000\r\nPatrols=3\r\nMorale=0.000000\r\n\
    HitPoints=17.000000\r\nExperience=0\r\nMedalsInx0=-1\r\n";

#[test]
fn a_pack_careers_crew_record_1_is_no_man() {
    let old = OriginalCareer::from_bytes(
        "x",
        CAREER.as_bytes(),
        Some(PATROLS.as_bytes()),
        Some(PACK_CREW.as_bytes()),
    )
    .unwrap();
    let names =
        |c: &Career| -> Vec<String> { c.barracks.men.iter().map(|m| m.name.clone()).collect() };
    // Read as a roster, the record is a man.
    let (c, _) = import(&data(), &old, Vec::new(), 1).unwrap();
    assert_eq!(names(&c), vec!["Otto Erster", "AM55"]);
    // In a pack's data set it is the pack's state: skipped, reported, nothing seeded.
    let pack = CareerData {
        pack_careers: true,
        ..data()
    };
    let (c, report) = import(&pack, &old, Vec::new(), 1).unwrap();
    assert_eq!(names(&c), vec!["Otto Erster"]);
    assert_eq!(c.crew.officers, 1);
    assert!(c.last_tanker.is_none());
    let text = report.lines().join("\n");
    let line = text
        .lines()
        .find(|l| l.contains("CREW_MEMBER_1"))
        .unwrap_or_else(|| panic!("no record line in:\n{text}"));
    for held in [
        "Name=AM55",
        "Renown=125000.000000",
        "Patrols=3",
        "HitPoints=17",
    ] {
        assert!(line.contains(held), "{held} in {line}");
    }
    assert!(
        !line.contains("MedalsInx0") && !line.contains("Morale"),
        "{line}"
    );
    assert!(!text.contains("not aboard"), "{text}");
}

/// A career in base with its next departure on `day` of 1945 (`(month, day)`), one patrol
/// done.
fn in_port_1945(month: u32, day: u32) -> OriginalCareer {
    let career = CAREER
        .replace("CrtYear=0", "CrtYear=1945")
        .replace("CrtMonth=0", &format!("CrtMonth={month}"))
        .replace("CrtDay=0", &format!("CrtDay={day}"))
        .replace("SubType=-1\r\nSubVersion=-1", "SubType=1\r\nSubVersion=1");
    let patrols = PATROLS.split("[PATROL 001]").next().unwrap();
    OriginalCareer::from_bytes("x", career.as_bytes(), Some(patrols.as_bytes()), None).unwrap()
}

#[test]
fn a_career_in_port_after_the_war_ends_as_war_over() {
    let (c, report) = import(&data(), &in_port_1945(6, 10), Vec::new(), 1).unwrap();
    assert_eq!(c.ended, Some(CareerEnd::WarOver));
    assert!(c.orders.is_none());
    assert_eq!(c.patrols.len(), 1);
    assert!(
        report
            .lines()
            .iter()
            .any(|l| l.contains("1945-06-10") && l.contains("war over")),
        "{:?}",
        report.lines()
    );
    // The war's last day ends it too; the day before still sails.
    let (c, _) = import(&data(), &in_port_1945(5, 8), Vec::new(), 1).unwrap();
    assert_eq!(c.ended, Some(CareerEnd::WarOver));
    let (c, report) = import(&data(), &in_port_1945(5, 7), Vec::new(), 1).unwrap();
    assert!(c.ended.is_none() && c.orders.is_some());
    assert!(!report.lines().iter().any(|l| l.contains("war over")));
}

#[test]
fn what_is_not_a_career_is_refused() {
    assert!(OriginalCareer::from_bytes("x", b"[INIT]\r\nCareers=0\r\n", None, None).is_none());
    let other = CAREER.replace("Flotilla0=0", "Flotilla0=7");
    let patrols = PATROLS.replace("Flotilla=902", "Flotilla=999");
    let old =
        OriginalCareer::from_bytes("x", other.as_bytes(), Some(patrols.as_bytes()), None).unwrap();
    assert_eq!(
        import(&data(), &old, Vec::new(), 1).unwrap_err(),
        ImportError::NoFlotilla
    );
    let no_boat = OriginalCareer::from_bytes("x", CAREER.as_bytes(), None, None).unwrap();
    assert_eq!(
        import(&data(), &no_boat, Vec::new(), 1).unwrap_err(),
        ImportError::NoBoat
    );
}

#[test]
fn career_folders_are_found_in_the_user_data_layout() {
    let root = std::env::temp_dir().join(format!("opensh-career-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let a = root
        .join("Game")
        .join("data")
        .join("cfg")
        .join("Careers")
        .join("Hans Test");
    let b = root.join("Loose");
    let not = root
        .join("Game")
        .join("data")
        .join("cfg")
        .join("Careers")
        .join("Player");
    for d in [&a, &b, &not] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(a.join("Careers_0.cfg"), CAREER).unwrap();
    std::fs::write(a.join("Patrols_0.cfg"), PATROLS).unwrap();
    std::fs::write(a.join("Crew_Career_00.cfg"), CREW).unwrap();
    std::fs::create_dir_all(a.join("0")).unwrap();
    std::fs::write(b.join("careers_1.CFG"), CAREER).unwrap();
    let found = find_careers(std::slice::from_ref(&root));
    assert_eq!(found, vec![a.clone(), b]);
    let old = OriginalCareer::read(&a).unwrap();
    assert_eq!(old.captain(), "Hans Test");
    assert_eq!(old.subfolders, vec!["0".to_string()]);
    let (_, report) = import(&data(), &old, Vec::new(), 1).unwrap();
    assert!(
        report
            .lines()
            .iter()
            .any(|l| l.contains("0/ (a patrol save"))
    );
    assert!(matches!(
        OriginalCareer::read(&not),
        Err(ImportError::NotACareer(_))
    ));
    let _ = std::fs::remove_dir_all(&root);
}
