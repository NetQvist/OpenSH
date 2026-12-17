use super::*;
use opensh_sim::Tick;

fn gun(name: &str, role: GunRole) -> GunParams {
    GunParams {
        name: name.into(),
        role,
        ..GunParams::stand_in_deck_gun()
    }
}

#[test]
fn calibres_from_names() {
    let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
    assert!(near(
        calibre_of(&gun("88mm_UDeck_Gun_High", GunRole::Surface)),
        0.088
    ));
    assert!(near(
        calibre_of(&gun("2cm_Flak", GunRole::AntiAircraft)),
        0.02
    ));
    assert!(near(
        calibre_of(&gun("4inch_gun", GunRole::Surface)),
        0.1016
    ));
    assert!(near(
        calibre_of(&gun("DeckGun", GunRole::AntiAircraft)),
        AA_CALIBRE
    ));
}

#[test]
fn events_become_bursts_and_end() {
    let snap = Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(0),
        units: vec![UnitView::default()],
        player: None,
        contacts: Vec::new(),
        depth_charges: Vec::new(),
        weather: None,
        sea_scale: Default::default(),
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
    };
    let mut t = CombatTracker::default();
    let ev = |tick: u64, kind| SimEvent {
        tick: Tick(tick),
        kind,
    };
    t.on_events(
        &[
            ev(
                20,
                SimEventKind::GunFired {
                    unit: UnitId(0),
                    mount: 0,
                    position: DVec3::ZERO,
                    target: None,
                    time: 2.0,
                },
            ),
            ev(
                60,
                SimEventKind::ShellBurst {
                    position: DVec3::new(0.0, 0.0, -1500.0),
                    air: false,
                },
            ),
        ],
        &snap,
    );
    let view = CombatView::default();
    let input = |time| CombatInput {
        time,
        units: &snap.units,
        poses: &[],
        origin: DVec3::ZERO,
        sea: None,
        wind: DVec2::ZERO,
        view: &view,
        props: &[],
        charges: &[],
        modelled: &|_| false,
    };
    let b = t.build(&input(3.5));
    assert_eq!(b.flashes.len(), 1);
    assert_eq!(b.bursts.len(), 1);
    assert_eq!(b.bursts[0].kind, BurstKind::Splash);
    t.observe(&view, 100.0);
    assert_eq!(t.running(), 0);
}

#[test]
fn flak_and_aircraft_show_the_data_effects() {
    use opensh_fxdata::air_effects::{AircraftEffects, AircraftTrail};
    use opensh_render::DataEffectId;
    let plane = UnitView {
        kind: UnitKind::Aircraft,
        ..UnitView::default()
    };
    let snap = Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(0),
        units: vec![plane],
        player: None,
        contacts: Vec::new(),
        depth_charges: Vec::new(),
        weather: None,
        sea_scale: Default::default(),
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
    };
    let roles = opensh_fxdata::data_effects::WeaponEffects {
        flak: vec![(0.02, DataEffectId(1))],
        aircraft: AircraftEffects {
            trails: vec![AircraftTrail {
                damage: 0.2,
                effect: DataEffectId(2),
                burning: false,
            }],
            splinter: Some((0.7, DataEffectId(3))),
            crash: Some(DataEffectId(4)),
            crash_by_model: Vec::new(),
        },
        ..Default::default()
    };
    let mut t = CombatTracker::default();
    t.set_data_effects(roles, vec![5.0; 5]);
    let ev = |tick: u64, kind| SimEvent {
        tick: Tick(tick),
        kind,
    };
    let unit = UnitId(0);
    t.on_events(
        &[
            ev(
                10,
                SimEventKind::ShellBurst {
                    position: DVec3::new(0.0, 300.0, -1500.0),
                    air: true,
                },
            ),
            ev(11, SimEventKind::AircraftDamaged { unit, health: 0.5 }),
            ev(12, SimEventKind::AircraftDamaged { unit, health: 0.2 }),
            ev(
                13,
                SimEventKind::AircraftCrashed {
                    unit,
                    position: DVec3::ZERO,
                },
            ),
        ],
        &snap,
    );
    let view = CombatView::default();
    let at = |integrity: f64| {
        let units = [UnitView {
            integrity,
            ..snap.units[0].clone()
        }];
        let poses = [UnitPose {
            position: DVec3::new(0.0, 200.0, 0.0),
            ..UnitPose::of(&units[0])
        }];
        t.build(&CombatInput {
            time: 2.0,
            units: &units,
            poses: &poses,
            origin: DVec3::ZERO,
            sea: None,
            wind: DVec2::ZERO,
            view: &view,
            props: &[],
            charges: &[],
            modelled: &|_| false,
        })
    };
    let b = at(0.9);
    // The flak burst shows its round's effect; the splinter burst came once, when the
    // damage passed 70 %.
    let effects: Vec<_> = b.bursts.iter().map(|b| b.effect).collect();
    assert_eq!(effects, vec![Some(DataEffectId(1)), Some(DataEffectId(3))]);
    assert_eq!(b.crashes[0].effect, Some(DataEffectId(4)));
    // Below the zones' first start no trail; past it the data's.
    assert!(b.trails.is_empty());
    assert_eq!(at(0.7).trails[0].effect, Some(DataEffectId(2)));
}

#[test]
fn flashes_and_rounds_start_at_the_placed_muzzle() {
    let snap = Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(0),
        units: vec![UnitView::default()],
        player: None,
        contacts: Vec::new(),
        depth_charges: Vec::new(),
        weather: None,
        sea_scale: Default::default(),
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
    };
    let fired = |tick: u64| SimEvent {
        tick: Tick(tick),
        kind: SimEventKind::GunFired {
            unit: UnitId(0),
            mount: 1,
            position: DVec3::new(0.0, 4.0, 0.0),
            target: None,
            time: 2.0,
        },
    };
    let shell = ShellView {
        shooter: Shooter::Unit(UnitId(0)),
        mount: 1,
        origin: DVec3::new(0.0, 4.0, 0.0),
        end: DVec3::new(0.0, 0.0, -1500.0),
        fired: Tick(20).seconds(),
        impact: 30.0,
        calibre: 0.088,
        tracer: false,
    };
    let view = CombatView {
        shells: vec![shell],
        ..CombatView::default()
    };
    let mut t = CombatTracker::default();
    t.observe(&view, 0.0);
    t.on_events(&[fired(20), fired(40)], &snap);
    // Only the deck gun (unit 0, mount 1) has a muzzle: 10 m forward, a barrel per shot.
    t.place_flashes(|u, m, shot| {
        (u == Shooter::Unit(UnitId(0)) && m == 1).then(|| {
            (
                DVec3::new(f64::from(shot), 2.6, -10.0),
                DVec3::new(0.0, 0.1, -1.0),
            )
        })
    });
    // Placed once: a later pose does not move the flash (nor its smoke).
    t.place_flashes(|_, _, _| Some((DVec3::splat(99.0), DVec3::X)));
    let b = t.build(&CombatInput {
        time: 2.0,
        units: &snap.units,
        poses: &[],
        origin: DVec3::ZERO,
        sea: None,
        wind: DVec2::ZERO,
        view: &view,
        props: &[],
        charges: &[],
        modelled: &|_| false,
    });
    assert_eq!(b.flashes.len(), 2);
    assert_eq!(b.flashes[0].position, Vec3::new(0.0, 2.6, -10.0));
    assert_eq!(b.flashes[1].position, Vec3::new(1.0, 2.6, -10.0));
    assert_eq!(b.flashes[0].direction, Vec3::new(0.0, 0.1, -1.0));
    assert_eq!(b.shells[0].origin, Vec3::new(0.0, 2.6, -10.0));
}
