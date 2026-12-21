//! Tests of [`super`]: fires broken out by hits, zone effects, cargo blasts and collisions.

use super::*;
use crate::physics::{HullDims, ShipParams};
use crate::state::{Body, ClassParams, Side};

/// A ship with one zone box of `effects` and `critical_chance` at the origin.
fn ship_with_zone(effects: Vec<data::ZoneEffect>, critical_chance: f64) -> (SimState, UnitId) {
    let mut state = SimState::new(1);
    let class = state.add_class(UnitClass {
        name: "ship".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 100.0,
                beam: 12.0,
                draught: 5.0,
            },
            mass: 5.0e6,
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
    let zone = BurnZone {
        zone: Some(1),
        centre: DVec3::new(0.0, 2.0, 0.0),
        half: DVec3::ONE,
        hit_points: 20.0,
        multiplier: 1.0,
        cargo: ZoneCargo::None,
        fire: None,
        fire_lines: Vec::new(),
        compartment: None,
        effects,
        critical_chance,
        blast_volume: 8.0,
    };
    state.fire.rows[id.index()] = Row::new(Arc::new(vec![zone]));
    (state, id)
}

fn effect(name: &str, start: f64) -> data::ZoneEffect {
    data::ZoneEffect {
        name: name.into(),
        start,
    }
}

fn names(events: &[SimEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match &e.kind {
            SimEventKind::ZoneEffect { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_zone_plays_each_named_effect_once_when_its_damage_share_is_reached() {
    let (mut state, id) = ship_with_zone(
        vec![
            effect("#Small_splinter_explosion", 0.5),
            effect("#Oil_trace", 1.0),
        ],
        0.0,
    );
    let mut events = Vec::new();
    // Below the first start share: nothing.
    state.fire.rows[id.index()].damage[0] = 5.0;
    check(&mut state, &ZoneTable::default(), id, 0, None, &mut events);
    assert!(names(&events).is_empty());
    // Past 50 %: the first effect only.
    state.fire.rows[id.index()].damage[0] = 12.0;
    check(&mut state, &ZoneTable::default(), id, 0, None, &mut events);
    assert_eq!(names(&events), ["#Small_splinter_explosion"]);
    // Again at the same damage: not repeated; at full damage the second one follows.
    check(&mut state, &ZoneTable::default(), id, 0, None, &mut events);
    state.fire.rows[id.index()].damage[0] = 25.0;
    check(&mut state, &ZoneTable::default(), id, 0, None, &mut events);
    assert_eq!(names(&events), ["#Small_splinter_explosion", "#Oil_trace"]);
    // An effect-only zone starts no fire.
    assert!(state.fire.rows[id.index()].fires[0].is_none());
}

#[test]
fn the_highest_fire_line_reached_sets_the_fires_kind_and_size() {
    let (state, id) = ship_with_zone(Vec::new(), 0.0);
    let mut z = state.fire.rows[id.index()].zones[0].clone();
    z.fire_lines = vec![(FireSize::Small, 0.3), (FireSize::Big, 0.5)];
    assert_eq!(zone_fire(&z, 0.2), None);
    assert_eq!(
        zone_fire(&z, 0.3),
        Some((FireKind::Small, START_INTENSITY[0]))
    );
    let (kind, mid) = zone_fire(&z, 0.4).unwrap();
    assert_eq!(kind, FireKind::Small);
    assert!(mid > START_INTENSITY[0] && mid < 1.0);
    // The second line takes over at its share and grows to full size at full damage.
    assert_eq!(
        zone_fire(&z, 0.5),
        Some((FireKind::Big, START_INTENSITY[1]))
    );
    assert_eq!(zone_fire(&z, 1.0), Some((FireKind::Big, 1.0)));
    z.fire_lines.clear();
    assert_eq!(zone_fire(&z, 1.0), None);
}

#[test]
fn an_ammunition_zone_blast_names_its_effect_and_reaches_from_its_box_volume() {
    let (mut state, id) = ship_with_zone(Vec::new(), 0.0);
    let zone = {
        let r = &mut state.fire.rows[id.index()];
        let mut z = r.zones[0].clone();
        z.cargo = ZoneCargo::Ammo;
        r.zones = Arc::new(vec![z]);
        r.damage[0] = 25.0;
        r.zones[0].clone()
    };
    let table = ZoneTable {
        cargo_explosion_range: 15.0,
        ammo_explosion: Some("#Splinter_explosion".into()),
        fuel_explosion: None,
        ..ZoneTable::default()
    };
    let pending = Pending {
        zone: 0,
        effect: 10.0,
        breach: false,
    };
    let mut events = Vec::new();
    check(&mut state, &table, id, 0, Some(pending), &mut events);
    let blast = events.iter().find_map(|e| match &e.kind {
        SimEventKind::CargoExplosionEffect {
            effect,
            size,
            reach,
            ..
        } => Some((effect.clone(), *size, *reach)),
        _ => None,
    });
    let (effect, size, reach) = blast.expect("the blast plays its effect");
    assert_eq!(effect, "#Splinter_explosion");
    // Reach = range x 2 x sqrt(strength / 100), strength = half the box volume x 2 x 0.6-1.4.
    let volume = zone.blast_volume;
    let (lo, hi) = (0.6, 1.4);
    let at = |share: f64| 15.0 * 2.0 * (0.5 * volume * 2.0 * share / 100.0).sqrt();
    assert!(reach >= at(lo) - 1e-9 && reach <= at(hi) + 1e-9, "{reach}");
    assert_eq!(size, zone.box_size());
    // A set with no effect line (GWX fuel): the splinter fallback plays.
    let mut fuel = table.clone();
    fuel.ammo_explosion = None;
    state.fire.rows[id.index()].cooked[0] = false;
    events.clear();
    check(&mut state, &fuel, id, 0, Some(pending), &mut events);
    assert!(events.iter().any(|e| matches!(
        &e.kind,
        SimEventKind::CargoExplosionEffect { effect, .. } if effect == "#Splinter_explosion"
    )));
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::CargoExploded { .. }))
    );
}

/// The strength and reach of the blast of the test ship's one box holding `cargo` (`mission`:
/// her mission cargo, `CargoInt`), set off under `table`.
fn blast((cargo, mission): (ZoneCargo, Option<i64>), table: &ZoneTable) -> (f64, f64) {
    let (mut state, id) = ship_with_zone(Vec::new(), 0.0);
    state.units[id.index()].cargo = mission;
    {
        let r = &mut state.fire.rows[id.index()];
        let mut z = r.zones[0].clone();
        z.cargo = cargo;
        r.zones = Arc::new(vec![z]);
        r.damage[0] = 25.0;
    }
    let pending = Pending {
        zone: 0,
        effect: 10.0,
        breach: false,
    };
    let mut events = Vec::new();
    check(&mut state, table, id, 0, Some(pending), &mut events);
    let strength = events.iter().find_map(|e| match e.kind {
        SimEventKind::CargoExploded { strength, .. } => Some(strength),
        _ => None,
    });
    let reach = events.iter().find_map(|e| match e.kind {
        SimEventKind::CargoExplosionEffect { reach, .. } => Some(reach),
        _ => None,
    });
    (
        strength.expect("the box explodes"),
        reach.expect("the blast plays"),
    )
}

#[test]
fn a_cargo_blast_is_as_strong_as_the_sets_multiplier_for_its_cargo() {
    let set = |ammo: f64, fuel: f64| ZoneTable {
        cargo_explosion_range: 25.0,
        ammo_force: ammo,
        fuel_force: fuel,
        ..ZoneTable::default()
    };
    // The same box, tick and seed: the same spread, so the strengths scale with the
    // multipliers alone (strength = half the box volume × multiplier × spread).
    const AMMO: (ZoneCargo, Option<i64>) = (ZoneCargo::Ammo, None);
    const FUEL: (ZoneCargo, Option<i64>) = (ZoneCargo::Fuel, None);
    let (base_ammo, base_reach) = blast(AMMO, &set(1.0, 1.0));
    let (stock_ammo, stock_reach) = blast(AMMO, &set(4.0, 0.5));
    let (pack_ammo, _) = blast(AMMO, &set(1.5, 0.5));
    assert!((stock_ammo / base_ammo - 4.0).abs() < 1e-9);
    assert!((pack_ammo / base_ammo - 1.5).abs() < 1e-9);
    // Reach = range × multiplier × √(strength ÷ 100): × 4 × √4 = 8 for stock ammunition.
    assert!((stock_reach / base_reach - 8.0).abs() < 1e-9);
    // A `Custom` hold with ammunition aboard (`CargoInt` 1) blasts as ammunition.
    let (custom_ammo, _) = blast((ZoneCargo::Custom, Some(1)), &set(4.0, 0.5));
    let (custom_base, _) = blast((ZoneCargo::Custom, Some(1)), &set(1.0, 1.0));
    assert!((custom_ammo / custom_base - 4.0).abs() < 1e-9);
    // Fuel and other cargo (`CargoInt` 2 oil, 3 custom) take the other multiplier, 0.5 in
    // every set.
    for cargo in [
        FUEL,
        (ZoneCargo::Custom, Some(2)),
        (ZoneCargo::Custom, Some(3)),
    ] {
        let (base, _) = blast(cargo, &set(1.0, 1.0));
        let (stock, _) = blast(cargo, &set(4.0, 0.5));
        let (pack, _) = blast(cargo, &set(1.5, 0.5));
        assert!((stock / base - 0.5).abs() < 1e-9, "{cargo:?}");
        assert!((pack / base - 0.5).abs() < 1e-9, "{cargo:?}");
    }
    // Absolute: half of the 8 m3 box × 4 × 60-140 % in effect units, as charge.
    let scale = SimState::new(1).damage.scale;
    let (lo, hi) = (
        scale.charge(0.5 * 8.0 * 4.0 * 0.6),
        scale.charge(0.5 * 8.0 * 4.0 * 1.4),
    );
    assert!(
        stock_ammo >= lo - 1e-9 && stock_ammo <= hi + 1e-9,
        "{stock_ammo}"
    );
    // A set without the lines keeps 2 (ammunition) and 1 (fuel).
    let (fallback, _) = blast(AMMO, &ZoneTable::default());
    assert!((fallback / base_ammo - 2.0).abs() < 1e-9);
    let (fallback, _) = blast(FUEL, &ZoneTable::default());
    let (base, _) = blast(FUEL, &set(1.0, 1.0));
    assert!((fallback / base - 1.0).abs() < 1e-9);
}

#[test]
fn the_critical_chance_is_the_struck_zones_or_the_fallback_without_data() {
    let (state, id) = ship_with_zone(Vec::new(), 0.4);
    let at = DVec3::new(0.0, 2.0, 0.0);
    assert_eq!(critical_chance_near(&state, id, at, 5.0), Some(0.4));
    // A hit far from every critical zone cannot be critical.
    let far = DVec3::new(0.0, 2.0, 60.0);
    assert_eq!(critical_chance_near(&state, id, far, 5.0), Some(0.0));
    assert_eq!(damage::critical_chance(&state, id, far), 0.0);
    assert_eq!(damage::critical_chance(&state, id, at), 0.4);
    // A unit with no critical zone keeps the constant.
    let (state, id) = ship_with_zone(Vec::new(), 0.0);
    assert_eq!(critical_chance_near(&state, id, at, 5.0), None);
    assert_eq!(
        damage::critical_chance(&state, id, at),
        damage::CRITICAL_CHANCE
    );
}

/// A collision lands like a small blast at the contact point (twoteam/behaviour_spec_two_team.md
/// 6.18 (A), round 9): whole within 1 m of a zone's box, a sixteenth at 5 m, nothing past it;
/// a blow below the zone's own bar (its `Armor Level` less the blow's piercing, × the factor;
/// none for an armour of -1) does nothing.
#[test]
fn a_collision_lands_as_a_small_blast_against_the_zones_bars() {
    // The zone's box spans 1–3 m up; points straight above it.
    let blow_at = |height: f64, effect: f64, piercing: f64, armour: Option<f64>| {
        let (mut state, id) = ship_with_zone(Vec::new(), 0.0);
        let mut table = ZoneTable::default();
        table.zones.insert(
            1,
            data::ZoneDef {
                name: "Zone".into(),
                hit_points: 20.0,
                multiplier: 1.0,
                flotability: 0.0,
                cargo: ZoneCargo::None,
                fire: None,
                fire_lines: Vec::new(),
                armour,
                effects: Vec::new(),
                critical_chance: 0.0,
            },
        );
        state.fire.table = Some(Arc::new(table));
        collision_hit(
            &mut state,
            id,
            DVec3::new(0.0, height, 0.0),
            effect,
            piercing,
        );
        state.fire.zone_damage(id)[0]
    };
    // 0.5 m from the box: whole; 3 m: s = 2.5, 0.16; 5 m: a sixteenth; 6 m: nothing.
    assert!((blow_at(3.5, 30.0, 0.0, None) - 30.0).abs() < 1e-9);
    assert!((blow_at(6.0, 30.0, 0.0, None) - 30.0 * 0.16).abs() < 1e-9);
    assert!((blow_at(8.0, 32.0, 0.0, None) - 2.0).abs() < 1e-9);
    assert_eq!(blow_at(9.0, 30.0, 0.0, None), 0.0);
    // The zone's own armour 15 (bar 60) stops 30 and lets 80 through whole.
    assert_eq!(blow_at(3.5, 30.0, 0.0, Some(15.0)), 0.0);
    assert!((blow_at(3.5, 80.0, 0.0, Some(15.0)) - 80.0).abs() < 1e-9);
    // Armour 25 (bar 100) stops 80; a piercing of 26 (land's on a hull of 25) clears it.
    assert_eq!(blow_at(3.5, 80.0, 0.0, Some(25.0)), 0.0);
    assert!((blow_at(3.5, 80.0, 26.0, Some(25.0)) - 80.0).abs() < 1e-9);
    // No armour (-1): no bar, and no fall-back to the hull's.
    assert_eq!(zone_bar(None, Some(1), 4.0, 0.0), 0.0);
}
