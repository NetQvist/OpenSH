use super::*;

#[test]
fn stock_tankers_refill_everything_but_repair_in_any_weather() {
    let rules = ResupplyRules::default();
    let mut s = ResupplyState::new(5);
    let t = CampaignTime::from_codes(19420601, 1200).unwrap();
    assert_eq!(s.tanker_check(&rules, t, 20.0, 3, "SSTypeIIB"), Ok(()));
    let got = s.take_tanker(&rules, t);
    assert_eq!(
        got,
        TankerSupply {
            torpedoes: None,
            repair: 0.0,
            fuel: 1.0,
            ammunition: true
        }
    );
    assert_eq!(
        s.tanker_check(&rules, t.plus_minutes(60.0), 0.0, 0, "SSTypeVIIC"),
        Ok(())
    );
    assert_eq!(
        (DockKind::Tanker.range_m(), rules.max_speed_kn),
        (300.0, 2.0)
    );
}

#[test]
fn a_supply_takes_its_time_and_is_interrupted() {
    let mut s = ResupplyState::new(1);
    let t = CampaignTime::from_codes(19420601, 1200).unwrap();
    assert_eq!(
        s.operation_step(Some("UT-1"), false, t),
        OperationStep::Idle
    );
    s.docked_at = Some("UT-1".into());
    s.start_operation("UT-1", t);
    assert_eq!(
        s.operation_step(Some("UT-1"), false, t.plus_minutes(10.0)),
        OperationStep::Going
    );
    assert_eq!(
        s.operation_step(Some("UT-1"), false, t.plus_minutes(SUPPLY_MINUTES as f64)),
        OperationStep::Completed("UT-1".into())
    );
    s.start_operation("UT-1", t);
    assert_eq!(
        s.operation_step(None, false, t.plus_minutes(5.0)),
        OperationStep::Interrupted
    );
    assert!(s.docked_at.is_none());
    s.start_operation("UT-1", t);
    assert_eq!(
        s.operation_step(Some("UT-1"), true, t.plus_minutes(5.0)),
        OperationStep::Interrupted,
        "an enemy breaks it off"
    );
    assert!(s.ask_beside(Some("UT-1"), false));
    assert!(!s.ask_beside(Some("UT-1"), false), "once");
    assert!(!s.ask_beside(None, false));
    assert!(s.ask_beside(Some("UT-1"), false));
}

#[test]
fn tanker_rules() {
    let rules = ResupplyRules::pack();
    let mut s = ResupplyState::new(5);
    let t = CampaignTime::from_codes(19420601, 1200).unwrap();
    assert_eq!(s.tanker_check(&rules, t, 4.0, 0, "SSTypeVIIC"), Ok(()));
    assert_eq!(
        s.tanker_check(&rules, t, 11.0, 0, "SSTypeVIIC"),
        Err(DockRefusal::Weather)
    );
    assert_eq!(
        s.tanker_check(&rules, t, 10.5, 0, "SSTypeVIIC"),
        Err(DockRefusal::Weather)
    );
    assert_eq!(
        s.tanker_check(&rules, t, 2.0, 3, "SSTypeVIIC"),
        Err(DockRefusal::Weather),
        "heavy fog"
    );
    assert_eq!(s.tanker_check(&rules, t, 10.0, 2, "SSTypeVIIC"), Ok(()));
    assert_eq!(
        s.tanker_check(&rules, t, 0.0, 0, "SSTypeIIB"),
        Err(DockRefusal::BoatType)
    );
    assert_eq!(
        s.tanker_check(&rules, t, 0.0, 0, "SSTypeXXI"),
        Err(DockRefusal::BoatType)
    );
    assert_eq!(s.tanker_check(&rules, t, 0.0, 0, "SSTypeXXIII"), Ok(()));
    assert_eq!(s.tanker_check(&rules, t, 0.0, 0, "SSTypeIXC"), Ok(()));
    let got = s.take_tanker(&rules, t);
    assert!((1..=4).contains(&got.torpedoes.unwrap()));
    assert_eq!((got.repair, got.fuel), (0.25, 0.30));
    let later = t.plus_minutes(13.0 * 24.0 * 60.0);
    assert_eq!(
        s.tanker_check(&rules, later, 0.0, 0, "SSTypeVIIC"),
        Err(DockRefusal::Repeated)
    );
    assert_eq!(
        s.tanker_check(&rules, t.plus_minutes(14.0 * 1440.0), 0.0, 0, "SSTypeVIIC"),
        Ok(())
    );
    // The torpedoes over many supplies cover 1..=4.
    let mut seen = [false; 5];
    for k in 0..64 {
        seen[s
            .take_tanker(&rules, t.plus_minutes(k as f64))
            .torpedoes
            .unwrap() as usize] = true;
    }
    assert_eq!(seen, [false, true, true, true, true]);
    assert!(is_tanker("Resupply Uboat") && is_tanker("sstypexiv") && !is_tanker("SSTypeVIIC"));
}

#[test]
fn the_prompt_comes_after_a_minute_beside_and_once() {
    let mut s = ResupplyState::new(1);
    let t = CampaignTime::from_codes(19420601, 1200).unwrap();
    assert!(!s.beside(Some("UT-461"), t));
    assert!(
        !s.beside(Some("U-461"), t),
        "another point starts the wait again"
    );
    assert!(!s.beside(Some("UT-461"), t));
    assert!(s.beside(Some("UT-461"), t.plus_minutes(1.0)));
    s.docked_at = Some("UT-461".into());
    assert!(!s.beside(Some("UT-461"), t.plus_minutes(5.0)));
    assert!(!s.beside(None, t.plus_minutes(6.0)));
    assert!(s.docked_at.is_none() && s.alongside.is_none());
}

#[test]
fn texts_use_the_data_or_ours() {
    let texts = WorldTexts::from_table(opensh_formats::menu::StringTable::parse(
        b"[STRINGS]\n151=Alongside %s\n575=Go on\n576=Home\n4830=Supplied, %s torpedoes\n",
    ));
    assert_eq!(
        dock_prompt(&texts, "Cadiz"),
        "Alongside Cadiz (Go on / Home)"
    );
    let s = TankerSupply {
        torpedoes: Some(3),
        repair: 0.25,
        fuel: 0.3,
        ammunition: false,
    };
    assert_eq!(s.text(&texts, 2), "Supplied, 2 torpedoes");
    assert_eq!(DockRefusal::Repeated.text(&texts), "#4832");
}
