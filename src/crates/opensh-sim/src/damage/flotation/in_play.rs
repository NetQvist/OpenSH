//! The flotation zones in play: blasts through the damage path on a small merchant that has
//! them, and her flooding tick by tick.

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::DVec3;

use super::*;
use crate::air::data::{AirLibrary, StoreParams};
use crate::asw::data::DepthChargeParams;
use crate::damage::LossMode;
use crate::damage::apply::apply_hit;
use crate::damage::flooding::flood;
use crate::damage::hits::{Hit, blast_record};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::{HullDims, ShipParams};
use crate::state::ClassParams;
use crate::time::DT;
use crate::{Body, Side, SimState, UnitClass, UnitId, UnitKind};

/// Zones of a small merchant: a keel, a main zone each side and an upper deck zone; the
/// three under the sea hold more than all her reserve between them (30 + 36 + 36 %).
const CFG: &str = "[Global Params]\r\nPenetration Threshold=0.2\r\nArmor Level Factor=4\r\n\
    [Zones List]\r\n0=Keel\r\n1=Main\r\n2=Upper\r\n\r\n\
    [Keel]\r\nMultiplier=5\r\nFlotability=30\r\nFloodingTime=40\r\nCritic Flotation=0.05\r\n\
    HitPoints=120\r\nArmor Level=20\r\nCritical=Yes\r\nCritical Chance=0\r\n\r\n\
    [Main]\r\nFlotability=36\r\nFloodingTime=20\r\nCritic Flotation=0.3\r\nHitPoints=100\r\n\
    Armor Level=9\r\n\r\n\
    [Upper]\r\nFlotability=10\r\nFloodingTime=10\r\nCritic Flotation=0.25\r\nHitPoints=25\r\n\
    Armor Level=-1\r\n";

/// Her plan: 78.3 × 10.6 m, draught 6.8 m, the halves meeting amidships.
fn plan() -> FloatPlan {
    let t = FloatTable::parse(CFG.as_bytes());
    let b = |zone, centre: [f64; 3], half: [f64; 3]| FloatBox {
        zone,
        centre: DVec3::from(centre),
        half: DVec3::from(half),
        armour: None,
        afloat: true,
    };
    FloatPlan {
        boxes: vec![
            b(0, [0.0, -6.3, 0.0], [0.5, 0.5, 35.0]),
            b(1, [2.65, -1.0, 0.0], [2.65, 5.3, 12.0]),
            b(1, [-2.65, -1.0, 0.0], [2.65, 5.3, 12.0]),
            b(2, [0.0, 4.0, 0.0], [5.3, 1.5, 30.0]),
        ],
        zones: t.zones,
        hull_points: 300.0,
        reach: Reach::default(),
        penetration: t.penetration,
        seam: Some(0.0),
    }
}

/// On the starboard side amidships, 3 m down (model space).
const SIDE: DVec3 = DVec3::new(5.3, -3.0, 0.0);

/// A stopped small merchant flooding by `plan`.
fn ship(plan: FloatPlan) -> (SimState, UnitId) {
    let mut state = SimState::new(1);
    state.realism.realistic_ship_sinking_time = false;
    let class = state.add_class(UnitClass {
        name: "small merchant".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 78.3,
                beam: 10.6,
                draught: 6.8,
            },
            mass: 2.325e6,
            unit_type: -1,
            ..ShipParams::default()
        }),
    });
    let id = state.spawn(
        "ship",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        Body::default(),
    );
    state.damage.fit_flotation(id, Some(&plan));
    state.damage.keel.set_plan(id, Some(Arc::new(plan)));
    (state, id)
}

/// A blast of `effect` at model-space `at` on `id`.
fn blast(state: &mut SimState, id: UnitId, at: DVec3, effect: f64, shape: impl Fn(Hit) -> Hit) {
    let body = state.bodies[id.index()];
    let position = crate::fire::world_position(&body, at);
    let charge = state.damage.scale.charge(effect);
    let hit = shape(Hit {
        blast: true,
        ..Hit::plain(id, position, charge)
    });
    apply_hit(state, &hit, 0);
}

/// A torpedo's warhead (on contact, or `under_keel`).
fn torpedo(under_keel: bool) -> impl Fn(Hit) -> Hit {
    move |h| Hit {
        contact: true,
        torpedo: true,
        under_keel,
        ..h
    }
}

/// Lets her flood for `seconds`; the time she was lost, if she was.
fn run(state: &mut SimState, id: UnitId, seconds: f64) -> Option<f64> {
    let mut events = Vec::new();
    for k in 0..(seconds / DT).round() as usize {
        flood(state, id, &mut events);
        if !state.units[id.index()].alive {
            return Some((k + 1) as f64 * DT);
        }
    }
    None
}

fn zones(state: &SimState, id: UnitId) -> Vec<ZoneWater> {
    state.damage.flotation_zones(id).to_vec()
}

fn flood_of(state: &SimState, id: UnitId) -> &crate::damage::ship::Flood {
    state.damage.rows[id.index()].flood.as_ref().unwrap()
}

#[test]
fn a_contact_hit_floods_one_side_and_she_settles_listing() {
    let (mut state, id) = ship(plan());
    blast(&mut state, id, SIDE, 150.0, torpedo(false));
    // The struck zone's share is on its way; the far side's and the keel's never come.
    let z = zones(&state, id);
    assert!(z[1].awaits() && z[1].wreck == 0.0, "{z:?}");
    assert!(!z[2].awaits() && !z[3].awaits());
    assert!((flood_of(&state, id).wear - 150.0).abs() < 1e-9);
    assert_eq!(run(&mut state, id, 0.25), None);
    let z = zones(&state, id);
    assert_eq!((z[1].wreck, z[1].hole), (1.0, 1.0));
    // Twenty seconds fill it: 36 % of her reserve, on her starboard side.
    assert_eq!(run(&mut state, id, 20.0), None);
    let z = zones(&state, id);
    assert!(z[1].fill > 0.99, "{z:?}");
    let p = plan();
    assert!((held(&p, &z) - 0.36 * z[1].fill).abs() < 1e-12);
    assert_eq!(run(&mut state, id, 300.0), None);
    let posture = state.damage.posture(id).unwrap();
    assert!(posture.list > 0.0 && posture.sinkage > 0.0, "{posture:?}");
    assert!(state.damage.flooding(id) > 0.0);
}

#[test]
fn a_square_hit_counts_the_multiplier_and_reaches_everywhere() {
    let mut p = plan();
    p.zones.get_mut(&0).unwrap().critical_chance = 1.0;
    let (mut state, id) = ship(p.clone());
    let keel = DVec3::new(0.0, -6.5, 30.0);
    blast(&mut state, id, keel, 150.0, torpedo(false));
    // Five times the warhead: past her 300 hit points, every zone of hers wrecked at once.
    assert!((flood_of(&state, id).wear - 750.0).abs() < 1e-9);
    assert!(zones(&state, id).iter().all(|w| w.wreck == 1.0));
    // A blast that is no torpedo's never hits squarely.
    let (mut state, id) = ship(p.clone());
    blast(&mut state, id, keel, 150.0, |h| h);
    assert!((flood_of(&state, id).wear - 150.0).abs() < 1e-9);
    // Nor a torpedo's against armour it cannot pierce.
    p.boxes[0].armour = Some(500.0);
    let (mut state, id) = ship(p);
    blast(&mut state, id, keel, 150.0, torpedo(false));
    assert!((flood_of(&state, id).wear - 150.0).abs() < 1e-9);
}

#[test]
fn armour_turns_a_blast_from_a_zone() {
    let mut p = plan();
    p.boxes[1].armour = Some(1000.0);
    let (mut state, id) = ship(p);
    blast(&mut state, id, SIDE, 150.0, torpedo(false));
    assert!(zones(&state, id).iter().all(|w| !w.awaits()));
    // The hull still wears.
    assert!((flood_of(&state, id).wear - 150.0).abs() < 1e-9);
}

#[test]
fn under_the_keel_the_warhead_goes_off_at_the_keel() {
    let mut p = plan();
    p.zones.get_mut(&0).unwrap().critical_chance = 1.0;
    let below = DVec3::new(0.3, -8.3, 30.0);
    // Fired under her keel: it goes off at the keel's bottom, inside the keel, squarely.
    let (mut state, id) = ship(p.clone());
    blast(&mut state, id, below, 150.0, torpedo(true));
    assert!((flood_of(&state, id).wear - 750.0).abs() < 1e-9);
    // The same blast 1.5 m below without the pistol's doing: no zone holds the point.
    let (mut state, id) = ship(p);
    blast(&mut state, id, below, 150.0, torpedo(false));
    assert!((flood_of(&state, id).wear - 150.0).abs() < 1e-9);
    // Amidships it holes the keel and both sides' bottoms.
    let (mut state, id) = ship(plan());
    blast(
        &mut state,
        id,
        DVec3::new(0.3, -8.3, 0.0),
        150.0,
        torpedo(true),
    );
    let z = zones(&state, id);
    assert!(z[0].awaits() && z[1].awaits() && z[2].awaits(), "{z:?}");
    assert!(!z[3].awaits());
}

#[test]
fn zones_holding_all_her_reserve_sink_her() {
    let (mut state, id) = ship(plan());
    // Spent hit points far from the seam: every zone wrecked, no break.
    blast(&mut state, id, DVec3::new(5.3, -3.0, 30.0), 400.0, |h| h);
    assert!(!flood_of(&state, id).broken);
    // The sides fill in 20 s (72 %), the keel in 40 s: 100 % at 37⅓ s.
    let lost = run(&mut state, id, 60.0).expect("lost");
    assert!((20.0..=38.0).contains(&lost), "{lost}");
    assert_eq!(state.damage.loss_mode(id), Some(LossMode::Founder));
}

#[test]
fn a_record_of_its_own_reaches_farther_than_a_warhead() {
    let charge = Burst {
        reach: Reach {
            inner: 4.5,
            outer: 40.0,
            piercing: 0.0,
        },
        effect: 200.0,
    };
    let off = DVec3::new(17.3, -6.0, 0.0);
    let (mut state, id) = ship(plan());
    blast(&mut state, id, off, 10.0, |h| Hit {
        burst: Some(charge),
        ..h
    });
    let z = zones(&state, id);
    assert!(z[1].hole_coming > 0.5, "{z:?}");
    // The hull wears by what reached her only.
    assert!((flood_of(&state, id).wear - 10.0).abs() < 1e-9);
    // Without the record, the warhead's reach falls short of her.
    let (mut state, id) = ship(plan());
    blast(&mut state, id, off, 10.0, |h| h);
    assert!(zones(&state, id).iter().all(|w| !w.awaits()));
}

#[test]
fn a_settled_hull_no_longer_breaks() {
    // Hit points so few that any blast at the seam breaks her.
    let mut p = plan();
    p.hull_points = 1.0;
    let (mut state, id) = ship(p.clone());
    blast(&mut state, id, SIDE, 150.0, |h| h);
    assert!(flood_of(&state, id).broken);
    let (mut state, id) = ship(p);
    state.bodies[id.index()].position.y = -1.5;
    let at = DVec3::new(5.3, -1.5, 0.0);
    blast(&mut state, id, at, 150.0, |h| h);
    assert!(!flood_of(&state, id).broken);
}

#[test]
fn a_torpedo_hit_is_a_blast_and_knows_when_it_went_off_under_the_keel() {
    use crate::damage::hits::{HitScratch, collect_hits};
    let (state, id) = ship(plan());
    let at = DVec3::new(0.0, -8.3, 0.0);
    let events = |under: bool| {
        let tick = state.tick;
        let mut out = vec![
            SimEvent {
                tick,
                kind: SimEventKind::TorpedoHit {
                    torpedo: id,
                    target: id,
                    position: at,
                },
            },
            SimEvent {
                tick,
                kind: SimEventKind::Explosion {
                    position: at,
                    strength: 2000.0,
                },
            },
        ];
        if under {
            out.push(SimEvent {
                tick,
                kind: SimEventKind::TorpedoUnderKeel {
                    torpedo: id,
                    target: id,
                },
            });
        }
        out
    };
    for under in [false, true] {
        let mut scratch = HitScratch::default();
        collect_hits(&state, &events(under), &mut scratch);
        // One hit: the warhead's own charge, on contact, a torpedo's blast; the explosion
        // spares the struck ship.
        assert_eq!(scratch.hits.len(), 1, "{under}");
        let h = &scratch.hits[0];
        assert_eq!(h.charge, 2000.0);
        assert!(h.contact && h.blast && h.torpedo && h.burst.is_none());
        assert_eq!(h.under_keel, under);
    }
}

#[test]
fn a_blast_knows_its_record() {
    let (mut state, id) = ship(plan());
    let record = AmmoDamage {
        min_effect: 100.0,
        max_effect: 300.0,
        penetration: 5.0,
        min_radius: 2.0,
        max_radius: 20.0,
    };
    let at = DVec3::new(100.0, 0.5, 50.0);
    // A depth charge or mine: its record and its rolled effect.
    let dc = blast_record(&state, &[], at, 900.0, Some((180.0, record, 20.0)));
    assert_eq!(
        dc,
        Some(Burst {
            reach: Reach::of(&record).unwrap(),
            effect: 180.0
        })
    );
    // Nothing else known there: none.
    assert_eq!(blast_record(&state, &[], at, 900.0, None), None);
    // A bomb that struck a hull there: the library's contact-fused store of that strength.
    let store = |impulse: f64, record: AmmoDamage| StoreParams {
        contact_fuse: true,
        charge: DepthChargeParams {
            impulse,
            ..DepthChargeParams::default()
        },
        damage: Some(record),
        ..StoreParams::default()
    };
    let mut stores = BTreeMap::new();
    stores.insert("bomb".to_string(), store(900.0, record));
    stores.insert("small bomb".to_string(), store(300.0, AmmoDamage::SMALL));
    state.air.library = Some(Arc::new(AirLibrary {
        stores: stores.clone(),
        ..AirLibrary::default()
    }));
    let struck = [SimEvent {
        tick: state.tick,
        kind: SimEventKind::StoreHit {
            aircraft: id,
            target: id,
            position: at,
        },
    }];
    let bomb = blast_record(&state, &struck, at, 900.0, None).unwrap();
    assert_eq!((bomb.reach.outer, bomb.effect), (20.0, 200.0));
    // A blast elsewhere is no bomb's.
    assert_eq!(
        blast_record(&state, &struck, at + DVec3::X, 900.0, None),
        None
    );
    // Two stores of that strength with different records: no telling which.
    stores.insert("other bomb".to_string(), store(900.0, AmmoDamage::SMALL));
    state.air.library = Some(Arc::new(AirLibrary {
        stores,
        ..AirLibrary::default()
    }));
    assert_eq!(blast_record(&state, &struck, at, 900.0, None), None);
}
