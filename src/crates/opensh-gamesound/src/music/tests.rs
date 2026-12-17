use super::*;
use glam::DVec3;
use opensh_sim::Tick;
use opensh_sim::mission::script::MissionStatus;
use opensh_sim::snapshot::{PlayerView, UnitView};

fn unit(id: u32, kind: UnitKind, side: Side, category: ShipCategory) -> UnitView {
    UnitView {
        id: UnitId(id),
        kind,
        side,
        category,
        alive: true,
        ..UnitView::default()
    }
}

fn snap() -> Snapshot {
    Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        units: vec![
            unit(0, UnitKind::Submarine, Side::Axis, ShipCategory::Submarine),
            unit(1, UnitKind::Ship, Side::Allies, ShipCategory::Warship),
            unit(2, UnitKind::Ship, Side::Allies, ShipCategory::Merchant),
        ],
        player: Some(PlayerView {
            id: UnitId(0),
            ..PlayerView::default()
        }),
        tick: Tick(0),
        contacts: Vec::new(),
        depth_charges: Vec::new(),
        weather: None,
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
        sea_scale: Default::default(),
    }
}

fn at(seconds: f64, kind: SimEventKind) -> SimEvent {
    SimEvent {
        tick: Tick((seconds * f64::from(opensh_sim::TICKS_PER_SECOND)) as u64),
        kind,
    }
}

fn player(s: &mut Snapshot) -> &mut PlayerView {
    s.player.as_mut().unwrap()
}

#[test]
fn back_in_harbour_is_normal() {
    let mut s = snap();
    let mut d = MusicDirector::default();
    player(&mut s).fittings.in_harbour = true;
    assert_eq!(d.situation(&s, 0.0), Situation::Begin, "the patrol's start");
    player(&mut s).fittings.in_harbour = false;
    assert_eq!(d.situation(&s, 10.0), Situation::Normal);
    player(&mut s).fittings.in_harbour = true;
    assert_eq!(d.situation(&s, 5000.0), Situation::Normal, "home again");
    // A threat in port still comes first.
    player(&mut s).detection_time = Some(0.0);
    assert_eq!(d.situation(&s, 5010.0), Situation::Tension);
}

#[test]
fn mission_accomplished_is_victory_and_failed_is_defeat() {
    let s = snap();
    let done = |status| SimEventKind::MissionStatusChanged { status };
    let mut d = MusicDirector::new(20.0);
    d.on_events(&[at(200.0, done(MissionStatus::Accomplished))], &s);
    assert_eq!(d.situation(&s, 201.0), Situation::Victory);
    let mut d = MusicDirector::new(20.0);
    d.on_events(&[at(100.0, done(MissionStatus::Failed))], &s);
    assert_eq!(d.situation(&s, 101.0), Situation::Defeat);
}

#[test]
fn leaving_from_the_menu_is_victory_with_the_goals_met_else_defeat() {
    let s = snap();
    let mut d = MusicDirector::default();
    d.left_from_menu(true, false);
    assert_eq!(d.situation(&s, 1.0), Situation::Victory);
    let mut d = MusicDirector::default();
    d.left_from_menu(false, false);
    assert_eq!(d.situation(&s, 1.0), Situation::Defeat);
    // A career patrol left from the menu ends the normal way.
    let mut d = MusicDirector::default();
    d.left_from_menu(false, true);
    assert_eq!(d.situation(&s, 1.0), Situation::Victory);
}

#[test]
fn the_set_is_kept_between_two_checks() {
    let mut s = snap();
    let mut d = MusicDirector::default();
    assert_eq!(d.situation(&s, 0.0), Situation::Normal);
    player(&mut s).detection_time = Some(0.0);
    assert_eq!(d.situation(&s, 5.0), Situation::Normal, "not judged yet");
    assert_eq!(d.situation(&s, 10.0), Situation::Tension);
}

#[test]
fn detected_is_tension_and_deep_is_high_tension() {
    let mut s = snap();
    let mut d = MusicDirector::default();
    player(&mut s).detection_time = Some(0.0);
    player(&mut s).keel_depth = 12.0;
    assert_eq!(d.situation(&s, 10.0), Situation::Tension);
    player(&mut s).keel_depth = TENSION_DEPTH + 5.0;
    assert_eq!(d.situation(&s, 20.0), Situation::HighTension);
    player(&mut s).keel_depth = 12.0;
    assert_eq!(d.situation(&s, 30.0), Situation::Tension);
    // Lost: back to the patrol music at the next check.
    player(&mut s).detection_time = Some(300.0);
    assert_eq!(d.situation(&s, 40.0), Situation::Normal);
}

#[test]
fn fire_at_the_boat_is_battle_on_the_surface_and_tension_below() {
    let mut s = snap();
    let mut d = MusicDirector::default();
    let shot = |t| {
        at(
            t,
            SimEventKind::GunFired {
                unit: UnitId(1),
                mount: 0,
                position: DVec3::ZERO,
                target: Some(UnitId(0)),
                time: 1.0,
            },
        )
    };
    // Fire at the boat without an enemy holding it: no attack.
    d.on_events(&[shot(1.0)], &s);
    assert_eq!(d.situation(&s, 10.0), Situation::Normal);
    player(&mut s).detection_time = Some(0.0);
    player(&mut s).surfaced = true;
    d.on_events(&[shot(11.0)], &s);
    assert_eq!(d.situation(&s, 20.0), Situation::Battle);
    // Nothing fired in the next interval: hunted only, a surfaced boat gets tension.
    assert_eq!(d.situation(&s, 30.0), Situation::Tension);
    // Submerged and fired at: the tension sets by depth.
    player(&mut s).surfaced = false;
    player(&mut s).keel_depth = 40.0;
    d.on_events(&[shot(31.0)], &s);
    assert_eq!(d.situation(&s, 40.0), Situation::HighTension);
    // Fire at another target does not count.
    let mut other = shot(41.0);
    if let SimEventKind::GunFired { target, .. } = &mut other.kind {
        *target = Some(UnitId(2));
    }
    player(&mut s).detection_time = None;
    d.on_events(&[other], &s);
    assert_eq!(d.situation(&s, 50.0), Situation::Normal);
}

#[test]
fn charges_in_the_water_and_torpedoes() {
    let mut s = snap();
    let mut d = MusicDirector::default();
    s.depth_charges.push(opensh_sim::asw::DepthChargeView {
        position: DVec3::new(0.0, -30.0, 300.0),
        fall_speed: 3.0,
        contact: false,
        name: String::new(),
    });
    player(&mut s).surfaced = false;
    player(&mut s).keel_depth = 40.0;
    assert_eq!(d.situation(&s, 10.0), Situation::HighTension);
    player(&mut s).keel_depth = 10.0;
    assert_eq!(d.situation(&s, 20.0), Situation::Tension);
    // On the surface the same charges mean battle.
    player(&mut s).surfaced = true;
    assert_eq!(d.situation(&s, 30.0), Situation::Battle);
    player(&mut s).surfaced = false;
    // A far pattern does not count.
    s.depth_charges[0].position.z = 9000.0;
    assert_eq!(d.situation(&s, 40.0), Situation::Normal);
}

#[test]
fn a_torpedo_run_then_a_miss_holds_battle_one_more_check() {
    let mut s = snap();
    let mut torpedo = unit(3, UnitKind::Torpedo, Side::Axis, ShipCategory::Other);
    torpedo.launcher = Some(UnitId(0));
    s.units.push(torpedo);
    let mut d = MusicDirector::default();
    player(&mut s).detection_time = Some(0.0);
    assert_eq!(d.situation(&s, 10.0), Situation::Battle, "a torpedo runs");
    assert_eq!(d.situation(&s, 20.0), Situation::Battle, "still running");
    // The run ends without a sinking: the failed attack, then one more check of battle.
    s.units[3].alive = false;
    assert_eq!(d.situation(&s, 30.0), Situation::Battle);
    assert_eq!(d.situation(&s, 40.0), Situation::Battle);
    assert_eq!(d.situation(&s, 50.0), Situation::Tension);
}

#[test]
fn a_sinking_the_player_caused_is_joy_first_and_defeat_sticks() {
    let mut s = snap();
    let mut torpedo = unit(3, UnitKind::Torpedo, Side::Axis, ShipCategory::Other);
    torpedo.launcher = Some(UnitId(0));
    torpedo.alive = false;
    s.units.push(torpedo);
    let mut d = MusicDirector::new(20.0);
    d.situation(&s, 0.0);
    // Unit 1 sinks without a hit by the player: no joy.
    d.on_events(&[at(100.0, SimEventKind::Sunk { unit: UnitId(1) })], &s);
    assert_ne!(d.situation(&s, 101.0), Situation::Joy);
    d.on_events(
        &[
            at(
                300.0,
                SimEventKind::TorpedoHit {
                    torpedo: UnitId(3),
                    target: UnitId(2),
                    position: DVec3::ZERO,
                },
            ),
            at(400.0, SimEventKind::Sunk { unit: UnitId(2) }),
        ],
        &s,
    );
    assert_eq!(d.situation(&s, 410.0), Situation::Joy);
    assert_eq!(d.situation(&s, 420.0), Situation::Normal);
    d.on_events(&[at(1000.0, SimEventKind::Sunk { unit: UnitId(0) })], &s);
    assert_eq!(d.situation(&s, 1001.0), Situation::Defeat);
    assert_eq!(d.situation(&s, 9000.0), Situation::Defeat);
}

#[test]
fn warship_contact_is_tension() {
    let mut s = snap();
    let mut d = MusicDirector::default();
    s.contacts.push(opensh_sim::sensors::ContactView {
        target: UnitId(2),
        bearing: 0.0,
        range: 3000.0,
    });
    // A merchant in contact: no tension.
    assert_eq!(d.situation(&s, 500.0), Situation::Normal);
    s.contacts[0].target = UnitId(1);
    assert_eq!(d.situation(&s, 510.0), Situation::Tension);
}
