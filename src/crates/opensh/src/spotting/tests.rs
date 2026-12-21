use super::*;
use opensh_sim::Tick;

#[test]
fn later_dialogs_keep_compression_under_the_rule() {
    let rule = Some(crate::profile::DialogRule {
        later_cap: 128,
        reset_seconds: 6 * 3600,
    });
    let mut s = Spotting::default();
    assert_eq!(s.dialog_cap(SpottedKind::Merchant, 0.0, None), 1);
    assert_eq!(s.dialog_cap(SpottedKind::Merchant, 0.0, rule), 1);
    assert_eq!(s.dialog_cap(SpottedKind::Warship, 600.0, rule), 128);
    assert_eq!(s.dialog_cap(SpottedKind::Aircraft, 700.0, rule), 1);
    assert_eq!(s.dialog_cap(SpottedKind::Warship, 7.0 * 3600.0, rule), 1);
}

/// Unit 0 the player (Axis); 1 an Allied merchant, 2 an Allied warship, 3 a neutral
/// merchant, 4 an Allied aircraft, 5 an Allied ground unit, 6 another Allied merchant.
/// Each is its number × 1000 m off.
fn unit(id: UnitId) -> Option<Seen> {
    let (side, kind) = match id.0 {
        1 | 6 => (Side::Allies, SpottedKind::Merchant),
        2 => (Side::Allies, SpottedKind::Warship),
        3 => (Side::Neutral, SpottedKind::Merchant),
        4 => (Side::Allies, SpottedKind::Aircraft),
        5 => (Side::Allies, SpottedKind::GroundUnit),
        _ => return None,
    };
    Some(Seen {
        side,
        kind,
        distance: f64::from(id.0) * 1000.0,
    })
}

const BOTH: GunGate = GunGate {
    deck: true,
    flak: true,
};

fn react(s: &mut Spotting, gate: GunGate, events: &[SimEvent]) -> Vec<Reaction> {
    react_holding(s, gate, &[], events)
}

/// [`react`] with the lookouts already holding `held`.
fn react_holding(
    s: &mut Spotting,
    gate: GunGate,
    held: &[u32],
    events: &[SimEvent],
) -> Vec<Reaction> {
    let held: Vec<UnitId> = held.iter().map(|&u| UnitId(u)).collect();
    s.react(UnitId(0), Side::Axis, events, gate, &held, unit)
}

fn ev(kind: SimEventKind) -> SimEvent {
    SimEvent {
        tick: Tick(1),
        kind,
    }
}

fn gained(observer: u32, target: u32) -> SimEvent {
    ev(SimEventKind::ContactGained {
        observer: UnitId(observer),
        target: UnitId(target),
    })
}

fn lost(observer: u32, target: u32) -> SimEvent {
    ev(SimEventKind::ContactLost {
        observer: UnitId(observer),
        target: UnitId(target),
    })
}

fn ask(unit: u32, kind: SpottedKind) -> Reaction {
    Reaction::Ask {
        unit: UnitId(unit),
        kind,
        ticked: false,
    }
}

fn ask_ticked(unit: u32, kind: SpottedKind) -> Reaction {
    Reaction::Ask {
        unit: UnitId(unit),
        kind,
        ticked: true,
    }
}

fn act(unit: u32, kind: SpottedKind, choice: SpottingChoice) -> Reaction {
    Reaction::Act {
        unit: UnitId(unit),
        kind,
        choice,
    }
}

fn answer(kind: SpottedKind, choice: SpottingChoice, set_default: bool) -> SpottingAnswer {
    SpottingAnswer {
        kind,
        choice,
        set_default,
    }
}

#[test]
fn one_box_at_a_time_for_hostiles_seen_by_the_player() {
    let mut s = Spotting::default();
    let r = react(
        &mut s,
        BOTH,
        &[
            gained(2, 0),
            gained(0, 3),
            gained(0, 5),
            gained(0, 1),
            gained(0, 4),
        ],
    );
    assert_eq!(
        r,
        vec![ask(1, SpottedKind::Merchant)],
        "one box; no neutral or ground"
    );
    assert_eq!(s.open(), Some((UnitId(1), SpottedKind::Merchant)));
    let a = answer(SpottedKind::Merchant, SpottingChoice::Maintain, false);
    assert_eq!(s.answer(&a), Some(UnitId(1)));
    assert!(s.take_changed().is_none(), "nothing saved");
    // Sighted anew after the answer: asked again (observed: the box came back).
    assert_eq!(
        react(&mut s, BOTH, &[lost(0, 1), gained(0, 1)]),
        vec![ask(1, SpottedKind::Merchant)],
    );
    s.answer(&a);
    // The aircraft seen while the first box was open waited for its answer.
    assert_eq!(
        react(&mut s, BOTH, &[]),
        vec![ask(4, SpottedKind::Aircraft)]
    );
    assert!(react(&mut s, BOTH, &[]).is_empty(), "asked once");
}

#[test]
fn one_box_per_kind_in_sight() {
    let mut s = Spotting::default();
    let merchant = answer(SpottedKind::Merchant, SpottingChoice::Maintain, false);
    // Of two merchants seen together the nearer; the warship first.
    let r = react_holding(
        &mut s,
        BOTH,
        &[1, 2, 6],
        &[gained(0, 6), gained(0, 1), gained(0, 2)],
    );
    assert_eq!(r, vec![ask(2, SpottedKind::Warship)]);
    s.answer(&answer(
        SpottedKind::Warship,
        SpottingChoice::Maintain,
        false,
    ));
    assert_eq!(
        react_holding(&mut s, BOTH, &[1, 2, 6], &[]),
        vec![ask(1, SpottedKind::Merchant)]
    );
    s.answer(&merchant);
    // Another merchant while one is in sight: no box. The neutral one does not count.
    assert!(react_holding(&mut s, BOTH, &[1, 6], &[gained(0, 6)]).is_empty());
    assert_eq!(
        react_holding(&mut s, BOTH, &[3, 6], &[gained(0, 6)]),
        vec![ask(6, SpottedKind::Merchant)]
    );
    s.answer(&merchant);
    // One that waits and is lost before the answer is not asked about.
    react(&mut s, BOTH, &[gained(0, 2), gained(0, 1)]);
    react(&mut s, BOTH, &[lost(0, 1)]);
    s.answer(&answer(
        SpottedKind::Warship,
        SpottingChoice::Maintain,
        false,
    ));
    assert!(react(&mut s, BOTH, &[]).is_empty());
}

#[test]
fn an_academy_course_never_asks() {
    let mut s = Spotting::default().silent();
    assert!(react(&mut s, BOTH, &[gained(0, 1), gained(0, 2)]).is_empty());
    assert_eq!(s.open(), None);
}

#[test]
fn no_box_without_a_gun_that_could_fight() {
    let mut s = Spotting::default();
    let deck = GunGate {
        deck: true,
        flak: false,
    };
    assert!(react(&mut s, deck, &[gained(0, 4)]).is_empty(), "no flak");
    let flak = GunGate {
        deck: false,
        flak: true,
    };
    assert!(react(&mut s, flak, &[gained(0, 1), gained(0, 2)]).is_empty());
    // Not marked asked: once the gun can fight, the next sighting asks.
    assert_eq!(
        react(&mut s, BOTH, &[gained(0, 2)]),
        vec![ask(2, SpottedKind::Warship)]
    );
    assert!(!BOTH.allows(SpottedKind::GroundUnit));
}

#[test]
fn lost_contact_closes_the_box_quietly() {
    let mut s = Spotting::default();
    react(&mut s, BOTH, &[gained(0, 1)]);
    assert!(react(&mut s, BOTH, &[lost(0, 2), lost(2, 1)]).is_empty());
    assert_eq!(react(&mut s, BOTH, &[lost(0, 1)]), vec![Reaction::Close]);
    assert_eq!(s.open(), None);
    assert_eq!(
        s.answer(&answer(SpottedKind::Merchant, SpottingChoice::Dive, true)),
        None
    );
    assert!(s.take_changed().is_none());
    // A contact gone from the snapshot (sunk) closes too.
    react(&mut s, BOTH, &[gained(0, 6)]);
    let r = s.react(UnitId(0), Side::Axis, &[], BOTH, &[], |id| {
        (id.0 != 6).then(|| unit(id)).flatten()
    });
    assert_eq!(r, vec![Reaction::Close]);
}

#[test]
fn defaults_per_kind_set_cleared_and_reset() {
    let mut s = Spotting::default();
    react(&mut s, BOTH, &[gained(0, 2)]);
    let a = answer(SpottedKind::Warship, SpottingChoice::Dive, true);
    assert_eq!(s.answer(&a), Some(UnitId(2)));
    let d = s.take_changed().expect("saved");
    assert_eq!(d.get(SpottedKind::Warship), Some(SpottingChoice::Dive));
    assert_eq!(d.get(SpottedKind::Merchant), None, "per kind");
    // The tick does not stop the box (observed): the saved answer is given at once and
    // the box still asks, ticked.
    assert_eq!(
        react(&mut s, BOTH, &[gained(0, 2)]),
        vec![
            act(2, SpottedKind::Warship, SpottingChoice::Dive),
            ask_ticked(2, SpottedKind::Warship)
        ]
    );
    let mut s2 = Spotting::new(d);
    // While a box is open the saved answer waits with its kind's box.
    assert_eq!(
        react(&mut s2, BOTH, &[gained(0, 1)]),
        vec![ask(1, SpottedKind::Merchant)]
    );
    assert!(react(&mut s2, BOTH, &[gained(0, 2)]).is_empty());
    // Answering unticked clears the kind's saved answer (here: none was saved).
    s2.answer(&answer(
        SpottedKind::Merchant,
        SpottingChoice::Engage,
        false,
    ));
    assert!(s2.take_changed().is_none());
    // Ticked with Maintain: saved, the box still comes back.
    let mut s3 = Spotting::new(d);
    react(&mut s3, BOTH, &[gained(0, 1)]);
    s3.answer(&answer(
        SpottedKind::Merchant,
        SpottingChoice::Maintain,
        true,
    ));
    let d3 = s3.take_changed().expect("saved");
    assert_eq!(
        d3.get(SpottedKind::Merchant),
        Some(SpottingChoice::Maintain)
    );
    assert_eq!(
        react(&mut s3, BOTH, &[gained(0, 6)]),
        vec![
            act(6, SpottedKind::Merchant, SpottingChoice::Maintain),
            ask_ticked(6, SpottedKind::Merchant)
        ]
    );
    // Unticked on a kind with a saved answer clears it.
    let mut s4 = Spotting::new(d3);
    s4.set_defaults(d3);
    s4.open = Some((UnitId(6), SpottedKind::Merchant));
    s4.answer(&answer(SpottedKind::Merchant, SpottingChoice::Dive, false));
    let d4 = s4.take_changed().expect("cleared");
    assert_eq!(d4.get(SpottedKind::Merchant), None);
    assert_eq!(d4.get(SpottedKind::Warship), Some(SpottingChoice::Dive));
    // Reset: every kind asks again.
    s4.set_defaults(SpottingDefaults::default());
    assert!(s4.take_changed().is_none());
    assert_eq!(
        react(&mut s4, BOTH, &[gained(0, 2)]),
        vec![ask(2, SpottedKind::Warship)]
    );
}

#[test]
fn engage_mans_the_kinds_gun_on_the_contact() {
    let c = engage_commands(SpottedKind::Aircraft, UnitId(4));
    assert_eq!(
        c[0],
        GunCommand::Man {
            station: GunStation::Flak,
            manned: true
        }
    );
    assert_eq!(
        c[1],
        GunCommand::Target {
            station: GunStation::Flak,
            target: Some(UnitId(4))
        }
    );
    assert!(matches!(
        engage_commands(SpottedKind::Merchant, UnitId(1))[2],
        GunCommand::Mode {
            station: GunStation::Deck,
            mode: FireMode::FireAtWill
        }
    ));
    assert!(engage_commands(SpottedKind::GroundUnit, UnitId(5)).is_empty());
}

fn item(name: &str, status: SystemStatus) -> EquipmentView {
    EquipmentView {
        slot: 0,
        name: name.into(),
        name_string: 0,
        location: opensh_sim::crew::Compartment::DeckGun,
        health: 1.0,
        status,
        system: None,
        repair_time: None,
    }
}

#[test]
fn no_gun_prompt_while_dived() {
    use opensh_sim::guns::StationView;
    use opensh_sim::physics::Depths;
    use opensh_sim::snapshot::PlayerView;
    let station = |station| StationView {
        station,
        guns: vec!["gun".into()],
        manned: false,
        ready: false,
        mode: FireMode::Hold,
        target: None,
        ammo: None,
        range: None,
        engage: None,
        aim: Default::default(),
        air: Default::default(),
        rounds: Vec::new(),
        firing: false,
        clip: 0,
        loaded: 0.0,
        mounts: Vec::new(),
    };
    let combat = CombatView {
        stations: vec![station(GunStation::Deck), station(GunStation::Flak)],
        ..CombatView::default()
    };
    let depths = Depths::default();
    let at = |keel: f64| Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(0),
        units: Vec::new(),
        player: Some(PlayerView {
            keel_depth: keel,
            depths,
            ..PlayerView::default()
        }),
        contacts: Vec::new(),
        depth_charges: Vec::new(),
        weather: None,
        sea_scale: Default::default(),
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
    };
    assert_eq!(GunGate::of(&at(depths.keel), &combat), BOTH);
    assert_eq!(
        GunGate::of(&at(depths.periscope), &combat),
        GunGate::default()
    );
}

#[test]
fn wrecked_guns_do_not_count() {
    use SystemStatus::*;
    assert!(working(&[], "deckgun", 1), "no damage model");
    assert!(working(&[item("DeckGun", Damaged)], "deckgun", 1));
    assert!(!working(&[item("DeckGun", Destroyed)], "deckgun", 1));
    assert!(!working(&[item("DeckGun", NotWorking)], "deckgun", 1));
    let flak = [
        item("FlakGun1", Destroyed),
        item("FlakGun2", Functional),
        item("FlakGun3", Functional),
    ];
    assert!(!working(&flak, "flakgun", 1), "the one fitted is wrecked");
    assert!(working(&flak, "flakgun", 2), "one of two still works");
}
