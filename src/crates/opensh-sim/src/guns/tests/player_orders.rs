//! The player's fire modes over ordered targets and land sites, and orders whose target is
//! gone.

use super::*;
use crate::land::{LandSite, SiteKind};

const DECK: GunStation = GunStation::Deck;

/// [`player_scene`] with the merchant `north` m off and a second enemy ship 3 km north, both
/// held by the boat's sensors, the deck gun ordered onto the merchant. Returns (state, boat,
/// merchant, second).
fn ordered_scene(north: f64) -> (SimState, UnitId, UnitId, UnitId) {
    let (mut state, boat, ship) = player_scene(north);
    let second = add_ship(&mut state, 102, Side::Allies, on_bearing(0.0, 3000.0));
    state.sensors.force_hold(boat, ship);
    state.sensors.force_hold(boat, second);
    target(&mut state, boat, Some(ship));
    (state, boat, ship, second)
}

fn target(state: &mut SimState, boat: UnitId, target: Option<UnitId>) {
    let station = DECK;
    order(state, boat, GunCommand::Target { station, target });
}

fn mode(state: &mut SimState, boat: UnitId, mode: FireMode) {
    let station = DECK;
    order(state, boat, GunCommand::Mode { station, mode });
}

/// What the deck gun is laid on after a tick's look at its orders: a unit or a land site.
fn pick(state: &mut SimState, boat: UnitId) -> (Option<UnitId>, Option<u32>) {
    drop_gone_targets(state, boat);
    let m = state.guns.mounts(boat)[0].clone();
    let unit = choose_target(state, boat, &m);
    let site = unit.is_none().then(|| choose_site(state, boat, &m));
    (unit, site.flatten())
}

/// A battery of `side` at `at`; returns its index.
fn battery(state: &mut SimState, side: Side, at: DVec3) -> u32 {
    state.land.sites.push(LandSite {
        kind: SiteKind::Battery,
        side,
        position: at,
        active: true,
        ..LandSite::default()
    });
    state.land.sites.len() as u32 - 1
}

#[test]
fn hold_fire_silences_a_gun_with_an_ordered_target() {
    let (mut state, boat, ship) = world(0.0);
    let mut events = Vec::new();
    man_and_fire(&mut state, boat, ship, &mut events);
    hold(&mut state, boat, 0.0, 15.0, &mut events);
    assert!(fired(&events) > 0, "at will the ordered target is fired at");
    for station in [GunStation::Deck, GunStation::Flak] {
        let mode = FireMode::Hold;
        order(&mut state, boat, GunCommand::Mode { station, mode });
    }
    events.clear();
    hold(&mut state, boat, 0.0, 40.0, &mut events);
    assert_eq!(fired(&events), 0, "holding fire");
    assert!(state.units[ship.index()].alive, "she is still there");
    assert_eq!(state.guns.rows[boat.index()].ordered[0], Some(ship));
    mode(&mut state, boat, FireMode::FireAtWill);
    hold(&mut state, boat, 0.0, 40.0, &mut events);
    assert!(fired(&events) > 0, "at will again, on the target ordered");
}

#[test]
fn fire_at_will_goes_on_when_the_ordered_target_is_gone() {
    // Ordered onto the farther ship: she is engaged, not the nearer.
    let (mut state, boat, ship, second) = ordered_scene(5000.0);
    assert_eq!(pick(&mut state, boat), (Some(ship), None));
    // Beyond the ordered engagement range the order stands and holds the fire.
    let (station, range) = (DECK, Some(DECK_ENGAGE_RANGES[0]));
    order(&mut state, boat, GunCommand::Engage { station, range });
    assert_eq!(pick(&mut state, boat), (None, None));
    assert_eq!(state.guns.rows[boat.index()].ordered[0], Some(ship));
    let range = None;
    order(&mut state, boat, GunCommand::Engage { station, range });
    // Sunk.
    state.units[ship.index()].alive = false;
    assert_eq!(pick(&mut state, boat), (Some(second), None));
    assert_eq!(state.guns.rows[boat.index()].ordered[0], None);
    // Beyond the crew's selection range (the data's).
    let (mut state, boat, ship, second) = ordered_scene(5000.0);
    let out = state.guns.crew.deck_selection + 100.0;
    state.bodies[ship.index()].position = on_bearing(0.0, out);
    assert_eq!(pick(&mut state, boat), (Some(second), None));
}

#[test]
fn an_ordered_target_only_in_plain_sight_stands_until_the_haze_hides_her() {
    let (mut state, boat, ship) = player_scene(5000.0);
    let second = add_ship(&mut state, 102, Side::Allies, on_bearing(0.0, 3000.0));
    state.sensors.force_hold(boat, second);
    target(&mut state, boat, Some(ship));
    assert!(!state.sensors.holds(boat, ship));
    assert_eq!(pick(&mut state, boat), (Some(ship), None));
    state.realism.realistic_sensors = true;
    state.sensors.environment.visibility = 4000.0;
    assert_eq!(pick(&mut state, boat), (Some(second), None));
    assert_eq!(state.guns.rows[boat.index()].ordered[0], None);
}

#[test]
fn a_target_outside_the_arc_never_keeps_the_gun_from_the_next() {
    let (mut state, boat, ship, second) = ordered_scene(5000.0);
    // The gun bears from the port to the starboard beam over the bow.
    let mut gun = GunParams::stand_in_deck_gun();
    gun.traverse = (270.0, 90.0);
    state.guns.set_mounts(boat, vec![Arc::new(gun)]);
    // The ordered ship goes round astern: dropped, the one ahead is next.
    state.bodies[ship.index()].position = on_bearing(180.0, 1500.0);
    assert_eq!(pick(&mut state, boat), (Some(second), None));
    assert_eq!(state.guns.rows[boat.index()].ordered[0], None);
    // At will too: the nearer enemy astern is passed over.
    assert_eq!(pick(&mut state, boat), (Some(second), None));
    // Neither a neutral nor a friend is ever taken in her place.
    state.units[second.index()].alive = false;
    for side in [Side::Neutral, Side::Axis] {
        let other = add_ship(&mut state, 102, side, on_bearing(10.0, 1000.0));
        state.sensors.force_hold(boat, other);
        assert_eq!(pick(&mut state, boat), (None, None), "{side:?}");
    }
}

#[test]
fn an_ordered_land_site_waits_for_fire_at_will_and_yields_while_out_of_reach() {
    let (mut state, boat, ship, second) = ordered_scene(5000.0);
    let near = battery(&mut state, Side::Allies, on_bearing(20.0, 2000.0));
    let ordered = battery(&mut state, Side::Allies, on_bearing(40.0, 4000.0));
    let (station, site) = (DECK, Some(ordered));
    order(&mut state, boat, GunCommand::TargetSite { station, site });
    // In reach it comes before the ships and the nearer battery, but not while holding.
    assert_eq!(pick(&mut state, boat), (None, Some(ordered)));
    mode(&mut state, boat, FireMode::Hold);
    assert_eq!(pick(&mut state, boat), (None, None));
    mode(&mut state, boat, FireMode::FireAtWill);
    // Too far off it stays ordered and the gun fires at will meanwhile.
    state.land.sites[ordered as usize].position = on_bearing(40.0, 60_000.0);
    assert_eq!(pick(&mut state, boat), (Some(second), None));
    assert_eq!(state.guns.rows[boat.index()].site[0], Some(ordered));
    state.units[ship.index()].alive = false;
    state.units[second.index()].alive = false;
    assert_eq!(pick(&mut state, boat), (None, Some(near)));
    // Destroyed: the order is dropped.
    state.land.sites[ordered as usize].destroyed = true;
    assert_eq!(pick(&mut state, boat), (None, Some(near)));
    assert_eq!(state.guns.rows[boat.index()].site[0], None);
}

#[test]
fn stepping_through_the_round_kinds_costs_one_reload_cycle() {
    use AmmoKind::{AntiAircraft, ArmourPiercing, HighExplosive};
    let mut m = Mount::new(Arc::new(GunParams::stand_in_deck_gun()));
    m.loaded_kind = Some(ArmourPiercing);
    m.cooldown = 1.5;
    let cycle = m.reload_cycle();
    m.change_ammo(HighExplosive);
    assert_eq!(m.cooldown, 1.5 + cycle, "the wait running, then one cycle");
    for kind in [AntiAircraft, ArmourPiercing, HighExplosive] {
        m.change_ammo(kind);
        assert_eq!(m.cooldown, 1.5 + cycle, "{kind:?}: no further cycle");
    }
    // Part way through, another change starts the cycle again, no more.
    for t in 0..60 {
        m.count_down(DT, Tick(t));
    }
    m.change_ammo(ArmourPiercing);
    assert_eq!(m.cooldown, cycle);
    // Once loaded, the next change costs its cycle.
    for t in 60..1000 {
        m.count_down(DT, Tick(t));
    }
    m.cooldown = 0.0;
    m.change_ammo(AntiAircraft);
    assert_eq!(m.cooldown, cycle);
}
