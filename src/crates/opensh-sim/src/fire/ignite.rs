//! Fires starting: broken out by hits, cargo and fuel lit in a zone, oil spilled.

use super::*;

/// A ship's keel broke at model-space `at` (`damage::keel`): the burn zones within
/// [`damage::keel::BREAK_FIRE_REACH`] of the break go up at once at
/// [`damage::keel::BREAK_FIRE_INTENSITY`] (observed 2026-12-12: smoke and fire on the
/// break of a C2 within 2 s). Zones holding fuel (bunkers, oil cargo) burn as oil fires,
/// the rest big; a ship with any fuel zone spills burning oil on the sea at the break
/// (*guess*, fitted to the same observation: a fire on the water beside the sinking
/// sections that outlasted them, under a column of black smoke).
pub(crate) fn break_fires(state: &mut SimState, id: UnitId, at: DVec3) {
    let i = id.index();
    let Some(body) = state.bodies.get(i).copied() else {
        return;
    };
    let kind = match &state.class_of(id).params {
        ClassParams::Ship(p) => Some(CargoKind::of(p.unit_type, p.hull.length)),
        _ => None,
    };
    let cargo = state.units[i].cargo;
    let zones: Vec<(usize, Holds, bool)> = state
        .fire
        .zones(id)
        .iter()
        .enumerate()
        .map(|(k, z)| {
            let near = z.burns() && z.distance(at) <= damage::keel::BREAK_FIRE_REACH;
            (k, holds(z, cargo, kind), near)
        })
        .collect();
    let mut fuel = false;
    for (k, what, near) in zones {
        let oil = matches!(what, Holds::Oil | Holds::Bunker);
        fuel |= oil;
        if near {
            let fire = if oil { FireKind::Oil } else { FireKind::Big };
            state
                .fire
                .ignite_at(id, k, fire, damage::keel::BREAK_FIRE_INTENSITY);
        }
    }
    // The broken hull tears her fuel spaces open: oil pours out at the break and the
    // fires there light it.
    if fuel {
        spill(state, id, world_position(&body, at));
    }
}

pub(super) fn new_fire(kind: FireKind, fuel: f64) -> Fire {
    Fire {
        kind,
        intensity: START_INTENSITY[kind.index()],
        fuel,
        floor: 0.0,
    }
}

/// A hit of `charge` (the damage model's units, after its distance falloff) at `position`
/// (mission frame) on `unit`: damages its burn zones with the explosion falloff from the
/// point to each zone (× the zone's multiplier) and queues the ignition checks for
/// [`update`]. Called by `damage` for explosions, shells and shocks, and for the zones a
/// collision strikes (`damage::hull_collision_hit`, at each struck box's centre).
pub(crate) fn hit(state: &mut SimState, unit: UnitId, position: DVec3, charge: f64) {
    let i = unit.index();
    let Some(body) = state.bodies.get(i).copied() else {
        return;
    };
    // Effect units per charge unit (*data*: the set's torpedo record, `damage::EffectScale`).
    let scale = state.damage.scale;
    let Some(r) = state.fire.rows.get_mut(i) else {
        return;
    };
    if r.zones.is_empty() || charge <= 0.0 {
        return;
    }
    let local = model_position(&body, position);
    let breach = position.y <= 1.0;
    for (k, z) in r.zones.iter().enumerate() {
        let e = scale.effect(damage::explosion_effect(charge, z.distance(local)));
        if e <= 0.0 {
            continue;
        }
        r.damage[k] += e * z.multiplier;
        r.pending.push(Pending {
            zone: k,
            effect: e * z.multiplier,
            breach,
        });
    }
}

pub(super) fn holds(z: &BurnZone, cargo: Option<i64>, kind: Option<CargoKind>) -> Holds {
    match z.cargo {
        ZoneCargo::None => Holds::Nothing,
        ZoneCargo::Ammo => Holds::Ammo,
        ZoneCargo::Fuel => Holds::Bunker,
        ZoneCargo::Custom => match cargo {
            Some(1) => Holds::Ammo,
            Some(2) => Holds::Oil,
            Some(_) => Holds::Freight,
            None if kind == Some(CargoKind::Tanker) => Holds::Oil,
            None if kind == Some(CargoKind::Warship) => Holds::Nothing,
            None => Holds::Freight,
        },
    }
}

/// Ignition check of one zone after a hit (`hit`): a boat compartment may catch fire by
/// chance; a ship zone's fire starts when its damage share reaches its first fire line
/// (no roll). Explodes ammunition and fuel zones a hit takes past their hit points.
pub(super) fn check(
    state: &mut SimState,
    table: &ZoneTable,
    id: UnitId,
    k: usize,
    hit: Option<Pending>,
    salt: u64,
    events: &mut Vec<SimEvent>,
) {
    let i = id.index();
    // The zone's named effects play whatever else the zone does.
    if !state.fire.rows[i].zones[k].effects.is_empty() {
        let r = &state.fire.rows[i];
        let share = r.damage[k] / r.zones[k].hit_points.max(1e-9);
        let at = world_position(&state.bodies[i], r.zones[k].centre);
        zone_effects(state, id, k, share, at, events);
    }
    let r = &state.fire.rows[i];
    // A burning zone is checked again only to cook off (past its hit points, once).
    if r.fires[k].is_some() && (r.damage[k] < r.zones[k].hit_points || r.cooked[k]) {
        return;
    }
    let z = r.zones[k].clone();
    let dmg = r.damage[k];
    let cooked = r.cooked[k];
    let kind = match &state.class_of(id).params {
        ClassParams::Ship(p) => Some(CargoKind::of(p.unit_type, p.hull.length)),
        _ => None,
    };
    let what = holds(&z, state.units[i].cargo, kind);
    let (seed, tick) = (state.seed, state.tick);
    let share = dmg / z.hit_points.max(1e-9);
    let body = state.bodies[i];
    let at = world_position(&body, z.centre);
    if !z.burns() {
        return;
    }
    // Nothing above the water to burn (the hull settled or went down).
    if z.compartment.is_none() && at.y + z.half.y < DROWNED {
        return;
    }
    let zone = IgnitionZone {
        z: &z,
        what,
        share,
        cooked,
        hit,
        at,
        seed,
        tick,
        id,
        k,
        salt,
    };
    let ignite = if z.compartment.is_some() {
        zone.boat_fire()
    } else {
        zone.cargo_fire(state, table, events)
    };
    let Some((kind, fuel)) = ignite else { return };
    let r = &mut state.fire.rows[i];
    if r.fires[k].is_some() {
        return;
    }
    let mut fire = new_fire(kind, fuel);
    if let Some((_, intensity)) = zone_fire(&r.zones[k], share).filter(|_| z.compartment.is_none())
    {
        fire.intensity = intensity;
    }
    r.fires[k] = Some(fire);
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::FireStarted {
            unit: id,
            zone: k as u16,
            position: at,
            kind,
        },
    });
    let flooding = state.damage.flooding(id) > 0.0;
    if kind == FireKind::Oil && (hit.is_some_and(|p| p.breach) || flooding) {
        spill(state, id, at);
    }
}

/// Plays the named effects of zone `k` of `id` ([`BurnZone::effects`]; the data's
/// `Effect<n>=#<name>, <percent>` lines other than the fire links) whose start share its
/// damage `share` has reached, each once: a `ZoneEffect` event per effect.
fn zone_effects(
    state: &mut SimState,
    id: UnitId,
    k: usize,
    share: f64,
    at: DVec3,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    let r = &mut state.fire.rows[id.index()];
    let zones = r.zones.clone();
    let effects = &zones[k].effects;
    for (n, e) in effects.iter().enumerate().take(32) {
        let bit = 1u32 << n;
        if share >= e.start && r.effects_done[k] & bit == 0 {
            r.effects_done[k] |= bit;
            events.push(SimEvent {
                tick,
                kind: SimEventKind::ZoneEffect {
                    unit: id,
                    zone: k as u16,
                    position: at,
                    name: e.name.clone(),
                },
            });
        }
    }
}

impl IgnitionZone<'_> {
    pub(super) fn roll(&self, salt2: u64) -> f64 {
        unit_random(
            self.seed,
            self.tick,
            self.id,
            Stream::FireSpread.salt() + self.salt * 97 + salt2,
        )
    }

    /// A boat compartment: a fire by chance on a heavy hit.
    pub(super) fn boat_fire(&self) -> Option<(FireKind, f64)> {
        let c = self.z.compartment?;
        let p = self.hit?;
        let chance = BOAT_FIRE_CHANCE.get(c).copied().unwrap_or(0.05)
            * (p.effect / BOAT_FIRE_EFFECT).min(1.0);
        (self.roll(self.k as u64) < chance).then_some((FireKind::Small, BURN_TIME[0]))
    }

    /// A ship zone: its cargo explodes when a hit takes it past its hit points, and its
    /// fire starts when the damage share reaches its first fire line (no roll).
    pub(super) fn cargo_fire(
        &self,
        state: &mut SimState,
        table: &ZoneTable,
        events: &mut Vec<SimEvent>,
    ) -> Option<(FireKind, f64)> {
        if matches!(self.what, Holds::Ammo | Holds::Oil | Holds::Bunker)
            && self.share >= 1.0
            && !self.cooked
            && self.hit.is_some()
        {
            self.explode(state, table, events);
        }
        let (kind, _) = zone_fire(self.z, self.share)?;
        Some((kind, BURN_TIME[kind.index()]))
    }

    /// The zone's cargo explodes: strength from its hit points and the cargo's force
    /// factor, reach `CargoExplosionRange` × that factor, size from the zone's box, and the
    /// cargo's own explosion effect named for the presentation (none when the data has no
    /// such line).
    fn explode(&self, state: &mut SimState, table: &ZoneTable, events: &mut Vec<SimEvent>) {
        let (id, k, at) = (self.id, self.k, self.at);
        let ammo = self.what == Holds::Ammo;
        let (force, effect) = if ammo {
            (table.ammo_force, &table.ammo_explosion)
        } else {
            (table.fuel_force, &table.fuel_explosion)
        };
        state.fire.rows[id.index()].cooked[k] = true;
        let strength = state.damage.scale.charge(self.z.hit_points * force);
        let reach = table.cargo_explosion_range * force;
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::CargoExploded {
                unit: id,
                position: at,
                strength,
            },
        });
        if let Some(name) = effect {
            events.push(SimEvent {
                tick: state.tick,
                kind: SimEventKind::CargoExplosionEffect {
                    unit: id,
                    position: at,
                    effect: name.clone(),
                    size: self.z.box_size(),
                    reach,
                },
            });
        }
        damage::explode(state, id, at, strength, Some(reach), k as u64, events);
    }
}

/// Burning oil spreads on the sea below `at`. Oil from a ship that already has a patch
/// burning within its reach feeds that patch (one fire on the water per wreck, its clock
/// not restarted by each bunker that goes under).
pub(super) fn spill(state: &mut SimState, id: UnitId, at: DVec3) {
    let (l, _) = state.class_of(id).length_beam();
    let reach = (OIL_RADIUS_SHARE * l).clamp(15.0, 80.0);
    let here = DVec3::new(at.x, 0.0, at.z);
    if state
        .fire
        .oil
        .iter()
        .any(|o| o.source == id && o.position.distance(here) <= o.max_radius.max(reach))
    {
        return;
    }
    if state.fire.oil.len() >= MAX_OIL {
        state.fire.oil.remove(0);
    }
    state.fire.oil.push(BurningOil {
        source: id,
        position: here,
        radius: 5.0,
        intensity: 1.0,
        since: state.tick,
        burn: state.fire.oil_burn(),
        max_radius: reach,
    });
    tracing::debug!(unit = id.0, "burning oil on the sea");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{HullDims, ShipParams};
    use crate::state::{Body, Side};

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
        check(
            &mut state,
            &ZoneTable::default(),
            id,
            0,
            None,
            0,
            &mut events,
        );
        assert!(names(&events).is_empty());
        // Past 50 %: the first effect only.
        state.fire.rows[id.index()].damage[0] = 12.0;
        check(
            &mut state,
            &ZoneTable::default(),
            id,
            0,
            None,
            0,
            &mut events,
        );
        assert_eq!(names(&events), ["#Small_splinter_explosion"]);
        // Again at the same damage: not repeated; at full damage the second one follows.
        check(
            &mut state,
            &ZoneTable::default(),
            id,
            0,
            None,
            0,
            &mut events,
        );
        state.fire.rows[id.index()].damage[0] = 25.0;
        check(
            &mut state,
            &ZoneTable::default(),
            id,
            0,
            None,
            0,
            &mut events,
        );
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
    fn an_ammunition_zone_blast_names_its_effect_and_reaches_range_times_force() {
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
            ammo_force: 1.5,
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
        check(&mut state, &table, id, 0, Some(pending), 0, &mut events);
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
        assert_eq!(reach, 22.5);
        assert_eq!(size, zone.box_size());
        // A set with no fuel line (GWX): the same blast from a fuel zone has no effect.
        let mut fuel = table.clone();
        fuel.ammo_explosion = None;
        state.fire.rows[id.index()].cooked[0] = false;
        events.clear();
        check(&mut state, &fuel, id, 0, Some(pending), 0, &mut events);
        assert!(
            events
                .iter()
                .all(|e| !matches!(e.kind, SimEventKind::CargoExplosionEffect { .. }))
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e.kind, SimEventKind::CargoExploded { .. }))
        );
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
}
