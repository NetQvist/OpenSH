use super::*;
use crate::guns::AmmoDamage;
use crate::guns::data::{AmmoSlot, ShellParams};
use crate::physics::{HullDims, ShipParams, SubmarineParams};
use crate::state::{Body, ClassParams, UnitClass};

fn gun(name: &str, role: GunRole) -> GunParams {
    GunParams {
        name: name.into(),
        role,
        muzzle_speed: 800.0,
        round_interval: 2.0,
        clip: 1,
        reload: 6.0,
        max_range: 15_000.0,
        traverse: (0.0, 360.0),
        windows: Vec::new(),
        traverse_speed: 10.0,
        elevation: (0.0, 45.0),
        elevation_speed: 10.0,
        train_tolerance: 1.0,
        elevation_tolerance: 1.0,
        barrels: 2,
        ammo: vec![AmmoSlot {
            kind: AmmoKind::HighExplosive,
            shell: Some(ShellParams {
                name: "x".into(),
                damage: AmmoDamage {
                    min_effect: 100.0,
                    max_effect: 200.0,
                    ..AmmoDamage::SMALL
                },
                fuse_range: 50_000.0,
            }),
            amount: 100,
        }],
        table: crate::guns::ballistics::RangeTable::new(800.0, 15_000.0, 45.0, 45.0),
        muzzle_effect: None,
        recoil_dist: 0.0,
        recoil_time: 0.0,
        reload_anim: None,
    }
}

fn spec(class: &str, side: Side, x: f64) -> LandSiteSpec {
    LandSiteSpec {
        name: class.into(),
        class: class.into(),
        side,
        country: None,
        position: DVec3::new(x, 0.0, 0.0),
        heading: 0.0,
        crew_rating: 4,
        loadout: None,
        group: 7,
    }
}

#[test]
fn site_kinds_follow_guns_and_class() {
    let cannon = Arc::new(gun("8InchDoubleT", GunRole::Surface));
    let flak = Arc::new(gun("20mmGBDouble", GunRole::AntiAircraft));
    let s = site_of(
        &spec("CDBunkerMedium", Side::Allies, 0.0),
        std::slice::from_ref(&cannon),
    )
    .unwrap();
    assert_eq!(s.kind, SiteKind::Battery);
    assert_eq!(s.guns[0].interval, 3.0);
    assert_eq!(s.position.y, SITE_HEIGHT_M);
    let s = site_of(&spec("CDAAPlatform", Side::Allies, 0.0), &[flak]).unwrap();
    assert_eq!(s.kind, SiteKind::Flak);
    let s = site_of(&spec("CDSearchLight", Side::Allies, 0.0), &[]).unwrap();
    assert_eq!(s.kind, SiteKind::Searchlight);
    assert!(site_of(&spec("NavalBase", Side::Allies, 0.0), &[]).is_none());
    let mut house = spec("Light_House1", Side::Allies, 0.0);
    house.heading = 1.25;
    let s = site_of(&house, &[]).unwrap();
    assert_eq!(s.kind, SiteKind::Structure);
    assert!(!s.kind.is_defence());
    assert_eq!(s.heading, 1.25);
    assert!(is_searchlight("CDSearchLight") && !is_searchlight("CDBunkerLarge"));
}

/// A state with one surfaced boat at the origin and one battery `x` metres east.
fn scene(x: f64, daylight: f64, side: Side) -> SimState {
    let mut state = SimState::new(3);
    let class = state.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams {
            ship: ShipParams {
                hull: HullDims {
                    length: 67.1,
                    beam: 6.2,
                    draught: 4.8,
                },
                mass: 761.0e3,
                ..ShipParams::default()
            },
            submerged_mass: 865.0e3,
            ..SubmarineParams::default()
        }),
    });
    state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        class,
        true,
        Body::default(),
    );
    state.sensors.environment.daylight = daylight;
    state.sensors.environment.visibility = 20_000.0;
    let g = Arc::new(gun("8InchDoubleT", GunRole::Surface));
    let s = site_of(&spec("CDBunkerMedium", side, x), &[g]).unwrap();
    state.land.sites.push(s);
    state
}

fn run(state: &mut SimState, seconds: u32) -> Vec<SimEvent> {
    let mut events = Vec::new();
    for _ in 0..seconds * TICKS_PER_SECOND {
        update(state, &mut events);
        state.tick = state.tick.next();
    }
    events
}

#[test]
fn a_battery_fires_on_a_surfaced_enemy_boat_by_day() {
    let mut state = scene(3000.0, 1.0, Side::Allies);
    let events = run(&mut state, 120);
    let fired = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::LandGunFired { .. }))
        .count();
    // 120 s at one round per 3 s plus the pause, up to stock's 12 s `Max fire wait`
    // x the elite crew's 0.2 (a one-round volley): about 4.2 s a round, 28 rounds.
    assert!((22..=36).contains(&fired), "{fired}");
    let s = &state.land.sites[0];
    assert_eq!(s.fired as usize, fired);
    assert!(s.hits > 0, "no hit at 3 km from an elite crew");
    assert!(state.damage.integrity(UnitId(0)) < 1.0);
}

#[test]
fn no_fire_on_friends_at_night_or_out_of_range() {
    let mut state = scene(3000.0, 1.0, Side::Axis);
    assert!(run(&mut state, 30).is_empty());
    // The night silhouette carries 3 km (the visual model's rule).
    let mut state = scene(3500.0, 0.0, Side::Allies);
    assert!(run(&mut state, 30).is_empty(), "dark, unlit, 3.5 km");
    let mut state = scene(30_000.0, 1.0, Side::Allies);
    assert!(run(&mut state, 30).is_empty(), "beyond the gun's range");
}

#[test]
fn a_searchlight_does_not_let_the_battery_see_at_night() {
    // The observer, 2026-12-13: the light comes on after the spotting, it does not help.
    let mut state = scene(3500.0, 0.0, Side::Allies);
    let light = site_of(&spec("CDSearchLight", Side::Allies, 1500.0), &[]).unwrap();
    state.land.sites.push(light);
    crate::searchlight::add_site(&mut state, 1);
    // 1.5 km from the light, but its battery (3.5 km) cannot see her: no fire.
    crate::searchlight::update(&mut state);
    assert_eq!(
        state.searchlights.lights[0].target,
        Some(0),
        "the light's site sees her"
    );
    assert!(run(&mut state, 30).is_empty(), "dark, 3.5 km, lit or not");
}

#[test]
fn removed_groups_stop_firing() {
    let mut state = scene(3000.0, 1.0, Side::Allies);
    assert_eq!(remove_group(&mut state, 7), 1);
    assert_eq!(remove_group(&mut state, 7), 0);
    assert!(run(&mut state, 30).is_empty());
    assert_eq!(state.land.active().count(), 0);
}

#[test]
fn a_removed_group_takes_its_lights_along() {
    let mut state = scene(3000.0, 1.0, Side::Allies);
    let mut light = site_of(&spec("CDSearchLight", Side::Allies, 1500.0), &[]).unwrap();
    light.group = 8;
    state.land.sites.push(light);
    crate::searchlight::add_site(&mut state, 1);
    // The battery's group (7) goes: the other group's light stays.
    assert_eq!(remove_group(&mut state, 7), 1);
    assert_eq!(crate::searchlight::count(&state), 1);
    // Its own group goes: the light's row with it.
    assert_eq!(remove_group(&mut state, 8), 1);
    assert_eq!(crate::searchlight::count(&state), 0);
}

#[test]
fn a_removed_group_gives_back_its_site_rows_and_changes_nothing() {
    let mut state = scene(3000.0, 1.0, Side::Allies);
    let mut other = state.land.sites[0].clone();
    other.group = 8;
    other.position.x = 3500.0;
    state.land.sites.push(other);
    // Both fire; rounds are in flight when group 7 goes.
    let fired = run(&mut state, 20);
    assert!(
        fired
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::LandGunFired { site: 0, .. }))
    );
    assert!(state.land.shells.iter().any(|s| s.site == 0));
    // The reference: the site taken out of play with its rows kept.
    let mut kept = state.clone();
    kept.land.sites[0].active = false;
    kept.land.sites[0].target = None;
    assert_eq!(remove_group(&mut state, 7), 1);
    let gone = &state.land.sites[0];
    assert!(!gone.active && gone.guns.is_empty() && gone.name.is_empty());
    assert!(gone.class.is_empty() && gone.model.is_empty() && gone.loadout.is_none());
    assert_eq!(gone.position, kept.land.sites[0].position, "the row stays");
    assert_eq!(
        state.land.sites[1], kept.land.sites[1],
        "the other group's site"
    );
    // Its rounds in flight still land, and everything goes on as with the rows kept.
    assert_eq!(run(&mut state, 60), run(&mut kept, 60));
    assert_eq!(state.land.sites[1], kept.land.sites[1]);
    assert_eq!(state.land.shells, kept.land.shells);
    assert!(LandSiteView::capture(&state) == LandSiteView::capture(&kept));
    // The freed row saves and loads back; a save that kept it whole is freed on load.
    let mut back = LandState::default();
    assert_eq!(
        crate::save::round_trip(&state.land, &mut back).unwrap(),
        None
    );
    assert_eq!(back.sites, state.land.sites);
    crate::land::release_removed(&mut kept);
    assert_eq!(kept.land.sites, state.land.sites);
}

#[test]
fn site_guns_keep_to_their_fire_windows() {
    // A turret with two windows: all-angle low fire over the arc 350..190 (wrapping north),
    // and only high angles over 190..350 (the platform's own structure masks the rest).
    let g = SiteGun {
        aim: vec![1000.0, 1.0, 5000.0, 6.0],
        windows: vec![350.0, 190.0, -10.0, 90.0, 190.0, 350.0, 60.0, 90.0],
        ..SiteGun::default()
    };
    assert!(g.can_engage(0.0, 3000.0), "inside the first window");
    assert!(g.can_engage(180.0, 3000.0));
    assert!(!g.can_engage(270.0, 3000.0), "low fire is masked there");
    // The limits of the mount itself: traverse 90..270 only.
    let h = SiteGun {
        traverse: [90.0, 270.0],
        ..SiteGun::default()
    };
    assert!(h.can_engage(180.0, 1000.0) && !h.can_engage(10.0, 1000.0));
    assert!(
        SiteGun::default().can_engage(123.0, 1000.0),
        "unset: no limit"
    );
    assert!(sites::turret_node_is("cfg#S02_Maunsell1", "S02"));
    assert!(!sites::turret_node_is("cfg#S02_Maunsell1", "S0"));
}
