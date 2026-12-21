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
use crate::damage::flooding::{flood, ship_upkeep};
use crate::damage::hits::{Hit, blast_record};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::params::HullRecord;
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

/// The warhead's reach of OAE's torpedo record (4.3 / 5.2 m, `AP` 100): a side hit amidships
/// reaches neither the far side's zone (5.3 m off) nor the keel's or the upper deck's.
const PACK_REACH: Reach = Reach {
    inner: 4.3,
    outer: 5.2,
    piercing: 100.0,
};

/// Her plan: 78.3 × 10.6 m, draught 6.8 m, the halves meeting amidships; the torpedo's
/// reach [`PACK_REACH`].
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
        reach: PACK_REACH,
        penetration: t.penetration,
        seam: Some(0.0),
    }
}

/// On the starboard side amidships, 3 m down (model space).
const SIDE: DVec3 = DVec3::new(5.3, -3.0, 0.0);

/// A stopped small merchant flooding by `plan`, her hull record's hit points the plan's.
fn ship(plan: FloatPlan) -> (SimState, UnitId) {
    let record = HullRecord {
        hit_points: plan.hull_points,
        ..HullRecord::DEFAULT
    };
    ship_with(plan, record)
}

/// [`ship`] with her own hull `record`.
fn ship_with(plan: FloatPlan, record: HullRecord) -> (SimState, UnitId) {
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
            hull_record: Some(record),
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

/// The hull wear on the data's scale (her hit points are her record's × 4).
fn wear(state: &SimState, id: UnitId) -> f64 {
    state.damage.rows[id.index()].damage / crate::damage::HULL_POINT_HIT_POINTS
}

#[test]
fn a_contact_hit_floods_one_side_and_she_settles_listing() {
    let (mut state, id) = ship(plan());
    blast(&mut state, id, SIDE, 150.0, torpedo(false));
    // The struck zone's share is on its way; the far side's and the keel's never come.
    let z = zones(&state, id);
    assert!(z[1].awaits() && z[1].wreck == 0.0, "{z:?}");
    assert!(!z[2].awaits() && !z[3].awaits());
    assert!((wear(&state, id) - 150.0).abs() < 1e-9);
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
    // Her water weighs on her body to starboard (the body lists her, `physics::ship_body`).
    let loads = state.damage.ship_load(id).unwrap().loads;
    assert!(
        loads.moment_across() > 0.0 && loads.mass() > 0.0,
        "{loads:?}"
    );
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
    assert!((wear(&state, id) - 750.0).abs() < 1e-9);
    assert!(zones(&state, id).iter().all(|w| w.wreck == 1.0));
    // Any explosive hit may: a depth charge's or a shell's as well.
    let (mut state, id) = ship(p.clone());
    blast(&mut state, id, keel, 150.0, |h| h);
    assert!((wear(&state, id) - 750.0).abs() < 1e-9);
    // Aimed at the keel, a round in it hits squarely without the roll.
    let mut q = p.clone();
    q.zones.get_mut(&0).unwrap().critical_chance = 0.0;
    let (mut state, id) = ship(q.clone());
    blast(&mut state, id, keel, 150.0, |h| Hit {
        aimed: Some(0),
        ..h
    });
    assert!((wear(&state, id) - 750.0).abs() < 1e-9);
    // Not aimed and not critical: once.
    let (mut state, id) = ship(q);
    blast(&mut state, id, keel, 150.0, torpedo(false));
    assert!((wear(&state, id) - 150.0).abs() < 1e-9);
    // Nor a torpedo's against armour it cannot pierce.
    p.boxes[0].armour = Some(500.0);
    let (mut state, id) = ship(p);
    blast(&mut state, id, keel, 150.0, torpedo(false));
    assert!((wear(&state, id) - 150.0).abs() < 1e-9);
}

#[test]
fn armour_turns_a_blast_from_a_zone() {
    let mut p = plan();
    p.boxes[1].armour = Some(1000.0);
    let (mut state, id) = ship(p);
    blast(&mut state, id, SIDE, 150.0, torpedo(false));
    assert!(zones(&state, id).iter().all(|w| !w.awaits()));
    // The hull still wears.
    assert!((wear(&state, id) - 150.0).abs() < 1e-9);
}

#[test]
fn under_the_keel_the_warhead_goes_off_at_the_keel() {
    let mut p = plan();
    p.zones.get_mut(&0).unwrap().critical_chance = 1.0;
    let below = DVec3::new(0.3, -8.3, 30.0);
    // Fired under her keel: it goes off at the keel's bottom, inside the keel, squarely.
    let (mut state, id) = ship(p.clone());
    blast(&mut state, id, below, 150.0, torpedo(true));
    assert!((wear(&state, id) - 750.0).abs() < 1e-9);
    // The same blast 1.5 m below without the pistol's doing: no zone holds the point.
    let (mut state, id) = ship(p);
    blast(&mut state, id, below, 150.0, torpedo(false));
    assert!((wear(&state, id) - 150.0).abs() < 1e-9);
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
    // The keel and both sides holed through, her hit points untouched.
    let zones = &mut state.damage.rows[id.index()].flood.as_mut().unwrap().zones;
    for w in &mut zones[..3] {
        w.wreck = 1.0;
        w.hole = 1.0;
    }
    // The sides fill in 20 s (72 %), the keel in 40 s: 100 % at 37⅓ s.
    let lost = run(&mut state, id, 60.0).expect("lost");
    assert!((20.0..=38.0).contains(&lost), "{lost}");
    assert_eq!(state.damage.loss_mode(id), Some(LossMode::Founder));
}

#[test]
fn spent_hit_points_sink_her_at_once() {
    let (mut state, id) = ship(plan());
    // Spent hit points far from the seam: every zone wrecked, no break.
    blast(&mut state, id, DVec3::new(5.3, -3.0, 30.0), 400.0, |h| h);
    assert!(!flood_of(&state, id).broken);
    assert!(zones(&state, id).iter().all(|w| w.wreck == 1.0));
    // She dies in the next tick, founders, and the loss is reported as a sinking.
    let mut events = Vec::new();
    flood(&mut state, id, &mut events);
    assert!(!state.units[id.index()].alive);
    assert_eq!(state.damage.loss_mode(id), Some(LossMode::Founder));
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::Sunk { unit, .. } if unit == id)),
        "{events:?}"
    );
    // Hit points spent by anything else (a fire, a collision) do the same.
    let (mut state, id) = ship(plan());
    state.damage.rows[id.index()].damage = 1200.0;
    assert_eq!(run(&mut state, id, DT), Some(DT));
}

#[test]
fn a_broken_keel_is_lost_after_its_delay() {
    let (mut state, id) = ship(plan());
    // Her keel broke now and her hit points are spent with it.
    state.damage.keel.broke(id, state.tick);
    state.damage.rows[id.index()].damage = 1e9;
    let delay = crate::damage::keel::BREAK_LOSS_DELAY;
    let mut events = Vec::new();
    let mut lost = None;
    for k in 0..(2.0 * delay / DT) as usize {
        flood(&mut state, id, &mut events);
        if !state.units[id.index()].alive {
            lost = Some(k as f64 * DT);
            break;
        }
        state.tick = crate::time::Tick(state.tick.0 + 1);
    }
    let lost = lost.expect("lost");
    assert!((lost - delay).abs() <= DT, "{lost}");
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
    assert!((wear(&state, id) - 10.0).abs() < 1e-9);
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
        assert!(h.contact && h.blast && h.burst.is_none());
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

/// The depth of her centre of mass for a sinkage `y` (body height; her model's `KG`).
fn centre_depth(state: &SimState, id: UnitId) -> f64 {
    let m = state.damage.rows[id.index()].hull.unwrap().ship.unwrap();
    m.draft - state.bodies[id.index()].position.y - m.kg
}

#[test]
fn her_hull_wears_past_seven_tenths_of_her_crush_depth() {
    let record = HullRecord {
        hit_points: 300.0,
        armour: 0.0,
        crash_depth: 50.0,
        crash_speed: 2.0,
    };
    let (mut state, id) = ship_with(plan(), record);
    assert_eq!(state.damage.crush_depth(id), Some(50.0));
    let m = state.damage.rows[id.index()].hull.unwrap().ship.unwrap();
    // Her centre at 30 m: short of 0.7 × 50 = 35 m, no wear.
    state.bodies[id.index()].position.y = m.draft - m.kg - 30.0;
    assert!((centre_depth(&state, id) - 30.0).abs() < 1e-9);
    ship_upkeep(&mut state, id);
    assert_eq!(state.damage.rows[id.index()].damage, 0.0);
    // At 42.5 m: 2 × 7.5 / 15 = 1 hit point a second (× 4 on her hull's scale).
    state.bodies[id.index()].position.y = m.draft - m.kg - 42.5;
    ship_upkeep(&mut state, id);
    let d = state.damage.rows[id.index()].damage;
    assert!((d - 4.0 * DT).abs() < 1e-9, "{d}");
    // Uncapped and shrinking with her hit points: she wears to death and is lost.
    let mut events = Vec::new();
    for _ in 0..(400.0 / DT) as usize {
        ship_upkeep(&mut state, id);
        flood(&mut state, id, &mut events);
        if !state.units[id.index()].alive {
            break;
        }
    }
    assert!(!state.units[id.index()].alive);
}

#[test]
fn a_zone_crushes_past_four_fifths_of_its_crash_depth() {
    let mut p = plan();
    p.zones.get_mut(&0).unwrap().crash_depth = 18.0;
    let (mut state, id) = ship(p);
    // Afloat the keel's centre lies 6.3 m down: short of 14.4 m.
    ship_upkeep(&mut state, id);
    assert_eq!(zones(&state, id)[0], ZoneWater::default());
    // Settled 10 m: 16.3 m, wrecked and holed by 1 / 120 × 1.9 / 3.6 a second.
    state.bodies[id.index()].position.y = -10.0;
    ship_upkeep(&mut state, id);
    let z = zones(&state, id)[0];
    let want = 1.0 / 120.0 * (16.3 - 14.4) / 3.6 * DT;
    assert!(
        (z.wreck - want).abs() < 1e-12 && (z.hole - want).abs() < 1e-12,
        "{z:?}"
    );
    // The other zones have no crash depth.
    assert!(
        zones(&state, id)[1..]
            .iter()
            .all(|w| *w == ZoneWater::default())
    );
    // A dead ship's zones take nothing more.
    state.damage.rows[id.index()].damage = 1e9;
    ship_upkeep(&mut state, id);
    assert_eq!(zones(&state, id)[0], z);
}

/// A round of `effect` with `record` at model-space `at` on her.
fn shell(state: &mut SimState, id: UnitId, at: DVec3, effect: f64, record: &AmmoDamage) {
    let body = state.bodies[id.index()];
    let position = crate::fire::world_position(&body, at);
    let charge = state.damage.scale.charge(effect);
    let mut events = Vec::new();
    crate::damage::shell_hit_record(state, id, position, charge, record, &mut events);
}

const ROUND: AmmoDamage = AmmoDamage {
    min_effect: 50.0,
    max_effect: 70.0,
    penetration: 25.0,
    min_radius: 1.0,
    max_radius: 8.0,
};

#[test]
fn a_shell_strikes_her_zones_by_the_fall_off() {
    let (mut state, id) = ship(plan());
    shell(&mut state, id, SIDE, 60.0, &ROUND);
    let z = zones(&state, id);
    // The struck side's zone: the whole effect over its 100 hit points, holed under the sea.
    assert!((z[1].wreck_coming - 0.6).abs() < 1e-9, "{z:?}");
    assert!((z[1].hole_coming - 0.6).abs() < 1e-9, "{z:?}");
    // The far side 5.3 m off: 1 / s², s = 1 + 3 × 4.3 / 7.
    let far = 60.0 * crate::damage::blast_fall(1.0, 8.0, 5.3) / 100.0;
    assert!((z[2].wreck_coming - far).abs() < 1e-9, "{z:?}");
    // The hull: the effect × 4 against her hit points.
    assert!((wear(&state, id) - 60.0).abs() < 1e-9);
    // A direct hit (no reach) just off her side strikes the nearest box alone and opens no
    // hole in it.
    let (mut state, id) = ship(plan());
    let direct = AmmoDamage {
        min_radius: 0.0,
        max_radius: 0.0,
        ..ROUND
    };
    shell(&mut state, id, SIDE + DVec3::X * 0.2, 60.0, &direct);
    let z = zones(&state, id);
    assert!((z[1].wreck_coming - 0.6).abs() < 1e-9, "{z:?}");
    assert_eq!(z[1].hole_coming, 0.0, "{z:?}");
    assert!((wear(&state, id) - 60.0).abs() < 1e-9);
    assert!(
        z.iter().enumerate().all(|(k, w)| k == 1 || !w.awaits()),
        "{z:?}"
    );
}

#[test]
fn armour_turns_a_shell_from_a_zone_and_from_her_hull() {
    // Armour 60 × 4 against AP 25 ± 20 %: a bar of 120–160 over the effect of 60.
    let mut p = plan();
    p.boxes[1].armour = Some(60.0);
    let (mut state, id) = ship(p);
    state.damage.rows[id.index()].armour = 60.0 * 4.0;
    shell(&mut state, id, SIDE, 60.0, &ROUND);
    let z = zones(&state, id);
    assert!(!z[1].awaits(), "{z:?}");
    assert_eq!(wear(&state, id), 0.0);
    // The unarmoured far side still takes its share.
    assert!(z[2].awaits());
}
