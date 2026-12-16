use super::*;

const BASIC: &str = "[SUBMARINE1]\nName0=VIIB\nNbComp=3\nComp0=0;\t\tTower\nNb0=1\n\
        Subs00=AttackPeriscope\nAttackPeriscope=0;\tE_AttackPeriscope\nTimeRecovery00=1\n\
        Comp1=8; Stern\nNb1=2\nSubs10=RudderFort\nRudderFort=20; E_RudderFort,\n\
        TimeRecovery10=3\nSubs11=FlakGun1\nFlakGun1=26; E\nTimeRecovery90=2\n\
        26=0\n73=20\n";
const ZONES: &str = "[Zones List]\n0=Keel\n26=PeriscopeAttack\n73=URudders2\n\
        [PeriscopeAttack]\nHitPoints=40\nDestructible=No\n[URudders2]\nHitPoints=150\n\
        Destructible=Yes\n";

#[test]
fn equipment_armour_and_the_penetration_rule_come_from_the_zones() {
    let zones = Ini::parse_str(
        "[Global Params]\nPenetration Threshold=0.25\nArmor Level Factor=5\n\
             [Zones List]\n26=PeriscopeAttack\n73=URudders2\n\
             [PeriscopeAttack]\nHitPoints=40\nArmor Level=5\n\
             [URudders2]\nHitPoints=150\nArmor Level=-1\n",
        Comments::Inline,
    );
    let basic = Ini::parse_str(BASIC, Comments::Inline);
    let eq = BoatEquipment::from_ini(&basic, &zones, 1);
    let p = eq.penetration;
    assert_eq!((p.factor, p.threshold), (5.0, 0.25));
    let armour = |slot| eq.items.iter().find(|i| i.slot == slot).unwrap().armour;
    assert_eq!(armour(0), Some(5.0));
    assert_eq!(armour(20), None);
    // Armour 5 × factor 5 = 25: a round of 25 gets through, 10 glances (0.4), 5 is
    // under the threshold (0.2 < 0.25); no armour lets everything through.
    assert_eq!(p.share(Some(5.0), 25.0), 1.0);
    assert!((p.share(Some(5.0), 10.0) - 0.4).abs() < 1e-12);
    assert_eq!(p.share(Some(5.0), 5.0), 0.0);
    assert_eq!(p.share(None, 1.0), 1.0);
    // Without `[Global Params]`: the data's values of all three sets.
    let bare = Penetration::from_ini(&Ini::parse_str(ZONES, Comments::Inline));
    assert_eq!((bare.factor, bare.threshold), (4.0, 0.2));
}

#[test]
fn reads_slots_in_order() {
    let basic = Ini::parse_str(BASIC, Comments::Inline);
    let zones = Ini::parse_str(ZONES, Comments::Inline);
    let eq = BoatEquipment::from_ini(&basic, &zones, 1);
    assert_eq!(eq.items.len(), 3);
    let p = &eq.items[0];
    assert_eq!(
        (p.slot, p.location, p.zone, p.hit_points, p.recovery),
        (0, Compartment::Bridge, Some(26), 40.0, 1)
    );
    assert_eq!(p.name_string(), 451);
    let r = &eq.items[1];
    assert_eq!(r.location, Compartment::SternTorpedo);
    assert!(r.destructible);
    assert_eq!((r.recovery, r.system), (3, Some(BoatSystem::Rudder)));
    // The repeated `TimeRecovery90` key belongs to the slot it follows.
    assert_eq!(eq.items[2].recovery, 2);
    assert_eq!(eq.items[2].hit_points, DEFAULT_HIT_POINTS);
}

#[test]
fn compartments_take_the_sets_zone_values() {
    let zones = Ini::parse_str(
        "[CommandRoom]\nFlotability=25\nHitPoints=400\nFloodingTime=90\n\
             [quarters1]\nHitPoints=-1\nFlotability=0\n",
        Comments::Inline,
    );
    let c = compartment_zones(&zones);
    let command = c.iter().find(|z| z.name == "CommandRoom").unwrap();
    assert_eq!(
        (
            command.hit_points,
            command.flotability,
            command.flooding_time
        ),
        (400.0, 25.0, 90.0)
    );
    // Section names match case-insensitively; a bad value keeps the stock one.
    let q = c.iter().find(|z| z.name == "Quarters1").unwrap();
    assert_eq!((q.hit_points, q.flotability), (200.0, 0.0));
    let stern = c.iter().find(|z| z.name == "TorpedoRoomStern").unwrap();
    assert_eq!(*stern, BOAT_COMPARTMENTS[0]);
}

#[test]
fn built_in_table_covers_every_system() {
    let eq = BoatEquipment::type_vii();
    assert_eq!(eq.items.len(), 36);
    for s in super::super::BoatSystem::ALL {
        assert!(eq.items.iter().any(|i| i.system == Some(s)), "{s:?}");
    }
    for i in &eq.items {
        assert!(host_index(i.location).is_some(), "{}", i.name);
    }
}

#[test]
fn sensors_name_their_fit_slot() {
    use crate::fit::Slot;
    assert_eq!(fit_slot("Hydrophone"), Some(Slot::Hydrophone));
    assert_eq!(fit_slot("Hydrophones_Receivers"), Some(Slot::Hydrophone));
    assert_eq!(fit_slot("Sonar"), Some(Slot::Sonar));
    assert_eq!(fit_slot("Radar"), Some(Slot::Radar));
    assert_eq!(fit_slot("Decoy_Launcher"), Some(Slot::DecoyLauncher));
    assert_eq!(fit_slot("MainPump"), None);
    assert_eq!(fit_slot("Batteries"), None);
}

#[test]
fn hull_indices_round_trip() {
    for k in 0..8 {
        assert_eq!(hull_index(location_of_hull(k).unwrap()), Some(k));
    }
    for k in 0..LOCATIONS {
        assert_eq!(location_index(location_of_index(k).unwrap()), Some(k));
    }
    assert_eq!(location_of_index(8), Some(Compartment::Bridge));
    assert_eq!(location_of_index(9), Some(Compartment::DeckGun));
    assert_eq!(location_of_index(10), Some(Compartment::Flak));
    assert_eq!(location_of_index(11), None);
    assert_eq!(location_index(Compartment::DamageControl), None);
}

#[test]
fn outer_zones_take_the_sets_values_and_the_listed_locations() {
    let zones = Ini::parse_str(
        "[TowerWatch]\nHitPoints=330\nArmor Level=15\n[DeckGun]\nHitPoints=195\n\
             Armor Level=-1\n[Flak]\nHitPoints=0\n",
        Comments::Inline,
    );
    let z = outer_zones(&zones);
    assert_eq!((z[0].hit_points, z[0].armour), (330.0, Some(15.0)));
    assert_eq!((z[1].hit_points, z[1].armour), (195.0, None));
    // A bad value keeps the stock one.
    assert_eq!((z[2].hit_points, z[2].armour), (200.0, Some(1.0)));
    // The section's `Comp<k>` list: a boat without the deck casing (`Comp=9`).
    let basic = Ini::parse_str(
        "[SUBMARINE0]\nComp0=0\nNb0=0\nComp1=10\nNb1=0\nComp2=5\nNb2=0\n",
        Comments::Inline,
    );
    let eq = BoatEquipment::from_ini(&basic, &zones, 0);
    assert_eq!(eq.outer_present, [true, false, true]);
    assert_eq!(eq.outer[0].hit_points, 330.0);
    // Flak guns that are children of another zone (the XXI's `FlakXXI`) take it.
    let zones = Ini::parse_str(
        "[Zones List]\n44=Flak\n116=FlakXXI\n120=FlakGunXXI\n[Flak]\nHitPoints=160\n\
             [FlakXXI]\nHitPoints=200\nArmor Level=-1\n[FlakGunXXI]\nHitPoints=30\nFather=116\n",
        Comments::Inline,
    );
    let basic = Ini::parse_str(
        "[SUBMARINE3]\nComp0=10\nNb0=1\nSubs00=FlakGun1\nFlakGun1=26\n120=26\n",
        Comments::Inline,
    );
    let eq = BoatEquipment::from_ini(&basic, &zones, 3);
    assert_eq!(eq.items[0].zone, Some(120));
    let flak = eq.outer[2];
    assert_eq!(
        (flak.zone, flak.hit_points, flak.armour),
        (116, 200.0, None)
    );
}
