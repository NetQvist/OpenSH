//! The CAM ships' one flight per mission.

use super::*;

fn groups(counts: &[u32]) -> Vec<AirGroupList> {
    counts
        .iter()
        .map(|&count| AirGroupList {
            start: 0,
            end: u32::MAX,
            squadrons: vec![Squadron {
                class: "Fighter".into(),
                count,
            }],
        })
        .collect()
}

/// No land base; a CAM ship (class "CAMShip", one fighter) and an escort carrier, both
/// sure to launch at a boat 20 km away.
fn cover() -> (AirCover, WorldPos, Vec<CarrierAtSea>) {
    let mut c = AirCover::default();
    c.settings.default_percent = 1.0e6;
    c.types.insert(
        "fighter".into(),
        AirType {
            class: "Fighter".into(),
            unit_type: 300,
            radius_m: 500_000.0,
            anti_submarine: true,
            anti_ship_loadout: None,
        },
    );
    c.carriers.insert("camship".into(), groups(&[1]));
    c.carriers.insert("cvebogue".into(), groups(&[6]));
    let boat = WorldPos::from_geo(GeoPos::new(-20.0, 55.0, 0.0));
    let ship = |unit: u32, class: &str| CarrierAtSea {
        unit,
        name: format!("Ship {unit}"),
        class: class.into(),
        origin: "British".into(),
        side: 1,
        position: WorldPos::from_geo(GeoPos::new(-20.0, 55.18, 0.0)),
        rating: 2,
    };
    (c, boat, vec![ship(7, "CAMShip"), ship(9, "CVEBogue")])
}

fn noon() -> CampaignTime {
    CampaignTime::from_ymd_hm(1941, 8, 1, 12, 0).unwrap()
}

#[test]
fn a_cam_ship_is_a_carrier_with_one_aircraft_in_every_group() {
    assert!(is_cam(&groups(&[1])));
    assert!(is_cam(&groups(&[1, 1])));
    assert!(!is_cam(&groups(&[1, 2])));
    assert!(!is_cam(&groups(&[6])));
    assert!(!is_cam(&[]));
    let two = vec![AirGroupList {
        start: 0,
        end: u32::MAX,
        squadrons: groups(&[1, 1])
            .into_iter()
            .flat_map(|g| g.squadrons)
            .collect(),
    }];
    assert!(
        !is_cam(&two),
        "two squadrons of one aircraft are two aircraft"
    );
    let (c, ..) = cover();
    assert!(c.is_carrier("CAMShip") && c.is_cam_ship(" camship "));
    assert!(c.is_carrier("CVEBogue") && !c.is_cam_ship("CVEBogue"));
}

#[test]
fn a_cam_ship_launches_once_and_its_aircraft_does_not_land_on_her() {
    let (c, boat, ships) = cover();
    let mut p = AirPatrols::new(11);
    p.cam_one_flight = true;
    p.update_with_carriers(&c, noon(), boat, 2, &ships);
    let mut launches = Vec::new();
    for h in 1..=8 {
        let t = noon().plus_minutes(60.0 * f64::from(h));
        launches.extend(p.update_with_carriers(&c, t, boat, 2, &ships));
    }
    let cam: Vec<&AirLaunch> = launches
        .iter()
        .filter(|l| l.base.class == "CAMShip")
        .collect();
    assert_eq!(cam.len(), 1, "one flight per mission");
    assert_eq!((cam[0].count, cam[0].carrier), (1, None));
    let g = cam[0].to_mis_group();
    assert_eq!(
        g.units.len(),
        2,
        "the aircraft and its home at the point it appeared"
    );
    assert_eq!(g.units[1].type_code, AIR_BASE_TYPE);
    assert!(p.cam_spent.contains(&7));
    // The escort carrier keeps launching and recovering.
    let carrier: Vec<&AirLaunch> = launches
        .iter()
        .filter(|l| l.base.class == "CVEBogue")
        .collect();
    assert!(carrier.len() > 1);
    assert!(carrier.iter().all(|l| l.carrier == Some(9)));
}

#[test]
fn a_spent_cam_ship_stays_spent_after_a_load() {
    let (c, boat, ships) = cover();
    let mut a = AirPatrols::new(11);
    a.cam_one_flight = true;
    a.update_with_carriers(&c, noon(), boat, 2, &ships);
    a.update_with_carriers(&c, noon().plus_minutes(60.0), boat, 2, &ships);
    assert!(a.cam_spent.contains(&7));
    let text = opensh_save::json::to_text(&opensh_save::to_value(&a));
    // The rule comes from the profile when the patrol starts, not from the save.
    let mut b = AirPatrols::new(0);
    b.cam_one_flight = true;
    opensh_save::load_into(&mut b, &opensh_save::parse_value(&text).unwrap()).unwrap();
    assert_eq!(b.cam_spent, a.cam_spent);
    let later = b.update_with_carriers(&c, noon().plus_minutes(240.0), boat, 2, &ships);
    assert!(!later.is_empty());
    assert!(later.iter().all(|l| l.base.class != "CAMShip"));
    // A save without the key loads with none spent.
    let mut saved = opensh_save::to_value(&a);
    saved.as_object_mut().unwrap().remove("cam_spent");
    let mut d = AirPatrols::new(0);
    d.cam_spent.insert(3);
    opensh_save::load_into(&mut d, &saved).unwrap();
    assert!(d.cam_spent.is_empty());
}

#[test]
fn without_the_one_flight_rule_a_cam_ship_is_a_carrier_like_any_other() {
    let (c, boat, ships) = cover();
    let mut p = AirPatrols::new(11);
    assert!(!p.cam_one_flight, "off unless the profile sets it");
    p.update_with_carriers(&c, noon(), boat, 2, &ships);
    let mut launches = Vec::new();
    for h in 1..=8 {
        let t = noon().plus_minutes(60.0 * f64::from(h));
        launches.extend(p.update_with_carriers(&c, t, boat, 2, &ships));
    }
    let cam: Vec<&AirLaunch> = launches
        .iter()
        .filter(|l| l.base.class == "CAMShip")
        .collect();
    assert!(cam.len() > 1, "she keeps launching");
    assert!(cam.iter().all(|l| l.carrier == Some(7)), "and recovering");
    assert!(p.cam_spent.is_empty());
}
